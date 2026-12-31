//! unbound-tauri: a Tauri 2 runtime whose webviews are FrogLight windows.
//!
//! Tauri is generic over its runtime (`tauri_runtime::Runtime`); wry, over the platform's web view (WebView2,
//! WKWebView, WebKitGTK), is only its default. This crate is another: the app's Rust process stays the app's (its
//! commands, its state, its plugins), and each of its webviews is a FrogLight process linked to it by the frames
//! unbound-electron's main process speaks to its windows (`link.rs`; the window's end is lilyframe-host's
//! `electron.rs`, which FrogLight runs with `--electron <endpoint>`). There is no web view of the system behind it.
//!
//! An app opts in with one line, its builder made for this runtime:
//!
//! ```ignore
//! type Runtime = tauri_runtime_froglight::FrogRuntime<tauri::EventLoopMessage>;
//! tauri::Builder::<Runtime>::new()
//! ```
//!
//! and `tauri` with `default-features = false` (no wry). What a webview needs of Tauri goes through the link:
//!
//! - **The app's protocols** (`tauri`, `ipc`, `asset`, the app's own): a page and the files it names are asked of the
//!   protocol's handler and kept in a spool folder the window reads (`scheme.rs`, REQUEST `protocol`); a page's
//!   `fetch` of a protocol (Tauri's `invoke` is a POST to `ipc://localhost/<command>`) is the handler's answer itself
//!   (REQUEST `protocol-fetch`).
//! - **Tauri's scripts** (`__TAURI_INTERNALS__`, the app's initialization scripts) run before the page's own: the INIT's
//!   preload, after this runtime's (`PRELOAD`: `window.ipc.postMessage`, the fallback of Tauri's IPC, and the evaluation
//!   of `eval_script`).
//! - **The window**: its title, bounds, visibility and close are FrogLight's window commands and events, as an Electron
//!   BrowserWindow's are; what FrogLight's window does not have yet (always on top, the cursor, the taskbar's
//!   progress…) is accepted and kept, and said so in docs/tauri-compat.md.

#![allow(clippy::type_complexity)]

#[path = "../../unbound-webview2/src/disk.rs"]
mod disk;
pub mod link;
pub mod scheme;

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use raw_window_handle::{DisplayHandle, HandleError, WindowHandle};
use serde_json::{Value, json};
use tauri_runtime::dpi::{PhysicalPosition, PhysicalSize, Position, Rect, Size};
use tauri_runtime::monitor::Monitor;
use tauri_runtime::webview::{DetachedWebview, PageLoadEvent, PendingWebview};
use tauri_runtime::window::{
    CursorIcon, DetachedWindow, DetachedWindowWebview, PendingWindow, RawWindow, WebviewEvent, WindowBuilder,
    WindowBuilderBase, WindowEvent, WindowId, WindowSizeConstraints,
};
use tauri_runtime::{
    Cookie, DeviceEventFilter, Error, EventLoopProxy, ExitRequestedEventAction, Icon, ProgressBarState, ResizeDirection,
    Result, RunEvent, Runtime, RuntimeHandle, RuntimeInitArgs, UserAttentionType, UserEvent, WebviewDispatch,
    WebviewEventId, WindowDispatch, WindowEventId,
};
use tauri_utils::Theme;
use tauri_utils::config::{Color, WindowConfig};

use link::Link;

/// How long the app's protocol handler has to answer a window's request before the window is told it failed.
const HANDLER_TIMEOUT: Duration = Duration::from_secs(30);

/// What runs in the page before Tauri's scripts: `window.ipc.postMessage` (Tauri's IPC when its custom protocol is
/// refused), and the evaluation of the app's `eval_script`. It reaches the app through the window's `electron` plugin
/// (lilyframe-host's `electron.rs`): `send` for a message, `onEvent` for the app's.
const PRELOAD: &str = r#"(function () {
  'use strict';
  var G = globalThis;
  var lf = G.lilyframe;
  var plugin = lf && lf.plugins && lf.plugins.electron;
  if (!plugin) { console.error('unbound-tauri: this window has no link to its app (the electron plugin)'); return; }
  var send = function (o) { plugin.call('send', JSON.stringify(o)); };
  Object.defineProperty(G, 'ipc', { value: Object.freeze({ postMessage: function (s) { send({ t: 'ipc', body: String(s), url: String(G.location && G.location.href || '') }); } }), configurable: true });
  plugin.onEvent(function (batch) {
    if (!Array.isArray(batch)) return;
    for (var i = 0; i < batch.length; i++) {
      var m = batch[i];
      if (!m || m.t !== 'eval') continue;
      var ok = true, v;
      try { v = (0, eval)(String(m.js)); } catch (e) { ok = false; v = String(e && e.stack || e); }
      if (m.id) {
        var text;
        try { text = JSON.stringify(v); } catch (e) { text = undefined; }
        send({ t: 'eval-result', id: m.id, ok: ok, v: text === undefined ? 'null' : text });
      }
    }
  });
})();
"#;

type Protocols =
    HashMap<String, Box<dyn Fn(&str, http::Request<Vec<u8>>, Box<dyn FnOnce(http::Response<Cow<'static, [u8]>>) + Send>) + Send + Sync>>;

type Listeners<E> = Arc<Mutex<Vec<(u32, Box<dyn Fn(&E) + Send>)>>>;

/// What reaches the event loop.
enum Msg<T: UserEvent> {
    User(T),
    Task(Box<dyn FnOnce() + Send>),
    /// A window event (`{"ev":…}`), from its FrogLight.
    Event(u32, Value),
    /// A page's `window.ipc.postMessage(body)`, and the page's address.
    Ipc(u32, String, String),
    /// A window's FrogLight went (its link closed).
    Gone(u32),
    Exit(Option<i32>),
}

/// The handlers Tauri gave a webview, called on the event loop.
struct Handlers<T: UserEvent> {
    ipc: Option<tauri_runtime::webview::WebviewIpcHandler<T, FrogRuntime<T>>>,
    page_load: Option<Box<dyn Fn(url::Url, PageLoadEvent) + Send>>,
    title: Option<Box<dyn Fn(String) + Send + 'static>>,
}

/// A window as the app sees it, and its FrogLight.
struct Win<T: UserEvent> {
    label: String,
    webview_label: Option<String>,
    title: String,
    width: f64,
    height: f64,
    x: Option<f64>,
    y: Option<f64>,
    min: Option<(f64, f64)>,
    max: Option<(f64, f64)>,
    visible: bool,
    focused: bool,
    maximized: bool,
    minimized: bool,
    fullscreen: bool,
    resizable: bool,
    decorations: bool,
    always_on_top: bool,
    url: String,
    /// INIT's body, ready before the window is started.
    init: Option<String>,
    link: Option<Arc<Link>>,
    /// Frames for the window before it connected.
    queue: Vec<(u8, String)>,
    child: Option<Arc<Mutex<Child>>>,
    protocols: Arc<Protocols>,
    window_listeners: Listeners<WindowEvent>,
    webview_listeners: Listeners<WebviewEvent>,
    handlers: Arc<Mutex<Handlers<T>>>,
    evals: HashMap<u64, Box<dyn Fn(String) + Send>>,
}

struct Shared<T: UserEvent> {
    windows: Mutex<HashMap<u32, Win<T>>>,
    next_window: AtomicU32,
    next_listener: AtomicU32,
    next_eval: AtomicU64,
    endpoint: String,
    token: String,
    spool: PathBuf,
}

/// What every handle, proxy and dispatcher holds: the event loop's queue and the windows.
struct Context<T: UserEvent> {
    tx: Sender<Msg<T>>,
    shared: Arc<Shared<T>>,
}

impl<T: UserEvent> Clone for Context<T> {
    fn clone(&self) -> Self {
        Context { tx: self.tx.clone(), shared: self.shared.clone() }
    }
}

impl<T: UserEvent> fmt::Debug for Context<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrogLightContext").field("endpoint", &self.shared.endpoint).finish()
    }
}

impl<T: UserEvent> Context<T> {
    fn post(&self, msg: Msg<T>) -> Result<()> {
        self.tx.send(msg).map_err(|_| Error::EventLoopClosed)
    }

    fn with<R>(&self, id: u32, f: impl FnOnce(&mut Win<T>) -> R) -> Result<R> {
        let mut windows = self.shared.windows.lock().unwrap_or_else(|e| e.into_inner());
        windows.get_mut(&id).map(f).ok_or(Error::WindowNotFound)
    }

