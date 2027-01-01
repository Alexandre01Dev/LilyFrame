//! A page as it runs: opened, given its input, laid out and drawn at each turn, asked what it says. Every call of the
//! engine (`lilyframe_host`) that touches a page is in this file, and none of it leaves the page's thread.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use lilyframe_host::composing::Composing;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::frames::FrameSite;
use lilyframe_host::froglet::{self, FrogletWorld};
use lilyframe_host::images::ImageStore;
use lilyframe_host::jsbridge::World;
use lilyframe_host::live::{self, Reopen};
use lilyframe_host::record::Record;
use lilyframe_host::scripts::{self, JsWorld};
use lilyframe_host::session::{self, LiveScripts, WHEEL_PIXELS};
use lilyframe_host::view::{CursorShape, View, ViewOptions};
use lilyframe_host::{Pointer, PointerKind, external, files, grants, keys};

use crate::bound::{Again, Stays, UNANSWERED, Word, answer_to};
use crate::describe::{Description, Stamp};
use crate::guest::{Guest, Hearing, Known, Tells, numbered};
use crate::host::{Clip, Drawer};
use crate::library::{self, Folder};
use crate::logic::{self, Place, Program, Side};
use crate::own::{self, Built, Kind, Own, Problem};
use crate::paint::Painter;
use crate::picture;
use crate::said::Line;
use crate::script::Script;
use crate::turns;
use crate::view::{
    Command, Event, EventKind, GRANT_CLIPBOARD_WRITE, GRANT_NATIVE_LOGIC, GRANT_NETWORK, GRANT_STORAGE, Much, Options, PointerAt,
    Shared, Source,
};
use crate::watch::{self, Edited, Which};
use crate::web::{self, Said, Site, Turned};

/// Pictures drawn after something happened to a page, whatever it says: what shows one frame late is then shown.
const SETTLE: u8 = 2;
/// How long the scripts of one turn may run in all (a call of theirs may run 250 ms, and a turn makes several): past it,
/// the calls left are refused until the next turn.
const SCRIPT_TURN: Duration = Duration::from_millis(1500);
/// The same while a page opens, all its iframes with it.
const SCRIPT_OPENING: Duration = Duration::from_secs(5);
/// Of several pages asked for since the last turn, another is not opened in this one past that time.
const LOADS_TURN: Duration = Duration::from_millis(500);
/// How often a page is asked for what it says in one turn: each time 4096 values it wrote, or 8 MB.
const MOST_TAKES: u32 = 16;
/// The iframes of a page that may run scripts at once: each has a memory of its own.
const MAX_WORLDS: usize = 64;
/// A page may go to another of its site by itself this many times in `NAVIGATION_TIME`.
const NAVIGATIONS: usize = 10;
const NAVIGATION_TIME: Duration = Duration::from_secs(10);
/// How often a hidden page runs its timers.
const HIDDEN_TURN: Duration = Duration::from_secs(1);
/// How far the pointer may go between a press and its release for a click.
const CLICK: f32 = 5.0;

const LIMITS_JS: &str = include_str!("js/limits.js");
/// (A function of what a page of the web speaks through: `web.js`.)
const MESSAGES_JS: &str = include_str!("js/messages.js");
/// For the pages of the web too (`web::answer`).
pub const MEND_JS: &str = include_str!("js/mend.js");

/// When a page wants its next turn, apart from what the application asks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Next {
    Now,
    At(Instant),
    Never,
}

impl Next {
    pub fn wait(self, now: Instant) -> Option<Duration> {
        match self {
            Next::Now => Some(Duration::ZERO),
            Next::At(t) => Some(t.saturating_duration_since(now)),
            Next::Never => None,
        }
    }
}

// ---- What every page of the process shares. ----

thread_local! {
    /// The clipboard of the page that runs, for the scripts' `navigator.clipboard` (a plain function, without a context).
    static CLIP: RefCell<Option<Rc<Clip>>> = const { RefCell::new(None) };
}

fn clipboard_op(op: &str, arg: &str) -> Option<Option<String>> {
    let clip = CLIP.with(|c| c.borrow().clone())?;
    match op {
        "clipboard.read" => Some(Some(clip.read().unwrap_or_default())),
        "clipboard.write" => {
            clip.write(arg);
            Some(None)
        }
        _ => None,
    }
}

/// A worker's thread has news for its page.
unsafe extern "C" fn worker_news(_: *mut std::ffi::c_void) {
    scripts::note_worker_news();
    crate::view::wake_all();
}

/// Once for the process, before its first page.
fn start_engine() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        crate::glyphs::install();
        lilyframe_host::pty::set_wake(crate::view::wake_all);
    });
}

// ---- The scripts' world, watched. ----

/// The time the scripts of a page (its iframes' too) took in this turn.
#[derive(Default)]
struct Clock {
    used: Cell<Duration>,
    opening: Cell<bool>,
    cut: Cell<bool>,
    /// The view is being destroyed.
    ending: Arc<AtomicBool>,
}

impl Clock {
    fn spent(&self) -> bool {
        self.used.get() > if self.opening.get() { SCRIPT_OPENING } else { SCRIPT_TURN }
    }
}

struct Watched {
    world: Box<dyn JsWorld>,
    clock: Rc<Clock>,
    /// The view's, counted by its holders: it, and its iframes' worlds.
    alive: Rc<()>,
    /// Whether it is an iframe's.
    frame: bool,
}

impl Watched {
    fn timed<R: Default>(&mut self, run: impl FnOnce(&mut dyn JsWorld) -> Result<R, String>) -> Result<R, String> {
        if self.clock.ending.load(Ordering::Relaxed) {
            // (No error: the engine writes those of a page's scripts on stderr, and this is none of theirs.)
            return Ok(R::default());
        }
        if self.clock.spent() {
            self.clock.cut.set(true);
            return Err("the page's scripts took too long: they are cut until its next turn".into());
        }
        let start = Instant::now();
        let answer = run(self.world.as_mut());
        self.clock.used.set(self.clock.used.get() + start.elapsed());
        answer
    }
}

impl JsWorld for Watched {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        let answer = self.timed(|w| w.call(name, arg));
        if self.frame && name == "__lily_load" && answer.is_ok() {
            // (An iframe's page gets no preload from the host.)
            for ours in [LIMITS_JS, MEND_JS] {
                let _ = self.world.eval(ours, "lilyframe-embed");
            }
        }
        answer
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        self.timed(|w| w.run_jobs())
    }

    fn eval(&mut self, code: &str, filename: &str) -> Result<(), String> {
        self.timed(|w| w.eval(code, filename))
    }

    fn load_bytecode(&mut self, envelope: &[u8]) -> bool {
        self.world.load_bytecode(envelope)
    }

    fn loads_bytecode_files(&self) -> bool {
        self.world.loads_bytecode_files()
    }

    fn set_budget(&mut self, ms: u32) {
        self.world.set_budget(ms);
    }

    fn trim(&mut self) {
        self.world.trim();
    }

    fn runs_host_scripts(&self) -> bool {
        self.world.runs_host_scripts()
    }

    fn can_defer_resize_layout(&self) -> bool {
        self.world.can_defer_resize_layout()
    }

    fn pending(&self) -> bool {
        self.world.pending()
    }

    fn take_records(&mut self) -> Option<Vec<Record>> {
        self.world.take_records()
    }

    fn asker(&self) -> Option<lilyframe_host::held::Asker> {
        self.world.asker()
    }

    /// The pages of its iframes in this same world, watched as an iframe's world is: their time is this view's, and they
    /// count among its worlds.
    fn pages(&self) -> Option<lilyframe_host::family::Pages> {
        let (pages, clock, alive) = (self.world.pages()?, self.clock.clone(), self.alive.clone());
        Some(Rc::new(move |realm| {
            if Rc::strong_count(&alive) > MAX_WORLDS {
                return None;
            }
            let world = pages(realm)?;
            world.set_wake(worker_news);
            Some(Box::new(Watched { world, clock: clock.clone(), alive: alive.clone(), frame: true }) as Box<dyn JsWorld>)
        }))
    }

    fn page_number(&self) -> Option<i32> {
        self.world.page_number()
    }

    fn answers(&mut self, page: &Rc<lilyframe_host::family::Answers>) {
        self.world.answers(page);
    }

    fn take_scroll_axes(&mut self) -> Vec<(i32, bool, f64)> {
        self.world.take_scroll_axes()
    }
}

// ---- A page whose logic is Froglet, not JavaScript. ----

/// Its world: its library or its bytecode (`.lily/froglet`), and what it says, for the application.
struct Logic {
    world: FrogletWorld,
    _place: Place,
}

impl Logic {
    /// The page's logic, when it has one: Err says why it does not run.
    fn of(
        dom: &scripts::Dom,
        root: &str,
        granted: bool,
        description: Option<&Description>,
        side: &Rc<Side>,
    ) -> Option<Result<Logic, String>> {
        let script = match froglet::script_of(&dom.document) {
            Ok(found) => found?,
            Err(why) => return Some(Err(why)),
        };
        if !granted {
            return Some(Err("it is native code, and the view does not have LFE_GRANT_NATIVE_LOGIC".to_owned()));
        }
        let root = Path::new(root);
        let native = || froglet::locate(root, &script).map(|path| Program::Native(path, script.prefix.clone()));
        let bytecode = || froglet::locate_bytecode(root, &script).map(Program::Bytecode);
        let program = match description.filter(|d| d.prefix == script.prefix) {
            // (A library left there by an older build is not the page's: the description does not name it.)
            Some(d) if d.native.is_some() => native(),
            Some(_) => bytecode(),
            None => native().or_else(|why| bytecode().map_err(|_| why)),
        };
        let opened = program.and_then(|p| logic::world(&p, side));
        Some(opened.map(|(world, place)| Logic { world, _place: place }))
    }
}

