//! WebView2 (Windows) off screen, with no crate: the SDK's COM interfaces called through their vtables
//! (`webview2_slots.rs`, from WebView2.h), `WebView2Loader.dll` loaded at the first view (next to this library, else
//! from the usual search path), Win32 declared by hand.
//!
//! The view lives in a window of its own placed outside the screens, on a thread of its own (a single-threaded
//! apartment with its message loop, as WebView2 needs); its pictures come through the DevTools protocol's screencast
//! (`Page.startScreencast`: a PNG each time the page changes, at the view's device pixels), decoded here for the host to
//! draw as a texture; the pointer and the keys go in through the protocol too (`Input.dispatch*`, `Input.insertText`).
//! A site's files are served from a virtual host (`https://lilyframe.site/`) mapped to its folder.

#![allow(clippy::missing_safety_doc)]

use crate::text::{base64_decode, json_number, json_string, json_text};
use crate::view::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Instant;

type HRESULT = i32;
type HWND = *mut c_void;
const S_OK: HRESULT = 0;
const E_NOINTERFACE: HRESULT = 0x8000_4002u32 as i32;
const E_FAIL: HRESULT = 0x8000_4005u32 as i32;
const HOST: &str = "lilyframe.site";
const WM_WORK: u32 = 0x8000 + 0x4C; // WM_APP + 'L'

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Guid(u32, u16, u16, [u8; 8]);
const IID_IUNKNOWN: Guid = Guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

#[allow(dead_code)]
mod slots {
    use super::Guid;
    include!("webview2_slots.rs");
}
use slots::*;

// ---- Win32, by hand. ----

#[repr(C)]
struct Msg {
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Color {
    a: u8,
    r: u8,
    g: u8,
    b: u8,
}

#[repr(C)]
struct Token {
    value: i64,
}

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOOLWINDOW: u32 = 0x80;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const SW_SHOWNOACTIVATE: i32 = 4;
const SWP_NOZORDER: u32 = 0x4;
const SWP_NOACTIVATE: u32 = 0x10;
const COINIT_APARTMENTTHREADED: u32 = 0x2;

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: HWND,
        menu: *mut c_void, instance: *mut c_void, param: *mut c_void) -> HWND;
    fn DestroyWindow(window: HWND) -> i32;
    fn ShowWindow(window: HWND, command: i32) -> i32;
    fn SetWindowPos(window: HWND, after: HWND, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn GetMessageW(message: *mut Msg, window: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(message: *const Msg) -> i32;
    fn DispatchMessageW(message: *const Msg) -> isize;
    fn PostThreadMessageW(thread: u32, message: u32, wparam: usize, lparam: isize) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetCurrentThreadId() -> u32;
    fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
    fn GetLastError() -> u32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> HRESULT;
    fn CoUninitialize();
    fn CoTaskMemFree(memory: *mut c_void);
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn from_wide(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut length = 0;
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) })
}

/// A string WebView2 gave (CoTaskMemAlloc'd), freed.
unsafe fn take_string(text: *mut u16) -> String {
    let s = unsafe { from_wide(text) };
    if !text.is_null() {
        unsafe { CoTaskMemFree(text as *mut c_void) };
    }
    s
}

// ---- The loader. ----

struct Loader {
    create: unsafe extern "system" fn(*const u16, *const u16, *mut c_void, *mut c_void) -> HRESULT,
    version: unsafe extern "system" fn(*const u16, *mut *mut u16) -> HRESULT,
}

/// WebView2Loader.dll, loaded the first time a view starts (nothing is loaded before: no view, no cost).
fn loader() -> Result<&'static Loader, String> {
    static LOADER: OnceLock<Result<Loader, String>> = OnceLock::new();
    LOADER
        .get_or_init(|| unsafe {
            let mut module = null_mut();
            // This library's own folder first (the package ships the loader beside it).
            let mut tried = Vec::new();
            let mut ours = null_mut();
            if GetModuleHandleExW(0x4 | 0x2, (loader as fn() -> Result<&'static Loader, String>) as usize as *const u16, &mut ours) != 0 {
                let mut path = vec![0u16; 1024];
                let length = GetModuleFileNameW(ours, path.as_mut_ptr(), path.len() as u32) as usize;
                let path = String::from_utf16_lossy(&path[..length]);
                if let Some(folder) = std::path::Path::new(&path).parent() {
                    let candidate = folder.join("WebView2Loader.dll").to_string_lossy().into_owned();
                    module = LoadLibraryW(wide(&candidate).as_ptr());
                    tried.push(candidate);
                }
            }
            if module.is_null() {
                module = LoadLibraryW(wide("WebView2Loader.dll").as_ptr());
                tried.push("WebView2Loader.dll".into());
            }
            if module.is_null() {
                return Err(format!("WebView2Loader.dll not found (tried {})", tried.join(", ")));
            }
            let create = GetProcAddress(module, c"CreateCoreWebView2EnvironmentWithOptions".as_ptr() as *const u8);
            let version = GetProcAddress(module, c"GetAvailableCoreWebView2BrowserVersionString".as_ptr() as *const u8);
            if create.is_null() || version.is_null() {
                return Err("WebView2Loader.dll lacks its functions".into());
            }
            Ok(Loader { create: std::mem::transmute(create), version: std::mem::transmute(version) })
        })
        .as_ref()
        .map_err(|e| e.clone())
}

