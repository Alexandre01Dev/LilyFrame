//! macOS's transport: NSURLSession (Foundation), with no crate: the Objective-C runtime called by hand (`objc_msgSend`
//! cast to each method's type, one delegate class made at run time, blocks laid out by hand), the libraries loaded with
//! `dlopen`, as the web view's WKWebView layer does (`native/lilyframe-webview/src/wkwebview.rs`). One ephemeral session
//! for the process: no cookies (none sent, none kept), no cache, the system's TLS validation (no authentication
//! challenge is answered here: the system's default handling stands) and proxy; redirections refused to the session
//! (its delegate answers nil) so that mod.rs follows them and checks each hop; bodies decompressed by the system (the
//! limits count what comes out). Events come on the session's own queue and go to the request's thread by a channel.
//!
//! NOT RUN: written on Windows and type-checked there (this file is compiled on every platform). macOS uses it only with
//! the `net-apple` feature, until it has run and been audited there (audit M5); without it macOS refuses the network
//! (none.rs). To try on a Mac: `cargo test --release --features net-apple` in native/lilyframe-jsbridge. Before it can be
//! the default: the connected address of each response (mod.rs's check of the local network needs it: a task's
//! metrics' remoteAddress) and the WinHTTP tests' NTLM and size cases.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]
#![allow(unused_unsafe)]

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr::null_mut;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use super::{policy, Body, BodyReader, Cancel, Head, Kind, Message, NetError, Policy, Request, Socket, Url};

type P = *mut c_void;

#[cfg(unix)]
mod dl {
    use super::P;
    use std::ffi::{c_char, c_int, CStr};
    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> P;
        fn dlsym(handle: P, name: *const c_char) -> P;
    }
    // RTLD_NOW | RTLD_GLOBAL (Darwin's values).
    const MODE: c_int = 0x2 | 0x8;
    pub unsafe fn open(path: &CStr) -> Result<P, String> {
        let h = unsafe { dlopen(path.as_ptr(), MODE) };
        if h.is_null() { Err(format!("{} could not be loaded", path.to_string_lossy())) } else { Ok(h) }
    }
    pub unsafe fn symbol(handle: P, name: &CStr) -> Result<P, String> {
        let s = unsafe { dlsym(handle, name.as_ptr()) };
        if s.is_null() { Err(format!("{} is missing", name.to_string_lossy())) } else { Ok(s) }
    }
}

#[cfg(not(unix))]
mod dl {
    use super::P;
    use std::ffi::CStr;
    pub unsafe fn open(_: &CStr) -> Result<P, String> {
        Err("no Objective-C runtime on this platform".into())
    }
    pub unsafe fn symbol(_: P, _: &CStr) -> Result<P, String> {
        Err("no Objective-C runtime on this platform".into())
    }
}

/// The runtime's functions, the delegate's class and the process's session.
struct Mac {
    msg_send: P,
    get_class: unsafe extern "C" fn(*const c_char) -> P,
    register_name: unsafe extern "C" fn(*const c_char) -> P,
    pool_push: unsafe extern "C" fn() -> P,
    pool_pop: unsafe extern "C" fn(P),
    stack_block: P,
    block_copy: unsafe extern "C" fn(P) -> P,
    block_release: unsafe extern "C" fn(P),
    data_create: unsafe extern "C" fn(*const c_void, usize, P, P) -> P,
    data_concat: unsafe extern "C" fn(P, P) -> P,
    dispatch_release: unsafe extern "C" fn(P),
    session: P,
}

unsafe impl Send for Mac {}
unsafe impl Sync for Mac {}

unsafe fn sel(m: &Mac, name: &CStr) -> P {
    unsafe { (m.register_name)(name.as_ptr()) }
}

unsafe fn class(m: &Mac, name: &CStr) -> P {
    unsafe { (m.get_class)(name.as_ptr()) }
}

/// `objc_msgSend` as a function of the given type: `send!(m, fn(args) -> ret, receiver, c"selector:", args...)`.
macro_rules! send {
    ($m:expr, fn($($t:ty),*) -> $r:ty, $receiver:expr, $selector:expr $(, $arg:expr)*) => {{
        let f: unsafe extern "C" fn(P, P $(, $t)*) -> $r = unsafe { std::mem::transmute($m.msg_send) };
        unsafe { f($receiver, sel($m, $selector) $(, $arg)*) }
    }};
}

/// An autorelease pool for the calls of a thread that is not the session's.
struct Pool<'a>(&'a Mac, P);

impl<'a> Pool<'a> {
    fn new(m: &'a Mac) -> Pool<'a> {
        Pool(m, unsafe { (m.pool_push)() })
    }
}

impl Drop for Pool<'_> {
    fn drop(&mut self) {
        unsafe { (self.0.pool_pop)(self.1) };
    }
}

