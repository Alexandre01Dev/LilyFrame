//! The inspector of an application that embeds a lilyframe-ui document in its own process (docs/inspector.md,
//! milestone 2): its endpoint, served as FrogLight serves a page's, and its overlay, drawn by the application over the
//! document.
//!
//! The application starts it once ([`EmbeddedInspector::start`]: the port, 0 for any), then calls
//! [`EmbeddedInspector::frame`] once a frame with its document and where it drew it; the frame answers what came over
//! the endpoint, sends the events, and leaves the overlay's draw items in [`EmbeddedInspector::overlay`], to draw on top
//! of the document. Pointer events go to [`EmbeddedInspector::pointer`] first while pick mode is on.
//!
//! The UI is never drawn in the application: it opens in a window of its own, another FrogLight
//! (`froglight --inspector-window`) connected back to the endpoint as `name=window`, which the UI's dock button, an
//! agent's `open`, or the application ([`EmbeddedInspector::open_window`]) starts. A FrogLight started by hand with the
//! window's address ([`EmbeddedInspector::window_url`] in `LILY_INSPECTOR_REMOTE`) is taken as the window too.
//!
//! Agents (the MCP bridge, scripts) are answered whether the window is open or not, as FrogLight answers them with its
//! inspector closed: their highlights and pick mode show in the application's overlay.

use super::document::{DocumentPage, DocumentRef, DocumentTarget};
use super::{HostInfo, Inspector};
use crate::draw::{DrawList, Rect};
use crate::inspect_agent::{AgentEvent, AgentServer};
use crate::json::{self, Json};
use crate::scrollbar::Textures;
use crate::view::{Glyph, Host, ImageTexture};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long the inspector's window has to connect before it is given up.
const WINDOW_START: Duration = Duration::from_secs(20);

/// Where `agent.json` (the endpoint's address and token, for the MCP bridge) and the UI's settings are kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum InfoFolder {
    /// The inspector's folder in the user's cache, where FrogLight keeps its own and the bridge looks first
    /// (`LILYFRAME_CACHE/inspector`, else `%LOCALAPPDATA%/LilyFrame/inspector`, else `~/.cache/lilyframe/inspector`).
    #[default]
    Default,
    /// A folder of the application's choosing.
    At(PathBuf),
    /// None: nothing written (agents are given the address some other way, `inspector-mcp.py --url`).
    Nowhere,
}

/// How the inspector is started.
#[derive(Clone, Debug)]
pub struct EmbedOptions {
    /// The endpoint's port on 127.0.0.1, 0 for any free one.
    pub port: u16,
    /// Whether the overlay glides and fades.
    pub motion: bool,
    /// What the UI shows in its header: the application, its window's title, the document's address.
    pub host: String,
    pub title: String,
    pub url: String,
    pub info: InfoFolder,
    /// The FrogLight that shows the UI's window (None: `LILY_FROGLIGHT`, else `froglight` on the PATH).
    pub froglight: Option<PathBuf>,
    /// The window's size, in logical pixels.
    pub window_size: (u32, u32),
}

impl Default for EmbedOptions {
    fn default() -> Self {
        EmbedOptions {
            port: 0,
            motion: true,
            host: "Embedded document".into(),
            title: String::new(),
            url: String::new(),
            info: InfoFolder::Default,
            froglight: None,
            window_size: (460, 720),
        }
    }
}

/// Where the application drew the document this frame.
#[derive(Clone, Copy, Debug)]
pub struct FrameIn {
    /// The document's place in the application's coordinates (its origin at the top left), which the overlay is clipped
    /// to and dims.
    pub bounds: Rect,
    /// The application's units a document unit (1: drawn as laid out).
    pub zoom: f32,
    /// The device's pixels per application unit (the overlay's hairlines are snapped to them).
    pub scale: f32,
    /// The application's last frame time, in milliseconds (shown in the UI's performance pane; 0: unknown).
    pub frame_ms: f64,
}

