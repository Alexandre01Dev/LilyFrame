// FrogLight on Android: what an app's process needs that a desktop's command line gives (LILYFRAME_MOBILE_PLAN.md §5).
//
// An Android app has no `main` and no command line: its activity (the shell, native/froglight/android/shell.cpp, a
// NativeActivity) loads this crate built as a library (native/froglight/android/Cargo.toml, `froglight_android`) and
// runs `froglight_android_run` on a thread of its own, the render thread, with the arguments FrogLight would have had
// (`--site <folder> --page index.html`). FrogLight's `main` then runs as on a desktop, with three differences:
// - the window: the system gives the activity one surface (an ANativeWindow), which the shell hands to the engine
//   (`native_window_create`, FrogEngine-CPP's engine_native.cpp) when FrogLight asks for its window (`create_window`);
// - the fingers: the engine reports touches (`window_set_touch_callback`, in points), which become here what FrogLight
//   already knows from a desktop: a tap a click, a drag a trackpad's precise scroll (with a fling as the system's momentum
//   after it), two fingers a pinch;
// - another page (a link to another site, `window.open`): a phone's app does not start its own process again; FrogLight's
//   window is closed, and FrogLight runs again in this process, on the same surface, with the new page's arguments
//   (`restart`).
//
// Everything here runs on the render thread (the engine delivers its touches from `window_poll_events`), save
// `froglight_android_run`'s caller, the shell.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_char};
use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, AtomicPtr, Ordering};
use std::time::{Duration, Instant};

use lilyframe_host::draw::{DrawList, Rect};

use crate::engine::{self, Engine, c};
use crate::{Event, push};

/// What the shell gives FrogLight (shell.cpp's `FrogLightHost`, the same layout).
#[repr(C)]
pub struct Host {
    /// The activity's window as the engine's: waits for a surface, creates the engine's window over it
    /// (`native_window_create`) and gives its id, or -1 when the activity is going away.
    pub make_window: unsafe extern "C" fn(title: *const c_char) -> i32,
    /// FrogLight is done with the window `id` (destroyed): the shell sends the activity's events to no window until the
    /// next `make_window`.
    pub window_gone: unsafe extern "C" fn(id: i32),
    /// The surface's size in points (waiting for the activity to have one): 0, or -1 when the activity is going away.
    pub surface_size: unsafe extern "C" fn(width: *mut i32, height: *mut i32) -> i32,
    /// The system bars' icons dark (1: over a light strip) or light (0), the status bar's and the navigation bar's. Any
    /// thread: the shell applies it on the UI thread.
    pub set_bars: unsafe extern "C" fn(light_status: i32, light_navigation: i32),
    /// The system bars kept (`SystemBars::code`): 0 both shown, 1 the navigation bar hidden (the gesture bar or the three
    /// buttons), 2 both hidden. Any thread: the shell applies it on the UI thread, and the safe area follows (a hidden
    /// bar's inset is 0).
    pub set_system_bars: unsafe extern "C" fn(mode: i32),
}

static HOST: AtomicPtr<Host> = AtomicPtr::new(std::ptr::null_mut());
/// The arguments of the run in progress (`process_args`).
static ARGS: Mutex<Option<Vec<String>>> = Mutex::new(None);
/// The arguments of the run after this one (another page: `restart`).
static NEXT: Mutex<Option<Vec<String>>> = Mutex::new(None);
/// The arguments of the pages shown before this one, the last on top (the Back button's history).
static BACK: Mutex<Vec<Vec<String>>> = Mutex::new(Vec::new());
/// The engine's window FrogLight draws in, or -1.
static WINDOW: AtomicI32 = AtomicI32::new(-1);

/// Text input follows the *editable* field after DOM events, focus and layout
/// have settled. A second tap should bring it back after Android Back.
#[cfg(target_os = "android")]
pub fn sync_text_input(view: &lilyframe_host::view::View, active: &mut bool, tapped: bool) {
    // Let programmatic focus and a hardware keyboard work without popping
    // up the soft keyboard on page load.
    if !tapped && !*active {
        return;
    }
    let editable = view
        .editing_field()
        .and_then(|n| view.page.nodes.get(n))
        .and_then(|n| n.field.as_ref())
        .is_some_and(|f| !f.disabled && !f.read_only);
    if editable == *active && !tapped {
        return;
    }
    let window = WINDOW.load(Ordering::SeqCst);
    if window < 0 || (!editable && !*active) {
        return;
    }
    *active = editable;
    // These optional FrogEngine exports use engine.h's window id, field
    // rectangle (unused by the Android shell), and no retained pointers.
    unsafe {
        if editable {
            if let Some(p) = engine::symbol(b"window_text_input_start\0") {
                let start: unsafe extern "C" fn(i32, i32, i32, i32, i32) = std::mem::transmute(p);
                start(window, 0, 0, 0, 0);
            }
        } else if let Some(p) = engine::symbol(b"window_text_input_stop\0") {
            let stop: unsafe extern "C" fn(i32) = std::mem::transmute(p);
            stop(window);
        }
    }
}

