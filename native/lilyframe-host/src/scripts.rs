//! A page's scripts, run by the JS bridge (`native/lilyframe-jsbridge`, ABI `lfjs_*`: QuickJS and an emulated DOM) for
//! any host, as the C# host's LilyFrameScripts runs them: the bundle's DOM given to `__lily_load`, the scripts run
//! (their precompiled bytecode given first), the page's events sent to the DOM, its timers pumped by the host's frames,
//! and what scripts change applied to the page.
//!
//! What can be applied without the HTML/CSS compiler is: a text that an element's box holds alone, changed in place (the
//! C# host's rule: the countup.js case), and attributes that are handlers. Everything else (an attribute that may
//! restyle, an element inserted or removed, a style sheet's text) needs the compiler, which the C# host runs again and
//! FrogLight does not have: those records are counted in `needs_compile` and reported once.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use crate::bytecode::Bytecode;

/// Reuse the read buffer of an ordinary UTF-8 module. UTF-16/32 BOMs
/// cannot be valid UTF-8. All BOMs and malformed files use the site decoder.
fn decode_script(bytes: Vec<u8>) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return lilyframe_compiler::site::decode_text(&bytes);
    }
    String::from_utf8(bytes).unwrap_or_else(|e| lilyframe_compiler::site::decode_text(e.as_bytes()))
}

/// When the user last gave a page a gesture (a key other than Escape, a press), in milliseconds since the process
/// started (0: never). What only a gesture may do (reading the clipboard, opening outside the app) is checked here too,
/// whatever the page's scripts made of the bridge: HTML's transient activation, 5 s as Chromium's.
static ACTIVATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// News of a worker on a thread of its own for the page that made it (the JS bridge's wake, `lfjs_set_wake`, called on
/// the worker's thread): a message, or a request of the host. Counted, so that each page (an iframe's world among them:
/// VS Code's extension host is a worker of an iframe) pumps once for it (`Scripts::io_pending`, `Scripts::frame`).
static WORKER_NEWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A worker's news (from any thread): the host's loop, woken by its caller, pumps its pages.
pub fn note_worker_news() {
    WORKER_NEWS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

fn worker_news() -> u64 {
    WORKER_NEWS.load(std::sync::atomic::Ordering::SeqCst)
}

fn process_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// The user gave a gesture (the host's input to the page's scripts calls it).
pub fn note_user_activation() {
    ACTIVATION.store(process_ms(), std::sync::atomic::Ordering::Relaxed);
}

/// Whether the user gave a gesture in the last 5 s.
pub fn user_activation_fresh() -> bool {
    let at = ACTIVATION.load(std::sync::atomic::Ordering::Relaxed);
    at != 0 && process_ms() - at <= 5000
}

/// The user's gesture, taken: a page opens one window a gesture, as a browser's popups (the gesture the host gave,
/// whatever the page's scripts made of the bridge).
pub fn take_user_activation() -> bool {
    let at = ACTIVATION.swap(0, std::sync::atomic::Ordering::Relaxed);
    at != 0 && process_ms() - at <= 5000
}

/// When the user last pressed the paste keys (Ctrl+V, Cmd+V on macOS, Shift+Insert), as the host gave them to the
/// page (0: not since the last read).
static PASTE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The user pressed the paste keys (the host's keys to the page's scripts call it).
pub fn note_paste_gesture() {
    PASTE.store(process_ms(), std::sync::atomic::Ordering::Relaxed);
}

/// Whether the page may read the clipboard now: only for the user's paste itself, the second before it, and once (the
/// read takes it). Any other gesture, or a key a page sent itself to the bridge, reads nothing.
pub fn take_paste_gesture() -> bool {
    let at = PASTE.swap(0, std::sync::atomic::Ordering::Relaxed);
    at != 0 && process_ms() - at <= 1000
}
use crate::json::{self, Json};
use crate::record::Record;
use crate::view::View;
use lilyframe_compiler::compiler::UsedBox;
use lilyframe_compiler::site::{AskedAs, asking};

/// How long each call of a page's scripts may run once it is loaded, in milliseconds of a processor given to their thread: past it,
/// its window has been still for longer than anyone waits. (A page of the web, in a process of its own, has no limit.)
pub const ENTRY_MS: u32 = 2000;

/// A world of the JS bridge, as a host binds it (FrogLight loads `lilyframe_jsbridge.dll`).
pub trait JsWorld {
    /// `lfjs_call(name, arg)`: the function's text on success, its error otherwise.
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String>;
    /// `lfjs_run_jobs`: promise reactions; the error of an uncaught rejection.
    fn run_jobs(&mut self) -> Result<(), String>;
    /// `lfjs_load_bytecode`: a script's envelope, used when that very source runs. False when refused.
    fn load_bytecode(&mut self, envelope: &[u8]) -> bool;
    /// Whether the bridge maps an envelope from its file and takes a script's marker for its source
    /// (`lfjs_load_bytecode_file`, both came together): a site file with an envelope is then given so, and script.load
    /// answers its marker (`take_bytecode_files`).
    fn loads_bytecode_files(&self) -> bool {
        false
    }
    /// `lfjs_set_budget`: how long a call may run, in milliseconds of a processor (a world that cannot say ignores it).
    fn set_budget(&mut self, _ms: u32) {}
    /// `lfjs_trim`: hints the JS engine to compact its heap when idle.
    fn trim(&mut self) {}
    /// `lfjs_trim_step`: the garbage of a page at rest given back in steps of about `milliseconds`, when there is enough of
    /// it: how long to wait for the next, None when none is left. (Whole at once in a world without steps.)
    fn trim_step(&mut self, _milliseconds: u32) -> Option<std::time::Duration> {
        self.trim();
        None
    }
    /// `lfjs_eval`: a classic script run in the page's realm (`filename` names it in stack traces); its error otherwise.
    /// A world that cannot evaluate a host's script says so.
    fn eval(&mut self, _code: &str, _filename: &str) -> Result<(), String> {
        Err("this JS world cannot run a host's script".into())
    }
    /// Whether the world runs a host's JS at all: a Froglet world does not (its pages reach the main process through
    /// their own `send`), and is given no preload rather than an error for it.
    fn runs_host_scripts(&self) -> bool {
        true
    }
    /// True only if every geometry read goes through the host's layout operation.
    fn can_defer_resize_layout(&self) -> bool {
        false
    }
    /// `lfjs_pending`: whether the world has news for a script of its own (a message of a worker's or of another
    /// world's through a port it shares with it, a worker's request): an iframe's world asks for a turn
    /// (`frames_wake_at`). A world that cannot say has none.
    fn pending(&self) -> bool {
        false
    }
    /// The DOM's changes since the last call, as they are (a world in this process, the Froglet one): None for a world
    /// that gives them as JSON (`__lily_mutations`).
    fn take_records(&mut self) -> Option<Vec<Record>> {
        None
    }

    /// How a script of the world's is asked, from another thread, for a break in which the host has its `held.turn`
    /// (`lfjs_ask_turn`); None for a world that has no breaks.
    fn asker(&self) -> Option<crate::held::Asker> {
        None
    }

    /// What makes other pages in this world, for the iframes' pages of its page's origin (`family.rs`): None for a world that
    /// holds one page alone.
    fn pages(&self) -> Option<crate::family::Pages> {
        None
    }

    /// The wake its workers call from their threads with news for the page (`lfjs_set_wake`), for a page made by `pages`.
    fn set_wake(&self, _wake: crate::jsbridge::WakeFn) {}

    /// The number of the page this is in its world (`pages`): 0 the first.
    fn page_number(&self) -> Option<i32> {
        None
    }

    /// The page its host operations are answered from, whichever page's script is under way in its world.
    fn answers(&mut self, _page: &Rc<crate::family::Answers>) {}

    /// Element offsets written by the last timer batch, in order (host id, horizontal, value).
    fn take_scroll_axes(&mut self) -> Vec<(i32, bool, f64)> {
        Vec::new()
    }
}

/// A call's DOM changes: as a world in the process made them, or the JSON a JS world wrote.
enum Changes {
    Typed(Vec<Record>),
    Text(String),
}

impl Changes {
    fn of(world: &mut dyn JsWorld) -> Result<Changes, String> {
        match world.take_records() {
            Some(records) => Ok(Changes::Typed(records)),
            None => world.call("__lily_mutations", "").map(Changes::Text),
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Changes::Typed(r) => r.is_empty(),
            Changes::Text(t) => t.len() <= 2,
        }
    }

    /// How much, for a trace: so many records, or so many bytes of them.
    fn size(&self) -> String {
        match self {
            Changes::Typed(r) => format!("{} records", r.len()),
            Changes::Text(t) => format!("{} bytes of records", t.len()),
        }
    }
}

/// The page's DOM as the bundle carries it (`DOMS`).
#[derive(Debug, Clone, Default)]
pub struct Dom {
    pub href: String,
    /// The `__lily_load` NODE tree, JSON.
    pub document: String,
    /// (element id, node index): each element's node in the page.
    pub map: Vec<(i32, i32)>,
    /// `<script src>` texts by their `src` as written (the site's own files).
    pub sources: HashMap<String, String>,
}

impl Dom {
    /// Whether anything in the page can run a script: a `script` element or an `on…` handler attribute (a page
    /// without either needs no JS world: its DOM is never read).
    pub fn has_scripts(&self) -> bool {
        // In the JSON a string's quotes are escaped: an unescaped `"t":"script"` is a tag, `{"on…":` or `,"on…":` an
        // attribute's name (the DOM's names are in lower case).
        let bytes = self.document.as_bytes();
        self.document.contains(r#""t":"script""#)
            || self.document.match_indices("\"on").any(|(at, _)| {
                let rest = &bytes[at + 3..];
                let name = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
                at > 0 && matches!(bytes[at - 1], b'{' | b',') && name > 0 && rest[name..].starts_with(b"\":")
            })
    }

    /// The elements a user acts on without any script of the page's (a link, a control, a label, a `summary`, what takes the
    /// focus), by their ids, and all they hold: read in one pass over the JSON, no tree of it made.
    pub(crate) fn acting(&self) -> std::collections::HashSet<i32> {
        fn acts(tag: &str, mut attribute: impl FnMut(&str) -> Option<String>) -> bool {
            match tag {
                "button" | "select" | "textarea" | "label" | "summary" => true,
                "input" => attribute("type").is_none_or(|t| !t.eq_ignore_ascii_case("hidden")),
                "a" | "area" if attribute("href").is_some() || attribute("xlink:href").is_some() => true,
                _ => attribute("tabindex").is_some() || attribute("contenteditable").is_some_and(|v| !v.eq_ignore_ascii_case("false")),
            }
        }
        // The string whose opening quote is before `at`: its text as written, and the place after its closing one.
        fn string(text: &str, at: usize) -> Option<(&str, usize)> {
            let bytes = text.as_bytes();
            let mut end = at;
            while *bytes.get(end)? != b'"' {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            Some((&text[at..end], end + 1))
        }
        fn element(text: &str, open: usize) -> Option<(i32, bool)> {
            let rest = text[open..].strip_prefix("{\"i\":")?;
            let (id, rest) = rest.split_once(',')?;
            let (tag, rest) = rest.strip_prefix("\"t\":\"")?.split_once('"')?;
            let mut attributes = Vec::new();
            if let Some(list) = rest.strip_prefix(",\"a\":{") {
                let mut at = 0;
                while list[at..].starts_with('"') {
                    let (name, after) = string(list, at + 1)?;
                    let value = list[after..].starts_with(":\"").then(|| string(list, after + 2)).flatten();
                    let Some((value, after)) = value else { break };
                    attributes.push((name, value));
                    at = after + usize::from(list[after..].starts_with(','));
                }
            }
            Some((id.parse().ok()?, acts(tag, |name| attributes.iter().find(|a| a.0 == name).map(|a| a.1.to_owned()))))
        }
        let (text, bytes) = (self.document.as_str(), self.document.as_bytes());
        let (mut found, mut open, mut at) = (std::collections::HashSet::new(), Vec::new(), 0);
        while at < bytes.len() {
            match bytes[at] {
                b'"' => {
                    let Some((_, after)) = string(text, at + 1) else { break };
                    at = after;
                    continue;
                }
                b'{' => {
                    let within = open.last().copied().unwrap_or(false);
                    let here = element(text, at);
                    let acting = within || here.is_some_and(|(_, acts)| acts);
                    if let (true, Some((id, _))) = (acting, here) {
                        found.insert(id);
                    }
                    open.push(acting);
                }
                b'}' => drop(open.pop()),
                _ => {}
            }
            at += 1;
        }
        found
    }
}

pub(crate) struct HostData {
    /// Optional browser-owned navigation channel. No OS opener or network grant.
    browser: Option<std::path::PathBuf>,
    sources: HashMap<String, String>,
    /// The page's document is still read: it waits for its scripts' files (`page.reads`).
    reads: bool,
    /// The pictures of the web its images wait for (`image.coming`), as they were asked and by their address
    /// (`Scripts::tell_pictures_come`).
    images_wait: HashMap<String, String>,
    /// It listens to one of the events a page that is left gets (`page.last-events`).
    hears_leaving: bool,
    /// `View::opens_pages`.
    opens_pages: bool,
    /// The site's folder (a page compiled in the process): a module the scripts import is read from it.
    site_root: Option<String>,
    /// The page's own folder in it.
    #[cfg(feature = "webgl")]
    page_directory: Option<String>,
    element_node: HashMap<i32, usize>,
    node_element: HashMap<usize, i32>,
    /// What has the focus in the page's DOM (`document.activeElement`; None: its body), as its scripts' world last said.
    focus: Option<i32>,
    /// The same, not in the view yet: its node is not there before the page's changes are.
    focus_due: Option<(i32, bool)>,
    /// The page was asked whether it keeps the focus, which shows no more (`report_focus`).
    focus_asked: bool,
    /// The iframe Tab came to in the page, backwards or not: its page's Tab from there (`pass_focus`).
    frame_tab: Option<(i32, bool)>,
    messages: Vec<(String, String)>,
    /// The bridge takes envelopes by file and markers (`JsWorld::loads_bytecode_files`).
    markers: bool,
    /// Envelopes for the host to give by file before it answers (`take_bytecode_files`).
    bytecode_files: Vec<String>,
    /// Where the page asked to go (`location`: another page, the same one again), for the host to open.
    navigation: Option<String>,
    /// Addresses the page asked to open outside the app (window.open, a link with a target), on a gesture and allowed
    /// (`external::allowed`), for the host to hand the system (`external::open`).
    opened: Vec<String>,
    /// Pages of the site the page asked to open in a window of their own (window.open, on the user's gesture), for the
    /// host to start (`take_windows`).
    windows: Vec<String>,
    /// The system's dialogs the page asked for on the user's gesture (`lilyframe.dialog`), each with the page's id for
    /// its answer: run at the page's next frame, outside any script (`frame`), the answer given to `__lily_dialog`.
    dialogs: Vec<(i64, Dialog)>,
    /// The files chosen for its file inputs, by the number its scripts read them with (`files.read`).
    chosen_files: Vec<ChosenFile>,
    /// The boxes its scripts have shown since its last frame (`message`).
    boxes_shown: usize,
    /// Where the bridge has the window scrolled (scrollX, scrollY): what was reported to it or a script made it.
    window_scroll: (f64, f64),
    /// What the host granted this world (`grants.rs`): nothing unless it decided so, whatever the site's path.
    grants: crate::grants::Grants,
    /// This world runs an iframe's page (`start_named`): its `parent.postMessage` goes to the page around it.
    frame: bool,
    /// What its page posted to the page around it (`frame.up`), for the frame's owner to hand on (`take_frame_outbox`).
    frame_outbox: Vec<String>,
    /// What it posted to another iframe of the page around it (`frame.side`): that one's serial, the target origin, the
    /// message (`take_side_outbox`).
    side_outbox: Vec<(u64, String, String)>,
    /// The iframe of a page from the web this world runs, as the main process loaded it (`electron::ask_frame`): its
    /// requests, files and cookies are asked of the main process as that frame's (`electron::in_frame`).
    web_frame: Option<crate::electron::WebFrame>,
    /// The user's own clipboard gesture being given to the page (`key_event`: Ctrl+V, Shift+Insert; Ctrl+C, Ctrl+X,
    /// Ctrl+Insert, Shift+Delete): during that call only, the clipboard is the user's to give or take.
    paste_gesture: bool,
    copy_gesture: bool,
    /// When the user last gave this world's page a gesture (process milliseconds; 0 never): HTML's transient
    /// activation is the page's own, not the process's (another view's gesture does not count).
    activated: u64,
    /// Whether they ever did (its sticky activation).
    touched: bool,
    /// The page's token for its Node programs (`node.rs`): only it reaches and hears them, and they end with it.
    node_owner: crate::node::Owner,
    /// Its realms' requests of the web answered later (`fetch.later`), by ticket, until `fetch.answers` gives their
    /// answers or `fetch.forget` drops them; and the next ticket.
    later: HashMap<u64, crate::electron::Later>,
    next_later: u64,
    /// The bodies of the answers `fetch.answers` just gave, by ticket, until `fetch.body` takes them (the bridge does as
    /// it reads the answers: none outlives the next ones).
    bodies: HashMap<u64, Vec<u8>>,
    /// The bytes an operation answers with, for the host to give the bridge (`take_answer_bytes`).
    answer_bytes: Option<Vec<u8>>,
}

/// A system dialog a page asked for (`lilyframe.dialog`).
#[derive(Clone, Debug)]
enum Dialog {
    Open(crate::desktop::OpenOptions),
    Save(crate::desktop::SaveOptions),
    /// A file input's, for files of these kinds (its `accept`).
    Files(crate::desktop::OpenOptions, Vec<String>),
}

/// A file the user chose for a file input, read as the page's scripts ask for its bytes: as long as it is the one chosen.
#[derive(PartialEq)]
struct ChosenFile {
    path: std::path::PathBuf,
    size: u64,
    modified: Option<std::time::SystemTime>,
}

impl ChosenFile {
    fn at(path: &std::path::Path) -> Option<ChosenFile> {
        let known = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
        Some(ChosenFile { path: path.to_owned(), size: known.len(), modified: known.modified().ok() })
    }

    fn read(&self, start: u64, length: u64) -> Option<Vec<u8>> {
        use std::io::{Read, Seek};
        if start.checked_add(length)? > self.size || ChosenFile::at(&self.path).as_ref() != Some(self) {
            return None;
        }
        let mut file = std::fs::File::open(&self.path).ok()?;
        file.seek(std::io::SeekFrom::Start(start)).ok()?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(usize::try_from(length).ok()?).ok()?;
        file.take(length).read_to_end(&mut bytes).ok()?;
        (bytes.len() as u64 == length).then_some(bytes)
    }
}

/// The most files a file input is given of a folder.
const MAX_CHOSEN: usize = 10_000;

/// The files below a folder chosen for a file input (`webkitdirectory`), in the order of their names, each with its path from
/// that folder's own name. (No link is followed.)
fn files_below(folder: &std::path::Path, named: &str, all: &mut Vec<(ChosenFile, String)>) {
    let mut entries: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if all.len() >= MAX_CHOSEN {
            return;
        }
        let named = format!("{named}/{}", entry.file_name().to_string_lossy());
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => files_below(&entry.path(), &named, all),
            Ok(kind) if kind.is_file() => all.extend(ChosenFile::at(&entry.path()).map(|f| (f, named))),
            _ => {}
        }
    }
}

/// A run checked without a person (tests, headless checks of an app): `LILYFRAME_DIALOG_ANSWER` answers the system's
/// dialog as the user would have, with the paths it lists (the system's path list: `:` between them on Unix, `;` on
/// Windows; empty: the dialog cancelled), and the dialog asked is told on stderr. What is chosen is granted as the
/// user's choice is, and the page's gesture is checked all the same (`dialog.open`, `dialog.save`). None without it.
fn scripted_answer(dialog: &Dialog) -> Option<Vec<std::path::PathBuf>> {
    let answer = std::env::var_os("LILYFRAME_DIALOG_ANSWER")?;
    let mut paths: Vec<std::path::PathBuf> = std::env::split_paths(&answer).filter(|p| !p.as_os_str().is_empty()).collect();
    if matches!(dialog, Dialog::Save(_) | Dialog::Open(crate::desktop::OpenOptions { multiple: false, .. }) | Dialog::Files(crate::desktop::OpenOptions { multiple: false, .. }, _)) {
        paths.truncate(1);
    }
    eprintln!("dialog {dialog:?}: answered {paths:?} (LILYFRAME_DIALOG_ANSWER)");
    Some(paths)
}

/// The most dialogs a page has waiting (one at a time is shown; a page asking again and again gets no queue).
const MAX_DIALOGS: usize = 2;

/// The most boxes (`alert`, `confirm`, `prompt`) scripts show between two frames: a script that asks in a loop without end
/// lets its window go.
const MAX_MESSAGES: usize = 50;

impl HostData {
    pub(crate) fn node_of(&self, element: i32) -> Option<usize> {
        self.element_node.get(&element).copied()
    }

    /// The element of the page's DOM that node `n` of the view is of.
    pub(crate) fn element_of(&self, n: usize) -> Option<i32> {
        self.node_element.get(&n).copied()
    }

    /// Whether the user gave this page a gesture in the last 5 s.
    fn activation_fresh(&self) -> bool {
        self.activated != 0 && process_ms() - self.activated <= 5000
    }

    fn activate(&mut self) {
        self.activated = process_ms();
        self.touched = true;
        note_user_activation();
    }

    /// This page's gesture, taken (fresh or not, it is spent): a page opens one window a gesture.
    fn take_activation(&mut self) -> bool {
        let fresh = self.activation_fresh();
        self.activated = 0;
        let _ = take_user_activation();
        fresh
    }
}

/// Whether the world being called may use the clipboard now (`clipboard.read` or `clipboard.write`), as the host that
/// owns the clipboard asks before it answers (FrogLight's clipboard): during the user's own paste or copy, or with the
/// capability (`clipboard-read`, `clipboard-write`) during the user's gesture (`user_activation_fresh`). False outside
/// a world's call.
pub fn clipboard_permitted(op: &str) -> bool {
    // (The page's alone: never an iframe's realm or a worker's.)
    if !asked_by_page() {
        return false;
    }
    HOST.with(|h| {
        let h = h.borrow();
        let Some((data, _, _)) = h.as_ref() else { return false };
        let d = data.borrow();
        match op {
            // (The paste keys once: the gesture taken by the read, as lily/window-controls has it; another gesture only
            // with the capability, and this page's own.)
            "clipboard.read" => (d.paste_gesture && take_paste_gesture()) || (d.grants.clipboard_read && d.activation_fresh()),
            "clipboard.write" => d.copy_gesture || (d.grants.clipboard_write && d.activation_fresh()),
            _ => false,
        }
    })
}

/// Whether the user's key is their own paste or copy (cut): what gives the page the clipboard without a capability.
fn clipboard_key(k: &KeyInput) -> (bool, bool) {
    const SHIFT: i32 = 1;
    const CONTROL: i32 = 2;
    const SUPER: i32 = 8;
    if k.kind != "keydown" {
        return (false, false);
    }
    let command = k.mods & (CONTROL | SUPER) != 0;
    let key = k.key.to_ascii_lowercase();
    let paste = (command && key == "v") || (k.mods & SHIFT != 0 && k.key == "Insert");
    let copy = (command && (key == "c" || key == "x" || k.key == "Insert")) || (k.mods & SHIFT != 0 && k.key == "Delete");
    (paste, copy)
}

thread_local! {
    // While a world is called: what its host operations answer from (the page's view and the scripts' data).
    static HOST: RefCell<Option<UnderWay>> = const { RefCell::new(None) };
    // The realm of the world whose script asks (`with_calling_realm`): the page's unless its host says otherwise.
    static CALLER: Cell<i32> = const { Cell::new(REALM_PAGE) };
    // How many pages are being left by the call under way (`beforeunload` to `unload`): no script it runs, of theirs or of
    // another page they reach, shows a box (`message`).
    static LEAVING: Cell<u32> = const { Cell::new(0) };
}

/// A call into a world: what it said of pages being left ends with it, a script stopped in the middle of it too.
struct Leaving(u32);

impl Leaving {
    fn during(leaving: bool) -> Leaving {
        let before = LEAVING.get();
        LEAVING.set(before + u32::from(leaving));
        Leaving(before)
    }
}

impl Drop for Leaving {
    fn drop(&mut self) {
        LEAVING.set(self.0);
    }
}

/// What a script's box says it is from, as the host knows it, never as the script says: a page of the web its site, another
/// its title, or `untitled`. None for a page within one of another origin, which shows no box, as in browsers.
fn box_title(view: &View, untitled: String) -> Option<String> {
    // (An opaque origin, "" here, is no other's: not a file's page's either, "null".)
    if view.ancestors.iter().any(|around| *around != view.origin) {
        return None;
    }
    if crate::electron::web_address(&view.origin) {
        return view.origin.split_once("://").map(|(_, site)| site.to_owned());
    }
    Some(view.document_title.clone().filter(|title| !title.is_empty()).unwrap_or(untitled))
}

/// The realms of a world, as the JS bridge names the one that asks (`lfjs_calling_realm`): the page's, an iframe's
/// realm (frameScripts), a worker's.
pub const REALM_PAGE: i32 = 0;
pub const REALM_FRAME: i32 = 1;
pub const REALM_WORKER: i32 = 2;
/// A data: URL's worker, or one made by it: a worker, whose origin is opaque whatever its page's (as Chromium's: a page
/// that runs a text it was given in one keeps it from what its site has for its user).
pub const REALM_WORKER_APART: i32 = 3;
/// A bridge that cannot say which realm asks (one without `lfjs_calling_realm`): served as another realm than the page's
/// (no grant), since its workers may run in the page's realm.
pub const REALM_UNKNOWN: i32 = -1;

/// Runs `f` (a host operation's answer: `host_op`, the clipboard) as asked by `realm`: what the host granted is the
/// page's alone, another realm is served what a page granted nothing is (its site's files; no `fs`, `pty`, clipboard,
/// or opener). The counter-check of 2026-11-25, R1: a worker (VsCompiled's extension host, any extension) read the
/// page's granted folders through `fetch('file:…')` and `importScripts`.
pub fn with_calling_realm<T>(realm: i32, f: impl FnOnce() -> T) -> T {
    struct Restore(i32);
    impl Drop for Restore {
        fn drop(&mut self) {
            CALLER.with(|c| c.set(self.0));
        }
    }
    let apart = realm == REALM_WORKER_APART;
    let _restore = Restore(CALLER.with(|c| c.replace(if apart { REALM_WORKER } else { realm })));
    if apart { crate::electron::from_no_origin(f) } else { f() }
}

/// `host_op` as asked by `realm` (`with_calling_realm`).
pub fn host_op_in(realm: i32, op: &str, arg: &str) -> Option<String> {
    with_calling_realm(realm, || host_op(op, arg))
}

/// The call into a world under way on this thread, for `back_to_call`: a page's turn a panic stopped (failed.rs) left its
/// own there, and its view is let go.
pub(crate) fn call_under_way() -> Option<UnderWay> {
    HOST.with(|h| h.borrow().clone())
}

pub(crate) fn back_to_call(call: Option<UnderWay>) {
    HOST.with(|h| *h.borrow_mut() = call);
}

pub(crate) type UnderWay = (Rc<RefCell<HostData>>, *mut View, *mut Running);

/// Runs `f`, what a world asks for `page`, answered from that page when it is another than the one whose call is under way: a
/// script of an iframe's page that called a function of the page around it, both in one world. As that page asks: its frame
/// for the main process, its view, its scripts. (None: a world told no page of its own.)
pub(crate) fn answered_from<T>(page: Option<&crate::family::Answers>, f: impl FnOnce() -> T) -> T {
    struct Back(Option<UnderWay>);
    impl Drop for Back {
        fn drop(&mut self) {
            back_to_call(self.0.take());
        }
    }
    let Some(page) = page else { return f() };
    let now = call_under_way();
    if now.as_ref().is_some_and(|(data, ..)| Rc::ptr_eq(data, &page.data)) {
        return f();
    }
    let there = page.under_way();
    // SAFETY: a page's view is known only while it lives where it was last told to be (`Answers::at`).
    let asker = there.as_ref().map(|(_, view, _)| unsafe { &**view }.asker.clone());
    let _back = Back(now);
    back_to_call(there);
    match asker {
        Some(asker) => crate::electron::asked_by(&asker, f),
        None => f(),
    }
}

/// Whether a call of `Scripts` into a world is in progress on this thread (host operations have a page to answer from).
pub fn in_call() -> bool {
    HOST.with(|h| h.borrow().is_some())
}

/// Whether an operation's argument ends with bytes as they are (`__lily_host(op, head, bytes)`), for `host_op_bytes`
/// and never read as text.
pub fn takes_bytes(op: &str) -> bool {
    matches!(op, "canvas.rgba" | "media.data" | "media.append")
}

/// A host operation whose argument ends with bytes as they are (`takes_bytes`), answered from the view being run; None:
/// no answer (the bridge then asks the text one). 'canvas.rgba': a canvas drawn into, its element's id, its bitmap's
/// width and height, a line break, then its RGBA pixels, which 'canvas' gives in base64 (09-host.js): the base64 made,
/// its text copied twice and read back took most of each frame for a canvas the size of a sign-in challenge's.
pub fn host_op_bytes(op: &str, arg: &[u8]) -> Option<String> {
    if !takes_bytes(op) {
        return None;
    }
    let (data, view, _) = HOST.with(|h| h.borrow().clone())?;
    // SAFETY: as in `host_op`: set only for the duration of a call made by `Scripts` with an exclusive borrow of the view.
    let view = unsafe { &mut *view };
    if !asked_by_page() {
        return None;
    }
    let line = arg.iter().position(|&b| b == b'\n')?;
    if op != "canvas.rgba" {
        return view.media.bytes(op, std::str::from_utf8(&arg[..line]).ok()?, &arg[line + 1..]);
    }
    let mut parts = std::str::from_utf8(&arg[..line]).ok()?.split(' ');
    let id = parts.next()?.parse::<i32>().ok()?;
    let (w, h) = (parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<u32>().ok()?);
    let rgba = &arg[line + 1..];
    let node = data.borrow().element_node.get(&id).copied();
    // (A WebGL canvas's, that stand for a texture of the GPU's: their mark may come alone.)
    #[cfg(feature = "webgl")]
    if let Some(texture) = lilyframe_webgl::shared::marked(rgba) {
        if let Some((handle, kept)) = texture.open() {
            let name = if texture.serial != 0 { texture.serial } else { texture.handle };
            view.set_canvas_texture(id, node, w, h, crate::view::SharedTexture { handle, name, ready: texture.ready, kept });
        }
        return Some("1".into());
    }
    if rgba.len() as u64 != w as u64 * h as u64 * 4 {
        return Some("0".into());
    }
    Some(show_canvas(view, id, node, w, h, rgba.to_vec()))
}

/// A canvas's pixels shown in its box (`View::set_canvas`): "1", or "0" when they are not its width by its height.
/// Kept in `view.canvases` even before its DOM node is laid out (`display: none`, or created in this turn before
/// `__lily_mutations` applies): `remap_canvases` binds `canvas_at` as soon as its box appears.
fn show_canvas(view: &mut View, id: i32, node: Option<usize>, w: u32, h: u32, rgba: Vec<u8>) -> String {
    if rgba.len() as u64 != w as u64 * h as u64 * 4 {
        return "0".into();
    }
    view.set_canvas(id, node, w, h, rgba);
    "1".into()
}

/// Whether a property's resolved value is read from the box laid out (CSSOM §9, `UsedBox`).
fn asks_a_box(property: &str) -> bool {
    matches!(property, "width" | "height" | "top" | "right" | "bottom" | "left" | "transform" | "transform-origin" | "perspective-origin")
        || asks_tracks(property)
        || property.starts_with("margin-")
        || property.starts_with("padding-")
}

/// Whether it is from the tracks of a grid.
fn asks_tracks(property: &str) -> bool {
    matches!(property, "grid-template-columns" | "grid-template-rows" | "grid")
}

/// An element's node, or its pseudo-element's: a child of it, or of a box no element made between the two (an anonymous block,
/// a line's own box).
fn styled_node(view: &View, node: Option<usize>, pseudo: Option<&str>) -> Option<usize> {
    let Some(name) = pseudo else { return node };
    let nodes = &view.page.nodes;
    // (`#details-content`: what a `<details>` holds.)
    let named = |c: &usize| nodes[*c].name.as_deref().is_some_and(|n| n.trim_start_matches([':', '#']) == name && n != name);
    let children = &nodes.get(node?)?.children;
    children.iter().copied().find(named).or_else(|| {
        let anonymous = children.iter().filter(|&&c| nodes[c].tag.is_none() && nodes[c].name.is_none());
        anonymous.flat_map(|&c| &nodes[c].children).copied().find(named)
    })
}

/// A margin, a padding or an inset an animation or a transition moves, in pixels as its box is laid out now: what the
/// compiler has of it is where it starts, which may be a length of pixels when what it moves to is a percentage. `now`: a
/// relatively positioned box's own value, its percentages of the box around it. None for another property, and for an inset
/// the compiler reads of the box already.
fn used_edge(property: &str, used: &UsedBox, now: Option<&String>) -> Option<f64> {
    let (edges, side) = match property.rsplit_once('-') {
        Some(("margin", side)) => (Some(used.margin), side),
        Some(("padding", side)) => (Some(used.padding), side),
        None if used.insets.is_none() => (None, property),
        _ => return None,
    };
    let at = ["left", "top", "right", "bottom"].iter().position(|s| *s == side)?;
    match edges {
        Some(edges) => Some(edges[at]),
        None => {
            let number = |unit: &str| now?.strip_suffix(unit)?.parse::<f64>().ok();
            let (px, percent) = match (number("px"), number("%")) {
                (Some(px), _) => (px, 0.0),
                (None, Some(percent)) => (0.0, percent),
                _ => lilyframe_compiler::values::pixels_and_percent(now?)?,
            };
            Some(px + percent / 100.0 * used.container[at % 2])
        }
    }
}

/// The box an element's node has in the layout (or its pseudo-element's, a child of it), as the resolved values read it.
/// `tracks`: a grid's too, which the core is asked for the first time they are read (`Document::tell_tracks`).
fn used_box(view: &mut View, node: Option<usize>, pseudo: Option<&str>, tracks: bool) -> Option<UsedBox> {
    use crate::core::{BOX_INLINE, BOX_SCROLLS};
    // (A field's placeholder is drawn in the field's own box: as wide and as tall as what this one holds.)
    if matches!(pseudo, Some("placeholder" | "-webkit-input-placeholder")) {
        let field = used_box(view, node, None, false)?;
        let inside = [0, 1].map(|axis| field.size[axis] - field.border[axis] - field.border[axis + 2] - field.padding[axis] - field.padding[axis + 2]);
        return Some(UsedBox { size: inside, container: inside, ..UsedBox::default() });
    }
    let node = styled_node(view, node, pseudo)?;
    view.ensure_viewport_layout();
    let tracks = (tracks && matches!(view.page.nodes[node].style.display(), crate::style::DISPLAY_GRID | crate::style::DISPLAY_INLINE_GRID)).then(|| {
        if view.doc.told_tracks(node).is_none() {
            view.doc.tell_tracks(node, true);
            view.ensure_viewport_layout();
        }
        view.doc.told_tracks(node)
    });
    let tracks = tracks.flatten().filter(|told| told.flex.is_none()).map(|told| {
        Box::new([0, 1].map(|axis| lilyframe_compiler::compiler::LaidTracks {
            sizes: told.axes[axis].iter().map(|[from, to]| to - from).collect(),
            leading: told.leading[axis] as usize,
            explicit: told.explicit[axis] as usize,
        }))
    });
    let (b, offset_parent) = view.doc.read_box(node)?;
    let scrollbar = |b: &crate::core::LayoutBox| {
        if b.flags & BOX_SCROLLS == 0 {
            return [0.0; 2];
        }
        [(b.width - b.border[0] - b.border[2] - b.client_width).max(0.0), (b.height - b.border[1] - b.border[3] - b.client_height).max(0.0)]
    };
    // A marker that is a disc, a circle or a square: Blink's box for it is two pixels wider, and as tall as its line.
    let own = &view.page.nodes[node];
    if pseudo == Some("marker") && own.background.is_none() && own.children.is_empty() && (b.width - b.height).abs() < 0.01 {
        let line = own.parent.and_then(|line| view.doc.read_box(line)).map_or(b.height, |(line, _)| line.height);
        return Some(UsedBox { size: [b.width + 2.0, line], ..UsedBox::default() });
    }
    let position = own.style.position();
    let fixed = position == crate::style::POSITION_FIXED;
    let insets = (fixed || position == crate::style::POSITION_ABSOLUTE).then(|| {
        // Its containing block: the padding box of its nearest positioned ancestor, else the window; a fixed one's, of the
        // nearest that is transformed.
        let root = view.page.root();
        let mut above = std::iter::successors(view.page.nodes[node].parent, |&p| view.page.nodes[p].parent);
        let around = if fixed { above.find(|&p| view.page.nodes[p].style.transformed()) } else { offset_parent };
        let around = around.filter(|p| *p != root).and_then(|p| view.doc.read_box(p));
        let (x, y, [w, h]) = match around {
            Some((p, _)) => {
                let bars = scrollbar(&p);
                let (x, y) = if fixed { (b.x - p.x - p.border[0], b.y - p.y - p.border[1]) } else { (b.offset_x, b.offset_y) };
                (x, y, [p.width - p.border[0] - p.border[2] - bars[0], p.height - p.border[1] - p.border[3] - bars[1]])
            }
            None => {
                let window = view.doc.read_box(root).map_or(view.bounds.w as f64, |(r, _)| if r.client_width > 0.0 { r.client_width } else { r.width });
                let (x, y) = if fixed { (b.x, b.y) } else { (b.offset_x, b.offset_y) };
                (x, y, [window, view.bounds.h as f64])
            }
        };
        let (left, top) = (x - b.margin[0], y - b.margin[1]);
        [left, top, w - left - b.margin[0] - b.width - b.margin[2], h - top - b.margin[1] - b.height - b.margin[3]]
    });
    let container = view.page.nodes[node].parent.and_then(|p| view.doc.read_box(p)).map_or([0.0; 2], |(p, _)| {
        let bars = scrollbar(&p);
        [p.width - p.border[0] - p.border[2] - p.padding[0] - p.padding[2] - bars[0], p.height - p.border[1] - p.border[3] - p.padding[1] - p.padding[3] - bars[1]]
    });
    Some(UsedBox {
        size: [b.width, b.height],
        margin: b.margin,
        border: b.border,
        padding: b.padding,
        scrollbar: scrollbar(&b),
        inline: b.flags & BOX_INLINE != 0,
        insets,
        container,
        tracks,
    })
}

/// Whether the page's own realm asks (not an iframe's, not a worker's).
pub(crate) fn asked_by_page() -> bool {
    CALLER.with(|c| c.get()) == REALM_PAGE
}

/// `CSS.supports` (the bridge's `css.supports`), answered by the compiler that answers the page's `@supports`, so that
/// a script and a style sheet asking the same hear the same: a condition (a JSON string) as a condition, else in
/// parentheses (CSS Conditional 3, §8.1: `CSS.supports('display: grid')`); `{"property", "value"}` as one value of one
/// property (`cascade::supports_declaration`). The bridge alone said yes to any value of a property it knew (`top:
/// anchor(top)`, `display: blocky`). None: not a question.
pub fn css_supports(arg: &str) -> Option<bool> {
    use lilyframe_compiler::cascade::{supports, supports_declaration};
    match json::parse(arg)? {
        Json::String(condition) => Some(supports(&condition) || supports(&format!("({condition})"))),
        asked => Some(supports_declaration(asked.get("property")?.str()?, asked.get("value")?.str()?)),
    }
}

/// The ids the boxes of a view transition have among those of the elements the scripts animate, downward: no element's.
const TRANSITION_BOXES: i32 = -1_000_000;

/// The page's timeline's time at the scripts' clock's 0 (Web Animations' times are the scripts' clock plus this).
const PAGE_TIME_OFFSET: f64 = 1.0;

/// A host operation the DOM asked for (`__lily_host(op, arg)`), answered from the view being run; `None`: no answer.
/// A host's `lfjs_host` callback calls this.
/// A forced reflow (`host_op` "reflow") with the records a world in the process made as they are: applied and the page
/// laid out. False, the records not taken, outside a call of `Scripts`.
pub fn reflow_records(records: &mut Vec<Record>) -> bool {
    let Some((_, view, scripts)) = HOST.with(|h| h.borrow().clone()) else { return false };
    // SAFETY: as in `host_op`.
    let (view, scripts) = unsafe { (&mut *view, &mut *scripts) };
    let records = std::mem::take(records);
    if !records.is_empty() {
        scripts.apply(view, &records);
    }
    view.bring_clocks();
    view.reflow();
    scripts.sync_view_rebase(view);
    true
}

/// Writes `value` as JSON has it. (Most of a layout's lengths are whole: those are written as integers, a tenth of the
/// time of a shortest decimal.)
fn push_number(out: &mut String, value: f64) {
    use std::fmt::Write;
    let _ = if value.trunc() == value && value.abs() < 1e15 {
        write!(out, "{}", value as i64)
    } else if value.is_finite() {
        write!(out, "{value}")
    } else {
        out.write_str("0")
    };
}

/// Writes `values`, a comma between two.
fn push_numbers(out: &mut String, values: impl IntoIterator<Item = f64>) {
    for (i, value) in values.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_number(out, value);
    }
}

