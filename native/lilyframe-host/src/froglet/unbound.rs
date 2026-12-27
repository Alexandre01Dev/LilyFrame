//! std.unbound's host: Scalpel (a native Froglet app in FrogLight, no Node backend of its own) starts an Electron app's
//! code on unbound-electron, as `native/unbound-electron/tools/scalpel-unbound.cjs` does for scalpel's Node window.
//! Refused unless the host granted `unbound` (FrogLight's `--app --grant unbound` with `--unbound-launcher`, never
//! inferred from the page or a manifest).
//!
//! The page library asks with operation 192 of its host function (`froglet/dom.rs`): `text` the verb, `text2` its
//! argument, the answer text:
//!
//! | Verb | Argument | Answer |
//! |---|---|---|
//! | `available` | | `true` |
//! | `probe` | the app's bundle (the folder holding its executable, with `resources/app.asar` or `resources/app`; a macOS `.app` with `Contents/Resources/…`) | `{kind: "asar"\|"folder", path, resources, files, bytes, runtime}` or `{problem}`; `runtime` is what runs its main process (`unbound_runtime.rs`) |
//! | `start` | `{id, bundle, settings: {args, env} \| null, vscode, install, reviewed}` (`reviewed`: exact result of the confirmed probe, `install`: fetch the official Electron the probe's `runtime.install` names first) | `{"ok":true}` at once; the work runs on a thread of its own |
//! | `poll` | | the events queued since the last poll, oldest first (at most `MAX_POLL_LINES` lines of log): `unbound-started {id, pid, dir, home}`, `unbound-log {id, lines}`, `unbound-exit {id, code, signal, stopped}`, `unbound-failed {id, message}` |
//! | `stop` | the run's id | `ok`: its tree ended, its scratch folder removed once it has exited |
//!
//! A run never touches the app or its data (as scalpel-unbound.cjs says at its top): its code is read from the bundle
//! (an `app.asar` unpacked into `<scratch>/resources/app.asar`, a folder named as the archive; the bundle's other
//! resources made reachable beside it: a link, a directory junction or a hard link on Windows, a copy when none can be
//! made), it gets a home folder of its own, it runs as a packaged app, its heaps written to `<scratch>/heaps`. It is a
//! process tree of its own (Windows: a job object, killed with it when FrogLight ends; elsewhere a process group):
//! stopping it ends the main process, its FrogLight windows and anything they started, then the scratch folder is
//! deleted. Every run is stopped and cleaned when FrogLight exits (`stop_all`, and the access's drop).
//!
//! The host runs only the launcher it was given (an absolute path to unbound-electron's `bin/unbound-electron.js`),
//! with the one Node it was given (or the `node` found on PATH when the access was made), no shell. The grant restricts
//! this bridge only: the app's code runs with the user's rights, as scalpel's Node window ran it.

use crate::json::{self, Json};
use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const MIB: u64 = 1 << 20;
/// What the space left must keep after the unpacking (scalpel-unbound.cjs's SPARE): the app, its new profile and the
/// machine have to fit.
pub const SPARE: u64 = 512 * MIB;
/// The most lines of log one poll gives: the rest waits for the next.
pub const MAX_POLL_LINES: usize = 500;
/// The most lines of log kept waiting for a poll: past it, a run's lines are counted, not kept, and the count said.
pub const MAX_QUEUED_LINES: usize = 20_000;
/// The longest line of log kept (bytes): a longer one is cut.
pub const MAX_LINE: usize = 8 << 10;
/// The largest `start` request.
pub const MAX_REQUEST: usize = 64 << 10;
/// The largest asar header read.
const MAX_HEADER: u32 = 256 << 20;
/// (Unix) How long a run asked to end has before its group is killed (scalpel-unbound.cjs: 3 s).
#[cfg(unix)]
const TERM_GRACE: Duration = Duration::from_secs(3);
/// How long the output of a run that exited is still waited for (a program it left behind may hold the pipes).
const READERS_GRACE: Duration = Duration::from_secs(2);

/// The variables of FrogLight's own environment a run never inherits (scalpel-unbound.cjs's runEnv): they belong to
/// the process starting it, or the run sets its own.
const NOT_INHERITED: [&str; 12] = [
    "UNBOUND_ELECTRON_EXE",
    "UNBOUND_ELECTRON_ASAR_SCRATCH",
    "UNBOUND_ELECTRON_QUIET",
    "UNBOUND_ELECTRON_MAIN",
    "UNBOUND_ELECTRON_SITE",
    "UNBOUND_ELECTRON_JS_FLAGS_SET",
    "UNBOUND_ELECTRON_HEAP_STATS",
    "FROGLIGHT_STATS",
    "SCALPEL_WINDOW_TEST",
    "ELECTRON_RUN_AS_NODE",
    "UNBOUND_ELECTRON_USER_AGENT",
    "LILYFRAME_USER_AGENT",
];

/// What a run of VS Code is given in its fresh user data (scalpel-unbound.cjs's VSCODE_SETTINGS): it neither updates
/// itself nor its extensions, nor sends telemetry, nor fetches experiments.
const VSCODE_SETTINGS: &str = "{\n  \"update.mode\": \"none\",\n  \"update.showReleaseNotes\": false,\n  \"telemetry.telemetryLevel\": \"off\",\n  \"extensions.autoUpdate\": false,\n  \"extensions.autoCheckUpdates\": false,\n  \"workbench.enableExperiments\": false,\n  \"workbench.settings.enableNaturalLanguageSearch\": false\n}\n";

fn quote(text: &str) -> String {
    json::quote(text)
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The last two parts of a path, as scalpel-unbound.cjs's shortPath says them.
fn short_path(path: &Path) -> String {
    let parts: Vec<String> = path.components().filter_map(|c| match c {
        std::path::Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
        _ => None,
    }).collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

fn mb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / MIB as f64)
}

// ---- asar archives ----

/// An asar archive's header: its tree of entries, and where the files' bytes start. The archive opens with two
/// Chromium pickles: one holding the header's size, then the header, a pickle holding the JSON string of the tree.
pub fn read_asar(file: &Path) -> Result<(Json, u64), String> {
    let mut f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", short_path(file)))?;
    let mut head = [0u8; 16];
    f.read_exact(&mut head).map_err(|_| format!("{} is not an asar archive (too short)", short_path(file)))?;
    let word = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let header_size = word(4);
    let json_size = word(12);
    if word(0) != 4 || u64::from(json_size) + 8 > u64::from(header_size) || json_size > MAX_HEADER {
        return Err(format!("{} is not an asar archive", short_path(file)));
    }
    let mut text = vec![0u8; json_size as usize];
    f.read_exact(&mut text).map_err(|_| format!("{}: its header is cut short", short_path(file)))?;
    let text = String::from_utf8(text).map_err(|_| format!("{}: its header is not UTF-8", short_path(file)))?;
    let header = json::parse(&text).ok_or_else(|| format!("{}: its header is not JSON", short_path(file)))?;
    Ok((header, 8 + u64::from(header_size)))
}

/// One entry of an archive's tree.
#[derive(Debug, Clone, PartialEq)]
pub enum AsarEntry {
    Dir { path: String },
    Link { path: String, link: String },
    File { path: String, size: u64, offset: u64, unpacked: bool, executable: bool },
}

impl AsarEntry {
    fn path(&self) -> &str {
        match self {
            AsarEntry::Dir { path } | AsarEntry::Link { path, .. } | AsarEntry::File { path, .. } => path,
        }
    }
}

