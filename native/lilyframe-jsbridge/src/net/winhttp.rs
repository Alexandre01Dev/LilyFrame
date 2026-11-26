//! Windows' transport: WinHTTP (winhttp.dll, part of the system), synchronous, each request and socket on threads of
//! its own (mod.rs). Its TLS is the system's (SChannel) with the system's certificate validation, never turned off, TLS
//! 1.2 at least; its proxy settings are the system's (automatic proxy). Per request: no cookies (neither sent nor kept),
//! no redirection followed (mod.rs follows them, checking each hop), no authentication of WinHTTP's own (no NTLM,
//! Negotiate or other answer with the user's Windows identity: `WINHTTP_DISABLE_AUTHENTICATION`, audit E1; the page's
//! own `Authorization` header still goes), gzip and deflate decoded. Each response says the address it came from
//! (`WINHTTP_OPTION_CONNECTION_INFO`), which mod.rs checks against the local network before the page sees anything
//! (audit E3).
//!
//! Cancelling (audit E2): WinHTTP gives a closed handle's value to the next handle it opens, in this process's one
//! session, whatever world opens it. So a handle is shared with its cancellation through `Guarded`: its owner calls
//! WinHTTP on it only while it is not cancelled, each call counted; a cancellation closes it at once when no call is
//! under way, else after a short delay (the call it interrupts has begun) unless the call ended meanwhile (its owner then
//! closes it). Once closed, a handle is never used again. What remains: a cancellation in the instant between a call's
//! check and its entry into WinHTTP, delayed 5 ms to let that call begin. WinHTTP's asynchronous mode would close it.

use std::ffi::c_void;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock};

use super::{policy, BodyReader, Cancel, Head, Kind, Message, NetError, Policy, Request, Socket, Url};

type H = *mut c_void;

