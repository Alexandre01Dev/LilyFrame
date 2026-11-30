//! A stand-in for Chromium's library, for tests of the binding and of its consumers: `lfnet.h`'s functions and their
//! contract (one hop, the pause after connecting, upload progress, about 1 MiB held for a slow reader, cancellation
//! from any thread, the notify callback never running after destroy), over plain HTTP/1.1 on a socket. No TLS, no
//! HTTP/2, no compression, no proxy, no cache: it checks the binding, not Chromium.
//!
//! Nothing chooses it at run time: no variable, no path. Only code calls `testing::api()` or `testing::engine()`, or
//! loads the `lfnet-stand-in` example, a shared library exporting these functions for consumers in other languages.

use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::api::{
    lfnet_bytes, lfnet_endpoint, lfnet_engine, lfnet_engine_options, lfnet_head, lfnet_header, lfnet_request, lfnet_request_options,
    Api, NotifyFn, Str, LFNET_ABI_VERSION, LFNET_BUSY, LFNET_CACHE_NONE, LFNET_CONNECTED, LFNET_OK, LFNET_PENDING,
    LFNET_PROXY_DIRECT, LFNET_PROXY_SYSTEM, LFNET_REQUEST_PAUSE_ON_CONNECT, LFNET_UPLOAD_PROGRESS, LFNET_WAIT_FOREVER,
};
use crate::error::net_error_name;
use crate::Engine;

/// The table over this stand-in.
pub fn api() -> &'static Api {
    static API: OnceLock<Api> = OnceLock::new();
    API.get_or_init(Api::testing_table)
}

/// One engine over this stand-in, shared by a test process (as a host shares Chromium's).
pub fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| Engine::with_api(api()).expect("the testing engine starts"))
}

/// The version the stand-in reports.
pub const VERSION: &str = "0.0.0.0-lilyframe-testing";

/// Body bytes held for a reader that is behind before the stand-in stops reading the socket.
pub const HIGH_WATER: usize = 1 << 20;
/// What it reads from the socket at once.
const CHUNK: usize = 64 << 10;
/// What it writes of a body at once, reporting progress after each.
const UPLOAD_CHUNK: usize = 16 << 10;

const ERR_FAILED: c_int = -2;
const ERR_ABORTED: c_int = -3;
const ERR_INVALID_ARGUMENT: c_int = -4;
const ERR_UNEXPECTED: c_int = -9;
const ERR_NOT_IMPLEMENTED: c_int = -11;
const ERR_CONNECTION_RESET: c_int = -101;
const ERR_CONNECTION_REFUSED: c_int = -102;
const ERR_NAME_NOT_RESOLVED: c_int = -105;
const ERR_INVALID_URL: c_int = -300;
const ERR_DISALLOWED_URL_SCHEME: c_int = -301;
const ERR_EMPTY_RESPONSE: c_int = -324;
const ERR_RESPONSE_HEADERS_TOO_BIG: c_int = -325;
const ERR_CONTENT_LENGTH_MISMATCH: c_int = -354;
const ERR_INVALID_HTTP_RESPONSE: c_int = -370;

// ---- What tests check: objects alive, and the engine's options. ----

static ENGINES: AtomicIsize = AtomicIsize::new(0);
static REQUESTS: AtomicIsize = AtomicIsize::new(0);

/// Engines and requests created and not destroyed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Live {
    pub engines: isize,
    pub requests: isize,
}

pub fn live() -> Live {
    Live { engines: ENGINES.load(Ordering::SeqCst), requests: REQUESTS.load(Ordering::SeqCst) }
}

/// The options the last engine was created with.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineOptions {
    pub size: u32,
    pub flags: u32,
    pub proxy_mode: u32,
    pub cache_mode: u32,
}

static CREATED_WITH: Mutex<Option<EngineOptions>> = Mutex::new(None);

