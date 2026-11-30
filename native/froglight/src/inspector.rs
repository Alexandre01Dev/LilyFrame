//! The inspector in FrogLight (docs/inspector.md): F12, Cmd+Alt+I (Ctrl+Shift+I elsewhere) or `--inspect` opens it,
//! docked at the window's right or bottom. Its UI is a LilyFrame page of its own (lilyframe-host's `inspector/`),
//! drawn beside the page it inspects as a WebContentsView's page is (`ViewPages`, one page, no grants), with its own
//! JS world. Each frame the host takes the UI's requests (`__lilyInspectorOutbox`), answers them through the
//! `Inspector` against the window's page, and hands back the answers and its events (`__lilyInspectorReceive`).
//!
//! Cmd+Shift+C (Ctrl+Shift+C) turns pick mode on: the pointer over the page highlights what is under it and a click
//! selects it, the page hearing neither. Escape leaves pick mode. The panel's edge is dragged to resize it.
//!
//! "Dock side: separate window" (the UI's dock menu, Cmd+Shift+D) puts it in a window of its own, as DevTools' undocked
//! window: this executable started again with `--inspector-window` shows the UI as its page and passes its requests to
//! this process over the agent endpoint (lilyframe-host's `inspect_agent`, a loopback WebSocket with a token given in
//! its environment). The inspector's state (the selection, the changes, the settings) stays here with the page, and the
//! overlay and pick mode stay on this window. Closing that window closes the inspector; docking it again closes it.
//!
//! A page without scripts keeps no site of its own (FrogLight compiles it again from its file when a resize needs it);
//! the inspector opens one when it is first shown, which changes go to and the page is compiled again from.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::grants::Grants;
use lilyframe_host::inspect::{HostInfo, Inspector, Target};
use lilyframe_host::inspect_agent::{AgentClient, AgentEvent, AgentServer};
use lilyframe_host::live::LiveSite;
use lilyframe_host::scripts::{JsWorld, Scripts};
use lilyframe_host::view::{CursorShape, Host, View, ViewOptions};
use lilyframe_host::view_pages::{PageWorlds, Placement, ViewPages};
use lilyframe_host::{Pointer, PointerKind, keys};

/// The UI's page among the panel's pages.
const PAGE: u64 = 1;
/// GLFW's F12 and I.
pub const KEY_F12: i32 = 301;
const KEY_I: i32 = 73;
/// The UI's background, under its page while it loads (RRGGBBAA, inspector.css's `--bg`).
const BACKGROUND: u32 = 0x1517_1CFF;
/// How near the panel's edge a press resizes it, in points.
const EDGE: f32 = 4.0;
/// The smallest the panel and the page beside it are made.
const MIN_PANEL: f32 = 240.0;
const MIN_PAGE: f32 = 160.0;
/// CSS cursors (lilyframe-compiler's CURSOR_NAMES): col-resize and row-resize.
const CURSOR_COL_RESIZE: u8 = 20;
const CURSOR_ROW_RESIZE: u8 = 21;
/// How many times a frame the UI's requests are taken: an answer's continuation often asks again at once.
const PUMPS: usize = 8;
/// How often the agent endpoint is looked at while it is open (it has no thread to wake the loop).
const POLL_EVERY: Duration = Duration::from_millis(25);
/// How long the inspector's window may take to connect before it is given up (docked again).
const WINDOW_START: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dock {
    Right,
    Bottom,
}

impl Dock {
    pub fn name(self) -> &'static str {
        match self {
            Dock::Right => "right",
            Dock::Bottom => "bottom",
        }
    }
}

/// What the panel did with a pointer event.
#[derive(Default, Debug, Clone, Copy)]
pub struct Route {
    /// The panel took it (its page, its edge, pick mode): the window's page hears nothing of it.
    pub taken: bool,
    /// The pointer left the window's page for the panel: the window's page hears it leave first.
    pub main_left: bool,
}

/// The page inspected, as the panel's frame needs it.
pub struct Inspected<'a> {
    pub view: &'a mut View,
    pub scripts: Option<(&'a mut Scripts, &'a mut dyn JsWorld)>,
    /// The site's folder and the page, for a page without scripts (its site is opened when the panel shows).
    pub site: Option<(&'a str, &'a str)>,
    pub info: HostInfo,
}

pub struct Panel {
    /// Whether it is shown (asked: the UI is opened at the next frame).
    open: bool,
    pages: Option<ViewPages>,
    pub inspector: Inspector,
    worlds: Option<PageWorlds>,
    options: ViewOptions,
    pub dock: Dock,
    /// Its width docked at the right, its height at the bottom, in points.
    width: f32,
    height: f32,
    /// The window's bounds last split, and the panel's part of them (empty when closed).
    window: Rect,
    place: Rect,
    /// The site of a page without scripts, opened for the changes.
    site: Option<LiveSite>,
    /// The UI's folder (written once).
    folder: Option<PathBuf>,
    /// A press pick mode took: its release is not the page's either.
    swallow_release: bool,
    /// The edge being dragged: where it started, the size then.
    resizing: Option<(f32, f32)>,
    /// The pointer over the edge (its cursor).
    over_edge: bool,
    /// Frames still to draw after an exchange with the UI (its answers change its page; a change, the inspected one).
    settle: u32,
    /// The frames' times over the last second (the frame rate the UI shows).
    frames: VecDeque<Instant>,
    /// A capture's clock for the UI's page.
    virtual_clock: bool,
    /// Said once: no JS bridge, so no UI.
    said_no_bridge: bool,
    /// LILY_INSPECT_DOCK=window: it opens in a window of its own.
    start_detached: bool,
    /// The UI's settings were read (once a run).
    prefs_loaded: bool,
    /// The agent endpoint: the inspector's own window comes through it.
    server: Option<AgentServer>,
    /// The inspector in a window of its own, while it is.
    window_ui: Option<WindowUi>,
    /// Its window failed to open this run: it is not tried again on its own (the settings asked for it).
    window_failed: bool,
    /// Requests that came over the endpoint between frames (connection, text), answered at the next one.
    asked: Vec<(u64, String)>,
}

