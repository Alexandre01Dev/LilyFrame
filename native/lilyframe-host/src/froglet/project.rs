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
//! | `create` | new | `frog new --from-json --json --base-dir <dir> [folder]`: `<dir>` the launcher's `--project-dir` or a folder chosen in this window's folder dialog, `folder` the launcher's, never the page's | the answers (a JSON object, written back by the host without its `location`, which only chooses `<dir>` among those two folders, any other refused, and without `trustGenerator`) |
//! | `extensions-list` | any | `frog extension list --json` | |
//! | `extensions-search` | any | `frog extension search --json [query]` | query |
//! | `extensions-inspect` | any | `frog extension inspect --json <source>` | source: a registry `owner.name[@range]`, or a `.frogpkg` the user chose in the file dialog |
//! | `extensions-install` | any | `frog extension install --yes --json --expect-integrity <integrity> <source>` | two lines: source, integrity (`sha256:` and 64 lower-case hex digits, the one `inspect` showed); source: a registry release `owner.name@1.2.3` (the exact version), or a `.frogpkg` the user chose in the file dialog |
//! | `extensions-update` | any | `frog extension update --yes --json --expect-integrity <integrity> <id>` | two lines: id, integrity (the one `extensions-update-check` showed); one extension, never all |
//! | `extensions-update-check` | any | `frog extension update --check --json <id>` | id: what the update would bring (read-only) |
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
//!
//! A run is bounded: its input (`MAX_INPUT`), its output (`MAX_OUTPUT`, and the page's budget is charged for its length), its
//! time (`TIMEOUT`: frog and what it started are then stopped), and the time the host waits for the output of a frog that
//! has exited (`READERS_GRACE`: a program frog started, an IDE, may keep holding the pipes). The result file the launcher
//! reads holds `MAX_RESULT` bytes at most.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

/// The largest input given to frog.
pub const MAX_INPUT: usize = 64 << 10;
/// The most of frog's output (and of its errors) kept.
pub const MAX_OUTPUT: usize = 4 << 20;
/// How long one run of frog may take before it is stopped.
pub const TIMEOUT: Duration = Duration::from_secs(120);
/// How long the output of a frog that exited is still waited for: a program it started may hold the pipes open.
pub const READERS_GRACE: Duration = Duration::from_millis(1500);
/// How long a frog that ran out of time has to end by itself (and clean up) before it is killed (Unix; Windows kills its tree).
#[cfg(unix)]
const TERM_GRACE: Duration = Duration::from_secs(2);
/// The most the result file holds, and the most of it one record takes.
pub const MAX_RESULT: u64 = 8 << 20;
const MAX_RECORD: usize = 1 << 20;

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
    /// `new`, `config` or `browse`.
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
    /// The folders the user chose in this window's folder dialog: with the launcher's `directory`, the only `location`
    /// a creation may have.
    picked_folders: Vec<PathBuf>,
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
        // Windows: `frog.exe` only (a file `frog` would be completed to `frog.exe` by CreateProcess, or run as another program).
        let right_extension = if cfg!(windows) { extension.eq_ignore_ascii_case("exe") } else { extension.is_empty() };
        let named_frog = stem.eq_ignore_ascii_case("frog") && right_extension;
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
            picked_folders: Vec::new(),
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

    /// The folder a creation may have as its `location`: the launcher's, or one chosen in this window's folder dialog.
    fn known_folder(&self, text: &str) -> Option<&Path> {
        let wanted = folder_parts(Path::new(text));
        std::iter::once(self.directory.as_path()).chain(self.picked_folders.iter().map(PathBuf::as_path)).find(|known| folder_parts(known) == wanted)
    }
}

/// A folder's components, compared as the system compares folders (Windows: without regard to case).
fn folder_parts(path: &Path) -> Vec<String> {
    path.components()
        .map(|c| {
            let part = c.as_os_str().to_string_lossy().into_owned();
            if cfg!(windows) { part.to_ascii_lowercase() } else { part }
        })
        .collect()
}

/// What `create` runs frog with: the folder the project goes under (`--base-dir`), and the answers as frog reads them.
/// The page's `location` only chooses between the folders the host knows (the launcher's directory, or one the user
/// chose in this window's folder dialog; none or empty: the launcher's), any other is refused; it is not passed on in
/// the answers (frog ignores it), nor is `trustGenerator` (the page cannot trust a generator for the user). The answers
/// are written back by the host, so that what it checked is what frog reads, whatever the page's text repeated or hid.
fn create_plan(access: &ProjectAccess, text: &str) -> Result<(PathBuf, String), String> {
    if text.len() > MAX_INPUT {
        return Err(too_large());
    }
    let Some(crate::json::Json::Object(mut answers)) = crate::json::parse(text) else {
        return Err("std.project: `create` takes the answers as a JSON object.".to_owned());
    };
    let mut base = access.directory.clone();
    match answers.remove("location") {
        None | Some(crate::json::Json::Null) => {}
        Some(crate::json::Json::String(location)) if location.trim().is_empty() => {}
        Some(crate::json::Json::String(location)) => {
            let Some(known) = access.known_folder(location.trim()) else {
                return Err("std.project: the project's location is the launcher's folder or one chosen in the folder dialog.".to_owned());
            };
            base = known.to_path_buf();
        }
        Some(_) => return Err("std.project: the project's location is not a folder.".to_owned()),
    }
    answers.remove("trustGenerator");
    Ok((base, crate::json::stringify(&crate::json::Json::Object(answers))))
}

fn too_large() -> String {
    format!("std.project: the input is larger than {MAX_INPUT} bytes.")
}

/// The two lines of a verb that pins what it acts on: what (a source, an id) and the integrity frog showed for it.
fn pinned(argument: &str) -> Result<(&str, &str), String> {
    match argument.split_once('\n') {
        Some((what, integrity)) if !what.trim().is_empty() && is_integrity(integrity.trim()) => Ok((what.trim(), integrity.trim())),
        _ => Err("std.project: this takes two lines: what to act on, then its integrity (sha256: and 64 lower-case hex digits) as `inspect` showed it.".to_owned()),
    }
}

/// An integrity as frog writes it: `sha256:` and 64 lower-case hexadecimal digits.
fn is_integrity(text: &str) -> bool {
    text.strip_prefix("sha256:").is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// A version that names one release: `1.2.3`, or `1.2.3-beta.1` (no range, no build metadata).
fn is_exact_version(text: &str) -> bool {
    let (core, pre) = match text.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (text, None),
    };
    let numbers = core.split('.').collect::<Vec<_>>();
    text.len() <= 40
        && numbers.len() == 3
        && numbers.iter().all(|n| !n.is_empty() && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit()))
        && pre.is_none_or(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')))
}

/// A dialog answered without a person (`LILYFRAME_DIALOG_ANSWER`, as the page dialogs: tests, headless checks): the first path
/// it lists, or none (empty: cancelled). None when the variable is not set: the system's dialog is shown.
fn scripted_dialog() -> Option<Option<PathBuf>> {
    let answer = std::env::var_os("LILYFRAME_DIALOG_ANSWER")?;
    Some(first_path(&answer))
}

