//! One request of a page of the web, by the system's own network (NSURLSession): its certificates, its proxies. No redirect
//! is followed, no cookie, password or answer is kept by the system: `answer` decides all of that, one hop at a time.
//!
//! What an address reaches is checked three times: by its form, by every address its name has, and by the address the system
//! says it reached. The last one comes with the answer: the request was made then, but its answer goes nowhere.

use std::collections::HashMap;
use std::ffi::{CString, c_char, c_void};
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use crate::surface::Drain;

// The bridge's own, shared: CORS for what carries no cookies. (rustfmt would write over it.)
#[rustfmt::skip]
#[path = "../../../lilyframe-jsbridge/src/net/cors.rs"]
#[allow(dead_code)]
pub mod cors;
// The bridge's own too: which address a word of a Content-Security-Policy stands for.
#[rustfmt::skip]
#[path = "../../../lilyframe-jsbridge/src/net/source.rs"]
pub mod source;
pub use super::url;
pub use super::url::{Host, Url};

/// The longest address asked for.
pub const LONGEST_ADDRESS: usize = 32 << 10;
const MOST_HEADERS: usize = 256 << 10;
/// (Smaller in the tests: their server sends 32 MB at most.)
const MOST_BODY: usize = if cfg!(test) { 16 << 20 } else { 64 << 20 };
/// Of all the answers a view holds at once.
const MOST_BODIES: usize = 256 << 20;
/// A server that says nothing for so long is given up (froglight stops waiting for us at 30 s).
const SILENCE: Duration = Duration::from_secs(25);

/// How long an answer's head may take before `held_up` looks why; and how long that look lasts.
const LATE: Duration = Duration::from_secs(2);

/// An answer's head, its names in small letters: cors.rs reads this one.
#[derive(Debug, Clone, PartialEq)]
pub struct Head {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    /// The address reached; None behind a proxy.
    pub remote: Option<IpAddr>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// How near an address may be. A page of the web must not reach the machine it is shown on, nor the network around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
    Web,
    /// Besides, this machine: a page of this machine asks for another program of it.
    Loopback,
    /// The application opened this very origin.
    Any,
}

pub struct Ask {
    pub url: Url,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Arc<Vec<u8>>,
    pub reach: Reach,
    pub room: Arc<Room>,
}

pub struct Got {
    pub head: Head,
    /// Set-Cookie's lines, each by itself; the head has none.
    pub cookies: Vec<String>,
    pub body: Body,
}

/// The bytes a view's answers may hold together.
#[derive(Default)]
pub struct Room(AtomicUsize);

impl Room {
    fn take(&self, bytes: usize) -> bool {
        let there = self.0.fetch_add(bytes, Ordering::Relaxed);
        let fits = there.saturating_add(bytes) <= MOST_BODIES;
        if !fits {
            self.0.fetch_sub(bytes, Ordering::Relaxed);
        }
        fits
    }

    #[cfg(test)]
    pub fn taken(&self) -> usize {
        self.0.load(Ordering::Relaxed)
    }
}

/// An answer's bytes, counted in their view's room for as long as they are held.
#[derive(Default)]
pub struct Body {
    bytes: Vec<u8>,
    counted: usize,
    room: Arc<Room>,
}

impl Body {
    fn new(room: Arc<Room>) -> Body {
        Body { bytes: Vec::new(), counted: 0, room }
    }

    fn add(&mut self, count: usize, put: impl FnOnce(&mut Vec<u8>)) -> Result<(), String> {
        if self.bytes.len().saturating_add(count) > MOST_BODY {
            return Err(format!("the answer is over {} MB", MOST_BODY >> 20));
        }
        if !self.room.take(count) {
            return Err(format!("the page's answers are over {} MB at once", MOST_BODIES >> 20));
        }
        self.counted += count;
        put(&mut self.bytes);
        Ok(())
    }
}

impl std::ops::Deref for Body {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.bytes
    }
}

