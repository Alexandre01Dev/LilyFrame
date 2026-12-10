//! std.system's host: what a page's Froglet logic may read of the machine, for Scalpel (an inspector of the memory of
//! trees of processes). Security class A: it reads other processes. Every verb reads; none starts, stops, signals or
//! writes to another process. Refused unless the host granted `system` (FrogLight's `--grant system`, never inferred
//! from the page), and every argument is checked here, whatever the library sent.
//!
//! The page library asks with operation 190 of its host function (`froglet/dom.rs`): `text` the verb, `text2` its
//! argument; the answer is JSON, the same on every system, that the Froglet side (`std.system`) decodes into its
//! records (a figure not read is `null`). A refusal is said (status 1, its reason as text).
//!
//! | Verb | Argument | Answer |
//! |---|---|---|
//! | `available` | | `true` |
//! | `self` | | this process's pid |
//! | `processes` | | `[{pid, ppid, started, cpuNs, rss, privateBytes, threads, name, executable, command}]` (`started` ms since 1970) |
//! | `environments` | pids | `[{pid, name, value}]`, for the two variables Scalpel reads only ([`ENVIRONMENT`]) |
//! | `footprints` | pids | `[{pid, name, categories: [{category, dirty, clean, regions}]}]` (smaps; Windows: private bytes and GPU; macOS: the physical footprint) |
//! | `memory` | pids`;`gpu pids | `[{pid, footprint, gpu}]` (`gpu` null for a pid not in the second list) |
//! | `counters` | pids | `[{pid, cpuNs, threads, diskRead, diskWritten, gpuNs}]` |
//! | `bridge` | pids | `[{pid, path}]`: the JS bridge a process maps (Linux; none elsewhere: Windows lists modules only for a handle that may read memory) |
//! | `machine` | | `{cpu, cores, memory, gpus: [name]}` |
//! | `stats` | folder | `{"<file>": <its JSON>, …}`: the heap and window files of a folder an `environments` answer named, or this process's own environment ([`STATS_FILES`]); opened without following a link (`process_files.rs`) |
//! | `running` | pid | `true` or `false` |
//! | `clock` | | `{epochMs, offsetMinutes}` (the local time's offset from UTC) |
//! | `settings.get` | name | the setting's text as it was put (not JSON-quoted), empty when none |
//! | `settings.put` | name`\n`text | `true` |
//!
//! Bounds: [`MAX_PIDS`] pids a call, [`MAX_ANSWER`] bytes an answer, [`MAX_SETTING`] bytes a setting,
//! [`STATS_FILES`] files of at most [`MAX_STATS_FILE`] bytes from a stats folder. A pid list is decimal pids separated by
//! commas, each from 1 to 2^31 - 1. A setting's name is 1 to 32 of `a-z`, `0-9`, `-`.

#[cfg(windows)]
use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The most pids one call reads.
pub const MAX_PIDS: usize = 4096;
/// The longest answer: a larger one is refused rather than cut (a table cut would read as processes gone).
pub const MAX_ANSWER: usize = super::dom::MAX_DOM_TEXT;
/// The largest setting kept.
pub const MAX_SETTING: usize = 64 << 10;
/// The most files read from a stats folder.
pub const STATS_FILES: usize = 256;
/// The most stats folders kept as named by `environments` answers.
pub const STATS_FOLDERS: usize = 64;
/// The longest stats folder's path.
pub const MAX_FOLDER_PATH: usize = 4096;
/// The most settings a page keeps.
pub const MAX_SETTINGS: usize = 64;
/// The largest file of /proc read (a process's smaps: a few MB for the largest).
pub const MAX_PROC_FILE: u64 = 64 << 20;
/// The largest stats file read.
pub const MAX_STATS_FILE: usize = 1 << 20;
/// The only variables of another process's environment ever answered: where unbound-electron's isolates write their
/// heaps and FrogLight its windows' frames (Scalpel reads those files). No other is, whatever the page asks.
pub const ENVIRONMENT: [&str; 2] = ["UNBOUND_ELECTRON_HEAP_STATS", "FROGLIGHT_STATS"];

/// The channel a page's std.system answers come back on when asked `later`: "<ticket>\n<1 or 0>\n<answer or why>".
pub const LATER_CHANNEL: &str = "std.system";

type LaterAnswers = std::sync::Arc<std::sync::Mutex<Vec<(u64, Result<String, String>)>>>;

/// std.system's verbs read on a thread of the host's (`later`): the page asks and goes on (its first frame is never
/// held by the machine's reading: Scalpel's list of processes took 0.2 to 0.7 s), the answers wait here for a pump.
/// One thread, started at the first ask, reads them in the order asked; the access is the page's, behind its lock.
#[derive(Default)]
pub struct Later {
    sender: Option<std::sync::mpsc::Sender<(u64, String, String)>>,
    answers: LaterAnswers,
    in_flight: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    next: u64,
}

impl Later {
    /// Asks `verb` of the machine on the reading thread: its ticket, which its answer will carry.
    pub fn ask(&mut self, access: std::sync::Arc<std::sync::Mutex<SystemAccess>>, verb: String, argument: String) -> u64 {
        use std::sync::atomic::Ordering;
        self.next += 1;
        let ticket = self.next;
        if self.sender.is_none() {
            let (sender, receiver) = std::sync::mpsc::channel::<(u64, String, String)>();
            let (answers, in_flight) = (self.answers.clone(), self.in_flight.clone());
            let started = std::thread::Builder::new().name("std.system".into()).spawn(move || {
                for (ticket, verb, argument) in receiver {
                    let answer = {
                        let mut access = access.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        operate(&mut access, &verb, &argument)
                    };
                    answers.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((ticket, answer));
                    in_flight.fetch_sub(1, Ordering::AcqRel);
                    crate::pty::wake_host_loop();
                }
            });
            if started.is_err() {
                let answer = Err("std.system: the host could not start its reading thread.".to_owned());
                self.answers.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((ticket, answer));
                return ticket;
            }
            self.sender = Some(sender);
        }
        self.in_flight.fetch_add(1, Ordering::AcqRel);
        if let Some(sender) = &self.sender
            && sender.send((ticket, verb, argument)).is_err()
        {
            self.in_flight.fetch_sub(1, Ordering::AcqRel);
            let answer = Err("std.system: the host's reading thread stopped.".to_owned());
            self.answers.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((ticket, answer));
        }
        ticket
    }