fn first_path(answer: &std::ffi::OsStr) -> Option<PathBuf> {
    std::env::split_paths(answer).find(|p| !p.as_os_str().is_empty())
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

/// What an extension is installed from, once inspected: a registry's release (`owner.name@1.2.3`, the exact version, so
/// that what was inspected is what is installed), or a `.frogpkg` the user chose in this window's dialog.
fn install_source(access: &ProjectAccess, source: &str) -> Result<String, String> {
    if access.picked.iter().any(|p| p == source) {
        return Ok(source.to_owned());
    }
    if let Some((name, version)) = source.split_once('@')
        && name.contains('.')
        && is_package_name(name)
        && is_exact_version(version)
    {
        return Ok(source.to_owned());
    }
    Err("std.project: an extension is installed from the registry (owner.name@1.2.3, the exact version) or from a file chosen in the file dialog.".to_owned())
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
            let (base, _) = create_plan(access, argument)?;
            let mut list = words(&["new", "--from-json", "--json", "--base-dir"]);
            list.push(base.to_string_lossy().into_owned());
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
            let (source, integrity) = pinned(argument)?;
            let source = install_source(access, source)?;
            (vec!["extension".into(), "install".into(), "--yes".into(), "--json".into(), "--expect-integrity".into(), integrity.to_owned(), source], false)
        }
        "extensions-update" => {
            let (id, integrity) = pinned(argument)?;
            if !is_safe_id(id) {
                return Err(format!("std.project: `{id}` is not an extension id."));
            }
            (vec!["extension".into(), "update".into(), "--yes".into(), "--json".into(), "--expect-integrity".into(), integrity.to_owned(), id.to_owned()], false)
        }
        "extensions-update-check" => {
            let id = argument.trim();
            if !is_safe_id(id) {
                return Err(format!("std.project: `{id}` is not an extension id."));
            }
            (vec!["extension".into(), "update".into(), "--check".into(), "--json".into(), id.to_owned()], false)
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

/// The folder the folder dialog opens in: the page's suggestion, when it is a line of text of reasonable size.
fn default_path_of(argument: &str) -> Option<String> {
    (!argument.trim().is_empty() && argument.len() <= 1024 && !argument.contains('\0')).then(|| argument.trim().to_owned())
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
                let default_path = default_path_of(argument);
                let options = crate::desktop::OpenOptions {
                    files: false,
                    folders: true,
                    multiple: false,
                    title: Some("Choose project location".to_owned()),
                    button: Some("Select folder".to_owned()),
                    default_path,
                };
                let chosen = choose(&options);
                if let Some(folder) = chosen.as_ref().filter(|p| p.is_absolute() && !access.picked_folders.contains(p)) {
                    access.picked_folders.push(folder.clone());
                }
                chosen.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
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
                open_in_browser(url)?;
                "true".to_owned()
            }
            _ => {
                access.close_requested = true;
                "true".to_owned()
            }
        });
    };
    if input && argument.len() > MAX_INPUT {
        return Err(too_large());
    }
    let created;
    let argument = if verb == "create" {
        created = create_plan(access, argument)?.1;
        created.as_str()
    } else {
        argument
    };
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

#[cfg(not(test))]
fn open_in_browser(url: &str) -> Result<(), String> {
    crate::external::open(url)
}

#[cfg(test)]
thread_local! {
    /// The addresses `open-url` opened in a test (which opens no browser).
    static OPENED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn open_in_browser(url: &str) -> Result<(), String> {
    OPENED.with(|opened| opened.borrow_mut().push(url.to_owned()));
    Ok(())
}

/// Writes a successful run to the result file the launcher reads when the window closes. The file is bounded
/// (`MAX_RESULT`, `MAX_RECORD` a record): a run that does not fit leaves a short record saying so.
fn record(access: &ProjectAccess, verb: &str, input: &str, output: &str) {
    let Some(path) = &access.result else { return };
    let mut line = format!("{{\"verb\":{},\"input\":{},\"output\":{}}}\n", quote(verb), quote(input), quote(output));
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if line.len() > MAX_RECORD || size + line.len() as u64 > MAX_RESULT {
        line = format!("{{\"verb\":{},\"input\":\"\",\"output\":\"\",\"dropped\":true}}\n", quote(verb));
        if size + line.len() as u64 > MAX_RESULT {
            return;
        }
    }
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path);
    if let Ok(mut file) = file {
        let _ = file.write_all(line.as_bytes());
    }
}

/// What a thread read from one of frog's pipes (at most `MAX_OUTPUT`), and a signal that it reached the end.
struct Reader {
    kept: Arc<Mutex<Vec<u8>>>,
    finished: mpsc::Receiver<()>,
}

impl Reader {
    /// What was read, once the pipe ended or `deadline` passed: a program that holds the pipe open after frog exited is
    /// not waited for (its thread ends with it).
    fn collect(self, deadline: Instant) -> String {
        let _ = self.finished.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        let bytes = std::mem::take(&mut *self.kept.lock().unwrap_or_else(|e| e.into_inner()));
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

fn read_bounded(mut from: impl Read + Send + 'static) -> Reader {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let (done, finished) = mpsc::channel();
    let sink = Arc::clone(&kept);
    std::thread::spawn(move || {
        let mut buffer = [0u8; 16 << 10];
        loop {
            match from.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut kept = sink.lock().unwrap_or_else(|e| e.into_inner());
                    let room = MAX_OUTPUT.saturating_sub(kept.len());
                    kept.extend_from_slice(&buffer[..n.min(room)]);
                }
            }
        }
        let _ = done.send(());
    });
    Reader { kept, finished }
}

#[cfg(unix)]
unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

/// Stops frog and what it started: Unix, its process group (frog leads one), asked to end then killed; Windows, its
/// process tree (`taskkill /T /F`). Then reaps frog.
fn stop_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        const SIGTERM: i32 = 15;
        const SIGKILL: i32 = 9;
        let group = -(child.id() as i32);
        // SAFETY: kill(2) with a process group this host started and has not yet reaped.
        unsafe { kill(group, SIGTERM) };
        let asked = Instant::now();
        while child.try_wait().ok().flatten().is_none() && asked.elapsed() < TERM_GRACE {
            std::thread::sleep(Duration::from_millis(10));
        }
        // SAFETY: as above (a group already gone answers ESRCH).
        unsafe { kill(group, SIGKILL) };
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// How many times a start is asked again when the program is busy.
const BUSY_RETRIES: u32 = 40;