/// A number of the header: asar writes offsets as strings (they may pass 2^53), sizes as numbers.
fn number(value: Option<&Json>) -> u64 {
    match value {
        Some(Json::Number(n)) if *n >= 0.0 => *n as u64,
        Some(Json::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

/// The entries of an archive's tree, parents first. A name that could step out of the folder it is unpacked to
/// (`..`, a slash, empty; a colon on Windows, an alternate stream) is refused.
pub fn asar_entries(header: &Json) -> Result<Vec<AsarEntry>, String> {
    fn walk(node: &Json, under: &str, out: &mut Vec<AsarEntry>, depth: u32) -> Result<(), String> {
        if depth > 256 {
            return Err("the archive nests its folders too deep: refused".to_owned());
        }
        let Some(Json::Object(files)) = node.get("files") else { return Ok(()) };
        for (name, entry) in files {
            let at = if under.is_empty() { name.clone() } else { format!("{under}/{name}") };
            let bad = name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) || (cfg!(windows) && name.contains(':'));
            if bad {
                return Err(format!("the archive names an entry {}: refused", quote(&at)));
            }
            if entry.get("files").is_some() {
                out.push(AsarEntry::Dir { path: at.clone() });
                walk(entry, &at, out, depth + 1)?;
            } else if let Some(link) = entry.get("link").and_then(Json::str) {
                out.push(AsarEntry::Link { path: at, link: link.to_owned() });
            } else {
                out.push(AsarEntry::File {
                    path: at,
                    size: number(entry.get("size")),
                    offset: number(entry.get("offset")),
                    unpacked: entry.get("unpacked").and_then(Json::boolean).unwrap_or(false),
                    executable: entry.get("executable").and_then(Json::boolean).unwrap_or(false),
                });
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(header, "", &mut out, 0)?;
    Ok(out)
}

/// How many files an archive holds and their bytes, unpacked ones included.
pub fn asar_size(entries: &[AsarEntry]) -> (u64, u64) {
    entries.iter().fold((0, 0), |(files, bytes), e| match e {
        AsarEntry::File { size, .. } => (files + 1, bytes + size),
        _ => (files, bytes),
    })
}

/// `relative` (an archive's path, `/` between its parts) under `root`, refused when it would step out of it.
fn inside(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut at = root.to_path_buf();
    for part in relative.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".") {
        if part == ".." {
            if at == root || !at.pop() || !at.starts_with(root) {
                return Err(format!("the archive points {} out of its folder: refused", quote(relative)));
            }
        } else if part.contains(['\0']) || (cfg!(windows) && part.contains(':')) {
            return Err(format!("the archive names {}: refused", quote(relative)));
        } else {
            at.push(part);
        }
    }
    Ok(at)
}

// Some macOS bundles keep the multi-platform ASAR index after pruning optional native packages on disk.
// Only the known files of a different target may be absent, never arbitrary files under node_modules.
fn foreign_macos_prebuild(path: &str, arch: &str) -> bool {
    let active = match arch {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => return false,
    };
    let (koffi, rest) = if let Some(rest) = path.strip_prefix("node_modules/@koromix/koffi-") {
        (true, rest)
    } else if let Some(rest) = path.strip_prefix("node_modules/node-pty/prebuilds/") {
        (false, rest)
    } else {
        return false;
    };
    let Some((target, file)) = rest.split_once('/') else { return false };
    let Some((os, cpu)) = target.split_once('-') else { return false };
    if !matches!(cpu, "arm64" | "x64") || (os == "darwin" && cpu == active) {
        return false;
    }
    match (koffi, os) {
        (true, "darwin" | "linux") => {
            matches!(file, "index.js" | "package.json")
                || file == format!("{os}_{cpu}/koffi.node")
                || (os == "linux" && file == format!("musl_{cpu}/koffi.node"))
        }
        (false, "darwin") => matches!(file, "pty.node" | "spawn-helper"),
        (false, "win32") => matches!(file, "pty.node" | "conpty.node" | "conpty_console_list.node"),
        _ => false,
    }
}

// Inspect the source before copying. A dangling symlink or an error at the destination is never a pruned file.
fn pruned_macos_source(root: &Path, path: &str) -> std::io::Result<bool> {
    let mut at = root.to_path_buf();
    let mut parts = path.split('/').peekable();
    loop {
        let last = parts.peek().is_none();
        match std::fs::symlink_metadata(&at) {
            Ok(meta) if (last && meta.is_file()) || (!last && meta.is_dir()) => {}
            Ok(_) => return Err(std::io::Error::other("refused link or unexpected file type in unpacked source")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && at != root && foreign_macos_prebuild(path, std::env::consts::ARCH) => {
                return Ok(true);
            }
            Err(e) => return Err(e),
        }
        let Some(part) = parts.next() else { return Ok(false) };
        if matches!(part, "" | "." | "..") || part.contains('\\') {
            return Err(std::io::Error::other("refused invalid unpacked path"));
        }
        at.push(part);
    }
}

/// An archive unpacked into `dest` (made if missing): its folders, its files (an unpacked one copied from the
/// `<archive>.unpacked` folder beside it), its links (only to a place inside `dest`: a link, a junction or a hard link,
/// a copy when none can be made), the executable ones made executable. `stopped` is asked between files: the
/// unpacking ends early (Err) when it says so. Returns (files, bytes).
pub fn extract_asar(file: &Path, dest: &Path, stopped: &dyn Fn() -> bool) -> Result<(u64, u64), String> {
    let (header, base) = read_asar(file)?;
    let entries = asar_entries(&header)?;
    std::fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let root = dest.to_path_buf();
    let mut archive = std::fs::File::open(file).map_err(|e| format!("{}: {e}", short_path(file)))?;
    let unpacked_dir = PathBuf::from(format!("{}.unpacked", file.display()));
    let (mut files, mut bytes) = (0u64, 0u64);
    let mut links = Vec::new();
    for entry in &entries {
        if stopped() {
            return Err("stopped".to_owned());
        }
        let to = inside(&root, entry.path())?;
        match entry {
            AsarEntry::Dir { .. } => std::fs::create_dir_all(&to).map_err(|e| format!("{}: {e}", entry.path()))?,
            AsarEntry::Link { link, .. } => links.push((to, link.clone())),
            AsarEntry::File { path, size, offset, unpacked, executable } => {
                if let Some(parent) = to.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| format!("{path}: {e}"))?;
                }
                let written = if *unpacked {
                    let from = inside(&unpacked_dir, path)?;
                    if cfg!(target_os = "macos") && pruned_macos_source(&unpacked_dir, path).map_err(|e| format!("{path} (unpacked): {e}"))? {
                        continue;
                    }
                    std::fs::copy(&from, &to).map_err(|e| format!("{path} (unpacked): {e}"))?
                } else {
                    archive.seek(SeekFrom::Start(base + offset)).map_err(|e| format!("{path}: {e}"))?;
                    let mut out = std::fs::File::create(&to).map_err(|e| format!("{path}: {e}"))?;
                    let copied = std::io::copy(&mut (&mut archive).take(*size), &mut out).map_err(|e| format!("{path}: {e}"))?;
                    if copied < *size {
                        return Err(format!("{path}: the archive is cut short"));
                    }
                    out.flush().map_err(|e| format!("{path}: {e}"))?;
                    copied
                };
                if *executable {
                    make_executable(&to);
                }
                files += 1;
                bytes += written;
            }
        }
    }
    // (The links once every file is there: one may point to an entry that comes after it. asar writes a link's target
    // relative to the archive's top, as scalpel-unbound.cjs reads it.)
    for (to, link) in links {
        let target = inside(&root, &link)?;
        if let Some(dir) = to.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        reach(&target, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    Ok((files, bytes))
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o111);
        let _ = std::fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn make_executable(_: &Path) {}

/// `at` made to reach `target`: a symbolic link where the system lets one be made; on Windows a directory junction
/// for a folder, a hard link for a file; a copy when none of these can be made.
pub fn reach(target: &Path, at: &Path) -> std::io::Result<()> {
    let is_dir = std::fs::metadata(target).map(|m| m.is_dir()).unwrap_or(false);
    #[cfg(unix)]
    {
        let _ = is_dir;
        std::os::unix::fs::symlink(target, at)
    }
    #[cfg(windows)]
    {
        if is_dir {
            if win::junction(target, at).is_ok() {
                return Ok(());
            }
            let _ = std::fs::remove_dir(at);
            copy_tree(target, at)
        } else {
            if std::fs::hard_link(target, at).is_ok() {
                return Ok(());
            }
            std::fs::copy(target, at).map(|_| ())
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        if is_dir { copy_tree(target, at) } else { std::fs::copy(target, at).map(|_| ()) }
    }
}

/// The folders of a Windows profile the shell hands out as known folders, made in a run's scratch home.
#[cfg(windows)]
const WINDOWS_PROFILE_FOLDERS: &[&str] = &[
    "Desktop",
    "Documents",
    "Downloads",
    "Music",
    "Pictures",
    "Videos",
    "Favorites",
    "Links",
    "Saved Games",
    "Contacts",
    "Searches",
    r"AppData\LocalLow",
    r"AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup",
    r"AppData\Roaming\Microsoft\Windows\Recent",
    r"AppData\Roaming\Microsoft\Windows\SendTo",
    r"AppData\Roaming\Microsoft\Windows\Templates",
    r"AppData\Local\Temp",
];

#[cfg_attr(unix, allow(dead_code))]
/// `from` made again at `to`: its folders new ones, its files hard links (a copy where none can be made).
fn link_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    let meta = std::fs::metadata(from)?;
    if !meta.is_dir() {
        // (A small file may be written in place, a database or a state: a copy keeps the app's own untouched.)
        if meta.len() < (1 << 20) {
            return std::fs::copy(from, to).map(|_| ());
        }
        return std::fs::hard_link(from, to).or_else(|_| std::fs::copy(from, to).map(|_| ()));
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        link_tree(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

/// `from`'s files laid over the folder `to`, each one replacing the file of its name (unlinked first: a file there may
/// be a hard link to the app's own, which must stay as it is).
fn overlay_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if !std::fs::metadata(from)?.is_dir() {
        if std::fs::symlink_metadata(to).is_ok() {
            std::fs::remove_file(to)?;
        }
        return link_tree(from, to);
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        overlay_tree(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

/// A folder copied with all it holds (links followed).
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if std::fs::metadata(entry.path())?.is_dir() {
            copy_tree(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}

// ---- an app's code ----

/// The bytes free where the scratch folders go (the system's temporary folder); u64::MAX when it cannot be said.
pub fn free_bytes(dir: &Path) -> u64 {
    #[cfg(windows)]
    {
        win::free_bytes(dir).unwrap_or(u64::MAX)
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else { return u64::MAX };
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: statvfs(3) with a NUL-terminated path and a zeroed struct of the right type.
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            return u64::MAX;
        }
        (s.f_bavail as u64).saturating_mul(s.f_frsize as u64)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = dir;
        u64::MAX
    }
}

/// Where a bundle's app is and what starting it takes (scalpel-unbound.cjs's probe).
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub asar: bool,
    /// The archive, or the app's folder.
    pub path: PathBuf,
    /// The folder holding it (the app's `resources`).
    pub resources: PathBuf,
    /// The archive's files (None for a folder) and their bytes (0 for a folder).
    pub files: Option<u64>,
    pub bytes: u64,
}

impl Source {
    /// `{kind, path, resources, files, bytes}`.
    pub fn to_json(&self) -> String {
        format!(
            "{{\"kind\":{},\"path\":{},\"resources\":{},\"files\":{},\"bytes\":{}}}",
            quote(if self.asar { "asar" } else { "folder" }),
            quote(&shown(&self.path)),
            quote(&shown(&self.resources)),
            self.files.map_or("null".to_owned(), |f| f.to_string()),
            self.bytes
        )
    }
}

/// The app of `bundle` (the folder holding its executable, with `resources/app.asar` or `resources/app`; a macOS
/// bundle's `Contents/Resources`), and whether it can start with `free` bytes free: Err says why not (no app, no
/// package.json at the archive's top, not enough space for its unpacking).
pub fn probe(bundle: &Path, free: u64) -> Result<Source, String> {
    if bundle.as_os_str().is_empty() || !bundle.is_absolute() {
        return Err("the app's folder is not an absolute path".to_owned());
    }
    if !bundle.is_dir() {
        return Err(format!("{} is not a folder", bundle.display()));
    }
    let candidates = [bundle.join("resources"), bundle.join("Contents").join("Resources"), bundle.join("Resources")];
    for resources in candidates.iter() {
        let asar = resources.join("app.asar");
        if asar.is_file() {
            let (header, _) = read_asar(&asar)?;
            let entries = asar_entries(&header)?;
            let (files, bytes) = asar_size(&entries);
            if header.get("files").and_then(|f| f.get("package.json")).is_none() {
                return Err("its archive has no package.json at its top: not an app unbound-electron can start".to_owned());
            }
            if bytes.saturating_add(SPARE) > free {
                return Err(format!("unpacking it needs {} MB, and {} MB are free", mb(bytes), mb(free)));
            }
            return Ok(Source { asar: true, path: asar, resources: resources.clone(), files: Some(files), bytes });
        }
        let folder = resources.join("app");
        if folder.join("package.json").is_file() {
            return Ok(Source { asar: false, path: folder, resources: resources.clone(), files: None, bytes: 0 });
        }
    }
    Err(format!(
        "no app.asar and no app folder in {}: not an Electron app this can start",
        short_path(&candidates[0])
    ))
}

/// A run's settings (scalpel-run-settings.cjs's runOf): FrogLight's arguments, for every window
/// (UNBOUND_ELECTRON_FROGLIGHT_ARGS), and the main process's variables.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// What `start` asks.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub id: i64,
    pub bundle: PathBuf,
    pub settings: Option<Settings>,
    pub vscode: bool,
    /// Install the official Electron of the app's version first when it is missing (the probe's `runtime.install`,
    /// offered to the user by the page).
    pub install: bool,
    /// Exact probe result shown to the user. Required for a Mac app to supply the Node executable.
    pub reviewed: Option<String>,
}

fn safe_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['=', '\0'])
}

/// `{id, bundle, settings: {args, env} | null, vscode}` read; Err says what is not one.
pub fn parse_request(text: &str) -> Result<Request, String> {
    if text.len() > MAX_REQUEST {
        return Err("std.unbound: the request is too large.".to_owned());
    }
    let json = json::parse_limited(text, 8).ok_or("std.unbound: the request is not JSON.")?;
    let id = json.get("id").and_then(Json::int).ok_or("std.unbound: the request has no integer `id`.")?;
    let bundle = json.get("bundle").and_then(Json::str).filter(|b| !b.is_empty() && !b.contains('\0')).ok_or("std.unbound: the request has no `bundle`.")?;
    let vscode = json.get("vscode").and_then(Json::boolean).unwrap_or(false);
    let install = json.get("install").and_then(Json::boolean).unwrap_or(false);
    let settings = match json.get("settings") {
        None | Some(Json::Null) => None,
        Some(s @ Json::Object(_)) => {
            let mut args = Vec::new();
            for a in s.get("args").map(Json::array).unwrap_or(&[]) {
                let a = a.str().filter(|a| !a.contains('\0')).ok_or("std.unbound: `settings.args` holds strings only.")?;
                args.push(a.to_owned());
            }
            let mut env = Vec::new();
            match s.get("env") {
                None | Some(Json::Null) => {}
                Some(Json::Object(map)) => {
                    for (name, value) in map {
                        let value = match value {
                            Json::String(v) => v.clone(),
                            Json::Number(n) => json::stringify(&Json::Number(*n)),
                            Json::Bool(b) => b.to_string(),
                            _ => return Err(format!("std.unbound: `settings.env.{name}` is not a string.")),
                        };
                        if !safe_name(name) || value.contains('\0') {
                            return Err(format!("std.unbound: `settings.env` names a variable {} that is not one.", quote(name)));
                        }
                        env.push((name.clone(), value));
                    }
                }
                Some(_) => return Err("std.unbound: `settings.env` is not an object.".to_owned()),
            }
            Some(Settings { args, env })
        }
        Some(_) => return Err("std.unbound: `settings` is neither an object nor null.".to_owned()),
    };
    let reviewed = json.get("reviewed").and_then(Json::str).map(str::to_owned);
    Ok(Request { id, bundle: PathBuf::from(bundle), settings, vscode, install, reviewed })
}

/// FrogLight's arguments as UNBOUND_ELECTRON_FROGLIGHT_ARGS reads them (lib/froglight.cjs's extraArgs): a JSON array of
/// strings when it starts with `[`, else split on spaces.
fn extra_args(text: &str) -> Vec<String> {
    if text.trim_start().starts_with('[') {
        return json::parse(text)
            .map(|j| j.array().iter().filter_map(|a| a.str().map(str::to_owned)).collect())
            .unwrap_or_default();
    }
    text.split_whitespace().map(str::to_owned).collect()
}

/// What a run's environment changes from FrogLight's (scalpel-unbound.cjs's runEnv): the variables removed, then those
/// set, in order. `base` reads FrogLight's own; `own` the run's (set when not empty); `settings`' variables are set even
/// when empty, its FrogLight arguments added after any UNBOUND_ELECTRON_FROGLIGHT_ARGS already has, as a JSON array.
#[derive(Debug, Default, PartialEq)]
pub struct EnvPlan {
    pub remove: Vec<String>,
    pub set: Vec<(String, String)>,
}

pub fn run_env(base: &dyn Fn(&str) -> Option<String>, own: &[(&str, String)], settings: Option<&Settings>) -> EnvPlan {
    let mut plan = EnvPlan { remove: NOT_INHERITED.iter().map(|n| (*n).to_owned()).collect(), set: Vec::new() };
    // (The bridge check scalpel's own window turned off by default is on again: the app may need all of the bridge.)
    if base("SCALPEL_BRIDGE_CHECK_DEFAULTED").as_deref() == Some("1") {
        plan.remove.push("UNBOUND_ELECTRON_BRIDGE_CHECK".to_owned());
    }
    plan.remove.push("SCALPEL_BRIDGE_CHECK_DEFAULTED".to_owned());
    for (name, value) in own {
        if !value.is_empty() {
            plan.set.push(((*name).to_owned(), value.clone()));
        }
    }
    if let Some(settings) = settings {
        for (name, value) in &settings.env {
            plan.set.push((name.clone(), value.clone()));
        }
        if !settings.args.is_empty() {
            let current = settings
                .env
                .iter()
                .rev()
                .find(|(n, _)| n == "UNBOUND_ELECTRON_FROGLIGHT_ARGS")
                .map(|(_, v)| v.clone())
                .or_else(|| base("UNBOUND_ELECTRON_FROGLIGHT_ARGS"))
                .unwrap_or_default();
            let mut all = if current.is_empty() { Vec::new() } else { extra_args(&current) };
            all.extend(settings.args.iter().cloned());
            let list: Vec<String> = all.iter().map(|a| quote(a)).collect();
            plan.set.push(("UNBOUND_ELECTRON_FROGLIGHT_ARGS".to_owned(), format!("[{}]", list.join(","))));
        }
    }
    plan
}

/// A run of VS Code kept apart from the user's (scalpel-unbound.cjs's vscodeIsolation): under `dir`, a portable
/// folder, its user data with VSCODE_SETTINGS, its extensions and its shared data. Its variables and the command
/// line's options that point VS Code there.
fn vscode_isolation(dir: &Path) -> std::io::Result<(Vec<(&'static str, String)>, Vec<String>)> {
    let root = dir.join("vscode");
    let portable = root.join("portable");
    let user_data = root.join("user-data");
    let extensions = root.join("extensions");
    let shared = root.join("shared");
    for folder in [&portable, &user_data, &extensions, &shared] {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::create_dir_all(user_data.join("User"))?;
    std::fs::write(user_data.join("User").join("settings.json"), VSCODE_SETTINGS)?;
    Ok((
        vec![("VSCODE_PORTABLE", shown(&portable))],
        vec![
            "--user-data-dir".to_owned(),
            shown(&user_data),
            "--extensions-dir".to_owned(),
            shown(&extensions),
            "--shared-data-dir".to_owned(),
            shown(&shared),
        ],
    ))
}

/// A new folder `<base>/<prefix>XXXXXX`, named so that no other is.
fn unique_dir(base: &Path, prefix: &str) -> std::io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    const DIGITS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    for _ in 0..100 {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        let mut n = nanos ^ (u64::from(std::process::id()) << 32) ^ COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut name = String::from(prefix);
        for _ in 0..6 {
            name.push(DIGITS[(n % 36) as usize] as char);
            n /= 36;
        }
        let at = base.join(name);
        #[allow(unused_mut)] // (Unix sets its mode.)
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&at) {
            Ok(()) => return Ok(at),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("no free name"))
}

/// A run's home folder (scalpel-unbound.cjs's makeHome): on macOS and Linux a new one under /tmp (a Unix socket an app
/// makes in its caches must fit in sun_path's 104 bytes) with `<dir>/home` a link to it; `<dir>/home` itself on Windows
/// or when that cannot be made. Its path, and whether it is a folder of its own (deleted besides the scratch folder).
fn make_home(dir: &Path) -> std::io::Result<(PathBuf, bool)> {
    let link = dir.join("home");
    #[cfg(unix)]
    {
        if let Ok(home) = unique_dir(Path::new("/tmp"), "scalpel-home-") {
            if std::os::unix::fs::symlink(&home, &link).is_ok() {
                return Ok((home, true));
            }
            let _ = std::fs::remove_dir_all(&home);
        }
    }
    std::fs::create_dir(&link)?;
    Ok((link, false))
}

/// A folder deleted, asked again for a while (Windows keeps a file of a process that just ended for an instant).
fn remove_tree(dir: &Path) {
    for _ in 0..20 {
        match std::fs::remove_dir_all(dir) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(_) => std::thread::sleep(Duration::from_millis(150)),
        }
    }
}

// ---- the runs and their events ----

/// What a poll gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Started { id: i64, pid: u32, dir: PathBuf, home: PathBuf },
    Log { id: i64, lines: Vec<String> },
    Exit { id: i64, code: Option<i32>, signal: Option<String>, stopped: bool },
    Failed { id: i64, message: String },
}

impl Event {
    pub fn to_json(&self) -> String {
        match self {
            Event::Started { id, pid, dir, home } => format!(
                "{{\"type\":\"unbound-started\",\"id\":{id},\"pid\":{pid},\"dir\":{},\"home\":{}}}",
                quote(&shown(dir)),
                quote(&shown(home))
            ),
            Event::Log { id, lines } => {
                let lines: Vec<String> = lines.iter().map(|l| quote(l)).collect();
                format!("{{\"type\":\"unbound-log\",\"id\":{id},\"lines\":[{}]}}", lines.join(","))
            }
            Event::Exit { id, code, signal, stopped } => format!(
                "{{\"type\":\"unbound-exit\",\"id\":{id},\"code\":{},\"signal\":{},\"stopped\":{stopped}}}",
                code.map_or("null".to_owned(), |c| c.to_string()),
                signal.as_deref().map_or("null".to_owned(), quote)
            ),
            Event::Failed { id, message } => format!("{{\"type\":\"unbound-failed\",\"id\":{id},\"message\":{}}}", quote(message)),
        }
    }
}

/// A run going.
struct Run {
    stopped: Arc<AtomicBool>,
    pid: Option<u32>,
    dir: Option<PathBuf>,
    /// The home folder when it is one of its own (outside `dir`).
    home: Option<PathBuf>,
    #[cfg(windows)]
    job: Option<Arc<win::Job>>,
}

impl Run {
    /// Its tree ended now (Windows: its job terminated; elsewhere its group killed).
    fn kill(&self) {
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.terminate();
        }
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            kill_group(pid, libc::SIGKILL);
        }
    }
}

#[derive(Default)]
struct State {
    events: VecDeque<Event>,
    queued_lines: usize,
    /// Lines a run said that were not kept (the queue was full), said at the next poll.
    dropped: HashMap<i64, u64>,
    runs: HashMap<i64, Run>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn push(&self, event: Event) {
        let mut state = self.lock();
        push_event(&mut state, event);
    }

    fn say(&self, id: i64, line: String) {
        self.push(Event::Log { id, lines: vec![line] });
    }

    /// A run's folders deleted and the run forgotten.
    fn cleanup(&self, id: i64) {
        let run = self.lock().runs.remove(&id);
        if let Some(run) = run {
            for dir in [run.home, run.dir].into_iter().flatten() {
                remove_tree(&dir);
            }
        }
    }
}

/// An event queued: a run's lines after its last ones when they are the queue's last, at most MAX_QUEUED_LINES lines
/// waiting (the others counted).
fn push_event(state: &mut State, event: Event) {
    match event {
        Event::Log { id, lines } => {
            let room = MAX_QUEUED_LINES.saturating_sub(state.queued_lines);
            let kept = lines.len().min(room);
            if kept < lines.len() {
                *state.dropped.entry(id).or_default() += (lines.len() - kept) as u64;
            }
            if kept == 0 {
                return;
            }
            let lines: Vec<String> = lines.into_iter().take(kept).collect();
            state.queued_lines += lines.len();
            if let Some(Event::Log { id: last, lines: before }) = state.events.back_mut() {
                if *last == id {
                    before.extend(lines);
                    return;
                }
            }
            state.events.push_back(Event::Log { id, lines });
        }
        other => state.events.push_back(other),
    }
}

/// The events queued, oldest first, at most MAX_POLL_LINES lines of log (a longer event split, its rest left first).
fn take_events(state: &mut State) -> Vec<Event> {
    let mut out = Vec::new();
    let mut budget = MAX_POLL_LINES;
    for (id, count) in std::mem::take(&mut state.dropped) {
        out.push(Event::Log { id, lines: vec![format!("({count} lines of its output were not kept: they were not asked for in time)")] });
        budget = budget.saturating_sub(1);
    }
    while let Some(event) = state.events.pop_front() {
        match event {
            Event::Log { id, mut lines } => {
                if budget == 0 {
                    state.events.push_front(Event::Log { id, lines });
                    break;
                }
                if lines.len() > budget {
                    let rest = lines.split_off(budget);
                    state.events.push_front(Event::Log { id, lines: rest });
                }
                budget -= lines.len();
                state.queued_lines -= lines.len();
                out.push(Event::Log { id, lines });
            }
            other => out.push(other),
        }
    }
    out
}

/// The accesses alive, for `stop_all`.
static LIVE: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());

/// Every run of every access stopped now and its folders deleted (FrogLight is exiting): their trees killed, their
/// scratch folders removed once they have exited (a few seconds at most).
pub fn stop_all() {
    let live: Vec<Arc<Shared>> = LIVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().filter_map(Weak::upgrade).collect();
    for shared in live {
        stop_all_of(&shared);
    }
}

fn stop_all_of(shared: &Arc<Shared>) {
    {
        let state = shared.lock();
        for run in state.runs.values() {
            run.stopped.store(true, Ordering::SeqCst);
            run.kill();
        }
    }
    // (Each run's watcher sees its exit and cleans up; one still unpacking sees `stopped`.)
    let asked = Instant::now();
    while !shared.lock().runs.is_empty() && asked.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let left: Vec<i64> = shared.lock().runs.keys().copied().collect();
    for id in left {
        shared.cleanup(id);
    }
}

/// A page granted std.unbound: the launcher it may start and with what.
pub struct UnboundAccess {
    launcher: PathBuf,
    node: PathBuf,
    froglight: Option<PathBuf>,
    engine: Option<PathBuf>,
    bridge: Option<PathBuf>,
    scratch: PathBuf,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for UnboundAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnboundAccess").field("launcher", &self.launcher).field("node", &self.node).finish_non_exhaustive()
    }
}

/// `name` found on PATH (Windows: `name.exe`), as an absolute path.
pub fn find_on_path(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") { format!("{name}.exe") } else { name.to_owned() };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&file))
        .find(|p| p.is_file())
}

impl UnboundAccess {
    /// The access to `launcher` (an absolute path to an existing `.js`/`.cjs`/`.mjs` file: unbound-electron's
    /// `bin/unbound-electron.js`), run by `node` (an absolute path to an existing file), or the `node` found on PATH now.
    pub fn new(launcher: &Path, node: Option<&Path>) -> Result<UnboundAccess, String> {
        if !launcher.is_absolute() {
            return Err(format!("std.unbound: the launcher's path must be absolute ({}).", launcher.display()));
        }
        let extension = launcher.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(extension.as_str(), "js" | "cjs" | "mjs") {
            return Err(format!("std.unbound: the launcher is unbound-electron's script, not {}.", launcher.display()));
        }
        if !launcher.is_file() {
            return Err(format!("std.unbound: {} does not exist.", launcher.display()));
        }
        let node = match node {
            Some(node) => {
                if !node.is_absolute() || !node.is_file() {
                    return Err(format!("std.unbound: Node ({}) is not an absolute path to a file.", node.display()));
                }
                node.to_path_buf()
            }
            None => find_on_path("node").ok_or("std.unbound: no node on PATH (--unbound-node <node>).")?,
        };
        let shared = Arc::new(Shared::default());
        let mut live = LIVE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        live.retain(|w| w.strong_count() > 0);
        live.push(Arc::downgrade(&shared));
        drop(live);
        Ok(UnboundAccess {
            launcher: launcher.to_path_buf(),
            node,
            froglight: None,
            engine: None,
            bridge: None,
            scratch: std::env::temp_dir(),
            shared,
        })
    }

    /// FrogLight, the engine and the JS bridge as this process found them (UNBOUND_ELECTRON_FROGLIGHT, FROG_ENGINE,
    /// FROG_JSBRIDGE of a run, each when known).
    pub fn with_binaries(mut self, froglight: Option<PathBuf>, engine: Option<PathBuf>, bridge: Option<PathBuf>) -> UnboundAccess {
        self.froglight = froglight;
        self.engine = engine;
        self.bridge = bridge;
        self
    }

    /// The folder the scratch folders go in (the system's temporary folder by default).
    pub fn with_scratch(mut self, folder: PathBuf) -> UnboundAccess {
        self.scratch = folder;
        self
    }

    pub fn node(&self) -> &Path {
        &self.node
    }

    pub fn launcher(&self) -> &Path {
        &self.launcher
    }

    /// The runs going (their ids).
    pub fn running(&self) -> Vec<i64> {
        let mut ids: Vec<i64> = self.shared.lock().runs.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    fn start(&self, text: &str) -> Result<String, String> {
        let request = parse_request(text)?;
        let stopped = Arc::new(AtomicBool::new(false));
        {
            let mut state = self.shared.lock();
            if state.runs.contains_key(&request.id) {
                return Err(format!("std.unbound: a run {} is going already.", request.id));
            }
            state.runs.insert(
                request.id,
                Run {
                    stopped: stopped.clone(),
                    pid: None,
                    dir: None,
                    home: None,
                    #[cfg(windows)]
                    job: None,
                },
            );
        }
        let job = Job {
            shared: self.shared.clone(),
            launcher: self.launcher.clone(),
            node: self.node.clone(),
            binaries: [
                ("UNBOUND_ELECTRON_FROGLIGHT", self.froglight.clone()),
                ("FROG_ENGINE", self.engine.clone()),
                ("FROG_JSBRIDGE", self.bridge.clone()),
            ],
            scratch: self.scratch.clone(),
            stopped,
        };
        let id = request.id;
        let spawned = std::thread::Builder::new().name(format!("unbound-{id}")).spawn(move || job.run(request));
        if let Err(e) = spawned {
            self.shared.lock().runs.remove(&id);
            return Err(format!("std.unbound: no thread for the run: {e}."));
        }
        Ok("{\"ok\":true}".to_owned())
    }

    fn stop(&self, text: &str) -> Result<String, String> {
        let id: i64 = text.trim().parse().map_err(|_| format!("std.unbound: `stop` takes a run's id, not {}.", quote(text)))?;
        let state = self.shared.lock();
        if let Some(run) = state.runs.get(&id) {
            run.stopped.store(true, Ordering::SeqCst);
            #[cfg(windows)]
            run.kill();
            #[cfg(unix)]
            if let Some(pid) = run.pid {
                // (Asked to end, killed TERM_GRACE later if it has not: its watcher kills the rest once it has.)
                kill_group(pid, libc::SIGTERM);
                let shared = Arc::downgrade(&self.shared);
                std::thread::spawn(move || {
                    std::thread::sleep(TERM_GRACE);
                    if let Some(shared) = shared.upgrade() {
                        if shared.lock().runs.get(&id).and_then(|r| r.pid) == Some(pid) {
                            kill_group(pid, libc::SIGKILL);
                        }
                    }
                });
            }
        }
        Ok("ok".to_owned())
    }
}

impl Drop for UnboundAccess {
    fn drop(&mut self) {
        stop_all_of(&self.shared);
    }
}

/// One run's start, on a thread of its own.
struct Job {
    shared: Arc<Shared>,
    launcher: PathBuf,
    node: PathBuf,
    binaries: [(&'static str, Option<PathBuf>); 3],
    scratch: PathBuf,
    stopped: Arc<AtomicBool>,
}

impl Job {
    fn run(self, request: Request) {
        let id = request.id;
        if let Err(message) = self.prepare_and_start(&request) {
            let stopped = self.stopped.load(Ordering::SeqCst);
            self.shared.cleanup(id);
            if stopped {
                self.shared.push(Event::Exit { id, code: None, signal: None, stopped: true });
            } else {
                self.shared.push(Event::Failed { id, message });
            }
        }
    }

    fn set_run(&self, id: i64, change: impl FnOnce(&mut Run)) -> Result<(), String> {
        let mut state = self.shared.lock();
        let run = state.runs.get_mut(&id).ok_or("stopped")?;
        change(run);
        Ok(())
    }

    fn check(&self) -> Result<(), String> {
        if self.stopped.load(Ordering::SeqCst) { Err("stopped".to_owned()) } else { Ok(()) }
    }

    fn prepare_and_start(&self, request: &Request) -> Result<(), String> {
        let id = request.id;
        let say = |line: String| self.shared.say(id, line);
        let source = probe(&request.bundle, free_bytes(&self.scratch))?;
        let dir = unique_dir(&self.scratch, "scalpel-unbound-").map_err(|e| format!("no scratch folder in {}: {e}", self.scratch.display()))?;
        self.set_run(id, |run| run.dir = Some(dir.clone()))?;
        self.check()?;
        let (app, resources) = if source.asar {
            say(format!(
                "unpacking {}: {} files, {} MB, to {}",
                short_path(&source.path),
                source.files.unwrap_or(0),
                mb(source.bytes),
                dir.display()
            ));
            // (A Windows or Linux app, its resources beside its executable, is made again at
            // `<scratch>/install/<its folder>`, so what it derives from its executable's place (Discord: its modules beside
            // it, its updater's database in the folder above) is there; else the resources alone, at `<scratch>/resources`.)
            let mirrored = source.resources == request.bundle.join("resources") && request.bundle.file_name().is_some();
            let resources = match request.bundle.file_name() {
                Some(name) if mirrored => dir.join("install").join(name).join("resources"),
                _ => dir.join("resources"),
            };
            let app = resources.join("app.asar");
            let stopped = self.stopped.clone();
            let (files, bytes) = extract_asar(&source.path, &app, &move || stopped.load(Ordering::SeqCst))?;
            let entries = std::fs::read_dir(&source.resources).map_err(|e| format!("{}: {e}", source.resources.display()))?;
            for entry in entries.flatten() {
                if entry.file_name() == "app.asar" {
                    continue;
                }
                let at = resources.join(entry.file_name());
                if let Err(e) = reach(&entry.path(), &at) {
                    say(format!("{} is not reachable beside the app: {e}", entry.file_name().to_string_lossy()));
                }
            }
            // (Beside `resources`, the bundle's other entries, and for a Squirrel install the files of the folder above it. Folders are made
            // anew, their small files copied and their large ones hard links, so what the app writes there, an updater's
            // database or its new versions, stays in the scratch folder.)
            if mirrored {
                let mirror = resources.parent().unwrap_or(&dir).to_path_buf();
                if let Ok(entries) = std::fs::read_dir(&request.bundle) {
                    for entry in entries.flatten() {
                        if entry.file_name() == "resources" {
                            continue;
                        }
                        self.check()?;
                        if let Err(e) = link_tree(&entry.path(), &mirror.join(entry.file_name())) {
                            say(format!("{} is not reachable beside the app: {e}", entry.file_name().to_string_lossy()));
                        }
                    }
                }
                // (A Squirrel.Windows install, `<root>/app-1.2.3/`, keeps its updater's state in the root: its files too.)
                let squirrel = request.bundle.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                    n.strip_prefix("app-").is_some_and(|v| !v.is_empty() && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
                });
                if let (true, Some(parent), Some(root)) = (squirrel, request.bundle.parent(), mirror.parent()) {
                    if let Ok(entries) = std::fs::read_dir(parent) {
                        for entry in entries.flatten() {
                            if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                                let _ = link_tree(&entry.path(), &root.join(entry.file_name()));
                            }
                        }
                    }
                }
            }
            let skipped = source.files.unwrap_or(files).saturating_sub(files);
            if skipped != 0 {
                say(format!("skipped {skipped} absent prebuild files for other platforms"));
            }
            say(format!("unpacked: {files} files, {} MB", mb(bytes)));
            (app, resources)
        } else {
            say(format!("its code is the folder {}: it runs from there, as it is", short_path(&source.path)));
            (source.path.clone(), source.resources.clone())
        };
        self.check()?;
        let (home, own) = make_home(&dir).map_err(|e| format!("no home folder: {e}"))?;
        if own {
            self.set_run(id, |run| run.home = Some(home.clone()))?;
        }
        let heaps = dir.join("heaps");
        std::fs::create_dir_all(&heaps).map_err(|e| format!("no heaps folder: {e}"))?;
        // VS Code places its own IPC endpoints in its portable user data.
        let profile = if cfg!(target_os = "macos") { &home } else { &dir };
        let (isolated_env, isolated_args) = if request.vscode {
            vscode_isolation(profile).map_err(|e| format!("VS Code is not isolated: {e}"))?
        } else {
            (Vec::new(), Vec::new())
        };
        let mut own_env: Vec<(&str, String)> = self.binaries.iter().map(|(n, p)| (*n, p.as_deref().map(shown).unwrap_or_default())).collect();
        own_env.extend([
            ("HOME", shown(&home)),
            ("UNBOUND_ELECTRON_HEAP_STATS", shown(&heaps)),
            ("FROGLIGHT_STATS", shown(&heaps)),
            ("UNBOUND_ELECTRON_RESOURCES", shown(&resources)),
            ("UNBOUND_ELECTRON_PACKAGED", "1".to_owned()),
        ]);
        own_env.extend(isolated_env);
        // (On Windows an app finds its data through USERPROFILE, APPDATA and LOCALAPPDATA, not HOME: they point into
        // the scratch home too, so the app's own data, %APPDATA%\<app>, is neither read nor changed.)
        #[cfg(windows)]
        {
            let roaming = home.join("AppData").join("Roaming");
            let local = home.join("AppData").join("Local");
            std::fs::create_dir_all(&roaming).map_err(|e| format!("no AppData folder: {e}"))?;
            std::fs::create_dir_all(&local).map_err(|e| format!("no AppData folder: {e}"))?;
            // The shell resolves a known folder (Desktop, Start Menu...) under USERPROFILE and fails when it does not
            // exist; some apps cannot take that failure (Discord's updater panics asking for the desktop's).
            for folder in WINDOWS_PROFILE_FOLDERS {
                let _ = std::fs::create_dir_all(home.join(folder));
            }
            own_env.push(("USERPROFILE", shown(&home)));
            own_env.push(("APPDATA", shown(&roaming)));
            own_env.push(("LOCALAPPDATA", shown(&local)));
        }
        if let Some(settings) = &request.settings {
            if !settings.args.is_empty() || !settings.env.is_empty() {
                let mut words: Vec<String> = settings.args.clone();
                words.extend(settings.env.iter().map(|(n, v)| format!("{n}={v}")));
                say(format!("its settings: {}", words.join(" ")));
            }
        }
        if request.vscode {
            say(format!(
                "VS Code isolated: portable, its own user data, extensions and shared data, in {}; no updates, no telemetry",
                short_path(&profile.join("vscode"))
            ));
        }
        // (The app's native modules are built for its Electron's ABI: its main process runs on its own executable as a
        // plain Node, else on the official Electron of its version, installed when the user asked; else on Node.)
        let (choice, found) = super::unbound_runtime::choose(&request.bundle);
        #[cfg(target_os = "macos")]
        {
            // Do not promote a Node launch to an application executable after confirmation.
            let observed = probe_result(&source, &super::unbound_runtime::describe(&choice, &found));
            check_review(request.reviewed.as_deref(), &observed, matches!(choice, super::unbound_runtime::Runner::App(_)))?;
        }
        let electron_node = matches!(choice, super::unbound_runtime::Runner::App(_) | super::unbound_runtime::Runner::Cached(_));
        // (app.getPath('exe') is the app's executable, as in Electron: its copy beside the unpacked resources when there
        // is one, so the paths the app derives from it stay in the scratch folder.)
        if let Some((exe, _)) = found.as_ref().filter(|_| !cfg!(target_os = "macos") || electron_node) {
            let copy = exe.file_name().and_then(|n| resources.parent().map(|m| m.join(n))).filter(|c| c.is_file());
            own_env.push(("UNBOUND_ELECTRON_EXE", shown(copy.as_deref().unwrap_or(exe))));
        }
        let choice = match choice {
            super::unbound_runtime::Runner::Missing(version) if request.install => {
                let stopped = self.stopped.clone();
                let exe = super::unbound_runtime::install(&version, &|line| say(line), &move || stopped.load(Ordering::SeqCst))?;
                self.check()?;
                super::unbound_runtime::Runner::Cached(exe)
            }
            other => other,
        };
        let runner = match choice {
            super::unbound_runtime::Runner::App(exe) => {
                say(format!("main runtime: bundled Electron as Node ({}), {}", short_path(&exe), std::env::consts::ARCH));
                own_env.push(("ELECTRON_RUN_AS_NODE", "1".to_owned()));
                exe
            }
            super::unbound_runtime::Runner::Cached(exe) => {
                // (Laid over the app's rebuilt install, the official Electron runs from the app's own folder: what the
                // app derives from process.execPath, a module beside it or the folder it checks it runs from (Discord's
                // updater relaunches a host it finds elsewhere), is the app's. Its resources stay the app's.)
                // A folder app still points at the installed bundle. Never overlay its Contents.
                let mirror = resources.parent().filter(|m| m.starts_with(dir.join("install"))).map(Path::to_path_buf);
                let exe = match (mirror, exe.parent(), exe.file_name()) {
                    (Some(mirror), Some(runtime), Some(name)) => {
                        let laid = (|| -> std::io::Result<()> {
                            for entry in std::fs::read_dir(runtime)? {
                                let entry = entry?;
                                if entry.file_name() != "resources" {
                                    overlay_tree(&entry.path(), &mirror.join(entry.file_name()))?;
                                }
                            }
                            Ok(())
                        })();
                        match laid {
                            Ok(()) => mirror.join(name),
                            Err(e) => {
                                say(format!("the official Electron could not be laid over the app's install ({e}): it runs from its own folder"));
                                exe
                            }
                        }
                    }
                    _ => exe,
                };
                say(format!("its main process runs on the official Electron of its version, as Node ({})", short_path(&exe)));
                own_env.push(("ELECTRON_RUN_AS_NODE", "1".to_owned()));
                exe
            }
            super::unbound_runtime::Runner::Missing(version) => {
                say(format!(
                    "its main process runs on {}: its native modules, built for Electron {version}, may not load (installing the official Electron {version} lets them)",
                    short_path(&self.node)
                ));
                self.node.clone()
            }
            super::unbound_runtime::Runner::Node => {
                let electron = found.as_ref().and_then(|(_, scan)| scan.version.as_deref()).unwrap_or("unknown");
                say(format!("main runtime: Node ({}), {}, app Electron {electron}, check native module ABI", short_path(&self.node), std::env::consts::ARCH));
                self.node.clone()
            }
        };
        let plan = run_env(&|name| std::env::var(name).ok(), &own_env, request.settings.as_ref());
        let mut command = Command::new(&runner);
        command
            .arg(&self.launcher)
            .arg(&app)
            .args(&isolated_args)
            .current_dir(&home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in &plan.remove {
            command.env_remove(name);
        }
        for (name, value) in &plan.set {
            command.env(name, OsString::from(value));
        }
        // Set these after settings. A launch may neither select the original GUI by replacing
        // ELECTRON_RUN_AS_NODE nor redirect the optional dependency mirror into the installation.
        if electron_node {
            command.env("ELECTRON_RUN_AS_NODE", "1");
        } else {
            command.env_remove("ELECTRON_RUN_AS_NODE");
        }
        command.env_remove("UNBOUND_ELECTRON_ASAR_SCRATCH");
        #[cfg(target_os = "macos")]
        {
            let tmp = home.join("tmp");
            // Darwin sun_path has 104 bytes, including NUL. Keep margin for view and utility IDs.
            if tmp.as_os_str().len() + 60 >= 104 {
                return Err("IPC: no short private home available for macOS sockets".to_owned());
            }
            std::fs::create_dir(&tmp).map_err(|e| format!("no private IPC folder: {e}"))?;
            for key in ["TMPDIR", "TMP", "TEMP"] {
                command.env(key, &tmp);
            }
            for key in ["HOME", "CFFIXED_USER_HOME", "USERPROFILE"] {
                command.env(key, &home);
            }
            if request.vscode && !source.asar {
                command.env("UNBOUND_ELECTRON_ASAR_SCRATCH", &dir);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        self.check()?;
        #[cfg(windows)]
        let job = Arc::new(win::Job::new().map_err(|e| format!("no job object for the run: {e}"))?);
        let mut child = command.spawn().map_err(|e| format!("unbound-electron did not start: {e}"))?;
        let pid = child.id();
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            if let Err(e) = job.assign(child.as_raw_handle()) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("the run could not be put in a job object: {e}"));
            }
        }
        let registered = self.set_run(id, |run| {
            run.pid = Some(pid);
            #[cfg(windows)]
            {
                run.job = Some(job.clone());
            }
        });
        if registered.is_err() || self.stopped.load(Ordering::SeqCst) {
            #[cfg(windows)]
            job.terminate();
            #[cfg(unix)]
            kill_group(pid, libc::SIGKILL);
            let _ = child.kill();
            let _ = child.wait();
            return Err("stopped".to_owned());
        }
        say(format!("started on unbound-electron: pid {pid}, home {}", short_path(&home)));
        self.shared.push(Event::Started { id, pid, dir: dir.clone(), home: home.clone() });
        let readers = [
            child.stdout.take().map(|s| read_lines(self.shared.clone(), id, s)),
            child.stderr.take().map(|s| read_lines(self.shared.clone(), id, s)),
        ];
        watch(self.shared.clone(), id, child, readers, self.stopped.clone());
        Ok(())
    }
}

/// A stream's lines queued as a run's log as they come (blank ones left out, long ones cut); the receiver hears when
/// the stream has ended.
fn read_lines(shared: Arc<Shared>, id: i64, stream: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<()> {
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut buffer = Vec::new();
        loop {
            buffer.clear();
            match reader.read_until(b'\n', &mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let mut line = String::from_utf8_lossy(&buffer).trim_end_matches(['\r', '\n']).to_owned();
                    if line.trim().is_empty() {
                        continue;
                    }
                    if line.len() > MAX_LINE {
                        let mut cut = MAX_LINE;
                        while !line.is_char_boundary(cut) {
                            cut -= 1;
                        }
                        line.truncate(cut);
                        line.push('…');
                    }
                    shared.push(Event::Log { id, lines: vec![line] });
                }
            }
        }
        let _ = done.send(());
    });
    finished
}

