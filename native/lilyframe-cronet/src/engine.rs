//! One Cronet engine per process, a thread that runs its callbacks, and requests of one hop.
//!
//! Ownership, as Cronet's C API states it (`cronet.idl`, Chromium 145):
//! - a buffer given to `Cronet_UrlRequest_Read` is Cronet's until `OnReadCompleted` hands it back; Cronet destroys
//!   it itself when the request ends while holding it;
//! - the response info and error passed to a callback belong to the request;
//! - the request, its callback and its upload provider are the binding's, destroyed here after the request's final
//!   callback (`OnSucceeded`, `OnFailed` or `OnCanceled`, exactly one of them) and outside any Cronet frame;
//! - the upload provider runs on the same executor as the callbacks, so its `Close` comes before the final callback.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use crate::api::{self, latin1, Api, Str, P};
use crate::error::{result_name, Error};

/// Bytes held for a reader that is behind before Cronet is asked for more.
const HIGH_WATER: usize = 1 << 20;
/// Reading resumes below this.
const LOW_WATER: usize = HIGH_WATER / 2;
/// The size of each buffer handed to Cronet.
const CHUNK: u64 = 64 << 10;

/// `Cronet_EngineParams_HTTP_CACHE_MODE_DISABLED`.
const HTTP_CACHE_DISABLED: i32 = 0;
/// `Cronet_RESULT_ILLEGAL_STATE_UNEXPECTED_READ`: the buffer was not taken.
const UNEXPECTED_READ: i32 = -209;

static API: OnceLock<&'static Api> = OnceLock::new();

/// The functions of the library this process loaded. Callbacks reach it from here: Cronet calls plain C functions.
fn api() -> &'static Api {
    API.get().expect("an engine exists before any callback")
}

fn set_api(a: &'static Api) -> Result<(), String> {
    let current = *API.get_or_init(|| a);
    if std::ptr::eq(current, a) || current.Cronet_Engine_Create as usize == a.Cronet_Engine_Create as usize {
        Ok(())
    } else {
        Err("another Cronet library is already loaded in this process".to_string())
    }
}

