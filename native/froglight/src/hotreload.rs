//! `--watch`: the site's files watched while the page runs, and the page brought up to date in the same window at each
//! save, without starting FrogLight again (docs/froglight.md, "Hot reload"). Three ways, from the cheapest:
//!
//! - **restyle**: a style sheet, an image or a font changed. The page is compiled again from its DOM as it is
//!   (`View::recompile_wanted`, as a resize does): the scripts' and the Froglet logic's state, the DOM they built, the
//!   scroll and the focus stay.
//! - **reopen**: a page without scripts whose file changed. The same, its file read again (`live::Reopen`).
//! - **reload**: a page with JavaScript whose HTML or scripts changed. A fresh page and a fresh JS world in the same
//!   window; the scroll and the values of fields with an unambiguous `id` are put back.
//!
//! A page whose logic is Froglet keeps its logic: its style is brought up to date, and a change to its markup or its
//! logic is reported as needing a restart (its logic is native code, loaded once; reloading it comes with the VM).
//!
//! Each change is reported on stdout as one line `HOTRELOAD {json}` once it is on screen (`ms`: from the save seen to
//! the frame drawn), with the capture `--watch-capture` names, for an agent that edits and looks.
//!
//! The watcher is a thread polling the files' sizes and times every `POLL` (std only, no crate, the same on every
//! system); a change is taken once nothing more changed for `QUIET` (an editor's save in several writes).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use lilyframe_host::view::View;

const POLL: Duration = Duration::from_millis(100);
const QUIET: Duration = Duration::from_millis(60);
/// A site this big is not watched beyond it (a folder given by mistake: a drive, a home).
const MAX_FILES: usize = 20_000;
/// A file up to this size is compared by its bytes, not only its size and time.
const HASHED_AT_MOST: u64 = 1 << 20;

/// What a file's change asks for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Restyle,
    Reopen,
    Reload,
    /// FrogLight's own code, a newer build of it under `--hot` (hot.rs): the page opened again by the new code in the same
    /// window, at its scroll. Never what a file of the site asks for.
    Engine,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Restyle => "restyle",
            Kind::Reopen => "reopen",
            Kind::Reload => "reload",
            Kind::Engine => "engine",
        }
    }
}

pub struct Watcher {
    changes: Receiver<Vec<String>>,
}

impl Watcher {
    /// Watches `root` from a thread of its own, which wakes the window's loop (`wake`) at each change.
    pub fn start(root: &str, wake: fn(), include: impl Fn(&str) -> bool + Send + 'static) -> Watcher {
        let (send, changes) = channel();
        let root = PathBuf::from(root);
        std::thread::Builder::new()
            .name("froglight-watch".into())
            .spawn(move || watch(&root, &send, wake, &include))
            .expect("the watch thread");
        Watcher { changes }
    }

    /// The files changed since the last call (relative to the site, `/`-separated), several changes merged.
    pub fn take(&self) -> Option<Vec<String>> {
        let mut all: Vec<String> = Vec::new();
        while let Ok(files) = self.changes.try_recv() {
            all.extend(files);
        }
        all.sort();
        all.dedup();
        (!all.is_empty()).then_some(all)
    }
}

type Stamps = HashMap<PathBuf, (u64, Option<SystemTime>)>;

fn watch(root: &Path, send: &Sender<Vec<String>>, wake: fn(), include: &dyn Fn(&str) -> bool) {
    let mut seen = stamps(root, include);
    // What the small files hold (a build that writes every file again changes their times, not their bytes).
    let mut sums: HashMap<PathBuf, u64> = seen
        .iter()
        .filter(|(_, (len, _))| *len <= HASHED_AT_MOST)
        .filter_map(|(p, _)| digest(p).map(|d| (p.clone(), d)))
        .collect();
    loop {
        std::thread::sleep(POLL);
        let mut now = stamps(root, include);
        if now == seen {
            continue;
        }
        // Settled: nothing more changed for QUIET.
        loop {
            std::thread::sleep(QUIET);
            let again = stamps(root, include);
            if again == now {
                break;
            }
            now = again;
        }
        let mut files: Vec<String> = Vec::new();
        for (p, s) in now.iter().filter(|(p, s)| seen.get(*p) != Some(*s)) {
            // (A file written again with the same bytes is no change.)
            let sum = (s.0 <= HASHED_AT_MOST).then(|| digest(p)).flatten();
            let same = sum.is_some() && sums.get(p) == sum.as_ref();
            match sum {
                Some(d) => sums.insert(p.clone(), d),
                None => sums.remove(p),
            };
            if !same {
                files.push(relative(root, p));
            }
        }
        for p in seen.keys().filter(|p| !now.contains_key(*p)) {
            sums.remove(p);
            files.push(relative(root, p));
        }
        seen = now;
        if files.is_empty() {
            continue;
        }
        if send.send(files).is_err() {
            return;
        }
        wake();
    }
}