    /// A frame for a window: sent now when it is linked, else when it connects.
    fn frame(&self, id: u32, kind: u8, body: String) -> Result<()> {
        self.with(id, |w| match &w.link {
            Some(link) => {
                link.send(kind, body.as_bytes());
            }
            None => w.queue.push((kind, body)),
        })
    }

    fn command(&self, id: u32, value: Value) -> Result<()> {
        self.frame(id, link::COMMAND, value.to_string())
    }

    fn next_listener(&self) -> u32 {
        self.shared.next_listener.fetch_add(1, Ordering::Relaxed)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The runtime

/// Tauri's runtime over FrogLight windows.
pub struct FrogRuntime<T: UserEvent> {
    ctx: Context<T>,
    rx: Receiver<Msg<T>>,
}

impl<T: UserEvent> fmt::Debug for FrogRuntime<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrogRuntime").field("ctx", &self.ctx).finish()
    }
}

#[derive(Debug, Clone)]
pub struct FrogHandle<T: UserEvent> {
    ctx: Context<T>,
}

#[derive(Debug, Clone)]
pub struct FrogProxy<T: UserEvent> {
    ctx: Context<T>,
}

#[derive(Debug, Clone)]
pub struct FrogWindowDispatcher<T: UserEvent> {
    ctx: Context<T>,
    id: u32,
}

#[derive(Debug, Clone)]
pub struct FrogWebviewDispatcher<T: UserEvent> {
    ctx: Context<T>,
    /// The window the webview is in: one webview per window, FrogLight's page.
    id: u32,
}

impl<T: UserEvent> EventLoopProxy<T> for FrogProxy<T> {
    fn send_event(&self, event: T) -> Result<()> {
        self.ctx.post(Msg::User(event))
    }
}

impl<T: UserEvent> FrogRuntime<T> {
    fn init() -> Result<Self> {
        let server = link::Server::bind().map_err(|e| Error::CreateWebview(Box::new(e)))?;
        let spool = std::env::temp_dir().join(format!("unbound-tauri-{}", std::process::id()));
        let (tx, rx) = channel();
        let shared = Arc::new(Shared {
            windows: Mutex::new(HashMap::new()),
            next_window: AtomicU32::new(1),
            next_listener: AtomicU32::new(1),
            next_eval: AtomicU64::new(1),
            endpoint: server.endpoint.clone(),
            token: server.token.clone(),
            spool,
        });
        let ctx = Context { tx, shared };
        let accepting = ctx.clone();
        std::thread::Builder::new()
            .name("unbound-tauri link".into())
            .spawn(move || {
                for stream in server.listener.incoming() {
                    let Ok(stream) = stream else { continue };
                    let ctx = accepting.clone();
                    let _ = std::thread::Builder::new().name("unbound-tauri window".into()).spawn(move || serve(ctx, stream));
                }
            })
            .map_err(|e| Error::CreateWebview(Box::new(e)))?;
        Ok(FrogRuntime { ctx, rx })
    }

    /// One turn of the loop for `msg`; Some(code) when the app is to end.
    fn handle<F: FnMut(RunEvent<T>)>(&self, msg: Msg<T>, callback: &mut F) -> Option<i32> {
        match msg {
            Msg::User(event) => callback(RunEvent::UserEvent(event)),
            Msg::Task(f) => f(),
            Msg::Event(id, ev) => return self.window_event(id, ev, callback),
            Msg::Ipc(id, body, url) => self.ipc(id, body, url),
            Msg::Gone(id) => return self.destroyed(id, false, callback),
            Msg::Exit(code) => return self.exit_requested(code, callback),
        }
        None
    }

