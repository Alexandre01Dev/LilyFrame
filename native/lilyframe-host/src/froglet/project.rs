//! std.project's host: frog's project window (`frog new --gui`, `frog config --gui`) asks the frog that opened it to
//! read, create and change a Froglet project. Refused unless the host granted `project` (FrogLight's `--app --grant
//! project` with `--project-frog`, never inferred from the page or a manifest).
//!
//! The page library asks with operation 191 of its host function (`froglet/dom.rs`): `text` the verb, `text2` its
//! argument. The host runs only the frog executable it was given (an absolute path to a file named `frog`), started
//! directly (no shell), with arguments fixed here by the verb, in the folder it was given:
//!
//! | Verb | Mode | Runs | Input |
//! |---|---|---|---|
//! | `available` | any | nothing: `true` | |
//! | `context` | any | nothing: `{mode, directory, folder, name}` | |
//! | `schema` | any | `frog config schema` | |
//! | `settings` | config | `frog config list --json` | |
//! | `apply` | config | `frog config apply --json` | the changes (JSON) |
//! | `create` | new | `frog new --from-json --json [folder]` (the launcher's folder, never the page's) | the answers (JSON) |
//! | `close` | any | nothing: asks the host to close the window | |
//!
//! A run answers `{exit, output, error}`. Every other verb, or one of the other mode, is refused. The grant restricts
//! this bridge only: the window's native code runs with the user's rights (it is a trusted app, `froglet-native`).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The largest input given to frog.
pub const MAX_INPUT: usize = 64 << 10;
/// The most of frog's output (and of its errors) kept.
pub const MAX_OUTPUT: usize = 4 << 20;
/// How long one run of frog may take before it is stopped.
pub const TIMEOUT: Duration = Duration::from_secs(120);

/// What the window was opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A project to create (`frog new --gui`).
    New,
    /// The project in the folder to change (`frog config --gui`).
    Config,
}

impl Mode {
    /// `new` or `config`.
    pub fn parse(text: &str) -> Option<Mode> {
        match text {
            "new" => Some(Mode::New),
            "config" => Some(Mode::Config),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Mode::New => "new",
            Mode::Config => "config",
        }
    }
}

/// A page granted std.project: the frog it may run, where, and for what.
#[derive(Debug)]
pub struct ProjectAccess {
    frog: PathBuf,
    directory: PathBuf,
    mode: Mode,
    folder: String,
    name: String,
    result: Option<PathBuf>,
    close_requested: bool,
    timeout: Duration,
}

impl ProjectAccess {
    /// The access to `frog` (an absolute path to an existing file named `frog`, `frog.exe` on Windows) run in
    /// `directory` (an existing folder) for `mode`; `folder` the new project's folder relative to it (or ""), `name`
    /// a name to suggest (or ""), `result` the file where each successful run is written (one JSON line).
    pub fn new(
        frog: &Path,
        directory: &Path,
        mode: Mode,
        folder: &str,
        name: &str,
        result: Option<PathBuf>,
    ) -> Result<ProjectAccess, String> {
        if !frog.is_absolute() {
            return Err(format!("std.project: frog's path must be absolute ({}).", frog.display()));
        }
        let stem = frog.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let extension = frog.extension().and_then(|s| s.to_str()).unwrap_or("");
        let named_frog = stem.eq_ignore_ascii_case("frog")
            && (extension.is_empty() || (cfg!(windows) && extension.eq_ignore_ascii_case("exe")));
        if !named_frog {
            return Err(format!("std.project: only frog may be run, not {}.", frog.display()));
        }
        if !frog.is_file() {
            return Err(format!("std.project: {} does not exist.", frog.display()));
        }
        if !directory.is_absolute() || !directory.is_dir() {
            return Err(format!("std.project: {} is not a folder.", directory.display()));
        }
        if folder.contains('\0') || name.contains('\0') || folder.starts_with('-') {
            return Err("std.project: the project's folder or name is not one.".to_owned());
        }
        Ok(ProjectAccess {
            frog: frog.to_path_buf(),
            directory: directory.to_path_buf(),
            mode,
            folder: folder.to_owned(),
            name: name.to_owned(),
            result,
            close_requested: false,
            timeout: TIMEOUT,
        })
    }

    /// Whether the page asked to close the window.
    pub fn close_requested(&self) -> bool {
        self.close_requested
    }

}