/// One HTTP request, one hop: a redirect comes back as a head and is not followed.
pub struct Request {
    pub url: String,
    pub method: String,
    /// Sent as given, in order. Values are byte strings (each character up to U+00FF is one byte). Cronet's C API
    /// refuses an empty value, and so does `Engine::start`.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// A response's status line and headers.
#[derive(Clone, Debug, PartialEq)]
pub struct Head {
    pub status: u16,
    pub status_text: String,
    /// As the server sent them, names in their case, `Set-Cookie` included; byte strings.
    pub headers: Vec<(String, String)>,
    /// The URL this response is for.
    pub url: String,
    /// ALPN's answer: `h2`, `h3`, `http/1.1`… (empty when Cronet does not say).
    pub protocol: String,
    pub cached: bool,
    /// A redirect's target, absolute: the request ended here, the caller decides what follows.
    pub location: Option<String>,
}

/// Chromium's network: one per process (`Engine::open` again returns another handle on the same library).
pub struct Engine {
    engine: P,
    executor: P,
    version: String,
}

// SAFETY: Cronet's engine and executor are thread-safe objects; this struct only hands their pointers to Cronet.
unsafe impl Send for Engine {}
unsafe impl Sync for Engine {}

impl Engine {
    /// Loads Chromium's library and starts an engine: HTTP/2, QUIC and brotli on, no HTTP cache, and no user agent.
    pub fn open(path: &std::path::Path) -> Result<Engine, String> {
        let api = api::load(path)?;
        Engine::with_api(api).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// An engine over a table already resolved (`testing::api()` in tests).
    pub fn with_api(api: &'static Api) -> Result<Engine, String> {
        set_api(api)?;
        unsafe {
            let params = (api.Cronet_EngineParams_Create)();
            // A refused call returns its result instead of aborting the process.
            (api.Cronet_EngineParams_enable_check_result_set)(params, false);
            (api.Cronet_EngineParams_enable_quic_set)(params, true);
            (api.Cronet_EngineParams_enable_http2_set)(params, true);
            (api.Cronet_EngineParams_enable_brotli_set)(params, true);
            (api.Cronet_EngineParams_http_cache_mode_set)(params, HTTP_CACHE_DISABLED);
            let engine = (api.Cronet_Engine_Create)();
            let started = (api.Cronet_Engine_StartWithParams)(engine, params);
            (api.Cronet_EngineParams_Destroy)(params);
            if started != 0 {
                (api.Cronet_Engine_Destroy)(engine);
                return Err(format!("Cronet's engine did not start: {}", result_name(started)));
            }
            let version = api::string((api.Cronet_Engine_GetVersionString)(engine));
            let executor = start_executor(api)?;
            Ok(Engine { engine, executor, version })
        }
    }

    /// Chromium's version, as the library reports it (`119.0.6045.66@…`).
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Starts one hop. Returns at once; `Call::head` waits for the response.
    pub fn start(&self, req: Request) -> Result<Call, Error> {
        let api = api();
        let url = api::c_string(req.url.into_bytes(), "the URL").map_err(Error::invalid)?;
        let method = api::c_string(req.method.into_bytes(), "the method").map_err(Error::invalid)?;
        let mut headers = Vec::with_capacity(req.headers.len());
        for (name, value) in &req.headers {
            if value.is_empty() {
                return Err(Error::invalid(format!("the header '{name}' has an empty value, which Cronet's C API refuses")));
            }
            let n = api::c_string(api::byte_string(name), "a header's name").map_err(Error::invalid)?;
            let v = api::c_string(api::byte_string(value), "a header's value").map_err(Error::invalid)?;
            headers.push((n, v));
        }
        let has_body = !req.body.is_empty();
        let shared = Arc::new(Shared {
            state: Mutex::new(State { upload: req.body, ..State::default() }),
            changed: Condvar::new(),
        });
        unsafe {
            let params = (api.Cronet_UrlRequestParams_Create)();
            (api.Cronet_UrlRequestParams_http_method_set)(params, method.as_ptr());
            for (n, v) in &headers {
                // The params keep a copy.
                let h = (api.Cronet_HttpHeader_Create)();
                (api.Cronet_HttpHeader_name_set)(h, n.as_ptr());
                (api.Cronet_HttpHeader_value_set)(h, v.as_ptr());
                (api.Cronet_UrlRequestParams_request_headers_add)(params, h);
                (api.Cronet_HttpHeader_Destroy)(h);
            }
            (api.Cronet_UrlRequestParams_disable_cache_set)(params, true);
            let provider = if has_body {
                let p = (api.Cronet_UploadDataProvider_CreateWith)(upload_length, upload_read, upload_rewind, upload_close);
                (api.Cronet_UploadDataProvider_SetClientContext)(p, Arc::into_raw(shared.clone()) as P);
                (api.Cronet_UrlRequestParams_upload_data_provider_set)(params, p);
                (api.Cronet_UrlRequestParams_upload_data_provider_executor_set)(params, self.executor);
                p
            } else {
                std::ptr::null_mut()
            };
            let callback = (api.Cronet_UrlRequestCallback_CreateWith)(on_redirect, on_started, on_read, on_succeeded, on_failed, on_canceled);
            (api.Cronet_UrlRequestCallback_SetClientContext)(callback, Arc::into_raw(shared.clone()) as P);
            let request = (api.Cronet_UrlRequest_Create)();
            {
                let mut st = shared.lock();
                st.request = request;
                st.callback = callback;
                st.provider = provider;
            }
            let init = (api.Cronet_UrlRequest_InitWithParams)(request, self.engine, url.as_ptr(), params, callback, self.executor);
            (api.Cronet_UrlRequestParams_Destroy)(params);
            let started = if init == 0 { (api.Cronet_UrlRequest_Start)(request) } else { init };
            if started != 0 {
                // Nothing was started: no callback will come.
                let mut st = shared.lock();
                st.request = std::ptr::null_mut();
                drop(st);
                destroy(request, callback, provider);
                return Err(Error::result(started, if init != 0 { "the request" } else { "to start the request" }));
            }
        }
        Ok(Call { shared })
    }
}

/// One request in flight. Dropping it cancels what is not finished.
pub struct Call {
    shared: Arc<Shared>,
}

/// Cancels a call from any thread.
#[derive(Clone)]
pub struct Canceller(Arc<Shared>);

impl Canceller {
    pub fn cancel(&self) {
        self.0.cancel();
    }
}

impl Call {
    pub fn canceller(&self) -> Canceller {
        Canceller(self.shared.clone())
    }

    pub fn cancel(&self) {
        self.shared.cancel();
    }

    /// Waits for the response's head, reporting the body sent as it goes (`progress(sent, total)`).
    pub fn head(&mut self, progress: &mut dyn FnMut(u64, u64)) -> Result<Head, Error> {
        let mut st = self.shared.lock();
        let total = st.upload.len() as u64;
        let mut reported = 0;
        loop {
            if st.upload_pos as u64 != reported {
                reported = st.upload_pos as u64;
                drop(st);
                progress(reported, total);
                st = self.shared.lock();
                continue;
            }
            if let Some(head) = st.head.take() {
                return Ok(head);
            }
            if let Some(end) = &st.end {
                return Err(match end {
                    Err(e) => e.clone(),
                    Ok(()) => Error::new(crate::error::ERR_FAILED, "the request ended without a response"),
                });
            }
            st = self.shared.wait(st);
        }
    }

