//! WKWebView (macOS) off screen, with no crate: the Objective-C runtime called by hand (`objc_msgSend` cast to each
//! method's type, blocks laid out by hand, one delegate class made at run time), Core Graphics and libdispatch loaded
//! with `dlopen`. The web view is the content of a borderless window placed outside the screens; AppKit's views live on
//! the main thread, so every call goes there through the main dispatch queue (the host's loop, pumping AppKit's events,
//! runs it). Pictures are taken with `takeSnapshotWithConfiguration:` about 30 times a second while something moves
//! (twice a second at rest) and drawn into straight RGBA through Core Graphics. Input goes in as AppKit events.
//! WKWebView has no public suspension: a suspension is refused, and the life cycle unloads the view instead.
//!
//! NOT RUN: written on Windows and type-checked there (`cargo check --features check-backends`).

#![allow(clippy::missing_safety_doc, unused_unsafe)]
// Type-checked on other platforms too (check-backends), where nothing calls it.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use crate::text::json_string;
use crate::view::*;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::null_mut;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub(crate) type P = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CGPoint {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CGSize {
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}

pub(crate) fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect { origin: CGPoint { x, y }, size: CGSize { width: w, height: h } }
}

/// `objc_msgSend` as a function of the given type: `send!(m, Type, receiver, "selector:", arguments...)`.
macro_rules! send {
    ($m:expr, fn($($t:ty),*) -> $r:ty, $receiver:expr, $selector:expr $(, $arg:expr)*) => {{
        let f: unsafe extern "C" fn(P, P $(, $t)*) -> $r = unsafe { std::mem::transmute($m.msg_send) };
        unsafe { f($receiver, sel($m, $selector) $(, $arg)*) }
    }};
}

/// The runtime's and the frameworks' functions, loaded at the first view.
pub(crate) struct Mac {
    pub(crate) msg_send: P,
    /// (x86_64 only: null elsewhere.)
    msg_send_stret: P,
    get_class: unsafe extern "C" fn(*const c_char) -> P,
    register_name: unsafe extern "C" fn(*const c_char) -> P,
    allocate_class_pair: unsafe extern "C" fn(P, *const c_char, usize) -> P,
    register_class_pair: unsafe extern "C" fn(P),
    add_method: unsafe extern "C" fn(P, P, P, *const c_char) -> i8,
    add_ivar: unsafe extern "C" fn(P, *const c_char, usize, u8, *const c_char) -> i8,
    instance_variable: unsafe extern "C" fn(P, *const c_char) -> P,
    set_ivar: unsafe extern "C" fn(P, P, P),
    get_ivar: unsafe extern "C" fn(P, P) -> P,
    pool_push: unsafe extern "C" fn() -> P,
    pool_pop: unsafe extern "C" fn(P),
    malloc_block: P,
    main_queue: P,
    dispatch_async_f: unsafe extern "C" fn(P, P, unsafe extern "C" fn(P)),
    dispatch_after_f: unsafe extern "C" fn(u64, P, P, unsafe extern "C" fn(P)),
    dispatch_time: unsafe extern "C" fn(u64, i64) -> u64,
    image_width: unsafe extern "C" fn(P) -> usize,
    image_height: unsafe extern "C" fn(P) -> usize,
    color_space: unsafe extern "C" fn() -> P,
    color_space_release: unsafe extern "C" fn(P),
    bitmap_context: unsafe extern "C" fn(*mut u8, usize, usize, usize, usize, P, u32) -> P,
    draw_image: unsafe extern "C" fn(P, CGRect, P),
    context_release: unsafe extern "C" fn(P),
    scroll_event: unsafe extern "C" fn(P, u32, u32, i32, i32, i32) -> P,
    cf_release: unsafe extern "C" fn(P),
    delegate_class: P,
}

unsafe impl Send for Mac {}
unsafe impl Sync for Mac {}

impl Mac {
    /// A class of objects WebKit calls, made at run time: its methods (selector, function, type), and a pointer of ours in
    /// each object (`set_lily`, `lily`).
    pub(crate) fn new_delegate_class(&self, name: &CStr, methods: &[(&CStr, P, &CStr)]) -> P {
        // SAFETY: a new class of its own name, its functions of the types given.
        unsafe {
            let class = (self.allocate_class_pair)((self.get_class)(c"NSObject".as_ptr()), name.as_ptr(), 0);
            (self.add_ivar)(class, c"lily".as_ptr(), 8, 3, c"^v".as_ptr());
            for (selector, function, kind) in methods {
                (self.add_method)(class, (self.register_name)(selector.as_ptr()), *function, kind.as_ptr());
            }
            (self.register_class_pair)(class);
            class
        }
    }