/// The activity's UI mode, before launch and then from the UI thread. ThemeWatch handles changes on the render thread.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "C" fn froglight_android_night(night: i32) {
    lilyframe_host::device::set_android_night(night != 0);
}

/// The shell's entry: runs FrogLight with `argv` (its program's name first), then again for each page it opened in its
/// place, and returns when FrogLight is done (its window closed: the activity finishing). 0, or 1 after a panic.
///
/// # Safety
/// `host` lives as long as the process; `argv` holds `argc` NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn froglight_android_run(host: *const Host, argc: i32, argv: *const *const c_char) -> i32 {
    if host.is_null() {
        return 1;
    }
    HOST.store(host as *mut Host, Ordering::SeqCst);
    let mut args: Vec<String> =
        (0..argc.max(0) as usize).map(|i| unsafe { CStr::from_ptr(*argv.add(i)) }.to_string_lossy().into_owned()).collect();
    loop {
        // The page is laid out at the window's size before the window exists (`--size`, in points): the surface's, as
        // it is now (a restart after a rotation gets the new one).
        let (mut w, mut h) = (0, 0);
        if unsafe { ((*host).surface_size)(&mut w, &mut h) } < 0 {
            return 0;
        }
        if let Some(i) = args.iter().position(|a| a == "--size") {
            args.drain(i..(i + 2).min(args.len()));
        }
        args.extend(["--size".to_owned(), format!("{}x{}", w.max(1), h.max(1))]);
        eprintln!("froglight: run {}", args.join(" "));
        *ARGS.lock().unwrap_or_else(|p| p.into_inner()) = Some(args);
        let result = std::panic::catch_unwind(crate::main);
        let id = WINDOW.swap(-1, Ordering::SeqCst);
        if id >= 0 {
            unsafe { ((*host).window_gone)(id) };
        }
        GESTURE.with(|g| *g.borrow_mut() = Gesture::Idle);
        FLING.with(|f| f.set(None));
        if result.is_err() {
            return 1;
        }
        match NEXT.lock().unwrap_or_else(|p| p.into_inner()).take() {
            Some(next) => args = next,
            None => return 0,
        }
    }
}

/// The arguments the shell gave for this run (None outside a run the shell started: a test).
pub fn args() -> Option<Vec<String>> {
    ARGS.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// FrogLight's window: the activity's surface as an engine window, with the touches reported here (no mouse emulation:
/// a tap is a click, and a drag a scroll, not a mouse drag that selects text).
pub fn create_window(_e: &Engine, title: &str) -> i32 {
    let host = HOST.load(Ordering::SeqCst);
    if host.is_null() {
        eprintln!("froglight: no Android shell to give a window");
        std::process::exit(1);
    }
    let id = unsafe { ((*host).make_window)(c(title).as_ptr()) };
    if id < 0 {
        // (The activity went away before it had a surface: nothing to draw in, nothing to run for.)
        eprintln!("froglight: the activity has no window to give; done");
        std::process::exit(0);
    }
    WINDOW.store(id, Ordering::SeqCst);
    unsafe {
        if let Some(f) = engine::symbol(b"window_set_touch_mouse_emulation\0") {
            let f: unsafe extern "C" fn(i32, i32) = std::mem::transmute(f);
            f(id, 0);
        }
        match engine::symbol(b"window_set_touch_callback\0") {
            Some(f) => {
                let f: unsafe extern "C" fn(i32, Option<TouchFn>) = std::mem::transmute(f);
                f(id, Some(on_touch));
            }
            None => eprintln!("froglight: this engine reports no touches (window_set_touch_callback)"),
        }
    }
    id
}

/// Another page in this window's place (a link to another site, `window.open`): FrogLight's window closes, and the run
/// in progress ends; `froglight_android_run` runs FrogLight again with `args`.
/// The page left is remembered for the Back button (`froglight_android_back`).
pub fn restart(args: Vec<String>) {
    if let Some(now) = ARGS.lock().unwrap_or_else(|p| p.into_inner()).clone() {
        BACK.lock().unwrap_or_else(|p| p.into_inner()).push(now);
    }
    replace_page(args);
}

/// The system's Back (the button, the gesture), from the shell's UI thread: the page this window showed before the one it
/// shows opens again, as a phone's browser goes back in its tab (1); with none, 0, and the shell lets the system have it
/// (the activity finishes). Pressed while one page gives way to the next, it waits for nothing and is swallowed.
#[unsafe(no_mangle)]
pub extern "C" fn froglight_android_back() -> i32 {
    if WINDOW.load(Ordering::SeqCst) < 0 || NEXT.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
        return 1;
    }
    let Some(previous) = BACK.lock().unwrap_or_else(|p| p.into_inner()).pop() else { return 0 };
    eprintln!("back: {}", previous.iter().skip_while(|a| *a != "--page").nth(1).map_or("the first page", |p| p.as_str()));
    replace_page(previous);
    1
}