    fn ipc(&self, id: u32, body: String, url: String) {
        let Ok((label, handlers)) = self.ctx.with(id, |w| (w.webview_label.clone().unwrap_or_else(|| w.label.clone()), w.handlers.clone())) else {
            return;
        };
        let handlers = handlers.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ipc) = &handlers.ipc else { return };
        let Ok(request) = http::Request::builder().uri(url).body(body) else { return };
        ipc(DetachedWebview { label, dispatcher: FrogWebviewDispatcher { ctx: self.ctx.clone(), id } }, request);
    }

    fn emit_window_event<F: FnMut(RunEvent<T>)>(&self, id: u32, event: WindowEvent, callback: &mut F) {
        let Ok((label, listeners)) = self.ctx.with(id, |w| (w.label.clone(), w.window_listeners.clone())) else { return };
        call_listeners(&listeners, &event);
        callback(RunEvent::WindowEvent { label, event });
    }

    fn window_event<F: FnMut(RunEvent<T>)>(&self, id: u32, ev: Value, callback: &mut F) -> Option<i32> {
        let name = ev.get("ev").and_then(Value::as_str).unwrap_or("");
        let num = |k: &str| ev.get(k).and_then(Value::as_f64);
        match name {
            "close" => {
                let (signal_tx, signal_rx) = channel();
                self.emit_window_event(id, WindowEvent::CloseRequested { signal_tx }, callback);
                // (A listener that said true prevented the close, as wry reads it.)
                if !signal_rx.try_iter().any(|prevent| prevent) {
                    return self.destroyed(id, true, callback);
                }
            }
            "did-finish-load" | "ready-to-show" if name == "did-finish-load" => {
                let Ok((url, handlers)) = self.ctx.with(id, |w| (w.url.clone(), w.handlers.clone())) else { return None };
                let handlers = handlers.lock().unwrap_or_else(|e| e.into_inner());
                if let (Some(on_load), Ok(url)) = (&handlers.page_load, url::Url::parse(&url)) {
                    on_load(url, PageLoadEvent::Finished);
                }
            }
            "page-title-updated" => {
                let title = ev.get("title").and_then(Value::as_str).unwrap_or("").to_owned();
                let Ok(handlers) = self.ctx.with(id, |w| {
                    w.title = title.clone();
                    w.handlers.clone()
                }) else {
                    return None;
                };
                let handlers = handlers.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(on_title) = &handlers.title {
                    on_title(title);
                }
            }
            "resize" => {
                let (w, h) = (num("width").unwrap_or(0.0), num("height").unwrap_or(0.0));
                let _ = self.ctx.with(id, |win| {
                    win.width = w;
                    win.height = h;
                });
                self.emit_window_event(id, WindowEvent::Resized(PhysicalSize::new(w.max(0.0) as u32, h.max(0.0) as u32)), callback);
            }
            "move" => {
                let (x, y) = (num("x").unwrap_or(0.0), num("y").unwrap_or(0.0));
                let _ = self.ctx.with(id, |win| {
                    win.x = Some(x);
                    win.y = Some(y);
                });
                self.emit_window_event(id, WindowEvent::Moved(PhysicalPosition::new(x as i32, y as i32)), callback);
            }
            "focus" | "blur" => {
                let focused = name == "focus";
                let _ = self.ctx.with(id, |w| w.focused = focused);
                self.emit_window_event(id, WindowEvent::Focused(focused), callback);
            }
            "show" | "hide" => {
                let _ = self.ctx.with(id, |w| w.visible = name == "show");
            }
            "maximize" | "unmaximize" => {
                let _ = self.ctx.with(id, |w| w.maximized = name == "maximize");
            }
            "minimize" | "restore" => {
                let _ = self.ctx.with(id, |w| w.minimized = name == "minimize");
            }
            "enter-full-screen" | "leave-full-screen" => {
                let _ = self.ctx.with(id, |w| w.fullscreen = name == "enter-full-screen");
            }
            _ => {}
        }
        None
    }

    /// A window gone: closed (`ask`: its FrogLight told to go) or its process ended. The last one asks the app whether
    /// to exit, as wry does.
    fn destroyed<F: FnMut(RunEvent<T>)>(&self, id: u32, ask: bool, callback: &mut F) -> Option<i32> {
        if ask {
            let _ = self.ctx.command(id, json!({ "op": "destroy" }));
        }
        let Ok((label, listeners)) = self.ctx.with(id, |w| (w.label.clone(), w.window_listeners.clone())) else { return None };
        call_listeners(&listeners, &WindowEvent::Destroyed);
        callback(RunEvent::WindowEvent { label, event: WindowEvent::Destroyed });
        let removed = self.ctx.shared.windows.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        if let Some(mut win) = removed {
            // (Its FrogLight was told to go: it is given a moment, then made to.)
            if let Some(child) = win.child.take() {
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        if matches!(child.lock().unwrap_or_else(|e| e.into_inner()).try_wait(), Ok(Some(_))) {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(40));
                    }
                    let mut child = child.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = child.kill();
                    let _ = child.wait();
                });
            }
        }
        let none_left = self.ctx.shared.windows.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
        if none_left { self.exit_requested(None, callback) } else { None }
    }

    fn exit_requested<F: FnMut(RunEvent<T>)>(&self, code: Option<i32>, callback: &mut F) -> Option<i32> {
        let (tx, rx) = channel();
        callback(RunEvent::ExitRequested { code, tx });
        if rx.try_iter().any(|ExitRequestedEventAction::Prevent| true) {
            return None;
        }
        Some(code.unwrap_or(0))
    }

    fn shut_down(&self) {
        let windows: Vec<Win<T>> = self.ctx.shared.windows.lock().unwrap_or_else(|e| e.into_inner()).drain().map(|(_, w)| w).collect();
        for mut w in windows {
            if let Some(link) = &w.link {
                link.send(link::COMMAND, br#"{"op":"destroy"}"#);
                link.close();
            }
            if let Some(child) = w.child.take() {
                let mut child = child.lock().unwrap_or_else(|e| e.into_inner());
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        // (The spool is this process's own folder, named for its pid.)
        let _ = std::fs::remove_dir_all(&self.ctx.shared.spool);
    }
}

fn call_listeners<E>(listeners: &Listeners<E>, event: &E) {
    // (Taken out while they run: a listener may add another.)
    let taken = std::mem::take(&mut *listeners.lock().unwrap_or_else(|e| e.into_inner()));
    for (_, f) in &taken {
        f(event);
    }
    let mut now = listeners.lock().unwrap_or_else(|e| e.into_inner());
    let added = std::mem::take(&mut *now);
    *now = taken;
    now.extend(added);
}

impl<T: UserEvent> Runtime<T> for FrogRuntime<T> {
    type WindowDispatcher = FrogWindowDispatcher<T>;
    type WebviewDispatcher = FrogWebviewDispatcher<T>;
    type Handle = FrogHandle<T>;
    type EventLoopProxy = FrogProxy<T>;

    fn new(_args: RuntimeInitArgs) -> Result<Self> {
        Self::init()
    }

    #[cfg(any(windows, target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
    fn new_any_thread(_args: RuntimeInitArgs) -> Result<Self> {
        Self::init()
    }

    fn create_proxy(&self) -> FrogProxy<T> {
        FrogProxy { ctx: self.ctx.clone() }
    }

    fn handle(&self) -> FrogHandle<T> {
        FrogHandle { ctx: self.ctx.clone() }
    }

    fn create_window<F: Fn(RawWindow) + Send + 'static>(
        &self,
        pending: PendingWindow<T, Self>,
        _after_window_creation: Option<F>,
    ) -> Result<DetachedWindow<T, Self>> {
        create_window(&self.ctx, pending)
    }

    fn create_webview(&self, window_id: WindowId, pending: PendingWebview<T, Self>) -> Result<DetachedWebview<T, Self>> {
        create_webview(&self.ctx, window_index(&self.ctx, window_id)?, pending)
    }

    fn primary_monitor(&self) -> Option<Monitor> {
        None
    }

    fn monitor_from_point(&self, _x: f64, _y: f64) -> Option<Monitor> {
        None
    }

    fn available_monitors(&self) -> Vec<Monitor> {
        Vec::new()
    }

    fn cursor_position(&self) -> Result<PhysicalPosition<f64>> {
        Err(Error::FailedToGetCursorPosition)
    }

    fn set_theme(&self, _theme: Option<Theme>) {}

    #[cfg(target_os = "macos")]
    fn set_activation_policy(&mut self, _activation_policy: tauri_runtime::ActivationPolicy) {}

    #[cfg(target_os = "macos")]
    fn set_activate_ignoring_other_apps(&mut self, _ignore: bool) {}

    #[cfg(target_os = "macos")]
    fn set_dock_visibility(&mut self, _visible: bool) {}

    #[cfg(target_os = "macos")]
    fn show(&self) {}

    #[cfg(target_os = "macos")]
    fn hide(&self) {}

    fn set_device_event_filter(&mut self, _filter: DeviceEventFilter) {}

    #[cfg(desktop)]
    fn run_iteration<F: FnMut(RunEvent<T>) + 'static>(&mut self, mut callback: F) {
        while let Ok(msg) = self.rx.try_recv() {
            if self.handle(msg, &mut callback).is_some() {
                self.shut_down();
                callback(RunEvent::Exit);
                return;
            }
        }
        callback(RunEvent::MainEventsCleared);
    }

    fn run_return<F: FnMut(RunEvent<T>) + 'static>(self, mut callback: F) -> i32 {
        callback(RunEvent::Ready);
        callback(RunEvent::Resumed);
        let code = loop {
            let Ok(msg) = self.rx.recv() else { break 0 };
            if let Some(code) = self.handle(msg, &mut callback) {
                break code;
            }
            // (What wry says after each turn of its loop: Tauri flushes its queued work on it.)
            while let Ok(msg) = self.rx.try_recv() {
                if let Some(code) = self.handle(msg, &mut callback) {
                    self.shut_down();
                    callback(RunEvent::Exit);
                    return code;
                }
            }
            callback(RunEvent::MainEventsCleared);
        };
        self.shut_down();
        callback(RunEvent::Exit);
        code
    }

    fn run<F: FnMut(RunEvent<T>) + 'static>(self, callback: F) {
        let code = self.run_return(callback);
        std::process::exit(code);
    }
}

fn window_index<T: UserEvent>(ctx: &Context<T>, window_id: WindowId) -> Result<u32> {
    // (WindowId keeps its number to itself: it is made here from ours, `WindowId::from(n)`, so it is found by comparing.)
    let windows = ctx.shared.windows.lock().unwrap_or_else(|e| e.into_inner());
    windows.keys().copied().find(|n| WindowId::from(*n) == window_id).ok_or(Error::WindowNotFound)
}

// ---------------------------------------------------------------------------------------------------------------------
// Windows and their FrogLight

fn create_window<T: UserEvent>(ctx: &Context<T>, pending: PendingWindow<T, FrogRuntime<T>>) -> Result<DetachedWindow<T, FrogRuntime<T>>> {
    let id = ctx.shared.next_window.fetch_add(1, Ordering::Relaxed);
    let b = pending.window_builder;
    let win = Win {
        label: pending.label.clone(),
        webview_label: None,
        title: b.title.clone().unwrap_or_else(|| "Tauri App".into()),
        width: b.width,
        height: b.height,
        x: b.x,
        y: b.y,
        min: b.min,
        max: b.max,
        visible: b.visible,
        focused: b.focused,
        maximized: b.maximized,
        minimized: false,
        fullscreen: b.fullscreen,
        resizable: b.resizable,
        decorations: b.decorations,
        always_on_top: b.always_on_top,
        url: String::new(),
        init: None,
        link: None,
        queue: Vec::new(),
        child: None,
        protocols: Arc::new(HashMap::new()),
        window_listeners: Arc::new(Mutex::new(Vec::new())),
        webview_listeners: Arc::new(Mutex::new(Vec::new())),
        handlers: Arc::new(Mutex::new(Handlers { ipc: None, page_load: None, title: None })),
        evals: HashMap::new(),
    };
    ctx.shared.windows.lock().unwrap_or_else(|e| e.into_inner()).insert(id, win);
    let webview = match pending.webview {
        Some(w) => {
            let use_https_scheme = w.webview_attributes.use_https_scheme;
            Some(DetachedWindowWebview { webview: create_webview(ctx, id, w)?, use_https_scheme })
        }
        None => None,
    };
    Ok(DetachedWindow {
        id: WindowId::from(id),
        label: pending.label,
        dispatcher: FrogWindowDispatcher { ctx: ctx.clone(), id },
        webview,
    })
}