#[link(name = "winhttp", kind = "raw-dylib")]
unsafe extern "system" {
    fn WinHttpOpen(agent: *const u16, access_type: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> H;
    fn WinHttpConnect(session: H, server: *const u16, port: u16, reserved: u32) -> H;
    fn WinHttpOpenRequest(connect: H, verb: *const u16, object: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> H;
    fn WinHttpSetTimeouts(h: H, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpSetOption(h: H, option: u32, buffer: *const c_void, length: u32) -> i32;
    fn WinHttpQueryOption(h: H, option: u32, buffer: *mut c_void, length: *mut u32) -> i32;
    fn WinHttpAddRequestHeaders(h: H, headers: *const u16, length: u32, modifiers: u32) -> i32;
    fn WinHttpSendRequest(h: H, headers: *const u16, headers_length: u32, optional: *const c_void, optional_length: u32, total: u32, context: usize) -> i32;
    fn WinHttpWriteData(h: H, buffer: *const c_void, length: u32, written: *mut u32) -> i32;
    fn WinHttpReceiveResponse(h: H, reserved: *mut c_void) -> i32;
    fn WinHttpQueryHeaders(h: H, level: u32, name: *const u16, buffer: *mut c_void, length: *mut u32, index: *mut u32) -> i32;
    fn WinHttpQueryDataAvailable(h: H, available: *mut u32) -> i32;
    fn WinHttpReadData(h: H, buffer: *mut c_void, length: u32, read: *mut u32) -> i32;
    fn WinHttpCloseHandle(h: H) -> i32;
    fn WinHttpWebSocketCompleteUpgrade(request: H, context: usize) -> H;
    fn WinHttpWebSocketSend(ws: H, kind: u32, buffer: *const c_void, length: u32) -> u32;
    fn WinHttpWebSocketReceive(ws: H, buffer: *mut c_void, length: u32, read: *mut u32, kind: *mut u32) -> u32;
    fn WinHttpWebSocketShutdown(ws: H, status: u16, reason: *const c_void, length: u32) -> u32;
    fn WinHttpWebSocketQueryCloseStatus(ws: H, status: *mut u16, reason: *mut c_void, length: u32, consumed: *mut u32) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
}

const ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
const ACCESS_TYPE_AUTOMATIC_PROXY: u32 = 4;
const FLAG_SECURE: u32 = 0x0080_0000;
const FLAG_ESCAPE_DISABLE: u32 = 0x40;
const FLAG_ESCAPE_DISABLE_QUERY: u32 = 0x80;
const OPTION_RECEIVE_TIMEOUT: u32 = 6;
const OPTION_RECEIVE_RESPONSE_TIMEOUT: u32 = 7;
const OPTION_DISABLE_FEATURE: u32 = 63;
const DISABLE_COOKIES: u32 = 0x1;
const DISABLE_REDIRECTS: u32 = 0x2;
const DISABLE_AUTHENTICATION: u32 = 0x4;
const OPTION_AUTOLOGON_POLICY: u32 = 77;
const AUTOLOGON_SECURITY_LEVEL_HIGH: u32 = 2;
const OPTION_SECURE_PROTOCOLS: u32 = 84;
const SECURE_PROTOCOL_TLS1_2: u32 = 0x800;
const SECURE_PROTOCOL_TLS1_3: u32 = 0x2000;
const OPTION_CONNECTION_INFO: u32 = 93;
const OPTION_UPGRADE_TO_WEB_SOCKET: u32 = 114;
const OPTION_DECOMPRESSION: u32 = 118;
const DECOMPRESSION_FLAG_ALL: u32 = 3;
const OPTION_ENABLE_HTTP_PROTOCOL: u32 = 133;
const PROTOCOL_FLAG_HTTP2: u32 = 1;
const ADDREQ_FLAG_ADD: u32 = 0x2000_0000;
const QUERY_STATUS_CODE: u32 = 19;
const QUERY_STATUS_TEXT: u32 = 20;
const QUERY_RAW_HEADERS_CRLF: u32 = 22;
const QUERY_FLAG_NUMBER: u32 = 0x2000_0000;
const WS_BINARY_MESSAGE: u32 = 0;
const WS_BINARY_FRAGMENT: u32 = 1;
const WS_UTF8_MESSAGE: u32 = 2;
const WS_UTF8_FRAGMENT: u32 = 3;
const WS_CLOSE: u32 = 4;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// An owned WinHTTP handle, closed when dropped (a connection's: no other thread ever uses it).
struct Handle(usize);

impl Drop for Handle {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: a handle WinHTTP gave and nothing else closes.
            unsafe { WinHttpCloseHandle(self.0 as H) };
        }
    }
}

impl Handle {
    fn release(mut self) -> usize {
        std::mem::replace(&mut self.0, 0)
    }
}

/// How long a cancellation lets a call under way enter WinHTTP before it closes the call's handle (audit E2's remaining
/// instant: a thread preempted longer than this between its check and its call could still reach a reused handle).
const GRACE: std::time::Duration = std::time::Duration::from_millis(50);

/// A request's or socket's handle shared with its cancellation (see the module's documentation).
pub(super) struct Guarded {
    state: Mutex<GuardState>,
    #[cfg(test)]
    tag: String,
    #[cfg(test)]
    path: String,
}

struct GuardState {
    handle: usize,
    calls: u32,
    cancelled: bool,
}

impl Guarded {
    fn new(handle: usize) -> Arc<Guarded> {
        Arc::new(Guarded {
            state: Mutex::new(GuardState { handle, calls: 0, cancelled: false }),
            #[cfg(test)]
            tag: TEST_TAG.with(|t| t.borrow().clone()),
            #[cfg(test)]
            path: TEST_PATH.with(|p| p.borrow().clone()),
        })
    }

    /// Runs `f` on the handle, counted as a call under way; None once cancelled (the handle is not touched).
    fn call<R>(&self, f: impl FnOnce(H) -> R) -> Option<R> {
        let h = {
            let mut s = self.state.lock().unwrap();
            if s.cancelled || s.handle == 0 {
                return None;
            }
            s.calls += 1;
            s.handle
        };
        #[cfg(test)]
        test_pause(h);
        let r = f(h as H);
        let mut s = self.state.lock().unwrap();
        s.calls -= 1;
        #[cfg(test)]
        if s.handle == 0 && s.calls == 0 {
            test_late_returned(h, &self.tag);
        }
        if s.cancelled && s.calls == 0 && s.handle != 0 {
            #[cfg(test)]
            test_note(&self.tag, "closed-by-call", s.handle);
            // SAFETY: the call that held it is over and no other starts: closed once, here.
            unsafe { WinHttpCloseHandle(std::mem::replace(&mut s.handle, 0) as H) };
        }
        Some(r)
    }

    /// From any thread: no call starts any more; the handle is closed now when no call is under way, else after `GRACE`
    /// (the call has entered WinHTTP, which the close interrupts) unless that call ended first and closed it.
    fn cancel(&self) {
        {
            let mut s = self.state.lock().unwrap();
            s.cancelled = true;
            if s.handle == 0 {
                return;
            }
            if s.calls == 0 {
                #[cfg(test)]
                test_note(&self.tag, "closed", s.handle);
                // SAFETY: nobody is in or about to enter a call on it (calls start under this lock).
                unsafe { WinHttpCloseHandle(std::mem::replace(&mut s.handle, 0) as H) };
                return;
            }
        }
        std::thread::sleep(GRACE);
        let mut s = self.state.lock().unwrap();
        if s.handle != 0 {
            #[cfg(test)]
            if s.calls > 0 {
                test_closed_under_call(s.handle, &self.tag, &self.path);
            }
            // SAFETY: interrupts the call under way (WinHTTP's documented cancellation); closed once.
            unsafe { WinHttpCloseHandle(std::mem::replace(&mut s.handle, 0) as H) };
        }
    }

    /// Whether a cancellation came (the handle is gone or going).
    fn cancelled(&self) -> bool {
        self.state.lock().unwrap().cancelled
    }
}

impl Drop for Guarded {
    fn drop(&mut self) {
        let s = self.state.get_mut().unwrap();
        if s.handle != 0 {
            // SAFETY: the last owner: no call can be under way.
            unsafe { WinHttpCloseHandle(std::mem::replace(&mut s.handle, 0) as H) };
        }
    }
}

/// The process's WinHTTP session (thread-safe, shared by every world).
fn session() -> Result<usize, NetError> {
    static SESSION: OnceLock<usize> = OnceLock::new();
    let s = *SESSION.get_or_init(|| unsafe {
        let agent = wide("LilyFrame/1.0");
        let mut s = WinHttpOpen(agent.as_ptr(), ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0);
        if s.is_null() {
            // Before Windows 8.1.
            s = WinHttpOpen(agent.as_ptr(), ACCESS_TYPE_DEFAULT_PROXY, std::ptr::null(), std::ptr::null(), 0);
        }
        if !s.is_null() {
            // Best effort: HTTP/2 where the server has it; gzip and deflate decoded by the system.
            let http2 = PROTOCOL_FLAG_HTTP2;
            WinHttpSetOption(s, OPTION_ENABLE_HTTP_PROTOCOL, (&http2 as *const u32).cast(), 4);
            let decompress = DECOMPRESSION_FLAG_ALL;
            WinHttpSetOption(s, OPTION_DECOMPRESSION, (&decompress as *const u32).cast(), 4);
            // TLS 1.2 at least (1.3 where the system has it); a system that takes neither gets no network (audit F7).
            let mut tls = SECURE_PROTOCOL_TLS1_2 | SECURE_PROTOCOL_TLS1_3;
            if WinHttpSetOption(s, OPTION_SECURE_PROTOCOLS, (&tls as *const u32).cast(), 4) == 0 {
                tls = SECURE_PROTOCOL_TLS1_2;
                if WinHttpSetOption(s, OPTION_SECURE_PROTOCOLS, (&tls as *const u32).cast(), 4) == 0 {
                    WinHttpCloseHandle(s);
                    s = std::ptr::null_mut();
                }
            }
            #[cfg(test)]
            SESSION_TLS.store(tls, std::sync::atomic::Ordering::SeqCst);
        }
        s as usize
    });
    if s == 0 {
        return Err(NetError::new(Kind::Network, "NetworkError: WinHTTP could not start"));
    }
    Ok(s)
}

/// A WinHTTP error as the page sees it, naming only the origin.
fn error(code: u32, origin: &str, cancel: Option<&Cancel>) -> NetError {
    if cancel.is_some_and(Cancel::timed_out) {
        return NetError::new(Kind::Timeout, format!("NetworkError: {origin}: timed out"));
    }
    if cancel.is_some_and(Cancel::is_cancelled) || code == 12017 {
        return NetError::new(Kind::Aborted, format!("AbortError: {origin}: the request was aborted"));
    }
    let (kind, what) = match code {
        12002 => (Kind::Timeout, "timed out"),
        12007 => (Kind::Network, "the name does not resolve"),
        12029 => (Kind::Network, "could not connect"),
        12030 | 12031 | 12032 => (Kind::Network, "the connection was closed"),
        12152 => (Kind::Network, "the server's response is malformed"),
        12037 | 12038 | 12044 | 12045 | 12057 | 12157 | 12169 | 12175 | 12179 => (Kind::Tls, "TLS failed (the server's certificate is not trusted, or the handshake failed)"),
        _ => (Kind::Network, "network error"),
    };
    NetError::new(kind, format!("NetworkError: {origin}: {what} (WinHTTP {code})"))
}

/// A connection and a request on it, not sent yet.
fn open(url: &Url, method: &str, connect_ms: u32, idle_ms: u32) -> Result<(Handle, Handle), NetError> {
    let origin = url.origin();
    let session = session()?;
    unsafe {
        let host = wide(&connect_host(url));
        let connect = Handle(WinHttpConnect(session as H, host.as_ptr(), url.port, 0) as usize);
        if connect.0 == 0 {
            return Err(error(GetLastError(), &origin, None));
        }
        #[cfg(test)]
        test_opened(connect.0, "connect");
        let verb = wide(method);
        let path = wide(&url.path);
        let flags = FLAG_ESCAPE_DISABLE | FLAG_ESCAPE_DISABLE_QUERY | if url.secure() { FLAG_SECURE } else { 0 };
        let request = Handle(WinHttpOpenRequest(connect.0 as H, verb.as_ptr(), path.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), flags) as usize);
        if request.0 == 0 {
            return Err(error(GetLastError(), &origin, None));
        }
        #[cfg(test)]
        test_opened(request.0, "request");
        let r = request.0 as H;
        let ms = |v: u32| v.min(i32::MAX as u32) as i32;
        WinHttpSetTimeouts(r, ms(connect_ms), ms(connect_ms), ms(idle_ms), ms(idle_ms));
        // The wait for the response's head too (its own timeout, 90 s otherwise).
        let head_ms = idle_ms;
        WinHttpSetOption(r, OPTION_RECEIVE_RESPONSE_TIMEOUT, (&head_ms as *const u32).cast(), 4);
        let disable = DISABLE_COOKIES | DISABLE_REDIRECTS | DISABLE_AUTHENTICATION;
        let autologon = AUTOLOGON_SECURITY_LEVEL_HIGH;
        if WinHttpSetOption(r, OPTION_DISABLE_FEATURE, (&disable as *const u32).cast(), 4) == 0
            || WinHttpSetOption(r, OPTION_AUTOLOGON_POLICY, (&autologon as *const u32).cast(), 4) == 0
        {
            return Err(error(GetLastError(), &origin, None));
        }
        Ok((connect, request))
    }
}