impl JsWorld for Logic {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        self.world.call(name, arg)
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        self.world.run_jobs()
    }

    fn load_bytecode(&mut self, envelope: &[u8]) -> bool {
        self.world.load_bytecode(envelope)
    }

    fn set_budget(&mut self, ms: u32) {
        self.world.set_budget(ms);
    }

    fn runs_host_scripts(&self) -> bool {
        self.world.runs_host_scripts()
    }

    fn can_defer_resize_layout(&self) -> bool {
        self.world.can_defer_resize_layout()
    }

    fn pending(&self) -> bool {
        self.world.pending()
    }

    fn take_records(&mut self) -> Option<Vec<Record>> {
        self.world.take_records()
    }

    fn take_scroll_axes(&mut self) -> Vec<(i32, bool, f64)> {
        self.world.take_scroll_axes()
    }
}

/// The application's message as such a page takes it, a channel and a payload: `{"channel": …, "payload": …}` on that
/// channel, any other JSON as the payload of the channel "message".
fn to_logic(json: &str) -> (String, String) {
    use lilyframe_host::json::{Json, parse_limited};
    let value = parse_limited(json, 128);
    let text = |name: &str| value.as_ref().and_then(|v| v.get(name)).and_then(Json::str);
    match (text("channel"), text("payload")) {
        // (The channels of the page's bridge are the library's own.)
        (Some(channel), Some(payload)) if !channel.starts_with("lf:") => (channel.to_owned(), payload.to_owned()),
        _ => ("message".to_owned(), json.to_owned()),
    }
}

// ---- The page. ----

/// Its parts in the order they go: the view (its iframes' worlds with it) before the page's own world.
struct Page {
    view: View,
    live: LiveScripts,
    reopen: Option<Reopen>,
    host: Drawer,
    list: DrawList,
    clock: Rc<Clock>,
    root: String,
    _folder: Option<Folder>,
    /// The page's console lines told so far.
    console: usize,
    scripted: bool,
    /// Its logic is Froglet.
    logic: bool,
    /// What it says to the application.
    side: Rc<Side>,
    /// Its folder in the site, where its links start from.
    directory: String,
}

/// A page to open: a file of a site.
struct Opening {
    root: PathBuf,
    page: String,
    /// The folder, when it is the library's own: the page was given as text.
    kept: Option<Folder>,
    /// It is the application's own page: its logic runs.
    trusted: bool,
    description: Option<Arc<Description>>,
}

impl Page {
    fn open(
        what: Opening,
        options: &Options,
        (width, height): (f64, f64),
        scale: f32,
        clip: Rc<Clip>,
        side: Rc<Side>,
        ending: &Arc<AtomicBool>,
    ) -> Result<(Page, Option<String>), String> {
        let Opening { root: folder, page, kept: own, trusted, description } = what;
        let full = std::fs::canonicalize(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let full = full.to_str().ok_or("the folder's name is not Unicode")?;
        let full = full.strip_prefix(r"\\?\").unwrap_or(full);
        // (The root stays in the system's own form, `site_root`'s has `\\` for every separator.)
        files::site_root(full).ok_or_else(|| format!("{full} cannot be a site: a folder below a drive's root"))?;
        let root = full.to_owned();
        if !files::page_of_site(&root, &page) {
            return Err(format!("{page} is not a page of {root}"));
        }
        // (Said here: the engine would name the file with `\\` for every separator.)
        if ![page.as_str(), page.split(['?', '#']).next().unwrap_or_default()].iter().any(|p| Path::new(&root).join(p).is_file())
        {
            return Err(format!("{} is not there", Path::new(&root).join(&page).display()));
        }
        let (lines, json) = capabilities(options, &root, own.is_some());
        let (own_grants, lines) = grants::declared(&lines)?;
        let bridge = if options.scripts { library::bridge() } else { Err("this view runs no scripts".into()) };
        let mut behavior = lilyframe_host::scroll::ScrollBehavior::chromium();
        // (A notch is 100 pixels whatever the system's own setting: `Command::Wheel` in pixels is counted in notches.)
        behavior.lines_per_notch = Some(3);
        let view_options = ViewOptions { zoom_enabled: false, behavior, ..ViewOptions::default() };
        let mut opened = lilyframe_host::open_site(&root, &page, width, height, Some(view_options))?;
        let mut images = ImageStore::new(std::mem::take(&mut opened.images));
        images.set_site(opened.site.clone());
        images.set_root(Some(&root));
        let mut view = opened.view;
        let file = page.split(['?', '#']).next().unwrap_or(&page);
        let directory = Path::new(&root).join(file).parent().map_or_else(|| root.clone(), |p| p.to_string_lossy().into_owned());
        view.frame_site = Some(FrameSite { root: root.clone(), directory: directory.clone() });

        let dom = opened.dom.take();
        let clock = Rc::new(Clock { ending: ending.clone(), ..Clock::default() });
        let mut world: Option<Box<dyn JsWorld>> = None;
        let mut why_none = None;
        let granted = trusted || options.grants & GRANT_NATIVE_LOGIC != 0;
        let logic = dom
            .as_ref()
            .filter(|_| options.scripts)
            .and_then(|dom| Logic::of(dom, &root, granted, description.as_deref(), &side));
        let logical = matches!(logic, Some(Ok(_)));
        match bridge {
            _ if logic.is_some() => match logic.expect("its logic") {
                Ok(logic) => world = Some(Box::new(logic)),
                // (A page `frog embed` built is nothing without it.)
                Err(why) if description.is_some() => return Err(format!("{page}: {NOT_RUN}: {why}")),
                Err(why) => why_none = Some(format!("the page's Froglet logic does not run: {why}")),
            },
            // (Every page has a world, scripts of its own or not: its links and the application's messages go through it.)
            Ok(api) => {
                if let Some(w) = World::open(api, &json, Some(clipboard_op)) {
                    w.set_wake(worker_news);
                    let (hub, frames, frames_clock) = (w.port_hub(), grants::frame_lines(&lines), clock.clone());
                    let alive = Rc::new(());
                    let counted = alive.clone();
                    view.worlds = Some(Rc::new(move || {
                        if Rc::strong_count(&alive) > MAX_WORLDS {
                            return None;
                        }
                        let world = World::open_in(api, &frames, Some(clipboard_op), hub)?;
                        world.set_wake(worker_news);
                        Some(Box::new(Watched { world: Box::new(world), clock: frames_clock.clone(), alive: alive.clone(), frame: true })
                            as Box<dyn JsWorld>)
                    }));
                    world = Some(Box::new(Watched { world: Box::new(w), clock: clock.clone(), alive: counted, frame: false }));
                } else {
                    why_none = Some("the page's scripts do not run: no world could be made for them on this thread".to_owned());
                }
            }
            Err(why) => {
                let scripts = !opened.scripts.is_empty() || dom.as_ref().is_some_and(scripts::Dom::has_scripts);
                if options.scripts && scripts {
                    why_none = Some(format!("the page's scripts do not run: {why}"));
                }
            }
        }
        let scripted = world.is_some();
        let reopen = if scripted { None } else { dom.as_ref().map(|d| Reopen::new(&root, &page, d)) };
        let live = LiveScripts::new(world, dom, std::mem::take(&mut opened.scripts), opened.live.take(), own_grants)
            .with_preload("lilyframe-embed", format!("{LIMITS_JS}\n({MESSAGES_JS})();\n{MEND_JS}"));
        let host = Drawer::new(images, scale, clip);
        let page = Page {
            view,
            live,
            reopen,
            host,
            list: DrawList::new(),
            clock,
            root,
            _folder: own,
            console: 0,
            scripted,
            logic: logical,
            side,
            directory,
        };
        Ok((page, why_none))
    }

    /// The scripts' turn, then the page laid out and its list made, for a view of `size` CSS pixels.
    fn frame(&mut self, size: (u32, u32), scale: f32) -> Result<(), String> {
        let bounds = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
        self.live.before_frame(&mut self.view, (f64::from(bounds.w), f64::from(bounds.h)));
        if let Some(r) = &mut self.reopen {
            r.frame(&mut self.view);
        }
        self.host.scale = scale;
        self.host.begin_frame();
        self.list.clear();
        self.view.frame(&mut self.host, &mut self.list, bounds, scale).map_err(|e| e.0)
    }

    /// The frame is drawn: what it does not need any more goes.
    fn end_frame(&mut self) {
        let view = &mut self.view;
        self.host.end_frame(|host| drop(view.release_undrawn_shadows(host)));
    }

    /// Whether the page moves on its own, or waits for something that comes without a word (a picture being decoded).
    fn moves(&self) -> bool {
        self.view.animating() || self.view.media_loading() || self.host.images.moving() || self.live.io_pending()
    }

    /// The address of the link at a place, when no script of the page takes its clicks.
    fn link_at(&self, (x, y): (f32, f32)) -> Option<String> {
        let mut at = self.view.node_at(x, y);
        for _ in 0..self.view.page.nodes.len() {
            let node = &self.view.page.nodes[at?];
            if let Some(href) = &node.href {
                return Some(self.address(href));
            }
            at = node.parent;
        }
        None
    }

    /// A link's address, whole: the web's as it is, a page's of the site from this one's folder.
    fn address(&self, href: &str) -> String {
        let (path, rest) = href.find(['?', '#']).map_or((href, ""), |i| href.split_at(i));
        if path.is_empty() || path.contains(':') || path.starts_with("//") {
            return href.to_owned();
        }
        let mut parts: Vec<&str> = if path.starts_with('/') { Vec::new() } else { self.directory.split(['/', '\\']).collect() };
        if path.starts_with('/') {
            parts.extend(self.root.split(['/', '\\']));
        }
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => drop(parts.pop()),
                name => parts.push(name),
            }
        }
        live::page_href(&parts.join("/"), rest)
    }