    /// The answers read since the last pump, in the order they were read.
    pub fn take(&self) -> Vec<(u64, Result<String, String>)> {
        std::mem::take(&mut *self.answers.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// Whether an answer is being read or waits for a pump.
    pub fn pending(&self) -> bool {
        self.in_flight.load(std::sync::atomic::Ordering::Acquire) > 0
            || !self.answers.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_empty()
    }
}

/// A page granted std.system: where its settings are kept, and the system's state its reads keep (Windows' counters).
pub struct SystemAccess {
    /// The folder of this application's settings (LilyFrame's data folder, `froglet/<library>`); None: no settings.
    settings: Option<PathBuf>,
    /// Where `/proc` is read from (a copy of one, for the tests).
    #[cfg_attr(not(any(target_os = "linux", target_os = "android")), allow(dead_code))]
    proc_root: PathBuf,
    #[cfg(windows)]
    windows: super::process_windows::State,
    /// Windows' table read last, by pid (memory and footprints are read from it).
    #[cfg(windows)]
    table: Vec<Row>,
    /// The stats folders `stats` may read: those this process's own environment names, and those an `environments`
    /// answer named (the values of [`ENVIRONMENT`]'s variables). No other folder, whatever the page asks.
    folders: StatsFolders,
}

/// The stats folders `stats` may read: this process's own, and the last [`STATS_FOLDERS`] an `environments` answer
/// named (the oldest named forgotten first), each an absolute path without `..`.
#[derive(Default)]
pub struct StatsFolders {
    own: Vec<String>,
    named: std::collections::VecDeque<String>,
}

impl StatsFolders {
    /// Whether `folder` may be read.
    pub fn allows(&self, folder: &str) -> bool {
        self.own.iter().any(|f| f == folder) || self.named.iter().any(|f| f == folder)
    }

    /// `folder`, named by a process's environment, now readable (the latest named, kept the longest); a path that no
    /// stats folder can be is not kept.
    pub fn name(&mut self, folder: &str) {
        if !is_folder_path(folder) || self.own.iter().any(|f| f == folder) {
            return;
        }
        self.named.retain(|f| f != folder);
        self.named.push_back(folder.to_string());
        while self.named.len() > STATS_FOLDERS {
            self.named.pop_front();
        }
    }
}

/// The settings folder's name of the library `library` of the site at `site`: `<library>-<16 hex digits>`, the digits
/// FNV-1a's of the site's real path (links resolved; the path as given when it cannot be).
pub fn settings_folder(library: &str, site: &Path) -> String {
    let real = std::fs::canonicalize(site).unwrap_or_else(|_| site.to_path_buf());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in real.as_os_str().as_encoded_bytes() {
        hash = (hash ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{library}-{hash:016x}")
}

/// An absolute path without `..` nor NUL, [`MAX_FOLDER_PATH`] bytes at most.
fn is_folder_path(folder: &str) -> bool {
    let path = Path::new(folder);
    !folder.is_empty()
        && folder.len() <= MAX_FOLDER_PATH
        && path.is_absolute()
        && !path.components().any(|c| matches!(c, std::path::Component::ParentDir))
        && !folder.contains('\0')
}

impl SystemAccess {
    /// std.system for the library `library` of the site at `site` (its settings in LilyFrame's data folder,
    /// `froglet/<library>-<the site's key>`: two sites' libraries of one name never share their settings).
    pub fn for_site(library: &str, site: &Path) -> SystemAccess {
        let settings = crate::approvals::data_folder()
            .filter(|_| is_name(library, 64))
            .map(|d| d.join("froglet").join(settings_folder(library, site)));
        SystemAccess::with(settings, PathBuf::from("/proc"))
    }

    /// std.system with its settings in `settings` and `/proc` read at `proc_root` (the tests' copies).
    pub fn with(settings: Option<PathBuf>, proc_root: PathBuf) -> SystemAccess {
        SystemAccess {
            settings,
            proc_root,
            #[cfg(windows)]
            windows: super::process_windows::State::including_self(),
            #[cfg(windows)]
            table: Vec::new(),
            folders: StatsFolders {
                own: ENVIRONMENT.iter().filter_map(|v| std::env::var(v).ok()).filter(|f| is_folder_path(f)).collect(),
                named: Default::default(),
            },
        }
    }
}

/// A process of the table.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub pid: u32,
    pub ppid: u32,
    /// When it started, ms since 1970 (0 when unknown).
    pub started_ms: i64,
    pub cpu_ns: i64,
    pub rss: i64,
    /// Private bytes (Windows); -1 where not read.
    pub private: i64,
    /// The private working set (Windows: the private pages in RAM now, Task Manager's Memory column); -1 where not read.
    pub private_ws: i64,
    pub threads: i64,
    pub name: String,
    pub executable: String,
    pub command: String,
}

/// A footprint's category: dirty (and swapped) bytes, clean bytes, how many mappings.
#[derive(Clone, Debug, PartialEq)]
pub struct Category {
    pub category: String,
    pub dirty: i64,
    pub clean: i64,
    pub regions: i64,
}

/// What a verb answers, or why it is refused.
pub fn operate(access: &mut SystemAccess, verb: &str, argument: &str) -> Result<String, String> {
    let answer = match verb {
        "available" => "true".to_string(),
        "self" => std::process::id().to_string(),
        "processes" => list(processes(access)?, |out, r| row_json(out, &r))?,
        "environments" => {
            let mut found = Vec::new();
            for pid in pids(argument)? {
                found.extend(environment(access, pid).into_iter().map(|(name, value)| (pid, name, value)));
            }
            for (_, _, folder) in &found {
                access.folders.name(folder);
            }
            list(found, |out, (pid, name, value)| {
                let _ = write!(out, "{{\"pid\":{pid},\"name\":{},\"value\":{}}}", quote(&name), quote(&value));
            })?
        }
        "footprints" => {
            let found = footprints(access, &pids(argument)?);
            list(found, |out, (pid, name, categories)| {
                let _ = write!(out, "{{\"pid\":{pid},\"name\":{},\"categories\":", quote(&name));
                out.push_str(&list(categories.into_iter().take(64), |out, c| {
                    let _ = write!(
                        out,
                        "{{\"category\":{},\"dirty\":{},\"clean\":{},\"regions\":{}}}",
                        quote(&c.category),
                        c.dirty,
                        c.clean,
                        c.regions
                    );
                }).unwrap_or_else(|_| "[]".into()));
                out.push('}');
            })?
        }
        "memory" => {
            let (all, gpu) = argument.split_once(';').unwrap_or((argument, ""));
            let (all, gpu) = (pids(all)?, pids(gpu)?);
            list(memory(access, &all, &gpu), |out, (pid, footprint, gpu, resident)| {
                let _ = write!(out, "{{\"pid\":{pid},\"footprint\":{footprint},\"gpu\":{},\"resident\":{}}}", number(gpu), number(resident));
            })?
        }
        "counters" => list(counters(access, &pids(argument)?), |out, (pid, c)| {
            let _ = write!(
                out,
                "{{\"pid\":{pid},\"cpuNs\":{},\"threads\":{},\"diskRead\":{},\"diskWritten\":{},\"gpuNs\":{}}}",
                number(c[0]),
                number(c[1]),
                number(c[2]),
                number(c[3]),
                number(c[4])
            );
        })?,
        "bridge" => list(bridge(access, &pids(argument)?), |out, (pid, path)| {
            let _ = write!(out, "{{\"pid\":{pid},\"path\":{}}}", quote(&path));
        })?,
        "machine" => machine_json(machine(access))?,
        "stats" => {
            if !access.folders.allows(argument) {
                return Err("std.system: stats reads only a folder a process's environment named (ask environments first)".into());
            }
            stats(argument)?
        }
        "running" => {
            let pid = pids(argument)?;
            let [pid] = pid.as_slice() else {
                return Err("std.system: running takes one pid".into());
            };
            running(access, *pid).to_string()
        }
        "clock" => {
            let (ms, offset) = clock();
            format!("{{\"epochMs\":{ms},\"offsetMinutes\":{offset}}}")
        }
        "settings.get" => {
            let (folder, file) = setting(access, argument)?;
            let Some(open) = super::process_files::Folder::open(&folder) else { return Ok(String::new()) };
            match open.read(&file, MAX_SETTING as u64) {
                super::process_files::Found::Missing => String::new(),
                super::process_files::Found::Data(bytes) => String::from_utf8(bytes).map_err(|_| format!("std.system: the setting '{argument}' is not UTF-8"))?,
                super::process_files::Found::Refused => {
                    return Err(format!("std.system: the setting '{argument}' is not read (larger than {MAX_SETTING} bytes, or not a plain file)"));
                }
            }
        }
        "settings.put" => {
            let (name, text) = argument.split_once('\n').ok_or("std.system: settings.put takes a name, a line end and the text")?;
            if text.len() > MAX_SETTING {
                return Err(format!("std.system: a setting holds {MAX_SETTING} bytes at most"));
            }
            let (folder, file) = setting(access, name)?;
            std::fs::create_dir_all(&folder).map_err(|e| format!("std.system: the settings folder cannot be made: {e}"))?;
            let open = super::process_files::Folder::open(&folder).ok_or("std.system: the settings folder is not a plain folder")?;
            let kept = open.names(&folder, is_setting_file);
            if kept.len() >= MAX_SETTINGS && !kept.contains(&file) {
                return Err(format!("std.system: a page keeps {MAX_SETTINGS} settings at most"));
            }
            // (Written beside, then renamed: a setting is never left half written, never written through a link.)
            open.write(&file, &format!(".{name}.partial"), text.as_bytes()).map_err(|e| format!("std.system: the setting '{name}' cannot be written: {e}"))?;
            "true".to_string()
        }
        other => return Err(format!("std.system: no verb '{}'", said(&other.chars().take(32).collect::<String>()))),
    };
    within_bound(verb, answer)
}

/// An answer, refused when larger than [`MAX_ANSWER`] bytes (every verb's, whatever built it).
fn within_bound(verb: &str, answer: String) -> Result<String, String> {
    if too_big(answer.len()) {
        return Err(format!("std.system: the answer to '{verb}' is larger than {MAX_ANSWER} bytes"));
    }
    Ok(answer)
}

/// A process of the table as JSON (`started` null when unknown).
fn row_json(out: &mut String, r: &Row) {
    let started = if r.started_ms > 0 { r.started_ms } else { -1 };
    let _ = write!(
        out,
        "{{\"pid\":{},\"ppid\":{},\"started\":{},\"cpuNs\":{},\"rss\":{},\"privateBytes\":{},\"privateWorkingSet\":{},\"threads\":{},\"name\":{},\"executable\":{},\"command\":{}}}",
        r.pid,
        r.ppid,
        number(started),
        number(r.cpu_ns),
        number(r.rss),
        number(r.private),
        number(r.private_ws),
        number(r.threads),
        quote(&r.name),
        quote(&r.executable),
        quote(&r.command)
    );
}

/// The machine's figures as JSON: what was not read is null.
fn machine_json(items: Vec<(String, String)>) -> Result<String, String> {
    let (mut cpu, mut cores, mut bytes, mut gpus) = ("null".to_string(), -1i64, -1i64, Vec::new());
    for (key, value) in items {
        match key.as_str() {
            "cpu" => cpu = quote(&value),
            "cores" => cores = value.parse().unwrap_or(-1),
            "memory" => bytes = value.parse().unwrap_or(-1),
            _ => gpus.push(value),
        }
    }
    Ok(format!(
        "{{\"cpu\":{cpu},\"cores\":{},\"memory\":{},\"gpus\":{}}}",
        number(cores),
        number(bytes),
        list(gpus, |out, name| out.push_str(&quote(&name)))?
    ))
}

/// A JSON array of `items`, each written by `write`; refused as soon as it is larger than [`MAX_ANSWER`] bytes.
fn list<T>(items: impl IntoIterator<Item = T>, mut write: impl FnMut(&mut String, T)) -> Result<String, String> {
    let mut out = String::from("[");
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write(&mut out, item);
        if too_big(out.len()) {
            return Err(too_large());
        }
    }
    out.push(']');
    Ok(out)
}

/// Whether an answer of `bytes` is past [`MAX_ANSWER`] (the one test of the bound, for every verb).
fn too_big(bytes: usize) -> bool {
    bytes > MAX_ANSWER
}

fn too_large() -> String {
    format!("std.system: the answer is larger than {MAX_ANSWER} bytes")
}

/// A figure, or null where it was not read (the readers say -1).
fn number(value: i64) -> String {
    if value < 0 { "null".to_string() } else { value.to_string() }
}

fn quote(text: &str) -> String {
    crate::json::quote(text)
}

/// A name of the page's said back in a refusal: its line ends and tabs made spaces.
fn said(text: &str) -> String {
    text.replace(['\t', '\r', '\n', '\0'], " ")
}

/// Whether `name` is 1 to `max` of `a-z`, `0-9`, `-`, `_`, starting with a letter.
fn is_name(name: &str, max: usize) -> bool {
    !name.is_empty()
        && name.len() <= max
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// The file of the setting `name`: refused for a name that is not one, or without a settings folder.
/// A setting's folder and its file's name there.
fn setting(access: &SystemAccess, name: &str) -> Result<(PathBuf, String), String> {
    if !is_name(name, 32) || name.contains('_') || reserved(name) {
        return Err(format!("std.system: '{}' is no setting's name (1 to 32 of a-z, 0-9 and -)", said(&name.chars().take(40).collect::<String>())));
    }
    let folder = access.settings.as_ref().ok_or("std.system: this host keeps no settings")?;
    Ok((folder.clone(), format!("{name}.json")))
}

/// A name Windows keeps for a device (`con`, `nul`, `com1`…: `con.json` would be the console), refused everywhere.
fn reserved(name: &str) -> bool {
    matches!(name, "con" | "prn" | "aux" | "nul")
        || ["com", "lpt"].iter().any(|p| name.strip_prefix(p).is_some_and(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit()))
}

/// A setting's file (`<name>.json`, a partial one left out).
fn is_setting_file(name: &str) -> bool {
    name.strip_suffix(".json").is_some_and(|n| is_name(n, 32))
}

/// A list of pids: decimal numbers separated by commas, each from 1 to 2^31 - 1, at most [`MAX_PIDS`], none twice
/// (kept in their order). Empty text is no pid.
pub fn pids(text: &str) -> Result<Vec<u32>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for word in text.split(',') {
        let word = word.trim();
        let pid = (!word.is_empty() && word.len() <= 10 && word.bytes().all(|b| b.is_ascii_digit()))
            .then(|| word.parse::<u32>().ok())
            .flatten()
            .filter(|&p| p >= 1 && p <= i32::MAX as u32)
            .ok_or_else(|| format!("std.system: '{}' is no pid", said(&word.chars().take(16).collect::<String>())))?;
        if seen.insert(pid) {
            out.push(pid);
        }
        if out.len() > MAX_PIDS {
            return Err(format!("std.system: {MAX_PIDS} pids a call at most"));
        }
    }
    Ok(out)
}

/// The heap and window files of a stats folder (`<pid>-<thread>.json`, `<pid>-window.json`), as one JSON object by
/// file name; files that are not JSON, larger than [`MAX_STATS_FILE`] or beyond the first [`STATS_FILES`] (by name)
/// are left out. The folder: an absolute path, no `..`, that is a folder (links resolved).
pub fn stats(folder: &str) -> Result<String, String> {
    let path = Path::new(folder);
    if !is_folder_path(folder) {
        return Err("std.system: a stats folder is an absolute path without '..'".into());
    }
    // (Windows: a drive's path only, `C:\...`: no share (`\\server`, `//server`), no device or verbatim path (`\\.\`,
    // `\\?\`), no stream after a name (`x:stream`).)
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let on_a_drive = matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)));
        if !on_a_drive || folder.get(2..).is_some_and(|rest| rest.contains(':')) {
            return Err("std.system: a stats folder is on this machine's disks (no share, no device path)".into());
        }
    }
    // (The folder opened without following a link; each file through it, without following one, bounded.)
    let Some(open) = super::process_files::Folder::open(path) else { return Ok("{}".into()) };
    let mut names = open.names(path, is_stats_file);
    names.sort();
    names.truncate(STATS_FILES);
    let mut out = String::from("{");
    for name in names {
        let super::process_files::Found::Data(bytes) = open.read(&name, MAX_STATS_FILE as u64) else { continue };
        let Ok(text) = String::from_utf8(bytes) else { continue };
        // (Written again from what was parsed: the answer is JSON whatever the file held.)
        let Some(value) = crate::json::parse(&text) else { continue };
        if out.len() > 1 {
            out.push(',');
        }
        out.push_str(&crate::json::quote(&name));
        out.push(':');
        out.push_str(&crate::json::stringify(&value));
        if too_big(out.len()) {
            return Err(too_large());
        }
    }
    out.push('}');
    Ok(out)
}

/// `<pid>-<thread>.json` or `<pid>-window.json`.
fn is_stats_file(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".json") else { return false };
    let Some((pid, rest)) = stem.split_once('-') else { return false };
    let digits = |s: &str| !s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit());
    digits(pid) && (rest == "window" || digits(rest))
}

/// Now: ms since 1970, and the local time's offset from UTC in minutes (east positive).
pub fn clock() -> (i64, i64) {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    (ms, local_offset_minutes(ms / 1000))
}

#[cfg(unix)]
fn local_offset_minutes(seconds: i64) -> i64 {
    // (struct tm as glibc, musl, bionic and macOS lay it out: nine ints, then tm_gmtoff and tm_zone.)
    #[repr(C)]
    struct Tm {
        fields: [i32; 9],
        gmtoff: std::ffi::c_long,
        zone: *const std::ffi::c_char,
    }
    unsafe extern "C" {
        fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
        fn tzset();
    }
    // SAFETY: a zeroed tm localtime_r fills; tzset reads TZ once more (a change of zone while running).
    let mut tm: Tm = unsafe { std::mem::zeroed() };
    unsafe { tzset() };
    let t = seconds;
    if unsafe { localtime_r(&t, &mut tm) }.is_null() {
        return 0;
    }
    (tm.gmtoff as i64) / 60
}

#[cfg(windows)]
fn local_offset_minutes(_seconds: i64) -> i64 {
    #[repr(C)]
    struct TimeZoneInformation {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: [u16; 8],
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: [u16; 8],
        daylight_bias: i32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTimeZoneInformation(info: *mut TimeZoneInformation) -> u32;
    }
    // SAFETY: a zeroed TIME_ZONE_INFORMATION the call fills.
    let mut info: TimeZoneInformation = unsafe { std::mem::zeroed() };
    let id = unsafe { GetTimeZoneInformation(&mut info) };
    let bias = match id {
        2 => info.bias + info.daylight_bias,
        1 => info.bias + info.standard_bias,
        0 => info.bias,
        _ => return 0,
    };
    -(bias as i64)
}

#[cfg(not(any(unix, windows)))]
fn local_offset_minutes(_seconds: i64) -> i64 {
    0
}

// ---- The table, by system ----

#[cfg(any(target_os = "linux", target_os = "android"))]
fn processes(access: &mut SystemAccess) -> Result<Vec<Row>, String> {
    Ok(linux::processes(&access.proc_root))
}

#[cfg(windows)]
fn processes(access: &mut SystemAccess) -> Result<Vec<Row>, String> {
    let mut text = String::new();
    access.windows.processes(&mut text);
    access.table = windows_rows(&text);
    Ok(access.table.clone())
}

#[cfg(target_os = "macos")]
fn processes(_access: &mut SystemAccess) -> Result<Vec<Row>, String> {
    macos::processes()
}