    pub(crate) fn set_lily(&self, object: P, class: P, value: P) {
        // SAFETY: an object of a class of `new_delegate_class`.
        unsafe { (self.set_ivar)(object, (self.instance_variable)(class, c"lily".as_ptr()), value) };
    }

    pub(crate) fn lily(&self, object: P, class: P) -> P {
        // SAFETY: as `set_lily`.
        unsafe { (self.get_ivar)(object, (self.instance_variable)(class, c"lily".as_ptr())) }
    }
}

/// What the frameworks hand out until "later" is let go when this ends: a host whose loop drains no pool would otherwise
/// keep a closed view's store, and with it WebKit's network process.
pub(crate) struct Pool(Option<(&'static Mac, P)>);

impl Pool {
    pub(crate) fn new() -> Pool {
        // SAFETY: popped on the same thread, in order (a value of a scope).
        Pool(mac().ok().map(|m| (m, unsafe { (m.pool_push)() })))
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        if let Some((m, pool)) = self.0 {
            // SAFETY: as pushed.
            unsafe { (m.pool_pop)(pool) };
        }
    }
}

pub(crate) fn mac() -> Result<&'static Mac, String> {
    static MAC: OnceLock<Result<Mac, String>> = OnceLock::new();
    MAC.get_or_init(|| unsafe {
        use crate::dl::{open, symbol};
        let objc = open(&["/usr/lib/libobjc.A.dylib"])?;
        let system = open(&["/usr/lib/libSystem.B.dylib"])?;
        let graphics = open(&["/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics"])?;
        let foundation = open(&["/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation"])?;
        open(&["/System/Library/Frameworks/WebKit.framework/WebKit"]).map_err(|_| "WebKit.framework could not be loaded".to_string())?;
        open(&["/System/Library/Frameworks/AppKit.framework/AppKit"])?;
        macro_rules! f {
            ($lib:expr, $name:literal) => {
                std::mem::transmute::<P, _>(symbol($lib, $name)?)
            };
        }
        let mut mac = Mac {
            msg_send: symbol(objc, "objc_msgSend")?,
            msg_send_stret: symbol(objc, "objc_msgSend_stret").unwrap_or(null_mut()),
            get_class: f!(objc, "objc_getClass"),
            register_name: f!(objc, "sel_registerName"),
            allocate_class_pair: f!(objc, "objc_allocateClassPair"),
            register_class_pair: f!(objc, "objc_registerClassPair"),
            add_method: f!(objc, "class_addMethod"),
            add_ivar: f!(objc, "class_addIvar"),
            instance_variable: f!(objc, "class_getInstanceVariable"),
            set_ivar: f!(objc, "object_setIvar"),
            get_ivar: f!(objc, "object_getIvar"),
            pool_push: f!(objc, "objc_autoreleasePoolPush"),
            pool_pop: f!(objc, "objc_autoreleasePoolPop"),
            malloc_block: symbol(system, "_NSConcreteMallocBlock")?,
            main_queue: symbol(system, "_dispatch_main_q")?,
            dispatch_async_f: f!(system, "dispatch_async_f"),
            dispatch_after_f: f!(system, "dispatch_after_f"),
            dispatch_time: f!(system, "dispatch_time"),
            image_width: f!(graphics, "CGImageGetWidth"),
            image_height: f!(graphics, "CGImageGetHeight"),
            color_space: f!(graphics, "CGColorSpaceCreateDeviceRGB"),
            color_space_release: f!(graphics, "CGColorSpaceRelease"),
            bitmap_context: f!(graphics, "CGBitmapContextCreate"),
            draw_image: f!(graphics, "CGContextDrawImage"),
            context_release: f!(graphics, "CGContextRelease"),
            scroll_event: f!(graphics, "CGEventCreateScrollWheelEvent2"),
            cf_release: f!(foundation, "CFRelease"),
            delegate_class: null_mut(),
        };
        // The delegate: navigation finished (address, title, history) and the page's messages, one class for every view,
        // its instance pointing at its view's side through an ivar.
        let class = mac.new_delegate_class(c"LilyFrameWebViewDelegate", &[
            (c"webView:didFinishNavigation:", did_finish as P, c"v@:@@"),
            (c"webView:didFailNavigation:withError:", did_fail as P, c"v@:@@@"),
            // (A site that does not answer fails before its page starts.)
            (c"webView:didFailProvisionalNavigation:withError:", did_fail as P, c"v@:@@@"),
            (c"userContentController:didReceiveScriptMessage:", did_receive as P, c"v@:@@"),
        ]);
        mac.delegate_class = class;
        Ok(mac)
    })
    .as_ref()
    .map_err(|e| e.clone())
}

/// Why no WKWebView can start here, or None.
pub fn unavailable() -> Option<String> {
    mac().err()
}

// ---- Messages. ----

unsafe fn class(m: &Mac, name: &CStr) -> P {
    unsafe { (m.get_class)(name.as_ptr()) }
}

pub(crate) unsafe fn class_named(m: &Mac, name: &CStr) -> P {
    unsafe { class(m, name) }
}

impl Mac {
    /// Calls `f` with `context` on the main thread, in so many milliseconds.
    pub(crate) unsafe fn later(&self, milliseconds: i64, context: P, f: unsafe extern "C" fn(P)) {
        unsafe { (self.dispatch_after_f)((self.dispatch_time)(0, milliseconds * 1_000_000), self.main_queue, context, f) };
    }
}

/// Whether an object has a method (WebKit's process ids are not among the documented ones).
pub(crate) unsafe fn responds(m: &Mac, object: P, selector: &CStr) -> bool {
    !object.is_null() && send!(m, fn(P) -> i8, object, c"respondsToSelector:", unsafe { sel(m, selector) }) != 0
}

/// A method answering a rectangle (x86_64 returns one through memory: objc_msgSend_stret).
pub(crate) unsafe fn rect_of(m: &Mac, object: P, selector: &CStr) -> CGRect {
    let send = if cfg!(target_arch = "x86_64") { m.msg_send_stret } else { m.msg_send };
    unsafe {
        let f: unsafe extern "C" fn(P, P) -> CGRect = std::mem::transmute(send);
        f(object, sel(m, selector))
    }
}

pub(crate) unsafe fn sel(m: &Mac, name: &CStr) -> P {
    unsafe { (m.register_name)(name.as_ptr()) }
}

pub(crate) unsafe fn ns_string(m: &Mac, text: &str) -> P {
    let c = CString::new(text.replace('\0', " ")).unwrap();
    send!(m, fn(*const c_char) -> P, unsafe { class(m, c"NSString") }, c"stringWithUTF8String:", c.as_ptr())
}

pub(crate) unsafe fn string_of(m: &Mac, ns: P) -> String {
    if ns.is_null() {
        return String::new();
    }
    let utf8 = send!(m, fn() -> *const c_char, ns, c"UTF8String");
    if utf8.is_null() { String::new() } else { unsafe { CStr::from_ptr(utf8) }.to_string_lossy().into_owned() }
}

unsafe fn file_url(m: &Mac, path: &str, folder: bool) -> P {
    let path = unsafe { ns_string(m, path) };
    send!(m, fn(P, i8) -> P, unsafe { class(m, c"NSURL") }, c"fileURLWithPath:isDirectory:", path, folder as i8)
}

// ---- Blocks (Apple's block ABI): made on the heap as a copied one, so that WebKit's copies and releases count. ----

#[repr(C)]
struct BlockDescriptor {
    reserved: usize,
    size: usize,
}

static DESCRIPTOR: BlockDescriptor = BlockDescriptor { reserved: 0, size: std::mem::size_of::<Block>() };

#[repr(C)]
pub(crate) struct Block {
    isa: P,
    flags: i32,
    reserved: i32,
    pub(crate) invoke: P,
    descriptor: *const BlockDescriptor,
    /// Ours, after the block's own fields.
    pub(crate) context: P,
}

/// A block of ours, held once: who made it gives it to a method, then sends it `release` (what it was given to holds it
/// as long as it needs, past its call). Its invoke takes `context` back, once.
pub(crate) unsafe fn block(m: &Mac, invoke: P, context: P) -> *mut Block {
    unsafe extern "C" {
        fn malloc(size: usize) -> *mut c_void;
    }
    // (BLOCK_NEEDS_FREE, and one reference, counted by twos: the runtime frees it with `free`.)
    let made = unsafe { malloc(std::mem::size_of::<Block>()) } as *mut Block;
    assert!(!made.is_null(), "out of memory");
    unsafe { made.write(Block { isa: m.malloc_block, flags: 1 << 24 | 2, reserved: 0, invoke, descriptor: &DESCRIPTOR, context }) };
    made
}

// ---- The main thread. ----

type Job = Box<dyn FnOnce(&'static Mac) + Send>;

unsafe extern "C" fn run_job(context: P) {
    let job = unsafe { Box::from_raw(context as *mut Job) };
    if let Ok(m) = mac() {
        job(m);
    }
}

fn on_main(job: impl FnOnce(&'static Mac) + Send + 'static) {
    let Ok(m) = mac() else { return };
    let job: Box<Job> = Box::new(Box::new(job));
    unsafe { (m.dispatch_async_f)(m.main_queue, Box::into_raw(job) as P, run_job) };
}

/// The view's AppKit side, touched on the main thread only.
struct Side {
    shared: Arc<Shared>,
    window: P,
    view: P,
    delegate: P,
    size: (i32, i32),
    last_snapshot: Instant,
    snapshotting: bool,
    closed: bool,
}

#[derive(Clone, Copy)]
struct Handle(*mut Side);
unsafe impl Send for Handle {}

impl Handle {
    fn with(self, f: impl FnOnce(&'static Mac, &mut Side) + Send + 'static) {
        let handle = self;
        on_main(move |m| {
            let handle = handle;
            let side = unsafe { &mut *handle.0 };
            if !side.closed {
                f(m, side);
            }
        });
    }
}

pub struct WKWebView {
    side: Handle,
    shared: Arc<Shared>,
    size: Option<(i32, i32, f32)>,
}

impl WKWebView {
    pub fn start(shared: Arc<Shared>, _data_folder: Option<String>) -> Result<WKWebView, String> {
        mac()?;
        let side = Handle(Box::into_raw(Box::new(Side {
            shared: shared.clone(),
            window: null_mut(),
            view: null_mut(),
            delegate: null_mut(),
            size: (300, 150),
            last_snapshot: Instant::now(),
            snapshotting: false,
            closed: false,
        })));
        side.with(|m, s| unsafe { create(m, s) });
        Ok(WKWebView { side, shared, size: None })
    }
}

unsafe fn create(m: &'static Mac, s: &mut Side) {
    unsafe {
        let configuration = send!(m, fn() -> P, send!(m, fn() -> P, class(m, c"WKWebViewConfiguration"), c"alloc"), c"init");
        // The page's files may read the site's other files, as a browser's file pages do.
        let yes = send!(m, fn(i8) -> P, class(m, c"NSNumber"), c"numberWithBool:", 1);
        let preferences = send!(m, fn() -> P, configuration, c"preferences");
        send!(m, fn(P, P) -> P, preferences, c"setValue:forKey:", yes, ns_string(m, "allowFileAccessFromFileURLs"));
        // The page's messages: window.chrome.webview.postMessage, as WebView2 has it, through a handler named lily.
        s.delegate = send!(m, fn() -> P, send!(m, fn() -> P, m.delegate_class, c"alloc"), c"init");
        (m.set_ivar)(s.delegate, (m.instance_variable)(m.delegate_class, c"lily".as_ptr()), s as *mut Side as P);
        let controller = send!(m, fn() -> P, configuration, c"userContentController");
        send!(m, fn(P, P) -> P, controller, c"addScriptMessageHandler:name:", s.delegate, ns_string(m, "lily"));
        let bridge = "window.chrome = window.chrome || {}; window.chrome.webview = { postMessage: (v) => window.webkit.messageHandlers.lily.postMessage(JSON.stringify(v)), addEventListener: (t, f) => window.addEventListener('lily-' + t, f) };";
        add_script(m, controller, bridge);
        let alloc = send!(m, fn() -> P, class(m, c"WKWebView"), c"alloc");
        s.view = send!(m, fn(CGRect, P) -> P, alloc, c"initWithFrame:configuration:", rect(0.0, 0.0, s.size.0 as f64, s.size.1 as f64), configuration);
        send!(m, fn() -> P, configuration, c"release");
        send!(m, fn(P) -> P, s.view, c"setNavigationDelegate:", s.delegate);
        // Light, as a page is unless it asks otherwise.
        let aqua = send!(m, fn(P) -> P, class(m, c"NSAppearance"), c"appearanceNamed:", ns_string(m, "NSAppearanceNameAqua"));
        send!(m, fn(P) -> P, s.view, c"setAppearance:", aqua);
        // A borderless window outside the screens, never activated: the view paints, nobody sees it.
        let alloc = send!(m, fn() -> P, class(m, c"NSWindow"), c"alloc");
        s.window = send!(m, fn(CGRect, usize, usize, i8) -> P, alloc, c"initWithContentRect:styleMask:backing:defer:",
            rect(-20000.0, -20000.0, s.size.0 as f64, s.size.1 as f64), 0, 2, 0);
        send!(m, fn(i8) -> P, s.window, c"setReleasedWhenClosed:", 0);
        send!(m, fn(P) -> P, s.window, c"setContentView:", s.view);
        send!(m, fn(P) -> P, s.window, c"orderBack:", null_mut());
        schedule(m, s as *mut Side, 33);
    }
}

unsafe fn add_script(m: &Mac, controller: P, source: &str) {
    unsafe {
        let alloc = send!(m, fn() -> P, class(m, c"WKUserScript"), c"alloc");
        let script = send!(m, fn(P, isize, i8) -> P, alloc, c"initWithSource:injectionTime:forMainFrameOnly:", ns_string(m, source), 0, 1);
        send!(m, fn(P) -> P, controller, c"addUserScript:", script);
        send!(m, fn() -> P, script, c"release");
    }
}

unsafe fn side_of(m: &Mac, delegate: P) -> Option<&'static mut Side> {
    let side = unsafe { (m.get_ivar)(delegate, (m.instance_variable)(m.delegate_class, c"lily".as_ptr())) } as *mut Side;
    unsafe { side.as_mut() }.filter(|s| !s.closed)
}

unsafe extern "C" fn did_finish(this: P, _cmd: P, view: P, _navigation: P) {
    let Ok(m) = mac() else { return };
    let Some(s) = (unsafe { side_of(m, this) }) else { return };
    unsafe {
        let address = string_of(m, send!(m, fn() -> P, send!(m, fn() -> P, view, c"URL"), c"absoluteString"));
        s.shared.push(Event::Navigated { address, ok: true });
        s.shared.push(Event::Title(string_of(m, send!(m, fn() -> P, view, c"title"))));
        let back = send!(m, fn() -> i8, view, c"canGoBack") != 0;
        let forward = send!(m, fn() -> i8, view, c"canGoForward") != 0;
        s.shared.push(Event::History { back, forward });
    }
}

unsafe extern "C" fn did_fail(this: P, _cmd: P, view: P, _navigation: P, _error: P) {
    let Ok(m) = mac() else { return };
    let Some(s) = (unsafe { side_of(m, this) }) else { return };
    let address = unsafe { string_of(m, send!(m, fn() -> P, send!(m, fn() -> P, view, c"URL"), c"absoluteString")) };
    s.shared.push(Event::Navigated { address, ok: false });
}

unsafe extern "C" fn did_receive(this: P, _cmd: P, _controller: P, message: P) {
    let Ok(m) = mac() else { return };
    let Some(s) = (unsafe { side_of(m, this) }) else { return };
    // The page sent JSON.stringify(value): its body is the value's JSON.
    let body = unsafe { string_of(m, send!(m, fn() -> P, message, c"body")) };
    s.shared.push(Event::Message(body));
}

// ---- Pictures: a snapshot, then the next one scheduled (often while something moves, rarely at rest). ----

unsafe fn schedule(m: &Mac, side: *mut Side, milliseconds: u64) {
    unsafe {
        m.later(milliseconds as i64, side as P, snapshot);
    }
}

unsafe extern "C" fn snapshot(context: P) {
    let Ok(m) = mac() else { return };
    let side = context as *mut Side;
    let s = unsafe { &mut *side };
    if s.closed {
        if !s.snapshotting {
            // The view is gone and no snapshot is on its way: its side goes with it.
            drop(unsafe { Box::from_raw(side) });
        }
        return;
    }
    let active = s.shared.lock().active_at.elapsed() < Duration::from_millis(1500);
    let due = if active { Duration::from_millis(33) } else { Duration::from_millis(500) };
    if s.snapshotting || s.last_snapshot.elapsed() < due {
        unsafe { schedule(m, side, 33) };
        return;
    }
    s.snapshotting = true;
    s.last_snapshot = Instant::now();
    unsafe {
        let done = block(m, snapshot_done as P, side as P);
        send!(m, fn(P, P) -> P, s.view, c"takeSnapshotWithConfiguration:completionHandler:", null_mut(), done as P);
        send!(m, fn() -> (), done as P, c"release");
        schedule(m, side, 33);
    }
}

unsafe extern "C" fn snapshot_done(block: *mut Block, image: P, _error: P) {
    let s = unsafe { &mut *((*block).context as *mut Side) };
    s.snapshotting = false;
    let Ok(m) = mac() else { return };
    if s.closed || image.is_null() {
        return;
    }
    unsafe {
        let cg = send!(m, fn(P, P, P) -> P, image, c"CGImageForProposedRect:context:hints:", null_mut(), null_mut(), null_mut());
        if cg.is_null() {
            return;
        }
        let (width, height) = ((m.image_width)(cg), (m.image_height)(cg));
        let mut rgba = vec![0u8; width * height * 4];
        let space = (m.color_space)();
        // Premultiplied RGBA, 32-bit big-endian (bytes R, G, B, A); a bitmap context's first row in memory is its top.
        let context = (m.bitmap_context)(rgba.as_mut_ptr(), width, height, 8, width * 4, space, 1 | (4 << 12));
        (m.draw_image)(context, rect(0.0, 0.0, width as f64, height as f64), cg);
        (m.context_release)(context);
        (m.color_space_release)(space);
        for px in rgba.chunks_exact_mut(4) {
            let a = px[3] as u32;
            if a > 0 && a < 255 {
                for c in &mut px[..3] {
                    *c = ((*c as u32 * 255 / a).min(255)) as u8;
                }
            }
        }
        let mut state = s.shared.lock();
        if state.frame != rgba {
            state.frame = rgba;
            (state.width, state.height, state.fresh) = (width as i32, height as i32, true);
            drop(state);
            s.shared.wake();
        }
    }
}

/// A script's completion block: the view's side and the script's id.
struct Script {
    side: *mut Side,
    id: u64,
}

unsafe extern "C" fn script_done(block: *mut Block, result: P, error: P) {
    let script = unsafe { Box::from_raw((*block).context as *mut Script) };
    let s = unsafe { &mut *script.side };
    let Ok(m) = mac() else { return };
    if s.closed {
        return;
    }
    // The script ran wrapped in JSON.stringify: its result is a string holding the JSON.
    let json = unsafe { string_of(m, result) };
    let ok = error.is_null();
    s.shared.push(Event::Script { id: script.id, ok, json: if !ok || json.is_empty() { "null".into() } else { json } });
}

fn modifier_flags(modifiers: u32) -> usize {
    (if modifiers & SHIFT != 0 { 1 << 17 } else { 0 }) | (if modifiers & CTRL != 0 { 1 << 18 } else { 0 })
        | (if modifiers & ALT != 0 { 1 << 19 } else { 0 }) | (if modifiers & META != 0 { 1 << 20 } else { 0 })
}

/// macOS's virtual key codes (kVK_*) for the DOM's codes.
fn mac_key_code(code: &str) -> Option<u16> {
    Some(match code {
        "KeyA" => 0x00, "KeyS" => 0x01, "KeyD" => 0x02, "KeyF" => 0x03, "KeyH" => 0x04, "KeyG" => 0x05, "KeyZ" => 0x06,
        "KeyX" => 0x07, "KeyC" => 0x08, "KeyV" => 0x09, "KeyB" => 0x0B, "KeyQ" => 0x0C, "KeyW" => 0x0D, "KeyE" => 0x0E,
        "KeyR" => 0x0F, "KeyY" => 0x10, "KeyT" => 0x11, "Digit1" => 0x12, "Digit2" => 0x13, "Digit3" => 0x14,
        "Digit4" => 0x15, "Digit6" => 0x16, "Digit5" => 0x17, "Equal" => 0x18, "Digit9" => 0x19, "Digit7" => 0x1A,
        "Minus" => 0x1B, "Digit8" => 0x1C, "Digit0" => 0x1D, "BracketRight" => 0x1E, "KeyO" => 0x1F, "KeyU" => 0x20,
        "BracketLeft" => 0x21, "KeyI" => 0x22, "KeyP" => 0x23, "Enter" => 0x24, "KeyL" => 0x25, "KeyJ" => 0x26,
        "Quote" => 0x27, "KeyK" => 0x28, "Semicolon" => 0x29, "Backslash" => 0x2A, "Comma" => 0x2B, "Slash" => 0x2C,
        "KeyN" => 0x2D, "KeyM" => 0x2E, "Period" => 0x2F, "Tab" => 0x30, "Space" => 0x31, "Backquote" => 0x32,
        "Backspace" => 0x33, "Escape" => 0x35, "Delete" => 0x75, "Home" => 0x73, "End" => 0x77, "PageUp" => 0x74,
        "PageDown" => 0x79, "ArrowLeft" => 0x7B, "ArrowRight" => 0x7C, "ArrowDown" => 0x7D, "ArrowUp" => 0x7E,
        _ => return None,
    })
}

fn now_seconds() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

impl Drop for WKWebView {
    fn drop(&mut self) {
        // The window and the view go on the main thread; the side goes with the next snapshot turn.
        self.side.with(|m, s| unsafe {
            if !s.window.is_null() {
                send!(m, fn(P) -> P, s.window, c"orderOut:", null_mut());
                send!(m, fn() -> P, s.window, c"close");
                send!(m, fn() -> P, s.window, c"release");
            }
            if !s.view.is_null() {
                send!(m, fn() -> P, s.view, c"release");
            }
            s.window = null_mut();
            s.view = null_mut();
            s.closed = true;
        });
    }
}

impl Backend for WKWebView {
    fn load(&mut self, source: Source) {
        self.shared.touch();
        self.side.with(move |m, s| unsafe {
            // Transparent where the page has no background (an iframe), else white.
            let draws = send!(m, fn(i8) -> P, class(m, c"NSNumber"), c"numberWithBool:", (!source.transparent) as i8);
            send!(m, fn(P, P) -> P, s.view, c"setValue:forKey:", draws, ns_string(m, "drawsBackground"));
            if source.no_scrolling {
                let controller = send!(m, fn() -> P, send!(m, fn() -> P, s.view, c"configuration"), c"userContentController");
                add_script(m, controller,
                    "(() => { const s = new CSSStyleSheet(); s.replaceSync('html { overflow: hidden !important; }'); document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; })();");
            }
            if let Some(html) = &source.html {
                let base = source.base_directory.as_deref().map_or(null_mut(), |d| file_url(m, d, true));
                send!(m, fn(P, P) -> P, s.view, c"loadHTMLString:baseURL:", ns_string(m, html), base);
            } else if let Some(file) = &source.file {
                let root = source.readable_root().unwrap_or_else(|| file.clone());
                send!(m, fn(P, P) -> P, s.view, c"loadFileURL:allowingReadAccessToURL:", file_url(m, file, false), file_url(m, &root, true));
            } else if let Some(url) = &source.url {
                let address = send!(m, fn(P) -> P, class(m, c"NSURL"), c"URLWithString:", ns_string(m, url));
                let request = send!(m, fn(P) -> P, class(m, c"NSURLRequest"), c"requestWithURL:", address);
                send!(m, fn(P) -> P, s.view, c"loadRequest:", request);
            }
        });
    }

    fn resize(&mut self, width: i32, height: i32, scale: f32) {
        let size = (width.max(1), height.max(1), scale.max(1.0));
        if self.size == Some(size) {
            return;
        }
        self.size = Some(size);
        self.shared.touch();
        self.side.with(move |m, s| unsafe {
            s.size = (size.0, size.1);
            send!(m, fn(CGSize) -> (), s.window, c"setContentSize:", CGSize { width: size.0 as f64, height: size.1 as f64 });
            send!(m, fn(CGRect) -> (), s.view, c"setFrame:", rect(0.0, 0.0, size.0 as f64, size.1 as f64));
        });
    }

    fn pointer(&mut self, p: Pointer) {
        self.shared.touch();
        self.side.with(move |m, s| unsafe {
            if p.kind == PointerKind::Wheel {
                // A pixel wheel event (macOS 10.13's constructor, not the variadic one).
                let cg = (m.scroll_event)(null_mut(), 0, 2, -p.wheel_y as i32, -p.wheel_x as i32, 0);
                let event = send!(m, fn(P) -> P, class(m, c"NSEvent"), c"eventWithCGEvent:", cg);
                send!(m, fn(P) -> P, s.view, c"scrollWheel:", event);
                (m.cf_release)(cg);
                return;
            }
            let (kind, selector): (usize, &CStr) = match (p.kind, p.button) {
                (PointerKind::Down, 1) => (3, c"rightMouseDown:"),
                (PointerKind::Up, 1) => (4, c"rightMouseUp:"),
                (PointerKind::Down, 2) => (25, c"otherMouseDown:"),
                (PointerKind::Up, 2) => (26, c"otherMouseUp:"),
                (PointerKind::Down, _) => (1, c"mouseDown:"),
                (PointerKind::Up, _) => (2, c"mouseUp:"),
                _ => (5, c"mouseMoved:"),
            };
            // AppKit's window coordinates start at the bottom.
            let at = CGPoint { x: p.x as f64, y: s.size.1 as f64 - p.y as f64 };
            let window_number = send!(m, fn() -> isize, s.window, c"windowNumber");
            let event = send!(m, fn(usize, CGPoint, usize, f64, isize, P, isize, isize, f32) -> P, class(m, c"NSEvent"),
                c"mouseEventWithType:location:modifierFlags:timestamp:windowNumber:context:eventNumber:clickCount:pressure:",
                kind, at, modifier_flags(p.modifiers), now_seconds(), window_number, null_mut(), 0, p.clicks as isize,
                if p.kind == PointerKind::Down { 1.0 } else { 0.0 });
            send!(m, fn(P) -> P, s.view, selector, event);
        });
    }

    fn key(&mut self, down: bool, key: &str, code: &str, _windows_key_code: i32, modifiers: u32, repeat: bool) {
        self.shared.touch();
        let Some(key_code) = mac_key_code(code) else { return };
        let characters = match key {
            "Enter" => "\r".to_string(),
            "Tab" => "\t".to_string(),
            "Backspace" => "\u{7f}".to_string(),
            "Escape" => "\u{1b}".to_string(),
            k if k.chars().count() == 1 => k.to_string(),
            _ => String::new(),
        };
        self.side.with(move |m, s| unsafe {
            let text = ns_string(m, &characters);
            let window_number = send!(m, fn() -> isize, s.window, c"windowNumber");
            let event = send!(m, fn(usize, CGPoint, usize, f64, isize, P, P, P, i8, u16) -> P, class(m, c"NSEvent"),
                c"keyEventWithType:location:modifierFlags:timestamp:windowNumber:context:characters:charactersIgnoringModifiers:isARepeat:keyCode:",
                if down { 10 } else { 11 }, CGPoint { x: 0.0, y: 0.0 }, modifier_flags(modifiers), now_seconds(), window_number,
                null_mut(), text, text, repeat as i8, key_code);
            send!(m, fn(P) -> P, s.view, if down { c"keyDown:" } else { c"keyUp:" }, event);
        });
    }

    fn text(&mut self, text: &str) {
        // Typed text goes in where the page's focus is, as an input method puts it.
        let script = format!("document.execCommand('insertText', false, {})", json_string(text));
        self.execute(0, &script);
    }

    fn reload(&mut self) {
        self.side.with(|m, s| {
            send!(m, fn() -> P, s.view, c"reload");
        });
    }

    fn back(&mut self) {
        self.side.with(|m, s| {
            send!(m, fn() -> P, s.view, c"goBack");
        });
    }

    fn forward(&mut self) {
        self.side.with(|m, s| {
            send!(m, fn() -> P, s.view, c"goForward");
        });
    }

    fn execute(&mut self, id: u64, script: &str) {
        self.shared.touch();
        // Wrapped so that the result comes back as JSON whatever its type.
        let wrapped = format!("JSON.stringify(eval({}))", json_string(script));
        self.side.with(move |m, s| unsafe {
            let context = Box::into_raw(Box::new(Script { side: s as *mut Side, id })) as P;
            let done = block(m, script_done as P, context);
            send!(m, fn(P, P) -> P, s.view, c"evaluateJavaScript:completionHandler:", ns_string(m, &wrapped), done as P);
            send!(m, fn() -> (), done as P, c"release");
        });
    }

    fn post_message(&mut self, json: &str) {
        // The page's window.chrome.webview 'message' event, as WebView2 gives it.
        let script = format!("window.dispatchEvent(Object.assign(new Event('lily-message'), {{ data: {json} }}))");
        self.execute(0, &script);
    }

    fn suspend(&mut self) {
        // WKWebView has no public suspension: refused, and the life cycle unloads it after its delay.
        self.shared.push(Event::Suspended(false));
    }

    fn resume(&mut self) {}
}