    fn end(self) {
        let Page { mut view, live, mut host, .. } = self;
        view.release(&mut host);
        drop(view);
        drop(live);
    }
}

/// What the page of the site `root` is granted: the engine's manifest lines (for the host's own checks and the iframes),
/// and the same as the scripts' library takes it, in JSON (a storage folder has no other form).
fn capabilities(options: &Options, root: &str, own: bool) -> (String, String) {
    use lilyframe_host::json::quote;
    let (net, write) = (options.grants & GRANT_NETWORK != 0, options.grants & GRANT_CLIPBOARD_WRITE != 0);
    // (A page given as text has no place of its own to find again.)
    let folder = if options.grants & GRANT_STORAGE != 0 && !own { library::storage_of(root) } else { None };
    let storage = match folder {
        Some(folder) => format!("{{\"dir\":{}}}", quote(&folder.to_string_lossy())),
        None => "{\"memory\":true}".to_owned(),
    };
    let lines =
        format!("capability net {}\n{}", if net { "*" } else { "off" }, if write { "capability clipboard-write\n" } else { "" });
    let json = format!("{{\"net\":{},\"clipboard-write\":{write},\"storage\":{storage}}}", if net { "\"*\"" } else { "false" });
    (lines, json)
}

/// `view.cursor`'s keywords, as CSS names them (lilyframe-compiler's CURSOR_NAMES).
const CURSORS: [&str; 36] = [
    "auto",
    "default",
    "none",
    "context-menu",
    "help",
    "pointer",
    "progress",
    "wait",
    "cell",
    "crosshair",
    "text",
    "vertical-text",
    "alias",
    "copy",
    "move",
    "no-drop",
    "not-allowed",
    "grab",
    "grabbing",
    "all-scroll",
    "col-resize",
    "row-resize",
    "n-resize",
    "e-resize",
    "s-resize",
    "w-resize",
    "ne-resize",
    "nw-resize",
    "se-resize",
    "sw-resize",
    "ew-resize",
    "ns-resize",
    "nesw-resize",
    "nwse-resize",
    "zoom-in",
    "zoom-out",
];

/// Why a call has no answer, and what is said of a message.
const NOBODY: &str = "no page is there to answer";
/// What a page `frog embed` built is without its program, said after its name and before why.
const NOT_RUN: &str = "its Froglet program does not run";
const NOBODY_THERE: &str = "messages to the page are lost: no page is there";

/// What waits for the page's scripts.
enum Post {
    /// The application's own message (`lfe_view_post`).
    Message(String),
    /// Values, calls, answers, styles: a channel and its payload, for the page's bridge.
    Bound(&'static str, String),
}

impl Post {
    fn set(name: &str, value: &str) -> Post {
        Post::Bound("lf:set", format!("[{},{value}]", crate::json::quote(name)))
    }

    /// The number of the call it is.
    fn call(&self) -> Option<u32> {
        if let Post::Bound("lf:call", payload) = self { crate::guest::numbered(payload) } else { None }
    }

    /// Whether it gives the value that `said`, a line of the page's, tells of.
    fn sets_again(&self, said: &str) -> bool {
        let name = |payload: &str| crate::json::items(payload).and_then(|i| i.first().and_then(|n| crate::json::string(n)));
        matches!(self, Post::Bound("lf:set", payload) if name(payload) == name(said))
    }
}

/// A build under way.
struct Building {
    told: own::Asked,
    own: Arc<Own>,
    epoch: u64,
    /// Its files were saved: the page there goes on meanwhile, and this one comes, or is loaded again, when the build is good.
    again: bool,
    /// The files of its folder as they were before, for a page that did not come yet.
    before: Vec<Stamp>,
}

/// What runs a view's pages, on one thread: the page there is (or a script, or a page of the web), and what outlives it.
pub struct Runner {
    id: u64,
    options: Options,
    page: Option<Page>,
    painter: Painter,
    clip: Rc<Clip>,
    width: u32,
    height: u32,
    scale: f32,
    dark: bool,
    visible: bool,
    focused: bool,
    settle: u8,
    next: Next,
    last_turn: Instant,
    posts: VecDeque<Post>,
    /// The last page load taken up here.
    epoch: u64,
    /// The files of the application's own page that is there, and its load.
    own: Option<(Arc<Own>, u64)>,
    /// Those of the one asked for last, which did not come: under development, it does once they are mended.
    wanted: Option<(Arc<Own>, u64)>,
    /// The files of `own`, or of `wanted`, were saved since they were read.
    stale: bool,
    mend: bool,
    /// The load that opened the page of ours that is there; 0: none is.
    there: u64,
    /// The page asked for last does not come: the one there goes on, once the application is told.
    stay: bool,
    /// The pages begun here, and the number of the one there (`Bound::speaker`).
    pages: u64,
    speaker: u64,
    /// A script, in the place of a page.
    script: Option<Script>,
    /// Pages of the web, in the place of a page, and what the application shares with the one there.
    site: Option<Site>,
    guest: Guest,
    /// The page load the next document of the web is of.
    coming: u64,
    /// The application was told an address: it is told when that is no more whose page is there.
    addressed: bool,
    building: Option<Building>,
    /// A build that has ended, until its turn comes.
    built: Option<Built>,
    ending: Arc<AtomicBool>,
    navigations: VecDeque<Instant>,
    /// When the user last pressed something in this page, and whether that gesture was still good at its last turn.
    gesture: Option<Instant>,
    gesture_left: bool,
    /// The modifier keys the page was told are down, and what each other key down typed.
    held: Vec<i32>,
    typed: HashMap<i32, char>,
    /// The page took a key whose character comes apart (`lfe_view_text`): that one is not typed.
    swallow: bool,
    /// Where the button went down, and the link there, in a page without scripts.
    pressed: Option<((f32, f32), String)>,
    clicked: Option<String>,
    /// A picture was drawn in this turn; the page moves on its own; the application was told so.
    drawn: bool,
    moving: bool,
    told_moving: bool,
    /// Why the page asked for last did not come.
    absent: Option<String>,
    title: String,
    cursor: &'static str,
    caret: Option<[f32; 4]>,
    told: Vec<Event>,
}

impl Runner {
    pub fn new(shared: &Shared) -> Runner {
        let o = shared.options.clone();
        Runner {
            id: shared.id,
            page: None,
            painter: painter(&o),
            clip: Rc::default(),
            width: o.width,
            height: o.height,
            scale: o.scale,
            dark: o.dark,
            visible: true,
            focused: true,
            settle: 0,
            next: Next::Never,
            last_turn: Instant::now(),
            posts: VecDeque::new(),
            epoch: 0,
            own: None,
            wanted: None,
            stale: false,
            mend: false,
            there: 0,
            stay: false,
            pages: 0,
            speaker: 0,
            coming: 0,
            script: None,
            site: None,
            guest: Guest::default(),
            addressed: false,
            building: None,
            built: None,
            ending: shared.ending.clone(),
            navigations: VecDeque::new(),
            gesture: None,
            gesture_left: false,
            held: Vec::new(),
            typed: HashMap::new(),
            swallow: false,
            pressed: None,
            clicked: None,
            drawn: false,
            moving: false,
            told_moving: false,
            absent: None,
            title: String::new(),
            cursor: "default",
            caret: None,
            told: Vec::new(),
            options: o,
        }
    }

    /// The page and what it holds, let go on its own thread.
    pub fn end(mut self: Box<Self>) {
        watch::end(self.id);
        self.end_site();
        self.script = None;
        // (Its scripts run no more, and nothing is laid out: it needs no turn, whatever another view's page is doing.)
        if let Some(page) = self.page.take() {
            page.end();
        }
    }

    /// The process of a page of the web is ended, from any thread: nothing else of a runner may be touched from another.
    pub fn end_site(&mut self) {
        self.site = None;
    }

    /// Runs `f` with the engine's process-wide state set for this view, in its turn: no other runs.
    fn running<R>(&mut self, turn: turns::Turn, f: impl FnOnce(&mut Runner) -> R) -> R {
        start_engine();
        lilyframe_host::set_screen_scale(f64::from(self.scale));
        lilyframe_host::set_color_scheme(Some(self.dark));
        // (The scripts' library is loaded with the first page: a script or a page of the web does without it here.)
        lilyframe_host::set_scripting(self.options.scripts && library::bridge().is_ok());
        live::set_window_canvas(if self.options.transparent { 0 } else { 0xFFFF_FFFF });
        if turn.others_ran {
            // Another page ran since: the user's gesture there is nothing to this one, nor this one's to it.
            scripts::take_user_activation();
            scripts::take_paste_gesture();
            if self.gesture_left && self.gesture.is_some_and(|at| at.elapsed() < Duration::from_secs(5)) {
                scripts::note_user_activation();
            }
        }
        let before = CLIP.with(|c| c.replace(Some(self.clip.clone())));
        let answer = f(self);
        CLIP.with(|c| *c.borrow_mut() = before);
        self.gesture_left = scripts::user_activation_fresh();
        answer
    }