#[cfg(not(any(target_os = "linux", target_os = "android", windows, target_os = "macos")))]
fn processes(_access: &mut SystemAccess) -> Result<Vec<Row>, String> {
    Err("std.system: no process table on this system".into())
}

/// Windows' table (`process_windows::State::processes`) as rows: FILETIME and 100 ns made ms since 1970 and ns.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_rows(text: &str) -> Vec<Row> {
    // (FILETIME counts 100 ns since 1601: 11 644 473 600 s before 1970.)
    const EPOCH_DIFF_MS: i64 = 11_644_473_600_000;
    let mut rows = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.splitn(11, '\t').collect();
        if f.len() != 11 {
            continue;
        }
        let n = |i: usize| f[i].trim().parse::<i64>().ok();
        let (Some(pid), Some(ppid)) = (n(0).filter(|&p| p >= 0 && p <= u32::MAX as i64), n(1).filter(|&p| p >= 0 && p <= u32::MAX as i64)) else { continue };
        let created = n(2).unwrap_or(0);
        rows.push(Row {
            pid: pid as u32,
            ppid: ppid as u32,
            started_ms: if created > 0 { created / 10_000 - EPOCH_DIFF_MS } else { 0 },
            cpu_ns: n(3).unwrap_or(0).saturating_mul(100),
            rss: n(4).unwrap_or(0),
            private: n(5).unwrap_or(-1),
            private_ws: n(6).unwrap_or(-1),
            threads: n(7).unwrap_or(0),
            name: f[8].to_string(),
            executable: f[9].to_string(),
            command: f[10].to_string(),
        });
    }
    rows.sort_by_key(|r| r.pid);
    rows
}

// ---- Environments, footprints, memory, counters, the bridge, the machine ----

fn environment(access: &SystemAccess, pid: u32) -> Vec<(String, String)> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        linux::environment(&access.proc_root, pid)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = access;
        macos::environment(pid)
    }
    #[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos")))]
    {
        // (Windows gives no other process's environment without reading its memory.)
        let _ = (access, pid);
        Vec::new()
    }
}

/// Each process's footprint (a process gone is left out). Windows: the table and the GPU's counters read once for
/// all the pids.
fn footprints(access: &mut SystemAccess, pids: &[u32]) -> Vec<(u32, String, Vec<Category>)> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        pids.iter().filter_map(|&pid| linux::footprint(&access.proc_root, pid).map(|(n, c)| (pid, n, c))).collect()
    }
    #[cfg(windows)]
    {
        if pids.iter().any(|pid| !access.table.iter().any(|r| r.pid == *pid)) {
            let _ = processes(access);
        }
        let (gpu, adapter) = if pids.is_empty() { (HashMap::new(), -1) } else { windows_gpu(access) };
        let mut out = Vec::new();
        for &pid in pids {
            let Some(r) = access.table.iter().find(|r| r.pid == pid) else { continue };
            let mut categories = vec![Category { category: "private memory".into(), dirty: r.private.max(0), clean: 0, regions: 0 }];
            if let Some(&figures) = gpu.get(&pid) {
                with_windows_gpu(&mut categories, figures, adapter);
            }
            out.push((pid, r.name.clone(), categories));
        }
        out
    }
    #[cfg(target_os = "macos")]
    {
        let _ = access;
        pids.iter().filter_map(|&pid| macos::footprint(pid).map(|(n, c)| (pid, n, c))).collect()
    }
    #[cfg(not(any(target_os = "linux", target_os = "android", windows, target_os = "macos")))]
    {
        let _ = (access, pids);
        Vec::new()
    }
}

/// The GPU's memory as categories of a footprint, biggest first.
#[cfg_attr(not(any(windows, target_os = "linux", target_os = "android")), allow(dead_code))]
fn with_gpu(categories: &mut Vec<Category>, dedicated: i64, shared: i64) {
    if dedicated > 0 {
        categories.push(Category { category: "GPU dedicated memory".into(), dirty: dedicated, clean: 0, regions: 0 });
    }
    if shared > 0 {
        categories.push(Category { category: "GPU shared memory".into(), dirty: shared, clean: 0, regions: 0 });
    }
    categories.sort_by(|a, b| b.dirty.cmp(&a.dirty));
}

/// Windows' GPU memory as categories of a footprint: what the process committed on the GPU (Total Committed, its own
/// allocations: counted), then what it references there, dedicated and shared (Dedicated and Shared Usage), as detail
/// only: clean, so not counted, since they include other processes' shared allocations and one allocation opened many
/// times, and can pass the adapter's whole memory. Each is capped at the adapters' usage (`adapter`, dedicated and
/// shared together; -1 when not read), its category saying so when it is.
#[cfg_attr(not(windows), allow(dead_code))]
fn with_windows_gpu(categories: &mut Vec<Category>, (dedicated, shared, committed): (i64, i64, i64), adapter: i64) {
    if committed > 0 {
        categories.push(Category { category: "GPU memory (committed)".into(), dirty: committed, clean: 0, regions: 0 });
    }
    for (name, bytes) in [("GPU dedicated memory referenced", dedicated), ("GPU shared memory referenced", shared)] {
        if bytes <= 0 {
            continue;
        }
        let (bytes, category) = if adapter >= 0 && bytes > adapter {
            (adapter, format!("{name} (capped at the adapters' usage)"))
        } else {
            (bytes, name.to_string())
        };
        categories.push(Category { category, dirty: 0, clean: bytes, regions: 0 });
    }
    categories.sort_by(|a, b| b.dirty.cmp(&a.dirty).then(b.clean.cmp(&a.clean)));
}

/// process_windows' `gpu_memory` lines: each process's (dedicated, shared, committed) bytes, and the adapters' usage
/// together (dedicated and shared; -1 when the counters said nothing).
#[cfg_attr(not(windows), allow(dead_code))]
fn gpu_memory_of(text: &str) -> (std::collections::HashMap<u32, (i64, i64, i64)>, i64) {
    let mut out: std::collections::HashMap<u32, (i64, i64, i64)> = std::collections::HashMap::new();
    let mut adapter = -1i64;
    for line in text.lines() {
        let mut w = line.split_whitespace();
        let first = w.next().unwrap_or("");
        let numbers: Vec<i64> = w.map(|v| v.parse::<i64>().unwrap_or(0).max(0)).collect();
        if first == "adapter" {
            if numbers.len() >= 2 {
                adapter = adapter.max(0) + numbers[0] + numbers[1];
            }
            continue;
        }
        let (Ok(pid), [d, s, c, ..]) = (first.parse::<u32>(), numbers.as_slice()) else { continue };
        let e = out.entry(pid).or_default();
        e.0 += d;
        e.1 += s;
        e.2 += c;
    }
    (out, adapter)
}

#[cfg(windows)]
fn windows_gpu(access: &mut SystemAccess) -> (HashMap<u32, (i64, i64, i64)>, i64) {
    let mut text = String::new();
    access.windows.gpu_memory(&mut text);
    gpu_memory_of(&text)
}

/// Each process's footprint for the list, and the GPU's part of it for `gpu`'s (-1 for the others): Linux's
/// smaps_rollup (its private dirty pages and swap) and the DRM clients' dedicated memory; Windows' private bytes and
/// the GPU's memory. Then what of it is in RAM now where the system says (Windows: the private working set, Task
/// Manager's Memory column; -1 elsewhere). A process gone is left out.
fn memory(access: &mut SystemAccess, all: &[u32], gpu: &[u32]) -> Vec<(u32, i64, i64, i64)> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        linux::memory(&access.proc_root, all, gpu).into_iter().map(|(p, f, g)| (p, f, g, -1)).collect()
    }
    #[cfg(windows)]
    {
        let _ = processes(access);
        let (by_gpu, _) = windows_gpu(access);
        let wanted: HashSet<u32> = gpu.iter().copied().collect();
        let mut out = Vec::new();
        for &pid in all {
            let Some(r) = access.table.iter().find(|r| r.pid == pid) else { continue };
            // (What it committed on the GPU, its own allocations: not Dedicated + Shared Usage, which count what it
            // references, others' included, and can pass the adapter's memory: with_windows_gpu.)
            let (_, _, committed) = by_gpu.get(&pid).copied().unwrap_or((0, 0, 0));
            out.push((pid, r.private.max(0) + committed, if wanted.contains(&pid) { committed } else { -1 }, r.private_ws));
        }
        out
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (access, gpu);
        macos::memory(all).into_iter().map(|(p, f, g)| (p, f, g, -1)).collect()
    }
    #[cfg(not(any(target_os = "linux", target_os = "android", windows, target_os = "macos")))]
    {
        let _ = (access, all, gpu);
        Vec::new()
    }
}

/// CPU ns, threads, disk read and written, GPU ns, by pid (-1 where not read).
fn counters(access: &mut SystemAccess, pids: &[u32]) -> Vec<(u32, [i64; 5])> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        linux::counters(&access.proc_root, pids)
    }
    #[cfg(windows)]
    {
        let _ = processes(access);
        let mut engines = String::new();
        access.windows.engines(&mut engines);
        let mut gpu: HashMap<u32, i64> = HashMap::new();
        for line in engines.lines() {
            let mut w = line.split_whitespace();
            if let (Some(pid), Some(v)) = (w.next().and_then(|v| v.parse::<u32>().ok()), w.next().and_then(|v| v.parse::<i64>().ok())) {
                *gpu.entry(pid).or_default() += v.saturating_mul(100);
            }
        }
        pids.iter()
            .filter_map(|&pid| access.table.iter().find(|r| r.pid == pid).map(|r| (pid, [r.cpu_ns, r.threads, -1, -1, gpu.get(&pid).copied().unwrap_or(-1)])))
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        let _ = access;
        macos::counters(pids)
    }
    #[cfg(not(any(target_os = "linux", target_os = "android", windows, target_os = "macos")))]
    {
        let _ = (access, pids);
        Vec::new()
    }
}

/// The JS bridge's path, for each of these processes that maps it.
fn bridge(access: &SystemAccess, pids: &[u32]) -> Vec<(u32, String)> {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        linux::bridge(&access.proc_root, pids)
    }
    // (Windows lists a process's modules only through a handle that may read its memory, PROCESS_VM_READ, which
    // std.system never asks for: no bridge is said there. Nor on macOS.)
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        let _ = (access, pids);
        Vec::new()
    }
}

/// The machine: its CPU's name, cores, memory, its GPUs' names.
fn machine(access: &SystemAccess) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        let info = super::process_files::read_system(&access.proc_root.join("cpuinfo"), 1 << 20)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        if let Some(name) = info.lines().find_map(|l| l.strip_prefix("model name").and_then(|r| r.split_once(':')).map(|(_, v)| v.trim().to_string())) {
            out.push(("cpu".into(), name));
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let _ = access;
    if cores > 0 {
        out.push(("cores".into(), cores.to_string()));
    }
    let mb = crate::memory::machine_memory_mb();
    if mb > 0 {
        out.push(("memory".into(), (mb << 20).to_string()));
    }
    #[cfg(windows)]
    {
        let mut text = String::new();
        super::process_windows::machine(&mut text);
        for line in text.lines() {
            if let Some(name) = line.strip_prefix("gpu ") {
                out.push(("gpu".into(), name.split_whitespace().collect::<Vec<_>>().join(" ")));
            }
        }
    }
    out
}

fn running(access: &SystemAccess, pid: u32) -> bool {
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        access.proc_root.join(pid.to_string()).join("stat").exists()
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    {
        let _ = access;
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn kill(pid: i32, signal: i32) -> i32;
            }
            // (Signal 0 sends nothing: it says whether the process is there; EPERM, another user's, is there too.)
            // SAFETY: kill with signal 0 checks only.
            if unsafe { kill(pid as i32, 0) } == 0 {
                return true;
            }
            std::io::Error::last_os_error().raw_os_error() == Some(1)
        }
        #[cfg(windows)]
        {
            super::process_windows::running(pid)
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = pid;
            false
        }
    }
}

// ---- Linux: /proc ----

#[cfg(any(target_os = "linux", target_os = "android", test))]
pub mod linux {
    use super::{Category, Row};
    use std::collections::{BTreeMap, HashSet};
    use std::path::Path;

    /// The most of a process's environment read (Linux's ARG_MAX for arguments and environment together).
    const MAX_ENVIRON: usize = 2 << 20;

    /// The kernel's clock ticks per second (USER_HZ: 100 wherever Linux runs for a desktop).
    const TICKS: i64 = 100;