pub fn created_with() -> Option<EngineOptions> {
    CREATED_WITH.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---- The library ----

/// # Safety
/// None: it takes nothing.
pub unsafe extern "C" fn lfnet_abi_version() -> u32 {
    LFNET_ABI_VERSION
}

/// # Safety
/// None: it takes nothing.
pub unsafe extern "C" fn lfnet_chromium_version() -> Str {
    c"0.0.0.0-lilyframe-testing".as_ptr()
}

/// The names come from the crate's table, NUL-terminated once and kept.
///
/// # Safety
/// None: any number is accepted.
pub unsafe extern "C" fn lfnet_error_name(net: c_int) -> Str {
    static NAMES: Mutex<Vec<(c_int, &'static std::ffi::CStr)>> = Mutex::new(Vec::new());
    let Some(name) = net_error_name(net) else { return std::ptr::null() };
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, c)) = names.iter().find(|(n, _)| *n == net) {
        return c.as_ptr();
    }
    let c: &'static std::ffi::CStr = Box::leak(std::ffi::CString::new(name).unwrap().into_boxed_c_str());
    names.push((net, c));
    c.as_ptr()
}

/// Writes `message` into a caller's buffer, cut to fit, NUL-terminated.
unsafe fn write_error(error: *mut c_char, capacity: usize, message: &str) {
    if error.is_null() || capacity == 0 {
        return;
    }
    let n = message.len().min(capacity - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(message.as_ptr(), error as *mut u8, n);
        *error.add(n) = 0;
    }
}

// ---- Engines ----

struct FakeEngine {
    requests: AtomicUsize,
}

/// # Safety
/// `options` is null or an `lfnet_engine_options` of at least its `size`; `engine` is writable.
pub unsafe extern "C" fn lfnet_engine_create(options: *const lfnet_engine_options, engine: *mut *mut lfnet_engine, error: *mut c_char, capacity: usize) -> c_int {
    if engine.is_null() {
        unsafe { write_error(error, capacity, "no place for the engine") };
        return ERR_INVALID_ARGUMENT;
    }
    let mut seen = lfnet_engine_options::default();
    if !options.is_null() {
        // Only the fields within the caller's size: the rest keep their defaults.
        let size = (unsafe { (*options).size } as usize).min(size_of::<lfnet_engine_options>());
        unsafe { std::ptr::copy_nonoverlapping(options as *const u8, &mut seen as *mut _ as *mut u8, size) };
    }
    *CREATED_WITH.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(EngineOptions { size: seen.size, flags: seen.flags, proxy_mode: seen.proxy_mode, cache_mode: seen.cache_mode });
    if !matches!(seen.proxy_mode, LFNET_PROXY_SYSTEM | LFNET_PROXY_DIRECT) {
        unsafe { write_error(error, capacity, "the stand-in has no proxy") };
        return ERR_NOT_IMPLEMENTED;
    }
    if seen.cache_mode != LFNET_CACHE_NONE {
        unsafe { write_error(error, capacity, "the stand-in has no HTTP cache") };
        return ERR_NOT_IMPLEMENTED;
    }
    ENGINES.fetch_add(1, Ordering::SeqCst);
    unsafe { *engine = Box::into_raw(Box::new(FakeEngine { requests: AtomicUsize::new(0) })) as *mut lfnet_engine };
    LFNET_OK
}

/// # Safety
/// `engine` came from `lfnet_engine_create` and was not destroyed.
pub unsafe extern "C" fn lfnet_engine_destroy(engine: *mut lfnet_engine) -> c_int {
    let fake = engine as *mut FakeEngine;
    if unsafe { (*fake).requests.load(Ordering::SeqCst) } != 0 {
        return LFNET_BUSY;
    }
    drop(unsafe { Box::from_raw(fake) });
    ENGINES.fetch_sub(1, Ordering::SeqCst);
    LFNET_OK
}

// ---- Requests ----

/// A head and the bytes it points into, boxed so that its pointers stay put.
struct HeadStore {
    raw: lfnet_head,
    _strings: Vec<Vec<u8>>,
    _headers: Vec<lfnet_header>,
}

