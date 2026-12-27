//! The WebView2 objects an app holds: its environment, its controllers and their web views, and what their events
//! carry. They live on the app's UI thread (WebView2's rule); a web view's page is a FrogLight window (`host`), whose
//! link brings its frames to that thread (`from_page`, `event`, `request`, `gone`).
//!
//! What is answered and what is not: docs/webview2-runtime.md.

#![allow(non_snake_case, clippy::not_unsafe_ptr_arg_deref)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};
use webview2_com_sys::Microsoft::Web::WebView2::Win32::*;
use windows::core::{implement, ComObject, IUnknownImpl, Interface, Ref, Result, BOOL, HRESULT, IUnknown, PCWSTR, PWSTR};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, HWND, RECT, S_OK};
use windows::Win32::System::Com::{CoTaskMemAlloc, CoTaskMemFree, IStream, STREAM_SEEK_SET};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

use crate::host::{self, Window};
use crate::link::{self, Link};
use crate::{scheme, ui};

/// What runs in each page before its own scripts and the app's: `window.chrome.webview` over the window's `electron`
/// plugin (lilyframe-host's `electron.rs`), and the app's `ExecuteScript`.
const PRELOAD: &str = r#"(function () {
  'use strict';
  var G = globalThis;
  var lf = G.lilyframe;
  var plugin = lf && lf.plugins && lf.plugins.electron;
  if (!plugin) { console.error('unbound-webview2: this page has no link to its app (the electron plugin)'); return; }
  var send = function (o) { plugin.call('send', JSON.stringify(o)); };
  var listeners = [];
  var here = function () { return String(G.location && G.location.href || ''); };
  var webview = {
    postMessage: function (v) {
      var text = JSON.stringify(v);
      if (text === undefined) throw new TypeError('chrome.webview.postMessage: a value JSON can carry');
      send({ t: 'msg', json: text, url: here() });
    },
    addEventListener: function (type, fn) { if (type === 'message' && typeof fn === 'function') listeners.push(fn); },
    removeEventListener: function (type, fn) { listeners = listeners.filter(function (f) { return f !== fn; }); },
    releaseBuffer: function () {}
  };
  G.chrome = G.chrome || {};
  Object.defineProperty(G.chrome, 'webview', { value: webview, configurable: true });
  plugin.onEvent(function (batch) {
    if (!Array.isArray(batch)) return;
    for (var i = 0; i < batch.length; i++) {
      var m = batch[i];
      if (!m) continue;
      if (m.t === 'msg') {
        var data;
        try { data = JSON.parse(m.json); } catch (e) { continue; }
        var event = { type: 'message', data: data, source: webview, origin: G.location && G.location.origin };
        listeners.slice().forEach(function (f) { try { f(event); } catch (e) { console.error(e); } });
      } else if (m.t === 'eval') {
        var ok = true, v;
        try { v = (0, eval)(String(m.js)); } catch (e) { ok = false; v = String(e && e.stack || e); }
        var text;
        try { text = JSON.stringify(v); } catch (e) { text = undefined; }
        send({ t: 'eval-result', id: m.id, ok: ok, v: text === undefined ? 'null' : text });
      }
    }
  });
})();
"#;

/// The version this runtime answers for (the loader read it from the DLL: build.rs).
pub const VERSION: &str = "158.0.0.1";

// ---------------------------------------------------------------------------------------------------------------------
// Strings and small values across COM

fn read(p: &PCWSTR) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { p.to_string() }.unwrap_or_default()
    }
}

fn give(out: *mut PWSTR, s: &str) -> Result<()> {
    if out.is_null() {
        return Err(E_POINTER.into());
    }
    let w: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mem = CoTaskMemAlloc(w.len() * 2) as *mut u16;
        if mem.is_null() {
            return Err(E_FAIL.into());
        }
        std::ptr::copy_nonoverlapping(w.as_ptr(), mem, w.len());
        *out = PWSTR(mem);
    }
    Ok(())
}

fn take(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

fn put<T: Copy>(out: *mut T, v: T) -> Result<()> {
    if out.is_null() {
        return Err(E_POINTER.into());
    }
    unsafe { *out = v };
    Ok(())
}

fn put_bool(out: *mut BOOL, v: bool) -> Result<()> {
    put(out, BOOL::from(v))
}

fn stream_of(bytes: &[u8]) -> Result<IStream> {
    unsafe { SHCreateMemStream(Some(bytes)) }.ok_or_else(|| E_FAIL.into())
}

fn bytes_of(stream: &IStream) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    unsafe {
        let _ = stream.Seek(0, STREAM_SEEK_SET, None);
        loop {
            let mut n = 0u32;
            let hr = stream.Read(buf.as_mut_ptr() as *mut _, buf.len() as u32, Some(&mut n));
            if hr.is_err() || n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
        }
    }
    out
}

fn iterate(iter: &ICoreWebView2HttpHeadersCollectionIterator) -> Vec<(String, String)> {
    let mut out = Vec::new();
    unsafe {
        let mut has = BOOL::default();
        let _ = iter.HasCurrentHeader(&mut has);
        while has.as_bool() {
            let (mut n, mut v) = (PWSTR::null(), PWSTR::null());
            if iter.GetCurrentHeader(&mut n, &mut v).is_err() {
                break;
            }
            out.push((take(n), take(v)));
            if iter.MoveNext(&mut has).is_err() {
                break;
            }
        }
    }
    out
}