impl Drop for Body {
    fn drop(&mut self) {
        self.room.0.fetch_sub(self.counted, Ordering::Relaxed);
    }
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether an address of the machine or the local network is meant, by its form. (In the tests, servers of this machine
/// play the web: their ports are named in `tests::PUBLIC`.)
pub fn is_near(url: &Url) -> bool {
    url.is_local() && !plays_the_web(url.port)
}

/// Whether an answer came from the machine or the local network.
pub fn is_near_here(url: &Url, remote: Option<IpAddr>) -> bool {
    is_near(url) || remote.is_some_and(|ip| url::is_local_ip(ip) && !plays_the_web(url.port))
}

/// Whether an address is of this very machine, by its form. (In the tests, some servers of it play one that is not: `FAR`.)
pub fn is_loopback(url: &Url) -> bool {
    #[cfg(test)]
    if lock(&FAR).contains(&url.port) {
        return false;
    }
    match &url.host {
        Host::Domain(name) => name == "localhost" || name.ends_with(".localhost"),
        host => host.ip().is_some_and(loops_back),
    }
}

fn loops_back(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => a.is_loopback(),
        IpAddr::V6(a) => a.is_loopback() || a.to_ipv4_mapped().is_some_and(|a| a.is_loopback()),
    }
}

#[cfg(not(test))]
fn plays_the_web(_: u16) -> bool {
    false
}
#[cfg(test)]
pub static PUBLIC: Mutex<Vec<u16>> = Mutex::new(Vec::new());
#[cfg(test)]
pub static FAR: Mutex<Vec<u16>> = Mutex::new(Vec::new());
#[cfg(test)]
fn plays_the_web(port: u16) -> bool {
    lock(&PUBLIC).contains(&port)
}

fn may_reach(reach: Reach, ip: IpAddr, port: u16) -> bool {
    match reach {
        Reach::Any => true,
        Reach::Loopback => loops_back(ip) || !url::is_local_ip(ip) || plays_the_web(port),
        Reach::Web => !url::is_local_ip(ip) || plays_the_web(port),
    }
}

fn too_near(url: &Url) -> String {
    format!("{}: a page of the web may not reach this machine or the local network", url.origin())
}

/// Before anything is sent: the address by its form, then every address its name has. Whether the name was resolved here (a
/// proxy may know names this machine does not).
fn check_place(ask: &Ask) -> Result<bool, String> {
    let url = &ask.url;
    if ask.reach == Reach::Any {
        return Ok(true);
    }
    if is_near(url) && !(ask.reach == Reach::Loopback && is_loopback(url)) {
        return Err(too_near(url));
    }
    let Host::Domain(name) = &url.host else { return Ok(true) };
    let Ok(found) = (name.as_str(), url.port).to_socket_addrs() else { return Ok(false) };
    let mut some = false;
    for address in found {
        if !may_reach(ask.reach, address.ip(), url.port) {
            return Err(too_near(url));
        }
        some = true;
    }
    Ok(some)
}

/// One request, no redirect followed, waited for on the caller's thread. `given_up`: looked at each 50 ms.
pub fn ask(ask: &Ask, given_up: &AtomicBool) -> Result<Got, String> {
    let known = check_place(ask)?;
    if given_up.load(Ordering::Relaxed) {
        return Err(GIVEN_UP.into());
    }
    let session = session()?;
    let flow = Arc::new(Flow {
        state: Mutex::new(Flowing { body: Body::new(ask.room.clone()), ..Flowing::default() }),
        moved: Condvar::new(),
    });
    let _task = Task::start(session, ask, &flow)?;
    let mut state = lock(&flow.state);
    let (mut moves, mut since, mut looked) = (state.moves, Instant::now(), Instant::now());
    while state.end.is_none() {
        state = flow.moved.wait_timeout(state, Duration::from_millis(50)).unwrap_or_else(PoisonError::into_inner).0;
        if given_up.load(Ordering::Relaxed) {
            return Err(GIVEN_UP.into());
        }
        if state.moves != moves {
            (moves, since) = (state.moves, Instant::now());
        } else if since.elapsed() > SILENCE {
            return Err(format!("{}: the server said nothing for {} s", ask.url.origin(), SILENCE.as_secs()));
        }
        if state.head.is_none() && looked.elapsed() > LATE {
            drop(state);
            if held_up(session, ask, given_up) {
                return Err(format!("{}: the headers of an answer have no end", ask.url.origin()));
            }
            (looked, state) = (Instant::now(), lock(&flow.state));
        }
    }
    if let Some(Err(why)) = state.end.take() {
        return Err(format!("{}: {why}", ask.url.origin()));
    }
    let (body, reached) = (std::mem::take(&mut state.body), std::mem::take(&mut state.reached));
    let Some((mut head, cookies)) = state.head.take() else {
        return Err(format!("{}: no answer", ask.url.origin()));
    };
    drop(state);
    if ask.reach != Reach::Any {
        if reached.at.iter().any(|ip| !may_reach(ask.reach, *ip, ask.url.port)) && !reached.by_proxy {
            return Err(too_near(&ask.url));
        }
        if !known && !reached.by_proxy && reached.at.is_empty() {
            return Err(format!("{}: where this address leads is not known", ask.url.origin()));
        }
    }
    head.remote = reached.at.last().copied().filter(|_| !reached.by_proxy);
    Ok(Got { head, cookies, body })
}

pub const GIVEN_UP: &str = "given up";

/// For a thread that is going to `ask`, before it does: somebody waits for what it brings. It is more than politeness.
/// Asked by a thread of a lower class, an answer whose headers go on for ever holds up the whole process's network for as
/// long as they come, though it was cancelled; by one of this class or above, a cancel frees it in some 20 ms (measured in
/// each class; why, Apple does not say).
pub fn hurry() {
    const USER_INITIATED: u32 = 0x19;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, less: i32) -> i32;
    }
    // SAFETY: this thread's own class, one of the system's. (Refused, the thread stays as it is.)
    unsafe { pthread_set_qos_class_self_np(USER_INITIATED, 0) };
}