/// Why no WebView2 can start here, or None.
pub fn unavailable() -> Option<String> {
    let loader = match loader() {
        Ok(loader) => loader,
        Err(e) => return Some(e),
    };
    let mut version = null_mut();
    let hr = unsafe { (loader.version)(null(), &mut version) };
    let text = unsafe { take_string(version) };
    if hr < 0 || text.is_empty() { Some("the WebView2 runtime is not installed".into()) } else { None }
}

// ---- COM, by hand. ----

unsafe fn slot<T: Copy>(object: *mut c_void, index: usize) -> T {
    let table = unsafe { *(object as *const *const usize) };
    unsafe { std::mem::transmute_copy(&*table.add(index)) }
}

/// Calls method `slot` of a COM object: `com!(object, SLOT, argument => Type, ...)`.
macro_rules! com {
    ($object:expr, $slot:expr $(, $arg:expr => $ty:ty)*) => {{
        let object: *mut c_void = $object;
        let f: unsafe extern "system" fn(*mut c_void $(, $ty)*) -> HRESULT = unsafe { slot(object, $slot) };
        unsafe { f(object $(, $arg)*) }
    }};
}

/// A COM interface pointer we hold a reference on.
struct Com(*mut c_void);

impl Com {
    fn owned(pointer: *mut c_void) -> Option<Com> {
        (!pointer.is_null()).then_some(Com(pointer))
    }

    fn borrowed(pointer: *mut c_void) -> Option<Com> {
        if pointer.is_null() {
            return None;
        }
        com!(pointer, 1);
        Some(Com(pointer))
    }

    fn ptr(&self) -> *mut c_void {
        self.0
    }

    fn query(&self, iid: &Guid) -> Option<Com> {
        let mut out = null_mut();
        let hr = com!(self.0, 0, iid as *const Guid => *const Guid, &mut out => *mut *mut c_void);
        if hr >= 0 { Com::owned(out) } else { None }
    }

    /// An interface pointer a getter returns (`get_X(&out)`).
    fn get(&self, index: usize) -> Option<Com> {
        let mut out = null_mut();
        let hr = com!(self.0, index, &mut out => *mut *mut c_void);
        if hr >= 0 { Com::owned(out) } else { None }
    }

    fn get_string(&self, index: usize) -> String {
        let mut out: *mut u16 = null_mut();
        com!(self.0, index, &mut out => *mut *mut u16);
        unsafe { take_string(out) }
    }

    fn get_bool(&self, index: usize) -> bool {
        let mut out = 0i32;
        com!(self.0, index, &mut out => *mut i32) >= 0 && out != 0
    }
}

impl Clone for Com {
    fn clone(&self) -> Com {
        com!(self.0, 1);
        Com(self.0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        com!(self.0, 2);
    }
}

/// A completion or event handler of ours: every WebView2 handler is IUnknown plus `Invoke(a, b)` with two
/// register-sized arguments (an HRESULT and a pointer, or a sender and its arguments).
#[repr(C)]
struct Handler {
    table: *const HandlerTable,
    references: AtomicU32,
    iid: Guid,
    call: RefCell<Box<dyn FnMut(usize, usize)>>,
}

#[repr(C)]
struct HandlerTable {
    query: unsafe extern "system" fn(*mut Handler, *const Guid, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut Handler) -> u32,
    release: unsafe extern "system" fn(*mut Handler) -> u32,
    invoke: unsafe extern "system" fn(*mut Handler, usize, usize) -> HRESULT,
}

static HANDLER_TABLE: HandlerTable = HandlerTable { query: handler_query, add_ref: handler_add_ref, release: handler_release, invoke: handler_invoke };

unsafe extern "system" fn handler_query(this: *mut Handler, iid: *const Guid, out: *mut *mut c_void) -> HRESULT {
    let iid = unsafe { *iid };
    if iid == IID_IUNKNOWN || iid == unsafe { (*this).iid } {
        unsafe { handler_add_ref(this) };
        unsafe { *out = this as *mut c_void };
        S_OK
    } else {
        unsafe { *out = null_mut() };
        E_NOINTERFACE
    }
}

unsafe extern "system" fn handler_add_ref(this: *mut Handler) -> u32 {
    unsafe { (*this).references.fetch_add(1, Ordering::AcqRel) + 1 }
}

unsafe extern "system" fn handler_release(this: *mut Handler) -> u32 {
    let left = unsafe { (*this).references.fetch_sub(1, Ordering::AcqRel) - 1 };
    if left == 0 {
        drop(unsafe { Box::from_raw(this) });
    }
    left
}

unsafe extern "system" fn handler_invoke(this: *mut Handler, a: usize, b: usize) -> HRESULT {
    let handler = unsafe { &*this };
    let Ok(mut call) = handler.call.try_borrow_mut() else { return E_FAIL };
    let f = &mut **call;
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(a, b))) {
        Ok(()) => S_OK,
        Err(_) => E_FAIL,
    }
}