/// `Name: value` lines (CreateWebResourceResponse's headers).
fn parse_headers(text: &str) -> Vec<(String, String)> {
    text.split(['\r', '\n'])
        .filter_map(|line| {
            let (n, v) = line.split_once(':')?;
            let n = n.trim();
            (!n.is_empty()).then(|| (n.to_owned(), v.trim().to_owned()))
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------------
// Event handlers

struct Handlers<T: Interface + Clone> {
    list: RefCell<Vec<(i64, T)>>,
}

impl<T: Interface + Clone> Default for Handlers<T> {
    fn default() -> Self {
        Handlers { list: RefCell::new(Vec::new()) }
    }
}

thread_local! {
    static NEXT_TOKEN: Cell<i64> = const { Cell::new(1) };
}

fn next_token() -> i64 {
    NEXT_TOKEN.with(|n| {
        let t = n.get();
        n.set(t + 1);
        t
    })
}

impl<T: Interface + Clone> Handlers<T> {
    fn add(&self, handler: Ref<T>, token: *mut i64) -> Result<()> {
        let h = handler.ok()?.clone();
        let t = next_token();
        self.list.borrow_mut().push((t, h));
        if !token.is_null() {
            unsafe { *token = t };
        }
        Ok(())
    }

    fn remove(&self, token: i64) -> Result<()> {
        self.list.borrow_mut().retain(|(t, _)| *t != token);
        Ok(())
    }

    /// The handlers as they are now (a handler may add or remove some while it runs).
    fn all(&self) -> Vec<T> {
        self.list.borrow().iter().map(|(_, h)| h.clone()).collect()
    }
}

/// Events this runtime never raises: their handlers kept, so that their tokens remove them.
#[derive(Default)]
struct Kept {
    list: RefCell<Vec<(i64, IUnknown)>>,
}

impl Kept {
    fn add<T: Interface>(&self, handler: Ref<T>, token: *mut i64) -> Result<()> {
        let h: IUnknown = handler.ok()?.cast()?;
        let t = next_token();
        self.list.borrow_mut().push((t, h));
        if !token.is_null() {
            unsafe { *token = t };
        }
        Ok(())
    }

    fn remove(&self, token: i64) -> Result<()> {
        self.list.borrow_mut().retain(|(t, _)| *t != token);
        Ok(())
    }
}

#[derive(Default)]
struct Events {
    navigation_starting: Handlers<ICoreWebView2NavigationStartingEventHandler>,
    content_loading: Handlers<ICoreWebView2ContentLoadingEventHandler>,
    source_changed: Handlers<ICoreWebView2SourceChangedEventHandler>,
    history_changed: Handlers<ICoreWebView2HistoryChangedEventHandler>,
    navigation_completed: Handlers<ICoreWebView2NavigationCompletedEventHandler>,
    title_changed: Handlers<ICoreWebView2DocumentTitleChangedEventHandler>,
    web_message: Handlers<ICoreWebView2WebMessageReceivedEventHandler>,
    web_resource: Handlers<ICoreWebView2WebResourceRequestedEventHandler>,
    close_requested: Handlers<ICoreWebView2WindowCloseRequestedEventHandler>,
    kept: Kept,
}

// ---------------------------------------------------------------------------------------------------------------------
// A web view's state, on the UI thread

struct State {
    id: u32,
    env: ICoreWebView2Environment,
    win: Arc<Mutex<Window>>,
    settings: ICoreWebView2Settings,
    source: RefCell<String>,
    title: RefCell<String>,
    scripts: RefCell<Vec<(String, String)>>,
    filters: RefCell<Vec<(String, COREWEBVIEW2_WEB_RESOURCE_CONTEXT)>>,
    /// The virtual host mappings: a host (lower case) and its folder.
    hosts: RefCell<Vec<(String, std::path::PathBuf)>>,
    navigation: Cell<u64>,
    inline_page: RefCell<Option<Vec<u8>>>,
    started: Cell<bool>,
    loaded: Cell<bool>,
    evals: RefCell<HashMap<u64, ICoreWebView2ExecuteScriptCompletedHandler>>,
    next_eval: Cell<u64>,
    zoom: Cell<f64>,
    background: Cell<COREWEBVIEW2_COLOR>,
    events: Events,
}

impl State {
    fn with<R>(&self, f: impl FnOnce(&mut Window) -> R) -> R {
        let mut w = self.win.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut w)
    }
}

thread_local! {
    /// The web views of this thread, by window id: their interface (the sender of their events) and state.
    static VIEWS: RefCell<HashMap<u32, (ICoreWebView2, Rc<State>)>> = RefCell::new(HashMap::new());
}

fn view(id: u32) -> Option<(ICoreWebView2, Rc<State>)> {
    VIEWS.with(|v| v.borrow().get(&id).cloned())
}

/// UNBOUND_WEBVIEW2_TRACE=1: what the runtime does, on stderr.
pub fn trace(what: impl FnOnce() -> String) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("UNBOUND_WEBVIEW2_TRACE").is_some_and(|v| v != "0")) {
        static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let ms = T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0;
        eprintln!("unbound-webview2 {ms:8.1}: {}", what());
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The environment

#[implement(ICoreWebView2Environment)]
pub struct Environment {
    pub user_data: String,
}

impl ICoreWebView2Environment_Impl for Environment_Impl {
    fn CreateCoreWebView2Controller(&self, parent: HWND, handler: Ref<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>) -> Result<()> {
        trace(|| format!("CreateCoreWebView2Controller {:?}", parent.0));
        let handler = handler.ok()?.clone();
        let env: ICoreWebView2Environment = self.to_object().to_interface();
        match make_controller(parent, env) {
            Ok(controller) => unsafe { handler.Invoke(S_OK, &controller) },
            Err(e) => unsafe { handler.Invoke(e.code(), None::<&ICoreWebView2Controller>) },
        }
    }

    fn CreateWebResourceResponse(&self, content: Ref<IStream>, status: i32, reason: &PCWSTR, headers: &PCWSTR) -> Result<ICoreWebView2WebResourceResponse> {
        Ok(Response {
            status: Cell::new(status),
            reason: RefCell::new(read(reason)),
            headers: Rc::new(RefCell::new(parse_headers(&read(headers)))),
            content: RefCell::new(content.cloned()),
        }
        .into())
    }

    fn BrowserVersionString(&self, out: *mut PWSTR) -> Result<()> {
        trace(|| "BrowserVersionString".into());
        give(out, VERSION)
    }

    fn add_NewBrowserVersionAvailable(&self, _h: Ref<ICoreWebView2NewBrowserVersionAvailableEventHandler>, token: *mut i64) -> Result<()> {
        put(token, next_token())
    }

    fn remove_NewBrowserVersionAvailable(&self, _token: i64) -> Result<()> {
        Ok(())
    }
}

fn make_controller(parent: HWND, env: ICoreWebView2Environment) -> Result<ICoreWebView2Controller> {
    let host = host::host().map_err(|e| {
        eprintln!("{e}");
        windows::core::Error::from(E_FAIL)
    })?;
    let dispatcher = ui::current()?;
    let win = host.add(dispatcher, parent.0 as isize);
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(parent, &mut rect);
    }
    let id = {
        let mut w = win.lock().unwrap_or_else(|e| e.into_inner());
        w.bounds = rect;
        w.id
    };
    let st = Rc::new(State {
        id,
        env,
        win,
        settings: Settings::default().into(),
        source: RefCell::new("about:blank".into()),
        title: RefCell::new(String::new()),
        scripts: RefCell::new(Vec::new()),
        filters: RefCell::new(Vec::new()),
        hosts: RefCell::new(Vec::new()),
        navigation: Cell::new(0),
        inline_page: RefCell::new(None),
        started: Cell::new(false),
        loaded: Cell::new(false),
        evals: RefCell::new(HashMap::new()),
        next_eval: Cell::new(1),
        zoom: Cell::new(1.0),
        background: Cell::new(COREWEBVIEW2_COLOR { A: 255, R: 255, G: 255, B: 255 }),
        events: Events::default(),
    });
    let webview: ICoreWebView2_4 = WebView { st: st.clone() }.into();
    let webview: ICoreWebView2 = webview.cast()?;
    VIEWS.with(|v| v.borrow_mut().insert(id, (webview.clone(), st.clone())));
    trace(|| format!("controller {id} in window {:?}, {}x{}", parent.0, rect.right - rect.left, rect.bottom - rect.top));
    if let Err(e) = host.spawn(&st.win) {
        eprintln!("unbound-webview2: FrogLight not started with the web view ({e}): it starts with the page");
    }
    let controller: ICoreWebView2Controller2 = Controller { st, webview, parent: Cell::new(parent.0 as isize) }.into();
    controller.cast()
}

// ---------------------------------------------------------------------------------------------------------------------
// The controller

#[implement(ICoreWebView2Controller2)]
struct Controller {
    st: Rc<State>,
    webview: ICoreWebView2,
    parent: Cell<isize>,
}

impl ICoreWebView2Controller_Impl for Controller_Impl {
    fn IsVisible(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, self.st.with(|w| w.visible))
    }

    fn SetIsVisible(&self, visible: BOOL) -> Result<()> {
        self.st.with(|w| w.show(visible.as_bool()));
        Ok(())
    }

    fn Bounds(&self, out: *mut RECT) -> Result<()> {
        put(out, self.st.with(|w| w.bounds))
    }

    fn SetBounds(&self, bounds: &RECT) -> Result<()> {
        self.st.with(|w| {
            w.bounds = *bounds;
            w.place();
        });
        Ok(())
    }

    fn ZoomFactor(&self, out: *mut f64) -> Result<()> {
        put(out, self.st.zoom.get())
    }

    fn SetZoomFactor(&self, zoom: f64) -> Result<()> {
        if zoom <= 0.0 {
            return Err(E_INVALIDARG.into());
        }
        self.st.zoom.set(zoom);
        self.st.with(|w| w.command(&json!({ "op": "setZoomFactor", "factor": zoom })));
        Ok(())
    }

    fn add_ZoomFactorChanged(&self, h: Ref<ICoreWebView2ZoomFactorChangedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_ZoomFactorChanged(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn SetBoundsAndZoomFactor(&self, bounds: &RECT, zoom: f64) -> Result<()> {
        self.SetBounds(bounds)?;
        self.SetZoomFactor(zoom)
    }

    fn MoveFocus(&self, _reason: COREWEBVIEW2_MOVE_FOCUS_REASON) -> Result<()> {
        self.st.with(|w| w.command(&json!({ "op": "focus" })));
        Ok(())
    }

    fn add_MoveFocusRequested(&self, h: Ref<ICoreWebView2MoveFocusRequestedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_MoveFocusRequested(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_GotFocus(&self, h: Ref<ICoreWebView2FocusChangedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_GotFocus(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_LostFocus(&self, h: Ref<ICoreWebView2FocusChangedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_LostFocus(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_AcceleratorKeyPressed(&self, h: Ref<ICoreWebView2AcceleratorKeyPressedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_AcceleratorKeyPressed(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn ParentWindow(&self, out: *mut HWND) -> Result<()> {
        put(out, HWND(self.parent.get() as *mut _))
    }

    fn SetParentWindow(&self, parent: HWND) -> Result<()> {
        // (A web view moved to another window: not yet, its FrogLight stays where it was made.)
        if parent.0 as isize != self.parent.get() {
            return Err(E_NOTIMPL.into());
        }
        Ok(())
    }

    fn NotifyParentWindowPositionChanged(&self) -> Result<()> {
        Ok(())
    }

    fn Close(&self) -> Result<()> {
        let id = self.st.id;
        trace(|| format!("controller {id} closed"));
        VIEWS.with(|v| v.borrow_mut().remove(&id));
        if let Ok(host) = host::host() {
            host.remove(id);
        }
        Ok(())
    }

    fn CoreWebView2(&self) -> Result<ICoreWebView2> {
        Ok(self.webview.clone())
    }
}

impl ICoreWebView2Controller2_Impl for Controller_Impl {
    fn DefaultBackgroundColor(&self, out: *mut COREWEBVIEW2_COLOR) -> Result<()> {
        put(out, self.st.background.get())
    }

    fn SetDefaultBackgroundColor(&self, value: &COREWEBVIEW2_COLOR) -> Result<()> {
        self.st.background.set(*value);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The settings: kept as the app sets them; what FrogLight does not change by them is said in the docs.

#[implement(ICoreWebView2Settings)]
struct Settings {
    script: Cell<bool>,
    web_message: Cell<bool>,
    dialogs: Cell<bool>,
    status_bar: Cell<bool>,
    dev_tools: Cell<bool>,
    context_menus: Cell<bool>,
    host_objects: Cell<bool>,
    zoom_control: Cell<bool>,
    error_page: Cell<bool>,
}

impl Default for Settings {
    fn default() -> Self {
        let on = || Cell::new(true);
        Settings {
            script: on(),
            web_message: on(),
            dialogs: on(),
            status_bar: on(),
            dev_tools: on(),
            context_menus: on(),
            host_objects: on(),
            zoom_control: on(),
            error_page: on(),
        }
    }
}

macro_rules! flag {
    ($get:ident, $set:ident, $field:ident) => {
        fn $get(&self, out: *mut BOOL) -> Result<()> {
            put_bool(out, self.$field.get())
        }
        fn $set(&self, v: BOOL) -> Result<()> {
            self.$field.set(v.as_bool());
            Ok(())
        }
    };
}

impl ICoreWebView2Settings_Impl for Settings_Impl {
    flag!(IsScriptEnabled, SetIsScriptEnabled, script);
    flag!(IsWebMessageEnabled, SetIsWebMessageEnabled, web_message);
    flag!(AreDefaultScriptDialogsEnabled, SetAreDefaultScriptDialogsEnabled, dialogs);
    flag!(IsStatusBarEnabled, SetIsStatusBarEnabled, status_bar);
    flag!(AreDevToolsEnabled, SetAreDevToolsEnabled, dev_tools);
    flag!(AreDefaultContextMenusEnabled, SetAreDefaultContextMenusEnabled, context_menus);
    flag!(AreHostObjectsAllowed, SetAreHostObjectsAllowed, host_objects);
    flag!(IsZoomControlEnabled, SetIsZoomControlEnabled, zoom_control);
    flag!(IsBuiltInErrorPageEnabled, SetIsBuiltInErrorPageEnabled, error_page);
}

// ---------------------------------------------------------------------------------------------------------------------
// The web view

#[implement(ICoreWebView2_4)]
struct WebView {
    st: Rc<State>,
}

impl ICoreWebView2_Impl for WebView_Impl {
    fn Settings(&self) -> Result<ICoreWebView2Settings> {
        Ok(self.st.settings.clone())
    }

    fn Source(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.st.source.borrow())
    }

    fn Navigate(&self, uri: &PCWSTR) -> Result<()> {
        let uri = read(uri);
        if url::Url::parse(&uri).is_err() {
            return Err(E_INVALIDARG.into());
        }
        let (id, ui) = (self.st.id, self.st.with(|w| w.ui));
        ui::post(ui, Box::new(move || navigate(id, uri, None)));
        Ok(())
    }

    fn NavigateToString(&self, html: &PCWSTR) -> Result<()> {
        let html = read(html);
        let (id, ui) = (self.st.id, self.st.with(|w| w.ui));
        ui::post(ui, Box::new(move || navigate(id, STRING_PAGE.into(), Some(html.into_bytes()))));
        Ok(())
    }

    fn add_NavigationStarting(&self, h: Ref<ICoreWebView2NavigationStartingEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.navigation_starting.add(h, token)
    }

    fn remove_NavigationStarting(&self, token: i64) -> Result<()> {
        self.st.events.navigation_starting.remove(token)
    }

    fn add_ContentLoading(&self, h: Ref<ICoreWebView2ContentLoadingEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.content_loading.add(h, token)
    }

    fn remove_ContentLoading(&self, token: i64) -> Result<()> {
        self.st.events.content_loading.remove(token)
    }

    fn add_SourceChanged(&self, h: Ref<ICoreWebView2SourceChangedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.source_changed.add(h, token)
    }

    fn remove_SourceChanged(&self, token: i64) -> Result<()> {
        self.st.events.source_changed.remove(token)
    }

    fn add_HistoryChanged(&self, h: Ref<ICoreWebView2HistoryChangedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.history_changed.add(h, token)
    }

    fn remove_HistoryChanged(&self, token: i64) -> Result<()> {
        self.st.events.history_changed.remove(token)
    }

    fn add_NavigationCompleted(&self, h: Ref<ICoreWebView2NavigationCompletedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.navigation_completed.add(h, token)
    }

    fn remove_NavigationCompleted(&self, token: i64) -> Result<()> {
        self.st.events.navigation_completed.remove(token)
    }

    fn add_FrameNavigationStarting(&self, h: Ref<ICoreWebView2NavigationStartingEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_FrameNavigationStarting(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_FrameNavigationCompleted(&self, h: Ref<ICoreWebView2NavigationCompletedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_FrameNavigationCompleted(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_ScriptDialogOpening(&self, h: Ref<ICoreWebView2ScriptDialogOpeningEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_ScriptDialogOpening(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_PermissionRequested(&self, h: Ref<ICoreWebView2PermissionRequestedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_PermissionRequested(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_ProcessFailed(&self, h: Ref<ICoreWebView2ProcessFailedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_ProcessFailed(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn AddScriptToExecuteOnDocumentCreated(&self, js: &PCWSTR, handler: Ref<ICoreWebView2AddScriptToExecuteOnDocumentCreatedCompletedHandler>) -> Result<()> {
        let id = format!("{}", next_token());
        let text = read(js);
        trace(|| {
            let h = text.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
            format!("controller {}: document script {id}: {} bytes, {h:016x}", self.st.id, text.len())
        });
        self.st.scripts.borrow_mut().push((id.clone(), text));
        if self.st.started.get() {
            // (The page already made: the script is for the next one; FrogLight takes a page's scripts at its start.)
            trace(|| format!("controller {}: a document script added after the page started waits for the next page", self.st.id));
        }
        if let Some(h) = handler.cloned() {
            let id: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe { h.Invoke(S_OK, PCWSTR(id.as_ptr()))? };
        }
        Ok(())
    }

    fn RemoveScriptToExecuteOnDocumentCreated(&self, id: &PCWSTR) -> Result<()> {
        let id = read(id);
        self.st.scripts.borrow_mut().retain(|(i, _)| *i != id);
        Ok(())
    }

    fn ExecuteScript(&self, js: &PCWSTR, handler: Ref<ICoreWebView2ExecuteScriptCompletedHandler>) -> Result<()> {
        let n = self.st.next_eval.get();
        self.st.next_eval.set(n + 1);
        if let Some(h) = handler.cloned() {
            self.st.evals.borrow_mut().insert(n, h);
        }
        let body = json!({ "t": "eval", "js": read(js), "id": n }).to_string();
        self.st.with(|w| w.frame(link::TO_PAGE, body.as_bytes()));
        Ok(())
    }

    fn CapturePreview(&self, _f: COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT, _s: Ref<IStream>, _h: Ref<ICoreWebView2CapturePreviewCompletedHandler>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn Reload(&self) -> Result<()> {
        let uri = self.st.source.borrow().clone();
        let page = self.st.inline_page.borrow().clone();
        let (id, ui) = (self.st.id, self.st.with(|w| w.ui));
        ui::post(ui, Box::new(move || navigate(id, uri, page)));
        Ok(())
    }

    fn PostWebMessageAsJson(&self, json: &PCWSTR) -> Result<()> {
        let text = read(json);
        if serde_json::from_str::<Value>(&text).is_err() {
            return Err(E_INVALIDARG.into());
        }
        let body = json!({ "t": "msg", "json": text }).to_string();
        self.st.with(|w| w.frame(link::TO_PAGE, body.as_bytes()));
        Ok(())
    }

    fn PostWebMessageAsString(&self, text: &PCWSTR) -> Result<()> {
        let body = json!({ "t": "msg", "json": Value::String(read(text)).to_string() }).to_string();
        self.st.with(|w| w.frame(link::TO_PAGE, body.as_bytes()));
        Ok(())
    }

    fn add_WebMessageReceived(&self, h: Ref<ICoreWebView2WebMessageReceivedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.web_message.add(h, token)
    }

    fn remove_WebMessageReceived(&self, token: i64) -> Result<()> {
        self.st.events.web_message.remove(token)
    }

    fn CallDevToolsProtocolMethod(&self, _m: &PCWSTR, _p: &PCWSTR, _h: Ref<ICoreWebView2CallDevToolsProtocolMethodCompletedHandler>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn BrowserProcessId(&self, out: *mut u32) -> Result<()> {
        let pid = self.st.with(|w| w.child.as_ref().map(|c| c.lock().unwrap_or_else(|e| e.into_inner()).id()).unwrap_or(0));
        put(out, pid)
    }

    fn CanGoBack(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, false)
    }

    fn CanGoForward(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, false)
    }

    fn GoBack(&self) -> Result<()> {
        Ok(())
    }

    fn GoForward(&self) -> Result<()> {
        Ok(())
    }

    fn GetDevToolsProtocolEventReceiver(&self, _name: &PCWSTR) -> Result<ICoreWebView2DevToolsProtocolEventReceiver> {
        Err(E_NOTIMPL.into())
    }

    fn Stop(&self) -> Result<()> {
        Ok(())
    }

    fn add_NewWindowRequested(&self, h: Ref<ICoreWebView2NewWindowRequestedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_NewWindowRequested(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_DocumentTitleChanged(&self, h: Ref<ICoreWebView2DocumentTitleChangedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.title_changed.add(h, token)
    }

    fn remove_DocumentTitleChanged(&self, token: i64) -> Result<()> {
        self.st.events.title_changed.remove(token)
    }

    fn DocumentTitle(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.st.title.borrow())
    }

    fn AddHostObjectToScript(&self, _name: &PCWSTR, _object: *mut VARIANT) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn RemoveHostObjectFromScript(&self, _name: &PCWSTR) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn OpenDevToolsWindow(&self) -> Result<()> {
        Ok(())
    }

    fn add_ContainsFullScreenElementChanged(&self, h: Ref<ICoreWebView2ContainsFullScreenElementChangedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_ContainsFullScreenElementChanged(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn ContainsFullScreenElement(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, false)
    }

    fn add_WebResourceRequested(&self, h: Ref<ICoreWebView2WebResourceRequestedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.web_resource.add(h, token)
    }

    fn remove_WebResourceRequested(&self, token: i64) -> Result<()> {
        self.st.events.web_resource.remove(token)
    }

    fn AddWebResourceRequestedFilter(&self, uri: &PCWSTR, context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> Result<()> {
        self.st.filters.borrow_mut().push((read(uri), context));
        Ok(())
    }

    fn RemoveWebResourceRequestedFilter(&self, uri: &PCWSTR, context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> Result<()> {
        let uri = read(uri);
        self.st.filters.borrow_mut().retain(|(u, c)| !(*u == uri && *c == context));
        Ok(())
    }

    fn add_WindowCloseRequested(&self, h: Ref<ICoreWebView2WindowCloseRequestedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.close_requested.add(h, token)
    }

    fn remove_WindowCloseRequested(&self, token: i64) -> Result<()> {
        self.st.events.close_requested.remove(token)
    }
}

impl ICoreWebView2_2_Impl for WebView_Impl {
    fn add_WebResourceResponseReceived(&self, h: Ref<ICoreWebView2WebResourceResponseReceivedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_WebResourceResponseReceived(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn NavigateWithWebResourceRequest(&self, request: Ref<ICoreWebView2WebResourceRequest>) -> Result<()> {
        // (Its method, headers and body are not sent yet: the page is asked of the app as a GET.)
        let request = request.ok()?;
        let mut uri = PWSTR::null();
        unsafe { request.Uri(&mut uri)? };
        let uri = take(uri);
        let (id, ui) = (self.st.id, self.st.with(|w| w.ui));
        ui::post(ui, Box::new(move || navigate(id, uri, None)));
        Ok(())
    }

    fn add_DOMContentLoaded(&self, h: Ref<ICoreWebView2DOMContentLoadedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_DOMContentLoaded(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn CookieManager(&self) -> Result<ICoreWebView2CookieManager> {
        Ok(CookieManager.into())
    }

    fn Environment(&self) -> Result<ICoreWebView2Environment> {
        Ok(self.st.env.clone())
    }
}

impl ICoreWebView2_3_Impl for WebView_Impl {
    fn TrySuspend(&self, handler: Ref<ICoreWebView2TrySuspendCompletedHandler>) -> Result<()> {
        if let Some(h) = handler.cloned() {
            unsafe { h.Invoke(S_OK, false)? };
        }
        Ok(())
    }

    fn Resume(&self) -> Result<()> {
        Ok(())
    }

    fn IsSuspended(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, false)
    }

    fn SetVirtualHostNameToFolderMapping(&self, host: &PCWSTR, folder: &PCWSTR, _access: COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND) -> Result<()> {
        // (The access kind says which other origins may reach the files; FrogLight's pages reach only what this process
        // answers, so every kind is served the same.)
        let host = read(host).to_ascii_lowercase();
        let folder = std::path::PathBuf::from(read(folder));
        if host.is_empty() || !folder.is_dir() {
            return Err(E_INVALIDARG.into());
        }
        trace(|| format!("controller {}: {host} mapped to {}", self.st.id, folder.display()));
        let mut hosts = self.st.hosts.borrow_mut();
        hosts.retain(|(h, _)| *h != host);
        hosts.push((host, folder));
        Ok(())
    }

    fn ClearVirtualHostNameToFolderMapping(&self, host: &PCWSTR) -> Result<()> {
        let host = read(host).to_ascii_lowercase();
        self.st.hosts.borrow_mut().retain(|(h, _)| *h != host);
        Ok(())
    }
}

impl ICoreWebView2_4_Impl for WebView_Impl {
    fn add_FrameCreated(&self, h: Ref<ICoreWebView2FrameCreatedEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_FrameCreated(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }

    fn add_DownloadStarting(&self, h: Ref<ICoreWebView2DownloadStartingEventHandler>, token: *mut i64) -> Result<()> {
        self.st.events.kept.add(h, token)
    }

    fn remove_DownloadStarting(&self, token: i64) -> Result<()> {
        self.st.events.kept.remove(token)
    }
}

/// The address a `NavigateToString` page is given (WebView2 gives such a page `about:blank`, which has no files of
/// its own: its relative addresses are this site's).
const STRING_PAGE: &str = "http://unbound-webview2.invalid/";

// ---------------------------------------------------------------------------------------------------------------------
// Event arguments

#[implement(ICoreWebView2NavigationStartingEventArgs)]
struct NavigationStarting {
    uri: String,
    navigation: u64,
    cancel: Cell<bool>,
}

impl ICoreWebView2NavigationStartingEventArgs_Impl for NavigationStarting_Impl {
    fn Uri(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.uri)
    }
    fn IsUserInitiated(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, false)
    }
    fn IsRedirected(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, false)
    }
    fn RequestHeaders(&self) -> Result<ICoreWebView2HttpRequestHeaders> {
        Ok(Headers { list: Rc::new(RefCell::new(Vec::new())) }.into())
    }
    fn Cancel(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, self.cancel.get())
    }
    fn SetCancel(&self, cancel: BOOL) -> Result<()> {
        self.cancel.set(cancel.as_bool());
        Ok(())
    }
    fn NavigationId(&self, out: *mut u64) -> Result<()> {
        put(out, self.navigation)
    }
}

#[implement(ICoreWebView2NavigationCompletedEventArgs)]
struct NavigationCompleted {
    success: bool,
    status: COREWEBVIEW2_WEB_ERROR_STATUS,
    navigation: u64,
}

impl ICoreWebView2NavigationCompletedEventArgs_Impl for NavigationCompleted_Impl {
    fn IsSuccess(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, self.success)
    }
    fn WebErrorStatus(&self, out: *mut COREWEBVIEW2_WEB_ERROR_STATUS) -> Result<()> {
        put(out, self.status)
    }
    fn NavigationId(&self, out: *mut u64) -> Result<()> {
        put(out, self.navigation)
    }
}

#[implement(ICoreWebView2ContentLoadingEventArgs)]
struct ContentLoading {
    navigation: u64,
}

impl ICoreWebView2ContentLoadingEventArgs_Impl for ContentLoading_Impl {
    fn IsErrorPage(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, false)
    }
    fn NavigationId(&self, out: *mut u64) -> Result<()> {
        put(out, self.navigation)
    }
}

#[implement(ICoreWebView2SourceChangedEventArgs)]
struct SourceChanged;

impl ICoreWebView2SourceChangedEventArgs_Impl for SourceChanged_Impl {
    fn IsNewDocument(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, true)
    }
}

#[implement(ICoreWebView2WebMessageReceivedEventArgs)]
struct WebMessage {
    source: String,
    json: String,
}

impl ICoreWebView2WebMessageReceivedEventArgs_Impl for WebMessage_Impl {
    fn Source(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.source)
    }
    fn WebMessageAsJson(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.json)
    }
    fn TryGetWebMessageAsString(&self, out: *mut PWSTR) -> Result<()> {
        match serde_json::from_str::<Value>(&self.json) {
            Ok(Value::String(s)) => give(out, &s),
            _ => Err(E_INVALIDARG.into()),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Requests and responses of the app's WebResourceRequested

#[implement(ICoreWebView2HttpRequestHeaders, ICoreWebView2HttpResponseHeaders)]
struct Headers {
    list: Rc<RefCell<Vec<(String, String)>>>,
}

impl Headers {
    fn find(&self, name: &str) -> Vec<String> {
        self.list.borrow().iter().filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.clone()).collect()
    }

    fn iter_of(pairs: Vec<(String, String)>) -> ICoreWebView2HttpHeadersCollectionIterator {
        HeaderIter { list: pairs, at: Cell::new(0) }.into()
    }
}

impl ICoreWebView2HttpRequestHeaders_Impl for Headers_Impl {
    fn GetHeader(&self, name: &PCWSTR, out: *mut PWSTR) -> Result<()> {
        match self.find(&read(name)).first() {
            Some(v) => give(out, v),
            None => Err(windows::Win32::Foundation::E_INVALIDARG.into()),
        }
    }
    fn GetHeaders(&self, name: &PCWSTR) -> Result<ICoreWebView2HttpHeadersCollectionIterator> {
        let name = read(name);
        Ok(Headers::iter_of(self.find(&name).into_iter().map(|v| (name.clone(), v)).collect()))
    }
    fn Contains(&self, name: &PCWSTR, out: *mut BOOL) -> Result<()> {
        put_bool(out, !self.find(&read(name)).is_empty())
    }
    fn SetHeader(&self, name: &PCWSTR, value: &PCWSTR) -> Result<()> {
        let name = read(name);
        let mut list = self.list.borrow_mut();
        list.retain(|(n, _)| !n.eq_ignore_ascii_case(&name));
        list.push((name, read(value)));
        Ok(())
    }
    fn RemoveHeader(&self, name: &PCWSTR) -> Result<()> {
        let name = read(name);
        self.list.borrow_mut().retain(|(n, _)| !n.eq_ignore_ascii_case(&name));
        Ok(())
    }
    fn GetIterator(&self) -> Result<ICoreWebView2HttpHeadersCollectionIterator> {
        Ok(Headers::iter_of(self.list.borrow().clone()))
    }
}

impl ICoreWebView2HttpResponseHeaders_Impl for Headers_Impl {
    fn AppendHeader(&self, name: &PCWSTR, value: &PCWSTR) -> Result<()> {
        self.list.borrow_mut().push((read(name), read(value)));
        Ok(())
    }
    fn Contains(&self, name: &PCWSTR, out: *mut BOOL) -> Result<()> {
        put_bool(out, !self.find(&read(name)).is_empty())
    }
    fn GetHeader(&self, name: &PCWSTR, out: *mut PWSTR) -> Result<()> {
        match self.find(&read(name)).first() {
            Some(v) => give(out, v),
            None => Err(E_INVALIDARG.into()),
        }
    }
    fn GetHeaders(&self, name: &PCWSTR) -> Result<ICoreWebView2HttpHeadersCollectionIterator> {
        let name = read(name);
        Ok(Headers::iter_of(self.find(&name).into_iter().map(|v| (name.clone(), v)).collect()))
    }
    fn GetIterator(&self) -> Result<ICoreWebView2HttpHeadersCollectionIterator> {
        Ok(Headers::iter_of(self.list.borrow().clone()))
    }
}

#[implement(ICoreWebView2HttpHeadersCollectionIterator)]
struct HeaderIter {
    list: Vec<(String, String)>,
    at: Cell<usize>,
}

impl ICoreWebView2HttpHeadersCollectionIterator_Impl for HeaderIter_Impl {
    fn GetCurrentHeader(&self, name: *mut PWSTR, value: *mut PWSTR) -> Result<()> {
        let (n, v) = self.list.get(self.at.get()).ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        give(name, n)?;
        give(value, v)
    }
    fn HasCurrentHeader(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, self.at.get() < self.list.len())
    }
    fn MoveNext(&self, out: *mut BOOL) -> Result<()> {
        if self.at.get() < self.list.len() {
            self.at.set(self.at.get() + 1);
        }
        put_bool(out, self.at.get() < self.list.len())
    }
}

#[implement(ICoreWebView2WebResourceRequest)]
struct Request {
    uri: RefCell<String>,
    method: RefCell<String>,
    headers: Rc<RefCell<Vec<(String, String)>>>,
    content: RefCell<Option<IStream>>,
}

impl ICoreWebView2WebResourceRequest_Impl for Request_Impl {
    fn Uri(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.uri.borrow())
    }
    fn SetUri(&self, uri: &PCWSTR) -> Result<()> {
        *self.uri.borrow_mut() = read(uri);
        Ok(())
    }
    fn Method(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.method.borrow())
    }
    fn SetMethod(&self, method: &PCWSTR) -> Result<()> {
        *self.method.borrow_mut() = read(method);
        Ok(())
    }
    fn Content(&self) -> Result<IStream> {
        self.content.borrow().clone().ok_or_else(|| E_POINTER.into())
    }
    fn SetContent(&self, content: Ref<IStream>) -> Result<()> {
        *self.content.borrow_mut() = content.cloned();
        Ok(())
    }
    fn Headers(&self) -> Result<ICoreWebView2HttpRequestHeaders> {
        Ok(Headers { list: self.headers.clone() }.into())
    }
}

#[implement(ICoreWebView2WebResourceResponse)]
struct Response {
    status: Cell<i32>,
    reason: RefCell<String>,
    headers: Rc<RefCell<Vec<(String, String)>>>,
    content: RefCell<Option<IStream>>,
}

impl ICoreWebView2WebResourceResponse_Impl for Response_Impl {
    fn Content(&self) -> Result<IStream> {
        self.content.borrow().clone().ok_or_else(|| E_POINTER.into())
    }
    fn SetContent(&self, content: Ref<IStream>) -> Result<()> {
        *self.content.borrow_mut() = content.cloned();
        Ok(())
    }
    fn Headers(&self) -> Result<ICoreWebView2HttpResponseHeaders> {
        Ok(Headers { list: self.headers.clone() }.into())
    }
    fn StatusCode(&self, out: *mut i32) -> Result<()> {
        put(out, self.status.get())
    }
    fn SetStatusCode(&self, status: i32) -> Result<()> {
        self.status.set(status);
        Ok(())
    }
    fn ReasonPhrase(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.reason.borrow())
    }
    fn SetReasonPhrase(&self, reason: &PCWSTR) -> Result<()> {
        *self.reason.borrow_mut() = read(reason);
        Ok(())
    }
}

/// One WebResourceRequested: what to do once its response is known (now, or when its deferral completes).
struct Call {
    deferred: Cell<bool>,
    completed: Cell<bool>,
    done: RefCell<Option<Box<dyn FnOnce()>>>,
}

#[implement(ICoreWebView2WebResourceRequestedEventArgs)]
struct ResourceArgs {
    request: ICoreWebView2WebResourceRequest,
    response: RefCell<Option<ICoreWebView2WebResourceResponse>>,
    call: Rc<Call>,
    context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
}

impl ICoreWebView2WebResourceRequestedEventArgs_Impl for ResourceArgs_Impl {
    fn Request(&self) -> Result<ICoreWebView2WebResourceRequest> {
        Ok(self.request.clone())
    }
    fn Response(&self) -> Result<ICoreWebView2WebResourceResponse> {
        let mut r = self.response.borrow_mut();
        if r.is_none() {
            *r = Some(
                Response { status: Cell::new(200), reason: RefCell::new("OK".into()), headers: Rc::new(RefCell::new(Vec::new())), content: RefCell::new(None) }.into(),
            );
        }
        Ok(r.clone().unwrap_or_else(|| unreachable!()))
    }
    fn SetResponse(&self, response: Ref<ICoreWebView2WebResourceResponse>) -> Result<()> {
        *self.response.borrow_mut() = response.cloned();
        Ok(())
    }
    fn GetDeferral(&self) -> Result<ICoreWebView2Deferral> {
        self.call.deferred.set(true);
        Ok(Deferral { call: self.call.clone() }.into())
    }
    fn ResourceContext(&self, out: *mut COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> Result<()> {
        put(out, self.context)
    }
}

#[implement(ICoreWebView2Deferral)]
struct Deferral {
    call: Rc<Call>,
}

impl ICoreWebView2Deferral_Impl for Deferral_Impl {
    fn Complete(&self) -> Result<()> {
        if self.call.completed.replace(true) {
            return Ok(());
        }
        let done = self.call.done.borrow_mut().take();
        if let Some(done) = done {
            done();
        }
        Ok(())
    }
}

/// A response as the window is answered: status, reason, headers, body.
pub struct Answer {
    pub status: i32,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The address the answer came from, when the web redirected the request elsewhere.
    pub url: Option<String>,
}

fn answer_of(r: &ICoreWebView2WebResourceResponse) -> Answer {
    unsafe {
        let mut status = 0i32;
        let _ = r.StatusCode(&mut status);
        let mut reason = PWSTR::null();
        let _ = r.ReasonPhrase(&mut reason);
        let headers = r.Headers().and_then(|h| h.GetIterator()).map(|i| iterate(&i)).unwrap_or_default();
        let body = r.Content().map(|s| bytes_of(&s)).unwrap_or_default();
        Answer { status, reason: take(reason), headers, body, url: None }
    }
}

/// The app asked for `uri`, if one of its filters takes it: its WebResourceRequested handlers raised, and `done`
/// given their response when they gave one (None: no filter took the address, or no handler answered it).
fn resource(
    sender: &ICoreWebView2,
    st: &Rc<State>,
    uri: &str,
    method: &str,
    headers: Vec<(String, String)>,
    body: &[u8],
    context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    done: Box<dyn FnOnce(Option<Answer>)>,
) {
    // A virtual host's file answers what the app's handlers leave unanswered (as WebView2 serves it after them), then
    // the web (net.rs).
    let mapped = {
        let hosts = st.hosts.borrow().clone();
        let uri = uri.to_owned();
        move || mapped_answer(&hosts, &uri)
    };
    // The jar's cookies on the request, and those the answer sets taken into it.
    let address = url::Url::parse(uri).ok();
    let mut headers = headers;
    if let Some(u) = address.as_ref().filter(|_| !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("cookie"))) {
        let cookie = crate::cookies::with(|jar| jar.header(u, false, crate::cookies::now()));
        if !cookie.is_empty() {
            headers.push(("Cookie".into(), cookie));
        }
    }
    let web = {
        let (ui, uri, method) = (st.with(|w| w.ui), uri.to_owned(), method.to_owned());
        let (request_headers, request_body) = (headers.clone(), body.to_vec());
        move |done: Box<dyn FnOnce(Option<Answer>)>| from_web(ui, uri, method, request_headers, request_body, done)
    };
    let done: Box<dyn FnOnce(Option<Answer>)> = Box::new(move |answer: Option<Answer>| {
        if let (Some(a), Some(u)) = (&answer, &address) {
            let lines: Vec<&str> = a.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie")).map(|(_, v)| v.as_str()).collect();
            if !lines.is_empty() {
                crate::cookies::with(|jar| {
                    let at = crate::cookies::now();
                    for line in lines {
                        jar.set_line(u, line, false, at);
                    }
                    jar.save();
                });
            }
        }
        done(answer)
    });
    let taken = st.filters.borrow().iter().any(|(f, c)| (c.0 == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL.0 || c.0 == context.0) && scheme::matches(f, uri));
    if !taken {
        match mapped() {
            Some(a) => done(Some(a)),
            None => web(done),
        }
        return;
    }
    let request: ICoreWebView2WebResourceRequest = Request {
        uri: RefCell::new(uri.into()),
        method: RefCell::new(method.into()),
        headers: Rc::new(RefCell::new(headers)),
        content: RefCell::new(stream_of(body).ok()),
    }
    .into();
    let call = Rc::new(Call { deferred: Cell::new(false), completed: Cell::new(false), done: RefCell::new(None) });
    let args = ComObject::new(ResourceArgs { request, response: RefCell::new(None), call: call.clone(), context });
    let as_args: ICoreWebView2WebResourceRequestedEventArgs = args.to_interface();
    for h in st.events.web_resource.all() {
        if let Err(e) = unsafe { h.Invoke(sender, &as_args) } {
            trace(|| format!("a WebResourceRequested handler failed: {e}"));
        }
    }
    let finish = {
        let args = args.clone();
        move || {
            let response = args.response.borrow().clone();
            match response.map(|r| answer_of(&r)).or_else(mapped) {
                Some(a) => done(Some(a)),
                None => web(done),
            }
        }
    };
    if call.deferred.get() && !call.completed.get() {
        *call.done.borrow_mut() = Some(Box::new(finish));
    } else {
        finish();
    }
}

thread_local! {
    /// What waits for the web's answers, by request.
    static WAITING: RefCell<HashMap<u64, Box<dyn FnOnce(Option<Answer>)>>> = RefCell::new(HashMap::new());
}

/// An address of the web, fetched on a thread of its own (net.rs), its answer handed to `done` on the UI thread. None
/// for an address that is not of the web, when the web is off (UNBOUND_WEBVIEW2_NO_WEB=1) or unreachable.
fn from_web(ui: ui::Dispatcher, uri: String, method: String, headers: Vec<(String, String)>, body: Vec<u8>, done: Box<dyn FnOnce(Option<Answer>)>) {
    let of_web = uri.starts_with("http://") || uri.starts_with("https://");
    if !of_web || std::env::var_os("UNBOUND_WEBVIEW2_NO_WEB").is_some_and(|v| v != "0") {
        done(None);
        return;
    }
    let id = next_token() as u64;
    WAITING.with(|w| w.borrow_mut().insert(id, done));
    let spawned = std::thread::Builder::new().name("unbound-webview2 web".into()).spawn(move || {
        let fetched = crate::net::fetch(&uri, &method, &headers, &body);
        if let Err(e) = &fetched {
            eprintln!("unbound-webview2: {e}");
        }
        trace(|| format!("web: {method} {uri}: {}", match &fetched { Ok(f) => format!("{} {} ({} bytes)", f.status, f.reason, f.body.len()), Err(e) => e.clone() }));
        let answer = fetched.ok().map(|f| Answer { status: f.status, reason: f.reason, headers: f.headers, body: f.body, url: Some(f.url) });
        let answer = std::sync::Mutex::new(answer);
        ui::post(ui, Box::new(move || {
            let answer = answer.into_inner().unwrap_or_else(|e| e.into_inner());
            if let Some(done) = WAITING.with(|w| w.borrow_mut().remove(&id)) {
                done(answer);
            }
        }));
    });
    if spawned.is_err() {
        if let Some(done) = WAITING.with(|w| w.borrow_mut().remove(&id)) {
            done(None);
        }
    }
}

/// A virtual host's file for `uri`: 200 with the file, 404 when the host is mapped and the file is not there, None
/// for an address of no mapped host.
fn mapped_answer(hosts: &[(String, std::path::PathBuf)], uri: &str) -> Option<Answer> {
    if hosts.is_empty() {
        return None;
    }
    let url = url::Url::parse(uri).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    if !hosts.iter().any(|(h, _)| *h == host) {
        return None;
    }
    let Some(file) = scheme::mapped_file(hosts, &url) else {
        return Some(Answer { status: 404, reason: "Not Found".into(), headers: Vec::new(), body: Vec::new(), url: None });
    };
    Some(match std::fs::read(&file) {
        Ok(body) => Answer {
            status: 200,
            reason: "OK".into(),
            headers: vec![("Content-Type".into(), scheme::content_type(&file).into())],
            body,
            url: None,
        },
        Err(_) => Answer { status: 404, reason: "Not Found".into(), headers: Vec::new(), body: Vec::new(), url: None },
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// Navigation: the page asked of the app, kept in the spool, and the web view's FrogLight started on it

fn navigate(id: u32, uri: String, given: Option<Vec<u8>>) {
    let Some((sender, st)) = view(id) else { return };
    trace(|| format!("web view {id}: navigate {uri}"));
    let navigation = st.navigation.get() + 1;
    st.navigation.set(navigation);
    let args = ComObject::new(NavigationStarting { uri: uri.clone(), navigation, cancel: Cell::new(false) });
    let as_args: ICoreWebView2NavigationStartingEventArgs = args.to_interface();
    for h in st.events.navigation_starting.all() {
        let _ = unsafe { h.Invoke(&sender, &as_args) };
    }
    if args.cancel.get() {
        trace(|| format!("controller {id}: navigation to {uri} cancelled by the app"));
        return;
    }
    if st.navigation.get() != navigation { return; }
    if let Some(bytes) = given {
        // (The app's own page.)
        start(&sender, &st, &uri, &bytes, true, true);
        return;
    }
    let st2 = st.clone();
    let sender2 = sender.clone();
    let uri2 = uri.clone();
    resource(
        &sender,
        &st,
        &uri,
        "GET",
        vec![("Accept".into(), "text/html,*/*".into())],
        &[],
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        Box::new(move |answer| match answer {
            _ if st2.navigation.get() != navigation => return,
            // (A page the web redirected is the page of the address it ended at: its files are named from there.)
            Some(a) if (200..300).contains(&a.status) => start(&sender2, &st2, a.url.as_deref().unwrap_or(&uri2), &a.body, may_keep(&a.headers), false),
            Some(a) => {
                eprintln!("unbound-webview2: {uri2} answered {} {}", a.status, a.reason);
                completed(&sender2, &st2, false, COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN);
            }
            None => {
                // (Not the app's, no virtual host's, and the web did not answer: unreachable, not of the web, or the web
                // off.)
                eprintln!("unbound-webview2: {uri2}: no answer (not the app's, and the web did not answer)");
                completed(&sender2, &st2, false, COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT);
            }
        }),
    );
}

fn may_keep(headers: &[(String, String)]) -> bool {
    crate::disk::may_keep(headers.iter().map(|(name, value)| (name.as_str(), value.as_str())))
}

/// `kept`: the page's answer may be kept (disk.rs).
fn start(sender: &ICoreWebView2, st: &Rc<State>, uri: &str, page: &[u8], kept: bool, inline: bool) {
    trace(|| format!("web view {}: page answered ({} bytes), FrogLight starts", st.id, page.len()));
    // Another page in the same web view: FrogLight takes its page at its start, so the window's FrogLight is started
    // again on it (as unbound-electron does for a BrowserWindow's loadURL), the window and its place kept.
    if st.started.get() {
        trace(|| format!("web view {}: another page, FrogLight started again", st.id));
        st.with(|w| w.restart());
        st.started.set(false);
        st.loaded.set(false);
    }
    let result = (|| -> std::result::Result<(), String> {
        let host = host::host()?;
        let parsed = url::Url::parse(uri).map_err(|e| format!("{uri}: {e}"))?;
        let (site, base) = scheme::site_of(&host.spool, &parsed).ok_or("no spool folder for the address")?;
        let file = scheme::answer_file(&site, &parsed).ok_or("the address leaves its site")?;
        keep(&file, page)?;
        let name = scheme::page_name(&site, &file).ok_or("the page is not in its site")?;
        let tracing = std::env::var_os("UNBOUND_WEBVIEW2_TRACE").is_some_and(|v| v != "0");
        let mut preload = String::new();
        if tracing {
            preload.push_str("console.log('unbound-webview2: preload starts, chrome=' + typeof globalThis.chrome);\n");
        }
        preload.push_str("try {\n");
        preload.push_str(PRELOAD);
        preload.push_str("\n} catch (e) { console.error('unbound-webview2 preload: ' + (e && e.stack || e)); }\n");
        if tracing {
            preload.push_str("console.log('unbound-webview2: preload done, chrome.webview=' + typeof (globalThis.chrome && globalThis.chrome.webview));\n");
        }
        for (_, script) in st.scripts.borrow().iter() {
            preload.push_str("\ntry {\n");
            preload.push_str(script);
            preload.push_str("\n} catch (e) { console.error(e); }\n");
        }
        let (w, h) = st.with(|w| (w.bounds.right - w.bounds.left, w.bounds.bottom - w.bounds.top));
        let init = json!({
            // (For a FrogLight started with the web view: its page, and the window's size now.)
            "site": site.to_string_lossy(),
            "page": name,
            "width": w,
            "height": h,
            "preload": preload,
            "show": false,
            "url": uri,
            "schemeSite": { "answerFolders": true, "root": site.to_string_lossy(), "base": base },
            // (The page's requests of the web come here: the app's filters answer them.)
            "network": true,
            "disk": crate::disk::of(&site, &base, &host.spool.join(".pages").join(st.id.to_string()), &file, kept),
            "appName": "unbound-webview2",
        });
        host.start(&st.win, init.to_string(), &site, &name)
    })();
    match result {
        Ok(()) => {
            st.started.set(true);
            *st.source.borrow_mut() = uri.to_owned();
            *st.inline_page.borrow_mut() = inline.then(|| page.to_vec());
            let args: ICoreWebView2SourceChangedEventArgs = SourceChanged.into();
            for h in st.events.source_changed.all() {
                let _ = unsafe { h.Invoke(sender, &args) };
            }
        }
        Err(e) => {
            eprintln!("unbound-webview2: {e}");
            completed(sender, st, false, COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN);
        }
    }
}

fn keep(file: &std::path::Path, bytes: &[u8]) -> std::result::Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
}

fn completed(sender: &ICoreWebView2, st: &Rc<State>, success: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS) {
    let args: ICoreWebView2NavigationCompletedEventArgs = NavigationCompleted { success, status, navigation: st.navigation.get() }.into();
    for h in st.events.navigation_completed.all() {
        let _ = unsafe { h.Invoke(sender, &args) };
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// What a window's link brings, on the UI thread

pub fn from_page(id: u32, body: &[u8]) {
    let Some((sender, st)) = view(id) else { return };
    let Ok(msg) = serde_json::from_slice::<Value>(body) else { return };
    match msg.get("t").and_then(Value::as_str) {
        Some("msg") => {
            let args: ICoreWebView2WebMessageReceivedEventArgs = WebMessage {
                source: msg.get("url").and_then(Value::as_str).unwrap_or("").to_owned(),
                json: msg.get("json").and_then(Value::as_str).unwrap_or("null").to_owned(),
            }
            .into();
            for h in st.events.web_message.all() {
                let _ = unsafe { h.Invoke(&sender, &args) };
            }
        }
        Some("eval-result") => {
            let Some(n) = msg.get("id").and_then(Value::as_u64) else { return };
            let Some(h) = st.evals.borrow_mut().remove(&n) else { return };
            let ok = msg.get("ok").and_then(Value::as_bool).unwrap_or(true);
            let value = msg.get("v").and_then(Value::as_str).unwrap_or("null");
            let w: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
            let code = if ok { S_OK } else { HRESULT(E_FAIL.0) };
            let _ = unsafe { h.Invoke(code, PCWSTR(w.as_ptr())) };
        }
        _ => {}
    }
}

pub fn event(id: u32, ev: Value) {
    let Some((sender, st)) = view(id) else { return };
    match ev.get("ev").and_then(Value::as_str) {
        Some("did-finish-load") if !st.loaded.get() => {
            st.loaded.set(true);
            let navigation = st.navigation.get();
            let args: ICoreWebView2ContentLoadingEventArgs = ContentLoading { navigation }.into();
            for h in st.events.content_loading.all() {
                let _ = unsafe { h.Invoke(&sender, &args) };
            }
            for h in st.events.history_changed.all() {
                let _ = unsafe { h.Invoke(&sender, None::<&IUnknown>) };
            }
            completed(&sender, &st, true, COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN);
        }
        Some("page-title-updated") => {
            *st.title.borrow_mut() = ev.get("title").and_then(Value::as_str).unwrap_or("").to_owned();
            for h in st.events.title_changed.all() {
                let _ = unsafe { h.Invoke(&sender, None::<&IUnknown>) };
            }
        }
        Some("close") => {
            // (window.close() in the page, or its FrogLight asked to close: the app decides.)
            for h in st.events.close_requested.all() {
                let _ = unsafe { h.Invoke(&sender, None::<&IUnknown>) };
            }
        }
        _ => {}
    }
}

/// A window's request: its files and its fetches of the app's addresses, through the app's WebResourceRequested.
pub fn request(id: u32, link: Arc<Link>, request_id: u64, msg: Value) {
    let Some((sender, st)) = view(id) else {
        link.reply(request_id, r#"{"error":"the web view is gone"}"#);
        return;
    };
    let t = msg.get("t").and_then(Value::as_str).unwrap_or("");
    trace(|| format!("controller {id}: request {request_id} {msg}"));
    match t {
        "protocol" => {
            let url = msg.get("url").and_then(Value::as_str).unwrap_or("").to_owned();
            let target = (|| {
                let host = host::host().ok()?;
                let u = url::Url::parse(&url).ok()?;
                let (site, _) = scheme::site_of(&host.spool, &u)?;
                scheme::answer_file(&site, &u)
            })();
            let Some(file) = target else {
                link.reply(request_id, r#"{"error":"not found"}"#);
                return;
            };
            resource(
                &sender,
                &st,
                &url,
                "GET",
                Vec::new(),
                &[],
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                Box::new(move |answer| {
                    let reply = match answer {
                        Some(a) if (200..300).contains(&a.status) => match keep(&file, &a.body) {
                            Ok(()) => json!({ "path": file.to_string_lossy(), "keep": may_keep(&a.headers) }),
                            Err(e) => json!({ "error": e }),
                        },
                        Some(a) => json!({ "error": format!("{} {}", a.status, a.reason) }),
                        None => json!({ "error": "not one of the app's addresses" }),
                    };
                    link.reply(request_id, &reply.to_string());
                }),
            );
        }
        "protocol-fetch" => {
            let r = msg.get("request").cloned().unwrap_or(Value::Null);
            let url = r.get("url").and_then(Value::as_str).unwrap_or("").to_owned();
            let method = r.get("method").and_then(Value::as_str).unwrap_or("GET").to_owned();
            let mut headers: Vec<(String, String)> = r
                .get("headers")
                .and_then(Value::as_object)
                .map(|h| h.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect())
                .unwrap_or_default();
            // (The page's origin, as a browser sends it on a request of another origin.)
            if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("origin")) {
                if let Ok(page) = url::Url::parse(&st.source.borrow()) {
                    let origin = page.origin().ascii_serialization();
                    if origin != "null" {
                        headers.push(("Origin".into(), origin));
                    }
                }
            }
            let body = r.get("body").and_then(Value::as_str).unwrap_or("").as_bytes().to_vec();
            resource(
                &sender,
                &st,
                &url,
                &method,
                headers,
                &body,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
                Box::new(move |answer| {
                    let reply = match answer {
                        Some(a) => {
                            let mut h = serde_json::Map::new();
                            for (k, v) in a.headers {
                                h.insert(k.to_ascii_lowercase(), Value::String(v));
                            }
                            json!({ "status": a.status, "statusText": a.reason, "headers": h, "body64": link::base64(&a.body) })
                        }
                        None => json!({ "status": 502, "statusText": "unbound-webview2: not one of the app's addresses", "headers": {} }),
                    };
                    link.reply(request_id, &reply.to_string());
                }),
            );
        }
        "navigate" => {
            // (The page asked to go elsewhere: a link followed, location set, a form sent as GET.)
            link.reply(request_id, "1");
            let r = msg.get("request").unwrap_or(&msg);
            if let Some(to) = r.get("url").and_then(Value::as_str) {
                let to = url::Url::parse(&st.source.borrow()).ok().and_then(|base| base.join(to).ok()).map(|u| u.to_string()).unwrap_or_else(|| to.to_owned());
                navigate(id, to, None);
            }
        }
        "cookie-get" => {
            let header = url_of(&msg).map(|u| crate::cookies::with(|jar| jar.header(&u, true, crate::cookies::now()))).unwrap_or_default();
            link.reply(request_id, &Value::String(header).to_string());
        }
        "cookie-set" => {
            let line = msg.get("cookie").and_then(Value::as_str).unwrap_or("");
            if let Some(u) = url_of(&msg) {
                crate::cookies::with(|jar| {
                    if jar.set_line(&u, line, true, crate::cookies::now()) {
                        jar.save();
                    }
                });
            }
            link.reply(request_id, "1");
        }
        other => {
            link.reply(request_id, &json!({ "error": format!("no request {other}") }).to_string());
        }
    }
}

/// A request's `url` as an address.
fn url_of(msg: &Value) -> Option<url::Url> {
    url::Url::parse(msg.get("url")?.as_str()?).ok()
}

// ---------------------------------------------------------------------------------------------------------------------
// Cookies: the process's jar (cookies.rs) as WebView2's cookie manager

#[implement(ICoreWebView2CookieManager)]
struct CookieManager;

#[implement(ICoreWebView2Cookie)]
struct CookieObj {
    c: RefCell<crate::cookies::Cookie>,
}

#[implement(ICoreWebView2CookieList)]
struct CookieList {
    items: Vec<ICoreWebView2Cookie>,
}

fn cookie_of(c: crate::cookies::Cookie) -> ICoreWebView2Cookie {
    CookieObj { c: RefCell::new(c) }.into()
}

/// What a cookie the app hands back holds (ours, or another's read through its properties).
fn cookie_from(cookie: &ICoreWebView2Cookie) -> Result<crate::cookies::Cookie> {
    unsafe {
        let (mut name, mut value, mut domain, mut path) = (PWSTR::null(), PWSTR::null(), PWSTR::null(), PWSTR::null());
        cookie.Name(&mut name)?;
        cookie.Value(&mut value)?;
        cookie.Domain(&mut domain)?;
        cookie.Path(&mut path)?;
        let (mut expires, mut http_only, mut secure, mut same_site) = (0f64, BOOL(0), BOOL(0), COREWEBVIEW2_COOKIE_SAME_SITE_KIND(1));
        cookie.Expires(&mut expires)?;
        cookie.IsHttpOnly(&mut http_only)?;
        cookie.IsSecure(&mut secure)?;
        cookie.SameSite(&mut same_site)?;
        let domain = take(domain).to_ascii_lowercase();
        let path = take(path);
        Ok(crate::cookies::Cookie {
            name: take(name),
            value: take(value),
            host_only: !domain.starts_with('.'),
            domain: domain.trim_start_matches('.').to_owned(),
            path: if path.is_empty() { "/".into() } else { path },
            secure: secure.as_bool(),
            http_only: http_only.as_bool(),
            expires: (expires >= 0.0).then_some(expires),
            same_site: same_site.0,
        })
    }
}

impl ICoreWebView2CookieManager_Impl for CookieManager_Impl {
    fn CreateCookie(&self, name: &PCWSTR, value: &PCWSTR, domain: &PCWSTR, path: &PCWSTR) -> Result<ICoreWebView2Cookie> {
        let (name, domain, path) = (read(name), read(domain).to_ascii_lowercase(), read(path));
        if name.is_empty() || domain.is_empty() {
            return Err(E_INVALIDARG.into());
        }
        Ok(cookie_of(crate::cookies::Cookie {
            name,
            value: read(value),
            host_only: !domain.starts_with('.'),
            domain: domain.trim_start_matches('.').to_owned(),
            path: if path.is_empty() { "/".into() } else { path },
            secure: false,
            http_only: false,
            expires: None,
            same_site: 1,
        }))
    }

    fn CopyCookie(&self, cookie: Ref<ICoreWebView2Cookie>) -> Result<ICoreWebView2Cookie> {
        Ok(cookie_of(cookie_from(cookie.ok()?)?))
    }

    fn GetCookies(&self, uri: &PCWSTR, handler: Ref<ICoreWebView2GetCookiesCompletedHandler>) -> Result<()> {
        let uri = read(uri);
        let at = crate::cookies::now();
        let found = if uri.is_empty() {
            crate::cookies::with(|jar| jar.all(at))
        } else {
            match url::Url::parse(&uri) {
                Ok(u) => crate::cookies::with(|jar| jar.for_url(&u, false, at)),
                Err(_) => return Err(E_INVALIDARG.into()),
            }
        };
        let list: ICoreWebView2CookieList = CookieList { items: found.into_iter().map(cookie_of).collect() }.into();
        if let Some(h) = handler.cloned() {
            unsafe { h.Invoke(S_OK, &list)? };
        }
        Ok(())
    }

    fn AddOrUpdateCookie(&self, cookie: Ref<ICoreWebView2Cookie>) -> Result<()> {
        let c = cookie_from(cookie.ok()?)?;
        crate::cookies::with(|jar| {
            jar.put(c, false, crate::cookies::now());
            jar.save();
        });
        Ok(())
    }

    fn DeleteCookie(&self, cookie: Ref<ICoreWebView2Cookie>) -> Result<()> {
        let c = cookie_from(cookie.ok()?)?;
        crate::cookies::with(|jar| {
            jar.remove_where(|k| k.name == c.name && k.domain == c.domain && k.path == c.path);
            jar.save();
        });
        Ok(())
    }

    fn DeleteCookies(&self, name: &PCWSTR, uri: &PCWSTR) -> Result<()> {
        let name = read(name);
        let u = url::Url::parse(&read(uri)).map_err(|_| windows::core::Error::from(E_INVALIDARG))?;
        crate::cookies::with(|jar| {
            jar.remove_where(|k| k.name == name && k.matches(&u));
            jar.save();
        });
        Ok(())
    }

    fn DeleteCookiesWithDomainAndPath(&self, name: &PCWSTR, domain: &PCWSTR, path: &PCWSTR) -> Result<()> {
        let (name, path) = (read(name), read(path));
        let domain = read(domain).to_ascii_lowercase();
        let domain = domain.trim_start_matches('.').to_owned();
        crate::cookies::with(|jar| {
            jar.remove_where(|k| k.name == name && (domain.is_empty() || k.domain == domain) && (path.is_empty() || k.path == path));
            jar.save();
        });
        Ok(())
    }

    fn DeleteAllCookies(&self) -> Result<()> {
        crate::cookies::with(|jar| {
            jar.remove_where(|_| true);
            jar.save();
        });
        Ok(())
    }
}

impl ICoreWebView2Cookie_Impl for CookieObj_Impl {
    fn Name(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.c.borrow().name)
    }

    fn Value(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.c.borrow().value)
    }

    fn SetValue(&self, value: &PCWSTR) -> Result<()> {
        self.c.borrow_mut().value = read(value);
        Ok(())
    }

    fn Domain(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.c.borrow().shown_domain())
    }

    fn Path(&self, out: *mut PWSTR) -> Result<()> {
        give(out, &self.c.borrow().path)
    }

    fn Expires(&self, out: *mut f64) -> Result<()> {
        put(out, self.c.borrow().expires.unwrap_or(-1.0))
    }

    fn SetExpires(&self, expires: f64) -> Result<()> {
        self.c.borrow_mut().expires = (expires >= 0.0).then_some(expires);
        Ok(())
    }

    fn IsHttpOnly(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, self.c.borrow().http_only)
    }

    fn SetIsHttpOnly(&self, v: BOOL) -> Result<()> {
        self.c.borrow_mut().http_only = v.as_bool();
        Ok(())
    }

    fn SameSite(&self, out: *mut COREWEBVIEW2_COOKIE_SAME_SITE_KIND) -> Result<()> {
        put(out, COREWEBVIEW2_COOKIE_SAME_SITE_KIND(self.c.borrow().same_site))
    }

    fn SetSameSite(&self, v: COREWEBVIEW2_COOKIE_SAME_SITE_KIND) -> Result<()> {
        self.c.borrow_mut().same_site = v.0;
        Ok(())
    }

    fn IsSecure(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, self.c.borrow().secure)
    }

    fn SetIsSecure(&self, v: BOOL) -> Result<()> {
        self.c.borrow_mut().secure = v.as_bool();
        Ok(())
    }

    fn IsSession(&self, out: *mut BOOL) -> Result<()> {
        put_bool(out, self.c.borrow().expires.is_none())
    }
}

impl ICoreWebView2CookieList_Impl for CookieList_Impl {
    fn Count(&self, out: *mut u32) -> Result<()> {
        put(out, self.items.len() as u32)
    }

    fn GetValueAtIndex(&self, index: u32) -> Result<ICoreWebView2Cookie> {
        self.items.get(index as usize).cloned().ok_or_else(|| E_INVALIDARG.into())
    }
}

/// The window's FrogLight ended.
pub fn gone(id: u32, generation: u32) {
    // (ProcessFailed is not raised yet: its arguments, the failure's kind and exit code, are not made.)
    let Some((_, st)) = view(id) else { return };
    {
        let w = st.win.lock().unwrap_or_else(|e| e.into_inner());
        // (Closed, or the FrogLight of a page navigated away from.)
        if w.closed || w.generation != generation {
            return;
        }
    }
    let child = st.with(|w| w.child.clone());
    let mut status = None;
    for _ in 0..20 {
        status = child.as_ref().and_then(|c| c.lock().unwrap_or_else(|e| e.into_inner()).try_wait().ok().flatten());
        if status.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    eprintln!("unbound-webview2: web view {id}'s FrogLight ended ({})", status.map(|s| s.to_string()).unwrap_or_else(|| "its link closed, the process still running".into()));
}

pub fn environment(user_data: String) -> ICoreWebView2Environment {
    crate::cookies::keep_in(std::path::Path::new(&user_data));
    Environment { user_data }.into()
}