/// FNV-1a of a file's bytes.
fn digest(path: &Path) -> Option<u64> {
    let bytes = std::fs::read(path).ok()?;
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
    }
    Some(hash)
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// Every file under `root` with its size and time, the folders no page reads left out: hidden ones (`.git`, `.lily`,
/// an editor's), the build outputs, the packages.
fn stamps(root: &Path, include: &dyn Fn(&str) -> bool) -> Stamps {
    let mut out = Stamps::new();
    // But a page's logic as bytecode (`frog build --bytecode`), which a Froglet page runs on FletVm in development
    // (--fletvm): the one file of the hidden `.lily` folder that changes as the page is edited.
    if include("logic.fletbc") && let Ok(entries) = std::fs::read_dir(root.join(".lily").join("froglet")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("fletbc"))
                && let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                out.insert(path, (meta.len(), meta.modified().ok()));
            }
        }
    }
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if skipped(&name) {
                continue;
            }
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if !matches!(&*name, "node_modules" | "target" | "bin" | "obj") {
                    folders.push(entry.path());
                }
            } else if include(&name) && let Ok(meta) = entry.metadata() {
                out.insert(entry.path(), (meta.len(), meta.modified().ok()));
                if out.len() >= MAX_FILES {
                    return out;
                }
            }
        }
    }
    out
}

/// A hidden file or folder, an editor's temporary file, or a log (the engine writes `glfw_debug.log` where it runs).
fn skipped(name: &str) -> bool {
    name.starts_with('.')
        || name.ends_with('~')
        || name.ends_with(".swp")
        || name.ends_with(".tmp")
        || name.ends_with(".log")
        || name.starts_with('#')
}

/// Whether a file is the page's code (its markup or its scripts), not what it shows (style, images, fonts).
fn is_code(file: &str) -> bool {
    let ext = file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "html" | "htm" | "xhtml" | "js" | "mjs" | "cjs" | "flet" | "fletbc" | "lfb" | "json")
}

/// What the changed `files` ask of a page: `scripts`, it runs JavaScript; `froglet`, its logic is Froglet; `bytecode`,
/// that logic runs from its .fletbc on FletVm (--fletvm), which the reloaded page's world opens again. The second value:
/// the files a Froglet page cannot take without a restart (its logic native code, loaded once).
pub fn decide(files: &[String], scripts: bool, froglet: bool, bytecode: bool) -> (Kind, Vec<String>) {
    let code: Vec<String> = files.iter().filter(|f| is_code(f)).cloned().collect();
    if code.is_empty() {
        return (Kind::Restyle, Vec::new());
    }
    if froglet && bytecode {
        // (Its sources, saved beside the page, are not what runs: their build, the .fletbc, is reloaded when it lands.)
        let sources = code.iter().all(|f| f.ends_with(".flet") || f.ends_with(".fletx"));
        return (if sources { Kind::Restyle } else { Kind::Reload }, Vec::new());
    }
    if froglet {
        return (Kind::Restyle, code);
    }
    (if scripts { Kind::Reload } else { Kind::Reopen }, Vec::new())
}

/// Only nonempty field names unique in both pages identify the same field across a reload.
pub struct Kept {
    scroll: f32,
    fields: Vec<(String, Vec<char>)>,
}

impl Kept {
    /// Only a scroll (what a build before this one kept, `--hot`).
    pub fn scrolled(scroll: f32) -> Kept {
        Kept { scroll, fields: Vec::new() }
    }
}