/// Whether the system's network is held up. It reads an answer's headers on the one queue it has for the whole process, tells
/// nothing of them before their end, and has no end of its own for them: a server that sends them for ever stops every other
/// request, the application's too, until its own is cancelled. So a request that waits for its head asks at times for a port
/// of this machine where nobody listens, which is refused in a few milliseconds, or is not when that queue is taken. Whose
/// the headers are is not known: each request without a head is given up then.
fn held_up(session: &Session, late: &Ask, given_up: &AtomicBool) -> bool {
    let Ok(url) = Url::parse("https://127.0.0.1:1/") else { return false };
    let (method, reach, room) = ("GET".to_owned(), Reach::Any, late.room.clone());
    let ask = Ask { url, method, headers: Vec::new(), body: Arc::default(), reach, room };
    let flow = Arc::new(Flow { state: Mutex::default(), moved: Condvar::new() });
    let Ok(_task) = Task::start(session, &ask, &flow) else { return false };
    let since = Instant::now();
    let mut state = lock(&flow.state);
    while state.end.is_none() && since.elapsed() < LATE && !given_up.load(Ordering::Relaxed) {
        state = flow.moved.wait_timeout(state, Duration::from_millis(50)).unwrap_or_else(PoisonError::into_inner).0;
    }
    state.moves == 0 && since.elapsed() >= LATE
}

// ---- What the session says of a request, kept for the thread that waits for it. ----

#[derive(Default)]
struct Flowing {
    head: Option<(Head, Vec<String>)>,
    body: Body,
    reached: Reached,
    /// Anything that came or went: the server is not silent.
    moves: u64,
    end: Option<Result<(), String>>,
}

#[derive(Default)]
struct Reached {
    at: Vec<IpAddr>,
    by_proxy: bool,
}

struct Flow {
    state: Mutex<Flowing>,
    moved: Condvar,
}

impl Flow {
    fn hear(&self, f: impl FnOnce(&mut Flowing)) {
        let mut state = lock(&self.state);
        state.moves += 1;
        f(&mut state);
        drop(state);
        self.moved.notify_all();
    }
}