/// The name WinHTTP connects to: the URL's host (a test may send a name to the loopback: `test_hooks`).
fn connect_host(url: &Url) -> String {
    #[cfg(test)]
    if let Some(ip) = super::test_hooks::connect_to(&url.host.text()) {
        return ip.to_string();
    }
    url.host.connect_text()
}

fn query_number(request: H, level: u32) -> Option<u32> {
    let mut value = 0u32;
    let mut length = 4u32;
    // SAFETY: a live request (the guard's call); a u32 buffer of its size.
    let ok = unsafe { WinHttpQueryHeaders(request, level | QUERY_FLAG_NUMBER, std::ptr::null(), (&mut value as *mut u32).cast(), &mut length, std::ptr::null_mut()) };
    (ok != 0).then_some(value)
}

fn query_text(request: H, level: u32) -> Option<String> {
    let mut length = 0u32;
    unsafe {
        // The size first (in bytes), then the text.
        WinHttpQueryHeaders(request, level, std::ptr::null(), std::ptr::null_mut(), &mut length, std::ptr::null_mut());
        if length == 0 || length > 1 << 20 {
            return None;
        }
        let mut buf = vec![0u16; length as usize / 2 + 1];
        if WinHttpQueryHeaders(request, level, std::ptr::null(), buf.as_mut_ptr().cast(), &mut length, std::ptr::null_mut()) == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..(length as usize / 2).min(buf.len())]))
    }
}

