//! A FrogLight window that is an Electron app's `BrowserWindow` (`--electron <endpoint> --electron-window <id>`, started
//! by LilyFrame's `electron` module in the app's Node main process: `native/unbound-electron`, `docs/electron-compat.md`).
//!
//! The link itself is lilyframe-host's (`electron.rs`). Here: what the main process asks of the window, applied on the
//! window's thread with the engine's calls (`setTitle`, `setBounds`, `show`, `focus`, `minimize`, `setZoomLevel`, the
//! application menu, the system's dialogs…), and what happens to the window, told to the main process (the user's
//! close, which the main process decides, a resize, a move, focus, the page's title, a menu item chosen).

use crate::engine::{Engine, c};
use crate::window_motion::{self, Asked};
use lilyframe_host::app_window::{AppManifest, AppWindow, Controls, TitleBarOptions, css_color};
use lilyframe_host::electron;
use lilyframe_host::json::{self, Json};
use std::ffi::c_void;
use std::time::{Duration, Instant};

type GlfwFn = unsafe extern "C" fn(*mut c_void);
type GlfwCloseFn = unsafe extern "C" fn(*mut c_void, i32);
type GlfwAttribFn = unsafe extern "C" fn(*mut c_void, i32) -> i32;
type GlfwSetAttribFn = unsafe extern "C" fn(*mut c_void, i32, i32);
type GlfwLimitsFn = unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32);
type PositionFn = unsafe extern "C" fn(i32, *mut i32, *mut i32);
type SetPairFn = unsafe extern "C" fn(i32, i32, i32);
type WindowFn = unsafe extern "C" fn(i32);

/// GLFW_ICONIFIED, GLFW_FOCUS_ON_SHOW, GLFW_DONT_CARE.
const GLFW_ICONIFIED: i32 = 0x0002_0002;
const GLFW_FOCUS_ON_SHOW: i32 = 0x0002_000C;
const GLFW_DONT_CARE: i32 = -1;

/// The engine's and GLFW's window calls this mode uses beyond FrogLight's own (`engine::symbol`; any missing one
/// leaves its command undone, said once).
struct Calls {
    focus: Option<GlfwFn>,
    hide: Option<GlfwFn>,
    show: Option<GlfwFn>,
    set_should_close: Option<GlfwCloseFn>,
    attrib: Option<GlfwAttribFn>,
    set_attrib: Option<GlfwSetAttribFn>,
    size_limits: Option<GlfwLimitsFn>,
    get_position: Option<PositionFn>,
    set_position: Option<SetPairFn>,
    set_size: Option<SetPairFn>,
    fullscreen: Option<WindowFn>,
    windowed: Option<WindowFn>,
}

impl Calls {
    fn load() -> Calls {
        // SAFETY: each export's signature is GLFW's (glfw3.h) or the engine's (engine.h).
        unsafe {
            let f = |name: &[u8]| crate::engine::symbol(name);
            Calls {
                focus: f(b"glfwFocusWindow\0").map(|p| std::mem::transmute::<*mut c_void, GlfwFn>(p)),
                hide: f(b"glfwHideWindow\0").map(|p| std::mem::transmute::<*mut c_void, GlfwFn>(p)),
                show: f(b"glfwShowWindow\0").map(|p| std::mem::transmute::<*mut c_void, GlfwFn>(p)),
                set_should_close: f(b"glfwSetWindowShouldClose\0").map(|p| std::mem::transmute::<*mut c_void, GlfwCloseFn>(p)),
                attrib: f(b"glfwGetWindowAttrib\0").map(|p| std::mem::transmute::<*mut c_void, GlfwAttribFn>(p)),
                set_attrib: f(b"glfwSetWindowAttrib\0").map(|p| std::mem::transmute::<*mut c_void, GlfwSetAttribFn>(p)),
                size_limits: f(b"glfwSetWindowSizeLimits\0").map(|p| std::mem::transmute::<*mut c_void, GlfwLimitsFn>(p)),
                get_position: f(b"window_get_position\0").map(|p| std::mem::transmute::<*mut c_void, PositionFn>(p)),
                set_position: f(b"window_set_position\0").map(|p| std::mem::transmute::<*mut c_void, SetPairFn>(p)),
                set_size: f(b"window_set_size\0").map(|p| std::mem::transmute::<*mut c_void, SetPairFn>(p)),
                fullscreen: f(b"window_set_fullscreen\0").map(|p| std::mem::transmute::<*mut c_void, WindowFn>(p)),
                windowed: f(b"window_set_windowed\0").map(|p| std::mem::transmute::<*mut c_void, WindowFn>(p)),
            }
        }
    }
}

/// A window that closes out of sight at once, its page still running (its last events).
pub fn hide_closing(e: &Engine, window: i32) {
    let gl = ElectronWindow::glfw(e, window);
    #[cfg(target_os = "macos")]
    if let Some(ns) = window_motion::mac::ns_window(gl) {
        window_motion::mac::order_out_at_once(ns);
        return;
    }
    if let Some(hide) = Calls::load().hide {
        // SAFETY: a live window of the engine's, on its own thread.
        unsafe { hide(gl) };
    }
}

/// What the window was when last told to the main process.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Seen {
    bounds: (i32, i32, i32, i32),
    focused: bool,
    maximized: bool,
    minimized: bool,
    fullscreen: bool,
    visible: bool,
}

/// The longest a window that stays where it is goes without being asked whether it is maximized.
const MAXIMIZED_EVERY: Duration = Duration::from_millis(250);

/// Whether the window is asked if it is maximized: when it moved or changed size since the last frame, and four times a
/// second for what changes without either. (AppKit works `isZoomed` out from the screen and the window's delegate: 5 %
/// of an animated page's frames, asked at each.)
fn asks_maximized(before: Option<(i32, i32, i32, i32)>, bounds: (i32, i32, i32, i32), asked: Option<Instant>, now: Instant) -> bool {
    before != Some(bounds) || asked.is_none_or(|t| now.saturating_duration_since(t) >= MAXIMIZED_EVERY)
}

/// Whether the window is asked where it is: at each frame, but a page host's own (`hosts`), never shown: four times a
/// second. (Its place is asked of the system's window server: 13 % of the main thread of a page that played a small
/// film, against 2 % for its layout and its painting, sampled on 2026-12-22.)
fn asks_place(hosts: bool, asked: Option<Instant>, now: Instant) -> bool {
    !hosts || asked.is_none_or(|t| now.saturating_duration_since(t) >= PLACE_EVERY)
}

/// The longest a page host goes without asking where its window is, and which screen it is on.
pub const PLACE_EVERY: Duration = Duration::from_millis(250);