fn flows() -> &'static Mutex<HashMap<usize, Arc<Flow>>> {
    static FLOWS: OnceLock<Mutex<HashMap<usize, Arc<Flow>>>> = OnceLock::new();
    FLOWS.get_or_init(Default::default)
}

#[cfg(test)]
pub fn under_way() -> usize {
    lock(flows()).len()
}

/// Several Set-Cookie come as one text joined by ", ", where a date has a comma too: cut only before a `name=`.
fn cookie_lines(joined: &str) -> Vec<String> {
    let (mut out, mut from, mut at) = (Vec::new(), 0, 0);
    while let Some(comma) = joined[at..].find(", ").map(|i| at + i) {
        let next = &joined[comma + 2..];
        let name = next.find(['=', ';', ',', ' ', '\t']).unwrap_or(next.len());
        if name > 0 && next[name..].starts_with('=') {
            out.push(joined[from..comma].to_owned());
            from = comma + 2;
        }
        at = comma + 2;
    }
    out.push(joined[from..].to_owned());
    out.retain(|line| !line.trim_matches([' ', ',']).is_empty());
    out
}

/// The system keeps no reason; these are the ones a page may look at.
fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        410 => "Gone",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "",
    }
}

// ---- Objective-C, by its runtime, as `surface` does. ----

type Id = *mut c_void;

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc", kind = "dylib")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn objc_allocateClassPair(parent: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(class: Id, name: *mut c_void, imp: *const c_void, types: *const c_char) -> i8;
    fn sel_registerName(name: *const c_char) -> *mut c_void;
    fn objc_msgSend();
    fn objc_retain(object: Id) -> Id;
    fn objc_release(object: Id);
}

/// `objc_msgSend` as a function of the method's own type. SAFETY, for each: the types are those of the method's
/// declaration in Foundation, and the receiver answers to it or is nil, which answers zero.
macro_rules! send {
    (fn($($t:ty),*) -> $r:ty, $to:expr, $selector:expr $(, $arg:expr)*) => {{
        #[allow(unused_unsafe)]
        unsafe {
            let f = std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, *mut c_void $(, $t)*) -> $r>(objc_msgSend);
            f($to, sel_registerName($selector.as_ptr()) $(, $arg)*)
        }
    }};
}

fn class(name: &std::ffi::CStr) -> Id {
    // SAFETY: a name with its end.
    unsafe { objc_getClass(name.as_ptr()) }
}

/// Autoreleased.
fn ns_string(text: &str) -> Id {
    const UTF8: usize = 4;
    let made = send!(
        fn(*const c_void, usize, usize) -> Id,
        send!(fn() -> Id, class(c"NSString"), c"alloc"),
        c"initWithBytes:length:encoding:",
        text.as_ptr().cast(),
        text.len(),
        UTF8
    );
    send!(fn() -> Id, made, c"autorelease")
}

fn text_of(string: Id) -> String {
    let utf8 = send!(fn() -> *const c_char, string, c"UTF8String");
    if utf8.is_null() {
        return String::new();
    }
    // SAFETY: a C string that lives as long as the pool of the caller.
    unsafe { std::ffi::CStr::from_ptr(utf8) }.to_string_lossy().into_owned()
}

/// Calls a completion handler the system gave: a block, whose function is its third word.
unsafe fn answer_block<T>(block: Id, arguments: impl FnOnce(Id, *const c_void) -> T) {
    #[repr(C)]
    struct Block {
        isa: Id,
        flags: i32,
        reserved: i32,
        invoke: *const c_void,
    }
    if !block.is_null() {
        // SAFETY: Apple's published layout of a block, one the system gave and keeps for the call.
        arguments(block, unsafe { (*block.cast::<Block>()).invoke });
    }
}

struct Session(Id);
// SAFETY: an NSURLSession may be used from any thread.
unsafe impl Send for Session {}
// SAFETY: as above.
unsafe impl Sync for Session {}