/// WINHTTP_CONNECTION_INFO (8-byte packing on 64 bits: the size, then two SOCKADDR_STORAGE).
#[repr(C, align(8))]
struct ConnectionInfo {
    size: u32,
    _pad: u32,
    local: [u8; 128],
    remote: [u8; 128],
}

/// The address a request's connection reached (after it was sent).
fn remote_address(request: H) -> Option<IpAddr> {
    let mut info = ConnectionInfo { size: std::mem::size_of::<ConnectionInfo>() as u32, _pad: 0, local: [0; 128], remote: [0; 128] };
    let mut length = std::mem::size_of::<ConnectionInfo>() as u32;
    // SAFETY: a live request; a buffer of the structure's size.
    if unsafe { WinHttpQueryOption(request, OPTION_CONNECTION_INFO, (&mut info as *mut ConnectionInfo).cast(), &mut length) } == 0 {
        return None;
    }
    sockaddr(&info.remote)
}

/// A SOCKADDR_STORAGE's address (AF_INET 2, AF_INET6 23).
fn sockaddr(s: &[u8; 128]) -> Option<IpAddr> {
    match u16::from_le_bytes([s[0], s[1]]) {
        2 => Some(IpAddr::from([s[4], s[5], s[6], s[7]])),
        23 => {
            let mut a = [0u8; 16];
            a.copy_from_slice(&s[8..24]);
            Some(IpAddr::from(a))
        }
        _ => None,
    }
}

/// A request whose handle its cancellation may close (`Guarded`); its connection's handle closed after it.
struct Pending {
    request: Arc<Guarded>,
    cancel: Arc<Cancel>,
    origin: String,
    /// Dropped after `request` (fields drop in order): the connection outlives its request.
    connect: Handle,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.take_closer();
        self.request.cancel();
    }
}

fn pending(connect: Handle, request: Handle, cancel: &Arc<Cancel>, origin: &str) -> Result<Pending, NetError> {
    let g = Guarded::new(request.release());
    let p = Pending { request: g.clone(), cancel: cancel.clone(), origin: origin.to_string(), connect };
    if !cancel.set_closer(Box::new(move || g.cancel())) {
        return Err(error(12017, origin, Some(cancel)));
    }
    Ok(p)
}

