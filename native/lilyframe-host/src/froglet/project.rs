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
//! | `catalog` | new | `frog new --catalog --json` | |
//! | `ides` | any | `frog doctor --ides --json` | |
//! | `open-ide` | new | `frog config open-ide <ide> --root <created>` | `<ide>` |
//! | `settings` | config | `frog config list --json` | |
//! | `apply` | config | `frog config apply --json` | the changes (JSON) |
//! | `create` | new | `frog new --from-json --json [folder]` (the launcher's folder, never the page's) | the answers (JSON) |
//! | `extensions-list` | any | `frog extension list --json` | |
//! | `extensions-search` | any | `frog extension search --json [query]` | query |
//! | `extensions-inspect` | any | `frog extension inspect --json <source>` | source (as for install) |
//! | `extensions-install` | any | `frog extension install --yes --json <source>` | source: a registry `owner.name[@range]`, or a `.frogpkg` the user chose in the file dialog |
//! | `extensions-update` | any | `frog extension update --yes --json [id]` | id (optional) |
//! | `extensions-enable` | any | `frog extension enable --json <id>` | id |
//! | `extensions-disable` | any | `frog extension disable --json <id>` | id |
//! | `extensions-remove` | any | `frog extension remove --json <id>` | id |
//! | `library-search` | any | `frog search --json [--kind <kind>] [query]` | query, optional kind first line: `libraries`, `extensions`, `packs`, `bundled` or empty |
//! | `library-info` | any | `frog info --json <package>` | package name (no range) |
//! | `library-add` | a project | `frog add <package>[@range]` in the project (the folder of a config window, the one the launcher found, or the one created in this window) | package |
//! | `pick-folder` | new | native folder picker dialog | default path |
//! | `pick-extension` | any | native `.frogpkg` file picker dialog | |
//! | `open-url` | any | system browser for `https://` URLs | URL |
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
    /// Extensions and libraries to find (`frog install --gui`).
    Browse,
}

impl Mode {
    /// `new` or `config`.
    pub fn parse(text: &str) -> Option<Mode> {
        match text {
            "new" => Some(Mode::New),
            "config" => Some(Mode::Config),
            "browse" => Some(Mode::Browse),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Mode::New => "new",
            Mode::Config => "config",
            Mode::Browse => "browse",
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
    last_created_dir: Option<PathBuf>,
    /// The project `library-add` adds to when the window is not one to change a project: the one the launcher found.
    project_root: Option<PathBuf>,
    /// The `.frogpkg` files the user chose in this window's file dialog: the only local sources an extension may be installed from.
    picked: Vec<String>,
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
            last_created_dir: None,
            project_root: None,
            picked: Vec::new(),
            close_requested: false,
            timeout: TIMEOUT,
        })
    }

    /// The project `library-add` may add to (`--project-root`): an existing folder, or none.
    pub fn with_project_root(mut self, root: Option<&Path>) -> Result<ProjectAccess, String> {
        if let Some(root) = root {
            if !root.is_absolute() || !root.is_dir() {
                return Err(format!("std.project: the project {} is not a folder.", root.display()));
            }
            self.project_root = Some(root.to_path_buf());
        }
        Ok(self)
    }

    /// The project `library-add` adds to: the window's own (config), the one the launcher found, or the one created here.
    fn project(&self) -> Option<PathBuf> {
        match self.mode {
            Mode::Config => Some(self.directory.clone()),
            _ => self.project_root.clone().or_else(|| self.last_created_dir.clone()),
        }
    }

    /// Whether the page asked to close the window.
    pub fn close_requested(&self) -> bool {
        self.close_requested
    }

}

/// A dialog answered without a person (`LILYFRAME_DIALOG_ANSWER`, as the page dialogs: tests, headless checks): the first path
/// it lists, or none (empty: cancelled). None when the variable is not set: the system's dialog is shown.
fn scripted_dialog() -> Option<Option<PathBuf>> {
    let answer = std::env::var_os("LILYFRAME_DIALOG_ANSWER")?;
    Some(std::env::split_paths(&answer).find(|p| !p.as_os_str().is_empty()))
}