fn create_webview<T: UserEvent>(
    ctx: &Context<T>,
    id: u32,
    pending: PendingWebview<T, FrogRuntime<T>>,
) -> Result<DetachedWebview<T, FrogRuntime<T>>> {
    let label = pending.label.clone();
    let protocols: Arc<Protocols> = Arc::new(pending.uri_scheme_protocols);
    let mut preload = String::from(PRELOAD);
    for script in &pending.webview_attributes.initialization_scripts {
        preload.push_str(&script.script);
        preload.push_str("\n;\n");
    }
    let url = pending.url.clone();
    ctx.with(id, |w| {
        if w.child.is_some() || w.init.is_some() {
            return Err(Error::CreateWebview("unbound-tauri: a FrogLight window has one webview".into()));
        }
        w.webview_label = Some(label.clone());
        w.url = url.clone();
        w.protocols = protocols.clone();
        let mut h = w.handlers.lock().unwrap_or_else(|e| e.into_inner());
        h.ipc = pending.ipc_handler;
        h.page_load = pending.on_page_load_handler;
        h.title = pending.document_title_changed_handler;
        Ok(())
    })??;
    // The page is asked of its protocol and FrogLight started off the event loop: a handler may want the loop.
    let starting = ctx.clone();
    let wv_label = label.clone();
    std::thread::Builder::new()
        .name("unbound-tauri start".into())
        .spawn(move || {
            if let Err(e) = start_window(&starting, id, &wv_label, &url, preload, &protocols) {
                eprintln!("unbound-tauri: window {id} ({url}) did not start: {e}");
                let _ = starting.post(Msg::Gone(id));
            }
        })
        .map_err(|e| Error::CreateWebview(Box::new(e)))?;
    Ok(DetachedWebview { label, dispatcher: FrogWebviewDispatcher { ctx: ctx.clone(), id } })
}

/// The protocol handler's answer to a request, waited for.
fn ask(protocols: &Protocols, name: &str, label: &str, request: http::Request<Vec<u8>>) -> std::result::Result<http::Response<Cow<'static, [u8]>>, String> {
    let handler = protocols.get(name).ok_or_else(|| format!("no protocol {name}"))?;
    let (tx, rx) = channel();
    handler(label, request, Box::new(move |r| drop(tx.send(r))));
    rx.recv_timeout(HANDLER_TIMEOUT).map_err(|_| format!("the {name} protocol did not answer"))
}

fn may_keep(headers: &http::HeaderMap) -> bool {
    disk::may_keep(headers.iter().filter_map(|(name, value)| Some((name.as_str(), value.to_str().ok()?))))
}

/// The page asked of its protocol, kept in the spool, and its FrogLight started on it.
fn start_window<T: UserEvent>(ctx: &Context<T>, id: u32, label: &str, url: &str, preload: String, protocols: &Protocols) -> std::result::Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|e| format!("{url}: {e}"))?;
    let name = scheme::protocol_of(&parsed, protocols.keys()).cloned().ok_or_else(|| {
        format!("{url} is not of one of the app's protocols ({}); a page of the web (a dev server) is not served yet", protocols.keys().cloned().collect::<Vec<_>>().join(", "))
    })?;
    let (site, base) = scheme::site_of(&ctx.shared.spool, &parsed).ok_or("no spool folder for the address")?;
    let file = scheme::answer_file(&site, &parsed).ok_or("the address leaves its site")?;
    let request = http::Request::builder().method("GET").uri(scheme::handler_uri(&parsed, &name)).body(Vec::new()).map_err(|e| e.to_string())?;
    let response = ask(protocols, &name, label, request)?;
    if !response.status().is_success() {
        return Err(format!("the page answered {}", response.status()));
    }
    keep(&file, response.body())?;
    let page = scheme::page_name(&site, &file).ok_or("the page is not in its site")?;
    let web = matches!(parsed.scheme(), "http" | "https");
    let names: Vec<&String> = protocols.keys().collect();
    let (init, size) = ctx.with(id, |w| {
        let mut init = json!({
            "preload": preload,
            "show": w.visible,
            "title": w.title,
            "width": w.width,
            "height": w.height,
            "url": url,
            "schemeSite": { "answerFolders": true, "root": site.to_string_lossy(), "base": base },
            // (Windows' form, http://<name>.localhost: the window asks its web addresses of this process, which answers
            // the app's protocols.)
            "network": web,
            "standardSchemes": if web { vec![] } else { names.clone() },
            "secureSchemes": if web { vec![] } else { names.clone() },
            "appName": w.label,
        });
        if web {
            init["disk"] = disk::of(&site, &base, &ctx.shared.spool.join(".pages").join(id.to_string()), &file, may_keep(response.headers()));
        }
        if let (Some(x), Some(y)) = (w.x, w.y) {
            init["x"] = json!(x);
            init["y"] = json!(y);
        }
        if let Some((mw, mh)) = w.min {
            init["minWidth"] = json!(mw);
            init["minHeight"] = json!(mh);
        }
        if let Some((mw, mh)) = w.max {
            init["maxWidth"] = json!(mw);
            init["maxHeight"] = json!(mh);
        }
        w.init = Some(init.to_string());
        (init, (w.width, w.height))
    })
    .map_err(|e| e.to_string())?;
    let _ = init;
    let exe = froglight_path().ok_or("FrogLight was not found (UNBOUND_TAURI_FROGLIGHT, or build native/froglight --release)")?;
    let mut args: Vec<String> = vec![
        "--site".into(),
        site.to_string_lossy().into_owned(),
        "--page".into(),
        page,
        "--electron".into(),
        ctx.shared.endpoint.clone(),
        "--electron-window".into(),
        id.to_string(),
        // (FrogLight gives an Electron window's page the whole network, which its bridge reaches directly for another
        // origin: Tauri's `http://ipc.localhost` would be looked up on the network. A Tauri page's requests of the web go
        // to this process instead (INIT's `network`), which answers the app's protocols; the rest of the web is not
        // answered yet: docs/tauri-compat.md.)
        "--net".into(),
        "site".into(),
    ];
    if size.0 > 0.0 && size.1 > 0.0 {
        args.push("--size".into());
        args.push(format!("{}x{}", size.0.round() as u32, size.1.round() as u32));
    }
    args.extend(extra_args()?);
    let mut command = Command::new(&exe);
    command.args(&args).env("UNBOUND_ELECTRON_TOKEN", &ctx.shared.token);
    // (The page's scripts run unbounded, as a web view's.)
    if std::env::var_os("LFJS_MEMORY_MB").is_none() {
        command.env("LFJS_MEMORY_MB", "0");
    }
    if std::env::var_os("LFJS_BUDGET_MS").is_none() {
        command.env("LFJS_BUDGET_MS", "0");
    }
    let child = Arc::new(Mutex::new(command.spawn().map_err(|e| format!("{}: {e}", exe.display()))?));
    ctx.with(id, |w| w.child = Some(child.clone())).map_err(|e| e.to_string())?;
    // (A FrogLight that ends, before its link or without it: its window is gone.)
    let watching = ctx.clone();
    std::thread::Builder::new()
        .name("unbound-tauri child".into())
        .spawn(move || loop {
            match child.lock().unwrap_or_else(|e| e.into_inner()).try_wait() {
                Ok(None) => {}
                Ok(Some(status)) => {
                    // (Said only for a window still open: one closed or the app's end was made to.)
                    if !status.success() && watching.with(id, |_| ()).is_ok() {
                        eprintln!("unbound-tauri: window {id}'s FrogLight ended: {status}");
                    }
                    let _ = watching.post(Msg::Gone(id));
                    return;
                }
                Err(_) => return,
            }
            std::thread::sleep(Duration::from_millis(50));
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// UNBOUND_TAURI_TRACE=1: each window request said on stderr.
fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("UNBOUND_TAURI_TRACE").is_some_and(|v| v != "0"))
}

fn keep(file: &Path, bytes: &[u8]) -> std::result::Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
}