/// What the loop must do after the main process's commands.
#[derive(Default)]
pub struct Outcome {
    /// The window goes (`destroy`, or `close` without the main process keeping it).
    pub close: bool,
    /// The page is asked to go (`beforeunload`): whether its own document hears it too, or its iframes alone (its script
    /// told it).
    pub asked_to_go: Option<bool>,
    /// The page is left (`leave`), before anything else of these.
    pub leave: bool,
    /// The page's zoom factor, when a command set it.
    pub zoom: Option<f32>,
    /// Whether a pinch magnifies the page (`setVisualZoomLevelLimits`), when a command said it.
    pub visual_zoom: Option<bool>,
    /// The window's title bar changed what its page sees (the overlay's geometry): the page's scripts are to hear it.
    pub window_changed: bool,
    /// Something changed what the window shows: draw a frame.
    pub redraw: bool,
    /// The commands for the pages of the window's WebContentsViews (`is_view_command`), in their order: the window's
    /// `ViewPages` (lilyframe-host's view_pages.rs) opens, drops and lays them out.
    pub views: Vec<String>,
    /// The folder the window's stats are to be written in (window_stats.rs `asked`), empty for no more of them.
    pub stats: Option<String>,
    /// The commands for the system's web view in the window (webview.rs `SystemView`), in their order.
    pub webview: Vec<String>,
    /// The input the main process gives the page (`webContents.sendInputEvent`), oldest first.
    pub inputs: Vec<lilyframe_host::view_link::Input>,
    /// The commands for the inspector (inspector.rs `Panel::command`), in their order.
    pub inspector: Vec<String>,
    #[cfg(windows)]
    pub accept_files: Option<bool>,
    #[cfg(windows)]
    pub drag_file: Option<String>,
}

/// Whether a window command is for the pages of its WebContentsViews (`viewPage`, `viewRemote`, `viewPageDrop`,
/// `viewLayout`, `viewFocus`).
pub fn is_view_command(op: &str) -> bool {
    matches!(op, "viewPage" | "viewRemote" | "viewPageDrop" | "viewLayout" | "viewFocus")
}

/// The Electron side of one FrogLight window.
pub struct ElectronWindow {
    calls: Calls,
    seen: Option<Seen>,
    /// When the window was last asked whether it is maximized (`asks_maximized`).
    maximized_asked: Option<Instant>,
    /// When the window was last asked where it is (`asks_place`), and what it said.
    place_asked: Option<Instant>,
    place: (i32, i32),
    visible: bool,
    fullscreen: bool,
    title: Option<String>,
    /// The page's icons, as last told (`page_icons`).
    icons: Option<String>,
    started: bool,
    loaded_sent: bool,
    ready_sent: bool,
    /// A frame was drawn in the window (the engine's window shown before it shows an empty one).
    drawn: bool,
    /// Shown once a frame is drawn in it (Some(focus): `show` takes the focus, `showInactive` not). The window is made
    /// hidden and a `show: true` one is shown so: AppKit's opening animation then shows the page, not an empty window.
    show_when_ready: Option<bool>,
    /// A capture or a hidden run: the window is never shown, whatever the main process asks.
    never_show: bool,
    /// Its minimum and maximum sizes (a size asked for is kept within them, as Electron keeps it).
    limits: (Option<(i32, i32)>, Option<(i32, i32)>),
    /// An animated setBounds to glide to (macOS), run from the main loop inside the poll's scope (`after_poll`).
    glide: Option<Asked>,
    /// The application menu's keys, where the system hears none for it.
    #[cfg(not(target_os = "macos"))]
    menu_keys: lilyframe_host::desktop::MenuKeys,
    /// macOS: to be ordered in after the next poll (Some(focus)).
    #[cfg(target_os = "macos")]
    order_in: Option<bool>,
    #[cfg(target_os = "macos")]
    ordered_once: bool,
    /// macOS: the NSWindow behind the engine's (its animated frame, AppKit's full screen, showing it inactive).
    #[cfg(target_os = "macos")]
    ns: Option<window_motion::mac::Id>,
    #[cfg(target_os = "macos")]
    full: window_motion::FullScreen,
    warned: std::collections::HashSet<&'static str>,
    /// A WebContentsView's page host (view_out.rs): focused as its view's window says (the window focused and the
    /// view's page the focused one), its own window never being; None for a window.
    pub focus_override: Option<bool>,
}

/// The options the window starts with, from the main process's INIT.
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    pub show: bool,
    /// A page host's: its view is one to be seen in a window, which is about to say how it shows it.
    pub in_window: bool,
    pub title: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub min: Option<(i32, i32)>,
    pub max: Option<(i32, i32)>,
    pub zoom_factor: Option<f32>,
    /// Whether a pinch magnifies the page: Electron's visual zoom, off until `setVisualZoomLevelLimits` allows it.
    pub visual_zoom: bool,
    /// The application menu already set (`Menu.setApplicationMenu` before the window), as its template's JSON.
    pub menu: Option<String>,
    /// `app.name`: the macOS application menu's title.
    pub app_name: Option<String>,
    /// Its title bar when it is not the system's (`titleBarStyle`, `frame: false`…): unbound-electron's `titleBar`.
    pub title_bar: Option<TitleBar>,
    /// What opens the inspector in it (`webPreferences.devTools`), when its program said.
    pub inspector: Option<crate::inspector::Access>,
}

/// An Electron window without the system's title bar, the page drawing its own under the window's buttons, as
/// unbound-electron tells it (lib/electron/title-bar.cjs: what titleBarStyle, frame, trafficLightPosition and
/// titleBarOverlay ask on this platform, as Electron gives them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TitleBar {
    /// The window's buttons shown: macOS, the system's own in the page's top left; elsewhere the overlay's (the host's,
    /// in the page's top right).
    pub buttons: bool,
    /// macOS: the height in points of the bar the system's buttons are centred in.
    pub bar: Option<f32>,
    /// The Window Controls Overlay the page sees (`titleBarOverlay`), else None.
    pub overlay: Option<Overlay>,
}

/// `titleBarOverlay`: its colour and its symbols' (straight 0xRRGGBBAA), its height in CSS pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Overlay {
    pub color: Option<u32>,
    pub symbol_color: Option<u32>,
    pub height: Option<f32>,
}

impl TitleBar {
    /// unbound-electron's `titleBar`; None for null (the system's title bar) or what is not an object.
    pub fn parse(j: &Json) -> Option<TitleBar> {
        j.get("buttons")?;
        let overlay = j.get("overlay").filter(|o| matches!(o, Json::Object(_))).map(|o| {
            let color = |k: &str| o.get(k).and_then(Json::str).and_then(css_color);
            Overlay { color: color("color"), symbol_color: color("symbolColor"), height: o.get("height").and_then(Json::num).map(|h| h as f32).filter(|h| *h > 0.0) }
        });
        Some(TitleBar {
            buttons: j.get("buttons").and_then(Json::boolean).unwrap_or(false),
            bar: j.get("bar").and_then(Json::num).map(|b| b as f32).filter(|b| *b > 0.0),
            overlay,
        })
    }