fn choose(options: &crate::desktop::OpenOptions) -> Option<PathBuf> {
    match scripted_dialog() {
        Some(answer) => answer,
        None => crate::desktop::open_dialog(options).and_then(|paths| paths.into_iter().next()),
    }
}

/// Whether `text` is a safe extension or IDE id: lowercase ASCII letters, digits and `-`.
fn is_safe_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.as_bytes()[0].is_ascii_lowercase()
        && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether `text` is a single-line CLI positional argument (no NUL, no line break, no leading `-`).
fn is_safe_arg(text: &str, max_len: usize) -> bool {
    !text.is_empty()
        && text.len() <= max_len
        && !text.starts_with('-')
        && !text.contains(['\0', '\r', '\n'])
}

/// Whether `text` is a registry package name: lower-case letters, digits, `_`, `-` and `.`, starting with a letter.
fn is_package_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.as_bytes()[0].is_ascii_lowercase()
        && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.'))
}

/// A package with its optional range (`name`, `name@^1.2`): what `frog add` and `frog extension install` take from a registry.
fn is_package_spec(text: &str) -> bool {
    let (name, range) = match text.split_once('@') {
        Some((name, range)) => (name, Some(range)),
        None => (text, None),
    };
    is_package_name(name)
        && range.is_none_or(|r| {
            !r.is_empty()
                && r.len() <= 40 && !r.starts_with('-')
                && r.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'^' | b'~' | b'<' | b'>' | b'=' | b',' | b'*' | b'+' | b' ' | b'-'))
        })
}

/// An extension source: a registry package, or a `.frogpkg` file the user chose in this window's dialog (never a path
/// the page names, never a URL).
fn extension_source(access: &ProjectAccess, source: &str) -> Result<String, String> {
    let source = source.trim();
    if access.picked.iter().any(|p| p == source) {
        return Ok(source.to_owned());
    }
    if is_package_spec(source) {
        return Ok(source.to_owned());
    }
    Err("std.project: an extension is installed from the registry (owner.name) or from a file chosen in the file dialog.".to_owned())
}