    /// One turn, when there is something to do. `patience`: how long to wait for the other views' pages (None: as long as
    /// it takes); past it, everything waits for the next call.
    pub fn turn(&mut self, shared: &Shared, patience: Option<Duration>) -> Next {
        // (First: what comes while this turn looks, a file saved or a worker's message, is news for the next one.)
        let told = shared.look();
        if self.built.is_none()
            && let Some(b) = &self.building
        {
            self.built = match b.told.ended() {
                Ok(built) => Some(built),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(Vec::new())),
            };
        }
        // (What was asked after a page that is being built waits for it.)
        let waits = self.waits() && self.built.is_none();
        let (asked, a_page) = shared.asks(waits, self.script.is_some() || self.site.is_some());
        let due = match self.next {
            Next::Now => true,
            Next::At(t) => t <= Instant::now(),
            Next::Never => false,
        };
        let news = told && self.site.is_some() || self.page.as_ref().is_some_and(|p| p.live.io_pending());
        if !asked && !due && !news && self.built.is_none() {
            return self.next;
        }
        // A script needs nothing of the engine, nor does a page of the web: they run beside the pages.
        let page_built = self.built.is_some() && self.building.as_ref().is_some_and(|b| b.own.kind != Kind::Script);
        if self.page.is_none() && !page_built && !a_page {
            self.run(shared, waits, true);
            return self.next;
        }
        match turns::take(self.id, patience) {
            Some(turn) => self.running(turn, |r| r.run(shared, waits, false)),
            None => self.next = Next::Now,
        }
        self.next
    }

    /// Whether what is asked waits for a page being built.
    fn waits(&self) -> bool {
        self.building.as_ref().is_some_and(|b| !b.again)
    }

    fn size(&self) -> (u32, u32) {
        pixels(self.width, self.height, self.scale)
    }

    /// `alone`: without the engine, for a script or a page of the web.
    fn run(&mut self, shared: &Shared, waits: bool, alone: bool) {
        let now = Instant::now();
        let (mut commands, edited) = shared.take_commands(waits, alone);
        let asked = !commands.is_empty();
        if let Some(p) = &self.page {
            p.clock.used.set(Duration::ZERO);
        }
        // (What the last turn had no time for comes first.)
        self.deliver(shared);
        let (mut answered, mut loads) = (0, 0);
        let mut failed = None;
        if let Some(built) = self.built.take()
            && let Some(building) = self.building.take()
        {
            let (first, epoch) = (!building.again, building.epoch);
            let answer = self.built(shared, building, built);
            if first {
                answered += 1;
                failed = answer.err();
                if failed.is_some() {
                    self.does_not_come(shared, epoch);
                }
            }
        }
        self.mends(shared, edited);
        // (A page loaded again has its values back before it is drawn.)
        self.deliver(shared);
        while let Some(command) = commands.pop_front() {
            if loads > 0 && now.elapsed() > LOADS_TURN && matches!(command, Command::Load { .. }) {
                // (Each page asked for is opened, for the next one may not come: not all of them in one turn.)
                commands.push_front(command);
                shared.give_back(std::mem::take(&mut commands), false);
                break;
            }
            if let Command::Load { source, epoch } = command {
                loads += 1;
                // (What the page there was asked before is done, and what it says is heard.)
                self.listen(shared);
                // (A page of the web that has not come yet: this load is waited for in its place, and that one does not come.)
                answered += u64::from(self.site.as_mut().is_some_and(Site::leaves));
                self.coming = shared.state().bound.there.as_ref().map_or(self.coming, |there| there.epoch);
                self.takes_up(shared, epoch);
                failed = None;
                let answer = match source {
                    // (Its answer comes with its first picture.)
                    Source::Web(address) => match self.visit(shared, &address, epoch) {
                        Ok(()) => continue,
                        Err(why) => Err(why),
                    },
                    source => match self.asked(shared, source, epoch) {
                        Some(answer) => answer,
                        None => {
                            shared.give_back(std::mem::take(&mut commands), true);
                            break;
                        }
                    },
                };
                answered += 1;
                failed = answer.err();
                if let Some(why) = &failed {
                    self.failed(epoch, why.clone());
                    self.does_not_come(shared, epoch);
                }
                continue;
            }
            if let Command::Step { by, load } = command {
                self.wants_no_more();
                failed = None;
                match self.site.as_mut().and_then(|site| site.step(by)) {
                    // (As for a load: one that had no answer yet is waited for by this one.)
                    Some((address, waited)) => {
                        answered += u64::from(waited);
                        self.guest.asks(load, &address);
                    }
                    // (There was somewhere to go when it was asked: the page there went elsewhere since.)
                    None => {
                        let why = "there is no page to go to any more".to_owned();
                        self.failed(load, why.clone());
                        (answered, failed) = (answered + 1, Some(why));
                    }
                }
                continue;
            }
            if self.site.is_some() {
                self.apply_to_site(shared, command);
                continue;
            }
            let leaves = || commands.iter().any(|c| matches!(c, Command::Load { .. }));
            if self.page.as_ref().is_some_and(|p| p.clock.spent()) && !leaves() {
                // The page's scripts had their time: what is left waits for its next turn, in order. (Not when another page is
                // asked for: that one is not kept waiting, and what is said to this one is for if it stays.)
                commands.push_front(command);
                shared.give_back(std::mem::take(&mut commands), false);
                break;
            }
            if let Command::Tell(_, "lf:run", payload) = &command {
                // (A script is for a page of the web: the one it was for is gone.)
                if let Some(number) = crate::guest::numbered(payload) {
                    shared.state().answered(number, Err(UNANSWERED.to_owned()));
                }
                continue;
            }
            self.apply(command);
            self.deliver(shared);
        }
        if asked || answered > 0 {
            self.settle = SETTLE;
        }
        let (mut picture, mut ended, mut hearing) = (None, None, Hearing::new());
        // (What the page said before it is replaced is heard.)
        self.hear_guest(shared, &mut hearing);
        if let Some(site) = &mut self.site {
            let Turned { picture: shown, said, answered: answer, ended: why, .. } = site.turn();
            said.into_iter().for_each(|said| self.hear_site(shared, said));
            if why.is_some() {
                self.guest.ended(shared);
            }
            if let Some(answer) = answer {
                answered += 1;
                failed = answer.err();
            }
            self.drawn = shown.is_some();
            (picture, ended) = (shown, why);
            self.speak_to_guest(shared);
        } else if self.visible || now.duration_since(self.last_turn) >= HIDDEN_TURN || answered > 0 {
            self.last_turn = now;
            self.draw(shared);
        }
        self.listen(shared);
        self.plan();
        if std::mem::take(&mut self.drawn) || self.told_moving && !self.moving {
            self.told.push(Event::value(EventKind::Frame, i32::from(self.moving)));
            self.told_moving = self.moving;
        }
        let nothing_there = self.page.is_none() && self.script.is_none();
        if nothing_there && self.site.is_none() && self.epoch != 0 && !self.waits() {
            // (Before the first page, what is said waits for it. A value and a style are known, for the page once it is mended.)
            self.are_lost(NOBODY_THERE);
            shared.abandon(self.epoch + 1, None, &self.nobody());
        }
        let mut s = shared.state();
        // (Under the lock its events are told by: whoever has one has the other.)
        if let Some(picture) = picture {
            web::count(&mut s.gallery, picture);
        }
        for event in self.told.drain(..) {
            // (A message of a page of ours: once another is asked for, it would pass for that one's.)
            if event.kind == EventKind::Message && event.load != self.there {
                continue;
            }
            let held = if event.kind == EventKind::Message {
                s.bound.holds(event.load, Word::Told(event))
            } else {
                Some(Word::Told(event))
            };
            if let Some(Word::Told(event)) = held {
                s.tell(event);
            }
        }
        // (Now that the application is told that the page it asked for does not come: what follows is of the one there.)
        let stays = std::mem::take(&mut self.stay) && s.bound.epoch == self.epoch && !self.waits();
        let stays = stays.then(|| {
            let mut stays = s.bound.stays(if self.site.is_some() { self.coming } else { self.there });
            for (name, json) in stays.values.drain(..) {
                s.tell(Event::text(EventKind::Value, format!("{name}={json}")));
            }
            if stays.lost {
                let said = "some of what the page said while another was asked for is lost: there was too much of it, or it was loaded again";
                s.tell(Event { value: 2, ..Event::text(EventKind::Console, said) });
            }
            stays
        });
        if answered > 0 {
            s.progress.answered += answered;
            s.failed = failed;
        }
        if ended.is_some() {
            s.failed = ended;
        }
        // (The page that is left has nothing to do with what is said to the one that is built.)
        let waits = if self.waits() { Much::default() } else { self.guest.waits() };
        s.keeps(Much { count: self.posts.len() + waits.count, ..waits });
        s.progress.idle = self.settle == 0
            && self.site.as_ref().is_none_or(Site::is_idle)
            && self.guest.is_idle()
            && (self.posts.is_empty() || nothing_there)
            && self.building.is_none()
            && stays.is_none()
            && !matches!(self.next, Next::Now)
            && {
                // (A timer about to fire may change the page; a caret's next blink is as far as half a second.)
                !matches!(self.next, Next::At(t) if t.saturating_duration_since(Instant::now()) < Duration::from_millis(30))
            };
        if s.asked() && !self.waits() {
            self.next = Next::Now;
        } else if !s.asked() && !self.waits() {
            s.bound.ways = self.site.as_ref().map(Site::ways).unwrap_or_default();
        }
        drop(s);
        if let Some(stays) = stays {
            self.goes_on(shared, stays);
        }
        // (Now that the application is told whose page it is: before, it would take one page's words for another's.)
        if self.hear_guest(shared, &mut hearing) {
            self.speak_to_guest(shared);
            shared.state().progress.idle = false;
            self.next = Next::Now;
        }
    }

