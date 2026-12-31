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
//! Device mode (Cmd+Shift+M, the device button beside pick, `device.set`) shows the page at a device's size, as
//! DevTools' device toolbar: a bar of its own above the page (`device.html`, another LilyFrame page beside the UI's,
//! which stays with the inspected window when the UI is in a window of its own), and under it a stage where the page,
//! laid out at the device's CSS size, is drawn through a matrix at the scale that fits (or the zoom asked), centred.
//! The pointer reaches the page through `page_point`; the room around the page is not the page's. In Responsive, the
//! handles at its right, its bottom and its corner drag its size.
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
use lilyframe_host::inspect::device::Device;
use lilyframe_host::inspect::{Inspector, Target};
use lilyframe_host::inspect_agent::{AgentClient, AgentEvent, AgentServer};
use lilyframe_host::live::LiveSite;
use lilyframe_host::scripts::{JsWorld, Scripts};
use lilyframe_host::view::{CursorShape, Host, View, ViewOptions};
use lilyframe_host::view_pages::{PageWorlds, Placement, ViewPages};
use lilyframe_host::json::{self, Json};
use lilyframe_host::{Pointer, PointerKind, keys};

mod pages;
pub use lilyframe_host::inspect::HostInfo;
pub use lilyframe_host::inspect::panels::{PANELS_FILE, panels};
use pages::Pages;

/// The UI's files and the plugins', written to `folder`.
pub fn write_ui(folder: &std::path::Path) -> std::io::Result<()> {
    lilyframe_host::inspect::write_ui(folder, &lilyframe_host::inspect::plugin_dirs())
}

/// The UI's page among the panel's pages.
const PAGE: u64 = 1;
/// GLFW's F12 and I.
pub const KEY_F12: i32 = 301;
const KEY_I: i32 = 73;
const KEY_M: i32 = 77;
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
/// ... and for a while after a request: a UI that starts asks again as soon as it is answered.
const POLL_SOON: Duration = Duration::from_millis(4);
const POLL_BUSY: Duration = Duration::from_millis(300);
/// How long the inspector's window may take to connect before it is given up (docked again).
const WINDOW_START: Duration = Duration::from_secs(20);
/// Device mode: the bar's page among its pages, its height, the room kept around the device on the stage, the room
/// beside it for its handles (Responsive), and the stage's colour (RRGGBBAA).
const BAR_PAGE: u64 = 2;
const BAR_HEIGHT: f32 = 38.0;
const STAGE_MARGIN: f32 = 22.0;
const HANDLE_ROOM: f32 = 14.0;
const STAGE: u32 = 0x1C1F_26FF;
/// CSS cursors: ew-resize, ns-resize, nwse-resize.
const CURSOR_EW_RESIZE: u8 = 30;
const CURSOR_NS_RESIZE: u8 = 31;
const CURSOR_NWSE_RESIZE: u8 = 33;
const CURSOR_DEFAULT: u8 = 1;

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

/// Device mode's layout in the window: the bar, the room under it, and where the page lands in it, at what scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub bar: Rect,
    pub room: Rect,
    /// The page's place in the window (its CSS size times `scale`).
    pub page: Rect,
    pub scale: f32,
    /// Its size is the user's to drag (Responsive): the handles show.
    pub handles: bool,
}

/// A handle of the page in Responsive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Right,
    Bottom,
    Corner,
}

/// Device mode's layout in `area` (the page's part of the window) for `device`: the bar at its top, the page under it
/// centred (left-aligned when it is wider than the room), a margin above it, scaled to fit unless a zoom was asked.
pub fn stage_in(area: Rect, device: &Device) -> Stage {
    let bar = Rect::new(area.x, area.y, area.w, BAR_HEIGHT.min(area.h));
    let room = Rect::new(area.x, area.y + bar.h, area.w, (area.h - bar.h).max(0.0));
    let handles = device.preset.is_none();
    let beside = if handles { HANDLE_ROOM } else { 0.0 };
    let fit = ((room.w - 2.0 * (STAGE_MARGIN + beside)).max(1.0), (room.h - 2.0 * STAGE_MARGIN - beside).max(1.0));
    let scale = device.scale_for(fit);
    let (w, h) = (device.width * scale, device.height * scale);
    let x = if w + 2.0 * (STAGE_MARGIN + beside) <= room.w { room.x + (room.w - w) / 2.0 } else { room.x + STAGE_MARGIN };
    Stage { bar, room, page: Rect::new(x.round(), (room.y + STAGE_MARGIN).round(), w, h), scale, handles }
}

/// The handle at a point of the window, if any: the strips beside the page's right and bottom edges, and their corner.
pub fn handle_at(stage: &Stage, x: f32, y: f32) -> Option<Handle> {
    if !stage.handles {
        return None;
    }
    let p = stage.page;
    let right = x >= p.right() && x < p.right() + HANDLE_ROOM;
    let below = y >= p.bottom() && y < p.bottom() + HANDLE_ROOM;
    match (right, below) {
        (true, true) => Some(Handle::Corner),
        (true, false) if y >= p.y && y < p.bottom() => Some(Handle::Right),
        (false, true) if x >= p.x && x < p.right() => Some(Handle::Bottom),
        _ => None,
    }
}

/// The page inspected, as the panel's frame needs it.
pub struct Inspected<'a> {
    pub view: &'a mut View,
    pub scripts: Option<(&'a mut Scripts, &'a mut dyn JsWorld)>,
    /// The site's folder and the page, for a page without scripts (its site is opened when the panel shows).
    pub site: Option<(&'a str, &'a str)>,
    pub info: HostInfo,
}

/// What opens the inspector in a window: its application chooses (docs/inspector.md, "An optional module").
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    /// Nothing: there is no inspector, its keys are the page's.
    Off,
    /// Its program alone (Electron's `openDevTools`, a menu's `toggleDevTools`): its keys are the page's while it is
    /// closed, and F12 always.
    Program,
    /// Its keys too (F12, Cmd+Alt+I, Cmd+Shift+C, Cmd+Shift+M).
    Keys,
}

impl Access {
    /// As a program or a manifest writes it: `false`, `true`, or `"program"`.
    pub fn read(v: &Json) -> Option<Access> {
        match (v.boolean(), v.str()) {
            (Some(false), _) | (_, Some("off")) => Some(Access::Off),
            (Some(true), _) | (_, Some("keys")) => Some(Access::Keys),
            (_, Some("program")) => Some(Access::Program),
            _ => None,
        }
    }
}

/// The longest selector its program may give.
const MOST_SELECTOR: usize = 1024;

pub struct Panel {
    /// What opens it.
    access: Access,
    /// The window's other pages (its views', a browser's tabs), when its program gives them.
    tabs: Pages,
    /// This process's page is shown by another's panel (`serve`): the endpoint is that panel's alone.
    served: bool,
    /// What the program was last told of the panel (`take_news`): open, its side, its size, its page; and what the UI
    /// asked of it since.
    told: (bool, &'static str, i32, u64),
    news: Vec<String>,
    /// The panel its program opens it on (`openDevTools {view}`), until its settings are read.
    opens_on: Option<String>,
    /// What its program has it show in Elements, looked up at the next frame; whether the panel was up already.
    selects: Option<(String, bool)>,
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
    /// The window's bounds last split, and the panel's part of them (empty when closed), in the list's units: the
    /// window's points over the page's zoom, which the host draws the list at (`split`).
    window: Rect,
    place: Rect,
    /// The window's points per unit of the list (the page's zoom where the host draws the list zoomed): the pointer
    /// comes in the window's points and is divided by it before it meets the panel's places.
    zoom: f32,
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
    /// The agent endpoint: the inspector's own window comes through it, and agents (`--inspect-port`).
    server: Option<AgentServer>,
    /// The endpoint serves agents (`serve_agents`): it stays while the window does, the inspector open or closed.
    agents: bool,
    /// The agents connected (their connection, their name), the inspector's own window not among them.
    agent_conns: Vec<(u64, String)>,
    /// The inspector in a window of its own, while it is.
    window_ui: Option<WindowUi>,
    /// Its window failed to open this run: it is not tried again on its own (the settings asked for it).
    window_failed: bool,
    /// Requests that came over the endpoint between frames (connection, text), answered at the next one.
    asked: Vec<(u64, String)>,
    /// Device mode: its bar's page (while it is on), its layout this frame, a handle dragged (which, where the drag
    /// started, the size then) or under the pointer, a press on the page held (it hears the pointer anywhere until its
    /// release), the pointer off the page (the page was told it left), and whether `begin_page` set the list up.
    bar: Option<ViewPages>,
    stage: Option<Stage>,
    sizing: Option<(Handle, (f32, f32), (f32, f32))>,
    over_handle: Option<Handle>,
    page_held: bool,
    off_page: bool,
    page_pushed: bool,
    /// The UI is opened again on another page while the keys were the page's: it does not take them.
    keep_keys: bool,
    /// The last request over the endpoint: another is likely, and it is looked at more often for a while.
    busy: Option<Instant>,
}

/// Answers one connection's request (or batch) on the endpoint. When an agent's request changed the selection, the UI is
/// told (`select`), so that it follows; its own window's requests are the UI's own and are not echoed.
fn answer_agent(inspector: &mut Inspector, server: &mut AgentServer, agents: &[(u64, String)], id: u64, text: &str, target: &mut Target) {
    let before = inspector.selected;
    let answers = inspector.handle_batch(text, target);
    if !answers.is_empty() {
        server.send(id, &format!("[{}]", answers.join(",")));
    }
    if inspector.selected != before
        && let Some((_, name)) = agents.iter().find(|(c, _)| *c == id)
    {
        inspector.selected_by(name);
    }
}

/// The UI's requests, when its window's program gave it several pages: the panel's own are answered here, those of the
/// page shown here too, or sent to its process. Answers what the UI is to be told now, and whether it just started.
fn ask(inspector: &mut Inspector, tabs: &mut Pages, news: &mut Vec<String>, asked: &str, target: &mut Target) -> (Vec<String>, bool) {
    if !tabs.listed() {
        return (inspector.handle_batch(asked, target), false);
    }
    let (mut out, mut away, mut hello) = (Vec::new(), Vec::new(), false);
    for a in pages::split(asked) {
        hello |= a.hello;
        if let Some(page) = a.select {
            news.push(format!("{{\"ev\":\"inspector-select\",\"id\":{page}}}"));
            out.push(format!("{{\"id\":{},\"result\":{{\"ok\":true}}}}", a.id));
        } else if let Some(on) = a.watch {
            news.push(format!("{{\"ev\":\"inspector-watch\",\"on\":{on}}}"));
            out.push(format!("{{\"id\":{},\"result\":{{\"ok\":true}}}}", a.id));
        } else if a.own || !tabs.away() {
            out.extend(inspector.handle_batch(&format!("[{}]", a.text), target));
        } else {
            away.push(a.text);
        }
    }
    if hello {
        tabs.greet();
    }
    if !away.is_empty() {
        tabs.send(&format!("[{}]", away.join(",")));
    }
    (out, hello)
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
        if let Some(child) = self.child.take() {
            lilyframe_host::inspect::embed::end_window(child);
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
            access: Access::Keys,
            tabs: Pages::default(),
            served: false,
            told: (false, "", 0, 0),
            news: Vec::new(),
            opens_on: None,
            selects: None,
            open,
            pages: None,
            inspector: {
                // The overlay glides and fades (LILY_INSPECT_MOTION=0: it does not).
                let mut i = Inspector::new();
                i.motion = std::env::var("LILY_INSPECT_MOTION").map_or(true, |v| v != "0");
                i.offers_device = true;
                i
            },
            worlds,
            options,
            dock,
            width: 460.0,
            height: 320.0,
            window: Rect::new(0.0, 0.0, 0.0, 0.0),
            place: Rect::new(0.0, 0.0, 0.0, 0.0),
            zoom: 1.0,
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
            agents: false,
            agent_conns: Vec::new(),
            window_ui: None,
            window_failed: false,
            asked: Vec::new(),
            bar: None,
            stage: None,
            sizing: None,
            over_handle: None,
            page_held: false,
            off_page: false,
            page_pushed: false,
            keep_keys: false,
            busy: None,
        }
    }