/// The arguments of frog a verb runs with, and whether it gives frog the page's text: None for a verb that runs
/// nothing or is refused. This is the whole allow-list.
fn invocation(access: &ProjectAccess, verb: &str) -> Result<Option<(Vec<String>, bool)>, String> {
    let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    let needs = |mode: Mode| {
        if access.mode == mode {
            Ok(())
        } else {
            Err(format!("std.project: `{verb}` is not for a window opened to {}.", describe(access.mode)))
        }
    };
    Ok(Some(match verb {
        "available" | "context" | "close" => return Ok(None),
        "schema" => (words(&["config", "schema"]), false),
        "settings" => {
            needs(Mode::Config)?;
            (words(&["config", "list", "--json"]), false)
        }
        "apply" => {
            needs(Mode::Config)?;
            (words(&["config", "apply", "--json"]), true)
        }
        "create" => {
            needs(Mode::New)?;
            let mut list = words(&["new", "--from-json", "--json"]);
            if !access.folder.is_empty() {
                list.push(access.folder.clone());
            }
            (list, true)
        }
        _ => return Err(format!("std.project: there is no verb `{verb}`.")),
    }))
}

fn describe(mode: Mode) -> &'static str {
    match mode {
        Mode::New => "create a project",
        Mode::Config => "change a project",
    }
}

/// Answers one verb (see the module's table).
pub fn operate(access: &mut ProjectAccess, verb: &str, argument: &str) -> Result<String, String> {
    let Some((arguments, input)) = invocation(access, verb)? else {
        return Ok(match verb {
            "available" => "true".to_owned(),
            "context" => format!(
                "{{\"mode\":{},\"directory\":{},\"folder\":{},\"name\":{}}}",
                quote(access.mode.name()),
                quote(&access.directory.to_string_lossy()),
                quote(&access.folder),
                quote(&access.name)
            ),
            _ => {
                access.close_requested = true;
                "true".to_owned()
            }
        });
    };
    if input && argument.len() > MAX_INPUT {
        return Err(format!("std.project: the input is larger than {MAX_INPUT} bytes."));
    }
    let (exit, output, error) = run(access, &arguments, if input { Some(argument) } else { None })?;
    if exit == 0 && input {
        record(access, verb, argument, &output);
    }
    Ok(format!("{{\"exit\":{exit},\"output\":{},\"error\":{}}}", quote(&output), quote(&error)))
}

fn quote(text: &str) -> String {
    crate::json::quote(text)
}

/// Writes a successful run to the result file the launcher reads when the window closes.
fn record(access: &ProjectAccess, verb: &str, input: &str, output: &str) {
    let Some(path) = &access.result else { return };
    let line = format!("{{\"verb\":{},\"input\":{},\"output\":{}}}\n", quote(verb), quote(input), quote(output));
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
    if let Ok(mut file) = file {
        let _ = file.write_all(line.as_bytes());
    }
}

fn read_bounded(mut from: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut buffer = [0u8; 16 << 10];
        loop {
            match from.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let room = MAX_OUTPUT.saturating_sub(kept.len());
                    kept.extend_from_slice(&buffer[..n.min(room)]);
                }
            }
        }
        kept
    })
}

