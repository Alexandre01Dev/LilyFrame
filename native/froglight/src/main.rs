//! FrogLight: a LilyFrame page in a FrogEngine window, in Rust, with no .NET and no NativeAOT in the process
//! (LILYFRAME_PLAN.md §2, `desktop-light`). The page is compiled in the process from its site (`--site <folder>`), or
//! comes compiled in a bundle (written by the C# host's `LilyFrameDesktop --bundle` until plan H4.5, which removed it;
//! bundles written before still open); the LilyFrame core (linked in) lays it out; the shared host logic (`lilyframe_host`) scrolls
//! it, restyles it, selects and edits its text; FrogEngine's C ABI (Engine.dll, Engine.dylib) opens the window and draws.
//!
//!   froglight <page.lfb> [--size WxH] [--scroll y] [--capture shot.bmp [--frames n]] [--memory] [--trim on|off]
//!             [--redraw needed|always] [--states on|off] [--scrollbar chrome|win11|win10|macos|linux|custom|mobile|none]
//!             [--color-scheme light|dark|system] [--reduced-motion on|off|system]
//!             [--system-bars shown|navigation|all]
//!             [--wheel chromium|instant|<px>|<pct>%] [--tab n] [--click x,y[;x,y…]] [--wheel-at x,y,n] [--key NAME]
//!             [--move x,y] [--hover x,y] [--press x,y] [--select-all] [--select-word-at x,y] [--select x0,y0,x1,y1]
//!             [--edit name=text] [--type text] [--stats] [--project <folder>]
//!             [--app-name <name>] [--app-id <id>] [--icon <file.png>]… [--channel <transport>]
//!             [--title-bar-overlay-color <css colour>] [--title-bar-overlay-symbol-color <css colour>]
//!   froglight --diff a.bmp b.png [--diff-out d.bmp] [--rows y0,y1]

// What this crate prints with `eprintln!`/`println!` (the diagnostic switches' lines, the profilers' reports) is also
// kept by the engine's black box (lilyframe_host::blackbox): these shadow the std macros in every module below.
macro_rules! eprintln {
    ($($arg:tt)*) => { ::lilyframe_host::lf_eprintln!($($arg)*) };
}
macro_rules! println {
    ($($arg:tt)*) => { ::lilyframe_host::lf_println!($($arg)*) };
}

mod app;
mod aot;
mod aot_scripts;
mod own_places;
mod package;
mod parts;
#[path = "../../lilyframe-jsbridge/src/image/deflate.rs"]
mod page_deflate;
// (The attribute below is cpuprof's: a module added above it must not take it, or FrogLight stops building elsewhere.)
mod batch;
#[cfg(target_os = "macos")]
mod beats;
#[cfg(all(windows, target_arch = "x86_64"))]
mod cpuprof;
/// FROGLIGHT_RENDERER=cpu: a window drawn on the CPU, without the engine or a graphics device.
#[cfg(windows)]
mod cpu;
/// What the CPU renderer draws again between two frames.
#[cfg(windows)]
mod damage;
mod diff;
mod electron;
#[cfg(windows)]
mod file_drag;
mod engine;
#[cfg(any(test, feature = "static-engine"))]
mod engine_linked;
mod frame_shots;
#[cfg(windows)]
mod heapprof;
mod host;
/// `--watch`: the page brought up to date at each save of its site's files.
mod hotreload;
mod launch;
/// `--hot <froglight_core.dll>`: FrogLight's code reloaded in this process after each build.
mod hot;
mod identity;
#[cfg_attr(not(feature = "inspector"), path = "inspector_off.rs")]
mod inspector;
mod js;
mod kept_pages;
mod media;
mod memmap;
mod memory_budget;
mod moving_rest;
mod order;
mod performance;
#[cfg(target_os = "macos")]
mod no_window;
#[cfg(target_os = "macos")]
mod meanwhile;
#[cfg(any(target_os = "macos", windows))]
mod tall;
#[cfg(target_os = "macos")]
mod page_wait;
mod webview;
mod renderer;
mod resident;
// The folder of the start-up snapshots checked as the JS code cache's is (one file for both).
#[path = "../../lilyframe-jsbridge/src/private_dir.rs"]
#[allow(dead_code)]
mod private_dir;
mod app_folder;
mod proc_server;
mod pointer_hold;
mod screen;
mod screen_room;
mod pwserve;
mod pwtest;
#[cfg_attr(not(all(feature = "web-views", target_os = "macos", target_arch = "aarch64")), path = "no_sites.rs")]
mod sites;
mod snapshot;
mod sys;
#[cfg(windows)]
mod touchpad;
// Android: the activity's arguments and window, and the fingers as the page's pointer, scroll and pinch (android.rs).
#[cfg(any(target_os = "android", target_os = "ios"))]
mod android;
#[cfg(windows)]
mod frames_out;
#[cfg(any(target_os = "macos", windows))]
mod first_screen;
#[cfg(test)]
mod test_host;
#[cfg(any(target_os = "macos", windows))]
mod held_page;
#[cfg(any(target_os = "macos", windows))]
mod kept_picture;
#[cfg(any(target_os = "macos", windows))]
mod view_out;
#[cfg(target_os = "macos")]
mod give_frames;
#[cfg(target_os = "macos")]
mod boards;
#[cfg(target_os = "macos")]
mod view_surface;
#[cfg(target_os = "macos")]
mod canvas_surfaces;
#[cfg(windows)]
#[path = "view_surface_win.rs"]
mod view_surface;
#[cfg(target_os = "macos")]
mod window_rest;
mod window_motion;
#[cfg(target_os = "macos")]
mod mac_text;
mod window_stats;
mod win_polish;

/// The profilers read Windows' stacks and PDBs (cpuprof.rs: x64 only): elsewhere they are absent, and asking for one
/// says so instead of linking kernel32 and dbghelp, which a Mac or a Linux machine does not have.
#[cfg(not(all(windows, target_arch = "x86_64")))]
mod cpuprof {
    pub fn start() {
        if std::env::var_os("FROG_CPU_PROFILE").is_some() {
            eprintln!("FROG_CPU_PROFILE: the CPU profiler is Windows x64 only; ignored");
        }
    }
    pub fn report() {}
}
#[cfg(not(windows))]
mod heapprof {
    pub fn on() -> bool {
        false
    }
    pub fn report() {
        if std::env::var_os("FROG_HEAP_PROFILE").is_some() {
            eprintln!("FROG_HEAP_PROFILE: the heap profiler is Windows only; ignored");
        }
    }
}

/// FROG_HEAP_PROFILE=1: where the Rust heap goes (heapprof.rs), printed at the end of a capture. Windows only; elsewhere
/// the system allocator as it is.
#[cfg(windows)]
#[global_allocator]
static HEAP: heapprof::Profiler = heapprof::Profiler;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use lilyframe_host::switches;
use lilyframe_host::composing::{Composing, TextCaret};
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scroll::ScrollBehavior;
use lilyframe_host::scrollbar::ScrollbarStyle;
use lilyframe_host::view::{CursorShape, ViewOptions};
use lilyframe_host::{Pointer, PointerKind, keys};

use crate::engine::{Engine, GlfwWindow, c};

#[derive(Debug, Clone, PartialEq)]
enum Event {
    Key(i32, i32, i32),
    Char(u32),
    Button(i32, i32, i32),
    Move(f64, f64),
    /// A wheel's notches: sideways (positive: left, as GLFW's) and up or down (positive: up).
    Scroll(f64, f64),
    /// The modifier keys held, before the wheel's notches (Windows: `sys::modifiers`).
    #[cfg(windows)]
    Modifiers(i32),
    /// A precise scroll (a trackpad): pixels sideways and down (positive: right, down), with the gesture's and the
    /// momentum's phases.
    Precise(f64, f64, u8, u8),
    /// A trackpad's pinch: its magnification, where the fingers are (window), its phase (window_scroll_event's codes).
    Pinch(f64, f64, f64, i32),
    /// What an input method did before a character is final; a key it had comes as one of these (`input_method_keys`).
    Compose(Composing),
    /// The key before was an input method's, which says no more of it; or it does what it does too.
    KeyTaken,
    KeyToo,
    /// The cursor left the window's content area: what it was over is over no more.
    Leave,
    /// The user asked for the definition of the word there (macOS: a harder press, or three fingers).
    #[cfg(target_os = "macos")]
    LookUp(f64, f64),
    /// The window resized; the picture (`picture_key`) the frame drawn from the resize callback presented at its new
    /// size, None when no such frame was drawn (outside the poll, or a resize that frame itself caused).
    Resize(Option<u64>),
}

thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    /// While the events are polled: a frame drawn from the resize callback (Windows keeps the thread in its modal
    /// loop, inside the poll, while the user drags the window's border).
    static LIVE_RESIZE: std::cell::Cell<Option<*mut dyn FnMut()>> = const { std::cell::Cell::new(None) };
    /// How many frames were drawn from the resize callback (reported at --exit-after).
    static LIVE_FRAMES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The picture the last frame drawn from the resize callback presented (set by it, taken by `on_resize`).
    static LIVE_PICTURE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// The engine's window_scroll_event, read inside the scroll callback (the event it describes is the one delivered).
    static SCROLL_EVENT: std::cell::Cell<Option<engine::ScrollEventFn>> = const { std::cell::Cell::new(None) };
}

fn push(e: Event) {
    EVENTS.with(|q| q.borrow_mut().push(e));
}

thread_local! {
    /// The caret of what takes text in the window, as the input method asks for it (None: nothing does).
    static TEXT_CARET: std::cell::Cell<Option<TextCaret>> = const { std::cell::Cell::new(None) };
    /// Whether the input method is composing a text.
    static COMPOSING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A window's input method (engine.rs, `window_text_input`): what it did is queued with the keys; where the caret is it
/// is told at once, as it was after the last turn.
unsafe extern "C" fn on_text_input(_: i32, what: i32, text: *const std::ffi::c_char, a: i32, b: i32, rect: *mut f64) -> i32 {
    match what {
        3 => push(Event::KeyTaken),
        4 => push(Event::KeyToo),
        5 => {
            let Some(caret) = TEXT_CARET.with(|c| c.get()).filter(|_| !rect.is_null()) else { return 0 };
            let p = caret.place;
            // SAFETY: the engine gives four doubles to write (its text_input_mac.h).
            unsafe { std::slice::from_raw_parts_mut(rect, 4) }.copy_from_slice(&[p.x, p.y, p.w, p.h].map(f64::from));
            return 1;
        }
        _ => {
            // SAFETY: a text of the engine's, valid during the call.
            let text = if text.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(text) }.to_string_lossy().into_owned() };
            if let Some(c) = Composing::from_engine(what, text, a, b) {
                COMPOSING.with(|now| now.set(matches!(&c, Composing::Mark { text, .. } if !text.is_empty())));
                push(Event::Compose(c));
            }
        }
    }
    0
}

/// The keys an input method had, made its own: a key is followed by what the input method did with it, and comes before
/// that as `Composing::Key`, then again as itself when it does what it does too (an arrow after an accent that waited).
fn input_method_keys(events: Vec<Event>) -> Vec<Event> {
    let its = |e: &Event| matches!(e, Event::Compose(..) | Event::KeyTaken | Event::KeyToo);
    if !events.iter().any(its) {
        return events;
    }
    let mut out = Vec::with_capacity(events.len());
    let mut events = events.into_iter().peekable();
    while let Some(e) = events.next() {
        match e {
            Event::Key(key, action, mods) if action != keys::RELEASE && events.peek().is_some_and(its) && !matches!(events.peek(), Some(Event::Compose(Composing::Key { .. }))) => {
                out.push(Event::Compose(Composing::Key { key, action, mods }));
                while let Some(e) = events.next_if(|e| its(e) && !matches!(e, Event::Compose(Composing::Key { .. }))) {
                    match e {
                        Event::KeyTaken => {}
                        Event::KeyToo => out.push(Event::Key(key, action, mods)),
                        e => out.push(e),
                    }
                }
            }
            Event::KeyTaken | Event::KeyToo => {}
            e => out.push(e),
        }
    }
    out
}

/// Input another process gave the page as its window's (a page host's view, macOS; a windowless browser's app,
/// unbound-cef's frames section on Windows; an Electron app's `sendInputEvent`): queued as the window's own; the modifiers a scroll or a pinch was made
/// with kept in `held_mods`.
fn push_given(input: lilyframe_host::view_link::Input, held_mods: &mut i32) {
    use lilyframe_host::view_link::Input as Given;
    match input {
        Given::Move { x, y } => push(Event::Move(x, y)),
        Given::Button { button, action, mods } => push(Event::Button(button, action, mods)),
        Given::Scroll { dx, dy, mods } => {
            *held_mods = mods;
            push(Event::Scroll(dx, dy));
        }
        Given::Precise { dx, dy, phase, momentum, mods } => {
            *held_mods = mods;
            push(Event::Precise(dx, dy, phase, momentum));
        }
        Given::Pinch { magnification, x, y, phase, mods } => {
            *held_mods = mods;
            push(Event::Pinch(magnification, x, y, phase));
        }
        Given::Key { key, action, mods, typed } => {
            push(Event::Key(key, action, mods));
            if let Some(c) = typed {
                push(Event::Char(c));
            }
        }
        Given::Char { codepoint } => push(Event::Char(codepoint)),
        Given::Compose(c) => push(Event::Compose(c)),
        Given::Leave => push(Event::Leave),
    }
}

/// The process's arguments, the program's name first: std::env's, or on Android those the activity gave
/// (android.rs: an app's process has no command line of its own).
fn process_args() -> Vec<String> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if let Some(args) = android::args() {
        return args;
    }
    // (`--hot <dll>` is the executable's, which hosts the DLL running this: not the page's.)
    let mut args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--hot") {
        args.drain(i..(i + 2).min(args.len()));
    }
    args
}

unsafe extern "C" fn on_key(_: *mut GlfwWindow, key: i32, _scancode: i32, action: i32, mods: i32) {
    push(Event::Key(key, action, mods));
}
unsafe extern "C" fn on_char(_: *mut GlfwWindow, cp: u32) {
    push(Event::Char(cp));
}
unsafe extern "C" fn on_button(_: *mut GlfwWindow, button: i32, action: i32, mods: i32) {
    push(Event::Button(button, action, mods));
}
unsafe extern "C" fn on_move(_: *mut GlfwWindow, x: f64, y: f64) {
    push(Event::Move(x, y));
}
unsafe extern "C" fn on_cursor_enter(_: *mut GlfwWindow, entered: i32) {
    if entered == 0 {
        push(Event::Leave);
    }
}
unsafe extern "C" fn on_scroll(_: *mut GlfwWindow, dx: f64, dy: f64) {
    // A trackpad's scroll as macOS gives it: its points 1:1 and its phases (GLFW's offsets are a tenth of them).
    if let Some(info) = SCROLL_EVENT.with(|f| f.get()) {
        let (mut px, mut py, mut flags) = (0.0, 0.0, 0);
        // SAFETY: the out pointers are valid; called while the event is delivered, as the export asks.
        if unsafe { info(&mut px, &mut py, &mut flags) } == 1 && flags & 1 == 1 {
            push(Event::Precise(-px, -py, ((flags >> 1) & 7) as u8, ((flags >> 4) & 7) as u8));
            return;
        }
    }
    // (Ctrl let go in another window: the wheel zoomed, or opened what a pinch opens, until the next key.)
    #[cfg(windows)]
    push(Event::Modifiers(sys::modifiers()));
    push(Event::Scroll(dx, dy));
}
unsafe extern "C" fn on_magnify(_: i32, magnification: f64, x: f64, y: f64, phase: i32) {
    push(Event::Pinch(magnification, x, y, phase));
}
unsafe extern "C" fn on_resize(_: i32, _: i32, _: i32) {
    // The page laid out and drawn at the new size now, not when the drag ends (until then Windows would show the last
    // frame stretched). Taken out while it runs: a resize it causes does not draw again inside it.
    let mut drawn = None;
    if let Some(redraw) = LIVE_RESIZE.with(|h| h.take()) {
        LIVE_PICTURE.with(|p| p.set(None));
        // SAFETY: set only around the poll, to a closure that outlives it (see the main loop).
        unsafe { (*redraw)() };
        LIVE_RESIZE.with(|h| h.set(Some(redraw)));
        drawn = LIVE_PICTURE.with(|p| p.take());
    }
    // (Pushed after the frame: a resize the frame itself caused comes first, not drawn. A picture is taken as the one on
    // screen only at the size it was drawn at, which its key holds.)
    push(Event::Resize(drawn));
}

/// `--bench scroll[:N]` or `--bench resize[:N]`: N frames measured (LilyFrameDesktop's bench).
#[derive(Debug, Clone, Copy, PartialEq)]
enum BenchKind {
    Scroll,
    Resize,
}

/// A bench running: what it moves, the frames it measured.
struct Bench {
    kind: BenchKind,
    frames: usize,
    started: bool,
    paint: Vec<f64>,
    between: Vec<f64>,
    last_start: Option<Instant>,
    direction: f32,
    width: i32,
    height: i32,
    /// The private working set's peak over the measured frames.
    peak_private_ws: usize,
    /// The private working set at rest when the bench started (after the at-rest trim, unless `--trim off`).
    rest_private_ws: Option<usize>,
    /// How many times the view had read its display list and planned its paint order when the bench started, and the
    /// time planning had taken.
    plans_at_start: (u64, u64, f64),
}

impl Bench {
    fn report(&self, size: (i32, i32)) -> String {
        fn stats(v: &[f64]) -> String {
            let mut s = v.to_vec();
            s.sort_by(f64::total_cmp);
            let rank = |p: f64| s[((p * s.len() as f64).ceil() as usize).clamp(1, s.len()) - 1];
            let mean = s.iter().sum::<f64>() / s.len().max(1) as f64;
            format!(
                "median {:.2} ms, p90 {:.2}, p99 {:.2}, max {:.2}, mean {:.2}",
                rank(0.5),
                rank(0.9),
                rank(0.99),
                s.last().copied().unwrap_or(0.0),
                mean
            )
        }
        let over = |v: &[f64], ms: f64| v.iter().filter(|&&x| x > ms).count();
        let (peak_ws, peak_private) = sys::peak_memory();
        let private_ws = sys::private_working_set();
        format!(
            "bench {}: {} frames, window {}x{}{}\n  paint per frame: {}\n  frame to frame: {}\n  frames over 16.7 ms: {} (paint {}), over 33 ms: {} (paint {})\n  private working set: peak {}, at the end {} (Task Manager's Memory)\n  peak working set {}, peak private bytes {}",
            if self.kind == BenchKind::Scroll { "scroll" } else { "resize" },
            self.paint.len(),
            size.0,
            size.1,
            match self.rest_private_ws {
                Some(rest) => format!(", from rest after the at-rest trim (private working set {})", sys::mb(rest)),
                None => ", without the at-rest trim (--trim off)".to_string(),
            },
            stats(&self.paint),
            stats(&self.between),
            over(&self.between, 16.7),
            over(&self.paint, 16.7),
            over(&self.between, 33.0),
            over(&self.paint, 33.0),
            sys::mb(self.peak_private_ws),
            sys::mb(private_ws),
            sys::mb(peak_ws),
            sys::mb(peak_private)
        )
    }
}

#[derive(Debug, Clone)]
enum Step {
    Click(f32, f32),
    /// The system's context menu there, said and not opened; what is chosen in it, by its title or its action. And the
    /// definition of the word there.
    #[cfg(target_os = "macos")]
    ContextMenu(f32, f32, Option<String>),
    #[cfg(target_os = "macos")]
    LookUp(f32, f32),
    Wheel(f32, f32, f32),
    /// A key pressed and released, with these modifiers (GLFW's).
    Key(i32, i32),
    /// A trackpad gesture put in the application's queue (engine_debug_post_scroll): `count` events of `px` pixels
    /// (positive: down), then a momentum from `first` pixels decaying over `momentum` events; held: the fingers stay
    /// (no end, no momentum).
    Trackpad(f32, u32, f32, u32, bool),
    /// A trackpad pinch to `scale` in `steps` events at the window's centre or at --pinch-at
    /// (engine_debug_post_magnify); held: the fingers stay on (no "ended" phase).
    Pinch(f32, u32, bool),
    Move(f32, f32),
    /// Text typed, character after character (each its key down, its character, its key up).
    Type(String),
    /// Two clicks in a row (a double click), or one of the right button (the context menu).
    DoubleClick(f32, f32),
    RightClick(f32, f32),
    /// The left button pressed at the first point, the pointer moved to the second in steps, released there.
    Drag(f32, f32, f32, f32),
    /// The page laid out from now on at this size in the window (a window resized, for a hidden capture).
    Viewport(f32, f32),
    /// The window itself resized to this client size (as the user resizing it).
    Window(i32, i32),
    /// The next step waits this many milliseconds (what a person takes between two actions).
    Wait(f64),
    /// The menu bar's item at this path of titles (`View>Command Palette...`), chosen as with the mouse (macOS).
    Menu(String),
    /// The window's picture as the next frame draws it, into this file (a BMP), the run going on: a scenario's stages
    /// captured in one run (`--capture` is its end).
    Shot(String),
}

struct Args {
    /// `--steps-after ms`: the scripted steps wait until this long after the start (a page's scripts setting up).
    steps_after: f64,
    bundle: Option<String>,
    size: Option<(i32, i32)>,
    scroll: Option<f32>,
    capture: Option<String>,
    /// `--watch`: the site's files watched, the page brought up to date at each save (hotreload.rs).
    watch: bool,
    launch: launch::Options,
    build: Option<String>,
    /// The configuration files `--build` takes in the bundle though its page names none.
    carry: Vec<String>,
    package: Option<package::Mode>,
    lite: bool,
    auto_profile: bool,
    min_runtime: Option<String>,
    with_js: bool,
    /// `--js`: the script engine a modular application takes, or none, whatever its page seems to need (parts.rs).
    js: Option<Option<parts::Engine>>,
    /// `--with-inspector`: a modular application keeps the inspector though its manifest opens it in no way.
    with_inspector: bool,
    with_angle: bool,
    /// `--watch-capture <shot.bmp>`: after each change brought up, the window captured there.
    watch_capture: Option<String>,
    /// `--fletvm <runner library>` (else FROGLIGHT_FLETVM): a Froglet page's logic run from its bytecode
    /// (`<site>/.lily/froglet/<name>.fletbc`, `frog build --bytecode`) by FletVm's page runner, built as a library
    /// (`frog build --lib Tools/FletVm/PageLogic.flet --name fletvm_page`), in place of its native library: with
    /// --watch, each new build of the logic is reloaded in the window. For development.
    fletvm: Option<String>,
    /// `--fletvm-only <runner library>`: the same runner, and nothing else: the logic runs from its bytecode or not at
    /// all, never as native code, and is given none of the user's grants. So it needs no `froglet-native`: what it may do
    /// is what the runner lets it. A browser's, whose runner has no files, environment, processes or network
    /// (unbound-web's flet:// pages).
    fletvm_only: bool,
    /// `--site <folder>`: the page compiled in the process by the Rust compiler (no bundle, no .NET).
    site: Option<String>,
    /// `--keep-compiled`: where what the page's compilation leaves for its next load is kept (kept_pages.rs).
    keep_compiled: Option<kept_pages::Page>,
    /// `--channel <transport>` (else FROGLIGHT_CHANNEL): where a Froglet page's sends go, in place of its script's
    /// `data-channel` (lilyframe-host's froglet_fetch.rs): `fetch:http://127.0.0.1:<port>/<path>` for the server of
    /// the tool that opened it. Its token, when the page's `data-fetch-token` names a header for one, comes from the
    /// variable FROGLIGHT_FETCH_TOKEN only: a command line is readable by other users on some systems.
    channel: Option<String>,
    /// `--app`: the site shown as an installed app (`lilyframe_host::open_app`): its manifest's display mode, and with a
    /// Window Controls Overlay its own title bar beside the window's buttons (`app::AppChrome`).
    app: bool,
    /// Without `--no-context-menu`: a right click opens the system's menu, where the page does not cancel its event.
    context_menu: bool,
    /// `--app-name`, `--app-id`, `--icon <png>` (repeated, one file a size): the app's name (macOS's menu bar), its id
    /// (Windows' task-bar group, Linux's window class) and its icon (the Dock, each window on Windows and X11), over
    /// what an app's manifest says (identity.rs).
    app_name: Option<String>,
    app_id: Option<String>,
    icons: Vec<String>,
    /// `--title-bar-overlay-color`, `--title-bar-overlay-symbol-color` (CSS colours): with `--app`, the overlay's colour
    /// under the window's buttons and their symbols' (Electron's titleBarOverlay `color`, `symbolColor`), over the page's
    /// theme colour and the contrasting ink; `#00000000` for none, the page showing through.
    overlay_color: Option<u32>,
    overlay_symbol_color: Option<u32>,
    /// `--project <folder>`: where the project's `project.pad` or `froglet.fletproj` is looked for (at or above), for the
    /// optional modules it turns on (`frog add lilyframe.jsbridge`); by default the site's folder, or the bundle's.
    project: Option<String>,
    /// `--project-frog <frog>`, `--project-dir`, `--project-mode new|config`, `--project-folder`, `--project-name`,
    /// `--project-result <file>`: with `--app --grant project`, the frog its page may run (std.project) and for what;
    /// given by `frog new --gui` / `frog config --gui`.
    project_window: ProjectWindowArgs,
    /// `--unbound-launcher <unbound-electron.js>`, `--unbound-node <node>`: with `--app --grant unbound`, the launcher its
    /// page may start Electron apps' code on (std.unbound: Scalpel) and the Node that runs it (`node` on PATH by default).
    unbound: UnboundArgs,
    page: String,
    /// `--page` was given: an application's bundle opens on that page of its site, not on its first one (`navigate`).
    page_named: bool,
    /// `--eval <function>`: one of the page's functions called once its scripts ran (`runScenario`).
    eval: Option<String>,
    /// `--capture-steps <prefix>`: a capture at each console message `TODO-STEP <name>` (<prefix>-<name>.bmp).
    capture_steps: Option<String>,
    frames: u64,
    memory: bool,
    /// `--memory-budget <MB>`: the memory budget (lilyframe-host's `memory`); 0 turns it off. Else
    /// FROG_MEMORY_BUDGET_MB, then the device's default.
    memory_budget: Option<String>,
    trim: bool,
    redraw_always: bool,
    states: bool,
    /// --page-zoom on|off: the page can be zoomed (Ctrl and the wheel, Ctrl + - 0) and magnified by the pinch;
    /// --pinch-zoom on|off: the trackpad's pinch magnifies it as a browser's does, its layout kept (the page hears it
    /// first, as a wheel with Ctrl held); --wheel-zoom on|off: Ctrl and the wheel zoom it (off, as an Electron app's
    /// window: the keys still do); --zoom <percent>: the zoom it opens at; --pinch-at x,y: where --pinch happens (the
    /// window's centre by default).
    page_zoom: bool,
    pinch_zoom: bool,
    wheel_zoom: bool,
    web_views_near: bool,
    zoom: Option<f32>,
    /// `--layout-width device|<px>`: on a phone or a tablet, the page laid out at the screen's width (`device`) or at a
    /// desktop width shown scaled down to it (the "desktop scaled" mode), over what the page's `<meta name="viewport">`
    /// and the app's manifest say. Some(None) is `device`.
    layout_width: Option<Option<f64>>,
    /// The process's emoji face. Without an override, use the system fallback.
    emoji_font: Option<String>,
    /// `--device mobile|tablet|desktop`: the form factor pages are told (`data-form-factor`, and a finger's pointer for
    /// mobile and tablet: `pointer: coarse`, `hover: none`), to try a site's phone layout on a desktop.
    device: Option<&'static str>,
    /// `--platform android|ios|windows|macos|linux|web`: the platform pages are told (`data-platform`).
    platform: Option<&'static str>,
    pinch_at: Option<(f64, f64)>,
    /// --trackpad px,count,x: the gesture is sideways.
    trackpad_sideways: bool,
    scrollbar: Option<ScrollbarStyle>,
    /// `--system-bars shown|navigation|all`: the system bars a phone keeps (Android), the user's choice over the page's
    /// `<meta name="system-bars">` and its manifest's `display: fullscreen`. (A desktop has none: read on Android only.)
    #[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
    system_bars: Option<lilyframe_host::app_window::SystemBars>,
    wheel: Option<ScrollBehavior>,
    tabs: u32,
    steps: Vec<Step>,
    hover: Option<(f32, f32)>,
    press: Option<(f32, f32)>,
    select_all: bool,
    select_word_at: Option<(f32, f32)>,
    select: Option<(f32, f32, f32, f32)>,
    edit: Option<(String, String)>,
    type_text: Option<String>,
    stats: bool,
    hidden: bool,
    /// --resident: the page kept when its window closes, shown again by the next start (resident.rs); --quit-resident:
    /// the FrogLight kept for this site and page ended.
    resident: bool,
    quit_resident: bool,
    /// Run the page's scripts through the JS bridge (--scripts off: the page as compiled).
    scripts: bool,
    /// `--net off|site|*|<origin>,…`: the network the page's scripts may reach (the bridge's `net` capability) over
    /// what the project's manifest grants (its `capability net …` lines); by default only the page's own site.
    net: Option<String>,
    /// `--net-local <port>[,<port>…]`: this machine's loopback (127.0.0.1, ::1, `localhost` resolving and connecting to
    /// the loopback only) on these ports, and nothing else of the machine or the local network (the bridge's `net`
    /// capability's `loopbackPorts`, `net_local_ports`).
    net_local: Vec<u16>,
    /// `--grant fs=<folder>[;<folder>…],fs-read=<folder>[;…],pty,clipboard-read,clipboard-write,trusted-bytecode,open-external`: what the
    /// user grants the page (lilyframe-host's `grants.rs`); nothing by default, whatever the page's path.
    grant: lilyframe_host::grants::Grants,
    /// --inspect: the inspector open from the start (inspector.rs, docs/inspector.md); F12 opens it at any time.
    inspect: bool,
    /// `--inspect-port <port>` (or LILY_INSPECT_PORT): the inspector's protocol served to agents on the loopback
    /// interface, the inspector open or not (docs/inspector.md, "Plugins and agents"); 0: any free port.
    inspect_port: Option<u16>,
    /// --inspector-window: this FrogLight is another's inspector in a window of its own (inspector.rs's `RemoteUi`),
    /// started by it with its endpoint in LILY_INSPECTOR_REMOTE.
    inspector_window: bool,
    /// `--inspector off|program|keys`: what opens the inspector in the window (inspector.rs `Access`), whatever the app's
    /// manifest or its program says.
    inspector: Option<inspector::Access>,
    self_test: bool,
    exit_after: Option<f64>,
    bench: Option<(BenchKind, usize)>,
    /// `--bench …:away`: the pointer left outside the window (no :hover at all while it runs).
    bench_away: bool,
    /// The engine backend asked for (engine_request_backend: 0 OpenGL, 1 Vulkan, 2 Metal, 3 Direct3D 12, 4 Direct3D 11);
    /// None: the platform's lightest, Direct3D 11 on Windows and Metal on macOS, where the engine has them.
    renderer: Option<i32>,
    /// `--renderer cpu`: the window drawn on the CPU (cpu.rs, Windows), as FROGLIGHT_RENDERER=cpu, for this process alone
    /// (the variable would reach every FrogLight it starts).
    #[cfg_attr(not(windows), allow(dead_code))]
    cpu: bool,
    memory_profile: bool,
    /// Images uploaded no larger than they are drawn (--images displayed).
    images_displayed: bool,
    /// `--batch <plan>`: the fidelity bench's fast mode (batch.rs).
    batch: Option<String>,
    /// `--electron <endpoint>` and `--electron-window <id>`: this window is an Electron app's BrowserWindow, driven by
    /// its main process over that link (electron.rs; the token in UNBOUND_ELECTRON_TOKEN).
    electron: Option<String>,
    electron_window: u64,
    prepare_window: bool,
    /// `--warm`, with `--prepare-window`: no page is awaited yet, there is time to lay one out (`lay_out_warm`).
    warm: bool,
    /// `--view-out <socket>` (macOS): this window is a WebContentsView's page host, its page shown by the window its view
    /// is in, which connects to that socket (view_out.rs); its own window is never shown.
    view_out: Option<String>,
    /// `--give-frames <fd>,<service>` (macOS): the page's frames given one by one to the program that started this one, in
    /// surfaces both see (give_frames.rs); no window.
    give_frames: Option<String>,
    /// `--frames-out <name>` (Windows): this hidden window's frames handed to the process that made the shared section
    /// `name` (frames_out.rs: unbound-cef's windowless browsers).
    frames_out: Option<String>,
    /// `--frames-rate <n>`: the most frames a second `--frames-out` hands over (the host's; none: as drawn).
    frames_rate: Option<f64>,
    /// `--test <file.flet | folder>`: the page tested through the Playwright-named API of pwtest.rs, hidden, off screen.
    test: Option<String>,
    /// `--test-grep <text>`: only the tests whose name holds it; `--test-list`: the tests listed, none run;
    /// `--test-reporter jsonl`: events as `PWTEST {json}` lines (the Studio's).
    test_grep: Option<String>,
    test_list: bool,
    test_json: bool,
    /// `--test-isolation file`: one page for the whole file (default `test`: a fresh page for each test).
    test_isolate: bool,
    /// `--test-serve`: a FrogLight kept on for tests (pwserve.rs); `--test-server`: this --test sent to it;
    /// `--test-addr`: where (127.0.0.1:7979).
    test_serve: bool,
    test_server: bool,
    test_addr: String,
    /// `--test-workers n`: that many servers run the files at once (started if they are not on); `--test-watch`: run
    /// again each time the site or a test changes.
    test_workers: usize,
    test_watch: bool,
}

/// A `--key` / `--chord` value (`enter`, `ctrl+backquote`, `cmd+p`): its key and modifiers. Every part must be a
/// modifier or a key: `cmd+p` was read as a bare `p` while `cmd` was no modifier's name, and typed a `p` in the page.
fn chord_of(value: &str) -> Result<(i32, i32), String> {
    let mut mods = 0;
    let mut key = None;
    for part in value.split('+') {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= keys::MOD_CONTROL,
            "shift" => mods |= keys::MOD_SHIFT,
            "alt" | "option" | "opt" => mods |= keys::MOD_ALT,
            "meta" | "super" | "win" | "cmd" | "command" => mods |= keys::MOD_SUPER,
            _ => match (key, key_code(part)) {
                (None, Some(k)) => key = Some(k),
                (Some(_), Some(_)) => return Err(format!("--key {value}: two keys")),
                (_, None) => return Err(format!("--key {value}: no key or modifier is called '{part}'")),
            },
        }
    }
    Ok((key.ok_or_else(|| format!("--key {value}: no key"))?, mods))
}

fn key_code(name: &str) -> Option<i32> {
    Some(match name.to_ascii_lowercase().as_str() {
        "escape" => keys::ESCAPE,
        "enter" => keys::ENTER,
        "tab" => keys::TAB,
        "space" => keys::SPACE,
        "down" => keys::DOWN,
        "up" => keys::UP,
        "left" => keys::LEFT,
        "right" => keys::RIGHT,
        "page_down" | "pagedown" => keys::PAGE_DOWN,
        "page_up" | "pageup" => keys::PAGE_UP,
        "home" => keys::HOME,
        "end" => keys::END,
        "backspace" => keys::BACKSPACE,
        "delete" => keys::DELETE,
        "insert" => 260,
        "comma" | "," => 44,
        "minus" | "-" => 45,
        "period" | "." => 46,
        "slash" | "/" => 47,
        "backquote" | "`" => 96,
        "bracketleft" | "[" => 91,
        "bracketright" | "]" => 93,
        "equal" | "=" => 61,
        "semicolon" | ";" => 59,
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.as_bytes()[0].to_ascii_uppercase() as i32,
        s if s.len() >= 2 && s.starts_with('f') && s[1..].parse::<i32>().is_ok_and(|n| (1..=24).contains(&n)) => {
            290 + s[1..].parse::<i32>().unwrap() - 1
        }
        _ => return None,
    })
}

/// The GLFW key that types a character on a US layout (letters, digits, space), 0 for any other (typed text).
/// A key or a chord as Playwright names them ("Enter", "Control+A", "ArrowDown", "Shift+Tab", "a").
fn playwright_chord(v: &str) -> Option<(i32, i32)> {
    let mut mods = 0;
    let mut key = None;
    let parts: Vec<&str> = if v == "+" { vec!["+"] } else { v.split('+').collect() };
    for part in parts {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= keys::MOD_CONTROL,
            "controlormeta" => mods |= if cfg!(target_os = "macos") { keys::MOD_SUPER } else { keys::MOD_CONTROL },
            "shift" => mods |= keys::MOD_SHIFT,
            "alt" => mods |= keys::MOD_ALT,
            "meta" | "super" | "win" => mods |= keys::MOD_SUPER,
            p => key = key_code(p.strip_prefix("arrow").unwrap_or(p)),
        }
    }
    key.map(|k| (k, mods))
}

fn key_of_char(c: char) -> i32 {
    match c {
        'a'..='z' | 'A'..='Z' => c.to_ascii_uppercase() as i32,
        '0'..='9' | ' ' => c as i32,
        _ => 0,
    }
}

/// The capabilities FrogLight declares to the bridge for the page's world: what is granted (`grants`: the command line's
/// `--grant` and, once the user approved it, what the project's manifest asks for, `localNetwork` never among it), as
/// lines rebuilt by lilyframe-host (the manifest's own text is never given to the bridge: the network audit's C1,
/// 2026-11-25), then `--net` as one more line, which replaces the manifest's: `off` takes the network away, `site` (the
/// default) adds nothing, `*` grants every origin but the local network, `https://a,https://b` those origins. An
/// iframe's world is declared nothing.
fn capabilities(grants: &lilyframe_host::grants::Grants, net: Option<&str>) -> String {
    let mut text = grants.bridge_lines();
    match net.map(str::trim) {
        None | Some("site") | Some("") => {}
        Some(origins) => {
            let words: Vec<&str> = origins.split(',').map(str::trim).filter(|o| !o.is_empty()).collect();
            text.push_str(&format!("\ncapability net {}\n", words.join(" ")));
        }
    }
    text
}

/// `--net-local`'s ports (`8770` or `8770,8771`): each a port from 1 to 65535, or an error that says what is expected.
fn net_local_ports(text: &str) -> Result<Vec<u16>, String> {
    let ports: Vec<u16> = text
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| p.parse::<u16>().ok().filter(|&n| n > 0).ok_or_else(|| format!("--net-local <port>[,<port>…]: '{p}' is not a port (1 to 65535)")))
        .collect::<Result<_, _>>()?;
    if ports.is_empty() {
        return Err("--net-local <port>[,<port>…]: no port given".to_owned());
    }
    Ok(ports)
}

/// The capabilities (`capabilities`) with `--net-local`'s ports: the loopback on them (the bridge's `loopbackPorts`),
/// added to the `net` line that stands (the manifest's or `--net`'s), else a line of its own; `--net off` keeps the
/// loopback ports alone. Nothing else of the machine or the local network: no LAN address, no other port.
fn with_net_local(mut text: String, ports: &[u16]) -> String {
    if ports.is_empty() {
        return text;
    }
    let word = format!("loopbackPorts={}", ports.iter().map(u16::to_string).collect::<Vec<_>>().join(","));
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let standing = lines.iter().rposition(|l| l.split_whitespace().take(2).eq(["capability", "net"]));
    match standing {
        Some(at) if lines[at].split_whitespace().nth(2) != Some("off") => {
            lines[at] = format!("{} {word}", lines[at].trim_end());
            text = lines.join("\n");
            text.push('\n');
        }
        _ => text.push_str(&format!("\ncapability net {word}\n")),
    }
    text
}

/// FrogLight's `--project-*` options: what frog's project window (std.project) may have frog do.
#[derive(Default, Clone)]
struct ProjectWindowArgs {
    frog: Option<String>,
    directory: Option<String>,
    mode: Option<String>,
    folder: String,
    name: String,
    result: Option<String>,
    /// `--project-root`: the project the browser's `library-add` adds to (the one frog found around its folder).
    root: Option<String>,
}

impl ProjectWindowArgs {
    /// The access std.project's host gets: None (said why) without `--project-frog`, or for an option that is not one.
    fn access(&self) -> Option<lilyframe_host::froglet::project::ProjectAccess> {
        use lilyframe_host::froglet::project::{Mode, ProjectAccess};
        let Some(frog) = &self.frog else {
            eprintln!("froglight: `project` needs the frog to run (--project-frog <absolute path>): not granted");
            return None;
        };
        let mode = match Mode::parse(self.mode.as_deref().unwrap_or("new")) {
            Some(mode) => mode,
            None => {
                eprintln!("froglight: --project-mode is new, config or browse: `project` not granted");
                return None;
            }
        };
        let directory = match &self.directory {
            Some(d) => std::path::PathBuf::from(d),
            None => std::env::current_dir().unwrap_or_default(),
        };
        let result = self.result.as_ref().map(std::path::PathBuf::from);
        let access = ProjectAccess::new(std::path::Path::new(frog), &directory, mode, &self.folder, &self.name, result)
            .and_then(|a| a.with_project_root(self.root.as_deref().map(std::path::Path::new)));
        match access {
            Ok(access) => Some(access),
            Err(why) => {
                eprintln!("{why} `project` not granted");
                None
            }
        }
    }
}

/// The `--unbound-*` options of this process, set once parsed (every page's world, the CPU renderer's included, reads them).
static UNBOUND_ARGS: std::sync::OnceLock<UnboundArgs> = std::sync::OnceLock::new();

/// FrogLight's `--unbound-*` options: what Scalpel's std.unbound may start.
#[derive(Default, Clone)]
struct UnboundArgs {
    launcher: Option<String>,
    node: Option<String>,
}

impl UnboundArgs {
    /// The access std.unbound's host gets: None (said why) without `--unbound-launcher`, or for a launcher or a Node
    /// that is not one. FrogLight, its engine and its JS bridge as this process finds them are given to the runs.
    fn access(&self) -> Option<lilyframe_host::froglet::unbound::UnboundAccess> {
        let Some(launcher) = &self.launcher else {
            eprintln!("froglight: `unbound` needs unbound-electron's launcher (--unbound-launcher <absolute path to bin/unbound-electron.js>): not granted");
            return None;
        };
        let access = lilyframe_host::froglet::unbound::UnboundAccess::new(
            std::path::Path::new(launcher),
            self.node.as_deref().map(std::path::Path::new),
        );
        match access {
            Ok(access) => {
                let froglight = std::env::current_exe().ok();
                let bridge = std::env::var_os("FROG_JSBRIDGE").filter(|p| !p.is_empty()).map(std::path::PathBuf::from).or_else(|| {
                    let dir = froglight.as_ref()?.parent()?.to_path_buf();
                    // (The V8 build first, `lilyframe_jsbridge_v8`, when it sits beside: an app's pages may need
                    // WebAssembly or a regular expression QuickJS lacks; the QuickJS build after it.)
                    [
                        "lilyframe_jsbridge_v8.dll",
                        "liblilyframe_jsbridge_v8.dylib",
                        "liblilyframe_jsbridge_v8.so",
                        "lilyframe_jsbridge.dll",
                        "liblilyframe_jsbridge.dylib",
                        "liblilyframe_jsbridge.so",
                    ]
                    .iter()
                    .map(|n| dir.join(n))
                    .find(|p| p.exists())
                });
                Some(access.with_binaries(froglight, engine::find(), bridge))
            }
            Err(why) => {
                eprintln!("{why} `unbound` not granted");
                None
            }
        }
    }
}

/// The access std.unbound's host is given: only with `--grant unbound` (by name), only for an app (`--app`), and only
/// for the launcher `--unbound-launcher` names (`UnboundArgs::access`). None otherwise, saying why.
fn unbound_access(
    grants: &lilyframe_host::grants::Grants,
    app: bool,
    unbound: Option<&UnboundArgs>,
) -> Option<lilyframe_host::froglet::unbound::UnboundAccess> {
    if !grants.unbound {
        return None;
    }
    if !app {
        eprintln!("froglight: `unbound` is for an app (--app), not a site's page: the page does not start an app's code");
        return None;
    }
    let Some(unbound) = unbound else {
        eprintln!("froglight: `unbound` needs unbound-electron's launcher (--unbound-launcher): not granted");
        return None;
    };
    unbound.access()
}

/// The access std.project's host is given: only with `--grant project` (by name), only for an app (`--app`), and
/// only for the one frog `--project-frog` names (`ProjectWindowArgs::access`). None otherwise, saying why.
fn project_access(
    grants: &lilyframe_host::grants::Grants,
    app: bool,
    project: Option<&ProjectWindowArgs>,
) -> Option<lilyframe_host::froglet::project::ProjectAccess> {
    if !grants.project {
        return None;
    }
    if !app {
        eprintln!("froglight: `project` is for an app (--app), not a site's page: the page does not run frog");
        return None;
    }
    project.and_then(ProjectWindowArgs::access)
}
/// The page's Froglet logic as its world: the library its site's build put in `<site>/.lily/froglet/` (lilyframe-host's
/// froglet.rs), loaded only when `froglet-native` is granted. None, said on the standard error, otherwise: not granted,
/// no site folder (a bundle carries no native code), no library or a broken one.
/// A page opened on the thread `run` starts for it, handed to the main thread once, whole.
struct OpenedElsewhere<T>(T);

// SAFETY: what the page thread made (its LiveSite, its View with their Rc's, the core's document behind its pointer)
// is reachable from this value alone and moved once, at the join: the thread has ended then, its thread-locals with it
// (the host's are caches of their own values: rounded corners, text waves; the core keeps none outside its tests), so
// no Rc is shared with anything still running on the other side, and the join orders the two threads' accesses.
unsafe impl<T> Send for OpenedElsewhere<T> {}

/// Whether the pictures of the page at rest may be put away in a file (`images::never_on_disk`): the main process's word,
/// which says no for a session in memory (a private window's) and for a page sent `no-store`. A view's page of which
/// nothing is said keeps them in memory.
fn rests_on_disk(said: Option<bool>, view: bool) -> bool {
    said.unwrap_or(!view)
}

// Only a directly file-backed BrowserWindow. The app can name a local file through its own
// protocol (e.g. vscode-file). A handler's spool, the network and older, ambiguous INITs stay serial.
fn local_electron_init(init: &lilyframe_host::json::Json) -> bool {
    use lilyframe_host::json::Json;
    init.get("network").and_then(Json::boolean) == Some(false)
        && init.get("schemeSite").is_none_or(Json::is_null)
        && init.get("url").and_then(Json::str).is_some_and(|url| {
            url.starts_with("file:///") || lilyframe_host::electron::own_scheme(url)
        })
}

/// A site's page opened and compiled (an app's window with its manifest's title bar, `--app`; an Electron window's with
/// the title bar its main process gave): what `run` waits for before the window shows the page.
#[allow(clippy::too_many_arguments)]
fn open_page(
    site: &str,
    page: &str,
    size: (i32, i32),
    app: bool,
    overlay: bool,
    colors: (Option<u32>, Option<u32>),
    options: ViewOptions,
    electron_title_bar: Option<&electron::TitleBar>,
) -> Result<lilyframe_host::Opened, String> {
    let mut opened = lilyframe_host::failed::opening(Some(options.clone()), (size.0.into(), size.1.into()), || {
        open_whole_page(site, page, size, app, overlay, colors, options, electron_title_bar)
    })?;
    if opened.view.has_failed() {
        opened.view.app_window = electron_title_bar.map(electron::TitleBar::app_window);
    }
    Ok(opened)
}

#[allow(clippy::too_many_arguments)]
fn open_whole_page(
    site: &str,
    page: &str,
    (w, h): (i32, i32),
    app: bool,
    overlay: bool,
    (color, symbol_color): (Option<u32>, Option<u32>),
    options: ViewOptions,
    electron_title_bar: Option<&electron::TitleBar>,
) -> Result<lilyframe_host::Opened, String> {
    if !app && electron_title_bar.is_none() {
        return lilyframe_host::open_site(site, page, w as f64, h as f64, Some(options));
    }
    match electron_title_bar {
        Some(bar) => {
            if !overlay {
                eprintln!("froglight: this engine cannot give the window's title bar to the page: the window keeps the system's");
            }
            lilyframe_host::open_app_as(site, page, w as f64, h as f64, Some(options), overlay, |_| Some(bar.app_window()))
        }
        None => lilyframe_host::open_app_as(site, page, w as f64, h as f64, Some(options), overlay, |live| {
            let mut app = live.app_manifest().map(lilyframe_host::app_window::AppWindow::new)?;
            if color.is_some() || symbol_color.is_some() {
                app.options = Some(lilyframe_host::app_window::TitleBarOptions {
                    page_overlay: true,
                    system_buttons: true,
                    color,
                    symbol_color,
                    ..Default::default()
                });
            }
            Some(app)
        }),
    }
}

/// `--fletvm` (else FROGLIGHT_FLETVM), for a Froglet page: FletVm's page runner, which runs the page's logic from its
/// bytecode (`froglet_world`). Set once, by main.
static FLETVM: std::sync::OnceLock<String> = std::sync::OnceLock::new();
/// `--fletvm-only`: that runner is the only way the logic runs (`froglet_world`).
static FLETVM_ONLY: std::sync::OnceLock<()> = std::sync::OnceLock::new();

/// Where a Froglet page's sends go: its script's data-channel and data-route-* (as the web build's runtime reads them),
/// the host's --channel (else FROGLIGHT_CHANNEL) in place of the data-channel (a relative fetch: URL has no meaning for a
/// page read from a folder). The token its fetch requests carry, in the header its data-fetch-token names, comes from
/// FROGLIGHT_FETCH_TOKEN: a page read from a folder has no #token= in its address, and an environment variable stays out
/// of the process list.
fn froglet_channels(document: Option<&str>, args: &Args) -> lilyframe_host::froglet_fetch::Channels {
    channels_of(document, args.channel.clone())
}

/// `froglet_channels`, `channel` being --channel's.
fn channels_of(document: Option<&str>, channel: Option<String>) -> lilyframe_host::froglet_fetch::Channels {
    let page = document.map(lilyframe_host::froglet_fetch::page_channels).unwrap_or_default();
    let channel = channel.or_else(|| std::env::var("FROGLIGHT_CHANNEL").ok().filter(|c| !c.trim().is_empty()));
    let token = std::env::var("FROGLIGHT_FETCH_TOKEN").ok().filter(|t| !t.is_empty());
    let (channels, notes) = lilyframe_host::froglet_fetch::Channels::resolve(&page, channel.as_deref(), token.as_deref());
    for note in notes {
        eprintln!("{note}");
    }
    channels
}

fn froglet_world(
    script: &lilyframe_host::froglet::Script,
    site: Option<&str>,
    grants: &lilyframe_host::grants::Grants,
    channels: Option<lilyframe_host::froglet_fetch::Channels>,
    app: bool,
    project: Option<&ProjectWindowArgs>,
) -> Option<js::JsBridge> {
    froglet_world_on(FLETVM.get().map(String::as_str), FLETVM_ONLY.get().is_some(), script, site, grants, channels, app, project)
}

/// `froglet_world` on FletVm's page runner `runner`, if any; `only` (`--fletvm-only`): there or nowhere, with no grant.
#[allow(clippy::too_many_arguments)]
fn froglet_world_on(
    runner: Option<&str>,
    only: bool,
    script: &lilyframe_host::froglet::Script,
    site: Option<&str>,
    grants: &lilyframe_host::grants::Grants,
    channels: Option<lilyframe_host::froglet_fetch::Channels>,
    app: bool,
    project: Option<&ProjectWindowArgs>,
) -> Option<js::JsBridge> {
    let none = lilyframe_host::grants::Grants::none();
    let grants = if only { &none } else { grants };
    if !grants.froglet_native && !only {
        eprintln!(
            "froglet: the page's logic ({}) is native code and does not run: it needs the user's grant (--grant {})",
            script.src,
            lilyframe_host::grants::FROGLET_NATIVE
        );
        return None;
    }
    let Some(site) = site else {
        eprintln!("froglet: the page's logic runs only from a site's folder (--site), where its build put it");
        return None;
    };
    // Only a library in the site's own `.lily/froglet` folder, a site of this disk (not a folder that mirrors a server
    // or an app's protocol handler), for a page that did not come from the web: lilyframe-host's `locate`. With
    // --fletvm, the logic's bytecode there (`locate_bytecode`, refused alike) when its build wrote one, run by FletVm's
    // page runner: each new build of it is a new world, reloaded in the window (--watch, hotreload.rs).
    let bytecode = runner.and_then(|runner| match lilyframe_host::froglet::locate_bytecode(std::path::Path::new(site), script) {
        Ok(bytecode) => Some((runner, bytecode)),
        Err(why) => {
            eprintln!("{why}{}", if only { ": it does not run (--fletvm-only)" } else { ": its native library runs instead (--fletvm)" });
            None
        }
    });
    if only && bytecode.is_none() {
        return None;
    }
    let on_fletvm = bytecode.is_some();
    let (path, opened) = match bytecode {
        Some((runner, bytecode)) => {
            let opened = lilyframe_host::froglet::FrogletWorld::open_bytecode(std::path::Path::new(runner), &bytecode);
            (bytecode, opened)
        }
        None => {
            let path = match lilyframe_host::froglet::locate(std::path::Path::new(site), script) {
                Ok(path) => path,
                Err(why) => {
                    eprintln!("{why}");
                    return None;
                }
            };
            let opened = lilyframe_host::froglet::FrogletWorld::open_beside(&path, &script.prefix);
            (path, opened)
        }
    };
    match opened {
        Ok(mut world) => {
            if let Some(channels) = channels {
                world.set_channels(channels);
            }
            // std.system (op 190): what runs on this computer, read only, for the page that was granted `system`. Its
            // settings live in the data folder under the library's own name and its site's key. Granted after the
            // top-level code ran: a page asks from its start or its handlers.
            if grants.system && !app {
                eprintln!("froglight: `system` is for an app (--app), not a site's page: the page does not read the machine");
            } else if grants.system {
                world.grant_system(&script.prefix, std::path::Path::new(site));
                eprintln!("froglet: the page may read the processes running on this computer (--grant system)");
            }
            // std.project (op 191): frog's project window has the frog that opened it run a fixed list of its
            // commands. An app's only, by name only, with the frog given on the command line.
            if let Some(access) = project_access(grants, app, project) {
                world.grant_project(access);
                eprintln!("froglet: the page may run frog's project commands (--grant project)");
            }
            // std.unbound (op 192): Scalpel starts an Electron app's code on unbound-electron. An app's only, by name
            // only, with the launcher given on the command line.
            if let Some(access) = unbound_access(grants, app, UNBOUND_ARGS.get()) {
                eprintln!(
                    "froglet: the page may start Electron apps' code on {} with {} (--grant unbound)",
                    access.launcher().display(),
                    access.node().display()
                );
                world.grant_unbound(access);
            }
            let stats = world.stats();
            eprintln!(
                "froglet: the page's logic runs from {}{} (loaded in {:.2} ms, its runtime made in {:.3} ms)",
                path.display(),
                if on_fletvm { " on FletVm" } else { "" },
                stats.load.as_secs_f64() * 1000.0,
                stats.create.as_secs_f64() * 1000.0
            );
            Some(js::JsBridge::froglet(world))
        }
        Err(why) => {
            eprintln!("{why}");
            None
        }
    }
}

/// Whether the user approved what the project's manifest asks for (its `capability` lines), and what it asks for among
/// lilyframe-host's capabilities: asked once at the application's first start (`ask`, a box of the system's own;
/// lilyframe-host's `approvals`), the answer kept for that folder and that request; refused without asking when the run
/// cannot ask (a capture, a hidden window), and refused for this run alone when nobody could be asked (`ask` answers None).
/// A manifest that asks for nothing is approved as it is.
fn manifest_approval(
    project: Option<&std::path::Path>,
    interactive: bool,
    ask: impl FnOnce(&str, &str) -> Option<bool>,
) -> (bool, lilyframe_host::grants::Grants) {
    use lilyframe_host::grants::Grants;
    let Some(root) = project else { return (false, Grants::none()) };
    let text = std::fs::read_to_string(root.join(lilyframe_host::project::MANIFEST)).unwrap_or_default();
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| l.starts_with("capability ") && !l.ends_with(" off"))
        .collect();
    if lines.is_empty() {
        return (true, Grants::none());
    }
    let requested = match Grants::requested_by_manifest(&text, root) {
        Ok(g) => g,
        Err(e) => {
            eprintln!("froglight: {}: {e}: nothing it asks for is granted", root.join(lilyframe_host::project::MANIFEST).display());
            return (false, Grants::none());
        }
    };
    let request = lines.join("\n");
    match lilyframe_host::approvals::decision(root, &request) {
        Some(allowed) => (allowed, requested),
        None if interactive => {
            let mut what = requested.describe();
            for l in &lines {
                if l.starts_with("capability net") {
                    what.push(format!("reach the network: {}", l.trim_start_matches("capability net").trim()));
                }
            }
            let text = format!(
                "The application in\n{}\nasks to:\n\n- {}\n\nAllow it? (Its pages get none of this otherwise. Your answer is kept for this application and this request.)",
                lilyframe_host::grants::display(&std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf())),
                what.join("\n- ")
            );
            let Some(allowed) = ask("FrogLight: an application asks for access", &text) else {
                eprintln!(
                    "froglight: the project's capabilities are not granted for this run: you gave no answer, or no box of the system's could ask you (--grant gives them by name): {}",
                    lines.join("; ")
                );
                return (false, requested);
            };
            if let Err(e) = lilyframe_host::approvals::remember(root, &request, allowed) {
                eprintln!("froglight: the decision is not kept: {e}");
            }
            (allowed, requested)
        }
        None => {
            eprintln!("froglight: the project's capabilities are not granted (not approved yet; this run cannot ask): {}", lines.join("; "));
            (false, requested)
        }
    }
}

fn floats(s: &str) -> Vec<f32> {
    s.split(',').filter_map(|v| v.trim().parse().ok()).collect()
}

/// How long a capture waits for the page's media (a video's first picture, raster images being decoded) at most.
pub const MEDIA_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Whether a capture still waits for the page's media (`View::media_loading`): no longer once `MEDIA_WAIT` has passed
/// since `started`, said once on stderr. N7 of the check of site-images 2a70c60: a page of 10,000 small images showed
/// 2,808 after 600 s, and `--capture` and `--batch` (so the bench, fast.mjs) waited for it without end.
pub fn media_waits(view: &lilyframe_host::view::View, started: std::time::Instant) -> bool {
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    waits_for_media(view.media_loading(), started.elapsed(), &SAID)
}

/// `media_waits`'s rule: wait while the media load, for `MEDIA_WAIT` at most; past it, `said` set and the giving up
/// said on stderr once.
fn waits_for_media(loading: bool, elapsed: std::time::Duration, said: &std::sync::atomic::AtomicBool) -> bool {
    if !loading {
        return false;
    }
    if elapsed < MEDIA_WAIT {
        return true;
    }
    if !said.swap(true, std::sync::atomic::Ordering::Relaxed) {
        eprintln!("froglight: the page's media still loading after {} s: captured without them", MEDIA_WAIT.as_secs());
    }
    false
}

/// The engine's number for a cursor (`frog_cursor_css`, engine.h's FROG_CURSOR_*): 0 the arrow, else the CSS keyword's
/// from 1 (`auto` 1, `default` 2, `none` 3…).
fn engine_keyword(shape: CursorShape) -> i32 {
    match shape {
        CursorShape::Default => 0,
        CursorShape::Keyword(k) => k as i32 + 1,
    }
}

/// engine.h's FROG_CURSOR_NONE.
const ENGINE_CURSOR_NONE: i32 = 3;

/// The engine's cursor for `keyword` (`engine_keyword`) and how it was found, for the trace: null (the arrow) for 0;
/// the engine's own (`css`, frog_cursor_css); for `none`, which the engine has no cursor for, a transparent one
/// (`hidden`), as Chromium hides the pointer (ui::mojom::CursorType::kNone); else null, the arrow.
fn cursor_for_keyword(
    keyword: i32,
    css: impl FnOnce(i32) -> *mut std::ffi::c_void,
    hidden: impl FnOnce() -> *mut std::ffi::c_void,
) -> (*mut std::ffi::c_void, &'static str) {
    if keyword == 0 {
        return (std::ptr::null_mut(), "the arrow");
    }
    let shape = css(keyword);
    if !shape.is_null() {
        return (shape, "set");
    }
    if keyword == ENGINE_CURSOR_NONE {
        let hidden = hidden();
        if !hidden.is_null() {
            return (hidden, "hidden (a transparent cursor)");
        }
    }
    (std::ptr::null_mut(), "none (the engine has no cursor for it)")
}

#[cfg(test)]
mod cursor_tests {
    use super::{CursorShape, ENGINE_CURSOR_NONE, cursor_for_keyword, engine_keyword};
    use std::ffi::c_void;

    #[test]
    fn cursor_none_hides_the_pointer_where_the_engine_has_no_cursor_for_it() {
        let shown = 0x10 as *mut c_void;
        let hidden = 0x20 as *mut c_void;
        let none = engine_keyword(CursorShape::Keyword(2));
        assert_eq!(none, ENGINE_CURSOR_NONE, "CursorKind::None is the third keyword");
        let (shape, how) = cursor_for_keyword(none, |_| std::ptr::null_mut(), || hidden);
        assert_eq!(shape, hidden, "{how}");
        // An engine without frog_cursor_from_rgba, or that could not make one: the arrow, as before.
        assert!(cursor_for_keyword(none, |_| std::ptr::null_mut(), std::ptr::null_mut).0.is_null());
        // The engine's own cursor wins; another keyword it has none for is the arrow, not hidden.
        assert_eq!(cursor_for_keyword(none, |_| shown, || hidden).0, shown);
        assert!(cursor_for_keyword(engine_keyword(CursorShape::Keyword(6)), |_| std::ptr::null_mut(), || hidden).0.is_null());
        assert!(cursor_for_keyword(engine_keyword(CursorShape::Default), |_| shown, || hidden).0.is_null());
    }
}

#[cfg(test)]
mod media_wait_tests {
    use super::{MEDIA_WAIT, waits_for_media};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// N7 of the check of site-images 2a70c60: a capture waits for media still loading, never more than MEDIA_WAIT.
    #[test]
    fn a_capture_waits_for_media_a_bounded_time() {
        let said = AtomicBool::new(false);
        assert!(!waits_for_media(false, Duration::ZERO, &said), "nothing loading: no wait");
        assert!(waits_for_media(true, Duration::ZERO, &said));
        assert!(waits_for_media(true, MEDIA_WAIT - Duration::from_millis(1), &said));
        assert!(!said.load(Ordering::Relaxed));
        assert!(!waits_for_media(true, MEDIA_WAIT, &said), "past the bound: captured");
        assert!(said.load(Ordering::Relaxed), "said");
        assert!(!waits_for_media(true, Duration::from_secs(600), &said));
        assert!(MEDIA_WAIT <= Duration::from_secs(60), "a bound the bench can live with");
    }
}

/// A `--site` folder as typed (`.`, `demo`), made whole here, once: absolute from the folder the program runs in, its
/// links not followed. A site's root is an absolute folder (`files::site_root`); the host's paths take a relative one
/// from the drive's root, which no site function takes for a site (the host-live check's N1).
fn whole_site(typed: String) -> String {
    std::path::absolute(&typed).map(|p| p.to_string_lossy().into_owned()).unwrap_or(typed)
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        steps_after: 0.0,
        bundle: None,
        size: None,
        scroll: None,
        capture: None,
        watch: false,
        launch: launch::Options::default(),
        build: None,
        carry: Vec::new(),
        package: None,
        lite: false,
        auto_profile: false,
        min_runtime: None,
        with_js: false,
        js: None,
        with_inspector: false,
        with_angle: false,
        watch_capture: None,
        fletvm: std::env::var("FROGLIGHT_FLETVM").ok().filter(|p| !p.trim().is_empty()),
        fletvm_only: false,
        site: None,
        keep_compiled: None,
        channel: None,
        app: false,
        context_menu: true,
        app_name: None,
        app_id: None,
        icons: Vec::new(),
        overlay_color: None,
        overlay_symbol_color: None,
        project: None,
        page: "index.html".into(),
        page_named: false,
        eval: None,
        capture_steps: None,
        frames: 30,
        memory: false,
        memory_budget: None,
        trim: true,
        redraw_always: false,
        states: true,
        page_zoom: true,
        pinch_zoom: true,
        wheel_zoom: true,
        web_views_near: false,
        zoom: None,
        pinch_at: None,
        trackpad_sideways: false,
        scrollbar: None,
        system_bars: None,
        wheel: None,
        tabs: 0,
        steps: Vec::new(),
        hover: None,
        press: None,
        select_all: false,
        select_word_at: None,
        select: None,
        edit: None,
        type_text: None,
        stats: false,
        hidden: false,
        resident: false,
        quit_resident: false,
        scripts: true,
        net: None,
        net_local: Vec::new(),
        grant: lilyframe_host::grants::Grants::none(),
        inspect: false,
        inspect_port: std::env::var("LILY_INSPECT_PORT").ok().and_then(|p| p.trim().parse().ok()),
        inspector_window: false,
        inspector: None,
        self_test: false,
        exit_after: None,
        bench: None,
        bench_away: false,
        renderer: None,
        cpu: false,
        memory_profile: true,
        images_displayed: false,
        layout_width: None,
        emoji_font: None,
        device: None,
        platform: None,
        batch: None,
        electron: None,
        electron_window: 0,
        prepare_window: false,
        warm: false,
        view_out: None,
        give_frames: None,
        frames_out: None,
        frames_rate: None,
        project_window: ProjectWindowArgs::default(),
        unbound: UnboundArgs::default(),
        test: None,
        test_grep: None,
        test_list: false,
        test_json: false,
        test_isolate: true,
        test_serve: false,
        test_server: false,
        test_addr: pwserve::DEFAULT_ADDR.to_owned(),
        test_workers: 0,
        test_watch: false,
    };
    let args: Vec<String> = process_args().into_iter().skip(1).collect();
    let mut i = 0;
    let value = |i: &mut usize| -> Result<String, String> {
        *i += 1;
        args.get(*i).cloned().ok_or_else(|| format!("{} needs a value", args[*i - 1]))
    };
    let mut scripted = vec![false; args.len()];
    while i < args.len() {
        let start = i;
        let name = args[i].as_str();
        match name {
            "--size" => {
                let v = value(&mut i)?;
                let (w, h) = v.split_once('x').ok_or("--size WxH")?;
                a.size = Some((w.parse().map_err(|_| "--size WxH")?, h.parse().map_err(|_| "--size WxH")?));
            }
            "--scroll" => a.scroll = value(&mut i)?.parse().ok(),
            "--viewport" => {
                let v = value(&mut i)?;
                let (w, h) = v.split_once('x').ok_or("--viewport WxH")?;
                a.steps.push(Step::Viewport(w.parse().map_err(|_| "--viewport WxH")?, h.parse().map_err(|_| "--viewport WxH")?));
            }
            "--resize-window" => {
                let v = value(&mut i)?;
                let (w, h) = v.split_once('x').ok_or("--resize-window WxH")?;
                a.steps.push(Step::Window(w.parse().map_err(|_| "--resize-window WxH")?, h.parse().map_err(|_| "--resize-window WxH")?));
            }
            "--capture" => a.capture = Some(value(&mut i)?),
            "--watch" => a.watch = true,
            "--live" => a.launch.set(&value(&mut i)?, launch::Mode::Hot)?,
            "--compiled" => a.launch.set(&value(&mut i)?, launch::Mode::Compiled)?,
            "--runtime" => a.launch.set(&value(&mut i)?, launch::Mode::Runtime)?,
            "--prepare" => a.launch.prepare = true,
            "--shared" => package::select(&mut a.package, package::Mode::Shared)?,
            "--standalone" => package::select(&mut a.package, package::Mode::Standalone)?,
            "--lite" => a.lite = true,
            "--auto" => a.auto_profile = true,
            "--min-runtime" => a.min_runtime = Some(value(&mut i)?),
            "--modular" => package::select(&mut a.package, package::Mode::Modular)?,
            "--with-js" => a.with_js = true,
            "--js" => a.js = Some(parts::asked(&value(&mut i)?)?),
            "--with-inspector" => a.with_inspector = true,
            "--with-angle" => a.with_angle = true,
            "--build" => {
                a.build = Some(value(&mut i)?);
                a.launch.prepare = true;
            }
            "--carry" => a.carry.push(value(&mut i)?),
            "--fletvm" => a.fletvm = Some(value(&mut i)?),
            "--fletvm-only" => {
                a.fletvm = Some(value(&mut i)?);
                a.fletvm_only = true;
            }
            "--watch-capture" => {
                a.watch_capture = Some(value(&mut i)?);
            }
            "--emoji-font" => a.emoji_font = Some(value(&mut i)?),
            "--layout-width" => {
                let v = value(&mut i)?;
                a.layout_width = Some(if v.trim().eq_ignore_ascii_case("device") {
                    None
                } else {
                    Some(v.trim().trim_end_matches("px").parse::<f64>().ok().filter(|w| (200.0..=10000.0).contains(w)).ok_or("--layout-width device|<200 to 10000>")?)
                });
            }
            "--device" => {
                a.device = Some(lilyframe_host::device::form_factor_named(&value(&mut i)?).ok_or("--device mobile|tablet|desktop")?)
            }
            "--platform" => {
                a.platform =
                    Some(lilyframe_host::device::platform_named(&value(&mut i)?).ok_or("--platform android|ios|windows|macos|linux|web")?)
            }
            "--batch" => a.batch = Some(value(&mut i)?),
            "--site" => a.site = Some(whole_site(value(&mut i)?)),
            "--channel" => a.channel = Some(value(&mut i)?),
            "--app" => a.app = true,
            "--no-context-menu" => a.context_menu = false,
            "--app-name" => a.app_name = Some(value(&mut i)?),
            "--title-bar-overlay-color" => {
                a.overlay_color = Some(lilyframe_host::app_window::css_color(&value(&mut i)?).ok_or("--title-bar-overlay-color <css colour>")?)
            }
            "--title-bar-overlay-symbol-color" => {
                a.overlay_symbol_color =
                    Some(lilyframe_host::app_window::css_color(&value(&mut i)?).ok_or("--title-bar-overlay-symbol-color <css colour>")?)
            }
            "--app-id" => {
                let id = value(&mut i)?;
                if !identity::is_valid_id(&id) {
                    return Err(format!(
                        "--app-id {id}: 1 to {} letters, digits, '.', '_' or '-', not starting or ending with '.' (dev.example.App)",
                        identity::MAX_ID_LENGTH
                    ));
                }
                a.app_id = Some(id);
            }
            "--icon" => {
                if a.icons.len() >= identity::MAX_IMAGES {
                    return Err(format!("--icon: {} files at most", identity::MAX_IMAGES));
                }
                a.icons.push(value(&mut i)?);
            }
            // What the user grants the page beyond the DOM (grants.rs): refused without it, whatever the page's path.
            "--grant" => {
                let g = lilyframe_host::grants::Grants::parse_option(&value(&mut i)?)?;
                a.grant.merge(&g);
            }
            // How much of the user's folders `fs` reaches (grants.rs's FolderAccess): `user`, the user's whole folder
            // (desktop VS Code's); `limited` (the default), the folders granted and those the user picks in the system's
            // dialogs. Kept by the windows FrogLight starts for the same app (they get its arguments).
            "--folder-access" => {
                let access = lilyframe_host::grants::FolderAccess::parse(&value(&mut i)?)?;
                a.grant.with_folder_access(access)?;
                eprintln!("froglight: folder access {}", access.name());
            }
            "--plugin" => {
                let spec = value(&mut i)?;
                let (name, path) = spec.split_once('=').ok_or("--plugin <name>=<library>")?;
                lilyframe_host::plugins::load(name.trim(), std::path::Path::new(path.trim()))?;
                a.grant.plugin = true;
            }
            "--electron" => {
                a.electron = Some(value(&mut i)?);
                // (The page reaches its main process through the built-in `electron` plugin.)
                a.grant.plugin = true;
            }
            "--electron-window" => a.electron_window = value(&mut i)?.parse().map_err(|_| "--electron-window <id>")?,
            "--prepare-window" => a.prepare_window = true,
            "--warm" => a.warm = true,
            "--keep-compiled" => a.keep_compiled = Some(kept_pages::Page::parse(&value(&mut i)?)?),
            // The user's own user agent for this run's pages, as Chromium's --user-agent switch (content_switches.cc,
            // kUserAgent): the bridge reads LILYFRAME_USER_AGENT as each page starts, and a page's requests say it too.
            // Blank, the bridge says its own. It is the user's setting: FrogLight never gives it a value.
            "--user-agent" => {
                let agent = value(&mut i)?;
                // SAFETY (edition 2024): parse runs first in main, on the main thread, before FrogLight, the host or the
                // bridge start a thread of their own.
                unsafe { std::env::set_var("LILYFRAME_USER_AGENT", agent.trim()) };
            }
            "--view-out" => a.view_out = Some(value(&mut i)?),
            "--give-frames" => a.give_frames = Some(value(&mut i)?),
            "--frames-out" => a.frames_out = Some(value(&mut i)?),
            "--frames-rate" => a.frames_rate = Some(value(&mut i)?.parse().map_err(|_| "--frames-rate <frames a second>")?),
            // (Before the capabilities: `--grant clipboard-read`, a script reading the clipboard during a gesture.)
            "--allow-clipboard-read" => a.grant.clipboard_read = true,
            "--project" => a.project = Some(value(&mut i)?),
            "--project-frog" => a.project_window.frog = Some(value(&mut i)?),
            "--project-dir" => a.project_window.directory = Some(value(&mut i)?),
            "--project-mode" => a.project_window.mode = Some(value(&mut i)?),
            "--project-folder" => a.project_window.folder = value(&mut i)?,
            "--project-name" => a.project_window.name = value(&mut i)?,
            "--project-result" => a.project_window.result = Some(value(&mut i)?),
            "--project-root" => a.project_window.root = Some(value(&mut i)?),
            "--unbound-launcher" => a.unbound.launcher = Some(value(&mut i)?),
            "--unbound-node" => a.unbound.node = Some(value(&mut i)?),
            "--page" => (a.page, a.page_named) = (value(&mut i)?, true),
            "--eval" => a.eval = Some(value(&mut i)?),
            "--capture-steps" => {
                let prefix = value(&mut i)?;
                if a.capture.is_none() {
                    a.capture = Some(format!("{prefix}-final.bmp"));
                }
                a.capture_steps = Some(prefix);
            }
            "--frames" => a.frames = value(&mut i)?.parse().map_err(|_| "--frames n")?,
            "--memory" => a.memory = true,
            "--memory-budget" => a.memory_budget = Some(value(&mut i)?),
            "--trim" => a.trim = value(&mut i)? != "off",
            "--redraw" => a.redraw_always = value(&mut i)? == "always",
            "--states" => a.states = value(&mut i)? != "off",
            "--page-zoom" => a.page_zoom = value(&mut i)? != "off",
            "--pinch-zoom" => a.pinch_zoom = value(&mut i)? != "off",
            // The pages of the web a page stands in its window reach this machine and the local network: a test's own server.
            "--web-views-near" => a.web_views_near = true,
            "--wheel-zoom" => a.wheel_zoom = value(&mut i)? != "off",
            "--zoom" => a.zoom = value(&mut i)?.trim_end_matches('%').parse::<f32>().ok().map(|p| p / 100.0),
            "--pinch-at" => match floats(&value(&mut i)?)[..] {
                [x, y] => a.pinch_at = Some((x as f64, y as f64)),
                _ => return Err("--pinch-at x,y".into()),
            },
            "--pinch" => {
                // scale,steps[,hold]: a trackpad pinch through the engine (engine_debug_post_magnify).
                let text = value(&mut i)?;
                let v: Vec<f32> = text.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                match v.as_slice() {
                    [s, n] if *s > 0.0 && *n >= 1.0 => a.steps.push(Step::Pinch(*s, *n as u32, text.ends_with(",hold"))),
                    _ => return Err("--pinch scale,steps[,hold]".into()),
                }
            }
            "--color-scheme" => {
                // prefers-color-scheme: light, dark, or system (the default: the platform's, as Edge follows it).
                let dark = match value(&mut i)?.as_str() {
                    "light" => Some(false),
                    "dark" => Some(true),
                    "system" => None,
                    _ => return Err("--color-scheme light|dark|system".into()),
                };
                lilyframe_host::set_color_scheme(dark);
            }
            "--reduced-motion" => {
                // prefers-reduced-motion: on, off, or system (the default: the user's setting, followed while it runs).
                let reduced = match value(&mut i)?.as_str() {
                    "on" => Some(true),
                    "off" => Some(false),
                    "system" => None,
                    _ => return Err("--reduced-motion on|off|system".into()),
                };
                lilyframe_host::set_reduced_motion(reduced);
            }
            "--scrollbar" => {
                a.scrollbar =
                    Some(ScrollbarStyle::parse(&value(&mut i)?).ok_or("--scrollbar chrome|win11|win10|macos|linux|custom|mobile|none")?)
            }
            "--system-bars" => {
                a.system_bars = Some(
                    lilyframe_host::app_window::SystemBars::parse(&value(&mut i)?).ok_or("--system-bars shown|navigation|all")?,
                )
            }
            "--wheel" => a.wheel = Some(ScrollBehavior::parse(&value(&mut i)?).ok_or("--wheel chromium|instant|<px>|<pct>%")?),
            "--tab" => a.tabs = value(&mut i)?.parse().map_err(|_| "--tab n")?,
            "--click" => {
                for p in value(&mut i)?.split(';') {
                    if let [x, y] = floats(p)[..] {
                        a.steps.push(Step::Click(x, y));
                    }
                }
            }
            "--trackpad" => {
                // px,count[,first,momentum events], px,count,hold or px,count,x (sideways): a trackpad gesture through
                // the engine's real event path.
                let text = value(&mut i)?;
                let hold = text.ends_with(",hold");
                a.trackpad_sideways = text.ends_with(",x");
                let v: Vec<f32> = text.split(',').filter_map(|s| s.trim().parse().ok()).collect();
                match v.as_slice() {
                    [px, n] => a.steps.push(Step::Trackpad(*px, *n as u32, 0.0, 0, hold)),
                    [px, n, first, m] => a.steps.push(Step::Trackpad(*px, *n as u32, *first, *m as u32, false)),
                    _ => return Err("--trackpad px,count[,first,momentum events] or px,count,hold".into()),
                }
            }
            "--wheel-at" => {
                if let [x, y, n] = floats(&value(&mut i)?)[..] {
                    a.steps.push(Step::Wheel(x, y, n));
                }
            }
            // A key or a chord: ESCAPE, ctrl+shift+p, alt+F4, f1
            "--key" | "--chord" => {
                let (key, mods) = chord_of(&value(&mut i)?)?;
                a.steps.push(Step::Key(key, mods));
            }
            "--type-text" => a.steps.push(Step::Type(value(&mut i)?)),
            "--menu" => a.steps.push(Step::Menu(value(&mut i)?)),
            "--shot" => a.steps.push(Step::Shot(value(&mut i)?)),
            "--wait" => a.steps.push(Step::Wait(value(&mut i)?.parse().map_err(|_| "--wait ms")?)),
            "--dblclick" => {
                if let [x, y] = floats(&value(&mut i)?)[..] {
                    a.steps.push(Step::DoubleClick(x, y));
                }
            }
            "--rclick" => {
                if let [x, y] = floats(&value(&mut i)?)[..] {
                    a.steps.push(Step::RightClick(x, y));
                }
            }
            #[cfg(target_os = "macos")]
            "--context" => {
                let said = value(&mut i)?;
                let mut parts = said.splitn(3, ',');
                let mut at = || parts.next().and_then(|v| v.trim().parse::<f32>().ok());
                if let (Some(x), Some(y)) = (at(), at()) {
                    a.steps.push(Step::ContextMenu(x, y, parts.next().map(String::from)));
                }
            }
            #[cfg(target_os = "macos")]
            "--look-up" => {
                if let [x, y] = floats(&value(&mut i)?)[..] {
                    a.steps.push(Step::LookUp(x, y));
                }
            }
            "--drag" => {
                if let [x0, y0, x1, y1] = floats(&value(&mut i)?)[..] {
                    a.steps.push(Step::Drag(x0, y0, x1, y1));
                }
            }
            "--move" => {
                if let [x, y] = floats(&value(&mut i)?)[..] {
                    a.steps.push(Step::Move(x, y));
                }
            }
            "--hover" => {
                if let [x, y] = floats(&value(&mut i)?)[..] {
                    a.hover = Some((x, y));
                }
            }
            "--press" => {
                if let [x, y] = floats(&value(&mut i)?)[..] {
                    a.press = Some((x, y));
                }
            }
            "--select-all" => a.select_all = true,
            "--select-word-at" => {
                if let [x, y] = floats(&value(&mut i)?)[..] {
                    a.select_word_at = Some((x, y));
                }
            }
            "--select" => {
                if let [x0, y0, x1, y1] = floats(&value(&mut i)?)[..] {
                    a.select = Some((x0, y0, x1, y1));
                }
            }
            "--edit" => {
                let v = value(&mut i)?;
                let (name, text) = v.split_once('=').ok_or("--edit name=text")?;
                a.edit = Some((name.into(), text.into()));
            }
            "--type" => a.type_text = Some(value(&mut i)?),
            "--stats" => a.stats = true,
            "--test" => a.test = Some(value(&mut i)?),
            "--test-grep" => a.test_grep = Some(value(&mut i)?),
            "--test-list" => a.test_list = true,
            "--test-reporter" => a.test_json = value(&mut i)? == "jsonl",
            "--test-isolation" => a.test_isolate = value(&mut i)? != "file",
            "--test-serve" => a.test_serve = true,
            "--test-server" => a.test_server = true,
            "--test-addr" => a.test_addr = value(&mut i)?,
            "--test-workers" => a.test_workers = value(&mut i)?.parse().map_err(|_| "--test-workers n")?,
            "--test-watch" => a.test_watch = true,
            "--steps-after" => a.steps_after = value(&mut i)?.parse().map_err(|_| "--steps-after ms")?,
            "--hidden" => a.hidden = true,
            "--inspect" => a.inspect = true,
            "--inspect-port" => a.inspect_port = Some(value(&mut i)?.parse().map_err(|_| "--inspect-port <port>")?),
            "--inspector-window" => a.inspector_window = true,
            "--inspector" => {
                let said = lilyframe_host::json::Json::String(value(&mut i)?);
                a.inspector = Some(inspector::Access::read(&said).ok_or("--inspector off|program|keys")?);
            }
            "--resident" => a.resident = true,
            "--quit-resident" => a.quit_resident = true,
            "--scripts" => {
                a.scripts = value(&mut i)? != "off";
                lilyframe_host::set_scripting(a.scripts);
            }
            "--net" => a.net = Some(value(&mut i)?),
            "--net-local" => {
                for port in net_local_ports(&value(&mut i)?)? {
                    if !a.net_local.contains(&port) {
                        a.net_local.push(port);
                    }
                }
            }
            "--renderer" => {
                let name = value(&mut i)?.to_ascii_lowercase();
                match name.as_str() {
                    "cpu" if cfg!(windows) => a.cpu = true,
                    "opengl" | "gl" => a.renderer = Some(0),
                    "vulkan" => a.renderer = Some(1),
                    "metal" | "mtl" => a.renderer = Some(2),
                    "d3d12" | "dx12" => a.renderer = Some(3),
                    "d3d11" | "dx11" => a.renderer = Some(4),
                    other => return Err(format!("--renderer {other}: opengl, vulkan, metal, d3d11, d3d12 or cpu")),
                }
            }
            "--memory-profile" => a.memory_profile = value(&mut i)? != "off",
            "--images" => a.images_displayed = value(&mut i)? == "displayed",
            "--self-test" => {
                a.self_test = true;
                a.hidden = true;
            }
            "--exit-after" => a.exit_after = value(&mut i)?.parse().ok(),
            "--bench" => {
                const USAGE: &str = "--bench scroll[:N][:away] or resize[:N][:away]";
                let v = value(&mut i)?;
                let mut parts = v.split(':');
                let kind = match parts.next().unwrap_or("") {
                    "scroll" => BenchKind::Scroll,
                    "resize" => BenchKind::Resize,
                    _ => return Err(USAGE.into()),
                };
                let mut n = 300;
                for part in parts {
                    match part {
                        "away" => a.bench_away = true,
                        _ => n = part.parse().map_err(|_| USAGE)?,
                    }
                }
                a.bench = Some((kind, n));
            }
            s if !s.starts_with("--") && a.bundle.is_none() => a.bundle = Some(s.to_owned()),
            s => return Err(format!("unknown argument '{s}'")),
        }
        if SCRIPTED_OPTIONS.contains(&name) {
            scripted[start..=i.min(args.len() - 1)].fill(true);
        }
        i += 1;
    }
    if a.package.is_some() && a.build.is_none() {
        return Err("select a destination with --build".into());
    }
    if !a.carry.is_empty() && a.build.is_none() {
        return Err("--carry <file> goes with --build".into());
    }
    if a.min_runtime.is_some() && (a.package != Some(package::Mode::Shared)
        || !a.build.as_deref().is_some_and(|s| s.to_ascii_lowercase().ends_with(".exe"))) {
        return Err("--min-runtime X.Y.Z requires --shared --build MyApp.exe".into());
    }
    if a.auto_profile && (a.lite || !matches!(a.package, Some(package::Mode::Shared | package::Mode::Modular))) {
        return Err("--auto needs --shared or --modular, without --lite".into());
    }
    if a.lite && (a.package.is_none() || a.with_js || a.with_angle || a.js.flatten().is_some() || a.with_inspector) {
        return Err("--lite requires a packaging mode and excludes JS, the inspector and ANGLE".into());
    }
    if (a.with_js || a.with_angle || a.js.is_some() || a.with_inspector) && a.package != Some(package::Mode::Modular) {
        return Err("--with-js, --js, --with-inspector and --with-angle require --modular".into());
    }
    if a.with_js && a.js == Some(None) {
        return Err("--with-js or --js none, not both".into());
    }
    if a.bundle.is_none() && a.site.is_none() && !a.launch.prepare {
        a.bundle = package::default_bundle();
        if a.bundle.is_some() {
            lilyframe_host::app_window::may_be_borderless();
        }
        // (A shipped application takes no argument: its maker's own says what its page may do.)
        if let Some(words) = a.bundle.as_ref().and_then(|_| package::granted_by_its_maker()) {
            a.grant.merge(&lilyframe_host::grants::Grants::parse_option(&words)?);
        }
    }
    if a.app && a.site.is_some() && a.bundle.is_none() {
        lilyframe_host::app_window::may_be_borderless();
    }
    let _ = SCRIPTED_ARGUMENTS.set(scripted);
    // An Electron window's page is an Electron renderer: the network as Chromium gives it (`--net` says otherwise).
    if a.electron.is_some() && a.net.is_none() {
        a.net = Some(ELECTRON_NET.to_owned());
    }
    // A page host draws its frames into surfaces its view's window shows (with OpenGL on macOS: view_surface.rs; as any
    // window on Windows: view_surface_win.rs), and is never shown itself.
    if a.view_out.is_some() {
        if cfg!(target_os = "macos") {
            a.renderer = Some(0);
        }
        a.hidden = true;
    }
    // A window whose frames another process shows is never shown itself.
    if a.frames_out.is_some() {
        a.hidden = true;
    }
    Ok(a)
}

/// The network of an Electron window's page (`--electron`), as an Electron renderer has it: every origin, the user's
/// machine and local network included (a renderer reaches localhost; its app's main process has Node anyway, so this
/// gives it nothing it lacked), and none of the limits a web page is held to here, which Chromium has not: no response
/// size but the bridge's largest (16 GiB), an idle request the bridge's longest (an hour). Its CORS and mixed content
/// are the bridge's, as a renderer's are Chromium's. `--net` words: `capabilities` makes them one `capability net` line.
const ELECTRON_NET: &str = "*,localNetwork=true,maxResponseBytes=17179869184,idleTimeoutMs=3600000";

/// `--inspector-window`: the inspector's UI written to its folder and shown as this FrogLight's site, connected to the
/// inspected FrogLight's endpoint (LILY_INSPECTOR_REMOTE, which that FrogLight set: a loopback address and its token,
/// kept out of the command line). The UI reaches no network and is not kept resident.
fn inspector_window(args: &mut Args) -> Result<inspector::RemoteUi, String> {
    let url = std::env::var("LILY_INSPECTOR_REMOTE").map_err(|_| "LILY_INSPECTOR_REMOTE is not set (the inspected FrogLight sets it)")?;
    let folder = snapshot::inspector_folder().ok_or("no folder of the user's own for the inspector's UI (LILYFRAME_CACHE)")?;
    inspector::write_ui(&folder)
        .map_err(|e| format!("its UI could not be written to {}: {e}", folder.display()))?;
    let remote = inspector::RemoteUi::connect(&url).map_err(|e| format!("the inspected window could not be reached: {e}"))?;
    args.site = Some(folder.to_string_lossy().into_owned());
    args.bundle = None;
    args.page = "index.html".to_owned();
    args.net = Some("off".to_owned());
    args.inspect = false;
    args.inspect_port = None;
    args.resident = false;
    args.app = false;
    Ok(remote)
}

/// The window's memory budget (lilyframe-host's `memory`): `--memory-budget <MB>`, FROG_MEMORY_BUDGET_MB, then the
/// device's default; 0 turns it off (counted, nothing given back but on the system's pressure). None when frog-memory
/// cannot start (said). FROG_MEMORY_BENCH_LIMIT_MB=<MB>: a bench's hard ceiling on the process, past which an
/// allocation fails (a Job Object): for benches only.
fn memory_budget_start(args: &Args) -> Option<lilyframe_host::memory::Budget> {
    use lilyframe_host::memory;
    let flag: Vec<String> = args.memory_budget.iter().flat_map(|v| ["--memory-budget".to_owned(), v.clone()]).collect();
    // The saved setting (a prototype, QUESTIONS-OUVERTES Q20): %LOCALAPPDATA%\FrogEngine\memory-budget-mb.txt, its MB.
    let saved = std::env::var_os("LOCALAPPDATA")
        .map(|d| std::path::PathBuf::from(d).join("FrogEngine").join("memory-budget-mb.txt"))
        .and_then(|f| std::fs::read_to_string(f).ok())
        .filter(|s| s.len() <= 32);
    let bytes = memory::budget_from(&flag, saved.as_deref(), memory::machine_memory_mb());
    if let Some(mb) = std::env::var("FROG_MEMORY_BENCH_LIMIT_MB").ok().and_then(|v| v.trim().parse::<u64>().ok()).filter(|&m| m > 0)
        && let Err(e) = memory::bench_hard_limit(mb << 20)
    {
        eprintln!("memory: FROG_MEMORY_BENCH_LIMIT_MB={mb}: no hard limit ({e})");
    }
    match memory::Budget::new(bytes, js::wake) {
        Ok(budget) => {
            if let Err(e) = budget.watch_os() {
                eprintln!("memory: the system's memory pressure is not watched ({e})");
            }
            if args.memory {
                println!("memory budget: {:.0} MB{}", bytes as f64 / 1048576.0, if bytes == 0 { " (off)" } else { "" });
            }
            Some(budget)
        }
        Err(e) => {
            eprintln!("memory: no budget ({e})");
            None
        }
    }
}

/// What the memory budget saw, on one line (`--exit-after`'s report; benches read it).
fn memory_budget_line(s: &lilyframe_host::memory::Stats) -> String {
    let mb = |b: u64| b as f64 / 1048576.0;
    let kinds: Vec<String> = s.kinds.iter().map(|(k, used, given)| format!("{} {:.1} (gave {:.1})", k.name(), mb(*used), mb(*given))).collect();
    format!(
        "memory budget {:.1} MB: usage {:.1} MB, peak {:.1}, soft limit {:.1}, {} soft overs, {} hard overs, gave back {:.1} MB, {} pressure events; {}",
        mb(s.budget),
        mb(s.usage),
        mb(s.peak),
        mb(s.soft_limit),
        s.soft_overs,
        s.hard_overs,
        mb(s.released),
        s.pressure_events,
        kinds.join(", ")
    )
}

/// The options that script a run (its steps, its capture, its measures) rather than choose the app: a window the page
/// opens (`open_window`) is the user's, started without them (its steps replayed there would open it again).
const SCRIPTED_OPTIONS: &[&str] = &[
    "--viewport", "--resize-window", "--capture", "--batch", "--eval", "--capture-steps", "--frames", "--pinch-at",
    "--pinch", "--tab", "--click", "--trackpad", "--wheel-at", "--key", "--chord", "--type-text", "--menu", "--shot", "--wait", "--dblclick",
    "--rclick", "--context", "--look-up", "--drag", "--move", "--hover", "--press", "--select-all", "--select-word-at", "--select", "--edit",
    "--type", "--stats", "--steps-after", "--self-test", "--exit-after", "--bench", "--memory-profile",
];

/// Which of FrogLight's arguments belong to a `SCRIPTED_OPTIONS` option (the option and its value), by position.
static SCRIPTED_ARGUMENTS: std::sync::OnceLock<Vec<bool>> = std::sync::OnceLock::new();

/// macOS: the system allocator in its space-efficient mode (`MallocSpaceEfficient`): what is freed goes back to the
/// system at once and its caches stay small. libmalloc reads the variable before `main`, so the process starts itself
/// again with it (`exec`: the same process, its arguments and its descriptors). Wikipedia at rest 128 -> 88-100 MB,
/// its scrolling peak 176-182 -> 121-137 MB, the same CPU time. `FROGLIGHT_MALLOC_DEFAULT` keeps the default allocator.
#[cfg(target_os = "macos")]
fn space_efficient_malloc() {
    use std::os::unix::process::CommandExt;
    if std::env::var_os("MallocSpaceEfficient").is_some() || std::env::var_os("FROGLIGHT_MALLOC_DEFAULT").is_some() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let error = std::process::Command::new(exe).args(std::env::args_os().skip(1)).env("MallocSpaceEfficient", "1").exec();
    eprintln!("froglight: not restarted with MallocSpaceEfficient ({error}); going on with the default allocator");
}

/// FrogLight; a panic that ends it waits for its black box report first (blackbox::guard_main).
fn main() {
    // `--hot <froglight_core.dll>` (or FROGLIGHT_HOT): this executable only hosts the DLL, which runs FrogLight with these
    // same arguments and is replaced by each newer build of it (hot.rs).
    #[cfg(not(feature = "hot-core"))]
    if let Some(dll) = hot_dll() {
        hot::launch(&dll);
    }
    lilyframe_host::blackbox::guard_main(froglight_main);
}

/// The DLL `--hot` names (FROGLIGHT_HOT otherwise), for the executable.
#[cfg(not(feature = "hot-core"))]
fn hot_dll() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let named = args.iter().position(|a| a == "--hot").and_then(|i| args.get(i + 1).cloned());
    named.or_else(|| std::env::var("FROGLIGHT_HOT").ok()).filter(|p| !p.trim().is_empty())
}

/// Each of these photographs opened until it has made 50 million pixels, one after the other, by the reader the pages have. 0, or
/// 1 when one is not opened.
fn open_photographs(files: &[String]) -> i32 {
    for file in files {
        let mut made = 0u64;
        let bytes = std::fs::read(file).unwrap_or_default();
        while made < 50_000_000 {
            let Some(opened) = lilyframe_host::decode::decode_frames_here(&bytes) else {
                eprintln!("froglight: {file}: not opened");
                return 1;
            };
            made += u64::from(opened.width) * u64::from(opened.height);
        }
    }
    0
}

fn froglight_main() {
    #[cfg(target_os = "macos")]
    space_efficient_malloc();
    let _ = STOPPED_PAGE.set(lilyframe_host::last_resort::stopped_before());
    #[cfg(target_os = "macos")]
    mac_text::speak_the_users_language();
    media::start();
    if std::env::var_os("FROGLIGHT_TRACE_START").is_some() {
        lilyframe_host::trace::set_mark(trace);
    }
    trace("main entered");
    let raw: Vec<String> = process_args();
    // scalpel's process reader on Windows (proc_server.rs): nothing of a window, the engine or the page is loaded.
    if raw.get(1).map(String::as_str) == Some("--scalpel-proc") {
        proc_server::run();
    }
    // What an exporter asks of the runtime it is about to copy (parts.rs).
    if raw.len() == 2 && raw[1] == "--parts" {
        println!("{}", parts::COMPILED.iter().filter(|(_, has)| *has).map(|(name, _)| *name).collect::<Vec<_>>().join(" "));
        return;
    }
    // What a release is judged by (native/check-speed.sh): photographs opened over and over by the code as it was linked, with no
    // window nor engine.
    if raw.get(1).map(String::as_str) == Some("--open-photographs") {
        std::process::exit(open_photographs(&raw[2..]));
    }
    if let Some(result) = package::open_lite(&raw[1..]) {
        match result {
            Ok(code) => std::process::exit(code),
            Err(error) => {
                eprintln!("froglight: {error}");
                std::process::exit(1);
            }
        }
    }
    if raw.get(1).map(String::as_str) == Some("--check-shared") {
        let result = match &raw[2..] {
            [file] => aot::Application::check_shared(std::path::Path::new(file)),
            _ => Err("usage: froglight --check-shared app.lfb".into()),
        };
        if let Err(e) = result {
            eprintln!("froglight: {e}");
            std::process::exit(1);
        }
        return;
    }
    if raw.get(1).map(String::as_str) == Some("--diff") {
        let (Some(a), Some(b)) = (raw.get(2), raw.get(3)) else {
            eprintln!("froglight --diff a b [--diff-out d.bmp] [--rows y0,y1]");
            std::process::exit(64);
        };
        let out = raw.iter().position(|s| s == "--diff-out").and_then(|i| raw.get(i + 1)).map(String::as_str);
        let rows = raw.iter().position(|s| s == "--rows").and_then(|i| raw.get(i + 1)).and_then(|r| {
            let v: Vec<usize> = r.split(',').filter_map(|x| x.parse().ok()).collect();
            (v.len() == 2).then(|| (v[0], v[1]))
        });
        match diff::compare(a, b, out, rows) {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                eprintln!("froglight: {e}");
                std::process::exit(2);
            }
        }
    }
    let mut args = match parse() {
        Ok(a) => {
            let _ = UNBOUND_ARGS.set(a.unbound.clone());
            a
        }
        Err(e) => {
            eprintln!("froglight: {e}");
            eprintln!(
                "usage: froglight <page.lfb> [--size WxH] [--scroll y] [--capture shot.bmp] [--memory] … (see docs/froglight.md)"
            );
            eprintln!(
                "       an app: froglight --site <folder> --page <page> --app --grant froglet-native[,system][,project][,unbound] [--project-frog <frog>] [--unbound-launcher <bin/unbound-electron.js> [--unbound-node <node>]]"
            );
            eprintln!("       --prepare | --live <html,styling,render|all> --compiled <parts> --runtime <parts>");
            eprintln!("       --site dist [--shared | --modular | --standalone] [--auto | --lite] [--carry <file>] --build <app.lfb | directory | executable>");
            eprintln!("       --check-shared app.lfb   |   froglight app.lfb");
            #[cfg(all(windows, target_arch = "x86_64"))]
            eprintln!("       --site dist --app --shared --auto [--min-runtime X.Y.Z] --build MyApp.exe");
            std::process::exit(64);
        }
    };
    if let Some(choice) = &args.emoji_font
        && let Err(e) = lilyframe_host::clusters::set_emoji_font(choice)
    {
        eprintln!("froglight: --emoji-font {choice}: {e}");
        std::process::exit(64);
    }
    if args.launch.prepare {
        if let Err(e) = prepare_page(&args) {
            eprintln!("froglight: {e}");
            std::process::exit(1);
        }
        return;
    }
    // Frames handed to another process (`--frames-out`): the page's canvas transparent where it paints none, as a CEF
    // windowless browser's, which the app composites (OBS's browser source over its scene).
    if args.frames_out.is_some() || win_polish::glass_requested() || app::window_effect().is_some() {
        lilyframe_host::live::set_window_canvas(0);
    }
    // Nobody answers a box of a page's (`alert`): a line in the console in its place.
    if args.capture.is_some()
        || args.batch.is_some()
        || args.hidden
        || args.test.is_some()
        || args.test_serve
        || args.bench.is_some()
        || args.self_test
        || args.exit_after.is_some()
    {
        lilyframe_host::desktop::leave_unattended();
    }
    if let Some(plan) = args.batch.clone() {
        if let Err(e) = batch::run(args, &plan) {
            eprintln!("froglight: {e}");
            std::process::exit(1);
        }
        // (--hot: the batch left off for a newer build, which goes on from there: back to the executable.)
        if hot::reloading() {
            return;
        }
        std::process::exit(0);
    }
    // Another FrogLight's inspector in a window of its own: the inspector's UI is the site, its requests go to that
    // FrogLight and the answers come back (inspector.rs's RemoteUi). Nothing of the network, no snapshot, no resident.
    let mut remote_ui = None;
    if args.inspector_window {
        match inspector_window(&mut args) {
            Ok(r) => remote_ui = Some(r),
            Err(e) => {
                eprintln!("froglight: --inspector-window: {e}");
                std::process::exit(1);
            }
        }
    }
    // Several test files (a folder), several servers at once, or a watch: run on the FrogLights kept on for tests,
    // started as needed (pwserve.rs).
    if !args.test_list
        && let (Some(path), Some(site)) = (&args.test, &args.site)
        && (args.test_workers > 0 || args.test_watch || std::path::Path::new(path).is_dir())
    {
        let plan = pwserve::Plan {
            addr: args.test_addr.clone(),
            workers: args.test_workers.max(1),
            site: site.clone(),
            page: args.page.clone(),
            files: pwserve::test_files(path),
            grep: args.test_grep.clone(),
            isolate: args.test_isolate,
        };
        if plan.files.is_empty() {
            eprintln!("froglight test: no test file in {path}");
            std::process::exit(64);
        }
        if args.test_watch {
            pwserve::watch(&plan, path);
        }
        std::process::exit(pwserve::run_plan(&plan));
    }
    // A test file sent to the FrogLight kept on for tests, when one listens.
    if args.test_server
        && !args.test_list
        && let (Some(file), Some(site)) = (&args.test, &args.site)
    {
        match pwserve::client(&args.test_addr, site, &args.page, file, args.test_grep.as_deref(), args.test_isolate) {
            Some(code) => std::process::exit(code),
            None => println!("froglight test: no test server on {}: run here", args.test_addr),
        }
    }
    // A test server started with no site opens a blank page until its first request.
    if args.test_serve && args.site.is_none() && args.bundle.is_none() {
        let blank = std::env::temp_dir().join("froglight-test-serve");
        let _ = std::fs::create_dir_all(&blank);
        let _ = std::fs::write(blank.join("index.html"), "<!DOCTYPE html><html><body></body></html>");
        args.site = Some(blank.to_string_lossy().into_owned());
        args.page = "index.html".to_owned();
    }
    // Tests run hidden, as a capture does.
    if args.test.is_some() || args.test_serve {
        args.hidden = true;
    }
    let Some(bundle) = args.bundle.clone().or_else(|| args.site.clone()) else {
        eprintln!(
            "usage: froglight --site <folder> [--page index.html] [options], or froglight <page.lfb> [options]"
        );
        std::process::exit(64);
    };
    // A FrogLight kept for this site and page (--resident): told to show its window (or to end), and this one is done.
    if args.resident || args.quit_resident {
        let key = resident::key(&bundle, &args.page);
        if resident::signal(&key, args.quit_resident) {
            println!("froglight: {} the FrogLight kept for {bundle}", if args.quit_resident { "ended" } else { "showed" });
            std::process::exit(0);
        }
        if args.quit_resident {
            println!("froglight: no FrogLight kept for {bundle}");
            std::process::exit(0);
        }
        if args.capture.is_none() && !resident::become_resident(&key) {
            eprintln!("froglight: another FrogLight is starting for {bundle}: not kept");
        }
    }
    let res = run(args, &bundle, remote_ui);
    lilyframe_host::plugins::shutdown_all();
    // std.unbound's runs (Scalpel's apps on unbound-electron): their trees ended, their scratch folders removed.
    lilyframe_host::froglet::unbound::stop_all();
    if let Err(e) = res {
        eprintln!("froglight: {e}");
        std::process::exit(1);
    }
}

fn report_memory(label: &str, host: Option<&host::EngineHost>) {
    let (ws, private) = sys::memory();
    println!(
        "memory: {label}: working set {}, private {}, private working set {}",
        sys::mb(ws),
        sys::mb(private),
        sys::mb(sys::private_working_set())
    );
    if label == "before the trim" {
        let modules = sys::modules();
        let total: usize = modules.iter().map(|m| m.1).sum();
        println!("memory: {} modules mapped, {} of images (shared where they are system DLLs)", modules.len(), sys::mb(total));
        for (name, size) in modules.iter().take(10) {
            println!("memory:   {name:<40} {}", sys::mb(*size));
        }
        if let Some(h) = host {
            println!(
                "memory: {} faces rasterized, {} glyphs, {} textures uploaded ({} of pixels sent)",
                h.fonts.len(),
                h.glyphs.len(),
                h.textures.len() + h.images.textures,
                sys::mb(h.texture_bytes)
            );
        }
    }
}

#[derive(Default)]
struct SelfTest {
    window: Option<usize>,
    stage: u32,
    scrolled: f32,
    failures: Vec<String>,
}

/// A desktop layout on a phone (`desktop_width`, docs/mobile.md): zoomed so that its width fills the window's (less the
/// bars at its sides), again only when the window's width changed (a rotation), so that a pinch's or Ctrl +'s zoom
/// stays. Before the page is laid out for the window's size, in the frame and in the resize callback alike: fitted in
/// the frame only, a rotated phone's page was first laid out at the old zoom and heard a resize to 2846 px wide before
/// the one to 1280.
fn fit_desktop_layout(view: &mut lilyframe_host::view::View, desktop_width: Option<f64>, fitted: &mut Option<(i32, f32)>, win_w: i32) {
    let Some(layout) = desktop_width else { return };
    if win_w <= 0 || fitted.is_some_and(|(w, _)| w == win_w) {
        return;
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let sides = android::side_insets();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let sides = 0.0;
    let fit = ((win_w as f32 - sides).max(1.0) / layout as f32).clamp(0.25, 5.0);
    view.set_zoom(fit);
    *fitted = Some((win_w, fit));
}

/// The page's width the layout width exactly where the fit's arithmetic left it a hair off (1279.9999): the page's
/// `innerWidth` is the number the site asked for, as a phone's browser gives it.
fn snap_to_layout(bounds: Rect, desktop_width: Option<f64>) -> Rect {
    match desktop_width {
        Some(layout) if (bounds.w as f64 - layout).abs() < 0.01 => Rect::new(bounds.x, bounds.y, layout as f32, bounds.h),
        _ => bounds,
    }
}

/// Input posted to the hidden window as the system posts it (Win32 messages GLFW turns into its callbacks), checked
/// on the view: the pointer, a press, the wheel, the keys, typed characters.
fn self_test(t: &mut SelfTest, view: &lilyframe_host::view::View, title: &str, frame: u64) {
    const WM_KEYDOWN: u32 = 0x100;
    const WM_KEYUP: u32 = 0x101;
    const WM_MOUSEMOVE: u32 = 0x200;
    const WM_MOUSEWHEEL: u32 = 0x20A;
    let at = |x: i32, y: i32| ((y << 16) | (x & 0xFFFF)) as isize;
    if t.window.is_none() {
        t.window = sys::find_window(title);
    }
    let Some(w) = t.window else { return };
    let key = |vk: usize, scan: isize, extended: bool| {
        let l = 1 | (scan << 16) | if extended { 1 << 24 } else { 0 };
        sys::post(w, WM_KEYDOWN, vk, l);
        sys::post(w, WM_KEYUP, vk, l | (3 << 30));
    };
    match (t.stage, frame) {
        (0, f) if f >= 3 => {
            sys::post(w, WM_MOUSEMOVE, 0, at(200, 200));
            // One notch down: WHEEL_DELTA 120 negative.
            sys::post(w, WM_MOUSEWHEEL, ((-120i32 as u16) as usize) << 16, at(200, 200));
            t.stage = 1;
        }
        (1, f) if f >= 40 && !view.animating() => {
            t.scrolled = view.scroll_y();
            if t.scrolled <= 0.0 && view.max_scroll_y() > 0.0 {
                t.failures.push("the wheel did not scroll".into());
            }
            // End (VK_END, extended scan code 0x4F), then Home.
            key(0x23, 0x4F, true);
            t.stage = 2;
        }
        (2, f) if f >= 80 && !view.animating() => {
            if (view.scroll_y() - view.max_scroll_y()).abs() > 0.5 {
                t.failures.push(format!("End scrolled to {} of {}", view.scroll_y(), view.max_scroll_y()));
            }
            key(0x24, 0x47, true);
            t.stage = 3;
        }
        (3, f) if f >= 120 && !view.animating() => {
            if view.scroll_y() != 0.0 {
                t.failures.push(format!("Home left the page at {}", view.scroll_y()));
            }
            // Tab moves the focus.
            key(0x09, 0x0F, false);
            t.stage = 4;
        }
        (4, f) if f >= 130 => {
            if view.doc.focused().0.is_none() {
                t.failures.push("Tab focused nothing".into());
            }
            println!(
                "self-test: {} (wheel {:.0} px, End {:.0} px, Tab focused {:?})",
                if t.failures.is_empty() { "ok" } else { "FAILED" },
                t.scrolled,
                view.max_scroll_y(),
                view.doc.focused().0
            );
            for f in &t.failures {
                println!("self-test: {f}");
            }
            std::process::exit(if t.failures.is_empty() { 0 } else { 5 });
        }
        _ => {}
    }
}

/// What a wheel notch scrolls, in CSS pixels (WheelEvent.deltaY, as Chromium gives it on Windows): lilyframe-host's.
use lilyframe_host::session::{Input, WHEEL_PIXELS};
use lilyframe_host::view_link::Input as Heard;

type World = Option<js::JsBridge>;
type PageScripts = Option<lilyframe_host::scripts::Scripts>;

/// A scripted pointer move (a capture's step), as the user's.
fn scripted_move(world: &mut World, scripts: &mut PageScripts, view: &mut lilyframe_host::view::View, host: &mut host::EngineHost, at: (f32, f32)) {
    view.pointer(host, Pointer { kind: PointerKind::Move, x: at.0, y: at.1, button: 0, notches: 0.0, shift: false });
    script_input(world, scripts, view, Input::Move(at, 0));
}

/// The user's pointer moved (a batch's moves, coalesced): to the page's DOM first, then to the view (a drag the page took
/// ends the view's text selection).
fn give_move(world: &mut World, scripts: &mut PageScripts, view: &mut lilyframe_host::view::View, host: &mut host::EngineHost, at: (f32, f32), mods: i32) {
    if script_input(world, scripts, view, Input::Move(at, mods)) {
        view.cancel_selection_drag();
    }
    view.pointer(host, Pointer { kind: PointerKind::Move, x: at.0, y: at.1, button: 0, notches: 0.0, shift: false });
}

/// How far the hand went since this was last asked, to the page that has the pointer locked (`pointer_hold`), held at `at`.
fn give_held_move(world: &mut World, scripts: &mut PageScripts, view: &mut lilyframe_host::view::View, hold: &mut pointer_hold::PointerHold, at: (f32, f32), mods: i32) {
    let Some(by) = hold.take() else { return };
    if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
        lilyframe_host::session::held_move(w, s, view, at, by, mods);
    }
}

/// A button with the pointer held: the page's alone. (The view ends what a press before the lock began.)
#[allow(clippy::too_many_arguments)]
fn give_held_button(world: &mut World, scripts: &mut PageScripts, view: &mut lilyframe_host::view::View, host: &mut host::EngineHost, kind: PointerKind, at: (f32, f32), button: u32, mods: i32) {
    script_input(world, scripts, view, Input::Button(kind, at, button, mods));
    if kind == PointerKind::Up {
        view.pointer(host, Pointer { kind, x: at.0, y: at.1, button, notches: 0.0, shift: mods & keys::MOD_SHIFT != 0 });
    }
}

/// Escape with the pointer held: to the scripts of what has the keys, whose lock it ends, then to whatever else has one.
fn give_held_escape(world: &mut World, scripts: &mut PageScripts, view: &mut lilyframe_host::view::View, mods: i32) {
    script_input(world, scripts, view, Input::Key(keys::ESCAPE, keys::PRESS, mods, None, true));
    if view.holds_pointer() {
        end_pointer_lock(world, scripts, view);
    }
}

fn end_pointer_lock(world: &mut World, scripts: &mut PageScripts, view: &mut lilyframe_host::view::View) {
    if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
        lilyframe_host::session::end_pointer_lock(w, s, view);
    }
}

/// The page asked to go elsewhere (`location`): a page of the same site (another one, the same with another query, the
/// same again) opens in its place, FrogLight started again on it with the same arguments; a web address opens in the
/// system's browser. (In the same process later: the page and its scripts replaced in the window.)
fn navigate(url: &str, site_root: Option<&str>, leave: impl FnOnce()) {
    // (From the page that says that the application's was ended, whose one link asks for that one.)
    if stopped_page().is_some() {
        match start_over().spawn() {
            Ok(_) => {
                drop(StoppedFolder);
                std::process::exit(0)
            }
            Err(e) => return eprintln!("navigate: FrogLight could not be started again: {e}"),
        }
    }
    let Some(page) = page_of_site(url, site_root, "navigate") else { return };
    eprintln!("navigate: {page}");
    leave();
    // (Android: an app does not start its own process again; the window is closed and FrogLight run again in this one
    // on the same activity window, android.rs.)
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let mut args = vec![process_args().first().cloned().unwrap_or_default()];
        args.extend(again(&page, false));
        android::restart(args);
        return;
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(again(&page, false)).spawn()) {
        Ok(_) => {
            lilyframe_host::froglet::unbound::stop_all();
            std::process::exit(0)
        }
        Err(e) => eprintln!("navigate: FrogLight could not be started again: {e}"),
    }
}

/// What happened to the page this process takes the place of (lilyframe-host's last_resort.rs), read once as it starts.
static STOPPED_PAGE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

fn stopped_page() -> Option<&'static str> {
    STOPPED_PAGE.get()?.as_deref()
}

/// This same program with the same arguments.
fn start_over() -> std::process::Command {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap_or_else(|_| "froglight".into()));
    command.args(process_args().into_iter().skip(1));
    command
}

/// The window of a page that was ended, its process with it: opened again on a page that says what happened. (Called on a thread of
/// the bridge's, just before the end.)
fn open_stopped(what: &str) {
    let mut command = start_over();
    lilyframe_host::last_resort::told(&mut command, what);
    if let Err(e) = command.spawn() {
        eprintln!("froglight: no window to say so in: {e}");
    }
    // (What this one started ends with it; no longer than a second, whatever it does: the old window stays beside the new one meanwhile.)
    let (said, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        lilyframe_host::froglet::unbound::stop_all();
        let _ = said.send(());
    });
    let _ = heard.recv_timeout(std::time::Duration::from_secs(1));
}

/// The folder of the page such a window shows, while it is open.
static STOPPED_FOLDER: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

struct StoppedFolder;

impl StoppedFolder {
    /// Made for it, the user's alone: a name that is taken is somebody else's, whatever is there.
    fn make() -> std::io::Result<&'static std::path::Path> {
        Self::forget_those_of_the_dead();
        let mut made = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut made, 0o700);
        for n in 0..100 {
            let folder = std::env::temp_dir().join(format!("froglight-stopped-{}-{n}", std::process::id()));
            match made.create(&folder) {
                Ok(()) => return Ok(STOPPED_FOLDER.get_or_init(|| folder)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(std::io::ErrorKind::AlreadyExists.into())
    }

    /// What processes that did not end by themselves left.
    fn forget_those_of_the_dead() {
        for folder in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
            let name = folder.file_name();
            let Some(pid) = name.to_str().and_then(|n| n.strip_prefix("froglight-stopped-")).and_then(|n| n.split('-').next()).and_then(|n| n.parse::<u32>().ok()) else { continue };
            #[cfg(unix)]
            // SAFETY: no signal is sent: whether the process is there is asked.
            let gone = unsafe { libc::kill(pid as i32, 0) } != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
            #[cfg(not(unix))]
            let gone = pid == std::process::id();
            // (A folder of this user's and no link: the temporary folder is everybody's on some systems.)
            let Ok(there) = std::fs::symlink_metadata(folder.path()) else { continue };
            #[cfg(unix)]
            // SAFETY: a question with no argument.
            let mine = std::os::unix::fs::MetadataExt::uid(&there) == unsafe { libc::geteuid() };
            #[cfg(not(unix))]
            let mine = true;
            if gone && mine && there.is_dir() {
                let _ = std::fs::remove_dir_all(folder.path());
            }
        }
    }
}

impl Drop for StoppedFolder {
    fn drop(&mut self) {
        if let Some(folder) = STOPPED_FOLDER.get() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// Such a window: the same one, on a folder of one page that says what happened, with nothing of the application.
fn on_stopped_page(args: &mut Args, what: &str) -> Result<StoppedFolder, String> {
    let no_page = |e: std::io::Error| format!("no page to say that the application's was stopped ({what}): {e}");
    let folder = StoppedFolder::make().map_err(no_page)?;
    std::fs::write(folder.join("index.html"), lilyframe_host::last_resort::page(what)).map_err(no_page)?;
    (args.site, args.page, args.keep_compiled) = (Some(folder.to_string_lossy().into_owned()), "index.html".into(), None);
    Ok(StoppedFolder)
}

/// The page asked for another window on a page of its site (`window.open` on the user's gesture, VS Code's New Window):
/// another FrogLight started on it with the same arguments, beside this one (each window its own process).
fn open_window(url: &str, site_root: Option<&str>) {
    let Some(page) = page_of_site(url, site_root, "open") else { return };
    eprintln!("open: a window on {page}");
    // (Android: one window per activity; the page opens in its place, as a phone's browser opens a tab over the page.)
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let mut args = vec![process_args().first().cloned().unwrap_or_default()];
        args.extend(again(&page, true));
        android::restart(args);
        return;
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if let Err(e) = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(again(&page, true)).spawn()) {
        eprintln!("open: FrogLight could not be started: {e}");
    }
}

/// The page of the site an address names (its query and fragment kept), by the one rule of confinement
/// (`files::site_page`: a prefix of text let `..%2f` and a junction of the site's lead out of it, the audit of
/// 2026-11-25); None, said, for anything else.
fn page_of_site(url: &str, site_root: Option<&str>, what: &str) -> Option<String> {
    // Another site or a mail never comes here: lilyframe-host hands it to the system's browser or mail client on the
    // user's gesture or with `open-external` (take_opened), else not at all.
    let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
    if matches!(scheme.as_str(), "http" | "https" | "mailto") {
        eprintln!("{what}: {url}: an address outside the app is opened by the host's rules only");
        return None;
    }
    let Some(root) = site_root else {
        eprintln!("{what}: {url}: FrogLight opens another page of a site compiled from its folder only");
        return None;
    };
    let (address, rest) = url.find(['?', '#']).map_or((url, ""), |i| url.split_at(i));
    let Some(page) = lilyframe_host::files::site_page(root, address) else {
        eprintln!("{what}: {url} is not a page of the site {root}");
        return None;
    };
    Some(format!("{page}{rest}"))
}

/// This FrogLight's arguments for another one on `page` of the same app: `--page` replaced, the folders the user picked
/// in this window's dialogs granted again (`desktop::chosen`: VS Code reloads the page on the folder opened from its
/// dialog, which must still read it), and for a window of its own, not the resident one (`--resident`,
/// `--quit-resident` dropped) nor a scripted run (`SCRIPTED_OPTIONS` dropped). A folder whose path holds a grant's separators (`,` `;` `|`) is not carried.
fn again(page: &str, own_window: bool) -> Vec<String> {
    let scripted = SCRIPTED_ARGUMENTS.get();
    let mut args: Vec<String> = process_args()
        .into_iter()
        .skip(1)
        .enumerate()
        .filter(|(k, _)| !(own_window && scripted.is_some_and(|s| s.get(*k).copied().unwrap_or(false))))
        .map(|(_, a)| a)
        .collect();
    match args.iter().position(|a| a == "--page") {
        Some(i) if i + 1 < args.len() => args[i + 1] = page.to_owned(),
        _ => args.extend(["--page".to_owned(), page.to_owned()]),
    }
    if own_window {
        args.retain(|a| a != "--resident" && a != "--quit-resident");
    }
    let folders: Vec<String> = lilyframe_host::desktop::chosen()
        .into_iter()
        .filter(|p| p.is_dir())
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| !p.contains([',', ';', '|']) && p.trim() == p)
        .collect();
    if !folders.is_empty() {
        args.extend(["--grant".to_owned(), format!("fs={}", folders.join(";"))]);
    }
    args
}

/// A scripted press and release of a button (GLFW's) at a point, the pointer moved there first, as the user's.
fn scripted_click(world: &mut World, scripts: &mut PageScripts, view: &mut lilyframe_host::view::View, host: &mut host::EngineHost, at: (f32, f32), button: u32) {
    scripted_move(world, scripts, view, host, at);
    if !script_input(world, scripts, view, Input::Button(PointerKind::Down, at, button, 0)) {
        view.pointer(host, Pointer { kind: PointerKind::Down, x: at.0, y: at.1, button, notches: 0.0, shift: false });
    }
    script_input(world, scripts, view, Input::Button(PointerKind::Up, at, button, 0));
    view.pointer(host, Pointer { kind: PointerKind::Up, x: at.0, y: at.1, button, notches: 0.0, shift: false });
}

/// macOS: the context menu a press asked for, until it opens.
#[cfg(target_os = "macos")]
struct AskedMenu {
    menu: lilyframe_host::MenuAt,
    word: Option<lilyframe_host::WordAt>,
    /// Where the page is in the window (the inspector may move it).
    moved: (f32, f32),
    /// The button that asked for it, while it is down.
    held: Option<i32>,
}

#[cfg(target_os = "macos")]
impl AskedMenu {
    fn of(view: &mut lilyframe_host::view::View, pointer: (f32, f32), page: (f32, f32), button: i32) -> Option<AskedMenu> {
        let menu = view.take_menu()?;
        let word = view.word_at(page.0, page.1);
        Some(AskedMenu { menu, word, moved: (pointer.0 - page.0, pointer.1 - page.1), held: Some(button) })
    }

    /// (The menu heard the button let go of. A word the user ignored or taught is no longer a mistake.)
    fn closed(&self, view: &mut lilyframe_host::view::View) {
        if let Some(button) = self.held {
            push(Event::Button(button, 0, 0));
        }
        if self.menu.checked {
            view.check_again();
        }
    }
}

/// What the user chose in the system's menu, done as the page's own: its keys for the clipboard, which its scripts hear.
#[cfg(target_os = "macos")]
fn do_chosen(chosen: mac_text::Chosen, menu: &lilyframe_host::MenuAt, images: &ImageStore) {
    use mac_text::Chosen;
    let press = |letter: char| {
        let key = lilyframe_host::keyboard::place(letter as i32, keys::MOD_SUPER);
        push(Event::Key(key, keys::PRESS, keys::MOD_SUPER));
        push(Event::Key(key, keys::RELEASE, keys::MOD_SUPER));
    };
    let address = menu.image.as_deref().unwrap_or("");
    let file = || images.file_of(menu.image_key.as_deref()?);
    match chosen {
        Chosen::Cut => press('X'),
        Chosen::Copy => press('C'),
        Chosen::Paste => press('V'),
        Chosen::SelectAll => press('A'),
        Chosen::Correct { text, start, count } => push(Event::Compose(Composing::Correct { text, start: start as u32, count: count as u32 })),
        Chosen::CopyLink => mac_text::copy_link(menu.link.as_deref().unwrap_or("")),
        Chosen::CopyImage => {
            if !file().is_some_and(|f| mac_text::copy_image(&f)) {
                eprintln!("froglight: the image {} cannot be copied", lilyframe_host::images::traced(address));
            }
        }
        Chosen::SaveImage => {
            let Some(bytes) = file() else {
                eprintln!("froglight: the image {} cannot be read", lilyframe_host::images::traced(address));
                return;
            };
            let folder = std::env::var("HOME").map(|h| format!("{h}/Downloads/")).unwrap_or_default();
            let options = lilyframe_host::desktop::SaveOptions {
                title: None,
                button: None,
                default_path: Some(folder + &lilyframe_host::images::file_name(address, &bytes)),
            };
            if let Some(Some(path)) = lilyframe_host::desktop::save_dialog(&options)
                && let Err(error) = std::fs::write(&path, bytes)
            {
                eprintln!("froglight: {}: {error}", path.display());
            }
        }
    }
}

/// A scripted key pressed and released (and the character it types), as the user's.
fn scripted_key(
    world: &mut World,
    scripts: &mut PageScripts,
    view: &mut lilyframe_host::view::View,
    host: &mut host::EngineHost,
    key: i32,
    mods: i32,
    typed: Option<char>,
) {
    // (A scripted key is named by its character; the view takes the keyboard's places.)
    let place = lilyframe_host::keyboard::place(key, mods);
    if !script_input(world, scripts, view, Input::Key(key, keys::PRESS, mods, typed, false)) {
        if key != 0 {
            view.key(host, place, keys::PRESS, mods);
        }
        if let Some(c) = typed
            && !script_input(world, scripts, view, Input::Text(c as u32))
        {
            view.text(host, c as u32);
        }
    }
    script_input(world, scripts, view, Input::Key(key, keys::RELEASE, mods, None, false));
    if key != 0 {
        view.key(host, place, keys::RELEASE, mods);
    }
}

/// A scripted key given to the focused WebContentsView's page as the user's: pressed (typing its character unless the
/// page cancelled it), then released.
fn view_page_key(pages: &mut lilyframe_host::view_pages::ViewPages, host: &mut host::EngineHost, key: i32, mods: i32, typed: Option<char>) {
    let key = lilyframe_host::keyboard::place(key, mods);
    if pages.key(host, key, keys::PRESS, mods, typed) == Some(false)
        && let Some(c) = typed
    {
        pages.text(host, c as u32);
    }
    pages.key(host, key, keys::RELEASE, mods, None);
}

/// Gives the page's scripts the user's input (lilyframe-host's `session::script_input`, the same the C ABI's live pages
/// use); true when the page took it (cancelled it, or its default action did something).
fn script_input(
    world: &mut Option<js::JsBridge>,
    scripts: &mut Option<lilyframe_host::scripts::Scripts>,
    view: &mut lilyframe_host::view::View,
    input: Input,
) -> bool {
    let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) else { return false };
    lilyframe_host::session::script_input(w, s, view, input)
}

/// The same for what an input method did (`lilyframe_host::composing`).
fn script_compose(
    world: &mut Option<js::JsBridge>,
    scripts: &mut Option<lilyframe_host::scripts::Scripts>,
    view: &mut lilyframe_host::view::View,
    c: &Composing,
) -> bool {
    let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) else { return false };
    lilyframe_host::session::script_compose(w, s, view, c)
}

/// Makes the scripts' world of a page without scripts, for what its user does now: a link followed, a list opened, a form
/// sent are that world's. The page stays as it was, its site read again.
fn wake_page(
    reopen: &mut Option<lilyframe_host::live::Reopen>,
    view: &mut lilyframe_host::view::View,
    grants: &lilyframe_host::grants::Grants,
) -> Option<(js::JsBridge, lilyframe_host::scripts::Scripts)> {
    let began = Instant::now();
    let Some(mut world) = js::JsBridge::new() else {
        eprintln!("froglight: the page's links, lists and forms need the JS bridge: set FROG_JSBRIDGE or put it beside froglight");
        return None;
    };
    let (dom, live) = match reopen.take()?.wake(view) {
        Ok(woken) => woken,
        Err(why) => {
            eprintln!("froglight: {why}");
            return None;
        }
    };
    view.opens_pages = true;
    let size = (view.bounds.w as f64, view.bounds.h as f64);
    let mut scripts = lilyframe_host::scripts::Scripts::start_with_preload(&mut world, view, &dom, &[], size, live, "", grants.clone(), None);
    world.set_budget(lilyframe_host::scripts::ENTRY_MS);
    scripts.tell_ticks(&mut world, view);
    // (Loaded and laid out, as the page its user sees: the input finds what it is over, and what it does comes after the
    // page's own start.)
    scripts.frame(&mut world, view);
    view.reflow();
    println!("scripts: a world made for the user's input in {:.1} ms (the page has none)", ms_since(began, Instant::now()));
    Some((world, scripts))
}

/// Whether a window of FrogLight's own is made hidden and shown once its first frame is in it: on macOS, and on
/// Windows unless this FrogLight is resident (its window is another start's to show again: resident.rs).
fn shown_at_first_frame() -> bool {
    cfg!(target_os = "macos") || (cfg!(windows) && !resident::active())
}

fn trace(stage: &str) {
    // FROGLIGHT_TRACE_START=1: when each start-up stage was reached, counted from the process's creation by the system.
    if std::env::var_os("FROGLIGHT_TRACE_START").is_some() {
        let (process, thread) = sys::cpu_ms();
        // (The clock of the day too, in milliseconds: against the main process's, which asked for the page.)
        let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let (instructions, cycles, fast, faults) = sys::work();
        eprintln!(
            "start: {stage} at {:.1} ms (cpu: process {process:.1} ms, main thread {thread:.1} ms; {instructions:.0} M instructions, {cycles:.0} M cycles, {fast:.0} % on fast cores, {faults:.1} k pages; clock {clock})",
            sys::since_process_start_ms()
        );
    }
    // FROG_MEMORY_MAP=1: what each stage committed, said by owner at the end (memmap.rs).
    if memmap::on() {
        memmap::mark(stage);
    }
    // The black box: each start-up stage a marker on the timeline (the page's load, in the report).
    lilyframe_host::blackbox::instant(lilyframe_host::blackbox::PAGE, c"stage", Some(stage));
    if std::env::var_os("FROGLIGHT_TRACE_MEMORY").is_some() {
        let (ws, private) = sys::memory();
        eprintln!("trace: {stage}: working set {}, private {}", sys::mb(ws), sys::mb(private));
    }
}

/// The GPU memory the driver and the engine keep for the process handed back (engine_trim_gpu_memory), between two
/// frames: after a memory budget's pass gave textures back, and at rest once the layer targets went. An engine without
/// the export does nothing; FROGLIGHT_GPU_TRIM=0 neither (to compare). FROG_TRACE_MEMORY=1 says what it gave back.
fn trim_gpu(e: &engine::Engine, window: i32) {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *OFF.get_or_init(|| std::env::var_os("FROGLIGHT_GPU_TRIM").is_some_and(|v| v == "0")) {
        return;
    }
    let Some(trim) = e.optional.engine_trim_gpu_memory else { return };
    let trace = std::env::var_os("FROG_TRACE_MEMORY").is_some();
    let before = trace.then(sys::memory);
    // SAFETY: the engine's export, called on the loop's thread between two frames with the loop's own window.
    let answer = unsafe { trim(window) };
    if let Some((_, private)) = before {
        eprintln!("memory: gpu trim {answer}, private {} -> {}", sys::mb(private), sys::mb(sys::memory().1));
    }
}

/// Prepare the initial document before opening a window. No JS, native app logic or GPU required.
fn prepare_page(args: &Args) -> Result<(), String> {
    let launch = args.launch.resolve(args.site.as_deref(), args.watch || args.watch_capture.is_some())?;
    let site = args.site.as_deref().ok_or("--prepare needs --site <folder>")?;
    let (w, h) = args.size.unwrap_or((1000, 1000));
    if w <= 0 || h <= 0 || w > 32768 || h > 32768 {
        return Err("--prepare needs a positive window size".into());
    }
    let lite = args.lite || args.auto_profile || args.package == Some(package::Mode::Standalone);
    let build = args.build.as_ref().map(|_| aot::Build::new(lite, args.carry.clone()));
    if build.is_some() && (lite || cfg!(feature = "static-engine")) {
        // (FrogLight Lite draws each text in the font chosen here. With the engine linked in, no FROG_ENGINE names a file to
        // ask: a page's characters its fonts lack were laid out as boxes.)
        engine::install_font_fallback();
    }
    if build.is_some() && (!lilyframe_host::files::page_of_site(site, &args.page) || !launch.fully_compiled()) {
        return Err("--build needs a local HTML entry point and all components compiled".into());
    }
    let store: lilyframe_host::prepared::Cache = match &build {
        Some(archive) => archive.clone(),
        None => launch.cache().ok_or("no compiled components or no private build cache")?,
    };
    let mut device = lilyframe_host::device::get();
    if let Some(form) = args.device {
        (device.form_factor, device.touch) = (form, form != "desktop");
    }
    if let Some(platform) = args.platform {
        device.platform = platform;
    }
    device.marks_root = true;
    lilyframe_host::device::set(device);
    let mut options = ViewOptions { states: args.states, ..ViewOptions::default() };
    if let Some(bar) = args.scrollbar.clone() {
        options.scrollbar = bar;
        options.page_scrollbar = false;
    }
    let _scope = lilyframe_host::prepared::enter(Some(store.clone()));
    // A bundle is the application its page's manifest says, `--app` said or not.
    let app = args.app
        || build.is_some()
            && lilyframe_host::prepared::during_open(None, || lilyframe_host::live::LiveSite::open(site, &args.page, w as f64, h as f64))?
                .app_manifest()
                .is_some_and(|manifest| manifest.has_its_window());
    let mut page = open_page(site, &args.page, (w, h), app, true, (args.overlay_color, args.overlay_symbol_color), options, None)?;
    page.view.use_prepared_plan(store.clone());
    page.view.prepare_plan(w as f64, h as f64).map_err(|e| format!("paint order: {e:?}"))?;
    store.check()?;
    if let (Some(archive), Some(output)) = (build, args.build.as_deref()) {
        if !args.lite && args.package != Some(package::Mode::Standalone)
            && let Some(dom) = page.dom.as_ref() && lilyframe_host::froglet::script_of(&dom.document)?.is_none() {
            match aot_scripts::prepare(dom, site, &args.page) {
                Ok(n) => eprintln!("froglight: {n} scripts prepared for the local bridge"),
                Err(e) => eprintln!("froglight: JS preparation unavailable ({e}), retaining the scripts"),
            }
        }
        return package::publish(args, app, &archive, site, (w, h), &page, std::path::Path::new(output));
    }
    println!("froglight: prepared {} at {w}x{h} ({} nodes)", args.page, page.view.page.nodes.len());
    Ok(())
}

/// A small page of the kit's own (`warm.html`, beside the blank page a host waits on) compiled and thrown away before
/// the page is known: the code, the tables and the system's fonts any page needs are then in memory, and the page's own
/// compilation takes a third of the time it takes in a process that has never done one (react.dev: 87 ms, then 29).
/// Nothing of it is kept but that; it has no script and no face of its own, and names no other file.
#[cfg(target_os = "macos")]
fn compile_warm(args: &Args) -> Option<impl FnOnce() + Send + 'static> {
    let site = args.site.clone().filter(|s| std::path::Path::new(s).join(WARM).is_file())?;
    let (width, height) = args.size.unwrap_or((1280, 800));
    Some(move || drop(lilyframe_host::open_site(&site, WARM, f64::from(width), f64::from(height), None)))
}

#[cfg(target_os = "macos")]
const WARM: &str = "warm.html";

/// The pixels the warm page is drawn into: what is out of them costs the GPU nothing, its programs are the same.
#[cfg(target_os = "macos")]
const WARM_SURFACE: (i32, i32) = (512, 512);

/// The same page laid out and drawn into a small surface nobody shows, on the page's own thread with the engine's fonts:
/// only in a host started ahead of any navigation (`--warm`), which has the time. (Drawn, not only listed: the system
/// compiles the GPU's programs, the first upload to the glyphs' atlas's included, when a frame first uses them.)
#[cfg(target_os = "macos")]
fn lay_out_warm(e: &'static Engine, window: i32, renderer: &mut renderer::Renderer, args: &Args, scale: f32) {
    let Some(site) = args.site.as_deref().filter(|s| std::path::Path::new(s).join(WARM).is_file()) else { return };
    let (width, height) = args.size.unwrap_or((1280, 800));
    lilyframe_host::set_screen_scale(f64::from(scale));
    let Ok(mut opened) = lilyframe_host::open_site(site, WARM, f64::from(width), f64::from(height), None) else { return };
    let mut host = host::EngineHost::new(e, window, scale, ImageStore::new(std::mem::take(&mut opened.images)));
    let mut list = DrawList::new();
    host.images.begin_frame();
    let _ = opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, width as f32, height as f32), scale);
    let mut surfaces = view_surface::Pool::default();
    // (Of a page host's own kind: a program is compiled for what it draws into. The page may be known by now.)
    if !sys::input_ready()
        && let Ok(Some(fbo)) = surfaces.acquire(WARM_SURFACE.0, WARM_SURFACE.1)
    {
        // SAFETY: the engine's export, its context current on this thread, a framebuffer of that size.
        unsafe { (e.engine_bind_render_target)(fbo, WARM_SURFACE.0, WARM_SURFACE.1) };
        renderer.output = Some(fbo);
        renderer.draw(e, &list, WARM_SURFACE.0, WARM_SURFACE.1, scale, 0xFFFF_FFFF);
        renderer.output = None;
        view_surface::finish();
    }
    let images = std::mem::replace(&mut host.images, ImageStore::new(Default::default()));
    lilyframe_host::view::Host::drop_images(&mut host, images);
}

/// The side of a page host's window (never seen, its size's pixels kept five times by the system): a small one, the page
/// laid out as in a window of the size asked for until its view says its own.
const UNSEEN: i32 = 32;

/// What a page host made before it knew its page (`--view-out` with `--prepare-window`): started with the navigation, it
/// waits for the page's answer with its window, its renderer and its scripts' world made, which any page needs.
struct Ready {
    window: i32,
    renderer: renderer::Renderer,
    world: Option<js::JsBridge>,
    /// The primary screen's pixels per point: asked anew after a wait, AppKit reads the screens again (15 ms).
    #[cfg(target_os = "macos")]
    scale: f64,
}

impl Ready {
    fn make(e: &'static Engine, args: &Args) -> Result<Ready, String> {
        // (The system's fonts, read by the first page that names one, and its variable `system-ui`, read whole by the
        // first page in it, for some 25 ms: beside the rest. Of the file, only its axes are kept.)
        #[cfg(target_os = "macos")]
        let _ = std::thread::Builder::new().name("platform fonts".into()).spawn(|| {
            lilyframe_host::prepare_platform_fonts();
            lilyframe_host::prepare_ui_font();
        });
        // (Beside the window, the renderer and the scripts' world, which take longer than it.)
        #[cfg(target_os = "macos")]
        let compiling = compile_warm(args).and_then(|work| std::thread::Builder::new().name("warm up".into()).stack_size(8 << 20).spawn(work).ok());
        set_up_text(e);
        sys::keep_window_while_busy();
        // SAFETY: the engine is started, on this thread, which is the loop's.
        let window = unsafe {
            (e.window_set_hidden_hint)(1);
            let window = (e.window_create)(UNSEEN, UNSEEN, c"".as_ptr(), 0);
            if !window_made(window) {
                return Err("the engine could not open a window".into());
            }
            (e.window_make_context_current)(window);
            window
        };
        trace("window made ahead");
        #[cfg(windows)]
        view_surface::use_engine(e);
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut renderer = renderer::Renderer::new(e, window)?;
        trace("renderer made ahead");
        // (Only where nothing but these arguments says what the page's scripts are granted, as `run` works it out: no
        // project's manifest, no folder the user chose in an earlier run. `run` checks that it is what it grants.)
        let world = if args.scripts && args.project.is_none() && args.grant.fs.is_none() {
            js::set_capabilities(with_net_local(capabilities(&args.grant, args.net.as_deref()), &args.net_local) + &js::storage_line(None, false));
            js::JsBridge::new()
        } else {
            None
        };
        trace("scripts' world made ahead");
        // (AppKit's own start, at the first events asked for: nothing of the page's hears them.)
        // SAFETY: the engine's export, on the loop's thread, no callback set yet.
        unsafe { (e.window_poll_events)() };
        trace("first events polled ahead");
        #[cfg(target_os = "macos")]
        let scale = no_window::scale().unwrap_or_else(window_motion::mac::primary_scale);
        #[cfg(target_os = "macos")]
        if args.warm && !sys::input_ready() {
            // (The compilation's own warm-up first: two of them at once would do the same work twice.)
            if let Some(compiling) = compiling {
                let _ = compiling.join();
            }
            // (The page may be known by now: it is what is laid out then.)
            if !sys::input_ready() {
                lay_out_warm(e, window, &mut renderer, args, scale as f32);
                trace("warmed up");
            }
        }
        Ok(Ready {
            window,
            renderer,
            world,
            #[cfg(target_os = "macos")]
            scale,
        })
    }

    /// How long a page host waits for its page before it rests: a navigation's own has it sooner.
    #[cfg(any(unix, windows))]
    const RESTS_AFTER: Duration = Duration::from_millis(1500);

    /// What making it took and nothing needs any more, given back: its scripts' garbage, the free memory.
    #[cfg(any(unix, windows))]
    fn rest(&mut self, e: &Engine) {
        if let Some(world) = self.world.as_mut() {
            world.trim();
        }
        trim_gpu(e, self.window);
        if screen_room::may_give_back()
            && let Some(trim_ws) = e.optional.engine_trim_working_set
        {
            // SAFETY: the engine's export, on the loop's thread.
            unsafe { trim_ws() };
        }
        sys::trim();
    }
}

/// The engine's text, once it is started: as Edge draws it (DirectWrite ClearType, Skia's gamma tables, quarter-pixel
/// pens), before the page's fonts are made; FROG_TEXT_RENDERING chooses otherwise (as the C# host since d3bc279a). An
/// engine without text options draws its own text.
fn set_up_text(e: &Engine) {
    // SAFETY: the engine's exports, the engine started.
    unsafe {
        (e.font_init)();
        if std::env::var_os("FROG_TEXT_RENDERING").is_none_or(|v| v.is_empty())
            && let Some(preset) = e.optional.font_set_render_preset
        {
            preset(engine::c("edge").as_ptr());
        }
    }
}

/// The title a window is made with.
fn window_title(args: &Args, electron: Option<&electron::StartOptions>, opened: &lilyframe_host::Opened, bundle: &str) -> String {
    match electron.and_then(|s| s.title.clone()) {
        Some(t) => t,
        // An app's own window is titled by its page (its `<title>`, else its manifest's name: what `AppChrome::sync`
        // gives it at each frame, known here before the window is made, so that it never shows another), else by the
        // app it was started as (a browser's PWA window shows the app, not the folder it was installed in).
        None => app::opening_title(
            opened.view.app_window.as_ref().filter(|_| electron.is_none()),
            opened.view.document_title.as_deref(),
            args.app_name.as_deref().filter(|_| args.app),
            &opened
                .meta
                .get("site")
                .map(|s| s.rsplit(['\\', '/']).next().unwrap_or(s).to_owned())
                .unwrap_or_else(|| bundle.to_owned()),
        ),
    }
}

/// Whether the engine's `window_create` made a window: 0 says it could not (the graphics refused one), and is the number
/// of its own hidden window, which a window's calls are not for (the program ended on a null pointer, 2026-12-23). A
/// phone's shell makes its own window, and numbers it as it likes.
fn window_made(window: i32) -> bool {
    window > 0 || cfg!(any(target_os = "android", target_os = "ios")) && window == 0
}

#[cfg(test)]
#[test]
fn a_window_the_engine_could_not_make_is_none() {
    assert!(window_made(1));
    assert!(!window_made(-1));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    assert!(!window_made(0));
}

fn run(mut args: Args, bundle: &str, mut remote_ui: Option<inspector::RemoteUi>) -> Result<(), String> {
    let started = Instant::now();
    let _stopped = stopped_page().map(|what| on_stopped_page(&mut args, what)).transpose()?;
    let (application, early_engine) = if args.site.is_none() && args.bundle.is_some() {
        let open = || aot::Application::open(std::path::Path::new(bundle), args.grant.froglet_native);
        #[cfg(target_os = "macos")]
        let parallel = args.app && args.electron.is_none() && !args.hidden && args.capture.is_none()
            && std::env::var_os("FROGLIGHT_SERIAL_START").is_none();
        #[cfg(not(target_os = "macos"))]
        let parallel = false;
        if parallel {
            std::thread::scope(|scope| {
                // Discovery checks the export name on disk. Keep that scan
                // beside validation so AppKit can start immediately. All
                // library loading still happens on the main thread below.
                let discover = || open().map(|app| (app, Some(engine::find())));
                let Ok(packed) = std::thread::Builder::new().name("open app".into()).spawn_scoped(scope, discover) else {
                    return Ok::<_, String>((open()?, None));
                };
                #[cfg(target_os = "macos")]
                window_motion::mac::prepare_application();
                trace("application prepared");
                packed.join().map_err(|_| "app bundle worker failed")?
            })?
        } else {
            (open()?, None)
        }
    } else {
        (None, None)
    };
    let packaged = application.is_some();
    if let Some(app) = &application {
        if args.electron.is_some() || args.watch || args.watch_capture.is_some() || args.launch.overridden() {
            return Err("use --site to change launch modes, watch files or load an Electron page".into());
        }
        args.site = Some(app.site());
        if !args.page_named {
            args.page = app.page.clone();
        }
        args.app |= app.app;
        args.size.get_or_insert(app.size);
    }
    // A re-open, viewport change, or live script can need the original sheets after startup.
    // (The bundle's first page alone was compiled ahead: another of its pages is compiled from its file, as a site's.)
    let ahead = application.as_ref().filter(|app| args.page.split(['?', '#']).next() == Some(app.page.as_str()));
    let _packed_scope = ahead.map(|app| lilyframe_host::prepared::enter(Some(app.store())));
    // FROG_CPU_PROFILE=<seconds>: where the main thread's time goes from then on (cpuprof.rs).
    cpuprof::start();
    #[cfg(windows)]
    if args.cpu || cpu::wanted() {
        return cpu::run(args, bundle);
    }
    trace("start");
    let path = early_engine.unwrap_or_else(engine::find)
        .ok_or_else(|| format!("{} not found: set FROG_ENGINE or put it beside froglight", engine::LIBRARY))?;
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut e = Engine::load(&path)?;
    // (A page host's: no window at all, `no_window`, on Metal. FROGLIGHT_PAGE_RENDERER=opengl: on OpenGL, its window going on
    // with Metal; FROG_RENDERER=opengl: both. FROGLIGHT_PAGE_WINDOW=1: the hidden window it had, on OpenGL too.)
    #[cfg(target_os = "macos")]
    if (args.view_out.is_some() && args.electron.is_some() || args.give_frames.is_some())
        && args.capture.is_none()
        && args.renderer.is_none_or(|r| r == 0 || r == 2)
        && std::env::var_os("FROG_RENDERER").is_none_or(|r| r == "opengl" || r == "gl" || r == "metal")
        && std::env::var_os("FROGLIGHT_PAGE_WINDOW").is_none_or(|v| v != "1")
    {
        let metal = std::env::var_os("FROGLIGHT_PAGE_RENDERER")
            .or_else(|| std::env::var_os("FROG_RENDERER"))
            .map_or(args.renderer != Some(0), |r| r == "metal");
        let without = no_window::take_over(&mut e, args.memory_profile, metal);
        trace(if without { "engine started without a window" } else { "no engine without a window" });
    }
    let e: &'static Engine = Box::leak(Box::new(e));
    // The black box (the engine's): a panic writes a report; the report names this build and the page.
    {
        use lilyframe_host::blackbox as bb;
        // An application somebody was given writes no report on their disk, unless its maker asks: FROG_TRACE=1, which wins
        // here, in its launcher or in its Info.plist's LSEnvironment.
        if packaged && args.project.is_none() {
            bb::configure(Some(false), 0.0);
        }
        bb::install_panic_hook();
        bb::set_meta(c"lilyframe.commit", option_env!("LILYFRAME_COMMIT").unwrap_or("unknown"));
        bb::set_meta(c"page", bundle);
        bb::set_thread_name(c"main");
    }
    // A page that fails goes alone (lilyframe-host's failed.rs); a capture's, a test's or a measure's ends the run.
    if args.capture.is_none() && args.capture_steps.is_none() && args.watch_capture.is_none() && args.test.is_none() && !args.test_serve
        && args.bench.is_none() && !args.self_test
    {
        lilyframe_host::failed::keep_going();
    }
    // A script that nothing stops ends this process, its page's own (lilyframe-host's last_resort.rs): its window opened again by
    // itself where nobody holds it, its end told to who started it otherwise.
    {
        let held = args.electron.is_some() || args.view_out.is_some() || args.capture.is_some() || args.capture_steps.is_some() || args.watch_capture.is_some()
            || args.test.is_some() || args.test_serve || args.bench.is_some() || args.self_test;
        lilyframe_host::last_resort::mine(if args.view_out.is_some() { "" } else { &args.page }, (!held).then_some(open_stopped));
    }
    // Another thread's news (a worker's, a plugin's, the Electron main process's) wakes the loop: here, its thread.
    crate::js::set_post_empty_event(e.optional.window_post_empty_event);

    let mut options =
        ViewOptions {
            states: args.states,
            zoom_enabled: args.page_zoom,
            pinch_zoom: args.pinch_zoom,
            // (An Electron window's own page: its app's, which no wheel zooms. A page host's page is a web page.)
            wheel_zoom: args.wheel_zoom && (args.electron.is_none() || args.view_out.is_some()),
            ..ViewOptions::default()
        };
    if let Some(w) = args.wheel.clone() {
        options.behavior = w;
    }
    // `--scrollbar`: a page compiled here leaves its bar the room that style takes (none for macOS's overlay bar), as
    // LilyFrameDesktop compiles with its style's gutter.
    // (The user's choice, over the one a page's code makes: `<meta name="scrollbar">`.)
    if let Some(bar) = args.scrollbar.clone() {
        options.scrollbar = bar;
        options.page_scrollbar = false;
    }
    // (The pages of an Electron window's WebContentsViews are laid out as its page is.)
    let view_page_options = options.clone();
    trace("engine loaded");
    // A WebContentsView's page host (`--view-out`): its socket listened at before its main process hears of it (which
    // then has the view's window connect to it).
    #[cfg(any(target_os = "macos", windows))]
    let mut view_out = match (&args.view_out, &args.electron) {
        (Some(path), Some(_)) => {
            let token = std::env::var("UNBOUND_ELECTRON_TOKEN").unwrap_or_default();
            match view_out::ViewOut::bind(path, &token, args.electron_window) {
                Ok(v) => Some(v),
                Err(why) => {
                    eprintln!("froglight: --view-out: {why}");
                    None
                }
            }
        }
        _ => None,
    };
    // (macOS: a page host shows no window of its own and a hidden one shows nothing: neither is an app the Dock has an icon
    // for. GLFW makes one of any process that has no bundle, with its menu: said before the engine starts it.)
    #[cfg(target_os = "macos")]
    let unlisted = (view_out.is_some() || args.hidden) && window_motion::mac::use_app_menu();
    // The engine's thread mode, its API and the graphics device (made on a thread of the engine's: the driver's 0.7 s),
    // asked for before an Electron window's link is waited on, so that the device is being made while the main process
    // answers (the page compiled, its scripts loaded): the first window takes it.
    unsafe {
        // Everything on this thread: events, layout and GL.
        (e.engine_set_threading_mode)(1);
        // The lightest API an interface needs (Direct3D 11 on Windows, Metal on macOS: no OpenGL context at all) and the
        // engine's interface memory profile (one shared glyph atlas, no depth buffer, the working set given back), where
        // the engine has them; FROG_RENDERER and FROG_MEMORY_PROFILE in the environment still win.
        let lightest = if cfg!(windows) { 4 } else if cfg!(target_os = "macos") { 2 } else { 0 };
        if let Some(request) = e.optional.engine_request_backend
            && e.optional.engine_set_ui_memory_profile.is_some()
        {
            let wanted = args.renderer.unwrap_or(lightest);
            if wanted != 0 {
                request(wanted);
            }
        }
        if let Some(profile) = e.optional.engine_set_ui_memory_profile {
            profile(args.memory_profile as i32);
        }
    }
    let prepared_context = e.optional.prepare_context();
    trace("graphics device asked for");
    #[cfg(windows)]
    if std::env::var_os("FROGLIGHT_NOT_AHEAD").is_none() {
        sys::load_ahead();
    }
    // A packaged app may start one renderer before it knows the first BrowserWindow's
    // URL and bounds. Only start the engine here. Do not connect, open a page or
    // create a window until the parent adopts this child via its private stdin.
    // A page host is started with its navigation, before the server has answered: it makes what any page needs, and
    // waits for its page (its INIT names it) the same way.
    let mut ready: Option<Ready> = None;
    if args.prepare_window && args.view_out.is_some() {
        use std::io::Read;
        if args.electron.is_none() || args.capture.is_some() || args.test.is_some() || args.test_serve {
            return Err("--prepare-window with --view-out is an Electron page host's".into());
        }
        if unsafe { (e.engine_init)() } == 0 {
            return Err("the engine did not start".into());
        }
        trace("engine initialized early");
        ready = Some(Ready::make(e, &args)?);
        // (No page for a while: one made ahead of any navigation, which waits for minutes.)
        #[cfg(any(unix, windows))]
        if let Some(ready) = ready.as_mut()
            && !sys::stdin_within(Ready::RESTS_AFTER)
        {
            ready.rest(e);
            trace("at rest until its page is known");
        }
        let mut adopt = [0];
        if std::io::stdin().read_exact(&mut adopt).is_err() || adopt != *b"1" {
            return Ok(());
        }
        trace("page known");
    } else if args.prepare_window {
        use std::io::{Read, Write};
        if args.electron.is_none() || args.site.is_none() || args.electron_window != 1 {
            return Err("--prepare-window requires a local first Electron window".into());
        }
        println!("froglight: preparing window");
        std::io::stdout().flush().map_err(|err| err.to_string())?;
        if unsafe { (e.engine_init)() } == 0 {
            return Err("the engine did not start".into());
        }
        trace("engine initialized early");
        // The parent is still preparing the window. Index system fonts during
        // this wait, independent of the site, document and its access grants.
        #[cfg(target_os = "macos")]
        if std::env::var_os("FROGLIGHT_SERIAL_START").is_none() {
            lilyframe_host::prepare_platform_fonts();
            trace("platform fonts indexed");
        }
        let mut adopt = [0];
        if std::io::stdin().read_exact(&mut adopt).is_err() || adopt != *b"1" {
            return Ok(());
        }
    }
    // An Electron app's BrowserWindow (`--electron`): its main process's link first, the window's options from it (shown
    // or not, its title, its menu), before the window exists.
    let mut init_site: Option<String> = None;
    let mut local_electron = false;
    let mut may_rest_on_disk = None;
    let electron_start = match &args.electron {
        Some(endpoint) => {
            let token = std::env::var("UNBOUND_ELECTRON_TOKEN").unwrap_or_default();
            let init = lilyframe_host::electron::connect(endpoint, &token, args.electron_window)?;
            trace("electron link's INIT read");
            // A window started before its page was known (unbound-webview2 starts FrogLight with the web view, before
            // the app has answered its first page): the INIT names the site's folder and the page, in place of
            // --site and --page.
            if let Some(j) = lilyframe_host::json::parse(&init.text) {
                local_electron = local_electron_init(&j);
                if args.prepare_window {
                    let dimension = |key| j.get(key)?.num().map(|n| n.round() as i32).filter(|n| *n > 0);
                    args.size = dimension("width").zip(dimension("height"));
                }
                let text = |k: &str| j.get(k).and_then(lilyframe_host::json::Json::str).filter(|v| !v.is_empty()).map(str::to_owned);
                if let Some(site) = text("site") {
                    let site = whole_site(site);
                    args.site = Some(site.clone());
                    init_site = Some(site);
                }
                if let Some(page) = text("page") {
                    args.page = page;
                }
                // (What the page's last compilation left, --keep-compiled's: the page was not known then.)
                if let Some(kept) = text("keepCompiled") {
                    args.keep_compiled = Some(kept_pages::Page::parse(&kept)?);
                }
                may_rest_on_disk = text("restFiles").map(|v| v == "on");
            }
            // Shown before its pictures, as a browser's page, unless its first frame is what is wanted of it.
            if args.capture.is_none() && args.capture_steps.is_none() && args.watch_capture.is_none() && args.batch.is_none()
                && args.bench.is_none() && !args.self_test
            {
                lilyframe_host::electron::show_before_pictures();
            }
            Some(electron::StartOptions::from_init(&init.text))
        }
        None => None,
    };
    if !rests_on_disk(may_rest_on_disk, args.view_out.is_some()) {
        lilyframe_host::images::never_on_disk();
    }
    let bundle: &str = init_site.as_deref().unwrap_or(bundle);
    // The device pages are told (docs/mobile.md): the platform's (a phone or a tablet on Android), or --device and
    // --platform's. Pages get it on their root (data-platform, data-form-factor) unless they are compared with a browser
    // (--batch, --capture), and its pointer in media queries (pointer: coarse, hover: none on a touch screen).
    {
        use lilyframe_host::device;
        let mut d = device::get();
        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            d.form_factor = android::form_factor();
        }
        if let Some(form) = args.device {
            (d.form_factor, d.touch) = (form, form != "desktop");
        }
        if let Some(platform) = args.platform {
            d.platform = platform;
        }
        d.marks_root = args.device.is_some() || args.platform.is_some() || args.batch.is_none() && args.capture.is_none();
        device::set(d);
    }
    // The page opened (its HTML read, its style sheets compiled, its first layout's document built) on a thread of its
    // own while this one starts the engine and makes the window: the two took turns before, and the engine's start
    // (Direct3D, the driver's DLLs, the fonts) is mostly waiting. An Electron window's page too: its main process's
    // options (the title bar the page draws) are read by now. FROGLIGHT_SERIAL_START=1 keeps the old order (to compare).
    let overlay = {
        let o = &e.optional;
        o.window_set_decorated.is_some()
            && if cfg!(windows) {
                o.window_set_title_regions.is_some()
            } else if cfg!(target_os = "macos") {
                o.window_begin_drag.is_some() && o.window_install_system_buttons.is_some()
            } else {
                false
            }
    };
    let mut launch = args.launch.resolve(args.site.as_deref(), args.watch)?;
    if args.watch_capture.is_some() && !launch.watches() {
        launch = args.launch.resolve(args.site.as_deref(), true)?;
    }
    let startup_cache = ahead.map(aot::Application::store).or_else(|| launch.cache());
    // An Electron window without the system's title bar (titleBarStyle, frame: false): an app window whose page draws
    // its title bar, as `--app` opens an installed app's, its buttons and overlay as its options say (electron.rs).
    let electron_title_bar = electron_start.as_ref().and_then(|s| s.title_bar.clone());
    // INIT has installed the process-wide scheme resolver and started the link reader. A new
    // thread's default route is the window's main frame (page 0). Never move a view's or an
    // iframe's requests onto that route. Keep the same site check and prepared cache scope.
    let local_window = local_electron
        && args.view_out.is_none() && args.frames_out.is_none()
        && lilyframe_host::electron::current_page() == 0 && lilyframe_host::electron::current_frame().is_none()
        && args.site.as_deref().is_some_and(|site| lilyframe_host::files::page_of_site(site, &args.page));
    // The page is laid out for its screen's pixels: the primary screen's until the window is on its own.
    #[cfg(target_os = "macos")]
    lilyframe_host::set_screen_scale(ready.as_ref().map_or_else(window_motion::mac::primary_scale, |r| r.scale));
    let early_page = match &args.site {
        Some(site) if (electron_start.is_none() || local_window) && std::env::var_os("FROGLIGHT_SERIAL_START").is_none() => {
            let (site, page, (w, h), app) = (site.clone(), args.page.clone(), args.size.unwrap_or((1000, 1000)), args.app);
            let (color, symbol_color, page_options) = (args.overlay_color, args.overlay_symbol_color, options.clone());
            let (app_name, app_id, icons) = (args.app_name.clone(), args.app_id.clone(), args.icons.clone());
            let title_bar = electron_title_bar.clone();
            let electron_name = electron_start.as_ref().and_then(|s| s.app_name.clone());
            let cache = startup_cache.clone();
            let kept = args.keep_compiled.clone();
            #[cfg(target_os = "macos")]
            let prime_font = application.is_some() && app && args.grant.froglet_native && !args.hidden
                && args.capture.is_none() && args.scripts;
            std::thread::Builder::new()
                .name("page open".into())
                .spawn(move || {
                    let clock = Instant::now();
                    let opened = lilyframe_host::prepared::during_open(cache, || {
                        kept_pages::during(kept, || open_page(&site, &page, (w, h), app, overlay, (color, symbol_color), page_options, title_bar.as_ref()))
                    });
                    let took = clock.elapsed();
                    // The initial HTML may contain only an app shell. Its first
                    // dynamic text otherwise fingerprints the system font on
                    // the UI thread after the window has already been created.
                    #[cfg(target_os = "macos")]
                    if prime_font && opened.is_ok() {
                        lilyframe_host::prepare_ui_font();
                        trace("ui font prepared");
                    }
                    // The app's identity and its icon's images read and decoded here too, off the main thread.
                    let identity = opened.as_ref().ok().map(|opened| {
                        let request = identity::Request::resolve(
                            app_name.as_deref(),
                            app_id.as_deref(),
                            &icons,
                            electron_name.as_deref(),
                            opened.view.app_window.as_ref().map(|a| &a.manifest),
                        );
                        let mut skipped = Vec::new();
                        let icon = request.icon(&mut skipped);
                        (request, icon, skipped)
                    });
                    OpenedElsewhere((opened, took, identity))
                })
                .ok()
        }
        _ => None,
    };
    // Under --hot (hot.rs), a DLL after the first: the engine and the window the first one started, adopted as they are
    // (the window's id and its HWND), the page opened again in it with this build's code.
    let adopted = crate::hot::kept_numbers("run.window").filter(|v| v.len() == 2);
    if adopted.is_none() {
        #[cfg(target_os = "macos")]
        let own_menu = !unlisted && application.is_some() && args.app && !args.hidden && args.capture.is_none()
            && std::env::var_os("FROGLIGHT_SERIAL_START").is_none()
            && std::env::var_os("FROGLIGHT_GLFW_MENU").is_none()
            && window_motion::mac::use_app_menu();
        unsafe {
            if !args.prepare_window && (e.engine_init)() == 0 {
                return Err("the engine did not start".into());
            }
            #[cfg(target_os = "macos")]
            if own_menu {
                window_motion::mac::finish_app_init();
            }
            trace("engine initialized");
            if ready.is_none() {
                set_up_text(e);
            }
            // Every window made hidden on macOS and on Windows, and every Electron window: shown once a frame is in it
            // (below and electron.rs), placed where it was asked first, AppKit's opening animation then showing the page,
            // not an empty window (window_motion.rs). On Windows the empty window stayed for as long as the first frame
            // took (1.3 s when the graphics driver has no shaders cached for this executable yet), under the system's
            // title bar even when the page draws its own.
            if args.capture.is_some() || args.hidden || electron_start.is_some() || shown_at_first_frame() {
                (e.window_set_hidden_hint)(1);
            }
        }
    }
    trace("engine set up");
    // A prepared, local BrowserWindow has already supplied everything needed for
    // a hidden window on INIT. Overlap AppKit with the page worker. A manifest
    // can supply the identity of an --app page, so leave those on the old path.
    // No script world is made until the page and grants have been checked.
    let early_window = if cfg!(target_os = "macos") && args.prepare_window && local_window
        && early_page.is_some() && adopted.is_none() && !args.app && args.icons.is_empty()
        && args.test.is_none() && !args.test_serve && args.capture.is_none() && !args.hidden
        && app::window_effect().is_none()
        && let Some(start) = electron_start.as_ref()
        && let Some((w, h)) = start.width.zip(start.height)
        && let Some(title) = start.title.as_deref()
    {
        let request = identity::Request::resolve(
            args.app_name.as_deref(), args.app_id.as_deref(), &[], start.app_name.as_deref(), None,
        );
        let applied = identity::apply(e.optional.engine_set_app_identity, None, &request, None);
        sys::keep_window_while_busy();
        // SAFETY: the main thread set the hidden hint above, and the engine
        // copies the title. No order-in until the usual frame/bounds handshake.
        let window = unsafe { (e.window_create)(w, h, c(title).as_ptr(), 0) };
        trace("hidden window created beside page");
        Some((window, applied))
    } else {
        None
    };
    let polled_ahead = ready.is_some();
    let (ready_window, mut ready_renderer, mut ready_world) = match ready {
        Some(r) => (Some(r.window), Some(r.renderer), r.world),
        None => (None, None, None),
    };
    let snapshot_options = options.clone();
    let mut early_identity = None;
    // A long page in a window of FrogLight's own: the window made and the page's top shown in it while the thread above opens
    // the whole (first_screen.rs). Not for a window whose name or icon must be said before it is made, nor where anything but
    // the page as it opens is asked for.
    #[cfg(windows)]
    let mut own_top: Option<first_screen::Made> = None;
    #[cfg(windows)]
    if let (Some(site), Some(thread)) = (&args.site, &early_page)
        && electron_start.is_none() && adopted.is_none() && !polled_ahead && args.view_out.is_none() && args.frames_out.is_none()
        && shown_at_first_frame() && !args.app && args.app_name.is_none() && args.app_id.is_none() && args.icons.is_empty()
        && app::window_effect().is_none() && !args.hidden && !window_motion::hidden_by_env() && !args.page.contains('#')
        && args.capture.is_none() && args.capture_steps.is_none() && args.watch_capture.is_none() && args.test.is_none() && !args.test_serve
        && args.batch.is_none() && args.bench.is_none() && !args.self_test && !args.inspector_window
        && args.scroll.is_none() && args.zoom.is_none() && args.scrollbar.is_none() && args.layout_width.is_none()
        && let Some(end) = first_screen::top_in_own_window(std::path::Path::new(site), args.page.split('?').next().unwrap_or_default())
    {
        let size = args.size.unwrap_or((1000, 1000));
        let open = || open_page(site, &args.page, size, false, overlay, (None, None), options.clone(), None);
        own_top = first_screen::in_own_window(e, size, end, open, |opened| window_title(&args, None, opened, bundle), || thread.is_finished());
    }
    #[cfg(any(target_os = "macos", windows))]
    let mut first_picture: Option<kept_picture::Opening> = None;
    let mut opened = match (&args.site, early_page) {
        (Some(site), Some(thread)) => {
            let OpenedElsewhere((opened, took, identity)) = thread.join().map_err(|_| "froglight: the page's opening panicked".to_string())?;
            let opened = opened?;
            println!("{site}: compiled in the process in {:.1} ms ({} nodes), beside the engine's start", took.as_secs_f64() * 1000.0, opened.view.page.nodes.len());
            early_identity = identity;
            opened
        }
        (Some(site), None) => {
            let clock = Instant::now();
            let (page, size, app) = (args.page.clone(), args.size.unwrap_or((1000, 1000)), args.app);
            let (colors, title_bar) = ((args.overlay_color, args.overlay_symbol_color), electron_title_bar.clone());
            let (folder, cache, kept) = (site.clone(), startup_cache.clone(), args.keep_compiled.clone());
            let whole = {
                let options = options.clone();
                move || {
                    lilyframe_host::prepared::during_open(cache, || {
                        kept_pages::during(kept, || open_page(&folder, &page, size, app, overlay, colors, options, title_bar.as_ref()))
                    })
                }
            };
            // A page host's page seen before, or a long one: its first picture as it was, or its top, shown while a thread
            // compiles the whole (kept_picture.rs, first_screen.rs). (Not one opened at a place of its own, which
            // neither has.)
            #[cfg(any(target_os = "macos", windows))]
            let opened = match (view_out.as_mut(), ready_renderer.as_mut(), ready_window) {
                (Some(out), Some(renderer), Some(window))
                    if view_surface::can_draw()
                        && !args.page.contains('#')
                        && args.scroll.is_none()
                        && std::env::var_os("FROGLIGHT_SERIAL_START").is_none() =>
                {
                    let html = std::path::Path::new(site).join(args.page.split('?').next().unwrap_or_default());
                    let picture = args.keep_compiled.as_ref().and_then(kept_pages::Page::picture);
                    first_picture = picture.and_then(|page| kept_picture::Opening::new(page, &html, &options));
                    let zoom = electron_start.as_ref().and_then(|s| s.zoom_factor);
                    let top = first_screen::top(&html);
                    let opened = if top.is_some() || first_picture.as_ref().is_some_and(kept_picture::Opening::kept) {
                        let thread = std::thread::Builder::new()
                            .name("page open".into())
                            .stack_size(16 << 20)
                            .spawn(move || OpenedElsewhere(whole()))
                            .map_err(|why| format!("froglight: no thread to open the page on: {why}"))?;
                        if first_picture.as_mut().is_some_and(|p| p.show(out, zoom.unwrap_or(1.0), || thread.is_finished(), |out, w, h, fill| show_picture(e, window, renderer, out, (w, h), fill))) {
                            trace("the page's kept picture shown");
                        } else if let Some(end) = top {
                            let open = || open_page(site, &args.page, size, app, overlay, colors, options.clone(), electron_title_bar.as_ref());
                            if first_screen::show(e, window, renderer, out, zoom, end, open, || thread.is_finished()) {
                                trace("the page's top shown");
                            }
                        }
                        let OpenedElsewhere(opened) = thread.join().map_err(|_| "froglight: the page's opening panicked".to_string())?;
                        opened?
                    } else {
                        whole()?
                    };
                    if let Some(picture) = first_picture.as_mut() {
                        picture.opened();
                    }
                    opened
                }
                _ => whole()?,
            };
            #[cfg(not(any(target_os = "macos", windows)))]
            let opened = whole()?;
            println!("{site}: compiled in the process in {:.1} ms ({} nodes)", clock.elapsed().as_secs_f64() * 1000.0, opened.view.page.nodes.len());
            opened
        }
        (None, _) => {
            let (w, h) = args.size.unwrap_or((1000, 1000));
            lilyframe_host::failed::opening(Some(options.clone()), (w.into(), h.into()), || lilyframe_host::open(std::path::Path::new(bundle), Some(options)))?
        }
    };
    if let Some(cache) = startup_cache {
        opened.view.use_prepared_plan(cache);
    }
    if let Some(app) = ahead {
        app.attach(&mut opened)?;
    }
    let mut live = opened.live.take();
    trace("bundle opened");
    // (On a phone: the strip under the status bar in the page's theme colour, the bars' icons readable over it.)
    #[cfg(any(target_os = "android", target_os = "ios"))]
    android::set_theme(live.as_ref().and_then(|l| {
        let (w, h) = args.size.unwrap_or((1000, 1000));
        let media = lilyframe_host::app_window::viewport_media(w as f64, h as f64, lilyframe_host::platform_dark());
        lilyframe_host::app_window::theme_color_of(l.dom(), media)
    }));
    // (On a phone: the system bars kept, the user's --system-bars over the page's `<meta name="system-bars">` over its
    // manifest's `display: fullscreen`; shown when none asks, so a page that hid them does not hide them for the next.)
    #[cfg(any(target_os = "android", target_os = "ios"))]
    android::set_system_bars(args.system_bars.unwrap_or_else(|| {
        use lilyframe_host::app_window::{SystemBars, system_bars_of, viewport_media};
        let Some(l) = live.as_ref() else { return SystemBars::Shown };
        let (w, h) = args.size.unwrap_or((1000, 1000));
        let media = viewport_media(w as f64, h as f64, lilyframe_host::platform_dark());
        system_bars_of(l.dom(), media)
            .or_else(|| l.app_manifest().filter(|m| m.fullscreen()).map(|_| SystemBars::AllHidden))
            .unwrap_or_default()
    }));
    // On a phone or a tablet, the width the page lays out at when it is a desktop layout shown scaled to the screen (the
    // "desktop scaled" mode, docs/mobile.md): --layout-width's, else the page's `<meta name="viewport" content="width=N">`,
    // else its app manifest's `layout_width`; None lays it out at the screen's width. The frame loop sets the zoom that
    // fits it to the window.
    let viewport_meta = live.as_ref().and_then(|l| lilyframe_host::app_window::viewport_of(l.dom())).unwrap_or_default();
    let desktop_width = match args.layout_width {
        Some(width) => width,
        None => viewport_meta.width.or_else(|| live.as_ref().and_then(|l| l.app_manifest()).and_then(|m| m.layout_width)),
    }
    .filter(|_| lilyframe_host::device::get().handheld());
    // (The fitting zoom last set: a pinch or Ctrl + changing the zoom is not undone until the window's width changes.)
    let mut fitted: Option<(i32, f32)> = None;
    #[cfg(any(target_os = "android", target_os = "ios"))]
    android::set_cover(viewport_meta.cover);
    if let Some(bar) = args.scrollbar.clone() {
        opened.view.bar_style(bar);
    }
    if let Some(y) = args.scroll {
        opened.view.set_scroll_y(y);
    }
    if let Some(zoom) = args.zoom {
        opened.view.set_zoom(zoom);
    }
    // (An Electron page's pinch: heard by the page, magnifying it only once `setVisualZoomLevelLimits` allows it.)
    if let Some(s) = electron_start.as_ref() {
        opened.view.options.pinch_zoom = s.visual_zoom && args.pinch_zoom;
    }
    // (An Electron window's `webPreferences.zoomFactor`.)
    if let Some(zoom) = electron_start.as_ref().and_then(|s| s.zoom_factor) {
        opened.view.set_zoom(zoom);
    }
    let (width, height) = match electron_start.as_ref().and_then(|s| s.width.zip(s.height)) {
        Some(size) => size,
        None => args.size.unwrap_or((opened.viewport.0 as i32, opened.viewport.1 as i32)),
    };
    let mut tester = match &args.test {
        Some(file) => Some(pwtest::Driver::load(file, args.test_grep.as_deref(), args.test_json)?),
        None => None,
    };
    if let Some(t) = tester.as_ref().filter(|_| args.test_list) {
        t.list();
        drop(application);
        std::process::exit(0);
    }
    if let Some(t) = tester.as_mut() {
        t.set_isolation(args.test_isolate);
        println!("froglight test: {} ({} tests)", args.test.as_deref().unwrap_or(""), t.count());
    }
    let mut server = if args.test_serve { Some(pwserve::Server::bind(&args.test_addr)?) } else { None };
    // The page the tests open again for a fresh context (the site, its page), and a request to open it.
    let mut test_page: Option<(String, String)> = args.site.clone().map(|s| (s, args.page.clone()));
    let mut reload_to: Option<(String, String)> = None;
    // A test runs as a capture does: hidden, off screen, on the virtual clock, as fast as it can draw.
    let capture = args
        .capture
        .clone()
        .or_else(|| args.test.as_ref().map(|t| format!("{t}.frame.bmp")))
        .or_else(|| args.test_serve.then(|| "test-serve.frame.bmp".to_owned()));
    // macOS and Windows: a window of FrogLight's own (not an Electron one: its main process says when) shown at its
    // first frame; one --hot adopted is shown already.
    let mut show_at_first_frame = shown_at_first_frame()
        && electron_start.is_none()
        && capture.is_none()
        && !args.hidden
        && !window_motion::hidden_by_env()
        && adopted.is_none();
    // (Its page's top is in it already: it goes on as it is.)
    #[cfg(windows)]
    let own_hwnd = own_top.as_ref().map(|top| top.hwnd);
    #[cfg(windows)]
    let ready_window = match own_top.take() {
        Some(top) => {
            show_at_first_frame &= !top.shown;
            ready_renderer = Some(top.renderer);
            Some(top.window)
        }
        None => ready_window,
    };
    let title = window_title(&args, electron_start.as_ref(), &opened, bundle);
    // (The page's file: a query or a fragment is its address's only.)
    let page_file = args.page.split(['?', '#']).next().unwrap_or(&args.page).to_owned();
    let mut dom = opened.dom.take();
    let mut bytecode = std::mem::take(&mut opened.scripts);
    // The optional modules the project turns on (lilyframe-host's project.rs): only what it lists and has installed,
    // each native library from its package (for a project.pad, what frog install resolved: frog.lock and
    // .frog/native/index.json; for a froglet.fletproj, its dependency lines and each package's native lines). The project is the one the user names (--project),
    // never one found beside the content or above it (C4, audit 2026-11-25: a manifest put next to a downloaded page,
    // or in Downloads, named the library FrogLight loaded). Without a project, the bridge is FROG_JSBRIDGE's or the one
    // beside froglight. (An Electron app's window says nothing of one: its main process chooses the bridge and the
    // engine, and the manifest in the app's folder is the one `frog add unbound_electron` installed unbound-electron with.)
    if args.project.is_none() && electron_start.is_none() {
        let content = args.site.clone().or_else(|| std::path::Path::new(bundle).parent().map(|p| p.to_string_lossy().into_owned()));
        if let Some(found) = content.and_then(|c| lilyframe_host::project::find_root(std::path::Path::new(&c))) {
            eprintln!(
                "froglight: {} beside the content is not read (its modules and capabilities: --project {} if you trust it)",
                lilyframe_host::project::manifest_of(&found).display(),
                found.display()
            );
        }
    }
    let modules = args
        .project
        .as_ref()
        .map(|f| {
            lilyframe_host::project::load_project(
                std::path::Path::new(f),
                &[lilyframe_host::project::JSBRIDGES.as_slice(), &[lilyframe_host::project::WEBVIEW]].concat(),
            )
        })
        .unwrap_or_default();
    // A project that lists two builds of one module (two of the QuickJS, V8, JavaScriptCore and Hermes bridges) is refused, not chosen for.
    if !modules.errors.is_empty() {
        let root = modules.project.as_deref().map(|r| r.display().to_string()).unwrap_or_default();
        return Err(format!("the project in {root}: {}", modules.errors.join("; ")));
    }
    // The project's `blackbox on|off [hitch <ms>]` line: before the page records anything of its own.
    // (Nothing where it is off already: a packaged application's, above.)
    let asked = modules.blackbox.map(|b| (Some(b.enabled), b.hitch_ms.unwrap_or(0.0)));
    let (on, hitch_ms) = asked.unwrap_or_else(|| lilyframe_host::blackbox::by_default(args.electron.is_some()));
    lilyframe_host::blackbox::configure(on, hitch_ms);
    let bridge_listed = js::choose(&modules);
    // What the page's scripts may do beyond the DOM (the capabilities, lilyframe-host's grants.rs): the command line's
    // --grant, and what the project's manifest asks for once the user approved it at its first start (asked then; a run
    // that cannot ask grants it nothing), then --net. Nothing granted by default: the page reaches its own site only.
    // (Declared before the page's world is made just below.)
    let interactive = capture.is_none() && !args.hidden && args.bench.is_none() && !args.self_test && args.exit_after.is_none();
    let (approved, requested) = manifest_approval(modules.project.as_deref(), interactive, lilyframe_host::desktop::ask_to_allow);
    let mut grants = args.grant.clone();
    if approved {
        grants.merge(&requested);
    }
    // What the user chose in this app's system dialogs in its earlier runs (lilyframe-host's remembered.rs), granted
    // again to a page with `fs`: a folder opened from the dialog last time, in the app's Open Recent, is still the
    // app's in limited access. Kept and given in a window the user sees (or with LILYFRAME_CHOSEN named: a test); the
    // app is its project's folder, else its site's.
    let remembering = interactive || std::env::var_os("LILYFRAME_CHOSEN").is_some_and(|v| !v.is_empty());
    let app_folder = modules.project.clone().or_else(|| args.site.as_ref().map(std::path::PathBuf::from));
    if remembering && let Some(app) = &app_folder {
        lilyframe_host::remembered::keep_for(app);
        if let Some(fs) = grants.fs.as_mut() {
            for chosen in lilyframe_host::remembered::remembered(app) {
                if !fs.contains(&chosen) {
                    fs.push(chosen);
                }
            }
        }
    }
    if !grants.is_empty() {
        eprintln!("froglight: the page is granted {}", grants.names().join(", "));
    }
    let mut granted = with_net_local(capabilities(&grants, args.net.as_deref()), &args.net_local);
    if !args.net_local.is_empty() {
        eprintln!(
            "froglight: the page may reach this machine's loopback (127.0.0.1, ::1, localhost) on port {} only (--net-local)",
            args.net_local.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")
        );
    }
    // The scripts' storage (IndexedDB), the host's alone and so its line last (a later line for a capability replaces an
    // earlier one): the application data folder of the project the user named and approved (--project), memory only
    // for a capture; without such a project, the world's own memory. Never the site's folder nor its manifest's word.
    let app = if approved { modules.project.as_ref().map(|p| p.to_string_lossy().into_owned()) } else { None };
    granted.push_str(&js::storage_line(app.as_deref(), capture.is_some()));
    // What its iframes' worlds are declared: the page's scripts' memory alone (`capability scripts`), never more.
    let frame_caps = lilyframe_host::grants::frame_lines(&granted);
    if !js::set_capabilities(granted) && ready_world.is_some() {
        return Err("the page's scripts were made ready with other grants than the page's".into());
    }
    // A JS world only for a page that can run a script (QuickJS and the DOM in it cost megabytes), whose animations follow a
    // scroll, which it moves (0867-animations.js), or opened at a fragment, which it goes to (07-window.js); another's is
    // made at its user's first gesture that needs it (`wake_page`). Made before the
    // window: the bridge loaded and its world started while the engine still makes the graphics device
    // (engine_prepare_context).
    // The browser uses one watched index.html for unrelated navigations.
    // Even a static page needs default link actions and may be followed by a scripted one.
    let browser_navigation = cfg!(unix) && std::env::var_os("FROGLIGHT_OPEN_SOCKET").is_some();
    let has_scripts = !bytecode.is_empty()
        || opened.view.follows_scroll()
        || args.page.contains('#')
        || dom.as_ref().is_some_and(|d| d.has_scripts() || ((electron_start.is_some() || browser_navigation) && args.scripts));
    // A page whose logic is Froglet (`<script type="application/froglet">`, lilyframe-host's froglet.rs) runs it from
    // the native library its site was built with, only when granted `froglet-native` (native code is the user's to
    // trust, never inferred from the files beside the page); else that logic does not run at all. No JS world then.
    // (On a page of the web, that script is one of a type unknown here, as in any browser: its JavaScript runs. The app
    // that opens the Froglet version of such a page gives it a site of its own.)
    let froglet_script = match dom.as_ref().filter(|_| args.scripts && !lilyframe_host::electron::network_page()).map(|d| lilyframe_host::froglet::script_of(&d.document)) {
        Some(Ok(script)) => script,
        Some(Err(why)) => {
            eprintln!("{why}");
            None
        }
        None => None,
    };
    let froglet_page = froglet_script.is_some();
    // A Froglet page's world is made from its script (below): a test's fresh page is that page kept (no reload).
    if froglet_page {
        test_page = None;
    }
    if let Some(runner) = args.fletvm.clone().filter(|_| froglet_page) {
        let _ = FLETVM.set(runner);
        if args.fletvm_only {
            let _ = FLETVM_ONLY.set(());
        }
    }
    let mut world = if let Some(script) = &froglet_script {
        let channels = froglet_channels(dom.as_ref().map(|d| d.document.as_str()), &args);
        let logic_site = application.as_ref().and_then(|a| a.native_site(script)).or(args.site.as_deref());
        froglet_world(script, logic_site, &grants, Some(channels), args.app, Some(&args.project_window))
    } else if has_scripts && args.scripts {
        ready_world.take().or_else(js::JsBridge::new)
    } else {
        None
    };
    if has_scripts && args.scripts && world.is_none() && !froglet_page {
        if bridge_listed {
            eprintln!(
                "scripts: ERROR: the page has scripts but no JS bridge was found: set FROG_JSBRIDGE or put lilyframe_jsbridge.dll beside froglight (its scripts do not run)"
            );
        } else {
            eprintln!(
                "scripts: the page's scripts do not run: they need the JS bridge (frog add {})",
                lilyframe_host::project::JSBRIDGE
            );
        }
    }
    drop(ready_world);
    trace("scripts' world made");
    // --watch (hotreload.rs): the site's files watched from here on, for a page compiled from its site.
    let watcher = match (&args.site, launch.watches()) {
        (Some(site), true) => {
            println!("froglight: watching {site}: each change brought up in this window, one HOTRELOAD line each");
            Some(hotreload::Watcher::start(site, js::wake, move |name| launch.includes(name)))
        }
        (None, true) => {
            eprintln!("froglight: --watch needs the page's site (--site <folder>): a bundle is not watched");
            None
        }
        _ => None,
    };
    let mut hot: Option<hotreload::Pending> = None;
    // (--hot: the loop woken when a new build lands, a hidden window's loop waiting up to seconds otherwise.)
    crate::hot::wake_on_build(js::wake);
    // (--hot: the page this build opened again, reported as a change once drawn, captured under --watch-capture, at the
    // scroll the build before left.)
    if crate::hot::generation() > 1 {
        let scroll =
            crate::hot::kept_numbers("run.scroll").and_then(|v| v.first().copied()).map_or(0.0, |b| f32::from_bits(b as u32));
        let dll = vec![crate::hot::dll().unwrap_or_default()];
        hot = Some(hotreload::Pending::new(hotreload::Kind::Engine, dll, Vec::new(), hotreload::Kept::scrolled(scroll)));
    }

    // The app's name, id and icon (identity.rs), before its window: the id is a window hint (X11's WM_CLASS, Wayland's
    // app_id), Windows wants the AppUserModelID before a window shows, and the icon given to the application reaches the
    // window as it is made (the Dock at once on macOS). An engine without the exports opens the window as before.
    let (app_identity, early_icon) = match early_identity.take() {
        Some((request, icon, skipped)) => (request, Some((icon, skipped))),
        None => (
            identity::Request::resolve(
                args.app_name.as_deref(),
                args.app_id.as_deref(),
                &args.icons,
                electron_start.as_ref().and_then(|s| s.app_name.as_deref()),
                opened.view.app_window.as_ref().map(|a| &a.manifest),
            ),
            None,
        ),
    };
    {
        let (icon, skipped) = early_icon.unwrap_or_else(|| {
            let mut skipped = Vec::new();
            (app_identity.icon(&mut skipped), skipped)
        });
        trace("app icon decoded");
        for why in &skipped {
            eprintln!("froglight: icon image skipped: {why}");
        }
        let applied = match &early_window {
            Some((_, applied)) => *applied,
            None => identity::apply(e.optional.engine_set_app_identity, e.optional.window_set_icon_rgba, &app_identity, icon.as_ref()),
        };
        if app_identity.name.is_some() || icon.is_some() {
            println!(
                "froglight: app {} ({}); name {}; icon {}",
                app_identity.name.as_deref().unwrap_or("FrogLight"),
                app_identity.id.as_deref().unwrap_or("no id"),
                match applied.taken {
                    None => "not given (this engine predates app identities)",
                    Some(bits) if bits & 1 != 0 => "taken",
                    Some(_) => "not used on this system",
                },
                match &icon {
                    Some(icon) => format!("{} image(s), {}", icon.images().len(), identity::placement(applied.icon)),
                    None => "none".into(),
                }
            );
        }
    }
    trace("app identity given");

    #[cfg(windows)]
    let before_hwnds = win_polish::thread_windows();
    if early_window.is_none() && ready_window.is_none() {
        sys::keep_window_while_busy();
    }
    #[cfg(target_os = "macos")]
    let overlay_hint = if show_at_first_frame && application.is_some() && args.app
        && froglet_page && world.as_ref().is_some_and(|w| !w.froglet_on_fletvm())
        && opened.view.app_window.as_ref().is_some_and(|app| app.controls.is_some())
        && !args.inspect && args.inspect_port.is_none() && !args.inspector_window
        && args.frames_out.is_none() && args.view_out.is_none() && !args.self_test
        && e.optional.glfw_get_window_attrib.is_some()
        && std::env::var_os("FROGLIGHT_SERIAL_START").is_none()
        && std::env::var_os("FROGLIGHT_SYSTEM_FRAME").is_none()
    {
        window_motion::mac::OverlayHint::begin()
    } else {
        None
    };
    if adopted.is_none() && app::window_effect().is_some()
        && let Some(hint) = e.optional.window_set_transparency_hint
    {
        // The engine consumes this once for the very next window.
        unsafe { hint(1) };
    }
    // (Android: the window is the activity's, its size the screen's; the fingers wired as the pointer, android.rs.)
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let window = android::create_window(e, &title);
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    // (UNSEEN: a page host's.)
    let unseen_window = cfg!(any(target_os = "macos", windows)) && (args.view_out.is_some() || args.give_frames.is_some()) && adopted.is_none() && early_window.is_none();
    #[cfg(target_os = "macos")]
    if unseen_window {
        page_wait::start();
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let window = match (&adopted, early_window.map(|(window, _)| window).or(ready_window)) {
        (Some(kept), _) => kept[0] as i32,
        (None, Some(window)) => window,
        (None, None) => unsafe {
            let (width, height) = if unseen_window { (UNSEEN, UNSEEN) } else { (width, height) };
            let create = || (e.window_create)(width, height, c(&title).as_ptr(), 0);
            trace("window creation requested");
            let first = create();
            if first <= 0 && app::window_effect().is_some()
                && let Some(hint) = e.optional.window_set_transparency_hint
            {
                // A desktop may have no alpha-capable framebuffer format.
                hint(0);
                create()
            } else {
                first
            }
        },
    };
    trace("engine window made");
    drop(prepared_context);
    #[cfg(target_os = "macos")]
    let direct_overlay = overlay_hint.is_some_and(|hint| hint.finish(e, window));
    #[cfg(not(target_os = "macos"))]
    let direct_overlay = false;
    if direct_overlay { trace("overlay frame ready at creation"); }
    #[cfg(windows)]
    let main_hwnd = {
        let hwnd = match &adopted {
            Some(kept) => kept[1] as usize as _,
            None => own_hwnd.map_or_else(|| win_polish::find_new_thread_window(&before_hwnds), |hwnd| hwnd as _),
        };
        win_polish::install_hook(hwnd);
        hwnd
    };
    #[cfg(windows)]
    crate::hot::keep_numbers("run.window", &[window.into(), main_hwnd as usize as i64]);
    #[cfg(not(windows))]
    crate::hot::keep_numbers("run.window", &[window.into(), 0]);
    js::set_clipboard(e.glfw_get_clipboard, e.glfw_set_clipboard, window);
    if !window_made(window) {
        return Err("the engine could not open a window".into());
    }
    unsafe {
        (e.window_set_hidden_hint)(0);
        (e.window_make_context_current)(window);
        (e.window_set_vsync)(window, if capture.is_some() { 0 } else { 1 });
        (e.glfw_set_key_callback)(window, Some(on_key));
        (e.glfw_set_char_callback)(window, Some(on_char));
        (e.glfw_set_mouse_button_callback)(window, Some(on_button));
        (e.glfw_set_cursor_pos_callback)(window, Some(on_move));
        (e.glfw_set_scroll_callback)(window, Some(on_scroll));
        // The pointer leaving the window (an engine older than FrogEngine-CPP's export has none: the page then keeps
        // what it hovered, as before).
        if let Some(set) = e.optional.glfw_set_cursor_enter_callback {
            set(window, Some(on_cursor_enter));
        }
        SCROLL_EVENT.with(|f| f.set(e.optional.window_scroll_event));
        if let Some(set) = e.optional.window_set_magnify_callback {
            set(window, Some(on_magnify));
        }
        if let Some(set) = e.optional.window_text_input {
            set(window, Some(on_text_input));
        }
        (e.window_set_resize_callback)(Some(on_resize));
    }
    // (Windows: shown to the system alone until its first picture is in it, cloaked: into a window not shown yet, the first
    // one never reached the screen, and a second was made for it.)
    #[cfg(windows)]
    let cloaked = show_at_first_frame && std::env::var_os("FROGLIGHT_NOT_CLOAKED").is_none() && win_polish::cloak(main_hwnd, true);
    #[cfg(windows)]
    if cloaked {
        unsafe { (e.window_show)(window) };
        trace("window shown, cloaked");
    }
    let api = unsafe {
        let p = (e.render_api_version)();
        if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
    };
    trace("window created");
    // macOS: the app's menu bar, as Electron and Tauri give every app's window one until its page sets its own (the
    // app's menu with About, Hide and Quit, then File, Edit, View, Window and Help). Put in place once the window is,
    // after GLFW's own; the page of an app's window (`--app`) may replace it (`lilyframe.menu`), a page browsed to never.
    // (Not for a page host, whose window is never seen: AppKit takes some 25 ms over it.)
    if lilyframe_host::desktop::menu_available() && args.view_out.is_none() {
        // (`--app-name`, an Electron app's own name, its manifest's: identity.rs.)
        let name = app_identity.name.clone().unwrap_or_else(|| "FrogLight".into());
        lilyframe_host::desktop::set_app_name(&name);
        // (An Electron window's menu is its main process's: `Menu.setApplicationMenu`, never its page's.)
        lilyframe_host::desktop::allow_page_menus(args.app && electron_start.is_none());
        let menu = electron_start.as_ref().and_then(|s| s.menu.clone());
        if let Err(why) = lilyframe_host::desktop::set_menu(menu.as_deref().unwrap_or(lilyframe_host::desktop::DEFAULT_MENU)) {
            eprintln!("froglight: no menu bar: {why}");
        }
    }
    // The Electron side of the window: what its main process asks of it, and what happens to it, told.
    #[cfg(windows)]
    let mut transfers = file_drag::Transfers::new(main_hwnd);
    let mut electron_window = electron_start.as_ref().map(|s| {
        let mut w = electron::ElectronWindow::new(s, capture.is_some() || args.hidden);
        w.place(e, window, s);
        w
    });
    #[cfg(windows)]
    if electron_window.is_some() && args.view_out.is_none() && !args.hidden {
        touchpad::start();
    }
    let mut renderer = match ready_renderer.take() {
        Some(r) => r,
        None => renderer::Renderer::new(e, window)?,
    };
    trace("renderer created");
    // A page host draws into surfaces with Metal or OpenGL: without them (another renderer asked by FROG_RENDERER, or Metal
    // with a window of its own), its socket is given up (a window that connected meanwhile sees its link close, view_link's
    // Listener) and its main process told, which has the view's window draw the page itself.
    #[cfg(target_os = "macos")]
    if view_out.is_some() && !view_surface::can_draw() {
        eprintln!("froglight: --view-out: the renderer draws into no surface: the view's page is left to its window");
        view_out = None;
        // (Its window is shown after all.)
        if unlisted && !args.hidden {
            window_motion::mac::finish_app_init();
        }
        lilyframe_host::electron::send_event("{\"ev\":\"view-out-failed\",\"why\":\"the renderer draws into no surface\"}");
    }
    // (Windows: Direct3D 11, whose textures one process gives another.)
    #[cfg(windows)]
    if view_out.is_some() && !view_surface::use_engine(e) {
        eprintln!("froglight: --view-out: the renderer shares no frames: the view's page is left to its window");
        view_out = None;
        lilyframe_host::electron::send_event("{\"ev\":\"view-out-failed\",\"why\":\"the renderer shares no frames\"}");
    }
    // The page's frames given one by one (give_frames.rs).
    #[cfg(target_os = "macos")]
    let mut giver = match &args.give_frames {
        Some(_) if !view_surface::can_draw() => return Err("--give-frames: the renderer draws into no surface".into()),
        Some(to) => Some(give_frames::Giver::open(to)?),
        None => None,
    };
    // (Its words were read when the link was opened.)
    #[cfg(target_os = "macos")]
    let share = args.give_frames.as_deref().and_then(|arg| give_frames::Share::of(arg).ok());
    #[cfg(target_os = "macos")]
    if let Some(share) = share.filter(|_| giver.is_some()) {
        // (The film waits for its pictures, and nothing else of this process works meanwhile: as many at once as there are
        // cores, or as it was given of them.)
        lilyframe_host::images::decode_at_once(share.cores);
        lilyframe_host::decode::keep_buffers(share.cores);
        sys::in_front();
    }
    let giving = args.give_frames.is_some();
    // An Electron window: its views' pages that run in page hosts shown over its page, from the surfaces they share with
    // it (view_surface.rs), when its content view has a layer to put them on.
    #[cfg(target_os = "macos")]
    let mut compositor = if electron_start.is_some() && args.view_out.is_none() {
        match view_surface::Rendezvous::check_in() {
            Ok(r) => view_surface::Compositor::new(unsafe { (e.window_get_glfw_handle)(window) } as *mut std::ffi::c_void, r),
            Err(why) => {
                eprintln!("froglight: the views' page hosts cannot be shown: {why}");
                None
            }
        }
    } else {
        None
    };
    // The window's size as the compositor last had it, and its pixels a point; a page's picture is shown when it comes, the
    // loop asleep or not (meanwhile.rs). (FROGLIGHT_MEANWHILE=0: at the loop's next turn, to compare.)
    #[cfg(target_os = "macos")]
    let mut views_in = ((0.0f32, 0.0f32), 1.0f32);
    #[cfg(target_os = "macos")]
    if compositor.is_some() && std::env::var_os("FROGLIGHT_MEANWHILE").is_none_or(|v| v != "0") {
        lilyframe_host::view_link::on_picture(meanwhile::came);
    }
    // A frame drawn anyway every half second at rest, for anything that changes without saying so; presented only if
    // it changed the picture (`shown`).
    let heartbeat_every = Duration::from_millis(500);
    let mut shown: Option<u64> = None;
    // The scroll as it went on while the page's scripts ran, shown ahead of the events that wait, and where the page is
    // (`held_page`).
    let mut led: Option<(lilyframe_host::held::Scroll, lilyframe_host::held::ScrollBase)> = None;
    // The page's picture while it is scrolled, for its window to move (`tall`); whether the last frame was to be such a one.
    #[cfg(any(target_os = "macos", windows))]
    let (leads, mut tall, mut was_tall) = (tall::wanted(view_out.as_ref()), tall::Tall::default(), false);
    // Scrolled, it could not be given to its window to move: its next frame is drawn ahead, by the events that wait; when the
    // last of those was sent.
    #[cfg(any(target_os = "macos", windows))]
    let (mut behind_window, mut heard_ahead) = (false, None::<u64>);
    // (FROGLIGHT_HELD=0: the page stands still while its scripts run, to compare.)
    #[cfg(any(target_os = "macos", windows))]
    let holds_scroll = std::env::var_os("FROGLIGHT_HELD").is_none_or(|v| v != "0");
    #[cfg(any(target_os = "macos", windows))]
    let mut held_worth = lilyframe_host::held::Worth::default();
    // A page host's size is its view's, which the browser's window has told. (Its own window, never shown, is not asked:
    // the first question took macOS 10 to 27 ms, on the way to the page's first picture.)
    #[cfg(any(target_os = "macos", windows))]
    let of_view = {
        // (What it said while the page was compiled, heard now.)
        if let Some(v) = view_out.as_mut() {
            v.meet();
        }
        // (A film's: the size asked for, in pixels.)
        if giving { Some((width, height, width, height)) } else { view_sizes(&view_out) }
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let of_view = None;
    let (mut fb_w, mut fb_h, mut win_w, mut win_h) = of_view.unwrap_or_else(|| window_sizes(e, window));
    let scale = if win_w > 0 { fb_w as f32 / win_w as f32 } else { 1.0 };
    #[cfg(any(target_os = "macos", windows))]
    if unseen_window && of_view.is_none() {
        (win_w, win_h) = (width, height);
        (fb_w, fb_h) = ((width as f32 * scale).round() as i32, (height as f32 * scale).round() as i32);
    }
    lilyframe_host::set_screen_scale(f64::from(scale));
    let mut host = host::EngineHost::new(e, window, scale, ImageStore::new(std::mem::take(&mut opened.images)));
    host.images.displayed = args.images_displayed;
    host.images.frames_given = giving;
    #[cfg(target_os = "macos")]
    if let Some(share) = share {
        host.images.ahead_bytes = share.ahead << 20;
    }
    #[cfg(target_os = "macos")]
    let mut resting = boards::Resting::default();
    #[cfg(target_os = "macos")]
    if giving && std::env::var_os("FROGLIGHT_FILM_COPIES").is_none() {
        // (To be measured beside the other way, each photograph copied to the card.)
        host.images.boards = boards::of(e, window, &mut resting);
    }
    // (A window of its own too where the engine writes over a texture: what was drawn from it before keeps its pixels.)
    host.draws_late = args.view_out.is_some() || cfg!(windows);
    host.reuses_textures = host.draws_late;
    #[cfg(target_os = "macos")]
    if args.view_out.is_none() && host::rewrites_textures(e) {
        host.reuses_textures = true;
        lilyframe_host::images::tiles::want();
    }
    host::share_canvases(e, window);
    if (packaged || args.app) && electron_start.is_none() && args.view_out.is_none() {
        host::keep_shaders();
    }
    host::lend_graphics(e);
    // A page compiled in the process: its raster images read from its site's folder (a bundle carries its own).
    host.images.set_site(opened.site.clone());
    // (A picture taken of the page has no frame to keep up with.)
    host.images.waited_for = giving || capture.is_some() || args.watch_capture.is_some() || args.steps.iter().any(|s| matches!(s, Step::Shot(_)));
    let mut view = opened.view;
    view.frame_site = frame_site(args.site.as_deref(), &page_file, bundle, &opened.meta);
    // (An SVG the bundle names by its address: read from that folder only.)
    host.images.set_root(view.frame_site.as_ref().map(|s| s.root.as_str()));
    // A capture runs transitions and animations on a clock of its own, a 60th of a second a frame (as LilyFrameDesktop).
    view.motion_virtual_clock = capture.is_some() || giving;
    // A film's stands at 0 while its page loads, however long that takes: its first frame is the page as it opens, and frame n the
    // page n frames later, by its animations and by what its scripts read.
    if giving {
        view.lead_clock(0.0);
    }
    // The iframes' pages run their scripts each in a world of the JS bridge, when it is there (as the page's own), with
    // nothing granted: an iframe inherits no capability from its page (C3, audit 2026-11-25), but the memory the page's
    // scripts were granted (`frame_caps`: an iframe's page has the page's, never more).
    // They share the page's ports (MessagePorts pass between the page and them in their messages).
    if args.scripts {
        let hub = world.as_ref().and_then(|w| w.port_hub());
        let frame_caps = frame_caps.clone();
        view.worlds = Some(std::rc::Rc::new(move || {
            js::JsBridge::in_port_hub(&frame_caps, hub).map(|w| Box::new(w) as Box<dyn lilyframe_host::scripts::JsWorld>)
        }));
        // An iframe's page whose logic is Froglet runs it natively, from its own site's library, only on the same grant as
        // the window's page (`froglet-native`): it talks to the page around it by `post`, which hears it on the channel
        // it routes `frame:<the iframe's id>` (lilyframe-host's froglet_fetch.rs), as the web build's pages do.
        if grants.froglet_native {
            view.froglet_worlds = Some(lilyframe_host::froglet::frame_worlds());
        }
    }
    // The pages of the web that the window's own page stands in it (sites.rs): its native logic's alone, by its maker's word,
    // and never in a page host, whose page is somebody else's.
    #[cfg(all(feature = "web-views", target_os = "macos", target_arch = "aarch64"))]
    let mut sites = (grants.web_views && grants.froglet_native && electron_start.is_none() && args.view_out.is_none()).then(|| {
        let engine = engine::find().filter(|_| !cfg!(feature = "static-engine"));
        // (FROGLIGHT_WEB_VIEWS_COPY=1: each picture copied, as where the engine opens no surface, to compare.)
        let surfaces = std::env::var_os("FROGLIGHT_WEB_VIEWS_COPY").is_none() && canvas_surfaces::opens(e, window);
        // (Never for a shipped application, whose page comes from its own archive: `args.site` is a developer's folder.)
        sites::Sites::new(engine.as_deref(), js::file().as_deref(), args.web_views_near && args.site.is_some(), surfaces)
    });
    #[cfg(not(all(feature = "web-views", target_os = "macos", target_arch = "aarch64")))]
    let mut sites: Option<sites::Sites> = {
        if grants.web_views {
            eprintln!("froglight: --grant web-views: this FrogLight shows no page of the web in a window (its feature `web-views`)");
        }
        None
    };
    // The pages shown in the window are drawn in their own processes, with this engine: with Metal, or else more slowly.
    #[cfg(target_os = "macos")]
    if (sites.is_some() || electron_start.is_some()) && !view_surface::Metal::has(e) {
        eprintln!(
            "froglight: this engine draws the pages shown in the window with OpenGL, not Metal: it lacks engine_init_headless_metal or what goes with it (FrogEngine 3ae1d7e has them)"
        );
    }
    // An Electron window's WebContentsViews' pages (lilyframe-host's view_pages.rs): each a page of its own drawn over
    // the window's at its view's bounds, as the main process lays them out, with its own link to it; its world made as
    // the window's page's (granted the same), its iframes' worlds sharing its ports.
    let mut view_pages = electron_start.as_ref().map(|_| {
        let worlds: Option<lilyframe_host::view_pages::PageWorlds> = args.scripts.then(|| {
            let frame_caps = frame_caps.clone();
            std::rc::Rc::new(move || {
                let world = js::JsBridge::new()?;
                let hub = world.port_hub();
                let frame_caps = frame_caps.clone();
                let frames: lilyframe_host::frames::Worlds = std::rc::Rc::new(move || {
                    js::JsBridge::in_port_hub(&frame_caps, hub).map(|w| Box::new(w) as Box<dyn lilyframe_host::scripts::JsWorld>)
                });
                Some((Box::new(world) as Box<dyn lilyframe_host::scripts::JsWorld>, Some(frames)))
            }) as lilyframe_host::view_pages::PageWorlds
        });
        let mut pages = lilyframe_host::view_pages::ViewPages::new(worlds, grants.clone(), ViewOptions { wheel_zoom: args.wheel_zoom, ..view_page_options.clone() });
        pages.virtual_clock = capture.is_some() || giving;
        // The logic of a page of the app's own whose main process grants it that (unbound-electron's viewGiven): that grant
        // alone, nothing else of the window's.
        let channel = args.channel.clone();
        pages.native_worlds = args.scripts.then(|| {
            std::rc::Rc::new(move |script: &lilyframe_host::froglet::Script, site: &str, document: &str| {
                let grants = lilyframe_host::grants::Grants { froglet_native: true, ..lilyframe_host::grants::Grants::none() };
                froglet_world(script, Some(site), &grants, Some(channels_of(Some(document), channel.clone())), false, None)
                    .map(|w| Box::new(w) as Box<dyn lilyframe_host::scripts::JsWorld>)
            }) as lilyframe_host::view_pages::NativeWorlds
        });
        // (A view's `-webkit-app-region: drag` moves a window without the system's title bar, as its page's does.)
        pages.drag_regions = electron_title_bar.is_some();
        #[cfg(target_os = "macos")]
        if let Some(c) = compositor.as_ref() {
            let token = std::env::var("UNBOUND_ELECTRON_TOKEN").unwrap_or_default();
            pages.set_remote_identity(&token, args.electron_window, Some(c.rendezvous.name.clone()));
        }
        // (Windows: no compositor, their frames drawn among this window's own.)
        #[cfg(windows)]
        if args.view_out.is_none() && e.optional.engine_take_shared_texture.is_some() {
            let token = std::env::var("UNBOUND_ELECTRON_TOKEN").unwrap_or_default();
            pages.set_remote_identity(&token, args.electron_window, Some("here".into()));
            pages.draws_remotes = true;
        }
        pages
    });
    // The inspector (inspector.rs): its UI a page of its own beside the window's, in a world granted nothing (not the
    // page's capabilities), whatever --scripts says of the page's own.
    let inspector_worlds: lilyframe_host::view_pages::PageWorlds = std::rc::Rc::new(|| {
        js::JsBridge::with_capabilities("").map(|w| (Box::new(w) as Box<dyn lilyframe_host::scripts::JsWorld>, None))
    });
    let mut inspector = inspector::Panel::new(Some(inspector_worlds), view_page_options.clone(), args.inspect, capture.is_some());
    // What opens it: asked for on the command line, the keys; else what the window's program or the app's manifest says;
    // else its program alone in an Electron window, nothing in a packaged app, the keys where a site is developed.
    let asked = args.inspect || args.inspect_port.is_some();
    let said = args.inspector.or_else(|| match electron_start.as_ref() {
        Some(s) => s.inspector.or(Some(inspector::Access::Program)),
        None => view.app_window.as_ref().and_then(|a| a.manifest.inspector.as_ref()).and_then(inspector::Access::read),
    });
    inspector.set_access(match said {
        _ if asked && args.inspector.is_none() => inspector::Access::Keys,
        Some(access) => access,
        None if packaged => inspector::Access::Off,
        None => inspector::Access::Keys,
    });
    // (A button of the application's own page opens it too, where its manifest says `true`, and nothing else does.)
    let by_its_manifest = view.app_window.as_ref().and_then(|a| a.manifest.inspector.as_ref()).and_then(inspector::Access::read);
    lilyframe_host::app_window::may_open_inspector(
        (packaged || args.app) && electron_start.is_none() && args.view_out.is_none() && by_its_manifest == Some(inspector::Access::Keys),
    );
    // Agents (--inspect-port): the endpoint's address printed with its token, which only who started FrogLight sees,
    // and written to agent.json, where the MCP bridge (scripts/inspector-mcp.py) finds it.
    if let Some(port) = args.inspect_port {
        match inspector.serve_agents(port) {
            Ok((url, info)) => {
                println!("inspector: agents at {url}");
                if let Some(info) = info {
                    println!("inspector: agent endpoint written to {}", info.display());
                }
            }
            Err(e) => eprintln!("froglight: --inspect-port: no agent endpoint ({e})"),
        }
    }
    // The page's scripts, through the JS bridge (an optional module loaded at run time), started after the first frame
    // (the page laid out, so that scripts asking for boxes get them).
    let mut steps_seen = 0usize;
    let mut scenario_done = false;
    // The web view module, as the bridge: the project's package (the application's copy when it has none for this
    // platform), FROG_WEBVIEW or beside froglight without a project; it shows the page's data-lily-webview iframes and
    // those at web addresses (from the page's IFRAME records, read again each time the page is compiled again).
    let webview_path = match (&modules.project, modules.get(lilyframe_host::project::WEBVIEW)) {
        (Some(_), Some(m)) => m.library("lilyframe_webview").or_else(beside_froglight_webview),
        (Some(_), None) => None,
        (None, _) => std::env::var("FROG_WEBVIEW").ok().filter(|p| !p.is_empty()).map(std::path::PathBuf::from).or_else(beside_froglight_webview),
    };
    let mut follow = webview_path.map(|path| {
        let bundle_folder = std::path::Path::new(bundle).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let (root, directory) = match &args.site {
            Some(site) => {
                let page = std::path::Path::new(site).join(&page_file);
                (site.clone(), page.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| site.clone()))
            }
            None => (bundle_folder.clone(), bundle_folder),
        };
        webview::Follow::new(path, root, directory)
    });
    if let Some(frames) = follow.as_mut().and_then(|f| f.frames(&view, &mut host.webviews)) {
        host.set_frames(frames);
    }
    let mut scripts: Option<lilyframe_host::scripts::Scripts> = None;
    let mut scripts_started_at: Option<Instant> = None;
    // The start-up snapshot (snapshot.rs): a page with scripts, as it last was in a window of this size, drawn in place of
    // the page while its scripts build it.
    let snapshot_for = |w: i32, h: i32| -> Option<std::path::PathBuf> {
        let site = args.site.as_deref()?;
        // Snapshots are shared across launches and do not key on a custom font or its glyph coverage.
        if application.is_some() || capture.is_some() || giving || !snapshot::enabled() || args.inspector_window || lilyframe_host::font_fallback::emoji_file().is_some() {
            return None;
        }
        snapshot::path(site, &args.page, w, h)
    };
    let snapshot_path = if world.is_some() { snapshot_for(width, height) } else { None };
    let mut splash: Option<lilyframe_host::view::View> = snapshot_path.as_ref().filter(|p| p.exists()).and_then(|p| {
        let clock = Instant::now();
        match lilyframe_host::open(p, Some(snapshot_options.clone())) {
            Ok(o) => {
                println!(
                    "froglight: start-up snapshot opened in {:.1} ms ({} nodes)",
                    clock.elapsed().as_secs_f64() * 1000.0,
                    o.view.page.nodes.len()
                );
                let mut v = o.view;
                if let Some(bar) = args.scrollbar.clone() {
                    v.bar_style(bar);
                }
                Some(v)
            }
            Err(err) => {
                eprintln!("froglight: start-up snapshot not read ({err}): removed");
                let _ = std::fs::remove_file(p);
                None
            }
        }
    });
    // The page's node count and since when it has been that (how settled its structure is), its most nodes yet and since
    // when (how far it is still being built: what ends the start-up snapshot), and the window the snapshot was first drawn
    // in.
    let mut structure = (0usize, Instant::now());
    let mut grown = (0usize, Instant::now());
    let mut splash_bounds: Option<(f32, f32)> = None;
    let mut stillness = snapshot::Stillness::default();
    let mut snapshot_saved = false;
    // --resident (resident.rs): the window's closing caught (it hides, the page goes on), whether it is hidden now, and
    // when another start asked for it (to tell how long showing it again took).
    let resident_window = if resident::active() { sys::find_window(&title) } else { None };
    if let Some(w) = resident_window {
        resident::catch_close(w);
    }
    let mut hidden_window = false;
    let mut shown_at: Option<Instant> = None;
    // The viewport the scripts last saw: a window resized gives them the new one (innerWidth, media queries, and a
    // resize event, on which VS Code lays its parts out again).
    let mut script_viewport: Option<(f64, f64)> = None;
    // Without a JS bridge the page's DOM and bytecode are of no use, nor is the site's DOM kept to be compiled again as
    // scripts change it: given back now (a page compiled here is read again from its file if a resize needs it).
    let mut reopen: Option<lilyframe_host::live::Reopen> = None;
    // Whether its user's gesture may still start its scripts' world (`wake_page`): a page without scripts.
    let mut asleep = false;
    if world.is_none() {
        asleep = args.scripts && !has_scripts && !froglet_page;
        if let (Some(folder), Some(d), Some(_)) = (&args.site, &dom, &live) {
            reopen = Some(lilyframe_host::live::Reopen::new(folder, &args.page, d));
        } else if asleep {
            reopen = dom.take().map(lilyframe_host::live::Reopen::compiled);
        }
        (dom, bytecode, live) = (None, Vec::new(), None);
    }
    // The modifiers last held (a pointer event gets them), and a character to drop (its key was cancelled by the page).
    let mut held_mods = 0i32;
    #[cfg(target_os = "android")]
    let mut text_input_active = false;
    // Whether the page took the trackpad's pinch under way (decided at its first step, as Chromium: the page's wheel
    // cancelled or not), None between pinches.
    let mut pinch_taken: Option<bool> = None;
    let mut swallow_char = false;
    // A capture draws off screen: a render target the size of the window (or of the largest it is resized to), read
    // back at the end.
    let target = if capture.is_some() {
        let (mut fbo, mut tex, mut rbo) = (0u32, 0u32, 0u32);
        let (rt_w, rt_h) = args.steps.iter().fold((fb_w, fb_h), |(w, h), s| match s {
            Step::Window(sw, sh) => (w.max(*sw), h.max(*sh)),
            _ => (w, h),
        });
        let status = unsafe { (e.engine_create_render_target)(rt_w, rt_h, &mut fbo, &mut tex, &mut rbo) };
        (status == 0).then_some(fbo)
    } else {
        None
    };
    println!(
        "froglight: {bundle}: {} nodes, {} scripts as bytecode, window {width}x{height} ({api}), opened in {} ms",
        view.page.nodes.len(),
        opened.scripts.len(),
        started.elapsed().as_millis()
    );

    // The pictures asked for ahead and not come yet: the address each is drawn by, and what the scripts call it.
    let mut wanted_names: Vec<(String, String)> = Vec::new();
    // (Where a film's time goes: its scripts, its layout, its paint, in milliseconds.)
    #[cfg(target_os = "macos")]
    let (mut film, mut asks_page) = ([0f64; 3], false);
    #[cfg(target_os = "macos")]
    let mut film_covered = 0usize;
    let mut list = DrawList::new();
    // The memory budget: its accounts pushed from this loop, its releasers run between frames (`memory_budget`).
    let memory = memory_budget_start(&args);
    let mut memory_updated = Instant::now() - Duration::from_secs(1);
    let mut pointer = (0f32, 0f32);
    // The system's pointer while a page has it locked. (Not a page host's: its view's window has the system's.)
    let mut pointer_hold = pointer_hold::PointerHold::default();
    let holds_pointers = args.view_out.is_none();
    let hands_off = capture.is_some() || args.hidden;
    let mut cursor_shown = CursorShape::Default;
    // `cursor: none`'s transparent cursor once made (null: the engine could not make one).
    let mut hidden_cursor: Option<*mut std::ffi::c_void> = None;
    let mut settle = 3u32;
    let mut last_frame = Instant::now() - Duration::from_secs(1);
    // When the last frame began, and when the one that shows what the scripts made of news taken since is due (`news`).
    let mut frame_begun = last_frame;
    let mut owed: Option<Instant> = None;
    // The screen's room for another picture, and whether the last one made is still to be drawn for want of it.
    #[cfg_attr(windows, allow(unused_mut))]
    let mut screen_room = screen_room::ScreenRoom::default();
    #[cfg(target_os = "macos")]
    let mut beats = beats::Beats::default();
    let mut undrawn = false;
    let mut quiet_since = Instant::now();
    let mut trimmed = false;
    // The scripts' garbage of a page seen, given back in small steps: when the next one is, if some is left.
    let mut trimming: Option<moving_rest::Steps> = None;
    // A frame since the trim (a page's timer, the heartbeat): what it built again is given back once it rests too.
    let mut built_since_trim = false;
    // When the last frame drawn since then was (its targets and its surface made again).
    let mut drawn_since_trim: Option<Instant> = None;
    // What a page that never rests gives back all the same.
    let mut moving_rest = moving_rest::MovingRest::new(Instant::now());
    // Whether its view was in no window at the last turn, and when a page out of sight last collected its scripts' heap.
    let mut was_unseen = false;
    // Since when nobody sees it.
    let mut unseen_since: Option<Instant> = None;
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut switched = switches::Watch::from_env();
    // Whether the page, out of sight, has let go of its graphics device, and how long it stays still before it does.
    #[cfg(windows)]
    let (mut graphics_away, mut graphics_rest) = (false, GRAPHICS_REST);
    let dump_list = std::env::var_os("FROGLIGHT_DUMP_LIST").map(std::path::PathBuf::from);
    // Whether a frame asked for waits for the window to take the last one (`ViewOut::room_in`).
    #[cfg(windows)]
    let mut frame_owed = false;
    let (mut ever_seen, mut told_unseen) = (false, false);
    let mut collected_unseen = Instant::now();
    let mut steps_done = 0usize;
    // A `--shot` step's file: captured once the next frame is drawn (the step's changes laid out).
    let mut pending_shot: Option<String> = None;
    #[cfg(windows)]
    let mut frames_out = args.frames_out.as_deref().and_then(|name| match frames_out::FramesOut::open(name, args.frames_rate) {
        Ok(f) => Some(f),
        Err(why) => {
            eprintln!("froglight: --frames-out: {why}");
            None
        }
    });
    // When the last scripted step ran: a web view repaints what it did a little later.
    let mut last_step_at = Instant::now();
    let mut wait_until = Instant::now();
    let mut bench = args.bench.map(|(kind, frames)| Bench {
        kind,
        frames: frames.max(1),
        started: false,
        paint: Vec::new(),
        between: Vec::new(),
        last_start: None,
        direction: 1.0,
        width: 0,
        height: 0,
        peak_private_ws: 0,
        rest_private_ws: None,
        plans_at_start: (0, 0, 0.0),
    });
    // `--viewport`: the size the page is laid out at, in place of the window's.
    trace("window effect requested");
    let effect = app::install_effect(e, window);
    trace("window effect ready");
    if let Some(style) = app::window_effect() {
        eprintln!("froglight: window effect {style}, transparent surface: {effect}");
    }
    let transparent = args.frames_out.is_some() || win_polish::glass_requested() || effect;
    // (Its own large drawable given back at rest, when its views cover its page but for a strip: window_rest.rs.)
    #[cfg(target_os = "macos")]
    let mut window_rest = compositor
        .as_ref()
        .filter(|_| !transparent && std::env::var_os("FROGLIGHT_WINDOW_REST").is_none_or(|v| v != "0"))
        .and_then(|_| window_rest::WindowRest::new(unsafe { (e.window_get_glfw_handle)(window) }.cast()));
    #[cfg(target_os = "macos")]
    let mut list_scale = 1.0f32;
    let mut viewport: Option<(f32, f32)> = None;
    let mut tabs = args.tabs;
    let mut trimmed_at: Option<u64> = None;
    let (mut drawn, mut skipped) = (0u64, 0u64);
    // Since the start: the frames presented, and the frames laid out that came out as the picture on screen (not drawn
    // again), said at --exit-after.
    let (mut presented_frames, mut unchanged_frames) = (0u64, 0u64);
    let mut texts_whole = false;
    let (mut screen_asked, mut on_screen) = (None::<Instant>, None);
    let trace_changes = std::env::var_os("FROGLIGHT_TRACE_CHANGES").is_some();
    #[cfg(target_os = "macos")]
    let unpaced = std::env::var_os("FROGLIGHT_UNPACED").is_some();
    let mut presented_list: Option<DrawList> = None;
    // Frames become rare (a caret blinking, nothing else): the layer's spare drawables are given back once, between two
    // frames (SlowPresents).
    let mut slow_presents = SlowPresents::default();
    let mut spares_due = false;
    // At startup a burst of presents fills Metal's pool with full-window
    // surfaces. Reclaim those spares once the app really stops drawing. Keep
    // the normal debounce for later gestures and the longer full trim for JS.
    let mut startup_spares = cfg!(target_os = "macos") && args.trim && args.app
        && application.is_some() && !args.hidden && args.capture.is_none()
        && e.optional.engine_trim_working_set.is_some();
    let mut stats_at = Instant::now();
    let mut first_error: Option<String> = None;
    let mut exit_tester = false;
    let mut app_chrome = app::AppChrome::opened_with(&title);
    app_chrome.title_from_main = electron_start.is_some();
    // macOS: the last press on the page's title bar (a second one soon after is a double click), and whether the release
    // of a press the window took (the engine posts one after the window server's drag) is still to come.
    let mut title_press: Option<Instant> = None;
    let mut swallow_release = false;
    // macOS: the system's menu, definitions and spelling checker for the page's text (mac_text.rs). Not for an Electron
    // app, whose main process has its own, nor for a page drawn in another process's window.
    #[cfg(target_os = "macos")]
    let text_window = window_motion::mac::ns_window(unsafe { (e.window_get_glfw_handle)(window) }.cast())
        .filter(|_| args.electron.is_none() && args.view_out.is_none());
    #[cfg(target_os = "macos")]
    if let Some(ns) = text_window {
        mac_text::hear_look_up(ns);
    }
    #[cfg(target_os = "macos")]
    let spelling = text_window.is_some() && (!args.hidden || std::env::var_os("FROG_SPELLING").is_some());
    #[cfg(target_os = "macos")]
    let mut menu_asked: Option<AskedMenu> = None;
    // The one open last: what is chosen in it is done with what it is of.
    #[cfg(target_os = "macos")]
    let mut menu_open: Option<lilyframe_host::MenuAt> = None;
    let mut as_right = false;
    let mut theme = lilyframe_host::app_window::ThemeWatch::default();
    let mut test = SelfTest::default();
    // FROGLIGHT_TRACE_TIMES=1: where each frame's time went, since the previous frame (see FrameTimes).
    let trace_times = std::env::var_os("FROGLIGHT_TRACE_TIMES").is_some();
    let (trace_menu, mut menu_checked, mut menu_printed) = (std::env::var_os("FROGLIGHT_TRACE_MENU").is_some(), Instant::now(), String::new());
    let mut times = FrameTimes::default();
    // FROGLIGHT_STATS=<folder>: the window's frames, drops, GPU and JS heaps, written there every two seconds for
    // unbound-electron's scalpel (window_stats.rs).
    let mut window_stats = window_stats::WindowStats::from_env(started);
    // What the inspector's Performance panel is told, while the inspector attends the page.
    let mut watch: Option<performance::Watch> = None;
    // The system's web view shown beside the pages, when the main process asks for it (`webview`).
    let mut system_view: Option<webview::SystemView> = None;
    // FROGLIGHT_CAPTURE_EACH: every frame captured once the steps reach FROGLIGHT_CAPTURE_FROM (frame_shots.rs).
    let mut frame_shots = frame_shots::FrameShots::from_env();
    // FROG_MEMORY_MAP_AT=<s>,<s>...: FROG_MEMORY_MAP's report also at those seconds after the start (while a window is
    // resized, at rest...), not only at the exit; FROG_HEAP_PROFILE's too, when it is on.
    let mut memmap_at: Vec<f64> = std::env::var("FROG_MEMORY_MAP_AT")
        .ok()
        .map(|v| v.split(',').filter_map(|s| s.trim().parse().ok()).collect())
        .unwrap_or_default();
    memmap_at.sort_by(f64::total_cmp);
    // Some of the page's work, None when it failed (lilyframe-host's failed.rs): another page is in its place, that says so,
    // and the loop goes round (`just_failed`).
    macro_rules! of_page {
        ($work:expr) => {
            match lilyframe_host::failed::during(|| $work) {
                Ok(done) => Some(done),
                Err(broken) => {
                    lilyframe_host::failed::replace(&mut view, &mut scripts, None, &mut world, broken);
                    settle = 3;
                    None
                }
            }
        };
    }
    // The scripts' world of a page without scripts, made for this input when it needs it, before the page is given it.
    macro_rules! wake_for {
        ($input:expr) => {
            if asleep && reopen.as_ref().is_some_and(|r| r.wakes(&mut view, &$input)) {
                asleep = false;
                if let Some((w, s)) = wake_page(&mut reopen, &mut view, &grants) {
                    (world, scripts, scripts_started_at) = (Some(w), Some(s), Some(Instant::now()));
                    inspector.forget_page();
                }
            }
        };
    }
    loop {
        if view.just_failed() {
            (world, dom, bytecode, live, reopen, splash) = (None, None, Vec::new(), None, None, None);
            inspector.forget_page();
            host.let_go_images();
            lilyframe_host::failed::tell();
        }
        if memmap::on() && memmap_at.first().is_some_and(|&t| started.elapsed().as_secs_f64() >= t) {
            let label = format!("at {:.1} s", memmap_at.remove(0));
            memmap::mark(&label);
            memmap::report(&label);
            if heapprof::on() {
                println!("heap profile {label}:");
                heapprof::report();
            }
        }
        // The menu asked for at the last turn, now that the page is seen with its word selected.
        #[cfg(target_os = "macos")]
        if let (Some(ns), Some(mut asked)) = (text_window, menu_asked.take()) {
            // (An image that has not come, or that nothing decodes, is not offered.)
            if !asked.menu.image_key.as_deref().is_some_and(|key| host.images.has(key)) {
                asked.menu.image = None;
            }
            mac_text::open_menu(ns, &asked.menu, asked.word.as_ref(), asked.moved);
            asked.closed(&mut view);
            menu_open = Some(asked.menu);
        }
        #[cfg(target_os = "macos")]
        if let Some(menu) = menu_open.as_ref() {
            for chosen in mac_text::take_chosen() {
                do_chosen(chosen, menu, &host.images);
            }
        }
        if args.exit_after.is_some_and(|s| started.elapsed().as_secs_f64() >= s) {
            let (ws, private) = sys::memory();
            println!(
                "exit: working set {}, private {}; {} frames drawn while the window was resized; scrolled {:.1} (sideways {:.1} of {:.1}), zoom {:.0} %, pinch {:.2} at {:.0},{:.0}",
                sys::mb(ws),
                sys::mb(private),
                LIVE_FRAMES.with(|n| n.get()),
                view.scroll_y(),
                view.scroll_x(),
                view.max_scroll_x(),
                view.zoom() * 100.0,
                view.pinch_scale().0,
                view.pinch_scale().1,
                view.pinch_scale().2
            );
            println!("exit: {presented_frames} frames presented, {unchanged_frames} laid out as the picture on screen and not drawn again");
            let (peak_ws, peak_private) = sys::peak_memory();
            println!("exit: peak private {}, peak working set {}", sys::mb(peak_private), sys::mb(peak_ws));
            if let Some(budget) = memory.as_ref() {
                println!("exit: {}", memory_budget_line(&budget.stats()));
            }
            if let Some(f) = world.as_ref().and_then(|w| w.froglet_stats()) {
                println!(
                    "exit: froglet: {} calls into the page's logic in {:.3} ms ({:.0} ns a call), {} events without a handler not sent",
                    f.calls,
                    f.time.as_secs_f64() * 1000.0,
                    f.time.as_nanos() as f64 / f.calls.max(1) as f64,
                    f.skipped
                );
            }
            cpuprof::report();
            // (FROG_HEAP_PROFILE=1: where the Rust heap is at the end of a `--hidden --exit-after` run, an Electron
            // window's included, as at the end of a capture.)
            heapprof::report();
            if memmap::on() {
                memmap::mark("at exit");
                memmap::report("at exit");
                eprintln!(
                    "memmap: the page's images: {} textures ({} MB uploaded so far), {} rasters being made",
                    host.images.textures,
                    host.images.texture_bytes >> 20,
                    host.images.pending_count()
                );
            }
            break;
        }
        // A page's script locked the pointer, or let go of it, since the events were last read: the system's held for it,
        // or given back; and taken back from it as soon as the window is not the user's.
        if holds_pointers
            && let Some(mut w) = pointer_hold::EngineWindow::of(e, window, hands_off.then(|| view.pointer_place()))
        {
            let turned = pointer_hold.turn(view.holds_pointer(), Instant::now(), &mut w);
            if turned != pointer_hold::Turn::Same && std::env::var_os("FROG_TRACE_POINTER").is_some() {
                eprintln!("pointer hold: {turned:?}");
            }
            match turned {
                pointer_hold::Turn::Took if hands_off => pointer = view.pointer_place(),
                pointer_hold::Turn::Lost => {
                    if of_page!(end_pointer_lock(&mut world, &mut scripts, &mut view)).is_none() {
                        continue;
                    }
                }
                _ => {}
            }
        }
        // A still-hidden native window with its final geometry needs no
        // decoration change between the empty layout and its first content.
        // Keep events queued until the order-in, at most these two turns.
        if direct_overlay && show_at_first_frame && view.frames < 2 && target.is_none()
            && std::env::var_os("FROGLIGHT_POLL_ON_OPEN").is_none()
        {
            trace("event dispatch deferred until first content");
        } else if polled_ahead && view.frames == 0 {
            // (A page host's: AppKit's own start is done with (`Ready::make`), its window is never seen, and nobody has
            // touched the page yet. Asking for events now waits for the window server, up to 70 ms before the first frame.)
        } else if target.is_none() {
            // A window resized while the events are polled is drawn from the resize callback (see `on_resize`).
            let mut redraw = || {
                let frame_t = Instant::now();
                let (mut fw, mut fh, mut ww, mut wh) = (0, 0, 0, 0);
                unsafe {
                    (e.window_get_framebuffer_size)(window, &mut fw, &mut fh);
                    (e.window_get_size)(window, &mut ww, &mut wh);
                }
                if fw <= 0 || fh <= 0 {
                    return;
                }
                fit_desktop_layout(&mut view, desktop_width, &mut fitted, ww);
                // Zoomed: laid out for the window over the zoom, drawn at the device's scale times it.
                let z = view.zoom();
                let pixels_per_unit = if ww > 0 { fw as f32 / ww as f32 } else { 1.0 };
                lilyframe_host::set_screen_scale(f64::from(pixels_per_unit));
                let scale = pixels_per_unit * z;
                // Magnified by a pinch: text and images rasterized for the pixels they cover on the screen (once the
                // fingers lifted; stretched while they move).
                host.set_scale(scale * view.pinch_raster_scale());
                let bounds = match viewport {
                    Some((w, h)) => Rect::new(0.0, 0.0, w / z, h / z),
                    None => Rect::new(0.0, 0.0, fw as f32 / scale, fh as f32 / scale),
                };
                let bounds = inspector.split(bounds, z);
                if let Some(v) = view_pages.as_mut() {
                    v.set_room(inspector.room());
                }
                // (On a phone, what the system's bars leave of the window.)
                #[cfg(any(target_os = "android", target_os = "ios"))]
                let bounds = android::page_bounds(bounds, z);
                let bounds = snap_to_layout(bounds, desktop_width);
                let t0 = Instant::now();
                // The scripts lay the page out for the new size before it is drawn (VS Code sizes its parts in JS).
                if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                    let size = (bounds.w as f64, bounds.h as f64);
                    if script_viewport != Some(size) {
                        if of_page!(s.resize_now(w, &mut view, size.0, size.1)).is_none() {
                            return;
                        }
                        script_viewport = Some(size);
                    }
                }
                let t_scripts = Instant::now();
                list.clear();
                host.begin_frame();
                let s = inspector.begin_page(&mut list);
                if s != 1.0 {
                    host.set_scale(scale * s);
                }
                #[cfg(any(target_os = "android", target_os = "ios"))]
                android::begin_page(&mut list);
                let page_drawn = of_page!(view.frame(&mut host, &mut list, bounds, scale * s));
                #[cfg(any(target_os = "android", target_os = "ios"))]
                android::end_page(&mut list);
                inspector.end_page(&mut list);
                if s != 1.0 {
                    host.set_scale(scale * view.pinch_raster_scale());
                }
                if !matches!(page_drawn, Some(Ok(()))) {
                    return;
                }
                // (The views' pages over it, as in any frame.)
                if let Some(v) = view_pages.as_mut().filter(|_| switches::on(switches::RESIZE)) {
                    host.font_reporter = host::FontReporter::ViewPages;
                    v.frame_resized(&mut host, &mut list, scale / z, (fw as f32 / pixels_per_unit, fh as f32 / pixels_per_unit));
                    host.font_reporter = host::FontReporter::Page;
                }
                // (The inspector's UI drawn as it is, at its new place: it answers nothing until the next frame.)
                inspector.redraw(&mut host, &mut list, scale);
                let t_view = Instant::now();
                // The window's frame started (its swap chain resized to the window: otherwise Windows shows the
                // old size's buffer stretched), then its viewport.
                unsafe {
                    (e.window_clear)(window);
                    (e.render_set_viewport)(window);
                }
                let t_begin = Instant::now();
                // Magnified by a pinch: the list drawn that much larger (View::frame made it for that).
                renderer.draw(e, &list, fw, fh, scale * view.pinch_scale().0, if transparent { 0 } else { 0xFFFFFFFF });
                let t_draw = Instant::now();
                let live = LIVE_FRAMES.with(|n| {
                    n.set(n.get() + 1);
                    n.get()
                });
                // (FROGLIGHT_CAPTURE_EACH: these frames too, numbered from 1000000: a resize's or an animated frame's.)
                if let Some(shots) = frame_shots.as_mut()
                    && steps_done >= shots.from
                {
                    shots.take(e, fw, fh, 1_000_000 + live);
                }
                #[cfg(windows)]
                screen_room::takes();
                unsafe { (e.render_swap_buffers)(window) };
                host.frame_sent();
                // The black box: a live resize frame and its phases (a slow size is a slow frame).
                {
                    use lilyframe_host::blackbox as bb;
                    if bb::enabled() {
                        let now = Instant::now();
                        let complete = |name: &std::ffi::CStr, from: Instant, to: Instant| {
                            bb::complete(bb::host(), name, ms_since(from, to));
                        };
                        complete(c"resize: scripts", t0, t_scripts);
                        complete(c"resize: view (style, layout, display list)", t_scripts, t_view);
                        complete(c"resize: swap chain", t_view, t_begin);
                        complete(c"resize: paint", t_begin, t_draw);
                        complete(c"resize: present", t_draw, now);
                        bb::complete(bb::FRAME, c"frame (live resize)", ms_since(frame_t, now));
                    }
                }
                // What is on screen now: the main loop's next frame, which the resize wakes, draws only what differs.
                LIVE_PICTURE.with(|p| p.set(Some(picture_key(&list, fw, fh, scale * view.pinch_scale().0))));
                if trace_times {
                    let now = Instant::now();
                    eprintln!(
                        "times: live resize frame {live} at {fw}x{fh}: scripts {:.1}, view {:.1}, begin {:.1}, draw {:.1}, present {:.1} ms",
                        ms_since(t0, t_scripts),
                        ms_since(t_scripts, t_view),
                        ms_since(t_view, t_begin),
                        ms_since(t_begin, t_draw),
                        ms_since(t_draw, now)
                    );
                }
            };
            let hook: *mut (dyn FnMut() + '_) = &mut redraw;
            // SAFETY: the pointer is cleared right after the poll, while `redraw` is still alive; nothing else borrows
            // what it captures meanwhile.
            let hook: *mut (dyn FnMut() + 'static) = unsafe { std::mem::transmute(hook) };
            LIVE_RESIZE.with(|h| h.set(Some(hook)));
            unsafe { (e.window_poll_events)() };
            // The window ordered in when it is to be shown, and an animated setBounds asked at the last frame glides
            // now, while the resize callback draws each step.
            if let Some(w) = electron_window.as_mut() {
                w.after_poll(e, window);
            }
            LIVE_RESIZE.with(|h| h.set(None));
        } else {
            unsafe { (e.window_poll_events)() };
            if let Some(w) = electron_window.as_mut() {
                w.after_poll(e, window);
            }
        }
        if view.frames == 0 && !direct_overlay { trace("first poll finished"); }
        if unsafe { (e.window_should_close)(window) } != 0 {
            match electron_window.as_mut() {
                // (The main process decides: its BrowserWindow's `close` event, which an app may cancel.)
                Some(w) => w.close_requested(e, window),
                None => {
                    if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                        if s.hears_leaving(&view) {
                            electron::hide_closing(e, window);
                        }
                        s.asked_to_go(w, &mut view, true);
                        s.page_left(w, &mut view, Instant::now() + lilyframe_host::electron::LAST_EVENTS);
                    }
                    break;
                }
            }
        }
        // std.project's `close()`: frog's project window is done (frog then says what it did).
        if world.as_ref().is_some_and(|w| w.project_close_requested()) {
            break;
        }
        let mut electron_redraw = false;
        #[cfg(windows)]
        if let Some(way) = touchpad::swiped().filter(|_| electron_window.is_some()) {
            lilyframe_host::electron::send_event(&format!("{{\"ev\":\"swipe\",\"direction\":\"{way}\"}}"));
        }
        if let Some(w) = electron_window.as_mut() {
            let out = w.apply(e, window, view.app_window.as_mut());
            #[cfg(windows)]
            transfers.update(out.accept_files, out.drag_file);
            if let (Some(own), Some(w), Some(s)) = (out.asked_to_go, world.as_mut(), scripts.as_mut()) {
                s.asked_to_go(w, &mut view, own);
            }
            if out.leave {
                if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                    s.page_left(w, &mut view, Instant::now() + lilyframe_host::electron::LAST_EVENTS);
                }
                // (What they asked is sent: the main process waits for nothing more of this page.)
                lilyframe_host::electron::send_event("{\"ev\":\"left\"}");
            }
            if out.close {
                break;
            }
            if let Some(z) = out.zoom {
                view.set_zoom(z);
            }
            for input in out.inputs {
                push_given(input, &mut held_mods);
            }
            if let Some(folder) = out.stats {
                window_stats = window_stats::WindowStats::asked(std::path::Path::new(&folder), started);
            }
            for text in &out.webview {
                #[cfg(target_os = "macos")]
                let ns = window_motion::mac::ns_window(unsafe { (e.window_get_glfw_handle)(window) }.cast()).unwrap_or(std::ptr::null_mut());
                #[cfg(not(target_os = "macos"))]
                let ns = std::ptr::null_mut();
                if let Some(said) = webview::SystemView::command(&mut system_view, text, ns) {
                    lilyframe_host::electron::send_event(&said);
                }
            }
            for said in system_view.iter().flat_map(|v| v.events()) {
                lilyframe_host::electron::send_event(&said);
            }
            // (Not where pinching is off altogether, --pinch-zoom off.)
            if let Some(on) = out.visual_zoom {
                view.options.pinch_zoom = on && args.pinch_zoom;
            }
            if out.window_changed
                && let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut())
            {
                of_page!(s.window_changed(w, &mut view));
            }
            electron_redraw = out.redraw;
            for text in &out.inspector {
                if let Some(said) = inspector.command(text) {
                    lilyframe_host::electron::send_event(&said);
                }
            }
            for said in inspector.take_news() {
                lilyframe_host::electron::send_event(&said);
            }
            if let Some(pages) = view_pages.as_mut() {
                for text in &out.views {
                    pages.command(&mut host, text);
                }
            }
            w.watch(e, window);
            w.menu_clicks();
            w.page_title(view.document_title.as_deref());
            w.page_icons(view.document_icons.as_deref());
        }
        // A page host: what its view's window said (its layout, the input over the view), the input given to the page as
        // its own window's (in the view's points).
        #[cfg(any(target_os = "macos", windows))]
        if let Some(vo) = view_out.as_mut() {
            let polled = vo.poll();
            if polled.changed || polled.unstarved {
                electron_redraw = true;
                shown = None;
            }
            for input in polled.inputs {
                push_given(input, &mut held_mods);
            }
            if let Some(w) = electron_window.as_mut() {
                w.focus_override = Some(vo.focused().unwrap_or(false));
            }
        }
        // A windowless browser's FrogLight (unbound-cef): the input its app gave the page (OBS's "Interact" window),
        // as its own window's, in the view's pixels.
        #[cfg(windows)]
        if let Some(out) = frames_out.as_mut() {
            for text in out.inputs() {
                if let Some((input, _)) = lilyframe_host::view_link::Input::parse(&text) {
                    push_given(input, &mut held_mods);
                }
            }
        }
        if resident::active() {
            if resident::take_quit() {
                break;
            }
            if resident::take_close() && !hidden_window {
                hidden_window = true;
                // The page as it is now, for a start after this FrogLight ends; what the hidden window does not touch
                // given back.
                if splash.is_none()
                    && scripts_started_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(3))
                    && let Some(l) = scripts.as_mut().and_then(|s| s.live.as_mut())
                    && let Some(p) = snapshot_for(width, height)
                {
                    let _ = snapshot::save(l, &p);
                }
                view.trim_idle(&mut host);
                host.trim_spares();
                if let Some(s) = scripts.as_mut() {
                    s.trim_idle();
                }
                if let Some(w) = world.as_mut() {
                    w.trim();
                }
                renderer.release(e);
                list = DrawList::new();
                if screen_room::may_give_back()
                    && let Some(trim_ws) = e.optional.engine_trim_working_set
                {
                    unsafe { trim_ws() };
                }
                sys::trim();
                println!("froglight: window hidden, the page kept (--resident)");
            }
            if resident::take_show() {
                shown_at = Some(Instant::now());
                // (A run whose windows stay hidden, FROG_WINDOW_HIDDEN_ON_CREATE, keeps it hidden: drawn, not shown.)
                if let Some(w) = resident_window
                    && std::env::var_os("FROG_WINDOW_HIDDEN_ON_CREATE").is_none()
                {
                    resident::show_window(w);
                }
                hidden_window = false;
                shown = None;
                settle = 3;
            }
        }
        // (Android: a fling's next step, as the system's momentum after a trackpad's fingers.)
        #[cfg(any(target_os = "android", target_os = "ios"))]
        android::after_poll();
        let events = input_method_keys(EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut())));
        #[cfg(windows)]
        let electron_redraw = electron_redraw || std::mem::take(&mut frame_owed);
        let dirty = !events.is_empty() || electron_redraw;
        // (Right after the last frame: the longest wait before the next one.)
        let turn = Instant::now();
        if !events.is_empty() {
            moving_rest.touched(turn);
        }
        if trimmed {
            moving_rest.rested(turn);
        } else if args.trim && capture.is_none() && bench.is_none() && !args.self_test
            && let Some(part) = moving_rest.due(turn)
        {
            if part == moving_rest::Part::Scripts {
                if world.as_mut().and_then(js::JsBridge::collect_soon) == Some(true) {
                    trimming = Some(moving_rest::Steps::between_frames(trimming, turn));
                }
            } else {
                give_back(part, e, window, &mut view, &mut host, &mut renderer);
            }
            if std::env::var_os("FROG_TRACE_MEMORY").is_some() {
                eprintln!("moving: {part:?} given back in {:.2} ms at {:.1}s", ms_since(turn, Instant::now()), started.elapsed().as_secs_f64());
            }
        }
        // One step of the scripts' collection a turn: an input, a frame wanted come before the next, and put back that of a
        // page at rest.
        if let Some(steps) = trimming.filter(|s| s.due_at(trimmed && !dirty, last_frame, view.playing(), turn).is_some_and(|t| turn >= t)) {
            trimming = steps.go_on(|| world.as_mut()?.trim_step(TRIM_STEP_MS));
            if trimming.is_none() {
                let _ = std::thread::Builder::new().name("lilyframe-give-back".into()).spawn(sys::trim);
            }
        }
        // (The zoom keys zoom the page: its main process told, which zooms the pages of the same origin with it.)
        let zoom_before = view.zoom();
        let input_started = Instant::now();
        times.events += events.len();
        let traced: Vec<String> = if std::env::var_os("FROGLIGHT_TRACE_FRAMES").is_some() {
            events.iter().map(|e| format!("{e:?}")).collect()
        } else {
            Vec::new()
        };
        // The input goes to the page's DOM first, as a browser's does (its scripts may cancel it); the view gets what the
        // page did not take. Pointer moves reach the page once per frame (the last one), before anything else it does.
        let mut moved = false;
        // A key or a press while the start-up snapshot is shown, once the page's scripts run: the page itself shown for
        // it, and given it (before they run, a press over the snapshot is dropped below).
        if splash.is_some()
            && scripts.is_some()
            && events.iter().any(|e| matches!(e, Event::Key(..) | Event::Char(..) | Event::Compose(..) | Event::Button(_, 1, _)))
        {
            println!("froglight: start-up snapshot shown until {:.2} s (input)", started.elapsed().as_secs_f64());
            splash = None;
        }
        // (The page shown scrolled ahead of what it was given, `held`: back to where it is, for the events that take it
        // there.)
        if let Some((_, base)) = led.as_ref() {
            view.restore_scroll(base);
        }
        let mut index = 0;
        let heard = of_page!({
        if asleep {
            let mut at = pointer;
            for ev in &events {
                match ev {
                    &Event::Move(x, y) => at = (x as f32, y as f32),
                    &Event::Button(button, 1, mods) => wake_for!(Input::Button(PointerKind::Down, inspector.page_point(at), button as u32, mods)),
                    &Event::Key(key, action, mods) => wake_for!(Input::Key(key, action, mods, None, true)),
                    &Event::Char(c) => wake_for!(Input::Text(c)),
                    Event::Compose(_) => wake_for!(Input::Text(0)),
                    _ => {}
                }
            }
        }
        while index < events.len() {
            let ev = events[index].clone();
            // The batch's last move before any other event, to the page and then to the view, as at the batch's end: given
            // to the page alone, the view kept the pointer where it was before the moves (its hover, its cursor, the point
            // a wheel's box was found at and the hover found again after it), until a move came last in a batch.
            if moved && !matches!(ev, Event::Move(..)) {
                moved = false;
                give_move(&mut world, &mut scripts, &mut view, &mut host, inspector.page_point(pointer), held_mods);
            }
            // The pointer held for the page that locked it: its movement, its presses are that page's, whatever is where it
            // was left (the inspector, a title bar, another view), and nothing else of the view follows them.
            if pointer_hold.held() {
                if !matches!(ev, Event::Move(..)) {
                    give_held_move(&mut world, &mut scripts, &mut view, &mut pointer_hold, inspector.page_point(pointer), held_mods);
                }
                let taken = match ev {
                    Event::Move(x, y) => {
                        pointer_hold.moved_to(x, y);
                        true
                    }
                    Event::Button(button, action, mods) => {
                        held_mods = mods;
                        let kind = if action == 0 { PointerKind::Up } else { PointerKind::Down };
                        give_held_button(&mut world, &mut scripts, &mut view, &mut host, kind, inspector.page_point(pointer), button as u32, mods);
                        true
                    }
                    // Escape gives it back, whatever has the keys; the page hears of that alone.
                    Event::Key(keys::ESCAPE, keys::PRESS, mods) => {
                        held_mods = mods;
                        give_held_escape(&mut world, &mut scripts, &mut view, mods);
                        true
                    }
                    Event::Leave => true,
                    _ => false,
                };
                if taken {
                    index += 1;
                    continue;
                }
            }
            match ev {
                Event::Key(key, action, mods) => {
                    held_mods = mods;
                    // The character the key types, which GLFW gives right after it.
                    let typed = match events.get(index + 1) {
                        Some(&Event::Char(cp)) if action != keys::RELEASE => char::from_u32(cp),
                        _ => None,
                    };
                    // The inspector's keys (F12, Cmd+Alt+I, Cmd+Shift+C), or its UI's when it is focused.
                    if let Some(taken) = inspector.key(&mut host, key, action, mods, typed) {
                        swallow_char = taken && action != keys::RELEASE;
                        index += 1;
                        continue;
                    }
                    // The application menu's keys, for the main process: no menu bar hears them here.
                    #[cfg(not(target_os = "macos"))]
                    {
                        const BOTH: i32 = keys::MOD_CONTROL | keys::MOD_ALT;
                        let written = cfg!(windows) && mods & BOTH == BOTH && alt_gr();
                        if action != keys::RELEASE && args.view_out.is_none() && !written
                            && electron_window.as_ref().is_some_and(|w| w.menu_key(key, mods, action != keys::PRESS))
                        {
                            swallow_char = typed.is_some();
                            index += 1;
                            continue;
                        }
                    }
                    // (A WebContentsView's page focused: its key, the window's page hearing nothing of it.)
                    if let Some(taken) = view_pages.as_mut().and_then(|v| v.key(&mut host, key, action, mods, typed)) {
                        swallow_char = taken && action != keys::RELEASE;
                        index += 1;
                        continue;
                    }
                    if sites.as_mut().is_some_and(|s| s.typed(Heard::Key { key, action, mods, typed: typed.map(u32::from) })) {
                        // (Its character went with it.)
                        swallow_char = typed.is_some() && action != keys::RELEASE;
                        index += 1;
                        continue;
                    }
                    let taken = script_input(&mut world, &mut scripts, &mut view, Input::Key(key, action, mods, typed, true));
                    swallow_char = taken && action != keys::RELEASE;
                    if !taken {
                        view.key(&mut host, key, action, mods);
                    }
                }
                Event::Char(cp) => {
                    // (After a key the page cancelled: nothing typed.)
                    if std::mem::take(&mut swallow_char) {
                        index += 1;
                        continue;
                    }
                    if inspector.text(&mut host, cp)
                        || view_pages.as_mut().is_some_and(|v| v.text(&mut host, cp))
                        || sites.as_mut().is_some_and(|s| s.typed(Heard::Char { codepoint: cp }))
                    {
                        index += 1;
                        continue;
                    }
                    if !script_input(&mut world, &mut scripts, &mut view, Input::Text(cp)) {
                        view.text(&mut host, cp);
                    }
                }
                Event::Compose(c) => {
                    let theirs = inspector.compose(&mut host, &c) || view_pages.as_mut().is_some_and(|v| v.compose(&mut host, &c))
                        || sites.as_mut().is_some_and(|s| s.composed(&c));
                    if !theirs && !script_compose(&mut world, &mut scripts, &mut view, &c) {
                        view.compose(&mut host, &c);
                    }
                }
                Event::KeyTaken | Event::KeyToo => {}
                Event::Button(button, action, mods) => {
                    held_mods = mods;
                    // Over the start-up snapshot: a press would land on the page being built under it, unseen.
                    if splash.is_some() {
                        index += 1;
                        continue;
                    }
                    // macOS: a press on the page's title bar is the window's (the page hears neither it nor its release):
                    // dragged by the window server (its magnetic edges, Spaces, a drag to the menu bar), or, a second
                    // press soon after, zoomed or minimised as the user's settings say (System Settings, Desktop & Dock).
                    if button == 0 && action == 0 && std::mem::take(&mut swallow_release) {
                        index += 1;
                        continue;
                    }
                    // (Not where the inspector is over it, nor in pick mode; in device mode, where the bar is drawn.)
                    let on_title_bar = cfg!(target_os = "macos") && button == 0 && action == 1 && !inspector.takes(pointer) && {
                        let at = inspector.page_point(pointer);
                        app_chrome.drags_at(&view, at.0 / view.zoom(), at.1 / view.zoom())
                    };
                    if button == 0 && action == 1 && !on_title_bar {
                        title_press = None;
                    }
                    if on_title_bar {
                        swallow_release = true;
                        let now = Instant::now();
                        let double = title_press.take().is_some_and(|t| now.duration_since(t).as_secs_f64() <= lilyframe_host::desktop::double_click_seconds());
                        if double {
                            let o = &e.optional;
                            match lilyframe_host::desktop::title_double_click() {
                                lilyframe_host::desktop::TitleDoubleClick::Zoom => {
                                    let zoomed = o.window_is_maximized.is_some_and(|f| unsafe { f(window) } != 0);
                                    if let Some(f) = if zoomed { o.window_restore } else { o.window_maximize } {
                                        unsafe { f(window) };
                                    }
                                }
                                lilyframe_host::desktop::TitleDoubleClick::Minimize => {
                                    if let Some(f) = o.window_iconify {
                                        unsafe { f(window) };
                                    }
                                }
                                lilyframe_host::desktop::TitleDoubleClick::Nothing => {}
                            }
                        } else {
                            title_press = Some(now);
                            // (Right after the event pump, the press being AppKit's current event; runs until released.)
                            if let Some(drag) = e.optional.window_begin_drag {
                                unsafe { drag(window) };
                            }
                        }
                        index += 1;
                        continue;
                    }
                    let kind = if action == 0 { PointerKind::Up } else { PointerKind::Down };
                    // The inspector: its edge, its UI, or the page in pick mode (a press there selects, the page hears
                    // neither it nor its release).
                    {
                        let shift = mods & keys::MOD_SHIFT != 0;
                        let route = inspector.pointer(&mut host, &view, Pointer { kind, x: pointer.0, y: pointer.1, button: button as u32, notches: 0.0, shift }, mods);
                        if route.main_left {
                            script_input(&mut world, &mut scripts, &mut view, Input::Leave(inspector.page_point(pointer), held_mods));
                            view.pointer_left();
                        }
                        if route.taken {
                            index += 1;
                            continue;
                        }
                    }
                    if let Some(s) = sites.as_mut() {
                        let route = s.pointer(kind, inspector.page_point(pointer), button as u32, mods);
                        if route.main_left {
                            script_input(&mut world, &mut scripts, &mut view, Input::Leave(inspector.page_point(pointer), held_mods));
                            view.pointer_left();
                        }
                        if route.taken {
                            index += 1;
                            continue;
                        }
                    }
                    // A WebContentsView's page under it (or holding the pointer since its press): its press, at its
                    // own point, the window's page told the pointer left it.
                    if let Some(v) = view_pages.as_mut().filter(|v| !v.is_empty()) {
                        let shift = mods & keys::MOD_SHIFT != 0;
                        let route = v.pointer(&mut host, Pointer { kind, x: pointer.0, y: pointer.1, button: button as u32, notches: 0.0, shift }, mods);
                        if route.main_left {
                            script_input(&mut world, &mut scripts, &mut view, Input::Leave(inspector.page_point(pointer), held_mods));
                            view.pointer_left();
                        }
                        // A press on a view's draggable region (`-webkit-app-region: drag`, the window without the
                        // system's title bar): the window's drag, from this event, as its page's title bar's; the page
                        // hears neither the press nor its release.
                        if route.drag {
                            swallow_release = true;
                            inspector.let_go();
                            if let Some(drag) = e.optional.window_begin_drag {
                                unsafe { drag(window) };
                            }
                            index += 1;
                            continue;
                        }
                        if route.taken {
                            index += 1;
                            continue;
                        }
                    }
                    let cancelled = script_input(&mut world, &mut scripts, &mut view, Input::Button(kind, inspector.page_point(pointer), button as u32, mods));
                    // (macOS: the main button with Control is the right one, until it is let go of.)
                    let pressed = button;
                    let button = if cfg!(target_os = "macos") && button == 0 {
                        as_right = if kind == PointerKind::Down { mods & keys::MOD_CONTROL != 0 } else { as_right };
                        i32::from(as_right)
                    } else {
                        button
                    };
                    // A press the page cancelled: no focus, no selection (a release always ends what the view had going).
                    if cancelled && kind == PointerKind::Down {
                        view.cancel_selection_drag();
                    } else {
                        view.pointer(
                            &mut host,
                            Pointer {
                                kind,
                                x: inspector.page_point(pointer).0,
                                y: inspector.page_point(pointer).1,
                                button: button as u32,
                                notches: 0.0,
                                shift: mods & keys::MOD_SHIFT != 0,
                            },
                        );
                    }
                    #[cfg(target_os = "macos")]
                    if args.context_menu && text_window.is_some() {
                        match kind {
                            PointerKind::Down => menu_asked = AskedMenu::of(&mut view, pointer, inspector.page_point(pointer), pressed),
                            _ => menu_asked.iter_mut().for_each(|m| m.held = None),
                        }
                    }
                }
                #[cfg(target_os = "macos")]
                Event::LookUp(x, y) => {
                    let (at, page) = ((x as f32, y as f32), inspector.page_point((x as f32, y as f32)));
                    if let Some(word) = view.word_at(page.0, page.1).filter(|_| splash.is_none() && !inspector.takes(at))
                        && let Some(ns) = text_window
                    {
                        mac_text::define(ns, &word, (at.0 - page.0, at.1 - page.1));
                    }
                }
                Event::Move(x, y) => {
                    pointer = (x as f32, y as f32);
                    {
                        let at = Pointer { kind: PointerKind::Move, x: pointer.0, y: pointer.1, button: 0, notches: 0.0, shift: false };
                        let route = inspector.pointer(&mut host, &view, at, held_mods);
                        if route.main_left {
                            script_input(&mut world, &mut scripts, &mut view, Input::Leave(inspector.page_point(pointer), held_mods));
                            view.pointer_left();
                        }
                        if route.taken {
                            moved = false;
                            index += 1;
                            continue;
                        }
                    }
                    if let Some(s) = sites.as_mut() {
                        let route = s.pointer(PointerKind::Move, inspector.page_point(pointer), 0, held_mods);
                        if route.main_left {
                            script_input(&mut world, &mut scripts, &mut view, Input::Leave(inspector.page_point(pointer), held_mods));
                            view.pointer_left();
                        }
                        if route.taken {
                            moved = false;
                            index += 1;
                            continue;
                        }
                    }
                    if let Some(v) = view_pages.as_mut().filter(|v| !v.is_empty()) {
                        let at = Pointer { kind: PointerKind::Move, x: pointer.0, y: pointer.1, button: 0, notches: 0.0, shift: false };
                        let route = v.pointer(&mut host, at, held_mods);
                        if route.main_left {
                            script_input(&mut world, &mut scripts, &mut view, Input::Leave(inspector.page_point(pointer), held_mods));
                            view.pointer_left();
                        }
                        if route.taken {
                            moved = false;
                            index += 1;
                            continue;
                        }
                    }
                    moved = true;
                }
                #[cfg(windows)]
                Event::Modifiers(mods) => held_mods = held_mods & !0xF | mods,
                Event::Scroll(mut dx, mut dy) => {
                    loop {
                        match events.get(index + 1) {
                            Some(&Event::Scroll(nx, ny)) => {
                                dx += nx;
                                dy += ny;
                            }
                            #[cfg(windows)]
                            Some(&Event::Modifiers(mods)) if mods == held_mods & 0xF => {}
                            _ => break,
                        }
                        index += 1;
                    }
                    view.control_held(held_mods & keys::MOD_CONTROL != 0);
                    // Over the inspector: its UI's.
                    if inspector.wheel(&mut host, pointer, -dy as f32, held_mods) {
                        index += 1;
                        continue;
                    }
                    // Over a WebContentsView's page: its wheel, sideways too (its scripts hear it first, as the window's
                    // page's do).
                    let notches = Heard::Scroll { dx, dy, mods: held_mods };
                    if view_pages.as_mut().is_some_and(|v| v.wheel(&mut host, pointer, (dx, dy), held_mods))
                        || sites.as_mut().is_some_and(|s| s.over(inspector.page_point(pointer), notches))
                    {
                        index += 1;
                        continue;
                    }
                    // A wheel the page cancelled (VS Code scrolls its lists and editors itself) does not scroll the
                    // view, sideways (a tilting wheel, Shift and the wheel on a Mac) or down.
                    let delta = (-dx * WHEEL_PIXELS, -dy * WHEEL_PIXELS);
                    if delta != (0.0, 0.0) && script_input(&mut world, &mut scripts, &mut view, Input::Wheel(inspector.page_point(pointer), delta, held_mods)) {
                        view.scroll_was_taken();
                        index += 1;
                        continue;
                    }
                    if dx != 0.0 {
                        view.wheel_sideways(-dx as f32);
                    }
                    if dy == 0.0 {
                        index += 1;
                        continue;
                    }
                    {
                        view.pointer(
                            &mut host,
                            Pointer {
                                kind: PointerKind::Scroll,
                                x: inspector.page_point(pointer).0,
                                y: inspector.page_point(pointer).1,
                                button: 0,
                                notches: -dy as f32,
                                shift: held_mods & keys::MOD_SHIFT != 0,
                            },
                        );
                    }
                }
                Event::Precise(mut dx, mut dy, phase, momentum) => {
                    // Coalesce consecutive mid-gesture trackpad deltas so a 120–240 Hz burst runs JS/layout once per frame.
                    let coalesceable = (phase == lilyframe_host::scroll_phase::CHANGED && momentum == lilyframe_host::scroll_phase::NONE)
                        || (phase == lilyframe_host::scroll_phase::NONE && momentum == lilyframe_host::scroll_phase::CHANGED);
                    if coalesceable {
                        while index + 1 < events.len() {
                            match events[index + 1] {
                                Event::Precise(nx, ny, np, nm) if np == phase && nm == momentum => {
                                    dx += nx;
                                    dy += ny;
                                    index += 1;
                                }
                                Event::Move(mx, my)
                                    if !pointer_hold.held() && matches!(events.get(index + 2), Some(&Event::Precise(_, _, np, nm)) if np == phase && nm == momentum) =>
                                {
                                    pointer = (mx as f32, my as f32);
                                    moved = true;
                                    view.pointer(
                                        &mut host,
                                        Pointer { kind: PointerKind::Move, x: inspector.page_point(pointer).0, y: inspector.page_point(pointer).1, button: 0, notches: 0.0, shift: false },
                                    );
                                    index += 1;
                                }
                                _ => break,
                            }
                        }
                    }
                    // A trackpad's scroll is the page's wheel event too, in pixels as a browser gives it (deltaMode 0,
                    // positive down): the view alone was told, so an application that scrolls itself (VS Code's editors
                    // and lists, any page with a wheel handler) never moved under a trackpad, while the wheel's notches
                    // below did reach it. A page that cancels it does not scroll the view, as with the notches; the view
                    // is told of the gesture all the same (0 px down), so its phases and its momentum keep their count.
                    // (Over a WebContentsView's page: its scroll.)
                    if inspector.precise_scroll(&mut host, pointer, (dx, dy), phase, momentum, held_mods)
                        || view_pages.as_mut().is_some_and(|v| v.precise_scroll(&mut host, pointer, (dx, dy), phase, momentum, held_mods))
                        || sites.as_mut().is_some_and(|s| s.over(inspector.page_point(pointer), Heard::Precise { dx, dy, phase, momentum, mods: held_mods }))
                    {
                        index += 1;
                        continue;
                    }
                    let cancelled = (dx != 0.0 || dy != 0.0)
                        && script_input(&mut world, &mut scripts, &mut view, Input::Wheel(inspector.page_point(pointer), (dx, dy), held_mods));
                    // (A gesture that scrolls the page scrolls it to its end, as in Chromium: its window has moved it already.)
                    #[cfg(any(target_os = "macos", windows))]
                    let cancelled = cancelled && !(leads && held_mods == 0 && view.latched_to_window());
                    if cancelled {
                        view.scroll_was_taken();
                    }
                    let (right, down) = if cancelled { (0.0, 0.0) } else { (dx, dy) };
                    view.precise_scroll(&mut host, inspector.page_point(pointer).0, inspector.page_point(pointer).1, right as f32, down as f32, phase, momentum);
                }
                Event::Pinch(mut magnification, mut x, mut y, phase) => {
                    use lilyframe_host::pinch_phase::{BEGAN, CHANGED, ENDED};
                    let bits = match phase {
                        1 | 2 => BEGAN,
                        5 | 6 => ENDED,
                        _ => CHANGED,
                    };
                    if bits == CHANGED {
                        while let Some(&Event::Pinch(nm, nx, ny, np)) = events.get(index + 1) {
                            if matches!(np, 1 | 2 | 5 | 6) {
                                break;
                            }
                            magnification = (1.0 + magnification) * (1.0 + nm) - 1.0;
                            (x, y) = (nx, ny);
                            index += 1;
                        }
                    }
                    // (Over the inspector: not the window's page's to magnify. Begun over a WebContentsView's page: that
                    // page's, to the end of the pinch, not the window's page's to magnify.)
                    if inspector.hit(x as f32, y as f32) || view_pages.as_mut().is_some_and(|v| v.pinch((x as f32, y as f32), magnification, phase, held_mods)) {
                        index += 1;
                        continue;
                    }
                    // The page hears it first (Chromium's wheel with Ctrl held): one that cancels the first step zooms
                    // what it likes (VS Code's editor font) for the whole pinch, and the page is not magnified.
                    if bits == BEGAN {
                        pinch_taken = None;
                    }
                    let scale = 1.0 + magnification;
                    if bits == CHANGED {
                        let taken = script_input(&mut world, &mut scripts, &mut view, Input::Pinch((x as f32, y as f32), scale, held_mods));
                        pinch_taken.get_or_insert(taken);
                    }
                    if pinch_taken != Some(true) {
                        view.pinch(scale as f32, x as f32, y as f32, bits);
                    }
                    if bits == ENDED {
                        pinch_taken = None;
                    }
                }
                Event::Leave => {
                    // (From over the inspector or a WebContentsView's page: that page's to hear.)
                    if inspector.leave(pointer) || view_pages.as_mut().is_some_and(|v| !v.leave(pointer)) || sites.as_mut().is_some_and(|s| s.leave()) {
                        index += 1;
                        continue;
                    }
                    // The pointer is gone: the page hears of it (VS Code's hover waits on it, a :hover rule holds
                    // until it comes) and the view drops what it hovered.
                    script_input(&mut world, &mut scripts, &mut view, Input::Leave(inspector.page_point(pointer), held_mods));
                    view.pointer_left();
                }
                // The window's buffers may be new though its size is not (an Android surface given back after a pause,
                // whose first frame the system waits for): the picture drawn again, not taken as the one on screen,
                // unless the resize callback's frame presented it into them (each size of a window resized live: the
                // frame after it drew and presented the same picture again, 506 times for 506 sizes).
                Event::Resize(drawn) => shown = drawn,
            }
            index += 1;
        }
        if let Some((went, _)) = led.take() {
            view.carry_scroll(&went);
        }
        if moved {
            give_move(&mut world, &mut scripts, &mut view, &mut host, inspector.page_point(pointer), held_mods);
        }
        give_held_move(&mut world, &mut scripts, &mut view, &mut pointer_hold, inspector.page_point(pointer), held_mods);
        });
        if heard.is_none() {
            continue;
        }
        if electron_start.is_some() && view.zoom() != zoom_before {
            let level = (view.zoom() as f64).ln() / 1.2f64.ln();
            lilyframe_host::electron::send_event(&format!("{{\"ev\":\"zoom-level\",\"level\":{}}}", (level * 1e6).round() / 1e6));
        }
        // The views' page hosts: their frames shown over the window's page (whether the window draws a frame or not),
        // told the window's scale and focus.
        #[cfg(target_os = "macos")]
        if let (Some(c), Some(v)) = (compositor.as_mut(), view_pages.as_mut()) {
            let (mut fw, mut fh, mut ww, mut wh) = (0, 0, 0, 0);
            unsafe {
                (e.window_get_framebuffer_size)(window, &mut fw, &mut fh);
                (e.window_get_size)(window, &mut ww, &mut wh);
            }
            let px = if ww > 0 { fw as f32 / ww as f32 } else { 1.0 };
            v.set_window(px, unsafe { (e.window_is_focused)(window) } != 0);
            v.set_covered(window_motion::mac::covered());
            if let Some(hz) = window_motion::mac::ns_window(unsafe { (e.window_get_glfw_handle)(window) }.cast()).and_then(window_motion::mac::refresh_rate) {
                v.set_refresh_rate(hz);
            }
            let news = v.poll_remotes();
            c.update(v, news, (ww as f32, wh as f32), px);
            views_in = ((ww as f32, wh as f32), px);
            // (A view moved off what the strip at rest does not show: the window's page drawn whole again.)
            if window_rest.as_mut().is_some_and(|r| r.turn(c.uncovered_top(), Instant::now())) {
                shown = None;
                settle = settle.max(1);
            }
        }
        // The pages of the web that stand over the window's page: what came of them, and what its logic is told.
        if let Some(s) = sites.as_mut() {
            if s.turn(&mut host) {
                settle = settle.max(1);
            }
            for word in s.told() {
                if let (Some(w), Some(scripts)) = (world.as_mut(), scripts.as_mut()) {
                    let message = format!("froglight\n{}", lilyframe_host::froglet::frame_message("message", "sites", &word));
                    let _ = of_page!(scripts.post_message(w, &mut view, &message));
                }
                settle = settle.max(1);
            }
        }
        #[cfg(windows)]
        if let Some(v) = view_pages.as_mut().filter(|v| v.draws_remotes) {
            let (mut fw, mut fh, mut ww, mut wh) = (0, 0, 0, 0);
            unsafe {
                (e.window_get_framebuffer_size)(window, &mut fw, &mut fh);
                (e.window_get_size)(window, &mut ww, &mut wh);
            }
            v.set_window(if ww > 0 { fw as f32 / ww as f32 } else { 1.0 }, unsafe { (e.window_is_focused)(window) } != 0);
            v.set_covered(sys::is_minimized(main_hwnd));
            v.set_refresh_rate(1.0 / screen_step(e, window).as_secs_f32());
            let news = v.poll_remotes();
            // (A frame of the window's own for what they have new to show.)
            if v.take_frames(&mut host) || !news.gone.is_empty() {
                settle = settle.max(1);
            }
        }
        // (Over the inspector: its look, then a WebContentsView's page's, then the window's page's.)
        let cursor_now = inspector.cursor().or_else(|| view_pages.as_ref().and_then(|v| v.cursor())).or_else(|| sites.as_ref().and_then(|s| s.cursor())).unwrap_or(view.cursor);
        // (A page host's: its view's window shows it.)
        #[cfg(any(target_os = "macos", windows))]
        if let Some(vo) = view_out.as_mut() {
            vo.cursor(engine_keyword(cursor_now));
        }
        // The words of the field the user is in, checked as they are typed.
        #[cfg(target_os = "macos")]
        if spelling {
            for (text, words) in mac_text::take_checked() {
                view.misspelled_in(&text, &words);
            }
            if let Some(text) = view.text_to_check() {
                mac_text::check(text);
            }
        }
        // The caret, for the input method: the window's own, or told the view's window, whose keys the page's are.
        let asked = e.optional.window_text_input.is_some();
        #[cfg(any(target_os = "macos", windows))]
        let asked = asked || view_out.is_some();
        if asked {
            let caret = inspector.text_caret().or_else(|| view_pages.as_mut().and_then(|v| v.text_caret())).unwrap_or_else(|| view.text_caret());
            #[cfg(any(target_os = "macos", windows))]
            if let Some(vo) = view_out.as_mut() {
                vo.caret(caret);
            }
            let before = TEXT_CARET.with(|c| c.replace(caret));
            // (What was being composed stays as it is in what no longer has the keys: the input method lets go of it.)
            if before.map(|c| c.owner) != caret.map(|c| c.owner)
                && COMPOSING.with(|c| c.replace(false))
                && let Some(set) = e.optional.window_text_input
            {
                // SAFETY: a live window, on its thread.
                unsafe { set(window, Some(on_text_input)) };
            }
        }
        if cursor_now != cursor_shown {
            cursor_shown = cursor_now;
            let keyword = engine_keyword(cursor_shown);
            unsafe {
                // `cursor: none`: a transparent cursor of the engine's (one clear pixel), made once and kept for the
                // process.
                let hidden = || {
                    *hidden_cursor.get_or_insert_with(|| {
                        let clear = [0u8; 4];
                        let make = e.optional.frog_cursor_from_rgba;
                        make.map_or(std::ptr::null_mut(), |from_rgba| from_rgba(clear.as_ptr(), 1, 1, 0, 0))
                    })
                };
                let (shape, how) = cursor_for_keyword(keyword, |k| (e.frog_cursor_css)(k), hidden);
                #[cfg(windows)]
                {
                    if keyword == 0 || !shape.is_null() {
                        win_polish::set_hook_cursor(None);
                        (e.frog_cursor_set)(window, shape);
                    } else {
                        let k = u8::try_from(keyword).ok();
                        win_polish::set_hook_cursor(k);
                        win_polish::apply_cursor_keyword_now(k.unwrap_or(0));
                    }
                }
                #[cfg(not(windows))]
                {
                    (e.frog_cursor_set)(window, shape);
                }
                if std::env::var_os("FROG_TRACE_POINTER").is_some() {
                    eprintln!("cursor: {cursor_shown:?} -> engine keyword {keyword}, shape {how}");
                }
            }
        }
        if dirty {
            // Three more frames to settle what the input changed; not for sizes the resize callback's frame drew whole
            // (its scripts' resize event and animation frame run, laid out, presented): the one frame the resize wakes
            // follows it. A window resized live ran five layouts a size, three of them for nothing.
            if electron_redraw || events.iter().any(|e| !matches!(e, Event::Resize(Some(_)))) {
                settle = 3;
            }
            quiet_since = Instant::now();
            trimmed = false;
        }
        let now = Instant::now();
        times.input += ms_since(input_started, now);
        lilyframe_host::blackbox::complete(lilyframe_host::blackbox::host(), c"input", ms_since(input_started, now));
        if let Some(stats) = window_stats.as_mut().filter(|s| s.due(now)) {
            let (layer_targets, layer_target_bytes) = renderer.target_stats();
            let gpu = window_stats::Gpu {
                layer_targets,
                layer_target_bytes,
                images: host.images.textures,
                image_bytes: host.images.texture_bytes,
                glyph_faces: host.fonts.len(),
                glyphs: host.glyphs.len() + host.offset_glyphs.len() + host.gray_glyphs.len(),
            };
            let js = match world.as_mut() {
                Some(w) if stats.light() => w.heap_used().map(|used| format!("{{\"used\":{used}}}")),
                Some(w) => w.heap_stats(),
                None => None,
            };
            // (What the page has in RAM, as the system's own task manager says it. Windows's private bytes count what is asked
            // for and never written too: the graphics driver's pools are 140 MB of a page's 490, 7 of them in RAM.)
            let (resident, footprint) = (sys::memory().0, sys::private_working_set());
            if let Err(err) = stats.write(now, (win_w, win_h, scale), &gpu, (footprint, resident), js.as_deref()) {
                eprintln!("froglight: FROGLIGHT_STATS {}: {err}", stats.file().display());
            }
        }
        // FROGLIGHT_SWITCHES: a fix put off or on again shows at the next frame.
        if switched.as_mut().is_some_and(|s| s.turn(now)) {
            shown = None;
            settle = settle.max(3);
            #[cfg(any(target_os = "macos", windows))]
            unsafe {
                (e.window_set_vsync)(window, i32::from(capture.is_none() && switches::on(switches::FRAME_LIMIT)));
            }
        }
        // The views' pages drawn here that nobody sees give back what they can do without.
        if let Some(v) = view_pages.as_mut() {
            v.rest(&mut host, now);
        }
        // The memory budget: its accounts pushed twice a second, and a pass when one was asked (a threshold crossed, the
        // system's pressure), here between two frames: what the last frame drew stays.
        if let Some(budget) = memory.as_ref() {
            let update = now.duration_since(memory_updated) >= Duration::from_millis(500);
            let passes = budget.due();
            if update || passes {
                let mut hold = memory_budget::Hold {
                    e,
                    host: &mut host,
                    view: &mut view,
                    renderer: &mut renderer,
                    world: std::cell::RefCell::new(world.as_mut()),
                    seen: !was_unseen && !hidden_window,
                    steps: &mut trimming,
                    scripts_asked: false,
                    refused: Default::default(),
                    gpu_given_back: false,
                };
                if update {
                    memory_updated = now;
                    budget.update(&hold);
                }
                if budget.due() {
                    budget.govern(&mut hold);
                }
                // Textures given back: the driver's memory for them too (Direct3D 11 kept it, and the pass made the
                // process grow).
                if hold.gpu_given_back {
                    trim_gpu(e, window);
                }
                // (The pass knows the window's own page alone.)
                if passes && let Some(v) = view_pages.as_mut() {
                    v.trim_idle(&mut host, now, true);
                }
            }
        }
        // --watch: a save seen, brought up the cheapest way that shows it (hotreload.rs). A page that nothing compiles
        // again in place (no scripts' world, no reopening) is opened again.
        if let Some(files) = watcher.as_ref().filter(|_| tester.is_none() && hot.is_none()).and_then(|w| w.take()) {
            // A new image at the same address needs fresh pixels and SVG text, even when its size did not change.
            if files.iter().any(|f| launch::is_image(f)) {
                let mut fresh = ImageStore::new(Default::default());
                fresh.displayed = host.images.displayed;
                fresh.set_site(args.site.clone());
                fresh.set_root(view.frame_site.as_ref().map(|s| s.root.as_str()));
                let old = std::mem::replace(&mut host.images, fresh);
                lilyframe_host::view::Host::drop_images(&mut host, old);
            }
            // (A Froglet page on FletVm, --fletvm: its world made again on the new page, which opens its bytecode again;
            // also when the last one could not be made, the logic's top level failing.)
            let fletvm_page = froglet_page && FLETVM.get().is_some() && world.as_ref().is_none_or(|w| w.froglet_on_fletvm());
            let (mut kind, restart) = hotreload::decide(&files, world.is_some() && !froglet_page, froglet_page, fletvm_page);
            if kind != hotreload::Kind::Reload && reopen.is_none() && world.is_none() {
                kind = hotreload::Kind::Reload;
            }
            // A navigation is not an edit. Never copy text from the previous
            // document into another site's fields, even if IDs/ranks match.
            let kept = if browser_navigation {
                kind = hotreload::Kind::Reload;
                hotreload::Kept::scrolled(0.0)
            } else {
                hotreload::keep(&view)
            };
            match kind {
                hotreload::Kind::Reload => reload_to = args.site.clone().map(|s| (s, args.page.clone())),
                hotreload::Kind::Restyle | hotreload::Kind::Reopen => view.recompile_wanted = true,
                hotreload::Kind::Engine => {}
            }
            hot = Some(hotreload::Pending::new(kind, files, restart, kept));
            settle = settle.max(3);
        }
        // The time between two frames of the screen the page is seen on, which its scripts' animation frames follow.
        #[cfg(any(target_os = "macos", windows))]
        let frame_step = view_out.as_ref().map_or_else(|| screen_step(e, window), |v| v.step());
        #[cfg(not(any(target_os = "macos", windows)))]
        let frame_step = screen_step(e, window);
        view.frame_step = Some(frame_step);
        if let Some(v) = view_pages.as_mut() {
            v.set_frame_step(frame_step);
        }
        // --hot (hot.rs): a newer build of FrogLight ready, once nothing is being brought up: the page's scroll kept, the
        // loop left, and the next build opens the page again in this window.
        if hot.is_none() && crate::hot::newer() {
            crate::hot::keep_numbers("run.scroll", &[i64::from(view.scroll_y().to_bits())]);
            crate::hot::reload();
            break;
        }
        let script_wake = scripts.as_ref().and_then(|s| s.next_wake());
        // (A page host's frame that had no surface to draw into: drawn again soon, view_out.rs.)
        #[cfg(any(target_os = "macos", windows))]
        let out_retry = view_out.as_ref().and_then(|v| v.retry_at());
        #[cfg(not(any(target_os = "macos", windows)))]
        let out_retry: Option<Instant> = None;
        // (A shell's output wakes the loop itself: its reading thread posts this thread a message.)
        let news = scripts.as_ref().is_some_and(|s| s.io_pending());
        // (Nobody sees it and it has no graphics device: its scripts have their turns, nothing is prepared nor drawn, and what
        // moves waits to be seen. A news page that changes something every half a minute had its device made again each time,
        // 40 MB and 50 ms for a picture shown to no one.)
        #[cfg(windows)]
        let blind = graphics_away && !view.playing() && view_out.as_ref().is_some_and(|v| v.showing().is_none());
        #[cfg(not(windows))]
        let blind = false;
        let view_wake = view.wake_at().filter(|_| !blind);
        owed = owed.filter(|_| !blind);
        let timer = script_wake.is_some_and(|t| now >= t);
        let due = view_wake.is_some_and(|t| now >= t)
            || owed.is_some_and(|t| now >= t)
            || undrawn && screen_room.free_within(Duration::ZERO)
            || view_pages.as_ref().is_some_and(|v| v.wants_frame(now))
            || sites.as_ref().is_some_and(|s| s.wants_frame())
            || out_retry.is_some_and(|t| now >= t)
            || inspector.wants_frame(now)
            || remote_ui.as_ref().is_some_and(|r| r.pending())
            // (A change --watch saw, drawn even in a hidden window: its report and capture wait for its frames.)
            || hot.is_some()
            // (The window's buttons hovered, pressed or left: drawn at once, not on the next heartbeat.)
            || app_chrome.buttons_changed(e, window, &view);
        let woken = news || timer || due;
        // A scripted step runs on a frame: one is asked for once its wait is over, and the loop woken then (a quiet page
        // left it to the heartbeat, up to 5 s late once trimmed, and a timing made of steps measured the heartbeat).
        // (A last `--wait`, no step after it: the end of the scenario, what is captured or measured then, waits for it.)
        let step_wake = (!steps_finished(steps_done, args.steps.len(), now, wait_until) && !host.webviews.as_ref().is_some_and(|w| w.pending()))
            .then(|| step_wake_at(wait_until, started, args.steps_after));
        let step_due = step_wake.is_some_and(|t| now >= t);
        // The start-up snapshot stands still: looked at again some times a second (has the page caught up with it?), not at
        // each of the screen's frames. (Drawn at each, the same picture was presented 120 times a second for as long as it
        // stayed, 20 s at most: 11 to 17 % of a core and three drawables, measured on 2026-12-22.) One that moves is drawn
        // as a page that does.
        let splash_wake = splash.as_ref().map(|s| if s.animating() || scripts.is_none() { now } else { last_frame + SPLASH_LOOK });
        // The window hidden (--resident): no frame for its animations or its heartbeat (a caret's blink would spin the
        // loop, nothing presented to wait on), only for what the page's scripts are due to do or were given.
        // Once trimmed at rest (>= 2 s idle), slow the silent-change poll from 500 ms to 5 s so DrawList is not rebuilt at 2 Hz.
        let active_heartbeat = if trimmed { Duration::from_secs(5) } else { heartbeat_every };
        // A page host whose view no window shows: laid out for its scripts, not drawn, as a hidden window.
        #[cfg(any(target_os = "macos", windows))]
        let unseen = view_out.as_ref().is_some_and(|v| v.showing().is_none());
        #[cfg(not(any(target_os = "macos", windows)))]
        let unseen = false;
        // A view taken out of sight (another tab chosen) rests from then on, whatever it was doing: its surfaces, its
        // pictures not drawn, its lists and its scripts' garbage given back in two seconds.
        if unseen != std::mem::replace(&mut was_unseen, unseen) {
            #[cfg(any(target_os = "macos", windows))]
            if let Some(vo) = view_out.as_ref().filter(|_| std::env::var_os("FROGLIGHT_TRACE_VIEWS").is_some()) {
                eprintln!("views: the page is {} ({})", if unseen { "seen by nobody" } else { "seen" }, vo.shown_by());
            }
            unseen_since = unseen.then_some(now);
            if unseen {
                quiet_since = now;
                trimmed = false;
            }
        }
        // Its scripts told so (`visibilitychange`), once it has been seen: a page being opened is not a hidden one.
        #[cfg(any(target_os = "macos", windows))]
        {
            ever_seen |= view_out.is_some() && !unseen;
        }
        if ever_seen
            && unseen != told_unseen
            && let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut())
        {
            told_unseen = unseen;
            if of_page!(s.visibility_changed(w, &mut view, unseen)).is_none() {
                continue;
            }
        }
        let heartbeat = now.duration_since(last_frame) >= active_heartbeat && !hidden_window && !unseen;
        let asked = if hidden_window || unseen {
            // (A page host whose view is in no window yet: laid out until its scripts have started, which wait for its
            // first frame, then only when woken, as a hidden window.)
            woken || dirty || step_due || (unseen && (settle > 0 || (world.is_some() && scripts.is_none())))
        } else {
            capture.is_some()
                || giving
                || bench.is_some()
                || args.self_test
                || args.redraw_always
                || dirty
                || settle > 0
                || splash_wake.is_some_and(|t| now >= t)
                // (What moves, a frame being owed: with that frame.)
                || (view.animating() || host.images.moving()) && owed.is_none_or(|t| now >= t)
                || host.webviews.as_ref().is_some_and(|w| w.animating())
                || woken
                || step_due
        };
        // News for the page's scripts (an answer of the network, a worker's message), or a timer of theirs, and nothing else
        // to draw for, before the screen takes another frame: their turn now, and the frame at the screen's time, as a
        // browser runs its tasks between two renderings. (A frame for each answer: a page that asks for its files one after
        // the other waited for a layout and a picture before each. A frame for each timer: a chat given 200 messages in two
        // seconds made more pictures than the screen takes, and a letter typed meanwhile waited with them.) That time is the
        // beat of the page's animation frames, for what they change to be drawn as they run.
        let beat = next_beat(scripts.as_ref(), frame_begun, frame_step);
        // (A frame the screen took only after that beat leaves them some room all the same: each frame then ended past the
        // next one's time, and a page's timers waited for a frame each, 62 of them a second in place of a thousand, one run
        // in three. Not what waits for the beat itself, the page's animation frames.)
        let beat = match scripts.as_ref() {
            Some(s) if !s.wakes_on_a_beat() => beat.max(last_frame + frame_step / 4),
            _ => beat,
        };
        // (The screen has not taken the last picture yet, Windows: the next one is made once it has room for it, which wakes
        // the loop. Made before, it is made again then: three for one that is seen, on a page that moves.)
        #[cfg(windows)]
        let full = capture.is_none() && bench.is_none() && tester.is_none() && !args.self_test && !args.redraw_always && !step_due
            && view_out.is_none() && !hidden_window && !unseen
            && slow_presents.since_last(now) < SlowPresents::GAP && !screen_room.free_within(Duration::ZERO);
        #[cfg(not(windows))]
        let full = false;
        // (An animation frame waits for its picture.)
        let of_frame = full && scripts.as_ref().is_some_and(|s| s.wakes_on_a_beat());
        if (news || timer && !of_frame) && (full || !due && !dirty && settle == 0 && now < beat) && !step_due && splash.is_none() && !hidden_window && !unseen
            && capture.is_none() && bench.is_none() && tester.is_none() && !args.self_test && !args.redraw_always
            && view.scroll_going_on().is_none()
            && let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut())
        {
            if of_page!(s.frame(w, &mut view)).is_none() {
                continue;
            }
            owed.get_or_insert(beat);
            #[cfg(windows)]
            {
                frame_owed |= dirty;
            }
            let took = ms_since(now, Instant::now());
            times.scripts += took;
            if took >= BUSY_FRAME_MS {
                quiet_since = Instant::now();
                moving_rest.worked(quiet_since);
            }
            // (Timers of no delay, each asking for the next: a turn each millisecond, not a core spent on them.)
            let waiting = Instant::now();
            if scripts.as_ref().is_some_and(|s| !s.io_pending() && s.next_wake().is_some_and(|t| t <= waiting)) {
                wait_for_input_for(e, Duration::from_millis(1));
                times.waited += ms_since(waiting, Instant::now());
            }
            continue;
        }
        #[cfg(windows)]
        if full && (asked || heartbeat) {
            // (What came asks for a frame still: this turn alone knew of it.)
            frame_owed |= dirty;
            let waiting = Instant::now();
            let until = script_wake.filter(|_| !of_frame).map_or(SlowPresents::GAP, |t| t.saturating_duration_since(waiting).min(SlowPresents::GAP));
            screen_room.wait_with_input(until.as_millis().max(1) as u32);
            times.waited += ms_since(waiting, Instant::now());
            continue;
        }
        let want = asked || heartbeat;
        let heartbeat_only = heartbeat && !asked;
        if want && !heartbeat_only && std::env::var_os("FROGLIGHT_TRACE_FRAMES").is_some() {
            // (What woke the loop, by name: a wake-up that stays due has it go round without a pause.)
            let due = |t: Option<Instant>| t.is_some_and(|t| now >= t);
            let by: Vec<&str> = [("view", due(view.wake_at())), ("timer", due(script_wake)), ("io", news), ("owed", due(owed)), ("surface", due(out_retry))]
                .into_iter()
                .filter_map(|(name, on)| on.then_some(name))
                .collect();
            let of_views = view_pages.as_ref().filter(|v| v.wants_frame(now)).map(|v| format!(" views: {}", v.wants_frame_why(now))).unwrap_or_default();
            eprintln!("frame {} at {:.2}s: dirty {dirty} ({:?}) settle {settle} animating {} woken {woken} {by:?}{}{of_views}", view.frames,
                started.elapsed().as_secs_f64(), traced, view.animating(), if by.contains(&"view") { format!(" {}", view.wake_why()) } else { String::new() });
        }
        if want && std::env::var_os("FROGLIGHT_TRACE_ANIMATING").is_some() && view.animating() {
            eprintln!("animating at frame {}: {}", view.frames, view.animating_why());
        }
        if !want {
            skipped += 1;
            // (Between two frames, the last one's work done: the engine's at-rest release, which gives back the
            // drawables of the layer's pool but the one on screen; the next frame asks for one more, and at this pace no
            // third. The trim below waits for two seconds without a frame, which a blinking caret never leaves.)
            let startup_release = startup_spares.then(|| slow_presents.startup_release()).flatten();
            if (startup_release.is_some_and(|t| now >= t)
                || (spares_due && args.trim && slow_presents.since_last(now) >= SlowPresents::GAP))
                && screen_room::may_give_back()
            {
                startup_spares = false;
                spares_due = false;
                let ((gone, gone_bytes), (kept, kept_bytes)) = renderer.release_unused_targets(e);
                if let Some(trim_ws) = e.optional.engine_trim_working_set {
                    unsafe { trim_ws() };
                }
                if std::env::var_os("FROGLIGHT_TRACE_FRAMES").is_some() {
                    eprintln!(
                        "frames rare since {:.1}s: the layer's spare drawables given back, {gone} layer targets unused by the last frame ({}), {kept} kept ({})",
                        started.elapsed().as_secs_f64(),
                        sys::mb(gone_bytes),
                        sys::mb(kept_bytes)
                    );
                }
            }
            // (Out of sight for a while, whatever its timers do: YouTube's and Reddit's go every second for good.)
            let unseen_for = |time: Duration| unseen_since.is_some_and(|t| now.duration_since(t) >= time);
            // (Not between two pictures of a page its script moves: what is given back here is made again by the next one, a
            // picture lost each time. That page has `moving_rest`.)
            let still = slow_presents.since_last(now) >= SlowPresents::GAP;
            if args.trim && !trimmed && (still && now.duration_since(quiet_since) >= Duration::from_secs(2) || unseen_for(GRAPHICS_REST)) {
                startup_spares = false;
                trimmed = true;
                built_since_trim = false;
                drawn_since_trim = None;
                // What the next frame rebuilds anyway: shadows, script startup sources, V8/QuickJS garbage, VBO/layer targets,
                // Metal spare drawables/retired resources, and malloc free pages.
                view.trim_idle(&mut host);
                host.trim_spares();
                host.trim_faces();
                if let Some(s) = scripts.as_mut() {
                    s.trim_idle();
                }
                if let Some(v) = view_pages.as_mut() {
                    v.trim_idle(&mut host, now, false);
                }
                trimming = (!unseen && !hidden_window || view.playing()).then(|| moving_rest::Steps::at_rest(now));
                if trimming.is_none() && let Some(w) = world.as_mut() {
                    w.trim_if_worth();
                }
                #[cfg(target_os = "macos")]
                if let (Some(r), Some(c)) = (window_rest.as_mut(), compositor.as_ref()) {
                    rest_window(e, window, r, c.uncovered_top(), &mut renderer, &list, (fb_w, win_w), list_scale);
                }
                renderer.release(e);
                list = DrawList::new();
                #[cfg(any(target_os = "macos", windows))]
                if let Some(vo) = view_out.as_mut() {
                    vo.trim();
                }
                // A dismissed splash can leave full-resolution SVG textures in
                // the cache even when the memory governor has no budget. At
                // rest, retain the last frame and the non-reloadable rasters.
                host.release_undrawn_images(u64::MAX);
                // (The layer targets just released, and the textures a gesture made: the driver's memory for them.)
                trim_gpu(e, window);
                if screen_room::may_give_back()
                    && let Some(trim_ws) = e.optional.engine_trim_working_set
                {
                    unsafe { trim_ws() };
                }
                sys::trim();
            }
            // (A page whose timers wake it now and then never comes back to the trim above: the frame's list, vertices
            // and targets, some 20 MB on a long page, stayed for good after the first one.)
            let rest_again = (trimmed && built_since_trim).then(|| moving_rest::rest_again_at(last_frame, drawn_since_trim));
            if rest_again.is_some_and(|t| now >= t) {
                built_since_trim = false;
                drawn_since_trim = None;
                #[cfg(target_os = "macos")]
                if let (Some(r), Some(c)) = (window_rest.as_mut(), compositor.as_ref()) {
                    rest_window(e, window, r, c.uncovered_top(), &mut renderer, &list, (fb_w, win_w), list_scale);
                }
                renderer.release(e);
                list = DrawList::new();
                if unseen && !view.playing() && now.duration_since(collected_unseen) >= Duration::from_secs(30) {
                    collected_unseen = now;
                    if let Some(w) = world.as_mut() {
                        w.trim_if_worth();
                    }
                }
                #[cfg(any(target_os = "macos", windows))]
                if let Some(vo) = view_out.as_mut() {
                    vo.trim();
                }
                if screen_room::may_give_back()
                    && let Some(trim_ws) = e.optional.engine_trim_working_set
                {
                    unsafe { trim_ws() };
                }
                sys::trim();
            }
            // A long page's elements far from the screen put to sleep once it rests (`FROG_DORMANT=1`, `View::
            // sleep_offscreen`): laid out again in a frame, nothing on screen moving.
            if now.duration_since(quiet_since) >= Duration::from_millis(700) && of_page!(view.sleep_offscreen()).unwrap_or(true) {
                settle = settle.max(1);
                continue;
            }
            #[cfg(any(target_os = "macos", windows))]
            if let Some(vo) = view_out.as_mut() {
                vo.rest(now);
            }
            if blind && now.duration_since(collected_unseen) >= Duration::from_secs(60) {
                collected_unseen = now;
                if let Some(w) = world.as_mut() {
                    w.trim_if_worth();
                }
                let _ = std::thread::Builder::new().name("lilyframe-give-back".into()).spawn(sys::trim);
            }
            // (Out of sight for a while: no graphics device either, which the driver keeps some 40 MB for. The
            // window shows the page's last picture when it is chosen again, until its next frame: a tenth of a second.)
            #[cfg(windows)]
            // (Not while a page's WebGL draws with it.)
            if unseen && trimmed && !graphics_away && !view.playing() && switches::on(switches::GRAPHICS) && unseen_for(graphics_rest)
                && !host::graphics_are_lent()
            {
                let (Some(suspend), Some(_)) = (e.optional.engine_suspend_graphics, e.optional.engine_resume_graphics) else {
                    graphics_rest = Duration::from_secs(u64::from(u32::MAX));
                    continue;
                };
                view.forget_graphics(&mut host);
                host.forget_graphics();
                renderer.release(e);
                // SAFETY: the engine's export on the loop's thread, nothing being drawn.
                graphics_away = unsafe { suspend() } != 0;
                if graphics_away {
                    screen_room.forget();
                }
                graphics_rest = if graphics_away { graphics_rest } else { Duration::from_secs(u64::from(u32::MAX)) };
                shown = None;
                sys::trim();
                if std::env::var_os("FROG_TRACE_MEMORY").is_some() {
                    eprintln!("memory: the graphics device let go of ({graphics_away}): {} private", sys::mb(sys::memory().1));
                }
            }
            let max_sleep = if trimmed { Duration::from_secs(5) } else { Duration::from_millis(500) };
            let views_wake = view_pages.as_ref().and_then(|v| v.wake_at()).or_else(|| sites.as_ref().and_then(|s| s.wake_at()));
            // (A pass of the memory budget waiting its turn: the loop comes round for it.)
            let memory_wake = memory.as_ref().and_then(|m| m.next_pass());
            #[cfg(target_os = "macos")]
            let views_wake = [views_wake, window_rest.as_ref().and_then(|r| r.wake_at()), compositor.as_ref().and_then(|c| c.wake_at())].into_iter().flatten().min();
            let wake = [view_wake, script_wake, owed, step_wake, splash_wake, views_wake, out_retry, inspector.wake_at(), memory_wake,
                startup_release.filter(|_| startup_spares), rest_again.filter(|_| built_since_trim), trimming.and_then(|s| s.due_at(trimmed, last_frame, view.playing(), now))]
                .into_iter().flatten().min();
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let wake = wake.into_iter().chain(android::fling_wake()).min();
            let until = wake.map(|t| t.saturating_duration_since(now)).unwrap_or(max_sleep);
            // Until the next heartbeat's time. One out of sight has no heartbeat to draw: the time since its last frame only
            // grew, and it woke every 300 µs to do nothing (a tenth of a core for each tab in the background).
            let until = until.min(if hidden_window || unseen { max_sleep } else { max_sleep.saturating_sub(now.duration_since(last_frame)) });
            // (The window's stats are written on time while it rests.)
            let until = window_stats.as_ref().map_or(until, |s| until.min(s.until_due(now)));
            let waiting = Instant::now();
            let until = until.clamp(Duration::from_micros(300), Duration::from_secs(5));
            // (A picture waits for the screen: drawn as soon as it has room.)
            #[cfg(windows)]
            let waited = undrawn && screen_room.wait_with_input(until.as_millis().max(1) as u32);
            #[cfg(not(any(windows, target_os = "macos")))]
            let waited = false;
            #[cfg(target_os = "macos")]
            meanwhile::sleep(&mut || show_pages(&mut compositor, &mut view_pages, views_in), || wait_for_input_for(e, until));
            #[cfg(not(target_os = "macos"))]
            if !waited {
                wait_for_input_for(e, until);
            }
            times.waited += ms_since(waiting, Instant::now());
            continue;
        }
        // A page host's animations on the beats of its window's screen: what else asks for a frame (an input, a change of
        // the page's scripts, a layout) has it now.
        #[cfg(any(target_os = "macos", windows))]
        if let Some(vo) = view_out.as_mut() {
            let moves_only = capture.is_none() && bench.is_none() && !args.self_test && splash.is_none() && !step_due;
            #[cfg(windows)]
            if let Some(wait) = vo.room_in(now).filter(|_| moves_only && vo.showing().is_some()) {
                // (What came asks for a frame still: this turn alone knew of it.)
                frame_owed = dirty;
                let waiting = Instant::now();
                wait_for_input_for(e, wait);
                times.waited += ms_since(waiting, Instant::now());
                continue;
            }
            let moves_only = moves_only && !dirty && settle == 0 && !woken;
            if let Some(wait) = vo.beat_in(now).filter(|_| moves_only && vo.showing().is_some()) {
                let wake = [view.wake_at(), script_wake, owed, step_wake].into_iter().flatten().min();
                let wait = wake.map_or(wait, |t| wait.min(t.saturating_duration_since(now)));
                let waiting = Instant::now();
                wait_for_input_for(e, wait);
                times.waited += ms_since(waiting, Instant::now());
                continue;
            }
            vo.beaten(now);
        }
        // This beat of the screen has its picture: the next is begun at the next one, whatever asks for it.
        // (FROGLIGHT_UNPACED=1, or the frame limit put off: at once.)
        #[cfg(target_os = "macos")]
        if view_out.is_none() && capture.is_none() && bench.is_none() && tester.is_none() && !args.self_test && !args.redraw_always
            && splash.is_none() && !step_due && !hidden_window && !unseen && !unpaced && switches::on(switches::FRAME_LIMIT)
            && let Some(wait) = beats.wait(now, frame_step, |at| scripts.as_ref().and_then(|s| s.beat_after(at)))
        {
            owed = Some(owed.map_or(now + wait, |t| t.min(now + wait)));
            let wait = script_wake.map_or(wait, |t| wait.min(t.saturating_duration_since(now)));
            let waiting = Instant::now();
            meanwhile::sleep(&mut || show_pages(&mut compositor, &mut view_pages, views_in), || wait_for_input_for(e, wait.max(Duration::from_micros(300))));
            times.waited += ms_since(waiting, Instant::now());
            continue;
        }
        // (Its graphics device made again, with what every frame draws with; its textures and its faces as they are drawn.)
        #[cfg(windows)]
        if graphics_away && !blind {
            let since = Instant::now();
            // SAFETY: the engine's export on the loop's thread.
            if e.optional.engine_resume_graphics.is_none_or(|resume| unsafe { resume() } == 0) {
                return Err("the graphics device could not be made again".into());
            }
            set_up_text(e);
            renderer = renderer::Renderer::new(e, window)?;
            graphics_away = false;
            // (Woken by itself, still unseen: a page that often is keeps it longer each time.)
            graphics_rest = if unseen { (graphics_rest * 3).min(Duration::from_secs(3600)) } else { GRAPHICS_REST };
            if std::env::var_os("FROG_TRACE_MEMORY").is_some() {
                eprintln!("memory: the graphics device made again in {:.1} ms", ms_since(since, Instant::now()));
            }
        }
        settle = settle.saturating_sub(1);
        (frame_begun, owed) = (now, None);
        // Soon after a picture, the screen may have no room for this one: asked while it is made (screen_room.rs).
        let may_wait = slow_presents.since_last(now) < SlowPresents::GAP && !unseen && !hidden_window;
        #[cfg(any(target_os = "macos", windows))]
        let may_wait = may_wait && view_out.is_none() && !giving;
        if may_wait {
            #[cfg(windows)]
            screen_room.ask_chain(e, window);
            #[cfg(not(windows))]
            screen_room.ask(unsafe { (e.window_get_glfw_handle)(window) }.cast(), e.optional.window_post_empty_event);
        }
        // (Out of sight, nothing moves: a page with an animation, woken by its timers, never came to rest there.)
        if !unseen && (view.animating() || host.images.moving()) {
            quiet_since = now;
            trimmed = false;
        }
        // The frame.
        built_since_trim |= trimmed && !blind;
        #[cfg(any(target_os = "macos", windows))]
        let of_view = if giving { Some((width, height, width, height)) } else { view_sizes(&view_out) };
        #[cfg(not(any(target_os = "macos", windows)))]
        let of_view = None;
        (fb_w, fb_h, win_w, win_h) = of_view.unwrap_or_else(|| window_sizes(e, window));
        // A page host: laid out at its view's size, in its window's pixels.
        #[cfg_attr(not(any(target_os = "macos", windows)), allow(unused_mut))]
        let mut view_scale: Option<f32> = None;
        #[cfg(any(target_os = "macos", windows))]
        if of_view.is_some() {
            view_scale = view_out.as_ref().and_then(|v| v.laid_out()).map(|l| l.scale);
        } else if unseen_window {
            (win_w, win_h) = (width, height);
            (fb_w, fb_h) = ((width as f32 * scale).round() as i32, (height as f32 * scale).round() as i32);
        }
        if fb_w <= 0 || fb_h <= 0 {
            wait_for_input(e, 50);
            continue;
        }
        fit_desktop_layout(&mut view, desktop_width, &mut fitted, win_w);
        // Zoomed: the page laid out for the window's size over its zoom and drawn at the device's scale times it (text
        // and images rasterized at their drawn size, as a browser's).
        let zoom = view.zoom();
        // (The window's pixels per unit of its size: 2 on a Retina display, where its size is in points; 1 on Windows.)
        let pixels_per_unit = if win_w > 0 { fb_w as f32 / win_w as f32 } else { 1.0 };
        // (A view's own, not its pixels over its rounded size.)
        lilyframe_host::set_screen_scale(f64::from(view_scale.unwrap_or(pixels_per_unit)));
        let scale = pixels_per_unit * zoom;
        // Magnified by a pinch: text and images rasterized for the pixels they cover on the screen (once the
        // fingers lifted; stretched while they move).
        host.set_scale(scale * view.pinch_raster_scale());
        let bounds = match viewport {
            Some((w, h)) => Rect::new(0.0, 0.0, w / zoom, h / zoom),
            None => Rect::new(0.0, 0.0, fb_w as f32 / scale, fb_h as f32 / scale),
        };
        // The inspector open: the page has what it leaves of the window.
        let bounds = inspector.split(bounds, zoom);
        if let Some(v) = view_pages.as_mut() {
            v.set_room(inspector.room());
        }
        // On a phone, what the system's bars leave of it (drawn at its place: android::begin_page); a page laid out under
        // them (viewport-fit=cover) compiled again when their insets, its env(safe-area-inset-*), change.
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let bounds = android::page_bounds(bounds, zoom);
        let bounds = snap_to_layout(bounds, desktop_width);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if android::take_safe_area_changed() {
            view.recompile_wanted = true;
        }
        let frames = view.frames;
        // The bench: from the fifth frame, the pointer at the window's centre (its :hover follows), then each frame the
        // page scrolled 40 px (back at the bottom and the top) or the window 8 px wider or narrower (700 to 1300 px).
        if let Some(b) = bench.as_mut() {
            if !b.started && frames >= 5 && !view.animating() || !b.started && frames >= 600 {
                b.started = true;
                b.plans_at_start = (view.paint_reads(), view.plans, view.plans_ms);
                // From rest, as a page opened a few seconds ago is: its at-rest trim done (the startup's garbage given
                // back, what the frames touch comes back), as LilyFrameDesktop's reference figures are measured.
                if args.trim {
                    sys::trim();
                    b.rest_private_ws = Some(sys::private_working_set());
                }
                if !args.bench_away {
                    let (cx, cy) = (bounds.w / 2.0, bounds.h / 2.0);
                    pointer = (cx, cy);
                    view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: cx, y: cy, button: 0, notches: 0.0, shift: false });
                }
                (b.width, b.height) = (win_w, win_h);
            } else if b.started {
                match b.kind {
                    BenchKind::Scroll => {
                        let max = view.max_scroll_y();
                        let mut y = view.scroll_y() + 40.0 * b.direction;
                        if y >= max {
                            (y, b.direction) = (max, -1.0);
                        } else if y <= 0.0 {
                            (y, b.direction) = (0.0, 1.0);
                        }
                        view.set_scroll_y(y);
                    }
                    BenchKind::Resize => {
                        b.width += 8 * b.direction as i32;
                        if b.width >= 1300 {
                            (b.width, b.direction) = (1300, -1.0);
                        } else if b.width <= 700 {
                            (b.width, b.direction) = (700, 1.0);
                        }
                        if let Some(own) = sys::find_window(&title) {
                            sys::set_client_size(own, b.width, b.height);
                        }
                    }
                }
            }
        }
        let steps_started = Instant::now();
        // Captures' scripted input, as LilyFrameDesktop runs it: from the second frame, one step every other frame.
        if capture.is_some() || !args.steps.is_empty() {
            if tabs > 0 && frames >= 1 {
                while tabs > 0 {
                    view.doc.move_focus(false);
                    tabs -= 1;
                }
            }
            if frames == 2 {
                if args.select_all {
                    view.select_all();
                }
                if let Some((x, y)) = args.select_word_at {
                    view.select_word_at(x, y);
                }
                if let Some((x0, y0, x1, y1)) = args.select {
                    view.select_from_to(x0, y0, x1, y1);
                }
                if let Some((x, y)) = args.hover {
                    view.pointer(&mut host, Pointer { kind: PointerKind::Move, x, y, button: 0, notches: 0.0, shift: false });
                }
                if let Some((x, y)) = args.press {
                    view.pointer(&mut host, Pointer { kind: PointerKind::Down, x, y, button: 0, notches: 0.0, shift: false });
                }
                if let Some((name, text)) = &args.edit
                    && !view.edit(name, text)
                {
                    println!("edit: no field named {name}");
                }
            }
            // Typed as the user types, each character a key pressed and released through the page's scripts (keydown,
            // beforeinput, input, keyup), as the steps' `type`: written straight into the field, a capture could not
            // show a page answering it (the Studio's Tests screen, 11/12).
            if frames == 3
                && let Some(t) = args.type_text.clone()
            {
                wake_for!(Input::Text(0));
                for c in t.chars() {
                    let mods = if c.is_ascii_uppercase() { keys::MOD_SHIFT } else { 0 };
                    scripted_key(&mut world, &mut scripts, &mut view, &mut host, key_of_char(c), mods, Some(c));
                }
            }
            // (Held while a web view has no picture yet, up to 15 s: what a person sees before acting.)
            let web_first = host.webviews.as_ref().is_some_and(|w| w.pending());
            if !web_first && frames >= 2 && (frames - 2) % 2 == 0 && ((frames - 2) / 2) as usize >= steps_done && steps_done < args.steps.len()
                && started.elapsed().as_secs_f64() * 1000.0 >= args.steps_after
                && Instant::now() >= wait_until
            {
                let step = args.steps[steps_done].clone();
                last_step_at = Instant::now();
                if trace_times {
                    eprintln!("times: step {steps_done} {step:?} at {:.3}s", started.elapsed().as_secs_f64());
                }
                steps_done += 1;
                // Each step goes as the user's input would: to the page's DOM first, then to the view.
                match step {
                    Step::Click(x, y) | Step::DoubleClick(x, y) | Step::Drag(x, y, ..) => {
                        wake_for!(Input::Button(PointerKind::Down, inspector.page_point((x, y)), 0, 0))
                    }
                    Step::Key(key, mods) => wake_for!(Input::Key(key, keys::PRESS, mods, None, false)),
                    Step::Type(_) => wake_for!(Input::Text(0)),
                    #[cfg(target_os = "macos")]
                    Step::ContextMenu(x, y, _) => wake_for!(Input::Button(PointerKind::Down, inspector.page_point((x, y)), 1, 0)),
                    _ => {}
                }
                match step {
                    // (The pointer held for a page: a click where it is, a move of the hand, Escape.)
                    Step::Click(..) if pointer_hold.held() => {
                        for kind in [PointerKind::Down, PointerKind::Up] {
                            give_held_button(&mut world, &mut scripts, &mut view, &mut host, kind, inspector.page_point(pointer), 0, 0);
                        }
                        println!("click: the pointer is held");
                    }
                    Step::Move(x, y) if pointer_hold.held() => {
                        pointer_hold.moved_to(x.into(), y.into());
                        give_held_move(&mut world, &mut scripts, &mut view, &mut pointer_hold, inspector.page_point(pointer), 0);
                    }
                    Step::Key(keys::ESCAPE, mods) if pointer_hold.held() => give_held_escape(&mut world, &mut scripts, &mut view, mods),
                    Step::Click(x, y) if inspector.scripted_click(&mut host, &view, (x, y)) => println!("click: the inspector"),
                    Step::Click(x, y) if view_pages.as_mut().is_some_and(|v| v.click(&mut host, (x, y), 0)) => {
                        println!("click: the page of view {}", view_pages.as_ref().and_then(|v| v.focused()).unwrap_or(0));
                    }
                    Step::Click(x, y) if sites.as_mut().is_some_and(|s| s.click(inspector.page_point((x, y)))) => println!("click: a page of the web"),
                    Step::Click(x, y) => {
                        let (x, y) = inspector.page_point((x, y));
                        scripted_click(&mut world, &mut scripts, &mut view, &mut host, (x, y), 0);
                        println!(
                            "click: {}",
                            if view.editing_field().is_some() { "editing a field" } else { "no field focused" }
                        );
                    }
                    Step::DoubleClick(x, y) => {
                        let (x, y) = inspector.page_point((x, y));
                        scripted_click(&mut world, &mut scripts, &mut view, &mut host, (x, y), 0);
                        scripted_click(&mut world, &mut scripts, &mut view, &mut host, (x, y), 0);
                    }
                    Step::RightClick(x, y) if inspector.scripted_right_click(&mut host, &view, (x, y)) => println!("context: the inspector"),
                    Step::RightClick(x, y) if view_pages.as_mut().is_some_and(|v| v.click(&mut host, (x, y), 1)) => {
                        println!("context: the page of view {}", view_pages.as_ref().and_then(|v| v.focused()).unwrap_or(0));
                    }
                    Step::RightClick(x, y) => scripted_click(&mut world, &mut scripts, &mut view, &mut host, inspector.page_point((x, y)), 1),
                    #[cfg(target_os = "macos")]
                    Step::ContextMenu(x, y, choose) => {
                        let page = inspector.page_point((x, y));
                        scripted_move(&mut world, &mut scripts, &mut view, &mut host, page);
                        if !script_input(&mut world, &mut scripts, &mut view, Input::Button(PointerKind::Down, page, 1, 0)) {
                            view.pointer(&mut host, Pointer { kind: PointerKind::Down, x: page.0, y: page.1, button: 1, notches: 0.0, shift: false });
                        }
                        match (text_window, AskedMenu::of(&mut view, (x, y), page, 1).filter(|_| args.context_menu)) {
                            (Some(ns), Some(asked)) => {
                                let items = mac_text::describe_menu(ns, &asked.menu, asked.word.as_ref(), asked.moved, choose.as_deref());
                                println!("context: {:?} of {:?}, {} items", asked.menu.selected_text(), asked.menu.text, items.len());
                                items.iter().for_each(|i| println!("context: {i}"));
                                menu_open = Some(asked.menu);
                            }
                            _ => println!("context: no menu"),
                        }
                        script_input(&mut world, &mut scripts, &mut view, Input::Button(PointerKind::Up, page, 1, 0));
                        view.pointer(&mut host, Pointer { kind: PointerKind::Up, x: page.0, y: page.1, button: 1, notches: 0.0, shift: false });
                    }
                    #[cfg(target_os = "macos")]
                    Step::LookUp(x, y) => {
                        let page = inspector.page_point((x, y));
                        match view.word_at(page.0, page.1) {
                            Some(w) => println!(
                                "look up: {:?} at {:.1},{:.1} {:.1}x{:.1}, baseline {:.1}, {} at {}",
                                w.word(), w.place.x, w.place.y, w.place.w, w.place.h, w.baseline, w.font, w.size
                            ),
                            None => println!("look up: no word"),
                        }
                    }
                    Step::Drag(x0, y0, x1, y1) if inspector.scripted_drag(&mut host, &view, (x0, y0), (x1, y1)) => println!("drag: the inspector"),
                    // Over a WebContentsView's page: that page's, a press, eight moves and a release, as a click is.
                    Step::Drag(x0, y0, x1, y1) if view_pages.as_mut().is_some_and(|v| v.hit(x0, y0).is_some()) => {
                        pointer = (x1, y1);
                        if let Some(v) = view_pages.as_mut() {
                            let at = |kind, x, y| Pointer { kind, x, y, button: 0, notches: 0.0, shift: false };
                            v.pointer(&mut host, at(PointerKind::Move, x0, y0), 0);
                            v.pointer(&mut host, at(PointerKind::Down, x0, y0), 0);
                            for k in 1..=8 {
                                let t = k as f32 / 8.0;
                                v.pointer(&mut host, at(PointerKind::Move, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t), 0);
                            }
                            v.pointer(&mut host, at(PointerKind::Up, x1, y1), 0);
                            println!("drag: the page of view {}", v.focused().unwrap_or(0));
                        }
                    }
                    Step::Drag(x0, y0, x1, y1) => {
                        let ((x0, y0), (x1, y1)) = (inspector.page_point((x0, y0)), inspector.page_point((x1, y1)));
                        scripted_move(&mut world, &mut scripts, &mut view, &mut host, (x0, y0));
                        if !script_input(&mut world, &mut scripts, &mut view, Input::Button(PointerKind::Down, (x0, y0), 0, 0)) {
                            view.pointer(&mut host, Pointer { kind: PointerKind::Down, x: x0, y: y0, button: 0, notches: 0.0, shift: false });
                        }
                        for k in 1..=8 {
                            let t = k as f32 / 8.0;
                            scripted_move(&mut world, &mut scripts, &mut view, &mut host, (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t));
                        }
                        script_input(&mut world, &mut scripts, &mut view, Input::Button(PointerKind::Up, (x1, y1), 0, 0));
                        view.pointer(&mut host, Pointer { kind: PointerKind::Up, x: x1, y: y1, button: 0, notches: 0.0, shift: false });
                    }
                    // (Over the inspector: its UI's. Over a WebContentsView's page: that page's. Either way, where the
                    // trackpad's next gesture is, as the pointer's.)
                    Step::Move(x, y) if inspector.scripted_move(&mut host, &view, (x, y)) => pointer = (x, y),
                    Step::Move(x, y) => {
                        pointer = (x, y);
                        let route = view_pages.as_mut().map(|v| {
                            v.pointer(&mut host, Pointer { kind: PointerKind::Move, x, y, button: 0, notches: 0.0, shift: false }, 0)
                        });
                        if !route.is_some_and(|r| r.taken) {
                            scripted_move(&mut world, &mut scripts, &mut view, &mut host, inspector.page_point((x, y)));
                        }
                    }
                    Step::Wheel(x, y, n) if inspector.wheel(&mut host, (x, y), n, 0) => {}
                    Step::Wheel(x, y, n) if view_pages.as_mut().is_some_and(|v| v.hit(x, y).is_some()) => {
                        pointer = (x, y);
                        if let Some(v) = view_pages.as_mut() {
                            v.pointer(&mut host, Pointer { kind: PointerKind::Move, x, y, button: 0, notches: 0.0, shift: false }, 0);
                            v.wheel(&mut host, (x, y), (0.0, -n as f64), 0);
                        }
                    }
                    Step::Wheel(x, y, n) => {
                        let (x, y) = inspector.page_point((x, y));
                        scripted_move(&mut world, &mut scripts, &mut view, &mut host, (x, y));
                        if !script_input(&mut world, &mut scripts, &mut view, Input::Wheel((x, y), (0.0, n as f64 * WHEEL_PIXELS), 0)) {
                            view.pointer(&mut host, Pointer { kind: PointerKind::Scroll, x, y, button: 0, notches: n, shift: false });
                        }
                    }
                    Step::Shot(file) => pending_shot = Some(file),
                    Step::Menu(path) => {
                        let chosen = lilyframe_host::desktop::choose_menu_item(&path);
                        println!("menu: {path}: {}", if chosen { "chosen" } else { "no such item" });
                    }
                    Step::Key(k, mods) => {
                        let name = keys::name(k, mods);
                        let typed = (keys::printable(k) && mods & (keys::MOD_CONTROL | keys::MOD_ALT | keys::MOD_SUPER) == 0)
                            .then(|| name.chars().next())
                            .flatten();
                        if !inspector.scripted_key(&mut host, k, mods, typed) {
                            match view_pages.as_mut().filter(|v| v.focused().is_some()) {
                                Some(v) => view_page_key(v, &mut host, k, mods, typed),
                                None => scripted_key(&mut world, &mut scripts, &mut view, &mut host, k, mods, typed),
                            }
                        }
                    }
                    Step::Trackpad(px, count, first, momentum, hold) => match e.optional.engine_debug_post_scroll {
                        // The events the system would give (may begin, began, changed..., ended, then the momentum), in
                        // the window's own queue: handled by the next poll, through window_scroll_event.
                        Some(post) => unsafe {
                            let sideways = args.trackpad_sideways;
                            let send = |d: f64, phase: i32, m: i32| {
                                if sideways { post(window, -d, 0.0, 1, phase, m) } else { post(window, 0.0, -d, 1, phase, m) }
                            };
                            send(0.0, 1, 0);
                            send(0.0, 2, 0);
                            for _ in 0..count {
                                send(px as f64, 3, 0);
                            }
                            if hold {
                                println!("trackpad: posted, held");
                            } else {
                                send(0.0, 5, 0);
                            }
                            let mut v = first as f64;
                            for k in 0..momentum {
                                send(v.round(), 0, if k == 0 { 2 } else { 3 });
                                v *= 0.9;
                            }
                            if momentum > 0 {
                                send(0.0, 0, 5);
                            }
                            if !hold {
                                println!("trackpad: posted");
                            }
                        },
                        None => println!("trackpad: this engine has no engine_debug_post_scroll"),
                    },
                    Step::Pinch(scale, count, hold) => match e.optional.engine_debug_post_magnify {
                        Some(post) => unsafe {
                            // As the trackpad gives it: began, `count` events each scaling by the same factor, ended; at
                            // the window's centre or at --pinch-at.
                            let (cx, cy) = args.pinch_at.unwrap_or((win_w as f64 / 2.0, win_h as f64 / 2.0));
                            let each = (scale as f64).powf(1.0 / count as f64) - 1.0;
                            post(window, 0.0, cx, cy, 2);
                            for _ in 0..count {
                                post(window, each, cx, cy, 3);
                            }
                            if !hold {
                                post(window, 0.0, cx, cy, 5);
                            }
                            println!("pinch: posted");
                        },
                        None => println!("pinch: this engine has no engine_debug_post_magnify"),
                    },
                    Step::Type(text) => {
                        for c in text.chars() {
                            let mods = if c.is_ascii_uppercase() { keys::MOD_SHIFT } else { 0 };
                            if inspector.scripted_key(&mut host, key_of_char(c), mods, Some(c)) {
                                continue;
                            }
                            match view_pages.as_mut().filter(|v| v.focused().is_some()) {
                                Some(v) => view_page_key(v, &mut host, key_of_char(c), mods, Some(c)),
                                None => scripted_key(&mut world, &mut scripts, &mut view, &mut host, key_of_char(c), mods, Some(c)),
                            }
                        }
                    }
                    Step::Viewport(w, h) => viewport = Some((w, h)),
                    Step::Wait(ms) => wait_until = Instant::now() + Duration::from_secs_f64(ms / 1000.0),
                    #[cfg(target_os = "macos")]
                    Step::Window(w, h) => {
                        // Queue the same native size change as BrowserWindow.
                        // The Windows title lookup has no Cocoa implementation.
                        if w <= 0 || h <= 0 {
                            return Err("resize-window: expected positive dimensions".into());
                        }
                        let set = engine::symbol(b"window_set_size\0").ok_or("resize-window: engine lacks window_set_size")?;
                        type SetSize = unsafe extern "C" fn(i32, i32, i32);
                        // SAFETY: the live engine window on its main thread.
                        unsafe { std::mem::transmute::<*mut std::ffi::c_void, SetSize>(set)(window, w, h) };
                    }
                    #[cfg(not(target_os = "macos"))]
                    Step::Window(w, h) => match sys::find_window(&title) {
                        // From another thread, as the system resizes it: handled while the events are polled.
                        Some(window) => drop(std::thread::spawn(move || sys::set_client_size(window, w, h))),
                        None => println!("resize-window: the window is not found"),
                    },
                }
            }
        }
        times.steps += ms_since(steps_started, Instant::now());
        lilyframe_host::blackbox::complete(lilyframe_host::blackbox::host(), c"steps", ms_since(steps_started, Instant::now()));
        if args.self_test {
            self_test(&mut test, &view, &title, view.frames);
        }
        if let Some(url) = scripts.as_mut().and_then(|s| s.take_navigation()) {
            let root = scripts.as_ref().and_then(|s| s.site_root());
            navigate(&url, root.as_deref(), || {
                if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                    s.page_left(w, &mut view, Instant::now() + lilyframe_host::electron::LAST_EVENTS);
                }
            });
        }
        // Another window of the app the page opened on a gesture (window.open of a page of its site): another FrogLight.
        let windows = scripts.as_mut().map(|s| s.take_windows()).unwrap_or_default();
        if !windows.is_empty() {
            let root = scripts.as_ref().and_then(|s| s.site_root());
            for url in windows {
                open_window(&url, root.as_deref());
            }
        }
        // Another window the page opened on a gesture (window.open, a link with a target): a web or mail address, to the
        // system's browser or mail client (lilyframe-host's external::open checks it again).
        for url in scripts.as_mut().map(|s| s.take_opened()).unwrap_or_default() {
            // A browser embedding this window can handle gesture-approved links itself.
            // Fail closed if its private socket has gone away. No page-controlled path.
            #[cfg(unix)]
            if let Some(socket) = std::env::var_os("FROGLIGHT_OPEN_SOCKET") {
                if lilyframe_host::external::allowed(&url).is_some()
                    && url.split_once(':').is_some_and(|(s, _)| s.eq_ignore_ascii_case("https") || s.eq_ignore_ascii_case("http"))
                {
                    if let Err(e) = std::os::unix::net::UnixDatagram::unbound().and_then(|sender| {
                        sender.set_nonblocking(true)?;
                        sender.send_to(url.as_bytes(), socket)
                    }) {
                        eprintln!("open: browser unavailable: {e}");
                    }
                }
                continue;
            }
            if let Err(e) = lilyframe_host::external::open(&url) {
                eprintln!("open: {e}");
            }
        }
        // The next frame asked for: the page's clock set, the page told.
        #[cfg(target_os = "macos")]
        if let Some(g) = giver.as_mut().filter(|g| g.asked.is_none())
            && let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut())
        {
            let still = view.frames >= 3 && !s.awaits(w as &mut dyn lilyframe_host::scripts::JsWorld) && host.images.pending_count() == 0;
            if g.loaded(still) {
                let Some((asked, clock)) = g.next(view.motion_now()) else {
                    eprintln!(
                        "frames given: {} drawn, {} the same as the one before; waited {:.0} ms to be asked, {:.0} ms for pictures, {:.0} ms for a surface; scripts {:.0} ms, layout {:.0} ms, paint {:.0} ms; {} things covered by others not painted",
                        g.given, g.same, g.waited[0], g.waited[1], g.waited[2], film[0], film[1], film[2], film_covered
                    );
                    cpuprof::report();
                    break;
                };
                view.lead_clock(clock);
                let since = Instant::now();
                s.lead(w, &mut view);
                if !std::mem::replace(&mut asks_page, true) {
                    let _ = lilyframe_host::scripts::JsWorld::eval(w, give_frames::ASKS, "froglight:give-frames");
                }
                s.call_function(w, &mut view, "__froglight_frame", &g.told(&asked));
                film[0] += ms_since(since, Instant::now());
            }
        }
        list.clear();
        let frame_started = Instant::now();
        host.scripts_draw();
        // The inspector's window: what its FrogLight said handed to its UI, what the UI asks sent there; and when that
        // FrogLight closed the link (it docked the inspector again, closed it or ended), this window closes.
        if let Some(r) = remote_ui.as_mut() {
            if r.closed() {
                println!("inspector window: the inspected window let go of it");
                break;
            }
            if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                r.pump(&mut |name, arg| Some(s.call_function(w, &mut view, name, arg)));
            }
            if r.take_restart() {
                reload_to = args.site.clone().map(|site| (site, args.page.clone()));
            }
        }
        // The system's theme changed: the page restyled for its prefers-color-scheme queries, its scripts told.
        if let Some(dark) = theme.changed() {
            of_page!(view.set_color_scheme(dark));
            if let Some(v) = view_pages.as_mut() {
                v.color_scheme(dark);
            }
            if let Some(w) = electron_window.as_mut() {
                w.theme(dark);
            }
            if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                of_page!(s.color_scheme(w, &mut view, dark));
            }
        }
        if theme.motion_changed() {
            settle = 3;
        }
        // The CSS animations' and transitions' events of the last frame, to the page's scripts (kept until they start;
        // dropped without any).
        // (Not when the page failed in this turn: what was kept to compile it again is let go first, at the loop's start.)
        if view.failure_untold() {
            continue;
        }
        let turn = of_page!({
        if world.is_none() {
            view.take_css_events();
            view.take_form_inputs();
            view.take_field_inputs();
        }
        // (Its first frame not drawn, nobody seeing it yet, and a window shows it now: drawn before its scripts start.)
        #[cfg(any(target_os = "macos", windows))]
        let drawn_first = scripts.is_none() && view.frames >= 1 && {
            let coming = electron_start.as_ref().is_some_and(|s| s.in_window);
            view_out.as_mut().is_some_and(|vo| vo.drawn_first(coming))
        };
        #[cfg(not(any(target_os = "macos", windows)))]
        let drawn_first = false;
        if let Some(w) = world.as_mut() {
            // (Its iframes' scripts start after the page's own, and have their turn before it is drawn.)
            if scripts.is_none() && lilyframe_host::scripts::JsWorld::runs_host_scripts(&*w) {
                view.frames_follow_scripts();
            }
            match scripts.as_mut() {
                Some(s) => {
                    let events = view.take_css_events();
                    s.css_events(w, &mut view, &events);
                    for (n, value) in view.take_field_inputs() {
                        if !lilyframe_host::scripts::JsWorld::runs_host_scripts(&*w) {
                            s.text_field_input(w, &mut view, n, &value);
                        }
                    }
                    // The values the user gave controls in the view (a date input's): input and change events.
                    for (n, value) in view.take_form_inputs() {
                        s.form_input(w, &mut view, n, &value);
                    }
                    let size = (bounds.w as f64, bounds.h as f64);
                    if script_viewport != Some(size) {
                        if script_viewport.is_some() {
                            s.viewport(w, &mut view, size.0, size.1);
                        }
                        script_viewport = Some(size);
                    }
                    #[cfg(any(target_os = "macos", windows))]
                    let held = view_out
                        .as_mut()
                        .filter(|vo| holds_scroll && (held_worth.it() || tall.held.is_some()) && lilyframe_host::held::scrolling() && vo.showing().is_some() && view_pages.as_ref().is_none_or(|v| v.is_empty()) && !inspector.attends())
                        .and_then(|vo| view.scroll_going_on().map(|scroll| (vo, scroll)));
                    #[cfg(any(target_os = "macos", windows))]
                    if let Some((vo, scroll)) = held {
                        let step = vo.step();
                        let mut page = held_page::HeldPage::new(e, window, &mut host, &mut renderer, vo, scroll, (fb_w, fb_h), scale);
                        let moved_by_window = tall.shown_at.is_some();
                        if moved_by_window {
                            page.moved_by_window(&mut tall);
                        }
                        let asker = lilyframe_host::scripts::JsWorld::asker(&*w);
                        let turn = Instant::now();
                        lilyframe_host::held::with_keeper(&mut page, asker, step, || {
                            s.frame(w, &mut view);
                            // (What they changed laid out here too: on a long page as long as a script, the picture
                            // scrolled meanwhile; the frame below finds it done.)
                            view.reflow();
                        });
                        page.trace();
                        held_worth.took(turn.elapsed().saturating_sub(page.made.map_or(Duration::ZERO, |(_, took)| took)));
                        if page.drawn > 0 && !moved_by_window {
                            // (The frame that ends this turn is drawn where the last of those was.)
                            let mut went = page.scroll;
                            let base = view.lead_scroll(&mut went);
                            led = Some((went, base));
                            shown = None;
                        }
                    } else {
                        let turn = Instant::now();
                        s.frame(w, &mut view);
                        held_worth.took(turn.elapsed());
                    }
                    #[cfg(not(any(target_os = "macos", windows)))]
                    s.frame(w, &mut view);
                    if let Some(ew) = electron_window.as_mut() {
                        ew.page_started(!s.reads_page() && !view.frames_coming());
                    }
                }
                None if view.frames >= 1 && !drawn_first => {
                    // An Electron window's preload (its main process's runtime and the app's own) runs before the page's
                    // scripts, the page's DOM there.
                    let preload = electron_window.as_ref().and_then(|_| lilyframe_host::electron::preload());
                    // The inspector open with the page (--inspect): its network recorder goes first, so that the requests
                    // of the page's loading are seen too (inspect_panels.rs); opened later, it records from then on.
                    let preload = match (args.inspect || args.inspect_port.is_some(), preload) {
                        (false, preload) => preload.map(|p| ("unbound-electron-preload.js", p)),
                        (true, None) => Some((inspector::PANELS_FILE, inspector::panels().to_string())),
                        (true, Some(p)) => Some((
                            "unbound-electron-preload.js",
                            format!("try {{\n{}\n}} catch (e) {{ console.error('inspector: ' + e); }}\n{p}", inspector::panels()),
                        )),
                    };
                    view.opens_pages = true;
                    let s = lilyframe_host::scripts::Scripts::start_with_preload(
                        w,
                        &mut view,
                        dom.as_ref().unwrap(),
                        &bytecode,
                        (bounds.w as f64, bounds.h as f64),
                        live.take(),
                        "",
                        grants.clone(),
                        preload.as_ref().map(|(name, p)| (*name, p.as_str())),
                    );
                    if let Some(ew) = electron_window.as_mut() {
                        ew.page_started(!s.reads_page() && !view.frames_coming());
                    }
                    w.set_budget(lilyframe_host::scripts::ENTRY_MS);
                    println!("scripts: started ({} of {} scripts' bytecode given)", s.bytecode_given, bytecode.len());
                    trace("scripts started");
                    // The DOM's JSON and the bytecode are in the JS world now: given back.
                    (dom, bytecode) = (None, Vec::new());
                    let mut s = s;
                    if let Some(name) = &args.eval {
                        s.call_function(w, &mut view, name, "");
                    }
                    scripts = Some(s);
                    scripts_started_at = Some(Instant::now());
                }
                None => {}
            }
        } else if inspector.holds_site() {
            // (A page without scripts the inspector changes: compiled again from the site it opened.)
            inspector.recompile(&mut view);
        } else if let Some(r) = reopen.as_mut() {
            r.frame(&mut view);
        }
        });
        if turn.is_none() {
            continue;
        }
        // The pictures its scripts ask for ahead (`img.decode()`): decoded by the store that draws them, the scripts told when they
        // are there.
        view.settles_pictures = true;
        // (To be measured beside the other way: FROGLIGHT_FILM_TEXT=still.)
        if giving && view.film.is_none() && std::env::var_os("FROGLIGHT_FILM_TEXT").is_none_or(|v| v != "still") {
            view.film = Some(Instant::now());
        }
        for (name, address) in view.take_wanted_pictures() {
            host.images.want(address.clone());
            wanted_names.push((address, name));
        }
        if !wanted_names.is_empty() {
            let mut told = Vec::new();
            for (address, there) in host.images.wanted_came() {
                wanted_names.retain(|(of, name)| {
                    if *of == address {
                        told.push((name.clone(), there));
                    }
                    *of != address
                });
            }
            if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut())
                && !told.is_empty()
                && of_page!(s.pictures_decoded(w, &mut view, &told)).is_none()
            {
                continue;
            }
            settle = settle.max(1);
        }
        // The frame asked for waits for the promise the page gave for it, its pictures told of above: none is asked for before, or
        // the page would put the next one's picture in place of one it still waits for.
        #[cfg(target_os = "macos")]
        if let Some(g) = giver.as_mut().filter(|g| g.asked.is_some())
            && let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut())
        {
            let ended = lilyframe_host::images::decodes_ended();
            let says = s.call_function(w, &mut view, "__froglight_frame_waits", "");
            if !g.page_is_ready(&says) {
                let since = Instant::now();
                // (Nothing on its way that takes a time of its own: what the page waits for is time itself, which stands still.)
                let coming = !wanted_names.is_empty() || host.images.pending_count() > 0 || s.awaits(w as &mut dyn lilyframe_host::scripts::JsWorld);
                if coming || !s.hasten(w, &mut view) {
                    lilyframe_host::images::wait_decoded(ended, Duration::from_millis(2));
                }
                g.waited[1] += ms_since(since, Instant::now());
                continue;
            }
        }
        // Scrolled by its window, or not its window's to move: drawn where the fingers are by now, its scripts having taken their
        // time, or it would be seen to step back.
        #[cfg(any(target_os = "macos", windows))]
        {
            view.moved_by_window = leads && lilyframe_host::held::scrolling();
            heard_ahead = None;
            if (behind_window || tall.shown_at.is_some()) && led.is_none() && lilyframe_host::held::scrolling()
                && let Some(vo) = view_out.as_ref()
                && let Some(mut went) = view.scroll_going_on()
            {
                let (waiting, times): (Vec<_>, Vec<u64>) = vo.input_waiting().into_iter().unzip();
                went.take(&waiting);
                heard_ahead = went.taken().checked_sub(1).and_then(|last| times.get(last)).copied();
                if heard_ahead.is_some() {
                    let base = view.lead_scroll(&mut went);
                    led = Some((went, base));
                    shown = None;
                }
            }
        }
        // A page compiled again (its scripts added, re-pointed or removed an iframe): the web views follow it.
        if let Some(frames) = follow.as_mut().and_then(|f| f.frames(&view, &mut host.webviews)) {
            host.set_frames(frames);
        }
        // The magnification as it is now (a pinch handled since the scale was set above).
        host.set_scale(scale * view.pinch_raster_scale());
        // The snapshot, the page, the views' pages and the inspector each drawn in this frame: none gives back the others'
        // faces (each view's are kept under its name, host.rs FontReporter); the views not drawn any more, forgotten.
        {
            use host::FontReporter as R;
            let mut drawn = vec![R::Page];
            if splash.is_some() {
                drawn.push(R::Snapshot);
            }
            if view_pages.as_ref().is_some_and(|v| !v.is_empty()) {
                drawn.push(R::ViewPages);
            }
            if inspector.is_open() {
                drawn.push(R::Inspector);
            }
            host.font_reporters_drawn(&drawn);
        }
        // A menu the page set from another thread, put in place on this one (macOS: AppKit's menus are the main thread's).
        lilyframe_host::desktop::apply_pending_menu();
        // FROGLIGHT_TRACE_MENU=1: the menu bar as the system has it, printed each time it changes (checked twice a second).
        if trace_menu && menu_checked.elapsed() >= Duration::from_millis(500) {
            menu_checked = Instant::now();
            let outline = lilyframe_host::desktop::menu_outline();
            if outline != menu_printed {
                println!("menu bar:\n{outline}");
                menu_printed = outline;
            }
        }
        // The screen the window is on, every window's (screen.rs): the page's at its zoom, its views' pages' unzoomed.
        // (A page host's window is never shown: asked as seldom as its place, `electron::PLACE_EVERY`. So is any window's but on
        // Windows, where the answer follows the window: elsewhere it is the first screen's, and macOS asks its window server for
        // it, which this thread waited for at each picture.)
        if args.view_out.is_none() && cfg!(windows) || screen_asked.is_none_or(|t| t.elapsed() >= electron::PLACE_EVERY) {
            (screen_asked, on_screen) = (Some(Instant::now()), screen::Screen::of(e, window));
        }
        let screen_changed = screen::give(&mut view, on_screen, pixels_per_unit, scale);
        if let (Some(v), Some(s)) = (view_pages.as_mut(), on_screen) {
            v.set_screen(s.css(pixels_per_unit, pixels_per_unit));
        }
        // An app's title bar and the window's: regions, buttons' states, title.
        let told = app_chrome.sync(e, window, &mut view, scale);
        if let Some(asked) = lilyframe_host::app_window::inspector_asked() {
            use lilyframe_host::app_window::InspectorAsked::{On, Toggle};
            inspector.command(&match asked {
                Toggle => "{\"op\":\"toggleDevTools\"}".to_owned(),
                On(selector) => format!("{{\"op\":\"openDevTools\",\"select\":{}}}", lilyframe_host::json::quote(&selector)),
            });
            settle = settle.max(1);
        }
        if app_chrome.does_what_is_asked(e, window) {
            if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                s.asked_to_go(w, &mut view, true);
                s.page_left(w, &mut view, Instant::now() + lilyframe_host::electron::LAST_EVENTS);
            }
            break;
        }
        if (told || screen_changed)
            && let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut())
            && of_page!(s.window_changed(w, &mut view)).is_none()
        {
            continue;
        }
        let view_started = Instant::now();
        times.scripts += ms_since(frame_started, view_started);
        lilyframe_host::blackbox::complete(lilyframe_host::blackbox::host(), c"scripts", ms_since(frame_started, view_started));
        // The WebContentsViews' pages' turn: their scripts, what their main process asked of them.
        if let Some(v) = view_pages.as_mut() {
            v.before_frame(&mut host);
        }
        if blind {
            last_frame = Instant::now();
            skipped += 1;
            frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, None);
            continue;
        }
        // (A frame of the host's begins: the raster images' textures drawn in it are kept, N5.)
        host.begin_frame();
        // (The inspector open: each item drawn says which element drew it.)
        list.track_owners = inspector.is_open() || inspector.serves_agents();
        // Device mode: the stage under the page, the page at the device's place, its text rasterized at its scale.
        let device_scale = inspector.begin_page(&mut list);
        if device_scale != 1.0 {
            host.set_scale(scale * device_scale);
        }
        #[cfg(any(target_os = "android", target_os = "ios"))]
        android::begin_page(&mut list);
        host.font_reporter = host::FontReporter::Page;
        #[cfg(target_os = "macos")]
        let mut ended = lilyframe_host::images::decodes_ended();
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let Some(mut page_drawn) = of_page!(view.frame(&mut host, &mut list, bounds, scale * device_scale)) else { continue };
        // A frame given to who asked for it: every picture it shows is there before it is drawn.
        #[cfg(target_os = "macos")]
        if let Some(g) = giver.as_mut().filter(|g| g.asked.is_some()) {
            film[0] += ms_since(frame_started, view_started);
            film[1] += ms_since(view_started, Instant::now());
            let since = Instant::now();
            while page_drawn.is_ok() && host.images.pending_drawn() > 0 && since.elapsed() < Duration::from_secs(20) {
                lilyframe_host::images::wait_decoded(ended, Duration::from_millis(50));
                ended = lilyframe_host::images::decodes_ended();
                list.clear();
                host.begin_frame();
                let Some(again) = of_page!(view.frame(&mut host, &mut list, bounds, scale * device_scale)) else { break };
                page_drawn = again;
            }
            g.waited[1] += ms_since(since, Instant::now());
            if host.images.pending_drawn() > 0 {
                g.failed("a picture of the page did not come");
            }
        }
        #[cfg(target_os = "android")]
        android::sync_text_input(&view, &mut text_input_active, events.iter().any(|e| matches!(e, Event::Button(0, 1, _))));
        #[cfg(any(target_os = "android", target_os = "ios"))]
        android::end_page(&mut list);
        inspector.end_page(&mut list);
        if device_scale != 1.0 {
            host.set_scale(scale * view.pinch_raster_scale());
        }
        if let Err(err) = page_drawn {
            if first_error.is_none() {
                eprintln!("froglight: {err}");
                first_error = Some(err.0.clone());
            }
            // A capture of a page the core refuses would wait for it forever.
            if capture.is_some() {
                unsafe { (e.window_destroy)(window) };
                drop(application);
                std::process::exit(4);
            }
        }
        times.view += ms_since(view_started, Instant::now());
        lilyframe_host::blackbox::complete(lilyframe_host::blackbox::host(), c"view (style, layout, display list)", ms_since(view_started, Instant::now()));
        // A frame that worked (its scripts and its view BUSY_FRAME_MS or more: an app starting, a page loading) puts the
        // trim back: it waits for two seconds without one, not only without input or animation. Before, it came two
        // seconds after the window's start whatever the scripts did, two full collections of the JS heap (118 ms) in
        // the middle of VsCompiled's start. A frame of little work (a clock's, a caret's) does not put it back.
        if ms_since(frame_started, Instant::now()) >= BUSY_FRAME_MS {
            quiet_since = Instant::now();
            moving_rest.worked(quiet_since);
        }
        let nodes = view.page.nodes.len();
        if nodes != structure.0 {
            structure = (nodes, Instant::now());
        }
        if nodes > grown.0 {
            grown = (nodes, Instant::now());
        }
        // The start-up snapshot drawn in place of the page until the page has settled, the window is resized, a key or
        // a press comes, or 20 s have gone.
        let mut snapshot_done = None;
        let still = splash.is_some()
            && match (scripts.as_ref(), world.as_mut()) {
                (Some(s), Some(w)) => stillness.look(nodes, s.records(), s.awaits(w as &mut dyn lilyframe_host::scripts::JsWorld), snapshot::shows(&list, bounds), Instant::now()),
                _ => false,
            };
        if let Some(sp) = splash.as_mut() {
            let first = *splash_bounds.get_or_insert((bounds.w, bounds.h));
            // (snapshot::caught_up: the page as complete as the snapshot and no longer growing; or at rest as it is.)
            let complete = scripts.is_some() && (still || snapshot::caught_up(nodes, sp.page.nodes.len(), grown.1.elapsed()));
            let resized = first != (bounds.w, bounds.h);
            if complete || resized || started.elapsed() >= Duration::from_secs(20) {
                snapshot_done = Some((sp.page.nodes.len(), resized));
            } else {
                list.clear();
                host.begin_frame();
                host.font_reporter = host::FontReporter::Snapshot;
                if view.frames == 1 { trace("start-up snapshot drawing"); }
                let _ = sp.frame(&mut host, &mut list, bounds, scale);
                if view.frames == 1 { trace("start-up snapshot laid out"); }
            }
        }
        // The WebContentsViews' pages over the window's, each at its view's bounds (in the window's points: a window's
        // page zoomed is not followed by them, docs/electron-compat.md).
        // (With none left too: the last one's going away is settled by the frames that follow it, and the loop drew them
        // for ever, a whole core for a window whose page had closed.)
        if let Some(v) = view_pages.as_mut() {
            if !v.is_empty() {
                host.font_reporter = host::FontReporter::ViewPages;
            }
            v.set_size((fb_w as f32 * zoom / scale, fb_h as f32 * zoom / scale));
            v.frame(&mut host, &mut list, scale / zoom);
        }
        // The pages of the web where the page's logic, which has just had its turn, says they stand.
        if let Some(s) = sites.as_mut() {
            s.window(scale, unsafe { (e.window_is_focused)(window) } != 0, lilyframe_host::platform_dark(), 1.0 / screen_step(e, window).as_secs_f32());
            if s.took_keys() {
                view.blur_for_script();
            }
            if s.asked(&mut host) {
                // (The key by its letter: at the place of a US keyboard's A, an AZERTY one has its Q.)
                scripted_key(&mut world, &mut scripts, &mut view, &mut host, keys::A, keys::MOD_SUPER, None);
                settle = settle.max(1);
            }
            s.draw(&mut host, &mut list);
        }
        // The inspector: its UI's requests answered against the page just drawn, the overlay over it, its UI beside it.
        if !inspector.attends() {
            watch = None;
        } else {
            let (_, footprint) = sys::memory();
            if watch.is_none() && window_stats.is_none() && !trace_times {
                // (Nobody counted them from zero until now: all the time since the page's start is not its first frame's.)
                times = FrameTimes::default();
            }
            let told = watch.get_or_insert_with(performance::Watch::new).told(Instant::now(), || performance::Held {
                images: host.images.texture_bytes,
                layers: renderer.target_stats().1,
                script: world.as_mut().and_then(|w| w.heap_used()),
            });
            let info = inspector::HostInfo {
                host: "FrogLight".into(),
                title: view.document_title.clone().unwrap_or_default(),
                url: args.site.as_ref().map_or_else(|| bundle.to_string(), |s| format!("{s}/{}", args.page)),
                frame_ms: frame_started.elapsed().as_secs_f64() * 1000.0,
                fps: 0.0,
                memory_mb: footprint as f64 / 1048576.0,
                performance: Some(told),
            };
            let page_scripts = match (scripts.as_mut(), world.as_mut()) {
                (Some(s), Some(w)) => Some((s, w as &mut dyn lilyframe_host::scripts::JsWorld)),
                _ => None,
            };
            let site = args.site.as_deref().filter(|_| !view.has_failed()).map(|s| (s, args.page.as_str()));
            let page = inspector::Inspected { view: &mut view, scripts: page_scripts, site, info };
            host.font_reporter = host::FontReporter::Inspector;
            inspector.frame(&mut host, &mut list, page, scale);
            host.font_reporter = host::FontReporter::Page;
        }
        if let Some((of, resized)) = snapshot_done {
            println!(
                "froglight: start-up snapshot shown until {:.2} s (the page at {nodes} of its {of} nodes{})",
                started.elapsed().as_secs_f64(),
                if resized { ", window resized" } else { "" }
            );
            splash = None;
        }
        // The first snapshot of this page in a window of this size, once its scripts have settled it and nothing in it
        // moves (compiling the page holds an animation up; the window's close takes it otherwise, and again).
        if !snapshot_saved
            && !view.animating()
            && splash.is_none()
            && let Some(p) = snapshot_path.as_ref()
            && scripts_started_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(3))
            && structure.1.elapsed() >= Duration::from_secs(2)
        {
            snapshot_saved = true;
            if !p.exists()
                && let Some(l) = scripts.as_mut().and_then(|s| s.live.as_mut())
            {
                match snapshot::save(l, p) {
                    Ok((bytes, ms)) => println!("froglight: start-up snapshot taken ({} KB in {ms:.0} ms)", bytes / 1024),
                    Err(err) => eprintln!("froglight: start-up snapshot not taken: {err}"),
                }
            }
        }
        // Magnified by a pinch: the list is drawn that much larger, as a browser's pinch-zoom (View::frame laid it out
        // for that: the part shown at the window's corner, text made for the pixels it covers, the bars at their size).
        let draw_scale = scale * view.pinch_scale().0;
        #[cfg(windows)]
        {
            let active = unsafe { (e.window_is_focused)(window) != 0 };
            let maximized = win_polish::is_window_maximized(main_hwnd);
            let titled = view.app_window.as_ref().is_some_and(|a| a.controls.is_some());
            win_polish::apply_frame(
                main_hwnd,
                win_polish::FrameChromeState {
                    active,
                    maximized,
                    titled,
                    fb_w,
                    fb_h,
                    scale,
                    border: view.window_border,
                },
            );
            let logical_w = fb_w as f32 / draw_scale.max(0.01);
            let logical_h = fb_h as f32 / draw_scale.max(0.01);
            win_polish::draw_fallback_border(&mut list, logical_w, logical_h, draw_scale, view.window_border, active, maximized);
        }
        let frame_ms = frame_started.elapsed().as_secs_f64() * 1000.0;
        if view.frames <= 2 || view.frames == 10 {
            trace(&format!("frame {} laid out", view.frames));
        }
        // A frame that comes out as the picture already on screen is not drawn again, whatever asked for it: the
        // heartbeat, a page's timer that changed nothing, the frames that settle a change. Drawing it would cost the GPU
        // and, on Metal, a drawable: VS Code's window at rest, woken four times a second by timers that change nothing,
        // presented each time, so the layer kept two or three drawables (19.6 MB each at 2880x1704), and the engine's
        // at-rest release of its spares (a second without a frame) never came. Its textures are made anew for new
        // pixels, or counted when one is written over (`EngineHost::rewrites`), so the same list over the same textures is
        // the same picture. What is captured, benched or tested still draws every frame.
        let picture = picture_key(&list, fb_w, fb_h, draw_scale) ^ host.rewrites.wrapping_add(host.images.on_boards).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        // Hidden: laid out for its scripts, not drawn (but for a change --watch brought up, until it is reported).
        if (hidden_window || unseen) && hot.is_none() {
            #[cfg(any(target_os = "macos", windows))]
            if let Some(vo) = view_out.as_mut() {
                vo.withhold();
            }
            last_frame = Instant::now();
            skipped += 1;
            frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, None);
            continue;
        }
        let drawn_anyway = capture.is_some()
            // (Each frame asked for is answered, one that is the same too: give_frames.rs.)
            || giving
            || bench.is_some()
            || args.self_test
            || args.redraw_always
            || pending_shot.is_some()
            || args.capture_steps.is_some()
            // (A change --watch brought up: its frames counted to its report, its capture drawn.)
            || hot.is_some();
        // A packaged native Froglet app can start with nothing but its templates. Its script
        // needs this layout for box queries, not a clear and a swap of an empty drawable.
        // Take the next turn immediately, retaining the normal event pump (in particular
        // queued title-bar changes), viewport calculation and script startup order.
        if view.frames == 1 && list.items.is_empty() && first_error.is_none()
            && application.is_some() && args.app && froglet_page && scripts.is_none()
            && world.as_ref().is_some_and(|w| !w.froglet_on_fletvm())
            && !drawn_anyway && frame_shots.is_none() && tester.is_none()
            && args.frames_out.is_none() && args.view_out.is_none() && adopted.is_none()
            && !args.inspect && args.inspect_port.is_none() && !args.inspector_window
            && std::env::var_os("FROGLIGHT_SERIAL_START").is_none()
        {
            settle = settle.max(1);
            skipped += 1;
            last_frame = Instant::now();
            frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, None);
            continue;
        }
        // FROGLIGHT_DUMP_LIST=<file>: when `<file>.ask` is there, this frame's draw list written to `<file>` (to see what
        // draws what is on screen, in a page that is live).
        if let Some(file) = &dump_list {
            let ask = file.with_extension("ask");
            if ask.exists() {
                let _ = std::fs::write(file, list_text(&list, view.frames, shown == Some(picture)));
                let _ = std::fs::remove_file(ask);
            }
        }
        // (A page host's, scrolled: its next picture is one its window can move, the first at rest one of the view's size.)
        #[cfg(any(target_os = "macos", windows))]
        let is_tall = leads && lilyframe_host::held::scrolling() && !inspector.attends() && view_pages.as_ref().is_none_or(|v| v.is_empty());
        #[cfg(any(target_os = "macos", windows))]
        let as_shown = is_tall == was_tall;
        #[cfg(not(any(target_os = "macos", windows)))]
        let as_shown = true;
        if target.is_none() && !drawn_anyway && shown == Some(picture) && as_shown {
            undrawn = false;
            last_frame = Instant::now();
            skipped += 1;
            unchanged_frames += 1;
            frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, None);
            if !heartbeat_only && std::env::var_os("FROGLIGHT_TRACE_FRAMES").is_some() {
                eprintln!("frame {}: the picture on screen, not drawn again", view.frames);
            }
            // (The picture it would have shown is on screen: what waits for a frame drawn, ready-to-show, has it.)
            if let Some(w) = electron_window.as_mut() {
                w.frame_drawn(e, window);
            }
            // (Animating, and yet the picture on screen: a text selection held still, a transition of nothing drawn. No
            // present paced the loop then: it went round again at once, about a thousand frames a second for as long as
            // the button stayed down on scalpel's text, "waited 0.0" each. It waits for input or what is due, a frame's
            // time at most. Likewise when the view is still due after its frame, which should have cleared that.)
            // (So is what a view's page drawn here asks for: an animation of nothing seen, in one, had the loop go round four
            // thousand times a second. One of its timers due already waits four milliseconds at most, a browser's shortest.)
            let overdue = view.wake_at().is_some_and(|t| t <= Instant::now());
            if view.animating() || overdue || view_pages.as_ref().is_some_and(|v| switches::on(switches::PACE) && v.wants_frame(Instant::now())) {
                let views_wake = view_pages.as_ref().and_then(|v| v.wake_at()).map(|t| t.max(Instant::now() + Duration::from_millis(4)));
                let script_wake = scripts.as_ref().and_then(|s| s.next_wake());
                let wake = [view.wake_at().filter(|_| !overdue), script_wake, step_wake, views_wake, out_retry, inspector.wake_at()].into_iter().flatten().min();
                let now = Instant::now();
                let until = frame_step.saturating_sub(now.duration_since(frame_started));
                let until = wake.map_or(until, |t| until.min(t.saturating_duration_since(now)));
                // (Less than a millisecond is waited for too where the system's wait takes less, not gone round for: a page with
                // an animation frame due on the beat went round up to 460 times a second for what was left before it.)
                let least = if cfg!(windows) { Duration::from_millis(1) } else { Duration::from_micros(50) };
                if until >= least {
                    wait_for_input_for(e, until);
                    times.waited += ms_since(now, Instant::now());
                }
            }
            continue;
        }
        // No room for it on the screen: drawing would wait for some, the scripts and the input too. The page goes on, its
        // next beat makes a picture again, and there is one drawn as soon as there is room.
        if may_wait && target.is_none() && !drawn_anyway && splash.is_none() && !screen_room.free_within(Duration::from_millis(1))
            && slow_presents.since_last(Instant::now()) < SlowPresents::GAP
        {
            undrawn = true;
            owed = Some(next_beat(scripts.as_ref(), frame_begun, frame_step));
            last_frame = Instant::now();
            skipped += 1;
            frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, None);
            continue;
        }
        // FROGLIGHT_TRACE_CHANGES=1: what a presented frame changed of the last one's list (a page that repaints at rest).
        if trace_changes {
            if let Some(before) = &presented_list {
                eprintln!("frame {} changes: {}", view.frames, list_changes(before, &list));
            }
            presented_list = Some(list.clone());
        }
        // A page host: drawn into a surface its view's window shows, on the view's colour (none free, every one on screen
        // or on its way: drawn when one is given back).
        #[cfg(any(target_os = "macos", windows))]
        // (The things of the page given apart have their sheet under it, in the same surface.)
        let rows = fb_h + if view_out.is_some() { renderer.plan_sheet(&list, fb_w, fb_h, draw_scale) } else { 0 };
        #[cfg(not(any(target_os = "macos", windows)))]
        let rows = fb_h;
        #[cfg(any(target_os = "macos", windows))]
        let mut moving = None;
        #[cfg(any(target_os = "macos", windows))]
        {
            was_tall = is_tall;
            if is_tall && rows == fb_h && (scripts.is_some() || world.is_none()) {
                // (Held before its scripts are asked anything: they may change it.)
                let down = view.goes_down();
                let (above, below) = tall::around(fb_h as f32 / draw_scale, down);
                match view.hold_picture(&mut host, above, below) {
                    None => tall.refused(view.why_not_held(), view.scroll_y()),
                    Some(picture) => {
                        // (A world that does not say where its page may refuse a wheel: the page is asked wherever a gesture
                        // begins, and moved by its window once it has let it scroll.)
                        let refusers = match (world.as_mut(), scripts.as_mut()) {
                            (Some(w), Some(s)) => s.wheel_refusers(w).unwrap_or(lilyframe_host::scripts::Refusers::Everywhere),
                            _ => lilyframe_host::scripts::Refusers::On(Vec::new()),
                        };
                        tall.ask(&mut view, &refusers, (fb_w, fb_h), draw_scale);
                        let behind = view_out.as_ref().and_then(|vo| vo.layout).map_or(0xFFFF_FFFF, |l| l.background);
                        let heard = heard_ahead.or(view_out.as_ref().map(|vo| vo.heard())).unwrap_or(0);
                        moving = tall.draw(&picture, down, (fb_w, fb_h), draw_scale, behind, heard, view.latched_to_window());
                        tall.held = Some(picture);
                    }
                }
                // (Drawn at its view's size again once the scroll is over.)
                let over = Instant::now() + Duration::from_millis(520);
                owed = Some(owed.map_or(over, |t| t.min(over)));
            }
            behind_window = is_tall && moving.is_none();
            let was_moved = tall.shown_at.is_some();
            if moving.is_none() {
                tall.over();
            }
            if behind_window && was_moved {
                // The window has moved the page past where this frame has it, and cannot move this one: it would be seen to jump
                // back. The next is drawn where the fingers are by then (`behind_window`).
                (owed, shown) = (Some(Instant::now()), None);
                last_frame = Instant::now();
                skipped += 1;
                frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, None);
                continue;
            }
        }
        #[cfg(any(target_os = "macos", windows))]
        let rows = moving.as_ref().map_or(rows, |m| m.height);
        #[cfg(any(target_os = "macos", windows))]
        let given: Option<u32> = None;
        #[cfg(target_os = "macos")]
        // (The page loads still: laid out, not drawn. Nor is the picture given last.)
        if giver.as_mut().is_some_and(|g| g.asked.is_none() || g.is_same(picture)) {
            last_frame = Instant::now();
            skipped += 1;
            frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, None);
            continue;
        }
        // (What no one can see is not painted: the card is what several films at once wait for.)
        #[cfg(target_os = "macos")]
        if giver.is_some() && !list.track_owners {
            film_covered += list.drop_covered(scale, (fb_w as f32, fb_h as f32), &|texture| host.images.is_of_a_board(texture));
        }
        #[cfg(target_os = "macos")]
        let given = match giver.as_mut() {
            Some(g) => match g.begin(fb_w, fb_h) {
                Ok(fbo) => Some(fbo),
                Err(why) => {
                    g.failed(&why);
                    return Err(format!("--give-frames: {why}"));
                }
            },
            None => given,
        };
        #[cfg(any(target_os = "macos", windows))]
        let (out_fbo, clear) = match view_out.as_mut() {
            None if given.is_some() => (given, 0xFFFF_FFFF),
            Some(vo) => match vo.begin(fb_w, rows) {
                Some(fbo) => (Some(fbo), view_out::premultiplied(vo.layout.map_or(0xFFFF_FFFF, |l| l.background))),
                None => {
                    last_frame = Instant::now();
                    skipped += 1;
                    frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, None);
                    continue;
                }
            },
            None => (None, if transparent { 0 } else { 0xFFFF_FFFF }),
        };
        // (Frames handed to another process, `--frames-out`: on a transparent background, as a CEF windowless browser
        // paints a page without one, which the app composites: OBS's browser source over its scene.)
        #[cfg(not(any(target_os = "macos", windows)))]
        let (out_fbo, clear): (Option<u32>, u32) = (None, if transparent { 0 } else { 0xFFFF_FFFF });
        unsafe {
            match out_fbo.or(target) {
                Some(fbo) => (e.engine_bind_render_target)(fbo, fb_w, rows),
                None => {
                    // The window's frame started: its swap chain follows the window's size (see the live resize).
                    (e.window_clear)(window);
                    (e.render_set_viewport)(window);
                }
            }
        }
        let draw_started = Instant::now();
        // (Read by its backdrops as it is on macOS alone.)
        renderer.output = out_fbo.filter(|_| cfg!(target_os = "macos"));
        #[cfg(any(target_os = "macos", windows))]
        if let Some(m) = moving.as_ref() {
            renderer.nothing_below = m.nothing_below;
            renderer.draw(e, &m.list, fb_w, m.height, draw_scale, clear);
        } else {
            renderer.sheet_in(out_fbo.unwrap_or(0));
            renderer.draw(e, &list, fb_w, fb_h, draw_scale, clear);
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        renderer.draw(e, &list, fb_w, fb_h, draw_scale, clear);
        renderer.output = None;
        #[cfg(target_os = "macos")]
        {
            list_scale = draw_scale;
        }
        // The frame whole in its surface, said to the window with the page's draggable regions (the view's points). (One
        // its window was not sent, gone meanwhile: not taken as shown, drawn again for the next.)
        #[cfg_attr(not(any(target_os = "macos", windows)), allow(unused_mut))]
        let mut out_sent = true;
        #[cfg(any(target_os = "macos", windows))]
        if out_fbo.is_some()
            && let Some(vo) = view_out.as_mut()
        {
            let z = view.zoom();
            let regions = view
                .app_regions()
                .iter()
                .map(|t| lilyframe_host::view_link::Region { x: t.rect.x * z, y: t.rect.y * z, w: t.rect.w * z, h: t.rect.h * z, kind: t.kind })
                .collect();
            vo.regions(regions);
            out_sent = match moving.take() {
                Some(m) => vo.end_moving(fb_h, draw_scale, &[], Some(m.moves)),
                None => vo.end(fb_h, draw_scale, renderer.apart()),
            };
            // (On its way to the graphics card, as a window's by its swap: the canvases' surfaces of the frames before are
            // free. Without it each canvas went on to six of them, then was read back.)
            host.frame_sent();
            // (Its first frame, before any of its scripts ran: what its next visit is shown at once. Not one whose texts wait
            // for their font, not seen or in another: the next visit has its fonts from this one, and keeps its own.)
            #[cfg(any(target_os = "macos", windows))]
            if let Some(picture) = first_picture.take()
                && out_sent
                && presented_frames == 0
                && lilyframe_host::late_fonts().is_none()
            {
                picture.keep(vo, z);
            }
            unsafe { (e.engine_bind_window_framebuffer)(window) };
        }
        #[cfg(target_os = "macos")]
        if let Some(g) = giver.as_mut() {
            if let Err(why) = g.end() {
                g.failed(&why);
                return Err(format!("--give-frames: {why}"));
            }
            host.frame_sent();
            // (The pictures of the frames before: a film shows each once, or for a few frames in a row.)
            host.release_undrawn_rasters(u64::MAX);
            let left = host.images.boards_left();
            resting.frame_sent(e, g.given, left);
            for texture in resting.textures_over() {
                // SAFETY: a texture made on a surface of the store's (boards.rs), which no frame under way draws from.
                unsafe { (e.texture_delete)(texture, window) };
            }
            unsafe { (e.engine_bind_window_framebuffer)(window) };
            film[2] += ms_since(draw_started, Instant::now());
        }
        times.draw += ms_since(draw_started, Instant::now());
        lilyframe_host::blackbox::complete(lilyframe_host::blackbox::host(), c"paint", ms_since(draw_started, Instant::now()));
        if let Some(b) = bench.as_mut()
            && b.started
        {
            b.paint.push(frame_started.elapsed().as_secs_f64() * 1000.0);
            b.peak_private_ws = b.peak_private_ws.max(sys::private_working_set());
            if let Some(previous) = b.last_start {
                b.between.push(frame_started.duration_since(previous).as_secs_f64() * 1000.0);
            }
            b.last_start = Some(frame_started);
            if b.paint.len() >= b.frames {
                println!("{}", b.report((fb_w, fb_h)));
                println!(
                    "  display list read {} times, paint order planned {} times ({:.2} ms in all) in {} frames",
                    view.paint_reads() - b.plans_at_start.0,
                    view.plans - b.plans_at_start.1,
                    view.plans_ms - b.plans_at_start.2,
                    b.paint.len()
                );
                println!("  engine faces loaded: {} ({} glyphs cached)", host.fonts.len(), host.glyphs.len() + host.offset_glyphs.len());
                unsafe { (e.window_destroy)(window) };
                drop(application);
                std::process::exit(0);
            }
        }
        if view.frames <= 2 || view.frames == 10 {
            trace(&format!("frame {} drawn ({} quads)", view.frames, list.items.len()));
        }
        last_frame = Instant::now();
        drawn_since_trim = trimmed.then_some(last_frame);
        drawn += 1;
        if args.stats && stats_at.elapsed() >= Duration::from_secs(1) {
            let (ws, private) = sys::memory();
            println!(
                "stats: {drawn} frames drawn, {skipped} skipped; animating {}; scrolled {:.1} of {:.1}; last frame {frame_ms:.2} ms, {} quads; working set {}, private {}",
                view.animating(),
                view.scroll_y(),
                view.max_scroll_y(),
                list.items.len(),
                sys::mb(ws),
                sys::mb(private)
            );
            (drawn, skipped) = (0, 0);
            stats_at = Instant::now();
        }
        if let Some(shot) = pending_shot.take() {
            #[cfg(target_os = "macos")]
            let ok = capture_window(e, compositor.as_ref(), &shot, fb_w, fb_h, win_w);
            #[cfg(not(target_os = "macos"))]
            let ok = unsafe { (e.engine_debug_capture_framebuffer)(c(&shot).as_ptr(), fb_w, fb_h) } == 0;
            println!("shot: {}", if ok { shot.as_str() } else { "not captured" });
        }
        if let Some(shots) = frame_shots.as_mut()
            && steps_done >= shots.from
        {
            shots.take(e, fb_w, fb_h, view.frames);
        }
        // The tests' driver (pwtest.rs), once a frame, after it is drawn: what it asks done, as the user's input.
        if let Some(driver) = tester.as_mut() {
            let frame_now = view.frames;
            for todo in driver.tick(&mut view, frame_now) {
                match todo {
                    pwtest::Do::Click(x, y, button, count) => {
                        for _ in 0..count {
                            scripted_click(&mut world, &mut scripts, &mut view, &mut host, (x, y), button);
                        }
                    }
                    pwtest::Do::Move(x, y) => scripted_move(&mut world, &mut scripts, &mut view, &mut host, (x, y)),
                    pwtest::Do::Press(chord) => match playwright_chord(&chord) {
                        Some((k, mods)) => {
                            let name = keys::name(k, mods);
                            let typed = (keys::printable(k) && mods & (keys::MOD_CONTROL | keys::MOD_ALT | keys::MOD_SUPER) == 0)
                                .then(|| name.chars().next())
                                .flatten();
                            scripted_key(&mut world, &mut scripts, &mut view, &mut host, k, mods, typed);
                        }
                        None => println!("        press: unknown key {chord}"),
                    },
                    pwtest::Do::Type(text) => {
                        for c in text.chars() {
                            let mods = if c.is_ascii_uppercase() { keys::MOD_SHIFT } else { 0 };
                            scripted_key(&mut world, &mut scripts, &mut view, &mut host, key_of_char(c), mods, Some(c));
                        }
                    }
                    pwtest::Do::Viewport(w, h) => viewport = Some((w, h)),
                    pwtest::Do::Screenshot(path, clip) => {
                        let full = if clip.is_some() || path.starts_with('?') {
                            format!("{}.full.bmp", args.test.as_deref().unwrap_or("test"))
                        } else {
                            path.clone()
                        };
                        #[cfg(target_os = "macos")]
                        let ok = capture_window(e, compositor.as_ref(), &full, fb_w, fb_h, win_w);
                        #[cfg(not(target_os = "macos"))]
                        let ok = unsafe { (e.engine_debug_capture_framebuffer)(c(&full).as_ptr(), fb_w, fb_h) } == 0;
                        if !ok {
                            println!("        screenshot: not captured");
                        }
                        driver.after_capture(&full, &path, clip, scale);
                        if full != path && !path.starts_with('?') {
                            let _ = std::fs::remove_file(&full);
                        }
                    }
                    pwtest::Do::Reload => match &test_page {
                        Some(p) => reload_to = Some(p.clone()),
                        None => driver.reloaded(),
                    },
                    pwtest::Do::Exit(code) => {
                        if let Some(sv) = server.as_mut() {
                            // The file is done; the server waits for the next one, or ends past its budget.
                            sv.served += 1;
                            let (_, private) = sys::memory();
                            if sv.served >= pwserve::RECYCLE_FILES || private >= pwserve::RECYCLE_BYTES {
                                println!("froglight test server: recycled after {} files, private {}", sv.served, sys::mb(private));
                                unsafe { (e.window_destroy)(window) };
                                drop(application);
                                std::process::exit(0);
                            }
                            exit_tester = true;
                            continue;
                        }
                        unsafe { (e.window_destroy)(window) };
                        drop(application);
                        std::process::exit(code);
                    }
                }
            }
        }
        if exit_tester {
            tester = None;
            exit_tester = false;
        }
        // A test server with no file running: the next request, if one came (else a short sleep, not a busy loop).
        if tester.is_none()
            && let Some(sv) = server.as_mut()
        {
            match sv.poll() {
                Some((request, stream)) => match pwtest::Driver::load(&request.file, request.grep.as_deref(), true) {
                    Ok(mut d) => {
                        d.set_isolation(request.isolate);
                        d.serve_to(stream);
                        test_page = Some((request.site.clone(), request.page.clone()));
                        tester = Some(d);
                    }
                    Err(err) => {
                        let mut stream = stream;
                        let _ = std::io::Write::write_all(
                            &mut stream,
                            format!("froglight test: {err}\nPWTEST {{\"event\":\"end\",\"passed\":0,\"failed\":1,\"total\":0,\"ms\":0}}\n").as_bytes(),
                        );
                    }
                },
                None => std::thread::sleep(Duration::from_millis(15)),
            }
        }
        // A fresh page for the next test: the site compiled again, a new view, a new JS world, nothing kept.
        if let Some((site, page)) = reload_to.take() {
            let (ww, wh) = viewport.map(|(w, h)| (w as f64, h as f64)).unwrap_or((width as f64, height as f64));
            let cache = if args.site.as_deref() == Some(site.as_str()) {
                ahead.map(aot::Application::store).or_else(|| launch.cache())
            } else {
                // A test server may open another site, whose preferences are its own.
                args.launch.resolve(Some(&site), false)?.cache()
            };
            let opened = lilyframe_host::prepared::during_open(cache.clone(), || {
                if hot.is_some() && (args.app || electron_title_bar.is_some()) {
                    open_page(&site, &page, (ww as i32, wh as i32), args.app, overlay,
                        (args.overlay_color, args.overlay_symbol_color), snapshot_options.clone(), electron_title_bar.as_ref())
                } else {
                    lilyframe_host::failed::opening(Some(snapshot_options.clone()), (ww, wh), || lilyframe_host::open_site(&site, &page, ww, wh, Some(snapshot_options.clone())))
                }
            });
            match opened {
                Ok(mut o) => {
                    let mut v = o.view;
                    if let Some(store) = cache {
                        v.use_prepared_plan(store);
                    }
                    if let Some(bar) = args.scrollbar.clone() {
                        v.bar_style(bar);
                    }
                    let page_file = page.split(['?', '#']).next().unwrap_or(&page).to_owned();
                    v.frame_site = frame_site(Some(&site), &page_file, &site, &o.meta);
                    // (A test's fresh page runs on the virtual clock; a page brought up by --watch on the window's.)
                    v.motion_virtual_clock = hot.is_none() && remote_ui.is_none() || capture.is_some();
                    v.worlds = view.worlds.take();
                    view = v;
                    let displayed = host.images.displayed;
                    let old = std::mem::replace(&mut host.images, ImageStore::new(std::mem::take(&mut o.images)));
                    lilyframe_host::view::Host::drop_images(&mut host, old);
                    host.images.displayed = displayed;
                    host.images.set_site(o.site.clone());
                    host.images.set_root(view.frame_site.as_ref().map(|s| s.root.as_str()));
                    dom = o.dom.take();
                    bytecode = std::mem::take(&mut o.scripts);
                    live = o.live.take();
                    let page_scripts =
                        !bytecode.is_empty() || view.follows_scroll() || page.contains('#') || dom.as_ref().is_some_and(|d| d.has_scripts() || browser_navigation);
                    scripts = None;
                    // (A Froglet page on FletVm, --fletvm: its world made again, which opens the logic's bytecode as
                    // it is now. The last one let go first: the runner runs one page at a time.)
                    drop(world.take());
                    trimming = None;
                    world = match froglet_script.as_ref().filter(|_| FLETVM.get().is_some()) {
                        Some(script) => {
                            let channels = froglet_channels(dom.as_ref().map(|d| d.document.as_str()), &args);
                            froglet_world(script, Some(&site), &grants, Some(channels), args.app, Some(&args.project_window))
                        }
                        None if page_scripts && args.scripts => js::JsBridge::new(),
                        None => None,
                    };
                    scripts_started_at = None;
                    script_viewport = None;
                    reopen = None;
                    splash = None;
                    asleep = false;
                    if world.is_none() {
                        asleep = args.scripts && !page_scripts && !froglet_page;
                        if let (Some(d), Some(_)) = (&dom, &live) {
                            reopen = Some(lilyframe_host::live::Reopen::new(&site, &page, d));
                        }
                        (dom, bytecode, live) = (None, Vec::new(), None);
                    }
                    settle = 3;
                    if let Some(t) = tester.as_mut() {
                        t.reloaded();
                    }
                }
                Err(err) => {
                    // (Brought up by --watch: the page as it was stays, the error reported.)
                    if let Some(h) = hot.as_mut() {
                        h.failed(err.to_string());
                    }
                    println!("froglight test: {site}/{page} not opened: {err}");
                    if let Some(t) = tester.as_mut() {
                        t.reloaded();
                    }
                }
            }
        }
        // A capture at each step a scenario logs (TODO-STEP <name>), once its changes are laid out and drawn.
        if let (Some(prefix), Some(s)) = (&args.capture_steps, scripts.as_ref()) {
            let messages = s.messages();
            for (_, text) in messages.iter().skip(steps_seen) {
                scenario_done |= text.starts_with("TODO-DONE");
                if let Some(rest) = text.strip_prefix("TODO-STEP ") {
                    let name = rest.split(' ').next().unwrap_or("step");
                    let shot = format!("{prefix}-{name}.bmp");
                    #[cfg(target_os = "macos")]
                    let ok = capture_window(e, compositor.as_ref(), &shot, fb_w, fb_h, win_w);
                    #[cfg(not(target_os = "macos"))]
                    let ok = unsafe { (e.engine_debug_capture_framebuffer)(c(&shot).as_ptr(), fb_w, fb_h) } == 0;
                    println!("step {name}: {} ({} compiles)", if ok { shot.as_str() } else { "not captured" }, s.compiles);
                }
            }
            steps_seen = messages.len();
        }
        // --watch: a change on screen once its frames are drawn; what the new page lost put back on the first, the
        // change reported (and the window captured) on the last.
        // (A page compiled again by its scripts' turn or its reopening: once it has been, not before.)
        if let Some(h) = hot.as_mut() {
            if h.kept.is_some() && view.recompile_wanted {
                settle = settle.max(h.frames + 1);
            } else if let Some(kept) = h.kept.take() {
                let fields = hotreload::restore(&mut view, &kept, matches!(h.kind, hotreload::Kind::Reload | hotreload::Kind::Engine));
                h.restored(fields);
                settle = settle.max(h.frames + 1);
            } else {
                h.frames = h.frames.saturating_sub(1);
            }
            if h.frames == 0 {
                let shot = args.watch_capture.as_deref().map(|path| {
                    #[cfg(target_os = "macos")]
                    let ok = capture_window(e, compositor.as_ref(), path, fb_w, fb_h, win_w);
                    #[cfg(not(target_os = "macos"))]
                    let ok = unsafe { (e.engine_debug_capture_framebuffer)(c(path).as_ptr(), fb_w, fb_h) } == 0;
                    (path, ok)
                });
                let (line, event) = h.reports(shot);
                println!("{line}");
                // (And to the agents on the inspector's endpoint, --inspect-port: docs/inspector.md.)
                inspector.announce(&event);
                hot = None;
            }
        }
        if let Some(shot) = capture.as_ref().filter(|_| tester.is_none() && server.is_none()) {
            let frames = view.frames;
            // After the frames asked for, and once what moves on its own has come to rest (a scroll easing: the C#
            // host reaches it by drawing at the screen's rate; this capture draws as fast as it can).
            // A scenario captured step by step runs to its end (TODO-DONE), up to a minute. Otherwise the scripts are
            // waited for while a timer is due within a second (ten seconds at most), not for one further away: a
            // carousel's interval never ends, and Edge's screenshot after the page loads shows its first slide (as the
            // C# host's LilyTopFrame.Idle).
            let soon = Duration::from_secs(1);
            let scripts_idle = if args.capture_steps.is_some() {
                world.is_none() || scenario_done || started.elapsed().as_secs() >= 60
            } else {
                (world.is_none() || scripts.as_ref().is_some_and(|s| !s.wakes_within_page_time(&view, soon.as_millis() as f64)))
                    && !view.frame_timers_due_within(soon)
                    || started.elapsed().as_secs() >= 10
            };
            // (A web view without its page or picture yet keeps it waiting up to 15 s.)
            // A web view still repainting after a step (or its page): up to 3 s, whatever the frames.
            let web_settling = host.webviews.as_ref().is_some_and(|w| w.animating()) && last_step_at.elapsed() < Duration::from_secs(3);
            let web_first = host.webviews.as_ref().is_some_and(|w| w.pending());
            if frames >= args.frames && !web_first && !web_settling && steps_finished(steps_done, args.steps.len(), Instant::now(), wait_until) && (!view.settling() || frames >= args.frames + 600) && !media_waits(&view, started) && scripts_idle {
                if args.memory && trimmed_at.is_none() {
                    report_memory("before the trim", Some(&host));
                    if args.trim {
                        sys::trim();
                        report_memory("right after the trim", None);
                        trimmed_at = Some(frames);
                    }
                }
                if trimmed_at.is_none_or(|t| frames >= t + 3) {
                    if trimmed_at.is_some() {
                        report_memory("at rest, three frames after the trim", None);
                    }
                    println!("captured scrolled {:.1} px", view.scroll_y());
                    if args.select_all || args.select_word_at.is_some() || args.select.is_some() {
                        println!("selected: {:?}", view.selected_text());
                    }
                    #[cfg(target_os = "macos")]
                    let ok = capture_window(e, compositor.as_ref(), shot, fb_w, fb_h, win_w);
                    #[cfg(not(target_os = "macos"))]
                    let ok = unsafe { (e.engine_debug_capture_framebuffer)(c(shot).as_ptr(), fb_w, fb_h) } == 0;
                    cpuprof::report();
                    heapprof::report();
                    drop(sites.take());
                    unsafe { (e.window_destroy)(window) };
                    drop(application);
                    std::process::exit(if ok && std::path::Path::new(shot).exists() { 0 } else { 3 });
                }
            }
        }
        #[cfg(windows)]
        if let Some(out) = frames_out.as_mut() {
            out.publish(e, fb_w, fb_h);
        }
        // Presented even while capturing off screen: a frame never presented leaves its buffers queued in the driver.
        let present_started = Instant::now();
        // (A page host's frame is in its surface: its own window shows nothing.)
        if out_fbo.is_none() {
            #[cfg(windows)]
            screen_room::takes();
            unsafe { (e.render_swap_buffers)(window) };
            host.frame_sent();
            #[cfg(target_os = "macos")]
            beats.sent(frame_begun);
            #[cfg(target_os = "macos")]
            if let Some(r) = window_rest.as_mut() {
                r.drawn(Instant::now());
            }
        }
        presented_frames += 1;
        undrawn = false;
        if slow_presents.presented(Instant::now()) {
            spares_due = true;
        }
        lilyframe_host::blackbox::complete(lilyframe_host::blackbox::host(), c"present", ms_since(present_started, Instant::now()));
        frame_done(&mut times, (&mut window_stats, &mut watch), trace_times, view.frames, started, input_started, Some(ms_since(present_started, Instant::now())));
        if presented_frames == 1 {
            trace("first frame presented");
        }
        // (The page's texts are all in their own fonts from this frame on: what a reader waits for, after the first picture.)
        if !texts_whole && lilyframe_host::late_fonts().is_none() {
            texts_whole = true;
            trace("texts shown in their fonts");
        }
        shown = out_sent.then_some(picture);
        if let Some(w) = electron_window.as_mut() {
            w.frame_drawn(e, window);
        } else if show_at_first_frame {
            show_at_first_frame = false;
            window_motion::trace("first frame presented: show");
            #[cfg(target_os = "macos")]
            let shown_directly = window_motion::mac::show_first(
                unsafe { (e.window_get_glfw_handle)(window) } as *mut std::ffi::c_void,
                application.is_some() && args.app,
            );
            #[cfg(not(target_os = "macos"))]
            let shown_directly = false;
            #[cfg(windows)]
            let shown_directly = shown_directly || cloaked && win_polish::cloak(main_hwnd, false);
            if !shown_directly {
                unsafe { (e.window_show)(window) };
            }
            trace("first show requested");
            // (Windows: what was presented into a hidden window may never reach the screen; the next frame is drawn
            // again, whatever its picture.)
            if cfg!(windows) && !shown_directly {
                shown = None;
            }
            // (Applied at the next poll: woken for it.)
            if let Some(post) = e.optional.window_post_empty_event {
                unsafe { post() };
            }
        }
        if let Some(t) = shown_at.take() {
            println!("froglight: window shown again, its first frame in {:.1} ms (--resident)", t.elapsed().as_secs_f64() * 1000.0);
        }
    }
    // (--hot: the window, the engine and the page's place left as they are to the next build.)
    if crate::hot::reloading() {
        return Ok(());
    }
    // (Before its window.)
    drop(system_view);
    // macOS: the window ordered out as it closes, AppKit's closing animation with it, played while the snapshot below is
    // taken (a window in full screen or in the Dock is left to AppKit's close).
    #[cfg(target_os = "macos")]
    let closing = window_motion::mac::ns_window(unsafe { (e.window_get_glfw_handle)(window) } as *mut std::ffi::c_void)
        .filter(|ns| window_motion::mac::on_screen(*ns) && !window_motion::mac::in_full_screen(*ns))
        .map(|ns| {
            window_motion::trace("closing");
            let number = window_motion::mac::window_number(ns);
            window_motion::mac::order_out(ns);
            window_motion::Closing { started: Instant::now(), number }
        });
    // The page as the window closes on it, for the next start in a window of this size: once it is complete (a window
    // closed while its page still starts would leave half a page to the next start).
    if splash.is_none()
        && scripts_started_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(3))
        && let Some(l) = scripts.as_mut().and_then(|s| s.live.as_mut())
    {
        let (mut ww, mut wh) = (0, 0);
        unsafe { (e.window_get_size)(window, &mut ww, &mut wh) };
        if let Some(p) = snapshot_for(ww, wh) {
            match snapshot::save(l, &p) {
                // (Written as the closing animation plays, perhaps to nobody: `say`.)
                Ok((bytes, ms)) => window_motion::say(
                    &mut std::io::stdout(),
                    format_args!("froglight: start-up snapshot taken on closing ({} KB in {ms:.0} ms)", bytes / 1024),
                ),
                Err(err) => window_motion::say(&mut std::io::stderr(), format_args!("froglight: start-up snapshot not taken: {err}")),
            }
        }
    }
    // macOS: AppKit's closing animation played out before the window goes (the process ending under it cut it).
    #[cfg(target_os = "macos")]
    if let Some(closing) = closing {
        while !closing.over(Instant::now(), window_motion::mac::server_state(closing.number)) {
            unsafe { (e.window_poll_events)() };
            std::thread::sleep(Duration::from_millis(8));
        }
        window_motion::trace("closed");
    }
    #[cfg(windows)]
    drop(transfers);
    // (Before the window, which nobody sees any more: the engine may end the process with its last one, and what the pages of the
    // web left on the disk stayed there until the next start.)
    drop(sites);
    unsafe { (e.window_destroy)(window) };
    Ok(())
}

/// FROGLIGHT_TRACE_TIMES: where the time went since the previous frame, in milliseconds: waiting for input or a timer,
/// handling the window's input (its events given to the page's scripts and to the view), scripted steps, the scripts'
/// frame (their timers and tasks, and the page compiled again for what they changed), the view's frame (restyled, laid
/// out, its draw list made), drawing it, presenting it.
#[derive(Default)]
struct FrameTimes {
    waited: f64,
    input: f64,
    events: usize,
    steps: f64,
    scripts: f64,
    view: f64,
    draw: f64,
}

/// A frame done (`present`: None for one not drawn): told to FROGLIGHT_STATS's file, to the inspector's Performance panel
/// (`watch`) and to FROGLIGHT_TRACE_TIMES's line, its
/// times then counted from zero again.
fn frame_done(
    times: &mut FrameTimes,
    (stats, watch): (&mut Option<window_stats::WindowStats>, &mut Option<performance::Watch>),
    trace: bool,
    frame: u64,
    started: Instant,
    frame_start: Instant,
    present: Option<f64>,
) {
    // The black box: the frame from its input to its present (or to the decision not to draw it), less nothing: a
    // frame longer than FROG_TRACE_HITCH_MS has the engine write a report, its phases above naming what was slow.
    lilyframe_host::blackbox::complete(lilyframe_host::blackbox::FRAME, c"frame", ms_since(frame_start, Instant::now()));
    if stats.is_some() || watch.is_some() {
        let t = &*times;
        let sample = window_stats::Frame { number: frame, events: t.events, input: t.input, steps: t.steps, scripts: t.scripts, view: t.view, draw: t.draw, present };
        let now = Instant::now();
        if let Some(s) = stats.as_mut() {
            s.frame(&sample, now);
        }
        if let Some(w) = watch.as_mut() {
            w.frame(&sample, now);
        }
    }
    if trace {
        times.report(frame, started, present);
    } else if stats.is_some() || watch.is_some() {
        *times = FrameTimes::default();
    }
}

impl FrameTimes {
    /// One line on the error output, then counted from zero again (`present`: None for a frame not drawn). Written at
    /// once: `eprintln!` writes each piece of its format to the unbuffered error output by itself, some seventeen writes
    /// a frame, which took 58 % of the main thread over VsCompiled's menus with the output in a file.
    fn report(&mut self, frame: u64, started: Instant, present: Option<f64>) {
        use std::io::Write;
        let drawn = match present {
            Some(p) => format!("draw {:.1}, present {p:.1}", self.draw),
            None => "not drawn".to_string(),
        };
        // The main thread's CPU cycles since the frame before (`sys::thread_megacycles`; its CPU time on macOS): the
        // frame's own work, which a busy machine does not inflate as it does the milliseconds.
        static CYCLES_BEFORE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let (cycles, unit) = if cfg!(target_os = "macos") { (crate::sys::cpu_ms().1, "ms of CPU") } else { (crate::sys::thread_megacycles(), "Mcycles") };
        let before = f64::from_bits(CYCLES_BEFORE.swap(cycles.to_bits(), std::sync::atomic::Ordering::Relaxed));
        let line = format!(
            "times: frame {frame} at {:.3}s: waited {:.1} ({:.2} late), input {:.1} ({} events), steps {:.1}, scripts {:.1}, view {:.1}, {drawn} ms; main thread {:.1} {unit}\n",
            started.elapsed().as_secs_f64(),
            self.waited,
            WOKEN_LATE.take(),
            self.input,
            self.events,
            self.steps,
            self.scripts,
            self.view,
            if before > 0.0 { cycles - before } else { 0.0 }
        );
        let _ = std::io::stderr().lock().write_all(line.as_bytes());
        lilyframe_host::blackbox::log(1, line.trim_end());
        *self = FrameTimes::default();
    }
}

/// The window's page at rest on the strip its views leave (`uncovered` points of its height), its last list drawn once
/// more into a target of that size (window_rest.rs). Not for a strip of more than a third of the window, whose
/// drawable would then weigh nearly as much.
#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
fn rest_window(e: &Engine, window: i32, rest: &mut window_rest::WindowRest, uncovered: Option<f32>, renderer: &mut renderer::Renderer, list: &DrawList, (fb_w, win_w): (i32, i32), scale: f32) {
    let (Some(top), Some(read), Some(destroy)) = (uncovered, e.optional.engine_read_framebuffer, e.optional.engine_destroy_render_target_ex) else { return };
    let mut fb_h = 0;
    unsafe { (e.window_get_framebuffer_size)(window, &mut 0, &mut fb_h) };
    let px = if win_w > 0 { fb_w as f32 / win_w as f32 } else { 1.0 };
    let h = (top * px).ceil() as i32;
    if !rest.awake() || list.items.is_empty() || fb_w <= 0 || h <= 0 || h > fb_h / 3 {
        return;
    }
    let (mut fbo, mut tex, mut rbo) = (0u32, 0u32, 0u32);
    if unsafe { (e.engine_create_render_target)(fb_w, h, &mut fbo, &mut tex, &mut rbo) } != 0 {
        return;
    }
    let mut pixels = vec![0u8; fb_w as usize * h as usize * 4];
    let got = unsafe {
        (e.engine_bind_render_target)(fbo, fb_w, h);
        renderer.draw(e, list, fb_w, h, scale, 0xFFFF_FFFF);
        let got = read(pixels.as_mut_ptr(), fb_w, h) == 0;
        (e.engine_bind_window_framebuffer)(window);
        destroy(fbo, tex, rbo);
        got
    };
    if got {
        window_rest::rows_for_a_drawable(&mut pixels, fb_w as usize);
        rest.rest(&pixels, fb_w as usize, h as usize, px, Instant::now());
    }
}

/// The window's picture captured into the BMP at `shot`, as the screen shows it: the frames of its views' page hosts
/// drawn into it where they are. (Written beside it first and renamed when whole: whoever waits for the file never
/// reads the window's page without its views.)
#[cfg(target_os = "macos")]
fn capture_window(e: &Engine, compositor: Option<&view_surface::Compositor>, shot: &str, fb_w: i32, fb_h: i32, win_w: i32) -> bool {
    let layers = compositor.map(|c| c.shown()).unwrap_or_default();
    if layers.is_empty() {
        return unsafe { (e.engine_debug_capture_framebuffer)(c(shot).as_ptr(), fb_w, fb_h) } == 0;
    }
    let part = format!("{shot}.part");
    if unsafe { (e.engine_debug_capture_framebuffer)(c(&part).as_ptr(), fb_w, fb_h) } != 0 {
        return false;
    }
    let scale = if win_w > 0 { fb_w as f32 / win_w as f32 } else { 1.0 };
    if let Err(why) = view_surface::composite_into_bmp(&part, scale, &layers) {
        eprintln!("froglight: the views' frames not drawn into {shot}: {why}");
    }
    std::fs::rename(&part, shot).is_ok()
}

/// How often a page under its start-up snapshot is looked at (`snapshot`), nothing of the snapshot moving.
const SPLASH_LOOK: Duration = Duration::from_millis(50);

/// A frame's time on a screen whose rate is not known: the shortest a frame that animates but comes out as the picture
/// on screen takes, waiting for input meanwhile, and the beat of the page's animation frames.
const FRAME_STEP: Duration = Duration::from_micros(16_667);

/// A window's size, as the window system says it: its pixels, then its units.
fn window_sizes(e: &Engine, window: i32) -> (i32, i32, i32, i32) {
    let (mut fb_w, mut fb_h, mut win_w, mut win_h) = (0, 0, 0, 0);
    unsafe {
        (e.window_get_framebuffer_size)(window, &mut fb_w, &mut fb_h);
        (e.window_get_size)(window, &mut win_w, &mut win_h);
    }
    (fb_w, fb_h, win_w, win_h)
}

/// `sys::alt_gr`, where a key is that.
#[cfg(not(target_os = "macos"))]
fn alt_gr() -> bool {
    #[cfg(windows)]
    return sys::alt_gr();
    #[cfg(not(windows))]
    false
}

/// A picture made before (`kept_picture`), `fill`ed in, shown as a page host's frame. Whether it was.
#[cfg(target_os = "macos")]
fn show_picture(_: &'static Engine, _: i32, _: &mut renderer::Renderer, out: &mut view_out::ViewOut, (w, h): (i32, i32), fill: &dyn Fn(&mut [u8]) -> bool) -> bool {
    out.show_pixels(w, h, fill)
}

/// (Windows: drawn into the surface, no memory of the program's being one.)
#[cfg(windows)]
fn show_picture(e: &'static Engine, window: i32, renderer: &mut renderer::Renderer, out: &mut view_out::ViewOut, (w, h): (i32, i32), fill: &dyn Fn(&mut [u8]) -> bool) -> bool {
    const GL_RGBA: i32 = 0x1908;
    let mut pixels = vec![0u8; w.max(0) as usize * h.max(0) as usize * 4];
    if !fill(&mut pixels) {
        return false;
    }
    let Some(fbo) = out.begin_held(w, h) else { return false };
    // SAFETY: the engine's exports on the loop's thread; the pixels live through the call; the texture is deleted once.
    unsafe {
        let texture = (e.texture_create_from_pixels)(pixels.as_ptr(), w, h, 0, GL_RGBA, 1, window);
        if texture == 0 {
            return false;
        }
        let mut list = DrawList::new();
        // (Its rows go up.)
        list.picture(texture, Rect::new(0.0, 0.0, w as f32, h as f32), Rect::new(0.0, 1.0, 1.0, -1.0), 0xFFFF_FFFF);
        (e.engine_bind_render_target)(fbo, w, h);
        renderer.draw(e, &list, w, h, 1.0, 0);
        let shown = out.end(h, 1.0, &[]);
        (e.engine_bind_window_framebuffer)(window);
        (e.texture_delete)(texture, window);
        shown
    }
}

/// The same for a page host, of the view its page is laid out for, once the browser's window has told it.
#[cfg(any(target_os = "macos", windows))]
fn view_sizes(view_out: &Option<view_out::ViewOut>) -> Option<(i32, i32, i32, i32)> {
    let l = view_out.as_ref()?.laid_out().filter(|l| l.width > 0.0 && l.height > 0.0 && l.scale > 0.0)?;
    let (fb_w, fb_h) = l.pixels();
    Some((fb_w, fb_h, (fb_w as f32 / l.scale).round() as i32, (fb_h as f32 / l.scale).round() as i32))
}

/// When the frame after one begun at `begun` is due: at the next beat of the page's animation frames, a step of the
/// screen later for a page without them.
fn next_beat(scripts: Option<&lilyframe_host::scripts::Scripts>, begun: Instant, step: Duration) -> Instant {
    scripts.and_then(|s| s.beat_after(begun)).unwrap_or(begun + step)
}

/// The time between two frames of the screen the window is on: its rate on macOS (120 a second on a ProMotion display),
/// `FRAME_STEP` elsewhere.
fn screen_step(_e: &Engine, _window: i32) -> Duration {
    #[cfg(any(target_os = "macos", windows))]
    if !lilyframe_host::switches::on(lilyframe_host::switches::FRAME_LIMIT) {
        return Duration::from_millis(1);
    }
    #[cfg(target_os = "macos")]
    if let Some(hz) = window_motion::mac::ns_window(unsafe { (_e.window_get_glfw_handle)(_window) }.cast()).and_then(window_motion::mac::refresh_rate) {
        return Duration::from_secs_f32(1.0 / hz);
    }
    #[cfg(target_os = "macos")]
    if no_window::here()
        && let Some(hz) = no_window::refresh_rate()
    {
        return Duration::from_secs_f32(1.0 / hz);
    }
    FRAME_STEP
}

/// The pictures the views' page hosts have sent, shown now, in a window as large as it last was. (What else they said is
/// kept for the loop's turn, which their link wakes.)
#[cfg(target_os = "macos")]
fn show_pages(compositor: &mut Option<view_surface::Compositor>, pages: &mut Option<lilyframe_host::view_pages::ViewPages>, (size, px): ((f32, f32), f32)) {
    if let (Some(c), Some(v)) = (compositor.as_mut(), pages.as_mut())
        && size.0 > 0.0
    {
        let news = v.poll_remotes();
        c.update(v, news, size, px);
    }
}

/// `wait_for_input` for a time finer than a millisecond where the system's wait takes one (a beat of 8.3 ms).
fn wait_for_input_for(e: &Engine, time: Duration) {
    // (A page host's: its own wait.)
    #[cfg(target_os = "macos")]
    if page_wait::wait(time) {
        return;
    }
    let asked = Instant::now();
    match e.optional.window_wait_events_timeout {
        Some(wait) if !cfg!(windows) => unsafe { wait(time.as_secs_f64()) },
        _ => sys::wait_for_input(time.as_millis().max(1) as u32),
    }
    WOKEN_LATE.with(|late| late.set(late.get().max(ms_since(asked + time, Instant::now()))));
}

thread_local! {
    /// How long after the time it asked for the loop was woken at worst, in ms, since the last frame told
    /// (FROGLIGHT_TRACE_TIMES).
    static WOKEN_LATE: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
}

/// Sleeps until input, a wake from another thread or `ms` pass. Windows: a wait on the thread's messages (and the
/// resident FrogLight's events), which another thread wakes with a message. Elsewhere: the engine's event pump with a
/// timeout (glfwWaitEventsTimeout), which glfwPostEmptyEvent wakes from any thread and input wakes at once; without it,
/// a sleep (input and another thread's news then wait for its end, up to half a second).
fn wait_for_input(e: &Engine, ms: u32) {
    #[cfg(target_os = "macos")]
    if page_wait::wait(Duration::from_millis(ms.into())) {
        return;
    }
    match e.optional.window_wait_events_timeout {
        Some(wait) if !cfg!(windows) => unsafe { wait(ms as f64 / 1000.0) },
        _ => sys::wait_for_input(ms),
    }
}

/// When the next scripted step may run: its wait over (`--wait`) and `--steps-after` ms since the start.
fn step_wake_at(wait_until: Instant, started: Instant, steps_after_ms: f64) -> Instant {
    wait_until.max(started + Duration::from_secs_f64(steps_after_ms.max(0.0) / 1000.0))
}

/// The scripted steps are over: each has run, and the last one's wait too. A scenario ending with `--wait` (`--key
/// enter --wait 3000`) is captured or measured once that wait is over, not as soon as the wait step is read (the
/// capture came 5 ms after the key, before the shell's output it was waiting for).
fn steps_finished(steps_done: usize, steps: usize, now: Instant, wait_until: Instant) -> bool {
    steps_done >= steps && now >= wait_until
}

/// How long a page stays out of sight before it gives back what its next frame makes again and, on Windows, how long it
/// stays still there before it lets go of its graphics device.
const GRAPHICS_REST: Duration = Duration::from_secs(8);

/// A frame's scripts and view at least this long (ms) are work that puts the trim back (two seconds without such a
/// frame): a caret's or a clock's frame takes a millisecond or two.
const BUSY_FRAME_MS: f64 = 10.0;

/// The scripts' garbage given back: this much of it at a time.
const TRIM_STEP_MS: u32 = 3;

/// One part of what a page always moving gives back (`moving_rest`), but the scripts': nothing of it is made again by its
/// next frame.
fn give_back(
    part: moving_rest::Part,
    e: &engine::Engine,
    window: i32,
    view: &mut lilyframe_host::view::View,
    host: &mut host::EngineHost,
    renderer: &mut renderer::Renderer,
) {
    use moving_rest::Part;
    match part {
        // (Collected in steps by the loop.)
        Part::Scripts => {}
        Part::Styles => view.trim_styles(),
        Part::Layout => view.trim_layout(),
        Part::Pictures => host.images.trim(),
        Part::Textures => {
            renderer.release_unused_targets(e);
            host.release_undrawn_images(u64::MAX);
            trim_gpu(e, window);
        }
        Part::Process => {
            let _ = std::thread::Builder::new().name("lilyframe-give-back".into()).spawn(|| {
                lilyframe_host::images::put_web_images_away();
                sys::trim();
            });
        }
    }
}

fn ms_since(from: Instant, to: Instant) -> f64 {
    to.saturating_duration_since(from).as_secs_f64() * 1000.0
}

/// What a frame shows, as one number (FNV-1a): its draw list's items, what its items point into (the clips they are
/// cut to, the matrices they are drawn through, the shapes and the layers' filters they name by index: an element
/// moved by its `transform` changes its matrix only), and the framebuffer it is drawn at. Two frames with the same key
/// show the same picture.
fn picture_key(list: &DrawList, width: i32, height: i32, scale: f32) -> u64 {
    fn bytes<T: Copy>(items: &[T]) -> &[u8] {
        // SAFETY: T is the draw list's plain data (Item, Rect, ClipRound, Shape, [f32; 6]: repr(C) or arrays, 4-byte
        // fields, no padding); read as bytes.
        unsafe { std::slice::from_raw_parts(items.as_ptr() as *const u8, std::mem::size_of_val(items)) }
    }
    // Eight bytes at a time (a byte at a time, FNV-1a, took 2 % of a window resized live: every frame hashes its whole
    // list, 2,000 items in scalpel's), each part's length first. A long part goes through four hashes side by side, one
    // word each in turn, then folded into one: a word waits for the multiplication before it, and one hash alone took
    // 9 % of an animated page's frames.
    const fn mixed(h: u64, word: u64) -> u64 {
        (h ^ word).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29)
    }
    let mut h: u64 = 0xcbf29ce484222325;
    let mut eat = |data: &[u8]| {
        let word = |w: &[u8]| u64::from_le_bytes(w.try_into().unwrap());
        h = mixed(h, data.len() as u64);
        let mut data = data;
        if data.len() >= 64 {
            let mut lanes = [h, mixed(h, 1), mixed(h, 2), mixed(h, 3)];
            let mut blocks = data.chunks_exact(32);
            for block in &mut blocks {
                for (lane, w) in lanes.iter_mut().zip(block.chunks_exact(8)) {
                    *lane = mixed(*lane, word(w));
                }
            }
            for lane in lanes {
                h = mixed(h, lane);
            }
            data = blocks.remainder();
        }
        let mut words = data.chunks_exact(8);
        for w in &mut words {
            h = mixed(h, word(w));
        }
        for &b in words.remainder() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
    };
    eat(bytes(&list.items));
    // The clips the items are cut to, each item's own: a clip pushed for an element that drew nothing is no part of the
    // picture (VS Code's caret blinking twice a second laid out, after each blink, a frame with the same items and an
    // unused clip moved: presented as a change, it kept four frames a second on screen at rest). Once for the items one
    // after another cut to the same: which clip each has is in its own bytes.
    let mut last = -1;
    for item in &list.items {
        if std::mem::replace(&mut last, item.clip) == item.clip {
            continue;
        }
        if let (Some(clip), Some(round)) = (list.clips.get(item.clip as usize), list.clip_rounds.get(item.clip as usize)) {
            eat(bytes(std::slice::from_ref(clip)));
            eat(bytes(std::slice::from_ref(round)));
        }
    }
    eat(bytes(&list.matrices));
    // (A plane's number beside its map: padding between them.)
    for (matrix, map) in &list.tilts {
        eat(&matrix.to_le_bytes());
        eat(bytes(map));
    }
    eat(bytes(&list.shapes));
    // (A filter's steps field by field: FilterOp is not repr(C), its kind a byte followed by padding.)
    for filter in &list.filters {
        eat(&(filter.ops.len() as u32).to_le_bytes());
        for op in &filter.ops {
            eat(&[op.kind as u8]);
            for v in op.matrix.0.iter().chain([op.sigma, op.dx, op.dy].iter()) {
                eat(&v.to_bits().to_le_bytes());
            }
            eat(&op.rgba.to_le_bytes());
        }
    }
    eat(&[list.round_shapes as u8, list.cut_shapes as u8, list.fine_shapes as u8, list.round_clips as u8]);
    eat(&width.to_le_bytes());
    eat(&height.to_le_bytes());
    eat(&scale.to_bits().to_le_bytes());
    h
}

/// The web view module beside froglight.exe (with its WebView2Loader.dll), when it is there.
/// Where the page's iframes find their pages (the site's folder, the page's): the site compiled here (`--site`); for a
/// bundle, the bundle's folder. (A bundle's own `site` is not taken, C3, audit 2026-11-25: a value read from the bundle
/// would choose which folder of this computer its iframes, and their scripts' fetch, read from.)
fn frame_site(
    site: Option<&str>,
    page: &str,
    bundle: &str,
    meta: &std::collections::HashMap<String, String>,
) -> Option<lilyframe_host::frames::FrameSite> {
    // A whole folder, never a relative one: `.` is the drive's root to the host's paths, and a bundle opened by its file
    // name alone had the whole drive as its site (the host-live audit's R1). Made absolute without following links (a site
    // reached through a junction keeps the name its pages were compiled under); a drive's root is no site.
    let whole = |folder: &std::path::Path| -> Option<String> {
        let folder = if folder.as_os_str().is_empty() { std::path::Path::new(".") } else { folder };
        lilyframe_host::files::site_root(&std::path::absolute(folder).ok()?.to_string_lossy())
    };
    if let Some(site) = site {
        let root = whole(std::path::Path::new(site))?;
        let file = std::path::Path::new(&root).join(page);
        let directory = file.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| root.clone());
        return Some(lilyframe_host::frames::FrameSite { root, directory });
    }
    if let Some(root) = meta.get("site") {
        eprintln!("froglight: the bundle names its site {root}: not taken (its iframes read from the bundle's folder; --site <folder> shows the site)");
    }
    let folder = whole(std::path::Path::new(bundle).parent()?)?;
    Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder })
}

fn beside_froglight_webview() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.parent()?.join(lilyframe_host::project::library_file("lilyframe_webview"));
    path.is_file().then_some(path)
}

#[cfg(test)]
mod rest_file_tests {
    /// A view's page is put away only when its main process says it may be; a window of the machine's own files, always.
    #[test]
    fn a_views_page_rests_on_disk_only_when_told() {
        use super::rests_on_disk;
        assert!(rests_on_disk(Some(true), true) && rests_on_disk(None, false));
        assert!(!rests_on_disk(None, true) && !rests_on_disk(Some(false), true) && !rests_on_disk(Some(false), false));
    }
}

#[cfg(test)]
mod frame_site_tests {
    /// N1 and N1-bis: a bundle's own `site` is never its root (its videos' and its iframes' pages are its own folder's,
    /// as trust's frame_site has it): neither a drive's root in any form (`D:\\`, `C:/\`, `C://`, `C:\/`), nor a share, a
    /// device path, a folder beside it, nor an ancestor; only --site names another.
    #[test]
    fn a_bundles_own_site_is_never_taken() {
        let dir = std::env::temp_dir().join(format!("froglight-frame-site-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("site")).unwrap();
        let bundle = dir.join("site").join("page.lfb");
        std::fs::write(&bundle, b"").unwrap();
        let bundle = bundle.to_string_lossy().into_owned();
        // The bundle format uses backslashes even on Unix. Keep the actual
        // filesystem paths native when passing them to the host.
        let site = dir.join("site").to_string_lossy().replace('/', r"\");
        let meta = |s: &str| std::collections::HashMap::from([("site".to_string(), s.to_string())]);
        let root_of = |s: &str| super::frame_site(None, "index.html", &bundle, &meta(s)).unwrap().root;
        assert_eq!(root_of(&site), site, "its own folder");
        let ancestor = dir.to_string_lossy().into_owned();
        for refused in [
            "D:\\", "C:\\", "D:\\\\", "C:/\\", "C://", "C:\\/", "D:\\\\\\", r"\\127.0.0.1\D$\lf-audit", "//127.0.0.1/D$", r"\\?\C:\Users", r"\\.\C:", "relative",
            &dir.join("other").to_string_lossy(), &ancestor, &format!("{site}x"),
        ] {
            assert_eq!(root_of(refused), site, "{refused}: the bundle's own folder");
        }
        assert_eq!(super::frame_site(Some(&ancestor), "index.html", &bundle, &meta("D:\\\\")).unwrap().root, ancestor.replace('/', r"\"), "--site names it");
        std::fs::remove_dir_all(&dir).ok();
    }
}

/// Whether a window's frames have become rare, frame after frame presented: three seconds of frames at least 100 ms
/// apart (VS Code's caret blinking every 500 ms, nothing else) after a burst. A frame presented soon after another
/// (VS Code presents two 10 to 30 ms apart every five seconds) can find the last one not on screen yet, and the
/// layer's pool grows to three drawables (one on screen, one waiting for the display, one drawn into), 18.7 MB each at
/// 2880x1704; 100 ms after the last one, it is on screen, and the one on screen and the next are all a frame uses. The
/// engine's own at-rest release, which waits for seconds without a frame, never comes while a caret blinks. Said once
/// per slow stretch; a burst starts another.
#[derive(Default)]
struct SlowPresents {
    last: Option<Instant>,
    slow_since: Option<Instant>,
    said: bool,
}

impl SlowPresents {
    const GAP: Duration = Duration::from_millis(100);
    const FOR: Duration = Duration::from_secs(3);

    fn startup_release(&self) -> Option<Instant> {
        self.last.map(|t| t + Duration::from_millis(300))
    }

    /// A frame presented at `now`: whether frames have just become rare.
    fn presented(&mut self, now: Instant) -> bool {
        let gap = self.last.map(|t| now.saturating_duration_since(t));
        self.last = Some(now);
        match gap {
            Some(g) if g >= Self::GAP => {
                let since = *self.slow_since.get_or_insert(now - g);
                if !self.said && now.saturating_duration_since(since) >= Self::FOR {
                    self.said = true;
                    return true;
                }
                false
            }
            _ => {
                self.slow_since = None;
                self.said = false;
                false
            }
        }
    }

    /// How long since the last frame presented (forever before the first).
    fn since_last(&self, now: Instant) -> Duration {
        self.last.map_or(Duration::MAX, |t| now.saturating_duration_since(t))
    }
}

/// FROGLIGHT_DUMP_LIST: a draw list as text, an item a line in its order, then its clips, its matrices and its filters.
fn list_text(list: &DrawList, frame: u64, same: bool) -> String {
    use std::fmt::Write;
    let mut out = format!("frame {frame}{}: {} items\n", if same { ", as shown" } else { "" }, list.items.len());
    for (i, it) in list.items.iter().enumerate() {
        let _ = writeln!(
            out,
            "{i} {:?} #{:08x} {:.1},{:.1} {:.1}x{:.1} radius {:.1} thick {:.3} tex {} clip {} m {} uv {:.3},{:.3} {:.3}x{:.3}",
            it.kind, it.rgba, it.rect.x, it.rect.y, it.rect.w, it.rect.h, it.radius, it.thickness, it.texture, it.clip, it.matrix, it.uv.x, it.uv.y, it.uv.w, it.uv.h
        );
    }
    for (i, c) in list.clips.iter().enumerate() {
        let _ = writeln!(out, "clip {i} {:.1},{:.1} {:.1}x{:.1} {:?}", c.x, c.y, c.w, c.h, list.clip_rounds.get(i).filter(|r| r.is_round()).map(|r| r.radii));
    }
    for (i, m) in list.matrices.iter().enumerate() {
        let _ = writeln!(out, "matrix {} {m:?} {}", i + 1, if list.tilts.iter().any(|t| t.0 as usize == i + 1) { "a plane" } else { "" });
    }
    for (i, f) in list.filters.iter().enumerate() {
        let _ = writeln!(out, "filter {} {f:?}", i + 1);
    }
    out
}

/// What `after` changed of `before` (FROGLIGHT_TRACE_CHANGES): the items that differ, the first three of them as they
/// were and are, and which of the tables the items point into differ.
fn list_changes(before: &DrawList, after: &DrawList) -> String {
    let differ: Vec<usize> = (0..before.items.len().max(after.items.len()))
        .filter(|&i| before.items.get(i) != after.items.get(i))
        .collect();
    let show = |it: Option<&lilyframe_host::draw::Item>| match it {
        Some(it) => format!(
            "{:?} #{:08x} {:.1},{:.1} {:.1}x{:.1} tex {} clip {} m {}",
            it.kind, it.rgba, it.rect.x, it.rect.y, it.rect.w, it.rect.h, it.texture, it.clip, it.matrix
        ),
        None => "none".to_string(),
    };
    let mut out = format!("{} of {} items", differ.len(), after.items.len());
    for &i in differ.iter().take(3) {
        out.push_str(&format!("; [{i}] {} -> {}", show(before.items.get(i)), show(after.items.get(i))));
    }
    if before.clips != after.clips || before.clip_rounds != after.clip_rounds {
        let first = (0..before.clips.len().max(after.clips.len()))
            .find(|&i| before.clips.get(i) != after.clips.get(i) || before.clip_rounds.get(i) != after.clip_rounds.get(i))
            .unwrap_or(0);
        let used = after.items.iter().any(|it| it.clip == first as i32);
        out.push_str(&format!(
            "; clips differ ({} -> {}, first at [{first}], {})",
            before.clips.len(),
            after.clips.len(),
            if used { "used" } else { "unused" }
        ));
    }
    for (name, same) in [
        ("matrices", before.matrices == after.matrices && before.tilts == after.tilts),
        ("shapes", before.shapes == after.shapes),
        ("filters", before.filters == after.filters),
    ] {
        if !same {
            out.push_str(&format!("; {name} differ"));
        }
    }
    out
}

#[cfg(test)]
mod picture_key_tests {
    use lilyframe_host::draw::{DrawList, FilterOp, Item, ItemKind, NodeFilter, Rect, Shape};

    fn list() -> DrawList {
        let mut l = DrawList::new();
        let r = Rect::new(10.0, 10.0, 50.0, 20.0);
        l.items.push(Item { kind: ItemKind::Shape, rgba: 0xff0000ff, rect: r, uv: Rect::default(), radius: 0.0, bottom_radius: 0.0, thickness: 0.0, texture: 1, clip: -1, matrix: 1 });
        l.matrices.push([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        l.shapes.push(Shape { rx: [4.0; 4], ry: [4.0; 4], ..Shape::default() });
        l.filters.push(NodeFilter::new([FilterOp::blur(2.0)]));
        l
    }

    /// The same list is the same picture; a change to what its items point into (the matrix an element's transform
    /// moves, a shape's corners, a layer's filter) or to the size drawn at is another, which a frame then presents.
    #[test]
    fn what_items_point_into_is_part_of_the_picture() {
        let key = |l: &DrawList| super::picture_key(l, 400, 240, 2.0);
        let same = key(&list());
        assert_eq!(key(&list()), same);
        let mut moved = list();
        moved.matrices[0][4] = 3.0;
        assert_ne!(key(&moved), same, "a matrix moved");
        let mut tilted = list();
        tilted.tilts.push((1, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.001, 1.0]]));
        assert_ne!(key(&tilted), same, "a plane tilted");
        let mut rounder = list();
        rounder.shapes[0].rx[0] = 8.0;
        assert_ne!(key(&rounder), same, "a shape's corner");
        let mut blurrier = list();
        blurrier.filters[0] = NodeFilter::new([FilterOp::blur(4.0)]);
        assert_ne!(key(&blurrier), same, "a filter's blur");
        assert_ne!(super::picture_key(&list(), 401, 240, 2.0), same, "the framebuffer's size");
        assert_ne!(super::picture_key(&list(), 400, 240, 1.0), same, "the scale");
    }

    /// A clip an item is cut to is part of the picture; one pushed for an element that drew nothing is not (VS Code's
    /// caret blink was followed by such a frame, presented as a change).
    #[test]
    fn only_the_clips_items_are_cut_to_are_part_of_the_picture() {
        let clipped = || {
            let mut l = DrawList::new();
            l.push_clip(Rect::new(0.0, 0.0, 100.0, 100.0));
            l.rect(Rect::new(10.0, 10.0, 20.0, 20.0), 0xff0000ff, 0.0, None);
            l.pop_clip();
            // (The clip of an element with nothing to draw.)
            l.push_clip(Rect::new(200.0, 0.0, 10.0, 10.0));
            l.pop_clip();
            l
        };
        let key = |l: &DrawList| super::picture_key(l, 400, 240, 2.0);
        let same = key(&clipped());
        assert_eq!(clipped().items[0].clip, 0, "the rect is cut to the first clip");
        let mut unused_moved = clipped();
        unused_moved.clips[1].x = 250.0;
        assert_eq!(key(&unused_moved), same, "an unused clip moved");
        let mut unused_dropped = clipped();
        unused_dropped.clips.pop();
        unused_dropped.clip_rounds.pop();
        assert_eq!(key(&unused_dropped), same, "an unused clip left out");
        let mut used_moved = clipped();
        used_moved.clips[0].w = 15.0;
        assert_ne!(key(&used_moved), same, "the clip the rect is cut to moved");
    }

    /// Every part of a long list is part of the picture, whichever of the hashes side by side reads it, and so is the
    /// items' order; so is the clip of an item that comes after others cut to another.
    #[test]
    fn each_item_of_a_long_list_and_its_place_are_part_of_the_picture() {
        let long = || {
            let mut l = DrawList::new();
            for i in 0..9 {
                l.push_clip(Rect::new(i as f32 / 3.0, 0.0, 100.0, 100.0));
                l.rect(Rect::new(10.0 * i as f32, 10.0, 20.0, 20.0), 0xff0000ff, 0.0, None);
                l.rect(Rect::new(10.0 * i as f32, 40.0, 20.0, 20.0), 0x00ff00ff, 0.0, None);
                l.pop_clip();
            }
            l
        };
        let key = |l: &DrawList| super::picture_key(l, 400, 240, 2.0);
        let same = key(&long());
        assert_eq!(key(&long()), same);
        assert_eq!(long().items.len(), 18);
        let mut seen = std::collections::HashSet::from([same]);
        for i in 0..18 {
            let changes: [fn(&mut Item); 7] = [
                |it| it.rgba ^= 1,
                |it| it.rect.x += 0.5,
                |it| it.rect.h += 0.5,
                |it| it.uv.w += 0.5,
                |it| it.radius += 0.5,
                |it| it.thickness += 0.5,
                |it| it.texture += 1,
            ];
            for change in changes {
                let mut l = long();
                change(&mut l.items[i]);
                assert!(seen.insert(key(&l)), "item {i}");
            }
        }
        for i in 0..17 {
            let mut l = long();
            l.items.swap(i, i + 1);
            assert!(seen.insert(key(&l)), "items {i} and {} in the other order", i + 1);
        }
        for i in 0..9 {
            let mut l = long();
            l.clips[i].h -= 1.0;
            assert!(seen.insert(key(&l)), "clip {i}");
        }
    }

    #[test]
    fn startup_release_waits_for_the_last_present() {
        let mut frames = super::SlowPresents::default();
        let start = std::time::Instant::now();
        let ms = std::time::Duration::from_millis;
        assert_eq!(frames.startup_release(), None);
        frames.presented(start);
        let deadline = frames.startup_release().unwrap();
        assert!(deadline > start + ms(100));
        frames.presented(start + ms(80));
        assert_eq!(frames.startup_release(), Some(deadline + ms(80)));
    }

    /// Frames every 500 ms after a burst are rare after three seconds, said once; a burst, then rare frames again, says
    /// it again; frames 60 ms apart never are.
    #[test]
    fn frames_become_rare_after_three_seconds_of_wide_gaps() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut s = super::SlowPresents::default();
        // A burst: ten frames 16 ms apart, then a frame every 500 ms.
        let said = |s: &mut super::SlowPresents, times: &[u64]| times.iter().filter(|&&t| s.presented(at(t))).count();
        assert_eq!(said(&mut s, &(0..10).map(|i| i * 16).collect::<Vec<_>>()), 0, "a burst");
        let slow: Vec<u64> = (1..=10).map(|i| 144 + i * 500).collect();
        let first_said = slow.iter().position(|&t| s.presented(at(t)));
        // (From the burst's last frame, 144 ms: three seconds is the sixth frame after it.)
        assert_eq!(first_said, Some(5));
        assert_eq!(said(&mut s, &[5644, 6144, 6644]), 0, "said once per slow stretch");
        assert_eq!(said(&mut s, &[6700, 6750, 6800]), 0, "a burst again");
        assert_eq!(said(&mut s, &(1..=8).map(|i| 6800 + i * 500).collect::<Vec<_>>()), 1, "rare again");
        let mut busy = super::SlowPresents::default();
        assert_eq!(said(&mut busy, &(0..100).map(|i| i * 60).collect::<Vec<_>>()), 0, "frames 60 ms apart");
        assert!(busy.since_last(at(5990)) >= Duration::from_millis(50));
        assert_eq!(super::SlowPresents::default().since_last(t0), Duration::MAX);
    }

    /// The change trace names the clip tables when they differ, whether an item is cut to the first one that differs.
    #[test]
    fn the_change_trace_says_which_clip_differs() {
        let mut before = DrawList::new();
        before.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
        before.pop_clip();
        let mut after = DrawList::new();
        after.push_clip(Rect::new(0.0, 0.0, 12.0, 10.0));
        after.pop_clip();
        let said = super::list_changes(&before, &after);
        assert!(said.starts_with("0 of 0 items"), "{said}");
        assert!(said.contains("clips differ (1 -> 1, first at [0], unused)"), "{said}");
    }
}

#[cfg(test)]
mod tests {
    /// The tests that point LILYFRAME_APPROVALS at a file of their own, one at a time.
    static APPROVALS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A key an input method had is told as its own, before what it did, and again as itself when it does what it does
    /// too; every other key, and one a page host was told as such already, is left as it came.
    #[test]
    fn a_key_an_input_method_had_is_told_as_its_own() {
        use super::{Composing, Event, input_method_keys};
        let key = |k: i32| Event::Key(k, 1, 0);
        let its = |k: i32| Event::Compose(Composing::Key { key: k, action: 1, mods: 0 });
        let mark = |t: &str| Event::Compose(Composing::Mark { text: t.into(), from: 1, count: 0 });
        let commit = |t: &str| Event::Compose(Composing::Commit { text: t.into() });
        let up = Event::Key(69, 0, 0);
        // A dead key, then its letter.
        assert_eq!(
            input_method_keys(vec![key(91), mark("^"), key(69), commit("ê"), up.clone()]),
            [its(91), mark("^"), its(69), commit("ê"), up.clone()]
        );
        // An arrow after an accent that waited: the accent, then the arrow. A letter held under its accents: kept.
        assert_eq!(input_method_keys(vec![key(263), commit("^"), Event::KeyToo]), [its(263), commit("^"), key(263)]);
        assert_eq!(input_method_keys(vec![key(69), Event::Char(101), key(69), Event::KeyTaken, up.clone()]), [key(69), Event::Char(101), its(69), up]);
        // Told already, and nothing of an input method's.
        let told = vec![key(65), Event::Char(97), its(91), mark("^"), key(262), its(69), commit("ê")];
        assert_eq!(input_method_keys(told.clone()), told);
        let plain = vec![key(65), Event::Char(97), Event::Leave];
        assert_eq!(input_method_keys(plain.clone()), plain);
    }

    /// A scripted step may run once its wait is over and `--steps-after` has passed, whichever is later: the loop wakes
    /// then (a quiet page left it to the heartbeat, up to 5 s late, which a timing made of steps measured).
    #[test]
    fn a_step_wakes_the_loop_when_its_wait_ends() {
        use std::time::{Duration, Instant};
        let started = Instant::now();
        let wait = started + Duration::from_millis(250);
        assert_eq!(super::step_wake_at(wait, started, 0.0), wait);
        assert_eq!(super::step_wake_at(wait, started, 1000.0), started + Duration::from_secs(1));
        assert_eq!(super::step_wake_at(started, started, -5.0), started, "no negative delay");
    }

    /// `--grant project`'s access: only with the frog given (`--project-frog`, absolute, named frog) and a mode that is
    /// one; froglet_world grants it to an app's page only (froglet_logic_runs_only_when_granted_and_from_its_site).
    #[test]
    fn the_project_grant_needs_the_frog_to_run() {
        let dir = std::env::temp_dir().join(format!("froglight-project-args-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let frog = dir.join(if cfg!(windows) { "frog.exe" } else { "frog" });
        std::fs::write(&frog, b"").unwrap();
        let none = super::ProjectWindowArgs::default();
        assert!(none.access().is_none(), "granted without --project-frog");
        let relative = super::ProjectWindowArgs { frog: Some("frog".into()), ..Default::default() };
        assert!(relative.access().is_none(), "granted a relative frog");
        let mut given = super::ProjectWindowArgs {
            frog: Some(frog.to_string_lossy().into_owned()),
            directory: Some(dir.to_string_lossy().into_owned()),
            mode: Some("sideways".into()),
            ..Default::default()
        };
        assert!(given.access().is_none(), "granted an unknown mode");
        given.mode = Some("config".into());
        assert!(given.access().is_some());
        let other = dir.join(if cfg!(windows) { "powershell.exe" } else { "sh" });
        std::fs::write(&other, b"").unwrap();
        given.frog = Some(other.to_string_lossy().into_owned());
        assert!(given.access().is_none(), "granted another program");
    }

    /// `--grant project` is refused without the grant, without `--app`, without the frog to run, and for any program
    /// that is not a file named frog; it never reaches a folder other than the one given.
    #[test]
    fn the_project_grant_is_refused_without_the_grant_the_app_or_the_frog() {
        let dir = std::env::temp_dir().join(format!("froglight-project-grant-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let frog = dir.join(if cfg!(windows) { "frog.exe" } else { "frog" });
        std::fs::write(&frog, b"").unwrap();
        let window = super::ProjectWindowArgs {
            frog: Some(frog.to_string_lossy().into_owned()),
            directory: Some(dir.to_string_lossy().into_owned()),
            mode: Some("config".into()),
            ..Default::default()
        };
        let granted = lilyframe_host::grants::Grants { project: true, ..Default::default() };
        let not_granted = lilyframe_host::grants::Grants::default();
        assert!(super::project_access(&granted, true, Some(&window)).is_some(), "an app granted project, given a frog");
        assert!(super::project_access(&not_granted, true, Some(&window)).is_none(), "refused without --grant project");
        assert!(super::project_access(&granted, false, Some(&window)).is_none(), "refused without --app");
        assert!(super::project_access(&granted, true, None).is_none(), "refused without --project-frog");
        assert!(super::project_access(&granted, true, Some(&super::ProjectWindowArgs::default())).is_none());
        let other = super::ProjectWindowArgs { frog: Some(dir.join("sh.exe").to_string_lossy().into_owned()), ..window.clone() };
        assert!(super::project_access(&granted, true, Some(&other)).is_none(), "another program");
        let missing_dir = super::ProjectWindowArgs { directory: Some(dir.join("nowhere").to_string_lossy().into_owned()), ..window.clone() };
        assert!(super::project_access(&granted, true, Some(&missing_dir)).is_none(), "a folder that does not exist");
        let dashed = super::ProjectWindowArgs { folder: "--evil".into(), ..window.clone() };
        assert!(super::project_access(&granted, true, Some(&dashed)).is_none(), "a folder that is an option");
        // Only `project` by name grants it: the other grants (and all of them) do not.
        let others = lilyframe_host::grants::Grants { system: true, froglet_native: true, pty: true, ..Default::default() };
        assert!(super::project_access(&others, true, Some(&window)).is_none(), "granted by the other grants");
        assert!(super::project_access(&others, false, Some(&window)).is_none());
        assert!(super::project_access(&not_granted, false, Some(&window)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `--grant unbound` is refused without the grant, without `--app`, without the launcher, and for a launcher that is
    /// not an existing absolute script; granted with all of them.
    #[test]
    fn the_unbound_grant_needs_the_app_and_the_launcher() {
        let dir = std::env::temp_dir().join(format!("froglight-unbound-grant-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let launcher = dir.join("unbound-electron.js");
        std::fs::write(&launcher, b"").unwrap();
        let node = dir.join(if cfg!(windows) { "node.exe" } else { "node" });
        std::fs::write(&node, b"").unwrap();
        let given = super::UnboundArgs {
            launcher: Some(launcher.to_string_lossy().into_owned()),
            node: Some(node.to_string_lossy().into_owned()),
        };
        let granted = lilyframe_host::grants::Grants { unbound: true, ..Default::default() };
        let not_granted = lilyframe_host::grants::Grants::default();
        let access = super::unbound_access(&granted, true, Some(&given)).expect("an app granted unbound, given a launcher");
        assert_eq!(access.node(), node.as_path());
        assert!(super::unbound_access(&not_granted, true, Some(&given)).is_none(), "refused without --grant unbound");
        assert!(super::unbound_access(&granted, false, Some(&given)).is_none(), "refused without --app");
        assert!(super::unbound_access(&granted, true, None).is_none());
        assert!(super::unbound_access(&granted, true, Some(&super::UnboundArgs::default())).is_none(), "refused without --unbound-launcher");
        let relative = super::UnboundArgs { launcher: Some("unbound-electron.js".into()), ..given.clone() };
        assert!(super::unbound_access(&granted, true, Some(&relative)).is_none(), "a relative launcher");
        let not_script = super::UnboundArgs { launcher: Some(node.to_string_lossy().into_owned()), ..given.clone() };
        assert!(super::unbound_access(&granted, true, Some(&not_script)).is_none(), "a program, not the launcher's script");
        let others = lilyframe_host::grants::Grants { system: true, project: true, froglet_native: true, node: true, ..Default::default() };
        assert!(super::unbound_access(&others, true, Some(&given)).is_none(), "granted by the other grants");
        drop(access);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What `--project-*` options give the access: the mode (new when not said), the folder it runs in (the process's
    /// when not said), the new project's folder, the name, whether a project is open (`--project-root`); each is
    /// read back from the page's `context`, and an option that is not one grants nothing.
    #[test]
    fn the_project_options_are_what_the_page_is_told() {
        let dir = std::env::temp_dir().join(format!("froglight-project-context-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let frog = dir.join(if cfg!(windows) { "frog.exe" } else { "frog" });
        std::fs::write(&frog, b"").unwrap();
        let file = dir.join("a-file");
        std::fs::write(&file, b"").unwrap();
        let context = |window: &super::ProjectWindowArgs| {
            let mut access = window.access()?;
            let text = lilyframe_host::froglet::project::operate(&mut access, "context", "").unwrap();
            lilyframe_host::json::parse(&text)
        };
        let field = |json: &lilyframe_host::json::Json, key: &str| json.get(key).and_then(|v| v.str()).map(str::to_owned);
        let base = super::ProjectWindowArgs {
            frog: Some(frog.to_string_lossy().into_owned()),
            directory: Some(dir.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let said = context(&base).unwrap();
        assert_eq!(field(&said, "mode").as_deref(), Some("new"), "a window with no mode creates");
        assert_eq!(field(&said, "directory"), Some(dir.to_string_lossy().into_owned()));
        assert_eq!((field(&said, "folder").as_deref(), field(&said, "name").as_deref()), (Some(""), Some("")));
        assert_eq!(said.get("project").and_then(|p| p.boolean()), Some(false));
        let full = super::ProjectWindowArgs {
            mode: Some("browse".into()),
            folder: "demo".into(),
            name: "Demo".into(),
            root: Some(dir.to_string_lossy().into_owned()),
            result: Some(dir.join("result.jsonl").to_string_lossy().into_owned()),
            ..base.clone()
        };
        let said = context(&full).unwrap();
        assert_eq!(field(&said, "mode").as_deref(), Some("browse"));
        assert_eq!((field(&said, "folder").as_deref(), field(&said, "name").as_deref()), (Some("demo"), Some("Demo")));
        assert_eq!(said.get("project").and_then(|p| p.boolean()), Some(true), "the browser was opened in a project");
        for mode in ["new", "config", "browse"] {
            let window = super::ProjectWindowArgs { mode: Some(mode.into()), ..base.clone() };
            assert_eq!(field(&context(&window).unwrap(), "mode").as_deref(), Some(mode));
        }
        for mode in ["", "New", "CONFIG", "x", "browse ", "create"] {
            let window = super::ProjectWindowArgs { mode: Some(mode.into()), ..base.clone() };
            assert!(window.access().is_none(), "{mode:?}");
        }
        let here = super::ProjectWindowArgs { directory: None, ..base.clone() };
        assert_eq!(field(&context(&here).unwrap(), "directory"), Some(std::env::current_dir().unwrap().to_string_lossy().into_owned()));
        for root in [file.to_string_lossy().into_owned(), "relative".to_owned(), dir.join("nowhere").to_string_lossy().into_owned()] {
            let window = super::ProjectWindowArgs { root: Some(root.clone()), ..base.clone() };
            assert!(window.access().is_none(), "a project root that is not a folder: {root}");
        }
        for directory in [file.to_string_lossy().into_owned(), "relative".to_owned()] {
            let window = super::ProjectWindowArgs { directory: Some(directory.clone()), ..base.clone() };
            assert!(window.access().is_none(), "a folder that is not one: {directory}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The result file the launcher gave (`--project-result`) is where a successful run is written (Unix: a stand-in
    /// frog; on Windows frog's own window tests run the real one).
    #[cfg(unix)]
    #[test]
    fn a_successful_run_is_written_to_the_result_file_the_launcher_gave() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("froglight-project-result-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let frog = dir.join("frog");
        std::fs::write(&frog, "#!/bin/sh\ncat\n").unwrap();
        std::fs::set_permissions(&frog, std::fs::Permissions::from_mode(0o755)).unwrap();
        let result = dir.join("result.jsonl");
        let window = super::ProjectWindowArgs {
            frog: Some(frog.to_string_lossy().into_owned()),
            directory: Some(dir.to_string_lossy().into_owned()),
            mode: Some("config".into()),
            result: Some(result.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let mut access = window.access().unwrap();
        lilyframe_host::froglet::project::operate(&mut access, "apply", "[1]").unwrap();
        let text = std::fs::read_to_string(&result).unwrap();
        assert!(text.contains("\"verb\":\"apply\"") && text.contains("\"input\":\"[1]\""), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `--electron`: the page's network an Electron renderer's (every origin, the local network, no web page's limits).
    /// A page's Froglet logic is native code: it runs only with `froglet-native`, even with a working library in its
    /// site's `.lily/froglet`, and only from its site's own folder. The library: `LFH_FROGLET_LIB` (a logic.dll built
    /// from examples/FrogletPageLogic: `frog build --lib logic.flet --cc gcc`); skipped without it.
    #[test]
    fn froglet_logic_runs_only_when_granted_and_from_its_site() {
        let Some(lib) = std::env::var_os("LFH_FROGLET_LIB").map(std::path::PathBuf::from) else {
            eprintln!("LFH_FROGLET_LIB not set: skipped");
            return;
        };
        let script = lilyframe_host::froglet::Script { src: "logic.flet".into(), prefix: "logic".into() };
        let site = std::env::temp_dir().join(format!("froglight-froglet-grant-{}", std::process::id()));
        let path = lilyframe_host::froglet::library_path(&site, &script);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(&lib, &path).unwrap();
        let site_text = site.to_string_lossy().into_owned();
        let none = lilyframe_host::grants::Grants::default();
        assert!(super::froglet_world(&script, Some(&site_text), &none, None, true, None).is_none(), "ran without froglet-native");
        let granted = lilyframe_host::grants::Grants { froglet_native: true, ..Default::default() };
        assert!(super::froglet_world(&script, None, &granted, None, true, None).is_none(), "ran without a site");
        let world = super::froglet_world(&script, Some(&site_text), &granted, None, true, None);
        assert!(world.as_ref().is_some_and(|w| !w.system_granted()), "the granted logic of a site did not run, or reads the machine");
        drop(world);
        // `--fletvm-only`: never that native library, whether the user granted it or not; no bytecode here, no logic.
        for grants in [&none, &granted] {
            let world = super::froglet_world_on(Some("no-runner"), true, &script, Some(&site_text), grants, None, true, None);
            assert!(world.is_none(), "native code ran where only bytecode may");
        }
        // `system` with `froglet-native`: the machine is read by an app (--app) only, never by a site's page.
        let both = lilyframe_host::grants::Grants { froglet_native: true, system: true, ..Default::default() };
        let page = super::froglet_world(&script, Some(&site_text), &both, None, false, None);
        assert!(page.as_ref().is_some_and(|w| !w.system_granted()), "a site's page reads the machine");
        drop(page);
        let app = super::froglet_world(&script, Some(&site_text), &both, None, true, None);
        assert!(app.as_ref().is_some_and(|w| w.system_granted()), "the app was not granted the machine");
        drop(app);
        // `system` alone is not `froglet-native`: no logic runs, so nothing reads the processes.
        let system_only = lilyframe_host::grants::Grants { system: true, ..Default::default() };
        assert!(super::froglet_world(&script, Some(&site_text), &system_only, None, true, None).is_none(), "ran with system alone");
        // `project`: an app's page, with the frog to run, only.
        let frog = site.join(if cfg!(windows) { "frog.exe" } else { "frog" });
        std::fs::write(&frog, b"").unwrap();
        let window = super::ProjectWindowArgs {
            frog: Some(frog.to_string_lossy().into_owned()),
            directory: Some(site_text.clone()),
            ..Default::default()
        };
        let project = lilyframe_host::grants::Grants { froglet_native: true, project: true, ..Default::default() };
        let page = super::froglet_world(&script, Some(&site_text), &project, None, false, Some(&window));
        assert!(page.as_ref().is_some_and(|w| !w.project_granted()), "a site's page runs frog");
        drop(page);
        let app = super::froglet_world(&script, Some(&site_text), &project, None, true, Some(&window));
        assert!(app.as_ref().is_some_and(|w| w.project_granted() && !w.system_granted()), "the app was not granted project");
        drop(app);
        let unnamed = super::froglet_world(&script, Some(&site_text), &project, None, true, None);
        assert!(unnamed.as_ref().is_some_and(|w| !w.project_granted()), "granted project without the frog to run");
        drop(unnamed);
        let not_granted = super::froglet_world(&script, Some(&site_text), &granted, None, true, Some(&window));
        assert!(not_granted.as_ref().is_some_and(|w| !w.project_granted()), "ran frog without the grant");
        drop(not_granted);
        // The same library in a folder that holds what a server answered (an Electron window's spool, marked by its
        // INIT): not run, granted or not.
        let mirror = std::env::temp_dir().join(format!("froglight-froglet-mirror-{}", std::process::id()));
        let mirrored = lilyframe_host::froglet::library_path(&mirror, &script);
        std::fs::create_dir_all(mirrored.parent().unwrap()).unwrap();
        std::fs::copy(&lib, &mirrored).unwrap();
        lilyframe_host::froglet::mark_mirror(&mirror);
        let mirror_text = mirror.to_string_lossy().into_owned();
        assert!(super::froglet_world(&script, Some(&mirror_text), &granted, None, true, None).is_none(), "ran from a server's bytes");
        let _ = std::fs::remove_dir_all(&mirror);
        // A prefix that is no lower-case C identifier names no library, granted or not.
        let outside = lilyframe_host::froglet::Script { src: "../../logic.flet".into(), prefix: "Logic".into() };
        assert!(super::froglet_world(&outside, Some(&site_text), &granted, None, true, None).is_none(), "an upper-case prefix");
        let _ = std::fs::remove_dir_all(&site);
    }

    #[test]
    fn only_direct_local_electron_documents_can_open_early() {
        let eligible = |s| super::local_electron_init(&lilyframe_host::json::parse(s).unwrap());
        assert!(eligible(r#"{"url":"file:///app/index.html","network":false}"#));
        assert!(eligible(r#"{"url":"vscode-file://vscode-app/out/workbench.html","network":false,"schemeSite":null}"#));
        assert!(!eligible(r#"{"url":"app://app/path","network":false,"schemeSite":{"root":"/tmp/spool"}}"#));
        assert!(!eligible(r#"{"url":"file:///app/index.html","network":true}"#));
        assert!(!eligible(r#"{"url":"https://example.org/","network":false}"#));
        assert!(!eligible(r#"{"url":"app://app/path"}"#));
    }

    #[test]
    fn an_electron_page_has_the_network_of_a_renderer() {
        let line = super::capabilities(&lilyframe_host::grants::Grants::default(), Some(super::ELECTRON_NET));
        assert_eq!(line.trim(), "capability net * localNetwork=true maxResponseBytes=17179869184 idleTimeoutMs=3600000");
    }

    #[test]
    fn select_all_uses_the_platform_shortcut() {
        use super::{key_code, keys, playwright_chord};
        let a = key_code("a").unwrap();
        let select = if cfg!(target_os = "macos") { keys::MOD_SUPER } else { keys::MOD_CONTROL };
        assert_eq!(playwright_chord("ControlOrMeta+A"), Some((a, select)));
        assert_eq!(playwright_chord("Control+A"), Some((a, keys::MOD_CONTROL)));
        assert_eq!(playwright_chord("Meta+A"), Some((a, keys::MOD_SUPER)));
    }

    /// `--key`/`--chord`: each part a modifier (cmd, option… as macOS names them too) or the one key.
    #[test]
    fn a_chord_names_its_modifiers_and_one_key() {
        use super::{chord_of, key_code, keys};
        let p = key_code("p").unwrap();
        assert_eq!(chord_of("cmd+p"), Ok((p, keys::MOD_SUPER)));
        assert_eq!(chord_of("meta+p"), Ok((p, keys::MOD_SUPER)));
        assert_eq!(chord_of("Ctrl+Shift+P"), Ok((p, keys::MOD_CONTROL | keys::MOD_SHIFT)));
        assert_eq!(chord_of("option+p"), Ok((p, keys::MOD_ALT)));
        assert_eq!(chord_of("enter"), Ok((key_code("enter").unwrap(), 0)));
        assert!(chord_of("hyper+p").unwrap_err().contains("'hyper'"), "an unknown name is an error, not dropped");
        assert!(chord_of("a+b").is_err(), "two keys");
        assert!(chord_of("cmd+shift").is_err(), "no key");
    }

    /// A scenario's last `--wait` is part of it: the steps are over only once it has passed (a capture after
    /// `--key enter --wait 3000` was taken 5 ms after the key).
    #[test]
    fn a_last_wait_ends_the_steps_when_it_is_over() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let later = now + Duration::from_millis(3000);
        assert!(!super::steps_finished(2, 3, now, now), "a step still to run");
        assert!(!super::steps_finished(3, 3, now, later), "the last wait not over");
        assert!(super::steps_finished(3, 3, later, later));
        assert!(super::steps_finished(0, 0, now, now), "no steps at all");
    }

    /// N1 of the host-live check (2026-11-26): `--site` as typed is made whole before anything takes it for a root.
    #[test]
    fn a_site_typed_relative_is_made_whole() {
        let here = std::env::current_dir().unwrap();
        for typed in ["demo", "./demo", "sub/demo"] {
            let whole = super::whole_site(typed.to_string());
            assert!(std::path::Path::new(&whole).is_absolute(), "{typed}: {whole}");
            assert!(lilyframe_host::files::site_root(&whole).is_some(), "{typed}: {whole} is a site's root");
            assert!(lilyframe_host::files::site_root(typed).is_none(), "{typed} as typed is none");
        }
        assert_eq!(std::path::PathBuf::from(super::whole_site("demo".into())), here.join("demo"));
        assert_eq!(std::path::PathBuf::from(super::whole_site(".".into())).components().count(), here.components().count());
        // A whole folder stays what it is.
        let whole = here.join("demo").to_string_lossy().into_owned();
        assert_eq!(super::whole_site(whole.clone()), whole);
    }

    /// N1 (the video's counter-check, 2026-11-25): a bundle's own word on its site (`meta["site"]`: a share, a drive's
    /// root) is never a root: its iframes' pages are read from the bundle's folder, and without --site nothing else is
    /// the site (the bundle's page has none, and no grant comes from the bundle).
    #[test]
    fn a_bundles_site_is_never_its_own_word() {
        let bundle = std::env::temp_dir().join(format!("froglight-bundle-{}", std::process::id())).join("page.lfb");
        let folder = bundle.parent().unwrap().to_string_lossy().replace('/', r"\");
        for claimed in [r"\\attacker.example\share", "D:\\", "C:/Windows/System32", "//attacker.example/share/x"] {
            let meta = std::collections::HashMap::from([("site".to_string(), claimed.to_string())]);
            let site = super::frame_site(None, "index.html", &bundle.to_string_lossy(), &meta).unwrap();
            assert_eq!((site.root.as_str(), site.directory.as_str()), (folder.as_str(), folder.as_str()), "{claimed}");
        }
        // --site, the host's word, is the site.
        let meta = std::collections::HashMap::from([("site".to_string(), r"\\attacker.example\share".to_string())]);
        // (Whole, in the form the host's paths take.)
        let (site, expected) = if cfg!(windows) { ("C:/sites/app", r"C:\sites\app") } else { ("/sites/app", r"\sites\app") };
        assert_eq!(super::frame_site(Some(site), "index.html", &bundle.to_string_lossy(), &meta).unwrap().root, expected);
    }

    /// R1 (the host-live audit's check, 2026-11-25): a bundle named by its file name alone has the folder the program
    /// runs in as its site, whole (`.` was the drive's root to the host's paths: its iframes read any file of the
    /// drive); a relative --site likewise; a drive's root is no site.
    #[test]
    fn a_site_is_a_whole_folder_never_a_relative_one() {
        const SEP: char = '\\';
        let none = std::collections::HashMap::new();
        let here = std::env::current_dir().unwrap().to_string_lossy().into_owned();
        let here = here.strip_prefix(r"\\?\").unwrap_or(&here).trim_end_matches(SEP).replace('/', r"\");
        for bundle in ["page.lfb", "./page.lfb", r".\page.lfb"] {
            let site = super::frame_site(None, "index.html", bundle, &none).expect(bundle);
            assert_eq!((site.root.trim_end_matches(SEP), site.directory.trim_end_matches(SEP)), (here.as_str(), here.as_str()), "{bundle}");
            assert!(lilyframe_host::files::site_root(&site.root).is_some());
        }
        let below = super::frame_site(Some("pages"), "docs/a.html", "page.lfb", &none).unwrap();
        assert_eq!(below.root, format!("{here}{SEP}pages"));
        assert_eq!(below.directory.replace('/', r"\"), format!("{here}{SEP}pages{SEP}docs"));
        // A drive's root, as a bundle's folder or as --site: no site at all (nothing is read for its iframes).
        let (drive, sep) = if cfg!(windows) { (&here[..2], SEP) } else { ("", '/') };
        assert!(super::frame_site(None, "index.html", &format!("{drive}{sep}page.lfb"), &none).is_none());
        for site in [format!("{drive}{sep}"), format!("{drive}/"), sep.to_string(), "/".to_string()] {
            assert!(super::frame_site(Some(&site), "index.html", "page.lfb", &none).is_none(), "{site}");
        }
    }

    #[test]
    fn the_network_is_the_approved_manifests_then_the_options() {
        let root = std::env::temp_dir().join(format!("froglight-caps-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(lilyframe_host::project::MANIFEST), "dependency lilyframe_jsbridge 1\ncapability net https://marketplace.visualstudio.com\n").unwrap();
        let approved = lilyframe_host::grants::Grants::requested_by_manifest(&std::fs::read_to_string(root.join(lilyframe_host::project::MANIFEST)).unwrap(), &root).unwrap();
        let none = lilyframe_host::grants::Grants::none();
        let manifest = super::capabilities(&approved, None);
        assert_eq!(manifest, "capability net https://marketplace.visualstudio.com\n", "rebuilt, not the manifest's text");
        // (The bridge takes the last line for a capability: off wins over the manifest.)
        assert!(super::capabilities(&approved, Some("off")).ends_with("\ncapability net off\n"));
        assert!(super::capabilities(&approved, Some("https://a.test, https://b.test")).ends_with("\ncapability net https://a.test https://b.test\n"));
        assert_eq!(super::capabilities(&none, None).trim(), "");
        assert_eq!(super::capabilities(&none, Some("*")).trim(), "capability net *");
        let grant = lilyframe_host::grants::Grants::parse_option("pty,clipboard-read").unwrap();
        assert_eq!(super::capabilities(&grant, None), "capability pty\ncapability clipboard-read\n");
        // --net-local: the loopback's ports added to the net line that stands, else a line of their own.
        let local = |net: Option<&str>, grants: &lilyframe_host::grants::Grants| super::with_net_local(super::capabilities(grants, net), &[8770, 8771]);
        assert_eq!(local(None, &none).trim(), "capability net loopbackPorts=8770,8771");
        assert!(local(None, &approved).ends_with("capability net https://marketplace.visualstudio.com loopbackPorts=8770,8771\n"));
        assert!(local(Some("*"), &none).ends_with("capability net * loopbackPorts=8770,8771\n"));
        assert!(local(Some("off"), &approved).ends_with("\ncapability net off\n\ncapability net loopbackPorts=8770,8771\n"));
        assert_eq!(local(None, &grant), "capability pty\ncapability clipboard-read\n\ncapability net loopbackPorts=8770,8771\n");
        assert_eq!(super::with_net_local(super::capabilities(&none, None), &[]), "");
        assert_eq!(super::net_local_ports("8770, 8771").unwrap(), vec![8770, 8771]);
        for bad in ["", "0", "65536", "http://127.0.0.1:8770", "8770;8771"] {
            assert!(super::net_local_ports(bad).is_err(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The network audit's C1 and the security audit's C4 (2026-11-25): two text files put in a folder the content sits in
    /// (Downloads), a manifest asking for the whole network and the local one, and a package naming a library elsewhere,
    /// give a page nothing: no project is read beside the content, a project named but not approved grants nothing,
    /// approved it never grants the local network, and its package's library outside its folder is not taken.
    #[test]
    fn two_files_in_downloads_grant_nothing() {
        let downloads = std::env::temp_dir().join(format!("froglight-downloads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&downloads);
        let page = downloads.join("some-page");
        std::fs::create_dir_all(&page).unwrap();
        std::fs::write(page.join("index.html"), "<script>fetch('http://127.0.0.1:8080/')</script>").unwrap();
        std::fs::write(downloads.join(lilyframe_host::project::MANIFEST), "dependency lilyframe_jsbridge 1\ncapability net * localNetwork=true\ncapability pty\n").unwrap();
        let package = downloads.join(".frog").join("packages").join("lilyframe_jsbridge");
        std::fs::create_dir_all(&package).unwrap();
        let elsewhere = downloads.join("elsewhere").join(lilyframe_host::project::library_file("lilyframe_jsbridge"));
        std::fs::create_dir_all(elsewhere.parent().unwrap()).unwrap();
        std::fs::write(&elsewhere, b"MZ").unwrap();
        std::fs::write(
            package.join(lilyframe_host::project::MANIFEST),
            format!("native lilyframe_jsbridge {} {}\n", lilyframe_host::project::platform(), elsewhere.display()),
        )
        .unwrap();
        let _one = APPROVALS.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY (edition 2024): only this test reads the variable.
        unsafe { std::env::set_var("LILYFRAME_APPROVALS", downloads.join("approvals.txt")) };
        // No --project: nothing beside the content is read (FrogLight's run reads modules from --project only).
        let (approved, _) = super::manifest_approval(None, false, |_, _| panic!("asked"));
        assert!(!approved);
        // --project on it, a run that cannot ask: nothing granted.
        let (approved, requested) = super::manifest_approval(Some(&downloads), false, |_, _| panic!("asked"));
        assert!(!approved);
        let mut grants = lilyframe_host::grants::Grants::none();
        if approved {
            grants.merge(&requested);
        }
        assert_eq!(super::capabilities(&grants, None), "");
        // Approved: its network, never the local network.
        let request = "capability net * localNetwork=true\ncapability pty";
        lilyframe_host::approvals::remember(&downloads, request, true).unwrap();
        let (approved, requested) = super::manifest_approval(Some(&downloads), false, |_, _| panic!("asked"));
        assert!(approved);
        let text = super::capabilities(&requested, None);
        assert_eq!(text, "capability pty\ncapability net *\n");
        assert!(!text.to_ascii_lowercase().contains("localnetwork"));
        // Its package's library is outside its folder: none is taken (the application's own copy is used).
        let modules = lilyframe_host::project::load_project(&downloads, &[lilyframe_host::project::JSBRIDGE]);
        assert_eq!(modules.get(lilyframe_host::project::JSBRIDGE).and_then(|m| m.native.clone()), None);
        unsafe { std::env::remove_var("LILYFRAME_APPROVALS") };
        let _ = std::fs::remove_dir_all(&downloads);
    }

    /// C4 (audit 2026-11-25): a manifest beside the content (or above it) is a request: without the user's approval
    /// nothing it asks for is granted, and a run that cannot ask grants nothing.
    #[test]
    fn a_manifest_is_granted_only_once_approved() {
        let root = std::env::temp_dir().join(format!("froglight-approval-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let _one = APPROVALS.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY (edition 2024): only this test reads the variable.
        unsafe { std::env::set_var("LILYFRAME_APPROVALS", root.join("approvals.txt")) };
        std::fs::write(root.join(lilyframe_host::project::MANIFEST), "capability pty\ncapability net *\n").unwrap();
        let (approved, requested) = super::manifest_approval(Some(&root), false, |_, _| panic!("asked"));
        assert!(!approved && requested.pty, "not asked, not granted");
        lilyframe_host::approvals::remember(&root, "capability pty\ncapability net *", true).unwrap();
        assert!(super::manifest_approval(Some(&root), false, |_, _| panic!("asked")).0, "approved before");
        std::fs::write(root.join(lilyframe_host::project::MANIFEST), "capability pty\ncapability net *\ncapability node\n").unwrap();
        assert!(!super::manifest_approval(Some(&root), false, |_, _| panic!("asked")).0, "asking for more is a new request");
        // Nobody could be asked: refused for this run, and asked again at the next, whose answer is kept.
        let mut asked = String::new();
        let mut answers = |answer: Option<bool>| {
            super::manifest_approval(Some(&root), true, |_, text| {
                asked.push_str(text);
                answer
            })
            .0
        };
        assert!(!answers(None) && answers(Some(true)));
        assert!(super::manifest_approval(Some(&root), true, |_, _| panic!("asked again")).0);
        assert_eq!(asked.matches("The application in").count(), 2, "{asked}");
        std::fs::write(root.join(lilyframe_host::project::MANIFEST), "capability pty\n").unwrap();
        assert!(!super::manifest_approval(Some(&root), true, |_, _| Some(false)).0);
        assert!(!super::manifest_approval(Some(&root), true, |_, _| panic!("asked again")).0, "a refusal the user gave is kept");
        unsafe { std::env::remove_var("LILYFRAME_APPROVALS") };
        let _ = std::fs::remove_dir_all(&root);
    }
}