/// The process's session, for all its views: it keeps nothing of what goes by it.
fn session() -> Result<&'static Session, String> {
    static SESSION: OnceLock<Result<Session, String>> = OnceLock::new();
    SESSION.get_or_init(start).as_ref().map_err(Clone::clone)
}

fn start() -> Result<Session, String> {
    let _pool = Drain::new();
    // (A name of this copy's own: a second copy of the library in the process has another, or it would get no class.)
    static HERE: u8 = 0;
    let name = CString::new(format!("LilyFrameEmbedWeb{:x}", &raw const HERE as usize)).unwrap_or_default();
    // SAFETY: a class made once, with its methods, before it is registered; each with the types of its declaration.
    let delegate = unsafe {
        let made = objc_allocateClassPair(class(c"NSObject"), name.as_ptr(), 0);
        if made.is_null() {
            return Err("the system's network could not be started: no class".into());
        }
        for (selector, imp, types) in [
            (c"URLSession:didReceiveChallenge:completionHandler:", session_challenge as *const c_void, c"v@:@@@?"),
            (c"URLSession:task:didReceiveChallenge:completionHandler:", task_challenge as *const c_void, c"v@:@@@@?"),
            (
                c"URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:",
                redirected as *const c_void,
                c"v@:@@@@@?",
            ),
            (c"URLSession:dataTask:didReceiveResponse:completionHandler:", answered as *const c_void, c"v@:@@@@?"),
            (c"URLSession:dataTask:didReceiveData:", came as *const c_void, c"v@:@@@"),
            (c"URLSession:task:didSendBodyData:totalBytesSent:totalBytesExpectedToSend:", went as *const c_void, c"v@:@@qqq"),
            (c"URLSession:task:didFinishCollectingMetrics:", measured as *const c_void, c"v@:@@@"),
            (c"URLSession:task:didCompleteWithError:", ended as *const c_void, c"v@:@@@"),
        ] {
            class_addMethod(made, sel_registerName(selector.as_ptr()), imp, types.as_ptr());
        }
        objc_registerClassPair(made);
        send!(fn() -> Id, send!(fn() -> Id, made, c"alloc"), c"init")
    };
    let nil: Id = std::ptr::null_mut();
    let config = send!(fn() -> Id, class(c"NSURLSessionConfiguration"), c"ephemeralSessionConfiguration");
    // NSHTTPCookieAcceptPolicyNever, NSURLRequestReloadIgnoringLocalCacheData, tls_protocol_version_TLSv12.
    send!(fn(i8) -> (), config, c"setHTTPShouldSetCookies:", 0);
    send!(fn(usize) -> (), config, c"setHTTPCookieAcceptPolicy:", 1);
    send!(fn(Id) -> (), config, c"setHTTPCookieStorage:", nil);
    send!(fn(Id) -> (), config, c"setURLCache:", nil);
    send!(fn(Id) -> (), config, c"setURLCredentialStorage:", nil);
    send!(fn(usize) -> (), config, c"setRequestCachePolicy:", 1);
    send!(fn(u16) -> (), config, c"setTLSMinimumSupportedProtocolVersion:", 0x0303);
    // By name, for the system's default may change: in its other mode a cancel does not end an answer whose headers go on
    // for ever, and what it holds of them has no bound. (A setting of macOS 15.4; before it there is this mode only.)
    let classic = c"setUsesClassicLoadingMode:";
    // SAFETY: a name with its end.
    let selector = unsafe { sel_registerName(classic.as_ptr()) };
    if send!(fn(*mut c_void) -> i8, config, c"respondsToSelector:", selector) != 0 {
        send!(fn(i8) -> (), config, classic, 1);
    }
    let made = send!(
        fn(Id, Id, Id) -> Id,
        class(c"NSURLSession"),
        c"sessionWithConfiguration:delegate:delegateQueue:",
        config,
        delegate,
        nil
    );
    if made.is_null() {
        return Err("the system's network could not be started: no session".into());
    }
    // SAFETY: live objects; the session, kept for the process, keeps its delegate itself.
    unsafe {
        objc_release(delegate);
        Ok(Session(objc_retain(made)))
    }
}

