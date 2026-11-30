//! A stand-in for Chromium's library, for tests of the binding and of its consumers: Cronet's C API, its contract
//! (ownership, callbacks through the app's executor, exactly one final callback, deferred reads), over plain HTTP/1.1
//! on a socket. No TLS, no HTTP/2, no compression: it checks the binding, not Chromium.
//!
//! Nothing chooses it at run time: no variable, no path. Only code calls `testing::api()` or `testing::engine()`.

#![allow(non_snake_case)]

use std::ffi::CString;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use crate::api::{
    Api, CloseFn, ExecuteFn, GetLengthFn, OnCanceledFn, OnFailedFn, OnReadFn, OnRedirectFn, OnStartedFn, OnSucceededFn,
    RewindFn, Str, UploadReadFn, P,
};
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

// ---- What tests check: objects alive, and the engine's parameters. ----

static BUFFERS: AtomicIsize = AtomicIsize::new(0);
static RUNNABLES: AtomicIsize = AtomicIsize::new(0);
static REQUESTS: AtomicIsize = AtomicIsize::new(0);
static CALLBACKS: AtomicIsize = AtomicIsize::new(0);
static PROVIDERS: AtomicIsize = AtomicIsize::new(0);
static HEADERS: AtomicIsize = AtomicIsize::new(0);
static PARAMS: AtomicIsize = AtomicIsize::new(0);

/// Objects created and not destroyed yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Live {
    pub buffers: isize,
    pub runnables: isize,
    pub requests: isize,
    pub callbacks: isize,
    pub providers: isize,
    pub headers: isize,
    pub params: isize,
}

pub fn live() -> Live {
    Live {
        buffers: BUFFERS.load(Ordering::SeqCst),
        runnables: RUNNABLES.load(Ordering::SeqCst),
        requests: REQUESTS.load(Ordering::SeqCst),
        callbacks: CALLBACKS.load(Ordering::SeqCst),
        providers: PROVIDERS.load(Ordering::SeqCst),
        headers: HEADERS.load(Ordering::SeqCst),
        params: PARAMS.load(Ordering::SeqCst),
    }
}

/// The parameters the last engine started with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineParams {
    pub check_result: bool,
    pub quic: bool,
    pub http2: bool,
    pub brotli: bool,
    pub cache_mode: i32,
}

static STARTED_WITH: Mutex<Option<EngineParams>> = Mutex::new(None);

pub fn started_with() -> Option<EngineParams> {
    STARTED_WITH.lock().unwrap().clone()
}

fn up(c: &AtomicIsize) {
    c.fetch_add(1, Ordering::SeqCst);
}

fn down(c: &AtomicIsize) {
    c.fetch_sub(1, Ordering::SeqCst);
}

unsafe fn obj<'a, T>(p: P) -> &'a mut T {
    unsafe { &mut *(p as *mut T) }
}

fn boxed<T>(counter: &AtomicIsize, value: T) -> P {
    up(counter);
    Box::into_raw(Box::new(value)) as P
}

unsafe fn unbox<T>(counter: &AtomicIsize, p: P) {
    down(counter);
    drop(unsafe { Box::from_raw(p as *mut T) });
}

// ---- Buffer. ----

struct Buffer {
    data: Vec<u8>,
}

pub unsafe extern "C" fn Cronet_Buffer_Create() -> P {
    boxed(&BUFFERS, Buffer { data: Vec::new() })
}

pub unsafe extern "C" fn Cronet_Buffer_Destroy(b: P) {
    unsafe { unbox::<Buffer>(&BUFFERS, b) }
}

pub unsafe extern "C" fn Cronet_Buffer_InitWithAlloc(b: P, size: u64) {
    unsafe { obj::<Buffer>(b) }.data = vec![0; size as usize];
}

pub unsafe extern "C" fn Cronet_Buffer_GetSize(b: P) -> u64 {
    unsafe { obj::<Buffer>(b) }.data.len() as u64
}

pub unsafe extern "C" fn Cronet_Buffer_GetData(b: P) -> P {
    unsafe { obj::<Buffer>(b) }.data.as_mut_ptr() as P
}