    /// The app window the page is opened in (`lilyframe_host::open_app_as`): no manifest, the overlay's controls.
    pub fn app_window(&self) -> AppWindow {
        let mut app = AppWindow::new(AppManifest { display_override: vec!["window-controls-overlay".into()], ..AppManifest::default() });
        self.apply_to(&mut app);
        app
    }

    /// Its options given to the window's app window (at the start, then at each `titleBar` command); its controls
    /// changed only while it has them (not where the engine could not take the window's title bar).
    pub fn apply_to(&self, app: &mut AppWindow) {
        let mut controls = Controls::platform();
        if let Some(h) = self.overlay.and_then(|o| o.height) {
            controls.height = h;
        }
        if !self.buttons {
            // (macOS: no buttons to leave room for; elsewhere none drawn, the page's title bar the whole width.)
            controls = Controls { button_width: 0.0, height: controls.height, left: 0.0, right: 0.0, drawn: false };
        }
        if app.controls.is_some() {
            app.controls = Some(controls);
        }
        app.options = Some(TitleBarOptions {
            page_overlay: self.overlay.is_some(),
            system_buttons: self.buttons,
            buttons_bar: self.bar,
            color: self.overlay.and_then(|o| o.color),
            symbol_color: self.overlay.and_then(|o| o.symbol_color),
        });
    }
}

impl StartOptions {
    pub fn from_init(text: &str) -> StartOptions {
        let Some(j) = json::parse(text) else { return StartOptions { show: true, ..StartOptions::default() } };
        let int = |k: &str| j.get(k).and_then(Json::num).map(|v| v.round() as i32);
        let pair = |a: &str, b: &str| match (int(a), int(b)) {
            (Some(x), Some(y)) if x > 0 || y > 0 => Some((x.max(0), y.max(0))),
            _ => None,
        };
        StartOptions {
            show: j.get("show").and_then(Json::boolean).unwrap_or(true),
            in_window: j.get("inWindow").and_then(Json::boolean).unwrap_or(false),
            title: j.get("title").and_then(Json::str).map(str::to_owned),
            width: int("width").filter(|w| *w > 0),
            height: int("height").filter(|h| *h > 0),
            x: int("x"),
            y: int("y"),
            min: pair("minWidth", "minHeight"),
            max: pair("maxWidth", "maxHeight"),
            zoom_factor: j.get("zoomFactor").and_then(Json::num).map(|z| z as f32).filter(|z| *z > 0.0),
            visual_zoom: j.get("visualZoom").and_then(Json::boolean).unwrap_or(false),
            menu: j.get("menu").filter(|m| !m.is_null()).map(json_text),
            app_name: j.get("appName").and_then(Json::str).filter(|n| !n.is_empty()).map(str::to_owned),
            title_bar: j.get("titleBar").and_then(TitleBar::parse),
            inspector: j.get("inspector").and_then(crate::inspector::Access::read),
        }
    }
}

/// A JSON value written back as text (the menu template is handed on as it came).
fn json_text(v: &Json) -> String {
    json::stringify(v)
}

impl ElectronWindow {
    pub fn new(start: &StartOptions, never_show: bool) -> ElectronWindow {
        ElectronWindow {
            calls: Calls::load(),
            seen: None,
            maximized_asked: None,
            place_asked: None,
            place: (0, 0),
            visible: start.show && !never_show,
            fullscreen: false,
            title: None,
            icons: None,
            started: false,
            loaded_sent: false,
            ready_sent: false,
            drawn: false,
            // (FROG_WINDOW_HIDDEN_ON_CREATE: a run whose windows stay hidden until the main process shows them.)
            show_when_ready: (start.show && !never_show && !window_motion::hidden_by_env()).then_some(true),
            never_show,
            limits: (start.min, start.max),
            glide: None,
            #[cfg(not(target_os = "macos"))]
            menu_keys: start.menu.as_deref().and_then(|menu| lilyframe_host::desktop::MenuKeys::of(menu).ok()).unwrap_or_default(),
            #[cfg(target_os = "macos")]
            order_in: None,
            #[cfg(target_os = "macos")]
            ordered_once: false,
            #[cfg(target_os = "macos")]
            ns: None,
            #[cfg(target_os = "macos")]
            full: window_motion::FullScreen::new(std::time::Instant::now()),
            warned: Default::default(),
            focus_override: None,
        }
    }

    fn glfw(e: &Engine, window: i32) -> *mut c_void {
        // SAFETY: a live window of the engine's.
        unsafe { (e.window_get_glfw_handle)(window) as *mut c_void }
    }

    fn missing(&mut self, what: &'static str) {
        if self.warned.insert(what) {
            eprintln!("electron: this engine has no {what}: the command is not done");
        }
    }

    /// The bounds and minimum and maximum sizes the window starts with, once it exists.
    pub fn place(&mut self, e: &Engine, window: i32, start: &StartOptions) {
        if let (Some(x), Some(y), Some(set)) = (start.x, start.y, self.calls.set_position) {
            // SAFETY: a live window.
            unsafe { set(window, x, y) };
        }
        self.limits(e, window, start.min, start.max);
        #[cfg(target_os = "macos")]
        {
            self.ns = window_motion::mac::ns_window(Self::glfw(e, window));
            if let Some(ns) = self.ns {
                window_motion::mac::watch(ns);
            }
        }
    }

    fn limits(&mut self, e: &Engine, window: i32, min: Option<(i32, i32)>, max: Option<(i32, i32)>) {
        self.limits = (min, max);
        let Some(set) = self.calls.size_limits else {
            // (Windows: kept by the window's own procedure, win_polish's WM_GETMINMAXINFO.)
            #[cfg(windows)]
            if crate::win_polish::set_size_limits(min, max) {
                return;
            }
            if min.is_some() || max.is_some() {
                self.missing("glfwSetWindowSizeLimits");
            }
            return;
        };
        let (min_w, min_h) = min.map_or((GLFW_DONT_CARE, GLFW_DONT_CARE), |(w, h)| (dont_care(w), dont_care(h)));
        let (max_w, max_h) = max.map_or((GLFW_DONT_CARE, GLFW_DONT_CARE), |(w, h)| (dont_care(w), dont_care(h)));
        // SAFETY: a live GLFW window.
        unsafe { set(Self::glfw(e, window), min_w, min_h, max_w, max_h) };
    }

