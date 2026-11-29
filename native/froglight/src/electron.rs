//! A FrogLight window that is an Electron app's `BrowserWindow` (`--electron <endpoint> --electron-window <id>`, started
//! by LilyFrame's `electron` module in the app's Node main process: `native/unbound-electron`, `docs/electron-compat.md`).
//!
//! The link itself is lilyframe-host's (`electron.rs`). Here: what the main process asks of the window, applied on the
//! window's thread with the engine's calls (`setTitle`, `setBounds`, `show`, `focus`, `minimize`, `setZoomLevel`, the
//! application menu, the system's dialogs…), and what happens to the window, told to the main process (the user's
//! close, which the main process decides, a resize, a move, focus, the page's title, a menu item chosen).

use crate::engine::{Engine, c};
use lilyframe_host::electron;
use lilyframe_host::json::{self, Json};
use std::ffi::c_void;

type GlfwFn = unsafe extern "C" fn(*mut c_void);
type GlfwCloseFn = unsafe extern "C" fn(*mut c_void, i32);
type GlfwAttribFn = unsafe extern "C" fn(*mut c_void, i32) -> i32;
type GlfwLimitsFn = unsafe extern "C" fn(*mut c_void, i32, i32, i32, i32);
type PositionFn = unsafe extern "C" fn(i32, *mut i32, *mut i32);
type SetPairFn = unsafe extern "C" fn(i32, i32, i32);
type WindowFn = unsafe extern "C" fn(i32);

/// GLFW_ICONIFIED, GLFW_DONT_CARE.
const GLFW_ICONIFIED: i32 = 0x0002_0002;
const GLFW_DONT_CARE: i32 = -1;