/// The inspector in a window of its own: the process showing it, and its connection once its UI connected.
struct WindowUi {
    child: Option<std::process::Child>,
    conn: Option<u64>,
    since: Instant,
    /// Its UI just connected: told it is docked in a window.
    greet: bool,
    /// Its window was closed (the inspector with it, as DevTools' window).
    gone: bool,
    /// Its process ended before its UI connected, or took too long.
    failed: bool,
}

impl Drop for WindowUi {
    fn drop(&mut self) {
        // Its link closed, its FrogLight ends: reaped on a thread, and killed if it is still there after 3 s.
        if let Some(mut child) = self.child.take() {
            std::thread::spawn(move || {
                let until = Instant::now() + Duration::from_secs(3);
                loop {
                    match child.try_wait() {
                        Ok(Some(_)) | Err(_) => return,
                        Ok(None) if Instant::now() >= until => {
                            let _ = child.kill();
                            let _ = child.wait();
                            return;
                        }
                        Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                    }
                }
            });
        }
    }
}

impl Panel {
    /// The panel of a window whose pages' worlds `worlds` makes (None: no JS bridge, the UI cannot run), its page laid
    /// out with `options`; shown from the start with `open`.
    pub fn new(worlds: Option<PageWorlds>, options: ViewOptions, open: bool, virtual_clock: bool) -> Panel {
        let dock = match std::env::var("LILY_INSPECT_DOCK").as_deref() {
            Ok("bottom") => Dock::Bottom,
            _ => Dock::Right,
        };
        Panel {
            open,
            pages: None,
            inspector: {
                // The overlay glides and fades (LILY_INSPECT_MOTION=0: it does not).
                let mut i = Inspector::new();
                i.motion = std::env::var("LILY_INSPECT_MOTION").map_or(true, |v| v != "0");
                i
            },
            worlds,
            options,
            dock,
            width: 460.0,
            height: 320.0,
            window: Rect::new(0.0, 0.0, 0.0, 0.0),
            place: Rect::new(0.0, 0.0, 0.0, 0.0),
            site: None,
            folder: None,
            swallow_release: false,
            resizing: None,
            over_edge: false,
            settle: 0,
            frames: VecDeque::new(),
            virtual_clock,
            said_no_bridge: false,
            start_detached: std::env::var("LILY_INSPECT_DOCK").as_deref() == Ok("window"),
            prefs_loaded: false,
            server: None,
            window_ui: None,
            window_failed: false,
            asked: Vec::new(),
        }
    }