/// A style as a script reads it back (`written::Style`), from its declarations as they were written: `{"d": [[name, value,
/// important]…]}` answers its text and its longhands (`{"t", "l"}`), and with a property's name (`"p"`) what that one says
/// (`[value, important]`).
fn style_read(arg: &str) -> Option<String> {
    let asked = json::parse(arg)?;
    let said = |one: &Json| {
        let parts = one.array();
        Some((parts.first()?.str()?.to_string(), parts.get(1)?.str()?.to_string(), parts.get(2).and_then(Json::boolean) == Some(true)))
    };
    let declarations: Vec<(String, String, bool)> = asked.get("d")?.array().iter().filter_map(said).collect();
    let style = lilyframe_compiler::compiler::written::Style::read(declarations.iter().map(|(name, value, important)| (name.as_str(), value.as_str(), *important)));
    if let Some(name) = asked.get("p").and_then(Json::str) {
        return Some(format!("[{},{}]", json::quote(&style.value(name)), style.is_important(name)));
    }
    let list = style.0.iter().map(|one| format!("[{},{},{}]", json::quote(&one.name), json::quote(&one.value), one.important)).collect::<Vec<_>>().join(",");
    Some(format!("{{\"t\":{},\"l\":[{list}]}}", json::quote(&style.text())))
}

/// A box's flags as the scripts read them: 1 it scrolls, 2 it is fixed or in a fixed box, 4 it is inline.
fn box_bits(flags: u32) -> u32 {
    use crate::core::{BOX_FIXED, BOX_INLINE, BOX_SCROLLS};
    (flags & BOX_SCROLLS != 0) as u32 | ((flags & BOX_FIXED != 0) as u32) << 1 | ((flags & BOX_INLINE != 0) as u32) << 2
}