    /// The body, after `head`: `Ok(0)` at its end (and at once after a redirect).
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut st = self.shared.lock();
        loop {
            let front_pos = st.front_pos;
            if let Some(front) = st.chunks.front() {
                let n = buf.len().min(front.len() - front_pos);
                buf[..n].copy_from_slice(&front[front_pos..front_pos + n]);
                let whole = front_pos + n == front.len();
                if whole {
                    st.chunks.pop_front();
                    st.front_pos = 0;
                } else {
                    st.front_pos += n;
                }
                st.buffered -= n;
                if !st.parked.is_null() && st.buffered < LOW_WATER && st.end.is_none() && !st.cancel_sent {
                    let buffer = std::mem::replace(&mut st.parked, std::ptr::null_mut());
                    unsafe { read_into(st.request, buffer) };
                }
                return Ok(n);
            }
            if st.redirect {
                return Ok(0);
            }
            match &st.end {
                Some(Ok(())) => return Ok(0),
                Some(Err(e)) => return Err(e.clone()),
                None => {}
            }
            st = self.shared.wait(st);
        }
    }

    /// Bytes received and not read yet (tests: the reader's lag is bounded).
    pub fn buffered(&self) -> usize {
        self.shared.lock().buffered
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        self.shared.cancel();
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    /// Null once the request ended (it is destroyed on the executor thread after its final callback).
    request: P,
    callback: P,
    provider: P,
    head: Option<Head>,
    chunks: VecDeque<Vec<u8>>,
    front_pos: usize,
    buffered: usize,
    /// A buffer Cronet handed back while the reader is behind.
    parked: P,
    end: Option<Result<(), Error>>,
    redirect: bool,
    cancel_sent: bool,
    upload: Vec<u8>,
    upload_pos: usize,
}

impl Default for State {
    fn default() -> State {
        State {
            request: std::ptr::null_mut(),
            callback: std::ptr::null_mut(),
            provider: std::ptr::null_mut(),
            head: None,
            chunks: VecDeque::new(),
            front_pos: 0,
            buffered: 0,
            parked: std::ptr::null_mut(),
            end: None,
            redirect: false,
            cancel_sent: false,
            upload: Vec::new(),
            upload_pos: 0,
        }
    }
}

// SAFETY: the pointers are Cronet objects, used under the mutex.
unsafe impl Send for State {}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait<'a>(&self, st: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed.wait(st).unwrap_or_else(|e| e.into_inner())
    }

    fn cancel(&self) {
        let mut st = self.lock();
        if st.end.is_none() && !st.cancel_sent && !st.request.is_null() {
            st.cancel_sent = true;
            // Cronet posts OnCanceled to the executor; nothing is called back from here.
            unsafe { (api().Cronet_UrlRequest_Cancel)(st.request) };
        }
    }
}

// ---- The executor: Cronet's callbacks, one at a time, in order, on one thread. ----

struct ExecutorContext {
    jobs: Sender<usize>,
}

thread_local! {
    /// What a callback leaves for after it returned: destroying the request it was called for.
    static AFTER: RefCell<Vec<Box<dyn FnOnce()>>> = RefCell::new(Vec::new());
}

unsafe fn start_executor(api: &'static Api) -> Result<P, String> {
    let (jobs, queue) = channel::<usize>();
    std::thread::Builder::new()
        .name("cronet-callbacks".to_string())
        .spawn(move || {
            for runnable in queue {
                unsafe {
                    (api.Cronet_Runnable_Run)(runnable as P);
                    (api.Cronet_Runnable_Destroy)(runnable as P);
                }
                for after in AFTER.with(|a| std::mem::take(&mut *a.borrow_mut())) {
                    after();
                }
            }
        })
        .map_err(|e| format!("cannot start the callbacks' thread: {e}"))?;
    let executor = unsafe { (api.Cronet_Executor_CreateWith)(execute) };
    let context = Box::into_raw(Box::new(ExecutorContext { jobs }));
    unsafe { (api.Cronet_Executor_SetClientContext)(executor, context as P) };
    Ok(executor)
}