/// A run watched until it exits: then the rest of its tree killed, its output read to its end (READERS_GRACE at most),
/// its exit queued and its folders deleted.
fn watch(shared: Arc<Shared>, id: i64, mut child: Child, readers: [Option<std::sync::mpsc::Receiver<()>>; 2], stopped: Arc<AtomicBool>) {
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break child.wait().ok(),
        }
    };
    // (What the main process started and left behind, its windows among them, goes with it.)
    if let Some(run) = shared.lock().runs.get(&id) {
        run.kill();
    }
    let deadline = Instant::now() + READERS_GRACE;
    for reader in readers.into_iter().flatten() {
        let _ = reader.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    }
    let code = status.and_then(|s| s.code());
    #[cfg(unix)]
    let signal = {
        use std::os::unix::process::ExitStatusExt;
        status.and_then(|s| s.signal()).map(signal_name)
    };
    #[cfg(not(unix))]
    let signal: Option<String> = None;
    // (Its folders gone before its exit is said: a page that hears it may look.)
    shared.cleanup(id);
    shared.push(Event::Exit { id, code, signal, stopped: stopped.load(Ordering::SeqCst) });
}

#[cfg(unix)]
fn signal_name(signal: i32) -> String {
    match signal {
        libc::SIGHUP => "SIGHUP".to_owned(),
        libc::SIGINT => "SIGINT".to_owned(),
        libc::SIGKILL => "SIGKILL".to_owned(),
        libc::SIGSEGV => "SIGSEGV".to_owned(),
        libc::SIGTERM => "SIGTERM".to_owned(),
        libc::SIGABRT => "SIGABRT".to_owned(),
        libc::SIGBUS => "SIGBUS".to_owned(),
        other => format!("SIG{other}"),
    }
}