/// The arguments of frog a verb runs with, and whether it gives frog the page's text: None for a verb that runs
/// nothing or is refused. This is the whole allow-list.
fn invocation(access: &ProjectAccess, verb: &str, argument: &str) -> Result<Option<(Vec<String>, bool)>, String> {
    let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    let needs = |mode: Mode| {
        if access.mode == mode {
            Ok(())
        } else {
            Err(format!("std.project: `{verb}` is not for a window opened to {}.", describe(access.mode)))
        }
    };
    Ok(Some(match verb {
        "available" | "context" | "close" | "pick-folder" | "pick-extension" | "open-url" => return Ok(None),
        "schema" => (words(&["config", "schema"]), false),
        "catalog" => {
            needs(Mode::New)?;
            (words(&["new", "--catalog", "--json"]), false)
        }
        "ides" => (words(&["doctor", "--ides", "--json"]), false),
        "open-ide" => {
            needs(Mode::New)?;
            let ide = argument.trim();
            if !is_safe_id(ide) {
                return Err(format!("std.project: `{ide}` is not an IDE id."));
            }
            let Some(created) = &access.last_created_dir else {
                return Err("std.project: `open-ide` requires a project created in this window first.".to_owned());
            };
            (vec!["config".into(), "open-ide".into(), ide.into(), "--root".into(), created.to_string_lossy().into_owned()], false)
        }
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
        "library-search" => {
            // The first line may name a kind; the rest is the query.
            let (kind, query) = argument.split_once('\n').unwrap_or((argument, ""));
            let (kind, query) = if matches!(kind.trim(), "libraries" | "extensions" | "packs" | "bundled" | "") { (kind.trim(), query.trim()) } else { ("", argument.trim()) };
            let mut list = words(&["search", "--json"]);
            if !kind.is_empty() {
                list.push("--kind".into());
                list.push(kind.to_owned());
            }
            if !query.is_empty() {
                if !is_safe_arg(query, 128) {
                    return Err("std.project: invalid search query.".to_owned());
                }
                list.push(query.to_owned());
            }
            (list, false)
        }
        "library-info" => {
            let name = argument.trim();
            if !is_package_name(name) {
                return Err(format!("std.project: `{name}` is not a package name."));
            }
            (vec!["info".into(), "--json".into(), name.to_owned()], false)
        }
        "library-add" => {
            let spec = argument.trim();
            if !is_package_spec(spec) {
                return Err(format!("std.project: `{spec}` is not a package."));
            }
            if access.project().is_none() {
                return Err("std.project: `library-add` needs a project: open the window in one, or create one first.".to_owned());
            }
            (vec!["add".into(), spec.to_owned()], false)
        }
        "extensions-list" => (words(&["extension", "list", "--json"]), false),
        "extensions-search" => {
            let q = argument.trim();
            let mut list = words(&["extension", "search", "--json"]);
            if !q.is_empty() {
                if !is_safe_arg(q, 128) {
                    return Err("std.project: invalid extension search query.".to_owned());
                }
                list.push(q.to_owned());
            }
            (list, false)
        }
        "extensions-inspect" => {
            let source = extension_source(access, argument)?;
            (vec!["extension".into(), "inspect".into(), "--json".into(), source], false)
        }
        "extensions-install" => {
            let source = extension_source(access, argument)?;
            (vec!["extension".into(), "install".into(), "--yes".into(), "--json".into(), source], false)
        }
        "extensions-update" => {
            let id = argument.trim();
            let mut list = words(&["extension", "update", "--yes", "--json"]);
            if !id.is_empty() {
                if !is_safe_id(id) {
                    return Err(format!("std.project: `{id}` is not an extension id."));
                }
                list.push(id.to_owned());
            }
            (list, false)
        }
        "extensions-enable" | "extensions-disable" | "extensions-remove" => {
            let id = argument.trim();
            if !is_safe_id(id) {
                return Err(format!("std.project: `{id}` is not an extension id."));
            }
            let action = match verb {
                "extensions-enable" => "enable",
                "extensions-disable" => "disable",
                _ => "remove",
            };
            (vec!["extension".into(), action.into(), "--json".into(), id.to_owned()], false)
        }
        _ => return Err(format!("std.project: there is no verb `{verb}`.")),
    }))
}

fn describe(mode: Mode) -> &'static str {
    match mode {
        Mode::New => "create a project",
        Mode::Config => "change a project",
        Mode::Browse => "browse extensions and libraries",
    }
}