pub fn host_op(op: &str, arg: &str) -> Option<String> {
    if op == "css.supports" {
        // (Asks nothing of the page: any realm, any view, or none.)
        return css_supports(arg).map(|yes| yes.to_string());
    }
    if op == "css.refused" {
        // Whether a browser throws away a value a script sets, or reads in a style attribute: `property\nvalue`.
        let (property, value) = arg.split_once('\n')?;
        return Some(lilyframe_compiler::cascade::refused_declaration(property, value).to_string());
    }
    if op == "css.shorthands" {
        // The shorthands and their longhands, a line each.
        return Some(lilyframe_compiler::compiler::written::shorthands_table());
    }
    if op == "css.read" {
        return style_read(arg);
    }
    // (What the element that asks says its file is, before the rest: `held sha256-…\n/a.js`, or `held cors sha256-…` asked under CORS.)
    if matches!(op, "script.load" | "resource.exists")
        && let Some((said, name)) = arg.strip_prefix("held ").and_then(|rest| rest.split_once('\n'))
    {
        let (cors, said) = said.strip_prefix("cors ").map_or((false, said), |said| (true, said));
        return lilyframe_compiler::integrity::held_to(Some(said), cors, || host_op(op, name));
    }
    if op == "integrity.says" {
        return Some(if lilyframe_compiler::integrity::said(arg).is_some() { "1" } else { "0" }.into());
    }
    // (Why the file last asked for was refused; or, given what an element says and a text the page had already, why that one is.)
    if op == "integrity.why" {
        return match arg.split_once('\n') {
            Some((said, text)) => lilyframe_compiler::integrity::refusal(said, "data:", text.as_bytes()),
            None => lilyframe_compiler::integrity::why(),
        };
    }
    // (What the element that asks says of its page, before the name it asks for: `says origin\n/a.js`.)
    if op.starts_with("script.") || op.starts_with("image.") || op == "resource.exists" {
        let (says, name) = said_by(arg);
        if says.is_some() {
            return lilyframe_compiler::site::saying(says, || host_op(op, name));
        }
    }
    let (data, view, scripts) = HOST.with(|h| h.borrow().clone())?;
    if op == "page.wake" {
        // Another page of its world left it something to do or to show: its turn is now.
        let scripts = unsafe { &mut *scripts };
        scripts.next_due = Some(0.0);
        unsafe { &mut *view }.wake_now();
        return None;
    }
    if op == "frame.blank" {
        // An iframe's empty page that a script put something in: its element, its realm, its document's mode.
        let mut words = arg.split(' ').map(|w| w.parse::<i32>().ok());
        let (element, realm, mode) = (words.next()??, words.next()??, words.next()??);
        let view = unsafe { &mut *view };
        view.framed.families().write(crate::family::Written { around: view.serial(), element, realm, mode: mode as u8, waited: 0 });
        view.wake_now();
        return Some("1".into());
    }
    if op == "frame.show" {
        // The same, whose layout a script asks for: shown now, as a browser lays it out then and there.
        let node = data.borrow().element_node.get(&arg.trim().parse::<i32>().ok()?).copied()?;
        unsafe { &mut *view }.show_frame_now(node);
        return Some("1".into());
    }
    if op == "frame.open" {
        // The window of an iframe's page of this origin that has no script, which this page reaches for (0869-pages.js).
        let node = data.borrow().element_node.get(&arg.trim().parse::<i32>().ok()?).copied()?;
        unsafe { &mut *view }.open_frame(node);
        return None;
    }
    // SAFETY: the pointers are set only for the duration of a call made by `Scripts` with an exclusive borrow of the
    // view, which uses the view and itself for nothing else meanwhile.
    let view = unsafe { &mut *view };
    if op.starts_with("edit.") {
        // Where the text's places are in the page (editing.rs), for the page's own editing and its ranges.
        let data = data.borrow();
        let places = crate::editing::Places { element_node: &data.element_node, node_element: &data.node_element };
        return view.edit_question(unsafe { &*scripts }.live.as_ref()?, &places, op, arg);
    }
    if op == "anim.values" {
        // `Animation.commitStyles`: a script animation's values at a local time, as its runner has them, in the order of
        // its keyframes' properties (`{"u": uid, "t": local time}`).
        let asked = json::parse(arg)?;
        let values = view.script_animation_values(asked.get("u")?.str()?, asked.get("t")?.num()?)?;
        let fields: Vec<String> = values.iter().map(|(p, v)| format!("{}:{}", json::quote(p), json::quote(v))).collect();
        return Some(format!("{{{}}}", fields.join(",")));
    }
    if op == "anim.driven" {
        // Whether a rule moves an animation of the page along a scroll (0867-animations.js says where they are).
        return Some(u8::from(view.page.live_mut()?.names_timeline()).to_string());
    }
    if op == "anim.list" {
        // `Document.getAnimations()`, `Element.getAnimations()`: the page's CSS transitions and animations (`{}`: all;
        // `{"u": uid}`: that one; `{"driven": 1}`: those that go along something else than the clock, `al` what, or may), their times on the
        // page's timeline.
        let asked = json::parse(arg);
        let only = asked.as_ref().and_then(|a| a.get("u").and_then(Json::str).map(str::to_string));
        let driven = asked.as_ref().is_some_and(|a| a.get("driven").is_some());
        let lead = view.motion_now() - unsafe { &*scripts }.clock(view);
        let data = data.borrow();
        let number = |v: f64| if v.is_finite() { format!("{v}") } else { "null".to_string() };
        let time = |v: Option<f64>, page: bool| v.map_or("null".to_string(), |v| number(if page { v - lead + PAGE_TIME_OFFSET } else { v }));
        let entries: Vec<String> = view
            .css_animation_list()
            .into_iter()
            .filter(|l| only.as_ref().is_none_or(|u| *u == l.uid) && (!driven || l.along.is_some() || l.untold))
            .filter_map(|l| {
                let part = lilyframe_compiler::motion::part_of(&l.name);
                let element = match part {
                    Some((element, _)) => unsafe { &*scripts }.live.as_ref()?.js_id(element)?,
                    None => element_of(&view.page, &data.node_element, l.node)?,
                };
                let name = part.map_or(l.name.as_str(), |(_, name)| name);
                Some(format!(
                    r#"{{"u":{},"k":"{}","i":{element},"p":"{}","n":{},"x":{},"g":{},"t":{{"d":{},"de":{},"n":{},"di":"{}","fi":"{}"}},"s":{{"st":{},"h":{},"r":{}}},"c":{}{}}}"#,
                    json::quote(&l.uid),
                    if l.animation { 'a' } else { 't' },
                    if part.is_some() { "" } else { pseudo_of(&view.page, l.node) },
                    json::quote(name),
                    l.index,
                    time(Some(l.generation), !l.animation),
                    number(l.duration),
                    number(l.delay),
                    number(l.iterations),
                    l.direction,
                    l.fill,
                    time(l.start, true),
                    time(l.hold, false),
                    number(l.rate),
                    l.scripted as u8,
                    l.along.as_deref().map_or(String::new(), |a| format!(",\"al\":[{},{},{}]", json::quote(&a.timeline), json::quote(&a.from), json::quote(&a.to))),
                ))
            })
            .collect();
        return Some(format!("[{}]", entries.join(",")));
    }
    if op == "held.turn" {
        // A break in a script that runs for long: the page scrolled meanwhile (`held`). Nothing of the script's is read.
        crate::held::script_turn(view);
        return None;
    }
    if op == "reflow" {
        // A script asks where something is after changing the page (a forced reflow, as a browser does it): what it
        // changed applied now (the records it gives) and the page laid out, before the question it asks next.
        let scripts = unsafe { &mut *scripts };
        if arg.len() > 2 {
            let _bb = crate::blackbox::span(crate::blackbox::scripts(), c"reflow: changes");
            scripts.apply_text(view, arg);
        }
        view.bring_clocks();
        view.reflow();
        scripts.sync_view_rebase(view);
        return Some("1".into());
    }
    if let Some(step) = op.strip_prefix("vt.") {
        // A view transition of the page, a step at a time (0867-animations.js leads it, view_transition.rs draws it). An
        // iframe's realm has none: its page is another's.
        if !asked_by_page() {
            return None;
        }
        if step == "arrived" {
            // (The page took another's place, whose pictures show: the types of their transition, after a sign.)
            return view.view_transition_arrived().map(|types| format!("+{types}"));
        }
        if step == "arrives" {
            return view.has_arrived().then(|| "1".into());
        }
        if step == "leaves" {
            // (The types its own rule gives the transition, the same way.)
            return view.page.live_mut()?.navigation_transition().map(|types| format!("+{types}"));
        }
        if step == "stay" {
            unsafe { &mut *scripts }.stays = true;
            return None;
        }
        return unsafe { &mut *scripts }.view_transition(view, step).map(str::to_string);
    }
    if matches!(op, "layout" | "layouts" | "box" | "rects" | "computed" | "hit" | "window.size") {
        let asked = arg.split(|c: char| !c.is_ascii_digit()).next().and_then(|id| id.parse::<i32>().ok());
        let node = asked.filter(|_| !matches!(op, "layouts" | "hit" | "window.size")).and_then(|id| data.borrow().element_node.get(&id).copied());
        view.send_held_motion(node);
    }
    if matches!(op, "layout" | "layouts" | "window.size") {
        // A native resize handler can read a client size before making any changes, in which case there are no records to
        // force a reflow. (What its query containers hold may then have moved.)
        view.ensure_viewport_layout();
        unsafe { &*scripts }.sync_view_rebase(view);
    } else if op == "computed" && view.page.live().is_some_and(|l| l.holds_containers()) {
        // (Its style may ask the size of a container: known once laid out.)
        view.reflow();
        unsafe { &*scripts }.sync_view_rebase(view);
    }
    if op == "computed" {
        // (The focus given to an element that had no box yet: it has one now.)
        let due = data.borrow().focus_due.and_then(|(id, visible)| Some((*data.borrow().element_node.get(&id)?, visible)));
        if let Some((node, visible)) = due {
            data.borrow_mut().focus_due = None;
            view.focus_for_script(node, visible);
        }
        if view.follow_focus() {
            unsafe { &*scripts }.sync_view_rebase(view);
        }
    }
    let mut data = data.borrow_mut();
    // What the host granted is the page's: an iframe's realm or a worker asks with none of it (`with_calling_realm`).
    let page = asked_by_page();
    // (The folders read: `fs`'s and `fs-read`'s.)
    let granted_fs: Vec<std::path::PathBuf> = if page {
        data.grants.fs.iter().flatten().chain(data.grants.fs_read.iter()).cloned().collect()
    } else {
        Vec::new()
    };
    if op.starts_with("media.") {
        // Its media elements' players (`media::element`), and the files they may read: those `fetch` reads (the site's,
        // the folders granted), never a share's or a device's.
        let file = |url: &str| {
            let path = crate::files::within_site_granted(data.site_root.as_ref()?, url, &granted_fs)?;
            crate::video::local_readable(&lilyframe_compiler::site::os_path(&path)).ok()
        };
        return view.media.op(op, arg, file, |id| data.element_node.get(&id).copied());
    }
    match op {
        // The main document's title (the window's): an iframe's says nothing of the window.
        "title" => {
            if !view.nested {
                view.document_title = Some(crate::app_window::window_title(arg));
            }
            None
        }
        // Its script locks the pointer to an element, or lets go of it (pointer_lock.rs).
        "pointerLock" => {
            view.lock_pointer(arg == "1");
            None
        }
        // Its icons' addresses (a JSON array).
        "icons" => {
            if !view.nested && arg.len() <= 1 << 20 {
                view.document_icons = Some(arg.to_owned());
            }
            None
        }
        "console" => {
            let a = json::parse(arg)?;
            let (level, text) = (a.array().first()?.str().unwrap_or("log"), a.array().get(1)?.str().unwrap_or(""));
            // (The words of a page of the web are on the output alone: a report of the black box stays on its reader's disk.)
            if crate::electron::network_page() {
                crate::blackbox::write_line(std::io::stderr(), &format!("console.{level}: {text}"));
            } else {
                eprintln!("console.{level}: {text}");
            }
            data.messages.push((level.to_owned(), text.to_owned()));
            None
        }
        "box" => {
            // An element's border box where it shows (getBoundingClientRect): the core's drawn box (ABI 46), through its
            // own and its ancestors' transformations, moved by the scroll of the boxes around it as its paint moves it (up
            // to a fixed box), and by the window's; none without a box.
            let node = *data.element_node.get(&arg.trim().parse::<i32>().ok()?)?;
            view.ensure_viewport_layout();
            let (left, dy) = (view.across(node) as f64, view.shift(Some(node)) as f64);
            let mut out = None;
            view.read_places(&[Some(node)], |b| {
                out = b.map(|b| {
                    let mut text = String::with_capacity(48);
                    text.push('[');
                    push_numbers(&mut text, [b.drawn_x - left, b.drawn_y + dy, b.drawn_width, b.drawn_height]);
                    text.push(']');
                    text
                });
            });
            out
        }
        "rects" => {
            // An element's boxes where they show (`getClientRects`): [x, y, width, height] for each line an inline element is on,
            // else for its border box, in the viewport as `box` has it; [] without a box.
            let node = *data.element_node.get(&arg.trim().parse::<i32>().ok()?)?;
            view.ensure_viewport_layout();
            let dy = view.shift(Some(node)) as f64;
            let mut out = String::from("[");
            for [x, y, width, height] in view.doc.client_rects(node) {
                out.push_str(if out.len() == 1 { "[" } else { ",[" });
                push_numbers(&mut out, [x, y + dy, width, height]);
                out.push(']');
            }
            out.push(']');
            Some(out)
        }
        "slider" => {
            // A slider (input type=range), `<id>,<x>,<y>`: [whether its values go down (2 on lines turned to the left,
            // `sideways-lr`), whether they start at the right or the bottom, how far the viewport's point is along its
            // track from their start, across it from its middle, the track's length]; none for what shows no slider.
            let mut parts = arg.split(',');
            let node = *data.element_node.get(&parts.next()?.trim().parse::<i32>().ok()?)?;
            let mut at = || parts.next().and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite());
            let place = view.slider_place(node, (at()?, at()?))?;
            let style = &view.page.nodes[node].style;
            let (vertical, back) = style.line_axis();
            let sideways_lr = style.writing_mode() == lilyframe_compiler::ui::UiWritingMode::SidewaysLr.0;
            let mut out = format!("[{},{},", vertical as u8 + sideways_lr as u8, back as u8);
            push_numbers(&mut out, [place.along, place.across, place.long]);
            out.push(']');
            Some(out)
        }
        "layouts" => {
            // Where many elements' boxes are, as a frame's observers read them in one question: `<ids>;<ids>`, the
            // second list's those that are only looked at for what they clip, then, for some, `;<left>,<top>,<right>,
            // <bottom>`: the band of the viewport that matters. An array, in the order asked: null for an element without
            // a box, 0 for one of the second list that neither scrolls nor is fixed, 1 for one of the first drawn wholly
            // out of the band, else [x, y, width, height, flags, border left, top, right, bottom, client width, height,
            // drawn x, y, width, height], as `layout` gives them.
            let mut parts = arg.split(';');
            let (whole, around) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
            let band: Option<[f64; 4]> = parts.next().and_then(|b| {
                let mut edges = b.split(',').map(|e| e.trim().parse::<f64>().ok().filter(|e| e.is_finite()));
                Some([edges.next()??, edges.next()??, edges.next()??, edges.next()??])
            });
            let out_of = |[left, top, right, bottom]: [f64; 4], b: &crate::core::LayoutBox, (dx, dy): (f64, f64)| {
                let (x, y) = (b.drawn_x - dx, b.drawn_y + dy);
                x > right || x + b.drawn_width < left || y > bottom || y + b.drawn_height < top
            };
            let node_of = |id: &str| id.trim().parse::<i32>().ok().and_then(|id| data.element_node.get(&id).copied());
            let asked = |ids: &str| if ids.is_empty() { Vec::new() } else { ids.split(',').map(node_of).collect::<Vec<_>>() };
            let mut nodes = asked(whole);
            let first_around = nodes.len();
            nodes.extend(asked(around));
            let shifts: Vec<(f64, f64)> = nodes.iter().map(|&n| n.map_or((0.0, 0.0), |node| (view.across(node) as f64, view.shift(n) as f64))).collect();
            let mut out = String::with_capacity(1024 + if band.is_some() { nodes.len() * 4 } else { first_around * 64 + (nodes.len() - first_around) * 4 });
            out.push('[');
            let mut at = 0;
            view.read_places(&nodes, |b| {
                if at > 0 {
                    out.push(',');
                }
                match b {
                    None => out.push_str("null"),
                    Some(b) => {
                        let (bits, (left, dy)) = (box_bits(b.flags), shifts[at]);
                        if at >= first_around && bits & 3 == 0 {
                            out.push('0');
                        } else if at < first_around && band.is_some_and(|band| out_of(band, b, shifts[at])) {
                            out.push('1');
                        } else {
                            out.push('[');
                            push_numbers(&mut out, [b.x - left, b.y + dy, b.width, b.height, bits as f64]);
                            out.push(',');
                            push_numbers(&mut out, b.border);
                            out.push(',');
                            push_numbers(&mut out, [b.client_width, b.client_height, b.drawn_x - left, b.drawn_y + dy, b.drawn_width, b.drawn_height]);
                            out.push(']');
                        }
                    }
                }
                at += 1;
            });
            out.push(']');
            Some(out)
        }
        "layout" => {
            // The CSSOM View's boxes (ABI 26): [x, y, width, height, flags (1 scrolls, 2 fixed, 4 inline), margin, border,
            // padding (left, top, right, bottom each), client width and height, scroll width and height, scroll x and y,
            // the offset parent's id (-1 for none), offset x and y, then (ABI 46) the drawn box's x, y, width and height,
            // as `box` gives it]; [] for an element without a box. The first four are the border box as laid out (its
            // size untransformed: offsetWidth), moved by the scrolling as `box` is.
            let Some(&node) = arg.trim().parse::<i32>().ok().and_then(|id| data.element_node.get(&id)) else { return Some("[]".into()) };
            // FROG_TRACE_LAYOUT=1: each question over 2 ms (the core laying the page out first, when it changed).
            let asked = crate::trace::layout().then(Instant::now);
            let read = view.read_box(node);
            if let Some(asked) = asked.filter(|asked| asked.elapsed().as_secs_f64() > 0.002) {
                eprintln!("trace: layout of node {node} answered in {:.1} ms ({} nodes)", asked.elapsed().as_secs_f64() * 1000.0, view.page.nodes.len());
            }
            let Some((b, parent)) = read else { return Some("[]".into()) };
            let (left, dy) = (view.across(node) as f64, view.shift(Some(node)) as f64);
            // The root as an offset parent: the window's box around the page has no element; its html element (which the DOM
            // reads as body) stands for it.
            let parent = parent
                .and_then(|p| {
                    element_of(&view.page, &data.node_element, p).or_else(|| {
                        let html = view.page.nodes[p].children.first().copied().filter(|_| p == view.page.root())?;
                        data.node_element.get(&html).copied()
                    })
                })
                .unwrap_or(-1);
            // (Its bar's room on its left, `clientLeft` and its scrollport say.)
            let bar_left = b.client_width + b.border[0] + b.border[2] < b.width && view.page.nodes[node].style.bar_on_left();
            let bits = box_bits(b.flags) as u32 | if bar_left { 8 } else { 0 };
            let values = [b.x - left, b.y + dy, b.width, b.height, bits as f64]
                .into_iter()
                .chain(b.margin)
                .chain(b.border)
                .chain(b.padding)
                .chain([b.client_width, b.client_height, b.scroll_width, b.scroll_height, b.scroll_x, b.scroll_y, parent as f64, b.offset_x, b.offset_y])
                .chain([b.drawn_x - left, b.drawn_y + dy, b.drawn_width, b.drawn_height]);
            let mut out = String::with_capacity(192);
            out.push('[');
            push_numbers(&mut out, values);
            out.push(']');
            Some(out)
        }
        "window.size" => {
            // The window's as its scroller has it: [client width, client height (less its classic scrollbars), its
            // content's width, height]: what the root element's (the body's in quirks mode) clientWidth and scrollHeight
            // give, whatever their own boxes are (CSSOM View §6).
            view.measure_content();
            let ([w, h], [wide, high]) = view.scroller_size();
            Some(format!("[{w},{h},{wide},{high}]"))
        }
        "frame" => {
            // Where this page is shown when it is an iframe's (its view's `frame_place`, which the view around it sets):
            // [its viewport's origin x, y, the part of it left visible: left, top, right, bottom (right before left:
            // none), the top viewport's width, height], all in the top page's viewport; nothing for the top page. Its
            // observers with the implicit root see the top page's viewport through it, as Edge 158's do. `[]` for a page
            // told nothing of the page around it (`View::frame_withheld`: a `sandbox` iframe's): no place, no size.
            if view.frame_withheld {
                return Some("[]".into());
            }
            let p = view.frame_place?;
            let (tx, ty) = (p.top.x, p.top.y);
            let (l, t, r, b) = p.visible.map_or((0.0, 0.0, -1.0, -1.0), |v| (v.x - tx, v.y - ty, v.right() - tx, v.bottom() - ty));
            Some(format!("[{},{},{l},{t},{r},{b},{},{}]", p.origin.0 - tx, p.origin.1 - ty, p.top.w, p.top.h))
        }
        "overflow" => {
            // An element's overflow as its style computes it, before any layout (getComputedStyle's overflow, Bootstrap's
            // ScrollSpy choosing its root): the core's number (0 visible, 1 hidden, 2 scroll, 3 auto, 4 clip).
            let node = *data.element_node.get(&arg.trim().parse::<i32>().ok()?)?;
            Some(view.page.nodes.get(node)?.style.overflow().to_string())
        }
        "style" => {
            // getComputedStyle's resolved values that the layout knows, for an element with a box: its margins, border
            // widths and paddings (used values, in px as Chromium writes them). What it does not answer is read from the
            // element's own style. (xterm.js and VS Code's terminal add the paddings up: '' made them NaN.)
            let node = *data.element_node.get(&arg.trim().parse::<i32>().ok()?)?;
            view.ensure_viewport_layout();
            let (b, _) = view.doc.read_box(node)?;
            let px = |v: f64| {
                let v = (v * 1000.0).round() / 1000.0;
                format!("\"{}px\"", if v == 0.0 { 0.0 } else { v })
            };
            let mut out = Vec::new();
            for (i, side) in ["left", "top", "right", "bottom"].iter().enumerate() {
                out.push(format!("\"margin-{side}\":{}", px(b.margin[i])));
                out.push(format!("\"border-{side}-width\":{}", px(b.border[i])));
                out.push(format!("\"padding-{side}\":{}", px(b.padding[i])));
            }
            // Its z-index as the cascade gave it (the page's style sheets, not only its style attribute): VS Code places
            // an overlay one above its anchor's nearest ancestor with one (overlayLayoutElement), and with '' an
            // extension's README was drawn under the editor.
            out.push(match view.page.nodes.get(node).and_then(|n| n.z_index) {
                Some(z) => format!("\"z-index\":\"{z}\""),
                None => "\"z-index\":\"auto\"".to_string(),
            });
            Some(format!("{{{}}}", out.join(",")))
        }
        "computed" => {
            // getComputedStyle's longhands as the page's compiler resolves them (`resolved_style`), `<id>\t<pseudo-element,
            // without its colons, or nothing>\t<property, or nothing>`: one property's value as a JSON string ("" for a
            // property that is no longhand it knows, or a pseudo-element there is none of), or an object of them all. No
            // answer from a page that is not compiled in the process, or for an element out of its document: `style` is
            // asked then.
            let mut parts = arg.splitn(3, '\t');
            let id = parts.next()?.trim().parse::<i32>().ok()?;
            let pseudo = parts.next().filter(|p| !p.is_empty());
            let only = parts.next().filter(|p| !p.is_empty());
            let live = unsafe { &*scripts }.live.as_ref()?;
            // (A box of a view transition is an element here.)
            let (element, pseudo, at) = match pseudo.filter(|p| p.starts_with("view-transition")) {
                Some(name) if live.transition_element(name).is_some() => (live.transition_element(name)?, None, view.transition_box(name)),
                // (The box of the groups in one that has none: there is none, but of its element's borders.)
                Some(name) if name.starts_with("view-transition-group-children(") => {
                    let group = live.transition_element(&name.replacen("-children", "", 1));
                    (group.or_else(|| live.element(id))?, Some(name), None)
                }
                _ => (live.element(id)?, pseudo, data.element_node.get(&id).copied()),
            };
            if crate::motion::begun() {
                view.clocks_set = true;
                view.bring_clocks();
            }
            if let Some(name) = only.filter(|p| p.starts_with("--")) {
                // (One an animation or a transition moves; the transitions its last change starts.)
                view.start_declared();
                if let Some(now) = styled_node(view, at, pseudo).and_then(|node| view.value_in_motion(node, name, None)) {
                    return Some(json::quote(&now));
                }
                return Some(json::quote(&view.page.live_mut()?.resolved_custom(element, pseudo, name).unwrap_or_default()));
            }
            // (The transitions its last change starts.)
            view.start_declared();
            let used = if only.is_none_or(asks_a_box) { used_box(view, at, pseudo, only.is_none_or(asks_tracks)) } else { None };
            let mut values = view.page.live_mut()?.resolved_style(element, pseudo, used.as_ref(), only)?;
            // What an animation or a transition moves: as it is this moment (the compiler's is without it, or its end), but
            // what is read of the box laid out, which moves with it.
            if let Some(node) = styled_node(view, at, pseudo) {
                let boxed = used.as_ref().filter(|b| !b.inline);
                let relative = view.page.nodes[node].style.position() == crate::style::POSITION_RELATIVE;
                for (name, value) in values.iter_mut() {
                    let laid_out = boxed.filter(|_| asks_a_box(name) && !name.starts_with("transform") && *name != "perspective-origin");
                    // (A width and a height are the box's own already.)
                    if matches!((*name, laid_out), ("width" | "height", Some(_))) {
                        continue;
                    }
                    let Some(now) = view.value_in_motion(node, name, boxed.map(|b| b.size)) else { continue };
                    // (A border's thickness is none while it has no line, though it moves on its way to one.)
                    if name.starts_with("border-") && name.ends_with("-width") {
                        let line = name.replace("-width", "-style");
                        let line = view.value_in_motion(node, &line, None).or_else(|| Some(view.page.live_mut()?.resolved_style(element, pseudo, None, Some(&line))?.pop()?.1));
                        if matches!(line.as_deref(), Some("none" | "hidden")) {
                            *value = "0px".into();
                            continue;
                        }
                    }
                    // (As many pictures as the places a transition gives, before they are there.)
                    if *name == "background-image" {
                        let layers = |text: &str| lilyframe_compiler::motion::top_level(text, ',').len();
                        let places = ["background-position-x", "background-position-y"].into_iter().filter_map(|part| view.value_in_motion(node, part, None)).map(|text| layers(&text)).max();
                        let more = places.unwrap_or(0).saturating_sub(layers(&now));
                        *value = now + &", none".repeat(more);
                        continue;
                    }
                    // (Of a relative box, a side that is `auto` is as far as the other one is the other way.)
                    let across = [("top", "bottom"), ("bottom", "top"), ("left", "right"), ("right", "left")].into_iter().find(|(side, _)| side == name).map(|(_, other)| other);
                    if let (true, "auto", Some(other), Some(used)) = (relative, now.as_str(), across, laid_out)
                        && let Some(px) = view.value_in_motion(node, other, None).and_then(|now| used_edge(other, used, Some(&now)))
                    {
                        *value = format!("{}px", lilyframe_compiler::motion::css_number(-(px * 64.0).floor() / 64.0));
                        continue;
                    }
                    match laid_out {
                        None => *value = now,
                        Some(used) => {
                            if let Some(px) = used_edge(name, used, relative.then_some(&now)) {
                                *value = format!("{}px", lilyframe_compiler::motion::css_number(px));
                            }
                        }
                    }
                }
            }
            // (What says where a box is on a path, told from its parts: some move that scripts alone are told of.)
            if let Some(node) = styled_node(view, at, pseudo)
                && let Some((_, value)) = values.iter_mut().find(|(name, _)| *name == "offset")
            {
                let parts = ["offset-position", "offset-path", "offset-distance", "offset-rotate", "offset-anchor"].map(|part| view.value_in_motion(node, part, None));
                if parts.iter().any(Option::is_some) {
                    let own: Vec<(&'static str, String)> = view.page.live_mut()?.resolved_style(element, pseudo, None, None)?;
                    *value = lilyframe_compiler::compiler::offset_of(&mut |part| {
                        let moved = part.strip_prefix("offset-").and_then(|part| ["position", "path", "distance", "rotate", "anchor"].iter().position(|own| *own == part)).and_then(|at| parts[at].clone());
                        moved.or_else(|| own.iter().find(|(name, _)| *name == part).map(|(_, value)| value.clone())).unwrap_or_default()
                    });
                }
            }
            // A track list a transition moves: as it is laid out this moment (the compiler's is its end).
            if let (Some(&node), None) = (data.element_node.get(&id), pseudo) {
                for (name, value) in values.iter_mut() {
                    let axis = match *name {
                        "grid-template-columns" => 0,
                        "grid-template-rows" => 1,
                        _ => continue,
                    };
                    if let Some(tracks) = view.tracks_in_transition(node, axis) {
                        *value = lilyframe_compiler::motion::css_tracks(tracks);
                    }
                }
            }
            if only.is_some() {
                return Some(json::quote(values.first().map_or("", |(_, v)| v)));
            }
            let fields: Vec<String> = values.iter().map(|(name, v)| format!("\"{name}\":{}", json::quote(v))).collect();
            Some(format!("{{{}}}", fields.join(",")))
        }
        "script.load" => {
            // (`own`: a worker's own script, which its asker reads: of the page's origin where it was
            // asked and where it ended, by this side's word. A page whose own address was sent on to another site, or that
            // replaced a getter of URL, read that site's page in its iframe.)
            // (`document`: an iframe's, `own` too, which the pages around it may not be let show (`electron::document_file`).)
            let document = arg.strip_prefix(DOCUMENT);
            let own = document.or_else(|| arg.strip_prefix(OWN_ONLY));
            // (`module`: its page reads what it exports, so it is asked of the main process as one (`file_asked`), which gives
            // another origin's as CORS lets it only: a page's import() of a site's private script gave it what the script
            // had for the site's user.)
            let (module, name) = crate::electron::module_of(arg);
            let src = own.unwrap_or(name).trim_matches('"');
            let origin = asking_origin(view);
            // A `<script src>` of the page by its `src` as written: read when the page was compiled, the site's own
            // files only (`live::read_site_file`), or the bundle's text. Nothing for another name that only ends like it
            // (the audit of 2026-11-25, H2): any other file is found as the site's, by the same rule.
            // (Not for one its asker reads, which a script element's own request was not judged for: a sandboxed document that
            // named a site's script in an element would import it after.)
            // (Held to a hash, its text has it, or else the bytes it was read from: a mark at its beginning is not in the text.)
            if let Some(known) = data.sources.get(src).filter(|_| own.is_none() && module.is_none() && origin == view.origin)
                && lilyframe_compiler::integrity::holds(src, false, known.as_bytes())
            {
                return Some(known.clone());
            }
            // (A page from the web names its files by their path from its origin, `/assets/a.js`, or by another origin's
            // address: the main process, its network, answers them, as a browser fetches them.)
            if let Some(address) = crate::electron::network_address(src) {
                if own.is_some() && crate::frames::origin_of(&address) != origin {
                    return None;
                }
                // (`own` is a worker's own script, and an iframe's document.)
                let imported = CALLER.with(|c| c.get()) == REALM_WORKER;
                let what = if own.is_some() { AskedAs::Worker } else if imported { AskedAs::Imported } else { AskedAs::Script };
                let file = match module {
                    Some(_) => crate::electron::scheme_file(&file_asked(src, module)?)?,
                    None if document.is_some() => crate::electron::document_file(&address)?,
                    None => asking(what, || lilyframe_compiler::site::scheme_file(&address))?,
                };
                if own.is_some() && !kept_at_its_origin(&address, &file) {
                    return None;
                }
                let other = lilyframe_compiler::integrity::asks() && (crate::frames::origin_of(&address) != origin || !kept_at_its_origin(&address, &file));
                return lilyframe_compiler::held::read(&file).ok().filter(|bytes| lilyframe_compiler::integrity::holds(&address, other, bytes)).map(decode_script);
            }
            // (No other name is a module's in a page from the web: its folder keeps what every page of its site was given.)
            if module.is_some() && crate::electron::network_page() {
                return None;
            }
            let root = data.site_root.clone()?;
            let file = crate::files::within_site_granted(&root, src, &granted_fs)?;
            // With an envelope from the site's build: its marker, the envelope given by file, the text never read.
            // (Not for a worker: it runs in a world of its own, which the envelope given to this one would not reach.)
            if data.markers
                && CALLER.with(|c| c.get()) != REALM_WORKER
                && !lilyframe_compiler::integrity::asks()
                && let Some((marker, envelope)) = bytecode_of_file(&root, &file)
            {
                data.bytecode_files.push(envelope);
                return Some(marker);
            }
            std::fs::read(&*lilyframe_compiler::site::os_path(&file)).ok().filter(|bytes| lilyframe_compiler::integrity::holds(src, false, bytes)).map(decode_script)
        }
        // An iframe's document of the page's own origin, for the page's scripts, which reach it (`View::frame_document`: the
        // one its frame shows, asked for once): `{e: its element, url: its address, src: as written, name, policy: its
        // referrerpolicy}`. "1" then its text; "0" for one that is not theirs to
        // reach (refused, sent on to another site); nothing for one to be asked for as any other file: no page from the web,
        // or an iframe loaded again (`script.load`).
        "frame.document" => {
            if !page || !crate::electron::network_page() {
                return None;
            }
            let asked = json::parse(arg)?;
            let text = |key: &str| asked.get(key).and_then(Json::str);
            let address = crate::electron::network_address(text("url")?)?;
            let origin = asking_origin(view).to_owned();
            if crate::frames::origin_of(&address) != origin {
                return Some("0".into());
            }
            let node = asked.get("e").and_then(Json::int).and_then(|id| data.element_node.get(&(id as i32)).copied());
            // (Its `referrerpolicy`, else what the page says now: `page.policy`.)
            let policy = lilyframe_compiler::node::meta_referrer_policy(text("policy").unwrap_or(""));
            let loaded = view.frame_document(node, &address, text("src")?.trim(), text("name").unwrap_or(""), policy)?;
            let loaded = loaded.ok().filter(|l| crate::frames::origin_of(&l.frame.url) == origin);
            // (`at`: with the address its redirects ended at, on a line before it. An older bridge does not ask for it.)
            Some(match loaded.and_then(|l| Some((l.frame.url, lilyframe_compiler::held::read(&l.file).ok()?))) {
                Some((at, bytes)) if asked.get("at").is_some() && !at.contains('\n') => format!("2{at}\n{}", decode_script(bytes)),
                Some((_, bytes)) => format!("1{}", decode_script(bytes)),
                None => "0".into(),
            })
        }
        // Whether a script that ran is another origin's, asked without CORS ("1"), by its name: what it throws is not the
        // page's to know (HTML's muted errors).
        "script.foreign" => {
            let address = crate::electron::network_address(arg)?;
            let own = crate::frames::origin_of(&address) == view.origin
                && asking(AskedAs::Script, || lilyframe_compiler::site::scheme_file(&address)).is_none_or(|file| kept_at_its_origin(&address, &file));
            Some(if own { "0" } else { "1" }.into())
        }
        "script.ahead" => {
            // Scripts the page will load soon (`["/assets/a.js", ...]`, each named as `script.load` is asked: a module's
            // imports, a `<link rel=modulepreload>`, a deferred script): a page from the web's are asked of the main
            // process now, all at once (`electron::scheme_file_ahead`), `script.load` then taking each answer, as
            // Chromium fetches a module graph and a page's preloads at the same time. Before, each was fetched when it
            // was loaded, one after the other: Claude's sign-in page spent 7 s of a white window on its 174 modules.
            // Nothing for the page's own files, for anything else, and for a worker's realm.
            if CALLER.with(|c| c.get()) == REALM_WORKER {
                return Some("0".into());
            }
            let asked = json::parse(arg)?;
            let mut sent = 0;
            for src in asked.array().iter().filter_map(Json::str).take(256) {
                if data.sources.contains_key(src) {
                    continue;
                }
                let Named { says, what, address, .. } = named(src);
                if let Some(address) = address {
                    lilyframe_compiler::site::saying(says, || asking(what.unwrap_or(AskedAs::Script), || crate::electron::scheme_file_ahead(&address)));
                    sent += 1;
                }
            }
            Some(sent.to_string())
        }
        // The page's `<meta name=referrer>`, as it is read or as a script changes it: what goes with all it asks for from now
        // on ('' as it is read from its start: its answer's word).
        "page.policy" => {
            if page {
                crate::electron::set_page_policy(lilyframe_compiler::node::referrer_policy(arg));
            }
            None
        }
        // The policy a request of the page goes by over the bridge's own network (`electron::policy_said`): `arg`, its own, else the
        // page's as it is now, else its answer's. A worker's is its page's.
        "page.says" => {
            let own = Some(lilyframe_compiler::node::referrer_policy(arg)).filter(|&own| own != 0);
            Some(crate::electron::policy_said(own).to_owned())
        }
        "page.reads" => {
            data.reads = arg == "1";
            None
        }
        // How far the page's iframes are (`[[its element, its src, whether it has a srcdoc], …]`): 1 for one whose page has
        // loaded or never will, 0 for one still to, 2 for one the view does not have (yet), 4 for one whose document has come.
        "frame.loads" => {
            if !page {
                return None;
            }
            let asked = json::parse(arg)?;
            let state = |of: &Json| {
                let of = of.array();
                let node = of.first().and_then(Json::int).and_then(|id| data.element_node.get(&(id as i32)).copied());
                node.map_or("2", |n| view.frame_loads(n, of.get(1).and_then(Json::str).unwrap_or(""), of.get(2).and_then(Json::boolean) == Some(true)))
            };
            Some(format!("[{}]", asked.array().iter().map(state).collect::<Vec<_>>().join(",")))
        }
        // Whether a picture its elements or their styles show is still to come ("1").
        "load.awaits" => {
            if !page {
                return None;
            }
            Some(if view.awaits_pictures() { "1" } else { "0" }.into())
        }
        "script.coming" => {
            // Scripts a page from the web inserts (named as `script.load` is asked), sent for as `script.ahead` does:
            // whether each is still on its way (`[1,0]`), the page going on meanwhile, as a browser's; `script.load`
            // answers at once for one that came. Wikipedia's page stood still for 200 ms at a time for the scripts its
            // loader inserts. An answer wakes the page (`plugins::wake`), which asks again. A style sheet it adds is asked
            // so too, and is on its way until the page has its rules (`View::bring_in_sheets`).
            let asked = json::parse(arg)?;
            let coming: Vec<&str> = asked
                .array()
                .iter()
                .map(|src| {
                    let Named { says, what, address, .. } = named(Json::str(src).unwrap_or(""));
                    let known = |s: &str| data.sources.contains_key(said_by(s).1);
                    let asks = CALLER.with(|c| c.get()) != REALM_WORKER && !Json::str(src).is_some_and(known);
                    let coming = address.filter(|_| asks).is_some_and(|a| {
                        lilyframe_compiler::site::saying(says, || asking(what.unwrap_or(AskedAs::Script), || crate::electron::scheme_file_ahead(&a)));
                        !crate::electron::picture_come(&a) || view.page.live().is_some_and(|l| l.awaits_sheet(Some(&a)))
                    });
                    if coming { "1" } else { "0" }
                })
                .collect();
            Some(format!("[{}]", coming.join(",")))
        }
        "field.caret" => {
            // Where the caret of a text field is drawn in the viewport: [x, y, height]; none for what is no field shown.
            let node = *data.element_node.get(&arg.trim().parse::<i32>().ok()?)?;
            view.measure_current_lines();
            let (x, top, bottom) = view.caret_place(node)?;
            Some(format!("[{},{},{}]", x - view.bounds.x - view.across(node), top - view.bounds.y, bottom - top))
        }
        "field.show" => {
            // The user typed in the field that has the focus ('typed'), or a key moved its caret ('moved'): the caret is
            // brought in view once the page is laid out with it.
            view.seen = Some(if arg.trim() == "typed" { crate::in_view::Seen::Typed } else { crate::in_view::Seen::Moved });
            view.wake_now();
            None
        }
        "textrects" => {
            // A text range's boxes, one for each line it is on (`Range.getClientRects`): the element's id, and the range's
            // start and end in the element's text (the characters of its text leaves in order). [x, y, width, height]
            // each, in the viewport; [] when none of it is drawn.
            let mut parts = arg.split_whitespace();
            let element = parts.next()?.parse::<i32>().ok()?;
            let (start, end) = (parts.next()?.parse::<usize>().ok()?, parts.next()?.parse::<usize>().ok()?);
            let node = *data.element_node.get(&element)?;
            view.measure_current_lines();
            let (ox, oy) = (view.bounds.x + view.across(node), view.bounds.y);
            let mut rects: Vec<String> = Vec::new();
            let mut at = 0usize;
            for leaf in text_leaves(&view.page, node) {
                let length = view.page.nodes[leaf].text.as_deref().map_or(0, |t| t.chars().count());
                let (from, to) = (start.max(at), end.min(at + length));
                if from <= to && from <= at + length && to >= at {
                    for line in view.selection.lines_of(leaf) {
                        let (first, last) = (line.start, line.start + line.characters.len());
                        let (a, b) = (from - at, to - at);
                        // The line's part of the range (a collapsed range: where its caret is).
                        if b < first || a > last || (a == last && b > a && last > first) {
                            continue;
                        }
                        let x = |i: usize| {
                            let i = i.clamp(first, last) - first;
                            if i < line.starts.len() { line.starts[i] } else { line.end }
                        };
                        let (x0, x1) = (x(a), x(b));
                        rects.push(format!("[{},{},{},{}]", x0 - ox, line.top - oy, (x1 - x0).max(0.0), line.bottom - line.top));
                    }
                }
                at += length;
            }
            Some(format!("[{}]", rects.join(",")))
        }
        // The local files (`lilyframe.fs`): the `fs` capability only, in its folders (`files::in_scope`); never because
        // the site is a folder of this computer. Without it, nothing is answered (the DOM shows no `lilyframe.fs`).
        // Changed only in `fs`'s folders, never in `fs-read`'s nor what is loaded as code (the site's own folder,
        // FrogLight's, a project's packages and manifest, native libraries: `files::loaded_as_code`).
        op if op.starts_with("fs.") => {
            if !page || granted_fs.is_empty() {
                return None;
            }
            let write = data.grants.fs.clone().unwrap_or_default();
            let code: Vec<std::path::PathBuf> = data
                .site_root
                .iter()
                .map(|r| crate::files::resolved_folder(std::path::Path::new(&*lilyframe_compiler::site::os_path(r))))
                .collect();
            crate::files::operate_in(&crate::files::FsScope { read: &granted_fs, write: &write, code: &code }, op, arg)
        }
        // Programs on pseudo-terminals (`lilyframe.pty`, VsCompiled's integrated terminal): the `pty` capability only.
        op if op.starts_with("pty.") => {
            if !data.grants.pty || !page {
                return None;
            }
            crate::pty::operate(op, arg)
        }
        // Node programs on the bridge's isolates (`lilyframe.node`, an application's back-end): the `node` capability
        // only; `main` and `cwd` relative to the site's folder.
        op if op.starts_with("node.") => {
            if !data.grants.node || !page {
                return None;
            }
            let site = data.site_root.as_deref().map(|r| std::path::PathBuf::from(lilyframe_compiler::site::os_path(r).into_owned()));
            crate::node::operate(op, arg, site.as_deref(), data.node_owner)
        }
        // Native host plugins (`--plugin <name>=<library>`, `lilyframe.plugins`): requires `plugin` and main page realm.
        op if op.starts_with("plugin.") => {
            if !data.grants.plugin || !page {
                return None;
            }
            crate::plugins::operate(op, arg)
        }
        // A message for an iframe's page (`iframe.contentWindow.postMessage`, the page's realm): kept for that frame's
        // world, given at its next turn (the frame need not have started yet). The iframe element's id, the target
        // origin, then the message (the bridge's text, its ports handed over: carried as it is). Given only to a page of
        // the target origin (HTML's postMessage), with the origin of the page that sent it, the host's word: '1' taken,
        // '0' dropped (the sending bridge closes what it transferred).
        "frame.post" => {
            if !page {
                return None;
            }
            let (id, rest) = arg.split_once('\n')?;
            let (target, message) = rest.split_once('\n')?;
            let node = *data.element_node.get(&id.trim().parse::<i32>().ok()?)?;
            if !crate::frames::target_matches(target, &view.origin, &view.frame_origin(node)) {
                return Some("0".into());
            }
            let queued = view.post_to_frame(node, target, format!("{}\n{message}", crate::frames::serialized(&view.origin)));
            view.wake_now();
            Some(if queued { "1" } else { "0" }.into())
        }
        // A message from an iframe's page to the page around it (`parent.postMessage`): the target origin, then the
        // message; its owner hands it on, with the origin of the page that sent it, when the page around is of the
        // target origin ('0' when it is not).
        // Tab in the page came to one of its iframes (its host id, then the way); or went past what an iframe's page stops at.
        "frame.tab" => {
            let (id, way) = arg.split_once(' ')?;
            data.frame_tab = Some((id.parse().ok()?, way == "back"));
            None
        }
        "tab.out" => {
            view.tab_left = view.focus_here.map(|_| arg == "back");
            None
        }
        "frame.up" => {
            if !page || !data.frame {
                return None;
            }
            let (target, message) = arg.split_once('\n')?;
            if !crate::frames::target_matches(target, &view.origin, view.parent_origin.as_deref().unwrap_or("")) {
                return Some("0".into());
            }
            data.frame_outbox.push(format!("{}\n{message}", crate::frames::serialized(&view.origin)));
            Some("1".into())
        }
        // Where the page's window is on the screen (`screenX`, `screenY`).
        "window.at" => {
            let (x, y) = crate::session::screen_origin();
            Some(format!("{x} {y}"))
        }
        // A message for a page further away (`top.postMessage` in an iframe's iframe, and the answer to it): how many pages
        // out, then the serials of the iframes in, with commas; the target origin; the message. Each page on the way hands
        // it on (`frames::Far`); the target origin is looked at here for a page around this one, by this side's word of its
        // origin, and again where it arrives.
        "frame.far" => {
            if !page {
                return None;
            }
            let mut lines = arg.splitn(4, '\n');
            let (up, down, target, message) = (lines.next()?.parse::<usize>().ok()?, lines.next()?, lines.next()?, lines.next()?);
            let down: Vec<u64> = down.split(',').filter(|s| !s.is_empty()).map(str::parse).collect::<Result<_, _>>().ok()?;
            if up == 0 && down.is_empty() || up > view.ancestors.len() || down.len() > 64 {
                return Some("0".into());
            }
            let origin = view.origin.clone();
            if down.is_empty() && !crate::frames::target_matches(target, &origin, &view.ancestors[up - 1]) {
                return Some("0".into());
            }
            let text = message.to_owned();
            let sent = view.far_post(crate::frames::Far { up, down, back: (0, Vec::new()), target: target.to_owned(), origin, text });
            Some(if sent { "1" } else { "0" }.into())
        }
        // The iframes of a page further out (`top.length`, `top[0]`, `top.frames[name]`), two pages out or more, and a name
        // or a place: the iframe's serial, then 'in' for the one this page is in (the next page out), 'same' (an origin that
        // is this page's) or 'other'; nothing when there is none; how many there are for no name.
        "frame.out" => {
            if !page {
                return None;
            }
            let (up, key) = arg.split_once('\n')?;
            let (within, list) = view.outer.get(up.parse::<usize>().ok()?.checked_sub(2)?)?;
            let list = list.borrow();
            if key.is_empty() {
                return Some(list.len().to_string());
            }
            let found = match key.parse::<usize>().ok().filter(|i| i.to_string() == key) {
                Some(i) => list.get(i),
                None => list.iter().find(|s| s.name == key),
            };
            Some(found.map_or_else(String::new, |s| {
                let same = !s.origin.is_empty() && s.origin != "null" && s.origin == view.origin;
                let number = view.number_of(s.serial).map(|n| format!("\n{n}")).unwrap_or_default();
                format!("{}\n{}{number}", s.serial, if s.serial == *within { "in" } else if same { "same" } else { "other" })
            }))
        }
        // Another iframe of the page around this one (`parent.frames[name]`, `parent[1]`), by its name or its place there:
        // its serial, then 'self', 'same' (an origin that is this page's) or 'other', then the address of one that is
        // 'same'; nothing when there is none.
        "frame.find" => {
            if !page || !data.frame {
                return None;
            }
            let (own, list) = view.siblings.as_ref()?;
            let list = list.borrow();
            let at = arg.parse::<usize>().ok().filter(|i| i.to_string() == arg);
            let found = match at {
                Some(i) => list.get(i),
                None => list.iter().find(|s| !arg.is_empty() && s.name == arg),
            };
            Some(found.map_or_else(String::new, |s| {
                let same = !s.origin.is_empty() && s.origin != "null" && s.origin == view.origin;
                let (relation, address) = if s.serial == *own { ("self", "") } else if same { ("same", s.address.as_str()) } else { ("other", "") };
                let number = view.number_of(s.serial).map(|n| format!("\n{n}")).unwrap_or_default();
                format!("{}\n{relation}\n{address}{number}", s.serial)
            }))
        }
        // How many iframes the page around has (`parent.length`).
        "frame.count" => {
            if !page || !data.frame {
                return None;
            }
            Some(view.siblings.as_ref()?.1.borrow().len().to_string())
        }
        // A message for another iframe of the page around: its serial, the target origin, the message. As `frame.post`,
        // given only to a page of the target origin, which is looked at again when it is handed on.
        "frame.side" => {
            if !page || !data.frame {
                return None;
            }
            let (to, rest) = arg.split_once('\n')?;
            let (target, message) = rest.split_once('\n')?;
            let to = to.parse::<u64>().ok()?;
            let list = view.siblings.as_ref()?.1.clone();
            let reached = list.borrow().iter().any(|s| s.serial == to && crate::frames::target_matches(target, &view.origin, &s.origin));
            if !reached || data.side_outbox.len() >= 1024 {
                return Some("0".into());
            }
            data.side_outbox.push((to, target.to_owned(), message.to_owned()));
            Some("1".into())
        }
        "image.put" => {
            if !page {
                return None;
            }
            let (url, b64) = arg.split_once('\n')?;
            let bytes = crate::files::base64_decode(b64)?;
            let length = bytes.len();
            let Some((w, h)) = crate::images::put_web_image(url, bytes) else {
                crate::images::trace_image!("put", url, "{}: {length} bytes given by a script, not an image", crate::images::traced(url));
                return Some("0".into());
            };
            crate::images::trace_image!("put", url, "{}: {length} bytes given by a script, {w}x{h}", crate::images::traced(url));
            view.wake_now();
            Some(format!("[{w},{h}]"))
        }
        // The file `image.put` keeps for an address, in base64, for a canvas to draw it (a raster's bytes or an SVG's text:
        // its pixels are the bridge's); nothing once it is gone (the bridge fetches it again). That of an img's answer
        // (`fetch.answers`) by its address, resolved, and on the next line `cors` or `no-cors`: what CORS let this page read,
        // or what it did not, which taints the canvas; or the file the main process named, when the page was built with that one.
        "image.bytes" => {
            match arg.split_once('\n') {
                Some((address, mode)) if page || CALLER.with(|c| c.get()) == REALM_FRAME => {
                    let kept = crate::images::kept_image_file(&crate::images::answered_image_key(address, mode == "cors", &view.origin), false);
                    if kept.is_none() && page {
                        let file = crate::electron::file_kept(&picture_asked(arg).1)?;
                        let bytes = lilyframe_compiler::held::read(&lilyframe_compiler::site::os_path(&file)).ok()?;
                        return Some(crate::files::base64_encode(&bytes));
                    }
                    kept
                }
                None if page => crate::images::kept_image_file(arg.trim(), true),
                _ => None,
            }
        }
        // Whether an image of the web is still to come ("1"), asked now if it was not (`electron::picture_file`): its img
        // waits for it, not its page. One that says how it is asked for (`picture_asked`) may be another origin's: nothing
        // when the main process does not fetch it, its page's bridge then asking by itself. It is the request the page was
        // built with: asked for by the bridge too, each picture of another origin was downloaded twice, once to be drawn
        // and once for its `load`.
        "image.coming" => {
            if !page {
                return None;
            }
            let (address, name) = picture_asked(arg);
            let answer = if !arg.contains('\n') {
                crate::electron::picture_file(&name)
            } else if crate::electron::answers(&address) {
                crate::electron::picture_ahead(&name)
            } else {
                return None;
            };
            let coming = answer == lilyframe_compiler::site::PictureAnswer::Coming;
            if coming {
                data.images_wait.insert(arg.to_owned(), name);
            }
            Some(if coming { "1".into() } else { "0".into() })
        }
        // An image of the web that no img of the page has any more, whose server says not to store it: the next one asks again.
        "image.forget" => {
            if page {
                crate::electron::forget_file(&picture_asked(arg).1);
            }
            None
        }
        // A blob: address the page revoked, that no img of it has: its picture goes once nothing shows it.
        "image.revoke" => {
            if page {
                crate::images::revoke_web_image(arg);
            }
            None
        }
        // Whether the page's lazy images wait to be near the window ("1"): told by `__lily_images_near` once they are.
        "images.wait" => (page && view.page.live().is_some_and(|l| l.lazy_images_wait())).then(|| "1".into()),
        // Whether the page is shown before a font of its rules ("1"), which is to come (`site::late_fonts`): its
        // `document.fonts` is not ready until then.
        "fonts.coming" => {
            if !page {
                return None;
            }
            Some(if lilyframe_compiler::site::late_fonts().is_some() { "1".into() } else { "0".into() })
        }
        // An image file's size as it shows (`images::file_image_size`: "[w,h]", turned by its EXIF orientation;
        // "[w,h,1]" for an SVG; "0" for no file or no image): its img's naturalWidth and naturalHeight, the file found
        // as `resource.exists` finds it. Nothing for an address the main process answers with bytes (the bridge then
        // fetches it, and reads its size itself). One of the web has two numbers more, "[w,h,svg,readable,passing]": 1 when
        // the page's scripts may read it, 1 when its server says not to store it (`electron::picture_told`).
        "image.size" => {
            if !page {
                return None;
            }
            let (address, name) = picture_asked(arg);
            let file = if !address.starts_with("file:") && crate::electron::answers(&address) {
                let web = crate::electron::web_address(&address);
                let Some(file) = lilyframe_compiler::site::scheme_file(&name) else { return web.then(|| "0".into()) };
                let path = std::path::PathBuf::from(&*lilyframe_compiler::site::os_path(&file));
                if web {
                    let Some(size) = crate::images::file_image_size(&path) else { return Some("0".into()) };
                    let told = crate::electron::picture_told(&name);
                    let size = size.trim_end_matches(']');
                    let svg = if size.matches(',').count() < 2 { ",0" } else { "" };
                    return Some(format!("{size}{svg},{},{}]", u8::from(told.readable), u8::from(told.passing)));
                }
                Some(path)
            } else if arg.contains('\n') {
                // (How it is asked for says nothing of a file of the site: asked again by its path.)
                return None;
            } else {
                let root = data.site_root.as_deref()?;
                crate::files::within_site_granted(root, arg, &granted_fs)
                    .map(|p| std::path::PathBuf::from(&*lilyframe_compiler::site::os_path(&p)))
                    .or_else(|| (!granted_fs.is_empty()).then(|| crate::files::in_scope(&granted_fs, arg, true).ok()).flatten())
            };
            Some(file.and_then(|f| crate::images::file_image_size(&f)).unwrap_or_else(|| "0".into()))
        }
        // A picture of the site decoded ahead of its being drawn (`img.decode()`), by the host that draws it: "1" when it will say
        // once the pixels are there (`__lily_pictures_decoded`); nothing for a host that does not, or a picture that is no file
        // of the site's.
        "image.decode" => {
            if !page || !view.settles_pictures || arg.contains('\n') {
                return None;
            }
            let root = data.site_root.as_deref()?;
            let file = crate::files::within_site_granted(root, arg, &granted_fs)?;
            view.wanted_pictures.push((arg.to_owned(), lilyframe_compiler::site::full_path(&file)));
            Some("1".into())
        }
        // The site's folder as an address, when a path from the root (`/assets/a.js`, a page's address's) names a file of it:
        // what a module of that name is.
        "site.rooted" => {
            let root = data.site_root.as_deref()?;
            let path = lilyframe_compiler::site::unescape(arg);
            let path = path.strip_prefix('/').filter(|p| p.as_bytes().get(1) == Some(&b':')).unwrap_or(&path);
            let rooted = crate::files::inside_site(root, path).is_none() && crate::files::from_site_root(root, path).is_some();
            rooted.then(|| crate::live::file_href(root))
        }
        // A file of the page's site, for a page script's std.webgl (a model, a picture): its path, or "".
        #[cfg(feature = "webgl")]
        "site.file" => {
            if !page {
                return None;
            }
            let found = crate::froglet::dom::page_file(data.site_root.as_deref()?, data.page_directory.as_deref()?, arg);
            Some(found.map_or_else(String::new, |p| p.to_string_lossy().into_owned()))
        }
        "resource.exists" => {
            // (An address of an Electron app's own scheme: whether its handler answers it, with a file or with bytes; for a
            // page from the web, an address of the web, or a path from its origin, the main process's network.)
            // (A style sheet's, a picture's or a module's, by the words it is asked with; or a picture of an app's own scheme.)
            let Named { what, module, name, address, .. } = named(arg);
            let address = address.unwrap_or_else(|| name.to_owned());
            if !name.starts_with("file:") && crate::electron::answers(&address) {
                let find = || if module { crate::electron::scheme_file(&address) } else { lilyframe_compiler::site::scheme_file(&address) };
                let file = match what { Some(what) => asking(what, find), None => find() };
                // (A sheet that is not the one its link says is none: `held`.)
                let as_said = |f: &str| {
                    !lilyframe_compiler::integrity::asks() || {
                        let other = crate::frames::origin_of(&address) != asking_origin(view) || !kept_at_its_origin(&address, f);
                        lilyframe_compiler::held::read(f).is_ok_and(|bytes| lilyframe_compiler::integrity::holds(&address, other, &bytes))
                    }
                };
                let exists = file.is_some_and(|f| lilyframe_compiler::held::is_file(&f) && as_said(&f));
                return Some(if exists { "1".into() } else { "0".into() });
            }
            let root = data.site_root.as_deref()?;
            let found = crate::files::within_site_granted(root, arg, &granted_fs)
                .map(|p| std::path::PathBuf::from(&*lilyframe_compiler::site::os_path(&p)))
                .or_else(|| (!granted_fs.is_empty()).then(|| crate::files::in_scope(&granted_fs, arg, true).ok()).flatten());
            let as_said = |p: &std::path::Path| !lilyframe_compiler::integrity::asks() || std::fs::read(p).is_ok_and(|bytes| lilyframe_compiler::integrity::holds(arg, false, &bytes));
            let exists = found.is_some_and(|p| p.is_file() && as_said(&p));
            Some(if exists { "1".into() } else { "0".into() })
        }
        // A canvas taken out of the page: its element's id. Its pixels and its texture go.
        "canvas.gone" => {
            view.forget_canvas(arg.parse().ok()?);
            Some("1".into())
        }
        "canvas" => {
            if !page {
                return None;
            }
            // A canvas drawn into: its element's id, its bitmap's width and height, its RGBA pixels in base64 (a bridge
            // whose host does not take them as they are: `host_op_bytes`). Returning `"1"` keeps `09-host.js` from
            // disabling `canvasesShown`.
            let mut parts = arg.splitn(4, ' ');
            let id = parts.next()?.parse::<i32>().ok()?;
            let (w, h) = (parts.next()?.parse::<u32>().ok()?, parts.next()?.parse::<u32>().ok()?);
            let rgba = crate::files::base64_decode(parts.next()?)?;
            let node = data.element_node.get(&id).copied();
            Some(show_canvas(view, id, node, w, h, rgba))
        }
        // A page from the web's document.cookie (`cookie.get`: its address) and a cookie its script sets (`cookie.set`:
        // its address, a line, the cookie): its window's session's cookies, which its servers set too, as Chromium's
        // cookie store is the page's and the network's. None elsewhere: the page keeps its own (07-window.js).
        "cookie.get" => {
            // (An iframe's page has the cookies of its own origin when the main process loaded it as a frame of its own,
            // `web_frame`: the network's, as Chromium's cookie store is every frame's. Never for an opaque origin's page, a
            // sandbox's without allow-same-origin: its address's cookies are not its, and its bridge refuses document.cookie
            // as Chromium does, `opaque_cookies`.)
            if cookies_refused(page, data.frame, data.web_frame.is_some(), &view.origin) {
                return None;
            }
            crate::electron::cookie(arg, None)
        }
        "cookie.set" => {
            if cookies_refused(page, data.frame, data.web_frame.is_some(), &view.origin) {
                return None;
            }
            let (url, line) = arg.split_once('\n')?;
            crate::electron::cookie(url, Some(line))
        }
        // The page's localStorage and sessionStorage (`storage.load`: `local` or `session`, a line, the page's address: its
        // items, [[key, value]]) and a change it made (`storage.set`: {kind, url, key, value}, a null value for a key taken
        // out, a null key for all): an Electron app's main process keeps them from one page to the next, as Chromium's
        // browser process does. None elsewhere: the page keeps its own (07-window.js). Whose they are, as for the cookies.
        "storage.load" | "storage.set" => {
            if cookies_refused(page, data.frame, data.web_frame.is_some(), &view.origin) {
                return None;
            }
            if op == "storage.set" {
                return crate::electron::storage_set(arg).then(|| "1".into());
            }
            let (kind, url) = arg.split_once('\n')?;
            crate::electron::storage(kind, url)
        }
        // The page, or another it has the window of, sent elsewhere (goes.rs): {up, down, node (one of its own iframes, by
        // its element), url (whole), replace, reload, post: {type, body in base64}, policy, reading}. 'goes'; 'nobody' for a
        // page this host does not have or show; 'refused' when it may not (a SecurityError for the script that asked);
        // 'stays' for one still read that the app keeps.
        "frame.go" => {
            if !page {
                return None;
            }
            let request = json::parse(arg)?;
            let text = |k: &str| request.get(k).and_then(Json::str).unwrap_or("").to_owned();
            let is = |k: &str| request.get(k).and_then(Json::boolean) == Some(true);
            let up = request.get("up").and_then(Json::num).unwrap_or(0.0) as usize;
            let mut down: Vec<u64> = text("down").split(',').filter(|s| !s.is_empty()).map(str::parse).collect::<Result<_, _>>().ok()?;
            if let Some(id) = request.get("node").and_then(Json::num) {
                let serial = data.element_node.get(&(id as i32)).copied().and_then(|node| view.seat_blank_frame(node));
                let Some(serial) = serial else { return Some("nobody".into()) };
                down = vec![serial];
            }
            // (The window's own page goes its own way, below.)
            if up == 0 && down.is_empty() && !data.frame {
                return Some("nobody".into());
            }
            let post = request.get("post").and_then(|p| Some((p.get("type")?.str()?.to_owned(), p.get("body")?.str()?.to_owned())));
            let mut go = crate::goes::Go {
                url: text("url"),
                replace: is("replace") || is("reload"),
                reload: is("reload"),
                post,
                user: data.activation_fresh(),
                // (The link's or the form's own, else what this page says now: its answer's, the main process has.)
                policy: crate::electron::page_word(own_policy(&request)).to_owned(),
                asker: view.asker.clone(),
                origin: view.origin.clone(),
                own: up == 0 && down.is_empty(),
                ..Default::default()
            };
            // (A form of a page whose sandbox has no allow-forms goes nowhere.)
            if is("form") && view.sandboxed.kept & lilyframe_compiler::node::Sandbox::NO_FORMS != 0 {
                eprintln!("a form is not sent: its page's sandbox has no allow-forms");
                return Some("nobody".into());
            }
            if go.own && go.reload && view.joint.borrow().posted(view.serial()) {
                eprintln!("location.reload(): this page came by a form, which would be sent once more: it stays");
                return Some("stays".into());
            }
            if go.own && is("reading") {
                (go.told, go.unread) = (true, true);
                if !crate::electron::may_go(&go) {
                    return Some("stays".into());
                }
            }
            let asked = view.ask_to_go(up, down, go, data.touched);
            Some(match asked { crate::frames::Asked::Goes => "goes", crate::frames::Asked::Nobody => "nobody", crate::frames::Asked::Refused => "refused" }.into())
        }
        // What an iframe of this page (its element) shows now: its address when that page is of this one's origin, nothing
        // when it is another's.
        "frame.here" => {
            if !page {
                return None;
            }
            let node = *data.element_node.get(&arg.trim().parse::<i32>().ok()?)?;
            view.frame_address(node)
        }
        // The page's own address changed without another document ({url, replace}: a fragment, `pushState`), and how many
        // steps the pages of the window made (`history.length`): one history, theirs and their iframes'.
        "history" => {
            if page {
                let request = json::parse(arg)?;
                view.joint.borrow_mut().wrote(view.serial(), request.get("url")?.str()?, request.get("replace").and_then(Json::boolean) == Some(true));
            }
            None
        }
        "history.length" => Some(view.joint.borrow().length().to_string()),
        // `history.go(delta)`: each page of the window its part of it, at its next turn (`__lily_history` within a
        // document). One its sandbox keeps from the window's page moves nobody but itself.
        "history.go" => {
            if !page {
                return None;
            }
            let kept = view.sandboxed.kept & lilyframe_compiler::node::Sandbox::TOP > 1;
            view.joint.borrow_mut().go(arg.trim().parse().ok()?, kept.then(|| view.serial()));
            view.wake_now();
            Some("1".into())
        }
        "navigate" => {
            // {url, replace} or {url, reload}: the host opens it after the call (the page is replaced). A web or mail
            // address leaves the app: to the system's browser or mail client (`external`), on the user's gesture or with
            // the `open-external` capability only (a page sending what it read to a site of its choice, unasked).
            // "goes" only when this page is certain to be left: it is read no further then (07-window.js), and one kept
            // after all would stay half read.
            let request = json::parse(arg)?;
            let url = request.get("url").and_then(Json::str).map(str::to_owned)?;
            let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
            // A window form is for the main process alone. A sandbox refusal or an absent transport
            // must never fall back to an external opener or a URL-only request.
            let form = request.get("form").is_some() || request.get("post").is_some();
            if form {
                let top = page && !data.frame && crate::electron::active() && crate::electron::network_page();
                if !window_form_allowed(&request, top, view.sandboxed.kept) {
                    return Some("1".into());
                }
            }
            #[cfg(unix)]
            if !form && let Some(socket) = data.browser.clone() {
                if page && !data.frame && matches!(scheme.as_str(), "http" | "https") && crate::external::allowed(&url).is_some() {
                    let replace = request.get("replace").and_then(Json::boolean).unwrap_or(false);
                    let kind = if data.take_activation() { "link" } else if replace { "replace" } else { "redirect" };
                    let message = format!("{kind}\t{url}");
                    let _ = std::os::unix::net::UnixDatagram::unbound().and_then(|sender| {
                        sender.set_nonblocking(true)?;
                        sender.send_to(message.as_bytes(), socket)
                    });
                }
                return Some("1".into());
            }
            // (A page in an Electron app's window going to another: the main process's to load, as Electron's will-navigate
            // and loadURL; the window is started again on it. One from the web to the web alone; one of the app's own to a
            // file or to a scheme, which it judges (`_mayGo`) once the app has heard of it. Alone, the window left with its
            // page: the main process closed it.)
            if page && !data.frame && crate::electron::active() {
                let web = matches!(scheme.as_str(), "http" | "https");
                let known = request.get("reload").is_some()
                    || if crate::electron::network_page() {
                        web
                    } else {
                        !web && !matches!(scheme.as_str(), "mailto" | "about" | "blob" | "data" | "javascript")
                    };
                if known {
                    let goes = lilyframe_compiler::site::saying(own_policy(&request), || crate::electron::navigate(arg));
                    if goes.is_none() {
                        eprintln!("navigate: {url}: the main process did not answer");
                    }
                    return Some(if goes == Some(true) { "goes" } else { "1" }.into());
                }
                if !web && scheme != "mailto" {
                    eprintln!("navigate: {url}: not a page of this one's");
                    return Some("1".into());
                }
            }
            if matches!(scheme.as_str(), "http" | "https" | "mailto") {
                if page && crate::external::allowed(&url).is_some() && (data.grants.open_external || data.take_activation()) {
                    data.opened.push(url);
                } else {
                    eprintln!("navigate: {url} not opened: the user's gesture or the 'open-external' capability is needed");
                }
                return Some("1".into());
            }
            let opened = data.opens_pages && data.site_root.as_deref().is_some_and(|root| crate::files::site_page(root, url.split(['?', '#']).next().unwrap_or("")).is_some());
            data.navigation = Some(url);
            Some(if opened { "goes" } else { "1" }.into())
        }
        "fetch" => {
            // The site's own files (Edge fetches no file: address at all), and with the `fs` capability its folders:
            // another file of this machine is not found, whether it exists or not.
            let request = json::parse(arg)?;
            let url = request.get("url")?.str()?;
            // (An Electron app's own scheme answered with bytes rather than a file (`protocol.handle` returning a
            // `Response`, a request with a body): the main process's handler answers the request itself, as Electron's.
            // A page from the web's request of the web too: the main process is its network, its session's cookies,
            // listeners and CORS. So is any page's request of the web that its session is to judge, `asked`, and a WebSocket it opens,
            // which the main process lets go or not.)
            if !url.starts_with("file:") && (crate::electron::answers(url) || page && asked_of_session(&request, url)) {
                // An image the page has already (`picture`: the bridge decoding an img's bytes for a canvas or a WebGL
                // texture): read from the file the main process keeps for its address, rather than the request sent to
                // the network again and its bytes carried back in base64 (a second a texture on webglsamples' aquarium).
                if request.get("picture").and_then(Json::boolean) == Some(true)
                    && (!crate::electron::web_address(url) || crate::frames::origin_of(url) == asking_origin(view))
                    && let name = picture_asked(&format!("{url}\n{}", picture_mode(&request))).1
                    && let Some(file) = lilyframe_compiler::site::scheme_file(&name)
                    && (!crate::electron::web_address(url) || crate::electron::picture_told(&name).readable)
                {
                    let path = lilyframe_compiler::site::os_path(&file);
                    if lilyframe_compiler::held::is_file(&path) {
                        return Some(crate::files::fetch_path(&path));
                    }
                }
                let answer = lilyframe_compiler::site::saying(own_policy(&request), || crate::electron::protocol_fetch(arg)).unwrap_or_else(|| "{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into());
                if !is_opaque(&answer) {
                    return Some(answer);
                }
                let image = is_image(&request);
                let keep = request.get("keep").and_then(Json::str).filter(|_| page);
                return Some(match image.then(|| keep_opaque(url, keep, &answer, None, &view.origin)).flatten() {
                    Some(size) => {
                        view.wake_now();
                        format!("{},\"kept\":{size}}}", opaque_told(false).trim_end_matches('}'))
                    }
                    None => opaque_told(image).into(),
                });
            }
            // (An Electron app's own scheme, `vscode-file://…`: the file its main process says, wherever it is.)
            if !url.starts_with("file:") {
                let file = crate::electron::active().then(|| lilyframe_compiler::site::scheme_file(url)).flatten();
                return Some(match file {
                    Some(f) => crate::files::fetch_path(&lilyframe_compiler::site::os_path(&f)),
                    None if crate::electron::active() && crate::electron::own_scheme(url) => "{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into(),
                    None => return None,
                });
            }
            // The path checked is the one read (not the address parsed again another way): the site's (by component,
            // links resolved, one leading out of it only into a granted folder), or one of the `fs` folders'.
            // (Another realm than the page's, a worker's: the site's files only.)
            let path = data
                .site_root
                .as_ref()
                .and_then(|root| crate::files::within_site_granted(root, url, &granted_fs))
                .map(|p| lilyframe_compiler::site::os_path(&p).into_owned())
                .or_else(|| (!granted_fs.is_empty()).then(|| crate::files::in_scope(&granted_fs, url, true).ok()).flatten().map(|p| crate::grants::display(&p)));
            match path {
                Some(p) => Some(crate::files::fetch_path(&p)),
                None => Some("{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into()),
            }
        }
        // Whether the page's session listens to requests of the web: the bridge's own network then carries none of them.
        // (Whoever asks: an iframe's realm is told too, and sends nothing of its own.)
        "page.filtered" => Some(if crate::electron::filtered() { "1" } else { "0" }.into()),
        "page.iterations" => {
            // It listens to `animationiteration`: its animations that draw nothing are woken for each.
            crate::motion::hear_iterations();
            None
        }
        "page.last-events" => {
            // It listens to one of the events a page that is left gets: the main process, told once, gives it the time for
            // them (`Scripts::page_left`).
            if !std::mem::replace(&mut data.hears_leaving, true) {
                crate::electron::send_event("{\"ev\":\"last-events\"}");
            }
            None
        }
        // Its script asks the page to go: its `beforeunload` starts ("1"), or is over.
        "page.leaving" => {
            LEAVING.set(if arg == "1" { LEAVING.get() + 1 } else { LEAVING.get().saturating_sub(1) });
            None
        }
        "fetch.later" => {
            // A request a page from the web makes of the web (`fetch`, an asynchronous `XMLHttpRequest`, an image of
            // another origin), sent to the main process, its network, without waiting for its answer: a ticket, which
            // `fetch.answers` turns into the answer once it came, the page running meanwhile (its timers, the user's
            // input, its drawing), as Chromium's renderer does while its network service answers. None for anything
            // else (the bridge then asks `fetch`, which answers at once from this machine), and for a worker's realm
            // (its turns poll no ticket).
            if CALLER.with(|c| c.get()) == REALM_WORKER {
                return None;
            }
            let request = json::parse(arg)?;
            let url = request.get("url")?.str()?;
            if url.starts_with("file:") || !(crate::electron::answers(url) || page && asked_of_session(&request, url)) {
                return None;
            }
            // (`raw`, a bridge that takes a body as bytes: its fetch and its XMLHttpRequest.)
            let raw = request.get("raw").and_then(Json::boolean) == Some(true);
            // (`pieces`: one that takes it as it comes.)
            let pieces = raw && request.get("pieces").and_then(Json::boolean) == Some(true);
            let ask = match (raw, pieces) {
                (_, true) => crate::electron::protocol_fetch_pieces_later,
                (true, _) => crate::electron::protocol_fetch_raw_later,
                _ => crate::electron::protocol_fetch_later,
            };
            let mut later = lilyframe_compiler::site::saying(own_policy(&request), || ask(arg))?;
            if crate::images::trace_images() && request.get("destination").and_then(Json::str) == Some("image") {
                crate::images::trace_image!("asked", url, "{url}: an image of another origin asked of the network");
                later.traced = Some(url.to_owned());
            }
            // (`keep`: an img's request, whose bytes stay here, drawn by that address, its script told their size.)
            if raw && page {
                later.keep = request.get("keep").and_then(Json::str).filter(|k| !k.is_empty()).map(str::to_owned);
            }
            later.image = is_image(&request).then(|| url.to_owned());
            let ticket = data.next_later;
            data.next_later += 1;
            data.later.insert(ticket, later);
            Some(format!("{{\"ticket\":{ticket}}}"))
        }
        "fetch.answers" => {
            // The answers come of the tickets asked (`[1,2]`): `[[1,{answer}]]`, each given once and forgotten; a
            // request the main process went before answering is answered as `fetch`'s, not found. Those not come yet
            // are not in it. One whose body came as bytes says its length after it, `[1,{answer},length]`, and
            // `fetch.body` gives them. An image kept here (`keep`) says its size instead, `[1,{answer},null,[w,h]]`, as
            // `image.size` says a file's.
            // One that is taken as it comes (`pieces`) and is not over says so in a fifth place, 1: what came of its body is the
            // third's; then `[1,null,length,null,1]` as more does, 0 in the fifth place at its end, -1 when it failed midway.
            let asked = json::parse(arg)?;
            data.bodies.clear();
            let mut answers = Vec::new();
            for ticket in asked.array().iter().filter_map(Json::num) {
                let ticket = ticket as u64;
                let Some(later) = data.later.get_mut(&ticket) else { continue };
                let answer = if later.in_pieces() {
                    let Some(piece) = later.take_piece() else { continue };
                    match piece {
                        // (All of it at once: as any other answer.)
                        crate::electron::Piece { head: Some(head), bytes, over: Some(true) } => head.map(|text| (text, Some(bytes))),
                        crate::electron::Piece { head: Some(None), .. } => None,
                        // (Nothing of an opaque one is its page's to read.)
                        crate::electron::Piece { head: Some(Some(head)), .. } if is_opaque(&head) => {
                            data.later.remove(&ticket);
                            answers.push(format!("[{ticket},{}]", opaque_told(false)));
                            continue;
                        }
                        crate::electron::Piece { head, bytes, over } => {
                            let length = if bytes.is_empty() { "null".into() } else { bytes.len().to_string() };
                            let state = match over {
                                None => 1,
                                Some(true) => 0,
                                Some(false) => -1,
                            };
                            answers.push(format!("[{ticket},{},{length},null,{state}]", head.flatten().unwrap_or_else(|| "null".into())));
                            if !bytes.is_empty() {
                                data.bodies.insert(ticket, bytes);
                            }
                            if over.is_some() {
                                data.later.remove(&ticket);
                            }
                            continue;
                        }
                    }
                } else {
                    let Some(answer) = later.take_raw() else { continue };
                    answer
                };
                let (traced, keep, image) = (later.traced.take(), later.keep.take(), later.image.take());
                data.later.remove(&ticket);
                let (answer, body) = answer.unwrap_or_else(|| ("{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into(), None));
                if let Some(url) = traced {
                    trace_network_image(&url, &answer);
                }
                if is_opaque(&answer) {
                    answers.push(match image.as_ref().and_then(|url| keep_opaque(url, keep.as_deref(), &answer, body, &view.origin)) {
                        Some(size) => {
                            view.wake_now();
                            format!("[{ticket},{},null,{size}]", opaque_told(false))
                        }
                        None => format!("[{ticket},{}]", opaque_told(image.is_some())),
                    });
                    continue;
                }
                let body = match (keep.zip(image), body) {
                    (Some((name, url)), Some(body)) if answered_well(&answer) => {
                        let key = crate::images::answered_image_key(&url, true, &view.origin);
                        match crate::images::keep_answered_image(Some(&name), &key, body, false, says_no_store(&answer)) {
                            Ok(size) => {
                                crate::images::trace_image!("put", &url, "{}: kept as it came, {size}", crate::images::traced(&url));
                                view.wake_now();
                                answers.push(format!("[{ticket},{answer},null,{size}]"));
                                continue;
                            }
                            Err(body) => Some(body),
                        }
                    }
                    (_, body) => body,
                };
                answers.push(match body {
                    Some(body) => {
                        let length = body.len();
                        data.bodies.insert(ticket, body);
                        format!("[{ticket},{answer},{length}]")
                    }
                    None => format!("[{ticket},{answer}]"),
                });
            }
            Some(format!("[{}]", answers.join(",")))
        }
        "fetch.body" => {
            // The body of the answer just given of that ticket, as bytes (`take_answer_bytes`): an ArrayBuffer to the
            // script. Nothing when there is none, or it was taken.
            let body = data.bodies.remove(&arg.trim().parse::<u64>().ok()?)?;
            data.answer_bytes = Some(body);
            None
        }
        "fetch.forget" => {
            // A request whose asker no longer wants its answer (aborted, its document gone): its answer is dropped as it
            // comes.
            let ticket = arg.trim().parse::<u64>().ok()?;
            Some(if data.later.remove(&ticket).is_some() { "1" } else { "0" }.into())
        }
        "open" => {
            // Another window: outside the app, a web or mail address only, on the user's gesture or with the
            // `open-external` capability (the bridge asks for the same); the host hands it to the system. A page of the
            // site itself (a `file:` address, the host checks it is one) opens in a window of the app's own, on the
            // user's gesture only, as a browser's window.open of its own site.
            let url = json::parse(arg)?.get("url")?.str()?.to_owned();
            // (One window a gesture, this page's gesture taken, as lily/window-controls has it; open-external opens
            // without one; only the page's realm opens one.)
            if page && crate::external::allowed(&url).is_some() && (data.grants.open_external || data.take_activation()) {
                data.opened.push(url);
            } else if page && !data.frame && url.starts_with("file:") && data.site_root.is_some() && data.take_activation() {
                data.windows.push(url);
            }
            None
        }
        // The window full screen for the page (dom/js/0898-fullscreen.js): "?" whether it may be, "1" asked for, on this
        // page's gesture (taken), "0" given back. The main process does it, and answers with the window's state.
        "window.fullscreen" => {
            if !page || data.frame || !crate::electron::active() {
                return None;
            }
            let on = arg == "1";
            if arg == "?" {
                return Some("1".into());
            }
            if on && !data.take_activation() {
                return Some("0".into());
            }
            Some(if crate::electron::send_event(&format!("{{\"ev\":\"html-full-screen\",\"on\":{on}}}")) { "1" } else { "0" }.into())
        }
        // What the desktop around the window gives an app's page (`lilyframe.dialog`, `.shell`, `.menu`: desktop.rs).
        "desktop.available" => {
            if !page || data.frame {
                return None;
            }
            Some(format!(
                "{{\"dialog\":{},\"menu\":{},\"reveal\":{}}}",
                crate::desktop::dialogs_available(),
                crate::desktop::menu_available() && crate::desktop::page_menus(),
                !granted_fs.is_empty()
            ))
        }
        // A file input's dialog, on the user's gesture: run at the next frame, as those below.
        "files.choose" => {
            let asked = json::parse(arg)?;
            let flag = |name: &str| asked.get(name).and_then(|v| v.boolean()).unwrap_or(false);
            let folders = flag("folder");
            let options = crate::desktop::OpenOptions { files: !folders, folders, multiple: flag("multiple"), ..Default::default() };
            let kinds = asked.get("accept").and_then(|v| v.str()).unwrap_or_default().split(',').map(|k| k.trim().to_ascii_lowercase()).filter(|k| !k.is_empty());
            if !crate::desktop::dialogs_available() || data.dialogs.len() >= MAX_DIALOGS || !data.take_activation() {
                return Some("0".into());
            }
            data.dialogs.push((asked.get("id")?.int()?, Dialog::Files(options, kinds.collect())));
            view.wake_now();
            Some("1".into())
        }
        // The bytes of a file chosen there (its number, from where, how many), as `fetch.body` gives them.
        "files.read" => {
            let asked: Vec<u64> = arg.split(' ').filter_map(|n| n.parse().ok()).collect();
            let &[file, start, length] = asked.as_slice() else { return None };
            data.answer_bytes = Some(data.chosen_files.get(file as usize)?.read(start, length)?);
            None
        }
        // `alert`, `confirm`, `prompt`: a box of the system's, waited for here, the script with it. "1" then what was typed, "0"
        // for one closed; nothing when none was shown: nobody there, a sandboxed iframe (its record has no room to say
        // `allow-modals`), one within another site's page, a page being left, too many.
        "message" => {
            if view.sandboxed.kept != 0 || LEAVING.get() > 0 || data.boxes_shown >= MAX_MESSAGES {
                return None;
            }
            let asked = json::parse(arg)?;
            let text = |name: &str| asked.get(name).and_then(|v| v.str()).unwrap_or_default().to_string();
            let title = box_title(view, text("untitled"))?;
            data.boxes_shown += 1;
            let kind = text("kind");
            let answer = crate::desktop::show_message(&crate::desktop::Message {
                title,
                text: text("text"),
                cancel: (kind != "alert").then(|| text("cancel")),
                value: (kind == "prompt").then(|| text("value")),
            })?;
            view.wake_now();
            Some(answer.map_or("0".into(), |typed| format!("1{typed}")))
        }
        // The system's open or save dialog, on the user's gesture (taken: one dialog a gesture; the bridge checks it
        // too): run at the next frame, outside the script (`frame`). "1" when it will show, "0" when it will not.
        "dialog.open" | "dialog.save" => {
            if !page || data.frame {
                return None;
            }
            let id = json::parse(arg)?.get("id")?.int()?;
            let dialog = if op == "dialog.open" {
                Dialog::Open(crate::desktop::OpenOptions::parse(arg)?)
            } else {
                Dialog::Save(crate::desktop::SaveOptions::parse(arg)?)
            };
            if !crate::desktop::dialogs_available() || data.dialogs.len() >= MAX_DIALOGS || !data.take_activation() {
                return Some("0".into());
            }
            data.dialogs.push((id, dialog));
            view.wake_now();
            Some("1".into())
        }
        // A file or a folder of the page's granted folders shown in the system's file manager, on the user's gesture.
        "shell.reveal" => {
            if !page || granted_fs.is_empty() {
                return None;
            }
            if !data.activation_fresh() {
                return Some("{\"e\":\"EPERM\"}".into());
            }
            Some(match crate::files::in_scope(&granted_fs, arg, false) {
                Ok(path) => match crate::desktop::reveal(&path) {
                    Ok(()) => "1".into(),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{\"e\":\"ENOENT\"}".into(),
                    Err(_) => "{\"e\":\"EIO\"}".into(),
                },
                Err(code) => format!("{{\"e\":\"{code}\"}}"),
            })
        }
        // The app's menu bar (macOS), from a template as Electron's: the page of an app's window only.
        "menu.set" => {
            if !page || data.frame || !crate::desktop::page_menus() {
                return None;
            }
            Some(match crate::desktop::set_menu(arg) {
                Ok(()) => "1".into(),
                Err(e) => format!("{{\"e\":{}}}", json::quote(&e)),
            })
        }
        "hit" => {
            // The element at a point of the viewport (`elementFromPoint`), as the core hit-tests: its id.
            let p = json::parse(arg)?;
            let (x, y) = (p.array().first()?.num()?, p.array().get(1)?.num()?);
            view.ensure_viewport_layout();
            let node = view.node_at(x as f32 + view.bounds.x, y as f32 + view.bounds.y)?;
            // (A shape of an inline svg has no node: by its element.)
            let drawn = view.drawn_element_at(Some(node), x as f32, y as f32).and_then(|e| unsafe { &*scripts }.live.as_ref()?.js_id(e));
            drawn.or_else(|| element_of(&view.page, &data.node_element, node)).map(|e| e.to_string())
        }
        "caret" => {
            // The text place at a point of the viewport (`caretPositionFromPoint`): [element id, offset in its text], the
            // line's character nearest the point on the line at its height in the element under it; null where no text.
            let mut parts = arg.split_whitespace();
            let (x, y) = (parts.next()?.parse::<f32>().ok()?, parts.next()?.parse::<f32>().ok()?);
            view.measure_current_lines();
            let (wx, wy) = (x + view.bounds.x, y + view.bounds.y);
            let hit = view.doc.hit_test((x + view.scroll_x) as f64, (y + view.scroll_y) as f64);
            let within = |leaf: usize| {
                let mut at = Some(leaf);
                while let Some(n) = at {
                    if Some(n) == hit {
                        return true;
                    }
                    at = view.page.nodes.get(n).and_then(|x| x.parent);
                }
                false
            };
            // The lines at the point's height: those of the element hit first, the nearest across.
            let line = view
                .selection
                .lines
                .iter()
                .filter(|l| wy >= l.top && wy < l.bottom)
                .min_by(|a, b| {
                    let d = |l: &crate::selection::Line| {
                        let wx = wx + view.across(l.leaf);
                        let gap = if wx < l.left() { l.left() - wx } else if wx > l.end { wx - l.end } else { 0.0 };
                        (!within(l.leaf) as u8, gap)
                    };
                    let (da, db) = (d(a), d(b));
                    da.0.cmp(&db.0).then(da.1.total_cmp(&db.1))
                })?
                .clone();
            let element = element_of(&view.page, &data.node_element, line.leaf)?;
            let element_node = *data.element_node.get(&element)?;
            let before: usize = text_leaves(&view.page, element_node)
                .into_iter()
                .take_while(|&l| l != line.leaf)
                .map(|l| view.page.nodes.get(l).and_then(|x| x.text.as_deref()).map_or(0, |t| t.chars().count()))
                .sum();
            let offset = before + line.start + crate::selection::TextSelection::index_at(&line, wx + view.across(line.leaf));
            Some(format!("[{element},{offset}]"))
        }
        "scroll" => {
            // A script scrolls the window ([null, x, y]) or a box ([id, x, y]): scrolled now, as far as it goes. Where it
            // got, which the bridge keeps (the next frame does not report it again).
            let a = json::parse(arg)?;
            let v = a.array();
            let (x, y) = (view.on_screen(v.get(1)?.num()?), view.on_screen(v.get(2)?.num()?));
            // Before the page is first laid out (an iframe's scripts start with its view): where it asked, kept and
            // scrolled at the first frame, then reported; no answer meanwhile (the bridge keeps what it asked).
            let laid_out = view.frames > 0;
            if v.first()?.is_null() && !laid_out {
                view.scroll_x = if view.page_goes_back()[0] { (x as f32).min(0.0) } else { (x as f32).max(0.0) };
                view.set_scroll_y(y as f32);
                return None;
            }
            if v.first()?.is_null() {
                view.snapping.at_once = true;
                view.measure_content();
                view.set_scroll_x(x as f32);
                view.set_scroll_y((y as f32).clamp(view.min_scroll_y(), view.max_scroll_y()));
                data.window_scroll = (view.scroll_x as f64, view.scroll_y as f64);
                return Some(format!("[{},{}]", data.window_scroll.0, data.window_scroll.1));
            }
            // An element without a box, or one that does not scroll: where it is, at 0.
            let Some(&node) = v.first()?.int().and_then(|id| data.element_node.get(&(id as i32))) else { return Some("[0,0]".into()) };
            if !laid_out {
                view.script_box_scrolls.push((node, Some(x), Some(y)));
                return None;
            }
            view.snapping.at_once = true;
            let Some(state) = view.doc.scroll(node, x, y) else { return Some("[0,0]".into()) };
            view.doc.scrolled.retain(|&m| m != node);
            Some(format!("[{},{}]", state.x, state.y))
        }
        "focus" => {
            // (`<id> visible`: with its ring, as the bridge's focusElement decides it.)
            let (id, visible) = arg.trim().strip_suffix(" visible").map_or((arg.trim(), false), |id| (id, true));
            let id = id.parse::<i32>().ok()?;
            data.focus = Some(id);
            (data.focus_due, data.focus_asked) = (None, false);
            // (Of itself, the page around told at its next turn, now.)
            if view.focus_here == Some(false) {
                view.takes_focus = true;
                view.wake_now();
            }
            match data.element_node.get(&id) {
                Some(&node) => view.focus_for_script(node, visible),
                // (Not left on what had it: a field that has it here and not in the page took the keys the page left.)
                None => {
                    view.blur_for_script();
                    data.focus_due = Some((id, visible));
                }
            }
            None
        }
        // (The element that had the focus left without another taking it: a script's `blur()`.)
        "blur" => {
            data.focus = None;
            data.focus_due = None;
            view.blur_for_script();
            None
        }
        "active" => {
            let (focused, _) = view.doc.focused();
            element_of(&view.page, &data.node_element, focused?).map(|e| e.to_string())
        }
        _ => None,
    }
}

/// Whether the network's answer to an img's request brings an image: not refused, its status none (a file's) or a success.
fn answered_well(answer: &str) -> bool {
    let Some(answer) = json::parse(answer) else { return false };
    let status = answer.get("status").and_then(Json::num).unwrap_or(200.0);
    answer.get("failed").and_then(Json::boolean) != Some(true) && (status == 0.0 || (200.0..300.0).contains(&status))
}

/// The marks of a `script.load` whose text its asker reads, before its name: a worker's own script, an iframe's document.
const OWN_ONLY: &str = "own\n";
const DOCUMENT: &str = "document\n";

/// Whether the main process's answer to a request is opaque: another origin's, asked without CORS (Fetch §3.2.6).
fn is_opaque(answer: &str) -> bool {
    json::parse(answer).is_some_and(|a| a.get("type").and_then(Json::str) == Some("opaque"))
}

/// Whether what the page asks of `url` is its session's to judge: a request (`electron::asked`), or a WebSocket it is about to open, where
/// its session listens.
fn asked_of_session(request: &Json, url: &str) -> bool {
    if request.get("socket").and_then(Json::boolean) == Some(true) {
        return crate::electron::filtered() && ["ws:", "wss:"].iter().any(|s| url.get(..s.len()).is_some_and(|u| u.eq_ignore_ascii_case(s)));
    }
    crate::electron::asked(url)
}

fn is_image(request: &Json) -> bool {
    request.get("destination").and_then(Json::str) == Some("image")
}

/// How the picture `request` is of was asked for, as `picture_asked` reads it.
fn picture_mode(request: &Json) -> &'static str {
    let says = |member: &str, value: &str| request.get(member).and_then(Json::str) == Some(value);
    match (says("mode", "cors"), says("credentials", "include")) {
        (false, _) => "no-cors",
        (true, false) => "cors",
        (true, true) => "cors+",
    }
}

/// What a page's world asks for by a name.
struct Named<'a> {
    /// What the element that asks says of its page (`said_by`).
    says: Option<u8>,
    /// What it is for, when it says so: a style sheet, `sheet` in a line before it. (A picture's or a module's mark says it too.)
    what: Option<AskedAs>,
    module: bool,
    /// Its name without any of that, and its address on the network with its mark, which its answer is kept under; none for
    /// one the main process does not answer.
    name: &'a str,
    address: Option<String>,
}

fn named(name: &str) -> Named<'_> {
    let (says, name) = said_by(name);
    let (what, name) = name.strip_prefix("sheet\n").map_or((None, name), |name| (Some(AskedAs::Style), name));
    let (mark, name) = crate::electron::mark_of(name);
    Named { says, what, module: matches!(mark, Some(crate::electron::MODULE | crate::electron::MODULE_COOKIES)), name, address: file_asked(name, mark) }
}

/// What an element says of its page to what it asks for (its `referrerpolicy`, `site::saying`), and the name it asks by:
/// `says <policy>` in a line before it, when it says anything.
fn said_by(name: &str) -> (Option<u8>, &str) {
    let said = name.strip_prefix("says ").and_then(|rest| rest.split_once('\n'));
    said.map_or((None, name), |(policy, name)| (Some(lilyframe_compiler::node::referrer_policy(policy)).filter(|&p| p != 0), name))
}

/// A form submitted by the network window itself. Subframes have their own route and sandbox checks in `frame.go`.
fn window_form_allowed(request: &Json, top: bool, kept: u8) -> bool {
    top && kept & lilyframe_compiler::node::Sandbox::NO_FORMS == 0
        && request.get("form").and_then(Json::boolean) == Some(true)
        && request.get("url").and_then(Json::str).is_some_and(|url| url.starts_with("https://"))
        && request.get("post").is_none_or(|post| {
            post.get("type").and_then(Json::str) == Some("application/x-www-form-urlencoded") && post.get("body").and_then(Json::str).is_some()
        })
}

/// What a script's request or a link's says of its page (`policy`, `site::saying`): one of the policies, or '' for a request
/// made before its page said any. None when the page says it.
fn own_policy(request: &Json) -> Option<u8> {
    match request.get("policy").and_then(Json::str)? {
        "" => Some(lilyframe_compiler::node::ANSWERS_POLICY),
        policy => Some(lilyframe_compiler::node::referrer_policy(policy)).filter(|&p| p != 0),
    }
}

/// The picture an img of the page names to the host: its address, resolved, and the name the main process's answer is kept
/// under. A second line says how it is asked for: `cors`, `cors+` with the user's cookies, `no-cors` as without one.
fn picture_asked(arg: &str) -> (String, String) {
    let (address, mode) = arg.split_once('\n').unwrap_or((arg, ""));
    let address = crate::electron::network_address(address).unwrap_or_else(|| address.to_owned());
    let mark = match mode {
        "cors" => lilyframe_compiler::site::IMAGE_CORS,
        "cors+" => lilyframe_compiler::site::IMAGE_COOKIES,
        _ => lilyframe_compiler::site::IMAGE,
    };
    let name = format!("{mark}{address}");
    (address, name)
}

/// Keeps the image an opaque answer brought (`body`, or its text's own `body64`) for the page of `origin` to draw, by the
/// address it wrote (`name`), and its canvases: its size, as `image.size` says a file's. None for what is no image here, or
/// more than one may be: its bytes are dropped, for they are given to no script in any form.
fn keep_opaque(url: &str, name: Option<&str>, answer: &str, body: Option<Vec<u8>>, origin: &str) -> Option<String> {
    if !answered_well(answer) {
        return None;
    }
    let body = body.or_else(|| json::parse(answer)?.get("body64").and_then(Json::str).and_then(crate::files::base64_decode))?;
    let size = crate::images::keep_answered_image(name, &crate::images::answered_image_key(url, false, origin), body, true, says_no_store(answer)).ok()?;
    crate::images::trace_image!("put", url, "{}: kept as it came, {size}", crate::images::traced(url));
    Some(size)
}

/// All a script is told of an opaque answer: neither its bytes, their length, its status, nor the address it was sent on
/// to. `broken`: an image's that is none, or too large a one, which fires `error` as a failed request does.
fn opaque_told(broken: bool) -> &'static str {
    if broken { r#"{"status":0,"statusText":"","headers":{},"failed":true}"# } else { r#"{"status":0,"statusText":"","headers":{},"type":"opaque"}"# }
}

/// Whether the server of an answer said `no-store`: the main process's word (`noStore`: the headers of another origin's
/// are not told), or its headers'.
fn says_no_store(answer: &str) -> bool {
    let Some(answer) = json::parse(answer) else { return true };
    let said = answer.get("headers").and_then(|h| h.get("cache-control")).and_then(Json::str).unwrap_or("");
    answer.get("noStore").and_then(Json::boolean) == Some(true)
        || said.split(|c: char| c == ',' || c.is_ascii_whitespace()).any(|w| w.eq_ignore_ascii_case("no-store"))
}

/// The image trace's line (`images::trace_images`) for the main process's answer to an image of another origin a
/// realm asked of the network (`fetch.later`): its status, type and length, or that it failed.
fn trace_network_image(url: &str, answer: &str) {
    let parsed = json::parse(answer);
    let status = parsed.as_ref().and_then(|a| a.get("status")).and_then(Json::num).unwrap_or(0.0);
    let failed = parsed.as_ref().and_then(|a| a.get("failed")).and_then(Json::boolean).unwrap_or(false);
    let kind = parsed.as_ref().and_then(|a| a.get("headers")).and_then(|h| h.get("content-type")).and_then(Json::str).unwrap_or("no type");
    // (Its response's type: `opaque` for a no-cors request of another origin, its headers kept from the page.)
    let response = parsed.as_ref().and_then(|a| a.get("type")).and_then(Json::str).unwrap_or("basic");
    // (Base64's length: three bytes for four characters.)
    let length = parsed.as_ref().and_then(|a| a.get("body64")).and_then(Json::str).map_or(0, |b| b.trim_end_matches('=').len() * 3 / 4);
    if failed {
        crate::images::trace_image!("came", url, "{url}: the network failed it (refused, or its connection lost)");
    } else {
        crate::images::trace_image!("came", url, "{url}: answered {status} ({response}), {kind}, {length} bytes");
    }
}

/// An element's text leaves in order (the text of its subtree, as the page has it).
fn text_leaves(page: &crate::page::Page, node: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        let Some(node) = page.nodes.get(n).filter(|node| !node.style.first_line()) else { continue };
        if node.text.is_some() {
            out.push(n);
        }
        stack.extend(node.children.iter().rev().copied());
    }
    out
}

/// The element a node is or is in. A node the page does not have (the core's answer about a tree the page has moved on
/// from: VS Code's workbench brought FrogLight down here, node 1366 of a page of 894) has none.
pub(crate) fn element_of(page: &crate::page::Page, node_element: &HashMap<usize, i32>, node: usize) -> Option<i32> {
    if node >= page.nodes.len() {
        if crate::trace::enabled() {
            eprintln!("trace: element_of({node}): the page has {} nodes", page.nodes.len());
        }
        return None;
    }
    let mut at = Some(node);
    while let Some(n) = at {
        if let Some(&e) = node_element.get(&n) {
            return Some(e);
        }
        let node = page.nodes.get(n);
        // (An element of the top layer is placed just after its `::backdrop`, `Tree::placed`; the boxes of a view transition
        // are the root element's, in its top layer too.)
        at = match node.and_then(|x| x.name.as_deref()) {
            Some("::backdrop") => Some(n + 1),
            Some("::view-transition") => page.nodes[page.root()].children.first().copied().filter(|&root| root != n),
            _ => node.and_then(|x| x.parent),
        };
    }
    None
}

/// The pseudo-element a node is the box of, as events name it (`::before`); empty for an element's own.
fn pseudo_of(page: &crate::page::Page, node: usize) -> &str {
    let name = page.nodes.get(node).and_then(|n| n.name.as_deref()).unwrap_or("");
    if matches!(name, "::before" | "::after" | "::marker" | "::backdrop") || name.starts_with("::view-transition") { name } else { "" }
}

/// A key as the page gets it (KeyboardEvent): "keydown" or "keyup", its `key` (what it types or names), its `code` (the
/// physical key), its `keyCode` (Windows' virtual key, as browsers give it), held down (repeat), the modifiers (GLFW's).
pub struct KeyInput<'a> {
    pub kind: &'a str,
    pub key: &'a str,
    pub code: &'a str,
    pub key_code: u32,
    pub repeat: bool,
    pub mods: i32,
}

