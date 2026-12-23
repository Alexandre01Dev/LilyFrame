//! A page as it runs: opened, given its input, laid out and drawn at each turn, asked what it says. Every call of the
//! engine (`lilyframe_host`) that touches a page is in this file, and none of it leaves the page's thread.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};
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

use crate::host::{Clip, Drawer};
use crate::library;
use crate::paint::Painter;
use crate::picture;
use crate::view::{Command, Event, EventKind, GRANT_CLIPBOARD_WRITE, GRANT_NATIVE_LOGIC, GRANT_NETWORK, GRANT_STORAGE, Options, PointerAt, Shared, Source};

/// Pictures drawn after something happened to a page, whatever it says: what shows one frame late is then shown.
const SETTLE: u8 = 2;
/// How long the scripts of one turn may run in all (a call of theirs may run 250 ms, and a turn makes several): past it,
/// the calls left are refused until the next turn.
const SCRIPT_TURN: Duration = Duration::from_millis(1500);
/// A page may go to another of its site by itself this many times in `NAVIGATION_TIME`.
const NAVIGATIONS: usize = 10;
const NAVIGATION_TIME: Duration = Duration::from_secs(10);
/// How often a hidden page runs its timers.
const HIDDEN_TURN: Duration = Duration::from_secs(1);
/// Messages kept for a page whose scripts have not started.
const MAX_POSTS: usize = 1024;

const LIMITS_JS: &str = include_str!("js/limits.js");
const MESSAGES_JS: &str = include_str!("js/messages.js");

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

/// The engine keeps one screen scale, one colour scheme, one window colour and one user's gesture for the whole process:
/// one page runs at a time, with its own set before it does. Holds the number of the last view that ran.
static TURN: Mutex<u64> = Mutex::new(0);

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
    /// The page is being opened: its scripts have the engine's own budgets.
    opening: Cell<bool>,
    cut: Cell<bool>,
}

struct Watched {
    world: World,
    clock: Rc<Clock>,
    frame: bool,
}

impl Watched {
    fn timed<R>(&mut self, run: impl FnOnce(&mut World) -> Result<R, String>) -> Result<R, String> {
        if self.clock.used.get() > SCRIPT_TURN && !self.clock.opening.get() {
            self.clock.cut.set(true);
            return Err("the page's scripts took too long: the rest waits for its next turn".into());
        }
        let start = Instant::now();
        let answer = run(&mut self.world);
        self.clock.used.set(self.clock.used.get() + start.elapsed());
        answer
    }
}

impl JsWorld for Watched {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        let answer = self.timed(|w| w.call(name, arg));
        if self.frame && name == "__lily_load" && answer.is_ok() {
            // (An iframe's page gets no preload from the host.)
            let _ = self.world.eval(LIMITS_JS, "lilyframe-embed");
        }
        answer
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        self.timed(World::run_jobs)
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
        JsWorld::set_budget(&mut self.world, ms);
    }

    fn trim(&mut self) {
        JsWorld::trim(&mut self.world);
    }

    fn runs_host_scripts(&self) -> bool {
        self.world.runs_host_scripts()
    }

    fn can_defer_resize_layout(&self) -> bool {
        self.world.can_defer_resize_layout()
    }

    fn pending(&self) -> bool {
        JsWorld::pending(&self.world)
    }

    fn take_records(&mut self) -> Option<Vec<Record>> {
        self.world.take_records()
    }

    fn asker(&self) -> Option<lilyframe_host::held::Asker> {
        self.world.asker()
    }

    fn take_scroll_axes(&mut self) -> Vec<(i32, bool, f64)> {
        self.world.take_scroll_axes()
    }
}

// ---- A page whose logic is Froglet, not JavaScript. ----

/// What such a page sent (`send(channel, payload)`), for the application.
type Sent = Rc<RefCell<VecDeque<(String, String)>>>;

/// Its world: the native library its folder was built with (`.lily/froglet`), and what it sends, taken after each call.
struct Logic {
    world: FrogletWorld,
    sent: Sent,
    /// The last message taken, known by the place of its channel in memory: the world keeps the last 256 alone.
    last: *const u8,
}