unsafe fn ns_string(m: &Mac, text: &str) -> P {
    let c = CString::new(text.replace('\0', " ")).unwrap_or_default();
    send!(m, fn(*const c_char) -> P, unsafe { class(m, c"NSString") }, c"stringWithUTF8String:", c.as_ptr())
}

unsafe fn string_of(m: &Mac, ns: P) -> String {
    if ns.is_null() {
        return String::new();
    }
    let utf8 = send!(m, fn() -> *const c_char, ns, c"UTF8String");
    if utf8.is_null() { String::new() } else { unsafe { CStr::from_ptr(utf8) }.to_string_lossy().into_owned() }
}

unsafe fn ns_data(m: &Mac, bytes: &[u8]) -> P {
    send!(m, fn(*const c_void, usize) -> P, unsafe { class(m, c"NSData") }, c"dataWithBytes:length:", bytes.as_ptr().cast(), bytes.len())
}

unsafe fn bytes_of(m: &Mac, data: P) -> Vec<u8> {
    if data.is_null() {
        return Vec::new();
    }
    let n = send!(m, fn() -> usize, data, c"length");
    let p = send!(m, fn() -> *const u8, data, c"bytes");
    if p.is_null() || n == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(p, n) }.to_vec() }
}

// ---- Blocks (Apple's block ABI): stack literal copied onto the C heap with `_Block_copy` so CFNetwork can retain
// and `objc_release` it safely on its own dispatch queues, with `dispose` freeing `context` if never invoked. ----

#[repr(C)]
struct BlockDescriptor {
    reserved: usize,
    size: usize,
    copy: unsafe extern "C" fn(*mut Block, *const Block),
    dispose: unsafe extern "C" fn(*mut Block),
}

unsafe extern "C" fn block_copy_helper(_dst: *mut Block, _src: *const Block) {}

unsafe extern "C" fn block_dispose_helper(block: *mut Block) {
    let ptr = unsafe { (*block).context.swap(null_mut(), std::sync::atomic::Ordering::AcqRel) };
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr as *mut Sender<Done>) });
    }
}

static DESCRIPTOR: BlockDescriptor = BlockDescriptor {
    reserved: 0,
    size: std::mem::size_of::<Block>(),
    copy: block_copy_helper,
    dispose: block_dispose_helper,
};

const BLOCK_HAS_COPY_DISPOSE: i32 = 1 << 25;

#[repr(C)]
struct Block {
    isa: P,
    flags: i32,
    reserved: i32,
    invoke: P,
    descriptor: *const BlockDescriptor,
    context: std::sync::atomic::AtomicPtr<c_void>,
}

/// Allocates a refcounted heap block via `_Block_copy`; caller must pass to Objective-C and call `(m.block_release)`.
unsafe fn heap_block(m: &Mac, invoke: P, context: P) -> P {
    let stack = Block {
        isa: m.stack_block,
        flags: BLOCK_HAS_COPY_DISPOSE,
        reserved: 0,
        invoke,
        descriptor: &DESCRIPTOR,
        context: std::sync::atomic::AtomicPtr::new(context),
    };
    unsafe { (m.block_copy)((&stack as *const Block) as P) }
}

/// A request's body as the session takes it: a small one copied (`autoreleased`), a larger one a dispatch_data_t, which
/// is an NSData made of regions, each piece's bytes read where they are and its holder kept until the system lets the
/// region go; a piece said several times in a row is one region, joined with itself. Retained when the bool says so.
unsafe fn body_data(m: &Mac, body: &Body) -> (P, bool) {
    if body.len() <= 64 << 10 {
        return (unsafe { ns_data(m, &body.to_vec()) }, false);
    }
    unsafe extern "C" fn dispose(block: *mut Block) {
        let holder = unsafe { (*block).context.swap(null_mut(), std::sync::atomic::Ordering::AcqRel) };
        if !holder.is_null() {
            drop(unsafe { Box::from_raw(holder as *mut Arc<dyn super::body::Holder>) });
        }
    }
    unsafe extern "C" fn let_go(_: *mut Block) {}
    static HELD: BlockDescriptor = BlockDescriptor { reserved: 0, size: std::mem::size_of::<Block>(), copy: block_copy_helper, dispose };
    let (mut whole, mut last, mut last_piece): (P, P, (*const u8, usize)) = (null_mut(), null_mut(), (null_mut(), 0));
    for (bytes, holder) in body.pieces() {
        if last.is_null() || last_piece != (bytes.as_ptr(), bytes.len()) {
            let block = Block {
                isa: m.stack_block,
                flags: BLOCK_HAS_COPY_DISPOSE,
                reserved: 0,
                invoke: let_go as P,
                descriptor: &HELD,
                context: std::sync::atomic::AtomicPtr::new(Box::into_raw(Box::new(holder.clone())) as P),
            };
            unsafe {
                // (The data copies its destructor, which is on the heap already: one more hold of it.)
                let block = (m.block_copy)((&block as *const Block) as P);
                let region = (m.data_create)(bytes.as_ptr().cast(), bytes.len(), null_mut(), block);
                (m.block_release)(block);
                if !last.is_null() {
                    (m.dispatch_release)(last);
                }
                last = region;
            }
            last_piece = (bytes.as_ptr(), bytes.len());
        }
        unsafe {
            let joined = (m.data_concat)(if whole.is_null() { last } else { whole }, if whole.is_null() { empty_data(m) } else { last });
            if !whole.is_null() {
                (m.dispatch_release)(whole);
            }
            whole = joined;
        }
    }
    if !last.is_null() {
        unsafe { (m.dispatch_release)(last) };
    }
    (whole, true)
}