    // ---- Which page. ----

    /// The application asks for a page. None: it is being built.
    fn asked(&mut self, shared: &Shared, source: Source, epoch: u64) -> Option<Result<(), String>> {
        let what = match source {
            Source::Folder { folder, page } => {
                Opening { root: folder.into(), page, kept: None, trusted: false, description: None }
            }
            Source::Html(html) => {
                let kept = Folder::new(self.id).and_then(|f| std::fs::write(f.path().join("index.html"), html).map(|()| f));
                match kept {
                    Ok(kept) => Opening {
                        root: kept.path().to_owned(),
                        page: "index.html".to_owned(),
                        kept: Some(kept),
                        trusted: false,
                        description: None,
                    },
                    Err(e) => return Some(Err(format!("the page's text could not be kept for the engine: {e}"))),
                }
            }
            Source::Web(address) => return Some(self.visit(shared, &address, epoch)),
            Source::Own(own) => {
                if own.kind == Kind::Html {
                    return Some(self.open_html(shared, own, epoch, false));
                }
                if let Some(d) = own.ready() {
                    return Some(self.open_built(shared, own, d, epoch, false));
                }
                let before = if self.options.watch { own.watched(None) } else { Vec::new() };
                self.building = Some(Building { told: own::build(own.clone(), self.id), own, epoch, again: false, before });
                return None;
            }
        };
        let answer = self.open(shared, what, epoch, false);
        if answer.is_ok() {
            self.owns_none();
        }
        Some(answer)
    }

    /// A page is asked for by the load `load`: those asked for before are over.
    fn takes_up(&mut self, shared: &Shared, load: u64) {
        self.stay = false;
        self.absent = None;
        // (What was being built again: the page there is, if it stays; the one that did not come is wanted no more.)
        self.stale |= self.building.take().is_some_and(|b| b.epoch == self.there);
        self.built = None;
        self.wants_no_more();
        let there = if self.site.is_some() { self.coming } else { self.there };
        shared.state().bound.takes_up(load, there);
    }

    fn wants_no_more(&mut self) {
        if self.building.as_ref().is_some_and(|b| b.again && b.epoch != self.there) {
            (self.building, self.built) = (None, None);
        }
        if self.wanted.take().is_some() {
            watch::set(self.id, Which::Wanted, Vec::new());
        }
        self.mend = false;
    }

    /// The page there is none of the application's own files.
    fn owns_none(&mut self) {
        if self.own.take().is_some() {
            watch::set(self.id, Which::There, Vec::new());
        }
        self.stale = false;
    }

    /// The application's own page of the load `load` is there; or it does not come, and does (under development) once its files
    /// are mended. `files`: those to watch.
    fn keep(&mut self, own: Arc<Own>, load: u64, opened: bool, files: impl FnOnce(&Own) -> Vec<Stamp>) {
        // (The one there is there also when it cannot be loaded again.)
        let there = opened || load == self.there;
        if self.options.watch {
            watch::set(self.id, if there { Which::There } else { Which::Wanted }, files(&own));
        }
        if !there {
            self.wanted = self.options.watch.then_some((own, load));
            return;
        }
        self.own = Some((own, load));
        if opened {
            self.stale = false;
        }
        if opened && self.wanted.as_ref().is_some_and(|(_, wanted)| *wanted == load) {
            self.wants_no_more();
        }
    }

    fn open_html(&mut self, shared: &Shared, own: Arc<Own>, load: u64, again: bool) -> Result<(), String> {
        let what = Opening { root: own.folder.clone(), page: own.file.clone(), kept: None, trusted: true, description: None };
        let answer = self.open(shared, what, load, again);
        // (Files may have come or gone.)
        self.keep(own, load, answer.is_ok(), |own| own.watched(None));
        answer
    }

    fn open_built(&mut self, shared: &Shared, own: Arc<Own>, d: Arc<Description>, epoch: u64, again: bool) -> Result<(), String> {
        let answer = match (&d.page, &d.native, &d.bytecode) {
            (Some(page), ..) => {
                let what = Opening {
                    root: d.folder.clone(),
                    page: page.clone(),
                    kept: None,
                    trusted: true,
                    description: Some(d.clone()),
                };
                self.open(shared, what, epoch, again)
            }
            (None, Some(native), _) => {
                self.open_script(shared, &Program::Native(native.clone(), d.prefix.clone()), &d, epoch, again)
            }
            (None, None, Some(bytecode)) => self.open_script(shared, &Program::Bytecode(bytecode.clone()), &d, epoch, again),
            (None, None, None) => Err(format!("{} was built for another system", own.file)),
        };
        self.keep(own, epoch, answer.is_ok(), |own| own.watched(Some(&d)));
        answer
    }

    /// A build ended.
    fn built(&mut self, shared: &Shared, building: Building, built: Built) -> Result<(), String> {
        let Building { own, epoch, again, before, .. } = building;
        let tell = |told: &mut Vec<Event>, problems: &[Problem]| {
            for p in problems {
                let value = if p.error { 2 } else { 1 };
                told.push(Event { value, ..Event::text(EventKind::Diagnostic, p.json.clone()) });
            }
        };
        match built {
            Ok(own::Made { description: d, problems, said }) => {
                tell(&mut self.told, &problems);
                if let Some(said) = said {
                    self.told.push(Event { value: 1, ..Event::text(EventKind::Console, said) });
                }
                let answer = self.open_built(shared, own, d, epoch, again);
                if let Err(why) = &answer {
                    self.failed(epoch, why.clone());
                }
                answer
            }
            Err(problems) => {
                tell(&mut self.told, &problems);
                let why = own::sentences(&problems);
                if !again {
                    self.failed(epoch, why.clone());
                    // (What was saved while it was built was not read, maybe.)
                    self.keep(own, epoch, false, |_| before);
                }
                Err(why)
            }
        }
    }

    /// Loads again what was saved: the page asked for last, when it did not come, then the one there.
    fn mends(&mut self, shared: &Shared, edited: Edited) {
        self.stale |= edited.there && self.own.is_some();
        self.mend |= edited.wanted && self.wanted.is_some();
        // (A page that is built for the first time comes before.)
        while (self.mend || self.stale) && !self.waits() {
            if let Some(building) = &self.building {
                let of_there = building.epoch == self.there;
                if !of_there && !self.mend {
                    return;
                }
                self.stale |= of_there;
            }
            // (A build under way read some of the files before they changed: the one that starts now is right.)
            (self.building, self.built) = (None, None);
            let which = if std::mem::take(&mut self.mend) {
                &self.wanted
            } else {
                self.stale = false;
                &self.own
            };
            let Some((own, load)) = which.clone() else { continue };
            if own.kind == Kind::Html {
                if let Err(why) = self.open_html(shared, own, load, true) {
                    self.failed(load, why);
                }
                continue;
            }
            let told = own::build(own.clone(), self.id);
            self.building = Some(Building { told, own, epoch: load, again: true, before: Vec::new() });
            return;
        }
    }

    /// What the page there was told and asked ends with it: the one of the load `load` takes its place. `again`: it is the
    /// same, or the one asked for last, which did not come at first. `stays`: the page of the web there, until the new one came.
    fn replaced(&mut self, shared: &Shared, load: u64, again: bool, stays: Option<u64>) {
        // (What was said before any page was there is for the first one.)
        let posts = if self.epoch != 0 { std::mem::take(&mut self.posts) } else { VecDeque::new() };
        self.epoch = self.epoch.max(load);
        let why = UNANSWERED;
        if again {
            shared.abandon_given(&posts.iter().filter_map(Post::call).collect::<Vec<_>>(), why);
        } else {
            shared.abandon(load, stays, why);
        }
    }

    /// A page of ours is there, opened by the load `load`: what the application knows of it, and what it is given back.
    fn opened(&mut self, shared: &Shared, load: u64, description: Option<Arc<Description>>, again: bool) {
        self.replaced(shared, load, again, None);
        (self.there, self.absent) = (load, None);
        let Again { values, styles, lost, changed } = {
            let mut s = shared.state();
            if load == s.progress.asked {
                // (Also when it did not come at first.)
                s.failed = None;
            }
            s.bound.opens(load, description, again)
        };
        for (name, json) in changed {
            shared.state().tell(Event::text(EventKind::Value, format!("{name}={json}")));
        }
        for (name, value) in values {
            self.posts.push_back(Post::set(&name, &value));
        }
        for (property, value) in styles {
            self.posts.push_back(Post::Bound(
                "lf:style",
                format!("[{},{}]", crate::json::quote(&property), crate::json::quote(&value)),
            ));
        }
        for why in lost {
            self.told.push(Event { value: 1, ..Event::text(EventKind::Console, why) });
        }
    }

    fn open_script(
        &mut self,
        shared: &Shared,
        program: &Program,
        d: &Arc<Description>,
        epoch: u64,
        again: bool,
    ) -> Result<(), String> {
        self.begins(shared, epoch);
        let script = Script::open(program, &Side::new(self.id, epoch));
        self.begun(shared, script.is_ok());
        let script = script.map_err(|why| format!("{NOT_RUN}: {why}"))?;
        if let Some(old) = self.page.take() {
            old.end();
        }
        self.leave_site(shared, epoch);
        self.script = Some(script);
        self.opened(shared, epoch, Some(d.clone()), again);
        self.told.push(Event { value: i32::from(again), load: epoch, ..Event::text(EventKind::Loaded, "") });
        Ok(())
    }

