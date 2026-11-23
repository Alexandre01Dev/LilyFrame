//! One web view as the host sees it, whatever the platform: what it shows, its newest picture, what happened (events
//! the host polls), and the commands it is given. A backend (`webview2.rs` on Windows) runs the platform's view on a
//! thread of its own and talks to this through `Shared`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// What a web view shows: an address, a local file (with the folder it may read), or HTML given as text (with the
/// folder its relative addresses start in).
#[derive(Clone, Debug, Default)]
pub struct Source {
    pub url: Option<String>,
    pub file: Option<String>,
    pub html: Option<String>,
    pub base_directory: Option<String>,
    pub root: Option<String>,
    pub no_scrolling: bool,
    pub transparent: bool,
}

impl Source {
    /// The folder a local page may read: its root, else the file's folder, else the base directory.
    pub fn readable_root(&self) -> Option<String> {
        if let Some(root) = &self.root {
            return Some(root.clone());
        }
        if let Some(file) = &self.file {
            return std::path::Path::new(file).parent().map(|p| p.to_string_lossy().into_owned());
        }
        self.base_directory.clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    Move = 0,
    Down = 1,
    Up = 2,
    Wheel = 3,
    Leave = 4,
}

#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub kind: PointerKind,
    pub x: f32,
    pub y: f32,
    pub button: i32,
    pub wheel_x: f32,
    pub wheel_y: f32,
    pub modifiers: u32,
    pub clicks: i32,
}

/// Modifier bits: Shift 1, Ctrl 2, Alt 4, Meta 8.
pub const SHIFT: u32 = 1;
pub const CTRL: u32 = 2;
pub const ALT: u32 = 4;
pub const META: u32 = 8;

/// What happened, polled by the host.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A page finished loading (or failed): its address.
    Navigated { address: String, ok: bool },
    Title(String),
    /// The page's `window.chrome.webview.postMessage(value)`, as JSON.
    Message(String),
    /// A script's result, as JSON.
    Script { id: u64, ok: bool, json: String },
    /// The suspension asked for: done or refused.
    Suspended(bool),
    History { back: bool, forward: bool },
}

/// The view's state shared by the host's thread and the backend's.
pub struct Shared {
    pub state: Mutex<SharedState>,
    pub wake: Mutex<Option<(unsafe extern "C" fn(usize), usize)>>,
}

pub struct SharedState {
    pub frame: Vec<u8>,
    pub width: i32,
    pub height: i32,
    pub fresh: bool,
    pub scroll: (f64, f64),
    pub active_at: Instant,
    pub events: VecDeque<Event>,
    pub error: Option<String>,
}

impl Shared {
    pub fn new() -> Arc<Shared> {
        Arc::new(Shared {
            state: Mutex::new(SharedState {
                frame: Vec::new(),
                width: 0,
                height: 0,
                fresh: false,
                scroll: (0.0, 0.0),
                active_at: Instant::now(),
                events: VecDeque::new(),
                error: None,
            }),
            wake: Mutex::new(None),
        })
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, SharedState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Something for the host: its loop wakes up (a frame drawn) if it gave a wake function.
    pub fn wake(&self) {
        let wake = *self.wake.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((f, user)) = wake {
            unsafe { f(user) };
        }
    }

    pub fn push(&self, event: Event) {
        self.lock().events.push_back(event);
        self.wake();
    }

    pub fn fail(&self, error: String) {
        let mut state = self.lock();
        if state.error.is_none() {
            state.error = Some(error);
        }
        drop(state);
        self.wake();
    }

    pub fn touch(&self) {
        self.lock().active_at = Instant::now();
    }
}

/// A platform's web view, driven from the host's thread.
pub trait Backend: Send {
    fn load(&mut self, source: Source);
    fn resize(&mut self, width: i32, height: i32, scale: f32);
    fn pointer(&mut self, pointer: Pointer);
    fn key(&mut self, down: bool, key: &str, code: &str, windows_key_code: i32, modifiers: u32, repeat: bool);
    fn text(&mut self, text: &str);
    fn reload(&mut self);
    fn back(&mut self);
    fn forward(&mut self);
    fn execute(&mut self, id: u64, script: &str);
    fn post_message(&mut self, json: &str);
    fn suspend(&mut self);
    fn resume(&mut self);
}

/// A view: its backend (none when the platform has no web view; the error says why) and what it shares with it.
pub struct View {
    pub shared: Arc<Shared>,
    pub backend: Option<Box<dyn Backend>>,
    /// The text of the event last polled, NUL-terminated, kept for the host until the next poll.
    pub event_text: Vec<u8>,
    pub error_text: Vec<u8>,
}

impl View {
    pub fn new(data_folder: Option<String>) -> View {
        let shared = Shared::new();
        let backend = create(&shared, data_folder);
        View { shared, backend, event_text: vec![0], error_text: vec![0] }
    }

    /// Whether pictures are still coming: a new one waits, or one may come soon (a load, a resize or input within 1.5 s).
    pub fn animating(&self) -> bool {
        let state = self.shared.lock();
        state.error.is_none() && self.backend.is_some() && (state.fresh || state.active_at.elapsed().as_secs_f64() < 1.5)
    }
}

#[cfg(windows)]
fn create(shared: &Arc<Shared>, data_folder: Option<String>) -> Option<Box<dyn Backend>> {
    match crate::webview2::WebView2::start(shared.clone(), data_folder) {
        Ok(backend) => Some(Box::new(backend)),
        Err(error) => {
            shared.fail(error);
            None
        }
    }
}

#[cfg(target_os = "macos")]
fn create(shared: &Arc<Shared>, data_folder: Option<String>) -> Option<Box<dyn Backend>> {
    match crate::wkwebview::WKWebView::start(shared.clone(), data_folder) {
        Ok(backend) => Some(Box::new(backend)),
        Err(error) => {
            shared.fail(error);
            None
        }
    }
}

#[cfg(target_os = "linux")]
fn create(shared: &Arc<Shared>, data_folder: Option<String>) -> Option<Box<dyn Backend>> {
    match crate::webkitgtk::WebKitGtk::start(shared.clone(), data_folder) {
        Ok(backend) => Some(Box::new(backend)),
        Err(error) => {
            shared.fail(error);
            None
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn create(shared: &Arc<Shared>, _data_folder: Option<String>) -> Option<Box<dyn Backend>> {
    shared.fail("no web view on this platform".into());
    None
}

/// Why this platform shows no web view (the runtime missing), or None when it can.
pub fn unavailable() -> Option<String> {
    #[cfg(windows)]
    {
        crate::webview2::unavailable()
    }
    #[cfg(target_os = "macos")]
    {
        crate::wkwebview::unavailable()
    }
    #[cfg(target_os = "linux")]
    {
        crate::webkitgtk::unavailable()
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        Some("no web view on this platform".into())
    }
}