impl Pending {
    /// One WinHTTP call returning a BOOL: Ok, or its error (WinHTTP's last, read in the call; the cancellation's).
    fn step(&self, f: impl FnOnce(H) -> i32) -> Result<(), NetError> {
        let r = self.request.call(|h| {
            let ok = f(h);
            // SAFETY: a plain system call, right after the one it reports on.
            (ok, if ok == 0 { unsafe { GetLastError() } } else { 0 })
        });
        match r {
            Some((ok, _)) if ok != 0 => Ok(()),
            Some((_, code)) => Err(error(code, &self.origin, Some(&self.cancel))),
            None => Err(error(12017, &self.origin, Some(&self.cancel))),
        }
    }
}

/// Sends the request, its body in pieces (`progress` after each), and reads the response's head and where it came from.
fn exchange(p: &Pending, req: &Request, progress: &mut dyn FnMut(u64, u64), connected: &dyn Fn(Option<IpAddr>) -> Result<(), NetError>) -> Result<Head, NetError> {
    let origin = req.url.origin();
    if !req.headers.is_empty() {
        let text: String = req.headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
        let w = wide(&text);
        // SAFETY: a live request (the guard's); the text lives through the call.
        p.step(|r| unsafe { WinHttpAddRequestHeaders(r, w.as_ptr(), (w.len() - 1) as u32, ADDREQ_FLAG_ADD) })?;
    }
    let total = u32::try_from(req.body.len()).map_err(|_| NetError::new(Kind::TooBig, format!("NetworkError: {origin}: a request body over 4 GB")))?;
    // Each step within its time (mod.rs's watchdog): connecting (WinHTTP's synchronous send waits for the response's
    // first bytes too), then each piece sent, then the head.
    p.cancel.arm(req.connect_timeout_ms.saturating_add(req.idle_timeout_ms));
    // SAFETY: as above.
    p.step(|r| unsafe { WinHttpSendRequest(r, std::ptr::null(), 0, std::ptr::null(), 0, total, 0) })?;
    // Connected: where to is checked before the body goes (audit E3; the request's line and headers are sent already).
    connected(p.request.call(remote_address).flatten())?;
    let mut sent = 0u64;
    for chunk in req.body.chunks(64 << 10) {
        let mut written = 0u32;
        p.cancel.arm(req.idle_timeout_ms);
        // SAFETY: as above; the chunk lives through the call.
        p.step(|r| unsafe { WinHttpWriteData(r, chunk.as_ptr().cast(), chunk.len() as u32, &mut written) })?;
        sent += written as u64;
        progress(sent, total as u64);
    }
    p.cancel.arm(req.idle_timeout_ms);
    // SAFETY: as above.
    p.step(|r| unsafe { WinHttpReceiveResponse(r, std::ptr::null_mut()) })?;
    #[cfg(test)]
    test_note(&p.request.tag, "head", 0);
    let (status, status_text, raw, remote) = p
        .request
        .call(|r| (query_number(r, QUERY_STATUS_CODE).unwrap_or(0), query_text(r, QUERY_STATUS_TEXT).unwrap_or_default(), query_text(r, QUERY_RAW_HEADERS_CRLF).unwrap_or_default(), remote_address(r)))
        .ok_or_else(|| error(12017, &origin, Some(&p.cancel)))?;
    if !(100..=599).contains(&status) {
        return Err(NetError::new(Kind::Network, format!("NetworkError: {origin}: the server's status is out of range")));
    }
    Ok(Head { status: status as u16, status_text, headers: policy::parse_response_headers(&raw), remote })
}

struct Body {
    p: Pending,
}

impl BodyReader for Body {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, NetError> {
        // What has arrived (waiting for something), then that much: a synchronous read of a whole buffer would wait for
        // the buffer to fill, and a stream would come in late.
        let mut available = 0u32;
        // SAFETY: a live request (the guard's).
        self.p.step(|r| unsafe { WinHttpQueryDataAvailable(r, &mut available) })?;
        if available == 0 {
            #[cfg(test)]
            test_note(&self.p.request.tag, "body-end", 0);
            return Ok(0);
        }
        let want = (available as usize).min(buf.len()) as u32;
        let mut read = 0u32;
        // SAFETY: as above; the buffer holds `want` bytes.
        self.p.step(|r| unsafe { WinHttpReadData(r, buf.as_mut_ptr().cast(), want, &mut read) })?;
        #[cfg(test)]
        test_note(&self.p.request.tag, "read", read as usize);
        Ok(read as usize)
    }
}

pub fn send(
    req: &Request,
    cancel: &Arc<Cancel>,
    progress: &mut dyn FnMut(u64, u64),
    connected: &dyn Fn(Option<IpAddr>) -> Result<(), NetError>,
) -> Result<(Head, Box<dyn BodyReader>), NetError> {
    #[cfg(test)]
    TEST_TARGET.with(|t| t.set(req.url.path.contains("lily-pause")));
    #[cfg(test)]
    TEST_TAG.with(|t| *t.borrow_mut() = req.url.path.split_once("lily-trace=").map(|(_, tag)| tag.split('&').next().unwrap_or("").to_string()).unwrap_or_default());
    #[cfg(test)]
    TEST_PATH.with(|p| *p.borrow_mut() = req.url.path.clone());
    let origin = req.url.origin();
    let (connect, request) = open(&req.url, &req.method, req.connect_timeout_ms, req.idle_timeout_ms)?;
    let p = pending(connect, request, cancel, &origin)?;
    let head = exchange(&p, req, progress, connected)?;
    Ok((head, Box::new(Body { p })))
}