/// `spawn`, asked again (every `pause`, `BUSY_RETRIES` times at most) while the program is busy: a frog being written at
/// that moment, as an update of it does, is busy for an instant.
fn spawn_when_free<T>(mut spawn: impl FnMut() -> std::io::Result<T>, pause: Duration) -> std::io::Result<T> {
    let mut retries = 0;
    loop {
        match spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && retries < BUSY_RETRIES => {
                retries += 1;
                std::thread::sleep(pause);
            }
            other => return other,
        }
    }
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
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // A group of its own: when the run times out, frog and what it started are stopped together.
        command.process_group(0);
    }
    let mut child = spawn_when_free(|| command.spawn(), Duration::from_millis(50)).map_err(|e| format!("std.project: frog did not start: {e}."))?;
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
                stop_tree(&mut child);
                return Err(format!("std.project: frog did not finish in {} seconds.", access.timeout.as_secs()));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(e) => return Err(format!("std.project: frog: {e}.")),
        }
    };
    let deadline = Instant::now() + READERS_GRACE;
    let output = out.collect(deadline);
    let error = err.collect(deadline);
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
            // Prints its arguments, its folder and its input; fails (exit 3) when "failing" is among them.
            let script = "#!/bin/sh\necho \"args:$*\"\necho \"pwd:$(pwd -P)\"\ninput=$(cat)\nprintf '%s\\n' \"$input\"\ncase \"$*$input\" in *failing*) echo oops >&2; exit 3;; esac\n";
            std::fs::write(&path, script).unwrap();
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
            let base = new.directory.display();
            assert!(output.contains(&format!("args:new --from-json --json --base-dir {base} demo")), "{output}");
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
        assert!(operate(&mut new, "extensions-install", "-f").unwrap_err().contains("two lines"));
        assert!(operate(&mut new, "extensions-install", &format!("-f\n{}", sum('a'))).unwrap_err().contains("registry"));
        assert!(operate(&mut new, "extensions-inspect", "bad\nline").unwrap_err().contains("registry"));
        assert!(operate(&mut new, "extensions-enable", "BadId").unwrap_err().contains("extension id"));
        assert!(operate(&mut new, "extensions-disable", "../etc").unwrap_err().contains("extension id"));
        assert!(operate(&mut new, "extensions-remove", "--force").unwrap_err().contains("extension id"));
        assert!(operate(&mut new, "extensions-update", &format!("Bad\n{}", sum('a'))).unwrap_err().contains("extension id"));
        assert!(operate(&mut new, "extensions-update-check", "Bad").unwrap_err().contains("extension id"));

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
            assert!(operate(&mut new, "extensions-install", &format!("{bad}\n{}", sum('a'))).unwrap_err().contains("registry"), "{bad}");
            assert!(operate(&mut new, "extensions-inspect", bad).unwrap_err().contains("registry"), "{bad}");
        }
        let chosen = "C:\\Users\\me\\Downloads\\kit.frogpkg".to_owned();
        new.picked.push(chosen.clone());
        assert_eq!(extension_source(&new, &chosen).unwrap(), chosen);
        assert!(extension_source(&new, "C:\\Users\\me\\Downloads\\other.frogpkg").is_err(), "a path nobody chose");
        assert_eq!(extension_source(&new, "frogengine.kit@^1.0").unwrap(), "frogengine.kit@^1.0");
    }

    fn answer_of(access: &mut ProjectAccess, verb: &str, argument: &str) -> (i64, String, String) {
        let answer = crate::json::parse(&operate(access, verb, argument).unwrap()).unwrap();
        let text = |key: &str| answer.get(key).and_then(|v| v.str()).unwrap().to_owned();
        (answer.get("exit").and_then(|v| v.int()).unwrap(), text("output"), text("error"))
    }

    fn args_of(access: &ProjectAccess, verb: &str, argument: &str) -> Result<Option<(Vec<String>, bool)>, String> {
        invocation(access, verb, argument)
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_owned()).collect()
    }

    /// An integrity of one repeated hexadecimal digit.
    fn sum(digit: char) -> String {
        format!("sha256:{}", digit.to_string().repeat(64))
    }

    #[test]
    fn an_integrity_is_sha256_and_64_lowercase_hex_digits() {
        for good in [sum('a'), sum('0'), sum('f'), format!("sha256:{}", "0123456789abcdef".repeat(4))] {
            assert!(is_integrity(&good), "{good}");
        }
        let (sixty_three, sixty_five) = ("a".repeat(63), "a".repeat(65));
        for bad in [
            String::new(),
            "sha256:".to_owned(),
            sum('A'),
            sum('g'),
            format!("sha256:{sixty_three}"),
            format!("sha256:{sixty_five}"),
            format!("sha256:{sixty_three}g"),
            format!("sha256:{sixty_three}é"),
            format!("sha1:{}", "a".repeat(64)),
            format!("SHA256:{}", "a".repeat(64)),
            format!(" {}", sum('a')),
            format!("{}\n", sum('a')),
            format!("{} ", sum('a')),
            "a".repeat(64),
        ] {
            assert!(!is_integrity(&bad), "{bad:?}");
        }
    }

    #[test]
    fn a_version_names_one_release() {
        let longest = format!("1.2.3-{}", "a".repeat(34));
        for good in ["1.2.3", "0.0.0", "10.20.30", "1.2.3-beta.1", "1.2.3-rc-1", "123456789.1.1", longest.as_str()] {
            assert!(is_exact_version(good), "{good}");
        }
        let too_long = format!("1.2.3-{}", "a".repeat(35));
        for bad in [
            "", "1", "1.2", "1.2.3.4", "1.2.x", "^1.2.3", "~1.2.3", ">=1.0.0", "1.2.3-", "1.2.3+build", "1.2.3 ", " 1.2.3", "1..3", "-1.2.3", "1.2.3-a b",
            "1234567890.1.1", "1.2.3-a_b", "1.2.3-é", "latest", "*", too_long.as_str(),
        ] {
            assert!(!is_exact_version(bad), "{bad:?}");
        }
    }

    #[test]
    fn an_install_names_its_source_and_the_integrity_that_was_inspected() {
        let (mut new, _) = access("install", Mode::New);
        let kit = if cfg!(windows) { "C:\\Users\\me\\kit.frogpkg" } else { "/home/me/kit.frogpkg" };
        new.picked.push(kit.to_owned());
        let argv = |argument: &str| args_of(&new, "extensions-install", argument).map(|r| r.unwrap().0);
        let sum = sum('c');
        let expected = |source: &str| words(&["extension", "install", "--yes", "--json", "--expect-integrity", &sum, source]);
        for source in ["frogengine.kit@1.0.0", "a.b@0.0.1-beta.2", "my-owner.my_kit@10.2.30", kit] {
            assert_eq!(argv(&format!("{source}\n{sum}")).unwrap(), expected(source), "{source}");
            assert_eq!(argv(&format!("  {source} \r\n {sum}\r\n")).unwrap(), expected(source), "{source} with spaces and CRLF");
        }
        for source in [
            "frogengine.kit", "frogengine.kit@^1.0.0", "frogengine.kit@1.0", "frogengine.kit@latest", "frogengine.kit@", "kit@1.0.0", "Frogengine.kit@1.0.0",
            "a.kit@1.0.0@x", "https://x.test/y.frogpkg", "git+https://x/y@1.0.0", "C:\\other.frogpkg", "/home/me/other.frogpkg", "-f", "--yes@1.0.0", "-a.kit@1.0.0", "a b.kit@1.0.0", "",
        ] {
            let why = argv(&format!("{source}\n{sum}")).unwrap_err();
            assert!(why.contains("registry") || why.contains("two lines"), "{source}: {why}");
        }
        for integrity in ["", "sha256:ab", &sum.to_ascii_uppercase(), "md5:abc", &format!("{sum}\nextra"), &sum.replace("sha256:", "")] {
            assert!(argv(&format!("frogengine.kit@1.0.0\n{integrity}")).unwrap_err().contains("two lines"), "{integrity:?}");
        }
        assert!(argv("frogengine.kit@1.0.0").unwrap_err().contains("two lines"), "no integrity");
        assert!(argv(&format!("{sum}\nfrogengine.kit@1.0.0")).is_err(), "the lines the other way round");
        assert!(argv(&format!("\n{sum}")).is_err());
        // Another window's file is not this window's: only what this window's dialog returned.
        let (other, _) = access("install-other", Mode::New);
        let why = args_of(&other, "extensions-install", &format!("{kit}\n{sum}")).unwrap_err();
        assert!(why.contains("registry"), "{why}");
    }

    #[test]
    fn an_update_is_for_one_extension_and_the_integrity_that_was_inspected() {
        let (new, _) = access("update", Mode::New);
        let sum = sum('d');
        let argv = |verb: &str, argument: &str| args_of(&new, verb, argument).map(|r| r.unwrap().0);
        assert_eq!(
            argv("extensions-update", &format!("my-ext\n{sum}")).unwrap(),
            words(&["extension", "update", "--yes", "--json", "--expect-integrity", &sum, "my-ext"])
        );
        for argument in ["", "my-ext", &format!("\n{sum}"), &format!("{sum}\nmy-ext"), &format!("my-ext\n{}", &sum[..70]), &format!("My-Ext\n{sum}"), &format!("../x\n{sum}")] {
            assert!(argv("extensions-update", argument).is_err(), "{argument:?}: no update of every extension, no update without the integrity");
        }
        assert_eq!(argv("extensions-update-check", "my-ext").unwrap(), words(&["extension", "update", "--check", "--json", "my-ext"]));
        for argument in ["", " ", "--all", "my-ext\nx", "My-Ext"] {
            assert!(argv("extensions-update-check", argument).is_err(), "{argument:?}");
        }
    }

    #[test]
    fn a_start_is_asked_again_while_the_program_is_busy_and_only_so_long() {
        let busy = || std::io::Error::from(std::io::ErrorKind::ExecutableFileBusy);
        let mut calls = 0;
        let result = spawn_when_free(
            || {
                calls += 1;
                if calls <= 3 { Err(busy()) } else { Ok(calls) }
            },
            Duration::ZERO,
        );
        assert_eq!(result.unwrap(), 4);
        let mut calls = 0;
        let result: std::io::Result<u32> = spawn_when_free(
            || {
                calls += 1;
                Err(busy())
            },
            Duration::ZERO,
        );
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::ExecutableFileBusy);
        assert_eq!(calls, BUSY_RETRIES + 1, "the first start and the retries");
        let mut calls = 0;
        let result: std::io::Result<u32> = spawn_when_free(
            || {
                calls += 1;
                Err(std::io::Error::from(std::io::ErrorKind::NotFound))
            },
            Duration::ZERO,
        );
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::NotFound);
        assert_eq!(calls, 1, "any other failure is final");
        // The pause is taken between starts.
        let started = Instant::now();
        let mut calls = 0;
        let _ = spawn_when_free(
            || {
                calls += 1;
                if calls <= 2 { Err(busy()) } else { Ok(()) }
            },
            Duration::from_millis(50),
        );
        assert!(started.elapsed() >= Duration::from_millis(100));
    }

    #[test]
    fn a_refusal_says_what_the_window_was_opened_for() {
        let (mut new, _) = access("describe-new", Mode::New);
        let (mut config, _) = access("describe-config", Mode::Config);
        let (mut browse, _) = access("describe-browse", Mode::Browse);
        assert!(operate(&mut new, "settings", "").unwrap_err().ends_with("opened to create a project."));
        assert!(operate(&mut config, "catalog", "").unwrap_err().ends_with("opened to change a project."));
        assert!(operate(&mut browse, "catalog", "").unwrap_err().ends_with("opened to browse extensions and libraries."));
    }

    #[cfg(unix)]
    #[test]
    fn what_frog_says_when_it_refuses_an_ide_is_given_as_it_is() {
        let dir = folder("ide-refused");
        let frog = script_frog(&dir, "echo \"frog config open-ide $3 in a terminal\" >&2\nexit 2");
        let mut new = ProjectAccess::new(&frog, &dir, Mode::New, "", "", None).unwrap();
        new.last_created_dir = Some(dir.clone());
        let (exit, output, error) = answer_of(&mut new, "open-ide", "my-ide");
        assert_eq!((exit, output.as_str(), error.as_str()), (2, "", "frog config open-ide my-ide in a terminal\n"));
    }

    /// A stand-in frog running `body` (a shell script).
    #[cfg(unix)]
    fn script_frog(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("frog");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    static DIALOG: Mutex<()> = Mutex::new(());

    /// Runs `run` with `LILYFRAME_DIALOG_ANSWER` set to `answer` (or not set), one test at a time, then as it was.
    fn answering<T>(answer: Option<&str>, run: impl FnOnce() -> T) -> T {
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                // SAFETY: tests that touch this variable hold DIALOG.
                unsafe {
                    match &self.0 {
                        Some(v) => std::env::set_var("LILYFRAME_DIALOG_ANSWER", v),
                        None => std::env::remove_var("LILYFRAME_DIALOG_ANSWER"),
                    }
                }
            }
        }
        let _guard = DIALOG.lock().unwrap_or_else(|e| e.into_inner());
        let _restore = Restore(std::env::var_os("LILYFRAME_DIALOG_ANSWER"));
        // SAFETY: as above.
        unsafe {
            match answer {
                Some(v) => std::env::set_var("LILYFRAME_DIALOG_ANSWER", v),
                None => std::env::remove_var("LILYFRAME_DIALOG_ANSWER"),
            }
        }
        run()
    }

    #[test]
    fn a_mode_is_one_of_three_names() {
        for (text, mode, name) in [("new", Mode::New, "new"), ("config", Mode::Config, "config"), ("browse", Mode::Browse, "browse")] {
            assert_eq!(Mode::parse(text), Some(mode));
            assert_eq!(mode.name(), name);
        }
        for bad in ["x", "", "New", "new ", "create", "browse\n"] {
            assert_eq!(Mode::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn only_a_frog_with_the_systems_own_extension_may_be_granted() {
        let dir = folder("extension");
        // Windows: a file `frog` (CreateProcess would complete it to frog.exe); elsewhere: `frog.exe`.
        let wrong = dir.join(if cfg!(windows) { "frog" } else { "frog.exe" });
        std::fs::write(&wrong, b"").unwrap();
        assert!(ProjectAccess::new(&wrong, &dir, Mode::New, "", "", None).unwrap_err().contains("only frog"));
        let other = dir.join(if cfg!(windows) { "frog.cmd" } else { "frog.sh" });
        std::fs::write(&other, b"").unwrap();
        assert!(ProjectAccess::new(&other, &dir, Mode::New, "", "", None).unwrap_err().contains("only frog"));
        let right = dir.join(if cfg!(windows) { "FROG.EXE" } else { "frog" });
        std::fs::write(&right, b"").unwrap();
        assert!(ProjectAccess::new(&right, &dir, Mode::New, "", "", None).is_ok());
    }

    #[test]
    fn an_id_is_lowercase_letters_digits_and_dashes_from_a_letter_up_to_64() {
        for good in ["a", "my-ext", "a1", "a-1", "a-", "vscode", &"a".repeat(64)] {
            assert!(is_safe_id(good), "{good:?}");
        }
        for bad in ["", "a_b", "a.b", "a/b", "a\\b", "a b", "1a", "-a", "A", "aB", "a\n", "a\0", "é", "a:b", "a;b", &"a".repeat(65)] {
            assert!(!is_safe_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn extension_and_ide_verbs_refuse_what_is_not_an_id() {
        let (mut new, _) = access("ids", Mode::New);
        new.last_created_dir = Some(new.directory.clone());
        let bad = ["a_b", "a.b", "a/b", "a b", "1a", "-a", "Abc"];
        let long = "a".repeat(65);
        let good = ["a-1", "my-ext", &"a".repeat(64)];
        // (An update names the id on its first line, its integrity on the second.)
        let framed = |verb: &str, id: &str| if verb == "extensions-update" { format!("{id}\n{}", sum('b')) } else { id.to_owned() };
        for verb in ["extensions-enable", "extensions-disable", "extensions-remove", "extensions-update", "extensions-update-check", "open-ide"] {
            for text in bad.iter().copied().chain([long.as_str(), "", "-"]) {
                assert!(args_of(&new, verb, &framed(verb, text)).is_err(), "{verb} {text:?}");
                assert!(args_of(&new, verb, &framed(verb, &format!(" {text} "))).is_err(), "{verb} {text:?} trimmed");
            }
            for text in good {
                assert!(args_of(&new, verb, &framed(verb, text)).is_ok(), "{verb} {text:?}");
                assert!(args_of(&new, verb, &framed(verb, &format!(" {text}\t"))).is_ok(), "{verb} {text:?} trimmed");
            }
        }
    }

    #[test]
    fn each_verb_has_its_fixed_invocation_and_gives_the_page_text_only_where_listed() {
        let dir = folder("vectors");
        let frog = fake_frog(&dir);
        let new = ProjectAccess::new(&frog, &dir, Mode::New, "demo", "", None).unwrap();
        let bare = ProjectAccess::new(&frog, &dir, Mode::New, "", "", None).unwrap();
        let config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", None).unwrap();
        let args = |a: &ProjectAccess, verb: &str, argument: &str| args_of(a, verb, argument).unwrap().unwrap();
        assert_eq!(args(&new, "extensions-enable", "my-ext"), (words(&["extension", "enable", "--json", "my-ext"]), false));
        assert_eq!(args(&new, "extensions-disable", "my-ext"), (words(&["extension", "disable", "--json", "my-ext"]), false));
        assert_eq!(args(&new, "extensions-remove", "my-ext"), (words(&["extension", "remove", "--json", "my-ext"]), false));
        let (one, two) = (sum('1'), sum('2'));
        assert_eq!(
            args(&new, "extensions-update", &format!(" my-ext \n {one} \n")),
            (words(&["extension", "update", "--yes", "--json", "--expect-integrity", &one, "my-ext"]), false)
        );
        assert_eq!(args(&new, "extensions-update-check", " my-ext "), (words(&["extension", "update", "--check", "--json", "my-ext"]), false));
        assert_eq!(args(&new, "extensions-list", ""), (words(&["extension", "list", "--json"]), false));
        assert_eq!(args(&new, "extensions-search", ""), (words(&["extension", "search", "--json"]), false));
        assert_eq!(args(&new, "extensions-search", " kit "), (words(&["extension", "search", "--json", "kit"]), false));
        assert_eq!(args(&new, "extensions-inspect", "a.kit@^1"), (words(&["extension", "inspect", "--json", "a.kit@^1"]), false));
        assert_eq!(
            args(&new, "extensions-install", &format!("a.kit@1.2.3\n{two}")),
            (words(&["extension", "install", "--yes", "--json", "--expect-integrity", &two, "a.kit@1.2.3"]), false)
        );
        assert_eq!(args(&new, "schema", "x"), (words(&["config", "schema"]), false));
        assert_eq!(args(&new, "catalog", ""), (words(&["new", "--catalog", "--json"]), false));
        assert_eq!(args(&new, "ides", ""), (words(&["doctor", "--ides", "--json"]), false));
        assert_eq!(args(&config, "settings", ""), (words(&["config", "list", "--json"]), false));
        assert_eq!(args(&config, "apply", "[]"), (words(&["config", "apply", "--json"]), true));
        let base = dir.to_string_lossy().into_owned();
        assert_eq!(args(&new, "create", "{}"), (words(&["new", "--from-json", "--json", "--base-dir", &base, "demo"]), true));
        assert_eq!(args(&bare, "create", "{}"), (words(&["new", "--from-json", "--json", "--base-dir", &base]), true));
        assert_eq!(args(&config, "library-info", "a.b"), (words(&["info", "--json", "a.b"]), false));
        assert_eq!(args(&config, "library-add", "a.b"), (words(&["add", "a.b"]), false));
        for verb in ["available", "context", "close", "pick-folder", "pick-extension", "open-url"] {
            assert_eq!(args_of(&new, verb, "").unwrap(), None, "{verb} runs nothing");
        }
        assert!(args_of(&new, "extensions-search", "--evil").is_err());
        assert!(args_of(&new, "extensions-search", &"x".repeat(129)).is_err());
        assert!(args_of(&new, "extensions-search", &"x".repeat(128)).is_ok());
        assert!(args_of(&new, "extensions-search", "a\nb").is_err());
        assert!(args_of(&new, "library-search", &"x".repeat(129)).is_err());
        assert!(args_of(&new, "library-search", &"x".repeat(128)).is_ok());
    }

    #[test]
    fn open_ide_runs_frog_in_the_project_created_here() {
        let (mut new, _) = access("open-ide", Mode::New);
        let created = new.directory.join("made");
        new.last_created_dir = Some(created.clone());
        let vector = args_of(&new, "open-ide", " vscode ").unwrap().unwrap();
        assert_eq!(vector, (vec!["config".to_owned(), "open-ide".to_owned(), "vscode".to_owned(), "--root".to_owned(), created.to_string_lossy().into_owned()], false));
        if cfg!(unix) {
            let (exit, output, _) = answer_of(&mut new, "open-ide", "vscode");
            assert_eq!(exit, 0);
            assert!(output.contains(&format!("args:config open-ide vscode --root {}", created.display())), "{output}");
        }
    }

    #[test]
    fn the_location_of_a_creation_is_the_launchers_or_one_the_user_chose() {
        let (mut new, _) = access("location", Mode::New);
        let dir = new.directory.clone();
        let chosen = dir.join("chosen");
        new.picked_folders.push(chosen.clone());
        let reads = |a: &ProjectAccess, text: &str| create_plan(a, text).map(|(_, t)| crate::json::parse(&t).unwrap());
        // The folder the project goes under (`--base-dir`), as the host decided.
        let location = |a: &ProjectAccess, text: &str| create_plan(a, text).map(|(base, _)| Some(base.to_string_lossy().into_owned()));
        let dir_text = dir.to_string_lossy().into_owned();
        let quoted = |p: &str| crate::json::quote(p);

        // No location, or none that says anything: the launcher's folder.
        for none in ["{\"name\":\"demo\"}", "{\"location\":\"\"}", "{\"location\":\"  \"}", "{\"location\":null}"] {
            assert_eq!(location(&new, none).unwrap(), Some(dir_text.clone()), "{none}");
        }
        assert_eq!(reads(&new, "{\"name\":\"demo\"}").unwrap().get("name").and_then(|n| n.str()), Some("demo"));
        // The page's `location` and `trustGenerator` are not passed on to frog, whatever they said.
        let said = format!("{{\"name\":\"demo\",\"location\":{},\"trustGenerator\":true}}", quoted(&dir_text));
        assert_eq!(reads(&new, &said).unwrap(), crate::json::parse("{\"name\":\"demo\"}").unwrap());
        assert_eq!(reads(&new, "{\"trustGenerator\":false,\"a\":[1]}").unwrap(), crate::json::parse("{\"a\":[1]}").unwrap());
        // The launcher's folder, and a folder chosen in the dialog, as the host knows them.
        assert_eq!(location(&new, &format!("{{\"location\":{}}}", quoted(&dir_text))).unwrap(), Some(dir_text.clone()));
        assert_eq!(location(&new, &format!("{{\"location\":{}}}", quoted(&format!(" {dir_text} ")))).unwrap(), Some(dir_text.clone()));
        let chosen_text = chosen.to_string_lossy().into_owned();
        assert_eq!(location(&new, &format!("{{\"location\":{}}}", quoted(&chosen_text))).unwrap(), Some(chosen_text.clone()));
        // Any other: refused.
        let elsewhere = std::env::temp_dir().join("elsewhere").to_string_lossy().into_owned();
        for bad in [elsewhere.as_str(), "/", "C:\\Windows", "..", ".", "relative", "~", "\\\\server\\share"] {
            let why = location(&new, &format!("{{\"location\":{}}}", quoted(bad))).unwrap_err();
            assert!(why.contains("launcher's folder"), "{bad}: {why}");
        }
        let parent_of_launcher = format!("{dir_text}{}..{}{}", std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR, dir.file_name().unwrap().to_string_lossy());
        assert!(location(&new, &format!("{{\"location\":{}}}", quoted(&parent_of_launcher))).is_err(), "a path that goes up and back");
        let inside = dir.join("sub").to_string_lossy().into_owned();
        assert!(location(&new, &format!("{{\"location\":{}}}", quoted(&inside))).is_err(), "a folder inside the launcher's is not the launcher's");
        for odd in ["1", "true", "[]", "{}", "[\"x\"]"] {
            assert!(location(&new, &format!("{{\"location\":{odd}}}")).unwrap_err().contains("not a folder"), "{odd}");
        }
        // What was asked twice reads once: what the host checked is what frog gets.
        let twice = format!("{{\"location\":{},\"location\":{}}}", quoted(&elsewhere), quoted(&dir_text));
        assert_eq!(location(&new, &twice).unwrap(), Some(dir_text.clone()));
        let twice = format!("{{\"location\":{},\"location\":{}}}", quoted(&dir_text), quoted(&elsewhere));
        assert!(location(&new, &twice).is_err());
        for not_an_object in ["", "[]", "\"x\"", "3", "null", "{\"a\":", "{} x"] {
            assert!(create_plan(&new, not_an_object).unwrap_err().contains("JSON object"), "{not_an_object:?}");
        }
        assert!(create_plan(&new, &" ".repeat(MAX_INPUT + 1)).unwrap_err().contains("larger"));
        assert!(create_plan(&new, &format!("{{{}}}", " ".repeat(MAX_INPUT - 2))).is_ok(), "exactly the limit");
        // Windows: folders have no case; elsewhere they do.
        let upper = dir_text.to_ascii_uppercase();
        if upper != dir_text {
            assert_eq!(location(&new, &format!("{{\"location\":{}}}", quoted(&upper))).is_ok(), cfg!(windows));
        }
    }

    #[test]
    fn a_creation_with_a_location_of_the_pages_is_refused_before_frog_runs() {
        let (mut new, result) = access("plan-run", Mode::New);
        let elsewhere = std::env::temp_dir().join("elsewhere").to_string_lossy().into_owned();
        let why = operate(&mut new, "create", &format!("{{\"name\":\"x\",\"location\":{}}}", quote(&elsewhere))).unwrap_err();
        assert!(why.contains("launcher's folder"), "{why}");
        assert!(!result.exists(), "frog ran");
        assert!(operate(&mut new, "create", "not json").unwrap_err().contains("JSON object"));
        if cfg!(unix) {
            let here = new.directory.to_string_lossy().into_owned();
            let (exit, output, _) = answer_of(&mut new, "create", &format!("{{\"location\":{},\"name\":\"x\"}}", quote(&here)));
            assert_eq!(exit, 0);
            assert!(output.contains(&format!("args:new --from-json --json --base-dir {here} demo")), "{output}");
            assert!(output.contains("{\"name\":\"x\"}"), "frog got the answers without the location: {output}");
            assert!(!output.contains("location"), "{output}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_creation_goes_under_the_folder_the_user_chose() {
        let (mut new, _) = access("base-dir", Mode::New);
        let chosen = std::env::temp_dir().join("chosen-for-base");
        let text = chosen.to_string_lossy().into_owned();
        answering(Some(&text), || operate(&mut new, "pick-folder", "").unwrap());
        let (_, output, _) = answer_of(&mut new, "create", &format!("{{\"location\":{}}}", quote(&text)));
        assert!(output.contains(&format!("args:new --from-json --json --base-dir {text} demo")), "{output}");
        let (_, output, _) = answer_of(&mut new, "create", "{\"location\":\"\"}");
        assert!(output.contains(&format!("--base-dir {} demo", new.directory.display())), "{output}");
    }

    #[test]
    fn a_folder_chosen_in_the_dialog_may_be_the_location() {
        let (mut new, _) = access("pick-folder", Mode::New);
        let chosen = std::env::temp_dir().join("chosen-by-the-user");
        let text = chosen.to_string_lossy().into_owned();
        let create = format!("{{\"location\":{}}}", quote(&text));
        assert!(create_plan(&new, &create).is_err(), "before the dialog");
        answering(Some(&text), || assert_eq!(operate(&mut new, "pick-folder", "").unwrap(), text));
        assert_eq!(new.picked_folders, [chosen.clone()]);
        assert_eq!(create_plan(&new, &create).unwrap().0, chosen, "after the dialog");
        answering(Some(&text), || operate(&mut new, "pick-folder", "").unwrap());
        assert_eq!(new.picked_folders.len(), 1, "no duplicate");
        // A cancelled dialog: nothing chosen, nothing remembered.
        answering(Some(""), || assert_eq!(operate(&mut new, "pick-folder", "").unwrap(), ""));
        assert_eq!(new.picked_folders.len(), 1);
        // Another window to change a project has no such dialog.
        let (mut config, _) = access("pick-folder-config", Mode::Config);
        answering(Some(&text), || assert!(operate(&mut config, "pick-folder", "").unwrap_err().contains("not for a window")));
        assert!(config.picked_folders.is_empty());
        let (mut browse, _) = access("pick-folder-browse", Mode::Browse);
        answering(Some(&text), || assert!(operate(&mut browse, "pick-folder", "").unwrap_err().contains("not for a window")));
    }

    #[test]
    fn the_folder_dialog_opens_where_the_page_suggests_within_bounds() {
        assert_eq!(default_path_of(""), None);
        assert_eq!(default_path_of("  \t"), None);
        assert_eq!(default_path_of(" /home/me "), Some("/home/me".to_owned()));
        let long = "x".repeat(1024);
        assert_eq!(default_path_of(&long), Some(long));
        assert_eq!(default_path_of(&"x".repeat(1025)), None);
        assert_eq!(default_path_of("a\0b"), None);
    }

    #[test]
    fn the_scripted_answer_is_the_first_path_that_says_something() {
        let sep = if cfg!(windows) { ';' } else { ':' };
        assert_eq!(first_path(std::ffi::OsStr::new("")), None);
        assert_eq!(first_path(std::ffi::OsStr::new(&format!("{sep}{sep}"))), None);
        let first = if cfg!(windows) { "C:\\one" } else { "/one" };
        let second = if cfg!(windows) { "C:\\two" } else { "/two" };
        assert_eq!(first_path(std::ffi::OsStr::new(&format!("{first}{sep}{second}"))), Some(PathBuf::from(first)));
        assert_eq!(first_path(std::ffi::OsStr::new(&format!("{sep}{second}"))), Some(PathBuf::from(second)));
        assert_eq!(answering(None, scripted_dialog), None, "without the variable the system's dialog is shown");
        assert_eq!(answering(Some(""), scripted_dialog), Some(None), "an empty answer is a cancelled dialog");
        assert_eq!(answering(Some(first), scripted_dialog), Some(Some(PathBuf::from(first))));
        let options = crate::desktop::OpenOptions { files: true, folders: false, multiple: false, title: None, button: None, default_path: None };
        assert_eq!(answering(Some(first), || choose(&options)), Some(PathBuf::from(first)));
        assert_eq!(answering(Some(""), || choose(&options)), None);
    }

    #[test]
    fn only_a_frogpkg_the_user_chose_enters_the_list_of_sources() {
        let (mut browse, _) = access("pick-extension", Mode::Browse);
        let kit = if cfg!(windows) { "C:\\Users\\me\\kit.frogpkg" } else { "/home/me/kit.frogpkg" };
        answering(Some(kit), || assert_eq!(operate(&mut browse, "pick-extension", "").unwrap(), kit));
        assert_eq!(browse.picked, [kit]);
        answering(Some(kit), || operate(&mut browse, "pick-extension", "").unwrap());
        assert_eq!(browse.picked, [kit], "no duplicate");
        let upper = if cfg!(windows) { "C:\\Users\\me\\KIT2.FROGPKG" } else { "/home/me/KIT2.FROGPKG" };
        answering(Some(upper), || operate(&mut browse, "pick-extension", "").unwrap());
        assert_eq!(browse.picked, [kit.to_owned(), upper.to_owned()]);
        for other in ["/home/me/kit.zip", "/home/me/kit.frogpkg.exe", "/home/me/frogpkg", "/home/me/.frogpk"] {
            answering(Some(other), || assert_eq!(operate(&mut browse, "pick-extension", "").unwrap(), other));
        }
        answering(Some(""), || assert_eq!(operate(&mut browse, "pick-extension", "").unwrap(), ""));
        assert_eq!(browse.picked.len(), 2, "only a .frogpkg is remembered");
        // The mode does not matter, and a chosen folder is not a source.
        let (mut new, _) = access("pick-extension-new", Mode::New);
        answering(Some(kit), || operate(&mut new, "pick-extension", "").unwrap());
        assert_eq!(new.picked, [kit]);
        assert!(new.picked_folders.is_empty());
        assert!(extension_source(&new, kit).is_ok());
    }

    #[test]
    fn open_url_opens_an_https_address_and_answers_true() {
        let (mut new, _) = access("open-url", Mode::New);
        assert_eq!(operate(&mut new, "open-url", " https://example.com/a?b=1 ").unwrap(), "true");
        assert_eq!(operate(&mut new, "open-url", "HTTPS://Example.com").unwrap(), "true");
        assert_eq!(OPENED.with(|o| o.borrow().clone()), ["https://example.com/a?b=1", "HTTPS://Example.com"]);
        for bad in ["http://example.com", "mailto:a@b.c", "", "https://"] {
            assert!(operate(&mut new, "open-url", bad).is_err(), "{bad:?}");
        }
        assert_eq!(OPENED.with(|o| o.borrow().len()), 2, "a refused address was not opened");
    }

    #[test]
    fn an_input_of_exactly_the_limit_is_taken_and_one_byte_more_is_not() {
        let (mut config, _) = access("limit", Mode::Config);
        let exact = "x".repeat(MAX_INPUT);
        assert!(operate(&mut config, "apply", &exact).is_ok());
        let over = "x".repeat(MAX_INPUT + 1);
        assert!(operate(&mut config, "apply", &over).unwrap_err().contains("larger"));
        // A verb that gives frog no text is not bound by it: the text is not given.
        assert!(operate(&mut config, "schema", &over).is_ok());
        let (mut new, _) = access("limit-create", Mode::New);
        let big = format!("{{\"name\":\"{}\"}}", "x".repeat(MAX_INPUT));
        assert!(operate(&mut new, "create", &big).unwrap_err().contains("larger"));
    }

    #[cfg(unix)]
    #[test]
    fn a_run_is_recorded_when_it_succeeds_and_only_for_the_verbs_that_change_something() {
        let (mut config, result) = access("record", Mode::Config);
        let lines = |result: &Path| std::fs::read_to_string(result).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
        let install = format!("a.kit@1.2.3\n{}", sum('1'));
        let update = format!("my-ext\n{}", sum('2'));
        for (verb, argument) in [
            ("apply", "{\"a\":1}"),
            ("library-add", "json@^1"),
            ("extensions-install", install.as_str()),
            ("extensions-update", update.as_str()),
            ("extensions-remove", "my-ext"),
            ("extensions-enable", "my-ext"),
            ("extensions-disable", "my-ext"),
        ] {
            let before = lines(&result).len();
            let (exit, _, _) = answer_of(&mut config, verb, argument);
            assert_eq!(exit, 0, "{verb}");
            let after = lines(&result);
            assert_eq!(after.len(), before + 1, "{verb} was not recorded");
            let record = crate::json::parse(after.last().unwrap()).unwrap();
            assert_eq!(record.get("verb").and_then(|v| v.str()), Some(verb));
            assert_eq!(record.get("input").and_then(|v| v.str()), Some(argument));
            assert!(record.get("output").and_then(|v| v.str()).unwrap().contains("args:"), "{verb}");
        }
        let count = lines(&result).len();
        for (verb, argument) in [
            ("schema", ""),
            ("settings", ""),
            ("ides", ""),
            ("extensions-list", ""),
            ("extensions-search", "kit"),
            ("extensions-inspect", "a.kit"),
            ("extensions-update-check", "my-ext"),
            ("library-search", "json"),
            ("library-info", "json"),
        ] {
            assert_eq!(answer_of(&mut config, verb, argument).0, 0, "{verb}");
            assert_eq!(lines(&result).len(), count, "{verb} is recorded: it changes nothing");
        }
        // A run that failed is not a result.
        let failing = format!("a.failing@1.0.0\n{}", sum('1'));
        for (verb, argument) in [("extensions-enable", "failing-ext"), ("extensions-install", failing.as_str()), ("library-add", "failing"), ("apply", "failing")] {
            let (exit, _, error) = answer_of(&mut config, verb, argument);
            assert_eq!(exit, 3, "{verb}");
            assert_eq!(error.trim(), "oops");
            assert_eq!(lines(&result).len(), count, "{verb} failed and was recorded");
        }
        // No result file: nothing to write, nothing refused.
        let dir = folder("record-none");
        let frog = fake_frog(&dir);
        let mut without = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", None).unwrap();
        assert_eq!(answer_of(&mut without, "apply", "[]").0, 0);
    }

    #[test]
    fn the_result_file_is_bounded() {
        let dir = folder("record-bound");
        let result = dir.join("result.jsonl");
        let frog = fake_frog(&dir);
        let access = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", Some(result.clone())).unwrap();
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let line_of = |verb: &str, input: &str, output: &str| format!("{{\"verb\":{},\"input\":{},\"output\":{}}}\n", quote(verb), quote(input), quote(output));

        // A record that fits exactly the room left is written; one byte more leaves the short record instead.
        let output = "x".repeat(100);
        let line = line_of("apply", "", &output);
        let marker = "{\"verb\":\"apply\",\"input\":\"\",\"output\":\"\",\"dropped\":true}\n";
        let sized = |n: u64| std::fs::File::create(&result).unwrap().set_len(n).unwrap();
        sized(MAX_RESULT - line.len() as u64);
        record(&access, "apply", "", &output);
        assert_eq!(size(&result), MAX_RESULT);
        sized(MAX_RESULT - line.len() as u64 + 1);
        record(&access, "apply", "", &output);
        assert_eq!(size(&result), MAX_RESULT - line.len() as u64 + 1 + marker.len() as u64, "the marker took the place of the record");
        assert!(std::fs::read(&result).unwrap().ends_with(marker.as_bytes()));
        // Not even the marker fits: nothing is written.
        sized(MAX_RESULT - marker.len() as u64 + 1);
        record(&access, "apply", "", &output);
        assert_eq!(size(&result), MAX_RESULT - marker.len() as u64 + 1);
        sized(MAX_RESULT - marker.len() as u64);
        record(&access, "apply", "", &output);
        assert_eq!(size(&result), MAX_RESULT);

        // One record is at most MAX_RECORD bytes.
        let _ = std::fs::remove_file(&result);
        let room = MAX_RECORD - line_of("apply", "", "").len();
        record(&access, "apply", "", &"x".repeat(room));
        assert_eq!(size(&result), MAX_RECORD as u64);
        let _ = std::fs::remove_file(&result);
        record(&access, "apply", "", &"x".repeat(room + 1));
        assert_eq!(std::fs::read_to_string(&result).unwrap(), marker);
    }

    #[cfg(unix)]
    #[test]
    fn library_add_runs_in_the_project_and_the_other_verbs_in_the_launchers_folder() {
        let dir = folder("cwd");
        let project = folder("cwd-project");
        let made = folder("cwd-made");
        let frog = fake_frog(&dir);
        let pwd = |access: &mut ProjectAccess, verb: &str, argument: &str| {
            let (exit, output, _) = answer_of(access, verb, argument);
            assert_eq!(exit, 0, "{verb}");
            output.lines().find_map(|l| l.strip_prefix("pwd:")).unwrap().to_owned()
        };
        let canonical = |p: &Path| std::fs::canonicalize(p).unwrap().to_string_lossy().into_owned();
        // A window to change a project: its own folder is the project.
        let mut config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", None).unwrap().with_project_root(Some(&project)).unwrap();
        assert_eq!(pwd(&mut config, "library-add", "json"), canonical(&dir));
        // A browser or a creator opened in a project: the one the launcher found.
        let mut browse = ProjectAccess::new(&frog, &dir, Mode::Browse, "", "", None).unwrap().with_project_root(Some(&project)).unwrap();
        assert_eq!(pwd(&mut browse, "library-add", "json"), canonical(&project));
        assert_eq!(pwd(&mut browse, "schema", ""), canonical(&dir), "any other verb: the launcher's folder");
        assert_eq!(pwd(&mut browse, "library-info", "json"), canonical(&dir));
        // Else the one created here.
        let mut new = ProjectAccess::new(&frog, &dir, Mode::New, "", "", None).unwrap();
        assert!(operate(&mut new, "library-add", "json").unwrap_err().contains("needs a project"));
        new.last_created_dir = Some(made.clone());
        assert_eq!(pwd(&mut new, "library-add", "json"), canonical(&made));
        assert_eq!(pwd(&mut new, "schema", ""), canonical(&dir));
        let mut both = ProjectAccess::new(&frog, &dir, Mode::New, "", "", None).unwrap().with_project_root(Some(&project)).unwrap();
        both.last_created_dir = Some(made.clone());
        assert_eq!(pwd(&mut both, "library-add", "json"), canonical(&project), "the launcher's project first");
    }

    #[test]
    fn a_project_root_is_an_absolute_existing_folder() {
        let dir = folder("root");
        let frog = fake_frog(&dir);
        let file = dir.join("a-file");
        std::fs::write(&file, b"x").unwrap();
        let fresh = || ProjectAccess::new(&frog, &dir, Mode::Browse, "", "", None).unwrap();
        assert!(fresh().with_project_root(Some(&file)).unwrap_err().contains("not a folder"), "an absolute file");
        assert!(fresh().with_project_root(Some(Path::new("."))).unwrap_err().contains("not a folder"), "a relative folder that exists");
        assert!(fresh().with_project_root(Some(&dir.join("nowhere"))).is_err());
        assert!(fresh().with_project_root(None).unwrap().project_root.is_none());
        assert_eq!(fresh().with_project_root(Some(&dir)).unwrap().project_root, Some(dir.clone()));
    }

    #[cfg(unix)]
    #[test]
    fn a_creation_is_remembered_only_when_it_succeeded_with_an_absolute_folder() {
        let dir = folder("created");
        let made = dir.join("made");
        let run = |body: &str| {
            let frog = script_frog(&dir, body);
            let mut new = ProjectAccess::new(&frog, &dir, Mode::New, "demo", "", None).unwrap();
            let answer = operate(&mut new, "create", "{}");
            (new, answer)
        };
        let (mut new, answer) = run(&format!("printf '{{\"directory\":\"{}\"}}'", made.display()));
        assert!(answer.is_ok());
        assert_eq!(new.last_created_dir, Some(made.clone()));
        assert!(new.project().is_some());
        let context = crate::json::parse(&operate(&mut new, "context", "").unwrap()).unwrap();
        assert_eq!(context.get("project").and_then(|p| p.boolean()), Some(true));
        let (new, _) = run(&format!("printf '{{\"directory\":\"{}\"}}'; exit 2", made.display()));
        assert_eq!(new.last_created_dir, None, "frog failed");
        assert!(new.project().is_none());
        let (new, _) = run("printf '{\"directory\":\"relative/made\"}'");
        assert_eq!(new.last_created_dir, None, "a relative folder");
        for output in ["not json", "{}", "{\"directory\":3}", "[]"] {
            let (new, _) = run(&format!("printf '%s' '{output}'"));
            assert_eq!(new.last_created_dir, None, "{output}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_frog_that_does_not_finish_is_stopped_with_what_it_started() {
        let dir = folder("timeout");
        let pids = dir.join("sleeper.pid");
        let staging = dir.join(".staging-test");
        let frog = script_frog(
            &dir,
            &format!(
                "mkdir -p '{s}'\ntrap 'rmdir \"{s}\"; exit 143' TERM\nsleep 30 &\necho $! > '{p}'\nwait $!",
                s = staging.display(),
                p = pids.display()
            ),
        );
        let mut config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", None).unwrap();
        config.timeout = Duration::from_secs(1);
        let started = Instant::now();
        let why = operate(&mut config, "schema", "").unwrap_err();
        assert!(why.contains("did not finish in 1 seconds"), "{why}");
        assert!(started.elapsed() >= Duration::from_secs(1) && started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
        assert!(!staging.exists(), "frog was asked to end first, and cleaned up");
        let pid = std::fs::read_to_string(&pids).unwrap().trim().to_owned();
        let state = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        assert!(state.is_empty() || state.contains(") Z"), "the program frog started is still running: {state}");
    }

    #[cfg(unix)]
    #[test]
    fn a_frog_that_ignores_the_request_to_end_is_killed() {
        use std::io::BufRead;
        use std::os::unix::process::{CommandExt, ExitStatusExt};
        let dir = folder("timeout-stubborn");
        let frog = script_frog(&dir, "trap '' TERM\necho ready\nwhile true; do sleep 1; done");
        let mut child = spawn_when_free(|| Command::new(&frog).stdout(Stdio::piped()).process_group(0).spawn(), Duration::from_millis(50)).unwrap();
        // (Its own word that it ignores the request from now on: given 200 ms to be ready, it was not on a busy machine, and
        // ended at once.)
        let mut said = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut said).unwrap();
        assert_eq!(said, "ready\n");
        let asked = Instant::now();
        stop_tree(&mut child);
        assert!(asked.elapsed() >= TERM_GRACE && asked.elapsed() < TERM_GRACE + Duration::from_secs(8), "{:?}", asked.elapsed());
        assert_eq!(child.wait().unwrap().signal(), Some(9), "killed");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_frog_started_that_keeps_the_pipes_does_not_hold_the_window() {
        let dir = folder("grandchild");
        let frog = script_frog(&dir, "echo \"args:$*\"\nsleep 6 &\nexit 0");
        let mut config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", None).unwrap();
        let started = Instant::now();
        let (exit, output, _) = answer_of(&mut config, "schema", "");
        let took = started.elapsed();
        assert_eq!(exit, 0);
        assert!(output.contains("args:config schema"), "{output}");
        assert!(took >= READERS_GRACE - Duration::from_millis(100), "the output was not waited for: {took:?}");
        assert!(took < Duration::from_secs(5), "frog exited, yet the host waited for what it started: {took:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_frog_ended_by_a_signal_answers_exit_minus_one_and_records_nothing() {
        let dir = folder("signal");
        let result = dir.join("result.jsonl");
        let frog = script_frog(&dir, "kill -9 $$");
        let mut config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", Some(result.clone())).unwrap();
        assert_eq!(answer_of(&mut config, "apply", "[]").0, -1);
        assert!(!result.exists());
        let frog = script_frog(&dir, "exit 7");
        let mut config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", Some(result.clone())).unwrap();
        assert_eq!(answer_of(&mut config, "apply", "[]").0, 7);
        assert!(!result.exists());
        let frog = script_frog(&dir, "echo done");
        let mut config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", Some(result.clone())).unwrap();
        assert_eq!(answer_of(&mut config, "apply", "[]").0, 0);
        assert!(result.exists());
    }

    #[cfg(unix)]
    #[test]
    fn what_frog_prints_is_kept_up_to_the_bound() {
        let dir = folder("bound");
        let frog = script_frog(&dir, "head -c 5000000 /dev/zero | tr '\\0' x\nhead -c 5000000 /dev/zero | tr '\\0' y >&2");
        let mut config = ProjectAccess::new(&frog, &dir, Mode::Config, "", "", None).unwrap();
        let (exit, output, error) = answer_of(&mut config, "schema", "");
        assert_eq!(exit, 0);
        assert_eq!((output.len(), error.len()), (MAX_OUTPUT, MAX_OUTPUT));
        assert!(output.bytes().all(|b| b == b'x') && error.bytes().all(|b| b == b'y'));
    }
}