/// Answers one verb (see the module's table).
pub fn operate(access: &mut ProjectAccess, verb: &str, argument: &str) -> Result<String, String> {
    let Some((arguments, input)) = invocation(access, verb, argument)? else {
        return Ok(match verb {
            "available" => "true".to_owned(),
            "context" => format!(
                "{{\"mode\":{},\"directory\":{},\"folder\":{},\"name\":{},\"project\":{}}}",
                quote(access.mode.name()),
                quote(&access.directory.to_string_lossy()),
                quote(&access.folder),
                quote(&access.name),
                access.project().is_some()
            ),
            "pick-folder" => {
                if access.mode != Mode::New {
                    return Err("std.project: `pick-folder` is not for a window opened to change a project.".to_owned());
                }
                let default_path = (!argument.trim().is_empty() && argument.len() <= 1024 && !argument.contains('\0'))
                    .then(|| argument.trim().to_owned());
                let options = crate::desktop::OpenOptions {
                    files: false,
                    folders: true,
                    multiple: false,
                    title: Some("Choose project location".to_owned()),
                    button: Some("Select folder".to_owned()),
                    default_path,
                };
                choose(&options).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
            }
            "pick-extension" => {
                let options = crate::desktop::OpenOptions {
                    files: true,
                    folders: false,
                    multiple: false,
                    title: Some("Choose extension package (.frogpkg)".to_owned()),
                    button: Some("Select".to_owned()),
                    default_path: None,
                };
                let chosen = choose(&options).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                if !chosen.is_empty() && chosen.to_ascii_lowercase().ends_with(".frogpkg") && !access.picked.contains(&chosen) {
                    access.picked.push(chosen.clone());
                }
                chosen
            }
            "open-url" => {
                let url = argument.trim();
                let lower = url.to_ascii_lowercase();
                if !lower.starts_with("https://") || crate::external::allowed(url).is_none() {
                    return Err("std.project: only https:// URLs may be opened.".to_owned());
                }
                crate::external::open(url)?;
                "true".to_owned()
            }
            _ => {
                access.close_requested = true;
                "true".to_owned()
            }
        });
    };
    if input && argument.len() > MAX_INPUT {
        return Err(format!("std.project: the input is larger than {MAX_INPUT} bytes."));
    }
    let cwd = if verb == "library-add" { access.project().unwrap_or_else(|| access.directory.clone()) } else { access.directory.clone() };
    let (exit, output, error) = run(access, &cwd, &arguments, if input { Some(argument) } else { None })?;
    if exit == 0 && verb == "create" {
        if let Some(dir) = crate::json::parse(&output)
            .and_then(|json| json.get("directory").and_then(|d| d.str()).map(PathBuf::from))
            .filter(|p| p.is_absolute())
        {
            access.last_created_dir = Some(dir);
        }
    }
    if exit == 0 && (input || matches!(verb, "library-add" | "extensions-install" | "extensions-update" | "extensions-remove" | "extensions-enable" | "extensions-disable")) {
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
fn run(access: &ProjectAccess, cwd: &Path, arguments: &[String], input: Option<&str>) -> Result<(i32, String, String), String> {
    let mut command = Command::new(&access.frog);
    command
        .args(arguments)
        .current_dir(cwd)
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
        assert_eq!(context.get("project").and_then(|m| m.boolean()), Some(false), "a window to create has no project yet");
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

    #[test]
    fn allowlist_validates_extension_ide_and_url_arguments() {
        let (mut new, _) = access("allowlist-new", Mode::New);
        let (mut config, _) = access("allowlist-config", Mode::Config);

        // catalog is Mode::New only.
        assert!(operate(&mut config, "catalog", "").unwrap_err().contains("not for a window"));
        assert!(operate(&mut new, "catalog", "").is_ok());

        // ides and extensions-list run cleanly in either mode.
        assert!(operate(&mut new, "ides", "").is_ok());
        assert!(operate(&mut new, "extensions-list", "").is_ok());

        // Option injection or invalid ids are refused before spawning frog.
        assert!(operate(&mut new, "extensions-search", "--evil").unwrap_err().contains("invalid"));
        assert!(operate(&mut new, "extensions-install", "-f").unwrap_err().contains("registry"));
        assert!(operate(&mut new, "extensions-inspect", "bad\nline").unwrap_err().contains("registry"));
        assert!(operate(&mut new, "extensions-enable", "BadId").unwrap_err().contains("extension id"));
        assert!(operate(&mut new, "extensions-disable", "../etc").unwrap_err().contains("extension id"));
        assert!(operate(&mut new, "extensions-remove", "--force").unwrap_err().contains("extension id"));
        assert!(operate(&mut new, "extensions-update", "Bad").unwrap_err().contains("extension id"));

        // open-ide requires a valid id AND a created project in this session.
        assert!(operate(&mut new, "open-ide", "../cmd").unwrap_err().contains("IDE id"));
        assert!(operate(&mut new, "open-ide", "vscode").unwrap_err().contains("created in this window"));
        assert!(operate(&mut config, "open-ide", "vscode").unwrap_err().contains("not for a window"));

        // open-url refuses everything except safe https:// URLs.
        for bad in ["http://example.com", "file:///C:/Windows/System32/calc.exe", "javascript:alert(1)", "https://user@evil.test", "https://a.test/\"x"] {
            assert!(operate(&mut new, "open-url", bad).unwrap_err().contains("https://"), "{bad}");
        }
    }

    #[test]
    fn library_verbs_are_fixed_invocations_with_validated_names() {
        let dir = folder("library");
        let frog = fake_frog(&dir);
        let args = |access: &ProjectAccess, verb: &str, argument: &str| invocation(access, verb, argument).map(|r| r.map(|(a, _)| a));
        let browse = ProjectAccess::new(&frog, &dir, Mode::Browse, "", "", None).unwrap();
        assert_eq!(args(&browse, "library-search", "").unwrap().unwrap(), ["search", "--json"]);
        assert_eq!(args(&browse, "library-search", "libraries\njson").unwrap().unwrap(), ["search", "--json", "--kind", "libraries", "json"]);
        assert_eq!(args(&browse, "library-search", "json").unwrap().unwrap(), ["search", "--json", "json"]);
        assert!(args(&browse, "library-search", "--evil").is_err(), "an option as the query");
        assert!(args(&browse, "library-search", "extensions\n--evil").is_err());
        assert_eq!(args(&browse, "library-info", "lilyframe.ui").unwrap().unwrap(), ["info", "--json", "lilyframe.ui"]);
        for bad in ["", "-x", "Json", "a b", "a/b", "../x", "x@1", "a\nb"] {
            assert!(args(&browse, "library-info", bad).is_err(), "{bad:?}");
        }
        // Adding needs a project: none for a browser opened outside one, the launcher's for one opened in one.
        assert!(args(&browse, "library-add", "json").unwrap_err().contains("needs a project"));
        let in_project = ProjectAccess::new(&frog, &dir, Mode::Browse, "", "", None).unwrap().with_project_root(Some(&dir)).unwrap();
        assert_eq!(args(&in_project, "library-add", "json@^1.0").unwrap().unwrap(), ["add", "json@^1.0"]);
        for bad in ["--git", "git+https://x/y@v1", "github:u/r@v1", "json@", "json@--x", "Json", "a;b", "a&b"] {
            assert!(args(&in_project, "library-add", bad).is_err(), "{bad:?}");
        }
        let config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", None).unwrap();
        assert_eq!(args(&config, "library-add", "json").unwrap().unwrap(), ["add", "json"]);
        assert!(ProjectAccess::new(&frog, &dir, Mode::Browse, "", "", None).unwrap().with_project_root(Some(Path::new("relative"))).is_err());
    }

    #[test]
    fn an_extension_is_installed_from_the_registry_or_a_file_the_user_chose() {
        let (mut new, _) = access("sources", Mode::New);
        for bad in ["C:\\Users\\me\\x.frogpkg", "/tmp/x.frogpkg", "..\\x.frogpkg", "https://evil.test/x.frogpkg", "git+https://x/y@v1", "-f", "a b"] {
            assert!(operate(&mut new, "extensions-install", bad).unwrap_err().contains("registry"), "{bad}");
            assert!(operate(&mut new, "extensions-inspect", bad).unwrap_err().contains("registry"), "{bad}");
        }
        let chosen = "C:\\Users\\me\\Downloads\\kit.frogpkg".to_owned();
        new.picked.push(chosen.clone());
        assert_eq!(extension_source(&new, &chosen).unwrap(), chosen);
        assert!(extension_source(&new, "C:\\Users\\me\\Downloads\\other.frogpkg").is_err(), "a path nobody chose");
        assert_eq!(extension_source(&new, "frogengine.kit@^1.0").unwrap(), "frogengine.kit@^1.0");
    }
}