    fn read(root: &Path, parts: &[&str]) -> Option<String> {
        let mut p = root.to_path_buf();
        for part in parts {
            p.push(part);
        }
        let bytes = super::super::process_files::read_system(&p, super::MAX_PROC_FILE)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// When the machine started, ms since 1970 (/proc/stat's btime).
    fn boot_ms(root: &Path) -> i64 {
        read(root, &["stat"])
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("btime ").and_then(|v| v.trim().parse::<i64>().ok())))
            .map_or(0, |s| s * 1000)
    }

    /// A `Key:   123 kB` line's number of a status or smaps text.
    fn kb(text: &str, key: &str) -> Option<i64> {
        text.lines().find_map(|l| {
            let rest = l.strip_prefix(key)?.strip_prefix(':')?;
            rest.split_whitespace().next()?.parse::<i64>().ok()
        })
    }

    /// The processes of /proc, the kernel's threads left out (PF_KTHREAD in stat's flags), by pid.
    pub fn processes(root: &Path) -> Vec<Row> {
        let boot = boot_ms(root);
        let Ok(entries) = std::fs::read_dir(root) else { return Vec::new() };
        let mut rows = Vec::new();
        for e in entries.flatten() {
            let Some(n) = e.file_name().to_str().map(str::to_string) else { continue };
            let Ok(pid) = n.parse::<u32>() else { continue };
            if n.starts_with('0') || pid == 0 {
                continue;
            }
            let Some(stat) = read(root, &[&n, "stat"]) else { continue };
            // (The command's name, in parentheses, may hold spaces and parentheses: the fields start after its last one.)
            let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else { continue };
            if close < open || close + 2 > stat.len() {
                continue;
            }
            let name = stat[open + 1..close].to_string();
            let f: Vec<&str> = stat[close + 2..].split(' ').collect();
            let num = |i: usize| f.get(i).and_then(|v| v.trim().parse::<i64>().ok());
            let Some(ppid) = num(1) else { continue };
            if num(6).unwrap_or(0) & 0x20_0000 != 0 {
                continue;
            }
            let status = read(root, &[&n, "status"]).unwrap_or_default();
            let cmdline = read(root, &[&n, "cmdline"]).unwrap_or_default();
            let argv: Vec<&str> = cmdline.split('\0').collect();
            let mut argv: Vec<&str> = argv.into_iter().collect();
            while argv.last() == Some(&"") {
                argv.pop();
            }
            let command = if argv.is_empty() { format!("[{name}]") } else { argv.join(" ").split_whitespace().collect::<Vec<_>>().join(" ") };
            let executable = std::fs::read_link(root.join(&n).join("exe")).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            rows.push(Row {
                pid,
                ppid: ppid.clamp(0, u32::MAX as i64) as u32,
                started_ms: if boot > 0 { boot + num(19).unwrap_or(0) * 1000 / TICKS } else { 0 },
                cpu_ns: (num(11).unwrap_or(0) + num(12).unwrap_or(0)).saturating_mul(1_000_000_000 / TICKS),
                rss: kb(&status, "VmRSS").unwrap_or(0) * 1024,
                private: -1,
                private_ws: -1,
                threads: kb(&status, "Threads").unwrap_or(0),
                name,
                executable,
                command,
            });
        }
        rows.sort_by_key(|r| r.pid);
        rows
    }

    /// The variables of [`super::ENVIRONMENT`] in a process's environment (its owner's, or root's to read).
    /// (Read into one buffer that never grows, then cleared: the rest of the environment is not left in memory.)
    pub fn environment(root: &Path, pid: u32) -> Vec<(String, String)> {
        use std::io::Read as _;
        let mut buffer = vec![0u8; MAX_ENVIRON];
        let mut filled = 0;
        if let Ok(mut file) = std::fs::File::open(root.join(pid.to_string()).join("environ")) {
            // (A full buffer reads as 0 bytes, which ends the loop: an environment larger is cut at MAX_ENVIRON.)
            while let Ok(n @ 1..) = file.read(&mut buffer[filled..]) {
                filled += n;
            }
        }
        let mut out = Vec::new();
        for entry in buffer[..filled].split(|&b| b == 0) {
            let Some(at) = entry.iter().position(|&b| b == b'=') else { continue };
            let (name, value) = (&entry[..at], &entry[at + 1..]);
            let Some(&known) = super::ENVIRONMENT.iter().find(|v| v.as_bytes() == name) else { continue };
            if !out.iter().any(|(n, _): &(String, String)| n == known) {
                out.push((known.to_string(), String::from_utf8_lossy(value).into_owned()));
            }
        }
        for b in &mut buffer[..filled] {
            // SAFETY: a byte of the buffer, written so that the clearing is not optimised away.
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        out
    }

    /// A mapping of smaps, by its name: the footprint category its dirty pages are counted in (None: none, [vdso]…).
    pub fn category(name: &str, executable: &HashSet<String>) -> Option<String> {
        if name == "[heap]" {
            return Some("malloc heap".into());
        }
        if name == "[stack]" || name.strip_prefix("[stack:").and_then(|r| r.strip_suffix(']')).is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())) {
            return Some("Stack".into());
        }
        if matches!(name, "[vdso]" | "[vvar]" | "[vvar_vclock]" | "[vsyscall]" | "[uprobes]") {
            return None;
        }
        let anon = name.strip_prefix("[anon_shmem:").or_else(|| name.strip_prefix("[anon:")).and_then(|r| r.strip_suffix(']'));
        if let Some(label) = anon {
            let lower = label.to_ascii_lowercase();
            if lower.contains("partition_alloc") || lower.contains("partitionalloc") {
                return Some("PartitionAlloc".into());
            }
            if ["malloc", "jemalloc", "tcmalloc", "scudo"].iter().any(|w| lower.contains(w)) {
                return Some("malloc arena".into());
            }
            if is_v8(&lower) {
                return Some("V8 heap".into());
            }
            if lower.contains("stack") {
                return Some("Stack".into());
            }
            return Some(format!("anon: {label}").chars().take(48).collect());
        }
        if name.is_empty() {
            return Some("anonymous".into());
        }
        let gpu_device = ["/dev/dri", "/dev/nvidia", "/dev/kfd", "/dev/mali", "/dev/kgsl", "/dev/accel"].iter().any(|p| name.starts_with(p))
            || ["anon_inode:drm", "anon_inode:i915", "anon_inode:amdgpu", "anon_inode:dmabuf", "/dmabuf"].iter().any(|p| name.starts_with(p));
        if gpu_device {
            return Some("graphics (GPU driver)".into());
        }
        if name.starts_with("/memfd:") || name.starts_with("/SYSV") || name.starts_with("/dev/shm/") {
            return Some("shared memory".into());
        }
        if name.starts_with('/') {
            return Some(if executable.contains(name) || is_library(name) { "library data" } else { "mapped file" }.into());
        }
        Some(if name.starts_with('[') { name.to_string() } else { "mapped file".into() })
    }

    /// `\bv8\b|v8[:_ ]|\bjs\b`, as scalpel-proc.cjs reads an anonymous mapping's label.
    fn is_v8(lower: &str) -> bool {
        let bytes = lower.as_bytes();
        let word = |at: usize, len: usize| {
            let before = at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
            let after = at + len >= bytes.len() || !(bytes[at + len].is_ascii_alphanumeric() || bytes[at + len] == b'_');
            before && after
        };
        for (at, _) in lower.match_indices("v8") {
            if word(at, 2) || matches!(bytes.get(at + 2), Some(b':' | b'_' | b' ')) {
                return true;
            }
        }
        lower.match_indices("js").any(|(at, _)| word(at, 2))
    }

    /// `\.so(\.\d+)*( \(deleted\))?$`.
    fn is_library(name: &str) -> bool {
        let name = name.strip_suffix(" (deleted)").unwrap_or(name);
        let mut rest = name;
        loop {
            if rest.ends_with(".so") {
                return true;
            }
            match rest.rfind('.') {
                Some(dot) if dot + 1 < rest.len() && rest[dot + 1..].bytes().all(|b| b.is_ascii_digit()) => rest = &rest[..dot],
                _ => return false,
            }
        }
    }

    /// A smaps mapping's first line: `start-end perms offset dev inode [name]`; its permissions and name.
    fn mapping_head(line: &str) -> Option<(&str, &str)> {
        let mut rest = line;
        let mut take = || {
            let r = rest.trim_start_matches(' ');
            let end = r.find(char::is_whitespace).unwrap_or(r.len());
            let (w, after) = r.split_at(end);
            rest = after;
            w
        };
        let range = take();
        let (a, b) = range.split_once('-')?;
        if a.is_empty() || b.is_empty() || !a.bytes().chain(b.bytes()).all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let perms = take();
        if perms.len() != 4 {
            return None;
        }
        let (_offset, _dev, inode) = (take(), take(), take());
        if inode.is_empty() || !inode.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        Some((perms, rest.trim()))
    }

    /// A process's footprint from its smaps and status (VmPTE): each mapping's private dirty pages and swap (its
    /// proportional share where the kernel gives SwapPss) by category, biggest first, empty ones left out.
    pub fn smaps(text: &str, status: &str) -> Vec<Category> {
        let mut executable = HashSet::new();
        for line in text.lines() {
            if let Some((perms, name)) = mapping_head(line)
                && perms.as_bytes()[2] == b'x'
                && name.starts_with('/')
            {
                executable.insert(name.to_string());
            }
        }
        let mut by: BTreeMap<String, Category> = BTreeMap::new();
        // (category, dirty, clean, swap, swapPss)
        let mut current: Option<(Option<String>, i64, i64, i64, Option<i64>)> = None;
        let flush = |c: &mut Option<(Option<String>, i64, i64, i64, Option<i64>)>, by: &mut BTreeMap<String, Category>| {
            if let Some((Some(category), dirty, clean, swap, swap_pss)) = c.take() {
                let e = by.entry(category.clone()).or_insert(Category { category, dirty: 0, clean: 0, regions: 0 });
                e.dirty += dirty + swap_pss.unwrap_or(swap);
                e.clean += clean;
                e.regions += 1;
            }
        };
        for line in text.lines() {
            if let Some((_, name)) = mapping_head(line) {
                flush(&mut current, &mut by);
                current = Some((category(name, &executable), 0, 0, 0, None));
                continue;
            }
            let Some(c) = current.as_mut() else { continue };
            let Some((key, value)) = line.split_once(':') else { continue };
            let value = value.trim();
            let Some(n) = value.strip_suffix(" kB").and_then(|v| v.trim().parse::<i64>().ok()) else { continue };
            let bytes = n * 1024;
            match key {
                "Private_Dirty" => c.1 = bytes,
                "Private_Clean" => c.2 = bytes,
                "Swap" => c.3 = bytes,
                "SwapPss" => c.4 = Some(bytes),
                _ => {}
            }
        }
        flush(&mut current, &mut by);
        if let Some(pte) = kb(status, "VmPTE").filter(|&v| v > 0) {
            by.insert("page table".into(), Category { category: "page table".into(), dirty: pte * 1024, clean: 0, regions: 0 });
        }
        let mut out: Vec<Category> = by.into_values().filter(|c| c.dirty > 0).collect();
        out.sort_by(|a, b| b.dirty.cmp(&a.dirty).then_with(|| a.category.cmp(&b.category)));
        out
    }

    /// The GPU memory a process's DRM clients hold, each client once: (dedicated, shared, busy ns where the driver
    /// says it).
    pub fn drm(texts: &[String]) -> (i64, i64, Option<i64>) {
        let mut seen = HashSet::new();
        let (mut dedicated, mut shared, mut busy) = (0i64, 0i64, None::<i64>);
        for text in texts {
            let value = |key: &str| text.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(':')).map(|v| v.trim().to_string()));
            let Some(client) = value("drm-client-id").filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())) else { continue };
            let key = format!("{} {} {client}", value("drm-driver").unwrap_or_default(), value("drm-pdev").unwrap_or_default());
            if !seen.insert(key) {
                continue;
            }
            // (drm-total-<region> where the driver gives it, else amdgpu's drm-memory-<region>.)
            let mut regions: BTreeMap<String, (bool, i64)> = BTreeMap::new();
            for line in text.lines() {
                let Some(rest) = line.strip_prefix("drm-") else { continue };
                let (total, rest) = if let Some(r) = rest.strip_prefix("total-") {
                    (true, r)
                } else if let Some(r) = rest.strip_prefix("memory-") {
                    (false, r)
                } else {
                    continue;
                };
                let Some((region, amount)) = rest.split_once(':') else { continue };
                if region.is_empty() || !region.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                    continue;
                }
                let mut words = amount.split_whitespace();
                let Some(n) = words.next().and_then(|v| v.parse::<i64>().ok()) else { continue };
                let unit = match words.next() {
                    None => 1,
                    Some("KiB") => 1 << 10,
                    Some("MiB") => 1 << 20,
                    Some("GiB") => 1 << 30,
                    Some(_) => continue,
                };
                if words.next().is_some() {
                    continue;
                }
                if total || !regions.contains_key(region) {
                    regions.insert(region.to_string(), (total, n.saturating_mul(unit)));
                }
            }
            for (region, (_, bytes)) in regions {
                let base = region.trim_end_matches(|c: char| c.is_ascii_digit());
                if matches!(base, "vram" | "local") {
                    dedicated += bytes;
                } else if matches!(base, "gtt" | "system" | "stolen-system" | "shared") {
                    shared += bytes;
                }
            }
            for line in text.lines() {
                let Some(rest) = line.strip_prefix("drm-engine-") else { continue };
                let Some((engine, v)) = rest.split_once(':') else { continue };
                if !matches!(engine, "gfx" | "render" | "gpu" | "3d" | "fragment") {
                    continue;
                }
                if let Some(ns) = v.trim().strip_suffix(" ns").and_then(|n| n.trim().parse::<i64>().ok()) {
                    busy = Some(busy.unwrap_or(0) + ns);
                }
            }
        }
        (dedicated, shared, busy)
    }

    /// The DRM clients' texts of a process's fdinfo.
    fn drm_of(root: &Path, pid: u32) -> (i64, i64, Option<i64>) {
        let dir = root.join(pid.to_string()).join("fdinfo");
        let Ok(entries) = std::fs::read_dir(&dir) else { return (0, 0, None) };
        let mut texts = Vec::new();
        for e in entries.flatten().take(65_536) {
            if let Some(bytes) = super::super::process_files::read_system(&e.path(), 1 << 16) {
                let t = String::from_utf8_lossy(&bytes);
                if t.contains("drm-client-id") {
                    texts.push(t.into_owned());
                }
            }
        }
        drm(&texts)
    }

    /// A process's footprint: its name, then smaps' categories and the GPU's dedicated memory (its shared part is the
    /// process's own pages, already in them). None for a process gone or one whose memory is not readable.
    pub fn footprint(root: &Path, pid: u32) -> Option<(String, Vec<Category>)> {
        let p = pid.to_string();
        let text = read(root, &[&p, "smaps"]).filter(|t| !t.is_empty())?;
        let status = read(root, &[&p, "status"]).unwrap_or_default();
        let name = status.lines().find_map(|l| l.strip_prefix("Name:")).map(|v| v.trim().to_string()).unwrap_or_default();
        let mut categories = smaps(&text, &status);
        let (dedicated, _, _) = drm_of(root, pid);
        super::with_gpu(&mut categories, dedicated, 0);
        Some((name, categories))
    }

    /// The list's figure: smaps_rollup's private dirty pages and swap (SwapPss where given), plus the GPU's dedicated
    /// memory for `gpu`'s pids.
    pub fn memory(root: &Path, all: &[u32], gpu: &[u32]) -> Vec<(u32, i64, i64)> {
        let wanted: HashSet<u32> = gpu.iter().copied().collect();
        let mut out = Vec::new();
        for &pid in all {
            let Some(rollup) = read(root, &[&pid.to_string(), "smaps_rollup"]).filter(|t| !t.is_empty()) else { continue };
            let swap = if rollup.lines().any(|l| l.starts_with("SwapPss:")) { kb(&rollup, "SwapPss") } else { kb(&rollup, "Swap") };
            let mut footprint = (kb(&rollup, "Private_Dirty").unwrap_or(0) + swap.unwrap_or(0)) * 1024;
            let mut g = -1;
            if wanted.contains(&pid) {
                g = drm_of(root, pid).0;
                footprint += g;
            }
            out.push((pid, footprint, g));
        }
        out
    }

    /// CPU ns, threads, disk read and written (the user's own processes), GPU ns.
    pub fn counters(root: &Path, pids: &[u32]) -> Vec<(u32, [i64; 5])> {
        let rows = processes(root);
        let mut out = Vec::new();
        for &pid in pids {
            let Some(r) = rows.iter().find(|r| r.pid == pid) else { continue };
            let io = read(root, &[&pid.to_string(), "io"]).unwrap_or_default();
            let n = |key: &str| io.lines().find_map(|l| l.strip_prefix(key).and_then(|r| r.strip_prefix(':')).and_then(|v| v.trim().parse::<i64>().ok())).unwrap_or(-1);
            out.push((pid, [r.cpu_ns, r.threads, n("read_bytes"), n("write_bytes"), drm_of(root, pid).2.unwrap_or(-1)]));
        }
        out
    }

    /// The JS bridge (`lilyframe_jsbridge*.so`) among a process's mappings.
    pub fn bridge(root: &Path, pids: &[u32]) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        for &pid in pids {
            let maps = read(root, &[&pid.to_string(), "maps"]).unwrap_or_default();
            for line in maps.lines() {
                let Some(path) = line.split_whitespace().last().filter(|p| p.starts_with('/')) else { continue };
                let file = path.rsplit('/').next().unwrap_or("");
                let stem = file.strip_prefix("lib").unwrap_or(file);
                if stem.starts_with("lilyframe_jsbridge") && file.ends_with(".so") {
                    out.push((pid, path.to_string()));
                    break;
                }
            }
        }
        out
    }
}