fn unique_names<'a>(nodes: impl Iterator<Item = (usize, &'a str)>) -> HashMap<String, Option<usize>> {
    let mut names = HashMap::new();
    for (node, name) in nodes {
        if !name.is_empty() {
            names.entry(name.to_owned()).and_modify(|entry| *entry = None).or_insert(Some(node));
        }
    }
    names
}

fn field_names(view: &View) -> HashMap<String, Option<usize>> {
    unique_names(view.fields.keys().filter_map(|&node| Some((node, view.page.nodes.get(node)?.name.as_deref()?))))
}

pub fn keep(view: &View) -> Kept {
    // Count names even for empty fields: a duplicate must never become unique just because it has no text yet.
    let mut named: Vec<_> = field_names(view).into_iter().filter_map(|(name, node)| Some((node?, name))).collect();
    named.sort_unstable_by_key(|&(node, _)| node);
    let fields = named
        .into_iter()
        .filter_map(|(node, name)| {
            let value = &view.fields[&node].value;
            (!value.is_empty()).then(|| (name, value.clone()))
        })
        .collect();
    Kept { scroll: view.scroll_y(), fields }
}

/// Puts back what `keep` took; returns how many fields hold their kept text afterwards. A field already holding text (kept by the
/// compilation itself) is left as it is.
pub fn restore(view: &mut View, kept: &Kept, scroll: bool) -> usize {
    if scroll && (view.scroll_y() - kept.scroll).abs() > 0.5 {
        view.set_scroll_y(kept.scroll);
    }
    let names = field_names(view);
    let mut restored = 0;
    for (name, value) in &kept.fields {
        let Some(&Some(n)) = names.get(name) else { continue };
        let Some(f) = view.fields.get_mut(&n) else { continue };
        let put_back = f.value.is_empty();
        if put_back {
            f.value = value.clone();
            f.caret = f.value.len();
            f.anchor = f.caret;
        }
        if f.value == *value {
            restored += 1;
        }
        // Shown again (a page compiled again keeps the value, not its text leaf); one put back is also an edit the
        // page's scripts are told of, as if typed.
        if put_back {
            view.field_edited(n);
        } else {
            view.script_field(n, None, None);
        }
    }
    restored
}

/// A change on its way to the screen.
pub struct Pending {
    pub kind: Kind,
    files: Vec<String>,
    restart: Vec<String>,
    seen: Instant,
    pub kept: Option<Kept>,
    /// Frames still to draw before it is reported (the first puts the kept state back).
    pub frames: u32,
    error: Option<String>,
    fields: usize,
}

impl Pending {
    pub fn new(kind: Kind, files: Vec<String>, restart: Vec<String>, kept: Kept) -> Pending {
        Pending { kind, files, restart, seen: Instant::now(), kept: Some(kept), frames: 3, error: None, fields: 0 }
    }

    pub fn restored(&mut self, fields: usize) {
        self.fields = fields;
    }

    pub fn failed(&mut self, error: String) {
        self.error = Some(error);
    }

    /// The `HOTRELOAD {json}` line, the capture's path (or why none) in it.
    #[cfg(test)]
    pub fn report(&self, capture: Option<(&str, bool)>) -> String {
        self.reports(capture).0
    }

    /// The stdout line, and the same as the inspector's event for its agents (`{"event":"hotreload","status":…}`,
    /// docs/inspector.md): one measure for both.
    pub fn reports(&self, capture: Option<(&str, bool)>) -> (String, String) {
        let status = if self.error.is_some() { "failed" } else { "reloaded" };
        let fields = self.fields_json(capture);
        (format!("HOTRELOAD {{\"event\":\"{status}\",{fields}}}"), format!("{{\"event\":\"hotreload\",\"status\":\"{status}\",{fields}}}"))
    }