    /// The page asked for in the place of the one there, which stays when the new one cannot be opened. `again`: it is the
    /// same page, whose files changed: its values stay.
    fn open(&mut self, shared: &Shared, what: Opening, epoch: u64, again: bool) -> Result<(), String> {
        let (w, h) = (self.width, self.height);
        let css = (f64::from(w), f64::from(h));
        let description = what.description.clone();
        self.begins(shared, epoch);
        let side = Side::new(self.id, epoch);
        let opened = Page::open(what, &self.options, css, self.scale, self.clip.clone(), side, &self.ending);
        let opened = opened.and_then(|(mut page, no_scripts)| {
            page.clock.opening.set(true);
            // The first frame lays the page out; its scripts start before the second, and see it as it is.
            let first = page.frame((w, h), self.scale).and_then(|()| page.frame((w, h), self.scale));
            page.clock.opening.set(false);
            page.clock.used.set(Duration::ZERO);
            match first {
                Ok(()) => Ok((page, no_scripts)),
                Err(why) => {
                    page.end();
                    Err(why)
                }
            }
        });
        self.begun(shared, opened.is_ok());
        let (page, no_scripts) = opened?;
        if let Some(old) = self.page.replace(page) {
            old.end();
        }
        self.leave_site(shared, epoch);
        self.script = None;
        self.painter.forget();
        self.held.clear();
        self.typed.clear();
        self.pressed = None;
        self.opened(shared, epoch, description, again);
        let page = self.page.as_mut().expect("the page just opened");
        self.title = page.view.document_title.clone().unwrap_or_default();
        self.told.push(Event { value: i32::from(again), load: epoch, ..Event::text(EventKind::Loaded, self.title.clone()) });
        if let Some(why) = no_scripts {
            self.told.push(Event { value: 1, ..Event::text(EventKind::Console, why) });
        }
        if !self.focused {
            page.view.options.caret_blink = Duration::ZERO;
        }
        self.settle = SETTLE;
        Ok(())
    }

    /// Another page begins, of the load `load`: what asks the application from now on is that one.
    fn begins(&mut self, shared: &Shared, load: u64) {
        self.pages += 1;
        shared.state().bound.begins(self.pages, load);
    }

    /// It is there, or it could not be opened and the one before goes on.
    fn begun(&mut self, shared: &Shared, there: bool) {
        if there {
            self.speaker = self.pages;
        }
        shared.state().bound.begun(self.speaker, there);
    }

    // ---- A page of the web. ----

    fn window(&self) -> web::Window {
        web::Window {
            width: self.width,
            height: self.height,
            scale: self.scale,
            visible: self.visible,
            focused: self.focused,
            dark: self.dark,
            transparent: self.options.transparent,
            hz: self.options.max_fps as f32,
            surfaces: false,
        }
    }

    /// The application opens an address: what was there ends, but its picture. (A site there ends when that page has come.)
    fn visit(&mut self, shared: &Shared, address: &str, epoch: u64) -> Result<(), String> {
        let stays = self.site.is_some().then_some(self.speaker);
        if self.site.is_none() {
            let site = Site::new(self.id, self.window())?;
            if let Some(old) = self.page.take() {
                old.end();
            }
            self.script = None;
            self.owns_none();
            // (Its canvas may be the picture that stays: the next page of ours has one of its own.)
            self.painter = painter(&self.options);
            self.held.clear();
            self.typed.clear();
            (self.pressed, self.clicked, self.gesture, self.swallow) = (None, None, None, false);
            tell_cursor(&mut self.told, &mut self.cursor, "default");
            tell_caret(&mut self.told, &mut self.caret, None);
            self.site = Some(site);
            self.there = 0;
            // (That it was there is nothing to tell if this one does not come.)
            self.told.retain(|event| event.kind != EventKind::Loaded);
            let mut s = shared.state();
            s.untold.loaded = None;
            s.web = true;
            // (Nor is what it said since this one was asked for.)
            s.bound.forget_questions();
        }
        self.replaced(shared, epoch, false, stays);
        self.coming = epoch;
        self.guest.renew();
        self.guest.asks(epoch, address);
        if let Some(site) = &mut self.site {
            site.open(address);
        }
        // (Said before any page was there. Its values are for this one: the view has them still.)
        for post in std::mem::take(&mut self.posts) {
            let command = match post {
                Post::Message(json) => Command::Post(Known::Own, json),
                Post::Bound("lf:set", payload) => {
                    let parts = crate::json::items(&payload).unwrap_or_default();
                    let name = parts.first().and_then(|n| crate::json::string(n)).unwrap_or_default();
                    Command::Set { name, value: parts.get(1).copied().unwrap_or("null").to_owned() }
                }
                Post::Bound(channel, payload) => Command::Tell(Known::Own, channel, payload),
            };
            self.apply_to_site(shared, command);
        }
        Ok(())
    }

    /// The load `epoch` opened nothing.
    fn does_not_come(&mut self, shared: &Shared, epoch: u64) {
        self.epoch = self.epoch.max(epoch);
        if self.site.is_some() {
            // (The next one is the user's, from the page there; or it is asked for again.)
            self.coming = shared.state().bound.there.as_ref().map_or(self.coming, |there| there.epoch);
        }
        self.stay = true;
    }

    /// What is there goes on, and the application knows it.
    fn goes_on(&mut self, shared: &Shared, stays: Stays) {
        let Stays { asked, said, .. } = stays;
        self.guest.stays(shared);
        for word in said {
            match word {
                Word::Line(channel, payload) => shared.spoken(self.there, &channel, &payload),
                told => {
                    let mut s = shared.state();
                    if let Some(Word::Told(event)) = s.bound.holds(self.there, told) {
                        s.tell(event);
                    }
                }
            }
        }
        self.next = Next::Now;
        for ask in asked {
            let answer = answer_to(self.speaker, ask, Err("the application asked for another page before it answered"));
            if self.site.is_some() {
                self.apply_to_site(shared, answer);
            } else {
                self.apply(answer);
            }
        }
    }

    /// The page the load `load` asked for did not come.
    fn failed(&mut self, load: u64, why: String) {
        if why.contains(NOT_RUN) {
            // (Nothing in the page's own files mends that: it is an error of the console too, where who writes the program looks.)
            self.told.push(Event { value: 2, ..Event::text(EventKind::Console, why.clone()) });
        }
        self.absent = Some(why.clone());
        self.told.push(Event { load, ..Event::text(EventKind::LoadFailed, why) });
    }

    /// Why a call has no answer when no page is there: with why the one asked for did not come, when that is so.
    fn nobody(&self) -> String {
        self.absent.as_ref().map_or_else(|| NOBODY.to_owned(), |why| format!("{NOBODY}: {why}"))
    }

    /// A page of our own is there, that of the load `epoch`; the web's that was goes.
    fn leave_site(&mut self, shared: &Shared, epoch: u64) {
        let told = self.told.len();
        self.told.retain(|event| event.kind != EventKind::Address);
        let untold = {
            let mut s = shared.state();
            if self.site.take().is_some() {
                std::mem::take(&mut self.guest).leaves(&mut s);
                s.web = false;
                s.bound.there = None;
            }
            std::mem::take(&mut s.untold).address.is_some() || self.told.len() < told
        };
        if std::mem::take(&mut self.addressed) || untold {
            self.told.push(Event { tells: Some(Tells::own(epoch)), ..Event::text(EventKind::Address, "") });
        }
    }

    /// Hears what the page of the web there said to the application. False: there is nothing to hear.
    fn hear_guest(&mut self, shared: &Shared, hearing: &mut Hearing) -> bool {
        self.site.as_mut().is_some_and(|site| self.guest.hear(shared, site, hearing))
    }

    /// Gives it what the application said to it.
    fn speak_to_guest(&mut self, shared: &Shared) {
        if let Some(site) = &mut self.site {
            self.guest.speak(shared, site, &mut self.told);
        }
    }

    /// `apply`, for a page of the web: nothing of the engine here is told of it.
    fn apply_to_site(&mut self, shared: &Shared, command: Command) {
        match command {
            Command::Resize { width, height, scale } => (self.width, self.height, self.scale) = (width, height, scale),
            Command::Dark(dark) => self.dark = dark,
            Command::Focus(on) => self.focused = on,
            Command::Visible(on) => self.visible = on,
            Command::Clipboard(text) => return self.clip.give(text),
            Command::Post(..) | Command::Set { .. } | Command::Tell(..) | Command::Answer { .. } => {
                if let Some(site) = &self.site {
                    self.guest.takes(shared, site, command, &mut self.told);
                }
                return;
            }
            Command::Stop => {
                if let Some(site) = &mut self.site {
                    site.stop();
                }
                return;
            }
            _ => {}
        }
        let (window, clip) = (self.window(), self.clip.clone());
        if let Some(site) = &mut self.site {
            // (The keys held are let go before the keyboard goes elsewhere.)
            site.takes(command, || clip.read());
            site.window(window);
        }
    }