// ---- Runnable and Executor: Cronet hands the app runnables through the app's executor. ----

struct Runnable {
    run: Option<Box<dyn FnOnce() + Send>>,
}

pub unsafe extern "C" fn Cronet_Runnable_Run(r: P) {
    if let Some(run) = unsafe { obj::<Runnable>(r) }.run.take() {
        run();
    }
}

pub unsafe extern "C" fn Cronet_Runnable_Destroy(r: P) {
    unsafe { unbox::<Runnable>(&RUNNABLES, r) }
}

struct Executor {
    execute: ExecuteFn,
    context: P,
}

pub unsafe extern "C" fn Cronet_Executor_CreateWith(execute: ExecuteFn) -> P {
    Box::into_raw(Box::new(Executor { execute, context: std::ptr::null_mut() })) as P
}

pub unsafe extern "C" fn Cronet_Executor_Destroy(e: P) {
    drop(unsafe { Box::from_raw(e as *mut Executor) });
}

pub unsafe extern "C" fn Cronet_Executor_SetClientContext(e: P, context: P) {
    unsafe { obj::<Executor>(e) }.context = context;
}

pub unsafe extern "C" fn Cronet_Executor_GetClientContext(e: P) -> P {
    unsafe { obj::<Executor>(e) }.context
}

/// Posts `run` to the app's executor, as Cronet does with every callback.
fn post(executor: usize, run: impl FnOnce() + Send + 'static) {
    let r = boxed(&RUNNABLES, Runnable { run: Some(Box::new(run)) });
    let e = unsafe { obj::<Executor>(executor as P) };
    unsafe { (e.execute)(executor as P, r) };
}

// ---- Engine. ----

struct FakeEngine {
    version: CString,
}

struct FakeEngineParams {
    params: EngineParams,
}

pub unsafe extern "C" fn Cronet_Engine_Create() -> P {
    Box::into_raw(Box::new(FakeEngine { version: CString::new(VERSION).unwrap() })) as P
}

pub unsafe extern "C" fn Cronet_Engine_Destroy(e: P) {
    drop(unsafe { Box::from_raw(e as *mut FakeEngine) });
}

pub unsafe extern "C" fn Cronet_Engine_StartWithParams(_e: P, params: P) -> i32 {
    *STARTED_WITH.lock().unwrap() = Some(unsafe { obj::<FakeEngineParams>(params) }.params.clone());
    0
}

pub unsafe extern "C" fn Cronet_Engine_GetVersionString(e: P) -> Str {
    unsafe { obj::<FakeEngine>(e) }.version.as_ptr()
}

pub unsafe extern "C" fn Cronet_EngineParams_Create() -> P {
    // Cronet's defaults.
    let params = EngineParams { check_result: true, quic: true, http2: true, brotli: false, cache_mode: 0 };
    boxed(&PARAMS, FakeEngineParams { params })
}

pub unsafe extern "C" fn Cronet_EngineParams_Destroy(p: P) {
    unsafe { unbox::<FakeEngineParams>(&PARAMS, p) }
}

pub unsafe extern "C" fn Cronet_EngineParams_enable_check_result_set(p: P, v: bool) {
    unsafe { obj::<FakeEngineParams>(p) }.params.check_result = v;
}

pub unsafe extern "C" fn Cronet_EngineParams_enable_quic_set(p: P, v: bool) {
    unsafe { obj::<FakeEngineParams>(p) }.params.quic = v;
}

pub unsafe extern "C" fn Cronet_EngineParams_enable_http2_set(p: P, v: bool) {
    unsafe { obj::<FakeEngineParams>(p) }.params.http2 = v;
}

pub unsafe extern "C" fn Cronet_EngineParams_enable_brotli_set(p: P, v: bool) {
    unsafe { obj::<FakeEngineParams>(p) }.params.brotli = v;
}

pub unsafe extern "C" fn Cronet_EngineParams_http_cache_mode_set(p: P, v: i32) {
    unsafe { obj::<FakeEngineParams>(p) }.params.cache_mode = v;
}

// ---- HttpHeader. ----

struct Header {
    name: CString,
    value: CString,
}