/// macOS's KERN_PROCARGS2 buffer (argc, the executable's path and its padding, the arguments, the environment): the
/// arguments joined by spaces, and of the environment only [`ENVIRONMENT`]'s variables.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn procargs(buffer: &[u8]) -> Option<(String, Vec<(String, String)>)> {
    let argc = i32::from_ne_bytes(buffer.get(..4)?.try_into().ok()?).max(0) as usize;
    let mut rest = buffer.get(4..)?;
    // The executable's path, then the NULs that align what follows.
    let end = rest.iter().position(|&b| b == 0)?;
    rest = &rest[end..];
    let start = rest.iter().position(|&b| b != 0).unwrap_or(rest.len());
    rest = &rest[start..];
    let mut words = rest.split(|&b| b == 0);
    let arguments: Vec<String> = words.by_ref().take(argc).map(|w| String::from_utf8_lossy(w).into_owned()).collect();
    let mut environment: Vec<(String, String)> = Vec::new();
    for word in words {
        if word.is_empty() {
            break;
        }
        let Some(at) = word.iter().position(|&b| b == b'=') else { continue };
        let Ok(name) = std::str::from_utf8(&word[..at]) else { continue };
        if ENVIRONMENT.contains(&name) && !environment.iter().any(|(n, _)| n == name) {
            environment.push((name.to_string(), String::from_utf8_lossy(&word[at + 1..]).into_owned()));
        }
    }
    Some((arguments.join(" "), environment))
}

// ---- macOS: libproc (no program launched, no task port taken) ----

/// macOS through libproc and sysctl only: `proc_listallpids`, `proc_pidinfo(PROC_PIDTASKALLINFO)`, `proc_pidpath`,
/// `proc_pid_rusage(RUSAGE_INFO_V4)` and `KERN_PROCARGS2` (a process's arguments, and of its environment only
/// [`ENVIRONMENT`]'s variables, the buffer cleared once read). No program is launched and no task port is asked for
/// (one would give control of the process): a footprint is the kernel's physical footprint, one category.
#[cfg(target_os = "macos")]
mod macos {
    use super::{Category, Row};
    use std::ffi::c_void;

    /// The most pids read at once.
    const MAX_PIDS: usize = 1 << 16;
    /// The largest arguments buffer read (KERN_ARGMAX is 1 MiB on macOS).
    const MAX_ARGS: usize = 1 << 20;

    /// Mach absolute time units as ns (1:1 on Intel, 125/3 on Apple silicon).
    fn ns(ticks: u64) -> i64 {
        // (Declared here: libc's is deprecated for the mach2 crate, a dependency for one call.)
        #[repr(C)]
        struct Timebase {
            numer: u32,
            denom: u32,
        }
        unsafe extern "C" {
            fn mach_timebase_info(info: *mut Timebase) -> libc::c_int;
        }
        let mut base = Timebase { numer: 0, denom: 0 };
        // SAFETY: mach_timebase_info fills the struct it is given.
        if unsafe { mach_timebase_info(&mut base) } != 0 || base.denom == 0 {
            return ticks.min(i64::MAX as u64) as i64;
        }
        ((ticks as u128 * base.numer as u128) / base.denom as u128).min(i64::MAX as u128) as i64
    }

    fn text(chars: &[libc::c_char]) -> String {
        let bytes: Vec<u8> = chars.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn pids() -> Vec<u32> {
        // SAFETY: a null buffer asks how many pids there are.
        let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        if count <= 0 {
            return Vec::new();
        }
        let mut all = vec![0 as libc::c_int; (count as usize + 64).min(MAX_PIDS)];
        let bytes = (all.len() * std::mem::size_of::<libc::c_int>()) as libc::c_int;
        // SAFETY: the buffer holds `bytes` bytes.
        let n = unsafe { libc::proc_listallpids(all.as_mut_ptr() as *mut c_void, bytes) };
        all.truncate(n.max(0) as usize);
        all.into_iter().filter(|&p| p > 0).map(|p| p as u32).collect()
    }

    fn task_info(pid: u32) -> Option<libc::proc_taskallinfo> {
        // SAFETY: proc_taskallinfo is plain data; zeroes are a valid value.
        let mut info: libc::proc_taskallinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_taskallinfo>() as libc::c_int;
        // SAFETY: the buffer is one proc_taskallinfo of `size` bytes.
        let n = unsafe { libc::proc_pidinfo(pid as libc::c_int, libc::PROC_PIDTASKALLINFO, 0, &mut info as *mut _ as *mut c_void, size) };
        (n == size).then_some(info)
    }

    pub fn rusage(pid: u32) -> Option<libc::rusage_info_v4> {
        // SAFETY: rusage_info_v4 is plain data; zeroes are a valid value.
        let mut usage: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
        // SAFETY: the flavor RUSAGE_INFO_V4 fills one rusage_info_v4.
        let r = unsafe { libc::proc_pid_rusage(pid as libc::c_int, libc::RUSAGE_INFO_V4, &mut usage as *mut _ as *mut libc::rusage_info_t) };
        (r == 0).then_some(usage)
    }

    fn path(pid: u32) -> String {
        let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the buffer holds PROC_PIDPATHINFO_MAXSIZE bytes.
        let n = unsafe { libc::proc_pidpath(pid as libc::c_int, buffer.as_mut_ptr() as *mut c_void, buffer.len() as u32) };
        buffer.truncate(n.max(0) as usize);
        String::from_utf8_lossy(&buffer).into_owned()
    }

    /// KERN_PROCARGS2's buffer: argc, the executable's path, its arguments, then its environment. Its arguments
    /// joined by spaces, and of its environment only [`super::ENVIRONMENT`]'s; the buffer is cleared before it goes.
    pub fn arguments(pid: u32) -> Option<(String, Vec<(String, String)>)> {
        let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid as libc::c_int];
        let mut size: libc::size_t = MAX_ARGS;
        let mut buffer = vec![0u8; MAX_ARGS];
        // SAFETY: the buffer holds `size` bytes; sysctl writes at most that and says how many.
        let r = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buffer.as_mut_ptr() as *mut c_void, &mut size, std::ptr::null_mut(), 0) };
        let answer = (r == 0 && size >= 4).then(|| super::procargs(&buffer[..size.min(MAX_ARGS)]));
        for byte in buffer.iter_mut() {
            // SAFETY: a write to a byte of the buffer; volatile so that it is not left out.
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
        answer.flatten()
    }

    pub fn processes() -> Result<Vec<Row>, String> {
        let all = pids();
        if all.is_empty() {
            return Err("std.system: libproc listed no process".into());
        }
        let mut rows = Vec::new();
        for pid in all {
            let Some(info) = task_info(pid) else { continue };
            let executable = path(pid);
            let name = match text(&info.pbsd.pbi_name) {
                n if !n.is_empty() => n,
                _ => text(&info.pbsd.pbi_comm),
            };
            let command = arguments(pid).map(|(a, _)| a).filter(|a| !a.is_empty()).unwrap_or_else(|| executable.clone());
            let started = (info.pbsd.pbi_start_tvsec as i64).saturating_mul(1000) + info.pbsd.pbi_start_tvusec as i64 / 1000;
            rows.push(Row {
                pid,
                ppid: info.pbsd.pbi_ppid,
                started_ms: started,
                cpu_ns: ns(info.ptinfo.pti_total_user.saturating_add(info.ptinfo.pti_total_system)),
                rss: info.ptinfo.pti_resident_size.min(i64::MAX as u64) as i64,
                private: rusage(pid).map_or(-1, |u| u.ri_phys_footprint.min(i64::MAX as u64) as i64),
                private_ws: -1,
                threads: info.ptinfo.pti_threadnum.max(0) as i64,
                name,
                executable,
                command,
            });
        }
        Ok(rows)
    }

    pub fn environment(pid: u32) -> Vec<(String, String)> {
        arguments(pid).map(|(_, e)| e).unwrap_or_default()
    }

    /// The kernel's physical footprint of a process, as one category.
    pub fn footprint(pid: u32) -> Option<(String, Vec<Category>)> {
        let usage = rusage(pid)?;
        let name = task_info(pid).map(|i| text(&i.pbsd.pbi_name)).unwrap_or_default();
        let dirty = usage.ri_phys_footprint.min(i64::MAX as u64) as i64;
        Some((name, vec![Category { category: "physical footprint".into(), dirty, clean: 0, regions: 0 }]))
    }

    pub fn memory(all: &[u32]) -> Vec<(u32, i64, i64)> {
        all.iter().filter_map(|&pid| rusage(pid).map(|u| (pid, u.ri_phys_footprint.min(i64::MAX as u64) as i64, -1))).collect()
    }

    /// CPU ns, threads, disk read and written (-1 for the GPU: not read).
    pub fn counters(pids: &[u32]) -> Vec<(u32, [i64; 5])> {
        pids.iter()
            .filter_map(|&pid| {
                let usage = rusage(pid)?;
                let threads = task_info(pid).map_or(-1, |i| i.ptinfo.pti_threadnum.max(0) as i64);
                let cpu = ns(usage.ri_user_time.saturating_add(usage.ri_system_time));
                let big = |v: u64| v.min(i64::MAX as u64) as i64;
                Some((pid, [cpu, threads, big(usage.ri_diskio_bytesread), big(usage.ri_diskio_byteswritten), -1]))
            })
            .collect()
    }
}