// SAFETY: the pointers in `raw` point into the store's own vectors, never written after it is built.
unsafe impl Send for HeadStore {}

impl HeadStore {
    fn new(status: i32, status_text: &[u8], url: &str, location: Option<String>, headers: Vec<(Vec<u8>, Vec<u8>)>, remote: lfnet_endpoint) -> Box<HeadStore> {
        let mut strings: Vec<Vec<u8>> = vec![status_text.to_vec(), url.as_bytes().to_vec(), b"http/1.1".to_vec()];
        if let Some(l) = location {
            strings.push(l.into_bytes());
        }
        let first_header = strings.len();
        for (n, v) in headers {
            strings.push(n);
            strings.push(v);
        }
        let bytes = |s: &Vec<u8>| lfnet_bytes { data: s.as_ptr().cast(), len: s.len() };
        let raw_headers: Vec<lfnet_header> = strings[first_header..]
            .chunks(2)
            .map(|nv| lfnet_header { name: nv[0].as_ptr().cast(), name_len: nv[0].len(), value: nv[1].as_ptr().cast(), value_len: nv[1].len() })
            .collect();
        let none = lfnet_bytes { data: std::ptr::null(), len: 0 };
        let raw = lfnet_head {
            status,
            was_cached: 0,
            status_text: bytes(&strings[0]),
            url: bytes(&strings[1]),
            protocol: bytes(&strings[2]),
            location: if first_header == 4 { bytes(&strings[3]) } else { none },
            headers: raw_headers.as_ptr(),
            header_count: raw_headers.len(),
            remote,
        };
        Box::new(HeadStore { raw, _strings: strings, _headers: raw_headers })
    }
}

#[derive(Default)]
struct State {
    /// Waiting for `lfnet_request_resume`.
    paused: bool,
    resumed: Option<c_int>,
    progress_news: bool,
    sent: u64,
    total: u64,
    endpoint: Option<SocketAddr>,
    head: Option<Box<HeadStore>>,
    body: VecDeque<u8>,
    /// The body's end arrived (or the head was a redirect's).
    end: bool,
    /// The net error that ended the request.
    error: Option<c_int>,
    stream: Option<TcpStream>,
}

impl State {
    fn ended(&self) -> bool {
        self.error.is_some() || self.end
    }
}

struct Inner {
    state: Mutex<State>,
    changed: Condvar,
    /// The notify callback and its context; None once the request is destroyed. Held while the callback runs, so
    /// that destroy waits for it.
    notify: Mutex<Option<(NotifyFn, usize)>>,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Wakes the waiter and the caller's notify: after every change, never under the state's lock.
    fn news(&self) {
        self.changed.notify_all();
        let notify = self.notify.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((f, context)) = *notify {
            unsafe { f(context as *mut c_void) };
        }
    }

    /// Ends the request with `net` unless it already ended. True if this ended it.
    fn fail(&self, net: c_int) -> bool {
        let ended = {
            let mut st = self.lock();
            if st.ended() {
                false
            } else {
                st.error = Some(net);
                st.paused = false;
                st.progress_news = false;
                // A cancelled request's reads fail at once: what it held is dropped.
                if net == ERR_ABORTED {
                    st.body.clear();
                }
                if let Some(s) = st.stream.take() {
                    let _ = s.shutdown(Shutdown::Both);
                }
                true
            }
        };
        if ended {
            self.news();
        }
        ended
    }

    /// Waits on the state until `done` says so or `timeout_ms` passes (None: it passed).
    fn wait<'a>(&self, mut st: MutexGuard<'a, State>, timeout_ms: u32, mut done: impl FnMut(&mut State) -> Option<c_int>) -> (MutexGuard<'a, State>, Option<c_int>) {
        let deadline = (timeout_ms != LFNET_WAIT_FOREVER).then(|| Instant::now() + Duration::from_millis(timeout_ms as u64));
        loop {
            if let Some(r) = done(&mut st) {
                return (st, Some(r));
            }
            match deadline {
                None => st = self.changed.wait(st).unwrap_or_else(|e| e.into_inner()),
                Some(d) => {
                    let now = Instant::now();
                    if now >= d {
                        return (st, None);
                    }
                    st = self.changed.wait_timeout(st, d - now).unwrap_or_else(|e| e.into_inner()).0;
                }
            }
        }
    }
}