/// The scripts of a page, running. (Where they are does not change while they live: another page of their world may ask
/// something of them, `family::Answers`.)
pub struct Scripts(Box<Running>);

impl std::ops::Deref for Scripts {
    type Target = Running;
    fn deref(&self) -> &Running {
        &self.0
    }
}

impl std::ops::DerefMut for Scripts {
    fn deref_mut(&mut self) -> &mut Running {
        &mut self.0
    }
}

/// What a page's scripts are, running (`Scripts`).
pub struct Running {
    data: Rc<RefCell<HostData>>,
    /// Where their world finds them.
    pub(crate) answers: Rc<crate::family::Answers>,
    /// A text node's element (from the DOM tree, and the text nodes scripts give).
    text_parent: HashMap<i32, i32>,
    /// The boxes of a view transition the scripts animate, by their pseudo-elements: their ids by their places
    /// (`TRANSITION_BOXES`).
    transition_boxes: Vec<String>,
    /// The page's scripts want no transition as it is left (`pageswap`).
    pub(crate) stays: bool,
    /// The page's style elements (a script changing one restyles the page).
    styles: std::collections::HashSet<i32>,
    started: Instant,
    next_due: Option<f64>,
    /// What the page was last told of the screen's frames (`frame_step`).
    told_frame_step: Option<std::time::Duration>,
    /// The bridge does not say where the page may refuse a wheel (`wheel_refusers`).
    refusers_unsaid: bool,
    /// The page's clock as it was last given (`__lily_clock`, `__lily_pump`), in ms.
    told_clock: f64,
    /// The workers' news this page has pumped for (`WORKER_NEWS`).
    seen_news: std::cell::Cell<u64>,
    /// How many pictures of the web had come when its images were last told of them (`tell_pictures_come`), and not again
    /// before then.
    pictures_told: u64,
    pictures_tell_next: Instant,
    /// The page's console was told that it shows more pictures at once than it may (`tell_refused_pictures`).
    refusal_said: bool,
    /// Records the page could not take without the compiler (structure, restyling attributes, style sheets).
    pub needs_compile: u32,
    pub texts_in_place: u32,
    /// Batches of changes compiled into the page's tree in place, and those that had to compile the whole page again.
    pub structures_in_place: u32,
    pub structures_compiled: u32,
    /// Batches of changes that left the page as it was.
    pub batches_without_effect: u32,
    pub bytecode_given: u32,
    reported: bool,
    /// The document's geometry as the bridge last heard of it (`report_layout`).
    laid_out: Option<u64>,
    /// Where an iframe's page was shown when the bridge last heard (`report_layout`: the page around it scrolled).
    placed: Option<crate::view::FramePlace>,
    /// The page compiled in the process: the records are applied to its DOM, which is compiled again when they may
    /// change what is drawn (FrogLight's `--site`). None for a bundle's page.
    pub live: Option<crate::live::LiveSite>,
    /// How many times scripts' changes compiled the page again.
    pub compiles: u32,
    /// The viewport the page's scripts were last told of (`__lily_viewport`): its size in CSS pixels and its
    /// `devicePixelRatio`, which follows the view's (`View::device_pixel_ratio`) at each frame.
    viewport: (f64, f64, f64),
    /// `prefers-reduced-motion`, as the page's scripts were last told of it.
    less_motion: bool,
    /// Whether the world had news for the page at its last frame (`JsWorld::pending`: a fetch transport's answers
    /// waiting in it): not idle then, whatever its timers say.
    world_pending: bool,
    /// The element a page of native code was last told has the focus.
    focus_told: Option<i32>,
    /// The records its scripts have made (`records`).
    records: u64,
    /// The page's selection as the bridge last gave it, or as the user made it (`tell_selection`).
    selection: Option<crate::editing::DomSelection>,
    /// The page was left (`page_left`): its scripts run no more.
    left: bool,
}