/// A task of the session, its flow known by its number while it lives. Dropped before its end, it is cancelled.
struct Task {
    task: Id,
    number: usize,
}

impl Task {
    fn start(session: &Session, ask: &Ask, flow: &Arc<Flow>) -> Result<Task, String> {
        let _pool = Drain::new();
        let (url, href) = (&ask.url, ask.url.href());
        let address = send!(fn(Id) -> Id, class(c"NSURL"), c"URLWithString:", ns_string(&href));
        // (The system reads the address by itself: it must have read the same host and port as our parser, whose word the
        // rules went by.)
        let host = text_of(send!(fn() -> Id, address, c"host")).to_ascii_lowercase();
        let port = send!(fn() -> isize, send!(fn() -> Id, address, c"port"), c"integerValue");
        let port = if port == 0 { url::default_port(&url.scheme) as isize } else { port };
        if address.is_null() || host.trim_matches(['[', ']']) != url.host.connect_text() || port != url.port as isize {
            return Err(format!("{}: the system reads this address otherwise", url.origin()));
        }
        let request = send!(
            fn(Id, usize, f64) -> Id,
            class(c"NSMutableURLRequest"),
            c"requestWithURL:cachePolicy:timeoutInterval:",
            address,
            1,
            SILENCE.as_secs_f64() + 5.0
        );
        send!(fn(Id) -> (), request, c"setHTTPMethod:", ns_string(&ask.method));
        send!(fn(i8) -> (), request, c"setHTTPShouldHandleCookies:", 0);
        for (name, value) in &ask.headers {
            send!(fn(Id, Id) -> (), request, c"setValue:forHTTPHeaderField:", ns_string(value), ns_string(name));
        }
        if !ask.body.is_empty() {
            let (bytes, length) = (ask.body.as_ptr().cast(), ask.body.len());
            let data = send!(fn(*const c_void, usize) -> Id, class(c"NSData"), c"dataWithBytes:length:", bytes, length);
            send!(fn(Id) -> (), request, c"setHTTPBody:", data);
        }
        let task = send!(fn(Id) -> Id, session.0, c"dataTaskWithRequest:", request);
        if task.is_null() {
            return Err(format!("{}: the system's network takes no request", url.origin()));
        }
        // SAFETY: a live task, let go by the drop.
        let task = Task { task: unsafe { objc_retain(task) }, number: send!(fn() -> usize, task, c"taskIdentifier") };
        lock(flows()).insert(task.number, flow.clone());
        send!(fn() -> (), task.task, c"resume");
        Ok(task)
    }
}

impl Drop for Task {
    fn drop(&mut self) {
        let _pool = Drain::new();
        lock(flows()).remove(&self.number);
        // (A task that has ended does nothing of it.)
        send!(fn() -> (), self.task, c"cancel");
        // SAFETY: retained by `start`.
        unsafe { objc_release(self.task) };
    }
}

// ---- The delegate's methods, on the session's own queue, one at a time. No panic may leave them. ----

fn hear(task: Id, f: impl FnOnce(&mut Flowing)) {
    let quiet = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let number = send!(fn() -> usize, task, c"taskIdentifier");
        let flow = lock(flows()).get(&number).cloned();
        if let Some(flow) = flow {
            flow.hear(f);
        }
    }));
    // (Then the request ends by its silence.)
    drop(quiet);
}

/// The server's certificate is the system's to judge; whoever asks for a password gets none, and their page says so. (By any
/// answer but a cancel, which gives no page, the system asks such a server once more, without a password too.)
unsafe fn challenge(challenge: Id, handler: Id) {
    const DEFAULT: isize = 1;
    const REJECT: isize = 3;
    let method = text_of(send!(fn() -> Id, send!(fn() -> Id, challenge, c"protectionSpace"), c"authenticationMethod"));
    let how = if method == "NSURLAuthenticationMethodServerTrust" { DEFAULT } else { REJECT };
    // SAFETY: the handler's own type: a disposition and a credential.
    unsafe {
        answer_block(handler, |block, invoke| {
            std::mem::transmute::<*const c_void, unsafe extern "C" fn(Id, isize, Id)>(invoke)(block, how, std::ptr::null_mut());
        });
    }
}