#[cfg(unix)]
fn kill_group(pid: u32, signal: i32) {
    // (Never 0 nor 1: -0 would be this process's own group, -1 every process.)
    if pid > 1 {
        // SAFETY: kill(2) on the process group a run leads (a group already gone answers ESRCH).
        unsafe { libc::kill(-(pid as i32), signal) };
    }
}

fn probe_result(source: &Source, runtime: &str) -> String {
    let json = source.to_json();
    format!("{},\"runtime\":{runtime}}}", &json[..json.len() - 1])
}

#[cfg(target_os = "macos")]
fn check_review(reviewed: Option<&str>, observed: &str, app_node: bool) -> Result<(), String> {
    if reviewed.is_some_and(|r| r != observed) || (reviewed.is_none() && app_node) {
        return Err("the package or its runtime changed or was not confirmed. Select it again".to_owned());
    }
    Ok(())
}

fn probe_problem(bundle: &Path, problem: &str) -> String {
    let cef = problem.starts_with("no app.asar and no app folder") && bundle.is_absolute()
        && bundle.join("Contents/Frameworks/Chromium Embedded Framework.framework/Chromium Embedded Framework").is_file();
    let family = if cef { ",\"family\":\"cef\"" } else { "" };
    format!("{{\"problem\":{}{family}}}", quote(problem))
}