pub fn connect_socket(
    url: &Url,
    protocols: &[String],
    policy: &Policy,
    cancel: &Arc<Cancel>,
    connected: &dyn Fn(Option<IpAddr>) -> Result<(), NetError>,
) -> Result<(Arc<dyn Socket>, String, Option<IpAddr>), NetError> {
    let origin = url.origin();
    #[cfg(test)]
    TEST_PATH.with(|p| *p.borrow_mut() = format!("(socket) {}", url.path));
    let (connect, request) = open(url, "GET", policy.connect_timeout_ms, policy.idle_timeout_ms)?;
    // SAFETY: a live request, not sent, used by this thread alone so far.
    if unsafe { WinHttpSetOption(request.0 as H, OPTION_UPGRADE_TO_WEB_SOCKET, std::ptr::null(), 0) } == 0 {
        return Err(error(unsafe { GetLastError() }, &origin, None));
    }
    let mut headers = Vec::new();
    if !protocols.is_empty() {
        headers.push(("Sec-WebSocket-Protocol".to_string(), protocols.join(", ")));
    }
    let req = Request { url: url.clone(), method: "GET".into(), headers, body: Vec::new(), connect_timeout_ms: policy.connect_timeout_ms, idle_timeout_ms: policy.idle_timeout_ms };
    let p = pending(connect, request, cancel, &origin)?;
    let head = exchange(&p, &req, &mut |_, _| {}, connected)?;
    if head.status != 101 {
        return Err(NetError::new(Kind::Network, format!("NetworkError: {origin}: the server did not take the WebSocket (status {})", head.status)));
    }
    let protocol = head.header("sec-websocket-protocol").unwrap_or("").trim().to_string();
    // SAFETY: the request, answered 101; the socket's handle is its own from now on.
    let ws = p.request.call(|r| unsafe { WinHttpWebSocketCompleteUpgrade(r, 0) } as usize).ok_or_else(|| error(12017, &origin, Some(cancel)))?;
    if ws == 0 {
        return Err(error(unsafe { GetLastError() }, &origin, Some(cancel)));
    }
    #[cfg(test)]
    test_opened(ws, "ws");
    // A socket waits for the server as long as it is open (the idle timeout was the handshake's).
    let forever = 0u32;
    // SAFETY: a live socket handle, not yet shared.
    unsafe { WinHttpSetOption(ws as H, OPTION_RECEIVE_TIMEOUT, (&forever as *const u32).cast(), 4) };
    // The request's handle is closed (the socket keeps the connection); the connection's handle goes with the socket.
    let mut p = p;
    let connect = std::mem::replace(&mut p.connect.0, 0);
    drop(p);
    Ok((Arc::new(WinSocket { ws: Guarded::new(ws), _connect: Handle(connect), origin }), protocol, head.remote))
}

struct WinSocket {
    /// Its sender's and receiver's calls counted, so that an abort never leaves one using a closed handle.
    ws: Arc<Guarded>,
    /// Closed after `ws` (fields drop in order).
    _connect: Handle,
    origin: String,
}

impl WinSocket {
    fn check(&self, code: Option<u32>) -> Result<(), NetError> {
        match code {
            Some(0) => Ok(()),
            Some(code) => Err(error(code, &self.origin, None)),
            None => Err(NetError::new(Kind::Network, format!("NetworkError: {}: the connection was closed", self.origin))),
        }
    }
}

/// A buffer for WinHTTP's WebSocket calls: an empty one is null (with its length 0, a non-null pointer is
/// ERROR_INVALID_PARAMETER: an empty message, a close without a reason, would fail the socket).
fn buffer(b: &[u8]) -> *const c_void {
    if b.is_empty() { std::ptr::null() } else { b.as_ptr().cast() }
}

impl Socket for WinSocket {
    fn send(&self, binary: bool, data: &[u8]) -> Result<(), NetError> {
        let kind = if binary { WS_BINARY_MESSAGE } else { WS_UTF8_MESSAGE };
        let length = u32::try_from(data.len()).map_err(|_| NetError::new(Kind::TooBig, format!("NetworkError: {}: a message over 4 GB", self.origin)))?;
        // SAFETY: a socket handle (the guard's); the data lives through the call.
        self.check(self.ws.call(|h| unsafe { WinHttpWebSocketSend(h, kind, buffer(data), length) }))
    }