struct FakeRequest {
    inner: Arc<Inner>,
    engine: *mut FakeEngine,
}

unsafe fn request<'a>(r: *mut lfnet_request) -> &'a FakeRequest {
    unsafe { &*(r as *const FakeRequest) }
}

/// Headers the transport writes and lfnet.h refuses from the caller: the request's framing is the library's.
const TRANSPORT_HEADERS: [&str; 9] = ["Host", "Connection", "Content-Length", "Transfer-Encoding", "Keep-Alive", "Proxy-Connection", "TE", "Trailer", "Upgrade"];

fn is_token(s: &[u8]) -> bool {
    !s.is_empty() && s.iter().all(|&c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c))
}

struct Target {
    host: String,
    port: u16,
    path: String,
    origin: String,
}

/// `http://host[:port]/path`; https is the stand-in's to refuse later (it has no TLS), any other scheme is refused.
fn parse(url: &str) -> Result<(bool, Target), (c_int, String)> {
    let invalid = || (ERR_INVALID_URL, format!("not a URL: {url}"));
    let (tls, rest) = if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if url.split_once(':').is_some_and(|(s, _)| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))) {
        return Err((ERR_DISALLOWED_URL_SCHEME, format!("only http: and https: URLs: {url}")));
    } else {
        return Err(invalid());
    };
    let (authority, path) = match rest.find(['/', '?']) {
        Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], rest[i..].to_string()),
        Some(i) => (&rest[..i], format!("/{}", &rest[i..])),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() || authority.contains(['@', ' ']) {
        return Err(invalid());
    }
    let default_port = if tls { 443 } else { 80 };
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (h, after) = v6.split_once(']').ok_or_else(invalid)?;
        match after.strip_prefix(':') {
            Some(p) => (h.to_string(), p.parse().map_err(|_| invalid())?),
            None if after.is_empty() => (h.to_string(), default_port),
            None => return Err(invalid()),
        }
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p.parse().map_err(|_| invalid())?),
            None => (authority.to_string(), default_port),
        }
    };
    Ok((tls, Target { host, port, path, origin: format!("{}://{authority}", if tls { "https" } else { "http" }) }))
}