fn handler(iid: Guid, call: impl FnMut(usize, usize) + 'static) -> Com {
    let boxed = Box::new(Handler { table: &HANDLER_TABLE, references: AtomicU32::new(1), iid, call: RefCell::new(Box::new(call)) });
    Com(Box::into_raw(boxed) as *mut c_void)
}

fn hresult(value: usize) -> HRESULT {
    value as u32 as i32
}

// ---- The view's thread. ----

enum Work {
    Load(Source),
    Resize(i32, i32, f32),
    Protocol(&'static str, String),
    Reload,
    Back,
    Forward,
    Execute(u64, String),
    Post(String),
    Suspend,
    Resume,
    Close,
}

struct Web {
    shared: Arc<Shared>,
    window: HWND,
    environment: Option<Com>,
    controller: Option<Com>,
    web: Option<Com>,
    receiver: Option<Com>,
    pending: Option<Source>,
    size: (i32, i32, f32),
    applied: Option<(i32, i32, f32)>,
    suspended: bool,
    no_scrolling_script: Option<String>,
    picture: Vec<u8>,
    data: Vec<u8>,
}

type WebRef = Rc<RefCell<Web>>;

/// WebView2 seen from the host's thread: commands queued for the view's thread, which a thread message wakes.
pub struct WebView2 {
    queue: Arc<Mutex<VecDeque<Work>>>,
    thread: u32,
    shared: Arc<Shared>,
    size: Option<(i32, i32, f32)>,
    buttons: i32,
}

impl WebView2 {
    pub fn start(shared: Arc<Shared>, data_folder: Option<String>) -> Result<WebView2, String> {
        loader()?;
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let (ready, started) = mpsc::channel();
        let (thread_shared, thread_queue) = (shared.clone(), queue.clone());
        std::thread::Builder::new()
            .name("LilyFrame WebView2".into())
            .spawn(move || run(thread_shared, thread_queue, data_folder, ready))
            .map_err(|e| format!("no thread for WebView2: {e}"))?;
        let thread = started.recv().map_err(|_| "WebView2's thread ended".to_string())??;
        Ok(WebView2 { queue, thread, shared, size: None, buttons: 0 })
    }

    fn post(&self, work: Work) {
        self.queue.lock().unwrap_or_else(|e| e.into_inner()).push_back(work);
        unsafe { PostThreadMessageW(self.thread, WM_WORK, 0, 0) };
    }

    fn protocol(&mut self, method: &'static str, json: String) {
        self.shared.touch();
        self.post(Work::Protocol(method, json));
    }
}

impl Drop for WebView2 {
    fn drop(&mut self) {
        self.post(Work::Close);
    }
}

/// The protocol's modifier bits: Alt 1, Ctrl 2, Meta 4, Shift 8.
fn protocol_modifiers(m: u32) -> u32 {
    (if m & ALT != 0 { 1 } else { 0 }) | (if m & CTRL != 0 { 2 } else { 0 }) | (if m & META != 0 { 4 } else { 0 }) | (if m & SHIFT != 0 { 8 } else { 0 })
}

impl Backend for WebView2 {
    fn load(&mut self, source: Source) {
        self.shared.touch();
        self.post(Work::Load(source));
    }

    fn resize(&mut self, width: i32, height: i32, scale: f32) {
        let size = (width.max(1), height.max(1), scale.max(0.5));
        if self.size == Some(size) {
            return;
        }
        self.size = Some(size);
        self.shared.touch();
        self.post(Work::Resize(size.0, size.1, size.2));
    }

    fn pointer(&mut self, p: Pointer) {
        let button = match p.button {
            1 => "right",
            2 => "middle",
            _ => "left",
        };
        let bit = match p.button {
            1 => 2,
            2 => 4,
            _ => 1,
        };
        let head = |kind: &str, x: f32, y: f32| format!("{{\"type\":\"{kind}\",\"x\":{x},\"y\":{y},\"modifiers\":{}", protocol_modifiers(p.modifiers));
        let json = match p.kind {
            PointerKind::Down => {
                self.buttons |= bit;
                format!("{},\"button\":\"{button}\",\"clickCount\":{},\"buttons\":{}}}", head("mousePressed", p.x, p.y), p.clicks, self.buttons)
            }
            PointerKind::Up => {
                self.buttons &= !bit;
                format!("{},\"button\":\"{button}\",\"clickCount\":{},\"buttons\":{}}}", head("mouseReleased", p.x, p.y), p.clicks, self.buttons)
            }
            PointerKind::Wheel => format!("{},\"deltaX\":{},\"deltaY\":{}}}", head("mouseWheel", p.x, p.y), p.wheel_x, p.wheel_y),
            PointerKind::Leave => format!("{}}}", head("mouseMoved", -1.0, -1.0)),
            PointerKind::Move => format!("{},\"buttons\":{}}}", head("mouseMoved", p.x, p.y), self.buttons),
        };
        self.protocol("Input.dispatchMouseEvent", json);
    }

