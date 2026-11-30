//! An engine per process and requests of one hop, over `lfnet.h`.
//!
//! The ABI does the hard parts (Chromium's network thread, back-pressure, cancellation from any thread); the binding
//! turns its pull-style calls into blocking ones for a thread that owns a request:
//! - `Call::head` waits for the head, answering what comes before it: the connection to check (the binding always
//!   asks to pause there, `LFNET_REQUEST_PAUSE_ON_CONNECT`) and the upload's progress;
//! - `Call::read` waits for body bytes;
//! - a `Canceller` ends the request from any thread, and outlives the call harmlessly: it shares a lock with the
//!   call's destruction, so it never touches a destroyed request.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};

use crate::api::{self, latin1, lfnet_engine, lfnet_head, lfnet_header, lfnet_request, lfnet_request_options, text, Api};
use crate::error::{net_error_name, Error};

/// Chromium's error for a connection the caller refused (`connected` answered false).
pub const ERR_BLOCKED_BY_CLIENT: i32 = -20;
/// The size of the buffers the library writes its refusals into.
const ERROR_CAPACITY: usize = 512;

static API: OnceLock<&'static Api> = OnceLock::new();

/// One library per process: two copies of Chromium's `//base` in one process would each start their own threads and
/// global state.
fn set_api(a: &'static Api) -> Result<(), String> {
    let current = *API.get_or_init(|| a);
    if std::ptr::eq(current, a) || current.lfnet_abi_version as usize == a.lfnet_abi_version as usize {
        Ok(())
    } else {
        Err("another Chromium network library is already loaded in this process".to_string())
    }
}

/// One HTTP request, one hop: a redirect comes back as a head and is not followed.
pub struct Request {
    pub url: String,
    pub method: String,
    /// Sent as given, in order, empty values included. Values are byte strings (each character up to U+00FF is one
    /// byte).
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
    /// ALPN's answer: `h2`, `h3`, `http/1.1`… (empty when the library does not say).
    pub protocol: String,
    pub cached: bool,
    /// A redirect's target, absolute: the request ended here, the caller decides what follows.
    pub location: Option<String>,
    /// Where the response came from, and whether that address is the server's.
    pub remote: Option<Connected>,
}

/// How a connection's bytes come: Chromium's `net::TransportType`. With the system's proxy settings or a PAC script,
/// the proxy (or none) is chosen per URL, so only this says whose address a `Connected` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// The server's own address.
    Direct,
    /// The proxy's address: the server's is not known.
    Proxy,
    /// The HTTP cache answers: the server's address when the entry was stored.
    Cache,
    /// The HTTP cache answers, for an entry that came through a proxy: the proxy's address.
    CacheFromProxy,
}

impl Via {
    fn of(raw: u8) -> Option<Via> {
        Some(match raw {
            api::LFNET_VIA_DIRECT => Via::Direct,
            api::LFNET_VIA_PROXY => Via::Proxy,
            api::LFNET_VIA_CACHE => Via::Cache,
            api::LFNET_VIA_CACHE_FROM_PROXY => Via::CacheFromProxy,
            _ => return None,
        })
    }

    /// As the service's protocol spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            Via::Direct => "direct",
            Via::Proxy => "proxy",
            Via::Cache => "cache",
            Via::CacheFromProxy => "cache-from-proxy",
        }
    }
}

/// An address a request is connected to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connected {
    pub address: SocketAddr,
    pub via: Via,
}

impl Connected {
    /// The library's endpoint, or None when it names no address or a `via` this binding does not know: the local
    /// network check cannot pass on either.
    pub fn of(endpoint: &api::lfnet_endpoint) -> Option<Connected> {
        Some(Connected { address: endpoint.socket_addr()?, via: Via::of(endpoint.via)? })
    }

    /// The server's own address, unless this is a proxy's.
    pub fn server(&self) -> Option<SocketAddr> {
        matches!(self.via, Via::Direct | Via::Cache).then_some(self.address)
    }
}

/// Chromium's network: a context with its connection pools, QUIC sessions and (later) cache.
pub struct Engine {
    api: &'static Api,
    engine: *mut lfnet_engine,
    version: String,
}

// SAFETY: lfnet's functions may be called from any thread; this struct only hands the engine's pointer to them.
unsafe impl Send for Engine {}
unsafe impl Sync for Engine {}