/// # Safety
/// `engine` is a live engine; `options` an `lfnet_request_options` of at least its `size`, whose pointers are valid
/// during the call; `out` writable.
pub unsafe extern "C" fn lfnet_request_start(engine: *mut lfnet_engine, options: *const lfnet_request_options, out: *mut *mut lfnet_request, error: *mut c_char, capacity: usize) -> c_int {
    let refuse = |net: c_int, message: String| {
        unsafe { write_error(error, capacity, &message) };
        net
    };
    if engine.is_null() || options.is_null() || out.is_null() {
        return refuse(ERR_INVALID_ARGUMENT, "a null engine, options or result".into());
    }
    let mut o: lfnet_request_options = unsafe { std::mem::zeroed() };
    let size = (unsafe { (*options).size } as usize).min(size_of::<lfnet_request_options>());
    unsafe { std::ptr::copy_nonoverlapping(options as *const u8, &mut o as *mut _ as *mut u8, size) };
    if o.url.is_null() {
        return refuse(ERR_INVALID_URL, "no URL".into());
    }
    let url = unsafe { std::ffi::CStr::from_ptr(o.url) }.to_string_lossy().into_owned();
    let (tls, target) = match parse(&url) {
        Ok(t) => t,
        Err((net, message)) => return refuse(net, message),
    };
    let method = if o.method.is_null() { b"GET".to_vec() } else { unsafe { std::ffi::CStr::from_ptr(o.method) }.to_bytes().to_vec() };
    if !is_token(&method) {
        return refuse(ERR_INVALID_ARGUMENT, format!("not a method: {:?}", String::from_utf8_lossy(&method)));
    }
    let raw_headers = if o.headers.is_null() || o.header_count == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(o.headers, o.header_count) } };
    let mut headers = Vec::with_capacity(raw_headers.len());
    let mut referrer = None;
    for h in raw_headers {
        let bytes = |p: *const c_char, n: usize| if p.is_null() || n == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(p as *const u8, n) }.to_vec() };
        let (name, value) = (bytes(h.name, h.name_len), bytes(h.value, h.value_len));
        if !is_token(&name) {
            return refuse(ERR_INVALID_ARGUMENT, format!("header {:?}: the name is not a token", String::from_utf8_lossy(&name)));
        }
        // As Chromium: any value, empty included, but none broken over lines or carrying a NUL.
        if value.iter().any(|&c| matches!(c, b'\r' | b'\n' | 0)) {
            return refuse(ERR_INVALID_ARGUMENT, format!("header {:?}: the value has a CR, LF or NUL", String::from_utf8_lossy(&name)));
        }
        if TRANSPORT_HEADERS.iter().any(|t| name.eq_ignore_ascii_case(t.as_bytes())) {
            return refuse(ERR_INVALID_ARGUMENT, format!("header {:?}: the transport writes it itself", String::from_utf8_lossy(&name)));
        }
        if name.eq_ignore_ascii_case(b"referer") {
            // Chromium writes it from URLRequest::SetReferrer, after the caller's headers: an http(s) URL without
            // credentials, its fragment left out, once.
            let shown = String::from_utf8_lossy(&name).into_owned();
            if referrer.is_some() {
                return refuse(ERR_INVALID_ARGUMENT, format!("header {shown:?}: HTTP allows it once"));
            }
            let without_fragment = value.split(|&c| c == b'#').next().unwrap_or_default().to_vec();
            match std::str::from_utf8(&without_fragment).ok().map(parse) {
                Some(Ok(_)) => referrer = Some((name, without_fragment)),
                _ => return refuse(ERR_INVALID_ARGUMENT, format!("header {shown:?}: not an http: or https: URL without credentials")),
            }
            continue;
        }
        // One value per name, as Chromium's HttpRequestHeaders keeps them: a repeated name joins the first.
        match headers.iter_mut().find(|(n, _): &&mut (Vec<u8>, Vec<u8>)| n.eq_ignore_ascii_case(&name)) {
            Some((_, first)) => {
                first.extend_from_slice(if name.eq_ignore_ascii_case(b"cookie") { b"; " } else { b", " });
                first.extend_from_slice(&value);
            }
            None => headers.push((name, value)),
        }
    }
    headers.extend(referrer);
    let body =if o.body.is_null() || o.body_len == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(o.body as *const u8, o.body_len) }.to_vec() };
    let notify = o.notify.map(|f| (f, o.notify_context as usize));
    let inner = Arc::new(Inner { state: Mutex::new(State::default()), changed: Condvar::new(), notify: Mutex::new(notify) });
    let job = Job { inner: inner.clone(), url, tls, target, method: String::from_utf8_lossy(&method).into_owned(), headers, body, pause: o.flags & LFNET_REQUEST_PAUSE_ON_CONNECT != 0 };
    let fake = engine as *mut FakeEngine;
    unsafe { (*fake).requests.fetch_add(1, Ordering::SeqCst) };
    REQUESTS.fetch_add(1, Ordering::SeqCst);
    std::thread::Builder::new().name("lfnet-testing-network".into()).spawn(move || job.run()).expect("a thread for the request");
    unsafe { *out = Box::into_raw(Box::new(FakeRequest { inner, engine: fake })) as *mut lfnet_request };
    LFNET_OK
}