/// FrogLight: UNBOUND_TAURI_FROGLIGHT, else beside the app's executable, else this checkout's release build, else, in a debug build
/// or with LILYFRAME_DEVELOPER=1, the main LilyFrame checkout's.
fn froglight_path() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "froglight.exe" } else { "froglight" };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("UNBOUND_TAURI_FROGLIGHT") {
        candidates.push(PathBuf::from(p));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join(exe));
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("froglight").join("target").join("release").join(exe));
    let developers = cfg!(debug_assertions) || std::env::var_os("LILYFRAME_DEVELOPER").is_some_and(|v| v == "1");
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|_| developers) {
        candidates.push(PathBuf::from(home).join("RiderProjects").join("LilyFrame").join("native").join("froglight").join("target").join("release").join(exe));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// More FrogLight arguments for every window (UNBOUND_TAURI_FROGLIGHT_ARGS): split on spaces, or a JSON array of
/// strings when it starts with `[`.
fn extra_args() -> std::result::Result<Vec<String>, String> {
    let value = std::env::var("UNBOUND_TAURI_FROGLIGHT_ARGS").unwrap_or_default();
    parse_extra_args(&value)
}

fn parse_extra_args(value: &str) -> std::result::Result<Vec<String>, String> {
    if value.trim_start().starts_with('[') {
        return serde_json::from_str::<Vec<String>>(value).map_err(|e| format!("UNBOUND_TAURI_FROGLIGHT_ARGS: not a JSON array of strings ({e})"));
    }
    Ok(value.split(' ').filter(|s| !s.is_empty()).map(str::to_owned).collect())
}

// ---------------------------------------------------------------------------------------------------------------------
// A window's link: its HELLO, its INIT, then its frames

fn serve<T: UserEvent>(ctx: Context<T>, stream: std::net::TcpStream) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(link::HELLO_TIMEOUT));
    let Ok(mut reader) = stream.try_clone() else { return };
    let hello = match link::read_frame(&mut reader) {
        Ok(Some((link::HELLO, body))) => serde_json::from_slice::<Value>(&body).ok(),
        _ => None,
    };
    let Some(hello) = hello else { return };
    let token_ok = hello.get("token").and_then(Value::as_str).is_some_and(|t| link::same_token(t, &ctx.shared.token));
    let id = hello.get("window").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let (true, Some(id)) = (token_ok, id) else {
        let _ = stream.shutdown(std::net::Shutdown::Both);
        return;
    };
    let _ = stream.set_read_timeout(None);
    let link = Arc::new(Link::new(stream));
    let linked = ctx.with(id, |w| {
        let Some(init) = w.init.clone() else { return false };
        link.send(link::INIT, init.as_bytes());
        for (kind, body) in w.queue.drain(..) {
            link.send(kind, body.as_bytes());
        }
        w.link = Some(link.clone());
        true
    });
    if !matches!(linked, Ok(true)) {
        link.close();
        return;
    }
    let protocols = ctx.with(id, |w| (w.protocols.clone(), w.webview_label.clone().unwrap_or_else(|| w.label.clone()), w.url.clone()));
    let Ok((protocols, label, page)) = protocols else { return };
    // (The page's origin, which a browser's request of another origin carries: Tauri's IPC refuses one without it.)
    let origin = url::Url::parse(&page).map(|u| u.origin().ascii_serialization()).unwrap_or_default();
    loop {
        let (kind, body) = match link::read_frame(&mut reader) {
            Ok(Some(f)) => f,
            _ => break,
        };
        match kind {
            link::FROM_PAGE => from_page(&ctx, id, &body),
            link::EVENT => {
                if let Ok(ev) = serde_json::from_slice::<Value>(&body) {
                    let _ = ctx.post(Msg::Event(id, ev));
                }
            }
            link::REQUEST if body.len() >= 8 => {
                let request_id = u64::from_le_bytes(body[..8].try_into().unwrap_or_default());
                let msg = serde_json::from_slice::<Value>(&body[8..]).unwrap_or(Value::Null);
                request(&ctx, &link, request_id, msg, &protocols, &label, &origin);
            }
            _ => {}
        }
    }
    let _ = ctx.post(Msg::Gone(id));
}

fn from_page<T: UserEvent>(ctx: &Context<T>, id: u32, body: &[u8]) {
    let Ok(msg) = serde_json::from_slice::<Value>(body) else { return };
    match msg.get("t").and_then(Value::as_str) {
        Some("ipc") => {
            let text = msg.get("body").and_then(Value::as_str).unwrap_or("").to_owned();
            let url = msg.get("url").and_then(Value::as_str).unwrap_or("").to_owned();
            let _ = ctx.post(Msg::Ipc(id, text, url));
        }
        Some("eval-result") => {
            let Some(n) = msg.get("id").and_then(Value::as_u64) else { return };
            let value = msg.get("v").and_then(Value::as_str).unwrap_or("null").to_owned();
            if let Ok(Some(callback)) = ctx.with(id, |w| w.evals.remove(&n)) {
                callback(value);
            }
        }
        _ => {}
    }
}