/// Takes the runnable (Cronet may call this while holding its own lock: it only queues).
unsafe extern "C" fn execute(executor: P, runnable: P) {
    let api = api();
    let context = unsafe { &*((api.Cronet_Executor_GetClientContext)(executor) as *const ExecutorContext) };
    if context.jobs.send(runnable as usize).is_err() {
        unsafe { (api.Cronet_Runnable_Destroy)(runnable) };
    }
}

// ---- The request's callbacks (on the executor thread). ----

/// The call's state, from the callback's context: alive until the cleanup after the final callback.
unsafe fn shared_of_callback<'a>(callback: P) -> &'a Shared {
    unsafe { &*((api().Cronet_UrlRequestCallback_GetClientContext)(callback) as *const Shared) }
}

unsafe fn shared_of_provider<'a>(provider: P) -> &'a Shared {
    unsafe { &*((api().Cronet_UploadDataProvider_GetClientContext)(provider) as *const Shared) }
}

unsafe fn read_head(info: P) -> Head {
    let api = api();
    unsafe {
        let count = (api.Cronet_UrlResponseInfo_all_headers_list_size)(info);
        let mut headers = Vec::with_capacity(count as usize);
        for i in 0..count {
            let h = (api.Cronet_UrlResponseInfo_all_headers_list_at)(info, i);
            headers.push((header_string((api.Cronet_HttpHeader_name_get)(h)), header_string((api.Cronet_HttpHeader_value_get)(h))));
        }
        Head {
            status: (api.Cronet_UrlResponseInfo_http_status_code_get)(info).clamp(0, 999) as u16,
            status_text: api::string((api.Cronet_UrlResponseInfo_http_status_text_get)(info)),
            headers,
            url: api::string((api.Cronet_UrlResponseInfo_url_get)(info)),
            protocol: api::string((api.Cronet_UrlResponseInfo_negotiated_protocol_get)(info)),
            cached: (api.Cronet_UrlResponseInfo_was_cached_get)(info),
            location: None,
        }
    }
}

/// A header's bytes as a byte string (fetch's), whatever their encoding.
unsafe fn header_string(s: Str) -> String {
    if s.is_null() {
        return String::new();
    }
    latin1(unsafe { std::ffi::CStr::from_ptr(s) }.to_bytes())
}

/// Hands `buffer` to Cronet for the next chunk; keeps it the binding's if Cronet does not take it.
unsafe fn read_into(request: P, buffer: P) {
    let api = api();
    if unsafe { (api.Cronet_UrlRequest_Read)(request, buffer) } == UNEXPECTED_READ {
        unsafe { (api.Cronet_Buffer_Destroy)(buffer) };
    }
}

unsafe extern "C" fn on_redirect(callback: P, request: P, info: P, location: Str) {
    let shared = unsafe { shared_of_callback(callback) };
    let mut st = shared.lock();
    let mut head = unsafe { read_head(info) };
    head.location = Some(unsafe { api::string(location) });
    st.head = Some(head);
    st.redirect = true;
    if !st.cancel_sent {
        // One hop: the caller follows, or not (its policy, its cookies, its webRequest).
        st.cancel_sent = true;
        unsafe { (api().Cronet_UrlRequest_Cancel)(request) };
    }
    shared.changed.notify_all();
}

unsafe extern "C" fn on_started(callback: P, request: P, info: P) {
    let shared = unsafe { shared_of_callback(callback) };
    let mut st = shared.lock();
    st.head = Some(unsafe { read_head(info) });
    if !st.cancel_sent {
        let api = api();
        unsafe {
            let buffer = (api.Cronet_Buffer_Create)();
            (api.Cronet_Buffer_InitWithAlloc)(buffer, CHUNK);
            read_into(request, buffer);
        }
    }
    shared.changed.notify_all();
}

unsafe extern "C" fn on_read(callback: P, request: P, _info: P, buffer: P, bytes_read: u64) {
    let shared = unsafe { shared_of_callback(callback) };
    let api = api();
    let mut st = shared.lock();
    let n = (bytes_read as usize).min(unsafe { (api.Cronet_Buffer_GetSize)(buffer) } as usize);
    if n > 0 {
        let data = unsafe { std::slice::from_raw_parts((api.Cronet_Buffer_GetData)(buffer) as *const u8, n) };
        st.chunks.push_back(data.to_vec());
        st.buffered += n;
    }
    if st.cancel_sent || st.end.is_some() {
        unsafe { (api.Cronet_Buffer_Destroy)(buffer) };
    } else if st.buffered < HIGH_WATER {
        unsafe { read_into(request, buffer) };
    } else {
        st.parked = buffer;
    }
    shared.changed.notify_all();
}

unsafe extern "C" fn on_succeeded(callback: P, _request: P, _info: P) {
    unsafe { finish(callback, |_| Ok(())) };
}