/// The empty dispatch_data_t, a constant of the system's (made of no bytes: nothing to let go).
unsafe fn empty_data(m: &Mac) -> P {
    unsafe { (m.data_create)(std::ptr::null(), 0, null_mut(), null_mut()) }
}

/// Calls a block the system gave (a completion handler) with one pointer-sized argument.
unsafe fn call_block(block: P, argument: usize) {
    if block.is_null() {
        return;
    }
    let invoke: unsafe extern "C" fn(P, usize) = unsafe { std::mem::transmute((*(block as *const Block)).invoke) };
    unsafe { invoke(block, argument) };
}

// ---- What the session's delegate hears, routed to each request's thread by its task's identifier. ----

enum Event {
    Head(Head),
    Data(Vec<u8>),
    Upload(u64, u64),
    /// The task ended: None, or its error (kind, message).
    Done(Option<(Kind, String)>),
    Open(String, Option<std::net::IpAddr>),
    Closed(u16, String),
}

fn routes() -> &'static Mutex<HashMap<usize, Sender<Event>>> {
    static ROUTES: OnceLock<Mutex<HashMap<usize, Sender<Event>>>> = OnceLock::new();
    ROUTES.get_or_init(Default::default)
}

fn route(m: &Mac, task: P, event: Event) {
    let id = send!(m, fn() -> usize, task, c"taskIdentifier");
    let sender = routes().lock().unwrap().get(&id).cloned();
    if let Some(s) = sender {
        let _ = s.send(event);
    }
}

fn error_of(m: &Mac, error: P) -> (Kind, String) {
    let code = send!(m, fn() -> isize, error, c"code");
    let kind = match code {
        -1001 => Kind::Timeout,
        -999 => Kind::Aborted,
        -1206..=-1200 => Kind::Tls,
        40 => Kind::TooBig,
        _ => Kind::Network,
    };
    let what = match code {
        -1001 => "timed out".to_string(),
        -999 => "the request was aborted".to_string(),
        -1003 => "the name does not resolve".to_string(),
        -1004 => "could not connect".to_string(),
        -1005 => "the connection was closed".to_string(),
        -1102 => "the URL's scheme is not a network one".to_string(),
        -1206..=-1200 => "TLS failed (the server's certificate is not trusted, or the handshake failed)".to_string(),
        _ => format!("network error ({})", unsafe { string_of(m, send!(m, fn() -> P, error, c"localizedDescription")) }),
    };
    (kind, format!("{what} (NSURLError {code})"))
}

/// NSURLSessionAuthChallengePerformDefaultHandling (1) for the server's trust (the system validates its certificate),
/// NSURLSessionAuthChallengeCancelAuthenticationChallenge (2) for anything else.
unsafe fn answer_challenge(challenge: P, handler: P) {
    let Ok(m) = mac() else { return };
    let space = send!(m, fn() -> P, challenge, c"protectionSpace");
    let method = unsafe { string_of(m, send!(m, fn() -> P, space, c"authenticationMethod")) };
    let disposition = if method == "NSURLAuthenticationMethodServerTrust" { 1usize } else { 2 };
    // The handler takes (disposition, credential): nil.
    let invoke: unsafe extern "C" fn(P, usize, P) = unsafe { std::mem::transmute((*(handler as *mut Block)).invoke) };
    unsafe { invoke(handler, disposition, null_mut()) };
}

unsafe extern "C" fn session_challenge(_this: P, _cmd: P, _session: P, challenge: P, handler: P) {
    unsafe { answer_challenge(challenge, handler) };
}

unsafe extern "C" fn task_challenge(_this: P, _cmd: P, _session: P, _task: P, challenge: P, handler: P) {
    unsafe { answer_challenge(challenge, handler) };
}

unsafe extern "C" fn will_redirect(_this: P, _cmd: P, _session: P, _task: P, _response: P, _request: P, handler: P) {
    // No: the 3xx comes back as the response, and mod.rs decides.
    unsafe { call_block(handler, 0) };
}

fn status_reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "",
    }
}