/// # Safety
/// `r` is a live request.
pub unsafe extern "C" fn lfnet_request_wait_head(r: *mut lfnet_request, timeout_ms: u32) -> c_int {
    let inner = &unsafe { request(r) }.inner;
    // Progress not reported yet comes before the head (an error clears it, see Inner::fail).
    let (state, result) = inner.wait(inner.lock(), timeout_ms, |st| {
        if std::mem::take(&mut st.progress_news) {
            Some(LFNET_UPLOAD_PROGRESS)
        } else if st.head.is_some() {
            Some(LFNET_OK)
        } else if let Some(e) = st.error {
            Some(e)
        } else if st.paused {
            Some(LFNET_CONNECTED)
        } else {
            None
        }
    });
    drop(state);
    result.unwrap_or(LFNET_PENDING)
}

/// # Safety
/// `r` is a live request, `out` writable.
pub unsafe extern "C" fn lfnet_request_endpoint(r: *mut lfnet_request, out: *mut lfnet_endpoint) -> c_int {
    match unsafe { request(r) }.inner.lock().endpoint {
        Some(addr) => {
            unsafe { *out = lfnet_endpoint::of(addr) };
            LFNET_OK
        }
        None => LFNET_PENDING,
    }
}

/// # Safety
/// `r` is a live request.
pub unsafe extern "C" fn lfnet_request_resume(r: *mut lfnet_request, result: c_int) -> c_int {
    let inner = &unsafe { request(r) }.inner;
    {
        let mut st = inner.lock();
        if !st.paused {
            return ERR_UNEXPECTED;
        }
        st.paused = false;
        st.resumed = Some(result);
    }
    inner.changed.notify_all();
    LFNET_OK
}

/// # Safety
/// `r` is a live request; `sent` and `total` writable.
pub unsafe extern "C" fn lfnet_request_upload_progress(r: *mut lfnet_request, sent: *mut u64, total: *mut u64) -> c_int {
    let st = unsafe { request(r) }.inner.lock();
    unsafe {
        *sent = st.sent;
        *total = st.total;
    }
    LFNET_OK
}

/// # Safety
/// `r` is a live request.
pub unsafe extern "C" fn lfnet_request_head(r: *mut lfnet_request) -> *const lfnet_head {
    match &unsafe { request(r) }.inner.lock().head {
        Some(h) => &h.raw,
        None => std::ptr::null(),
    }
}

/// # Safety
/// `r` is a live request; `buffer` has `capacity` writable bytes; `got` writable.
pub unsafe extern "C" fn lfnet_request_read(r: *mut lfnet_request, buffer: *mut c_void, capacity: usize, got: *mut usize, timeout_ms: u32) -> c_int {
    let inner = &unsafe { request(r) }.inner;
    unsafe { *got = 0 };
    let st = inner.lock();
    if st.head.is_none() {
        return st.error.unwrap_or(ERR_UNEXPECTED);
    }
    let (mut st, result) = inner.wait(st, timeout_ms, |st| {
        if !st.body.is_empty() || st.end {
            Some(LFNET_OK)
        } else {
            st.error
        }
    });
    let result = result.unwrap_or(LFNET_PENDING);
    if result == LFNET_OK && capacity > 0 {
        let n = capacity.min(st.body.len());
        let out = unsafe { std::slice::from_raw_parts_mut(buffer as *mut u8, n) };
        for (o, b) in out.iter_mut().zip(st.body.drain(..n)) {
            *o = b;
        }
        unsafe { *got = n };
        drop(st);
        // The network side may be waiting for room.
        inner.changed.notify_all();
    }
    result
}

/// # Safety
/// `r` is a live request.
pub unsafe extern "C" fn lfnet_request_buffered(r: *mut lfnet_request) -> usize {
    unsafe { request(r) }.inner.lock().body.len()
}

/// # Safety
/// `r` is a live request.
pub unsafe extern "C" fn lfnet_request_cancel(r: *mut lfnet_request) {
    unsafe { request(r) }.inner.fail(ERR_ABORTED);
}