    /// The window's bounds in screen points (x, y, width, height).
    fn bounds(&mut self, e: &Engine, window: i32) -> (i32, i32, i32, i32) {
        let ((mut x, mut y), mut w, mut h) = (self.place, 0, 0);
        let now = Instant::now();
        let asks = asks_place(self.focus_override.is_some(), self.place_asked, now);
        // SAFETY: a live window; out-parameters.
        unsafe {
            if let Some(get) = self.calls.get_position.filter(|_| asks) {
                get(window, &mut x, &mut y);
                (self.place_asked, self.place) = (Some(now), (x, y));
            }
            (e.window_get_size)(window, &mut w, &mut h);
        }
        (x, y, w, h)
    }

    fn state(&mut self, e: &Engine, window: i32) -> Seen {
        let bounds = self.bounds(e, window);
        let (now, before) = (Instant::now(), self.seen.is_some_and(|s| s.maximized));
        let asks = asks_maximized(self.seen.map(|s| s.bounds), bounds, self.maximized_asked, now);
        let mut asked = self.maximized_asked;
        // SAFETY: live windows.
        let focused = self.focus_override.unwrap_or_else(|| unsafe { (e.window_is_focused)(window) } != 0);
        let maximized = window_motion::maximized(
            self.full_screen_phase(),
            || {
                if !asks {
                    return before;
                }
                asked = Some(now);
                e.optional.window_is_maximized.is_some_and(|f| unsafe { f(window) } != 0)
            },
            before,
        );
        self.maximized_asked = asked;
        let minimized = self.calls.attrib.is_some_and(|f| unsafe { f(Self::glfw(e, window), GLFW_ICONIFIED) } != 0);
        Seen { bounds, focused, maximized, minimized, fullscreen: self.full_screen(), visible: self.visible }
    }

    /// Where the window is in AppKit's full screen (elsewhere, windowed: the engine's full screen is a video mode).
    fn full_screen_phase(&self) -> window_motion::Phase {
        #[cfg(target_os = "macos")]
        if self.ns.is_some() {
            return self.full.phase();
        }
        window_motion::Phase::Windowed
    }

    /// In full screen as `isFullScreen` and its events say: macOS, AppKit's (from the end of entering to the end of
    /// leaving); elsewhere, the engine's as last asked.
    fn full_screen(&self) -> bool {
        #[cfg(target_os = "macos")]
        if self.ns.is_some() {
            return self.full.reported();
        }
        self.fullscreen
    }

    /// The window shown now: `show` brings it in front with the focus (GLFW's show, then its focus, as Electron's
    /// activate and makeKeyAndOrderFront:), `showInactive` in front without it (macOS: orderFrontRegardless, as
    /// Electron; elsewhere GLFW's show with its focus-on-show off).
    fn show_now(&mut self, e: &Engine, window: i32, focus: bool) {
        // macOS: ordered in right after the next poll (`after_poll`), once the engine applied the frame changes asked
        // before it; the loop woken for it (it would otherwise sleep up to half a second first).
        #[cfg(target_os = "macos")]
        if self.ns.is_some() {
            self.order_in = Some(focus);
            wake(e);
            return;
        }
        window_motion::trace(if focus { "show" } else { "show inactive" });
        let gl = Self::glfw(e, window);
        if !focus && let (Some(attrib), Some(show)) = (self.calls.set_attrib, self.calls.show) {
            // SAFETY: a live GLFW window on its own thread.
            unsafe {
                attrib(gl, GLFW_FOCUS_ON_SHOW, 0);
                show(gl);
                attrib(gl, GLFW_FOCUS_ON_SHOW, 1);
            }
            return;
        }
        // SAFETY: a live window on its own thread.
        unsafe { (e.window_show)(window) };
        if focus && let Some(f) = self.calls.focus {
            unsafe { f(gl) };
        }
        wake(e);
    }

    /// macOS: the window ordered in as `show_now` asked. The frame changes AppKit has not given the window server yet
    /// are flushed first (a window ordered in before them opens where it was, then jumps: AppKit commits them when its
    /// run loop turns, and the engine moved the window outside of it).
    #[cfg(target_os = "macos")]
    fn order_in(&mut self, e: &Engine, window: i32) {
        let (Some(focus), Some(ns)) = (self.order_in.take(), self.ns) else { return };
        let first = !std::mem::replace(&mut self.ordered_once, true);
        window_motion::mac::put_on_screen();
        window_motion::mac::flush();
        window_motion::trace(&format!("{} at {:?}", if focus { "show" } else { "show inactive" }, self.bounds(e, window)));
        if !focus {
            window_motion::mac::order_front_regardless(ns);
            return;
        }
        let gl = Self::glfw(e, window);
        if first && window_motion::mac::show_first(gl.cast(), false) {
            return;
        }
        // SAFETY: a live GLFW window on its own thread.
        match self.calls.show {
            Some(show) => unsafe { show(gl) },
            None => unsafe { (e.window_show)(window) },
        }
        if let Some(f) = self.calls.focus {
            unsafe { f(gl) };
        }
    }

    /// A frame asked for, set at once (the engine's calls, applied at the next poll).
    fn set_bounds_now(&mut self, e: &Engine, window: i32, asked: Asked) {
        let now = self.bounds(e, window);
        let (x, y, w, h) = asked.resolve(now, self.limits.0, self.limits.1);
        if (w, h) != (now.2, now.3) && w > 0 && h > 0 {
            match self.calls.set_size {
                // SAFETY: a live window.
                Some(set) => unsafe { set(window, w, h) },
                None => self.missing("window_set_size"),
            }
        }
        if (x, y) != (now.0, now.1) {
            match self.calls.set_position {
                // SAFETY: a live window.
                Some(set) => unsafe { set(window, x, y) },
                None => self.missing("window_set_position"),
            }
        }
    }

    /// Whether an animated setBounds glides: macOS, the window on screen (a hidden or minimized one takes its frame at
    /// once, as AppKit gives it).
    fn can_glide(&self) -> bool {
        #[cfg(target_os = "macos")]
        if let Some(ns) = self.ns {
            return self.drawn && !self.never_show && window_motion::mac::on_screen(ns);
        }
        false
    }

    /// Called by the main loop right after each poll (the engine's queued window calls applied, the resize callback
    /// drawing): the window ordered in when it is to be shown (macOS), then the animated setBounds asked since.
    pub fn after_poll(&mut self, e: &Engine, window: i32) {
        #[cfg(target_os = "macos")]
        self.order_in(e, window);
        self.glide(e, window);
    }