/// Queries the peer IP address of an active `NSURLSessionTask` from its live transaction metrics when available.
unsafe fn task_remote_ip(m: &Mac, task: P) -> Option<std::net::IpAddr> {
    if task.is_null() {
        return None;
    }
    let sel_metrics = unsafe { sel(m, c"_incompleteTaskMetrics") };
    if send!(m, fn(P) -> i8, task, c"respondsToSelector:", sel_metrics) == 0 {
        return None;
    }
    let metrics = send!(m, fn() -> P, task, c"_incompleteTaskMetrics");
    if metrics.is_null() {
        return None;
    }
    let txns = send!(m, fn() -> P, metrics, c"transactionMetrics");
    if txns.is_null() {
        return None;
    }
    let last = send!(m, fn() -> P, txns, c"lastObject");
    if last.is_null() {
        return None;
    }
    let sel_remote = unsafe { sel(m, c"remoteAddress") };
    if send!(m, fn(P) -> i8, last, c"respondsToSelector:", sel_remote) == 0 {
        return None;
    }
    let addr = unsafe { string_of(m, send!(m, fn() -> P, last, c"remoteAddress")) };
    addr.trim_matches(|c| c == '[' || c == ']').parse().ok()
}

unsafe extern "C" fn did_receive_response(_this: P, _cmd: P, _session: P, task: P, response: P, handler: P) {
    if let Ok(m) = mac() {
        let http_class = unsafe { class(m, c"NSHTTPURLResponse") };
        let is_http = !response.is_null() && send!(m, fn(P) -> i8, response, c"isKindOfClass:", http_class) != 0;
        if is_http {
            let status = send!(m, fn() -> isize, response, c"statusCode").clamp(0, 999) as u16;
            let fields = send!(m, fn() -> P, response, c"allHeaderFields");
            let keys = send!(m, fn() -> P, fields, c"allKeys");
            let count = send!(m, fn() -> usize, keys, c"count");
            let mut raw = String::from("HTTP/1.1 0\r\n");
            for i in 0..count {
                let key = send!(m, fn(usize) -> P, keys, c"objectAtIndex:", i);
                let value = send!(m, fn(P) -> P, fields, c"objectForKey:", key);
                raw.push_str(&format!("{}: {}\r\n", unsafe { string_of(m, key) }, unsafe { string_of(m, value) }));
            }
            let head = Head {
                status,
                status_text: status_reason(status).to_string(),
                headers: policy::parse_response_headers(&raw),
                remote: unsafe { task_remote_ip(m, task) },
            };
            route(m, task, Event::Head(head));
        }
    }
    // NSURLSessionResponseAllow.
    unsafe { call_block(handler, 1) };
}

unsafe extern "C" fn did_receive_data(_this: P, _cmd: P, _session: P, task: P, data: P) {
    if let Ok(m) = mac() {
        route(m, task, Event::Data(unsafe { bytes_of(m, data) }));
    }
}

unsafe extern "C" fn did_send_body(_this: P, _cmd: P, _session: P, task: P, _sent: i64, total_sent: i64, expected: i64) {
    if let Ok(m) = mac() {
        route(m, task, Event::Upload(total_sent.max(0) as u64, expected.max(0) as u64));
    }
}

unsafe extern "C" fn did_complete(_this: P, _cmd: P, _session: P, task: P, error: P) {
    if let Ok(m) = mac() {
        route(m, task, Event::Done((!error.is_null()).then(|| error_of(m, error))));
    }
}

unsafe extern "C" fn did_open(_this: P, _cmd: P, _session: P, task: P, protocol: P) {
    if let Ok(m) = mac() {
        route(m, task, Event::Open(unsafe { string_of(m, protocol) }, unsafe { task_remote_ip(m, task) }));
    }
}

unsafe extern "C" fn did_close(_this: P, _cmd: P, _session: P, task: P, code: isize, reason: P) {
    if let Ok(m) = mac() {
        let reason = String::from_utf8_lossy(&unsafe { bytes_of(m, reason) }).into_owned();
        route(m, task, Event::Closed(code.clamp(0, 65535) as u16, reason));
    }
}