/// A window's request, answered on its link when the app's protocol answers (never waited for here: Tauri's `invoke`
/// may answer from the event loop).
fn request<T: UserEvent>(ctx: &Context<T>, link: &Arc<Link>, request_id: u64, msg: Value, protocols: &Arc<Protocols>, label: &str, origin: &str) {
    let t = msg.get("t").and_then(Value::as_str).unwrap_or("");
    if trace() {
        eprintln!("unbound-tauri: request {request_id} {msg}");
    }
    match t {
        "protocol" => {
            let url = msg.get("url").and_then(Value::as_str).unwrap_or("");
            let target = url::Url::parse(url).ok().and_then(|u| {
                let name = scheme::protocol_of(&u, protocols.keys())?.clone();
                let (site, _) = scheme::site_of(&ctx.shared.spool, &u)?;
                Some((scheme::handler_uri(&u, &name), name, scheme::answer_file(&site, &u)?))
            });
            let Some((uri, name, file)) = target else {
                link.reply(request_id, r#"{"error":"not found"}"#);
                return;
            };
            let Ok(req) = http::Request::builder().method("GET").uri(uri).body(Vec::new()) else {
                link.reply(request_id, r#"{"error":"not an address"}"#);
                return;
            };
            let Some(handler) = protocols.get(&name) else { return };
            let answering = link.clone();
            handler(
                label,
                req,
                Box::new(move |response| {
                    let answer = if !response.status().is_success() {
                        json!({ "error": format!("{}", response.status()) })
                    } else {
                        match keep(&file, response.body()) {
                            Ok(()) => json!({ "path": file.to_string_lossy(), "keep": may_keep(response.headers()) }),
                            Err(e) => json!({ "error": e }),
                        }
                    };
                    if trace() {
                        eprintln!("unbound-tauri: answer {request_id} {} {answer}", response.status());
                    }
                    answering.reply(request_id, &answer.to_string());
                }),
            );
        }
        "protocol-fetch" => {
            let r = msg.get("request").cloned().unwrap_or(Value::Null);
            let url = r.get("url").and_then(Value::as_str).unwrap_or("");
            let target = url::Url::parse(url).ok().and_then(|u| scheme::protocol_of(&u, protocols.keys()).map(|n| (n.clone(), scheme::handler_uri(&u, n))));
            let not_found = || json!({ "status": 404, "statusText": "Not Found", "headers": {} }).to_string();
            let Some((name, uri)) = target else {
                link.reply(request_id, &not_found());
                return;
            };
            let mut builder = http::Request::builder().method(r.get("method").and_then(Value::as_str).unwrap_or("GET")).uri(uri);
            if let Some(headers) = r.get("headers").and_then(Value::as_object) {
                for (k, v) in headers {
                    if let Some(v) = v.as_str() {
                        builder = builder.header(k.as_str(), v);
                    }
                }
            }
            let has_origin = r.get("headers").and_then(Value::as_object).is_some_and(|h| h.keys().any(|k| k.eq_ignore_ascii_case("origin")));
            if !has_origin && !origin.is_empty() && origin != "null" {
                builder = builder.header("Origin", origin);
            }
            let body = r.get("body").and_then(Value::as_str).unwrap_or("").as_bytes().to_vec();
            let Ok(req) = builder.body(body) else {
                link.reply(request_id, &not_found());
                return;
            };
            let Some(handler) = protocols.get(&name) else { return };
            let answering = link.clone();
            handler(
                label,
                req,
                Box::new(move |response| {
                    if trace() {
                        eprintln!("unbound-tauri: answer {request_id} {} ({} bytes)", response.status(), response.body().len());
                    }
                    answering.reply(request_id, &fetch_answer(&response));
                }),
            );
        }
        "navigate" => {
            link.reply(request_id, "1");
        }
        "cookie-get" => {
            link.reply(request_id, "\"\"");
        }
        "cookie-set" => {
            link.reply(request_id, "1");
        }
        other => {
            link.reply(request_id, &json!({ "error": format!("no request {other}") }).to_string());
        }
    }
}

/// A protocol's answer as the window's bridge reads a fetch's: `{status, statusText, headers, body64}`.
fn fetch_answer(response: &http::Response<Cow<'static, [u8]>>) -> String {
    let mut headers = serde_json::Map::new();
    for (k, v) in response.headers() {
        if let Ok(v) = v.to_str() {
            headers.insert(k.as_str().to_ascii_lowercase(), Value::String(v.to_owned()));
        }
    }
    json!({
        "status": response.status().as_u16(),
        "statusText": response.status().canonical_reason().unwrap_or(""),
        "headers": headers,
        "body64": link::base64(response.body()),
    })
    .to_string()
}

// ---------------------------------------------------------------------------------------------------------------------
// The handle

impl<T: UserEvent> RuntimeHandle<T> for FrogHandle<T> {
    type Runtime = FrogRuntime<T>;

    fn create_proxy(&self) -> FrogProxy<T> {
        FrogProxy { ctx: self.ctx.clone() }
    }

    #[cfg(target_os = "macos")]
    fn set_activation_policy(&self, _activation_policy: tauri_runtime::ActivationPolicy) -> Result<()> {
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn set_dock_visibility(&self, _visible: bool) -> Result<()> {
        Ok(())
    }

    fn request_exit(&self, code: i32) -> Result<()> {
        self.ctx.post(Msg::Exit(Some(code)))
    }

    fn create_window<F: Fn(RawWindow) + Send + 'static>(
        &self,
        pending: PendingWindow<T, FrogRuntime<T>>,
        _after_window_creation: Option<F>,
    ) -> Result<DetachedWindow<T, FrogRuntime<T>>> {
        create_window(&self.ctx, pending)
    }

    fn create_webview(&self, window_id: WindowId, pending: PendingWebview<T, FrogRuntime<T>>) -> Result<DetachedWebview<T, FrogRuntime<T>>> {
        create_webview(&self.ctx, window_index(&self.ctx, window_id)?, pending)
    }

    fn run_on_main_thread<F: FnOnce() + Send + 'static>(&self, f: F) -> Result<()> {
        self.ctx.post(Msg::Task(Box::new(f)))
    }

    fn display_handle(&self) -> std::result::Result<DisplayHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn primary_monitor(&self) -> Result<Option<Monitor>> {
        Ok(None)
    }

    fn monitor_from_point(&self, _x: f64, _y: f64) -> Result<Option<Monitor>> {
        Ok(None)
    }

    fn available_monitors(&self) -> Result<Vec<Monitor>> {
        Ok(Vec::new())
    }

    fn cursor_position(&self) -> Result<PhysicalPosition<f64>> {
        Err(Error::FailedToGetCursorPosition)
    }

    fn set_theme(&self, _theme: Option<Theme>) {}

    #[cfg(target_os = "macos")]
    fn show(&self) -> Result<()> {
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn hide(&self) -> Result<()> {
        Ok(())
    }

    fn set_device_event_filter(&self, _filter: DeviceEventFilter) {}

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn fetch_data_store_identifiers<F: FnOnce(Vec<[u8; 16]>) + Send + 'static>(&self, cb: F) -> Result<()> {
        cb(Vec::new());
        Ok(())
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    fn remove_data_store<F: FnOnce(Result<()>) + Send + 'static>(&self, _uuid: [u8; 16], cb: F) -> Result<()> {
        cb(Ok(()));
        Ok(())
    }

    #[cfg(any(target_os = "macos", target_os = "ios", windows))]
    fn fetch_profile_identifiers<F: FnOnce(Vec<[u8; 16]>) + Send + 'static>(&self, _data_directories: Vec<PathBuf>, cb: F) -> Result<()> {
        cb(Vec::new());
        Ok(())
    }

    #[cfg(any(target_os = "macos", target_os = "ios", windows))]
    fn remove_profile<F: FnOnce(Result<()>) + Send + 'static>(&self, _data_directories: Vec<PathBuf>, _profile_identifier: [u8; 16], cb: F) -> Result<()> {
        cb(Ok(()));
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The webview: FrogLight's page

impl<T: UserEvent> WebviewDispatch<T> for FrogWebviewDispatcher<T> {
    type Runtime = FrogRuntime<T>;

    fn run_on_main_thread<F: FnOnce() + Send + 'static>(&self, f: F) -> Result<()> {
        self.ctx.post(Msg::Task(Box::new(f)))
    }

    fn on_webview_event<F: Fn(&WebviewEvent) + Send + 'static>(&self, f: F) -> WebviewEventId {
        let n = self.ctx.next_listener();
        let _ = self.ctx.with(self.id, |w| w.webview_listeners.lock().unwrap_or_else(|e| e.into_inner()).push((n, Box::new(f))));
        n
    }

    fn with_webview<F: FnOnce(Box<dyn std::any::Any>) + Send + 'static>(&self, f: F) -> Result<()> {
        // (The platform's web view is not there: the window's process id is what there is.)
        let pid = self.ctx.with(self.id, |w| w.child.as_ref().map(|c| c.lock().unwrap_or_else(|e| e.into_inner()).id()))?;
        f(Box::new(pid));
        Ok(())
    }

    #[cfg(any(debug_assertions, feature = "devtools"))]
    fn open_devtools(&self) {}

    #[cfg(any(debug_assertions, feature = "devtools"))]
    fn close_devtools(&self) {}

    #[cfg(any(debug_assertions, feature = "devtools"))]
    fn is_devtools_open(&self) -> Result<bool> {
        Ok(false)
    }

    fn url(&self) -> Result<String> {
        self.ctx.with(self.id, |w| w.url.clone())
    }

    fn bounds(&self) -> Result<Rect> {
        self.ctx.with(self.id, |w| Rect {
            position: Position::Logical((0.0, 0.0).into()),
            size: Size::Logical((w.width, w.height).into()),
        })
    }

    fn position(&self) -> Result<PhysicalPosition<i32>> {
        Ok(PhysicalPosition::new(0, 0))
    }

    fn size(&self) -> Result<PhysicalSize<u32>> {
        self.ctx.with(self.id, |w| PhysicalSize::new(w.width as u32, w.height as u32))
    }

    fn navigate(&self, url: url::Url) -> Result<()> {
        // (A page of the app's protocol only, as the window was started: a later slice.)
        let js = format!("location.href = {}", serde_json::to_string(url.as_str()).unwrap_or_default());
        self.eval_script(js)
    }

    fn reload(&self) -> Result<()> {
        self.eval_script("location.reload()")
    }

    fn print(&self) -> Result<()> {
        Ok(())
    }

    fn close(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "destroy" }))
    }

    fn set_bounds(&self, _bounds: Rect) -> Result<()> {
        Ok(())
    }

    fn set_size(&self, _size: Size) -> Result<()> {
        Ok(())
    }

    fn set_position(&self, _position: Position) -> Result<()> {
        Ok(())
    }

    fn set_focus(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "focus" }))
    }

    fn hide(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "hide" }))
    }

    fn show(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "show" }))
    }

    fn eval_script<S: Into<String>>(&self, script: S) -> Result<()> {
        let body = json!({ "t": "eval", "js": script.into() }).to_string();
        self.ctx.frame(self.id, link::TO_PAGE, body)
    }

    fn eval_script_with_callback<S: Into<String>>(&self, script: S, callback: impl Fn(String) + Send + 'static) -> Result<()> {
        let n = self.ctx.shared.next_eval.fetch_add(1, Ordering::Relaxed);
        self.ctx.with(self.id, |w| w.evals.insert(n, Box::new(callback)))?;
        let body = json!({ "t": "eval", "js": script.into(), "id": n }).to_string();
        self.ctx.frame(self.id, link::TO_PAGE, body)
    }

    fn reparent(&self, _window_id: WindowId) -> Result<()> {
        Ok(())
    }

    fn cookies_for_url(&self, _url: url::Url) -> Result<Vec<Cookie<'static>>> {
        Ok(Vec::new())
    }

    fn cookies(&self) -> Result<Vec<Cookie<'static>>> {
        Ok(Vec::new())
    }

    fn set_cookie(&self, _cookie: Cookie<'_>) -> Result<()> {
        Ok(())
    }

    fn delete_cookie(&self, _cookie: Cookie<'_>) -> Result<()> {
        Ok(())
    }

    fn set_auto_resize(&self, _auto_resize: bool) -> Result<()> {
        Ok(())
    }

    fn set_zoom(&self, scale_factor: f64) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "setZoomFactor", "factor": scale_factor }))
    }

    fn set_background_color(&self, _color: Option<Color>) -> Result<()> {
        Ok(())
    }

    fn clear_all_browsing_data(&self) -> Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The window: FrogLight's

impl<T: UserEvent> FrogWindowDispatcher<T> {
    fn get<R>(&self, f: impl FnOnce(&Win<T>) -> R) -> Result<R> {
        self.ctx.with(self.id, |w| f(w))
    }

    fn set(&self, f: impl FnOnce(&mut Win<T>)) -> Result<()> {
        self.ctx.with(self.id, f)
    }

    fn bounds_command(&self) -> Result<()> {
        let (x, y, w, h) = self.get(|w| (w.x, w.y, w.width, w.height))?;
        let mut c = json!({ "op": "setBounds", "width": w, "height": h });
        if let (Some(x), Some(y)) = (x, y) {
            c["x"] = json!(x);
            c["y"] = json!(y);
        }
        self.ctx.command(self.id, c)
    }
}