/// A page's Node programs end with it (its view destroyed, the page replaced): a back-end is its page's, as a renderer's
/// is in a browser, never left running for nobody.
impl Drop for Running {
    fn drop(&mut self) {
        self.answers.gone();
        let (granted, owner) = {
            let data = self.data.borrow();
            (data.grants.node, data.node_owner)
        };
        if granted {
            crate::node::stop_owned(owner);
        }
    }
}

/// A text nothing collapses or trims: no white space but single spaces between words.
fn simple(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with(' ')
        && !text.ends_with(' ')
        && !text.contains("  ")
        && text.chars().all(|c| c == ' ' || !c.is_whitespace())
}

impl Scripts {
    /// Loads the page's DOM into the world and runs its scripts, nothing granted (`grants.rs`): the bundle's bytecode is
    /// not given (its sources run), the page has no files, shells, clipboard of its own or opener.
    pub fn start(world: &mut dyn JsWorld, view: &mut View, dom: &Dom, bytecode: &[Bytecode], viewport: (f64, f64)) -> Scripts {
        Self::start_with(world, view, dom, bytecode, viewport, None)
    }

    /// As `start`, with the page compiled in the process (its DOM given the records from the first script on).
    pub fn start_with(
        world: &mut dyn JsWorld,
        view: &mut View,
        dom: &Dom,
        bytecode: &[Bytecode],
        viewport: (f64, f64),
        live: Option<crate::live::LiveSite>,
    ) -> Scripts {
        Self::start_granted(world, view, dom, bytecode, viewport, live, "", crate::grants::Grants::none())
    }

    /// As `start_with`, in a window of that name (`window.name`: an iframe's `name`), nothing granted: an iframe's world
    /// inherits nothing from its page.
    pub fn start_named(
        world: &mut dyn JsWorld,
        view: &mut View,
        dom: &Dom,
        bytecode: &[Bytecode],
        viewport: (f64, f64),
        live: Option<crate::live::LiveSite>,
        name: &str,
    ) -> Scripts {
        Self::start_world(world, view, dom, bytecode, viewport, live, name, crate::grants::Grants::none(), true, None, None)
    }

    /// As `start_named`, for an iframe of a page from the web whose document the main process loaded (`frame`,
    /// `electron::ask_frame`): its world asks the main process for its files, fetches and cookies as that frame's.
    #[allow(clippy::too_many_arguments)]
    pub fn start_web_frame(
        world: &mut dyn JsWorld,
        view: &mut View,
        dom: &Dom,
        viewport: (f64, f64),
        live: Option<crate::live::LiveSite>,
        name: &str,
        frame: crate::electron::WebFrame,
    ) -> Scripts {
        Self::start_world(world, view, dom, &[], viewport, live, name, crate::grants::Grants::none(), true, None, Some(frame))
    }

    /// As `start_named`, with what the host granted this world on the user's decision (`grants.rs`); the world must have
    /// been declared the same capabilities (`Grants::bridge_lines`), which the bridge checks natively too. The bundle's
    /// bytecode and the site's `.lily/bytecode` are given only with `trusted-bytecode`: content's bytecode is not checked
    /// as a hostile input by the engine that reads it.
    #[allow(clippy::too_many_arguments)]
    pub fn start_granted(
        world: &mut dyn JsWorld,
        view: &mut View,
        dom: &Dom,
        bytecode: &[Bytecode],
        viewport: (f64, f64),
        live: Option<crate::live::LiveSite>,
        name: &str,
        grants: crate::grants::Grants,
    ) -> Scripts {
        Self::start_world(world, view, dom, bytecode, viewport, live, name, grants, false, None, None)
    }

    /// `start_granted`, with a host's script run in the page's realm after its document is made and before any of its
    /// own scripts (Electron's preload: LilyFrame's Electron-compatible runtime, `electron.rs`). Its error is reported,
    /// and the page's scripts run all the same, as Electron runs a page whose preload threw.
    #[allow(clippy::too_many_arguments)]
    pub fn start_with_preload(
        world: &mut dyn JsWorld,
        view: &mut View,
        dom: &Dom,
        bytecode: &[Bytecode],
        viewport: (f64, f64),
        live: Option<crate::live::LiveSite>,
        name: &str,
        grants: crate::grants::Grants,
        preload: Option<(&str, &str)>,
    ) -> Scripts {
        Self::start_world(world, view, dom, bytecode, viewport, live, name, grants, false, preload, None)
    }

    /// The scripts started, in an iframe's world (`frame`: messages to and from the page around it) or a page's.
    #[allow(clippy::too_many_arguments)]
    fn start_world(
        world: &mut dyn JsWorld,
        view: &mut View,
        dom: &Dom,
        bytecode: &[Bytecode],
        viewport: (f64, f64),
        live: Option<crate::live::LiveSite>,
        name: &str,
        grants: crate::grants::Grants,
        frame: bool,
        preload: Option<(&str, &str)>,
        web_frame: Option<crate::electron::WebFrame>,
    ) -> Scripts {
        // (Where a platform has the media core: elsewhere the view plays them as it does a page without scripts.)
        view.media.scripted = crate::media::element::platform().is_some();
        view.scripted = world.runs_host_scripts();
        let trusted_bytecode = grants.trusted_bytecode;
        let mut text_parent = HashMap::new();
        let mut styles = std::collections::HashSet::new();
        if let Some(tree) = json::parse(&dom.document) {
            fn walk(n: &Json, parent: Option<i32>, out: &mut HashMap<i32, i32>, styles: &mut std::collections::HashSet<i32>) {
                let Some(id) = n.get("i").and_then(Json::int) else { return };
                if n.get("x").is_some() {
                    if let Some(p) = parent {
                        out.insert(id as i32, p);
                    }
                    return;
                }
                if n.get("t").and_then(Json::str) == Some("style") {
                    styles.insert(id as i32);
                }
                for c in n.get("c").map(Json::array).unwrap_or(&[]) {
                    walk(c, Some(id as i32), out, styles);
                }
            }
            walk(&tree, None, &mut text_parent, &mut styles);
        }
        let initial_fs: Vec<std::path::PathBuf> = grants.fs.iter().flatten().chain(grants.fs_read.iter()).cloned().collect();
        // The folders the page's images may come from are the page's: an iframe's world (granted nothing) left them empty
        // for the whole process, and the page's own file: images (installed extensions' icons) were refused from then on.
        if !frame {
            crate::images::set_granted_image_roots(&initial_fs);
        }
        if grants.plugin {
            let write = grants.fs.clone().unwrap_or_default();
            let code: Vec<std::path::PathBuf> = live
                .as_ref()
                .map(|l| {
                    let p = lilyframe_compiler::site::os_path(l.root()).into_owned();
                    std::fs::canonicalize(&p).unwrap_or_else(|_| std::path::PathBuf::from(p))
                })
                .into_iter()
                .collect();
            crate::plugins::init_world(live.as_ref().map(|l| l.root()), &initial_fs, &write, &code);
        }
        let element_node: HashMap<i32, usize> = dom.map.iter().map(|&(e, n)| (e, n as usize)).collect();
        let node_element = dom.map.iter().map(|&(e, n)| (n as usize, e)).collect();
        // The world it lives in with the pages of its origin, when it is granted nothing that they would reach through it.
        let serial = view.serial();
        let key = view.family_key(&dom.href, live.as_ref().map(|l| l.root())).filter(|_| !grants.powers(crate::plugins::has_loaded()));
        let place = key.clone().zip(world.page_number());
        if let (Some(key), Some(pages)) = (&key, world.pages())
            && place.as_ref().is_some_and(|(_, number)| *number == 0)
        {
            view.framed.families().begin(key, pages);
        }
        let data = Rc::new(RefCell::new(HostData {
                browser: None,
                opens_pages: view.opens_pages,
                sources: dom.sources.clone(),
                reads: false,
                images_wait: HashMap::new(),
                hears_leaving: false,
                site_root: live.as_ref().map(|l| l.root().to_owned()),
                #[cfg(feature = "webgl")]
                page_directory: live.as_ref().map(|l| l.directory().to_owned()),
                element_node,
                node_element,
                focus: None,
                focus_due: None,
                focus_asked: false,
                frame_tab: None,
                messages: Vec::new(),
                markers: trusted_bytecode && world.loads_bytecode_files(),
                bytecode_files: Vec::new(),
                navigation: None,
                opened: Vec::new(),
                windows: Vec::new(),
                dialogs: Vec::new(),
                chosen_files: Vec::new(),
                boxes_shown: 0,
                window_scroll: (0.0, 0.0),
                grants,
                frame,
                frame_outbox: Vec::new(),
                side_outbox: Vec::new(),
                web_frame,
                paste_gesture: false,
                copy_gesture: false,
                activated: 0,
                touched: false,
                node_owner: crate::node::new_owner(),
                later: HashMap::new(),
                next_later: 1,
                bodies: HashMap::new(),
                answer_bytes: None,
            }));
        let answers = crate::family::Answers::new(data.clone(), place);
        world.answers(&answers);
        view.framed.families().seat(serial, &answers);
        let mut scripts = Scripts(Box::new(Running {
            data,
            answers,
            text_parent,
            transition_boxes: Vec::new(),
            stays: false,
            styles,
            started: Instant::now(),
            next_due: None,
            told_frame_step: None,
            refusers_unsaid: false,
            told_clock: 0.0,
            seen_news: std::cell::Cell::new(0),
            pictures_told: 0,
            pictures_tell_next: Instant::now(),
            refusal_said: false,
            needs_compile: 0,
            texts_in_place: 0,
            structures_in_place: 0,
            structures_compiled: 0,
            batches_without_effect: 0,
            bytecode_given: 0,
            reported: false,
            laid_out: None,
            placed: None,
            live,
            compiles: 0,
            viewport: (viewport.0, viewport.1, view.device_pixel_ratio()),
            world_pending: false,
            focus_told: None,
            records: 0,
            less_motion: lilyframe_compiler::motion_preference::reduced_motion(),
            selection: None,
            left: false,
        }));
        // E1 (audit 2026-11-25): the content's bytecode only when the host trusts it; else its sources are compiled.
        if trusted_bytecode {
            for code in bytecode {
                if world.load_bytecode(&code.envelope) {
                    scripts.bytecode_given += 1;
                }
            }
        }
        // The colour scheme the page is compiled for (a bundle's: the platform's), for matchMedia to answer as its style
        // sheets do: a page that picks its theme in script (Bootstrap's color-modes.js) follows the system's dark theme
        // as Edge does (the C# host's LilyFrameScripts sends it the same way).
        let dark = scripts.live.as_ref().map_or_else(lilyframe_compiler::site::platform_dark, |l| l.color_scheme_dark());
        // The window (an app's display mode and Window Controls Overlay, the screen it is on), for the page's first scripts.
        let window = window_state(view, viewport.0 as f32).map(|w| format!(",\"window\":{w}")).unwrap_or_default();
        // (An Electron app's privileged schemes: a standard one's addresses have an origin of their own, a secure one's page
        // is a secure context.)
        let mut schemes = crate::electron::page_schemes(&dom.href);
        let mut href = dom.href.clone();
        // The embedding browser publishes the final public URL next to its
        // private socket, outside the imported site. Page JS may navigate in
        // that browser only. Ordinary applications keep their original grants.
        #[cfg(unix)]
        if !frame && !crate::electron::network_page()
            && let Some(socket) = std::env::var_os("FROGLIGHT_OPEN_SOCKET").map(std::path::PathBuf::from)
            && let Ok(url) = std::fs::read_to_string(socket.with_extension("url"))
            && (url.starts_with("https://") || url.starts_with("http://"))
            && crate::external::allowed(&url).is_some()
        {
            href = url;
            schemes.push_str(r#","network":true"#);
            scripts.data.borrow_mut().browser = Some(socket);
        }
        // (Its time goes on while a script runs, from the first one, and its `load` waits for its pictures and its iframes, as
        // a browser's; a capture's virtual clock does not go on, and it draws what is there.)
        let clock = if view.script_clock().is_none() { ",\"liveClock\":true" } else { "" };
        let load = format!(
            "{{\"href\":{},\"name\":{},\"viewport\":[{},{},{}],\"colorScheme\":\"{}\",\"language\":{}{clock}{window}{schemes}{},\"document\":{}}}",
            json::quote(&href),
            json::quote(name),
            viewport.0,
            viewport.1,
            scripts.viewport.2,
            if dark { "dark" } else { "light" },
            json::quote(&crate::electron::page_language()),
            // (Whether the page around is of another origin: this one opaque, or not its origin, as `target_matches`
            // compares them; the frame's world reaches it as HTML's cross-origin WindowProxy then, 09-host.js.)
            // (And whether this one is opaque, a sandbox's without allow-same-origin or a data: page's: no storage, no
            // cookies, none of its address's origin, `load_fields`.)
            load_fields(frame, &view.origin, view.parent_origin.as_deref()) + &place_fields(frame, &dom.href, view) + &view.family_fields(frame),
            dom.document
        );
        if frame && view.framed.families().shown(serial).written {
            // (Its realm ran before the host showed it: its clock goes on.)
            let said = scripts.call(world, view, "__lily_attach", &load);
            if let Some(started) = said.parse::<f64>().ok().and_then(|ms| scripts.started.checked_sub(std::time::Duration::try_from_secs_f64(ms / 1000.0).ok()?)) {
                scripts.started = started;
            }
            return scripts;
        }
        scripts.call(world, view, "__lily_load", &load);
        if let Some((filename, code)) = preload
            && world.runs_host_scripts()
        {
            scripts.eval(world, view, code, filename);
        }
        scripts.call(world, view, "__lily_run", "");
        scripts
    }

}

impl Running {
    /// A host's script run in the page's realm with the host's answers in place (as `call` does), then its promise jobs
    /// and its DOM changes.
    fn eval(&mut self, world: &mut dyn JsWorld, view: &mut View, code: &str, filename: &str) {
        self.sync_view_rebase(view);
        let me = self as *mut Running;
        let asker = view.asker.clone();
        self.answers.at(view, me);
        let around = HOST.with(|h| h.borrow_mut().replace((self.data.clone(), view as *mut View, me)));
        let (result, jobs, changes) = crate::electron::asked_by(&asker, || {
            let result = world.eval(code, filename);
            let jobs = world.run_jobs();
            (result, jobs, Changes::of(world))
        });
        back_to_call(around);
        if let Err(e) = &result {
            eprintln!("script: Uncaught {e} ({filename})");
        }
        if let Err(e) = jobs {
            eprintln!("script: Uncaught (in promise) {e}");
        }
        // (An iframe from the web's changes ask for their files as its frame's too, as its scripts' requests do: a
        // background its script sets is the frame's request, its initiator, Referer and cookies the frame's.)
        if let Ok(changes) = changes
            && !changes.is_empty()
        {
            crate::electron::asked_by(&asker, || self.apply_changes(view, changes));
        }
    }

    fn apply_changes(&mut self, view: &mut View, changes: Changes) {
        match changes {
            Changes::Typed(records) => self.apply(view, &records),
            Changes::Text(text) => self.apply_text(view, &text),
        }
    }

    /// What the user selected in the page's text since the bridge last heard, told it before anything else is.
    fn tell_selection(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        let now = (view.selection.anchor, view.selection.focus);
        if view.selection_told == now || self.live.is_none() {
            return;
        }
        self.sync_view_rebase(view);
        view.selection_told = (view.selection.anchor, view.selection.focus);
        let places = {
            let data = self.data.borrow();
            let nodes = crate::editing::Places { element_node: &data.element_node, node_element: &data.node_element };
            self.live.as_ref().map(|live| view.told_places(live, &nodes)).unwrap_or_default()
        };
        self.selection = json::parse(&places).and_then(|m| crate::editing::DomSelection::between(&m));
        self.call(world, view, "__lily_selection", &places);
    }

    /// The page's selection found again at the nodes its text has now.
    fn place_selection(&self, view: &mut View) {
        let Some(live) = self.live.as_ref() else { return };
        let data = self.data.borrow();
        let nodes = crate::editing::Places { element_node: &data.element_node, node_element: &data.node_element };
        view.place_dom_selection(live, &nodes, self.selection.as_ref());
    }