    /// The animated setBounds asked since the last poll, run: macOS, AppKit's setFrame:display:animate:, which returns
    /// when the window is there (some 0.2 s), the page drawn at each step by the resize callback. Otherwise the frame
    /// is set at once.
    fn glide(&mut self, e: &Engine, window: i32) {
        let Some(asked) = self.glide.take() else { return };
        #[cfg(target_os = "macos")]
        if let Some(ns) = self.ns
            && window_motion::mac::on_screen(ns)
            && !window_motion::mac::in_full_screen(ns)
        {
            let (x, y, w, h) = asked.resolve(self.bounds(e, window), self.limits.0, self.limits.1);
            window_motion::trace(&format!("glide to {x},{y} {w}x{h}"));
            window_motion::mac::glide(ns, window_motion::to_cocoa((x, y, w, h), window_motion::mac::primary_height()));
            window_motion::trace("glide done");
            return;
        }
        self.set_bounds_now(e, window, asked);
    }

    /// macOS: AppKit's full screen moved on (its notifications), and a `setFullScreen` waiting done once the window
    /// can (on screen, no transition under way).
    #[cfg(target_os = "macos")]
    fn full_screen_step(&mut self, e: &Engine) {
        let Some(ns) = self.ns else { return };
        let now = std::time::Instant::now();
        let (news, phase) = window_motion::mac::full_screen_news();
        let before = self.full.phase();
        self.full.observe(news, phase, now);
        // (A request waiting for the transition's end is done at the next frame, the end told first: woken for it.)
        if self.full.phase() != before && self.full.pending() {
            wake(e);
        }
        let can = !self.never_show && window_motion::mac::on_screen(ns);
        if self.full.step(now, can, window_motion::mac::in_full_screen(ns)) {
            window_motion::trace("full screen: toggled");
            window_motion::mac::toggle_full_screen(ns);
        }
    }

    /// The user closed the window (its close button, the menu's Close Window, Cmd+W from the system): it stays, and the
    /// main process decides (its BrowserWindow's `close` event, which VS Code and other apps cancel to ask first).
    pub fn close_requested(&mut self, e: &Engine, window: i32) {
        if let Some(set) = self.calls.set_should_close {
            // SAFETY: a live GLFW window.
            unsafe { set(Self::glfw(e, window), 0) };
        } else {
            self.missing("glfwSetWindowShouldClose");
        }
        electron::send_event("{\"ev\":\"close\"}");
    }

    /// The page's scripts started; `loaded`: they ran through `load`, its document loaded: `did-finish-load`.
    pub fn page_started(&mut self, loaded: bool) {
        self.started = true;
        if loaded && !self.loaded_sent {
            self.loaded_sent = true;
            electron::send_event("{\"ev\":\"did-finish-load\"}");
        }
    }

    /// A frame was drawn: once the page's scripts started, its first one is `ready-to-show` (and a window asked to show before then
    /// is shown now, a frame in it).
    pub fn frame_drawn(&mut self, e: &Engine, window: i32) {
        self.drawn = true;
        if self.started && !self.ready_sent {
            self.ready_sent = true;
            electron::send_event("{\"ev\":\"ready-to-show\"}");
        }
        if let Some(focus) = self.show_when_ready.take() {
            self.show_now(e, window, focus);
        }
    }

    /// The page's title (document.title) as it is now: `page-title-updated` when it changed. The window's own title is
    /// the main process's to set (Electron sets it from the page unless the app prevents it: its module does that).
    pub fn page_title(&mut self, title: Option<&str>) {
        let Some(t) = title else { return };
        if self.title.as_deref() != Some(t) {
            self.title = Some(t.to_owned());
            electron::send_event(&format!("{{\"ev\":\"page-title-updated\",\"title\":{}}}", json::quote(t)));
        }
    }

    /// The pages' theme changed: the system's, for the app's `nativeTheme`.
    pub fn theme(&mut self, dark: bool) {
        electron::send_event(&format!("{{\"ev\":\"theme\",\"dark\":{dark}}}"));
    }

    /// The page's icons (a JSON array of addresses) as they are now: `page-favicon-updated` when they changed.
    pub fn page_icons(&mut self, icons: Option<&str>) {
        let Some(icons) = icons else { return };
        if self.icons.as_deref() != Some(icons) {
            self.icons = Some(icons.to_owned());
            electron::send_event(&format!("{{\"ev\":\"page-favicon-updated\",\"favicons\":{icons}}}"));
        }
    }

    /// Changes since the last frame told to the main process: bounds, focus, maximized, minimized, full screen.
    pub fn watch(&mut self, e: &Engine, window: i32) {
        let now = self.state(e, window);
        lilyframe_host::session::set_screen_origin(now.bounds.0 as f32, now.bounds.1 as f32);
        let Some(before) = self.seen.replace(now) else {
            return;
        };
        if now == before {
            return;
        }
        let (x, y, w, h) = now.bounds;
        let bounds = format!("\"bounds\":{{\"x\":{x},\"y\":{y},\"width\":{w},\"height\":{h}}}");
        if (now.bounds.2, now.bounds.3) != (before.bounds.2, before.bounds.3) {
            electron::send_event(&format!("{{\"ev\":\"resize\",{bounds}}}"));
        }
        if (now.bounds.0, now.bounds.1) != (before.bounds.0, before.bounds.1) {
            electron::send_event(&format!("{{\"ev\":\"move\",{bounds}}}"));
        }
        for (now, before, on, off) in [
            (now.focused, before.focused, "focus", "blur"),
            (now.maximized, before.maximized, "maximize", "unmaximize"),
            (now.minimized, before.minimized, "minimize", "restore"),
            (now.fullscreen, before.fullscreen, "enter-full-screen", "leave-full-screen"),
            (now.visible, before.visible, "show", "hide"),
        ] {
            if now != before {
                electron::send_event(&format!("{{\"ev\":\"{}\",{bounds}}}", if now { on } else { off }));
            }
        }
    }

    /// A key pressed that is one of the application menu's: its item is chosen, before the page hears the key, as macOS's
    /// menu bar does it. (`again`: held down, which chooses it no more.) False for any other key.
    #[cfg(not(target_os = "macos"))]
    pub fn menu_key(&self, key: i32, mods: i32, again: bool) -> bool {
        let Some(id) = self.menu_keys.item(key, mods) else { return false };
        if !again {
            electron::send_event(&format!("{{\"ev\":\"menu\",\"id\":{}}}", json::quote(id)));
        }
        true
    }

    /// The items chosen in the menu bar since the last frame, for the main process (its MenuItems' `click`).
    pub fn menu_clicks(&mut self) {
        let clicks = lilyframe_host::desktop::take_clicks();
        for id in clicks {
            electron::send_event(&format!("{{\"ev\":\"menu\",\"id\":{}}}", json::quote(&id)));
        }
    }