unsafe extern "C" fn session_challenge(_: Id, _: Id, _session: Id, asked: Id, handler: Id) {
    // SAFETY: what the system calls us with.
    unsafe { challenge(asked, handler) };
}

unsafe extern "C" fn task_challenge(_: Id, _: Id, _session: Id, _task: Id, asked: Id, handler: Id) {
    // SAFETY: what the system calls us with.
    unsafe { challenge(asked, handler) };
}

/// Not followed: the 3xx itself is the answer.
unsafe extern "C" fn redirected(_: Id, _: Id, _session: Id, _task: Id, _answer: Id, _next: Id, handler: Id) {
    // SAFETY: the handler's own type: a request, or nil.
    unsafe {
        answer_block(handler, |block, invoke| {
            std::mem::transmute::<*const c_void, unsafe extern "C" fn(Id, Id)>(invoke)(block, std::ptr::null_mut());
        });
    }
}

unsafe extern "C" fn answered(_: Id, _: Id, _session: Id, task: Id, answer: Id, handler: Id) {
    hear(task, |state| {
        let read = head_of(answer);
        match read {
            Ok(head) => state.head = Some(head),
            Err(why) => state.end = Some(Err(why)),
        }
    });
    // SAFETY: the handler's own type: a disposition, NSURLSessionResponseAllow.
    unsafe {
        answer_block(handler, |block, invoke| {
            std::mem::transmute::<*const c_void, unsafe extern "C" fn(Id, isize)>(invoke)(block, 1);
        });
    }
}

fn head_of(answer: Id) -> Result<(Head, Vec<String>), String> {
    if send!(fn(Id) -> i8, answer, c"isKindOfClass:", class(c"NSHTTPURLResponse")) == 0 {
        return Err("the answer is not HTTP".into());
    }
    let status = send!(fn() -> isize, answer, c"statusCode");
    let status = u16::try_from(status).ok().filter(|s| (100..=999).contains(s)).ok_or("the answer has no status")?;
    if send!(fn() -> i64, answer, c"expectedContentLength") > MOST_BODY as i64 {
        return Err(format!("the answer is over {} MB", MOST_BODY >> 20));
    }
    let fields = send!(fn() -> Id, answer, c"allHeaderFields");
    let names = send!(fn() -> Id, fields, c"allKeys");
    let (mut headers, mut cookies, mut bytes) = (Vec::new(), Vec::new(), 0);
    for i in 0..send!(fn() -> usize, names, c"count") {
        let name = send!(fn(usize) -> Id, names, c"objectAtIndex:", i);
        let value = text_of(send!(fn(Id) -> Id, fields, c"objectForKey:", name));
        let name = text_of(name).to_ascii_lowercase();
        bytes += name.len() + value.len() + 4;
        if bytes > MOST_HEADERS {
            return Err(format!("the answer's headers are over {} KB", MOST_HEADERS >> 10));
        }
        match name.as_str() {
            "set-cookie" => cookies = cookie_lines(&value),
            // (The body comes unpacked: these two would say what it was on its way.)
            "content-encoding" => {}
            _ => headers.push((name, value)),
        }
    }
    if !send!(fn(Id) -> Id, fields, c"objectForKey:", ns_string("Content-Encoding")).is_null() {
        headers.retain(|(name, _)| name != "content-length");
    }
    headers.sort();
    Ok((Head { status, status_text: reason(status).to_owned(), headers, remote: None }, cookies))
}

unsafe extern "C" fn came(_: Id, _: Id, _session: Id, task: Id, data: Id) {
    hear(task, |state| {
        let count = send!(fn() -> usize, data, c"length");
        if state.end.is_some() || count == 0 {
            return;
        }
        let added = state.body.add(count, |bytes| {
            bytes.reserve(count);
            let at = bytes.len();
            // (Copied from where the pieces are: `bytes` of an NSData in pieces would first make one of them.)
            send!(fn(*mut c_void, usize) -> (), data, c"getBytes:length:", bytes.spare_capacity_mut().as_mut_ptr().cast(), count);
            // SAFETY: room for `count` was made, and that many were written.
            unsafe { bytes.set_len(at + count) };
        });
        if let Err(why) = added {
            state.end = Some(Err(why));
        }
    });
}