    /// Whether the inspector is in a window of its own.
    pub fn detached(&self) -> bool {
        self.window_ui.is_some()
    }

    /// Serves the inspector's protocol to agents on `port` (`--inspect-port`, 0: any free one; docs/inspector.md,
    /// "Plugins and agents"). The endpoint is bound now and stays while the window does, the inspector open or closed.
    /// Its address and token are written to `agent.json` in the inspector's folder, which only this user can read: the
    /// MCP bridge finds them there. Answers the address (with its token) and that file.
    pub fn serve_agents(&mut self, port: u16) -> Result<(String, Option<PathBuf>), String> {
        let mut server = AgentServer::bind(port).map_err(|e| format!("port {port}: {e}"))?;
        let info = crate::snapshot::inspector_folder().and_then(|folder| server.write_info(&folder).ok());
        let url = server.url();
        self.server = Some(server);
        self.agents = true;
        Ok((url, info))
    }

    /// Whether an agent is connected now (the host then tracks which element drew each item, for `paint.at`, even
    /// while the inspector is closed).
    pub fn serves_agents(&self) -> bool {
        self.agents && !self.agent_conns.is_empty()
    }

    /// An event of the host's own (`{"event":…}`, one JSON object), sent to the agents connected now: a change
    /// `--watch` brought up (`hotreload`). Nothing when no endpoint serves agents.
    pub fn announce(&mut self, event: &str) {
        if !self.agents {
            return;
        }
        if let Some(server) = self.server.as_mut() {
            server.broadcast(&format!("[{event}]"));
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether this frame is the inspector's too (`frame`): it is open, or agents are answered. A closed one costs a
    /// frame nothing.
    pub fn attends(&mut self) -> bool {
        let attends = self.open || self.agents;
        if !attends {
            self.settle = self.settle.saturating_sub(1);
        }
        attends
    }

    /// Shows or hides it. Hidden, its UI's page is dropped; what was changed stays, and shows again with it.
    pub fn set_open(&mut self, open: bool) {
        if self.open == open || open && self.access == Access::Off {
            return;
        }
        self.open = open;
        if !open {
            self.tabs.close();
            self.served = false;
            self.inspector.set_pick(false);
            self.inspector.highlight = None;
            self.inspector.paint_highlight = None;
            self.inspector.take_events();
            self.pages = None;
            self.resizing = None;
            self.over_edge = false;
            if self.agents {
                // The agents' endpoint stays (they are answered while the inspector is closed): only the inspector's
                // window is let go.
                if let Some(w) = self.window_ui.take()
                    && let (Some(id), Some(server)) = (w.conn, self.server.as_mut())
                {
                    server.close(id);
                }
            } else {
                self.window_ui = None;
                self.asked.clear();
                self.server = None;
            }
            // Device mode ends with the inspector, as DevTools' does (it is remembered, and comes back when it opens).
            self.inspector.device.on = false;
            self.inspector.device_menu = false;
            self.bar = None;
            self.stage = None;
            self.sizing = None;
            self.over_handle = None;
            self.page_held = false;
            self.off_page = false;
        }
        self.settle = 3;
        println!("inspector: {}", if open { "open" } else { "closed" });
    }

    /// The window's bounds (`bounds`, the page's when the panel is closed) split: the page's part. The panel's is kept.
    /// In device mode the page's bounds are the device's size at the origin: `begin_page` draws it at its place.
    /// `bounds` are in the list's units, the window's points over `zoom` (the page's zoom where the host draws the list
    /// zoomed, 1 where it does not): the pointer, in the window's points, is divided by it.
    pub fn split(&mut self, bounds: Rect, zoom: f32) -> Rect {
        self.window = bounds;
        self.zoom = if zoom > 0.0 { zoom } else { 1.0 };
        // (Another page shown, in the part of the window its program keeps for its pages: docked within it, the
        // window's own page, a browser's bar, left whole.)
        let own = bounds;
        let bounds = self.tabs.within(bounds, self.zoom);
        let area = if !self.open || self.window_ui.is_some() {
            self.place = Rect::new(0.0, 0.0, 0.0, 0.0);
            bounds
        } else {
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
        };
        self.stage = (self.open && self.inspector.device.on).then(|| stage_in(area, &self.inspector.device));
        match self.stage {
            Some(_) => Rect::new(0.0, 0.0, self.inspector.device.width, self.inspector.device.height),
            None if self.tabs.has_area() => own,
            None => area,
        }
    }

    /// Device mode's layout this frame (None: the page has its part of the window as it is).
    pub fn stage(&self) -> Option<Stage> {
        self.stage
    }

    /// A point of the window as the page sees it: in device mode, within the device at its scale (the pointer handed
    /// to the page goes through it); elsewhere, the same point. Either way in the window's points, as `View::pointer`
    /// takes them (the view divides them by its zoom).
    pub fn page_point(&self, at: (f32, f32)) -> (f32, f32) {
        match self.stage {
            Some(_) => self.view_point(self.list_point(at)),
            None => at,
        }
    }

    /// A point of the window (its points) in the list's units, those of the panel's places.
    fn list_point(&self, at: (f32, f32)) -> (f32, f32) {
        (at.0 / self.zoom, at.1 / self.zoom)
    }

    /// A point of the list (its units) as `View::pointer` takes it: in device mode, within the device at its scale; in
    /// the window's points (the view divides them by its zoom).
    fn view_point(&self, at: (f32, f32)) -> (f32, f32) {
        let at = match self.stage {
            Some(st) => ((at.0 - st.page.x) / st.scale, (at.1 - st.page.y) / st.scale),
            None => at,
        };
        (at.0 * self.zoom, at.1 * self.zoom)
    }

    /// Before the page's frame: in device mode, the stage drawn (its backdrop, the device's shadow and canvas) and the
    /// list set to draw the page at its place and scale, within the room; returns that scale (1 outside device mode),
    /// which the host also rasterizes the page's text at. `end_page` puts the list back.
    pub fn begin_page(&mut self, list: &mut DrawList) -> f32 {
        self.page_pushed = false;
        let Some(st) = self.stage else { return 1.0 };
        list.rect(st.room, STAGE, 0.0, None);
        let p = st.page;
        // A soft shadow under the device, then its canvas (white, as a browser's under a page that paints none).
        for (grow, dy, alpha) in [(14.0, 8.0, 0x0C), (8.0, 5.0, 0x14), (3.0, 2.0, 0x22)] {
            list.rect(Rect::new(p.x - grow, p.y - grow + dy, p.w + 2.0 * grow, p.h + 2.0 * grow), alpha, grow + 4.0, None);
        }
        list.rect(p, 0xFFFF_FFFF, 0.0, None);
        list.push_clip(st.room);
        list.push_matrix([st.scale, 0.0, 0.0, st.scale, p.x, p.y]);
        self.page_pushed = true;
        st.scale
    }

    /// After the page's frame: the list as it was, the device's edge and its handles drawn over it.
    pub fn end_page(&mut self, list: &mut DrawList) {
        if !std::mem::take(&mut self.page_pushed) {
            return;
        }
        list.pop_matrix();
        let Some(st) = self.stage else {
            list.pop_clip();
            return;
        };
        let p = st.page;
        list.ring(Rect::new(p.x - 1.0, p.y - 1.0, p.w + 2.0, p.h + 2.0), 0xFFFF_FF1C, 1.0, 0.0);
        if st.handles {
            let lit = |h: Handle| if self.sizing.map(|s| s.0) == Some(h) || self.over_handle == Some(h) { 0x7C9C_FFFF } else { 0x5F66_73FF };
            let (mx, my) = (p.x + p.w / 2.0, p.y + p.h / 2.0);
            list.rect(Rect::new(p.right() + 4.0, my - 18.0, 5.0, 36.0), lit(Handle::Right), 2.5, None);
            list.rect(Rect::new(mx - 18.0, p.bottom() + 4.0, 36.0, 5.0), lit(Handle::Bottom), 2.5, None);
            list.rect(Rect::new(p.right() + 3.0, p.bottom() + 3.0, 8.0, 8.0), lit(Handle::Corner), 2.5, None);
        }
        list.pop_clip();
    }

    /// The bar's place: its strip, or the whole stage while its menu is open (the menu opens over the page).
    fn bar_place(&self) -> Option<Rect> {
        let st = self.stage?;
        Some(if self.inspector.device_menu { Rect::new(st.bar.x, st.bar.y, st.bar.w, st.bar.h + st.room.h) } else { st.bar })
    }

    /// Whether the point (window coordinates) is on the panel.
    pub fn hit(&self, x: f32, y: f32) -> bool {
        let (x, y) = self.list_point((x, y));
        self.covers(x, y)
    }

    /// Whether the point (the list's units) is on the panel.
    fn covers(&self, x: f32, y: f32) -> bool {
        self.open && (!self.place.is_empty() && self.place.contains(x, y) || self.bar_place().is_some_and(|b| b.contains(x, y)))
    }

    /// Whether the point (the list's units) is on device mode's stage but not on the page: the page does not hear it
    /// (nor its wheel).
    fn off_device(&self, x: f32, y: f32) -> bool {
        self.stage.is_some_and(|st| st.room.contains(x, y) && !st.page.contains(x, y))
    }

    /// Whether the point (the list's units) is on the panel's edge.
    fn on_edge(&self, x: f32, y: f32) -> bool {
        if !self.open || self.place.is_empty() {
            return false;
        }
        let p = self.place;
        match self.dock {
            Dock::Right => x >= p.x && x < p.x + EDGE && y >= p.y && y < p.y + p.h,
            Dock::Bottom => y >= p.y && y < p.y + EDGE && x >= p.x && x < p.x + p.w,
        }
    }

    /// Whether a press at `at` (window coordinates) is the inspector's and not the page's: on its panel, its edge or its
    /// device bar, off the device, or anywhere in pick mode. Asked before the window's own use of a press (the page's
    /// title bar drags the window): the title bar's places are the page's, which the panel or the device mode changed.
    pub fn takes(&self, at: (f32, f32)) -> bool {
        if !self.open {
            return false;
        }
        let (x, y) = self.list_point(at);
        self.inspector.pick || self.resizing.is_some() || self.covers(x, y) || self.off_device(x, y)
    }

    /// The window kept a press the panel heard (a view's title bar drags the window): its release will not come.
    pub fn let_go(&mut self) {
        for pages in [self.pages.as_mut(), self.bar.as_mut()].into_iter().flatten() {
            pages.let_go();
        }
        (self.page_held, self.swallow_release) = (false, false);
    }

    /// The part of the window (its points) the panel leaves to the page and to the window's views, None for all of it.
    pub fn room(&self) -> Option<Rect> {
        if !self.open || self.place.is_empty() {
            return None;
        }
        let (w, p, z) = (self.window, self.place, self.zoom);
        Some(match self.dock {
            Dock::Right => Rect::new(w.x * z, w.y * z, (p.x - w.x) * z, w.h * z),
            Dock::Bottom => Rect::new(w.x * z, w.y * z, w.w * z, (p.y - w.y) * z),
        })
    }

    // The program's commands (an Electron window's), and what it is told.

    /// What opens the inspector from here on (`inspectorAccess`, the window's `webPreferences.devTools`): one no longer
    /// allowed closes.
    pub fn set_access(&mut self, access: Access) {
        self.access = access;
        if access == Access::Off {
            self.set_open(false);
        }
    }

    /// One of the program's commands for the inspector (`names`), as its JSON text; what it is to be answered, if
    /// anything (an event).
    ///
    /// - `openDevTools {side, view, select}`, `closeDevTools`, `toggleDevTools`. `select`: a CSS selector, whose first match in
    ///   the window's own page is what Elements shows, once the panel is up; nothing is said when it matches none.
    /// - `inspectorFigures {figures}`: the whole program's, for the Performance panel (asked for by `inspector-watch {on}`).
    /// - `inspectorAccess {access}`: what opens it (`Access::read`).
    /// - `inspectorPages {pages: [{id, title, url}], current}`: the pages the panel offers, and the one it shows.
    /// - `inspectorConnect {id, url}`: where page `id`'s process answers.
    /// - `inspectorServe {on}`: this process's page is to be shown by another's panel: the endpoint it opened for it
    ///   (`{"ev":"inspector-endpoint","url":…}`, its token in it).
    pub fn command(&mut self, text: &str) -> Option<String> {
        let cmd = json::parse(text)?;
        match cmd.get("op").and_then(Json::str)? {
            "openDevTools" => {
                // (Where its program docks it: `mode`, taken at its first frame as the UI's own button is.)
                if let Some(side) = cmd.get("side").and_then(Json::str).filter(|s| !self.open && self.access != Access::Off && ["right", "bottom", "window"].contains(s)) {
                    self.inspector.dock_request = Some(side.to_string());
                }
                // (The panel it opens on, `view`: as if the user had left it there; one that is open goes there.)
                if let Some(view) = cmd.get("view").and_then(Json::str).filter(|v| v.len() < 40) {
                    match self.open {
                        true => self.tabs.show(view),
                        false => self.opens_on = Some(view.to_string()),
                    }
                }
                if let Some(selector) = cmd.get("select").and_then(Json::str).filter(|s| self.access != Access::Off && s.len() <= MOST_SELECTOR) {
                    self.selects = Some((selector.to_string(), self.open));
                    if !self.open {
                        self.opens_on = Some("elements".to_string());
                    }
                }
                self.set_open(true);
            }
            "closeDevTools" => self.set_open(false),
            "toggleDevTools" => self.set_open(!self.open),
            "inspectorAccess" => {
                if let Some(access) = cmd.get("access").and_then(Access::read) {
                    self.set_access(access);
                }
            }
            "inspectorPages" => {
                let was_away = self.tabs.away();
                self.tabs.set(&cmd);
                if self.tabs.away() && !was_away {
                    // (The window's own page is let go as it is when the inspector closes: device mode stays remembered.)
                    let i = &mut self.inspector;
                    i.set_pick(false);
                    (i.highlight, i.paint_highlight, i.device.on, i.device_menu) = (None, None, false, false);
                    i.take_events();
                    (self.bar, self.stage, self.sizing, self.over_handle) = (None, None, None, None);
                }
                self.settle = 3;
            }
            "inspectorConnect" => {
                if let (Some(id), Some(url), true) = (cmd.get("id").and_then(Json::num), cmd.get("url").and_then(Json::str), self.open) {
                    self.tabs.connect(id.max(0.0) as u64, url);
                }
            }
            "inspectorFigures" => {
                if let Some(figures) = cmd.get("figures").filter(|_| self.open) {
                    self.tabs.figures(figures);
                }
            }
            "inspectorServe" => {
                if cmd.get("on").and_then(Json::boolean) == Some(false) {
                    if self.served {
                        self.set_open(false);
                    }
                    return None;
                }
                match self.serve() {
                    Ok(url) => return Some(format!("{{\"ev\":\"inspector-endpoint\",\"url\":{}}}", json::quote(&url))),
                    Err(e) => eprintln!("inspector: this page cannot be inspected from its window: {e}"),
                }
            }
            _ => {}
        }
        None
    }

    /// Whether a window's command is the inspector's (`command`).
    pub fn names(op: &str) -> bool {
        matches!(op, "openDevTools" | "closeDevTools" | "toggleDevTools" | "inspectorAccess" | "inspectorPages" | "inspectorConnect" | "inspectorServe" | "inspectorFigures")
    }

    /// Opens an endpoint for one panel, another process's, to show this process's page (a new one each time: the panel
    /// before is let go). The overlay, pick mode and device mode are then drawn and heard here, and no panel is. The
    /// address (its token in it) is for that panel alone: it goes to the program, which started both, over its link.
    fn serve(&mut self) -> Result<String, String> {
        if self.access == Access::Off {
            return Err("its application has none".to_string());
        }
        self.set_open(false);
        if self.server.is_none() {
            self.server = Some(AgentServer::bind(0).map_err(|e| format!("no endpoint: {e}"))?);
        }
        let url = format!("{}&name=window", self.server.as_ref().unwrap().url());
        self.folder = self.folder.take().or_else(crate::snapshot::inspector_folder);
        self.load_prefs();
        self.set_open(true);
        self.served = true;
        self.inspector.device_from_prefs();
        self.window_ui = Some(WindowUi { child: None, conn: None, since: Instant::now(), greet: false, gone: false, failed: false });
        // (The panel is about to connect, and to ask everything it shows.)
        self.busy = Some(Instant::now());
        Ok(url)
    }

    /// What the program is to be told since the last call: the panel opened, closed, docked elsewhere or resized
    /// (`inspector {open, side, size, page}`, its size in the window's points), a page chosen in its list
    /// (`inspector-select {id}`).
    pub fn take_news(&mut self) -> Vec<String> {
        if !self.served {
            let side = if self.window_ui.is_some() { "window" } else { self.dock.name() };
            let size = match self.dock {
                _ if !self.open || self.window_ui.is_some() => 0.0,
                Dock::Right => self.place.w * self.zoom,
                Dock::Bottom => self.place.h * self.zoom,
            };
            let now = (self.open, side, size.round() as i32, self.tabs.current());
            // (Closed, and said so: nothing more to say. Opened, and not placed yet: at the next frame.)
            let placed = !self.open || self.window_ui.is_some() || !self.place.is_empty();
            if now != self.told && placed && (self.open || self.told.0) {
                self.told = now;
                let (open, side, size, page) = now;
                self.news.push(format!("{{\"ev\":\"inspector\",\"open\":{open},\"side\":\"{side}\",\"size\":{size},\"page\":{page}}}"));
            }
        }
        std::mem::take(&mut self.news)
    }

    /// Whether a page without scripts is inspected through the site the panel opened: the host compiles it again here
    /// (`recompile`) rather than from its file.
    pub fn holds_site(&self) -> bool {
        self.site.is_some()
    }

    /// The page failed: its site goes with it.
    pub fn forget_page(&mut self) {
        self.site = None;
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
        // (Its shortcuts are their letters' on the user's keyboard; its UI's page is given the key itself.)
        let named = lilyframe_host::keyboard::shortcut_key(key, mods);
        let toggle = key == KEY_F12 && mods == 0
            || named == KEY_I && command && (mods & keys::MOD_ALT != 0 || mods & keys::MOD_SHIFT != 0 && cfg!(not(target_os = "macos")));
        // (An application that did not ask for the keys keeps them: F12 is its own, as any other.)
        let ours = self.access == Access::Keys;
        if toggle && ours {
            if press {
                self.set_open(!self.open);
            }
            return Some(true);
        }
        if !ours && !self.open || self.served {
            return None;
        }
        // (Another process's page shown: it is asked over the link, as its UI's own buttons do.)
        let away = self.tabs.away();
        if named == keys::C && command && mods & keys::MOD_SHIFT != 0 {
            if press {
                if !self.open {
                    self.set_open(true);
                }
                if away {
                    let on = !self.tabs.picking;
                    self.tabs.send(&format!("[{{\"id\":0,\"op\":\"overlay.pick\",\"on\":{on}}}]"));
                } else {
                    let on = !self.inspector.pick;
                    self.inspector.set_pick(on);
                }
                self.settle = 3;
            }
            return Some(true);
        }
        // Cmd+Shift+M (Ctrl+Shift+M): device mode, as DevTools' device toolbar.
        if named == KEY_M && command && mods & keys::MOD_SHIFT != 0 {
            if press {
                if !self.open {
                    self.set_open(true);
                }
                if away {
                    let on = !self.tabs.device;
                    self.tabs.send(&format!("[{{\"id\":0,\"op\":\"device.set\",\"on\":{on}}}]"));
                } else {
                    self.inspector.change_device(|d| d.on = !d.on);
                }
                self.settle = 3;
            }
            return Some(true);
        }
        if key == keys::ESCAPE && (self.inspector.pick || away && self.tabs.picking) {
            if press {
                if away {
                    self.tabs.send("[{\"id\":0,\"op\":\"overlay.pick\",\"on\":false}]");
                }
                self.inspector.set_pick(false);
                self.settle = 3;
            }
            return Some(true);
        }
        if !self.open {
            return None;
        }
        if let Some(taken) = self.bar.as_mut().and_then(|b| b.key(host, key, action, mods, typed)) {
            self.settle = 3;
            return Some(taken);
        }
        let taken = self.pages.as_mut()?.key(host, key, action, mods, typed)?;
        self.settle = 3;
        Some(taken)
    }

    /// A character typed: the UI's when its page is focused.
    pub fn text(&mut self, host: &mut dyn Host, codepoint: u32) -> bool {
        self.open && (self.bar.as_mut().is_some_and(|b| b.text(host, codepoint)) || self.pages.as_mut().is_some_and(|p| p.text(host, codepoint)))
    }

    /// What an input method did: the UI's when its page is focused.
    pub fn compose(&mut self, host: &mut dyn Host, c: &lilyframe_host::composing::Composing) -> bool {
        self.open && (self.bar.as_mut().is_some_and(|b| b.compose(host, c)) || self.pages.as_mut().is_some_and(|p| p.compose(host, c)))
    }

    /// The caret in the UI's page when it is focused (`ViewPages::text_caret`).
    pub fn text_caret(&mut self) -> Option<Option<lilyframe_host::composing::TextCaret>> {
        if !self.open {
            return None;
        }
        self.bar.as_mut().and_then(|b| b.text_caret()).or_else(|| self.pages.as_mut().and_then(|p| p.text_caret()))
    }

    /// A pointer event (window coordinates): the panel's edge, its page, or the page in pick mode.
    pub fn pointer(&mut self, host: &mut dyn Host, view: &View, p: Pointer, mods: i32) -> Route {
        let mut route = Route::default();
        if !self.open {
            return route;
        }
        // In the list's units from here, those the panel, its UI's page and the stage are placed and drawn in.
        let (x, y) = self.list_point((p.x, p.y));
        let p = Pointer { x, y, ..p };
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
        // A device handle dragged: the size follows the pointer (the page is centred: its width grows by twice what the
        // pointer moved, so the handle stays under it).
        if let Some((handle, start, size)) = self.sizing {
            match p.kind {
                PointerKind::Move => {
                    let s = self.stage.map_or(1.0, |st| st.scale);
                    let (dx, dy) = ((p.x - start.0) / s, (p.y - start.1) / s);
                    let w = if handle == Handle::Bottom { size.0 } else { size.0 + 2.0 * dx };
                    let h = if handle == Handle::Right { size.1 } else { size.1 + dy };
                    self.inspector.change_device(|d| (d.width, d.height) = (w, h));
                    self.settle = 3;
                }
                PointerKind::Up => {
                    self.sizing = None;
                    self.settle = 3;
                }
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
                // (The device bar's field loses the keys to the UI it was pressed in.)
                if p.kind == PointerKind::Down
                    && let Some(bar) = self.bar.as_mut()
                {
                    bar.focus(None);
                }
                self.settle = 3;
                return Route { taken: true, main_left: r.main_left };
            }
        }
        // Device mode's bar (and its menu, over the stage while it is open).
        if let Some(bar) = self.bar.as_mut() {
            let r = bar.pointer(host, p, mods);
            if r.taken {
                self.settle = 3;
                return Route { taken: true, main_left: r.main_left };
            }
        }
        if p.kind == PointerKind::Up && std::mem::take(&mut self.swallow_release) {
            route.taken = true;
            return route;
        }
        // Device mode's handles (Responsive): under the pointer lit, pressed dragged.
        if let Some(st) = self.stage {
            let handle = if self.page_held { None } else { handle_at(&st, p.x, p.y) };
            if handle != self.over_handle {
                self.over_handle = handle;
                self.settle = 3;
            }
            if let Some(h) = handle {
                if p.kind == PointerKind::Down && p.button == 0 {
                    self.sizing = Some((h, (p.x, p.y), (self.inspector.device.width, self.inspector.device.height)));
                    self.settle = 3;
                }
                route.taken = true;
                route.main_left = !std::mem::replace(&mut self.off_page, true);
                return route;
            }
        }
        // Pick mode, over the page: what is under the pointer highlighted, a press selecting it.
        if self.inspector.pick && !self.covers(p.x, p.y) && matches!(p.kind, PointerKind::Move | PointerKind::Down) {
            let press = p.kind == PointerKind::Down;
            if !self.off_device(p.x, p.y) {
                let (x, y) = self.view_point((p.x, p.y));
                self.inspector.pick_pointer(view, x, y, press);
            }
            if press {
                self.swallow_release = true;
            }
            self.settle = 3;
            route.taken = true;
            return route;
        }
        // Device mode: the stage around the page is not the page's (unless a press on the page is held).
        if let Some(st) = self.stage {
            let inside = st.page.contains(p.x, p.y);
            if p.kind == PointerKind::Down && inside {
                self.page_held = true;
            }
            let held = self.page_held;
            if p.kind == PointerKind::Up {
                self.page_held = false;
            }
            if !inside && !held {
                route.taken = true;
                route.main_left = !std::mem::replace(&mut self.off_page, true);
            } else {
                self.off_page = false;
            }
        }
        route
    }

    /// A scripted key (a step): pressed, its character typed unless taken, released. True when it was the panel's.
    pub fn scripted_key(&mut self, host: &mut dyn Host, key: i32, mods: i32, typed: Option<char>) -> bool {
        let key = lilyframe_host::keyboard::place(key, mods);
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
        self.scripted_press(host, view, at, 0)
    }

    /// ... with the right button.
    pub fn scripted_right_click(&mut self, host: &mut dyn Host, view: &View, at: (f32, f32)) -> bool {
        self.scripted_press(host, view, at, 1)
    }

    fn scripted_press(&mut self, host: &mut dyn Host, view: &View, at: (f32, f32), button: u32) -> bool {
        let mut taken = false;
        for kind in [PointerKind::Move, PointerKind::Down, PointerKind::Up] {
            let r = self.pointer(host, view, Pointer { kind, x: at.0, y: at.1, button, notches: 0.0, shift: false }, 0);
            if kind == PointerKind::Down {
                taken = r.taken;
            }
        }
        taken
    }

    /// A scripted drag (a step) from `from` to `to`, in eight moves: the panel's when it took the press (its UI, its
    /// edge, a device handle), and then all of it is; false (nothing sent) otherwise.
    pub fn scripted_drag(&mut self, host: &mut dyn Host, view: &View, from: (f32, f32), to: (f32, f32)) -> bool {
        let at = |kind, (x, y): (f32, f32)| Pointer { kind, x, y, button: 0, notches: 0.0, shift: false };
        let (fx, fy) = self.list_point(from);
        if !self.covers(fx, fy) && !self.on_edge(fx, fy) && self.stage.is_none_or(|st| handle_at(&st, fx, fy).is_none()) {
            return false;
        }
        self.pointer(host, view, at(PointerKind::Move, from), 0);
        if !self.pointer(host, view, at(PointerKind::Down, from), 0).taken {
            return false;
        }
        for k in 1..=8 {
            let t = k as f32 / 8.0;
            self.pointer(host, view, at(PointerKind::Move, (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)), 0);
        }
        self.pointer(host, view, at(PointerKind::Up, to), 0);
        true
    }

    /// A scripted move (a step) to `at`: true when the panel took it.
    pub fn scripted_move(&mut self, host: &mut dyn Host, view: &View, at: (f32, f32)) -> bool {
        self.pointer(host, view, Pointer { kind: PointerKind::Move, x: at.0, y: at.1, button: 0, notches: 0.0, shift: false }, 0).taken
    }

    /// A trackpad's scroll at `at`: the UI's when it is over it.
    pub fn precise_scroll(&mut self, host: &mut dyn Host, at: (f32, f32), delta: (f64, f64), phase: u8, momentum: u8, mods: i32) -> bool {
        let at = self.list_point(at);
        if self.off_device(at.0, at.1) {
            return true;
        }
        if !self.covers(at.0, at.1) {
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
        let at = self.list_point(at);
        if self.off_device(at.0, at.1) {
            return true;
        }
        if !self.covers(at.0, at.1) {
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
        self.over_handle = None;
        let at = self.list_point(at);
        let bar = self.bar.as_mut().is_some_and(|b| !b.leave(at));
        let ui = self.pages.as_mut().is_some_and(|p| !p.leave(at));
        bar || ui
    }

    /// The pointer's look over the panel (its edge, its page), None elsewhere.
    pub fn cursor(&self) -> Option<CursorShape> {
        if !self.open {
            return None;
        }
        if self.resizing.is_some() || self.over_edge {
            return Some(CursorShape::Keyword(if self.dock == Dock::Right { CURSOR_COL_RESIZE } else { CURSOR_ROW_RESIZE }));
        }
        if let Some(h) = self.sizing.map(|s| s.0).or(self.over_handle) {
            return Some(CursorShape::Keyword(match h {
                Handle::Right => CURSOR_EW_RESIZE,
                Handle::Bottom => CURSOR_NS_RESIZE,
                Handle::Corner => CURSOR_NWSE_RESIZE,
            }));
        }
        if let Some(c) = self.bar.as_ref().and_then(|b| b.cursor()) {
            return Some(c);
        }
        // Off the device, on the stage: the arrow (not what the page last showed).
        if self.stage.is_some() && self.off_page && !self.page_held {
            return Some(CursorShape::Keyword(CURSOR_DEFAULT));
        }
        self.pages.as_ref().and_then(|p| p.cursor())
    }

    // Frames.

    /// Whether the panel wants a frame now: opened or closed, its UI's timers and changes, an exchange to settle.
    pub fn wants_frame(&mut self, now: Instant) -> bool {
        let terms = [
            ("endpoint", self.poll_endpoint()),
            ("settle", self.settle > 0),
            ("starting", self.open && self.pages.is_none() && self.window_ui.is_none() && !self.said_no_bridge),
            ("recompile", self.inspector.recompile),
            ("page", self.open && (self.pages.is_some() || self.window_ui.as_ref().is_some_and(|w| w.conn.is_some())) && self.tabs.pending()),
            ("news", !self.news.is_empty()),
            ("overlay", self.open && self.inspector.overlay_moving()),
            ("pages", self.pages.as_ref().is_some_and(|p| p.wants_frame(now))),
            ("bar", self.bar.as_ref().is_some_and(|b| b.wants_frame(now))),
            ("device", self.open && self.inspector.device.on && self.bar.is_none()),
        ];
        let wanted = terms.iter().any(|t| t.1);
        if wanted && std::env::var_os("FROGLIGHT_TRACE_INSPECTOR").is_some() {
            let on: Vec<&str> = terms.iter().filter(|t| t.1).map(|t| t.0).collect();
            let why = self.pages.as_ref().map(|p| p.wants_frame_why(now)).unwrap_or_default();
            eprintln!("inspector wants a frame: {on:?} {why}");
        }
        wanted
    }

    /// When the UI wants its next frame (its timers), for the loop's sleep.
    pub fn wake_at(&self) -> Option<Instant> {
        let every = if self.busy.is_some_and(|t| t.elapsed() < POLL_BUSY) { POLL_SOON } else { POLL_EVERY };
        let poll = self.server.as_ref().map(|_| Instant::now() + every);
        [self.pages.as_ref().and_then(|p| p.wake_at()), self.bar.as_ref().and_then(|b| b.wake_at()), poll].into_iter().flatten().min()
    }

    /// What came over the endpoint: the inspector's window connecting or leaving, requests (kept for the next frame).
    /// True when a frame is wanted for it.
    fn poll_endpoint(&mut self) -> bool {
        let Some(server) = self.server.as_mut() else { return false };
        let mut wanted = false;
        for event in server.poll() {
            match event {
                AgentEvent::Connected { id, name } => {
                    self.busy = Some(Instant::now());
                    if let Some(w) = self.window_ui.as_mut()
                        && w.conn.is_none()
                        && name == "window"
                    {
                        w.conn = Some(id);
                        w.greet = true;
                    } else {
                        // An agent: the UI shows that one is connected.
                        println!("inspector: agent {name:?} connected");
                        self.agent_conns.push((id, name.clone()));
                        self.inspector.agents = self.agent_conns.len();
                        self.inspector.agent(true, &name);
                    }
                    wanted = true;
                }
                AgentEvent::Request { id, text } => {
                    self.asked.push((id, text));
                    self.busy = Some(Instant::now());
                    wanted = true;
                }
                AgentEvent::Left { id, name } => {
                    if let Some(w) = self.window_ui.as_mut()
                        && w.conn == Some(id)
                    {
                        w.gone = true;
                        wanted = true;
                    } else if let Some(i) = self.agent_conns.iter().position(|(c, _)| *c == id) {
                        println!("inspector: agent {name:?} left");
                        self.agent_conns.remove(i);
                        self.inspector.agents = self.agent_conns.len();
                        self.inspector.agent(!self.agent_conns.is_empty(), &name);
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
            if self.agents {
                self.serve_closed(list, page);
            }
            return;
        }
        let Inspected { view, mut scripts, site, mut info } = page;
        // Another page shown (or its process, after it navigated): the UI starts again on it.
        if self.tabs.take_restart() {
            match self.window_ui.as_ref().map(|w| w.conn) {
                Some(Some(id)) => {
                    if let Some(server) = self.server.as_mut() {
                        server.send(id, RESTART);
                    }
                    self.tabs.ui_opened();
                }
                Some(None) => self.tabs.ui_opened(),
                None => self.keep_keys = self.pages.take().is_some_and(|p| p.focused().is_none()),
            }
        }
        if self.pages.is_none() && self.window_ui.is_none() && !self.start(host, view, scripts.is_some(), site) {
            return;
        }
        if self.served && self.window_ui.as_ref().is_some_and(|w| w.greet) {
            self.open_site(view, scripts.is_some(), site);
        }
        info.fps = self.frames.len() as f64;
        self.poll_endpoint();
        // Device mode's bar: opened while it is on (in the inspected window, wherever the UI is), dropped when it is off.
        if !self.inspector.device.on {
            self.bar = None;
        } else if self.bar.is_none() {
            self.open_bar(host);
        }
        if let Some(st) = self.stage {
            self.inspector.device_shown(st.scale);
        }
        let bar_place = self.bar_place();
        {
            let page_scripts = scripts.as_mut().map(|(s, w)| (&mut **s, &mut **w as &mut dyn JsWorld));
            let mut target = Target { view: &mut *view, scripts: page_scripts, live: self.site.as_mut(), list: Some(&*list), info };
            // (Before the panel's page has its turn: it is greeted with what is selected.)
            if let Some((selector, up)) = self.selects.take().filter(|_| !self.tabs.away()) {
                self.inspector.select_first(&mut target, &selector, up);
            }
            // The events of this frame, for the endpoint's connections too.
            let mut events = Vec::new();
            // The panel's page: its scripts' turn (its timers, the pointer's last move), then its requests, answered
            // against the page as it was just drawn (what painted a point is read from this frame's list).
            if let Some(pages) = self.pages.as_mut() {
                pages.layout(&[Placement::whole(PAGE, self.place, BACKGROUND)]);
                pages.before_frame(host);
                for _ in 0..PUMPS {
                    let Some(asked) = pages.call_function(PAGE, "__lilyInspectorOutbox", "") else { break };
                    let mut out = match asked.is_empty() {
                        true => Vec::new(),
                        false => ask(&mut self.inspector, &mut self.tabs, &mut self.news, &asked, &mut target).0,
                    };
                    // (What the page's own process said, when it is another's.)
                    for text in self.tabs.heard() {
                        pages.call_function(PAGE, "__lilyInspectorReceive", &text);
                        self.settle = 3;
                    }
                    out.extend(self.tabs.take_news());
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
            // The device bar's, the same way; the events of its requests go to the UI too (and the UI's to it, below).
            if let (Some(bar), Some(place)) = (self.bar.as_mut(), bar_place) {
                bar.layout(&[Placement::whole(BAR_PAGE, place, 0)]);
                bar.before_frame(host);
                for _ in 0..PUMPS {
                    let Some(asked) = bar.call_function(BAR_PAGE, "__lilyInspectorOutbox", "") else { break };
                    let mut out = if asked.is_empty() { Vec::new() } else { self.inspector.handle_batch(&asked, &mut target) };
                    let news = self.inspector.take_events();
                    out.extend(news.iter().cloned());
                    if !news.is_empty()
                        && let Some(pages) = self.pages.as_mut()
                    {
                        pages.call_function(PAGE, "__lilyInspectorReceive", &format!("[{}]", news.join(",")));
                    }
                    events.extend(news);
                    if out.is_empty() {
                        break;
                    }
                    bar.call_function(BAR_PAGE, "__lilyInspectorReceive", &format!("[{}]", out.join(",")));
                    self.settle = 3;
                }
            }
            // The endpoint's: the inspector's window (told where it is when it connects), each answered alone, and the
            // events to every one of them (and to the panel's page, those their requests raised).
            if let Some(server) = self.server.as_mut() {
                if let Some(w) = self.window_ui.as_mut()
                    && std::mem::take(&mut w.greet)
                    && !self.served
                {
                    self.inspector.docked("window");
                }
                let window = self.window_ui.as_ref().and_then(|w| w.conn);
                for (id, text) in std::mem::take(&mut self.asked) {
                    if window == Some(id) && self.tabs.listed() {
                        let (out, hello) = ask(&mut self.inspector, &mut self.tabs, &mut self.news, &text, &mut target);
                        if !out.is_empty() {
                            server.send(id, &format!("[{}]", out.join(",")));
                        }
                        if hello {
                            self.inspector.docked("window");
                        }
                    } else {
                        answer_agent(&mut self.inspector, server, &self.agent_conns, id, &text, &mut target);
                    }
                    self.settle = 3;
                }
                if let Some(id) = window {
                    for text in self.tabs.heard().into_iter().chain(self.tabs.take_news().map(|n| format!("[{n}]"))) {
                        server.send(id, &text);
                        self.settle = 3;
                    }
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
            // What changed device mode (the UI's button, an agent, a handle) reaches the bar.
            let device_news: Vec<&String> = events.iter().filter(|e| e.contains("\"event\":\"device\"")).collect();
            if !device_news.is_empty()
                && let Some(bar) = self.bar.as_mut()
            {
                let joined = device_news.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",");
                bar.call_function(BAR_PAGE, "__lilyInspectorReceive", &format!("[{joined}]"));
            }
        }
        // (Device mode as another process's page has it, remembered with the panel's settings: that process saves none.)
        if let Some(Json::Object(mut device)) = self.tabs.take_device() {
            device.remove("event");
            self.inspector.remember("device", Json::Object(device));
        }
        if let Some(prefs) = self.inspector.take_prefs()
            && !self.served
        {
            self.save_prefs(&prefs);
        }
        // What the UI asked of the host itself: another side, a window of its own, to close.
        if let Some(side) = self.inspector.dock_request.take()
            && !self.served
        {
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
        self.inspector.open_request = false;
        if std::mem::take(&mut self.inspector.close_request) || self.window_ui.as_ref().is_some_and(|w| w.gone) {
            self.set_open(false);
            return;
        }
        if self.window_ui.as_ref().is_some_and(|w| w.failed) {
            if self.served {
                self.set_open(false);
                return;
            }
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
        // (In device mode, through the page's matrix, within the stage.)
        let stage = self.stage;
        if let Some(st) = stage {
            list.push_clip(st.room);
            list.push_matrix([st.scale, 0.0, 0.0, st.scale, st.page.x, st.page.y]);
        }
        list.push_clip(view.bounds);
        self.inspector.draw_overlay(view, host, list, dom);
        list.pop_clip();
        if stage.is_some() {
            list.pop_matrix();
            list.pop_clip();
        }
        if let Some(bar) = self.bar.as_mut() {
            bar.frame(host, list, scale);
        }
        if let Some(pages) = self.pages.as_mut() {
            pages.frame(host, list, scale);
        }
    }

    /// The inspector closed, agents connected: their requests answered against the page just drawn (`list`), the
    /// events sent to them. What shows the user something (a node selected or highlighted, a draw item outlined, pick
    /// mode, device mode, a side to dock at, `open`) opens the inspector, which shows it from its next frame.
    fn serve_closed(&mut self, list: &DrawList, page: Inspected) {
        self.poll_endpoint();
        let Inspected { view, mut scripts, site, info } = page;
        let asked = std::mem::take(&mut self.asked);
        if !asked.is_empty() {
            self.open_site(view, scripts.is_some(), site);
        }
        let Some(server) = self.server.as_mut() else { return };
        {
            let page_scripts = scripts.as_mut().map(|(s, w)| (&mut **s, &mut **w as &mut dyn JsWorld));
            let mut target = Target { view: &mut *view, scripts: page_scripts, live: self.site.as_mut(), list: Some(list), info };
            for (id, text) in asked {
                answer_agent(&mut self.inspector, server, &self.agent_conns, id, &text, &mut target);
            }
        }
        let events = self.inspector.take_events();
        if !events.is_empty() {
            server.broadcast(&format!("[{}]", events.join(",")));
        }
        if let Some(prefs) = self.inspector.take_prefs() {
            self.save_prefs(&prefs);
        }
        self.inspector.close_request = false;
        let i = &self.inspector;
        let shows = i.open_request || i.highlight.is_some() || i.paint_highlight.is_some() || i.pick || i.device.on || i.dock_request.is_some();
        self.inspector.open_request = false;
        if shows {
            // (A side to dock at is taken at the open inspector's first frame, as the UI's own request would be.)
            self.set_open(true);
        }
    }

    /// Opens device mode's bar (`device.html`, beside the UI's files): a page of its own, no grants, transparent under
    /// its strip (its menu opens over the page).
    fn open_bar(&mut self, host: &mut dyn Host) {
        let (Some(folder), Some(place)) = (self.folder.clone(), self.bar_place()) else { return };
        if self.worlds.is_none() || !crate::js::available() {
            return;
        }
        let mut bar = ViewPages::new(self.worlds.clone(), Grants::none(), self.options.clone());
        bar.virtual_clock = self.virtual_clock;
        match bar.open_page(host, BAR_PAGE, &folder.to_string_lossy(), "device.html", (place.w.max(1.0) as f64, place.h.max(1.0) as f64), None, false) {
            Ok(()) => {
                bar.layout(&[Placement::whole(BAR_PAGE, place, 0)]);
                self.bar = Some(bar);
                self.settle = 3;
            }
            Err(e) => {
                eprintln!("inspector: the device bar could not be opened: {e}");
                self.inspector.change_device(|d| d.on = false);
            }
        }
    }

    /// The UI drawn as it is at its place (a live resize's frame, drawn while the events are polled): nothing asked or
    /// answered.
    pub fn redraw(&mut self, host: &mut dyn Host, list: &mut DrawList, scale: f32) {
        if !self.open {
            return;
        }
        let place = self.place;
        if let (Some(bar), Some(at)) = (self.bar.as_mut(), self.stage.map(|s| s.bar)) {
            bar.layout(&[Placement::whole(BAR_PAGE, at, 0)]);
            bar.frame(host, list, scale);
        }
        if let Some(pages) = self.pages.as_mut() {
            pages.layout(&[Placement::whole(PAGE, place, BACKGROUND)]);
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
        if let Err(e) = write_ui(&folder) {
            self.said_no_bridge = true;
            eprintln!("inspector: its UI could not be written to {}: {e}", folder.display());
            return false;
        }
        self.folder = Some(folder.clone());
        if !std::mem::replace(&mut self.prefs_loaded, true) {
            self.load_prefs();
        }
        // Device mode as it was left (it ended with the inspector).
        if !self.inspector.device.on && !self.tabs.away() {
            self.inspector.device_from_prefs();
        }
        self.open_site(view, has_scripts, site);
        self.tabs.ui_opened();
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
        if !std::mem::take(&mut self.keep_keys) {
            pages.focus(Some(PAGE));
        }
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
        self.read_prefs();
        if let Some(view) = self.opens_on.take() {
            self.inspector.remember("view", Json::String(view));
        }
    }

    fn read_prefs(&mut self) {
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
    restart: bool,
}

/// Told to the inspector's window when another page is shown: its UI starts again, over the same link.
const RESTART: &str = "[{\"event\":\"restart\"}]";

impl RemoteUi {
    /// Requests sent (a JSON array's text); false when the link is closed.
    pub fn send(&self, text: &str) -> bool {
        self.client.send(text).is_ok()
    }

    /// What came since the last call, in order.
    pub fn take(&self) -> Vec<String> {
        self.heard.lock().unwrap_or_else(|p| p.into_inner()).drain(..).collect()
    }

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
        Ok(RemoteUi { client, heard, closed, restart: false })
    }

    /// Something came (or the link closed): a frame is wanted.
    pub fn pending(&self) -> bool {
        self.closed() || !self.heard.lock().unwrap_or_else(|p| p.into_inner()).is_empty()
    }

    /// The inspected page's FrogLight closed the link (it docked the inspector again, closed it, or ended).
    pub fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Another page is shown: the UI's page is to be opened again in this window. What came since waits for it.
    pub fn take_restart(&mut self) -> bool {
        std::mem::take(&mut self.restart)
    }

    /// The UI's turn, before its page's frame: what it asks sent, what came handed to it. `call` runs one of its page's
    /// functions (None: its scripts have not started, and what came waits). True when anything went either way.
    pub fn pump(&mut self, call: &mut dyn FnMut(&str, &str) -> Option<String>) -> bool {
        let mut exchanged = false;
        for _ in 0..PUMPS {
            let Some(asked) = call("__lilyInspectorOutbox", "") else { break };
            if !asked.is_empty() && !self.send(&asked) {
                self.closed.store(true, Ordering::SeqCst);
            }
            let mut heard = self.take();
            if let Some(at) = heard.iter().position(|text| text == RESTART) {
                let mut queue = self.heard.lock().unwrap_or_else(|p| p.into_inner());
                heard.drain(at + 1..).rev().for_each(|text| queue.push_front(text));
                self.restart = true;
                return true;
            }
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
pub(crate) mod tests {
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
        assert_eq!(p.split(window, 1.0), window);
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
        assert_eq!(p.split(window, 1.0), window);
        assert!(!p.hit(1100.0, 400.0) && !p.on_edge(740.0, 300.0));
        // Closed, the window and the endpoint go with it; docked again, the panel has its side back.
        p.server = Some(AgentServer::bind(0).unwrap());
        p.set_open(false);
        assert!(!p.detached() && p.server.is_none());
        p.set_open(true);
        assert_eq!(p.split(window, 1.0), Rect::new(0.0, 0.0, 740.0, 800.0));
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
        // (A program that ends at once: `true`, which Windows has not.)
        w.child = if cfg!(windows) {
            std::process::Command::new("cmd").args(["/C", "exit", "0"]).spawn().ok()
        } else {
            std::process::Command::new("/usr/bin/true").spawn().ok()
        };
        assert!(w.child.is_some(), "the stand-in program did not start");
        q.window_ui = Some(w);
        poll_until(&mut q, "its end seen", |q| q.window_ui.as_ref().unwrap().failed);
        // While it is detached, the endpoint is looked at often.
        assert!(q.wake_at().is_some_and(|t| t <= Instant::now() + POLL_EVERY));
    }

    /// The next message an agent heard, as JSON (its answers and the events come as arrays).
    fn heard(rx: &std::sync::mpsc::Receiver<Option<String>>, what: &str) -> lilyframe_host::json::Json {
        let text = rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| panic!("{what}")).expect(what);
        lilyframe_host::json::parse(&text).unwrap_or_else(|| panic!("{what}: {text}"))
    }

    #[test]
    fn agents_are_answered_while_the_inspector_is_closed_and_what_they_show_opens_it() {
        use lilyframe_host::json::Json;
        let dir = std::env::temp_dir().join(format!("froglight-agents-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body><div id=card class=card>A card</div><p>after</p></body>").unwrap();
        let folder = dir.to_string_lossy().into_owned();
        let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        let list = DrawList::new();
        // Closed, serving agents (as `serve_agents` leaves it, without writing agent.json in the user's cache).
        let mut p = panel(false);
        p.server = Some(AgentServer::bind(0).unwrap());
        p.agents = true;
        assert!(!p.serves_agents(), "no agent yet: the host tracks no owners");
        let (client, rx) = connect(&mut p, "claude");
        poll_until(&mut p, "the agent seen", |p| p.serves_agents());
        assert_eq!(p.inspector.agents, 1);
        let serve = |p: &mut Panel, opened: &mut lilyframe_host::Opened| {
            let page = Inspected { view: &mut opened.view, scripts: None, site: Some((&folder, "index.html")), info: HostInfo::default() };
            p.serve_closed(&list, page);
        };
        // A question is answered, the inspector stays closed; the events so far (it connected) go to it.
        client.send(r##"[{"id":1,"op":"node.query","text":"#card","limit":1}]"##).unwrap();
        poll_until(&mut p, "its request kept", |p| !p.asked.is_empty());
        serve(&mut p, &mut opened);
        let answer = heard(&rx, "an answer");
        let node = answer.array()[0].get("result").and_then(|r| r.get("nodes")).map(|n| n.array()[0].get("node").and_then(Json::str).unwrap().to_string());
        let node = node.expect("#card found");
        let events = heard(&rx, "the events");
        assert!(events.array().iter().any(|e| e.get("event").and_then(Json::str) == Some("agent")), "{events:?}");
        assert!(!p.is_open());
        // Selecting shows the user something: the inspector opens, and the UI is told who selected what.
        client.send(&format!(r#"[{{"id":2,"op":"node.select","node":"{node}"}}]"#)).unwrap();
        poll_until(&mut p, "its request kept", |p| !p.asked.is_empty());
        serve(&mut p, &mut opened);
        assert!(heard(&rx, "an answer").array()[0].get("result").is_some());
        let events = heard(&rx, "the events");
        let select = events.array().iter().find(|e| e.get("event").and_then(Json::str) == Some("select")).expect("a select event").clone();
        assert_eq!(select.get("node").and_then(Json::str), Some(node.as_str()));
        assert_eq!(select.get("by").and_then(Json::str), Some("claude"));
        assert!(p.is_open(), "what an agent shows opens the inspector");
        // Closed again, the agents' endpoint stays (it is not the inspector's window's).
        p.set_open(false);
        assert!(p.server.is_some() && p.serves_agents());
        // An agent asking `open` opens it too.
        client.send(r#"[{"id":3,"op":"open"}]"#).unwrap();
        poll_until(&mut p, "its request kept", |p| !p.asked.is_empty());
        serve(&mut p, &mut opened);
        assert!(p.is_open());
        p.set_open(false);
        // It leaves: no agent left, and the UI is told.
        drop(client);
        poll_until(&mut p, "its leaving seen", |p| !p.serves_agents());
        assert_eq!(p.inspector.agents, 0);
        let events = p.inspector.take_events().join(",");
        assert!(events.contains(r#""connected":false"#), "{events}");
        std::fs::remove_dir_all(&dir).ok();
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
        // Another page shown: the UI's page is opened again, and what comes after is the new one's.
        server.send(conn, RESTART);
        server.send(conn, r#"[{"event":"pages","pages":[],"current":7}]"#);
        let mut heard = Vec::new();
        let until = Instant::now() + Duration::from_secs(5);
        while !remote.take_restart() {
            assert!(Instant::now() < until, "told to start again");
            remote.pump(&mut |name, arg| Some(if name == "__lilyInspectorReceive" { heard.push(arg.to_owned()) }).map(|()| String::new()));
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(heard.is_empty(), "nothing of it for the page that goes: {heard:?}");
        assert!(!remote.closed(), "over the same link");
        while heard.is_empty() {
            assert!(Instant::now() < until, "the new page hears it");
            remote.pump(&mut |name, arg| Some(if name == "__lilyInspectorReceive" { heard.push(arg.to_owned()) }).map(|()| String::new()));
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(heard[0].contains("pages"));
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
        let page = p.split(window, 1.0);
        assert_eq!(page, Rect::new(0.0, 0.0, 740.0, 800.0));
        assert!(p.hit(1000.0, 10.0) && !p.hit(700.0, 10.0));
        assert!(p.on_edge(740.0, 300.0) && !p.on_edge(760.0, 300.0));
        p.dock = Dock::Bottom;
        let page = p.split(window, 1.0);
        assert_eq!(page, Rect::new(0.0, 0.0, 1200.0, 480.0));
        assert!(p.hit(10.0, 700.0) && !p.hit(10.0, 400.0));
        // A small window: the page keeps some room, the panel too.
        p.dock = Dock::Right;
        let page = p.split(Rect::new(0.0, 0.0, 500.0, 300.0), 1.0);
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

    /// An application's window has the inspector it asked for: none, one its program opens, or one with its keys. What
    /// it did not ask for is the page's: F12 and the others are keys as any.
    #[test]
    fn an_application_chooses_what_opens_it() {
        let host: &mut dyn Host = &mut host::FakeHost;
        let read = |text: &str| Access::read(&json::parse(text).unwrap());
        assert_eq!((read("false"), read("\"off\""), read("\"program\""), read("true"), read("\"keys\"")), (Some(Access::Off), Some(Access::Off), Some(Access::Program), Some(Access::Keys), Some(Access::Keys)));
        assert_eq!(read("7"), None);
        let all = [(KEY_F12, 0), (KEY_I, keys::MOD_SUPER | keys::MOD_ALT), (keys::C, keys::MOD_SUPER | keys::MOD_SHIFT), (KEY_M, keys::MOD_SUPER | keys::MOD_SHIFT)];
        for access in [Access::Off, Access::Program] {
            let mut p = panel(false);
            p.set_access(access);
            for (key, mods) in all {
                assert_eq!(p.key(host, key, keys::PRESS, mods, None), None, "{access:?}: the page's");
                assert!(!p.is_open());
            }
            p.command(r#"{"op":"openDevTools"}"#);
            assert_eq!(p.is_open(), access == Access::Program, "{access:?}: opened by its program");
            assert_eq!(p.key(host, KEY_F12, keys::PRESS, 0, None), None, "{access:?}: open, F12 is still the page's");
        }
        // On an element: Elements shown as it opens, whatever panel it was left on; looked up once it is up.
        for (access, selects) in [(Access::Off, None), (Access::Program, Some(("#frog".to_string(), false)))] {
            let mut p = panel(false);
            p.set_access(access);
            p.command(r##"{"op":"openDevTools","select":"#frog"}"##);
            assert_eq!((p.selects.clone(), p.opens_on.is_some()), (selects.clone(), selects.is_some()), "{access:?}");
        }
        let mut p = panel(true);
        p.command(r##"{"op":"openDevTools","select":"#frog"}"##);
        assert!(p.is_open() && p.opens_on.is_none() && p.selects == Some(("#frog".to_string(), true)));
        // Taken back while it is open: it closes, and nothing opens it again.
        let mut p = panel(true);
        p.command(r#"{"op":"inspectorAccess","access":false}"#);
        assert!(!p.is_open());
        p.command(r#"{"op":"toggleDevTools"}"#);
        assert!(!p.is_open());
        assert!(p.command(r#"{"op":"inspectorServe"}"#).is_none(), "nor is its page served");
        assert!(p.server.is_none());
    }

    /// The panel in a window whose program keeps a bar over its pages: docked under the bar, whose page keeps its size;
    /// the program is told its side and size, and the pages' room.
    #[test]
    fn the_panel_docks_within_the_part_its_program_keeps_for_its_pages() {
        let mut p = panel(true);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        p.command(r#"{"op":"inspectorPages","pages":[{"id":7,"title":"A","url":"http://a/"}],"current":7,"insets":{"top":80,"right":100}}"#);
        assert_eq!(p.split(window, 1.0), window, "the bar's page is left whole");
        assert_eq!(p.place, Rect::new(640.0, 80.0, 460.0, 720.0));
        assert_eq!(p.room(), Some(Rect::new(0.0, 0.0, 640.0, 800.0)), "what the views keep out of is the panel's side");
        assert!(!p.takes((700.0, 40.0)) && p.takes((700.0, 90.0)) && !p.takes((1150.0, 90.0)));
        assert_eq!(p.take_news(), [r#"{"ev":"inspector","open":true,"side":"right","size":460,"page":7}"#]);
        assert!(p.take_news().is_empty(), "said once");
        p.set_open(false);
        assert_eq!(p.split(window, 1.0), window);
        assert_eq!(p.room(), None);
        assert_eq!(p.take_news(), [r#"{"ev":"inspector","open":false,"side":"right","size":0,"page":7}"#]);
    }

    /// A page in a process of its own (a browser's tab) shown by its window's panel: its process opens an endpoint for
    /// that panel when the program asks it to, the panel's UI is answered by it, and the panel gone, it stops.
    #[test]
    fn a_page_of_another_process_answers_the_window_s_panel() {
        let folder = page_dir("served");
        let mut opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        let info = || HostInfo { host: "FrogLight".into(), title: "Served".into(), url: folder.clone(), frame_ms: 0.0, fps: 0.0, memory_mb: 0.0, performance: None };
        let list = DrawList::new();
        // Its process: no panel of its own, no key.
        let mut served = panel(false);
        served.set_access(Access::Program);
        served.folder = Some(PathBuf::from(&folder));
        served.prefs_loaded = true;
        let said = served.command(r#"{"op":"inspectorServe"}"#).expect("its endpoint");
        let said = json::parse(&said).unwrap();
        assert_eq!(said.get("ev").and_then(Json::str), Some("inspector-endpoint"));
        let url = said.get("url").and_then(Json::str).unwrap().to_owned();
        assert!(served.is_open() && served.take_news().is_empty(), "the program is told of the window's panel, not of this");
        assert_eq!(served.split(Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).w, 400.0, "the page keeps its window");
        // The window's.
        let mut p = panel(true);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        p.command(r#"{"op":"inspectorPages","pages":[{"id":3,"title":"One","url":"http://one/"},{"id":7,"title":"Two","url":"http://two/"}],"current":7}"#);
        p.split(window, 1.0);
        p.command(&format!(r#"{{"op":"inspectorConnect","id":7,"url":{}}}"#, json::quote(&url)));
        p.tabs.ui_opened();
        let mut other = lilyframe_host::open_site(&folder, "index.html", 1200.0, 800.0, Some(ViewOptions::default())).unwrap();
        let mut asks = |p: &mut Panel, text: &str| {
            let mut target = Target { view: &mut other.view, scripts: None, live: None, list: None, info: info() };
            ask(&mut p.inspector, &mut p.tabs, &mut p.news, text, &mut target)
        };
        let (own, _) = asks(&mut p, r#"[{"id":1,"op":"prefs.get"},{"id":2,"op":"hello"}]"#);
        let answered: Vec<f64> = own.iter().filter_map(|a| json::parse(a)?.get("id")?.num()).collect();
        assert!(!answered.contains(&2.0), "asked of the page's process: {own:?}");
        let until = Instant::now() + Duration::from_secs(10);
        let answer = loop {
            assert!(Instant::now() < until, "answered by the page's process");
            served.poll_endpoint();
            for (id, text) in std::mem::take(&mut served.asked) {
                let mut target = Target { view: &mut opened.view, scripts: None, live: None, list: Some(&list), info: info() };
                answer_agent(&mut served.inspector, served.server.as_mut().unwrap(), &[], id, &text, &mut target);
            }
            p.tabs.pending();
            if let Some(text) = p.tabs.heard().into_iter().find(|t| t.contains("\"id\":2")) {
                break text;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        assert!(answer.contains("Served"), "{answer}");
        // Another page chosen in the list: the program's to switch, nothing of it goes to the page.
        let (chosen, _) = asks(&mut p, r#"[{"id":4,"op":"page.select","page":3}]"#);
        assert!(chosen[0].contains("\"id\":4"), "{chosen:?}");
        assert!(p.take_news().iter().any(|n| n == r#"{"ev":"inspector-select","id":3}"#));
        // The window's panel closed: the page's process stops serving, by itself.
        p.set_open(false);
        poll_until(&mut served, "its panel seen gone", |s| s.window_ui.as_ref().is_none_or(|w| w.gone));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_edge_is_dragged_and_pick_mode_keeps_its_release() {
        let mut p = panel(true);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        p.split(window, 1.0);
        let host: &mut dyn Host = &mut host::FakeHost;
        let mut opened = lilyframe_host::open_site(&page_dir("edge"), "index.html", 740.0, 800.0, None).unwrap();
        // Laid out and drawn once, so that what is under the pointer is known.
        opened.view.frame(host, &mut DrawList::new(), Rect::new(0.0, 0.0, 740.0, 800.0), 1.0).unwrap();
        let view = &opened.view;
        let at = |kind, x, y| Pointer { kind, x, y, button: 0, notches: 0.0, shift: false };
        assert!(p.pointer(host, view, at(PointerKind::Move, 741.0, 300.0), 0).taken == false);
        assert!(matches!(p.cursor(), Some(CursorShape::Keyword(CURSOR_COL_RESIZE))));
        // The band is the panel's own: the page's last points (its scroll bar, a menu at its right) stay the page's.
        assert!(!p.pointer(host, view, at(PointerKind::Down, 738.0, 300.0), 0).taken, "a press beside the panel is the page's");
        assert!(!p.pointer(host, view, at(PointerKind::Up, 738.0, 300.0), 0).taken);
        assert!(!p.takes((738.0, 300.0)) && p.takes((741.0, 300.0)));
        assert!(p.pointer(host, view, at(PointerKind::Down, 741.0, 300.0), 0).taken);
        assert!(p.pointer(host, view, at(PointerKind::Move, 641.0, 300.0), 0).taken);
        assert!(p.pointer(host, view, at(PointerKind::Up, 641.0, 300.0), 0).taken);
        assert_eq!(p.split(window, 1.0).w, 640.0, "100 points wider");
        // Pick mode: a press on the page selects, and neither it nor its release is the page's.
        p.inspector.set_pick(true);
        assert!(p.takes((50.0, 30.0)), "nor a title bar's to drag the window by");
        assert!(p.pointer(host, view, at(PointerKind::Move, 50.0, 30.0), 0).taken);
        assert!(p.pointer(host, view, at(PointerKind::Down, 50.0, 30.0), 0).taken);
        assert!(!p.inspector.pick, "a press ends pick mode");
        assert!(p.pointer(host, view, at(PointerKind::Up, 50.0, 30.0), 0).taken);
        assert!(!p.pointer(host, view, at(PointerKind::Down, 50.0, 30.0), 0).taken, "the next press is the page's");
        let events = p.inspector.take_events();
        assert!(events.iter().any(|e| e.contains("\"picked\"")), "{events:?}");
        let _ = std::fs::remove_dir_all(page_dir("edge"));
    }

    /// The page zoomed (Ctrl and the wheel, `--zoom`): the host draws the list zoomed, so the panel is placed in the
    /// window's points over the zoom, and the pointer comes in the window's points. Its edge, its part of the window and
    /// pick mode follow the pointer where they are drawn: at 125 % the edge drawn at the window's x 625 is the list's
    /// 500, at 80 % the one drawn at 832 is the list's 1040.
    #[test]
    fn the_panel_and_pick_mode_read_the_pointer_where_they_are_drawn_at_any_zoom() {
        use lilyframe_host::json::Json;
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        let host: &mut dyn Host = &mut host::FakeHost;
        let at = |kind, (x, y): (f32, f32)| Pointer { kind, x, y, button: 0, notches: 0.0, shift: false };
        for zoom in [1.0f32, 1.25, 0.8] {
            let mut p = panel(true);
            let list = Rect::new(0.0, 0.0, window.w / zoom, window.h / zoom);
            let page = p.split(list, zoom);
            let mut opened = lilyframe_host::open_site(&page_dir("zoom"), "index.html", page.w as f64, page.h as f64, None).unwrap();
            opened.view.set_zoom(zoom);
            opened.view.frame(host, &mut DrawList::new(), page, zoom).unwrap();
            let view = &opened.view;
            let drawn = |x: f32, y: f32| (x * zoom, y * zoom);
            let z = zoom * 100.0;
            // The panel's part of the window, and the page's beside it.
            assert!(p.hit(drawn(page.w + 10.0, 300.0).0, drawn(page.w + 10.0, 300.0).1), "at {z}%: the panel");
            assert!(!p.hit(drawn(page.w - 10.0, 300.0).0, drawn(page.w - 10.0, 300.0).1), "at {z}%: the page");
            assert!(!p.wheel(host, drawn(page.w - 10.0, 300.0), 1.0, 0), "at {z}%: the page's wheel");
            // The edge: the resize cursor over it, dragged 100 of the window's points (100 / zoom of the list's).
            assert!(!p.pointer(host, view, at(PointerKind::Move, drawn(page.w - 30.0, 300.0)), 0).taken);
            assert!(p.cursor().is_none(), "at {z}%: off the edge");
            let edge = drawn(page.w, 300.0);
            assert!(!p.pointer(host, view, at(PointerKind::Move, edge), 0).taken);
            assert!(matches!(p.cursor(), Some(CursorShape::Keyword(CURSOR_COL_RESIZE))), "at {z}%: on the edge");
            assert!(p.pointer(host, view, at(PointerKind::Down, edge), 0).taken);
            assert!(p.pointer(host, view, at(PointerKind::Move, (edge.0 - 100.0, edge.1)), 0).taken);
            assert!(p.pointer(host, view, at(PointerKind::Up, (edge.0 - 100.0, edge.1)), 0).taken);
            let narrower = p.split(list, zoom).w;
            assert!((narrower - (page.w - 100.0 / zoom)).abs() < 0.01, "at {z}%: {narrower} for {}", page.w);
            // Pick mode: the press picks what is drawn under it, at its point in the page's units.
            p.inspector.set_pick(true);
            assert!(p.pointer(host, view, at(PointerKind::Move, drawn(150.0, 50.0)), 0).taken);
            assert!(p.inspector.highlight.is_some(), "at {z}%: the box under the pointer");
            assert!(p.pointer(host, view, at(PointerKind::Down, drawn(150.0, 50.0)), 0).taken);
            let events: Vec<Json> = p.inspector.take_events().iter().map(|e| lilyframe_host::json::parse(e).unwrap()).collect();
            let picked = events.iter().find(|e| e.get("event").and_then(Json::str) == Some("picked")).expect("picked");
            let (x, y) = (picked.get("x").and_then(Json::num).unwrap(), picked.get("y").and_then(Json::num).unwrap());
            assert!((x - 150.0).abs() < 0.01 && (y - 50.0).abs() < 0.01, "at {z}%: picked at ({x}, {y})");
        }
        let _ = std::fs::remove_dir_all(page_dir("zoom"));
    }

    /// A device in Responsive at `w`×`h`, at 100 % (its handles show).
    fn responsive(p: &mut Panel, w: f32, h: f32) {
        p.inspector.change_device(|d| {
            (d.on, d.preset, d.width, d.height, d.zoom) = (true, None, w, h, Some(1.0));
        });
    }

    #[test]
    fn a_device_is_placed_under_its_bar_fitted_zoomed_or_left_aligned() {
        let area = Rect::new(0.0, 0.0, 740.0, 800.0);
        let mut d = Device::default();
        d.on = true;
        // iPhone 14 Pro (393 × 852) fitted: the room's height minus its margins decides.
        let st = stage_in(area, &d);
        assert_eq!(st.bar, Rect::new(0.0, 0.0, 740.0, BAR_HEIGHT));
        assert_eq!(st.room, Rect::new(0.0, BAR_HEIGHT, 740.0, 800.0 - BAR_HEIGHT));
        // (In 32nds, rounded down: each scale rasterizes the page's faces anew, inspect_device.rs.)
        let fit = ((800.0 - BAR_HEIGHT - 2.0 * STAGE_MARGIN) / 852.0 * 32.0).floor() / 32.0;
        assert!((st.scale - fit).abs() < 1e-4, "{st:?}");
        assert_eq!(st.page.y, BAR_HEIGHT + STAGE_MARGIN);
        assert!((st.page.x - (740.0 - 393.0 * fit) / 2.0).abs() <= 0.5, "centred: {st:?}");
        assert!(st.page.bottom() <= st.room.bottom() - STAGE_MARGIN + 0.01, "all of it shows");
        assert!(!st.handles, "a device's size is its own");
        // At 100 % it is its size, whatever the room (what does not fit is clipped by the room).
        d.zoom = Some(1.0);
        let st = stage_in(area, &d);
        assert_eq!((st.scale, st.page.w, st.page.h), (1.0, 393.0, 852.0));
        // Fitting never enlarges a small device.
        let mut small = Device::default();
        small.apply(&lilyframe_host::json::parse(r#"{"on":true,"width":200,"height":150}"#).unwrap()).unwrap();
        assert_eq!(stage_in(area, &small).scale, 1.0);
        // Wider than the room: left-aligned at the margin, as DevTools' (its left edge stays in sight).
        let mut laptop = Device::default();
        laptop.apply(&lilyframe_host::json::parse(r#"{"on":true,"device":"Laptop","zoom":1}"#).unwrap()).unwrap();
        assert_eq!(stage_in(area, &laptop).page.x, STAGE_MARGIN);
        // Responsive: the handles show, and leave room for themselves beside the page.
        let mut free = Device::default();
        free.apply(&lilyframe_host::json::parse(r#"{"on":true,"width":2000,"height":600}"#).unwrap()).unwrap();
        let st = stage_in(area, &free);
        assert!(st.handles);
        assert!(st.page.right() + HANDLE_ROOM <= st.room.right() - STAGE_MARGIN + 0.6, "{st:?}");
    }

    #[test]
    fn the_handles_are_beside_the_right_and_bottom_edges_and_at_their_corner() {
        let mut d = Device::default();
        d.apply(&lilyframe_host::json::parse(r#"{"on":true,"width":400,"height":300,"zoom":1}"#).unwrap()).unwrap();
        let st = stage_in(Rect::new(0.0, 0.0, 740.0, 800.0), &d);
        let p = st.page;
        assert_eq!(p, Rect::new(170.0, BAR_HEIGHT + STAGE_MARGIN, 400.0, 300.0));
        let (mx, my) = (p.x + p.w / 2.0, p.y + p.h / 2.0);
        assert_eq!(handle_at(&st, p.right() + 5.0, my), Some(Handle::Right));
        assert_eq!(handle_at(&st, mx, p.bottom() + 5.0), Some(Handle::Bottom));
        assert_eq!(handle_at(&st, p.right() + 5.0, p.bottom() + 5.0), Some(Handle::Corner));
        assert_eq!(handle_at(&st, mx, my), None, "the page is the page's");
        assert_eq!(handle_at(&st, p.right() + HANDLE_ROOM + 1.0, my), None);
        assert_eq!(handle_at(&st, p.right() + 5.0, p.y - 5.0), None, "beside the edge, not above it");
        // A device's size is not dragged.
        let st = stage_in(Rect::new(0.0, 0.0, 740.0, 800.0), &Device { on: true, ..Device::default() });
        assert_eq!(handle_at(&st, st.page.right() + 5.0, st.page.y + 10.0), None);
    }

    #[test]
    fn in_device_mode_the_page_is_laid_out_at_its_size_and_hears_the_pointer_within_it() {
        let mut p = panel(true);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        assert_eq!(p.split(window, 1.0), Rect::new(0.0, 0.0, 740.0, 800.0));
        assert_eq!(p.page_point((100.0, 100.0)), (100.0, 100.0), "outside device mode the same point");
        p.inspector.change_device(|d| d.on = true);
        assert_eq!(p.split(window, 1.0), Rect::new(0.0, 0.0, 393.0, 852.0), "the device's size, drawn at its place");
        let st = p.stage().unwrap();
        let (x, y) = p.page_point((st.page.x + 39.3 * st.scale, st.page.y + 85.2 * st.scale));
        assert!((x - 39.3).abs() < 0.01 && (y - 85.2).abs() < 0.01, "({x}, {y})");
        // The bar is the panel's; while a menu is open, so is the stage under it (the menu opens over the page).
        assert!(p.hit(370.0, 10.0) && !p.hit(370.0, 400.0));
        p.inspector.device_menu = true;
        assert!(p.hit(370.0, 400.0));
        p.inspector.device_menu = false;
        // Drawing: the page's list is set at the device's place and scale, and put back.
        let mut list = DrawList::new();
        assert_eq!(p.begin_page(&mut list), st.scale);
        list.rect(Rect::new(0.0, 0.0, 10.0, 10.0), 0xFF, 0.0, None);
        assert_eq!(list.items.last().unwrap().matrix, 1, "the page drawn through the device's matrix");
        p.end_page(&mut list);
        list.rect(Rect::new(0.0, 0.0, 10.0, 10.0), 0xFF, 0.0, None);
        assert_eq!((list.items.last().unwrap().matrix, list.items.last().unwrap().clip), (0, -1), "matrix and clip popped");
        // Closed, device mode ends (and comes back with the inspector, from what was remembered).
        p.set_open(false);
        assert_eq!(p.split(window, 1.0), window);
        assert!(p.stage().is_none());
    }

    #[test]
    fn cmd_shift_m_turns_device_mode_on_and_off_opening_the_inspector() {
        let mut p = panel(false);
        let host: &mut dyn Host = &mut host::FakeHost;
        assert_eq!(p.key(host, KEY_M, keys::PRESS, keys::MOD_SUPER | keys::MOD_SHIFT, None), Some(true));
        assert!(p.is_open() && p.inspector.device.on);
        let events = p.inspector.take_events();
        assert!(events.iter().any(|e| e.contains("\"device\"") && e.contains("\"on\":true")), "{events:?}");
        assert_eq!(p.key(host, KEY_M, keys::RELEASE, keys::MOD_SUPER | keys::MOD_SHIFT, None), Some(true));
        assert!(p.inspector.device.on, "the release does not turn it off again");
        p.key(host, KEY_M, keys::PRESS, keys::MOD_CONTROL | keys::MOD_SHIFT, None);
        assert!(!p.inspector.device.on && p.is_open(), "off again; the inspector stays");
        assert_eq!(p.key(host, KEY_M, keys::PRESS, 0, Some('m')), None, "a plain M is typed");
    }

    #[test]
    fn a_handle_dragged_resizes_the_device_and_the_stage_around_the_page_is_not_the_pages() {
        let mut p = panel(true);
        let window = Rect::new(0.0, 0.0, 1200.0, 800.0);
        responsive(&mut p, 400.0, 300.0);
        p.split(window, 1.0);
        let host: &mut dyn Host = &mut host::FakeHost;
        let mut opened = lilyframe_host::open_site(&page_dir("device"), "index.html", 400.0, 300.0, None).unwrap();
        opened.view.frame(host, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
        let view = &opened.view;
        let at = |kind, x, y| Pointer { kind, x, y, button: 0, notches: 0.0, shift: false };
        let page = p.stage().unwrap().page;
        let my = page.y + page.h / 2.0;
        // On the page: the page's.
        assert!(!p.pointer(host, view, at(PointerKind::Move, page.x + 10.0, my), 0).taken);
        // Over the right handle: lit, a resize cursor, the page told the pointer left it (once).
        let r = p.pointer(host, view, at(PointerKind::Move, page.right() + 5.0, my), 0);
        assert!(r.taken && r.main_left);
        assert_eq!(p.over_handle, Some(Handle::Right));
        assert!(matches!(p.cursor(), Some(CursorShape::Keyword(CURSOR_EW_RESIZE))));
        assert!(p.pointer(host, view, at(PointerKind::Down, page.right() + 5.0, my), 0).taken);
        // The page is centred: the width grows by twice the move, so that the handle stays under the pointer.
        assert!(p.pointer(host, view, at(PointerKind::Move, page.right() + 30.0, my), 0).taken);
        assert_eq!((p.inspector.device.width, p.inspector.device.height), (450.0, 300.0));
        assert!(p.pointer(host, view, at(PointerKind::Up, page.right() + 30.0, my), 0).taken);
        assert!(p.sizing.is_none());
        p.split(window, 1.0);
        let page = p.stage().unwrap().page;
        assert_eq!(page.w, 450.0);
        // The corner: both.
        let corner = (page.right() + 5.0, page.bottom() + 5.0);
        p.pointer(host, view, at(PointerKind::Down, corner.0, corner.1), 0);
        p.pointer(host, view, at(PointerKind::Move, corner.0 - 10.0, corner.1 + 40.0), 0);
        p.pointer(host, view, at(PointerKind::Up, corner.0 - 10.0, corner.1 + 40.0), 0);
        assert_eq!((p.inspector.device.width, p.inspector.device.height), (430.0, 340.0));
        let events = p.inspector.take_events();
        assert!(events.iter().any(|e| e.contains("\"width\":430") && e.contains("\"height\":340")), "{events:?}");
        p.split(window, 1.0);
        let page = p.stage().unwrap().page;
        // The stage around the page is not the page's, nor its wheel...
        let r = p.pointer(host, view, at(PointerKind::Move, page.x - 15.0, my), 0);
        assert!(r.taken, "off the device");
        assert!(p.precise_scroll(host, (page.x - 15.0, my), (0.0, 3.0), 0, 0, 0));
        // ...unless a press on the page holds it (a drag that leaves the page still hears where it goes).
        assert!(!p.pointer(host, view, at(PointerKind::Down, page.x + 10.0, my), 0).taken);
        assert!(!p.pointer(host, view, at(PointerKind::Move, page.x - 15.0, my), 0).taken, "held");
        assert!(!p.pointer(host, view, at(PointerKind::Up, page.x - 15.0, my), 0).taken, "its release too");
        assert!(p.pointer(host, view, at(PointerKind::Move, page.x - 16.0, my), 0).taken, "released");
        // Pick mode within the device: what is under the mapped point is highlighted.
        p.inspector.set_pick(true);
        assert!(p.pointer(host, view, at(PointerKind::Move, page.x + 20.0, page.y + 20.0), 0).taken);
        assert!(p.inspector.highlight.is_some(), "the div at (20, 20) of the device");
        let _ = std::fs::remove_dir_all(page_dir("device"));
    }

    /// A small page in a folder of the test's own (tests run side by side, and each removes its folder).
    fn page_dir(test: &str) -> String {
        let dir = std::env::temp_dir().join(format!("froglight-inspector-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // A face of this machine's for the page's text (the host's default is Windows' Times, absent elsewhere).
        let face = ["C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"]
            .into_iter()
            .find(|f| std::path::Path::new(f).exists())
            .map_or(String::new(), |f| {
                std::fs::copy(f, dir.join("face.ttf")).unwrap();
                "<style>@font-face { font-family: lf-test; src: url(face.ttf); } html { font-family: lf-test; }</style>".to_string()
            });
        let page = format!("<!doctype html><head>{face}</head><body style=\"margin:0\"><div id=a style=\"width:200px;height:100px\"></div></body>");
        std::fs::write(dir.join("index.html"), page).unwrap();
        dir.to_string_lossy().into_owned()
    }

    use crate::test_host as host;
}