impl Header {
    fn new(name: &[u8], value: &[u8]) -> Header {
        let c = |b: &[u8]| CString::new(b.iter().copied().filter(|&b| b != 0).collect::<Vec<u8>>()).unwrap();
        Header { name: c(name), value: c(value) }
    }
}

pub unsafe extern "C" fn Cronet_HttpHeader_Create() -> P {
    boxed(&HEADERS, Header::new(b"", b""))
}

pub unsafe extern "C" fn Cronet_HttpHeader_Destroy(h: P) {
    unsafe { unbox::<Header>(&HEADERS, h) }
}

pub unsafe extern "C" fn Cronet_HttpHeader_name_set(h: P, s: Str) {
    unsafe { obj::<Header>(h) }.name = unsafe { std::ffi::CStr::from_ptr(s) }.to_owned();
}

pub unsafe extern "C" fn Cronet_HttpHeader_value_set(h: P, s: Str) {
    unsafe { obj::<Header>(h) }.value = unsafe { std::ffi::CStr::from_ptr(s) }.to_owned();
}

pub unsafe extern "C" fn Cronet_HttpHeader_name_get(h: P) -> Str {
    unsafe { obj::<Header>(h) }.name.as_ptr()
}

pub unsafe extern "C" fn Cronet_HttpHeader_value_get(h: P) -> Str {
    unsafe { obj::<Header>(h) }.value.as_ptr()
}

// ---- UrlRequestParams. ----

struct Params {
    method: Vec<u8>,
    headers: Vec<(Vec<u8>, Vec<u8>)>,
    disable_cache: bool,
    provider: usize,
    upload_executor: usize,
}

pub unsafe extern "C" fn Cronet_UrlRequestParams_Create() -> P {
    boxed(&PARAMS, Params { method: b"GET".to_vec(), headers: Vec::new(), disable_cache: false, provider: 0, upload_executor: 0 })
}

pub unsafe extern "C" fn Cronet_UrlRequestParams_Destroy(p: P) {
    unsafe { unbox::<Params>(&PARAMS, p) }
}

pub unsafe extern "C" fn Cronet_UrlRequestParams_http_method_set(p: P, s: Str) {
    unsafe { obj::<Params>(p) }.method = unsafe { std::ffi::CStr::from_ptr(s) }.to_bytes().to_vec();
}

pub unsafe extern "C" fn Cronet_UrlRequestParams_request_headers_add(p: P, h: P) {
    let h = unsafe { obj::<Header>(h) };
    unsafe { obj::<Params>(p) }.headers.push((h.name.as_bytes().to_vec(), h.value.as_bytes().to_vec()));
}

pub unsafe extern "C" fn Cronet_UrlRequestParams_disable_cache_set(p: P, v: bool) {
    unsafe { obj::<Params>(p) }.disable_cache = v;
}

pub unsafe extern "C" fn Cronet_UrlRequestParams_upload_data_provider_set(p: P, v: P) {
    unsafe { obj::<Params>(p) }.provider = v as usize;
}

pub unsafe extern "C" fn Cronet_UrlRequestParams_upload_data_provider_executor_set(p: P, v: P) {
    unsafe { obj::<Params>(p) }.upload_executor = v as usize;
}

// ---- UrlRequestCallback and UploadDataProvider: the app's. ----

struct Callback {
    on_redirect: OnRedirectFn,
    on_started: OnStartedFn,
    on_read: OnReadFn,
    on_succeeded: OnSucceededFn,
    on_failed: OnFailedFn,
    on_canceled: OnCanceledFn,
    context: P,
}

pub unsafe extern "C" fn Cronet_UrlRequestCallback_CreateWith(
    on_redirect: OnRedirectFn,
    on_started: OnStartedFn,
    on_read: OnReadFn,
    on_succeeded: OnSucceededFn,
    on_failed: OnFailedFn,
    on_canceled: OnCanceledFn,
) -> P {
    boxed(&CALLBACKS, Callback { on_redirect, on_started, on_read, on_succeeded, on_failed, on_canceled, context: std::ptr::null_mut() })
}

pub unsafe extern "C" fn Cronet_UrlRequestCallback_Destroy(c: P) {
    unsafe { unbox::<Callback>(&CALLBACKS, c) }
}