fn mac() -> Result<&'static Mac, String> {
    static MAC: OnceLock<Result<Mac, String>> = OnceLock::new();
    MAC.get_or_init(|| unsafe {
        let objc = dl::open(c"/usr/lib/libobjc.A.dylib")?;
        let system = dl::open(c"/usr/lib/libSystem.B.dylib")?;
        dl::open(c"/System/Library/Frameworks/Foundation.framework/Foundation")?;
        macro_rules! f {
            ($lib:expr, $name:expr) => {
                std::mem::transmute::<P, _>(dl::symbol($lib, $name)?)
            };
        }
        let allocate_class_pair: unsafe extern "C" fn(P, *const c_char, usize) -> P = f!(objc, c"objc_allocateClassPair");
        let register_class_pair: unsafe extern "C" fn(P) = f!(objc, c"objc_registerClassPair");
        let add_method: unsafe extern "C" fn(P, P, P, *const c_char) -> i8 = f!(objc, c"class_addMethod");
        let mut m = Mac {
            msg_send: dl::symbol(objc, c"objc_msgSend")?,
            get_class: f!(objc, c"objc_getClass"),
            register_name: f!(objc, c"sel_registerName"),
            pool_push: f!(objc, c"objc_autoreleasePoolPush"),
            pool_pop: f!(objc, c"objc_autoreleasePoolPop"),
            stack_block: dl::symbol(system, c"_NSConcreteStackBlock")?,
            block_copy: f!(system, c"_Block_copy"),
            block_release: f!(system, c"_Block_release"),
            data_create: f!(system, c"dispatch_data_create"),
            data_concat: f!(system, c"dispatch_data_create_concat"),
            dispatch_release: f!(system, c"dispatch_release"),
            session: null_mut(),
        };
        let pool = (m.pool_push)();
        let delegate_class = allocate_class_pair(class(&m, c"NSObject"), c"LilyFrameNetDelegate".as_ptr(), 0);
        if delegate_class.is_null() {
            (m.pool_pop)(pool);
            return Err("the network's delegate class could not be made".to_string());
        }
        let methods: [(&CStr, P, &CStr); 9] = [
            // Authentication challenges (audit M5): the server's trust to the system's default handling, every other
            // one (NTLM, Kerberos, client certificates, a stored password) cancelled: the page's own headers only.
            (c"URLSession:didReceiveChallenge:completionHandler:", session_challenge as P, c"v@:@@@?"),
            (c"URLSession:task:didReceiveChallenge:completionHandler:", task_challenge as P, c"v@:@@@@?"),
            (c"URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:", will_redirect as P, c"v@:@@@@@?"),
            (c"URLSession:dataTask:didReceiveResponse:completionHandler:", did_receive_response as P, c"v@:@@@@?"),
            (c"URLSession:dataTask:didReceiveData:", did_receive_data as P, c"v@:@@@"),
            (c"URLSession:task:didSendBodyData:totalBytesSent:totalBytesExpectedToSend:", did_send_body as P, c"v@:@@qqq"),
            (c"URLSession:task:didCompleteWithError:", did_complete as P, c"v@:@@@"),
            (c"URLSession:webSocketTask:didOpenWithProtocol:", did_open as P, c"v@:@@@"),
            (c"URLSession:webSocketTask:didCloseWithCode:reason:", did_close as P, c"v@:@@q@"),
        ];
        for (name, imp, types) in methods {
            add_method(delegate_class, sel(&m, name), imp, types.as_ptr());
        }
        register_class_pair(delegate_class);
        let config = send!(&m, fn() -> P, class(&m, c"NSURLSessionConfiguration"), c"ephemeralSessionConfiguration");
        send!(&m, fn(i8) -> (), config, c"setHTTPShouldSetCookies:", 0);
        // NSHTTPCookieAcceptPolicyNever, no store, no cache.
        send!(&m, fn(usize) -> (), config, c"setHTTPCookieAcceptPolicy:", 1);
        send!(&m, fn(P) -> (), config, c"setHTTPCookieStorage:", null_mut());
        send!(&m, fn(P) -> (), config, c"setURLCache:", null_mut());
        // No stored credentials; TLS 1.2 at least (tls_protocol_version_TLSv12).
        send!(&m, fn(P) -> (), config, c"setURLCredentialStorage:", null_mut());
        send!(&m, fn(u16) -> (), config, c"setTLSMinimumSupportedProtocolVersion:", 0x0303);
        send!(&m, fn(usize) -> (), config, c"setRequestCachePolicy:", 1);
        let delegate = send!(&m, fn() -> P, send!(&m, fn() -> P, delegate_class, c"alloc"), c"init");
        let session = send!(&m, fn(P, P, P) -> P, class(&m, c"NSURLSession"), c"sessionWithConfiguration:delegate:delegateQueue:", config, delegate, null_mut());
        if session.is_null() {
            (m.pool_pop)(pool);
            return Err("NSURLSession could not start".to_string());
        }
        // Kept for the process (the session retains its delegate).
        m.session = send!(&m, fn() -> P, session, c"retain");
        (m.pool_pop)(pool);
        Ok(m)
    })
    .as_ref()
    .map_err(|e| e.clone())
}

fn unavailable(origin: &str, why: &str) -> NetError {
    NetError::new(Kind::Network, format!("NetworkError: {origin}: the system's network could not start ({why})"))
}

fn net_error(origin: &str, (kind, what): (Kind, String)) -> NetError {
    let name = if kind == Kind::Aborted { "AbortError" } else { "NetworkError" };
    NetError::new(kind, format!("{name}: {origin}: {what}"))
}

/// An Objective-C pointer retained on creation and released on drop, safe to move into a detached cancel closure.
struct RetainedTask(usize);

impl Drop for RetainedTask {
    fn drop(&mut self) {
        if let Ok(m) = mac() {
            let _pool = Pool::new(m);
            send!(m, fn() -> (), self.0 as P, c"release");
        }
    }
}