    fn call(&mut self, world: &mut dyn JsWorld, view: &mut View, name: &str, arg: &str) -> String {
        // (A page that was left runs nothing more: its timers, its input, what came for it.)
        let leaving = name == "__lily_leave";
        if self.left && !leaving {
            return String::new();
        }
        if name != "__lily_selection" {
            self.tell_selection(world, view);
        }
        self.sync_view_rebase(view);
        let started = std::time::Instant::now();
        let me = self as *mut Running;
        let asker = view.asker.clone();
        self.answers.at(view, me);
        let around = HOST.with(|h| h.borrow_mut().replace((self.data.clone(), view as *mut View, me)));
        // The page's clock first: what a script reads (`performance.now()`, an event's time) and what it asks for (a
        // timer, an animation's start) is counted from now, not from the last pump, seconds ago after a rest.
        let now = self.clock(view);
        if name != "__lily_pump" && now >= self.told_clock + 1.0 {
            let _ = world.call("__lily_clock", &format!("{now:.3}"));
        }
        self.told_clock = self.told_clock.max(now);
        // (An iframe's world asks the main process as its own page, `electron::asked_by`.)
        let (result, jobs, changes) = crate::electron::asked_by(&asker, || {
            let _leaving = Leaving::during(leaving);
            let result = world.call(name, arg);
            let jobs = world.run_jobs();
            (result, jobs, Changes::of(world))
        });
        // What the call asked for next (an event's handler requesting an animation frame, a timer): the host wakes for
        // it, not at the time the last pump gave (a click's frame waited for the next timer, seconds later).
        if name != "__lily_pump"
            && !self.left
            && let Ok(next) = world.call("__lily_next", "")
        {
            let due = due_time(&next, self.clock(view));
            self.next_due = match (self.next_due, due) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        back_to_call(around);
        let js = started.elapsed();
        let records = changes.as_ref().map(Changes::size).unwrap_or_default();
        if let Err(e) = &result {
            eprintln!("script: Uncaught {e}");
        }
        if let Err(e) = jobs {
            eprintln!("script: Uncaught (in promise) {e}");
        }
        // (An iframe from the web's changes ask for their files as its frame's too, as its scripts' requests do: a
        // background its script sets is the frame's request, its initiator, Referer and cookies the frame's.)
        // (Nobody sees what a page changes of itself as it goes.)
        if let Ok(changes) = changes
            && !changes.is_empty()
            && !self.left
        {
            if let Some(dir) = std::env::var_os("FROG_DUMP_RECORDS") {
                let text = match &changes {
                    Changes::Typed(r) if r.len() > 1000 => Some(crate::record::to_json_list(r)),
                    Changes::Text(t) if t.len() > 100_000 => Some(t.clone()),
                    _ => None,
                };
                if let Some(text) = text {
                    static DUMPED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                    let n = DUMPED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let _ = std::fs::write(std::path::Path::new(&dir).join(format!("records-{n}.txt")), text.as_bytes());
                }
            }
            crate::electron::asked_by(&asker, || self.apply_changes(view, changes));
        }
        self.give_due_focus(view);
        // FROG_TRACE_SCRIPTS=1: each call to the JS world over 8 ms, its script's time and its changes' (compiled into
        // the page) apart.
        let total = started.elapsed();
        if total.as_secs_f64() > 0.008 && std::env::var_os("FROG_TRACE_SCRIPTS").is_some() {
            let what = if name == "__lily_event" { arg.split(',').find(|p| p.contains("\"type\"")).unwrap_or("text") } else { name };
            eprintln!(
                "trace: {} {:.0} ms: script {:.0} ms, changes {:.0} ms ({})",
                what.chars().take(60).collect::<String>(),
                total.as_secs_f64() * 1000.0,
                js.as_secs_f64() * 1000.0,
                (total - js).as_secs_f64() * 1000.0,
                records
            );
        }
        result.unwrap_or_default()
    }

    /// The frame's turn: the timers due by now (requestAnimationFrame among them), what they changed applied; then its
    /// iframes', whose scripts may change this page: never while it is drawn.
    pub fn frame(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        self.own_turn(world, view);
        if view.scripted && !self.left {
            let me = self as *mut Running;
            self.answers.at(view, me);
            view.frames_turn();
        }
    }

    fn own_turn(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        let _bb = crate::blackbox::span(crate::blackbox::scripts(), c"scripts: frame (timers, tasks, changes)");
        view.go_on_scrolling();
        // The screen's scale or the page's zoom changed (the window moved to another screen, a zoom step): its
        // devicePixelRatio, its resolution media queries and a resize event, as a browser's.
        if view.device_pixel_ratio() != self.viewport.2 {
            let (width, height, _) = self.viewport;
            self.viewport(world, view, width, height);
        }
        let asker = view.asker.clone();
        if self.live.is_some() && crate::electron::asked_by(&asker, || view.bring_in_sheets()) {
            self.sync_view_rebase(view);
            view.wake_now();
        }
        // (Its window's `load` waits for its pictures, which come with its frames: a page nobody sees, a tab behind another or
        // an iframe out of the window, has none, and never loaded.)
        if self.live.is_some() && self.reads_page() && view.awaits_pictures() {
            crate::electron::asked_by(&asker, || view.bring_in_pictures());
        }
        // The user asked the system for less motion, or no longer does: the matchMedia lists that ask.
        let less_motion = lilyframe_compiler::motion_preference::reduced_motion();
        if less_motion != self.less_motion {
            self.less_motion = less_motion;
            self.call(world, view, "__lily_window", &format!("{{\"reducedMotion\":{less_motion}}}"));
        }
        // A window resized across a breakpoint that adds or removes boxes: the page compiled again for its size.
        if view.recompile_wanted && self.live.is_some() {
            view.recompile_wanted = false;
            self.recompile(view);
            self.reclaim(view);
            self.sync_view_rebase(view);
            if self.selection.is_some() {
                self.place_selection(view);
            }
        }
        self.tell_selection(world, view);
        // What the page's shells wrote (or that one ended), what its Node programs gave, what its host plugins sent: to its
        // listeners first, as a task
        // of its own. The page's only: those queues are the process's, and an iframe's world (granted neither) took them
        // when it was pumped first, the terminal's output and the extension host's messages lost with it.
        let (pty, node, plugin) = {
            let data = self.data.borrow();
            (data.grants.pty && !data.frame, (data.grants.node && !data.frame).then_some(data.node_owner), data.grants.plugin && !data.frame)
        };
        if pty && let Some(events) = crate::pty::take_events() {
            self.call(world, view, "__lily_pty", &events);
        }
        // (Its own programs' only: another view's, the page before it in this view, are not its.)
        if let Some(owner) = node
            && let Some(events) = crate::node::take_events(owner)
        {
            self.call(world, view, "__lily_node", &events);
        }
        if plugin && let Some(events) = crate::plugins::take_events() {
            self.call(world, view, "__lily_plugin", &events);
        }
        self.data.borrow_mut().boxes_shown = 0;
        // The system's dialogs it asked for, run now (outside any script: a modal loop of the system's), each answered;
        // the items the user chose in the app's menu bar, a gesture as a click is, the top page's only.
        let dialogs = std::mem::take(&mut self.data.borrow_mut().dialogs);
        for (id, dialog) in dialogs {
            let answer = self.run_dialog(id, &dialog);
            self.call(world, view, "__lily_dialog", &answer);
        }
        if !self.data.borrow().frame {
            // (An Electron app's window: its menu bar is its main process's, which gets the items chosen instead.)
            let clicks = if crate::electron::active() { Vec::new() } else { crate::desktop::take_clicks() };
            if !clicks.is_empty() {
                self.data.borrow_mut().activate();
                let ids: Vec<String> = clicks.iter().map(|c| json::quote(c)).collect();
                self.call(world, view, "__lily_menu", &format!("[{}]", ids.join(",")));
            }
        }
        // Its iframes that show another document now (`frames::show_next`): before what that one says.
        for node in std::mem::take(&mut view.frames_went) {
            let id = self.data.borrow().node_element.get(&node).copied();
            if let Some(id) = id {
                self.call(world, view, "__lily_frame_went", &id.to_string());
            }
        }
        // What its iframes' pages posted to it (`parent.postMessage`), each from its iframe element (with the origin of
        // its page, then the message: `frame.up`).
        for (node, message) in view.take_frame_messages() {
            let id = self.data.borrow().node_element.get(&node).copied();
            if let Some(id) = id {
                self.call(world, view, "__lily_frame_message", &format!("{id}\n{message}"));
            }
        }
        // What further pages posted to it (`frames::Far`): the way to who sent each, the iframe element it begins in, the
        // origin, the message.
        for (node, far) in view.take_far_messages() {
            let id = node.and_then(|n| self.data.borrow().node_element.get(&n).copied()).map(|id| id.to_string()).unwrap_or_default();
            let down: Vec<String> = far.back.1.iter().map(u64::to_string).collect();
            self.call(world, view, "__lily_far_message", &format!("{}\n{}\n{id}\n{}\n{}", far.back.0, down.join(","), crate::frames::serialized(&far.origin), far.text));
        }
        // Its own part of a step through the history.
        let steps = view.joint.borrow_mut().take(view.serial(), true);
        for step in steps {
            if let crate::goes::Move::Within(by) = step {
                self.call(world, view, "__lily_history", &by.to_string());
            }
        }
        self.data.borrow_mut().messages.extend(view.says.drain(..).map(|text| ("warn".to_owned(), text)));
        self.report_frame_step(world, view);
        self.report_scroll(world, view);
        self.tell_near_images(world, view);
        self.tell_refused_pictures(world, view);
        self.tell_pictures_come(world, view);
        self.report_layout(world, view);
        self.pass_focus(world, view);
        self.report_focus(world, view);
        let now = self.clock(view);
        view.turns += 1;
        // A worker's news (a message, a request of the host, served as the page is entered): pumped now.
        let news = worker_news();
        let woken = news != self.seen_news.replace(news);
        // A fetch transport's answers wait in the world until the pump takes them: pump for them too, not only
        // for workers' news or a due timer.
        let waiting = world.pending();
        self.world_pending = waiting;
        // (The page has its clock in thousandths: what it says is due now may be a hair later than now, which a film's clock, standing still
        // at 16.66667 ms, never reached. Its tasks waited for good.)
        if !woken && !waiting && self.next_due.is_some_and(|due| due > now + 0.001) {
            return;
        }
        let next = self.call(world, view, "__lily_pump", &format!("{now:.3}"));
        // Resolve ids after the batch changed the DOM. Apply offsets against
        // the resulting layout before its first paint, even after a resize.
        for (element, horizontal, value) in world.take_scroll_axes() {
            if let Some(&node) = self.data.borrow().element_node.get(&element) {
                view.script_box_scrolls.push((node, horizontal.then_some(value), (!horizontal).then_some(value)));
            }
        }
        self.next_due = due_time(&next, now);
        // (What this turn hid is looked at by the frame that follows it: found by the next turn alone, a field shut away in a
        // closed `details` heard of it at the caret's next blink, half a second later.)
        self.report_focus(world, view);
    }

    /// The page's clock now, in milliseconds: the view's virtual one (a capture's), else the time since the scripts
    /// started.
    fn clock(&self, view: &View) -> f64 {
        view.script_clock().unwrap_or_else(|| self.started.elapsed().as_secs_f64() * 1000.0)
    }

    /// What the user scrolled since the bridge last heard (the window by the wheel, the keys, the bar, a restored or
    /// `--scroll` position; the boxes), given to it in one call (`__lily_scrolled`): scrollY and scrollTop follow, and
    /// one scroll event goes out at its next frame (whose turn this frame or the next one is).
    fn report_scroll(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        self.sync_view_rebase(view);
        let mut moved = Vec::new();
        {
            let mut data = self.data.borrow_mut();
            // (Where the frame will draw it: within the page, the elastic band's stretch apart.)
            let window = (view.scroll_x as f64, view.scroll_y.clamp(view.min_scroll_y(), view.max_scroll_y()) as f64);
            if window != data.window_scroll {
                data.window_scroll = window;
                moved.push(format!("[null,{},{}]", window.0, window.1));
            }
            for n in view.doc.take_scrolled() {
                if let (Some(&id), Some(s)) = (data.node_element.get(&n), view.doc.scroll_state(n)) {
                    moved.push(format!("[{id},{},{}]", s.x, s.y));
                }
            }
        }
        if !moved.is_empty() {
            self.call(world, view, "__lily_scrolled", &format!("[{}]", moved.join(",")));
        }
    }

    /// The pictures of the web that came, told to the images that wait for them (`image.coming`): their `load` goes out in
    /// the frame that shows them. (They asked again by a timer alone, 50 ms apart and up to 800: `load`, `complete` and
    /// what a page does then, a picture faded in, came that much later.) By their addresses, for the images that wait for
    /// others to cost nothing in the page; those are looked over here, not again before four times what it took.
    fn tell_pictures_come(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        let started = Instant::now();
        if self.pictures_wake().is_none_or(|at| started < at) {
            return;
        }
        self.pictures_told = crate::electron::pictures_come();
        let mut came = String::new();
        self.data.borrow_mut().images_wait.retain(|asked, address| {
            let come = crate::electron::picture_come(address);
            if come {
                came.push_str(asked);
                // (No address has a tab: each is what `image.coming` was asked, its mode on a line of its own.)
                came.push('\t');
            }
            !come
        });
        if !came.is_empty() {
            self.call(world, view, "__lily_pictures_come", &came);
        }
        self.pictures_tell_next = started + started.elapsed() * 4;
    }

    /// The pictures the scripts asked for ahead that came (`View::take_wanted_pictures`), by what they call them: true for one
    /// that can be drawn without waiting, false for one that cannot be had.
    pub fn pictures_decoded(&mut self, world: &mut dyn JsWorld, view: &mut View, came: &[(String, bool)]) {
        if !came.is_empty() {
            // (No path of a site has a tab.)
            let told: Vec<String> = came.iter().map(|(name, there)| format!("{}{name}", u8::from(*there))).collect();
            self.call(world, view, "__lily_pictures_decoded", &told.join("\t"));
        }
    }

    /// When the images that wait for a picture of the web are to be told of those that came (`tell_pictures_come`): None
    /// when none waits, or nothing came.
    fn pictures_wake(&self) -> Option<Instant> {
        (!self.data.borrow().images_wait.is_empty() && self.pictures_told != crate::electron::pictures_come()).then_some(self.pictures_tell_next)
    }

    /// The lazy images asked for since they came near the window (`View::ask_near_pictures`), told to the scripts, whose
    /// requests for them start: their `load` events, `complete`, `currentSrc`.
    fn tell_near_images(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        if view.lazy.near.is_empty() {
            return;
        }
        let near = std::mem::take(&mut view.lazy.near);
        let ids: Vec<String> = self.live.iter().flat_map(|l| near.iter().filter_map(|&e| l.js_id(e))).map(|id| id.to_string()).collect();
        if !ids.is_empty() {
            self.call(world, view, "__lily_images_near", &format!("[{}]", ids.join(",")));
        }
    }

    /// The pictures refused because the page shows more at once than its textures may hold: said once in its console, and to each image by
    /// its `error` event. (Nothing said so: the page went on, its picture blank.)
    fn tell_refused_pictures(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        if view.lazy.refused.is_empty() {
            return;
        }
        let refused = std::mem::take(&mut view.lazy.refused);
        if !std::mem::replace(&mut self.refusal_said, true) {
            let name = crate::images::traced(&refused[0].1);
            let text = format!(
                "{name} is not shown: the pictures this page shows at once hold more than {} million pixels. It is shown once others are gone.",
                crate::images::PAGE_TEXTURE_PIXELS / 1_000_000
            );
            eprintln!("console.warn: {text}");
            self.data.borrow_mut().messages.push(("warn".to_owned(), text));
        }
        let ids: Vec<String> = {
            let data = self.data.borrow();
            refused.iter().filter_map(|(n, _)| data.node_element.get(&(*n)?)).map(|id| id.to_string()).collect()
        };
        if !ids.is_empty() {
            self.call(world, view, "__lily_pictures_refused", &format!("[{}]", ids.join(",")));
        }
    }

    /// The page laid out again since the bridge last heard (an image's size arrived, a transition or an animation moved a
    /// box, the scripts' own changes): told in one call (`__lily_relaid`), its intersection and resize observers look
    /// again at its next frame, as a browser's do at each rendering. Nothing while the geometry stands. An iframe's page
    /// moved in the top page (the page around it scrolled or was laid out again: `frame_place`) is told the same way.
    fn report_layout(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        let geometry = view.doc.geometry_revision();
        if self.laid_out != Some(geometry) || self.placed != view.frame_place {
            self.laid_out = Some(geometry);
            self.placed = view.frame_place;
            self.call(world, view, "__lily_relaid", "");
        }
    }

    /// The time between two frames of the screen the page is shown on (`View::frame_step`): its animation frames come on
    /// its beats (a screen of 120 Hz: every 8.3 ms). Told when it changes; never for a page on a virtual clock (a
    /// capture), whose frames are 16 ms after they are asked for, whatever the screen.
    fn report_frame_step(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        let Some(step) = view.frame_step.filter(|_| view.script_clock().is_none()) else { return };
        if self.told_frame_step == Some(step) {
            return;
        }
        self.told_frame_step = Some(step);
        self.call(world, view, "__lily_frame_step", &format!("{:.4}", step.as_secs_f64() * 1000.0));
    }

    /// The first beat of the page's animation frames after `after`: the bridge counts them from its clock's start, a step
    /// apart (`nextFrame`), once it was told the screen's (`report_frame_step`). None before, or on a virtual clock.
    pub fn beat_after(&self, after: Instant) -> Option<Instant> {
        // (As told: to a ten-thousandth of a millisecond.)
        let step = (self.told_frame_step?.as_secs_f64() * 1e7).round() / 1e4;
        instant_after(self.started, beat_after(after.saturating_duration_since(self.started).as_secs_f64() * 1000.0, step)?)
    }

    /// Whether the page's document is still read, its scripts' files on their way (a page from the web): it has not loaded.
    pub fn reads_page(&self) -> bool {
        self.data.borrow().reads
    }

    /// Whether something waits for the page other than its timers (a shell's output): the host draws a frame for it.
    pub fn io_pending(&self) -> bool {
        crate::pty::pending()
            || crate::node::pending(self.data.borrow().node_owner)
            || crate::plugins::pending()
            || worker_news() != self.seen_news.get()
            || (!self.data.borrow().frame && ((crate::desktop::clicks_pending() && !crate::electron::active()) || !self.data.borrow().dialogs.is_empty()))
    }

    /// The window resized while the user drags its border (the system's resize loop, where the host's own loop does not
    /// run): the scripts given the new viewport and run at once, its resize event and then the animation frame it asks
    /// for (where VS Code lays its parts out), as a browser lays a page out while its window is resized.
    pub fn resize_now(&mut self, world: &mut dyn JsWorld, view: &mut View, width: f64, height: f64) {
        let _bb = crate::blackbox::span(crate::blackbox::scripts(), c"scripts: resize");
        self.viewport(world, view, width, height);
        let now = self.started.elapsed().as_secs_f64() * 1000.0;
        self.call(world, view, "__lily_pump", &format!("{now:.3}"));
        let next = self.call(world, view, "__lily_pump", &format!("{:.3}", now + 17.0));
        self.next_due = due_time(&next, now + 17.0);
    }

    /// Where the page asked to go since the last call (a `file:` address, a web address), for the host to open: None
    /// when it stays.
    pub fn take_navigation(&mut self) -> Option<String> {
        self.data.borrow_mut().navigation.take()
    }

    /// A system dialog shown (`frame`): what the user chose, theirs to give the page, granted to it (its `fs` folders
    /// extended: a folder or a file chosen there is the page's to read and change, as an app's own dialog gives it) and
    /// kept for the app's next window (`desktop::chosen`). The answer for `__lily_dialog`.
    fn run_dialog(&mut self, id: i64, dialog: &Dialog) -> String {
        let chosen = scripted_answer(dialog).or_else(|| match dialog {
            Dialog::Open(o) => crate::desktop::open_dialog(o),
            Dialog::Save(o) => crate::desktop::save_dialog(o).map(|p| p.into_iter().collect()),
            Dialog::Files(o, kinds) => crate::desktop::choose(o, kinds),
        });
        if let Dialog::Files(o, _) = dialog {
            return self.files_chosen(id, o.folders, &chosen.unwrap_or_default());
        }
        let Some(paths) = chosen else {
            return format!("{{\"id\":{id},\"canceled\":true,\"paths\":[],\"error\":\"unavailable\"}}");
        };
        let mut data = self.data.borrow_mut();
        for path in &paths {
            // (As the system names it: links resolved, a file still to be saved by its folder's name.)
            let named = std::fs::canonicalize(path).ok().or_else(|| {
                let parent = std::fs::canonicalize(path.parent()?).ok()?;
                Some(parent.join(path.file_name()?))
            });
            let Some(named) = named else { continue };
            if let Some(fs) = data.grants.fs.as_mut() {
                crate::desktop::note_chosen(&named);
                if !fs.contains(&named) {
                    fs.push(named);
                }
            }
        }
        let quoted: Vec<String> = paths.iter().map(|p| json::quote(&crate::grants::display(p))).collect();
        format!("{{\"id\":{id},\"canceled\":{},\"paths\":[{}]}}", paths.is_empty(), quoted.join(","))
    }

    /// The files chosen for a file input, for `__lily_dialog`: what a page is told of a file, not where it is, and no grant with it.
    fn files_chosen(&mut self, id: i64, folders: bool, paths: &[std::path::PathBuf]) -> String {
        let mut all: Vec<(ChosenFile, String)> = Vec::new();
        for path in paths {
            if folders {
                files_below(path, &path.file_name().unwrap_or_default().to_string_lossy(), &mut all);
            } else {
                all.extend(ChosenFile::at(path).map(|f| (f, String::new())));
            }
        }
        let known = &mut self.data.borrow_mut().chosen_files;
        let said: Vec<String> = all
            .into_iter()
            .map(|(file, from)| {
                let name = json::quote(&file.path.file_name().unwrap_or_default().to_string_lossy());
                let modified = file.modified.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_millis());
                let (size, kind) = (file.size, crate::desktop::media_type_of(&file.path));
                let n = known.iter().position(|k| *k == file).unwrap_or(known.len());
                if n == known.len() {
                    known.push(file);
                }
                format!("{{\"n\":{n},\"name\":{name},\"size\":{size},\"type\":\"{kind}\",\"modified\":{modified},\"path\":{}}}", json::quote(&from))
            })
            .collect();
        format!("{{\"id\":{id},\"files\":[{}]}}", said.join(","))
    }

    /// The pages of the site the page asked to open in windows of their own since the last call (`file:` addresses,
    /// on the user's gesture): the host checks each is a page of its site and starts it (FrogLight: another process).
    pub fn take_windows(&mut self) -> Vec<String> {
        std::mem::take(&mut self.data.borrow_mut().windows)
    }

    /// The addresses the page asked to open outside the app since the last call (each a web or mail address, asked on a
    /// gesture): for the host to hand the system (`external::open`).
    pub fn take_opened(&mut self) -> Vec<String> {
        std::mem::take(&mut self.data.borrow_mut().opened)
    }

    /// The site's folder, for a page compiled from one.
    pub fn site_root(&self) -> Option<String> {
        self.data.borrow().site_root.clone()
    }

    /// When the next timer is due, or its images are to be told of the pictures that came, for the host to wake then.
    pub fn next_wake(&self) -> Option<Instant> {
        [self.next_due.and_then(|ms| instant_after(self.started, ms)), self.pictures_wake()].into_iter().flatten().min()
    }

    /// Whether what its scripts wait for next is an animation frame: it is due on a beat (`beat_after`).
    pub fn wakes_on_a_beat(&self) -> bool {
        self.told_frame_step.zip(self.next_due).is_some_and(|(step, due)| on_a_beat(due, (step.as_secs_f64() * 1e7).round() / 1e4))
    }

    /// The records its scripts have made since it started: as many as before, they changed nothing of the page.
    pub fn records(&self) -> u64 {
        self.records
    }

    /// Whether an answer its page asked for is still to come: a request of the web under way (the main process's, or the
    /// bridge's own network, which a world that has none does not know of), or one that came and is not read yet.
    pub fn awaits(&self, world: &mut dyn JsWorld) -> bool {
        self.world_pending || !self.data.borrow().later.is_empty() || world.call("__lily_awaits", "").is_ok_and(|n| n.parse::<u32>().is_ok_and(|n| n > 0))
    }

    /// Whether a timer is due within `within` from now. A capture waits for those only, as the C# host's
    /// `LilyTopFrame.Idle`: a timer further away (a carousel's 5 s interval, a clock's minute) is not waited for, as
    /// Edge's screenshot after the page loads does not wait for it, and an interval never ends.
    pub fn wakes_within(&self, within: std::time::Duration) -> bool {
        // An answer the page waits for (a fetch transport's, in its world) is a wake-up due now: a capture waits for
        // it as it waits for a timer, or it would shoot the page before what it asked for came.
        self.world_pending || self.next_wake().is_some_and(|due| due.saturating_duration_since(Instant::now()) <= within)
    }

    /// [`wakes_within`] against the page's own clock (`within_ms` in its milliseconds): a capture runs the page's
    /// timers on a virtual clock, frames apart, so a timer 16 ms away in the page is due now, not in real time.
    pub fn wakes_within_page_time(&self, view: &View, within_ms: f64) -> bool {
        let now = self.clock(view);
        self.world_pending || self.next_due.is_some_and(|due| due - now <= within_ms)
    }

    /// An event of the page's CSS animations or transitions on its element (CSS Animations 1 §4.2, CSS Transitions 1
    /// §6): an `AnimationEvent` or a `TransitionEvent`, which bubbles and cannot be cancelled (the C# host's
    /// `LilyFrameScripts.Css`); dropped when its element is not the DOM's.
    pub fn css(&mut self, world: &mut dyn JsWorld, view: &mut View, e: &crate::motion::CssEvent) {
        self.css_events(world, view, std::slice::from_ref(e));
    }

    /// The events of a frame's CSS animations and transitions (`View::take_css_events`), in their order, each on its
    /// element: the elements are found first, all of them, from the nodes the events were given on. A handler may change
    /// the page (VS Code removes what it faded out at its transitionend) and move the nodes the next events name: a node
    /// 1366 of a page cut down to 894 brought FrogLight down.
    pub fn css_events(&mut self, world: &mut dyn JsWorld, view: &mut View, events: &[crate::motion::CssEvent]) {
        self.sync_view_rebase(view);
        // (One of what an inline svg draws is its own element's.)
        let part = |e: &crate::motion::CssEvent| lilyframe_compiler::motion::part_of(&e.name).map(|(element, name)| (element, name.to_string()));
        let targets: Vec<Option<(i32, String)>> = {
            let data = self.data.borrow();
            let of = |e: &crate::motion::CssEvent| match part(e) {
                Some((element, _)) => Some((self.live.as_ref()?.js_id(element)?, String::new())),
                None => Some((element_of(&view.page, &data.node_element, e.target)?, pseudo_of(&view.page, e.target).to_string())),
            };
            events.iter().map(of).collect()
        };
        // (Told with the first, for the bridge to look at the handlers their attributes give: it answers which events the page
        // hears, and the others are not sent. A class given to two hundred boxes with four transitions each took 70 ms of a
        // page that listens to none. A bridge or a world that does not say is sent them all.)
        let mut others: Vec<i32> = targets.iter().flatten().map(|t| t.0).collect();
        others.sort_unstable();
        others.dedup();
        let mut heard = None;
        for (e, target) in events.iter().zip(targets) {
            let Some((target, pseudo)) = target else { continue };
            if heard.is_some_and(|kinds: u32| kinds & css_kind(e.kind) == 0) {
                continue;
            }
            let others = std::mem::take(&mut others);
            let said = match part(e) {
                Some((_, name)) => {
                    let mut own = e.clone();
                    own.name = name;
                    self.css_on(world, view, &own, target, &pseudo, &others)
                }
                None => self.css_on(world, view, e, target, &pseudo, &others),
            };
            heard = said.strip_prefix("heard:").and_then(|kinds| kinds.parse().ok()).or(heard);
        }
    }

    /// (`pseudo`: the pseudo-element of `target` whose event it is, with its colons; empty for its own. `others`: the elements
    /// of the frame's events, told once.) What the bridge answers.
    fn css_on(&mut self, world: &mut dyn JsWorld, view: &mut View, e: &crate::motion::CssEvent, target: i32, pseudo: &str, others: &[i32]) -> String {
        let (class, name) = if e.is_animation() { ("animation", "animationName") } else { ("transition", "propertyName") };
        let elapsed = if e.elapsed == 0.0 { 0.0 } else { e.elapsed };
        let others = others.iter().map(i32::to_string).collect::<Vec<_>>().join(",");
        let event = format!(
            "{{\"target\":{target},\"type\":{},\"class\":\"{class}\",\"cancelable\":false,\"others\":[{others}],\"init\":{{\"{name}\":{},\"elapsedTime\":{elapsed},\"pseudoElement\":{}}}}}",
            json::quote(e.kind),
            json::quote(&e.name),
            json::quote(pseudo)
        );
        self.call(world, view, "__lily_event", &event)
    }

    /// The user changed a control's value in the view (a date input's field): its value set as by the user, then an input
    /// and a change event, as Chromium sends them (the C# host's `LilyFrameScripts.FormInput`).
    pub fn form_input(&mut self, world: &mut dyn JsWorld, view: &mut View, node: usize, value: &str) {
        self.sync_view_rebase(view);
        let target = {
            let data = self.data.borrow();
            element_of(&view.page, &data.node_element, node)
        };
        let Some(target) = target else { return };
        let event = format!("{{\"target\":{target},\"type\":\"change\",\"class\":\"input\",\"init\":{{\"value\":{}}}}}", json::quote(value));
        self.call(world, view, "__lily_event", &event);
    }

    /// The text the user typed into a field (not a date input's): an input event with its whole value, for a Froglet page
    /// (its logic has no other way to hear a native field; a JS page reads the field's value when it asks).
    pub fn text_field_input(&mut self, world: &mut dyn JsWorld, view: &mut View, node: usize, value: &str) {
        self.sync_view_rebase(view);
        let target = {
            let data = self.data.borrow();
            element_of(&view.page, &data.node_element, node)
        };
        let Some(target) = target else { return };
        let event = format!("{{\"target\":{target},\"type\":\"input\",\"class\":\"input\",\"init\":{{\"value\":{}}}}}", json::quote(value));
        self.call(world, view, "__lily_event", &event);
    }

    /// A key event on the focused element (or the document's body).
    pub fn key(&mut self, world: &mut dyn JsWorld, view: &mut View, kind: &str, key: &str, mods: i32) -> bool {
        self.key_event(world, view, &KeyInput { kind, key, code: "", key_code: 0, repeat: false, mods })
    }

    /// A key as a browser gives it to the page: on what has the focus in the page's DOM (its body when nothing has),
    /// with its `key`, `code` and `keyCode` (VS Code's keybindings read them); true when the page cancelled it or its
    /// default action (typing in a text control, Tab…) took it: the host does nothing more with it.
    pub fn key_event(&mut self, world: &mut dyn JsWorld, view: &mut View, k: &KeyInput) -> bool {
        let _bb = crate::blackbox::span_named(crate::blackbox::scripts(), || format!("handler: {}", k.kind));
        view.dom_slides = world.runs_host_scripts();
        if !view.dom_slides {
            self.tell_focus(world, view);
        }
        if k.kind == "keydown" && k.key != "Escape" {
            self.data.borrow_mut().activate();
            // The paste keys: Ctrl+V (Cmd+V on macOS), Shift+Insert; V by its place too (KeyV), for a layout whose key
            // there types no Latin letter (Cyrillic, Greek...), as the system's paste shortcut follows it.
            let (shift, ctrl, meta) = (k.mods & 1 != 0, k.mods & 2 != 0, k.mods & 8 != 0);
            let command = if cfg!(target_os = "macos") { meta } else { ctrl };
            let v = k.key.eq_ignore_ascii_case("v") || k.code == "KeyV";
            if (command && v) || (shift && (k.key == "Insert" || k.code == "Insert")) {
                note_paste_gesture();
            }
        }
        // If a script has moved focus into a clipped overlay, the visible
        // editor may still own the native edit. Route its commit back to that
        // control, including the text entered on the host side.
        let mut target = "\"active\"".to_string();
        if k.kind == "keydown" && k.key == "Enter" && k.mods == 0 && self.data.borrow().browser.is_some()
            && let Some(n) = view.editing_field()
            && let Some(field) = view.fields.get(&n)
            && matches!(field.spec.name.to_ascii_lowercase().as_str(), "q" | "query" | "search" | "s")
            && matches!(field.spec.kind, crate::page::FieldKind::Text | crate::page::FieldKind::TextArea | crate::page::FieldKind::Search)
        {
            let value = field.value_string();
            self.sync_view_rebase(view);
            let id = self.data.borrow().node_element.get(&n).copied();
            if let Some(id) = id {
                self.text_field_input(world, view, n, &value);
                target = id.to_string();
            }
        }
        let event = format!(
            "{{\"target\":{target},\"type\":{},\"class\":\"keyboard\",\"bubbles\":true,\"cancelable\":true,\"init\":{{\"key\":{},\"code\":{},\"keyCode\":{},\"which\":{},\"repeat\":{},\"location\":{},\"shiftKey\":{},\"ctrlKey\":{},\"altKey\":{},\"metaKey\":{}}}}}",
            json::quote(k.kind),
            json::quote(k.key),
            json::quote(k.code),
            k.key_code,
            k.key_code,
            k.repeat,
            if k.code.ends_with("Right") && k.key_code < 32 { 2 } else if k.code.ends_with("Left") && k.key_code < 32 { 1 } else if k.code.starts_with("Numpad") { 3 } else { 0 },
            k.mods & 1 != 0,
            k.mods & 2 != 0,
            k.mods & 4 != 0,
            k.mods & 8 != 0
        );
        // The user's own paste or copy: the clipboard is theirs to give the page during this call (`clipboard_permitted`).
        let (paste, copy) = clipboard_key(k);
        {
            let mut d = self.data.borrow_mut();
            d.paste_gesture = paste;
            d.copy_gesture = copy;
        }
        let prevented = self.call(world, view, "__lily_event", &event) == "prevented";
        {
            let mut d = self.data.borrow_mut();
            d.paste_gesture = false;
            d.copy_gesture = false;
        }
        prevented
    }

    /// The focus the page gave an element whose node was not there yet, given once it is.
    fn give_due_focus(&mut self, view: &mut View) {
        if self.data.borrow().focus_due.is_none() {
            return;
        }
        self.sync_view_rebase(view);
        let mut data = self.data.borrow_mut();
        let Some((id, visible)) = data.focus_due else { return };
        if let Some(&node) = data.element_node.get(&id) {
            data.focus_due = None;
            view.focus_for_script(node, visible);
        }
    }

    /// What has the page's focus shows no more, on the page as it was last laid out: the page takes it away, as Chromium at
    /// the end of a rendering (disabled is the page's to see). Never a layout for the question: a change not laid out yet
    /// is asked about after it is. What is typed next went on into the field hidden.
    fn report_focus(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        if !world.runs_host_scripts() {
            return self.tell_focus(world, view);
        }
        let hidden = {
            let data = self.data.borrow();
            let Some(id) = data.focus.filter(|_| !data.focus_asked && data.focus_due.is_none()) else { return };
            let node = data.element_node.get(&id).copied();
            // (Asked again by the frame about to be drawn, once it has laid the page out: no other may follow it.)
            view.focus_watch = Some(node);
            if view.frames == 0 || !view.doc.is_laid_out() || view.refocus.is_some() {
                return;
            }
            !node.is_some_and(|n| view.shows(n))
        };
        if hidden {
            // (Asked once: what the page keeps all the same, a canvas's content, shows by something else.)
            self.data.borrow_mut().focus_asked = true;
            view.focus_watch = None;
            self.call(world, view, "__lily_event", "{\"type\":\"unshown\"}");
        }
    }

    /// A page of native code: the focus is the window's, which moves it (a press, Tab, the logic's own `focus`); the page
    /// hears where it went. What shows no more loses it, as above.
    fn tell_focus(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        if view.frames == 0 || view.refocus.is_some() {
            return;
        }
        self.sync_view_rebase(view);
        let mut on = view.doc.focused().0;
        // (Where it went is told at once, whether it still shows once the page is laid out: the `:focus` it took changes it.)
        if view.doc.is_laid_out() && on.is_some_and(|n| !view.shows(n)) {
            view.blur_for_script();
            on = None;
        }
        let to = on.and_then(|n| element_of(&view.page, &self.data.borrow().node_element, n));
        let from = std::mem::replace(&mut self.focus_told, to);
        if from != to {
            let id = |e: Option<i32>| e.map_or("null".into(), |e| e.to_string());
            self.call(world, view, "__lily_event", &format!("{{\"class\":\"focus\",\"from\":{},\"to\":{}}}", id(from), id(to)));
        }
    }