impl Engine {
    /// Loads Chromium's library and starts an engine with every default: Chromium's protocols and encodings, the
    /// system's proxy, no cache, and no user agent (the ABI has none).
    pub fn open(path: &std::path::Path) -> Result<Engine, String> {
        let api = api::load(path)?;
        Engine::with_api(api).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// An engine over a table already resolved (`testing::api()` in tests).
    pub fn with_api(api: &'static Api) -> Result<Engine, String> {
        let abi = unsafe { (api.lfnet_abi_version)() };
        if abi != api::LFNET_ABI_VERSION {
            return Err(format!("the library speaks lfnet ABI version {abi}, this binding version {}", api::LFNET_ABI_VERSION));
        }
        set_api(api)?;
        let options = api::lfnet_engine_options::default();
        let mut engine = std::ptr::null_mut();
        let mut why = [0u8; ERROR_CAPACITY];
        let started = unsafe { (api.lfnet_engine_create)(&options, &mut engine, why.as_mut_ptr().cast(), why.len()) };
        if started != api::LFNET_OK || engine.is_null() {
            return Err(format!("Chromium's network did not start: {} ({})", api::written(&why), name(api, started)));
        }
        let version = unsafe { api::string((api.lfnet_chromium_version)()) };
        Ok(Engine { api, engine, version })
    }

    /// Chromium's version, as the library reports it (`159.0.8154.34`).
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Starts one hop. Returns at once; `Call::head` waits for the response.
    pub fn start(&self, req: Request) -> Result<Call, Error> {
        let api = self.api;
        let url = api::c_string(req.url.into_bytes(), "the URL").map_err(Error::invalid)?;
        let method = api::c_string(req.method.into_bytes(), "the method").map_err(Error::invalid)?;
        let bytes: Vec<(Vec<u8>, Vec<u8>)> = req.headers.iter().map(|(n, v)| (api::byte_string(n), api::byte_string(v))).collect();
        let headers: Vec<lfnet_header> = bytes
            .iter()
            .map(|(n, v)| lfnet_header { name: n.as_ptr().cast(), name_len: n.len(), value: v.as_ptr().cast(), value_len: v.len() })
            .collect();
        let options = lfnet_request_options {
            size: size_of::<lfnet_request_options>() as u32,
            flags: api::LFNET_REQUEST_PAUSE_ON_CONNECT,
            url: url.as_ptr(),
            method: method.as_ptr(),
            headers: headers.as_ptr(),
            header_count: headers.len(),
            body: req.body.as_ptr().cast(),
            body_len: req.body.len(),
            notify: None,
            notify_context: std::ptr::null_mut(),
        };
        let mut request = std::ptr::null_mut();
        let mut why = [0u8; ERROR_CAPACITY];
        let started = unsafe { (api.lfnet_request_start)(self.engine, &options, &mut request, why.as_mut_ptr().cast(), why.len()) };
        if started != api::LFNET_OK || request.is_null() {
            let why = api::written(&why);
            return Err(Error::new(started, if why.is_empty() { format!("net::{}", name(api, started)) } else { why }));
        }
        Ok(Call { api, request, shared: Arc::new(Mutex::new(Live(request))), head: None })
    }
}

/// Chromium's name of a net error: the library's, else the crate's table, else its number.
fn name(api: &Api, net: i32) -> String {
    let from_library = unsafe { (api.lfnet_error_name)(net) };
    if !from_library.is_null() {
        return unsafe { api::string(from_library) };
    }
    net_error_name(net).map_or_else(|| format!("ERR_{net}"), str::to_string)
}

/// The error a request ended with, worded as Chromium words it (`net::ERR_CONNECTION_REFUSED`).
fn ended(api: &Api, net: i32) -> Error {
    Error::new(net, format!("net::{}", name(api, net)))
}

/// The request while it exists: null once the call destroyed it.
struct Live(*mut lfnet_request);

// SAFETY: the pointer is only used under the mutex, by functions lfnet allows from any thread.
unsafe impl Send for Live {}

/// One hop in flight. Dropping it cancels what has not ended and frees the request.
pub struct Call {
    api: &'static Api,
    request: *mut lfnet_request,
    shared: Arc<Mutex<Live>>,
    head: Option<Head>,
}

// SAFETY: a call is used by one thread at a time (`&mut self` for every wait); lfnet allows any thread.
unsafe impl Send for Call {}

/// Ends a call from another thread. Harmless after the call ended or was dropped.
#[derive(Clone)]
pub struct Canceller {
    api: &'static Api,
    shared: Arc<Mutex<Live>>,
}

impl Canceller {
    pub fn cancel(&self) {
        let live = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        if !live.0.is_null() {
            unsafe { (self.api.lfnet_request_cancel)(live.0) };
        }
    }
}

impl Call {
    pub fn canceller(&self) -> Canceller {
        Canceller { api: self.api, shared: self.shared.clone() }
    }