    /// The main process's (and the page's) commands since the last frame, applied.
    pub fn apply(&mut self, e: &Engine, window: i32, mut app: Option<&mut AppWindow>) -> Outcome {
        let mut out = Outcome::default();
        if electron::closed() {
            out.close = true;
            return out;
        }
        for text in electron::take_commands() {
            let Some(cmd) = json::parse(&text) else {
                eprintln!("electron: a command that is not JSON");
                continue;
            };
            let op = cmd.get("op").and_then(Json::str).unwrap_or("");
            let int = |k: &str| cmd.get(k).and_then(Json::num).map(|v| v.round() as i32);
            let flag = |k: &str| cmd.get(k).and_then(Json::boolean).unwrap_or(false);
            let gl = Self::glfw(e, window);
            out.redraw = true;
            // SAFETY (each engine and GLFW call below): a live window on its own thread.
            match op {
                #[cfg(windows)]
                "acceptFiles" => out.accept_files = Some(flag("flag")),
                #[cfg(windows)]
                "dragFile" => out.drag_file = cmd.get("file").and_then(Json::str).map(str::to_owned),
                "destroy" => out.close = true,
                "beforeunload" => out.asked_to_go = Some(!flag("frames") || out.asked_to_go == Some(true)),
                "leave" => {
                    out.leave = true;
                    // (Its window closes: out of sight before its page has its last events, and for good. Its page is asked
                    // to go in the same turn: in the next, it would have heard already that it is hidden.)
                    if flag("close") {
                        out.asked_to_go = Some(true);
                        self.never_show = true;
                        self.visible = false;
                        self.show_when_ready = None;
                        #[cfg(target_os = "macos")]
                        {
                            self.order_in = None;
                        }
                        hide_closing(e, window);
                    }
                }
                op if is_view_command(op) => out.views.push(text),
                "setTitle" => {
                    if let Some(t) = cmd.get("title").and_then(Json::str) {
                        unsafe { (e.window_set_title)(window, c(t).as_ptr()) };
                    }
                }
                "setBounds" | "setSize" | "setPosition" => {
                    let (asked, animate) = bounds_command(&cmd);
                    // (Electron's: nothing while the window is in AppKit's full screen.)
                    #[cfg(target_os = "macos")]
                    if self.ns.is_some_and(window_motion::mac::in_full_screen) {
                        continue;
                    }
                    // A frame asked while another waits to glide: the two as one, the later's sides over the earlier's.
                    let asked = self.glide.take().map_or(asked, |before| before.then(asked));
                    if animate && self.can_glide() {
                        self.glide = Some(asked);
                    } else {
                        self.set_bounds_now(e, window, asked);
                    }
                }
                "setMinimumSize" | "setMaximumSize" | "setSizeLimits" => {
                    let pair = |a: &str, b: &str| match (int(a), int(b)) {
                        (Some(x), Some(y)) if x > 0 || y > 0 => Some((x.max(0), y.max(0))),
                        _ => None,
                    };
                    self.limits(e, window, pair("minWidth", "minHeight"), pair("maxWidth", "maxHeight"));
                }
                "show" | "showInactive" if self.never_show => {}
                "show" | "showInactive" => {
                    self.visible = true;
                    // (Not before a frame is drawn in it: an empty window would show. Its focus with it: GLFW's focus
                    // orders the window in.)
                    if self.drawn {
                        self.show_now(e, window, op == "show");
                    } else {
                        self.show_when_ready = Some(op == "show");
                    }
                }
                "hide" => {
                    self.visible = false;
                    self.show_when_ready = None;
                    #[cfg(target_os = "macos")]
                    {
                        self.order_in = None;
                    }
                    match self.calls.hide {
                        Some(f) => unsafe { f(gl) },
                        None => self.missing("glfwHideWindow"),
                    }
                }
                "focus" if self.never_show => {}
                "focus" => {
                    if let Some(show) = self.calls.show
                        && self.visible
                    {
                        unsafe { show(gl) };
                    }
                    match self.calls.focus {
                        Some(f) => unsafe { f(gl) },
                        None => self.missing("glfwFocusWindow"),
                    }
                }
                "minimize" => match e.optional.window_iconify {
                    Some(f) => unsafe { f(window) },
                    None => self.missing("window_iconify"),
                },
                "maximize" => match e.optional.window_maximize {
                    Some(f) => unsafe { f(window) },
                    None => self.missing("window_maximize"),
                },
                "unmaximize" | "restore" => match e.optional.window_restore {
                    Some(f) => unsafe { f(window) },
                    None => self.missing("window_restore"),
                },
                "setFullScreen" => {
                    let on = flag("flag");
                    // macOS: AppKit's full screen (its space and transition), not the engine's change of display mode.
                    #[cfg(target_os = "macos")]
                    if self.ns.is_some() {
                        self.full.want(on);
                        continue;
                    }
                    if on != self.fullscreen {
                        match if on { self.calls.fullscreen } else { self.calls.windowed } {
                            Some(f) => {
                                unsafe { f(window) };
                                self.fullscreen = on;
                            }
                            None => self.missing("window_set_fullscreen"),
                        }
                    }
                }
                "setZoomFactor" => {
                    if let Some(z) = cmd.get("factor").and_then(Json::num).filter(|z| *z > 0.0) {
                        out.zoom = Some(z as f32);
                    }
                }
                "setZoomLevel" => {
                    // Chromium's: each level is 20 % more (1.2 ^ level).
                    if let Some(level) = cmd.get("level").and_then(Json::num) {
                        out.zoom = Some(1.2f64.powf(level) as f32);
                    }
                }
                "setVisualZoomLevelLimits" => {
                    if let Some(on) = visual_zoom_command(&cmd) {
                        out.visual_zoom = Some(on);
                    }
                }
                #[cfg(not(target_os = "macos"))]
                "setApplicationMenu" => {
                    let template = cmd.get("template").map(json_text).unwrap_or_default();
                    self.menu_keys = lilyframe_host::desktop::MenuKeys::of(&template).unwrap_or_default();
                }
                #[cfg(target_os = "macos")]
                "setApplicationMenu" => {
                    if lilyframe_host::desktop::menu_available() {
                        let template = cmd.get("template").map(json_text).unwrap_or_else(|| "[]".into());
                        // (The app's menu, not the page's: the page of an Electron window sets none itself.)
                        if let Err(why) = lilyframe_host::desktop::set_menu(&template) {
                            eprintln!("electron: the application menu was refused: {why}");
                        }
                    }
                }
                "dialog" => self.dialog(&cmd),
                "webview" => {
                    out.webview.push(text);
                    out.redraw = false;
                }
                // (The theme chosen for the pages: they are restyled as when the system's changes.)
                "setColorScheme" => {
                    if let Some(dark) = cmd.get("scheme").and_then(Json::str).and_then(electron::color_scheme) {
                        lilyframe_host::set_color_scheme(dark);
                    }
                }
                "input" => {
                    // (`sendInputEvent` names a key by its character: the place that types it on the user's keyboard.)
                    use lilyframe_host::view_link::Input as Given;
                    let placed = |(input, _)| match input {
                        Given::Key { key, action, mods, typed } => {
                            Given::Key { key: lilyframe_host::keyboard::place(key, mods), action, mods, typed }
                        }
                        input => input,
                    };
                    out.inputs.extend(cmd.get("input").and_then(Json::str).and_then(Given::parse).map(placed));
                    out.redraw = false;
                }
                "stats" => {
                    out.stats = Some(cmd.get("folder").and_then(Json::str).unwrap_or("").to_owned());
                    out.redraw = false;
                }
                // (The window was opened without the system's title bar: its buttons, their bar, the overlay's colours
                // and height. One opened with it keeps it, as an Electron window's style is chosen when it is made.)
                "titleBar" => match (cmd.get("titleBar").and_then(TitleBar::parse), app.as_deref_mut()) {
                    (Some(bar), Some(app)) => {
                        let before = app.window_json(1000.0);
                        bar.apply_to(app);
                        out.window_changed |= app.window_json(1000.0) != before;
                    }
                    _ => out.redraw = false,
                },
                // What has no meaning here yet is accepted and left: an app calls these freely.
                "setBackgroundColor" | "setRepresentedFilename" | "setDocumentEdited" | "setVibrancy" | "setHasShadow"
                | "setOpacity" | "setAlwaysOnTop" | "setProgressBar" | "setSkipTaskbar" | "setMenuBarVisibility"
                | "setAutoHideMenuBar" | "setIcon" | "setTouchBar" | "flashFrame"
                | "setResizable" | "setMovable" | "setMinimizable" | "setMaximizable" | "setClosable" | "blur" => {
                    out.redraw = false;
                }
                op if crate::inspector::Panel::names(op) => out.inspector.push(text),
                other => {
                    out.redraw = false;
                    eprintln!("electron: no window command {other}");
                }
            }
        }
        #[cfg(target_os = "macos")]
        self.full_screen_step(e);
        out
    }