    /// What a page of the web says, for the application.
    fn hear_site(&mut self, shared: &Shared, said: Said) {
        let event = match said {
            Said::Document(came) => {
                self.pages += 1;
                self.speaker = self.pages;
                if let Some(site) = &self.site {
                    self.guest.came(shared, site, &came, self.speaker, self.coming);
                }
                return;
            }
            Said::Navigate(address) => Event::text(EventKind::Navigate, address),
            Said::Address(address) => {
                let value = self.site.as_ref().map_or(0, |site| site.ways().bits());
                let tells = shared.state().tells();
                self.addressed = true;
                Event { value, tells, ..Event::text(EventKind::Address, address) }
            }
            Said::LoadFailed(why) => {
                self.failed(self.guest.load(), why);
                if self.site.as_ref().is_some_and(|site| !site.waits()) {
                    self.does_not_come(shared, self.epoch);
                }
                return;
            }
            Said::Open(address) => Event::text(EventKind::Open, address),
            Said::Clipboard(text) => Event::text(EventKind::Clipboard, text),
            Said::Console(value, text) => Event { value: value.into(), ..Event::text(EventKind::Console, text) },
            Said::Compiled(_) => return,
            Said::Loaded(title) => {
                self.title = title;
                let load = shared.state().bound.there.as_ref().map_or(0, |there| there.load);
                Event { load, ..Event::text(EventKind::Loaded, self.title.clone()) }
            }
            Said::Title(title) if title == self.title => return,
            Said::Title(title) => {
                self.title = title;
                Event::text(EventKind::Title, self.title.clone())
            }
            Said::Cursor(cursor) => {
                let cursor = CURSORS.get(usize::from(cursor)).copied().unwrap_or("default");
                return tell_cursor(&mut self.told, &mut self.cursor, cursor);
            }
            Said::Caret(caret) => return tell_caret(&mut self.told, &mut self.caret, caret),
        };
        self.told.push(event);
    }

    /// An input or a change of the view's, for the page there is.
    fn apply(&mut self, command: Command) {
        match command {
            Command::Resize { width, height, scale } => {
                (self.width, self.height, self.scale) = (width, height, scale);
                lilyframe_host::set_screen_scale(f64::from(scale));
                return;
            }
            Command::Dark(dark) => {
                self.dark = dark;
                lilyframe_host::set_color_scheme(Some(dark));
            }
            Command::Focus(on) => self.focused = on,
            Command::Visible(on) => self.visible = on,
            Command::Clipboard(text) => {
                self.clip.give(text);
                return;
            }
            Command::Post(_, json) => {
                self.posts.push_back(Post::Message(json));
                return;
            }
            Command::Set { name, value } => {
                self.posts.push_back(Post::set(&name, &value));
                return;
            }
            Command::Tell(_, channel, payload) => {
                self.posts.push_back(Post::Bound(channel, payload));
                return;
            }
            Command::Answer { page, payload } => {
                // (The page that asked may be gone, and the one there have a question of that number.)
                if page == self.speaker {
                    self.posts.push_back(Post::Bound("lf:answer", payload));
                }
                return;
            }
            Command::Pointer { at: PointerAt::Down, .. } | Command::Key { action: keys::PRESS, .. } => {
                self.gesture = Some(Instant::now())
            }
            _ => {}
        }
        let Some(page) = &mut self.page else { return };
        let (view, live, host) = (&mut page.view, &mut page.live, &mut page.host);
        match command {
            Command::Dark(dark) => live.color_scheme(view, dark),
            Command::Focus(on) => {
                view.options.caret_blink = if on { ViewOptions::default().caret_blink } else { Duration::ZERO };
                if !on {
                    // The keys held as the keyboard goes elsewhere are let go there.
                    for key in std::mem::take(&mut self.held) {
                        live.key(view, host, key, keys::RELEASE, 0, None);
                    }
                    self.typed.clear();
                }
            }
            Command::Visible(on) => {
                live.call_function(view, "__lily_visibility", if on { "visible" } else { "hidden" });
            }
            Command::Pointer { at: PointerAt::Leave, x, y, .. } => live.leave(view, (x, y)),
            Command::Pointer { at, x, y, button, mods } => {
                // (The scripts' world follows the links of a page that has one.)
                let mut clicked = None;
                if !page.scripted && button == 0 {
                    match at {
                        PointerAt::Down => self.pressed = page.link_at((x, y)).map(|link| ((x, y), link)),
                        PointerAt::Up => {
                            let near = |(a, b): (f32, f32)| (a - x).abs() <= CLICK && (b - y).abs() <= CLICK;
                            clicked = self
                                .pressed
                                .take()
                                .filter(|(from, link)| near(*from) && page.link_at((x, y)).as_ref() == Some(link))
                                .map(|(_, link)| link);
                        }
                        _ => {}
                    }
                }
                let (view, live, host) = (&mut page.view, &mut page.live, &mut page.host);
                let kind = match at {
                    PointerAt::Down => PointerKind::Down,
                    PointerAt::Up => PointerKind::Up,
                    _ => PointerKind::Move,
                };
                live.pointer(view, host, Pointer { kind, x, y, button, notches: 0.0, shift: mods & keys::MOD_SHIFT != 0 }, mods);
                self.clicked = clicked.or(self.clicked.take());
            }
            Command::Wheel { x, y, dx, dy, pixels, mods } => {
                let unit = if pixels { WHEEL_PIXELS } else { 1.0 };
                // (GLFW's sign: positive up and left.)
                live.wheel(view, host, (x, y), (-f64::from(dx) / unit, -f64::from(dy) / unit), mods);
            }
            Command::Key { action, key, mods, text, .. } => {
                if (340..=347).contains(&key) {
                    self.held.retain(|&k| k != key);
                    if action != keys::RELEASE {
                        self.held.push(key);
                    }
                }
                let place = key;
                let key = crate::keys::shortcut(key, &text, mods);
                let one = |t: &str| {
                    let mut chars = t.chars();
                    chars.next().filter(|_| chars.next().is_none())
                };
                if action == keys::RELEASE {
                    // (Named as when it went down, whatever its release says and the layout is.)
                    let name = self.typed.remove(&place).or_else(|| one(&crate::keys::typed(&text, mods)));
                    live.key(view, host, key, action, mods, name);
                    return;
                }
                let text = crate::keys::typed(&text, mods);
                let (first, more) = (text.chars().next(), one(&text).is_none());
                if let Some(c) = one(&text)
                    && self.typed.len() < 256
                {
                    self.typed.insert(place, c);
                }
                let taken = live.key(view, host, key, action, mods, first.filter(|_| !more));
                self.swallow = taken && first.is_none() && keys::printable(key);
                match first {
                    Some(_) if more && !taken => live.compose(view, host, &Composing::Commit { text }),
                    Some(c) if !more => live.text(view, host, u32::from(c)),
                    _ => {}
                }
            }
            // (The character of a key the page took, told apart from it.)
            Command::Text(text) if std::mem::take(&mut self.swallow) && text.chars().count() == 1 => {}
            Command::Text(text) => live.compose(view, host, &Composing::Commit { text }),
            Command::Compose { text, from, count } => live.compose(view, host, &Composing::Mark { text, from, count }),
            Command::Resize { .. }
            | Command::Clipboard(_)
            | Command::Post(..)
            | Command::Set { .. }
            | Command::Answer { .. }
            | Command::Tell(..)
            | Command::Step { .. }
            | Command::Stop
            | Command::Load { .. } => {}
        }
    }

    /// Gives the page's scripts, or the script, what waits for them, for as long as they have time.
    fn deliver(&mut self, shared: &Shared) {
        // (A call is this page's to answer from then on.)
        let given = |post: &Option<Post>| {
            if let Some(Post::Bound("lf:call", payload)) = post
                && let Some(number) = numbered(payload)
            {
                shared.state().bound.gives(number);
            }
        };
        while !self.posts.is_empty() {
            if let Some(script) = &self.script {
                let post = self.posts.pop_front();
                given(&post);
                match post {
                    Some(Post::Message(json)) => {
                        let (channel, payload) = to_logic(&json);
                        script.tell(&channel, &payload);
                    }
                    Some(Post::Bound(channel, payload)) => script.tell(channel, &payload),
                    None => {}
                }
                continue;
            }
            let Some(page) = &mut self.page else { return };
            if !page.scripted {
                self.are_lost("messages to the page are lost: it runs no scripts");
                shared.abandon(self.epoch + 1, None, NOBODY);
                return;
            }
            if !page.live.started() || page.clock.spent() {
                return;
            }
            let post = self.posts.pop_front();
            given(&post);
            let (function, text) = match post {
                Some(Post::Message(json)) if page.logic => {
                    let (channel, payload) = to_logic(&json);
                    ("__lily_message", format!("\n{}", froglet::frame_message("message", &channel, &payload)))
                }
                Some(Post::Bound(channel, payload)) if page.logic => {
                    ("__lily_message", format!("\n{}", froglet::frame_message("message", channel, &payload)))
                }
                Some(Post::Message(json)) => ("__lfe_post", json),
                Some(Post::Bound(channel, payload)) => ("__lfe_bound", format!("{channel}\n{payload}")),
                None => return,
            };
            page.live.call_function(&mut page.view, function, &text);
        }
    }

    /// Nothing is there to hear what waits for the page, and `said` tells so.
    fn are_lost(&mut self, said: &str) {
        if self.posts.iter().any(|p| matches!(p, Post::Message(_))) {
            self.told.push(Event { value: 2, ..Event::text(EventKind::Console, said) });
        }
        self.posts.clear();
    }