/// What a frame did and what the application should know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameOut {
    /// The inspector's window is connected.
    pub window: bool,
    /// Its process was started and has not connected yet.
    pub window_starting: bool,
    /// The window was asked for (the UI's dock button, an agent's `open`) and could not be started: the application may
    /// say so.
    pub open_failed: bool,
    /// Pick mode is on: pointer events go to [`EmbeddedInspector::pointer`] first.
    pub picking: bool,
    /// The overlay is still moving: draw another frame soon.
    pub moving: bool,
    /// Requests (or batches) answered this frame.
    pub answered: usize,
    /// Agents connected (not counting the window).
    pub agents: usize,
}

/// The inspector in a window of its own: the process showing it, and its connection once its UI connected.
struct WindowUi {
    child: Option<std::process::Child>,
    conn: Option<u64>,
    since: Instant,
    /// Its UI just connected: told it is docked in a window.
    greet: bool,
}

impl Drop for WindowUi {
    fn drop(&mut self) {
        if let Some(child) = self.child.take() {
            end_window(child);
        }
    }
}

/// An inspector window's FrogLight, its link closed, ends: reaped on a thread, killed if it is still there after 3 s.
/// FrogLight's own inspector window ends so too.
pub fn end_window(mut child: std::process::Child) {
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

/// A host for an application that draws no text of its own: the overlay's tag is left out.
pub struct NoGlyphs;

impl Textures for NoGlyphs {
    fn texture(&mut self, _: &str, _: u32, _: u32, _: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        0
    }
}

impl Host for NoGlyphs {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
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

/// An embedded document's inspector: its endpoint, its state between frames, its overlay.
pub struct EmbeddedInspector {
    server: AgentServer,
    inspector: Inspector,
    page: DocumentPage,
    /// The agents connected, by connection.
    agents: Vec<(u64, String)>,
    window: Option<WindowUi>,
    /// The window's connection left (closed by its user): the inspector closes with it.
    window_gone: bool,
    /// What came over the endpoint, answered at the next frame.
    asked: Vec<(u64, String)>,
    overlay: DrawList,
    options: EmbedOptions,
    folder: Option<PathBuf>,
    info_file: Option<PathBuf>,
    frames: VecDeque<Instant>,
    /// The frames run since the start (`stats`).
    frame_count: u64,
    /// Where the document was drawn at the last frame (pointer events are read against it).
    last: Option<(Rect, f32)>,
}

impl EmbeddedInspector {
    /// Binds the endpoint and writes `agent.json` (unless told not to). The endpoint stays until this is dropped.
    pub fn start(options: EmbedOptions) -> Result<EmbeddedInspector, String> {
        let mut server = AgentServer::bind(options.port).map_err(|e| format!("port {}: {e}", options.port))?;
        let folder = match &options.info {
            InfoFolder::Default => default_folder(),
            InfoFolder::At(dir) => std::fs::create_dir_all(dir).ok().map(|_| dir.clone()),
            InfoFolder::Nowhere => None,
        };
        let info_file = folder.as_deref().and_then(|dir| write_info(&mut server, dir));
        let mut inspector = Inspector::new();
        inspector.motion = options.motion;
        if let Some(text) = folder.as_ref().and_then(|dir| std::fs::read_to_string(dir.join("prefs.json")).ok()) {
            inspector.load_prefs(&text);
        }
        Ok(EmbeddedInspector {
            server,
            inspector,
            page: DocumentPage::new(),
            agents: Vec::new(),
            window: None,
            window_gone: false,
            asked: Vec::new(),
            overlay: DrawList::new(),
            options,
            folder,
            info_file,
            frames: VecDeque::new(),
            frame_count: 0,
            last: None,
        })
    }

    /// The endpoint's address, with its token (`ws://127.0.0.1:<port>/inspector?token=…`): what an agent connects to.
    pub fn url(&self) -> String {
        self.server.url()
    }

    /// The address the inspector's window connects to (`LILY_INSPECTOR_REMOTE` of `froglight --inspector-window`).
    pub fn window_url(&self) -> String {
        format!("{}&name=window", self.server.url())
    }

    pub fn port(&self) -> u16 {
        self.server.port()
    }

    /// The `agent.json` written, if one was.
    pub fn info_file(&self) -> Option<&Path> {
        self.info_file.as_deref()
    }

    /// The overlay's draw items of the last frame, in the application's coordinates, to draw over the document.
    pub fn overlay(&self) -> &DrawList {
        &self.overlay
    }

    /// The inspector itself (its selection, pick mode, highlight), for an application that drives it from its own keys.
    pub fn inspector(&mut self) -> &mut Inspector {
        &mut self.inspector
    }

    /// Turns pick mode on or off (an application's key): the UI and agents are told.
    pub fn set_pick(&mut self, on: bool) {
        self.inspector.set_pick(on);
        self.send_events();
    }

    /// Opens the inspector's window (another FrogLight, `--inspector-window`), unless it is open.
    pub fn open_window(&mut self) -> Result<(), String> {
        if self.window.is_some() {
            return Ok(());
        }
        let exe = self
            .options
            .froglight
            .clone()
            .or_else(|| std::env::var_os("LILY_FROGLIGHT").filter(|v| !v.is_empty()).map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("froglight"));
        let (w, h) = self.options.window_size;
        let mut command = std::process::Command::new(&exe);
        command.arg("--inspector-window").arg("--size").arg(format!("{}x{}", w.max(320), h.max(320)));
        // Its scripted steps, for a check with nobody at the screen.
        if let Ok(extra) = std::env::var("LILY_INSPECTOR_WINDOW_ARGS") {
            command.args(extra.split_whitespace());
        }
        // The token in its environment, which only this user can read, not on its command line, which anyone can.
        command.env("LILY_INSPECTOR_REMOTE", self.window_url()).stdin(std::process::Stdio::null());
        let child = command.spawn().map_err(|e| format!("{} could not be started: {e}", exe.display()))?;
        self.window = Some(WindowUi { child: Some(child), conn: None, since: Instant::now(), greet: false });
        Ok(())
    }

    /// Closes the inspector's window, and what it showed in the application (pick mode, the highlight). Agents stay
    /// connected and answered.
    pub fn close(&mut self) {
        if let Some(w) = self.window.take()
            && let Some(id) = w.conn
        {
            self.server.close(id);
        }
        self.window_gone = false;
        self.inspector.set_pick(false);
        self.inspector.highlight = None;
        self.inspector.paint_highlight = None;
        self.inspector.take_events();
    }

    /// One frame: what came over the endpoint answered against `document` as the application drew it this frame (None:
    /// no document is shown, every request is refused), the events sent, the window opened or closed as asked, and
    /// the overlay drawn into [`Self::overlay`] (`host` gives the glyphs of its tag; [`NoGlyphs`] for none).
    pub fn frame(&mut self, document: Option<DocumentRef>, input: FrameIn, host: &mut dyn Host) -> FrameOut {
        let now = Instant::now();
        while self.frames.front().is_some_and(|t| now.duration_since(*t).as_secs_f64() > 1.0) {
            self.frames.pop_front();
        }
        self.frames.push_back(now);
        self.frame_count += 1;
        self.poll();
        let zoom = if input.zoom.is_finite() && input.zoom > 0.0 { input.zoom } else { 1.0 };
        let bounds = finite_rect(input.bounds);
        self.last = Some((bounds, zoom));
        let mut out = FrameOut::default();
        let info = HostInfo {
            host: self.options.host.clone(),
            title: self.options.title.clone(),
            url: self.options.url.clone(),
            frame_ms: if input.frame_ms.is_finite() { input.frame_ms.max(0.0) } else { 0.0 },
            fps: self.frames.len() as f64,
            memory_mb: 0.0,
            performance: None,
        };
        let asked = std::mem::take(&mut self.asked);
        out.answered = asked.len();
        match document {
            None => {
                for (id, text) in asked {
                    let answers = refuse_all(&text, "no document is shown");
                    self.server.send(id, &format!("[{}]", answers.join(",")));
                }
            }
            Some(document) => {
                let mut t = DocumentTarget {
                    document,
                    page: &mut self.page,
                    bounds,
                    zoom,
                    info: info.clone(),
                    frames: self.frame_count,
                };
                if let Some(w) = self.window.as_mut()
                    && std::mem::take(&mut w.greet)
                {
                    self.inspector.docked("window");
                }
                for (id, text) in asked {
                    let before = self.inspector.selected;
                    let answers = self.inspector.handle_document_batch(&text, &mut t);
                    if !answers.is_empty() {
                        self.server.send(id, &format!("[{}]", answers.join(",")));
                    }
                    // An agent's request changed the selection: the UI follows it (the window's own requests are the UI's).
                    if self.inspector.selected != before
                        && let Some((_, name)) = self.agents.iter().find(|(c, _)| *c == id)
                    {
                        self.inspector.selected_by(name);
                    }
                }
            }
        }
        self.send_events();
        if let Some(prefs) = self.inspector.take_prefs() {
            self.save_prefs(&prefs);
        }
        // What the UI or an agent asked of the host itself: a window of its own (as docking at a side), to open, to close.
        let wants_window = self.inspector.dock_request.take().is_some_and(|side| side == "window");
        let wants_open = std::mem::take(&mut self.inspector.open_request);
        if (wants_window || wants_open)
            && let Err(e) = self.open_window()
        {
            eprintln!("inspector: its window could not be opened ({e})");
            out.open_failed = true;
        }
        if std::mem::take(&mut self.inspector.close_request) || self.window_gone {
            self.close();
        }
        if let Some(w) = self.window.as_mut()
            && w.conn.is_none()
        {
            let ended = w.child.as_mut().is_some_and(|c| c.try_wait().map_or(true, |s| s.is_some()));
            if ended || w.since.elapsed() > WINDOW_START {
                eprintln!("inspector: its window did not connect");
                self.window = None;
                out.open_failed = true;
            }
        }
        self.overlay.clear();
        self.overlay.pixel_scale = if input.scale.is_finite() && input.scale > 0.0 { input.scale } else { 1.0 };
        if let Some(document) = document {
            // The tree as it is now when something is shown on it (read only when the document changed): the host's own
            // pick mode may highlight before any request read it, and the document may have changed since.
            if self.inspector.highlight.is_some() || self.inspector.pick {
                self.page.refresh(document);
            }
            let frames = self.frame_count;
            let mut t = DocumentTarget { document, page: &mut self.page, bounds, zoom, info, frames };
            self.inspector.draw_document_overlay(&mut t, host, &mut self.overlay);
        }
        out.window = self.window.as_ref().is_some_and(|w| w.conn.is_some());
        out.window_starting = self.window.as_ref().is_some_and(|w| w.conn.is_none());
        out.picking = self.inspector.pick;
        out.moving = self.inspector.overlay_moving();
        out.agents = self.agents.len();
        out
    }

    /// The pointer moved (`press`: pressed) to `(x, y)` of the application: in pick mode, what the document shows there
    /// is highlighted, and a press selects it and ends pick mode. True when the event is the inspector's (the application
    /// then does nothing else with it). Read against where the last frame drew the document.
    pub fn pointer(&mut self, document: DocumentRef, x: f32, y: f32, press: bool) -> bool {
        let Some((bounds, zoom)) = self.last else { return false };
        if !self.inspector.pick || !x.is_finite() || !y.is_finite() {
            return false;
        }
        self.page.refresh(document);
        let info =
            HostInfo { host: String::new(), title: String::new(), url: String::new(), frame_ms: 0.0, fps: 0.0, memory_mb: 0.0, performance: None };
        let t = DocumentTarget { document, page: &mut self.page, bounds, zoom, info, frames: self.frame_count };
        let taken = self.inspector.pick_document_pointer(&t, x, y, press);
        self.send_events();
        taken
    }

    /// What came over the endpoint: the window connecting or leaving, agents, requests (kept for the frame).
    fn poll(&mut self) {
        for event in self.server.poll() {
            match event {
                AgentEvent::Connected { id, name } => {
                    if name == "window" && self.window.as_ref().is_none_or(|w| w.conn.is_none()) {
                        // The window started here, or one opened by hand with the window's address.
                        let w = self.window.get_or_insert_with(|| WindowUi {
                            child: None,
                            conn: None,
                            since: Instant::now(),
                            greet: false,
                        });
                        w.conn = Some(id);
                        w.greet = true;
                    } else {
                        self.agents.push((id, name.clone()));
                        self.inspector.agents = self.agents.len();
                        self.inspector.agent(true, &name);
                    }
                }
                AgentEvent::Request { id, text } => self.asked.push((id, text)),
                AgentEvent::Left { id, name } => {
                    if self.window.as_ref().is_some_and(|w| w.conn == Some(id)) {
                        self.window_gone = true;
                        // (Its process ends by itself: its link is gone.)
                        if let Some(w) = self.window.as_mut() {
                            w.conn = None;
                        }
                    } else if let Some(i) = self.agents.iter().position(|(c, _)| *c == id) {
                        self.agents.remove(i);
                        self.inspector.agents = self.agents.len();
                        self.inspector.agent(!self.agents.is_empty(), &name);
                    }
                    self.asked.retain(|(c, _)| *c != id);
                }
            }
        }
    }

    /// The inspector's events, to every connection.
    fn send_events(&mut self) {
        let events = self.inspector.take_events();
        if !events.is_empty() {
            self.server.broadcast(&format!("[{}]", events.join(",")));
        }
    }

    fn save_prefs(&self, text: &str) {
        let Some(dir) = &self.folder else { return };
        let path = dir.join("prefs.json");
        // Written whole, then put in place: a crash mid-write leaves the last settings, not half of them.
        let part = path.with_extension("json.part");
        if let Err(e) = std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, &path)) {
            eprintln!("inspector: its settings could not be saved to {}: {e}", path.display());
        }
    }
}