fn replace_page(args: Vec<String>) {
    *NEXT.lock().unwrap_or_else(|p| p.into_inner()) = Some(args);
    let id = WINDOW.load(Ordering::SeqCst);
    unsafe {
        if let Some(f) = engine::symbol(b"native_window_request_close\0") {
            let f: unsafe extern "C" fn(i32) = std::mem::transmute(f);
            f(id);
        }
    }
}

type TouchFn = unsafe extern "C" fn(window: i32, pointer: i32, phase: i32, x: f64, y: f64, pressure: f32);

// engine.h's FROG_TOUCH_*.
const BEGAN: i32 = 0;
const MOVED: i32 = 1;
const ENDED: i32 = 2;
const CANCELLED: i32 = 3;

/// How far a finger moves (points) before a touch is a drag and no longer a tap (Android's touch slop is 8 dp).
const SLOP: f64 = 8.0;
/// A fling slower than this (points per second) is no fling (Android's minimum fling velocity is 50 dp/s).
const FLING_MIN: f64 = 50.0;
/// A fling ends below this speed.
const FLING_STOP: f64 = 20.0;
/// How fast a fling slows: its speed is divided by e every `FLING_TAU` (Android's scroller, roughly).
const FLING_TAU: f64 = 0.325;

/// What the fingers on the window are doing.
enum Gesture {
    Idle,
    /// One finger down, not moved past the slop yet: a tap if it lifts now.
    Pending { id: i32, x: f64, y: f64 },
    /// One finger dragging: a precise scroll, with its speed (points per second, the finger's direction).
    Pan { id: i32, x: f64, y: f64, at: Instant, vx: f64, vy: f64 },
    /// Two fingers: a pinch, with where each finger is and their last distance.
    Pinch { a: (i32, f64, f64), b: (i32, f64, f64), distance: f64 },
    /// What the fingers did is over (a pinch's fingers lifting one by one): nothing until every finger is up.
    Done { down: u32 },
}

/// A fling under way: its speed (points per second, the finger's direction) and when it last moved the page.
#[derive(Clone, Copy)]
struct Fling {
    vx: f64,
    vy: f64,
    at: Instant,
    began: bool,
}

thread_local! {
    static GESTURE: RefCell<Gesture> = const { RefCell::new(Gesture::Idle) };
    static FLING: Cell<Option<Fling>> = const { Cell::new(None) };
    static SAFE: Cell<Safe> = const { Cell::new(Safe { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0, width: 0.0, height: 0.0, zoom: 1.0 }) };
    /// The page's `<meta name="theme-color">` (RGBA), the colour of the strip under the status bar: white without one.
    static THEME: Cell<u32> = const { Cell::new(0xFFFF_FFFF) };
    /// The page lays out under the system's bars (`<meta name="viewport" content="viewport-fit=cover">`): the whole
    /// window is its, `env(safe-area-inset-*)` telling where the bars are.
    static COVER: Cell<bool> = const { Cell::new(false) };
    /// The safe area the page's `env(safe-area-inset-*)` were compiled for changed (a rotation): compiled again.
    static SAFE_CHANGED: Cell<bool> = const { Cell::new(false) };
}