    pub fn cancel(&self) {
        unsafe { (self.api.lfnet_request_cancel)(self.request) };
    }

    /// Waits for the response's head, the upload's progress reported on the way.
    pub fn head(&mut self, progress: &mut dyn FnMut(u64, u64)) -> Result<Head, Error> {
        self.head_checked(progress, &mut |_| true)
    }

    /// `head`, and before anything is sent, the address connected to: `connected` returning false ends the request
    /// with `ERR_BLOCKED_BY_CLIENT` (the local network check, which defeats DNS rebinding). It is asked again for each
    /// connection the request uses. Through a proxy, the address is the proxy's, and `Connected::via` says so.
    pub fn head_checked(&mut self, progress: &mut dyn FnMut(u64, u64), connected: &mut dyn FnMut(Connected) -> bool) -> Result<Head, Error> {
        if let Some(head) = &self.head {
            return Ok(head.clone());
        }
        let api = self.api;
        loop {
            match unsafe { (api.lfnet_request_wait_head)(self.request, api::LFNET_WAIT_FOREVER) } {
                api::LFNET_OK => break,
                api::LFNET_CONNECTED => {
                    let mut endpoint = api::lfnet_endpoint::default();
                    let known = unsafe { (api.lfnet_request_endpoint)(self.request, &mut endpoint) } == api::LFNET_OK;
                    // An address the library cannot name is refused: the check cannot pass on nothing.
                    let allow = known && Connected::of(&endpoint).is_some_and(&mut *connected);
                    unsafe { (api.lfnet_request_resume)(self.request, if allow { api::LFNET_OK } else { ERR_BLOCKED_BY_CLIENT }) };
                }
                api::LFNET_UPLOAD_PROGRESS => {
                    let (mut sent, mut total) = (0, 0);
                    unsafe { (api.lfnet_request_upload_progress)(self.request, &mut sent, &mut total) };
                    progress(sent, total);
                }
                api::LFNET_PENDING => {}
                net if net < 0 => return Err(ended(api, net)),
                other => return Err(Error::new(crate::error::ERR_FAILED, format!("lfnet_request_wait_head returned {other}"))),
            }
        }
        let raw = unsafe { (api.lfnet_request_head)(self.request) };
        if raw.is_null() {
            return Err(Error::new(crate::error::ERR_FAILED, "the library gave no head after LFNET_OK"));
        }
        let head = unsafe { head_of(&*raw) };
        self.head = Some(head.clone());
        Ok(head)
    }

    /// Reads the body: 0 at its end (at once for a redirect).
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let api = self.api;
        loop {
            let mut got = 0;
            match unsafe { (api.lfnet_request_read)(self.request, buf.as_mut_ptr().cast(), buf.len(), &mut got, api::LFNET_WAIT_FOREVER) } {
                api::LFNET_OK => return Ok(got),
                api::LFNET_PENDING => {}
                net if net < 0 => return Err(ended(api, net)),
                other => return Err(Error::new(crate::error::ERR_FAILED, format!("lfnet_request_read returned {other}"))),
            }
        }
    }

    /// Body bytes received and not read yet (the library holds about 1 MiB at most).
    pub fn buffered(&self) -> usize {
        unsafe { (self.api.lfnet_request_buffered)(self.request) }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        let mut live = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { (self.api.lfnet_request_destroy)(self.request) };
        live.0 = std::ptr::null_mut();
    }
}

/// The head as the crate gives it: header names and values and the status text as byte strings, the URLs as text.
///
/// # Safety
/// `raw` and what it points to are the library's head of a live request.
unsafe fn head_of(raw: &lfnet_head) -> Head {
    let bytes = |b: &api::lfnet_bytes| unsafe { b.get() };
    let headers = if raw.headers.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(raw.headers, raw.header_count) } };
    let header = |p: *const std::ffi::c_char, n: usize| if p.is_null() { String::new() } else { latin1(unsafe { std::slice::from_raw_parts(p as *const u8, n) }) };
    Head {
        status: u16::try_from(raw.status).unwrap_or(0),
        status_text: bytes(&raw.status_text).map(latin1).unwrap_or_default(),
        headers: headers.iter().map(|h| (header(h.name, h.name_len), header(h.value, h.value_len))).collect(),
        url: bytes(&raw.url).map(text).unwrap_or_default(),
        protocol: bytes(&raw.protocol).map(text).unwrap_or_default(),
        cached: raw.was_cached != 0,
        location: bytes(&raw.location).map(text),
        remote: Connected::of(&raw.remote),
    }
}