    fn receive(&self, limit: u64, more: &mut dyn FnMut(usize) -> bool) -> Result<Message, NetError> {
        let mut message = Vec::new();
        let mut buf = vec![0u8; 64 << 10];
        #[cfg(test)]
        let mut held = TestAssembled(0);
        loop {
            // A further fragment: only when the world's budget has room for what this message holds (audit M2, R4).
            if !message.is_empty() && !more(message.len()) {
                return Err(NetError::new(Kind::Aborted, format!("AbortError: {}: the socket was closed", self.origin)));
            }
            let (mut read, mut kind) = (0u32, 0u32);
            // SAFETY: as above; the buffer lives through the call.
            self.check(self.ws.call(|h| unsafe { WinHttpWebSocketReceive(h, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read, &mut kind) }))?;
            if kind == WS_CLOSE {
                let (mut code, mut consumed) = (0u16, 0u32);
                let mut reason = [0u8; 123];
                // SAFETY: as above; a buffer of the largest reason.
                let status = self
                    .ws
                    .call(|h| unsafe { WinHttpWebSocketQueryCloseStatus(h, &mut code, reason.as_mut_ptr().cast(), reason.len() as u32, &mut consumed) })
                    .unwrap_or(1);
                let reason = if status == 0 { String::from_utf8_lossy(&reason[..(consumed as usize).min(123)]).into_owned() } else { String::new() };
                return Ok(Message::Close(if status == 0 { code } else { 1005 }, reason));
            }
            message.extend_from_slice(&buf[..read as usize]);
            #[cfg(test)]
            held.grow(read as usize);
            if message.len() as u64 > limit {
                return Err(NetError::new(Kind::TooBig, format!("NetworkError: {}: a message larger than the 'net' capability allows ({limit} bytes)", self.origin)));
            }
            match kind {
                WS_BINARY_MESSAGE => return Ok(Message::Binary(message)),
                WS_UTF8_MESSAGE => {
                    return String::from_utf8(message)
                        .map(Message::Text)
                        .map_err(|_| NetError::new(Kind::Network, format!("NetworkError: {}: a text message that is not UTF-8", self.origin)));
                }
                WS_BINARY_FRAGMENT | WS_UTF8_FRAGMENT => {}
                _ => return Err(NetError::new(Kind::Network, format!("NetworkError: {}: an unknown frame", self.origin))),
            }
        }
    }

    fn shutdown(&self, code: u16, reason: &str) -> Result<(), NetError> {
        let reason = reason.as_bytes();
        // SAFETY: as above; the reason lives through the call (mod.rs gives at most 123 bytes, whole characters).
        self.check(self.ws.call(|h| unsafe { WinHttpWebSocketShutdown(h, code, buffer(reason), reason.len().min(123) as u32) }))
    }

    fn abort(&self) {
        self.ws.cancel();
    }

    fn aborted(&self) -> bool {
        self.ws.cancelled()
    }
}