    /// One of the system's dialogs, modal here, its answer to the main process (`dialog.showOpenDialog` and
    /// `showSaveDialog` with this window as their parent, or none).
    fn dialog(&mut self, cmd: &Json) {
        let id = cmd.get("id").and_then(Json::num).unwrap_or(0.0) as u64;
        let options = cmd.get("options").map(json_text).unwrap_or_else(|| "{}".into());
        let kind = cmd.get("kind").and_then(Json::str).unwrap_or("open");
        // For tests only (unbound-electron's): UNBOUND_ELECTRON_TEST_DIALOG is the answer (paths separated as PATH's are,
        // `cancel` or nothing for a cancelled dialog), given without showing the system's panel.
        let test = std::env::var_os("UNBOUND_ELECTRON_TEST_DIALOG").map(|v| {
            if v.is_empty() || v == "cancel" {
                Vec::new()
            } else {
                let all: Vec<std::path::PathBuf> = std::env::split_paths(&v).collect();
                if kind == "save" { all.into_iter().take(1).collect() } else { all }
            }
        });
        let paths: Option<Vec<std::path::PathBuf>> = if test.is_some() {
            test
        } else if !lilyframe_host::desktop::dialogs_available() {
            None
        } else if kind == "save" {
            lilyframe_host::desktop::SaveOptions::parse(&options)
                .and_then(|o| lilyframe_host::desktop::save_dialog(&o))
                .map(|chosen| chosen.into_iter().collect())
        } else {
            lilyframe_host::desktop::OpenOptions::parse(&options).and_then(|o| lilyframe_host::desktop::open_dialog(&o))
        };
        let answer = match paths {
            None => format!("{{\"ev\":\"dialog\",\"id\":{id},\"error\":\"no system dialog here\"}}"),
            Some(list) => {
                // What the user chose is granted to this window's page too, as a dialog the page opened would be.
                for p in &list {
                    lilyframe_host::desktop::note_chosen(p);
                }
                let quoted: Vec<String> = list.iter().map(|p| json::quote(&p.to_string_lossy())).collect();
                format!("{{\"ev\":\"dialog\",\"id\":{id},\"paths\":[{}]}}", quoted.join(","))
            }
        };
        electron::send_event(&answer);
    }
}

/// The main loop woken from its sleep for what was just asked of the window (the engine's empty event).
fn wake(e: &Engine) {
    if let Some(post) = e.optional.window_post_empty_event {
        // SAFETY: callable from any thread.
        unsafe { post() };
    }
}

fn dont_care(v: i32) -> i32 {
    if v > 0 { v } else { GLFW_DONT_CARE }
}

/// A `setBounds` command (unbound-electron's for setBounds, setSize, setPosition and their content twins): the sides
/// given, and whether Electron's `animate` was asked.
fn bounds_command(cmd: &Json) -> (Asked, bool) {
    let int = |k: &str| cmd.get(k).and_then(Json::num).filter(|v| v.is_finite()).map(|v| v.round() as i32);
    let asked = Asked { x: int("x"), y: int("y"), width: int("width"), height: int("height") };
    (asked, cmd.get("animate").and_then(Json::boolean).unwrap_or(false))
}

/// `setVisualZoomLevelLimits {min, max}`: whether a pinch magnifies the page (limits of 1 and 1, Electron's own, magnify
/// nothing; the page still hears the pinch).
fn visual_zoom_command(cmd: &Json) -> Option<bool> {
    let (min, max) = (cmd.get("min").and_then(Json::num)?, cmd.get("max").and_then(Json::num)?);
    Some(max > 1.0 && max >= min)
}

#[cfg(test)]
mod tests {
    use super::{MAXIMIZED_EVERY, Overlay, PLACE_EVERY, StartOptions, TitleBar, asks_maximized, asks_place, bounds_command, is_view_command, visual_zoom_command};
    use crate::window_motion::Asked;
    use lilyframe_host::app_window::{AppManifest, AppWindow, Controls};
    use lilyframe_host::json;

    /// A window at rest is asked whether it is maximized a few times a second; one that moves or is resized, at once.
    #[test]
    fn a_window_that_stays_is_asked_now_and_then_whether_it_is_maximized() {
        let (at, now) = ((10, 20, 800, 600), std::time::Instant::now());
        let ms = std::time::Duration::from_millis;
        assert!(asks_maximized(None, at, None, now), "never asked");
        assert!(!asks_maximized(Some(at), at, Some(now), now + ms(8)));
        assert!(asks_maximized(Some(at), (10, 20, 1600, 1000), Some(now), now + ms(8)), "resized");
        assert!(asks_maximized(Some(at), (0, 0, 800, 600), Some(now), now + ms(8)), "moved");
        assert!(asks_maximized(Some(at), at, Some(now), now + MAXIMIZED_EVERY), "a while later");
        assert!(asks_maximized(Some(at), at, None, now), "not asked since it opened (full screen)");
    }