/// The device's form factor: a tablet when the screen's smaller side is 600 dp or more (the shell says it,
/// FROGLIGHT_SMALLEST_WIDTH_DP), a phone otherwise.
pub fn form_factor() -> &'static str {
    let smallest = std::env::var("FROGLIGHT_SMALLEST_WIDTH_DP").ok().and_then(|v| v.trim().parse::<f64>().ok());
    smallest.map_or("mobile", lilyframe_host::device::form_factor_for)
}

/// The page opened: whether it lays out under the system's bars (`viewport-fit=cover`).
pub fn set_cover(cover: bool) {
    COVER.with(|c| c.set(cover));
}

/// Whether the safe area pages are compiled for changed since the last call (the page is then compiled again: its
/// `env(safe-area-inset-*)` are values of its compiled styles).
pub fn take_safe_area_changed() -> bool {
    SAFE_CHANGED.with(|c| c.replace(false))
}

/// The system's bars and cutout at the window's left and right (points): what a desktop layout shown scaled to the
/// screen leaves out of its width, unless the page lays out under them.
pub fn side_insets() -> f32 {
    if COVER.with(|c| c.get()) {
        return 0.0;
    }
    let (l, _, r, _) = safe_area();
    l + r
}

/// The system's bars and the display's cutout over the window this frame (the page's units: points over its zoom), and
/// the window's size in the same units.
#[derive(Clone, Copy)]
struct Safe {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    width: f32,
    height: f32,
    /// The page's zoom: its units are the window's points over it.
    zoom: f32,
}

// The pinch's phases, window_scroll_event's codes (main.rs's Event::Pinch).
const PINCH_BEGAN: i32 = 1;
const PINCH_CHANGED: i32 = 3;
const PINCH_ENDED: i32 = 5;
// lilyframe_host::input::scroll_phase.
const SCROLL_NONE: u8 = 0;
const SCROLL_BEGAN: u8 = 2;
const SCROLL_CHANGED: u8 = 3;
const SCROLL_ENDED: u8 = 5;
const SCROLL_CANCELLED: u8 = 6;

fn stop_fling() {
    if let Some(f) = FLING.with(|f| f.take())
        && f.began
    {
        push(Event::Precise(0.0, 0.0, SCROLL_NONE, SCROLL_ENDED));
    }
}