pub unsafe extern "C" fn Cronet_UrlRequestCallback_SetClientContext(c: P, context: P) {
    unsafe { obj::<Callback>(c) }.context = context;
}

pub unsafe extern "C" fn Cronet_UrlRequestCallback_GetClientContext(c: P) -> P {
    unsafe { obj::<Callback>(c) }.context
}

struct Provider {
    get_length: GetLengthFn,
    read: UploadReadFn,
    rewind: RewindFn,
    close: CloseFn,
    context: P,
}

pub unsafe extern "C" fn Cronet_UploadDataProvider_CreateWith(get_length: GetLengthFn, read: UploadReadFn, rewind: RewindFn, close: CloseFn) -> P {
    boxed(&PROVIDERS, Provider { get_length, read, rewind, close, context: std::ptr::null_mut() })
}

pub unsafe extern "C" fn Cronet_UploadDataProvider_Destroy(p: P) {
    unsafe { unbox::<Provider>(&PROVIDERS, p) }
}

pub unsafe extern "C" fn Cronet_UploadDataProvider_SetClientContext(p: P, context: P) {
    unsafe { obj::<Provider>(p) }.context = context;
}

pub unsafe extern "C" fn Cronet_UploadDataProvider_GetClientContext(p: P) -> P {
    unsafe { obj::<Provider>(p) }.context
}

// ---- UploadDataSink: Cronet's, given to the provider's Read. ----

enum SinkEvent {
    Read(u64),
    Error(String),
}

struct Sink {
    events: Sender<SinkEvent>,
}

pub unsafe extern "C" fn Cronet_UploadDataSink_OnReadSucceeded(s: P, n: u64, _final_chunk: bool) {
    let _ = unsafe { obj::<Sink>(s) }.events.send(SinkEvent::Read(n));
}

pub unsafe extern "C" fn Cronet_UploadDataSink_OnReadError(s: P, message: Str) {
    let m = unsafe { crate::api::string(message) };
    let _ = unsafe { obj::<Sink>(s) }.events.send(SinkEvent::Error(m));
}

pub unsafe extern "C" fn Cronet_UploadDataSink_OnRewindSucceeded(_s: P) {}

pub unsafe extern "C" fn Cronet_UploadDataSink_OnRewindError(s: P, message: Str) {
    unsafe { Cronet_UploadDataSink_OnReadError(s, message) }
}

// ---- UrlResponseInfo and Error: the request's. ----

struct Info {
    url: CString,
    status: i32,
    status_text: CString,
    headers: Vec<Header>,
    protocol: CString,
}

pub unsafe extern "C" fn Cronet_UrlResponseInfo_url_get(i: P) -> Str {
    unsafe { obj::<Info>(i) }.url.as_ptr()
}

pub unsafe extern "C" fn Cronet_UrlResponseInfo_http_status_code_get(i: P) -> i32 {
    unsafe { obj::<Info>(i) }.status
}

pub unsafe extern "C" fn Cronet_UrlResponseInfo_http_status_text_get(i: P) -> Str {
    unsafe { obj::<Info>(i) }.status_text.as_ptr()
}

pub unsafe extern "C" fn Cronet_UrlResponseInfo_all_headers_list_size(i: P) -> u32 {
    unsafe { obj::<Info>(i) }.headers.len() as u32
}

pub unsafe extern "C" fn Cronet_UrlResponseInfo_all_headers_list_at(i: P, at: u32) -> P {
    &mut unsafe { obj::<Info>(i) }.headers[at as usize] as *mut Header as P
}

pub unsafe extern "C" fn Cronet_UrlResponseInfo_was_cached_get(_i: P) -> bool {
    false
}

pub unsafe extern "C" fn Cronet_UrlResponseInfo_negotiated_protocol_get(i: P) -> Str {
    unsafe { obj::<Info>(i) }.protocol.as_ptr()
}

struct FakeError {
    code: i32,
    internal: i32,
    message: CString,
}

pub unsafe extern "C" fn Cronet_Error_error_code_get(e: P) -> i32 {
    unsafe { obj::<FakeError>(e) }.code
}