    /// Everything but the event's name, without its braces.
    fn fields_json(&self, capture: Option<(&str, bool)>) -> String {
        let mut line = format!(
            "\"kind\":\"{}\",\"ms\":{:.1},\"files\":[{}],\"fieldsKept\":{}",
            self.kind.name(),
            self.seen.elapsed().as_secs_f64() * 1000.0,
            self.files.iter().map(|f| json_string(f)).collect::<Vec<_>>().join(","),
            self.fields
        );
        let state = matches!(self.kind, Kind::Restyle | Kind::Reopen);
        line.push_str(&format!(",\"logicStatePreserved\":{state}"));
        if !self.restart.is_empty() {
            line.push_str(&format!(
                ",\"needsRestart\":[{}],\"reason\":\"the page's logic is Froglet native code, loaded once: its markup and logic need FrogLight started again\"",
                self.restart.iter().map(|f| json_string(f)).collect::<Vec<_>>().join(",")
            ));
        }
        if let Some(e) = &self.error {
            line.push_str(&format!(",\"error\":{}", json_string(e)));
        }
        if let Some((path, ok)) = capture {
            line.push_str(&format!(",\"capture\":{},\"captured\":{ok}", json_string(path)));
        }
        line
    }
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_name_unique_before_and_after_a_reload_identifies_a_field() {
        let old = unique_names(["stable", "gone", "old-twin", "old-twin", "new-twin", ""].into_iter().enumerate());
        let new = unique_names(["added", "stable", "old-twin", "new-twin", "new-twin", ""].into_iter().enumerate());
        let restored: Vec<_> = old.iter().filter_map(|(name, &source)| Some((source?, new.get(name).copied().flatten()?))).collect();
        assert_eq!(restored, [(0, 1)]);
        assert!(!old.contains_key("") && !new.contains_key(""));
    }

    #[test]
    fn a_style_sheet_restyles_every_page() {
        let files = vec!["css/site.css".to_string(), "img/logo.png".to_string()];
        assert_eq!(decide(&files, false, false, false), (Kind::Restyle, vec![]));
        assert_eq!(decide(&files, true, false, false), (Kind::Restyle, vec![]));
        assert_eq!(decide(&files, false, true, false), (Kind::Restyle, vec![]));
        assert_eq!(decide(&files, false, true, true), (Kind::Restyle, vec![]));
    }

    #[test]
    fn markup_reopens_a_page_without_scripts_and_reloads_one_with() {
        let files = vec!["index.html".to_string(), "site.css".to_string()];
        assert_eq!(decide(&files, false, false, false).0, Kind::Reopen);
        assert_eq!(decide(&["app.js".to_string()], true, false, false).0, Kind::Reload);
    }

    #[test]
    fn a_froglet_page_keeps_its_logic_and_names_what_needs_a_restart() {
        let (kind, restart) = decide(&["index.html".to_string(), "main.flet".to_string(), "a.css".to_string()], false, true, false);
        assert_eq!(kind, Kind::Restyle);
        assert_eq!(restart, vec!["index.html".to_string(), "main.flet".to_string()]);
    }

    #[test]
    fn a_froglet_page_on_fletvm_reloads_its_markup_and_its_logic() {
        let bytecode = ".lily/froglet/logic.fletbc".to_string();
        assert_eq!(decide(&[bytecode.clone()], false, true, true), (Kind::Reload, vec![]));
        assert_eq!(decide(&["index.html".to_string()], false, true, true), (Kind::Reload, vec![]));
        // (Its source saved is not yet what runs: the page waits for the build's bytecode.)
        assert_eq!(decide(&["logic.flet".to_string()], false, true, true), (Kind::Restyle, vec![]));
        assert_eq!(decide(&["logic.flet".to_string(), bytecode.clone()], false, true, true), (Kind::Reload, vec![]));
        // (The same file for a page whose logic is its native library: a restart.)
        assert_eq!(decide(&[bytecode.clone()], false, true, false), (Kind::Restyle, vec![bytecode]));
    }