/// A rectangle with every number finite (0 for one that is not), its size not negative.
fn finite_rect(r: Rect) -> Rect {
    let f = |v: f32| if v.is_finite() { v } else { 0.0 };
    Rect::new(f(r.x), f(r.y), f(r.w).max(0.0), f(r.h).max(0.0))
}

/// One error answer per request of a batch (or for a request alone, or for what could not be read).
fn refuse_all(text: &str, why: &str) -> Vec<String> {
    let error = |id: Json| {
        json::stringify(&Json::Object(
            [("id".to_string(), id), ("error".to_string(), Json::String(why.to_string()))].into_iter().collect(),
        ))
    };
    match json::parse_limited(text, 32) {
        Some(Json::Array(requests)) => requests.iter().map(|r| error(r.get("id").cloned().unwrap_or(Json::Null))).collect(),
        Some(request) => vec![error(request.get("id").cloned().unwrap_or(Json::Null))],
        None => vec![error(Json::Null)],
    }
}

/// The inspector's folder in the user's cache, as FrogLight's (`snapshot.rs` `inspector_folder`) and where the bridge
/// looks: made when it is missing; None when it is not the user's alone.
fn default_folder() -> Option<PathBuf> {
    let base = if let Some(p) = std::env::var_os("LILYFRAME_CACHE").filter(|p| !p.is_empty()) {
        PathBuf::from(p)
    } else if let Some(p) = std::env::var_os("LOCALAPPDATA").filter(|p| !p.is_empty()) {
        PathBuf::from(p).join("LilyFrame")
    } else {
        PathBuf::from(std::env::var_os("HOME").filter(|p| !p.is_empty())?).join(".cache").join("lilyframe")
    };
    let dir = base.join("inspector");
    private_folder(&dir).then_some(dir)
}

/// Whether `dir` can hold the endpoint's token: made (for its owner alone) when missing; on Unix used only when it is a
/// directory, not a link, granting nobody else anything (its owner is checked against the file written in it).
fn private_folder(dir: &Path) -> bool {
    if let Some(parent) = dir.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        let _ = std::fs::DirBuilder::new().mode(0o700).create(dir);
        std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && m.mode() & 0o077 == 0)
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir_all(dir).is_ok()
    }
}

/// Writes `agent.json` into `dir`; on Unix it is kept only when the folder is this process's user's (the file's owner).
fn write_info(server: &mut AgentServer, dir: &Path) -> Option<PathBuf> {
    let path = server.write_info(dir).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let owner = |p: &Path| std::fs::symlink_metadata(p).map(|m| m.uid()).ok();
        if owner(&path).is_none() || owner(&path) != owner(dir) {
            let _ = std::fs::remove_file(&path);
            return None;
        }
    }
    Some(path)
}

#[cfg(test)]
#[path = "inspect_embed_tests.rs"]
mod tests;