pub unsafe extern "C" fn Cronet_Error_message_get(e: P) -> Str {
    unsafe { obj::<FakeError>(e) }.message.as_ptr()
}

pub unsafe extern "C" fn Cronet_Error_internal_error_code_get(e: P) -> i32 {
    unsafe { obj::<FakeError>(e) }.internal
}

// ---- UrlRequest. ----

struct FakeRequest {
    inner: Arc<Inner>,
}

struct Inner {
    state: Mutex<RequestState>,
    changed: Condvar,
}

#[derive(Default)]
struct RequestState {
    this: usize,
    initialized: bool,
    url: String,
    method: String,
    headers: Vec<(Vec<u8>, Vec<u8>)>,
    provider: usize,
    upload_executor: usize,
    callback: usize,
    executor: usize,
    started: bool,
    /// The final callback is posted (or the request destroyed): nothing else reaches the app.
    done: bool,
    cancelled: bool,
    waiting_on_read: bool,
    read_buffer: usize,
    follow: bool,
    stream: Option<TcpStream>,
    info: usize,
    error: usize,
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, RequestState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub unsafe extern "C" fn Cronet_UrlRequest_Create() -> P {
    let inner = Arc::new(Inner { state: Mutex::new(RequestState::default()), changed: Condvar::new() });
    let p = boxed(&REQUESTS, FakeRequest { inner: inner.clone() });
    inner.lock().this = p as usize;
    p
}

pub unsafe extern "C" fn Cronet_UrlRequest_Destroy(r: P) {
    let request = unsafe { Box::from_raw(r as *mut FakeRequest) };
    down(&REQUESTS);
    let mut st = request.inner.lock();
    if st.started && !st.done {
        st.done = true;
        st.cancelled = true;
        if let Some(s) = &st.stream {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
    if st.read_buffer != 0 {
        unsafe { Cronet_Buffer_Destroy(st.read_buffer as P) };
        st.read_buffer = 0;
    }
    if st.info != 0 {
        drop(unsafe { Box::from_raw(st.info as *mut Info) });
        st.info = 0;
    }
    if st.error != 0 {
        drop(unsafe { Box::from_raw(st.error as *mut FakeError) });
        st.error = 0;
    }
    request.inner.changed.notify_all();
}

fn is_token(s: &[u8]) -> bool {
    !s.is_empty() && s.iter().all(|&c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c))
}

pub unsafe extern "C" fn Cronet_UrlRequest_InitWithParams(r: P, _engine: P, url: Str, params: P, callback: P, executor: P) -> i32 {
    if url.is_null() {
        return -305;
    }
    if params.is_null() {
        return -311;
    }
    if callback.is_null() {
        return -306;
    }
    if executor.is_null() {
        return -307;
    }
    let params = unsafe { obj::<Params>(params) };
    if !is_token(&params.method) {
        return -104;
    }
    // As Chromium: a valid name, and a value neither empty nor broken over lines.
    for (name, value) in &params.headers {
        if !is_token(name) || value.is_empty() || value.iter().any(|&c| c == b'\r' || c == b'\n') {
            return -105;
        }
    }
    let inner = unsafe { obj::<FakeRequest>(r) }.inner.clone();
    let mut st = inner.lock();
    if st.initialized {
        return -206;
    }
    st.initialized = true;
    st.url = unsafe { crate::api::string(url) };
    st.method = String::from_utf8_lossy(&params.method).into_owned();
    st.headers = params.headers.clone();
    st.provider = params.provider;
    st.upload_executor = if params.upload_executor != 0 { params.upload_executor } else { executor as usize };
    st.callback = callback as usize;
    st.executor = executor as usize;
    0
}

pub unsafe extern "C" fn Cronet_UrlRequest_Start(r: P) -> i32 {
    let inner = unsafe { obj::<FakeRequest>(r) }.inner.clone();
    {
        let mut st = inner.lock();
        if !st.initialized {
            return -205;
        }
        if st.started {
            return -204;
        }
        st.started = true;
    }
    std::thread::Builder::new().name("cronet-testing-network".to_string()).spawn(move || network(inner)).unwrap();
    0
}

pub unsafe extern "C" fn Cronet_UrlRequest_Read(r: P, buffer: P) -> i32 {
    let inner = unsafe { obj::<FakeRequest>(r) }.inner.clone();
    let mut st = inner.lock();
    if !st.waiting_on_read {
        return -209;
    }
    st.waiting_on_read = false;
    if st.done {
        unsafe { Cronet_Buffer_Destroy(buffer) };
        return 0;
    }
    st.read_buffer = buffer as usize;
    inner.changed.notify_all();
    0
}

pub unsafe extern "C" fn Cronet_UrlRequest_Cancel(r: P) {
    let inner = unsafe { obj::<FakeRequest>(r) }.inner.clone();
    let mut st = inner.lock();
    if !st.started || st.done {
        return;
    }
    st.cancelled = true;
    if let Some(s) = &st.stream {
        let _ = s.shutdown(Shutdown::Both);
    }
    inner.changed.notify_all();
    finish(&inner, st, Final::Canceled);
}

enum Final {
    Succeeded,
    Failed { code: i32, internal: i32, message: String },
    Canceled,
}

/// Posts the request's one final callback, after the provider's Close (Cronet's order on one executor).
fn finish(inner: &Arc<Inner>, mut st: MutexGuard<'_, RequestState>, how: Final) {
    if st.done {
        return;
    }
    st.done = true;
    if st.provider != 0 {
        let provider = st.provider;
        post(st.upload_executor, move || unsafe {
            let p = obj::<Provider>(provider as P);
            (p.close)(provider as P)
        });
    }
    if let Final::Failed { code, internal, message } = &how {
        let message = CString::new(message.replace('\0', "")).unwrap();
        st.error = Box::into_raw(Box::new(FakeError { code: *code, internal: *internal, message })) as usize;
    }
    let (callback, request, info, error) = (st.callback, st.this, st.info, st.error);
    let executor = st.executor;
    drop(st);
    let _ = inner;
    post(executor, move || unsafe {
        let c = obj::<Callback>(callback as P);
        match how {
            Final::Succeeded => (c.on_succeeded)(callback as P, request as P, info as P),
            Final::Failed { .. } => (c.on_failed)(callback as P, request as P, info as P, error as P),
            Final::Canceled => (c.on_canceled)(callback as P, request as P, info as P),
        }
    });
}

/// Posts a callback that is skipped if the request ended first (Cronet's `IsDone` check); `orphan` runs instead.
fn post_callback(inner: &Arc<Inner>, run: impl FnOnce(&Callback, P, P) + Send + 'static, orphan: impl FnOnce() + Send + 'static) {
    let (executor, i) = (inner.lock().executor, inner.clone());
    post(executor, move || {
        let st = i.lock();
        if st.done {
            drop(st);
            return orphan();
        }
        let (callback, request, info) = (st.callback, st.this, st.info);
        drop(st);
        run(unsafe { obj::<Callback>(callback as P) }, request as P, info as P);
    });
}

fn fail(inner: &Arc<Inner>, code: i32, internal: i32, name: &str) {
    let st = inner.lock();
    finish(inner, st, Final::Failed { code, internal, message: format!("net::{name}") });
}

struct Target {
    host: String,
    port: u16,
    path: String,
    origin: String,
}

fn parse(url: &str) -> Option<Target> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse().ok()?),
        None => (authority.to_string(), 80),
    };
    Some(Target { host, port, path: path.to_string(), origin: format!("http://{authority}") })
}