    /// Whether the inspector is in a window of its own.
    pub fn detached(&self) -> bool {
        self.window_ui.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Shows or hides it. Hidden, its UI's page is dropped; what was changed stays, and shows again with it.
    pub fn set_open(&mut self, open: bool) {
        if self.open == open {
            return;
        }
        self.open = open;
        if !open {
            self.inspector.set_pick(false);
            self.inspector.highlight = None;
            self.inspector.paint_highlight = None;
            self.inspector.take_events();
            self.pages = None;
            self.resizing = None;
            self.over_edge = false;
            self.window_ui = None;
            self.asked.clear();
            self.server = None;
        }
        self.settle = 3;
        println!("inspector: {}", if open { "open" } else { "closed" });
    }

    /// The window's bounds (`bounds`, the page's when the panel is closed) split: the page's part. The panel's is kept.
    pub fn split(&mut self, bounds: Rect) -> Rect {
        self.window = bounds;
        if !self.open || self.window_ui.is_some() {
            self.place = Rect::new(0.0, 0.0, 0.0, 0.0);
            return bounds;
        }
        match self.dock {
            Dock::Right => {
                let w = self.width.clamp(MIN_PANEL.min(bounds.w * 0.5), (bounds.w - MIN_PAGE).max(MIN_PANEL.min(bounds.w * 0.5)));
                self.place = Rect::new(bounds.x + bounds.w - w, bounds.y, w, bounds.h);
                Rect::new(bounds.x, bounds.y, bounds.w - w, bounds.h)
            }
            Dock::Bottom => {
                let h = self.height.clamp(MIN_PANEL.min(bounds.h * 0.5) * 0.6, (bounds.h - MIN_PAGE).max(MIN_PANEL.min(bounds.h * 0.5) * 0.6));
                self.place = Rect::new(bounds.x, bounds.y + bounds.h - h, bounds.w, h);
                Rect::new(bounds.x, bounds.y, bounds.w, bounds.h - h)
            }
        }
    }

    /// Whether the point (window coordinates) is on the panel.
    pub fn hit(&self, x: f32, y: f32) -> bool {
        self.open && !self.place.is_empty() && self.place.contains(x, y)
    }

    fn on_edge(&self, x: f32, y: f32) -> bool {
        if !self.open || self.place.is_empty() {
            return false;
        }
        let p = self.place;
        match self.dock {
            Dock::Right => (x - p.x).abs() <= EDGE && y >= p.y && y < p.y + p.h,
            Dock::Bottom => (y - p.y).abs() <= EDGE && x >= p.x && x < p.x + p.w,
        }
    }

    /// Whether a page without scripts is inspected through the site the panel opened: the host compiles it again here
    /// (`recompile`) rather than from its file.
    pub fn holds_site(&self) -> bool {
        self.site.is_some()
    }

    /// The frame's turn for a page whose site the panel holds: compiled again when a change or a resize asked for it.
    pub fn recompile(&mut self, view: &mut View) {
        if !view.recompile_wanted && !self.inspector.recompile {
            return;
        }
        if let Some(site) = self.site.as_mut()
            && let Err(e) = self.inspector.recompile_site(site, view)
        {
            eprintln!("inspector: the page could not be compiled again: {e}");
        }
    }

    // Input.

    /// A key (GLFW's): the panel's keys (F12, Cmd+Alt+I, Cmd+Shift+C, Escape in pick mode), or the UI's when its page
    /// is focused. Some(taken) when it was the panel's (taken: the character it types is not typed); None otherwise.
    pub fn key(&mut self, host: &mut dyn Host, key: i32, action: i32, mods: i32, typed: Option<char>) -> Option<bool> {
        let command = mods & (keys::MOD_SUPER | keys::MOD_CONTROL) != 0;
        let press = action == keys::PRESS;
        let toggle = key == KEY_F12 && mods == 0
            || key == KEY_I && command && (mods & keys::MOD_ALT != 0 || mods & keys::MOD_SHIFT != 0 && cfg!(not(target_os = "macos")));
        if toggle {
            if press {
                self.set_open(!self.open);
            }
            return Some(true);
        }
        if key == keys::C && command && mods & keys::MOD_SHIFT != 0 {
            if press {
                if !self.open {
                    self.set_open(true);
                }
                let on = !self.inspector.pick;
                self.inspector.set_pick(on);
                self.settle = 3;
            }
            return Some(true);
        }
        if key == keys::ESCAPE && self.inspector.pick {
            if press {
                self.inspector.set_pick(false);
                self.settle = 3;
            }
            return Some(true);
        }
        if !self.open {
            return None;
        }
        let taken = self.pages.as_mut()?.key(host, key, action, mods, typed)?;
        self.settle = 3;
        Some(taken)
    }

    /// A character typed: the UI's when its page is focused.
    pub fn text(&mut self, host: &mut dyn Host, codepoint: u32) -> bool {
        self.open && self.pages.as_mut().is_some_and(|p| p.text(host, codepoint))
    }

    /// A pointer event (window coordinates): the panel's edge, its page, or the page in pick mode.
    pub fn pointer(&mut self, host: &mut dyn Host, view: &View, p: Pointer, mods: i32) -> Route {
        let mut route = Route::default();
        if !self.open {
            return route;
        }
        // The edge: dragged to resize the panel.
        if let Some((start, size)) = self.resizing {
            match p.kind {
                PointerKind::Move => {
                    let at = if self.dock == Dock::Right { p.x } else { p.y };
                    let grown = start - at;
                    match self.dock {
                        Dock::Right => self.width = (size + grown).clamp(MIN_PANEL, (self.window.w - MIN_PAGE).max(MIN_PANEL)),
                        Dock::Bottom => self.height = (size + grown).clamp(MIN_PANEL * 0.6, (self.window.h - MIN_PAGE).max(MIN_PANEL * 0.6)),
                    }
                    self.settle = 3;
                }
                PointerKind::Up => self.resizing = None,
                _ => {}
            }
            route.taken = true;
            return route;
        }
        let edge = self.on_edge(p.x, p.y);
        if edge != self.over_edge {
            self.over_edge = edge;
            self.settle = 3;
        }
        if edge && p.kind == PointerKind::Down && p.button == 0 {
            let at = if self.dock == Dock::Right { p.x } else { p.y };
            self.resizing = Some((at, if self.dock == Dock::Right { self.place.w } else { self.place.h }));
            route.taken = true;
            return route;
        }
        // The UI's page under it (or holding it since its press). It hears every press and release, even those pick
        // mode keeps from the page: it counts the buttons held, and a release it never heard would hold its pointer.
        if let Some(pages) = self.pages.as_mut() {
            let r = pages.pointer(host, p, mods);
            if r.taken {
                self.settle = 3;
                return Route { taken: true, main_left: r.main_left };
            }
        }
        if p.kind == PointerKind::Up && std::mem::take(&mut self.swallow_release) {
            route.taken = true;
            return route;
        }
        // Pick mode, over the page: what is under the pointer highlighted, a press selecting it.
        if self.inspector.pick && !self.hit(p.x, p.y) && matches!(p.kind, PointerKind::Move | PointerKind::Down) {
            let press = p.kind == PointerKind::Down;
            self.inspector.pick_pointer(view, p.x, p.y, press);
            if press {
                self.swallow_release = true;
            }
            self.settle = 3;
            route.taken = true;
        }
        route
    }

    /// A scripted key (a step): pressed, its character typed unless taken, released. True when it was the panel's.
    pub fn scripted_key(&mut self, host: &mut dyn Host, key: i32, mods: i32, typed: Option<char>) -> bool {
        let Some(taken) = self.key(host, key, keys::PRESS, mods, typed) else { return false };
        if !taken && let Some(c) = typed {
            self.text(host, c as u32);
        }
        self.key(host, key, keys::RELEASE, mods, None);
        true
    }

    /// A scripted click (a step) at `at`: moved there, pressed and released. True when the panel took the press (its UI
    /// under it, its edge, pick mode).
    pub fn scripted_click(&mut self, host: &mut dyn Host, view: &View, at: (f32, f32)) -> bool {
        let mut taken = false;
        for kind in [PointerKind::Move, PointerKind::Down, PointerKind::Up] {
            let r = self.pointer(host, view, Pointer { kind, x: at.0, y: at.1, button: 0, notches: 0.0, shift: false }, 0);
            if kind == PointerKind::Down {
                taken = r.taken;
            }
        }
        taken
    }

    /// A scripted move (a step) to `at`: true when the panel took it.
    pub fn scripted_move(&mut self, host: &mut dyn Host, view: &View, at: (f32, f32)) -> bool {
        self.pointer(host, view, Pointer { kind: PointerKind::Move, x: at.0, y: at.1, button: 0, notches: 0.0, shift: false }, 0).taken
    }

    /// A trackpad's scroll at `at`: the UI's when it is over it.
    pub fn precise_scroll(&mut self, host: &mut dyn Host, at: (f32, f32), delta: (f64, f64), phase: u8, momentum: u8, mods: i32) -> bool {
        if !self.hit(at.0, at.1) {
            return false;
        }
        if let Some(pages) = self.pages.as_mut() {
            pages.precise_scroll(host, at, delta, phase, momentum, mods);
        }
        self.settle = 3;
        true
    }

    /// A wheel's notches at `at`: the UI's when it is over it.
    pub fn wheel(&mut self, host: &mut dyn Host, at: (f32, f32), notches: f32, mods: i32) -> bool {
        if !self.hit(at.0, at.1) {
            return false;
        }
        if let Some(pages) = self.pages.as_mut()
            && notches != 0.0
        {
            let shift = mods & keys::MOD_SHIFT != 0;
            pages.pointer(host, Pointer { kind: PointerKind::Scroll, x: at.0, y: at.1, button: 0, notches, shift }, mods);
        }
        self.settle = 3;
        true
    }

    /// The pointer left the window from `at`: true when it was over the panel (the window's page then hears nothing).
    pub fn leave(&mut self, at: (f32, f32)) -> bool {
        if !self.open {
            return false;
        }
        self.over_edge = false;
        match self.pages.as_mut() {
            Some(p) => !p.leave(at),
            None => false,
        }
    }

    /// The pointer's look over the panel (its edge, its page), None elsewhere.
    pub fn cursor(&self) -> Option<CursorShape> {
        if !self.open {
            return None;
        }
        if self.resizing.is_some() || self.over_edge {
            return Some(CursorShape::Keyword(if self.dock == Dock::Right { CURSOR_COL_RESIZE } else { CURSOR_ROW_RESIZE }));
        }
        self.pages.as_ref().and_then(|p| p.cursor())
    }

    // Frames.

    /// Whether the panel wants a frame now: opened or closed, its UI's timers and changes, an exchange to settle.
    pub fn wants_frame(&mut self, now: Instant) -> bool {
        self.poll_endpoint()
            || self.settle > 0
            || self.open && self.pages.is_none() && self.window_ui.is_none() && !self.said_no_bridge
            || self.inspector.recompile
            || self.open && self.inspector.overlay_moving()
            || self.pages.as_ref().is_some_and(|p| p.wants_frame(now))
    }

    /// When the UI wants its next frame (its timers), for the loop's sleep.
    pub fn wake_at(&self) -> Option<Instant> {
        let poll = self.server.as_ref().map(|_| Instant::now() + POLL_EVERY);
        [self.pages.as_ref().and_then(|p| p.wake_at()), poll].into_iter().flatten().min()
    }

    /// What came over the endpoint: the inspector's window connecting or leaving, requests (kept for the next frame).
    /// True when a frame is wanted for it.
    fn poll_endpoint(&mut self) -> bool {
        let Some(server) = self.server.as_mut() else { return false };
        let mut wanted = false;
        for event in server.poll() {
            match event {
                AgentEvent::Connected { id, name } => {
                    if let Some(w) = self.window_ui.as_mut()
                        && w.conn.is_none()
                        && name == "window"
                    {
                        w.conn = Some(id);
                        w.greet = true;
                        wanted = true;
                    }
                }
                AgentEvent::Request { id, text } => {
                    self.asked.push((id, text));
                    wanted = true;
                }
                AgentEvent::Left { id, .. } => {
                    if let Some(w) = self.window_ui.as_mut()
                        && w.conn == Some(id)
                    {
                        w.gone = true;
                        wanted = true;
                    }
                }
            }
        }
        if let Some(w) = self.window_ui.as_mut()
            && w.conn.is_none()
            && !w.failed
        {
            let ended = w.child.as_mut().is_some_and(|c| c.try_wait().map_or(true, |s| s.is_some()));
            if ended || w.since.elapsed() > WINDOW_START {
                w.failed = true;
                wanted = true;
            }
        }
        wanted
    }

    /// Puts the inspector in a window of its own: another FrogLight shows the UI; the panel's page is dropped and the
    /// page has the whole window back.
    fn detach(&mut self) -> Result<(), String> {
        if self.server.is_none() {
            self.server = Some(AgentServer::bind(0).map_err(|e| format!("no agent endpoint: {e}"))?);
        }
        let url = format!("{}&name=window", self.server.as_ref().unwrap().url());
        let (w, h) = (self.width.max(440.0).round() as i32, self.window.h.max(560.0).round() as i32);
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut command = std::process::Command::new(exe);
        command.arg("--inspector-window").arg("--size").arg(format!("{w}x{h}"));
        // Its scripted steps, for a check with nobody at the screen.
        if let Ok(extra) = std::env::var("LILY_INSPECTOR_WINDOW_ARGS") {
            command.args(extra.split_whitespace());
        }
        // The token in its environment, which only this user can read, not on its command line, which anyone can.
        command.env("LILY_INSPECTOR_REMOTE", url).stdin(std::process::Stdio::null());
        let child = command.spawn().map_err(|e| format!("FrogLight could not be started: {e}"))?;
        self.window_ui = Some(WindowUi { child: Some(child), conn: None, since: Instant::now(), greet: false, gone: false, failed: false });
        self.pages = None;
        self.resizing = None;
        self.over_edge = false;
        self.settle = 3;
        println!("inspector: in a window of its own");
        Ok(())
    }

    /// Docks it again at `dock`: its window closes (its connection closed, its process ends) and the panel's page opens
    /// again at the next frame.
    fn attach(&mut self, dock: Dock) {
        if let Some(w) = self.window_ui.take()
            && let (Some(id), Some(server)) = (w.conn, self.server.as_mut())
        {
            server.close(id);
        }
        self.dock = dock;
        self.settle = 3;
        println!("inspector: docked at the {}", dock.name());
    }

    /// The panel's frame, after the inspected page's (drawn in `list`): the UI opened if it was asked, its requests
    /// answered, the overlay drawn over the page, the UI drawn at its place. `scale`: the device's pixels per point.
    pub fn frame(&mut self, host: &mut dyn Host, list: &mut DrawList, page: Inspected, scale: f32) {
        let now = Instant::now();
        while self.frames.front().is_some_and(|t| now.duration_since(*t).as_secs_f64() > 1.0) {
            self.frames.pop_front();
        }
        self.frames.push_back(now);
        self.settle = self.settle.saturating_sub(1);
        if !self.open {
            return;
        }
        let Inspected { view, mut scripts, site, mut info } = page;
        if self.pages.is_none() && self.window_ui.is_none() && !self.start(host, view, scripts.is_some(), site) {
            return;
        }
        info.fps = self.frames.len() as f64;
        self.poll_endpoint();
        {
            let page_scripts = scripts.as_mut().map(|(s, w)| (&mut **s, &mut **w as &mut dyn JsWorld));
            let mut target = Target { view: &mut *view, scripts: page_scripts, live: self.site.as_mut(), list: Some(&*list), info };
            // The events of this frame, for the endpoint's connections too.
            let mut events = Vec::new();
            // The panel's page: its scripts' turn (its timers, the pointer's last move), then its requests, answered
            // against the page as it was just drawn (what painted a point is read from this frame's list).
            if let Some(pages) = self.pages.as_mut() {
                pages.layout(&[Placement { id: PAGE, bounds: self.place, clip: self.place, visible: true, background: BACKGROUND }]);
                pages.before_frame(host);
                for _ in 0..PUMPS {
                    let Some(asked) = pages.call_function(PAGE, "__lilyInspectorOutbox", "") else { break };
                    let mut out = if asked.is_empty() { Vec::new() } else { self.inspector.handle_batch(&asked, &mut target) };
                    let news = self.inspector.take_events();
                    out.extend(news.iter().cloned());
                    events.extend(news);
                    if out.is_empty() {
                        break;
                    }
                    pages.call_function(PAGE, "__lilyInspectorReceive", &format!("[{}]", out.join(",")));
                    self.settle = 3;
                }
            }
            // The endpoint's: the inspector's window (told where it is when it connects), each answered alone, and the
            // events to every one of them (and to the panel's page, those their requests raised).
            if let Some(server) = self.server.as_mut() {
                if let Some(w) = self.window_ui.as_mut()
                    && std::mem::take(&mut w.greet)
                {
                    self.inspector.docked("window");
                }
                for (id, text) in std::mem::take(&mut self.asked) {
                    let answers = self.inspector.handle_batch(&text, &mut target);
                    if !answers.is_empty() {
                        server.send(id, &format!("[{}]", answers.join(",")));
                    }
                    self.settle = 3;
                }
                let news = self.inspector.take_events();
                if !news.is_empty()
                    && let Some(pages) = self.pages.as_mut()
                {
                    pages.call_function(PAGE, "__lilyInspectorReceive", &format!("[{}]", news.join(",")));
                }
                events.extend(news);
                if !events.is_empty() {
                    server.broadcast(&format!("[{}]", events.join(",")));
                }
            }
        }
        if let Some(prefs) = self.inspector.take_prefs() {
            self.save_prefs(&prefs);
        }
        // What the UI asked of the host itself: another side, a window of its own, to close.
        if let Some(side) = self.inspector.dock_request.take() {
            if side == "window" {
                if self.window_ui.is_none()
                    && let Err(e) = self.detach()
                {
                    eprintln!("inspector: its window could not be opened ({e}): it stays docked");
                    self.inspector.docked(self.dock.name());
                }
            } else {
                let dock = if side == "bottom" { Dock::Bottom } else { Dock::Right };
                if self.window_ui.is_some() {
                    self.attach(dock);
                } else {
                    self.dock = dock;
                    self.inspector.docked(dock.name());
                }
            }
            self.settle = 3;
        }
        if std::mem::take(&mut self.inspector.close_request) || self.window_ui.as_ref().is_some_and(|w| w.gone) {
            self.set_open(false);
            return;
        }
        if self.window_ui.as_ref().is_some_and(|w| w.failed) {
            eprintln!("inspector: its window did not open: docked again");
            self.window_failed = true;
            self.attach(self.dock);
        }
        // The overlay over the page, clipped to it; then the UI beside it.
        // (Its tag names an element as the DOM does: the scripts' DOM, or the site's; the view's own names its boxes.)
        let dom = match &scripts {
            Some((s, _)) => s.live.as_ref().map(|l| l.dom()),
            None => self.site.as_ref().map(|l| l.dom()),
        };
        list.push_clip(view.bounds);
        self.inspector.draw_overlay(view, host, list, dom);
        list.pop_clip();
        if let Some(pages) = self.pages.as_mut() {
            pages.frame(host, list, scale);
        }
    }

    /// The UI drawn as it is at its place (a live resize's frame, drawn while the events are polled): nothing asked or
    /// answered.
    pub fn redraw(&mut self, host: &mut dyn Host, list: &mut DrawList, scale: f32) {
        if !self.open {
            return;
        }
        let place = self.place;
        if let Some(pages) = self.pages.as_mut() {
            pages.layout(&[Placement { id: PAGE, bounds: place, clip: place, visible: true, background: BACKGROUND }]);
            pages.frame(host, list, scale);
        }
    }

    /// Opens the UI: its files written, its page opened, the site of a page without scripts kept for the changes. False
    /// when it cannot be (no JS bridge, no folder for its files), said once.
    fn start(&mut self, host: &mut dyn Host, view: &mut View, has_scripts: bool, site: Option<(&str, &str)>) -> bool {
        if self.said_no_bridge {
            return false;
        }
        if self.worlds.is_none() || !crate::js::available() {
            self.said_no_bridge = true;
            eprintln!("inspector: its UI runs scripts and no JS bridge was found (FROG_JSBRIDGE): it cannot open");
            return false;
        }
        let folder = match self.folder.clone().or_else(crate::snapshot::inspector_folder) {
            Some(f) => f,
            None => {
                self.said_no_bridge = true;
                eprintln!("inspector: no folder of the user's own for its UI (LILYFRAME_CACHE)");
                return false;
            }
        };
        if let Err(e) = lilyframe_host::inspect::write_ui(&folder, &lilyframe_host::inspect::plugin_dirs()) {
            self.said_no_bridge = true;
            eprintln!("inspector: its UI could not be written to {}: {e}", folder.display());
            return false;
        }
        self.folder = Some(folder.clone());
        if !std::mem::replace(&mut self.prefs_loaded, true) {
            self.load_prefs();
        }
        self.open_site(view, has_scripts, site);
        // Left in a window of its own last time: opened there again (unless that failed this run).
        let left_there = std::env::var_os("LILY_INSPECT_DOCK").is_none() && self.inspector.pref("dock").and_then(|d| d.str()) == Some("window");
        if !self.window_failed && (self.start_detached || left_there) {
            match self.detach() {
                Ok(()) => return true,
                Err(e) => {
                    eprintln!("inspector: its window could not be opened ({e}): docked");
                    self.window_failed = true;
                }
            }
        }
        let mut pages = ViewPages::new(self.worlds.clone(), Grants::none(), self.options.clone());
        pages.virtual_clock = self.virtual_clock;
        let size = (self.place.w.max(1.0) as f64, self.place.h.max(1.0) as f64);
        if let Err(e) = pages.open_page(host, PAGE, &folder.to_string_lossy(), "index.html", size, None, false) {
            self.said_no_bridge = true;
            eprintln!("inspector: its UI could not be opened: {e}");
            return false;
        }
        pages.focus(Some(PAGE));
        self.pages = Some(pages);
        self.inspector.docked(self.dock.name());
        true
    }

    /// A page without scripts: its site opened, which the changes go to and the page is compiled again from.
    fn open_site(&mut self, view: &mut View, has_scripts: bool, site: Option<(&str, &str)>) {
        if !has_scripts
            && self.site.is_none()
            && let Some((folder, page)) = site
        {
            match LiveSite::open(folder, page, view.bounds.w as f64, view.bounds.h as f64) {
                Ok(mut s) => {
                    s.set_titlebar_area(view.app_window.as_ref().and_then(|a| a.titlebar_area()));
                    s.share_math_budget(view.math_budget.clone(), view.math_budget_key);
                    self.site = Some(s);
                }
                Err(e) => eprintln!("inspector: the page's site could not be opened ({e}): it is shown, not changed"),
            }
        }
    }

    /// The UI's remembered settings (its panel, tab, splitter, dock side), from the file the last session saved, and
    /// the side it was docked at (unless LILY_INSPECT_DOCK says one). A capture neither reads nor writes them: what it
    /// shows does not depend on the user's last session, and it leaves the user's data alone.
    fn load_prefs(&mut self) {
        if self.virtual_clock {
            return;
        }
        let Some(path) = self.prefs_path() else { return };
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        self.inspector.load_prefs(&text);
        if std::env::var_os("LILY_INSPECT_DOCK").is_none() {
            match self.inspector.pref("dock").and_then(|d| d.str()) {
                Some("bottom") => self.dock = Dock::Bottom,
                Some("right") => self.dock = Dock::Right,
                _ => {}
            }
        }
    }

    fn save_prefs(&self, text: &str) {
        if self.virtual_clock {
            return;
        }
        let Some(path) = self.prefs_path() else { return };
        // Written whole, then put in place: a crash mid-write leaves the last settings, not half of them.
        let part = path.with_extension("json.part");
        if let Err(e) = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, &path)) {
            eprintln!("inspector: its settings could not be saved to {}: {e}", path.display());
        }
    }

    /// The settings' file, beside the UI's files in the inspector's own folder (the user's alone, private_dir.rs).
    fn prefs_path(&self) -> Option<std::path::PathBuf> {
        self.folder.as_ref().map(|f| f.join("prefs.json"))
    }
}