unsafe extern "C" fn on_touch(_window: i32, pointer: i32, phase: i32, x: f64, y: f64, _pressure: f32) {
    // (The page's points: the window's less the system's bars above and beside it, `page_bounds`.)
    let (x, y) = SAFE.with(|s| {
        let s = s.get();
        (x - (s.left * s.zoom) as f64, y - (s.top * s.zoom) as f64)
    });
    GESTURE.with(|g| {
        let mut g = g.borrow_mut();
        let now = Instant::now();
        let next = match (&*g, phase) {
            (Gesture::Idle, BEGAN) => {
                // (A finger on a fling stops it, as on any phone.)
                stop_fling();
                push(Event::Move(x, y));
                Some(Gesture::Pending { id: pointer, x, y })
            }
            (Gesture::Idle, _) => None,
            (&Gesture::Pending { id, .. }, ENDED) if id == pointer => {
                push(Event::Move(x, y));
                push(Event::Button(0, 1, 0));
                push(Event::Button(0, 0, 0));
                Some(Gesture::Idle)
            }
            (&Gesture::Pending { id, x: x0, y: y0 }, MOVED) if id == pointer => {
                if (x - x0).hypot(y - y0) < SLOP {
                    None
                } else {
                    push(Event::Precise(-(x - x0), -(y - y0), SCROLL_BEGAN, 0));
                    Some(Gesture::Pan { id, x, y, at: now, vx: 0.0, vy: 0.0 })
                }
            }
            (&Gesture::Pan { id, x: x0, y: y0, at, vx, vy }, MOVED) if id == pointer => {
                let (dx, dy) = (x - x0, y - y0);
                if dx == 0.0 && dy == 0.0 {
                    None
                } else {
                    push(Event::Precise(-dx, -dy, SCROLL_CHANGED, 0));
                    // The finger's speed, smoothed over its last movements.
                    let dt = now.duration_since(at).as_secs_f64().max(0.001);
                    let k = (dt / 0.05).min(1.0);
                    Some(Gesture::Pan { id, x, y, at: now, vx: vx + (dx / dt - vx) * k, vy: vy + (dy / dt - vy) * k })
                }
            }
            (&Gesture::Pan { id, at, vx, vy, .. }, ENDED | CANCELLED) if id == pointer => {
                push(Event::Precise(0.0, 0.0, if phase == ENDED { SCROLL_ENDED } else { SCROLL_CANCELLED }, 0));
                // A finger that rested before it lifted flings nothing.
                let rested = now.duration_since(at) > Duration::from_millis(100);
                if phase == ENDED && !rested && vx.hypot(vy) >= FLING_MIN {
                    FLING.with(|f| f.set(Some(Fling { vx, vy, at: now, began: false })));
                }
                Some(Gesture::Idle)
            }
            (Gesture::Pending { id, x: px, y: py } | Gesture::Pan { id, x: px, y: py, .. }, BEGAN) if *id != pointer => {
                // A second finger: a pinch from now on (a drag in progress ends first).
                if matches!(&*g, Gesture::Pan { .. }) {
                    push(Event::Precise(0.0, 0.0, SCROLL_ENDED, 0));
                }
                let (a, b) = ((*id, *px, *py), (pointer, x, y));
                let (cx, cy) = ((a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0);
                push(Event::Pinch(0.0, cx, cy, PINCH_BEGAN));
                Some(Gesture::Pinch { a, b, distance: (a.1 - b.1).hypot(a.2 - b.2).max(1.0) })
            }
            (Gesture::Pending { .. } | Gesture::Pan { .. }, _) => None,
            (&Gesture::Pinch { mut a, mut b, distance }, MOVED) => {
                if a.0 == pointer {
                    (a.1, a.2) = (x, y);
                } else if b.0 == pointer {
                    (b.1, b.2) = (x, y);
                } else {
                    return;
                }
                let d = (a.1 - b.1).hypot(a.2 - b.2).max(1.0);
                push(Event::Pinch(d / distance - 1.0, (a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0, PINCH_CHANGED));
                Some(Gesture::Pinch { a, b, distance: d })
            }
            (&Gesture::Pinch { a, b, .. }, ENDED | CANCELLED) if a.0 == pointer || b.0 == pointer => {
                push(Event::Pinch(0.0, (a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0, PINCH_ENDED));
                // (The other finger is still down.)
                Some(Gesture::Done { down: 1 })
            }
            (Gesture::Pinch { .. }, BEGAN) => None,
            (Gesture::Pinch { .. }, _) => None,
            (&Gesture::Done { down }, BEGAN) => Some(Gesture::Done { down: down + 1 }),
            (&Gesture::Done { down }, ENDED | CANCELLED) => Some(if down <= 1 { Gesture::Idle } else { Gesture::Done { down: down - 1 } }),
            (Gesture::Done { .. }, _) => None,
        };
        if let Some(n) = next {
            *g = n;
        }
    });
}

/// After each poll of the events (main.rs's loop, before it takes them): a fling under way moves the page by what its
/// speed covered since its last step, as the system's momentum after a trackpad's fingers.
pub fn after_poll() {
    let Some(mut f) = FLING.with(|f| f.get()) else { return };
    let now = Instant::now();
    let dt = now.duration_since(f.at).as_secs_f64();
    if dt < 0.004 {
        return;
    }
    // The distance covered over `dt` at a speed falling exponentially, and the speed at its end.
    let decay = (-dt / FLING_TAU).exp();
    let (sx, sy) = (f.vx * FLING_TAU * (1.0 - decay), f.vy * FLING_TAU * (1.0 - decay));
    (f.vx, f.vy, f.at) = (f.vx * decay, f.vy * decay, now);
    if f.vx.hypot(f.vy) < FLING_STOP {
        FLING.with(|c| c.set(None));
        if f.began {
            push(Event::Precise(0.0, 0.0, SCROLL_NONE, SCROLL_ENDED));
        }
        return;
    }
    push(Event::Precise(-sx, -sy, SCROLL_NONE, if f.began { SCROLL_CHANGED } else { SCROLL_BEGAN }));
    f.began = true;
    FLING.with(|c| c.set(Some(f)));
}

/// When the loop is to wake for a fling's next step (about 60 a second), if one is under way.
pub fn fling_wake() -> Option<Instant> {
    FLING.with(|f| f.get()).map(|f| f.at + Duration::from_millis(16))
}

/// The system's bars and the display's cutout over the window (the engine's safe area), in points: left, top, right,
/// bottom.
fn safe_area() -> (f32, f32, f32, f32) {
    let id = WINDOW.load(Ordering::SeqCst);
    let (mut l, mut t, mut r, mut b) = (0, 0, 0, 0);
    if id >= 0
        && let Some(f) = engine::symbol(b"window_get_safe_area\0")
    {
        // SAFETY: engine.h's signature; the out pointers are valid.
        unsafe {
            let f: unsafe extern "C" fn(i32, *mut i32, *mut i32, *mut i32, *mut i32) = std::mem::transmute(f);
            f(id, &mut l, &mut t, &mut r, &mut b);
        }
    }
    (l.max(0) as f32, t.max(0) as f32, r.max(0) as f32, b.max(0) as f32)
}

/// The page's part of the window, `bounds` (the window's, in the page's units: points over `zoom`) less the system's
/// bars and cutout, from (0, 0): as Chrome on Android lays a page out (one without `viewport-fit=cover`), not under the
/// status bar nor the gesture bar of an edge-to-edge window. `begin_page` draws it at its place, and the touches are the
/// page's from then on. A page with `viewport-fit=cover` has the whole window, and the bars' insets as its
/// `env(safe-area-inset-*)` (`take_safe_area_changed` says when they change).
pub fn page_bounds(bounds: Rect, zoom: f32) -> Rect {
    let zoom = if zoom > 0.0 { zoom } else { 1.0 };
    let (l, t, r, b) = safe_area();
    // Under the bars (viewport-fit=cover): the whole window, the insets told to the page's CSS in its units.
    let cover = COVER.with(|c| c.get());
    let told = if cover { [t / zoom, r / zoom, b / zoom, l / zoom].map(|v| v as f64) } else { [0.0; 4] };
    if lilyframe_host::device::set_safe_area(told) {
        SAFE_CHANGED.with(|c| c.set(true));
    }
    let (l, t, r, b) = if cover { (0.0, 0.0, 0.0, 0.0) } else { (l, t, r, b) };
    let safe = Safe { left: l / zoom, top: t / zoom, right: r / zoom, bottom: b / zoom, width: bounds.w, height: bounds.h, zoom };
    SAFE.with(|s| s.set(safe));
    Rect::new(0.0, 0.0, (bounds.w - safe.left - safe.right).max(1.0), (bounds.h - safe.top - safe.bottom).max(1.0))
}

/// Before the page's frame: the strips the system's bars cover painted (the top one in the page's theme colour, the
/// others white, as Chrome's), and the list set to draw the page at its place, clipped to it. `end_page` puts it back.
pub fn begin_page(list: &mut DrawList) {
    let s = SAFE.with(|s| s.get());
    let (pw, ph) = ((s.width - s.left - s.right).max(1.0), (s.height - s.top - s.bottom).max(1.0));
    if s.top > 0.0 {
        list.rect(Rect::new(0.0, 0.0, s.width, s.top), THEME.with(|t| t.get()), 0.0, None);
    }
    list.push_clip(Rect::new(s.left, s.top, pw, ph));
    list.push_matrix([1.0, 0.0, 0.0, 1.0, s.left, s.top]);
}

/// After the page's frame: the list as it was before `begin_page`.
pub fn end_page(list: &mut DrawList) {
    list.pop_matrix();
    list.pop_clip();
}

/// The page opened: its theme colour (`<meta name="theme-color">`, RGBA) under the status bar, the bars' icons dark over
/// a light strip and light over a dark one (the navigation bar's strip is white).
pub fn set_theme(theme: Option<u32>) {
    let theme = theme.map_or(0xFFFF_FFFF, |c| c | 0xFF);
    THEME.with(|t| t.set(theme));
    let (r, g, b) = ((theme >> 24) as f32, (theme >> 16 & 0xFF) as f32, (theme >> 8 & 0xFF) as f32);
    let light = 0.2126 * r + 0.7152 * g + 0.0722 * b > 140.0;
    let host = HOST.load(Ordering::SeqCst);
    if !host.is_null() {
        // SAFETY: the shell's Host lives as long as the process.
        unsafe { ((*host).set_bars)(light as i32, 1) };
    }
}

/// The page opened: the system bars it keeps (the user's `--system-bars`, else its code's, else shown).
pub fn set_system_bars(bars: lilyframe_host::app_window::SystemBars) {
    let host = HOST.load(Ordering::SeqCst);
    if !host.is_null() {
        // SAFETY: the shell's Host lives as long as the process.
        unsafe { ((*host).set_system_bars)(bars.code()) };
    }
}