/// The request's network side, on a thread of its own as on Chromium's network thread.
fn network(inner: Arc<Inner>) {
    let (url, method, headers, provider, upload_executor) = {
        let st = inner.lock();
        (st.url.clone(), st.method.clone(), st.headers.clone(), st.provider, st.upload_executor)
    };
    let Some(target) = parse(&url) else {
        return fail(&inner, 11, -302, "ERR_UNKNOWN_URL_SCHEME");
    };
    let addresses: Vec<_> = match (target.host.as_str(), target.port).to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(_) => return fail(&inner, 1, -105, "ERR_NAME_NOT_RESOLVED"),
    };
    let mut stream = match TcpStream::connect(&addresses[..]) {
        Ok(s) => s,
        Err(_) => return fail(&inner, 7, -102, "ERR_CONNECTION_REFUSED"),
    };
    {
        let mut st = inner.lock();
        if st.cancelled {
            return;
        }
        st.stream = stream.try_clone().ok();
    }

    // The body, through the app's provider on its executor.
    let mut body = Vec::new();
    if provider != 0 {
        let (events, received) = channel();
        let sink = Box::into_raw(Box::new(Sink { events })) as usize;
        let (length_tx, length_rx) = channel();
        post(upload_executor, move || unsafe {
            let p = obj::<Provider>(provider as P);
            let _ = length_tx.send((p.get_length)(provider as P));
        });
        let length = length_rx.recv().unwrap_or(-1);
        let mut failed = None;
        // Rewind first, as Chromium may before a retry: the provider must start over.
        post(upload_executor, move || unsafe {
            let p = obj::<Provider>(provider as P);
            (p.rewind)(provider as P, sink as P)
        });
        while length >= 0 && (body.len() as i64) < length {
            let buffer = unsafe { Cronet_Buffer_Create() } as usize;
            unsafe { Cronet_Buffer_InitWithAlloc(buffer as P, 8192) };
            post(upload_executor, move || unsafe {
                let p = obj::<Provider>(provider as P);
                (p.read)(provider as P, sink as P, buffer as P)
            });
            match received.recv() {
                Ok(SinkEvent::Read(n)) => {
                    let data = &unsafe { obj::<Buffer>(buffer as P) }.data;
                    body.extend_from_slice(&data[..(n as usize).min(data.len())]);
                    unsafe { Cronet_Buffer_Destroy(buffer as P) };
                    if n == 0 {
                        failed = Some("the provider gave less than its length".to_string());
                        break;
                    }
                }
                Ok(SinkEvent::Error(m)) => {
                    unsafe { Cronet_Buffer_Destroy(buffer as P) };
                    failed = Some(m);
                    break;
                }
                Err(_) => {
                    unsafe { Cronet_Buffer_Destroy(buffer as P) };
                    failed = Some("the provider went away".to_string());
                    break;
                }
            }
        }
        // The sink outlives every posted read: the last one answered above.
        drop(unsafe { Box::from_raw(sink as *mut Sink) });
        if failed.is_some() || length < 0 {
            return fail(&inner, 11, -2, "ERR_FAILED");
        }
    }

    let mut request = format!("{method} {} HTTP/1.1\r\nHost: {}:{}\r\n", target.path, target.host, target.port).into_bytes();
    for (name, value) in &headers {
        request.extend_from_slice(name);
        request.extend_from_slice(b": ");
        request.extend_from_slice(value);
        request.extend_from_slice(b"\r\n");
    }
    if provider != 0 || matches!(method.as_str(), "POST" | "PUT" | "PATCH") {
        request.extend_from_slice(format!("Content-Length: {}\r\n", body.len()).as_bytes());
    }
    request.extend_from_slice(b"Connection: close\r\n\r\n");
    request.extend_from_slice(&body);
    if stream.write_all(&request).is_err() {
        return fail(&inner, 8, -101, "ERR_CONNECTION_RESET");
    }

    // The head.
    let mut got = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => {
                if inner.lock().cancelled {
                    return;
                }
                return fail(&inner, 11, -324, "ERR_EMPTY_RESPONSE");
            }
            Ok(n) => got.extend_from_slice(&chunk[..n]),
        }
        if got.len() > 256 << 10 {
            return fail(&inner, 11, -325, "ERR_RESPONSE_HEADERS_TOO_BIG");
        }
    };
    let mut prefix: Vec<u8> = got[end + 4..].to_vec();
    let head = &got[..end];
    let mut lines = head.split(|&b| b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l));
    let status_line = String::from_utf8_lossy(lines.next().unwrap_or(b"")).into_owned();
    let mut parts = status_line.splitn(3, ' ');
    let _version = parts.next();
    let Some(status) = parts.next().and_then(|s| s.parse::<i32>().ok()) else {
        return fail(&inner, 11, -370, "ERR_INVALID_HTTP_RESPONSE");
    };
    let status_text = parts.next().unwrap_or("").to_string();
    let mut response_headers = Vec::new();
    let mut length = None;
    let mut location = None;
    for line in lines {
        if let Some(i) = line.iter().position(|&b| b == b':') {
            let (name, value) = (&line[..i], line[i + 1..].trim_ascii());
            let lower = String::from_utf8_lossy(name).to_ascii_lowercase();
            if lower == "content-length" {
                length = std::str::from_utf8(value).ok().and_then(|v| v.parse::<u64>().ok());
            }
            if lower == "location" {
                location = Some(String::from_utf8_lossy(value).into_owned());
            }
            response_headers.push(Header::new(name, value));
        }
    }
    {
        let mut st = inner.lock();
        if st.done {
            return;
        }
        let info = Info {
            url: CString::new(url.clone()).unwrap(),
            status,
            status_text: CString::new(status_text).unwrap_or_default(),
            headers: response_headers,
            protocol: CString::new("http/1.1").unwrap(),
        };
        st.info = Box::into_raw(Box::new(info)) as usize;
    }

    if (300..400).contains(&status) && status != 304 {
        if let Some(location) = location {
            let absolute = if location.starts_with('/') { format!("{}{location}", target.origin) } else { location };
            let location = CString::new(absolute).unwrap_or_default();
            post_callback(&inner, move |c, request, info| unsafe { (c.on_redirect)(c.context_owner(), request, info, location.as_ptr()) }, || {});
            let mut st = inner.lock();
            while !st.follow && !st.cancelled {
                st = inner.changed.wait(st).unwrap_or_else(|e| e.into_inner());
            }
            if st.cancelled {
                return;
            }
            drop(st);
            return fail(&inner, 11, -11, "ERR_NOT_IMPLEMENTED");
        }
    }

    inner.lock().waiting_on_read = true;
    post_callback(&inner, |c, request, info| unsafe { (c.on_started)(c.context_owner(), request, info) }, || {});
    let mut remaining = length;
    loop {
        let buffer = {
            let mut st = inner.lock();
            while st.read_buffer == 0 && !st.cancelled && !st.done {
                st = inner.changed.wait(st).unwrap_or_else(|e| e.into_inner());
            }
            if st.read_buffer == 0 {
                return;
            }
            std::mem::replace(&mut st.read_buffer, 0)
        };
        let data = &mut unsafe { obj::<Buffer>(buffer as P) }.data;
        let want = data.len().min(remaining.map_or(usize::MAX, |r| r as usize));
        let n = if want == 0 {
            0
        } else if !prefix.is_empty() {
            let n = want.min(prefix.len());
            data[..n].copy_from_slice(&prefix[..n]);
            prefix.drain(..n);
            n
        } else {
            match stream.read(&mut data[..want]) {
                Ok(n) => n,
                Err(_) => {
                    unsafe { Cronet_Buffer_Destroy(buffer as P) };
                    if inner.lock().cancelled {
                        return;
                    }
                    return fail(&inner, 8, -101, "ERR_CONNECTION_RESET");
                }
            }
        };
        if let Some(r) = remaining.as_mut() {
            *r -= n as u64;
        }
        if n == 0 {
            unsafe { Cronet_Buffer_Destroy(buffer as P) };
            if inner.lock().cancelled {
                return;
            }
            if remaining.is_some_and(|r| r > 0) {
                return fail(&inner, 11, -354, "ERR_CONTENT_LENGTH_MISMATCH");
            }
            let st = inner.lock();
            return finish(&inner, st, Final::Succeeded);
        }
        inner.lock().waiting_on_read = true;
        post_callback(
            &inner,
            move |c, request, info| unsafe { (c.on_read)(c.context_owner(), request, info, buffer as P, n as u64) },
            // Cronet destroys a buffer it still holds when the request ended first.
            move || unsafe { Cronet_Buffer_Destroy(buffer as P) },
        );
    }
}

impl Callback {
    /// The callback object itself, as Cronet passes it to each method.
    fn context_owner(&self) -> P {
        self as *const Callback as P
    }
}