    /// Whether the window's focus is where the page's is, for a key or a text about to be given: the two are kept
    /// together, and nothing that is typed is written should they ever part. (Tab in a text field moved the window's
    /// alone: the next field was drawn with the focus, and the password typed there was written in the one before it.)
    /// Where they differ and one of them takes text, the key is to be dropped, and the window follows the page.
    pub(crate) fn focus_agrees(&mut self, world: &mut dyn JsWorld, view: &mut View) -> bool {
        // (A Froglet world has no focus of its own: it asks for the window's, "active".)
        if !world.runs_host_scripts() || self.left {
            return true;
        }
        self.sync_view_rebase(view);
        self.give_due_focus(view);
        self.report_focus(world, view);
        let data = self.data.borrow();
        let Some(shown) = view.refocus.map(|(n, _)| n).or_else(|| view.doc.focused().0) else { return true };
        if element_of(&view.page, &data.node_element, shown) == data.focus {
            return true;
        }
        let page = data.focus.and_then(|id| data.element_node.get(&id).copied());
        if !view.takes_text(shown) && !page.is_some_and(|n| view.takes_text(n)) {
            return true;
        }
        eprintln!("focus: a key dropped, the window's focus was not the page's");
        match page {
            Some(n) => view.focus_for_script(n, false),
            None => view.blur_for_script(),
        }
        false
    }

    /// What the host granted this world.
    pub fn grants(&self) -> crate::grants::Grants {
        self.data.borrow().grants.clone()
    }

    /// Text typed (after its key): into the text control that has the focus in the page's DOM; true when it took it.
    pub fn text_input(&mut self, world: &mut dyn JsWorld, view: &mut View, text: &str) -> bool {
        let event = format!("{{\"class\":\"text\",\"init\":{{\"data\":{}}}}}", json::quote(text));
        self.call(world, view, "__lily_event", &event) == "handled"
    }

    /// What an input method did: "mark", "commit" or "replace", with its text (`composing.rs`); true when the page took
    /// it (what has its focus takes text).
    pub fn compose_input(&mut self, world: &mut dyn JsWorld, view: &mut View, kind: &str, text: &str, from: u32, count: u32) -> bool {
        let event = format!("{{\"class\":\"compose\",\"type\":\"{kind}\",\"init\":{{\"data\":{},\"from\":{from},\"count\":{count}}}}}", json::quote(text));
        self.call(world, view, "__lily_event", &event) == "handled"
    }

    /// The pointer as a browser's input: what it does ("move", "down", "up", "wheel", "leave") where it is (the node under
    /// it); the DOM makes the events (over, out, enter, leave, pointer and mouse events, clicks, double clicks, the context
    /// menu, the wheel). `button` is the DOM's (0 left, 1 middle, 2 right); `delta` the wheel's, in CSS pixels. True when
    /// the page cancelled it (a press: no focus, no selection; the wheel: no scroll).
    pub fn pointer_input(
        &mut self,
        world: &mut dyn JsWorld,
        view: &mut View,
        kind: &str,
        node: Option<usize>,
        at: (f32, f32),
        button: u32,
        mods: i32,
        delta: (f64, f64),
    ) -> bool {
        let _bb = crate::blackbox::span_named(crate::blackbox::scripts(), || format!("handler: {kind}"));
        self.sync_view_rebase(view);
        // (What the press before did to the focus, before the release's click.)
        if !world.runs_host_scripts() && kind != "move" {
            self.tell_focus(world, view);
        }
        view.dom_slides = world.runs_host_scripts();
        let target = {
            let data = self.data.borrow();
            node.and_then(|n| element_of(&view.page, &data.node_element, n))
        };
        // (A shape of an inline svg, which has no node: by its element.)
        let drawn = view.drawn_element_at(node, at.0, at.1).and_then(|e| self.live.as_ref()?.js_id(e));
        let target = drawn.or(target);
        if kind != "move" && std::env::var_os("FROG_TRACE_POINTER").is_some() {
            let core = view.doc.hit_test((at.0 - view.bounds.x + view.scroll_x()) as f64, (at.1 - view.bounds.y + view.scroll_y()) as f64);
            eprintln!("pointer {kind} at {at:?}: node {node:?} -> element {target:?}; core hit {core:?}; bounds {:?}", (view.bounds.x, view.bounds.y));
        }
        // A press is the user's gesture (HTML's activation-triggering input: a mouse or pen down), whatever the page does
        // with it.
        if kind == "down" {
            self.data.borrow_mut().activate();
        }
        let target = target.map(|t| t.to_string()).unwrap_or_else(|| "\"none\"".into());
        let screen = crate::session::screen_origin();
        let source = if mods & crate::session::TOUCH_CONTACT != 0 && matches!(kind, "down" | "up") { "\"pointerType\":\"touch\"," } else { "" };
        let event = format!(
            "{{\"class\":\"pointer\",\"type\":{},\"target\":{target},\"init\":{{{source}\"x\":{},\"y\":{},\"button\":{button},\"screenX\":{},\"screenY\":{},\"shiftKey\":{},\"ctrlKey\":{},\"altKey\":{},\"metaKey\":{},\"deltaX\":{},\"deltaY\":{}}}}}",
            json::quote(kind),
            at.0,
            at.1,
            screen.0 + view.bounds.x + at.0,
            screen.1 + view.bounds.y + at.1,
            mods & 1 != 0,
            mods & 2 != 0,
            mods & 4 != 0,
            mods & 8 != 0,
            delta.0,
            delta.1
        );
        let answer = self.call(world, view, "__lily_event", &event);
        // (After a new line, what a menu opened there is told: nothing when the page cancelled its event.)
        let (answer, told) = answer.split_once('\n').map_or((&*answer, None), |(a, t)| (a, Some(t)));
        if matches!(kind, "up" | "down") {
            let glfw = [0, 2, 1].get(button as usize).copied().unwrap_or(button);
            let kind = if kind == "down" { crate::PointerKind::Down } else { crate::PointerKind::Up };
            view.ask_menu(kind, glfw, mods, view.window_point(view.bounds.x + at.0, view.bounds.y + at.1), told);
        }
        if button == 0 && matches!(kind, "up" | "down") {
            view.dom_release = kind == "up";
            // (The caret placed in an editing host: the view selects nothing for this press.)
            view.press_edits = answer == "editing";
        }
        answer == "prevented"
    }

    /// The pointer that this page's script locked went that far, held at `at` (both in the page's units, from its view's
    /// corner): the element that locked it hears a move, `movementX` and `movementY` the movement.
    pub(crate) fn held_move(&mut self, world: &mut dyn JsWorld, view: &mut View, at: (f32, f32), by: (f64, f64), mods: i32) {
        let _bb = crate::blackbox::span(crate::blackbox::scripts(), c"handler: held move");
        self.sync_view_rebase(view);
        let screen = crate::session::screen_origin();
        let event = format!(
            "{{\"class\":\"pointer\",\"type\":\"move\",\"target\":\"none\",\"init\":{{\"x\":{},\"y\":{},\"movementX\":{},\"movementY\":{},\"button\":0,\"screenX\":{},\"screenY\":{},\"shiftKey\":{},\"ctrlKey\":{},\"altKey\":{},\"metaKey\":{}}}}}",
            at.0,
            at.1,
            by.0,
            by.1,
            screen.0 + view.bounds.x + at.0,
            screen.1 + view.bounds.y + at.1,
            mods & 1 != 0,
            mods & 2 != 0,
            mods & 4 != 0,
            mods & 8 != 0,
        );
        self.call(world, view, "__lily_event", &event);
    }

    /// The host takes the pointer back from this page's script.
    pub(crate) fn end_pointer_lock(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        self.call(world, view, "__lily_event", "{\"type\":\"pointerunlock\"}");
        // (Its `pointerlockchange` is a task: the next frame runs it, whatever timer was due later.)
        self.next_due = None;
    }

    /// A press in one of this page's iframes: the user's gesture for this page too (HTML's activation notification gives
    /// it to the frames around the one pressed in), though the press is the frame's (`script_input`).
    pub fn activated_by_frame(&mut self) {
        self.data.borrow_mut().activate();
    }

    /// A press at a point of the window in one of this page's iframes: the iframe has the focus here, and what had it
    /// loses it (its blur event), as in a browser. (The page went on taking the keys for its own element.)
    pub(crate) fn focus_frame(&mut self, world: &mut dyn JsWorld, view: &mut View, at: (f32, f32)) {
        self.sync_view_rebase(view);
        let id = view.frame_at(at.0, at.1).and_then(|n| self.data.borrow().node_element.get(&n).copied());
        if let Some(id) = id {
            self.call(world, view, "__lily_event", &format!("{{\"target\":{id},\"type\":\"focus\",\"by\":\"press\"}}"));
            view.tell_frames_focus();
        }
    }

    /// The focus among the page and its iframes' pages: one of theirs took it, Tab left one, Tab came to one; and each is
    /// told whether it has it. Before anything typed is given, and at each turn.
    pub(crate) fn pass_focus(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        if view.iframes.is_empty() || !world.runs_host_scripts() || self.left {
            return;
        }
        // (Each once at most: a page whose handler has another take it again is heard at the next turn.)
        for _ in 0..view.iframes.len() {
            let Some(n) = view.frame_taking_focus() else { break };
            self.sync_view_rebase(view);
            let id = self.data.borrow().node_element.get(&n).copied();
            if let Some(id) = id {
                self.call(world, view, "__lily_event", &format!("{{\"target\":{id},\"type\":\"focus\",\"by\":\"frame\"}}"));
            }
        }
        if let Some(back) = view.tab_out.take() {
            self.call(world, view, "__lily_event", &format!("{{\"type\":\"tab\",\"back\":{back}}}"));
        }
        self.enter_frame(view);
        view.tell_frames_focus();
    }

    /// The iframe the page's Tab came to: on in its page.
    fn enter_frame(&mut self, view: &mut View) {
        self.sync_view_rebase(view);
        let to = {
            let mut data = self.data.borrow_mut();
            data.frame_tab.take().and_then(|(id, back)| Some((*data.element_node.get(&id)?, back)))
        };
        if let Some((n, back)) = to {
            view.tab_into(n, back);
        }
    }

    /// Tab comes into this page, an iframe's: to its first thing to stop at, or its last.
    pub(crate) fn tab(&mut self, world: &mut dyn JsWorld, view: &mut View, back: bool) {
        self.call(world, view, "__lily_event", &format!("{{\"type\":\"tab\",\"entering\":true,\"back\":{back}}}"));
        self.enter_frame(view);
    }

    /// The page around gave this one, an iframe's, the focus, or took it.
    pub(crate) fn page_focus(&mut self, world: &mut dyn JsWorld, view: &mut View, on: bool) {
        self.call(world, view, "__lily_event", &format!("{{\"type\":\"pagefocus\",\"on\":{on}}}"));
    }

    /// The size the page's scripts were last told of (`viewport`).
    pub(crate) fn viewport_size(&self) -> (f64, f64) {
        (self.viewport.0, self.viewport.1)
    }

    /// The page's elements that a listener was added to which may refuse a wheel (`{ passive: false }`, or left unsaid on an
    /// element). None: the world does not say (one before this question).
    pub fn wheel_refusers(&mut self, world: &mut dyn JsWorld) -> Option<Refusers> {
        if self.refusers_unsaid {
            return None;
        }
        // (Nothing of the page runs for it; a bridge without the question answers an error, which is not the page's.)
        let said = world.call("__lily_wheel_refusers", "").unwrap_or_default();
        self.refusers_unsaid = !said.starts_with("on") && said != "everywhere";
        if said == "everywhere" {
            return Some(Refusers::Everywhere);
        }
        let data = self.data.borrow();
        let on = said.strip_prefix("on")?.split_whitespace().filter_map(|id| data.element_node.get(&id.parse().ok()?).copied());
        Some(Refusers::On(on.collect()))
    }

    /// The window resized: the DOM's viewport (media queries and innerWidth in scripts).
    pub fn viewport(&mut self, world: &mut dyn JsWorld, view: &mut View, width: f64, height: f64) {
        let ratio = view.device_pixel_ratio();
        self.viewport = (width, height, ratio);
        if world.can_defer_resize_layout() {
            view.prepare_viewport(width, height);
        } else {
            view.resize_viewport(width, height);
        }
        self.call(world, view, "__lily_viewport", &format!("[{width},{height},{ratio}]"));
        // An app's title bar area follows the window's width (geometrychange).
        if let Some(window) = window_state(view, width as f32) {
            self.call(world, view, "__lily_window", &window);
        }
        // its resize event is a task: the next frame runs it, whatever timer was due later
        self.next_due = None;
    }

    /// The window changed otherwise than in size (`View::screen`: it moved to another screen): its scripts told.
    pub fn window_changed(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        if let Some(window) = window_state(view, view.bounds.w) {
            self.call(world, view, "__lily_window", &window);
        }
    }

    /// The page can be seen by nobody from now on (another tab chosen, its window covered or minimized), or can be again:
    /// `document.visibilityState`, `visibilitychange`.
    pub fn visibility_changed(&mut self, world: &mut dyn JsWorld, view: &mut View, hidden: bool) {
        self.call(world, view, "__lily_visibility", if hidden { "hidden" } else { "visible" });
        self.next_due = None;
    }

    /// Whether the page, or one of its iframes that runs in a world of its own, listens to an event a page that is left
    /// gets: one that does not is ended at once.
    pub fn hears_leaving(&self, view: &View) -> bool {
        self.data.borrow().hears_leaving || view.iframes_hear_leaving()
    }

    /// A page of this one's origin sent it to a javascript: address: run in it.
    pub(crate) fn run_script_address(&mut self, world: &mut dyn JsWorld, view: &mut View, address: &str) {
        self.call(world, view, "__lily_javascript", address);
    }

    /// Its `window.name`, which the next document of its frame has too.
    pub(crate) fn window_name(&mut self, world: &mut dyn JsWorld, view: &mut View) -> String {
        self.call(world, view, "__lily_name", "")
    }

    /// The page is asked to go: its `beforeunload` and its iframes' (`own` false: its own heard it already, from its script
    /// that goes elsewhere).
    pub fn asked_to_go(&mut self, world: &mut dyn JsWorld, view: &mut View, own: bool) {
        if own && self.data.borrow().hears_leaving {
            self.call(world, view, "__lily_leave", "asked");
        }
        view.iframes_asked_to_go();
    }

    /// The page is left: its last events (`pagehide`, `visibilitychange`, `unload`), once, then its iframes'. All of them
    /// have until `until`: a script still running then is stopped, and nothing of the page runs after them.
    pub fn page_left(&mut self, world: &mut dyn JsWorld, view: &mut View, until: Instant) {
        if std::mem::replace(&mut self.left, true) {
            return;
        }
        self.next_due = None;
        let left = until.saturating_duration_since(Instant::now()).as_millis();
        if self.data.borrow().hears_leaving && left > 0 {
            world.set_budget(left as u32);
            self.call(world, view, "__lily_leave", "");
        }
        view.iframes_left(until);
    }

    /// The system's theme changed: the page compiled for it from now on, and its scripts told (`matchMedia`'s change
    /// events: VS Code follows the system's theme so).
    pub fn color_scheme(&mut self, world: &mut dyn JsWorld, view: &mut View, dark: bool) {
        if let Some(live) = self.live.as_mut() {
            live.set_color_scheme(dark);
        }
        // A theme colour chosen by its `media` (prefers-color-scheme) changes with the scheme, scripts or not.
        if let (Some(app), Some(live)) = (view.app_window.as_mut(), self.live.as_ref()) {
            let media = crate::app_window::viewport_media(view.bounds.w as f64, view.bounds.h as f64, dark);
            app.theme_color = crate::app_window::theme_color_of(live.dom(), media);
        }
        self.call(world, view, "__lily_window", &format!("{{\"colorScheme\":\"{}\"}}", if dark { "dark" } else { "light" }));
        self.next_due = None;
    }

    /// While its clock stands still (a film's frame that waits for the page's own promise): the timer or the animation frame the
    /// page would wait for next comes at the next turn. Whether there was one.
    pub fn hasten(&mut self, world: &mut dyn JsWorld, view: &mut View) -> bool {
        let some = self.call(world, view, "__lily_hasten", "") == "1";
        if some {
            self.next_due = None;
        }
        some
    }

    /// The page's clock led to a film's next frame: the animation frame it asked for comes with it, whatever the film's rate. (One asked
    /// for at 0, as the page loaded, was due at 16.7 ms: the first picture was the page before it.)
    pub fn lead(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        let now = format!("{:.3}", self.clock(view));
        self.call(world, view, "__lily_led", &now);
        self.next_due = None;
    }

    /// Calls one of the page's functions by name (`--eval runScenario`), what it changes applied.
    pub fn call_function(&mut self, world: &mut dyn JsWorld, view: &mut View, name: &str, arg: &str) -> String {
        // (What it asked for, a picture, a timer at once, is run at the next turn, as an event's: under a clock that stands still, a
        // film's, nothing else would have it run.)
        self.next_due = None;
        self.call(world, view, name, arg)
    }

    /// How many console messages there are so far (to read the new ones).
    pub fn message_count(&self) -> usize {
        self.data.borrow().messages.len()
    }

    pub fn messages(&self) -> Vec<(String, String)> {
        self.data.borrow().messages.clone()
    }

    /// The text of an element's box changed in place, when its box holds that text alone (the C# host's InPlace).
    fn in_place(&mut self, view: &mut View, element: i32, after: &str) -> bool {
        let Some(&node) = self.data.borrow().element_node.get(&element) else { return false };
        // Its box holds one text leaf, directly or through boxes of one child each (a button's centred block): the
        // C# host compiles the page again there; the result is that text changed.
        let mut leaf = node;
        loop {
            let children = &view.page.nodes[leaf].children;
            if children.len() != 1 {
                return false;
            }
            leaf = children[0];
            if view.page.nodes[leaf].text.is_some() {
                break;
            }
        }
        let Some(before) = view.page.nodes[leaf].text.clone() else { return false };
        let cased = |s: &str| s.chars().any(|c| c.to_uppercase().ne(c.to_lowercase()));
        let plain_digits = !cased(after) && before.bytes().any(|b| b.is_ascii_graphic());
        if !simple(&before) || !simple(after) || (!cased(&before) && !plain_digits) {
            return false;
        }
        // As the compiler's text leaf takes it: its Arabic letters in their joined forms.
        let after = lilyframe_compiler::arabic::shape(after);
        if before != after {
            view.page.nodes[leaf].text = Some(after.into_owned());
            view.doc.text_changed(&view.page, leaf);
            self.texts_in_place += 1;
        }
        true
    }

    /// Frees the nodes the scripts took out of the tree and never put back, once the page shown no longer
    /// draws them: their slots in the live DOM, the states' copy and the compiled page, and the bridge ids
    /// this side kept for them. Without it every `innerHTML` assignment left its old subtree behind for
    /// as long as the page lived.
    fn reclaim(&mut self, view: &mut View) {
        let Some(live) = self.live.as_mut() else { return };
        let freed = live.reclaim(view.page.live_mut());
        if freed.is_empty() {
            return;
        }
        let gone: std::collections::HashSet<i32> = freed.into_iter().collect();
        self.text_parent.retain(|text, element| !gone.contains(text) && !gone.contains(element));
        self.styles.retain(|element| !gone.contains(element));
    }

    /// The world of a page without scripts told what its user ticked before it was made (`View::tick`).
    pub fn tell_ticks(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        let ticks = std::mem::take(&mut view.ticks);
        let told = self.live.as_ref().map(|live| ticks.told(live)).unwrap_or_default();
        if !told.is_empty() {
            self.call(world, view, "__lily_ticked", &told);
        }
    }

    /// A page compiled in the process compiled again, for the window as it is now, and shown in place of the old.
    fn recompile(&mut self, view: &mut View) {
        let _bb = crate::blackbox::span(crate::blackbox::scripts(), c"recompile");
        self.sync_view_rebase(view);
        let Some(live) = self.live.as_mut() else { return };
        let compiled = crate::live::recompile_into(live, view, &self.data.borrow().node_element);
        match compiled {
            Ok(dom) => {
                self.compiles += 1;
                view.pending_element_places = None;
                if let Some(dom) = dom {
                    self.bind(&dom);
                }
                self.remap_canvases(view);
                self.rebind_animations(view);
            }
            // Not shown as the image before it (the audit's counter-check of 2026-11-25, M-1): shown no more, and why.
            Err(e) => {
                eprintln!("scripts: {e}");
                view.page.refuse(e);
            }
        }
    }

    /// The DOM's changes compiled into the page's tree and shown (`LiveStates::restructure`, `View::rebase`); false when
    /// that cannot be done (the page is then compiled again: the view may be half changed).
    fn restructure(&mut self, view: &mut View, changes: &lilyframe_compiler::compiler::DomChanges, list: &[Record]) -> bool {
        // (Taken even when the page has no states: those it may have later copy its DOM whole.)
        let Some(touched) = self.live.as_mut().map(crate::live::LiveSite::take_touched) else { return false };
        let Some(live) = self.live.as_ref() else { return false };
        let started = Instant::now();
        let Some(states) = view.page.live_mut() else { return false };
        let outcome = match states.restructure_dom(live.dom(), &touched, changes) {
            Ok(c) => c,
            Err(why) => {
                self.structures_compiled += 1;
                if crate::trace::enabled() {
                    eprintln!("trace: {} compiled again: {why}", batch_kinds(list));
                }
                return false;
            }
        };
        let compiled = started.elapsed().as_secs_f64() * 1000.0;
        match outcome {
            crate::live::DomRestructured::InPlace(records) => {
                let count = records.len();
                let changed = view.page.patch_records(records);
                view.restyled(changed);
                self.structures_in_place += 1;
                if crate::trace::enabled() {
                    eprintln!(
                        "trace: {} patched in place in {:.1} ms (compiled {:.1}): {} records ({:.1} MB)",
                        batch_kinds(list),
                        started.elapsed().as_secs_f64() * 1000.0,
                        compiled,
                        count,
                        crate::trace::private_mb()
                    );
                }
                true
            }
            crate::live::DomRestructured::Tree(change) => {
                if let Err(e) = view.rebase(&change) {
                    self.structures_compiled += 1;
                    eprintln!("scripts: the page's changes could not be shown in place ({e}): compiled again");
                    return false;
                }
                // What the change brought held back to be built a part at a time (`LiveStates::hold_back`): all of it in.
                if view.page.live().is_some_and(crate::live::LiveStates::holds_back)
                    && let Err(e) = view.bring_in_held()
                {
                    self.structures_compiled += 1;
                    eprintln!("scripts: the page's changes could not be brought in by parts ({e}): compiled again");
                    return false;
                }
                let synced = Instant::now();
                self.sync_view_rebase(view);
                if crate::trace::live() {
                    eprintln!("trace: live: element places synced in {:.2} ms", synced.elapsed().as_secs_f64() * 1000.0);
                }
                self.structures_in_place += 1;
                if crate::trace::enabled() {
                    let added = change.added();
                    eprintln!(
                        "trace: {} in place in {:.1} ms (compiled {:.1}): {} nodes, {} new, {} sent again ({:.1} MB)",
                        batch_kinds(list),
                        started.elapsed().as_secs_f64() * 1000.0,
                        compiled,
                        change.count,
                        added,
                        change.records.len() - added,
                        crate::trace::private_mb()
                    );
                }
                true
            }
        }
    }

    /// The bridge's ids of elements kept with another id (`LiveSite::reconcile`: (was, is)): the maps keyed by them follow.
    fn rename(&mut self, renamed: &[(i32, i32)]) {
        let to: HashMap<i32, i32> = renamed.iter().copied().collect();
        {
            let mut data = self.data.borrow_mut();
            let HostData { ref mut element_node, ref mut node_element, .. } = *data;
            for &(was, is) in renamed {
                if let Some(n) = element_node.remove(&was) {
                    element_node.insert(is, n);
                    node_element.insert(n, is);
                }
            }
        }
        if self.text_parent.keys().any(|k| to.contains_key(k)) || self.text_parent.values().any(|v| to.contains_key(v)) {
            self.text_parent = std::mem::take(&mut self.text_parent)
                .into_iter()
                .map(|(t, e)| (to.get(&t).copied().unwrap_or(t), to.get(&e).copied().unwrap_or(e)))
                .collect();
        }
    }

    /// Synchronizes `element_node`, `node_element` and `canvas_at` whenever `View::rebase` renumbered `view.page.nodes`
    /// (whether from `Scripts::restructure` or from a `:hover` / `@media` / theme `View::restructured()`).
    fn sync_view_rebase(&self, view: &mut View) {
        let Some(places) = view.pending_element_places.take() else { return };
        let Some(live) = self.live.as_ref() else { return };
        let mut data = self.data.borrow_mut();
        let HostData {
            ref mut element_node,
            ref mut node_element,
            ..
        } = *data;
        let whole = |element_node: &mut HashMap<i32, usize>| {
            let all = view.page.live().map(|l| l.element_places()).unwrap_or_default();
            element_node.clear();
            element_node.extend(all.iter().filter_map(|&(e, n)| live.js_id(e).map(|id| (id, n))));
        };
        match places {
            // The elements kept follow their nodes; those whose nodes are new are added (an element whose node moved
            // among them, its old one taken out).
            crate::view::ElementPlaces::Spliced { splices, added } => {
                element_node.retain(|_, n| match crate::live::TreeChange::place_in(&splices, *n) {
                    Some(m) => {
                        *n = m;
                        true
                    }
                    None => false,
                });
                element_node.extend(added.iter().filter_map(|&(e, n)| live.js_id(e).map(|id| (id, n))));
                if verify_element_places() {
                    let mut followed: Vec<(i32, usize)> = element_node.iter().map(|(&e, &n)| (e, n)).collect();
                    whole(element_node);
                    let mut walked: Vec<(i32, usize)> = element_node.iter().map(|(&e, &n)| (e, n)).collect();
                    (followed.sort_unstable(), walked.sort_unstable());
                    if followed != walked {
                        eprintln!("verify: the scripts' elements followed from a change's splices differ from their places walked whole: the walked ones taken");
                    }
                }
            }
            crate::view::ElementPlaces::Whole => whole(element_node),
        }
        node_element.clear();
        node_element.extend(element_node.iter().map(|(&e, &n)| (n, e)));
        drop(data);
        self.remap_canvases(view);
        self.rebind_animations(view);
        if self.selection.is_some() {
            self.place_selection(view);
        }
    }

    /// The scripts' animations' elements found at their nodes again (the page's tree changed, or it was compiled again).
    fn rebind_animations(&self, view: &mut View) {
        let data = self.data.borrow();
        let boxes: Vec<Option<usize>> = self.transition_boxes.iter().map(|name| view.transition_box(name.strip_prefix("::")?)).collect();
        view.rebind_script_animations(&|e| match TRANSITION_BOXES.checked_sub(e) {
            Some(at) if at >= 0 => boxes.get(at as usize).copied().flatten(),
            _ => data.element_node.get(&e).copied(),
        });
    }

    /// A step of a view transition of the page (`vt.…`), and its answer.
    fn view_transition(&mut self, view: &mut View, step: &str) -> Option<&'static str> {
        match step {
            "ask" => view.ask_view_transition(),
            "state" => return Some(view.view_transition_state()),
            "changed" => view.view_transition_changed(),
            "show" => {
                let boxes = view.show_view_transition()?;
                self.live.as_mut()?.show_view_transition(Some(&boxes));
                self.boxes_changed(view);
            }
            "step" => {
                if let Some(boxes) = view.view_transition_moved() {
                    let live = self.live.as_mut()?;
                    if !live.move_view_transition(&boxes) {
                        live.show_view_transition(Some(&boxes));
                    }
                    self.boxes_changed(view);
                }
                return Some(match view.view_transition_state() {
                    "ready" if view.view_transition_runs() => "run",
                    "ready" => "over",
                    why => why,
                });
            }
            "end" => {
                view.end_view_transition();
                if let Some(live) = self.live.as_mut() {
                    live.show_view_transition(None);
                    self.boxes_changed(view);
                }
                self.transition_boxes.clear();
            }
            _ => return None,
        }
        Some("1")
    }

    /// The boxes of a view transition changed in the page's DOM: in its tree too.
    fn boxes_changed(&mut self, view: &mut View) {
        let changes = self.live.as_mut().map(|l| l.take_changes()).unwrap_or_default();
        if !changes.is_empty() && !self.restructure(view, &changes, &[]) {
            self.recompile(view);
        }
        self.reclaim(view);
    }

    /// The canvases' nodes after the page's tree changed (their elements' ids stay).
    fn remap_canvases(&self, view: &mut View) {
        if !view.media.is_empty() {
            let data = self.data.borrow();
            view.media.place(|id| data.element_node.get(&id).copied());
        }
        if view.canvases.is_empty() {
            return;
        }
        let data = self.data.borrow();
        view.canvas_at = view.canvases.keys().filter_map(|id| data.element_node.get(id).map(|&n| (n, *id))).collect();
    }

    /// What this world's page (an iframe's) posted to the page around it since the last time.
    pub fn take_frame_outbox(&mut self) -> Vec<String> {
        std::mem::take(&mut self.data.borrow_mut().frame_outbox)
    }

    /// What it posted to the other iframes of the page around it since the last time (`side_outbox`).
    pub(crate) fn take_side_outbox(&mut self) -> Vec<(u64, String, String)> {
        std::mem::take(&mut self.data.borrow_mut().side_outbox)
    }

    /// A message from another iframe of the page around this world's (its serial `from`; its origin, then the message).
    pub(crate) fn post_side_message(&mut self, world: &mut dyn JsWorld, view: &mut View, from: u64, message: &str) {
        self.call(world, view, "__lily_side_message", &format!("{from}\n{message}"));
    }

    /// A message from the page around this world's iframe (`contentWindow.postMessage`), as a task of the page's.
    pub fn post_message(&mut self, world: &mut dyn JsWorld, view: &mut View, message: &str) {
        self.call(world, view, "__lily_message", message);
    }

    /// Releases cached startup `<script src>` strings when the live site folder can serve them on demand, and shrinks maps.
    pub fn trim_idle(&mut self) {
        let mut data = self.data.borrow_mut();
        if data.site_root.is_some() && !data.sources.is_empty() {
            data.sources.clear();
            data.sources.shrink_to_fit();
        }
        data.element_node.shrink_to_fit();
        data.node_element.shrink_to_fit();
    }

    /// The element and text maps of a DOM (after the page is compiled again).
    fn bind(&mut self, dom: &Dom) {
        let mut data = self.data.borrow_mut();
        data.element_node = dom.map.iter().map(|&(e, n)| (e, n as usize)).collect();
        data.node_element = dom.map.iter().map(|&(e, n)| (n as usize, e)).collect();
        for (src, text) in &dom.sources {
            data.sources.entry(src.clone()).or_insert_with(|| text.clone());
        }
    }

    /// The records of a batch applied (`apply_records`), then what the page's scripts did to its text controls shown in
    /// the view's fields: a value set (typed in the page's DOM, or set by a script), a selection moved.
    fn apply_text(&mut self, view: &mut View, records: &str) {
        // Records the reader refuses (nested past json::MAX_DEPTH: a subtree a script nested over a thousand deep) are not
        // applied, and said so as a script error (audit of 2026-11-25, N4).
        let Some(list) = crate::record::from_json_list(records) else {
            eprintln!("console.error: the page's changes were not applied: nested deeper than {} levels, or not JSON.", json::MAX_DEPTH);
            return;
        };
        self.apply(view, &list);
    }

    fn apply(&mut self, view: &mut View, records: &[Record]) {
        let _stage = crate::failed::stage("recompile");
        if !records.is_empty() {
            crate::held::before_change(view);
        }
        let mut fields: Vec<(i32, Option<String>, Option<(usize, usize)>)> = Vec::new();
        let mut animations: Vec<&Json> = Vec::new();
        let mut selected = false;
        for m in records {
            match m {
                Record::Other(m) if m.get("o").and_then(Json::str) == Some("anim") => animations.push(m),
                Record::Other(m) if m.get("o").and_then(Json::str) == Some("dsel") => {
                    self.selection = crate::editing::DomSelection::of(m);
                    selected = true;
                }
                Record::Prop { i, n, v: crate::record::PropValue::Text(v) } if n == "value" => fields.push((*i, Some(v.clone()), None)),
                &Record::Sel { i, s, e } => fields.push((i, None, Some((s.max(0) as usize, e.max(0) as usize)))),
                _ => {}
            }
        }
        self.apply_records(view, records);
        // The page's animations (Web Animations), once the batch's changes are in its tree (an element animated as it is
        // inserted has its node), on the motion clock: `lead` is its lead over the scripts' clock (0 in a capture).
        if !animations.is_empty() {
            self.sync_view_rebase(view);
            let lead = view.motion_now() - self.clock(view);
            for m in animations {
                self.animation_record(view, m, lead);
            }
            view.clocks_set = true;
        }
        // (Its text may have moved to other nodes, or in its own.)
        if selected || self.selection.is_some() {
            self.sync_view_rebase(view);
            self.place_selection(view);
        }
        for (element, value, selection) in fields {
            let node = self.data.borrow().element_node.get(&element).copied();
            if let Some(n) = node {
                view.script_field(n, value.as_deref(), selection);
            }
        }
    }