impl Logic {
    /// The page's logic, when it has one: Err says why it does not run.
    fn of(dom: &scripts::Dom, root: &str, granted: bool) -> Option<Result<(Logic, Sent), String>> {
        let script = match froglet::script_of(&dom.document) {
            Ok(found) => found?,
            Err(why) => return Some(Err(why)),
        };
        if !granted {
            return Some(Err("it is native code, and the view does not have LFE_GRANT_NATIVE_LOGIC".to_owned()));
        }
        let world = froglet::locate(Path::new(root), &script).and_then(|path| FrogletWorld::open(&path, &script.prefix));
        Some(world.map(|world| {
            let sent = Sent::default();
            (Logic { world, sent: sent.clone(), last: std::ptr::null() }, sent)
        }))
    }
}

impl JsWorld for Logic {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        let answer = self.world.call(name, arg);
        let all = self.world.sent();
        let new = all.iter().rposition(|(channel, _)| channel.as_ptr() == self.last).map_or(0, |at| at + 1);
        if new < all.len() {
            let mut sent = self.sent.borrow_mut();
            sent.extend(all[new..].iter().cloned());
            let past = sent.len().saturating_sub(MAX_POSTS);
            sent.drain(..past);
            self.last = all[all.len() - 1].0.as_ptr();
        }
        answer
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

/// The application's message as such a page takes it: `{"channel": …, "payload": …}` on that channel, any other JSON as
/// the payload of the channel "message".
fn to_logic(json: &str) -> String {
    use lilyframe_host::json::{Json, parse_limited};
    let value = parse_limited(json, 128);
    let text = |name: &str| value.as_ref().and_then(|v| v.get(name)).and_then(Json::str);
    match (text("channel"), text("payload")) {
        (Some(channel), Some(payload)) => format!("\n{}", froglet::frame_message("message", channel, payload)),
        _ => json.to_owned(),
    }
}

// ---- A page given as text. ----

/// A folder of the library's own, readable by this user alone, gone with the page.
struct Folder(PathBuf);

impl Folder {
    fn with(html: &str) -> std::io::Result<Folder> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("lilyframe-embed-{}-{number}-{time:x}", std::process::id()));
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        // (Not made when something has this name: it is another's.)
        builder.create(&path)?;
        let folder = Folder(path);
        std::fs::write(folder.0.join("index.html"), html)?;
        Ok(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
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
    /// What a page whose logic is Froglet sent.
    logic: Option<Sent>,
}

impl Page {
    fn open(source: &Source, options: &Options, (width, height): (f64, f64), scale: f32, clip: Rc<Clip>) -> Result<(Page, Option<String>), String> {
        let (folder, page, own) = match source {
            Source::Folder { folder, page } => (PathBuf::from(folder), page.clone(), None),
            Source::Html(html) => {
                let own = Folder::with(html).map_err(|e| format!("the page's text could not be kept for the engine: {e}"))?;
                (own.0.clone(), "index.html".to_owned(), Some(own))
            }
        };
        let full = std::fs::canonicalize(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let full = full.to_str().ok_or("the folder's name is not Unicode")?;
        let full = full.strip_prefix(r"\\?\").unwrap_or(full);
        // (The root stays in the system's own form, `site_root`'s has `\\` for every separator.)
        files::site_root(full).ok_or_else(|| format!("{full} cannot be a site: a folder below a drive's root"))?;
        let root = full.to_owned();
        if !files::page_of_site(&root, &page) {
            return Err(format!("{page} is not a page of {root}"));
        }
        let (lines, json) = capabilities(options, &root, own.is_some());
        let (own_grants, lines) = grants::declared(&lines)?;
        let bridge = if options.scripts { library::bridge() } else { Err("this view runs no scripts".into()) };
        lilyframe_host::set_scripting(bridge.is_ok());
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
        view.frame_site = Some(FrameSite { root: root.clone(), directory });

        let dom = opened.dom.take();
        let clock = Rc::new(Clock::default());
        let mut world: Option<Box<dyn JsWorld>> = None;
        let (mut why_none, mut sent) = (None, None);
        let native = options.scripts && options.grants & GRANT_NATIVE_LOGIC != 0;
        let logic = dom.as_ref().filter(|_| options.scripts).and_then(|dom| Logic::of(dom, &root, native));
        match bridge {
            _ if logic.is_some() => match logic.expect("its logic") {
                Ok((logic, said)) => {
                    world = Some(Box::new(logic));
                    sent = Some(said);
                }
                Err(why) => why_none = Some(format!("the page's Froglet logic does not run: {why}")),
            },
            // (Every page has a world, scripts of its own or not: its links and the application's messages go through it.)
            Ok(api) => {
                if let Some(w) = World::open(api, &json, Some(clipboard_op)) {
                    w.set_wake(worker_news);
                    let (hub, frames, frames_clock) = (w.port_hub(), grants::frame_lines(&lines), clock.clone());
                    view.worlds = Some(Rc::new(move || {
                        let world = World::open_in(api, &frames, Some(clipboard_op), hub)?;
                        world.set_wake(worker_news);
                        Some(Box::new(Watched { world, clock: frames_clock.clone(), frame: true }) as Box<dyn JsWorld>)
                    }));
                    world = Some(Box::new(Watched { world: w, clock: clock.clone(), frame: false }));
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
        let reopen = if scripted { None } else { dom.as_ref().map(|d| Reopen::new(&root, &page, &d.map)) };
        let live = LiveScripts::new(world, dom, std::mem::take(&mut opened.scripts), opened.live.take(), own_grants)
            .with_preload("lilyframe-embed", format!("{LIMITS_JS}\n{MESSAGES_JS}"));
        let host = Drawer::new(images, scale, clip);
        let page = Page { view, live, reopen, host, list: DrawList::new(), clock, root, _folder: own, console: 0, scripted, logic: sent };
        Ok((page, why_none))
    }

    /// The scripts' turn, then the page laid out and its list made, for a picture of `size` pixels.
    fn frame(&mut self, size: (u32, u32), scale: f32) -> Result<(), String> {
        let bounds = Rect::new(0.0, 0.0, size.0 as f32 / scale, size.1 as f32 / scale);
        self.live.before_frame(&mut self.view, (f64::from(bounds.w), f64::from(bounds.h)));
        if let Some(r) = &mut self.reopen {
            r.frame(&mut self.view);
        }
        self.host.scale = scale;
        self.host.begin_frame();
        self.list.clear();
        self.view.frame(&mut self.host, &mut self.list, bounds, scale).map_err(|e| e.0)
    }

    /// Whether the page moves on its own, or waits for something that comes without a word (a picture being decoded).
    fn moves(&self) -> bool {
        self.view.animating() || self.view.media_loading() || self.host.images.moving() || self.live.io_pending()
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
    let lines = format!("capability net {}\n{}", if net { "*" } else { "off" }, if write { "capability clipboard-write\n" } else { "" });
    let json = format!("{{\"net\":{},\"clipboard-write\":{write},\"storage\":{storage}}}", if net { "\"*\"" } else { "false" });
    (lines, json)
}

/// `view.cursor`'s keywords, as CSS names them (lilyframe-compiler's CURSOR_NAMES).
const CURSORS: [&str; 36] = [
    "auto", "default", "none", "context-menu", "help", "pointer", "progress", "wait", "cell", "crosshair", "text", "vertical-text",
    "alias", "copy", "move", "no-drop", "not-allowed", "grab", "grabbing", "all-scroll", "col-resize", "row-resize", "n-resize",
    "e-resize", "s-resize", "w-resize", "ne-resize", "nw-resize", "se-resize", "sw-resize", "ew-resize", "ns-resize", "nesw-resize",
    "nwse-resize", "zoom-in", "zoom-out",
];

/// What runs a view's pages, on one thread: the page there is, and what outlives it.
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
    posts: VecDeque<String>,
    navigations: VecDeque<Instant>,
    /// When the user last pressed something in this page, and whether that gesture was still good at its last turn.
    gesture: Option<Instant>,
    gesture_left: bool,
    /// The modifier keys the page was told are down.
    held: Vec<i32>,
    title: String,
    cursor: &'static str,
    caret: Option<[f32; 4]>,
    told: Vec<Event>,
}

impl Runner {
    pub fn new(shared: &Shared) -> Runner {
        let o = shared.options.clone();
        let mut painter = Painter::new();
        painter.threads = o.draw_threads;
        Runner {
            id: shared.id,
            page: None,
            painter,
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
            navigations: VecDeque::new(),
            gesture: None,
            gesture_left: false,
            held: Vec::new(),
            title: String::new(),
            cursor: "default",
            caret: None,
            told: Vec::new(),
            options: o,
        }
    }

    /// The page and what it holds, let go on its own thread.
    pub fn end(mut self: Box<Self>) {
        if let Some(page) = self.page.take() {
            self.running(|_| page.end());
        }
    }

    /// Runs `f` with the engine's process-wide state set for this view, and no other view running.
    fn running<R>(&mut self, f: impl FnOnce(&mut Runner) -> R) -> R {
        let mut last = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        start_engine();
        lilyframe_host::set_screen_scale(f64::from(self.scale));
        lilyframe_host::set_color_scheme(Some(self.dark));
        live::set_window_canvas(if self.options.transparent { 0 } else { 0xFFFF_FFFF });
        if *last != self.id {
            // Another page ran since: the user's gesture there is nothing to this one, nor this one's to it.
            scripts::take_user_activation();
            scripts::take_paste_gesture();
            if self.gesture_left && self.gesture.is_some_and(|at| at.elapsed() < Duration::from_secs(5)) {
                scripts::note_user_activation();
            }
            *last = self.id;
        }
        let before = CLIP.with(|c| c.replace(Some(self.clip.clone())));
        let answer = f(self);
        CLIP.with(|c| *c.borrow_mut() = before);
        self.gesture_left = scripts::user_activation_fresh();
        answer
    }

    pub fn turn(&mut self, shared: &Shared) -> Next {
        let commands = shared.take_commands();
        let now = Instant::now();
        let due = match self.next {
            Next::Now => true,
            Next::At(t) => t <= now,
            Next::Never => false,
        };
        let news = self.page.as_ref().is_some_and(|p| p.live.io_pending());
        if commands.is_empty() && !due && !news {
            return self.next;
        }
        self.running(|r| r.run(shared, commands, now));
        self.next
    }

    fn size(&self) -> (u32, u32) {
        pixels(self.width, self.height, self.scale)
    }

    fn run(&mut self, shared: &Shared, commands: VecDeque<Command>, now: Instant) {
        let asked = !commands.is_empty();
        if let Some(p) = &self.page {
            p.clock.used.set(Duration::ZERO);
        }
        let mut answered = 0;
        let mut failed = None;
        for command in commands {
            if let Command::Load(source) = command {
                answered += 1;
                failed = self.load(&source).err();
                if let Some(why) = &failed {
                    self.told.push(Event::text(EventKind::LoadFailed, why.clone()));
                }
            } else {
                self.apply(command);
            }
        }
        if asked {
            self.settle = SETTLE;
        }
        if self.visible || now.duration_since(self.last_turn) >= HIDDEN_TURN || answered > 0 {
            self.last_turn = now;
            self.draw(shared);
        }
        self.listen();
        self.plan();
        let mut s = shared.state();
        for event in self.told.drain(..) {
            s.tell(event);
        }
        if answered > 0 {
            s.progress.answered += answered;
            s.failed = failed;
        }
        s.progress.idle = self.settle == 0 && self.posts.is_empty() && !matches!(self.next, Next::Now) && {
            // (A timer about to fire may change the page; a caret's next blink is as far as half a second.)
            !matches!(self.next, Next::At(t) if t.saturating_duration_since(Instant::now()) < Duration::from_millis(30))
        };
    }

    /// The page asked for in the place of the one there, which stays when the new one cannot be opened.
    fn load(&mut self, source: &Source) -> Result<(), String> {
        if self.page.as_ref().is_some_and(|p| p.logic.is_some()) {
            // (A Froglet library runs one page at a time: the new one may be of the same.)
            self.page.take().expect("the page there").end();
        }
        let (w, h) = self.size();
        let css = (f64::from(w) / f64::from(self.scale), f64::from(h) / f64::from(self.scale));
        let (mut page, no_scripts) = Page::open(source, &self.options, css, self.scale, self.clip.clone())?;
        page.clock.opening.set(true);
        // The first frame lays the page out; its scripts start before the second, and see it as it is.
        let first = page.frame((w, h), self.scale).and_then(|()| page.frame((w, h), self.scale));
        page.clock.opening.set(false);
        page.clock.used.set(Duration::ZERO);
        if let Err(why) = first {
            page.end();
            return Err(why);
        }
        if let Some(old) = self.page.replace(page) {
            old.end();
        }
        self.painter.forget();
        self.held.clear();
        self.posts.clear();
        let page = self.page.as_mut().expect("the page just opened");
        self.title = page.view.document_title.clone().unwrap_or_default();
        self.told.push(Event::text(EventKind::Loaded, self.title.clone()));
        if let Some(why) = no_scripts {
            self.told.push(Event { value: 1, ..Event::text(EventKind::Console, why) });
        }
        if !self.focused {
            page.view.options.caret_blink = Duration::ZERO;
        }
        self.settle = SETTLE;
        Ok(())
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
            Command::Post(json) => {
                if self.posts.len() < MAX_POSTS {
                    self.posts.push_back(json);
                }
                return;
            }
            Command::Pointer { at: PointerAt::Down, .. } | Command::Key { action: keys::PRESS, .. } => self.gesture = Some(Instant::now()),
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
                }
            }
            Command::Visible(on) => {
                live.call_function(view, "__lily_visibility", if on { "visible" } else { "hidden" });
            }
            Command::Pointer { at: PointerAt::Leave, x, y, .. } => live.leave(view, (x, y)),
            Command::Pointer { at, x, y, button, mods } => {
                let kind = match at {
                    PointerAt::Down => PointerKind::Down,
                    PointerAt::Up => PointerKind::Up,
                    _ => PointerKind::Move,
                };
                live.pointer(view, host, Pointer { kind, x, y, button, notches: 0.0, shift: mods & keys::MOD_SHIFT != 0 }, mods);
            }
            Command::Wheel { x, y, dx, dy, pixels, mods } => {
                let unit = if pixels { WHEEL_PIXELS } else { 1.0 };
                // (GLFW's sign: positive up and left.)
                live.wheel(view, host, (x, y), (-f64::from(dx) / unit, -f64::from(dy) / unit), mods);
            }
            Command::Key { action, key, mods, text } => {
                if (340..=347).contains(&key) {
                    self.held.retain(|&k| k != key);
                    if action != keys::RELEASE {
                        self.held.push(key);
                    }
                }
                let key = crate::keys::shortcut(key, &text, mods);
                let text = if action == keys::RELEASE { String::new() } else { crate::keys::typed(&text, mods) };
                let mut chars = text.chars();
                let (first, more) = (chars.next(), chars.next().is_some());
                let taken = live.key(view, host, key, action, mods, first.filter(|_| !more));
                match first {
                    Some(_) if more && !taken => live.compose(view, host, &Composing::Commit { text }),
                    Some(c) if !more => live.text(view, host, u32::from(c)),
                    _ => {}
                }
            }
            Command::Text(text) => live.compose(view, host, &Composing::Commit { text }),
            Command::Compose { text, from, count } => live.compose(view, host, &Composing::Mark { text, from, count }),
            Command::Resize { .. } | Command::Clipboard(_) | Command::Post(_) | Command::Load(_) => {}
        }
    }

    /// One frame of the page, and its picture when it is another than the last.
    fn draw(&mut self, shared: &Shared) {
        let size = self.size();
        let Some(page) = &mut self.page else { return };
        if page.live.started() {
            while let Some(json) = self.posts.pop_front() {
                match page.logic {
                    Some(_) => page.live.call_function(&mut page.view, "__lily_message", &to_logic(&json)),
                    None => page.live.call_function(&mut page.view, "__lfe_post", &json),
                };
            }
        }
        self.settle = self.settle.saturating_sub(1);
        if let Err(why) = page.frame(size, self.scale) {
            // (The page as it was stays shown: the engine refused what it became.)
            self.told.push(Event { value: 2, ..Event::text(EventKind::Console, format!("the page could not be laid out: {why}")) });
            return;
        }
        if !self.visible {
            page.host.end_frame();
            return;
        }
        let clear = if self.options.transparent { 0 } else { 0xFFFF_FFFF };
        let changed = self.painter.draw(&page.list, &page.host.textures, size, self.scale, clear);
        page.host.end_frame();
        if changed.is_empty() {
            return;
        }
        let dirty: Vec<picture::Rect> = changed.iter().map(|r| picture::Rect { x: r[0], y: r[1], width: r[2], height: r[3] }).collect();
        shared.state().gallery.publish(self.painter.pixels(), size, self.scale, &dirty);
        let moves = page.moves();
        self.told.push(Event::value(EventKind::Frame, i32::from(moves)));
    }

    /// What the page says after its turn.
    fn listen(&mut self) {
        if let Some(text) = self.clip.take_copied() {
            self.told.push(Event::text(EventKind::Clipboard, text));
        }
        let Some(page) = &mut self.page else { return };
        for (channel, payload) in page.logic.iter().flat_map(|sent| std::mem::take(&mut *sent.borrow_mut())) {
            use lilyframe_host::json::quote;
            self.told.push(Event::text(EventKind::Message, format!("{{\"channel\":{},\"payload\":{}}}", quote(&channel), quote(&payload))));
        }
        if page.scripted && page.live.started() {
            let said = page.live.call_function(&mut page.view, "__lfe_take", "").unwrap_or_default();
            // (What a page makes of the prelude's functions is only text: what is no JSON is not passed on.)
            for json in said.lines().filter(|l| !l.is_empty() && lilyframe_host::json::parse_limited(l, 128).is_some()) {
                self.told.push(Event::text(EventKind::Message, json));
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
        if cursor != self.cursor {
            self.cursor = cursor;
            self.told.push(Event::text(EventKind::Cursor, cursor));
        }
        let caret = page.view.text_caret().map(|c| [c.place.x, c.place.y, c.place.w, c.place.h]);
        if caret != self.caret {
            self.caret = caret;
            self.told.push(Event { kind: EventKind::Caret, value: i32::from(caret.is_some()), place: caret.unwrap_or_default(), text: String::new() });
        }
        for url in page.live.take_opened().into_iter().take(16) {
            if let Some(url) = external::allowed(&url) {
                self.told.push(Event::text(EventKind::Open, url));
            }
        }
        let gone = page.live.take_navigation().and_then(|url| session::page_in_site(&url, &page.root));
        if let Some(to) = gone {
            self.navigate(to);
        }
    }

    /// The page goes to another of its site (a link, `location`).
    fn navigate(&mut self, page: String) {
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
        let answer = self.load(&Source::Folder { folder: root, page });
        if let Some(p) = &mut self.page {
            p._folder = folder;
        }
        if let Err(why) = answer {
            self.told.push(Event::text(EventKind::LoadFailed, why));
        }
    }

    /// When the page wants its next turn.
    fn plan(&mut self) {
        let Some(page) = &self.page else {
            self.next = Next::Never;
            self.settle = 0;
            return;
        };
        let now = Instant::now();
        let timer = page.live.next_wake();
        self.next = if !self.visible {
            self.settle = 0;
            if page.moves() || timer.is_some() { Next::At((self.last_turn + HIDDEN_TURN).max(timer.unwrap_or(now))) } else { Next::Never }
        } else if self.settle > 0 || page.moves() || !self.posts.is_empty() && page.scripted {
            Next::Now
        } else {
            match [page.view.wake_at(), timer].into_iter().flatten().min() {
                Some(t) if t <= now => Next::Now,
                Some(t) => Next::At(t),
                None => Next::Never,
            }
        };
    }
}

/// The picture's size in its own pixels.
pub fn pixels(width: u32, height: u32, scale: f32) -> (u32, u32) {
    let side = |v: u32| ((f64::from(v) * f64::from(scale)).round() as u32).max(1);
    (side(width), side(height))
}