    fn key(&mut self, down: bool, key: &str, code: &str, windows_key_code: i32, modifiers: u32, repeat: bool) {
        let json = format!(
            "{{\"type\":\"{}\",\"key\":{},\"code\":{},\"windowsVirtualKeyCode\":{windows_key_code},\"nativeVirtualKeyCode\":{windows_key_code},\"modifiers\":{},\"autoRepeat\":{repeat}}}",
            if down { "rawKeyDown" } else { "keyUp" },
            json_string(key),
            json_string(code),
            protocol_modifiers(modifiers)
        );
        self.protocol("Input.dispatchKeyEvent", json);
    }

    fn text(&mut self, text: &str) {
        self.protocol("Input.insertText", format!("{{\"text\":{}}}", json_string(text)));
    }

    fn reload(&mut self) {
        self.shared.touch();
        self.post(Work::Reload);
    }

    fn back(&mut self) {
        self.shared.touch();
        self.post(Work::Back);
    }

    fn forward(&mut self) {
        self.shared.touch();
        self.post(Work::Forward);
    }

    fn execute(&mut self, id: u64, script: &str) {
        self.post(Work::Execute(id, script.to_string()));
    }

    fn post_message(&mut self, json: &str) {
        self.post(Work::Post(json.to_string()));
    }

    fn suspend(&mut self) {
        self.post(Work::Suspend);
    }

    fn resume(&mut self) {
        self.shared.touch();
        self.post(Work::Resume);
    }
}

fn run(shared: Arc<Shared>, queue: Arc<Mutex<VecDeque<Work>>>, data_folder: Option<String>, ready: mpsc::Sender<Result<u32, String>>) {
    unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED) };
    // A plain static control as the host window: no class of our own. Outside every screen, never activated, not in the
    // taskbar; shown, so that the browser keeps painting it.
    let (class, title) = (wide("STATIC"), wide("LilyFrame web view"));
    let window = unsafe {
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), title.as_ptr(), WS_POPUP, -32000, -32000, 300, 150,
            null_mut(), null_mut(), null_mut(), null_mut())
    };
    if window.is_null() {
        let _ = ready.send(Err(format!("no host window for WebView2 ({})", unsafe { GetLastError() })));
        unsafe { CoUninitialize() };
        return;
    }
    unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
    let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
    let web = Rc::new(RefCell::new(Web {
        shared,
        window,
        environment: None,
        controller: None,
        web: None,
        receiver: None,
        pending: None,
        size: (300, 150, 1.0),
        applied: None,
        suspended: false,
        no_scrolling_script: None,
        picture: Vec::new(),
        data: Vec::new(),
    }));
    start(&web, data_folder);
    let mut message: Msg = unsafe { std::mem::zeroed() };
    'pump: while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        if message.hwnd.is_null() && message.message == WM_WORK {
            loop {
                let work = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
                match work {
                    Some(Work::Close) => break 'pump,
                    Some(work) => run_work(&web, work),
                    None => break,
                }
            }
            continue;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    // Closed: the controller first (the browser's processes end once nothing holds the environment).
    let (controller, view, receiver, environment) = {
        let mut w = web.borrow_mut();
        (w.controller.take(), w.web.take(), w.receiver.take(), w.environment.take())
    };
    if let Some(controller) = &controller {
        com!(controller.ptr(), WVCONTROLLER_CLOSE);
    }
    drop((receiver, view, controller, environment));
    unsafe {
        DestroyWindow(window);
        CoUninitialize();
    }
}

fn fail(web: &WebRef, what: &str, hr: HRESULT) {
    let shared = web.borrow().shared.clone();
    shared.fail(format!("WebView2: {what} (0x{:08x})", hr as u32));
}