impl Drop for WinSocket {
    fn drop(&mut self) {
        self.ws.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cancelled handle is never given to a call again, and is closed once (audit E2).
    #[test]
    fn a_cancelled_handle_is_never_used_again() {
        let s = session().unwrap();
        let host = wide("127.0.0.1");
        // SAFETY: plain WinHTTP calls on handles made here.
        let connect = Handle(unsafe { WinHttpConnect(s as H, host.as_ptr(), 9, 0) } as usize);
        let verb = wide("GET");
        let path = wide("/");
        let raw = unsafe { WinHttpOpenRequest(connect.0 as H, verb.as_ptr(), path.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0) } as usize;
        let g = Guarded::new(raw);
        assert!(g.call(|_| ()).is_some());
        g.cancel();
        assert!(g.cancelled());
        let mut touched = false;
        assert!(g.call(|_| touched = true).is_none());
        assert!(!touched);
        // A cancel during a call: the call's own end closes it, no later call starts.
        let g = Guarded::new(unsafe { WinHttpOpenRequest(connect.0 as H, verb.as_ptr(), path.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0) } as usize);
        let (g2, g3) = (g.clone(), g.clone());
        let r = g.call(move |_| {
            let canceller = std::thread::spawn(move || g2.cancel());
            // The cancellation came while this call was under way.
            let started = std::time::Instant::now();
            while !g3.cancelled() && started.elapsed() < std::time::Duration::from_secs(10) {
                std::thread::yield_now();
            }
            (1, canceller)
        });
        let (one, canceller) = r.unwrap();
        assert_eq!(one, 1);
        canceller.join().unwrap();
        assert!(g.call(|_| ()).is_none());
        assert_eq!(g.state.lock().unwrap().handle, 0);
    }
}

/// Tests' instrumentation (the audit's counter-verification, R1): on the thread of a request whose path says
/// `lily-pause` (and only there, so the tests beside it are left alone), the next call after `TEST_SKIP` more calls
/// pauses `TEST_PAUSE_MS` between its check and its entry into WinHTTP, as a preempted thread would; its handle is noted.
#[cfg(test)]
pub(crate) static TEST_PAUSE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
#[cfg(test)]
pub(crate) static TEST_SKIP: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
#[cfg(test)]
pub(crate) static TEST_PAUSED: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
thread_local! {
    static TEST_TARGET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The `lily-trace=<tag>` of the request this thread runs (P12's trace), empty for the others.
    static TEST_TAG: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// The path of the request this thread runs (which request a late call came from, which one it may reach).
    static TEST_PATH: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Tests' trace of E2's handles (P12): for a request whose path carries `lily-trace=<tag>`, each value WinHTTP gave it
/// and how each was closed, in order: (tag, event, value, when). Events: `connect`, `request`, `ws` (given), `exposed`
/// (given a value closed under another request's call still under way), `head` (its response's head received), `read`
/// (bytes of its body read: the value is their number), `body-end` (its body read to the end), `closed` (no call under
/// way), `closed-by-call` (by the call under way, at its end), `closed-under-call` (after the grace, a call still
/// counted: it may not have entered WinHTTP yet), `late-returned` (that call's end).
#[cfg(test)]
pub(crate) static TEST_TRACE: std::sync::Mutex<Vec<(String, &'static str, usize, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());
/// Every request's: the values closed under a call still counted, until that call returns; handles given one of them
/// (the residual's exposure), and closes under a counted call.
#[cfg(test)]
static TEST_LATE: std::sync::Mutex<Vec<(usize, String)>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
pub(crate) static TEST_EXPOSED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The first exposures: which request's late call, which request given its value.
#[cfg(test)]
pub(crate) static TEST_EXPOSURES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
pub(crate) static TEST_CLOSED_UNDER_CALL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
fn test_note(tag: &str, event: &'static str, h: usize) {
    if !tag.is_empty() {
        TEST_TRACE.lock().unwrap().push((tag.to_string(), event, h, std::time::Instant::now()));
    }
}

#[cfg(test)]
fn test_opened(h: usize, what: &'static str) {
    let tag = TEST_TAG.with(|t| t.borrow().clone());
    let late = TEST_LATE.lock().unwrap().iter().find(|(v, _)| *v == h).map(|(_, p)| p.clone());
    if let Some(late) = late {
        TEST_EXPOSED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        test_note(&tag, "exposed", h);
        let line = format!("the late call of {late} -> the {what} of {}", TEST_PATH.with(|p| p.borrow().clone()));
        eprintln!("E2 exposed: {line}");
        let mut list = TEST_EXPOSURES.lock().unwrap();
        if list.len() < 64 {
            list.push(line);
        }
    }
    test_note(&tag, what, h);
}

#[cfg(test)]
fn test_closed_under_call(h: usize, tag: &str, path: &str) {
    TEST_CLOSED_UNDER_CALL.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    eprintln!("E2 closed under a call: {path} {h:#x}");
    TEST_LATE.lock().unwrap().push((h, path.to_string()));
    test_note(tag, "closed-under-call", h);
}

#[cfg(test)]
fn test_late_returned(h: usize, tag: &str) {
    let mut late = TEST_LATE.lock().unwrap();
    if let Some(at) = late.iter().position(|(v, _)| *v == h) {
        let (_, path) = late.remove(at);
        drop(late);
        eprintln!("E2 late call returned: {path} {h:#x}");
        test_note(tag, "late-returned", h);
    }
}

#[cfg(test)]
fn test_pause(h: usize) {
    use std::sync::atomic::Ordering::SeqCst;
    if !TEST_TARGET.with(|t| t.get()) {
        return;
    }
    if TEST_PAUSE_MS.load(SeqCst) > 0 && TEST_SKIP.fetch_sub(1, SeqCst) <= 0 {
        let ms = TEST_PAUSE_MS.swap(0, SeqCst);
        if ms > 0 {
            TEST_PAUSED.lock().unwrap().push(h);
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    }
}

/// The bytes of WebSocket messages being received, in every socket of the process, and their peak (audit M2, R4's
/// test: a message's fragments are held only within the world's budget).
#[cfg(test)]
pub(crate) static TEST_ASSEMBLED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEST_ASSEMBLED_PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
struct TestAssembled(usize);

#[cfg(test)]
impl TestAssembled {
    fn grow(&mut self, n: usize) {
        use std::sync::atomic::Ordering::SeqCst;
        self.0 += n;
        let now = TEST_ASSEMBLED.fetch_add(n, SeqCst) + n;
        TEST_ASSEMBLED_PEAK.fetch_max(now, SeqCst);
    }
}

#[cfg(test)]
impl Drop for TestAssembled {
    fn drop(&mut self) {
        TEST_ASSEMBLED.fetch_sub(self.0, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The TLS versions the session took (WinHTTP does not give them back: audit F7's test reads this, and what the
/// system sends on the wire).
#[cfg(test)]
static SESSION_TLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(test)]
pub(crate) fn session_tls_protocols() -> Option<u32> {
    session().ok()?;
    Some(SESSION_TLS.load(std::sync::atomic::Ordering::SeqCst))
}