    /// One frame of the page, and its picture when it is another than the last.
    fn draw(&mut self, shared: &Shared) {
        if let Some(script) = &self.script {
            self.settle = 0;
            script.run_timers(Instant::now());
            return;
        }
        let size = self.size();
        let Some(page) = &mut self.page else { return };
        self.settle = self.settle.saturating_sub(1);
        if let Err(why) = page.frame((self.width, self.height), self.scale) {
            // (The page as it was stays shown: the engine refused what it became.)
            self.told
                .push(Event { value: 2, ..Event::text(EventKind::Console, format!("the page could not be laid out: {why}")) });
            return;
        }
        if !self.visible {
            page.end_frame();
            return;
        }
        let clear = if self.options.transparent { 0 } else { 0xFFFF_FFFF };
        let lent = shared.lend();
        let changed = self.painter.draw(&page.list, &page.host.textures, size, self.scale, clear);
        page.end_frame();
        let dirty: Vec<picture::Rect> =
            changed.iter().map(|r| picture::Rect { x: r[0], y: r[1], width: r[2], height: r[3] }).collect();
        match lent {
            Some(lent) => lent.back(self.painter.picture(), size, self.scale, &dirty),
            None if dirty.is_empty() => {}
            None => shared.state().gallery.publish(self.painter.pixels(), size, self.scale, &dirty),
        }
        if dirty.is_empty() {
            return;
        }
        self.drawn = true;
    }

    /// What the page says after its turn.
    fn listen(&mut self, shared: &Shared) {
        if let Some(script) = &self.script {
            self.told.extend(
                script.take_lines().into_iter().map(|(value, text)| Event { value, ..Event::text(EventKind::Console, text) }),
            );
        }
        if let Some(text) = self.clip.take_copied() {
            self.told.push(Event::text(EventKind::Clipboard, text));
        }
        let Some(page) = &mut self.page else { return };
        let load = self.there;
        for (channel, payload) in page.side.take_said() {
            use lilyframe_host::json::quote;
            let text = format!("{{\"channel\":{},\"payload\":{}}}", quote(&channel), quote(&payload));
            self.told.push(Event { load, ..Event::text(EventKind::Message, text) });
        }
        // (What it wrote, however much, is told before what it says after it, and before it goes to another page.)
        let mut takes = if page.scripted && page.live.started() && !shared.state().is_behind() { MOST_TAKES } else { 0 };
        while takes > 0 {
            takes -= 1;
            let said = page.live.call_function(&mut page.view, "__lfe_take", "").unwrap_or_default();
            if !said.ends_with("lf:more \n") {
                takes = 0;
            } else if takes == 0 {
                self.settle = self.settle.max(1); // (The rest at the next turn.)
            }
            for line in said.lines() {
                // (What a page makes of the prelude's functions is only text: what is no JSON is not passed on.)
                match line.split_once(' ').filter(|(channel, _)| channel.starts_with("lf:")) {
                    Some(("lf:more", _)) => {}
                    // (What the page has now is about to be replaced: the application is not told of it.)
                    Some(("lf:value", payload)) if self.posts.iter().any(|p| p.sets_again(payload)) => {}
                    Some((channel, payload)) => shared.spoken(self.there, channel, payload),
                    None if line.is_empty() => {}
                    None => self.told.push(match Line::read(line.to_owned()) {
                        Line::Message(text) => Event { load, ..Event::text(EventKind::Message, text) },
                        Line::Lost(what) => Event { value: 2, ..Event::text(EventKind::Console, what) },
                        _ => continue,
                    }),
                }
            }
        }
        if let Some(scripts) = page.live.scripts().filter(|s| s.message_count() > page.console) {
            let lines = scripts.messages();
            for (level, text) in lines.iter().skip(page.console) {
                let value = match level.as_str() {
                    "error" => 2,
                    "warn" | "warning" => 1,
                    _ => 0,
                };
                self.told.push(Event { value, ..Event::text(EventKind::Console, text.clone()) });
            }
            page.console = lines.len();
        }
        if page.clock.cut.replace(false) {
            let said = "the page's scripts took too long: they were cut until the next turn";
            self.told.push(Event { value: 2, ..Event::text(EventKind::Console, said) });
        }
        let title = page.view.document_title.as_deref().unwrap_or_default();
        if title != self.title {
            self.title = title.to_owned();
            self.told.push(Event::text(EventKind::Title, title));
        }
        let cursor = match page.view.cursor {
            CursorShape::Default => "default",
            CursorShape::Keyword(k) => CURSORS.get(usize::from(k)).copied().unwrap_or("default"),
        };
        tell_cursor(&mut self.told, &mut self.cursor, cursor);
        // (The engine tells no input method of a password's field: the screen's keyboard is wanted there all the same.)
        let editing = page.view.editing_field();
        let locked = editing.and_then(|n| page.view.fields.get(&n)).is_some_and(|f| f.spec.read_only);
        let field = editing.and_then(|n| page.view.doc.box_of(n));
        let caret = page.view.text_caret().map(|c| [c.place.x, c.place.y, c.place.w, c.place.h]).or_else(|| {
            let (b, z) = (field?, page.view.zoom());
            Some(
                [
                    page.view.bounds.x + b.x as f32,
                    page.view.bounds.y + b.y as f32 - page.view.scroll_y(),
                    b.width as f32,
                    b.height as f32,
                ]
                .map(|v| v * z),
            )
        });
        tell_caret(&mut self.told, &mut self.caret, caret.filter(|_| !locked));
        for url in page.live.take_opened().into_iter().take(16) {
            if let Some(url) = external::allowed(&url) {
                self.told.push(Event::text(EventKind::Open, url));
            }
        }
        let link = self.clicked.take();
        if let Some(url) = link.as_deref().and_then(external::allowed) {
            self.told.push(Event::text(EventKind::Open, url));
        }
        let gone = page.live.take_navigation().or(link).and_then(|url| session::page_in_site(&url, &page.root));
        if let Some(to) = gone {
            self.navigate(shared, to);
        }
    }

    /// The page goes to another of its site (a link, `location`).
    fn navigate(&mut self, shared: &Shared, page: String) {
        let now = Instant::now();
        self.navigations.retain(|at| now.duration_since(*at) < NAVIGATION_TIME);
        if self.navigations.len() >= NAVIGATIONS {
            let said = format!("the page goes from page to page without end: {page} is not loaded");
            self.told.push(Event { value: 2, ..Event::text(EventKind::Console, said) });
            return;
        }
        self.navigations.push_back(now);
        let Some(root) = self.page.as_ref().map(|p| p.root.clone()) else { return };
        // (A page given as text has one file, kept with the page that is there: reading it again is opening it anew.)
        let folder = self.page.as_mut().and_then(|p| p._folder.take());
        self.told.push(Event::text(EventKind::Navigate, page.clone()));
        // (Another page of the application's own may be one `frog embed` built.)
        let trusted = self.own.is_some();
        let name = page.split(['?', '#']).next().and_then(|p| p.strip_suffix(".html")).filter(|_| trusted);
        let description = name.and_then(|n| Description::load(Path::new(&root), n).ok()).map(Arc::new);
        let answer = self.open(shared, Opening { root: root.into(), page, kept: None, trusted, description }, self.there, true);
        if let Some(p) = &mut self.page {
            p._folder = folder;
        }
        if let Err(why) = answer {
            self.failed(self.there, why);
        }
    }

    /// When the page wants its next turn.
    fn plan(&mut self) {
        self.moving = false;
        if let Some(site) = &self.site {
            (self.settle, self.moving, self.next) = (0, site.moves(), site.next());
            return;
        }
        let Some(page) = &self.page else {
            self.settle = 0;
            self.next = match &self.script {
                Some(_) if !self.posts.is_empty() => Next::Now,
                script => script.as_ref().and_then(Script::next_timer).map_or(Next::Never, Next::At),
            };
            return;
        };
        let now = Instant::now();
        let timer = page.live.next_wake();
        if !self.posts.is_empty() && page.scripted {
            self.next = Next::Now;
        } else if !self.visible {
            self.settle = 0;
            let wanted = page.moves() || timer.is_some();
            self.next = if wanted { Next::At((self.last_turn + HIDDEN_TURN).max(timer.unwrap_or(now))) } else { Next::Never };
        } else {
            let soon = [page.view.wake_at(), timer].into_iter().flatten().min();
            // (A script that draws each frame asks for its next one.)
            self.moving = page.moves() || soon.is_some_and(|t| t <= now + Duration::from_millis(20));
            self.next = match soon {
                _ if page.moves() || self.settle > 0 => Next::Now,
                Some(t) => Next::At(t),
                None => Next::Never,
            };
        }
    }
}

fn painter(options: &Options) -> Painter {
    let mut painter = Painter::new();
    painter.threads = options.draw_threads;
    painter
}

/// The pointer's look, told when it is another.
fn tell_cursor(told: &mut Vec<Event>, last: &mut &'static str, cursor: &'static str) {
    if cursor != *last {
        *last = cursor;
        told.push(Event::text(EventKind::Cursor, cursor));
    }
}

/// Where something is typed, told when it is elsewhere.
fn tell_caret(told: &mut Vec<Event>, last: &mut Option<[f32; 4]>, caret: Option<[f32; 4]>) {
    if caret != *last {
        *last = caret;
        let value = i32::from(caret.is_some());
        told.push(Event { place: caret.unwrap_or_default(), ..Event::value(EventKind::Caret, value) });
    }
}

/// The picture's size in its own pixels.
pub fn pixels(width: u32, height: u32, scale: f32) -> (u32, u32) {
    let side = |v: u32| ((f64::from(v) * f64::from(scale)).round() as u32).max(1);
    (side(width), side(height))
}