unsafe extern "C" fn on_failed(callback: P, _request: P, _info: P, error: P) {
    let api = api();
    let e = unsafe {
        let net = (api.Cronet_Error_internal_error_code_get)(error);
        let message = api::string((api.Cronet_Error_message_get)(error));
        let net = if net < 0 { net } else { category_error((api.Cronet_Error_error_code_get)(error)) };
        Error::new(net, message)
    };
    unsafe { finish(callback, move |_| Err(e)) };
}

unsafe extern "C" fn on_canceled(callback: P, _request: P, _info: P) {
    // After a redirect, the cancellation was the binding's own: the hop ended with its head.
    unsafe { finish(callback, |st| if st.redirect { Ok(()) } else { Err(Error::aborted()) }) };
}

/// The request's final callback: records how it ended, then destroys it once the callback has returned.
unsafe fn finish(callback: P, end: impl FnOnce(&State) -> Result<(), Error>) {
    let shared = unsafe { shared_of_callback(callback) };
    let api = api();
    let mut st = shared.lock();
    if st.end.is_none() {
        let e = end(&st);
        st.end = Some(e);
    }
    if !st.parked.is_null() {
        unsafe { (api.Cronet_Buffer_Destroy)(st.parked) };
        st.parked = std::ptr::null_mut();
    }
    let (request, callback, provider) = (st.request as usize, st.callback as usize, st.provider as usize);
    st.request = std::ptr::null_mut();
    st.callback = std::ptr::null_mut();
    st.provider = std::ptr::null_mut();
    shared.changed.notify_all();
    drop(st);
    AFTER.with(|a| a.borrow_mut().push(Box::new(move || unsafe { destroy(request as P, callback as P, provider as P) })));
}

/// Destroys a request's objects and gives back the references their contexts held.
unsafe fn destroy(request: P, callback: P, provider: P) {
    let api = api();
    unsafe {
        if !request.is_null() {
            (api.Cronet_UrlRequest_Destroy)(request);
        }
        if !callback.is_null() {
            drop(Arc::from_raw((api.Cronet_UrlRequestCallback_GetClientContext)(callback) as *const Shared));
            (api.Cronet_UrlRequestCallback_Destroy)(callback);
        }
        if !provider.is_null() {
            drop(Arc::from_raw((api.Cronet_UploadDataProvider_GetClientContext)(provider) as *const Shared));
            (api.Cronet_UploadDataProvider_Destroy)(provider);
        }
    }
}

/// A net error for Cronet's error categories, when the library gives no internal code.
fn category_error(code: i32) -> i32 {
    match code {
        1 => -105, // HOSTNAME_NOT_RESOLVED
        2 => -106, // INTERNET_DISCONNECTED
        3 => -21,  // NETWORK_CHANGED
        4 => -7,   // TIMED_OUT
        5 => -100, // CONNECTION_CLOSED
        6 => -118, // CONNECTION_TIMED_OUT
        7 => -102, // CONNECTION_REFUSED
        8 => -101, // CONNECTION_RESET
        9 => -109, // ADDRESS_UNREACHABLE
        10 => -356, // QUIC_PROTOCOL_FAILED
        _ => -2,
    }
}

// ---- The upload: the request's body, handed to Cronet in the buffers it gives. ----

unsafe extern "C" fn upload_length(provider: P) -> i64 {
    let shared = unsafe { shared_of_provider(provider) };
    shared.lock().upload.len() as i64
}

unsafe extern "C" fn upload_read(provider: P, sink: P, buffer: P) {
    let shared = unsafe { shared_of_provider(provider) };
    let api = api();
    let n = {
        let mut st = shared.lock();
        let room = unsafe { (api.Cronet_Buffer_GetSize)(buffer) } as usize;
        let n = room.min(st.upload.len() - st.upload_pos);
        if n > 0 {
            let to = unsafe { std::slice::from_raw_parts_mut((api.Cronet_Buffer_GetData)(buffer) as *mut u8, n) };
            to.copy_from_slice(&st.upload[st.upload_pos..st.upload_pos + n]);
            st.upload_pos += n;
        }
        shared.changed.notify_all();
        n
    };
    unsafe { (api.Cronet_UploadDataSink_OnReadSucceeded)(sink, n as u64, false) };
}

unsafe extern "C" fn upload_rewind(provider: P, sink: P) {
    let shared = unsafe { shared_of_provider(provider) };
    shared.lock().upload_pos = 0;
    unsafe { (api().Cronet_UploadDataSink_OnRewindSucceeded)(sink) };
}

unsafe extern "C" fn upload_close(_provider: P) {}