/// A task of the session, its route kept while it lives.
struct Task {
    task: usize,
    id: usize,
    cancel: Arc<Cancel>,
}

impl Task {
    /// Starts `task` (retained here), its events to `tx`, cancellable from now on.
    fn start(m: &Mac, task: P, tx: Sender<Event>, cancel: &Arc<Cancel>, origin: &str) -> Result<Task, NetError> {
        if task.is_null() {
            return Err(unavailable(origin, "no task"));
        }
        let task = send!(m, fn() -> P, task, c"retain");
        let id = send!(m, fn() -> usize, task, c"taskIdentifier");
        routes().lock().unwrap().insert(id, tx);
        let raw = task as usize;
        let t = Task { task: raw, id, cancel: cancel.clone() };
        // NSURLSessionTask's cancel is thread-safe; the closer holds its own retain so a detached `lfjs-net-close`
        // thread cannot race with `Task::drop` releasing the task.
        let closer_ref = RetainedTask(send!(m, fn() -> P, task, c"retain") as usize);
        if !cancel.set_closer(Box::new(move || {
            let held = closer_ref;
            if let Ok(m) = mac() {
                let _pool = Pool::new(m);
                send!(m, fn() -> (), held.0 as P, c"cancel");
            }
        })) {
            return Err(NetError::new(Kind::Aborted, format!("AbortError: {origin}: the request was aborted")));
        }
        send!(m, fn() -> (), task, c"resume");
        Ok(t)
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        routes().lock().unwrap().remove(&self.id);
        if let Ok(m) = mac() {
            let _pool = Pool::new(m);
            if let Some(close) = self.cancel.take_closer() {
                close();
            }
            send!(m, fn() -> (), self.task as P, c"release");
        }
    }
}

struct AppleBody {
    rx: Receiver<Event>,
    pending: Vec<u8>,
    at: usize,
    done: bool,
    origin: String,
    _task: Task,
}