/// The engine's and GLFW's window calls this mode uses beyond FrogLight's own (`engine::symbol`; any missing one
/// leaves its command undone, said once).
struct Calls {
    focus: Option<GlfwFn>,
    hide: Option<GlfwFn>,
    show: Option<GlfwFn>,
    set_should_close: Option<GlfwCloseFn>,
    attrib: Option<GlfwAttribFn>,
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

/// What the loop must do after the main process's commands.
#[derive(Default)]
pub struct Outcome {
    /// The window goes (`destroy`, or `close` without the main process keeping it).
    pub close: bool,
    /// The page's zoom factor, when a command set it.
    pub zoom: Option<f32>,
    /// Something changed what the window shows: draw a frame.
    pub redraw: bool,
}

/// The Electron side of one FrogLight window.
pub struct ElectronWindow {
    calls: Calls,
    seen: Option<Seen>,
    visible: bool,
    fullscreen: bool,
    title: Option<String>,
    loaded_sent: bool,
    ready_sent: bool,
    /// A frame was drawn in the window (the engine's window shown before it shows an empty one).
    drawn: bool,
    show_when_ready: bool,
    /// A capture or a hidden run: the window is never shown, whatever the main process asks.
    never_show: bool,
    warned: std::collections::HashSet<&'static str>,
}

/// The options the window starts with, from the main process's INIT.
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    pub show: bool,
    pub title: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub min: Option<(i32, i32)>,
    pub max: Option<(i32, i32)>,
    pub zoom_factor: Option<f32>,
    /// The application menu already set (`Menu.setApplicationMenu` before the window), as its template's JSON.
    pub menu: Option<String>,
    /// `app.name`: the macOS application menu's title.
    pub app_name: Option<String>,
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
            title: j.get("title").and_then(Json::str).map(str::to_owned),
            width: int("width").filter(|w| *w > 0),
            height: int("height").filter(|h| *h > 0),
            x: int("x"),
            y: int("y"),
            min: pair("minWidth", "minHeight"),
            max: pair("maxWidth", "maxHeight"),
            zoom_factor: j.get("zoomFactor").and_then(Json::num).map(|z| z as f32).filter(|z| *z > 0.0),
            menu: j.get("menu").filter(|m| !m.is_null()).map(json_text),
            app_name: j.get("appName").and_then(Json::str).filter(|n| !n.is_empty()).map(str::to_owned),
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
            visible: start.show && !never_show,
            fullscreen: false,
            title: None,
            loaded_sent: false,
            ready_sent: false,
            drawn: false,
            show_when_ready: false,
            never_show,
            warned: Default::default(),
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
    }

    fn limits(&mut self, e: &Engine, window: i32, min: Option<(i32, i32)>, max: Option<(i32, i32)>) {
        let Some(set) = self.calls.size_limits else {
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
    fn bounds(&self, e: &Engine, window: i32) -> (i32, i32, i32, i32) {
        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
        // SAFETY: a live window; out-parameters.
        unsafe {
            if let Some(get) = self.calls.get_position {
                get(window, &mut x, &mut y);
            }
            (e.window_get_size)(window, &mut w, &mut h);
        }
        (x, y, w, h)
    }

    fn state(&self, e: &Engine, window: i32) -> Seen {
        // SAFETY: live windows.
        let focused = unsafe { (e.window_is_focused)(window) } != 0;
        let maximized = e.optional.window_is_maximized.is_some_and(|f| unsafe { f(window) } != 0);
        let minimized = self.calls.attrib.is_some_and(|f| unsafe { f(Self::glfw(e, window), GLFW_ICONIFIED) } != 0);
        Seen { bounds: self.bounds(e, window), focused, maximized, minimized, fullscreen: self.fullscreen, visible: self.visible }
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

    /// The page's document loaded (its scripts ran through `load`): `did-finish-load`.
    pub fn page_loaded(&mut self) {
        if !self.loaded_sent {
            self.loaded_sent = true;
            electron::send_event("{\"ev\":\"did-finish-load\"}");
        }
    }

    /// A frame was drawn: once the page loaded, its first one is `ready-to-show` (and a window asked to show before then
    /// is shown now, a frame in it).
    pub fn frame_drawn(&mut self, e: &Engine, window: i32) {
        self.drawn = true;
        if self.loaded_sent && !self.ready_sent {
            self.ready_sent = true;
            electron::send_event("{\"ev\":\"ready-to-show\"}");
        }
        if self.show_when_ready {
            self.show_when_ready = false;
            // SAFETY: a live window.
            unsafe { (e.window_show)(window) };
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

    /// Changes since the last frame told to the main process: bounds, focus, maximized, minimized, full screen.
    pub fn watch(&mut self, e: &Engine, window: i32) {
        let now = self.state(e, window);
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

    /// The items chosen in the menu bar since the last frame, for the main process (its MenuItems' `click`).
    pub fn menu_clicks(&mut self) {
        let clicks = lilyframe_host::desktop::take_clicks();
        for id in clicks {
            electron::send_event(&format!("{{\"ev\":\"menu\",\"id\":{}}}", json::quote(&id)));
        }
    }

    /// The main process's (and the page's) commands since the last frame, applied.
    pub fn apply(&mut self, e: &Engine, window: i32) -> Outcome {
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
                "destroy" => out.close = true,
                "setTitle" => {
                    if let Some(t) = cmd.get("title").and_then(Json::str) {
                        unsafe { (e.window_set_title)(window, c(t).as_ptr()) };
                    }
                }
                "setBounds" | "setSize" | "setPosition" => {
                    let (x0, y0, w0, h0) = self.bounds(e, window);
                    let (w, h) = (int("width").unwrap_or(w0), int("height").unwrap_or(h0));
                    if (w, h) != (w0, h0) && w > 0 && h > 0 {
                        match self.calls.set_size {
                            Some(set) => unsafe { set(window, w, h) },
                            None => self.missing("window_set_size"),
                        }
                    }
                    let (x, y) = (int("x").unwrap_or(x0), int("y").unwrap_or(y0));
                    if (x, y) != (x0, y0) {
                        match self.calls.set_position {
                            Some(set) => unsafe { set(window, x, y) },
                            None => self.missing("window_set_position"),
                        }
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
                    // (Not before a frame is drawn in it: an empty window would show.)
                    if self.drawn {
                        unsafe { (e.window_show)(window) };
                    } else {
                        self.show_when_ready = true;
                    }
                    if op == "show"
                        && let Some(f) = self.calls.focus
                    {
                        unsafe { f(gl) };
                    }
                }
                "hide" => {
                    self.visible = false;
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
                // What has no meaning here yet is accepted and left: an app calls these freely.
                "setBackgroundColor" | "setRepresentedFilename" | "setDocumentEdited" | "setVibrancy" | "setHasShadow"
                | "setOpacity" | "setAlwaysOnTop" | "setProgressBar" | "setSkipTaskbar" | "setMenuBarVisibility"
                | "setAutoHideMenuBar" | "setIcon" | "setTouchBar" | "setWindowButtonVisibility" | "flashFrame"
                | "setResizable" | "setMovable" | "setMinimizable" | "setMaximizable" | "setClosable" | "blur"
                | "openDevTools" | "closeDevTools" | "setTrafficLightPosition" | "setWindowButtonPosition" => {
                    out.redraw = false;
                }
                other => {
                    out.redraw = false;
                    eprintln!("electron: no window command {other}");
                }
            }
        }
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

fn dont_care(v: i32) -> i32 {
    if v > 0 { v } else { GLFW_DONT_CARE }
}