impl<T: UserEvent> WindowDispatch<T> for FrogWindowDispatcher<T> {
    type Runtime = FrogRuntime<T>;
    type WindowBuilder = FrogWindowBuilder;

    fn run_on_main_thread<F: FnOnce() + Send + 'static>(&self, f: F) -> Result<()> {
        self.ctx.post(Msg::Task(Box::new(f)))
    }

    fn on_window_event<F: Fn(&WindowEvent) + Send + 'static>(&self, f: F) -> WindowEventId {
        let n = self.ctx.next_listener();
        let _ = self.ctx.with(self.id, |w| w.window_listeners.lock().unwrap_or_else(|e| e.into_inner()).push((n, Box::new(f))));
        n
    }

    fn scale_factor(&self) -> Result<f64> {
        Ok(1.0)
    }

    fn inner_position(&self) -> Result<PhysicalPosition<i32>> {
        self.get(|w| PhysicalPosition::new(w.x.unwrap_or(0.0) as i32, w.y.unwrap_or(0.0) as i32))
    }

    fn outer_position(&self) -> Result<PhysicalPosition<i32>> {
        self.inner_position()
    }

    fn inner_size(&self) -> Result<PhysicalSize<u32>> {
        self.get(|w| PhysicalSize::new(w.width as u32, w.height as u32))
    }

    fn outer_size(&self) -> Result<PhysicalSize<u32>> {
        self.inner_size()
    }

    fn is_fullscreen(&self) -> Result<bool> {
        self.get(|w| w.fullscreen)
    }

    fn is_minimized(&self) -> Result<bool> {
        self.get(|w| w.minimized)
    }

    fn is_maximized(&self) -> Result<bool> {
        self.get(|w| w.maximized)
    }

    fn is_focused(&self) -> Result<bool> {
        self.get(|w| w.focused)
    }

    fn is_decorated(&self) -> Result<bool> {
        self.get(|w| w.decorations)
    }

    fn is_resizable(&self) -> Result<bool> {
        self.get(|w| w.resizable)
    }

    fn is_maximizable(&self) -> Result<bool> {
        Ok(true)
    }

    fn is_minimizable(&self) -> Result<bool> {
        Ok(true)
    }

    fn is_closable(&self) -> Result<bool> {
        Ok(true)
    }

    fn is_visible(&self) -> Result<bool> {
        self.get(|w| w.visible)
    }

    fn is_enabled(&self) -> Result<bool> {
        Ok(true)
    }

    fn is_always_on_top(&self) -> Result<bool> {
        self.get(|w| w.always_on_top)
    }

    fn title(&self) -> Result<String> {
        self.get(|w| w.title.clone())
    }

    fn current_monitor(&self) -> Result<Option<Monitor>> {
        Ok(None)
    }

    fn primary_monitor(&self) -> Result<Option<Monitor>> {
        Ok(None)
    }

    fn monitor_from_point(&self, _x: f64, _y: f64) -> Result<Option<Monitor>> {
        Ok(None)
    }

    fn available_monitors(&self) -> Result<Vec<Monitor>> {
        Ok(Vec::new())
    }

    #[cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
    fn gtk_window(&self) -> Result<gtk::ApplicationWindow> {
        Err(Error::WindowNotFound)
    }

    #[cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
    fn default_vbox(&self) -> Result<gtk::Box> {
        Err(Error::WindowNotFound)
    }

    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        Err(HandleError::Unavailable)
    }

    fn theme(&self) -> Result<Theme> {
        Ok(Theme::Light)
    }

    fn center(&self) -> Result<()> {
        Ok(())
    }

    fn request_user_attention(&self, _request_type: Option<UserAttentionType>) -> Result<()> {
        Ok(())
    }

    fn create_window<F: Fn(RawWindow) + Send + 'static>(
        &mut self,
        pending: PendingWindow<T, FrogRuntime<T>>,
        _after_window_creation: Option<F>,
    ) -> Result<DetachedWindow<T, FrogRuntime<T>>> {
        create_window(&self.ctx, pending)
    }

    fn create_webview(&mut self, pending: PendingWebview<T, FrogRuntime<T>>) -> Result<DetachedWebview<T, FrogRuntime<T>>> {
        create_webview(&self.ctx, self.id, pending)
    }

    fn set_resizable(&self, resizable: bool) -> Result<()> {
        self.set(|w| w.resizable = resizable)
    }

    fn set_enabled(&self, _enabled: bool) -> Result<()> {
        Ok(())
    }

    fn set_maximizable(&self, _maximizable: bool) -> Result<()> {
        Ok(())
    }

    fn set_minimizable(&self, _minimizable: bool) -> Result<()> {
        Ok(())
    }

    fn set_closable(&self, _closable: bool) -> Result<()> {
        Ok(())
    }

    fn set_title<S: Into<String>>(&self, title: S) -> Result<()> {
        let title = title.into();
        self.set(|w| w.title = title.clone())?;
        self.ctx.command(self.id, json!({ "op": "setTitle", "title": title }))
    }

    fn maximize(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "maximize" }))
    }

    fn unmaximize(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "unmaximize" }))
    }

    fn minimize(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "minimize" }))
    }

    fn unminimize(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "restore" }))
    }

    fn show(&self) -> Result<()> {
        self.set(|w| w.visible = true)?;
        self.ctx.command(self.id, json!({ "op": "show" }))
    }

    fn hide(&self) -> Result<()> {
        self.set(|w| w.visible = false)?;
        self.ctx.command(self.id, json!({ "op": "hide" }))
    }

    fn close(&self) -> Result<()> {
        // (As the user's close: the app may prevent it.)
        self.ctx.post(Msg::Event(self.id, json!({ "ev": "close" })))
    }

    fn destroy(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "destroy" }))
    }

    fn set_decorations(&self, decorations: bool) -> Result<()> {
        self.set(|w| w.decorations = decorations)
    }

    fn set_shadow(&self, _enable: bool) -> Result<()> {
        Ok(())
    }

    fn set_always_on_bottom(&self, _always_on_bottom: bool) -> Result<()> {
        Ok(())
    }

    fn set_always_on_top(&self, always_on_top: bool) -> Result<()> {
        self.set(|w| w.always_on_top = always_on_top)
    }

    fn set_visible_on_all_workspaces(&self, _visible_on_all_workspaces: bool) -> Result<()> {
        Ok(())
    }

    fn set_background_color(&self, _color: Option<Color>) -> Result<()> {
        Ok(())
    }

    fn set_content_protected(&self, _protected: bool) -> Result<()> {
        Ok(())
    }

    fn set_size(&self, size: Size) -> Result<()> {
        let s = size.to_logical::<f64>(1.0);
        self.set(|w| {
            w.width = s.width;
            w.height = s.height;
        })?;
        self.bounds_command()
    }

    fn set_min_size(&self, size: Option<Size>) -> Result<()> {
        let m = size.map(|s| s.to_logical::<f64>(1.0));
        self.set(|w| w.min = m.map(|m| (m.width, m.height)))?;
        let (w, h) = m.map_or((0.0, 0.0), |m| (m.width, m.height));
        self.ctx.command(self.id, json!({ "op": "setMinimumSize", "width": w, "height": h }))
    }

    fn set_max_size(&self, size: Option<Size>) -> Result<()> {
        let m = size.map(|s| s.to_logical::<f64>(1.0));
        self.set(|w| w.max = m.map(|m| (m.width, m.height)))?;
        let (w, h) = m.map_or((0.0, 0.0), |m| (m.width, m.height));
        self.ctx.command(self.id, json!({ "op": "setMaximumSize", "width": w, "height": h }))
    }

    fn set_size_constraints(&self, _constraints: WindowSizeConstraints) -> Result<()> {
        Ok(())
    }

    fn set_position(&self, position: Position) -> Result<()> {
        let p = position.to_logical::<f64>(1.0);
        self.set(|w| {
            w.x = Some(p.x);
            w.y = Some(p.y);
        })?;
        self.bounds_command()
    }

    fn set_fullscreen(&self, fullscreen: bool) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "setFullScreen", "flag": fullscreen }))
    }

    fn set_fullscreen_on_monitor(&self, _position: PhysicalPosition<f64>) -> Result<()> {
        self.set_fullscreen(true)
    }

    #[cfg(target_os = "macos")]
    fn set_simple_fullscreen(&self, enable: bool) -> Result<()> {
        self.set_fullscreen(enable)
    }

    fn set_focus(&self) -> Result<()> {
        self.ctx.command(self.id, json!({ "op": "focus" }))
    }

    fn set_focusable(&self, _focusable: bool) -> Result<()> {
        Ok(())
    }

    fn set_icon(&self, _icon: Icon) -> Result<()> {
        Ok(())
    }

    fn set_skip_taskbar(&self, _skip: bool) -> Result<()> {
        Ok(())
    }

    fn set_cursor_grab(&self, _grab: bool) -> Result<()> {
        Ok(())
    }

    fn set_cursor_visible(&self, _visible: bool) -> Result<()> {
        Ok(())
    }

    fn set_cursor_icon(&self, _icon: CursorIcon) -> Result<()> {
        Ok(())
    }

    fn set_cursor_position<Pos: Into<Position>>(&self, _position: Pos) -> Result<()> {
        Ok(())
    }

    fn set_ignore_cursor_events(&self, _ignore: bool) -> Result<()> {
        Ok(())
    }

    fn start_dragging(&self) -> Result<()> {
        Ok(())
    }

    fn start_resize_dragging(&self, _direction: ResizeDirection) -> Result<()> {
        Ok(())
    }

    fn set_badge_count(&self, _count: Option<i64>, _desktop_filename: Option<String>) -> Result<()> {
        Ok(())
    }

    fn set_badge_label(&self, _label: Option<String>) -> Result<()> {
        Ok(())
    }

    fn set_overlay_icon(&self, _icon: Option<Icon>) -> Result<()> {
        Ok(())
    }

    fn set_progress_bar(&self, _progress_state: ProgressBarState) -> Result<()> {
        Ok(())
    }

    fn set_title_bar_style(&self, _style: tauri_utils::TitleBarStyle) -> Result<()> {
        Ok(())
    }

    fn set_traffic_light_position(&self, _position: Position) -> Result<()> {
        Ok(())
    }

    fn set_theme(&self, _theme: Option<Theme>) -> Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The window builder: what FrogLight's INIT says of a window