/// Runs frog with `arguments` in the access's folder, `input` on its standard input: its exit code, output and errors.
fn run(access: &ProjectAccess, arguments: &[String], input: Option<&str>) -> Result<(i32, String, String), String> {
    let mut command = Command::new(&access.frog);
    command
        .args(arguments)
        .current_dir(&access.directory)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("NO_COLOR", "1")
        .env_remove("FROG_PROJECT_WINDOW_ARGS");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|e| format!("std.project: frog did not start: {e}."))?;
    if let Some(text) = input {
        if let Some(mut stdin) = child.stdin.take() {
            let bytes = text.as_bytes().to_vec();
            std::thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
            });
        }
    }
    let out = read_bounded(child.stdout.take().expect("piped"));
    let err = read_bounded(child.stderr.take().expect("piped"));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= access.timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("std.project: frog did not finish in {} seconds.", access.timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(format!("std.project: frog: {e}.")),
        }
    };
    let output = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    let error = String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned();
    Ok((status.code().unwrap_or(-1), output, error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("lilyframe-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    /// A stand-in "frog": a script that prints its arguments and its input (Windows: a copy of findstr.exe named frog).
    fn fake_frog(dir: &Path) -> PathBuf {
        #[cfg(windows)]
        {
            let path = dir.join("frog.exe");
            let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| "C:\\Windows".into());
            std::fs::copy(system.join("System32").join("findstr.exe"), &path).unwrap();
            path
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join("frog");
            std::fs::write(&path, "#!/bin/sh\necho \"args:$*\"\ncat\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        }
    }

    fn access(name: &str, mode: Mode) -> (ProjectAccess, PathBuf) {
        let dir = folder(name);
        let frog = fake_frog(&dir);
        let result = dir.join("result.jsonl");
        (ProjectAccess::new(&frog, &dir, mode, "demo", "Demo", Some(result.clone())).unwrap(), result)
    }

    #[test]
    fn only_an_absolute_existing_frog_may_be_granted() {
        let dir = folder("grant");
        let frog = fake_frog(&dir);
        assert!(ProjectAccess::new(Path::new("frog"), &dir, Mode::New, "", "", None).unwrap_err().contains("absolute"));
        assert!(ProjectAccess::new(&dir.join("frog-missing.exe"), &dir, Mode::New, "", "", None).is_err());
        assert!(ProjectAccess::new(&dir.join(if cfg!(windows) { "frog2.exe" } else { "frog2" }), &dir, Mode::New, "", "", None)
            .unwrap_err()
            .contains("only frog"));
        let other = dir.join(if cfg!(windows) { "cmd.exe" } else { "sh" });
        std::fs::copy(&frog, &other).unwrap();
        assert!(ProjectAccess::new(&other, &dir, Mode::New, "", "", None).unwrap_err().contains("only frog"));
        let gone = dir.join(if cfg!(windows) { "frog.exe" } else { "frog" });
        std::fs::remove_file(&gone).unwrap();
        assert!(ProjectAccess::new(&gone, &dir, Mode::New, "", "", None).unwrap_err().contains("does not exist"));
        let frog = fake_frog(&dir);
        assert!(ProjectAccess::new(&frog, &dir, Mode::New, "--evil", "", None).is_err());
        assert!(ProjectAccess::new(&frog, Path::new("relative"), Mode::New, "", "", None).is_err());
        assert!(ProjectAccess::new(&frog, &dir, Mode::New, "demo", "", None).is_ok());
    }

    #[test]
    fn verbs_outside_the_list_or_the_mode_are_refused() {
        let (mut new, _) = access("verbs-new", Mode::New);
        for verb in ["run", "build", "config", "new", "", "schema "] {
            assert!(operate(&mut new, verb, "").unwrap_err().contains("no verb"), "{verb}");
        }
        assert!(operate(&mut new, "settings", "").unwrap_err().contains("not for a window"));
        assert!(operate(&mut new, "apply", "[]").unwrap_err().contains("not for a window"));
        let (mut config, _) = access("verbs-config", Mode::Config);
        assert!(operate(&mut config, "create", "{}").unwrap_err().contains("not for a window"));
        let big = "x".repeat(MAX_INPUT + 1);
        assert!(operate(&mut config, "apply", &big).unwrap_err().contains("larger"));
    }

    #[test]
    fn context_and_close_run_nothing() {
        let (mut new, _) = access("context", Mode::New);
        assert_eq!(operate(&mut new, "available", "").unwrap(), "true");
        let context = crate::json::parse(&operate(&mut new, "context", "").unwrap()).unwrap();
        assert_eq!(context.get("mode").and_then(|m| m.str()), Some("new"));
        assert_eq!(context.get("folder").and_then(|m| m.str()), Some("demo"));
        assert_eq!(context.get("name").and_then(|m| m.str()), Some("Demo"));
        assert!(!new.close_requested());
        operate(&mut new, "close", "").unwrap();
        assert!(new.close_requested());
    }

    #[test]
    fn create_runs_frog_with_the_fixed_arguments_and_its_input() {
        let (mut new, result) = access("create", Mode::New);
        let answer = operate(&mut new, "create", "{\"name\":\"demo\"}").unwrap();
        let answer = crate::json::parse(&answer).unwrap();
        let output = answer.get("output").and_then(|o| o.str()).unwrap().to_owned();
        let exit = answer.get("exit").and_then(|o| o.int()).unwrap();
        if cfg!(windows) {
            // findstr takes "new" as its pattern and the rest as files it cannot open: it ran and failed, so nothing
            // was recorded (the end-to-end tests run the real frog).
            assert_ne!(exit, 0, "{output}");
            assert!(!result.exists());
        } else {
            assert_eq!(exit, 0);
            assert!(output.contains("args:new --from-json --json demo"), "{output}");
            assert!(output.contains("{\"name\":\"demo\"}"), "{output}");
            let line = std::fs::read_to_string(&result).unwrap();
            assert!(line.contains("\"verb\":\"create\""), "{line}");
        }
    }

    #[test]
    fn a_frog_with_no_input_is_given_none() {
        let dir = folder("noinput");
        let frog = fake_frog(&dir);
        let mut access = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", None).unwrap();
        let answer = operate(&mut access, "schema", "ignored").unwrap();
        assert!(answer.starts_with("{\"exit\":"), "{answer}");
        assert!(!answer.contains("ignored"), "{answer}");
    }
}