unsafe extern "C" fn went(_: Id, _: Id, _session: Id, task: Id, _: i64, _: i64, _: i64) {
    hear(task, |_| {});
}

/// Comes before the end, on a connection used again too.
unsafe extern "C" fn measured(_: Id, _: Id, _session: Id, task: Id, metrics: Id) {
    hear(task, |state| {
        let all = send!(fn() -> Id, metrics, c"transactionMetrics");
        for i in 0..send!(fn() -> usize, all, c"count") {
            let one = send!(fn(usize) -> Id, all, c"objectAtIndex:", i);
            state.reached.by_proxy |= send!(fn() -> i8, one, c"isProxyConnection") != 0;
            let address = text_of(send!(fn() -> Id, one, c"remoteAddress"));
            // (An IPv6 address of a link says which one after a %.)
            let address = address.split('%').next().unwrap_or("").trim_matches(['[', ']']);
            state.reached.at.extend(address.parse::<IpAddr>().ok());
        }
    });
}

unsafe extern "C" fn ended(_: Id, _: Id, _session: Id, task: Id, error: Id) {
    hear(task, |state| {
        let end = if error.is_null() { Ok(()) } else { Err(why(error)) };
        state.end.get_or_insert(end);
    });
}

fn why(error: Id) -> String {
    match send!(fn() -> isize, error, c"code") {
        -1001 => "the server did not answer in time".into(),
        -1003 | -1006 => "there is no server of this name".into(),
        -1004 => "no connection to the server".into(),
        -1005 => "the server closed the connection".into(),
        -1009 => "this machine is not on the network".into(),
        -1022 => "the system refuses http to this application (App Transport Security: NSAllowsArbitraryLoads, or \
             NSAllowsLocalNetworking, in its Info.plist): use https"
            .into(),
        -1204..=-1201 => "the server's certificate is not to be trusted".into(),
        // (To a file: the system refuses it by itself, before it asks us.)
        -1102 => "a redirect that cannot be followed".into(),
        code @ -1206..=-1200 => format!("no safe connection to the server ({code})"),
        code => format!("{} ({code})", text_of(send!(fn() -> Id, error, c"localizedDescription"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_that_come_as_one_text_are_cut_apart() {
        let joined = "s=1; Expires=Wed, 21 Oct 2037 07:28:00 GMT; Path=/; HttpOnly, t=a,b; SameSite=Lax, u=3; Secure";
        assert_eq!(
            cookie_lines(joined),
            ["s=1; Expires=Wed, 21 Oct 2037 07:28:00 GMT; Path=/; HttpOnly", "t=a,b; SameSite=Lax", "u=3; Secure"]
        );
        assert_eq!(
            cookie_lines("a=1; expires=Wed, 21-Oct-2037 07:28:00 GMT, b=2"),
            ["a=1; expires=Wed, 21-Oct-2037 07:28:00 GMT", "b=2"]
        );
        assert_eq!(cookie_lines("one"), ["one"]);
        assert!(cookie_lines("").is_empty() && cookie_lines(", ").is_empty());
        assert_eq!(cookie_lines("é=1, à=2, "), ["é=1", "à=2, "]);
    }

    #[test]
    fn a_room_is_given_back() {
        let room = Arc::new(Room::default());
        let mut body = Body::new(room.clone());
        body.add(10, |b| b.extend([0; 10])).unwrap();
        assert!(body.add(MOST_BODY, |_| panic!()).is_err());
        assert_eq!((room.taken(), body.len()), (10, 10));
        assert!(room.take(MOST_BODIES - 10) && !room.take(1));
        drop(body);
        assert_eq!(room.taken(), MOST_BODIES - 10);
    }
}