#[derive(Debug, Clone)]
pub struct FrogWindowBuilder {
    title: Option<String>,
    width: f64,
    height: f64,
    x: Option<f64>,
    y: Option<f64>,
    min: Option<(f64, f64)>,
    max: Option<(f64, f64)>,
    visible: bool,
    focused: bool,
    maximized: bool,
    fullscreen: bool,
    resizable: bool,
    decorations: bool,
    always_on_top: bool,
    has_icon: bool,
    theme: Option<Theme>,
}

impl Default for FrogWindowBuilder {
    fn default() -> Self {
        FrogWindowBuilder {
            title: None,
            width: 800.0,
            height: 600.0,
            x: None,
            y: None,
            min: None,
            max: None,
            visible: true,
            focused: true,
            maximized: false,
            fullscreen: false,
            resizable: true,
            decorations: true,
            always_on_top: false,
            has_icon: false,
            theme: None,
        }
    }
}

impl WindowBuilderBase for FrogWindowBuilder {}

impl WindowBuilder for FrogWindowBuilder {
    fn new() -> Self {
        Self::default()
    }

    fn with_config(config: &WindowConfig) -> Self {
        let pair = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => Some((a, b)),
            (Some(a), None) => Some((a, 0.0)),
            (None, Some(b)) => Some((0.0, b)),
            _ => None,
        };
        FrogWindowBuilder {
            title: Some(config.title.clone()),
            width: config.width,
            height: config.height,
            x: config.x,
            y: config.y,
            min: pair(config.min_width, config.min_height),
            max: pair(config.max_width, config.max_height),
            visible: config.visible,
            focused: config.focus,
            maximized: config.maximized,
            fullscreen: config.fullscreen,
            resizable: config.resizable,
            decorations: config.decorations,
            always_on_top: config.always_on_top,
            has_icon: false,
            theme: config.theme,
        }
    }

    fn center(self) -> Self {
        self
    }

    fn position(mut self, x: f64, y: f64) -> Self {
        self.x = Some(x);
        self.y = Some(y);
        self
    }

    fn inner_size(mut self, width: f64, height: f64) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    fn min_inner_size(mut self, min_width: f64, min_height: f64) -> Self {
        self.min = Some((min_width, min_height));
        self
    }

    fn max_inner_size(mut self, max_width: f64, max_height: f64) -> Self {
        self.max = Some((max_width, max_height));
        self
    }

    fn inner_size_constraints(self, _constraints: WindowSizeConstraints) -> Self {
        self
    }

    fn prevent_overflow(self) -> Self {
        self
    }

    fn prevent_overflow_with_margin(self, _margin: tauri_runtime::dpi::Size) -> Self {
        self
    }

    fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    fn maximizable(self, _maximizable: bool) -> Self {
        self
    }

    fn minimizable(self, _minimizable: bool) -> Self {
        self
    }

    fn closable(self, _closable: bool) -> Self {
        self
    }

    fn title<S: Into<String>>(mut self, title: S) -> Self {
        self.title = Some(title.into());
        self
    }

    fn fullscreen(mut self, fullscreen: bool) -> Self {
        self.fullscreen = fullscreen;
        self
    }

    fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    fn focusable(self, _focusable: bool) -> Self {
        self
    }

    fn maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    fn transparent(self, _transparent: bool) -> Self {
        self
    }

    fn decorations(mut self, decorations: bool) -> Self {
        self.decorations = decorations;
        self
    }

    fn always_on_bottom(self, _always_on_bottom: bool) -> Self {
        self
    }

    fn always_on_top(mut self, always_on_top: bool) -> Self {
        self.always_on_top = always_on_top;
        self
    }

    fn visible_on_all_workspaces(self, _visible_on_all_workspaces: bool) -> Self {
        self
    }

    fn content_protected(self, _protected: bool) -> Self {
        self
    }

    fn icon(mut self, _icon: Icon) -> Result<Self> {
        self.has_icon = true;
        Ok(self)
    }

    fn skip_taskbar(self, _skip: bool) -> Self {
        self
    }

    fn background_color(self, _color: Color) -> Self {
        self
    }

    fn shadow(self, _enable: bool) -> Self {
        self
    }

    #[cfg(windows)]
    fn owner(self, _owner: windows::Win32::Foundation::HWND) -> Self {
        self
    }

    #[cfg(windows)]
    fn parent(self, _parent: windows::Win32::Foundation::HWND) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn parent(self, _parent: *mut std::ffi::c_void) -> Self {
        self
    }

    #[cfg(any(target_os = "linux", target_os = "dragonfly", target_os = "freebsd", target_os = "netbsd", target_os = "openbsd"))]
    fn transient_for(self, _parent: &impl gtk::prelude::IsA<gtk::Window>) -> Self {
        self
    }

    #[cfg(windows)]
    fn drag_and_drop(self, _enabled: bool) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn title_bar_style(self, _style: tauri_utils::TitleBarStyle) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn traffic_light_position<P: Into<tauri_runtime::dpi::Position>>(self, _position: P) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn hidden_title(self, _hidden: bool) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn tabbing_identifier(self, _identifier: &str) -> Self {
        self
    }

    fn theme(mut self, theme: Option<Theme>) -> Self {
        self.theme = theme;
        self
    }

    fn has_icon(&self) -> bool {
        self.has_icon
    }

    fn get_theme(&self) -> Option<Theme> {
        self.theme
    }

    fn window_classname<S: Into<String>>(self, _window_classname: S) -> Self {
        self
    }

    fn no_redirection_bitmap(self, _enable: bool) -> Self {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_args_split_or_json() {
        assert_eq!(parse_extra_args("--hidden  --stats").unwrap(), vec!["--hidden", "--stats"]);
        assert_eq!(parse_extra_args(r#"["--type-text", "echo hi"]"#).unwrap(), vec!["--type-text", "echo hi"]);
        assert!(parse_extra_args("[1]").is_err());
        assert!(parse_extra_args("").unwrap().is_empty());
    }

    #[test]
    fn a_fetch_answer_is_what_the_bridge_reads() {
        let r = http::Response::builder()
            .status(200)
            .header("Content-Type", "application/json")
            .header("Tauri-Response", "ok")
            .body(Cow::Borrowed(&b"\"hi\""[..]))
            .unwrap();
        let v: Value = serde_json::from_str(&fetch_answer(&r)).unwrap();
        assert_eq!(v["status"], 200);
        assert_eq!(v["statusText"], "OK");
        assert_eq!(v["headers"]["content-type"], "application/json");
        assert_eq!(v["headers"]["tauri-response"], "ok");
        assert_eq!(v["body64"], link::base64(b"\"hi\""));
    }
}