impl BodyReader for AppleBody {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, NetError> {
        while self.at >= self.pending.len() {
            if self.done {
                return Ok(0);
            }
            match self.rx.recv() {
                Ok(Event::Data(bytes)) => {
                    self.pending = bytes;
                    self.at = 0;
                }
                Ok(Event::Done(None)) => self.done = true,
                Ok(Event::Done(Some(e))) => return Err(net_error(&self.origin, e)),
                Ok(_) => {}
                Err(_) => return Err(net_error(&self.origin, (Kind::Network, "the connection was closed".into()))),
            }
        }
        let n = (self.pending.len() - self.at).min(buf.len());
        buf[..n].copy_from_slice(&self.pending[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// (`connected` is not called: NSURLSession does not say where it connected before the response; see the module's
/// documentation, a condition before `net-apple` can be the default.)
fn target_href(url: &Url) -> String {
    #[cfg(test)]
    if let Some(ip) = super::test_hooks::connect_to(&url.host.text()) {
        let host = match ip {
            std::net::IpAddr::V4(v4) => v4.to_string(),
            std::net::IpAddr::V6(v6) => format!("[{v6}]"),
        };
        return format!("{}://{host}:{}{}", url.scheme, url.port, url.path);
    }
    url.href()
}

pub fn send(
    req: &Request,
    cancel: &Arc<Cancel>,
    progress: &mut dyn FnMut(u64, u64),
    _connected: &dyn Fn(Option<std::net::IpAddr>) -> Result<(), NetError>,
) -> Result<(Head, Box<dyn BodyReader>), NetError> {
    let origin = req.url.origin();
    let m = mac().map_err(|e| unavailable(&origin, &e))?;
    let (tx, rx) = channel();
    let task = {
        let _pool = Pool::new(m);
        let href = target_href(&req.url);
        let url = send!(m, fn(P) -> P, unsafe { class(m, c"NSURL") }, c"URLWithString:", unsafe { ns_string(m, &href) });
        if url.is_null() {
            return Err(NetError::new(Kind::Network, format!("TypeError: {origin}: the system does not read this URL")));
        }
        // NSURLRequestReloadIgnoringLocalCacheData; floor at 2 s so CFNetwork's sub-second timer quirk does not
        // pre-empt `didReceiveResponse:` while `cancel` (exact to 50 ms, as on WinHTTP) enforces smaller budgets.
        let idle = (req.idle_timeout_ms.max(2000) as f64) / 1000.0;
        let request = send!(m, fn(P, usize, f64) -> P, unsafe { class(m, c"NSMutableURLRequest") }, c"requestWithURL:cachePolicy:timeoutInterval:", url, 1, idle);
        send!(m, fn(P) -> (), request, c"setHTTPMethod:", unsafe { ns_string(m, &req.method) });
        send!(m, fn(i8) -> (), request, c"setHTTPShouldHandleCookies:", 0);
        for (k, v) in &req.headers {
            send!(m, fn(P, P) -> (), request, c"addValue:forHTTPHeaderField:", unsafe { ns_string(m, v) }, unsafe { ns_string(m, k) });
        }
        if !req.body.is_empty() {
            let (data, retained) = unsafe { body_data(m, &req.body) };
            send!(m, fn(P) -> (), request, c"setHTTPBody:", data);
            if retained {
                unsafe { (m.dispatch_release)(data) };
            }
        }
        let task = send!(m, fn(P) -> P, m.session, c"dataTaskWithRequest:", request);
        cancel.arm(req.connect_timeout_ms.saturating_add(req.idle_timeout_ms));
        Task::start(m, task, tx, cancel, &origin)?
    };
    loop {
        match rx.recv() {
            Ok(Event::Upload(loaded, total)) => {
                cancel.arm(req.idle_timeout_ms.saturating_add(req.connect_timeout_ms));
                progress(loaded, total);
            }
            Ok(Event::Head(head)) => {
                if !(100..=599).contains(&head.status) {
                    return Err(NetError::new(Kind::Network, format!("NetworkError: {origin}: the server's status is out of range")));
                }
                return Ok((head, Box::new(AppleBody { rx, pending: Vec::new(), at: 0, done: false, origin, _task: task })));
            }
            Ok(Event::Done(Some(e))) => return Err(net_error(&origin, e)),
            Ok(Event::Done(None)) => return Err(NetError::new(Kind::Network, format!("NetworkError: {origin}: no response"))),
            Ok(_) => {}
            Err(_) => return Err(net_error(&origin, (Kind::Network, "the connection was closed".into()))),
        }
    }
}

// ---- WebSocket: NSURLSessionWebSocketTask (macOS 10.15). ----

struct AppleSocket {
    task: Task,
    events: Mutex<Receiver<Event>>,
    origin: String,
}

unsafe impl Send for AppleSocket {}
unsafe impl Sync for AppleSocket {}

/// What a completion block hands its waiting thread.
enum Done {
    Sent(Option<(Kind, String)>),
    Received(Result<Message, (Kind, String)>),
}

unsafe extern "C" fn sent_done(block: *mut Block, error: P) {
    let ptr = unsafe { (*block).context.swap(null_mut(), std::sync::atomic::Ordering::AcqRel) };
    if ptr.is_null() {
        return;
    }
    let tx = unsafe { Box::from_raw(ptr as *mut Sender<Done>) };
    let error = mac().ok().filter(|_| !error.is_null()).map(|m| error_of(m, error));
    let _ = tx.send(Done::Sent(error));
}

unsafe extern "C" fn received_done(block: *mut Block, message: P, error: P) {
    let ptr = unsafe { (*block).context.swap(null_mut(), std::sync::atomic::Ordering::AcqRel) };
    if ptr.is_null() {
        return;
    }
    let tx = unsafe { Box::from_raw(ptr as *mut Sender<Done>) };
    let Ok(m) = mac() else { return };
    let result = if !error.is_null() || message.is_null() {
        Err(if error.is_null() { (Kind::Network, "no message".into()) } else { error_of(m, error) })
    } else if send!(m, fn() -> isize, message, c"type") == 1 {
        Ok(Message::Text(unsafe { string_of(m, send!(m, fn() -> P, message, c"string")) }))
    } else {
        Ok(Message::Binary(unsafe { bytes_of(m, send!(m, fn() -> P, message, c"data")) }))
    };
    let _ = tx.send(Done::Received(result));
}

impl AppleSocket {
    /// The server's close, when the delegate heard it (a receive that failed because the socket closed).
    fn closed(&self) -> Option<(u16, String)> {
        let events = self.events.lock().unwrap();
        let deadline = std::time::Instant::now() + Duration::from_millis(500);
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match events.recv_timeout(left) {
                Ok(Event::Closed(code, reason)) => return Some((code, reason)),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }
}

impl Socket for AppleSocket {
    fn send(&self, binary: bool, data: &[u8]) -> Result<(), NetError> {
        let m = mac().map_err(|e| unavailable(&self.origin, &e))?;
        let (tx, rx) = channel::<Done>();
        {
            let _pool = Pool::new(m);
            let message_class = unsafe { class(m, c"NSURLSessionWebSocketMessage") };
            let alloc = send!(m, fn() -> P, message_class, c"alloc");
            let message = if binary {
                send!(m, fn(P) -> P, alloc, c"initWithData:", unsafe { ns_data(m, data) })
            } else {
                send!(m, fn(P) -> P, alloc, c"initWithString:", unsafe { ns_string(m, &String::from_utf8_lossy(data)) })
            };
            let context = Box::into_raw(Box::new(tx)) as P;
            let done = unsafe { heap_block(m, sent_done as P, context) };
            send!(m, fn(P, P) -> (), self.task.task as P, c"sendMessage:completionHandler:", message, done);
            unsafe { (m.block_release)(done) };
            send!(m, fn() -> (), message, c"release");
        }
        match rx.recv() {
            Ok(Done::Sent(None)) => Ok(()),
            Ok(Done::Sent(Some(e))) => Err(net_error(&self.origin, e)),
            _ => Err(net_error(&self.origin, (Kind::Network, "the connection was closed".into()))),
        }
    }

    fn receive(&self, _limit: u64, _more: &mut dyn FnMut(usize) -> bool) -> Result<Message, NetError> {
        let m = mac().map_err(|e| unavailable(&self.origin, &e))?;
        let (tx, rx) = channel::<Done>();
        {
            let _pool = Pool::new(m);
            let context = Box::into_raw(Box::new(tx)) as P;
            let done = unsafe { heap_block(m, received_done as P, context) };
            send!(m, fn(P) -> (), self.task.task as P, c"receiveMessageWithCompletionHandler:", done);
            unsafe { (m.block_release)(done) };
        }
        match rx.recv() {
            Ok(Done::Received(Ok(message))) => Ok(message),
            Ok(Done::Received(Err(e))) => match self.closed() {
                // A receive ends with an error when the socket closes: the server's close, if it sent one.
                Some((code, reason)) => Ok(Message::Close(code, reason)),
                None if e.0 == Kind::TooBig => {
                    Err(NetError::new(Kind::TooBig, format!("NetworkError: {}: a message larger than the 'net' capability allows", self.origin)))
                }
                None => Err(net_error(&self.origin, e)),
            },
            _ => Err(net_error(&self.origin, (Kind::Network, "the connection was closed".into()))),
        }
    }

    fn shutdown(&self, code: u16, reason: &str) -> Result<(), NetError> {
        let m = mac().map_err(|e| unavailable(&self.origin, &e))?;
        let _pool = Pool::new(m);
        let reason = &reason.as_bytes()[..reason.len().min(123)];
        send!(m, fn(isize, P) -> (), self.task.task as P, c"cancelWithCloseCode:reason:", code as isize, unsafe { ns_data(m, reason) });
        Ok(())
    }

    fn aborted(&self) -> bool {
        self.task.cancel.is_cancelled()
    }

    fn abort(&self) {
        if let Ok(m) = mac() {
            let _pool = Pool::new(m);
            send!(m, fn() -> (), self.task.task as P, c"cancel");
        }
    }
}

pub fn connect_socket(
    url: &Url,
    protocols: &[String],
    page_origin: Option<&str>,
    more: &[(String, String)],
    policy: &Policy,
    cancel: &Arc<Cancel>,
    connected: &dyn Fn(Option<std::net::IpAddr>) -> Result<(), NetError>,
) -> Result<(Arc<dyn Socket>, String, Option<std::net::IpAddr>), NetError> {
    let origin = url.origin();
    let m = mac().map_err(|e| unavailable(&origin, &e))?;
    let (tx, rx) = channel();
    let task = {
        let _pool = Pool::new(m);
        let href = target_href(url);
        let nsurl = send!(m, fn(P) -> P, unsafe { class(m, c"NSURL") }, c"URLWithString:", unsafe { ns_string(m, &href) });
        if nsurl.is_null() {
            return Err(NetError::new(Kind::Network, format!("SyntaxError: {origin}: the system does not read this URL")));
        }
        // A request and not `webSocketTaskWithURL:protocols:`, which takes no header: servers check the page's Origin.
        let request = send!(m, fn(P) -> P, unsafe { class(m, c"NSMutableURLRequest") }, c"requestWithURL:", nsurl);
        let protocols = protocols.join(", ");
        let more = more.iter().map(|(name, value)| (&**name, Some(&**value)));
        for (name, value) in more.chain([("Origin", page_origin), ("Sec-WebSocket-Protocol", (!protocols.is_empty()).then_some(&*protocols))]) {
            if let Some(value) = value {
                send!(m, fn(P, P) -> (), request, c"setValue:forHTTPHeaderField:", unsafe { ns_string(m, value) }, unsafe { ns_string(m, name) });
            }
        }
        let task = send!(m, fn(P) -> P, m.session, c"webSocketTaskWithRequest:", request);
        if !task.is_null() {
            send!(m, fn(isize) -> (), task, c"setMaximumMessageSize:", policy.max_message_bytes.min(isize::MAX as u64) as isize);
        }
        Task::start(m, task, tx, cancel, &origin)?
    };
    loop {
        match rx.recv() {
            Ok(Event::Open(protocol, remote)) => {
                connected(remote)?;
                return Ok((Arc::new(AppleSocket { task, events: Mutex::new(rx), origin }), protocol, remote));
            }
            Ok(Event::Done(e)) => return Err(net_error(&origin, e.unwrap_or((Kind::Network, "the server did not take the WebSocket".into())))),
            Ok(Event::Closed(..)) => return Err(net_error(&origin, (Kind::Network, "the server did not take the WebSocket".into()))),
            Ok(_) => {}
            Err(_) => return Err(net_error(&origin, (Kind::Network, "the connection was closed".into()))),
        }
    }
}