fn start(web: &WebRef, data_folder: Option<String>) {
    let loader = match loader() {
        Ok(loader) => loader,
        Err(e) => return web.borrow().shared.fail(e),
    };
    // Painted whatever the window's place: Chromium otherwise stops painting a window it finds hidden.
    const ARGUMENTS: &str = "--disable-features=CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding";
    let name = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
    let existing = std::env::var(name).unwrap_or_default();
    if !existing.contains("CalculateNativeWinOcclusion") {
        let value = if existing.is_empty() { ARGUMENTS.to_string() } else { format!("{existing} {ARGUMENTS}") };
        unsafe { std::env::set_var(name, value) };
    }
    // The profile (cookies, storage) is kept from one start to the next: an unloaded view comes back in its session.
    let folder = data_folder.unwrap_or_else(|| std::env::temp_dir().join("LilyFrame").join("WebView2").to_string_lossy().into_owned());
    let folder = wide(&folder);
    let w = web.clone();
    let done = handler(IID_WVCREATE_CORE_WEB_VIEW2_ENVIRONMENT_COMPLETED_HANDLER, move |hr, environment| {
        environment_created(&w, hresult(hr), environment as *mut c_void)
    });
    let hr = unsafe { (loader.create)(null(), folder.as_ptr(), null_mut(), done.ptr()) };
    if hr < 0 {
        fail(web, "the environment did not start", hr);
    }
}

fn environment_created(web: &WebRef, hr: HRESULT, environment: *mut c_void) {
    let Some(environment) = (hr >= 0).then(|| Com::borrowed(environment)).flatten() else {
        return fail(web, "the environment did not start", hr);
    };
    let window = {
        let mut w = web.borrow_mut();
        w.environment = Some(environment.clone());
        w.window
    };
    let w = web.clone();
    let done = handler(IID_WVCREATE_CORE_WEB_VIEW2_CONTROLLER_COMPLETED_HANDLER, move |hr, controller| {
        controller_created(&w, hresult(hr), controller as *mut c_void)
    });
    let hr = com!(environment.ptr(), WVENVIRONMENT_CREATE_CORE_WEB_VIEW2_CONTROLLER, window => HWND, done.ptr() => *mut c_void);
    if hr < 0 {
        fail(web, "no controller", hr);
    }
}

fn controller_created(web: &WebRef, hr: HRESULT, controller: *mut c_void) {
    let Some(controller) = (hr >= 0).then(|| Com::borrowed(controller)).flatten() else {
        return fail(web, "no controller", hr);
    };
    if let Some(c3) = controller.query(&IID_WVCONTROLLER3) {
        com!(c3.ptr(), WVCONTROLLER3_PUT_SHOULD_DETECT_MONITOR_SCALE_CHANGES, 0 => i32);
    }
    let Some(view) = controller.get(WVCONTROLLER_GET_CORE_WEB_VIEW2) else {
        return fail(web, "no web view", E_FAIL);
    };
    // A page's own colour scheme, light unless it says otherwise, as in a browser's iframe (WebView2 follows the system's
    // otherwise: dark scrollbars on a dark Windows).
    if let Some(profile) = view.query(&IID_WV_13).and_then(|v13| v13.get(WV_13_GET_PROFILE)) {
        com!(profile.ptr(), WVPROFILE_PUT_PREFERRED_COLOR_SCHEME, 1 => i32);
    }
    if let Some(settings) = view.get(WV_GET_SETTINGS) {
        for index in [WVSETTINGS_PUT_ARE_DEFAULT_CONTEXT_MENUS_ENABLED, WVSETTINGS_PUT_ARE_DEV_TOOLS_ENABLED, WVSETTINGS_PUT_IS_STATUS_BAR_ENABLED,
            WVSETTINGS_PUT_IS_ZOOM_CONTROL_ENABLED]
        {
            com!(settings.ptr(), index, 0 => i32);
        }
    }
    let mut token = Token { value: 0 };
    // Pictures.
    let event = wide("Page.screencastFrame");
    let mut receiver = null_mut();
    com!(view.ptr(), WV_GET_DEV_TOOLS_PROTOCOL_EVENT_RECEIVER, event.as_ptr() => *const u16, &mut receiver => *mut *mut c_void);
    let receiver = Com::owned(receiver);
    if let Some(receiver) = &receiver {
        let w = web.clone();
        let on_frame = handler(IID_WVDEV_TOOLS_PROTOCOL_EVENT_RECEIVED_EVENT_HANDLER, move |_, args| frame(&w, args as *mut c_void));
        com!(receiver.ptr(), WVDEV_TOOLS_PROTOCOL_EVENT_RECEIVER_ADD_DEV_TOOLS_PROTOCOL_EVENT_RECEIVED, on_frame.ptr() => *mut c_void, &mut token => *mut Token);
    }
    // What happens to the page.
    let shared = web.borrow().shared.clone();
    let (s, v) = (shared.clone(), view.clone());
    let on_navigated = handler(IID_WVNAVIGATION_COMPLETED_EVENT_HANDLER, move |_, args| {
        let ok = Com::borrowed(args as *mut c_void).is_some_and(|a| a.get_bool(WVNAVIGATION_COMPLETED_EVENT_ARGS_GET_IS_SUCCESS));
        s.push(Event::Navigated { address: v.get_string(WV_GET_SOURCE), ok });
    });
    com!(view.ptr(), WV_ADD_NAVIGATION_COMPLETED, on_navigated.ptr() => *mut c_void, &mut token => *mut Token);
    let (s, v) = (shared.clone(), view.clone());
    let on_title = handler(IID_WVDOCUMENT_TITLE_CHANGED_EVENT_HANDLER, move |_, _| s.push(Event::Title(v.get_string(WV_GET_DOCUMENT_TITLE))));
    com!(view.ptr(), WV_ADD_DOCUMENT_TITLE_CHANGED, on_title.ptr() => *mut c_void, &mut token => *mut Token);
    let s = shared.clone();
    let on_message = handler(IID_WVWEB_MESSAGE_RECEIVED_EVENT_HANDLER, move |_, args| {
        if let Some(args) = Com::borrowed(args as *mut c_void) {
            s.push(Event::Message(args.get_string(WVWEB_MESSAGE_RECEIVED_EVENT_ARGS_GET_WEB_MESSAGE_AS_JSON)));
        }
    });
    com!(view.ptr(), WV_ADD_WEB_MESSAGE_RECEIVED, on_message.ptr() => *mut c_void, &mut token => *mut Token);
    let (s, v) = (shared.clone(), view.clone());
    let on_history = handler(IID_WVHISTORY_CHANGED_EVENT_HANDLER, move |_, _| {
        s.push(Event::History { back: v.get_bool(WV_GET_CAN_GO_BACK), forward: v.get_bool(WV_GET_CAN_GO_FORWARD) })
    });
    com!(view.ptr(), WV_ADD_HISTORY_CHANGED, on_history.ptr() => *mut c_void, &mut token => *mut Token);
    {
        let mut w = web.borrow_mut();
        w.controller = Some(controller.clone());
        w.web = Some(view.clone());
        w.receiver = receiver;
        w.applied = None;
    }
    protocol(web, "Page.enable", "{}");
    apply_size(web);
    com!(controller.ptr(), WVCONTROLLER_PUT_IS_VISIBLE, 1 => i32);
    let pending = web.borrow_mut().pending.take();
    if let Some(source) = pending {
        navigate(web, source);
    }
}