/// The page's ask and the answer, or why it is refused.
pub fn operate(access: &mut UnboundAccess, verb: &str, argument: &str) -> Result<String, String> {
    match verb {
        "available" => Ok("true".to_owned()),
        "probe" => Ok(match probe(Path::new(argument.trim()), free_bytes(&access.scratch)) {
            Ok(source) => {
                let runtime = super::unbound_runtime::runtime_json(Path::new(argument.trim()));
                probe_result(&source, &runtime)
            }
            Err(problem) => probe_problem(Path::new(argument.trim()), &problem),
        }),
        "start" => access.start(argument),
        "poll" => {
            let events = take_events(&mut access.shared.lock());
            let items: Vec<String> = events.iter().map(Event::to_json).collect();
            Ok(format!("[{}]", items.join(",")))
        }
        "stop" => access.stop(argument),
        other => Err(format!("std.unbound: no verb {}.", quote(other))),
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    type Handle = *mut c_void;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, length: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, code: u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetDiskFreeSpaceExW(dir: *const u16, available: *mut u64, total: *mut u64, free: *mut u64) -> i32;
        fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
        fn DeviceIoControl(device: Handle, code: u32, input: *const c_void, input_len: u32, output: *mut c_void, output_len: u32, returned: *mut u32, overlapped: *mut c_void) -> i32;
    }

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimits {
        per_process_user_time: i64,
        per_job_user_time: i64,
        limit_flags: u32,
        minimum_working_set: usize,
        maximum_working_set: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimits {
        basic: BasicLimits,
        io: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory: usize,
        peak_job_memory: usize,
    }

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;

    /// A job object a run's tree is in: terminated by `stop`, and with its last handle (FrogLight's, at its exit).
    pub struct Job(Handle);

    // SAFETY: a job object's handle may be used and closed from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> std::io::Result<Job> {
            // SAFETY: an anonymous job object with the default security.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let job = Job(handle);
            let mut limits = ExtendedLimits::default();
            limits.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: the structure the class names, its size given.
            let set = unsafe {
                SetInformationJobObject(job.0, JOB_OBJECT_EXTENDED_LIMIT_INFORMATION, (&limits as *const ExtendedLimits).cast(), size_of::<ExtendedLimits>() as u32)
            };
            if set == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(job)
        }

        pub fn assign(&self, process: std::os::windows::io::RawHandle) -> std::io::Result<()> {
            // SAFETY: the process handle of a child this host started and has not reaped.
            if unsafe { AssignProcessToJobObject(self.0, process as Handle) } == 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        }

        pub fn terminate(&self) {
            // SAFETY: this job's own handle, open until the drop.
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: closed once (KILL_ON_JOB_CLOSE ends what is still in it).
            unsafe { CloseHandle(self.0) };
        }
    }

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn free_bytes(dir: &Path) -> Option<u64> {
        let name = wide(dir);
        let mut available = 0u64;
        // SAFETY: a NUL-terminated path, one out-parameter, the others null as the function allows.
        let ok = unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(available)
    }

    /// `at` made a directory junction to the folder `target` (an absolute local path: a share cannot be one's target).
    pub fn junction(target: &Path, at: &Path) -> std::io::Result<()> {
        let target = std::path::absolute(target)?;
        let text = target.to_string_lossy();
        let plain = text.strip_prefix(r"\\?\").unwrap_or(&text);
        if plain.starts_with(r"\\") || plain.starts_with("UNC\\") {
            return Err(std::io::Error::other("a share cannot be a junction's target"));
        }
        let substitute: Vec<u16> = format!(r"\??\{plain}").encode_utf16().collect();
        let print: Vec<u16> = plain.encode_utf16().collect();
        std::fs::create_dir(at)?;
        let mut path_buffer: Vec<u16> = Vec::with_capacity(substitute.len() + print.len() + 2);
        path_buffer.extend(&substitute);
        path_buffer.push(0);
        path_buffer.extend(&print);
        path_buffer.push(0);
        let data_length = 8 + path_buffer.len() * 2;
        if data_length > 16 * 1024 - 8 {
            let _ = std::fs::remove_dir(at);
            return Err(std::io::Error::other("the junction's target is too long"));
        }
        let mut buffer: Vec<u8> = Vec::with_capacity(8 + data_length);
        buffer.extend(0xA000_0003u32.to_le_bytes()); // IO_REPARSE_TAG_MOUNT_POINT
        buffer.extend((data_length as u16).to_le_bytes());
        buffer.extend(0u16.to_le_bytes());
        buffer.extend(0u16.to_le_bytes()); // substitute's offset
        buffer.extend(((substitute.len() * 2) as u16).to_le_bytes());
        buffer.extend((((substitute.len() + 1) * 2) as u16).to_le_bytes()); // print's offset
        buffer.extend(((print.len() * 2) as u16).to_le_bytes());
        for unit in path_buffer {
            buffer.extend(unit.to_le_bytes());
        }
        const GENERIC_WRITE: u32 = 0x4000_0000;
        const OPEN_EXISTING: u32 = 3;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
        let name = wide(at);
        // SAFETY: the folder just made, opened as a reparse point.
        let handle = unsafe {
            CreateFileW(name.as_ptr(), GENERIC_WRITE, 0, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS, std::ptr::null_mut())
        };
        if handle == INVALID_HANDLE_VALUE {
            let e = std::io::Error::last_os_error();
            let _ = std::fs::remove_dir(at);
            return Err(e);
        }
        let mut returned = 0u32;
        // SAFETY: a mount point's reparse data, its length given; the handle closed just after.
        let ok = unsafe {
            DeviceIoControl(handle, FSCTL_SET_REPARSE_POINT, buffer.as_ptr().cast(), buffer.len() as u32, std::ptr::null_mut(), 0, &mut returned, std::ptr::null_mut())
        };
        let e = std::io::Error::last_os_error();
        // SAFETY: the handle opened above, closed once.
        unsafe { CloseHandle(handle) };
        if ok == 0 {
            let _ = std::fs::remove_dir(at);
            return Err(e);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lilyframe-unbound-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_cef_bundle_without_an_electron_package_is_reported_as_such() {
        let bundle = folder("cef.app");
        let framework = bundle.join("Contents/Frameworks/Chromium Embedded Framework.framework");
        std::fs::create_dir_all(&framework).unwrap();
        let problem = probe(&bundle, u64::MAX).unwrap_err();
        assert!(!probe_problem(&bundle, &problem).contains("family"));
        std::fs::write(framework.join("Chromium Embedded Framework"), b"fixture").unwrap();
        let answer = json::parse(&probe_problem(&bundle, &problem)).unwrap();
        assert_eq!(answer.get("family").and_then(Json::str), Some("cef"));
        assert!(!probe_problem(&bundle, "not enough disk space").contains("family"));
        std::fs::remove_dir_all(&bundle).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_never_promotes_an_unreviewed_run_to_the_apps_executable() {
        assert!(check_review(None, "app", true).is_err());
        assert!(check_review(Some("node"), "app", true).is_err());
        assert!(check_review(Some("app"), "node", false).is_err());
        assert!(check_review(Some("app"), "app", true).is_ok());
        assert!(check_review(None, "node", false).is_ok());
    }

    #[test]
    fn a_runtime_laid_over_a_rebuilt_install_leaves_the_apps_own_files_alone() {
        let dir = folder("overlay");
        let (app, runtime, mirror) = (dir.join("app"), dir.join("runtime"), dir.join("mirror"));
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(runtime.join("locales")).unwrap();
        let big = vec![7u8; 2 << 20];
        std::fs::write(app.join("ffmpeg.dll"), &big).unwrap();
        std::fs::write(app.join("updater.node"), b"app's").unwrap();
        std::fs::write(runtime.join("ffmpeg.dll"), b"official").unwrap();
        std::fs::write(runtime.join("locales").join("en-US.pak"), b"pak").unwrap();
        link_tree(&app, &mirror).unwrap();
        overlay_tree(&runtime, &mirror).unwrap();
        assert_eq!(std::fs::read(mirror.join("ffmpeg.dll")).unwrap(), b"official");
        assert_eq!(std::fs::read(mirror.join("updater.node")).unwrap(), b"app's");
        assert_eq!(std::fs::read(mirror.join("locales").join("en-US.pak")).unwrap(), b"pak");
        // (The app's file, hard-linked into the mirror, is untouched.)
        assert_eq!(std::fs::read(app.join("ffmpeg.dll")).unwrap(), big);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An asar archive of `files` (path, bytes; folders made from the paths), the paths of `unpacked` kept outside it in
    /// `<archive>.unpacked`, and `links` (path, target).
    fn write_asar(file: &Path, files: &[(&str, &[u8])], unpacked: &[&str], links: &[(&str, &str)]) {
        use std::collections::BTreeMap;
        let mut root = Json::Object(BTreeMap::new());
        let mut offset = 0u64;
        let mut body = Vec::new();
        fn node_at<'a>(root: &'a mut Json, parts: &[&str]) -> &'a mut BTreeMap<String, Json> {
            let mut node = root;
            for part in parts {
                let Json::Object(map) = node else { unreachable!() };
                let files = map.entry("files".to_owned()).or_insert_with(|| Json::Object(BTreeMap::new()));
                let Json::Object(files) = files else { unreachable!() };
                node = files.entry((*part).to_owned()).or_insert_with(|| Json::Object(BTreeMap::new()));
            }
            let Json::Object(map) = node else { unreachable!() };
            let files = map.entry("files".to_owned()).or_insert_with(|| Json::Object(BTreeMap::new()));
            let Json::Object(files) = files else { unreachable!() };
            files
        }
        for (path, bytes) in files {
            let parts: Vec<&str> = path.split('/').collect();
            let (name, dirs) = parts.split_last().unwrap();
            let mut entry = BTreeMap::new();
            entry.insert("size".to_owned(), Json::Number(bytes.len() as f64));
            if unpacked.contains(path) {
                entry.insert("unpacked".to_owned(), Json::Bool(true));
                let out = PathBuf::from(format!("{}.unpacked", file.display())).join(path);
                std::fs::create_dir_all(out.parent().unwrap()).unwrap();
                std::fs::write(out, bytes).unwrap();
            } else {
                entry.insert("offset".to_owned(), Json::String(offset.to_string()));
                offset += bytes.len() as u64;
                body.extend_from_slice(bytes);
            }
            node_at(&mut root, dirs).insert((*name).to_owned(), Json::Object(entry));
        }
        for (path, target) in links {
            let parts: Vec<&str> = path.split('/').collect();
            let (name, dirs) = parts.split_last().unwrap();
            let mut entry = BTreeMap::new();
            entry.insert("link".to_owned(), Json::String((*target).to_owned()));
            node_at(&mut root, dirs).insert((*name).to_owned(), Json::Object(entry));
        }
        let text = json::stringify(&root);
        let json_size = text.len() as u32;
        let padded = (json_size + 3) & !3;
        let header_size = padded + 8; // the pickle: its payload size, the string's length, the string padded
        let mut out = Vec::new();
        out.extend(4u32.to_le_bytes());
        out.extend(header_size.to_le_bytes());
        out.extend((header_size - 4).to_le_bytes());
        out.extend(json_size.to_le_bytes());
        out.extend(text.as_bytes());
        out.resize(8 + header_size as usize, 0);
        out.extend(body);
        std::fs::write(file, out).unwrap();
    }

    fn bundle_with_asar(name: &str) -> PathBuf {
        let bundle = folder(name);
        let resources = bundle.join("resources");
        std::fs::create_dir_all(&resources).unwrap();
        write_asar(
            &resources.join("app.asar"),
            &[
                ("package.json", b"{\"name\":\"tiny\",\"main\":\"main.js\"}"),
                ("main.js", b"console.log('hi')\n"),
                ("lib/deep/util.js", b"module.exports = 42;\n"),
                ("native/addon.node", b"\x7fELF not really"),
            ],
            &["native/addon.node"],
            &[("lib/alias.js", "lib/deep/util.js")],
        );
        std::fs::write(resources.join("icon.png"), b"png").unwrap();
        std::fs::create_dir_all(resources.join("locales")).unwrap();
        std::fs::write(resources.join("locales").join("en.pak"), b"pak").unwrap();
        bundle
    }

    #[test]
    fn an_asar_round_trips_its_files_folders_unpacked_entries_and_links() {
        let bundle = bundle_with_asar("roundtrip");
        let asar = bundle.join("resources").join("app.asar");
        let (header, _) = read_asar(&asar).unwrap();
        let entries = asar_entries(&header).unwrap();
        assert_eq!(asar_size(&entries), (4, 32 + 18 + 21 + 15));
        let dest = bundle.join("out").join("app.asar");
        let (files, bytes) = extract_asar(&asar, &dest, &|| false).unwrap();
        assert_eq!((files, bytes), (4, 86));
        assert_eq!(std::fs::read(dest.join("main.js")).unwrap(), b"console.log('hi')\n");
        assert_eq!(std::fs::read(dest.join("lib/deep/util.js")).unwrap(), b"module.exports = 42;\n");
        assert_eq!(std::fs::read(dest.join("native/addon.node")).unwrap(), b"\x7fELF not really", "copied from app.asar.unpacked");
        assert_eq!(std::fs::read(dest.join("lib/alias.js")).unwrap(), b"module.exports = 42;\n", "the link reaches its target");
        assert!(extract_asar(&asar, &bundle.join("stopped"), &|| true).is_err(), "a stop ends the unpacking");
        let _ = std::fs::remove_dir_all(&bundle);
    }

    #[test]
    fn an_archive_naming_a_way_out_is_refused() {
        let dir = folder("escape");
        let asar = dir.join("bad.asar");
        write_asar(&asar, &[("package.json", b"{}")], &[], &[("evil", "../../outside")]);
        let err = extract_asar(&asar, &dir.join("out"), &|| false).unwrap_err();
        assert!(err.contains("out of its folder"), "{err}");
        let bad = json::parse(r#"{"files":{"..":{"size":1,"offset":"0"}}}"#).unwrap();
        assert!(asar_entries(&bad).unwrap_err().contains("refused"));
        let slash = json::parse(r#"{"files":{"a/b":{"size":1,"offset":"0"}}}"#).unwrap();
        assert!(asar_entries(&slash).is_err());
        std::fs::write(dir.join("short.asar"), b"abc").unwrap();
        assert!(read_asar(&dir.join("short.asar")).unwrap_err().contains("too short"));
        std::fs::write(dir.join("wrong.asar"), [9u8; 32]).unwrap();
        assert!(read_asar(&dir.join("wrong.asar")).unwrap_err().contains("not an asar"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn probe_finds_the_archive_or_the_folder_and_says_a_problem_otherwise() {
        let missing = std::env::temp_dir().join("lilyframe-unbound-no-such-app-anywhere");
        let answer = operate_probe(&missing);
        assert!(answer.starts_with("{\"problem\":"), "{answer}");
        assert!(operate_probe(Path::new("relative/app")).contains("problem"));
        let empty = folder("probe-empty");
        assert!(probe(&empty, u64::MAX).unwrap_err().contains("no app.asar"));
        let bundle = bundle_with_asar("probe");
        let source = probe(&bundle, u64::MAX).unwrap();
        assert!(source.asar);
        assert_eq!(source.files, Some(4));
        assert_eq!(source.bytes, 86);
        let json = json::parse(&source.to_json()).unwrap();
        assert_eq!(json.get("kind").and_then(Json::str), Some("asar"));
        assert_eq!(json.get("files").and_then(Json::int), Some(4));
        assert_eq!(json.get("bytes").and_then(Json::int), Some(86));
        assert!(json.get("path").and_then(Json::str).unwrap().ends_with("app.asar"));
        assert!(json.get("resources").and_then(Json::str).unwrap().ends_with("resources"));
        assert!(probe(&bundle, SPARE).unwrap_err().contains("MB are free"), "the space check");
        // A folder app: runs from where it is.
        let folder_app = folder("probe-folder");
        std::fs::create_dir_all(folder_app.join("resources").join("app")).unwrap();
        std::fs::write(folder_app.join("resources").join("app").join("package.json"), b"{}").unwrap();
        let source = probe(&folder_app, 0).unwrap();
        assert!(!source.asar && source.files.is_none());
        assert!(source.to_json().contains("\"kind\":\"folder\"") && source.to_json().contains("\"files\":null"));
        // An archive without package.json at its top.
        let no_package = folder("probe-nopkg");
        std::fs::create_dir_all(no_package.join("resources")).unwrap();
        write_asar(&no_package.join("resources").join("app.asar"), &[("main.js", b"x")], &[], &[]);
        assert!(probe(&no_package, u64::MAX).unwrap_err().contains("no package.json"));
        for d in [empty, bundle, folder_app, no_package] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    fn operate_probe(bundle: &Path) -> String {
        match probe(bundle, u64::MAX) {
            Ok(s) => s.to_json(),
            Err(p) => format!("{{\"problem\":{}}}", quote(&p)),
        }
    }

    #[test]
    fn a_request_is_read_and_what_is_not_one_refused() {
        let r = parse_request(r#"{"id":3,"bundle":"C:/Apps/Tiny","settings":{"args":["--cpu"],"env":{"A":"1","B":""}},"vscode":true}"#).unwrap();
        assert_eq!(r.id, 3);
        assert!(r.vscode);
        let s = r.settings.unwrap();
        assert_eq!(s.args, vec!["--cpu"]);
        assert_eq!(s.env, vec![("A".to_owned(), "1".to_owned()), ("B".to_owned(), String::new())]);
        let r = parse_request(r#"{"id":4,"bundle":"x","settings":null}"#).unwrap();
        assert!(r.settings.is_none() && !r.vscode);
        assert!(parse_request("not json").is_err());
        assert!(parse_request(r#"{"bundle":"x"}"#).is_err(), "no id");
        assert!(parse_request(r#"{"id":1.5,"bundle":"x"}"#).is_err());
        assert!(parse_request(r#"{"id":1}"#).is_err(), "no bundle");
        assert!(parse_request(r#"{"id":1,"bundle":"x","settings":{"env":{"A=B":"1"}}}"#).is_err());
        assert!(parse_request(r#"{"id":1,"bundle":"x","settings":{"args":[1]}}"#).is_err());
        assert!(parse_request(r#"{"id":1,"bundle":"x","settings":"--cpu"}"#).is_err());
    }

    #[test]
    fn the_environment_drops_the_starters_own_and_adds_the_runs_and_its_settings() {
        let base = |name: &str| match name {
            "SCALPEL_BRIDGE_CHECK_DEFAULTED" => Some("1".to_owned()),
            "UNBOUND_ELECTRON_FROGLIGHT_ARGS" => Some("--a --b".to_owned()),
            _ => None,
        };
        let settings = Settings { args: vec!["--c d".to_owned()], env: vec![("X".to_owned(), String::new())] };
        let plan = run_env(&base, &[("HOME", "/h".to_owned()), ("FROG_ENGINE", String::new())], Some(&settings));
        assert!(plan.remove.iter().any(|n| n == "ELECTRON_RUN_AS_NODE"));
        assert!(plan.remove.iter().any(|n| n == "UNBOUND_ELECTRON_BRIDGE_CHECK"), "the bridge check is on again");
        assert!(plan.remove.iter().any(|n| n == "SCALPEL_BRIDGE_CHECK_DEFAULTED"));
        assert_eq!(
            plan.set,
            vec![
                ("HOME".to_owned(), "/h".to_owned()),
                ("X".to_owned(), String::new()),
                ("UNBOUND_ELECTRON_FROGLIGHT_ARGS".to_owned(), r#"["--a","--b","--c d"]"#.to_owned()),
            ],
            "an empty own value is not set; a setting's is"
        );
        let plain = run_env(&|_: &str| None, &[], None);
        assert!(!plain.remove.iter().any(|n| n == "UNBOUND_ELECTRON_BRIDGE_CHECK"));
        assert!(plain.set.is_empty());
    }

    #[test]
    fn a_poll_gives_at_most_its_lines_oldest_first_and_keeps_the_rest() {
        let mut state = State::default();
        push_event(&mut state, Event::Log { id: 1, lines: vec!["a".into()] });
        push_event(&mut state, Event::Log { id: 1, lines: (0..600).map(|i| i.to_string()).collect() });
        push_event(&mut state, Event::Exit { id: 1, code: Some(0), signal: None, stopped: false });
        assert_eq!(state.events.len(), 2, "a run's lines join its last ones");
        let first = take_events(&mut state);
        assert_eq!(first.len(), 1);
        let Event::Log { lines, .. } = &first[0] else { panic!() };
        assert_eq!(lines.len(), MAX_POLL_LINES);
        assert_eq!(lines[0], "a");
        let second = take_events(&mut state);
        assert_eq!(second.len(), 2);
        let Event::Log { lines, .. } = &second[0] else { panic!() };
        assert_eq!(lines.len(), 101);
        assert_eq!(second[1].to_json(), r#"{"type":"unbound-exit","id":1,"code":0,"signal":null,"stopped":false}"#);
        assert!(take_events(&mut state).is_empty());
        assert_eq!(state.queued_lines, 0);
        // Past the queue's bound, lines are counted and the count said.
        push_event(&mut state, Event::Log { id: 2, lines: (0..MAX_QUEUED_LINES + 5).map(|i| i.to_string()).collect() });
        let polled = take_events(&mut state);
        let Event::Log { lines, .. } = &polled[0] else { panic!() };
        assert!(lines[0].contains("5 lines"), "{lines:?}");
    }

    #[test]
    fn events_are_the_contracts_json() {
        let started = Event::Started { id: 7, pid: 42, dir: PathBuf::from("d"), home: PathBuf::from("h") };
        assert_eq!(started.to_json(), r#"{"type":"unbound-started","id":7,"pid":42,"dir":"d","home":"h"}"#);
        let log = Event::Log { id: 7, lines: vec!["a \"b\"".into()] };
        assert_eq!(log.to_json(), r#"{"type":"unbound-log","id":7,"lines":["a \"b\""]}"#);
        let failed = Event::Failed { id: 7, message: "no".into() };
        assert_eq!(failed.to_json(), r#"{"type":"unbound-failed","id":7,"message":"no"}"#);
        let killed = Event::Exit { id: 7, code: None, signal: Some("SIGKILL".into()), stopped: true };
        assert_eq!(killed.to_json(), r#"{"type":"unbound-exit","id":7,"code":null,"signal":"SIGKILL","stopped":true}"#);
    }

    #[test]
    fn only_an_absolute_existing_script_may_be_the_launcher() {
        let dir = folder("launcher");
        let script = dir.join("unbound-electron.js");
        std::fs::write(&script, b"").unwrap();
        let node = dir.join(if cfg!(windows) { "node.exe" } else { "node" });
        std::fs::write(&node, b"").unwrap();
        assert!(UnboundAccess::new(&script, Some(&node)).is_ok());
        assert!(UnboundAccess::new(Path::new("unbound-electron.js"), Some(&node)).is_err(), "relative");
        assert!(UnboundAccess::new(&dir.join("missing.js"), Some(&node)).is_err(), "missing");
        assert!(UnboundAccess::new(&node, Some(&node)).is_err(), "not a script");
        assert!(UnboundAccess::new(&script, Some(Path::new("node"))).is_err(), "a relative node");
        let mut access = UnboundAccess::new(&script, Some(&node)).unwrap();
        assert_eq!(operate(&mut access, "available", "").unwrap(), "true");
        assert!(operate(&mut access, "run", "").unwrap_err().contains("no verb"));
        assert_eq!(operate(&mut access, "poll", "").unwrap(), "[]");
        assert_eq!(operate(&mut access, "stop", "12").unwrap(), "ok", "a run that is not going: nothing to stop");
        assert!(operate(&mut access, "stop", "twelve").is_err());
        assert!(operate(&mut access, "start", "{}").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Polls until `done` says the events are enough (10 s at most).
    fn poll_until(access: &mut UnboundAccess, done: impl Fn(&[Json]) -> bool) -> Vec<Json> {
        let mut all = Vec::new();
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(20) {
            let answer = operate(access, "poll", "").unwrap();
            all.extend(json::parse(&answer).unwrap().array().iter().cloned());
            if done(&all) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        all
    }

    fn of_type<'a>(events: &'a [Json], kind: &str) -> Vec<&'a Json> {
        events.iter().filter(|e| e.get("type").and_then(Json::str) == Some(kind)).collect()
    }

    /// A start end to end with the Node on PATH (skipped without one): a stand-in launcher prints what it was given;
    /// the archive is unpacked, its siblings reachable, the run's variables set, its exit said and its folder removed.
    #[test]
    fn a_run_starts_on_the_launcher_and_is_cleaned_once_it_exits() {
        let Some(node) = find_on_path("node") else {
            eprintln!("no node on PATH: skipped");
            return;
        };
        let bundle = bundle_with_asar("run");
        let launcher = bundle.join("launcher.cjs");
        // A macOS run under /tmp reports its working directory under
        // /private/tmp. Compare the actual directories on both sides.
        std::fs::write(
            &launcher,
            "const fs=require('fs'),path=require('path');const app=process.argv[2];\
             if (process.platform==='darwin') { const h=process.env.HOME,t=require('node:os').tmpdir();\
             console.log('short ipc '+(t===path.join(h,'tmp') && Buffer.byteLength(t)+60<104 && fs.statSync(t).isDirectory()\
             && process.env.CFFIXED_USER_HOME===h && process.env.USERPROFILE===h)); }\
             console.log('app '+path.basename(app));\
             console.log('main '+fs.readFileSync(path.join(app,'main.js'),'utf8').trim());\
             console.log('icon '+fs.readFileSync(path.join(process.env.UNBOUND_ELECTRON_RESOURCES,'icon.png'),'utf8'));\
             console.log('pak '+fs.readFileSync(path.join(process.env.UNBOUND_ELECTRON_RESOURCES,'locales','en.pak'),'utf8'));\
             console.log('packaged '+process.env.UNBOUND_ELECTRON_PACKAGED+' setting '+process.env.MY_SETTING);\
             console.log('args '+process.env.UNBOUND_ELECTRON_FROGLIGHT_ARGS);\
             console.error('cwd is home '+(fs.realpathSync(process.cwd())===fs.realpathSync(process.env.HOME)));\
             process.exit(3);\n",
        )
        .unwrap();
        let scratch = folder("run-scratch");
        let mut access = UnboundAccess::new(&launcher, Some(&node)).unwrap().with_scratch(scratch.clone());
        let request = format!(
            "{{\"id\":5,\"bundle\":{},\"settings\":{{\"args\":[\"--cpu\"],\"env\":{{\"MY_SETTING\":\"on\"}}}},\"vscode\":false}}",
            quote(&shown(&bundle))
        );
        assert_eq!(operate(&mut access, "start", &request).unwrap(), "{\"ok\":true}");
        let events = poll_until(&mut access, |all| !of_type(all, "unbound-exit").is_empty() || !of_type(all, "unbound-failed").is_empty());
        assert!(of_type(&events, "unbound-failed").is_empty(), "{events:?}");
        let started = of_type(&events, "unbound-started");
        assert_eq!(started.len(), 1, "{events:?}");
        assert_eq!(started[0].get("id").and_then(Json::int), Some(5));
        assert!(started[0].get("pid").and_then(Json::int).unwrap() > 0);
        let dir = PathBuf::from(started[0].get("dir").and_then(Json::str).unwrap());
        assert!(dir.starts_with(&scratch));
        let lines: Vec<String> = of_type(&events, "unbound-log")
            .iter()
            .flat_map(|e| e.get("lines").unwrap().array().iter().map(|l| l.str().unwrap().to_owned()))
            .collect();
        #[cfg(target_os = "macos")]
        assert!(lines.iter().any(|l| l == "short ipc true"), "{lines:?}");
        for wanted in ["app app.asar", "main console.log('hi')", "icon png", "pak pak", "packaged 1 setting on", "args [\"--cpu\"]", "cwd is home true"] {
            assert!(lines.iter().any(|l| l == wanted), "{wanted:?} not in {lines:?}");
        }
        let exit = of_type(&events, "unbound-exit")[0];
        assert_eq!(exit.get("code").and_then(Json::int), Some(3));
        assert_eq!(exit.get("stopped").and_then(Json::boolean), Some(false));
        assert!(!dir.exists(), "the scratch folder is removed once the run exits");
        assert!(bundle.join("resources").join("icon.png").exists(), "the app's own files stay");
        assert!(bundle.join("resources").join("locales").join("en.pak").exists());
        assert!(access.running().is_empty());
        let _ = std::fs::remove_dir_all(&bundle);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// A run stopped: its tree ends, its exit says it was stopped, its folder is removed.
    #[test]
    fn a_run_stopped_ends_and_is_cleaned() {
        let Some(node) = find_on_path("node") else {
            eprintln!("no node on PATH: skipped");
            return;
        };
        let bundle = bundle_with_asar("stop");
        let launcher = bundle.join("launcher.cjs");
        std::fs::write(&launcher, "console.log('up');setInterval(()=>{},1000);\n").unwrap();
        let scratch = folder("stop-scratch");
        let mut access = UnboundAccess::new(&launcher, Some(&node)).unwrap().with_scratch(scratch.clone());
        let request = format!("{{\"id\":9,\"bundle\":{},\"settings\":null,\"vscode\":false}}", quote(&shown(&bundle)));
        operate(&mut access, "start", &request).unwrap();
        assert!(operate(&mut access, "start", &request).unwrap_err().contains("going already"));
        let events = poll_until(&mut access, |all| {
            of_type(all, "unbound-log").iter().any(|e| e.get("lines").unwrap().array().iter().any(|l| l.str() == Some("up")))
                || !of_type(all, "unbound-failed").is_empty()
        });
        assert!(of_type(&events, "unbound-failed").is_empty(), "{events:?}");
        let dir = PathBuf::from(of_type(&events, "unbound-started")[0].get("dir").and_then(Json::str).unwrap());
        assert!(dir.exists());
        assert_eq!(operate(&mut access, "stop", "9").unwrap(), "ok");
        let events = poll_until(&mut access, |all| !of_type(all, "unbound-exit").is_empty());
        let exit = of_type(&events, "unbound-exit");
        assert_eq!(exit.len(), 1, "{events:?}");
        assert_eq!(exit[0].get("stopped").and_then(Json::boolean), Some(true));
        assert!(!dir.exists(), "the scratch folder is removed once it has exited");
        let _ = std::fs::remove_dir_all(&bundle);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// A start whose bundle has no app fails, said as an event, and leaves no folder.
    #[test]
    fn a_start_without_an_app_fails_as_an_event() {
        let dir = folder("fail");
        let script = dir.join("unbound-electron.js");
        std::fs::write(&script, b"").unwrap();
        let node = dir.join(if cfg!(windows) { "node.exe" } else { "node" });
        std::fs::write(&node, b"").unwrap();
        let scratch = folder("fail-scratch");
        let mut access = UnboundAccess::new(&script, Some(&node)).unwrap().with_scratch(scratch.clone());
        let request = format!("{{\"id\":1,\"bundle\":{}}}", quote(&shown(&dir.join("nothing"))));
        assert_eq!(operate(&mut access, "start", &request).unwrap(), "{\"ok\":true}");
        let events = poll_until(&mut access, |all| !of_type(all, "unbound-failed").is_empty());
        let failed = of_type(&events, "unbound-failed");
        assert_eq!(failed.len(), 1, "{events:?}");
        assert!(failed[0].get("message").and_then(Json::str).unwrap().contains("not a folder"));
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    #[test]
    fn only_known_foreign_macos_prebuild_files_are_optional() {
        for (arch, active, foreign) in [("aarch64", "arm64", "x64"), ("x86_64", "x64", "arm64")] {
            for name in ["index.js", "package.json", &format!("darwin_{foreign}/koffi.node")] {
                assert!(foreign_macos_prebuild(&format!("node_modules/@koromix/koffi-darwin-{foreign}/{name}"), arch));
            }
            for name in ["spawn-helper", "pty.node"] {
                assert!(foreign_macos_prebuild(&format!("node_modules/node-pty/prebuilds/darwin-{foreign}/{name}"), arch));
                assert!(!foreign_macos_prebuild(&format!("node_modules/node-pty/prebuilds/darwin-{active}/{name}"), arch));
            }
            assert!(!foreign_macos_prebuild(&format!("node_modules/@koromix/koffi-darwin-{active}/index.js"), arch));
            for cpu in ["arm64", "x64"] {
                for name in ["index.js", "package.json", &format!("linux_{cpu}/koffi.node"), &format!("musl_{cpu}/koffi.node")] {
                    assert!(foreign_macos_prebuild(&format!("node_modules/@koromix/koffi-linux-{cpu}/{name}"), arch));
                }
                for name in ["pty.node", "conpty.node", "conpty_console_list.node"] {
                    assert!(foreign_macos_prebuild(&format!("node_modules/node-pty/prebuilds/win32-{cpu}/{name}"), arch));
                }
            }
        }
        for path in [
            "node_modules/@koromix/koffi-darwin-x64/private.js",
            "node_modules/@koromix/koffi-darwin-x64/darwin_arm64/koffi.node",
            "node_modules/node-pty/prebuilds/darwin-x64/../pty.node",
            "node_modules/node-pty/prebuilds/darwin-x64-alt/pty.node",
            "node_modules/node-pty/prebuilds/linux-arm64/pty.node",
            "node_modules/other/prebuilds/darwin-x64/pty.node",
            "node_modules/node-pty/build/Release/pty.node",
        ] {
            assert!(!foreign_macos_prebuild(path, "aarch64"), "{path}");
        }
        assert!(!foreign_macos_prebuild("node_modules/@koromix/koffi-linux-x64/index.js", "unknown"));
    }

    #[cfg(all(target_os = "macos", any(target_arch = "aarch64", target_arch = "x86_64")))]
    #[test]
    fn macos_skips_only_absent_foreign_sources_and_counts_the_bytes_actually_copied() {
        let dir = folder("pruned-prebuilds");
        let archive = dir.join("app.asar");
        let foreign = "node_modules/@koromix/koffi-linux-x64/index.js";
        let active = if cfg!(target_arch = "aarch64") {
            "node_modules/node-pty/prebuilds/darwin-arm64/pty.node"
        } else {
            "node_modules/node-pty/prebuilds/darwin-x64/pty.node"
        };
        write_asar(&archive, &[(foreign, b"old"), (active, b"a")], &[foreign, active], &[]);
        let root = dir.join("app.asar.unpacked");
        std::fs::write(root.join(active), b"real").unwrap();
        let blocked = dir.join("blocked");
        std::fs::create_dir_all(blocked.join(foreign)).unwrap();
        assert!(extract_asar(&archive, &blocked, &|| false).unwrap_err().contains(foreign));
        let all = dir.join("all");
        assert_eq!(extract_asar(&archive, &all, &|| false).unwrap(), (2, 7));
        assert_eq!(std::fs::read(all.join(foreign)).unwrap(), b"old");
        std::fs::remove_file(root.join(foreign)).unwrap();
        let out = dir.join("out");
        assert_eq!(extract_asar(&archive, &out, &|| false).unwrap(), (1, 4));
        assert!(!out.join(foreign).exists());
        assert_eq!(std::fs::read(out.join(active)).unwrap(), b"real");
        std::fs::remove_file(root.join(active)).unwrap();
        assert!(extract_asar(&archive, &dir.join("required"), &|| false).unwrap_err().contains(active));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn macos_unpacked_source_checks_reject_links_and_traversal() {
        use std::os::unix::fs::symlink;
        let dir = folder("unpacked-links");
        let root = dir.join("app.asar.unpacked");
        let path = "node_modules/node-pty/prebuilds/win32-x64/pty.node";
        assert!(pruned_macos_source(&root, path).is_err());
        std::fs::create_dir_all(&root).unwrap();
        assert!(pruned_macos_source(&root, "../outside").is_err());
        assert!(pruned_macos_source(&root, "unknown.js").is_err());
        symlink(dir.join("missing"), root.join("node_modules")).unwrap();
        assert!(pruned_macos_source(&root, path).is_err());
        std::fs::remove_file(root.join("node_modules")).unwrap();
        std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
        symlink(dir.join("missing"), root.join(path)).unwrap();
        assert!(pruned_macos_source(&root, path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