    /// Where a window is: asked at each frame of a window, four times a second of a page host's, never shown.
    #[test]
    fn a_page_host_seldom_asks_where_its_window_is() {
        let now = std::time::Instant::now();
        let ms = std::time::Duration::from_millis;
        assert!(asks_place(false, Some(now), now), "a window's, at each frame");
        assert!(asks_place(true, None, now), "never asked");
        assert!(!asks_place(true, Some(now), now + ms(8)));
        assert!(asks_place(true, Some(now), now + PLACE_EVERY), "a while later");
    }

    /// unbound-electron's setBounds command: the sides given (rounded), Electron's animate only when true.
    /// The views' commands are passed on (before, each was "no window command" and dropped: a WebContentsView's page
    /// was never opened in its window).
    #[test]
    fn the_views_commands_are_the_view_pages() {
        // (viewRemote: a view's page in a page host of its own, which the window shows; before, the window dropped it
        // as no command of its, and the view stayed empty.)
        // (viewFocus: webContents.focus() of a view whose page runs in a page host; before, dropped too.)
        for op in ["viewPage", "viewRemote", "viewPageDrop", "viewLayout", "viewFocus"] {
            assert!(is_view_command(op), "{op}");
        }
        for op in ["setTitle", "destroy", "view", ""] {
            assert!(!is_view_command(op), "{op}");
        }
    }

    /// A pinch magnifies an Electron page only once `setVisualZoomLevelLimits` allows more than its own size, as
    /// Electron (whose visual zoom is off by default); before, every window's and view's page was magnified.
    #[test]
    fn a_pinch_magnifies_only_once_the_visual_zoom_limits_allow_it() {
        assert!(!StartOptions::from_init(r#"{"show":true}"#).visual_zoom, "off by default");
        assert!(StartOptions::from_init(r#"{"show":true,"visualZoom":true}"#).visual_zoom);
        let read = |text: &str| visual_zoom_command(&json::parse(text).unwrap());
        assert_eq!(read(r#"{"op":"setVisualZoomLevelLimits","min":1,"max":3}"#), Some(true));
        assert_eq!(read(r#"{"op":"setVisualZoomLevelLimits","min":1,"max":1}"#), Some(false));
        assert_eq!(read(r#"{"op":"setVisualZoomLevelLimits","min":3,"max":2}"#), Some(false));
        assert_eq!(read(r#"{"op":"setVisualZoomLevelLimits"}"#), None);
    }

    #[test]
    fn a_bounds_command_says_its_sides_and_whether_it_animates() {
        let read = |text: &str| bounds_command(&json::parse(text).unwrap());
        let all = Asked { x: Some(200), y: Some(160), width: Some(900), height: Some(560) };
        assert_eq!(read(r#"{"op":"setBounds","x":200,"y":160,"width":900,"height":560,"animate":true}"#), (all, true));
        assert_eq!(read(r#"{"op":"setBounds","x":200,"y":160,"width":900,"height":560}"#), (all, false));
        assert_eq!(read(r#"{"op":"setBounds","x":200,"y":160,"width":900,"height":560,"animate":false}"#), (all, false));
        let size = Asked { width: Some(801), height: Some(500), ..Asked::default() };
        assert_eq!(read(r#"{"op":"setBounds","width":800.6,"height":500,"animate":true}"#), (size, true));
        // A side that is not a number is not given.
        assert_eq!(read(r#"{"op":"setBounds","x":"10","y":null}"#).0, Asked::default());
    }

    /// The INIT's title bar: none for the system's, else the buttons, their bar and the overlay as unbound-electron says.
    #[test]
    fn the_inits_title_bar_is_read() {
        assert_eq!(StartOptions::from_init(r#"{"show":true}"#).title_bar, None);
        assert_eq!(StartOptions::from_init(r#"{"show":true,"titleBar":null}"#).title_bar, None);
        // VS Code's desktop on macOS 26: titleBarStyle hidden, titleBarOverlay true, its buttons at 11, 10.
        let vscode = StartOptions::from_init(
            r#"{"titleBar":{"buttons":true,"bar":34,"position":{"x":11,"y":10},"overlay":{"color":null,"symbolColor":null,"height":null}}}"#,
        );
        let bar = vscode.title_bar.unwrap();
        assert_eq!(bar, TitleBar { buttons: true, bar: Some(34.0), overlay: Some(Overlay::default()) });
        // VS Code on Windows: its overlay 29 tall, in its theme's colours.
        let windows = StartOptions::from_init(r##"{"titleBar":{"buttons":true,"bar":null,"overlay":{"color":"#1f1f1f","symbolColor":"#FFF","height":29}}}"##);
        assert_eq!(windows.title_bar.unwrap().overlay, Some(Overlay { color: Some(0x1F1F_1FFF), symbol_color: Some(0xFFFF_FFFF), height: Some(29.0) }));
        let frameless = StartOptions::from_init(r#"{"titleBar":{"buttons":false,"bar":28,"overlay":null}}"#).title_bar.unwrap();
        assert_eq!(frameless, TitleBar { buttons: false, bar: Some(28.0), overlay: None });
    }

    /// The app window it opens: the system's title bar taken, the page seeing the overlay only with titleBarOverlay, and
    /// a frameless window's buttons none; a change applied to the window's controls only while it has them.
    #[test]
    fn the_title_bar_makes_and_changes_the_app_window() {
        let hidden = TitleBar { buttons: true, bar: Some(34.0), overlay: None };
        let app = hidden.app_window();
        assert_eq!(app.controls, Some(Controls::platform()));
        let o = app.options.unwrap();
        assert_eq!((o.page_overlay, o.system_buttons, o.buttons_bar), (false, true, Some(34.0)));
        assert_eq!(app.window_json(800.0), "{\"displayMode\":\"browser\",\"wco\":{\"visible\":false}}");

        let overlay = TitleBar { buttons: true, bar: None, overlay: Some(Overlay { height: Some(40.0), ..Overlay::default() }) };
        let mut app = overlay.app_window();
        assert_eq!(app.controls.unwrap().height, 40.0);
        assert_eq!(app.display_mode(), "window-controls-overlay");
        // setWindowButtonVisibility(false): no buttons, none drawn, no room left for them.
        TitleBar { buttons: false, ..overlay }.apply_to(&mut app);
        let c = app.controls.unwrap();
        assert_eq!((c.left, c.right, c.drawn, c.height), (0.0, 0.0, false, 40.0));
        assert!(!app.options.unwrap().system_buttons);

        // A window the engine could not take the title bar of keeps the system's: a change gives it none.
        let mut plain = AppWindow::new(AppManifest::default());
        plain.controls = None;
        hidden.apply_to(&mut plain);
        assert_eq!(plain.controls, None);
    }
}