fn run_work(web: &WebRef, work: Work) {
    let view = web.borrow().web.clone();
    match work {
        Work::Load(source) => navigate(web, source),
        Work::Resize(width, height, scale) => {
            web.borrow_mut().size = (width, height, scale);
            apply_size(web);
        }
        Work::Protocol(method, json) => protocol(web, method, &json),
        Work::Reload | Work::Back | Work::Forward => {
            if let Some(view) = view {
                let index = match work {
                    Work::Reload => WV_RELOAD,
                    Work::Back => WV_GO_BACK,
                    _ => WV_GO_FORWARD,
                };
                com!(view.ptr(), index);
            }
        }
        Work::Execute(id, script) => {
            let shared = web.borrow().shared.clone();
            let Some(view) = view else {
                return shared.push(Event::Script { id, ok: false, json: "null".into() });
            };
            let s = shared.clone();
            let done = handler(IID_WVEXECUTE_SCRIPT_COMPLETED_HANDLER, move |hr, json| {
                let json = unsafe { from_wide(json as *const u16) };
                s.push(Event::Script { id, ok: hresult(hr) >= 0, json: if json.is_empty() { "null".into() } else { json } });
            });
            let script = wide(&script);
            if com!(view.ptr(), WV_EXECUTE_SCRIPT, script.as_ptr() => *const u16, done.ptr() => *mut c_void) < 0 {
                shared.push(Event::Script { id, ok: false, json: "null".into() });
            }
        }
        Work::Post(json) => {
            if let Some(view) = view {
                let json = wide(&json);
                com!(view.ptr(), WV_POST_WEB_MESSAGE_AS_JSON, json.as_ptr() => *const u16);
            }
        }
        Work::Suspend => suspend(web),
        Work::Resume => resume(web),
        Work::Close => {}
    }
}

fn protocol(web: &WebRef, method: &str, json: &str) {
    let Some(view) = web.borrow().web.clone() else { return };
    let (method, json) = (wide(method), wide(json));
    let done = handler(IID_WVCALL_DEV_TOOLS_PROTOCOL_METHOD_COMPLETED_HANDLER, |_, _| {});
    com!(view.ptr(), WV_CALL_DEV_TOOLS_PROTOCOL_METHOD, method.as_ptr() => *const u16, json.as_ptr() => *const u16, done.ptr() => *mut c_void);
}