/// The other end (`--inspector-window`): this FrogLight shows the inspector's UI as its page, and its requests go to
/// the inspected page's FrogLight over its agent endpoint (`LILY_INSPECTOR_REMOTE`); the answers and events come back.
/// A thread reads the link and wakes the loop; the loop hands what came to the page at its next frame.
pub struct RemoteUi {
    client: AgentClient,
    heard: Arc<Mutex<VecDeque<String>>>,
    closed: Arc<AtomicBool>,
}

impl RemoteUi {
    pub fn connect(url: &str) -> std::io::Result<RemoteUi> {
        let heard = Arc::new(Mutex::new(VecDeque::new()));
        let closed = Arc::new(AtomicBool::new(false));
        let (h, c) = (heard.clone(), closed.clone());
        let client = AgentClient::connect(url, move |message| {
            match message {
                Some(text) => h.lock().unwrap_or_else(|p| p.into_inner()).push_back(text),
                None => c.store(true, Ordering::SeqCst),
            }
            crate::js::wake();
        })?;
        Ok(RemoteUi { client, heard, closed })
    }

    /// Something came (or the link closed): a frame is wanted.
    pub fn pending(&self) -> bool {
        self.closed() || !self.heard.lock().unwrap_or_else(|p| p.into_inner()).is_empty()
    }