/// # Safety
/// `r` is a live request, and no other call on it is in progress.
pub unsafe extern "C" fn lfnet_request_destroy(r: *mut lfnet_request) {
    let fake = unsafe { Box::from_raw(r as *mut FakeRequest) };
    // No notify after this returns, nor while it runs: the lock waits for one in progress.
    *fake.inner.notify.lock().unwrap_or_else(|e| e.into_inner()) = None;
    fake.inner.fail(ERR_ABORTED);
    unsafe { (*fake.engine).requests.fetch_sub(1, Ordering::SeqCst) };
    REQUESTS.fetch_sub(1, Ordering::SeqCst);
}

// ---- The network side: a thread per request, as on Chromium's network thread. ----

struct Job {
    inner: Arc<Inner>,
    url: String,
    tls: bool,
    target: Target,
    method: String,
    headers: Vec<(Vec<u8>, Vec<u8>)>,
    body: Vec<u8>,
    pause: bool,
}

impl Job {
    fn run(self) {
        if let Err(net) = self.exchange() {
            self.inner.fail(net);
        }
    }

    fn exchange(&self) -> Result<(), c_int> {
        let inner = &self.inner;
        if self.tls {
            return Err(ERR_NOT_IMPLEMENTED);
        }
        let addresses: Vec<SocketAddr> = (self.target.host.as_str(), self.target.port).to_socket_addrs().map_err(|_| ERR_NAME_NOT_RESOLVED)?.collect();
        let mut stream = TcpStream::connect(&addresses[..]).map_err(|_| ERR_CONNECTION_REFUSED)?;
        let remote = stream.peer_addr().ok();
        {
            let mut st = inner.lock();
            if st.ended() {
                return Ok(());
            }
            st.stream = stream.try_clone().ok();
            st.endpoint = remote;
            st.paused = self.pause;
        }
        if self.pause {
            // Nothing is sent before the caller has seen where the request connected.
            inner.news();
            let st = inner.lock();
            let (st, result) = inner.wait(st, LFNET_WAIT_FOREVER, |st| if st.error.is_some() { Some(0) } else { st.resumed });
            if st.error.is_some() {
                return Ok(());
            }
            drop(st);
            match result {
                Some(LFNET_OK) => {}
                Some(net) if net < 0 => return Err(net),
                _ => return Err(ERR_FAILED),
            }
        }

        let t = &self.target;
        let default_port = if self.tls { 443 } else { 80 };
        let host = if t.port == default_port { t.host.clone() } else { format!("{}:{}", t.host, t.port) };
        let mut head = format!("{} {} HTTP/1.1\r\nHost: {host}\r\n", self.method, t.path).into_bytes();
        for (name, value) in &self.headers {
            head.extend_from_slice(name);
            head.extend_from_slice(b": ");
            head.extend_from_slice(value);
            head.extend_from_slice(b"\r\n");
        }
        if !self.body.is_empty() || matches!(self.method.as_str(), "POST" | "PUT" | "PATCH") {
            head.extend_from_slice(format!("Content-Length: {}\r\n", self.body.len()).as_bytes());
        }
        head.extend_from_slice(b"Connection: close\r\n\r\n");
        stream.write_all(&head).map_err(|_| self.gone(ERR_CONNECTION_RESET))?;
        if !self.body.is_empty() {
            inner.lock().total = self.body.len() as u64;
            for piece in self.body.chunks(UPLOAD_CHUNK) {
                stream.write_all(piece).map_err(|_| self.gone(ERR_CONNECTION_RESET))?;
                {
                    let mut st = inner.lock();
                    st.sent += piece.len() as u64;
                    st.progress_news = true;
                }
                inner.news();
            }
        }

        // The head.
        let mut got = Vec::new();
        let mut chunk = [0u8; 4096];
        let end = loop {
            if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                break i;
            }
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return Err(self.gone(ERR_EMPTY_RESPONSE)),
                Ok(n) => got.extend_from_slice(&chunk[..n]),
            }
            if got.len() > 256 << 10 {
                return Err(ERR_RESPONSE_HEADERS_TOO_BIG);
            }
        };
        let prefix = got[end + 4..].to_vec();
        let mut lines = got[..end].split(|&b| b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l));
        let status_line = lines.next().unwrap_or(b"");
        let mut parts = status_line.splitn(3, |&b| b == b' ');
        let _version = parts.next();
        let status = parts.next().and_then(|s| std::str::from_utf8(s).ok()).and_then(|s| s.parse::<i32>().ok()).ok_or(ERR_INVALID_HTTP_RESPONSE)?;
        let status_text = parts.next().unwrap_or(b"").to_vec();
        let mut headers = Vec::new();
        let mut length = None;
        let mut location = None;
        for line in lines {
            if let Some(i) = line.iter().position(|&b| b == b':') {
                let (name, value) = (&line[..i], line[i + 1..].trim_ascii());
                if name.eq_ignore_ascii_case(b"content-length") {
                    length = std::str::from_utf8(value).ok().and_then(|v| v.parse::<u64>().ok());
                }
                if name.eq_ignore_ascii_case(b"location") {
                    location = Some(String::from_utf8_lossy(value).into_owned());
                }
                headers.push((name.to_vec(), value.to_vec()));
            }
        }
        let redirect = (300..400).contains(&status) && status != 304;
        let location = location.filter(|_| redirect).map(|l| absolute(&self.url, &t.origin, &l));
        let is_redirect = location.is_some();
        let store = HeadStore::new(status, &status_text, &self.url, location, headers, remote.map(lfnet_endpoint::of).unwrap_or_default());
        {
            let mut st = inner.lock();
            if st.ended() {
                return Ok(());
            }
            st.head = Some(store);
            st.body.extend(&prefix);
            // A redirect's body is not read: the hop ends with its head.
            if is_redirect {
                st.body.clear();
                st.end = true;
                if let Some(s) = st.stream.take() {
                    let _ = s.shutdown(Shutdown::Both);
                }
            }
        }
        inner.news();
        if is_redirect {
            return Ok(());
        }

        let mut remaining = length.map(|l| l.saturating_sub(prefix.len() as u64));
        let mut buf = vec![0u8; CHUNK];
        loop {
            {
                let st = inner.lock();
                let (st, _) = inner.wait(st, LFNET_WAIT_FOREVER, |st| (st.body.len() < HIGH_WATER || st.ended()).then_some(0));
                if st.ended() {
                    return Ok(());
                }
            }
            let want = CHUNK.min(remaining.map_or(usize::MAX, |r| r as usize));
            let n = if want == 0 { 0 } else { stream.read(&mut buf[..want]).map_err(|_| self.gone(ERR_CONNECTION_RESET))? };
            if let Some(r) = remaining.as_mut() {
                *r -= n as u64;
            }
            {
                let mut st = inner.lock();
                if st.ended() {
                    return Ok(());
                }
                if n == 0 {
                    if remaining.is_some_and(|r| r > 0) {
                        drop(st);
                        return Err(ERR_CONTENT_LENGTH_MISMATCH);
                    }
                    st.end = true;
                    st.stream = None;
                } else {
                    st.body.extend(&buf[..n]);
                }
            }
            inner.news();
            if n == 0 {
                return Ok(());
            }
        }
    }

    /// A socket error: the request's own when it was cancelled meanwhile (the cancel shut the socket), else `net`.
    fn gone(&self, net: c_int) -> c_int {
        self.inner.lock().error.unwrap_or(net)
    }
}

/// A Location made absolute against the request's URL (enough of RFC 3986 for the tests' servers).
fn absolute(url: &str, origin: &str, location: &str) -> String {
    if location.contains("://") {
        location.to_string()
    } else if let Some(rest) = location.strip_prefix("//") {
        format!("{}//{rest}", &origin[..origin.find("//").unwrap_or(0)])
    } else if location.starts_with('/') {
        format!("{origin}{location}")
    } else {
        let path = url[origin.len()..].split(['?', '#']).next().unwrap_or("/");
        let directory = &path[..path.rfind('/').map_or(0, |i| i + 1)];
        format!("{origin}{}{location}", if directory.is_empty() { "/" } else { directory })
    }
}