fn apply_size(web: &WebRef) {
    let (controller, window, size, suspended) = {
        let w = web.borrow();
        if w.applied == Some(w.size) {
            return;
        }
        (w.controller.clone(), w.window, w.size, w.suspended)
    };
    let Some(controller) = controller else { return };
    web.borrow_mut().applied = Some(size);
    let (width, height, scale) = size;
    let (w, h) = ((width as f32 * scale).round() as i32, (height as f32 * scale).round() as i32);
    unsafe { SetWindowPos(window, null_mut(), -32000, -32000, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
    if let Some(c3) = controller.query(&IID_WVCONTROLLER3) {
        com!(c3.ptr(), WVCONTROLLER3_PUT_RASTERIZATION_SCALE, scale as f64 => f64);
    }
    com!(controller.ptr(), WVCONTROLLER_PUT_BOUNDS, Rect { left: 0, top: 0, right: w, bottom: h } => Rect);
    if !suspended {
        // The screencast again, at the new size (device pixels, every frame).
        protocol(web, "Page.stopScreencast", "{}");
        protocol(web, "Page.startScreencast", &format!("{{\"format\":\"png\",\"maxWidth\":{w},\"maxHeight\":{h},\"everyNthFrame\":1}}"));
    }
}

fn frame(web: &WebRef, args: *mut c_void) {
    let Some(args) = Com::borrowed(args) else { return };
    let json = args.get_string(WVDEV_TOOLS_PROTOCOL_EVENT_RECEIVED_EVENT_ARGS_GET_PARAMETER_OBJECT_AS_JSON);
    if let Some(session) = json_number(&json, "sessionId") {
        protocol(web, "Page.screencastFrameAck", &format!("{{\"sessionId\":{}}}", session as i64));
    }
    let Some(data) = json_text(&json, "data") else { return };
    let (shared, mut png, mut picture) = {
        let mut w = web.borrow_mut();
        (w.shared.clone(), std::mem::take(&mut w.data), std::mem::take(&mut w.picture))
    };
    let decoded = base64_decode(&data, &mut png).ok().and_then(|_| crate::png::decode(&png, &mut picture).ok());
    if let Some((width, height)) = decoded {
        let scroll = (json_number(&json, "scrollOffsetX").unwrap_or(0.0), json_number(&json, "scrollOffsetY").unwrap_or(0.0));
        let mut state = shared.lock();
        std::mem::swap(&mut state.frame, &mut picture);
        state.width = width as i32;
        state.height = height as i32;
        state.fresh = true;
        state.scroll = scroll;
        state.active_at = Instant::now();
        drop(state);
        shared.wake();
    }
    let mut w = web.borrow_mut();
    w.data = png;
    w.picture = picture;
}

fn navigate(web: &WebRef, source: Source) {
    let (controller, view) = {
        let w = web.borrow();
        (w.controller.clone(), w.web.clone())
    };
    let (Some(controller), Some(view)) = (controller, view) else {
        web.borrow_mut().pending = Some(source);
        return;
    };
    // Transparent where the page has no background (an iframe: the page around it shows through), else white.
    if let Some(c2) = controller.query(&IID_WVCONTROLLER2) {
        let color = Color { a: if source.transparent { 0 } else { 255 }, r: 255, g: 255, b: 255 };
        com!(c2.ptr(), WVCONTROLLER2_PUT_DEFAULT_BACKGROUND_COLOR, color => Color);
    }
    // scrolling="no" is the iframe's (the page around it): its page's viewport does not scroll.
    let script = web.borrow_mut().no_scrolling_script.take();
    match (source.no_scrolling, script) {
        (true, Some(id)) => web.borrow_mut().no_scrolling_script = Some(id),
        (false, Some(id)) => {
            let id = wide(&id);
            com!(view.ptr(), WV_REMOVE_SCRIPT_TO_EXECUTE_ON_DOCUMENT_CREATED, id.as_ptr() => *const u16);
        }
        (true, None) => {
            let w = web.clone();
            let done = handler(IID_WVADD_SCRIPT_TO_EXECUTE_ON_DOCUMENT_CREATED_COMPLETED_HANDLER, move |hr, id| {
                if hresult(hr) >= 0 {
                    w.borrow_mut().no_scrolling_script = Some(unsafe { from_wide(id as *const u16) });
                }
            });
            let script = wide(
                "(() => { const s = new CSSStyleSheet(); s.replaceSync('html { overflow: hidden !important; }'); \
                 document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; })();",
            );
            com!(view.ptr(), WV_ADD_SCRIPT_TO_EXECUTE_ON_DOCUMENT_CREATED, script.as_ptr() => *const u16, done.ptr() => *mut c_void);
        }
        (false, None) => {}
    }
    // Local pages from a virtual host mapped to the folder they may read, so their relative addresses work.
    let root = source.readable_root();
    if let Some(root) = &root {
        if let Some(v3) = view.query(&IID_WV_3) {
            let (host, folder) = (wide(HOST), wide(root));
            com!(v3.ptr(), WV_3_SET_VIRTUAL_HOST_NAME_TO_FOLDER_MAPPING, host.as_ptr() => *const u16, folder.as_ptr() => *const u16, 1 => i32);
        }
    }
    let hr = if let Some(html) = &source.html {
        let html = match (&root, &source.base_directory) {
            (Some(root), Some(base)) => format!("<base href=\"https://{HOST}/{}\">{html}", relative(root, base).unwrap_or_default()),
            _ => html.clone(),
        };
        let html = wide(&html);
        com!(view.ptr(), WV_NAVIGATE_TO_STRING, html.as_ptr() => *const u16)
    } else {
        let address = match (&source.file, &root, &source.url) {
            (Some(file), Some(root), _) => match relative(root, file) {
                Some(path) => format!("https://{HOST}/{path}"),
                None => format!("file:///{}", file.replace('\\', "/")),
            },
            (_, _, Some(url)) => url.clone(),
            _ => "about:blank".into(),
        };
        let address = wide(&address);
        com!(view.ptr(), WV_NAVIGATE, address.as_ptr() => *const u16)
    };
    if hr < 0 {
        fail(web, "the page did not load", hr);
    }
}

/// `path` under `root` as a URL path (each part escaped as encodeURIComponent does, a folder ending in '/'); None when
/// it is not under it.
fn relative(root: &str, path: &str) -> Option<String> {
    let absolute = |p: &str| std::path::absolute(p).ok().map(|p| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_string());
    let (root, full) = (absolute(root)?, absolute(path)?);
    let rest = if full.eq_ignore_ascii_case(&root) {
        ""
    } else if full.len() > root.len() && full[..root.len()].eq_ignore_ascii_case(&root) && full.as_bytes()[root.len()] == b'\\' {
        &full[root.len() + 1..]
    } else {
        return None;
    };
    let mut url = rest
        .split('\\')
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.bytes()
                .map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/");
    if !url.is_empty() && std::path::Path::new(&full).is_dir() {
        url.push('/');
    }
    Some(url)
}

fn suspend(web: &WebRef) {
    let (controller, view, shared) = {
        let w = web.borrow();
        (w.controller.clone(), w.web.clone(), w.shared.clone())
    };
    let (Some(controller), Some(v3)) = (controller, view.as_ref().and_then(|v| v.query(&IID_WV_3))) else {
        return shared.push(Event::Suspended(false));
    };
    // Low memory, hidden (WebView2 suspends only a hidden view), then suspended.
    if let Some(v19) = view.as_ref().and_then(|v| v.query(&IID_WV_19)) {
        com!(v19.ptr(), WV_19_PUT_MEMORY_USAGE_TARGET_LEVEL, 1 => i32);
    }
    com!(controller.ptr(), WVCONTROLLER_PUT_IS_VISIBLE, 0 => i32);
    let w = web.clone();
    let done = handler(IID_WVTRY_SUSPEND_COMPLETED_HANDLER, move |hr, ok| {
        let ok = hresult(hr) >= 0 && ok as u32 != 0;
        if ok {
            w.borrow_mut().suspended = true;
        } else {
            wake_up(&w, false);
        }
        let shared = w.borrow().shared.clone();
        shared.push(Event::Suspended(ok));
    });
    if com!(v3.ptr(), WV_3_TRY_SUSPEND, done.ptr() => *mut c_void) < 0 {
        wake_up(web, false);
        shared.push(Event::Suspended(false));
    }
}

fn resume(web: &WebRef) {
    wake_up(web, true);
}

fn wake_up(web: &WebRef, resume: bool) {
    let (controller, view) = {
        let w = web.borrow();
        (w.controller.clone(), w.web.clone())
    };
    if resume {
        if let Some(v3) = view.as_ref().and_then(|v| v.query(&IID_WV_3)) {
            com!(v3.ptr(), WV_3_RESUME);
        }
    }
    if let Some(v19) = view.as_ref().and_then(|v| v.query(&IID_WV_19)) {
        com!(v19.ptr(), WV_19_PUT_MEMORY_USAGE_TARGET_LEVEL, 0 => i32);
    }
    if let Some(controller) = controller {
        com!(controller.ptr(), WVCONTROLLER_PUT_IS_VISIBLE, 1 => i32);
    }
    {
        let mut w = web.borrow_mut();
        w.suspended = false;
        w.applied = None;
    }
    // The screencast again.
    apply_size(web);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_paths_become_the_virtual_hosts_addresses() {
        let root = std::env::temp_dir().join("lfwv relative test");
        std::fs::create_dir_all(root.join("sub dir")).unwrap();
        let root = root.to_string_lossy().into_owned();
        assert_eq!(relative(&root, &format!("{root}\\sub dir\\page é.html")).as_deref(), Some("sub%20dir/page%20%C3%A9.html"));
        assert_eq!(relative(&root, &format!("{root}\\sub dir")).as_deref(), Some("sub%20dir/"));
        assert_eq!(relative(&root.to_uppercase(), &format!("{root}\\a.html")).as_deref(), Some("a.html"));
        assert_eq!(relative(&root, "C:\\elsewhere\\a.html"), None);
    }
}