/// The verbs' names, for the tests and the documentation.
pub const VERBS: [&str; 14] = [
    "available", "self", "processes", "environments", "footprints", "memory", "counters", "bridge", "machine", "stats", "running", "clock", "settings.get", "settings.put",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn a_stats_folder_is_on_this_machines_disks() {
        assert!(stats(r"\\server\share\stats").unwrap_err().contains("this machine's disks"));
        assert!(stats(r"\\?\C:\stats").is_err());
        assert!(stats(r"C:\stats:stream").unwrap_err().contains("this machine's disks"));
        assert_eq!(stats(r"C:\no\such\stats\folder").unwrap(), "{}", "a drive's path");
    }

    #[test]
    fn a_read_asked_later_is_answered_on_another_thread_in_the_order_asked() {
        let site = scratch("later");
        let access = std::sync::Arc::new(std::sync::Mutex::new(SystemAccess::for_site("later-test", &site)));
        let mut later = Later::default();
        assert!(!later.pending());
        let first = later.ask(access.clone(), "clock".into(), String::new());
        let second = later.ask(access.clone(), "no-such-verb".into(), String::new());
        assert_eq!((first, second), (1, 2));
        let mut answers = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while answers.len() < 2 && std::time::Instant::now() < deadline {
            answers.extend(later.take());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!later.pending(), "every answer taken");
        assert_eq!(answers.len(), 2);
        assert_eq!(answers[0].0, 1);
        assert!(answers[0].1.as_ref().is_ok_and(|clock| clock.contains("epochMs")), "{:?}", answers[0]);
        assert_eq!(answers[1].0, 2);
        assert!(answers[1].1.is_err(), "an unknown verb is refused, as when asked at once");
    }

    /// A copy of /proc under a scratch folder, for the readers.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lfh-system-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(root: &Path, path: &str, text: &str) {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    const SMAPS: &str = "\
55d0c0a00000-55d0c0a21000 r-xp 00000000 08:01 1234                       /usr/bin/app
Private_Clean:        12 kB
Private_Dirty:         0 kB
55d0c0c21000-55d0c0c23000 rw-p 00021000 08:01 1234                       /usr/bin/app
Private_Dirty:         8 kB
55d0c1000000-55d0c1400000 rw-p 00000000 00:00 0                          [heap]
Private_Dirty:      4096 kB
Swap:                 64 kB
SwapPss:              32 kB
7f0000000000-7f0000100000 rw-p 00000000 00:00 0                          [anon:partition_alloc]
Private_Dirty:      1024 kB
7f0000100000-7f0000200000 rw-p 00000000 00:00 0                          [anon:v8]
Private_Dirty:      2048 kB
7f0000200000-7f0000300000 rw-p 00000000 00:00 0
Private_Dirty:       100 kB
7f0000300000-7f0000301000 rw-s 00000000 00:05 7                          /dev/dri/renderD128
Private_Dirty:         4 kB
7f0000400000-7f0000401000 rw-p 00001000 08:01 99                         /usr/lib/libfoo.so.1.2
Private_Dirty:        16 kB
7f0000500000-7f0000501000 rw-p 00000000 08:01 98                         /home/u/data.bin
Private_Dirty:        20 kB
7ffd00000000-7ffd00021000 rw-p 00000000 00:00 0                          [stack]
Private_Dirty:       132 kB
7ffd00100000-7ffd00102000 r-xp 00000000 00:00 0                          [vdso]
Private_Dirty:         8 kB
";

    #[test]
    fn smaps_says_each_category_as_scalpel_proc_did() {
        let got = linux::smaps(SMAPS, "Name:\tapp\nVmPTE:\t      40 kB\n");
        let find = |c: &str| got.iter().find(|x| x.category == c).map(|x| (x.dirty, x.clean, x.regions));
        // (Swap counted by its proportional share where the kernel gives one.)
        assert_eq!(find("malloc heap"), Some((4096 * 1024 + 32 * 1024, 0, 1)));
        assert_eq!(find("PartitionAlloc"), Some((1024 * 1024, 0, 1)));
        assert_eq!(find("V8 heap"), Some((2048 * 1024, 0, 1)));
        assert_eq!(find("anonymous"), Some((100 * 1024, 0, 1)));
        assert_eq!(find("graphics (GPU driver)"), Some((4 * 1024, 0, 1)));
        // (The executable's written pages are its data; a .so's too; another file is a mapped file.)
        assert_eq!(find("library data"), Some((24 * 1024, 12 * 1024, 3)));
        assert_eq!(find("mapped file"), Some((20 * 1024, 0, 1)));
        assert_eq!(find("Stack"), Some((132 * 1024, 0, 1)));
        assert_eq!(find("page table"), Some((40 * 1024, 0, 0)));
        // ([vdso] is nobody's; a category with no dirty page is left out; biggest first.)
        assert!(got.iter().all(|c| c.dirty > 0 && c.category != "[vdso]"));
        assert!(got.windows(2).all(|w| w[0].dirty >= w[1].dirty));
        assert_eq!(got[0].category, "malloc heap");
    }

    #[test]
    fn mapping_names_take_their_category() {
        let none = HashSet::new();
        let c = |n: &str| linux::category(n, &none);
        assert_eq!(c("[stack:1234]").as_deref(), Some("Stack"));
        assert_eq!(c("[stack:]").as_deref(), Some("[stack:]"));
        assert_eq!(c("[anon:libc_malloc]").as_deref(), Some("malloc arena"));
        assert_eq!(c("[anon_shmem:PartitionAlloc]").as_deref(), Some("PartitionAlloc"));
        assert_eq!(c("[anon:js heap]").as_deref(), Some("V8 heap"));
        assert_eq!(c("[anon:v8_code]").as_deref(), Some("V8 heap"));
        assert_eq!(c("[anon:mjs]").as_deref(), Some("anon: mjs"));
        assert_eq!(c("[anon:thread stack]").as_deref(), Some("Stack"));
        assert_eq!(c("[anon:a very long label that goes on and on and on beyond]").map(|s| s.chars().count()), Some(48));
        assert_eq!(c("/memfd:wayland (deleted)").as_deref(), Some("shared memory"));
        assert_eq!(c("/dev/shm/x").as_deref(), Some("shared memory"));
        assert_eq!(c("anon_inode:i915.gem").as_deref(), Some("graphics (GPU driver)"));
        assert_eq!(c("/usr/lib/libx.so (deleted)").as_deref(), Some("library data"));
        assert_eq!(c("/usr/lib/libx.so.6").as_deref(), Some("library data"));
        assert_eq!(c("/usr/lib/libx.sox").as_deref(), Some("mapped file"));
        assert_eq!(c("/usr/lib/x.so.a").as_deref(), Some("mapped file"));
        assert_eq!(c("[vsyscall]"), None);
        assert_eq!(c("[uprobes]"), None);
        assert_eq!(c("[something]").as_deref(), Some("[something]"));
        assert_eq!(c("weird").as_deref(), Some("mapped file"));
    }

    #[test]
    fn drm_clients_count_once_and_prefer_their_totals() {
        let a = "drm-driver:\tamdgpu\ndrm-pdev:\t0000:03:00.0\ndrm-client-id:\t7\ndrm-memory-vram:\t1024 KiB\ndrm-total-vram:\t2 MiB\ndrm-memory-gtt:\t512 KiB\ndrm-engine-gfx:\t1500 ns\n".to_string();
        let same = a.clone();
        let b = "drm-driver:\ti915\ndrm-client-id:\t9\ndrm-total-system0:\t3 MiB\ndrm-total-local0:\t1 GiB\ndrm-engine-render:\t20 ns\ndrm-engine-video:\t99 ns\ndrm-total-bogus:\t1 TiB\n".to_string();
        let (dedicated, shared, busy) = linux::drm(&[a, same, b, "no client here".into()]);
        assert_eq!(dedicated, 2 * 1024 * 1024 + (1 << 30));
        assert_eq!(shared, 512 * 1024 + 3 * 1024 * 1024);
        assert_eq!(busy, Some(1520));
        assert_eq!(linux::drm(&["drm-client-id:\tx\ndrm-total-vram:\t5\n".into()]), (0, 0, None));
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn fake_proc(name: &str) -> PathBuf {
        let root = scratch(name);
        put(&root, "stat", "cpu  1 2 3\nbtime 1700000000\n");
        put(&root, "cpuinfo", "processor\t: 0\nmodel name\t: Test CPU @ 3 GHz\n");
        // A process whose name holds a parenthesis and a space; its parent; a kernel thread; a gone one.
        put(&root, "100/stat", "100 (we (ird) x) S 1 100 100 0 -1 4194560 0 0 0 0 250 50 0 0 20 0 3 0 12345 0 0\n");
        put(&root, "100/status", "Name:\twe (ird) x\nVmRSS:\t    2048 kB\nThreads:\t3\nVmPTE:\t      8 kB\n");
        put(&root, "100/cmdline", "/usr/bin/app\0--flag\0with\tspace\0\0");
        put(&root, "100/environ", "HOME=/home/u\0FROGLIGHT_STATS=/tmp/stats\0SECRET=x\0UNBOUND_ELECTRON_HEAP_STATS=/tmp/heaps\0FROGLIGHT_STATS=/tmp/second\0");
        put(&root, "100/smaps", SMAPS);
        put(&root, "100/smaps_rollup", "Rss:\t9000 kB\nPrivate_Dirty:\t1000 kB\nSwap:\t50 kB\nSwapPss:\t20 kB\n");
        put(&root, "100/io", "rchar: 5\nread_bytes: 4096\nwrite_bytes: 8192\n");
        put(&root, "100/maps", "7f00-7f01 r-xp 0 08:01 5 /opt/lily/liblilyframe_jsbridge_abc.so\n");
        put(&root, "100/fdinfo/3", "drm-driver:\tx\ndrm-client-id:\t1\ndrm-total-vram:\t4 KiB\ndrm-engine-gfx:\t77 ns\n");
        put(&root, "100/fdinfo/4", "pos:\t0\nflags:\t02\n");
        put(&root, "1/stat", "1 (init) S 0 1 1 0 -1 4194560 0 0 0 0 1 1 0 0 20 0 1 0 1 0 0\n");
        put(&root, "1/status", "Name:\tinit\nVmRSS:\t100 kB\nThreads:\t1\n");
        put(&root, "1/cmdline", "");
        put(&root, "2/stat", "2 (kthreadd) S 0 0 0 0 -1 2129984 0 0 0 0 0 0 0 0 20 0 1 0 1 0 0\n");
        put(&root, "007/stat", "7 (x) S 1 0 0 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 1 0 0\n");
        put(&root, "300/status", "Name:\tgone\n");
        root
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn the_table_reads_proc_as_scalpel_proc_did() {
        let root = fake_proc("table");
        let rows = linux::processes(&root);
        // (The kernel's thread, the one with no stat, a name that is not a pid: left out.)
        assert_eq!(rows.iter().map(|r| r.pid).collect::<Vec<_>>(), vec![1, 100]);
        let r = &rows[1];
        assert_eq!(r.name, "we (ird) x");
        assert_eq!(r.ppid, 1);
        assert_eq!(r.started_ms, 1_700_000_000_000 + 12345 * 10);
        assert_eq!(r.cpu_ns, 300 * 10_000_000);
        assert_eq!(r.rss, 2048 * 1024);
        assert_eq!(r.private, -1);
        assert_eq!(r.threads, 3);
        assert_eq!(r.command, "/usr/bin/app --flag with space");
        // (A process without a command line is said by its name.)
        assert_eq!(rows[0].command, "[init]");
        let mut access = SystemAccess::with(None, root.clone());
        let table = operate(&mut access, "processes", "").unwrap();
        let table = crate::json::parse(&table).unwrap_or_else(|| panic!("{table}"));
        let app = table.array().iter().find(|p| p.get("pid").and_then(|v| v.int()) == Some(100)).unwrap();
        assert_eq!(app.get("command").and_then(|v| v.str()), Some("/usr/bin/app --flag with space"));
        assert!(app.get("privateBytes").is_some_and(|v| v.is_null()), "not read: null");
        assert_eq!(app.get("rss").and_then(|v| v.int()), Some(2048 * 1024));
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn only_scalpels_two_variables_of_another_environment_are_answered() {
        let root = fake_proc("env");
        let mut access = SystemAccess::with(None, root.clone());
        let got = operate(&mut access, "environments", "100,1").unwrap();
        assert_eq!(
            got,
            r#"[{"pid":100,"name":"FROGLIGHT_STATS","value":"/tmp/stats"},{"pid":100,"name":"UNBOUND_ELECTRON_HEAP_STATS","value":"/tmp/heaps"}]"#
        );
        assert!(!got.contains("SECRET") && !got.contains("HOME"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn footprints_memory_counters_and_the_bridge_of_a_process() {
        let root = fake_proc("figures");
        let mut access = SystemAccess::with(None, root.clone());
        let f = operate(&mut access, "footprints", "100,300,555").unwrap();
        assert!(f.contains(r#"{"category":"GPU dedicated memory","dirty":4096,"clean":0,"regions":0}"#), "{f}");
        assert!(f.contains(r#"{"category":"page table","dirty":8192,"clean":0,"regions":0}"#), "{f}");
        // (One process: 300 and 555 are gone or not readable.)
        let f = crate::json::parse(&f).unwrap_or_else(|| panic!("{f}"));
        let found = f.array();
        assert_eq!(found.len(), 1);
        let one = &found[0];
        assert_eq!(one.get("pid").and_then(|v| v.int()), Some(100));
        assert_eq!(one.get("name").and_then(|v| v.str()), Some("we (ird) x"));
        assert!(one.get("categories").unwrap().array().len() > 2);
        // (Without the GPU's part asked, null; with it, added.)
        assert_eq!(
            operate(&mut access, "memory", "100,555").unwrap(),
            format!(r#"[{{"pid":100,"footprint":{},"gpu":null,"resident":null}}]"#, 1020 * 1024)
        );
        assert_eq!(
            operate(&mut access, "memory", "100;100").unwrap(),
            format!(r#"[{{"pid":100,"footprint":{},"gpu":4096,"resident":null}}]"#, 1020 * 1024 + 4096)
        );
        assert_eq!(
            operate(&mut access, "counters", "100").unwrap(),
            r#"[{"pid":100,"cpuNs":3000000000,"threads":3,"diskRead":4096,"diskWritten":8192,"gpuNs":77}]"#
        );
        assert_eq!(operate(&mut access, "bridge", "100,1").unwrap(), r#"[{"pid":100,"path":"/opt/lily/liblilyframe_jsbridge_abc.so"}]"#);
        assert_eq!(operate(&mut access, "running", "100").unwrap(), "true");
        assert_eq!(operate(&mut access, "running", "555").unwrap(), "false");
        let machine = operate(&mut access, "machine", "").unwrap();
        assert!(machine.starts_with(r#"{"cpu":"Test CPU @ 3 GHz","cores":"#), "{machine}");
        assert!(machine.ends_with(r#""gpus":[]}"#), "{machine}");
        assert!(crate::json::parse(&machine).is_some());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn pid_lists_are_checked() {
        assert_eq!(pids("").unwrap(), Vec::<u32>::new());
        assert_eq!(pids(" 3, 1 ,3").unwrap(), vec![3, 1]);
        for bad in ["0", "-1", "1,,2", "2147483648", "99999999999", "1e3", "0x10", "1;2", "a", "1 2", "+5"] {
            assert!(pids(bad).is_err(), "{bad:?} was taken");
        }
        assert_eq!(pids("2147483647").unwrap(), vec![i32::MAX as u32]);
        let many: Vec<String> = (1..=MAX_PIDS as u32).map(|p| p.to_string()).collect();
        assert_eq!(pids(&many.join(",")).unwrap().len(), MAX_PIDS);
        let too_many: Vec<String> = (1..=MAX_PIDS as u32 + 1).map(|p| p.to_string()).collect();
        assert!(pids(&too_many.join(",")).is_err());
        let mut access = SystemAccess::with(None, scratch("pids"));
        assert!(operate(&mut access, "footprints", "1,x").is_err());
        assert!(operate(&mut access, "memory", "1;y").is_err());
        assert!(operate(&mut access, "running", "1,2").is_err());
        assert!(operate(&mut access, "running", "").is_err());
    }

    #[test]
    fn an_unknown_verb_is_refused_and_said_without_its_line_ends() {
        let mut access = SystemAccess::with(None, scratch("verb"));
        let e = operate(&mut access, "kill", "1").unwrap_err();
        assert!(e.contains("no verb 'kill'"), "{e}");
        let e = operate(&mut access, "x\ty\nz", "").unwrap_err();
        assert!(!e.contains('\n') && !e.contains('\t'), "{e:?}");
        for verb in ["spawn", "start", "stop", "signal", "write", "settings", "settings.delete", "Processes", ""] {
            assert!(operate(&mut access, verb, "").is_err(), "{verb} answered");
        }
        assert_eq!(operate(&mut access, "available", "").unwrap(), "true");
        assert_eq!(operate(&mut access, "self", "").unwrap(), std::process::id().to_string());
    }

    #[test]
    fn stats_reads_only_the_heap_and_window_files_within_bounds() {
        let dir = scratch("stats");
        put(&dir, "100-1.json", r#"{"heap":{"used":1}}"#);
        put(&dir, "100-window.json", "{\"what\":\"froglight\"}\n");
        put(&dir, "100-2.json", "not json");
        put(&dir, "secret.json", "{\"x\":1}");
        put(&dir, "100-1.json.bak", "{}");
        put(&dir, "a-1.json", "{}");
        put(&dir, "100-big.json", "{}");
        std::fs::write(dir.join("101-1.json"), format!("{{\"x\":\"{}\"}}", "a".repeat(MAX_STATS_FILE))).unwrap();
        std::fs::create_dir_all(dir.join("102-1.json")).unwrap();
        put(&dir, "103-1.json", "{ \"spaced\" : [ 1 , 2 ] }  ");
        let got = stats(&dir.to_string_lossy()).unwrap();
        assert_eq!(got, r#"{"100-1.json":{"heap":{"used":1}},"100-window.json":{"what":"froglight"},"103-1.json":{"spaced":[1,2]}}"#, "written again as JSON");
        assert!(crate::json::parse(&got).is_some());
        // (Relative, with .., or empty: refused; a folder that is not there: nothing.)
        for bad in ["", "relative/x", "/tmp/../etc"] {
            assert!(stats(bad).is_err(), "{bad:?}");
        }
        let above = format!("{}{}..{}x", dir.to_string_lossy(), std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR);
        assert!(stats(&above).is_err(), "{above}");
        #[cfg(windows)]
        for bad in [r"\\server\share\stats", r"\\?\C:\stats", r"\\.\C:\stats", "//server/share/stats", r"C:stats", r"C:\stats\x:stream", r"\stats"] {
            assert!(stats(bad).is_err(), "{bad:?}");
        }
        let missing = dir.join("no").join("such").join("folder");
        assert_eq!(stats(&missing.to_string_lossy()).unwrap(), "{}");
        assert_eq!(stats(&dir.join("100-1.json").to_string_lossy()).unwrap(), "{}");
        // (At most STATS_FILES files.)
        let many = scratch("stats-many");
        for i in 0..STATS_FILES + 10 {
            put(&many, &format!("{}-1.json", 1000 + i), "{}");
        }
        let got = stats(&many.to_string_lossy()).unwrap();
        assert_eq!(got.matches("-1.json").count(), STATS_FILES);
        // (An answer larger than MAX_ANSWER: refused, not cut.)
        let large = scratch("stats-large");
        let each = MAX_STATS_FILE - 64;
        for i in 0..MAX_ANSWER / each + 2 {
            std::fs::write(large.join(format!("{}-1.json", 2000 + i)), format!("[\"{}\"]", "a".repeat(each))).unwrap();
        }
        let e = stats(&large.to_string_lossy()).unwrap_err();
        assert!(e.contains("larger than"), "{e}");
        let _ = std::fs::remove_dir_all(large);
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(many);
    }

    #[test]
    fn answers_are_bounded_to_the_byte() {
        let push = |out: &mut String, s: String| out.push_str(&s);
        assert!(list(["x".repeat(MAX_ANSWER - 1)], push).is_ok(), "MAX_ANSWER bytes before the bracket");
        assert!(list(["x".repeat(MAX_ANSWER)], push).is_err());
        assert!(list(["x".repeat(MAX_ANSWER / 2), "y".repeat(MAX_ANSWER / 2)], push).is_err(), "refused as it grows");
        assert_eq!(within_bound("v", "x".repeat(MAX_ANSWER)).unwrap().len(), MAX_ANSWER);
        let e = within_bound("v", "x".repeat(MAX_ANSWER + 1)).unwrap_err();
        assert!(e.contains("'v'") && e.contains("larger than"), "{e}");
        assert!(is_setting_file("theme.json") && is_setting_file("a-1.json"));
        for not in [".theme.partial", "notes.txt", "Theme.json", "theme.json.bak", ".json", "1x.json"] {
            assert!(!is_setting_file(not), "{not}");
        }
    }

    #[test]
    fn rows_and_the_machine_say_null_for_what_was_not_read() {
        let row = |started_ms| Row {
            pid: 7, ppid: 1, started_ms, cpu_ns: -1, rss: 4096, private: -1, private_ws: -1, threads: 2, name: "n".into(), executable: "/x".into(), command: "x a".into(),
        };
        let json = |r: Row| {
            let mut out = String::new();
            row_json(&mut out, &r);
            out
        };
        assert_eq!(
            json(row(0)),
            r#"{"pid":7,"ppid":1,"started":null,"cpuNs":null,"rss":4096,"privateBytes":null,"privateWorkingSet":null,"threads":2,"name":"n","executable":"/x","command":"x a"}"#
        );
        assert!(json(row(-5)).contains(r#""started":null"#));
        assert!(json(row(1)).contains(r#""started":1,"#));
        assert!(json(row(1_700_000_000_000)).contains(r#""started":1700000000000,"#));
        assert_eq!(machine_json(Vec::new()).unwrap(), r#"{"cpu":null,"cores":null,"memory":null,"gpus":[]}"#);
        assert_eq!(
            machine_json(vec![("cpu".into(), "C \"1\"".into()), ("cores".into(), "8".into()), ("memory".into(), "x".into()), ("gpu".into(), "G".into()), ("gpu".into(), "H".into())]).unwrap(),
            r#"{"cpu":"C \"1\"","cores":8,"memory":null,"gpus":["G","H"]}"#
        );
    }

    #[test]
    fn settings_are_kept_by_site() {
        let a = scratch("site-a");
        let b = scratch("site-b");
        let (fa, fb) = (settings_folder("scalpel", &a), settings_folder("scalpel", &b));
        assert_ne!(fa, fb, "two sites, two folders");
        assert_eq!(fa, settings_folder("scalpel", &a.join(".")), "one site, one folder");
        assert!(fa.starts_with("scalpel-") && fa.len() == "scalpel-".len() + 16, "{fa}");
        assert!(fa["scalpel-".len()..].bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(settings_folder("other", &a)[..6], fa[..6]);
        // (FNV-1a, 64 bits, of the path as given when it is not there.)
        assert_eq!(settings_folder("scalpel", Path::new("/no/such/site/of/scalpel")), "scalpel-3ddafc259155f388");
        let _ = (std::fs::remove_dir_all(a), std::fs::remove_dir_all(b));
    }

    #[test]
    fn the_stats_folders_named_are_the_last_ones_and_paths() {
        // (An absolute path on this system: `/…` on Unix, `C:\…` on Windows.)
        let root = if cfg!(windows) { "C:" } else { "" };
        let p = |rest: &str| format!("{root}{}", rest.replace('/', std::path::MAIN_SEPARATOR_STR));
        let own = p("/own");
        let mut f = StatsFolders { own: vec![own.clone()], named: Default::default() };
        for bad in ["".to_string(), "relative".to_string(), p("/a/../b"), p("/a\0b")] {
            f.name(&bad);
            assert!(!f.allows(&bad), "{bad:?}");
        }
        f.name(&p(&format!("/{}", "a".repeat(MAX_FOLDER_PATH))));
        assert!(f.named.is_empty(), "too long a path");
        for i in 0..STATS_FOLDERS + 6 {
            f.name(&p(&format!("/s/{i}")));
        }
        assert_eq!(f.named.len(), STATS_FOLDERS);
        assert!(!f.allows(&p("/s/0")) && !f.allows(&p("/s/5")), "the oldest forgotten");
        assert!(f.allows(&p("/s/6")) && f.allows(&p(&format!("/s/{}", STATS_FOLDERS + 5))));
        assert!(f.allows(&own));
        f.name(&p("/s/6"));
        f.name(&p("/s/new"));
        assert!(f.allows(&p("/s/6")), "named again: kept the longest");
        assert!(!f.allows(&p("/s/7")));
        f.name(&own);
        assert_eq!(f.named.len(), STATS_FOLDERS, "its own folder is not named again");
    }

    /// A stats folder is read only when a process's environment named it (or this process's own): never one the page
    /// names by itself, `/etc` or a home folder.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn stats_reads_only_a_folder_an_environment_named() {
        let root = fake_proc("stats-named");
        let mut access = SystemAccess::with(None, root.clone());
        for asked in ["/etc", "/tmp/stats", "/tmp/heaps", "/"] {
            let e = operate(&mut access, "stats", asked).unwrap_err();
            assert!(e.contains("environment named"), "{asked}: {e}");
        }
        operate(&mut access, "environments", "100").unwrap();
        assert_eq!(operate(&mut access, "stats", "/tmp/stats").unwrap(), stats("/tmp/stats").unwrap());
        assert!(operate(&mut access, "stats", "/tmp/heaps").is_ok());
        assert!(operate(&mut access, "stats", "/tmp/stats/").is_err(), "the very text an environment said");
        assert!(operate(&mut access, "stats", "/etc").is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    /// Windows: std.system opens a process for PROCESS_QUERY_LIMITED_INFORMATION only, never a right that reads or
    /// changes its memory or its state (checked in the source, which this machine may not compile).
    #[test]
    fn macos_arguments_keep_only_the_two_variables() {
        let mut buffer = 3i32.to_ne_bytes().to_vec();
        buffer.extend_from_slice(b"/Applications/X.app/x\0\0\0\0x\0--type=renderer\0--lang=fr\0");
        buffer.extend_from_slice(b"HOME=/Users/me\0SECRET=1\0FROGLIGHT_STATS=/tmp/s\0FROGLIGHT_STATS=/tmp/t\0\0junk=1\0");
        let (arguments, environment) = procargs(&buffer).unwrap();
        assert_eq!(arguments, "x --type=renderer --lang=fr");
        assert_eq!(environment, vec![("FROGLIGHT_STATS".to_string(), "/tmp/s".to_string())]);
        assert!(procargs(&[1, 0]).is_none());
        assert_eq!(procargs(&5i32.to_ne_bytes()), None);
        // (Fewer arguments than argc says: those there are, and no environment.)
        let mut short = 4i32.to_ne_bytes().to_vec();
        short.extend_from_slice(b"/x\0x\0");
        assert_eq!(procargs(&short).unwrap().0, "x ");
    }

    #[test]
    fn macos_launches_no_program_and_takes_no_task_port() {
        let source = include_str!("process.rs");
        let macos = &source[source.find("mod macos {").unwrap()..source.find("/// The verbs' names").unwrap()];
        for forbidden in ["Command", "task_for_pid", "mach_vm_", "/bin/", "/usr/bin/", "std::env", "posix_spawn", "execv"] {
            assert!(!macos.contains(forbidden), "{forbidden}");
        }
    }

    #[test]
    fn windows_asks_for_no_right_beyond_limited_query() {
        let source = include_str!("process_windows.rs");
        let code: String = source.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        for right in ["PROCESS_VM_READ", "PROCESS_VM_WRITE", "PROCESS_VM_OPERATION", "PROCESS_QUERY_INFORMATION:", "PROCESS_ALL_ACCESS",
            "PROCESS_TERMINATE", "PROCESS_SUSPEND_RESUME", "PROCESS_DUP_HANDLE", "PROCESS_CREATE_THREAD", "ReadProcessMemory",
            "WriteProcessMemory", "TerminateProcess", "EnumProcessModules", "DebugActiveProcess", "0x1F0FFF", "0x0010", "0x0400"] {
            assert!(!code.contains(right), "process_windows.rs uses {right}");
        }
        let opens: Vec<&str> = code.lines().filter(|l| l.contains("Open::new(")).collect();
        assert!(!opens.is_empty() && opens.iter().all(|l| l.contains("Open::new(PROCESS_QUERY_LIMITED_INFORMATION,")), "{opens:?}");
        assert_eq!(code.matches("OpenProcess(").count(), 2, "OpenProcess declared once and called once, in Open::new");
    }

    #[test]
    fn settings_are_named_bounded_and_kept_in_their_folder() {
        let folder = scratch("settings");
        let mut access = SystemAccess::with(Some(folder.join("app")), scratch("settings-proc"));
        assert_eq!(operate(&mut access, "settings.get", "theme").unwrap(), "");
        assert_eq!(operate(&mut access, "settings.put", "theme\n{\"theme\":\"dark\"}").unwrap(), "true");
        assert_eq!(operate(&mut access, "settings.get", "theme").unwrap(), "{\"theme\":\"dark\"}");
        assert!(folder.join("app").join("theme.json").is_file());
        assert!(!folder.join("app").join(".theme.partial").exists());
        for bad in ["", "../x", "a/b", "A", "x.json", "-x", "1x", "a_b", "con\0", &"x".repeat(33), "théme"] {
            assert!(operate(&mut access, "settings.get", bad).is_err(), "{bad:?} read");
            assert!(operate(&mut access, "settings.put", &format!("{bad}\nx")).is_err(), "{bad:?} written");
        }
        assert!(operate(&mut access, "settings.put", "theme").is_err(), "no line end");
        assert!(operate(&mut access, "settings.put", &format!("big\n{}", "x".repeat(MAX_SETTING + 1))).is_err());
        assert_eq!(operate(&mut access, "settings.put", &format!("big\n{}", "x".repeat(MAX_SETTING))).unwrap(), "true");
        std::fs::write(folder.join("app").join("huge.json"), "x".repeat(MAX_SETTING + 1)).unwrap();
        assert!(operate(&mut access, "settings.get", "huge").is_err());
        // (Windows' device names: refused everywhere.)
        for device in ["con", "prn", "aux", "nul", "com1", "lpt9", "com0"] {
            assert!(operate(&mut access, "settings.put", &format!("{device}\nx")).is_err(), "{device} written");
            assert!(operate(&mut access, "settings.get", device).is_err(), "{device} read");
        }
        for fine in ["console", "com10", "lpt", "nuls"] {
            assert_eq!(operate(&mut access, "settings.put", &format!("{fine}\nx")).unwrap(), "true", "{fine}");
        }
        // (MAX_SETTINGS settings at most: a new one past them refused, one kept still written.)
        let mut i = 0;
        while std::fs::read_dir(folder.join("app")).unwrap().filter(|e| is_setting_file(&e.as_ref().unwrap().file_name().to_string_lossy())).count() < MAX_SETTINGS {
            operate(&mut access, "settings.put", &format!("s{i}\nx")).unwrap();
            i += 1;
        }
        let e = operate(&mut access, "settings.put", "one-more\nx").unwrap_err();
        assert!(e.contains("settings at most"), "{e}");
        assert_eq!(operate(&mut access, "settings.put", "theme\nlight").unwrap(), "true");
        assert_eq!(operate(&mut access, "settings.get", "theme").unwrap(), "light");
        let mut none = SystemAccess::with(None, scratch("settings-none"));
        assert!(operate(&mut none, "settings.get", "theme").is_err());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn the_clock_is_now_and_its_offset_a_real_one() {
        let (ms, offset) = clock();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
        assert!((now - ms).abs() < 5_000);
        assert!((-14 * 60..=14 * 60).contains(&offset), "{offset}");
        let mut access = SystemAccess::with(None, scratch("clock"));
        let answer = operate(&mut access, "clock", "").unwrap();
        assert!(answer.starts_with(r#"{"epochMs":"#) && answer.contains(r#","offsetMinutes":"#), "{answer}");
        assert!(crate::json::parse(&answer).is_some());
    }

    #[test]
    fn windows_gpu_counts_what_a_process_committed_and_caps_what_it_references() {
        // (Voicemod on the PC: 34 GB of Dedicated Usage referenced on a 16 GB card, 210 MB committed.)
        let mb = 1024 * 1024;
        let text = format!("40488 {} {} {}\n7 {} 0 {}\n7 0 0 {}\nadapter {} {}\nnot a line\n", 34_207 * mb, 29 * mb, 210 * mb, 5 * mb, 3 * mb, mb, 15_566 * mb, 100 * mb);
        let (by_pid, adapter) = super::gpu_memory_of(&text);
        assert_eq!(adapter, 15_666 * mb);
        assert_eq!(by_pid[&40488], (34_207 * mb, 29 * mb, 210 * mb));
        assert_eq!(by_pid[&7], (5 * mb, 0, 4 * mb), "a pid on two adapters, summed");
        let mut categories = vec![Category { category: "private memory".into(), dirty: 971 * mb, clean: 0, regions: 0 }];
        super::with_windows_gpu(&mut categories, by_pid[&40488], adapter);
        let names: Vec<(&str, i64, i64)> = categories.iter().map(|c| (c.category.as_str(), c.dirty, c.clean)).collect();
        assert_eq!(names, vec![
            ("private memory", 971 * mb, 0),
            ("GPU memory (committed)", 210 * mb, 0),
            ("GPU dedicated memory referenced (capped at the adapters' usage)", 0, 15_666 * mb),
            ("GPU shared memory referenced", 0, 29 * mb),
        ]);
        // (What the footprint counts, its dirty bytes: the process's own, 971 + 210 MB, not 35 GB.)
        assert_eq!(categories.iter().map(|c| c.dirty).sum::<i64>(), 1181 * mb);
        // (Without the adapters' counters, nothing is capped.)
        let mut uncapped = Vec::new();
        super::with_windows_gpu(&mut uncapped, (2 * mb, 0, 0), -1);
        assert_eq!(uncapped[0].category, "GPU dedicated memory referenced");
        assert_eq!(super::gpu_memory_of("").1, -1);
    }

    #[test]
    fn windows_rows_take_filetime_and_100_ns() {
        // (2020-01-01T00:00:00Z as a FILETIME; 1 s of CPU in 100 ns.)
        let text = "4\t0\t132223104000000000\t10000000\t4096\t8192\t1024\t2\tSystem\t\t\nbad line\n9\t4\t0\tx\t0\t0\tx\t0\tn\te\tc\twith\ttabs\n";
        let rows = windows_rows(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].started_ms, 1_577_836_800_000);
        assert_eq!(rows[0].cpu_ns, 1_000_000_000);
        assert_eq!(rows[0].private, 8192);
        assert_eq!(rows[0].private_ws, 1024);
        assert_eq!(rows[0].threads, 2);
        assert_eq!(rows[0].name, "System");
        assert_eq!(rows[1].private_ws, -1, "a column that is no number is not read");
        assert_eq!(rows[1].started_ms, 0);
        assert_eq!(rows[1].command, "c\twith\ttabs");
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn this_machines_proc_is_read() {
        let mut access = SystemAccess::with(None, PathBuf::from("/proc"));
        let table = operate(&mut access, "processes", "").unwrap();
        let me = std::process::id().to_string();
        assert!(table.contains(&format!(r#"{{"pid":{me},"#)), "this process is in its table");
        assert!(crate::json::parse(&table).is_some(), "the table is JSON");
        let mem = operate(&mut access, "memory", &me).unwrap();
        assert!(mem.starts_with(&format!(r#"[{{"pid":{me},"footprint":"#)), "{mem}");
        let f = operate(&mut access, "footprints", &me).unwrap();
        assert!(f.matches(r#""category":"#).count() > 2, "{f}");
    }

    /// Windows and macOS, on the machine the tests run on (the PC, a Mac): this process is in the table with a real
    /// footprint, counters and its parent; the machine has cores and memory; a pid nobody has does not run.
    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn this_machine_is_read() {
        let mut access = SystemAccess::with(None, PathBuf::new());
        let table = operate(&mut access, "processes", "").unwrap();
        let me = std::process::id().to_string();
        assert!(table.contains(&format!(r#"{{"pid":{me},"#)), "this process is in its table");
        assert!(crate::json::parse(&table).is_some(), "the table is JSON");
        let mem = operate(&mut access, "memory", &me).unwrap();
        assert!(mem.starts_with(&format!(r#"[{{"pid":{me},"footprint":"#)) && !mem.contains(r#""footprint":0,"#), "{mem}");
        // (Windows: this process's private working set, in RAM now, in its row and in its memory; macOS says none.)
        #[cfg(windows)]
        {
            assert!(!mem.contains(r#""resident":null"#) && !mem.contains(r#""resident":0}"#), "{mem}");
            let at = table.find(&format!(r#"{{"pid":{me},"#)).unwrap();
            let row = &table[at..at + table[at..].find('}').unwrap()];
            assert!(row.contains(r#""privateWorkingSet":"#) && !row.contains(r#""privateWorkingSet":null"#), "{row}");
        }
        let f = operate(&mut access, "footprints", &me).unwrap();
        assert!(f.contains(r#""category":"#), "{f}");
        let c = operate(&mut access, "counters", &me).unwrap();
        assert!(c.starts_with(&format!(r#"[{{"pid":{me},"cpuNs":"#)), "{c}");
        let m = operate(&mut access, "machine", "").unwrap();
        assert!(m.contains(r#""cores":"#) && m.contains(r#""memory":"#), "{m}");
        assert_eq!(operate(&mut access, "running", &me).unwrap(), "true");
        assert_eq!(operate(&mut access, "running", "2147483000").unwrap(), "false");
    }
}