    #[test]
    fn the_watcher_sees_a_pages_bytecode_in_its_hidden_folder() {
        let root = std::env::temp_dir().join(format!("froglight-watch-bytecode-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let froglet = root.join(".lily").join("froglet");
        std::fs::create_dir_all(&froglet).unwrap();
        std::fs::write(froglet.join("logic.fletbc"), "v1").unwrap();
        let w = Watcher::start(root.to_str().unwrap(), || {}, |_| true);
        std::thread::sleep(Duration::from_millis(250));
        // (A build writes beside and moves over: the partial file is not the page's.)
        std::fs::write(froglet.join("logic.fletbc.partial"), "v2").unwrap();
        std::fs::write(froglet.join("logic.dll"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(w.take(), None, "only the bytecode of the hidden folder is the page's");
        std::fs::rename(froglet.join("logic.fletbc.partial"), froglet.join("logic.fletbc")).unwrap();
        let mut got = None;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            got = w.take();
            if got.is_some() {
                break;
            }
        }
        assert_eq!(got, Some(vec![".lily/froglet/logic.fletbc".to_string()]));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_watcher_sees_a_save_and_ignores_hidden_folders() {
        let root = std::env::temp_dir().join(format!("froglight-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".lily")).unwrap();
        std::fs::write(root.join("site.css"), "a{}").unwrap();
        let w = Watcher::start(root.to_str().unwrap(), || {}, |_| true);
        std::thread::sleep(Duration::from_millis(250));
        std::fs::write(root.join(".lily").join("cache.bin"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(w.take(), None, "a hidden folder's file is not the page's");
        std::fs::write(root.join("site.css"), "a{color:red}").unwrap();
        let mut got = None;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            got = w.take();
            if got.is_some() {
                break;
            }
        }
        assert_eq!(got, Some(vec!["site.css".to_string()]));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn logs_and_editors_files_are_not_watched() {
        for name in ["glfw_debug.log", ".git", "site.css~", "#site.css#", "a.swp", "b.tmp"] {
            assert!(skipped(name), "{name}");
        }
        assert!(!skipped("site.css") && !skipped("catalog.json"));
    }

    #[test]
    fn a_file_written_again_with_the_same_bytes_is_no_change() {
        let root = std::env::temp_dir().join(format!("froglight-watch-same-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.html"), "<p>a</p>").unwrap();
        std::fs::write(root.join("site.css"), "p{}").unwrap();
        let w = Watcher::start(root.to_str().unwrap(), || {}, |_| true);
        std::thread::sleep(Duration::from_millis(250));
        // A build writing every file again, one of them changed.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(root.join("index.html"), "<p>a</p>").unwrap();
        std::fs::write(root.join("site.css"), "p{color:red}").unwrap();
        let mut got = None;
        for _ in 0..40 {
            std::thread::sleep(Duration::from_millis(50));
            got = w.take();
            if got.is_some() {
                break;
            }
        }
        assert_eq!(got, Some(vec!["site.css".to_string()]));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_report_is_one_json_line() {
        let mut p = Pending::new(Kind::Restyle, vec!["a \"b\".css".into()], vec![], Kept { scroll: 0.0, fields: vec![] });
        p.restored(2);
        let line = p.report(Some(("C:\\shot.bmp", true)));
        assert!(line.starts_with("HOTRELOAD {\"event\":\"reloaded\",\"kind\":\"restyle\""), "{line}");
        assert!(line.contains("\"files\":[\"a \\\"b\\\".css\"]"), "{line}");
        assert!(line.contains("\"capture\":\"C:\\\\shot.bmp\",\"captured\":true}"), "{line}");
        assert!(line.contains("\"fieldsKept\":2"), "{line}");
    }

    #[test]
    fn the_agents_event_says_the_same_as_the_line() {
        let mut p = Pending::new(Kind::Reload, vec!["index.html".into()], vec![], Kept { scroll: 0.0, fields: vec![] });
        p.failed("index.html: not found".into());
        let (line, event) = p.reports(None);
        let event_json = lilyframe_host::json::parse(&event).expect("the event is JSON");
        assert_eq!(event_json.get("event").and_then(lilyframe_host::json::Json::str), Some("hotreload"));
        assert_eq!(event_json.get("status").and_then(lilyframe_host::json::Json::str), Some("failed"));
        assert_eq!(event_json.get("kind").and_then(lilyframe_host::json::Json::str), Some("reload"));
        let line_json = lilyframe_host::json::parse(line.strip_prefix("HOTRELOAD ").unwrap()).expect("the line is JSON");
        assert_eq!(line_json.get("error").and_then(lilyframe_host::json::Json::str), Some("index.html: not found"));
        assert_eq!(line_json.get("ms").map(|m| format!("{m:?}")), event_json.get("ms").map(|m| format!("{m:?}")), "one measure");
    }
}