    /// The inspected page's FrogLight closed the link (it docked the inspector again, closed it, or ended).
    pub fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// The UI's turn, before its page's frame: what it asks sent, what came handed to it. `call` runs one of its page's
    /// functions (None: its scripts have not started, and what came waits). True when anything went either way.
    pub fn pump(&mut self, call: &mut dyn FnMut(&str, &str) -> Option<String>) -> bool {
        let mut exchanged = false;
        for _ in 0..PUMPS {
            let Some(asked) = call("__lilyInspectorOutbox", "") else { break };
            if !asked.is_empty() && self.client.send(&asked).is_err() {
                self.closed.store(true, Ordering::SeqCst);
            }
            let heard: Vec<String> = self.heard.lock().unwrap_or_else(|p| p.into_inner()).drain(..).collect();
            for text in &heard {
                call("__lilyInspectorReceive", text);
            }
            if heard.is_empty() && asked.is_empty() {
                break;
            }
            exchanged = true;
        }
        exchanged
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(open: bool) -> Panel {
        Panel::new(None, ViewOptions::default(), open, false)
    }

    #[test]
    fn the_settings_are_saved_beside_the_ui_and_read_back_with_the_dock_side() {
        let dir = std::env::temp_dir().join(format!("froglight-inspector-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = panel(true);
        a.folder = Some(dir.clone());
        a.save_prefs(r#"{"dock":"bottom","view":"console"}"#);
        assert!(!dir.join("prefs.json.part").exists(), "put in place whole");
        let mut b = panel(true);
        b.folder = Some(dir.clone());
        b.load_prefs();
        if std::env::var_os("LILY_INSPECT_DOCK").is_none() {
            assert_eq!(b.dock, Dock::Bottom, "opens where it was left");
        }
        assert_eq!(b.inspector.pref("view").and_then(|v| v.str()), Some("console"));
        // A capture neither reads nor writes them.
        let mut c = Panel::new(None, ViewOptions::default(), true, true);
        c.folder = Some(dir.clone());
        c.load_prefs();
        assert_eq!(c.inspector.pref("view"), None);
        c.save_prefs(r#"{"view":"elements"}"#);
        assert!(std::fs::read_to_string(dir.join("prefs.json")).unwrap().contains("console"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_closed_panel_leaves_the_window_to_the_page() {
        let mut p = panel(false);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        assert_eq!(p.split(window), window);
        assert!(!p.hit(1100.0, 400.0));
    }

    /// A window of its own that no process shows (the tests' stand-in for the started FrogLight).
    fn window_ui() -> WindowUi {
        WindowUi { child: None, conn: None, since: Instant::now(), greet: false, gone: false, failed: false }
    }

    /// Connects an agent client to the panel's endpoint as `name` (on a thread: the handshake needs the endpoint
    /// polled), the panel polled meanwhile.
    fn connect(p: &mut Panel, name: &str) -> (AgentClient, std::sync::mpsc::Receiver<Option<String>>) {
        let url = format!("{}&name={name}", p.server.as_ref().unwrap().url());
        let (tx, rx) = std::sync::mpsc::channel();
        let joined = std::thread::spawn(move || AgentClient::connect(&url, move |m| drop(tx.send(m))));
        let until = Instant::now() + Duration::from_secs(5);
        while !joined.is_finished() {
            assert!(Instant::now() < until, "connected");
            p.poll_endpoint();
            std::thread::sleep(Duration::from_millis(2));
        }
        (joined.join().unwrap().expect("connected"), rx)
    }

    fn poll_until(p: &mut Panel, what: &str, done: impl Fn(&Panel) -> bool) {
        let until = Instant::now() + Duration::from_secs(5);
        while !done(p) {
            assert!(Instant::now() < until, "{what}");
            p.poll_endpoint();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn in_a_window_of_its_own_the_page_has_the_whole_window() {
        let mut p = panel(true);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        p.window_ui = Some(window_ui());
        assert!(p.detached());
        assert_eq!(p.split(window), window);
        assert!(!p.hit(1100.0, 400.0) && !p.on_edge(740.0, 300.0));
        // Closed, the window and the endpoint go with it; docked again, the panel has its side back.
        p.server = Some(AgentServer::bind(0).unwrap());
        p.set_open(false);
        assert!(!p.detached() && p.server.is_none());
        p.set_open(true);
        assert_eq!(p.split(window), Rect::new(0.0, 0.0, 740.0, 800.0));
    }

    #[test]
    fn its_window_connects_asks_and_leaves_through_the_endpoint() {
        let mut p = panel(true);
        p.server = Some(AgentServer::bind(0).unwrap());
        p.window_ui = Some(window_ui());
        // Another agent first: not taken for the window.
        let (_agent, _) = connect(&mut p, "agent");
        assert_eq!(p.window_ui.as_ref().unwrap().conn, None);
        let (client, heard) = connect(&mut p, "window");
        poll_until(&mut p, "the window's connection seen", |p| p.window_ui.as_ref().unwrap().conn.is_some());
        assert!(p.window_ui.as_ref().unwrap().greet, "told where it is at the next frame");
        // Its requests wait for the next frame, as the panel's page's do.
        client.send(r#"[{"id":1,"op":"hello"}]"#).unwrap();
        poll_until(&mut p, "its request kept", |p| !p.asked.is_empty());
        let (id, text) = p.asked[0].clone();
        assert_eq!(Some(id), p.window_ui.as_ref().unwrap().conn);
        assert!(text.contains("hello"));
        // What the endpoint sends reaches it.
        assert!(p.server.as_mut().unwrap().send(id, "[1]"));
        assert_eq!(heard.recv_timeout(Duration::from_secs(5)).unwrap().as_deref(), Some("[1]"));
        // Its window closed: the inspector closes with it, at the next frame.
        drop(client);
        poll_until(&mut p, "its leaving seen", |p| p.window_ui.as_ref().unwrap().gone);
        // Docked again from there instead: its connection closed by the endpoint, and the panel is no longer detached.
        let mut q = panel(true);
        q.server = Some(AgentServer::bind(0).unwrap());
        q.window_ui = Some(window_ui());
        let (_client, heard) = connect(&mut q, "window");
        poll_until(&mut q, "connected", |q| q.window_ui.as_ref().unwrap().conn.is_some());
        q.attach(Dock::Bottom);
        assert!(!q.detached() && q.dock == Dock::Bottom);
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            assert!(Instant::now() < until, "the window told to close");
            if let Ok(None) = heard.recv_timeout(Duration::from_millis(20)) {
                break;
            }
            q.poll_endpoint();
        }
    }

    #[test]
    fn a_window_that_never_connects_is_given_up() {
        let mut p = panel(true);
        p.server = Some(AgentServer::bind(0).unwrap());
        let mut w = window_ui();
        w.since = Instant::now() - WINDOW_START - Duration::from_secs(1);
        p.window_ui = Some(w);
        assert!(p.poll_endpoint(), "a frame wanted to dock it again");
        assert!(p.window_ui.as_ref().unwrap().failed);
        // A process that ended before connecting is given up at once.
        let mut q = panel(true);
        q.server = Some(AgentServer::bind(0).unwrap());
        let mut w = window_ui();
        w.child = std::process::Command::new("/usr/bin/true").spawn().ok();
        q.window_ui = Some(w);
        poll_until(&mut q, "its end seen", |q| q.window_ui.as_ref().unwrap().failed);
        // While it is detached, the endpoint is looked at often.
        assert!(q.wake_at().is_some_and(|t| t <= Instant::now() + POLL_EVERY));
    }

    #[test]
    fn the_remote_ui_hands_what_came_to_its_page_and_sends_what_it_asks() {
        let mut server = AgentServer::bind(0).unwrap();
        let url = format!("{}&name=window", server.url());
        let joined = std::thread::spawn(move || RemoteUi::connect(&url));
        let until = Instant::now() + Duration::from_secs(5);
        let mut conn = None;
        while conn.is_none() || !joined.is_finished() {
            assert!(Instant::now() < until, "connected");
            for e in server.poll() {
                if let AgentEvent::Connected { id, .. } = e {
                    conn = Some(id);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut remote = joined.join().unwrap().expect("connected");
        let conn = conn.unwrap();
        assert!(server.send(conn, r#"[{"event":"docked","side":"window"}]"#));
        let until = Instant::now() + Duration::from_secs(5);
        while !remote.pending() {
            assert!(Instant::now() < until, "heard");
            std::thread::sleep(Duration::from_millis(2));
        }
        // Its page's scripts not started yet: what came waits.
        assert!(!remote.pump(&mut |_, _| None));
        assert!(remote.pending());
        // Started: what came is handed over, what it asks goes out (once), and the turn ends when nothing moves.
        let mut calls: Vec<(String, String)> = Vec::new();
        let mut outbox = vec![r#"[{"id":1,"op":"hello"}]"#.to_owned()];
        assert!(remote.pump(&mut |name, arg| {
            calls.push((name.to_owned(), arg.to_owned()));
            Some(if name == "__lilyInspectorOutbox" { outbox.pop().unwrap_or_default() } else { String::new() })
        }));
        assert!(calls.iter().any(|(n, a)| n == "__lilyInspectorReceive" && a.contains("docked")));
        assert!(!remote.pending());
        let until = Instant::now() + Duration::from_secs(5);
        let asked = loop {
            assert!(Instant::now() < until, "its request reached the endpoint");
            if let Some(text) = server.poll().into_iter().find_map(|e| match e {
                AgentEvent::Request { text, .. } => Some(text),
                _ => None,
            }) {
                break text;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        assert!(asked.contains("hello"));
        // The endpoint lets it go: it says so, and the window ends.
        server.close(conn);
        let until = Instant::now() + Duration::from_secs(5);
        while !remote.closed() {
            assert!(Instant::now() < until, "closed");
            server.poll();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(remote.pending(), "a frame wanted to end");
    }

    #[test]
    fn docked_at_the_right_or_the_bottom_the_page_has_the_rest() {
        let mut p = panel(true);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        let page = p.split(window);
        assert_eq!(page, Rect::new(0.0, 0.0, 740.0, 800.0));
        assert!(p.hit(1000.0, 10.0) && !p.hit(700.0, 10.0));
        assert!(p.on_edge(740.0, 300.0) && !p.on_edge(760.0, 300.0));
        p.dock = Dock::Bottom;
        let page = p.split(window);
        assert_eq!(page, Rect::new(0.0, 0.0, 1200.0, 480.0));
        assert!(p.hit(10.0, 700.0) && !p.hit(10.0, 400.0));
        // A small window: the page keeps some room, the panel too.
        p.dock = Dock::Right;
        let page = p.split(Rect::new(0.0, 0.0, 500.0, 300.0));
        assert!(page.w >= MIN_PAGE - 0.5 && page.w < 500.0, "{page:?}");
    }

    #[test]
    fn the_keys_open_close_and_pick() {
        let mut p = panel(false);
        // (The panel's own keys need no UI: a key that would go to the UI's page has none to go to here.)
        let host: &mut dyn Host = &mut host::FakeHost;
        assert_eq!(p.key(host, KEY_F12, keys::PRESS, 0, None), Some(true));
        assert!(p.is_open());
        assert_eq!(p.key(host, KEY_F12, keys::RELEASE, 0, None), Some(true));
        assert!(p.is_open(), "the release does not close it again");
        assert_eq!(p.key(host, keys::C, keys::PRESS, keys::MOD_SUPER | keys::MOD_SHIFT, None), Some(true));
        assert!(p.inspector.pick);
        let events = p.inspector.take_events();
        assert!(events.iter().any(|e| e.contains("\"pick\"") && e.contains("true")), "{events:?}");
        assert_eq!(p.key(host, keys::ESCAPE, keys::PRESS, 0, None), Some(true));
        assert!(!p.inspector.pick);
        assert_eq!(p.key(host, keys::ESCAPE, keys::PRESS, 0, None), None, "Escape is the page's again");
        assert_eq!(p.key(host, KEY_I, keys::PRESS, keys::MOD_SUPER | keys::MOD_ALT, None), Some(true));
        assert!(!p.is_open());
        assert_eq!(p.key(host, keys::A, keys::PRESS, 0, Some('a')), None);
        // Cmd+Shift+C on a closed inspector opens it in pick mode, as a browser's.
        p.key(host, keys::C, keys::PRESS, keys::MOD_CONTROL | keys::MOD_SHIFT, None);
        assert!(p.is_open() && p.inspector.pick);
    }

    #[test]
    fn the_edge_is_dragged_and_pick_mode_keeps_its_release() {
        let mut p = panel(true);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        p.split(window);
        let host: &mut dyn Host = &mut host::FakeHost;
        let mut opened = lilyframe_host::open_site(&page_dir(), "index.html", 740.0, 800.0, None).unwrap();
        // Laid out and drawn once, so that what is under the pointer is known.
        opened.view.frame(host, &mut DrawList::new(), Rect::new(0.0, 0.0, 740.0, 800.0), 1.0).unwrap();
        let view = &opened.view;
        let at = |kind, x, y| Pointer { kind, x, y, button: 0, notches: 0.0, shift: false };
        assert!(p.pointer(host, view, at(PointerKind::Move, 741.0, 300.0), 0).taken == false);
        assert!(matches!(p.cursor(), Some(CursorShape::Keyword(CURSOR_COL_RESIZE))));
        assert!(p.pointer(host, view, at(PointerKind::Down, 741.0, 300.0), 0).taken);
        assert!(p.pointer(host, view, at(PointerKind::Move, 641.0, 300.0), 0).taken);
        assert!(p.pointer(host, view, at(PointerKind::Up, 641.0, 300.0), 0).taken);
        assert_eq!(p.split(window).w, 640.0, "100 points wider");
        // Pick mode: a press on the page selects, and neither it nor its release is the page's.
        p.inspector.set_pick(true);
        assert!(p.pointer(host, view, at(PointerKind::Move, 50.0, 30.0), 0).taken);
        assert!(p.pointer(host, view, at(PointerKind::Down, 50.0, 30.0), 0).taken);
        assert!(!p.inspector.pick, "a press ends pick mode");
        assert!(p.pointer(host, view, at(PointerKind::Up, 50.0, 30.0), 0).taken);
        assert!(!p.pointer(host, view, at(PointerKind::Down, 50.0, 30.0), 0).taken, "the next press is the page's");
        let events = p.inspector.take_events();
        assert!(events.iter().any(|e| e.contains("\"picked\"")), "{events:?}");
        let _ = std::fs::remove_dir_all(page_dir());
    }

    fn page_dir() -> String {
        let dir = std::env::temp_dir().join(format!("froglight-inspector-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body style=\"margin:0\"><div id=a style=\"width:200px;height:100px\"></div></body>").unwrap();
        dir.to_string_lossy().into_owned()
    }

    mod host {
        use lilyframe_host::draw::Rect;
        use lilyframe_host::scrollbar::Textures;
        use lilyframe_host::view::{Glyph, Host, ImageTexture};

        pub struct FakeHost;

        impl Textures for FakeHost {
            fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
                make();
                1
            }
        }

        impl Host for FakeHost {
            fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
                Some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
            }
            fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
                None
            }
            fn image_size(&self, _: &str) -> Option<(u32, u32)> {
                None
            }
            fn has_image(&self, _: &str) -> bool {
                false
            }
            fn is_svg(&self, _: &str) -> bool {
                false
            }
            fn clipboard_set(&mut self, _: &str) {}
            fn clipboard_get(&mut self) -> Option<String> {
                None
            }
        }
    }
}