    /// A script animation's record (`o: 'anim'`, from the bridge's 0867-animations.js): `set` its effect (its target's
    /// host id `i`, its keyframes `f`, its timing `t`, its time `s`), `state` its time, `cancel` it. Its times are the
    /// page's timeline's (the scripts' clock plus `PAGE_TIME_OFFSET`, 1 ms), moved to the motion clock by `lead`.
    fn animation_record(&mut self, view: &mut View, m: &Json, lead: f64) {
        use lilyframe_compiler::motion::{Direction, Easing, Fill, ScriptKeyframe, ScriptTiming};
        let Some(uid) = m.get("u").and_then(Json::str) else { return };
        let clock = |s: Option<&Json>| {
            let num = |k: &str| s.and_then(|s| s.get(k)).and_then(Json::num);
            crate::motion::ScriptClock { start: num("st").map(|st| st - PAGE_TIME_OFFSET + lead), hold: num("h"), rate: num("r").unwrap_or(1.0) }
        };
        // A CSS animation's or transition's (`a…`, `t…`: a `CSSAnimation`, a `CSSTransition`): its time and its
        // cancelling are the scripts', its effect is its style's.
        if crate::view::css_uid(uid).is_some() {
            match m.get("k").and_then(Json::str) {
                Some("state") => {
                    view.control_css_animation(uid, clock(m.get("s")));
                }
                Some("cancel") => {
                    view.cancel_css_animation(uid);
                }
                _ => {}
            }
            return;
        }
        match m.get("k").and_then(Json::str) {
            Some("set") => {
                let mut element = m.get("i").and_then(Json::int).map(|v| v as i32).unwrap_or(-1);
                let mut node = self.data.borrow().element_node.get(&element).copied();
                if let Some(name) = m.get("p").and_then(Json::str) {
                    // (A box of a view transition, the page's scripts name by its pseudo-element: it has no id of theirs.)
                    let at = self.transition_boxes.iter().position(|b| b == name).unwrap_or_else(|| {
                        self.transition_boxes.push(name.to_string());
                        self.transition_boxes.len() - 1
                    });
                    (element, node) = (TRANSITION_BOXES - at as i32, name.strip_prefix("::").and_then(|name| view.transition_box(name)));
                }
                let easing = |v: Option<&Json>| v.and_then(Json::str).and_then(Easing::parse).unwrap_or_else(Easing::linear);
                let keyframes = m
                    .get("f")
                    .map(Json::array)
                    .unwrap_or(&[])
                    .iter()
                    .map(|k| ScriptKeyframe {
                        offset: k.get("o").and_then(Json::num).unwrap_or(0.0),
                        easing: easing(k.get("e")),
                        declarations: k
                            .get("d")
                            .map(Json::array)
                            .unwrap_or(&[])
                            .iter()
                            .filter_map(|d| Some((d.array().first()?.str()?.to_string(), d.array().get(1)?.str()?.to_string())))
                            .collect(),
                    })
                    .collect();
                let t = m.get("t");
                let num = |k: &str| t.and_then(|t| t.get(k)).and_then(Json::num);
                let word = |k: &str| t.and_then(|t| t.get(k)).and_then(Json::str).unwrap_or("");
                // (JSON has no infinity: a duration or an iteration count of null is infinite.)
                let infinite = |k: &str| t.and_then(|t| t.get(k)).is_some_and(Json::is_null);
                let timing = ScriptTiming {
                    duration: if infinite("d") { f64::INFINITY } else { num("d").unwrap_or(0.0) },
                    delay: num("de").unwrap_or(0.0),
                    end_delay: num("ed").unwrap_or(0.0),
                    iterations: if infinite("n") { f64::INFINITY } else { num("n").unwrap_or(1.0) },
                    iteration_start: num("s").unwrap_or(0.0),
                    direction: match word("di") {
                        "reverse" => Direction::Reverse,
                        "alternate" => Direction::Alternate,
                        "alternate-reverse" => Direction::AlternateReverse,
                        _ => Direction::Normal,
                    },
                    fill: match word("fi") {
                        "forwards" => Fill::Forwards,
                        "backwards" => Fill::Backwards,
                        "both" => Fill::Both,
                        _ => Fill::None,
                    },
                    easing: easing(t.and_then(|t| t.get("e"))),
                };
                view.set_script_animation(uid, element, node, keyframes, timing, clock(m.get("s")));
            }
            Some("state") => view.script_animation_clock(uid, clock(m.get("s"))),
            Some("cancel") => view.cancel_script_animation(uid),
            _ => {}
        }
    }

    fn apply_records(&mut self, view: &mut View, records: &[Record]) {
        self.records += records.len() as u64;
        let before = self.needs_compile;
        let mut compile = false;
        let mut props = false;
        let tracing = std::env::var_os("LF_TRACE_LIVE").is_some();
        let applying = std::time::Instant::now();
        for m in records {
            crate::held::host_turn();
            if let Some(live) = self.live.as_mut() {
                compile |= live.apply(m);
                // A field's value, a checkbox's checkedness: what the page shows of them changes.
                props |= matches!(m, Record::Prop { .. });
                // A text node whose element the live DOM gave to the text that replaced it: no longer the page's.
                for old in live.take_forgotten() {
                    self.text_parent.remove(&old);
                }
            }
            match m {
                Record::Attr { n, .. } => {
                    if !n.starts_with("on") {
                        self.needs_compile += 1;
                    }
                }
                Record::Text { i, x, t } => {
                    if let Some(t) = *t {
                        self.text_parent.insert(t, *i);
                    }
                    if !self.in_place(view, *i, x) {
                        self.needs_compile += 1;
                    }
                }
                Record::Data { i, x } => match self.text_parent.get(i).copied() {
                    Some(e) if self.in_place(view, e, x) => {}
                    _ => self.needs_compile += 1,
                },
                Record::Raw { i, .. } => {
                    // A script's text is the script's business; a style sheet's restyles the page.
                    if self.styles.contains(i) {
                        self.needs_compile += 1;
                    }
                }
                Record::Insert { .. } | Record::Remove { .. } | Record::Shadow { .. } | Record::Sheet { .. } | Record::Adopt { .. } | Record::Img { .. } => {
                    self.needs_compile += 1
                }
                _ => {}
            }
        }
        if tracing && records.len() > 1000 {
            eprintln!("trace: live: {} records applied to the DOM in {:.2} ms", records.len(), applying.elapsed().as_secs_f64() * 1000.0);
        }
        // The subtrees the batch made again as they were kept, with the new ids (`LiveSite::reconcile`): the maps keyed
        // by the bridge's ids follow.
        let reconciling = std::time::Instant::now();
        let renamed = self.live.as_mut().map(crate::live::LiveSite::reconcile).unwrap_or_default();
        if !renamed.is_empty() && std::env::var_os("LF_TRACE_LIVE").is_some() {
            eprintln!("trace: live: {} elements kept from the subtrees made again, in {:.2} ms", renamed.len(), reconciling.elapsed().as_secs_f64() * 1000.0);
        }
        if !renamed.is_empty() {
            self.rename(&renamed);
        }
        // What the records changed, compiled into the page's tree in place (as a browser restyles and lays out only what
        // changed); the whole page compiled again only when that cannot be done.
        let changes = self.live.as_mut().map(|l| l.take_changes()).unwrap_or_default();
        // A style sheet changed, whatever record said it: the page restyled. `styles` knows only the sheets the page
        // started with, and a `<style>` the scripts made then wrote (VS Code's theme: its variables, light from the
        // system's scheme first, then the saved dark theme) changed nothing: the page kept the first text, and its
        // changes left the batch with the records (an active tab stayed white in a dark theme).
        if changes.sheets {
            self.needs_compile += 1;
        }
        // An app's title bar takes the page's theme colour as its scripts change it (VS Code sets it from its theme).
        if let (Some(app), Some(live)) = (view.app_window.as_mut(), self.live.as_ref()) {
            let media = crate::app_window::viewport_media(view.bounds.w as f64, view.bounds.h as f64, lilyframe_compiler::site::platform_dark());
            app.theme_color = crate::app_window::theme_color_of(live.dom(), media);
        }
        if (self.needs_compile > before || props) && compile && !changes.is_empty() && self.restructure(view, &changes, records) {
            self.reclaim(view);
            return;
        }
        // Nothing is other than it was once the batch is over (a node replaced by one that is the same, as a framework does
        // of its placeholders; a list built again as it was): the page stands. Compiling it again for that took 50 to
        // 80 ms, eight times, as YouTube starts.
        if compile && changes.is_empty() && self.live.is_some() {
            if crate::trace::enabled() {
                eprintln!("trace: batch {} changed nothing once matched back", batch_kinds(records));
            }
            self.batches_without_effect += 1;
            self.reclaim(view);
            return;
        }
        // A page compiled in the process is compiled again, with what changed (a text changed in place needs nothing).
        if (self.needs_compile > before || props) && compile {
            if crate::trace::enabled() {
                eprintln!("trace: batch {}", batch_kinds(records));
            }
            self.recompile(view);
            self.reclaim(view);
            return;
        }
        if self.needs_compile > before && !self.reported && self.live.is_none() {
            self.reported = true;
            eprintln!(
                "scripts: the page changed its structure or its style ({} records): FrogLight shows only texts changed in place \
                 until the compiler runs without .NET",
                self.needs_compile
            );
        }
    }
}

/// The window as the JS bridge hears it (`__lily_load`'s `window`, `__lily_window`): an app's display mode and Window
/// Controls Overlay in a viewport `width` wide, the screen it is on; None when the host said nothing of either.
fn window_state(view: &View, width: f32) -> Option<String> {
    let mut fields = Vec::new();
    if let Some(app) = &view.app_window {
        let json = app.window_json(width);
        fields.push(json[1..json.len() - 1].to_string());
    }
    if let Some(s) = view.screen {
        fields.push(format!("\"screen\":[{},{},{},{},{},{}]", s[0], s[1], s[2], s[3], s[4], s[5]));
    }
    // A finger's pointer (docs/mobile.md): matchMedia's `pointer: coarse` and `hover: none`, as the style sheets answer
    // them. Said only on a touch device, so a desktop page's load is as before.
    if lilyframe_compiler::device::get().touch {
        fields.push("\"touch\":true".into());
    }
    // As a finger's: said at the load only of a user who asked for less motion (`frame` says a change).
    if lilyframe_compiler::motion_preference::reduced_motion() {
        fields.push("\"reducedMotion\":true".into());
    }
    // (Reading the clipboard is the `clipboard-read` capability now, declared to the bridge with the others: not a field
    // of the window's that the page's own state could hold.)
    (!fields.is_empty()).then(|| format!("{{{}}}", fields.join(",")))
}

/// A batch's kinds of change and how many of each (a class and an inline style apart from other attributes).
fn batch_kinds(records: &[Record]) -> String {
    let mut kinds: HashMap<String, u32> = HashMap::new();
    for m in records {
        let key = match m {
            Record::Attr { n, .. } if n == "class" || n == "style" => n.as_str(),
            _ => m.kind(),
        };
        *kinds.entry(key.to_string()).or_default() += 1;
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort();
    format!("{kinds:?}")
}

/// What `__lily_load` says of an iframe's page besides its document: that it is a frame, whether the page around it is
/// of another origin (`crossOrigin`: this one opaque, or not its origin), and whether its own origin is opaque
/// (`opaque`: a sandbox without allow-same-origin, a data: page; `origin` is "" then, `View::origin`), which the bridge
/// takes as Chromium does such a document: its localStorage, sessionStorage, document.cookie and caches a SecurityError,
/// no IndexedDB whatever the address it was loaded from. Nothing for a top page (its origin is never opaque here).
fn load_fields(frame: bool, origin: &str, parent_origin: Option<&str>) -> String {
    if !frame {
        return String::new();
    }
    let opaque = origin.is_empty();
    let cross = opaque || parent_origin != Some(origin);
    format!(",\"frame\":true,\"crossOrigin\":{cross}{}", if opaque { ",\"opaque\":true" } else { "" })
}

/// What `__lily_load` says of where a page came from (`document.referrer`; the window's page's, the main process says) and
/// of the pages around it (`location.ancestorOrigins`).
/// `href`: its address; one without an address of its own (a srcdoc's) reads its relative ones against the page's around it.
fn place_fields(frame: bool, href: &str, view: &View) -> String {
    let referrer = if frame { view.referrer.clone() } else { crate::electron::page_referrer() };
    let mut out = String::from(",\"goes\":true");
    if !referrer.is_empty() {
        out.push_str(&format!(",\"referrer\":{}", json::quote(&referrer)));
    }
    if frame
        && href.starts_with("about:")
        && let Some(base) = crate::electron::page_address()
    {
        out.push_str(&format!(",\"base\":{}", json::quote(&base)));
    }
    if !view.ancestors.is_empty() {
        let origins: Vec<String> = view.ancestors.iter().map(|o| json::quote(o)).collect();
        out.push_str(&format!(",\"ancestors\":[{}]", origins.join(",")));
    }
    out
}

/// Whether a page's `cookie.get` and `cookie.set` are refused because its origin is opaque (an iframe's page whose
/// `View::origin` is ""): the cookies of the address it came from are another origin's.
fn opaque_cookies(frame: bool, origin: &str) -> bool {
    frame && origin.is_empty()
}

/// Whether a page's `cookie.get` and `cookie.set` are refused: asked by another realm than the page's (`page` false: a
/// worker's), by an iframe's page the main process did not load as a frame of its own (`web_frame` false: no cookie
/// store of its own), or by an iframe's page of an opaque origin (`opaque_cookies`), even one the main process loaded:
/// an Electron window's sandboxed iframe of the web, whose address's cookies are another origin's.
fn cookies_refused(page: bool, frame: bool, web_frame: bool, origin: &str) -> bool {
    !page || (frame && !web_frame) || opaque_cookies(frame, origin)
}

/// The address a script `name` names is asked of the main process as (`electron::network_address`): a module's
/// (`electron::module_of`) with its mark before it.
fn file_asked(name: &str, module: Option<&str>) -> Option<String> {
    let address = crate::electron::network_address(name)?;
    Some(module.map(|mark| format!("{mark}{address}")).unwrap_or(address))
}

/// The origin a request of `view`'s page is from: its own, or none ("", an opaque one's) for a data: URL's worker of it.
fn asking_origin(view: &View) -> &str {
    if crate::electron::apart() { "" } else { &view.origin }
}

/// Whether the file the main process keeps for `url` (`scheme_file`) stands for an address of `url`'s own origin (its
/// spool's mirror of the page's site, `scheme_site_address`): an address of the web redirected to another origin is kept
/// at that origin's place, and the bridge then asks the network for its bytes, whose answer says where it ended (a
/// canvas it is drawn into is tainted, as Blink's image of a redirect to another origin). An app's own scheme's file
/// is its handler's answer: kept.
fn kept_at_its_origin(url: &str, file: &str) -> bool {
    let web = |a: &str| a.split_once(':').is_some_and(|(s, _)| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"));
    if !web(url) {
        return true;
    }
    let Some(address) = lilyframe_compiler::site::scheme_site_address(&lilyframe_compiler::site::full_path(file)) else { return false };
    let origin = crate::frames::origin_of(url);
    origin != "null" && crate::frames::origin_of(&address) == origin
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A script's box names the site of a page of the web and the title of another, and a page within one of another origin has
    /// none, wherever it stands.
    #[test]
    fn a_scripts_box_says_what_the_host_knows() {
        let folder = std::env::temp_dir().join(format!("lf-box-title-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("index.html"), "<!doctype html><title>Notes</title><p>page</p>").unwrap();
        let mut view = crate::open_site(&folder.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
        std::fs::remove_dir_all(&folder).unwrap();
        let mut said = |origin: &str, ancestors: &[&str], title: Option<&str>| {
            (view.origin, view.document_title) = (origin.into(), title.map(str::to_owned));
            view.ancestors = ancestors.iter().map(|a| a.to_string()).collect();
            box_title(&view, "This page".into())
        };
        assert_eq!(said("null", &[], Some("Notes")).as_deref(), Some("Notes"));
        assert_eq!(said("null", &["null"], None).as_deref(), Some("This page"));
        assert_eq!(said("https://a.test:8443", &[], Some("System")).as_deref(), Some("a.test:8443"));
        assert_eq!(said("https://a.test", &["https://a.test"], None).as_deref(), Some("a.test"));
        for (origin, ancestors) in [
            ("https://b.test", &["https://a.test"][..]),
            ("http://a.test", &["https://a.test"]),
            ("null", &["https://a.test"]),
            ("", &["https://a.test"]),
            ("", &["null"]),
            ("https://b.test", &["null"]),
            ("https://a.test", &["https://b.test", "https://a.test"]),
        ] {
            assert_eq!(said(origin, ancestors, Some("System")), None, "{origin} in {ancestors:?}");
        }
    }

    /// A chosen file is read in the bounds it was given with, and no more once it is another; a folder's files are named from it.
    #[test]
    fn a_chosen_file_is_the_one_that_was_chosen() {
        let folder = std::env::temp_dir().join(format!("lf-chosen-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("b")).unwrap();
        std::fs::write(folder.join("c.txt"), "The first note.").unwrap();
        std::fs::write(folder.join("b/a.txt"), "").unwrap();
        let mut all = Vec::new();
        files_below(&folder, "notes", &mut all);
        assert_eq!(all.iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), ["notes/b/a.txt", "notes/c.txt"]);
        let file = &all[1].0;
        assert_eq!(file.read(4, 5).as_deref(), Some(&b"first"[..]));
        assert_eq!(file.read(0, 16), None);
        assert_eq!(file.read(u64::MAX, 2), None);
        std::fs::write(folder.join("c.txt"), "Another note, longer.").unwrap();
        assert_eq!(file.read(4, 5), None);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(all[0].0.read(0, 0), None);
    }

    #[test]
    fn window_forms_require_the_network_window_and_permission_to_submit() {
        use lilyframe_compiler::node::Sandbox;
        for text in [
            r#"{"url":"https://site.test/a?q=b","form":true}"#,
            r#"{"url":"https://site.test/b","form":true,"post":{"type":"application/x-www-form-urlencoded","body":"eD1h"}}"#,
        ] {
            let request = json::parse(text).unwrap();
            assert!(window_form_allowed(&request, true, Sandbox::of(Some("allow-forms")).kept));
            assert!(!window_form_allowed(&request, true, Sandbox::of(Some("allow-scripts")).kept));
            assert!(!window_form_allowed(&request, false, 0));
        }
        for text in [
            r#"{"url":"https://site.test/a","post":{}}"#,
            r#"{"url":"https://site.test/a","form":true,"post":null}"#,
            r#"{"url":"https://site.test/a","form":true,"post":{"type":"text/plain","body":"eD1h"}}"#,
            r#"{"url":"http://site.test/a","form":true}"#,
        ] {
            assert!(!window_form_allowed(&json::parse(text).unwrap(), true, 0));
        }
    }

    /// The host's frames fall on the beats the bridge gives the page's animation frames (`nextFrame`, 07-window.js).
    #[test]
    fn a_frame_is_due_at_the_next_beat() {
        assert_eq!(beat_after(0.0, 8.0), Some(8.0));
        assert_eq!(beat_after(7.9, 8.0), Some(8.0));
        assert_eq!(beat_after(8.0, 8.0), Some(16.0));
        assert_eq!(beat_after(100.0, 8.0), Some(104.0));
        assert_eq!(beat_after(1.0, 0.0), None);
        // An animation frame waits for a beat; a timer, hardly ever.
        assert!(on_a_beat(beat_after(12_345.6, 16.6667).unwrap(), 16.6667) && on_a_beat(16.0, 8.0));
        assert!(!on_a_beat(12_345.6, 16.6667) && !on_a_beat(4.0, 8.0) && !on_a_beat(1.0, 0.0));
    }

    /// A script's request says one of the policies, or that its page said none yet when it was made.
    #[test]
    fn a_requests_own_policy_is_its_own_the_answers_or_none() {
        use lilyframe_compiler::node::{ANSWERS_POLICY, referrer_policy};
        let own = |request: &str| own_policy(&json::parse(request).unwrap());
        assert_eq!(own(r#"{"policy":"unsafe-url"}"#), Some(referrer_policy("unsafe-url")));
        assert_eq!(own(r#"{"policy":""}"#), Some(ANSWERS_POLICY));
        for none in [r#"{"policy":"nonsense"}"#, r#"{"policy":3}"#, "{}"] {
            assert_eq!(own(none), None, "{none}");
        }
    }

    /// What an element says of its page goes before the name it asks by, and is no part of it.
    #[test]
    fn an_elements_word_is_told_from_the_name_it_asks_by() {
        use lilyframe_compiler::node::referrer_policy;
        assert_eq!(said_by("says origin\nmodule\n/a.js"), (Some(referrer_policy("origin")), "module\n/a.js"));
        assert_eq!(said_by("says nonsense\n/a.js"), (None, "/a.js"));
        for name in ["/a.js", "module\n/a.js", "https://a.test/says origin", "says origin", ""] {
            assert_eq!(said_by(name), (None, name));
        }
    }

    /// An image's bytes are read from the file the main process keeps only when that file stands for its own origin's
    /// address (a redirect to another origin is kept at that origin's place, outside the page's site).
    #[test]
    fn what_acts_in_a_page_without_scripts_is_found_with_what_it_holds() {
        let of = |document: &str| {
            let mut ids: Vec<i32> = super::Dom { document: document.into(), ..Default::default() }.acting().into_iter().collect();
            ids.sort();
            ids
        };
        let page = r#"{"i":1,"t":"body","a":{"title":"{\"i\":9,\"t\":\"a\""},"c":[
            {"i":2,"t":"a","a":{"class":"x","href":"two.html"},"c":[{"i":3,"t":"b","a":{},"c":[{"i":4,"x":"go"}]}]},
            {"i":5,"t":"a","a":{"name":"no"},"c":[]},{"i":6,"t":"input","a":{"type":"hidden"},"c":[]},{"i":7,"t":"input","a":{},"c":[]},
            {"i":8,"t":"p","a":{"tabindex":"0"},"c":[]},{"i":10,"t":"p","a":{"contenteditable":"false"},"c":[{"i":11,"x":"a"}]}]}"#;
        assert_eq!(of(&page.replace("\n            ", "")), [2, 3, 7, 8]);
        assert_eq!(of(r#"{"i":1,"t":"p","a":{},"c":[{"i":2,"x":"plain"}]}"#), []);
    }

    #[test]
    fn a_kept_picture_is_read_only_at_its_origins_place() {
        let dir = std::env::temp_dir().join(format!("lily-kept-{}", std::process::id()));
        let site = dir.join("https").join("page.test");
        std::fs::create_dir_all(site.join("img")).unwrap();
        let root = lilyframe_compiler::site::full_path(&site.to_string_lossy());
        lilyframe_compiler::site::set_scheme_site(&root, "https://page.test");
        let mine = site.join("img").join("a.png").to_string_lossy().into_owned();
        let elsewhere = dir.join("https").join("other.test").join("a.png").to_string_lossy().into_owned();
        assert!(super::kept_at_its_origin("https://page.test/img/a.png", &mine));
        assert!(!super::kept_at_its_origin("https://page.test/img/a.png", &elsewhere), "redirected to another origin");
        assert!(!super::kept_at_its_origin("https://other.test/img/a.png", &mine), "another origin's address");
        assert!(super::kept_at_its_origin("app-x://app/a.png", &elsewhere), "an app's own scheme");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_page_starts_an_engine_for_its_scripts_alone() {
        let of = |document: &str| super::Dom { document: document.into(), ..Default::default() }.has_scripts();
        for needs in [
            r#"{"i":1,"t":"script","a":{},"c":[]}"#,
            r#"{"i":1,"t":"p","a":{"id":"a","onclick":"b()"},"c":[]}"#,
        ] {
            assert!(of(needs), "{needs}");
        }
        for without in [
            r#"{"i":1,"t":"p","a":{"title":"\"onclick\":"},"c":[{"i":2,"x":"\"t\":\"script\""}]}"#,
            r#"{"i":1,"t":"details","a":{},"c":[{"i":2,"t":"summary","a":{},"c":[]}]}"#,
            r#"{"i":1,"t":"button","a":{"popovertarget":"menu"},"c":[]}"#,
            r#"{"i":1,"t":"button","a":{"commandfor":"box","command":"show-modal"},"c":[]}"#,
        ] {
            assert!(!of(without), "{without}");
        }
    }

    #[test]
    fn script_buffers_keep_the_site_decoders_bom_and_replacement_rules() {
        for bytes in [b"".as_slice(), "const a = '🐸'".as_bytes(), b"\xef\xbb\xbftext", b"\xff\xfet\x00", b"\xfe\xff\x00t",
                      b"\xff\xfe\x00\x00t\x00\x00\x00", b"\x00\x00\xfe\xff\x00\x00\x00t", b"malformed\xff"] {
            assert_eq!(super::decode_script(bytes.to_vec()), lilyframe_compiler::site::decode_text(bytes));
        }
        let bytes = vec![b'x'; 100_000];
        let ptr = bytes.as_ptr();
        assert_eq!(super::decode_script(bytes).as_ptr(), ptr);
    }

    /// An Electron window's page from the web and its iframes: `cookie.get` and `cookie.set` are its own window's and
    /// its web frames' (their origin's cookies), and refused to a sandboxed iframe of the web (an opaque origin, `View::origin`
    /// ""), though the main process loaded it as a frame of its own; to an iframe it did not load; to a worker.
    #[test]
    fn an_electron_windows_sandboxed_web_frame_gets_no_cookie_and_sets_none() {
        // (page, frame, web_frame, origin)
        assert!(!super::cookies_refused(true, false, false, "https://page.example"), "the window's page");
        assert!(!super::cookies_refused(true, true, true, "https://other.example"), "a web frame of its own origin");
        assert!(super::cookies_refused(true, true, true, ""), "a sandboxed web frame, without allow-same-origin");
        assert!(super::cookies_refused(true, true, false, ""), "a sandboxed frame not of the web");
        assert!(super::cookies_refused(true, true, false, "https://page.example"), "a frame the main process did not load");
        assert!(super::cookies_refused(false, false, false, "https://page.example"), "a worker of the page");
        assert!(super::cookies_refused(false, true, true, "https://other.example"), "a worker of a web frame");
    }

    /// `no-store` is read as the main process says it, or in the answer's own headers; an answer nobody can read says it too.
    #[test]
    fn an_answer_that_may_not_be_stored_is_known() {
        for no in ["{\"noStore\":true,\"headers\":{}}", "{\"headers\":{\"cache-control\":\"private, No-Store\"}}", "not json"] {
            assert!(super::says_no_store(no), "{no}");
        }
        for yes in ["{\"headers\":{}}", "{\"headers\":{\"cache-control\":\"max-age=60, no-cache\"}}", "{\"status\":200}"] {
            assert!(!super::says_no_store(yes), "{yes}");
        }
    }

    /// An iframe's page of an opaque origin (a sandbox without allow-same-origin, a data: page: `View::origin` "") is
    /// loaded saying so, and never given its address's cookies; a frame of its page's origin, of another, and a top page
    /// are not.
    #[test]
    fn an_opaque_frames_load_says_so_and_its_cookies_are_refused() {
        assert_eq!(super::load_fields(true, "", Some("https://page.example")), r#","frame":true,"crossOrigin":true,"opaque":true"#);
        assert_eq!(super::load_fields(true, "https://page.example", Some("https://page.example")), r#","frame":true,"crossOrigin":false"#);
        assert_eq!(super::load_fields(true, "https://other.example", Some("https://page.example")), r#","frame":true,"crossOrigin":true"#);
        assert_eq!(super::load_fields(false, "https://page.example", None), "");
        assert!(super::opaque_cookies(true, ""));
        assert!(!super::opaque_cookies(true, "https://other.example"));
        assert!(!super::opaque_cookies(true, "null"), "a file's page: no opaque origin");
        assert!(!super::opaque_cookies(false, "https://page.example"));
    }

    /// `CSS.supports` as the page's `@supports` answers it (the bridge's `css.supports`), with no page behind it: a
    /// condition alone or in parentheses, one value of one property, never a condition slipped into a value.
    #[test]
    fn css_supports_is_answered_by_the_compiler_as_supports_is() {
        let asked = |arg: &str| super::host_op("css.supports", arg);
        for (arg, answer) in [
            (r#""(top: anchor(top))""#, "true"),
            (r#""(top: 10px)""#, "true"),
            (r#""display: grid""#, "true"),
            (r#""display: blocky""#, "false"),
            (r#""(display: grid) and (top: anchor(top))""#, "true"),
            (r#""(display: grid) and (margin-top: anchor(top))""#, "false"),
            (r#""selector(:is(a))""#, "true"),
            (r#"{"property":"top","value":"anchor(top)"}"#, "true"),
            (r#"{"property":"margin-top","value":"anchor(top)"}"#, "false"),
            (r#"{"property":"top","value":"10px"}"#, "true"),
            (r#"{"property":"anchor-name","value":"--a"}"#, "true"),
            (r#"{"property":"color","value":"red) or (display: grid"}"#, "false"),
            (r#"{"property":"--anything","value":"anchor(top)"}"#, "true"),
        ] {
            assert_eq!(asked(arg).as_deref(), Some(answer), "{arg}");
        }
        assert_eq!(asked("not json"), None);
        assert_eq!(asked(r#"{"property":"top"}"#), None);
    }

    #[test]
    fn css_refused_says_which_values_a_script_sets_for_nothing() {
        let asked = |arg: &str| super::host_op("css.refused", arg);
        for (arg, answer) in [
            ("left\nNaNpx", "true"),
            ("bottom\ncalc(100% + )", "true"),
            ("left\n1px", "false"),
            ("--x\nNaNpx", "false"),
            ("not-a-property\nNaNpx", "false"),
        ] {
            assert_eq!(asked(arg).as_deref(), Some(answer), "{arg}");
        }
        assert_eq!(asked("left"), None);
    }

    #[test]
    fn simple_texts() {
        assert!(super::simple("12,345 visitors"));
        assert!(!super::simple(" padded"));
        assert!(!super::simple("two  spaces"));
        assert!(!super::simple("line\nbreak"));
    }
}

/// The longest a page's timer waits, as HTML's: a delay is a WebIDL `long`, 2^31−1 ms at most (24.8 days).
pub const MAX_TIMER_DELAY_MS: f64 = 2_147_483_647.0;

/// The time on the page's clock (ms) the page asks to be woken at (`__lily_next`, `__lily_pump`: its timers,
/// animation frames, idle callbacks, scrollend, its iframes' and workers'), as the host keeps it, `now` being its clock:
/// A CSS event's bit in what the bridge says a page hears (`CSS_EVENTS`, 05-events.js).
fn css_kind(kind: &str) -> u32 {
    match kind {
        "animationstart" => 1,
        "animationiteration" => 2,
        "animationend" => 4,
        "animationcancel" => 8,
        "transitionrun" => 16,
        "transitionstart" => 32,
        "transitionend" => 64,
        "transitioncancel" => 128,
        _ => u32::MAX,
    }
}

/// None for nothing asked (or no number); NaN as now; never before 0 nor further than `MAX_TIMER_DELAY_MS` after `now`
/// (+∞, 1e300, `Number.MAX_VALUE` included). The security audit of 2026-11-25, H1: `setTimeout(f, 1e300)` in a page
/// or one of its iframes was a due time no `Duration` holds, and `next_wake` panicked: through `lfh_view_animating`
/// the host's whole process aborted, and FrogLight died too.
pub fn due_time(text: &str, now: f64) -> Option<f64> {
    let due: f64 = text.trim().parse().ok()?;
    let now = if now.is_finite() { now.max(0.0) } else { 0.0 };
    Some(if due.is_nan() { now } else { due.clamp(0.0, now + MAX_TIMER_DELAY_MS) })
}

/// Where a page's listeners may refuse a wheel: on the window or the whole document, or on these nodes.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusers {
    Everywhere,
    On(Vec<usize>),
}

/// Whether `at` is one of the beats `step` milliseconds apart, to a hundredth of a millisecond.
fn on_a_beat(at: f64, step: f64) -> bool {
    step > 0.0 && (at / step - (at / step).round()).abs() * step < 0.01
}

/// The first of the beats `step` milliseconds apart, counted from zero, that comes after `at`.
fn beat_after(at: f64, step: f64) -> Option<f64> {
    (step > 0.0).then(|| ((at / step).floor() + 1.0) * step)
}

/// The instant `ms` milliseconds after `origin` (a time of the page's clock on the system's): a negative or NaN time
/// is `origin`; a time no `Duration` or `Instant` holds is None. Never a panic (`Duration::try_from_secs_f64`,
/// `Instant::checked_add`), whatever a page asked (H1).
pub fn instant_after(origin: Instant, ms: f64) -> Option<Instant> {
    let ms = if ms.is_nan() { 0.0 } else { ms.max(0.0) };
    origin.checked_add(std::time::Duration::try_from_secs_f64(ms / 1000.0).ok()?)
}

/// The marker a script file's script.load answers ("\0lfjsbc:" and its source's hash, lilyframe_jsbridge.h) and its
/// envelope's path, when the site's build made one: the hash is the file's UTF-8 bytes', read in blocks, its BOM aside
/// (as the C# host's File.ReadAllText reads it). None without an envelope or for a UTF-16 file (its text is hashed).
fn bytecode_of_file(root: &str, file: &str) -> Option<(String, String)> {
    use std::io::Read;
    let folder = std::path::Path::new(root).join(".lily").join("bytecode");
    if !folder.is_dir() {
        return None;
    }
    let mut f = std::fs::File::open(&*lilyframe_compiler::site::os_path(file)).ok()?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut first = true;
    loop {
        let n = f.read(&mut buffer).ok()?;
        if n == 0 {
            break;
        }
        let mut bytes = &buffer[..n];
        if first {
            first = false;
            if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
                return None;
            }
            if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                bytes = &bytes[3..];
            }
        }
        for &b in bytes {
            hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    let envelope = folder.join(format!("{hash:016x}.lfjsbc"));
    envelope.is_file().then(|| (format!("\0lfjsbc:{hash:016x}"), envelope.to_string_lossy().into_owned()))
}

/// The bytes the operation just answered is answered with (`fetch.body`), for the host to give the bridge as they are
/// (`lfjs_result_bytes`).
pub fn take_answer_bytes() -> Option<Vec<u8>> {
    HOST.with(|h| h.borrow().as_ref().and_then(|(data, _, _)| data.borrow_mut().answer_bytes.take()))
}

/// The envelopes script.load named in its answer, for the host to give the world by file (`lfjs_load_bytecode_file`)
/// before it hands the answer over.
pub fn take_bytecode_files() -> Vec<String> {
    HOST.with(|h| h.borrow().as_ref().map(|(data, _, _)| std::mem::take(&mut data.borrow_mut().bytecode_files))).unwrap_or_default()
}

/// Whether `LF_VERIFY_SPLICE` is set: the scripts' elements followed from a change's splices checked against their
/// places walked whole (`Scripts::sync_view_rebase`; the walked ones taken).
fn verify_element_places() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LF_VERIFY_SPLICE").is_some())
}
