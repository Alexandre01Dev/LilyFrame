//! Windows' transport: WinHTTP (winhttp.dll, part of the system), synchronous, each request and socket on threads of
//! its own (mod.rs). Its TLS is the system's (SChannel) with the system's certificate validation, never turned off;
//! its proxy settings are the system's (automatic proxy). Per request: no cookies (neither sent nor kept), no redirection
//! followed (mod.rs follows them, checking each hop), no automatic Windows logon, gzip and deflate decoded. A request is
//! cancelled by closing its handle from another thread, which WinHTTP documents for synchronous requests.

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use super::{policy, BodyReader, Cancel, Head, Kind, Message, NetError, Policy, Request, Socket, Url};

type H = *mut c_void;

#[link(name = "winhttp", kind = "raw-dylib")]
unsafe extern "system" {
    fn WinHttpOpen(agent: *const u16, access_type: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> H;
    fn WinHttpConnect(session: H, server: *const u16, port: u16, reserved: u32) -> H;
    fn WinHttpOpenRequest(connect: H, verb: *const u16, object: *const u16, version: *const u16, referrer: *const u16, accept: *const *const u16, flags: u32) -> H;
    fn WinHttpSetTimeouts(h: H, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
    fn WinHttpSetOption(h: H, option: u32, buffer: *const c_void, length: u32) -> i32;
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
const OPTION_AUTOLOGON_POLICY: u32 = 77;
const AUTOLOGON_SECURITY_LEVEL_HIGH: u32 = 2;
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

/// An owned WinHTTP handle, closed when dropped.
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
    /// The handle, left to whoever closes it now (a cancellation's closer).
    fn release(mut self) -> usize {
        std::mem::replace(&mut self.0, 0)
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
        }
        s as usize
    });
    if s == 0 {
        return Err(NetError::new(Kind::Network, "NetworkError: WinHTTP could not start"));
    }
    Ok(s)
}

/// The last WinHTTP error as the page sees it, naming only the origin.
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

fn last_error(origin: &str, cancel: Option<&Cancel>) -> NetError {
    // SAFETY: a plain system call.
    error(unsafe { GetLastError() }, origin, cancel)
}

/// A connection and a request on it, not sent yet.
fn open(url: &Url, method: &str, connect_ms: u32, idle_ms: u32) -> Result<(Handle, Handle), NetError> {
    let origin = url.origin();
    let session = session()?;
    unsafe {
        let host = wide(&url.host.connect_text());
        let connect = Handle(WinHttpConnect(session as H, host.as_ptr(), url.port, 0) as usize);
        if connect.0 == 0 {
            return Err(last_error(&origin, None));
        }
        let verb = wide(method);
        let path = wide(&url.path);
        let flags = FLAG_ESCAPE_DISABLE | FLAG_ESCAPE_DISABLE_QUERY | if url.secure() { FLAG_SECURE } else { 0 };
        let request = Handle(WinHttpOpenRequest(connect.0 as H, verb.as_ptr(), path.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), flags) as usize);
        if request.0 == 0 {
            return Err(last_error(&origin, None));
        }
        let r = request.0 as H;
        let ms = |v: u32| v.min(i32::MAX as u32) as i32;
        WinHttpSetTimeouts(r, ms(connect_ms), ms(connect_ms), ms(idle_ms), ms(idle_ms));
        // The wait for the response's head too (its own timeout, 90 s otherwise).
        let head_ms = idle_ms;
        WinHttpSetOption(r, OPTION_RECEIVE_RESPONSE_TIMEOUT, (&head_ms as *const u32).cast(), 4);
        let disable = DISABLE_COOKIES | DISABLE_REDIRECTS;
        let autologon = AUTOLOGON_SECURITY_LEVEL_HIGH;
        if WinHttpSetOption(r, OPTION_DISABLE_FEATURE, (&disable as *const u32).cast(), 4) == 0
            || WinHttpSetOption(r, OPTION_AUTOLOGON_POLICY, (&autologon as *const u32).cast(), 4) == 0
        {
            return Err(last_error(&origin, None));
        }
        Ok((connect, request))
    }
}

fn query_number(request: usize, level: u32) -> Option<u32> {
    let mut value = 0u32;
    let mut length = 4u32;
    // SAFETY: a live request; a u32 buffer of its size.
    let ok = unsafe { WinHttpQueryHeaders(request as H, level | QUERY_FLAG_NUMBER, std::ptr::null(), (&mut value as *mut u32).cast(), &mut length, std::ptr::null_mut()) };
    (ok != 0).then_some(value)
}

fn query_text(request: usize, level: u32, name: Option<&str>) -> Option<String> {
    let name = name.map(wide);
    let name_ptr = name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr());
    let mut length = 0u32;
    unsafe {
        // The size first (in bytes), then the text.
        WinHttpQueryHeaders(request as H, level, name_ptr, std::ptr::null_mut(), &mut length, std::ptr::null_mut());
        if length == 0 || length > 1 << 20 {
            return None;
        }
        let mut buf = vec![0u16; length as usize / 2 + 1];
        if WinHttpQueryHeaders(request as H, level, name_ptr, buf.as_mut_ptr().cast(), &mut length, std::ptr::null_mut()) == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..(length as usize / 2).min(buf.len())]))
    }
}

/// A request whose handle `cancel` closes from now on; given back to its closer at the end.
struct Pending {
    request: usize,
    cancel: Arc<Cancel>,
    /// Dropped after the request's handle is closed (fields drop after `drop`).
    connect: Handle,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(close) = self.cancel.take_closer() {
            close();
        }
    }
}

fn pending(connect: Handle, request: Handle, cancel: &Arc<Cancel>, origin: &str) -> Result<Pending, NetError> {
    let raw = request.release();
    // SAFETY (the closer): the request's handle, closed once, by whoever takes the closer.
    let close = Box::new(move || unsafe {
        WinHttpCloseHandle(raw as H);
    });
    if !cancel.set_closer(close) {
        // SAFETY: not handed to anyone.
        unsafe { WinHttpCloseHandle(raw as H) };
        return Err(error(12017, origin, Some(cancel)));
    }
    Ok(Pending { request: raw, cancel: cancel.clone(), connect })
}

/// Sends the request, its body in pieces (`progress` after each), and reads the response's head.
fn exchange(p: &Pending, req: &Request, progress: &mut dyn FnMut(u64, u64)) -> Result<Head, NetError> {
    let origin = req.url.origin();
    let r = p.request as H;
    let fail = || last_error(&origin, Some(&p.cancel));
    unsafe {
        if !req.headers.is_empty() {
            let text: String = req.headers.iter().map(|(k, v)| format!("{k}: {v}\r\n")).collect();
            let w = wide(&text);
            if WinHttpAddRequestHeaders(r, w.as_ptr(), (w.len() - 1) as u32, ADDREQ_FLAG_ADD) == 0 {
                return Err(fail());
            }
        }
        let total = u32::try_from(req.body.len()).map_err(|_| NetError::new(Kind::TooBig, format!("NetworkError: {origin}: a request body over 4 GB")))?;
        // Each step within its time (mod.rs's watchdog): connecting, then each piece sent, then the head.
        p.cancel.arm(req.connect_timeout_ms.saturating_add(req.idle_timeout_ms));
        if WinHttpSendRequest(r, std::ptr::null(), 0, std::ptr::null(), 0, total, 0) == 0 {
            return Err(fail());
        }
        let mut sent = 0u64;
        for chunk in req.body.chunks(64 << 10) {
            let mut written = 0u32;
            p.cancel.arm(req.idle_timeout_ms);
            if WinHttpWriteData(r, chunk.as_ptr().cast(), chunk.len() as u32, &mut written) == 0 {
                return Err(fail());
            }
            sent += written as u64;
            progress(sent, total as u64);
        }
        p.cancel.arm(req.idle_timeout_ms);
        if WinHttpReceiveResponse(r, std::ptr::null_mut()) == 0 {
            return Err(fail());
        }
    }
    let status = query_number(p.request, QUERY_STATUS_CODE).unwrap_or(0);
    if !(100..=599).contains(&status) {
        return Err(NetError::new(Kind::Network, format!("NetworkError: {origin}: the server's status is out of range")));
    }
    let status_text = query_text(p.request, QUERY_STATUS_TEXT, None).unwrap_or_default();
    let raw = query_text(p.request, QUERY_RAW_HEADERS_CRLF, None).unwrap_or_default();
    Ok(Head { status: status as u16, status_text, headers: policy::parse_response_headers(&raw) })
}

struct Body {
    p: Pending,
    origin: String,
}

impl BodyReader for Body {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, NetError> {
        // What has arrived (waiting for something), then that much: a synchronous read of a whole buffer would wait for
        // the buffer to fill, and a stream would come in late.
        let (mut available, mut read) = (0u32, 0u32);
        // SAFETY: a live request (or one a cancellation closed: WinHTTP then fails the call).
        unsafe {
            if WinHttpQueryDataAvailable(self.p.request as H, &mut available) == 0 {
                return Err(last_error(&self.origin, Some(&self.p.cancel)));
            }
            if available == 0 {
                return Ok(0);
            }
            let want = (available as usize).min(buf.len()) as u32;
            if WinHttpReadData(self.p.request as H, buf.as_mut_ptr().cast(), want, &mut read) == 0 {
                return Err(last_error(&self.origin, Some(&self.p.cancel)));
            }
        }
        Ok(read as usize)
    }
}

pub fn send(req: &Request, cancel: &Arc<Cancel>, progress: &mut dyn FnMut(u64, u64)) -> Result<(Head, Box<dyn BodyReader>), NetError> {
    let origin = req.url.origin();
    let (connect, request) = open(&req.url, &req.method, req.connect_timeout_ms, req.idle_timeout_ms)?;
    let p = pending(connect, request, cancel, &origin)?;
    let head = exchange(&p, req, progress)?;
    Ok((head, Box::new(Body { p, origin })))
}

pub fn connect_socket(url: &Url, protocols: &[String], policy: &Policy, cancel: &Arc<Cancel>) -> Result<(Arc<dyn Socket>, String), NetError> {
    let origin = url.origin();
    let (connect, request) = open(url, "GET", policy.connect_timeout_ms, policy.idle_timeout_ms)?;
    // SAFETY: a live request, not sent.
    if unsafe { WinHttpSetOption(request.0 as H, OPTION_UPGRADE_TO_WEB_SOCKET, std::ptr::null(), 0) } == 0 {
        return Err(last_error(&origin, None));
    }
    let mut headers = Vec::new();
    if !protocols.is_empty() {
        headers.push(("Sec-WebSocket-Protocol".to_string(), protocols.join(", ")));
    }
    let req = Request { url: url.clone(), method: "GET".into(), headers, body: Vec::new(), connect_timeout_ms: policy.connect_timeout_ms, idle_timeout_ms: policy.idle_timeout_ms };
    let p = pending(connect, request, cancel, &origin)?;
    let head = exchange(&p, &req, &mut |_, _| {})?;
    if head.status != 101 {
        return Err(NetError::new(Kind::Network, format!("NetworkError: {origin}: the server did not take the WebSocket (status {})", head.status)));
    }
    let protocol = head.header("sec-websocket-protocol").unwrap_or("").trim().to_string();
    // SAFETY: the request, answered 101; the socket's handle is its own from now on.
    let ws = unsafe { WinHttpWebSocketCompleteUpgrade(p.request as H, 0) } as usize;
    if ws == 0 {
        return Err(last_error(&origin, Some(cancel)));
    }
    // A socket waits for the server as long as it is open (the idle timeout was the handshake's).
    let forever = 0u32;
    // SAFETY: a live socket handle.
    unsafe { WinHttpSetOption(ws as H, OPTION_RECEIVE_TIMEOUT, (&forever as *const u32).cast(), 4) };
    // The request's handle is closed (the socket keeps the connection); the connection's handle goes with the socket.
    let mut p = p;
    let connect = std::mem::replace(&mut p.connect.0, 0);
    drop(p);
    Ok((Arc::new(WinSocket { ws: AtomicUsize::new(ws), connect, origin }), protocol))
}

struct WinSocket {
    ws: AtomicUsize,
    connect: usize,
    origin: String,
}

impl WinSocket {
    fn handle(&self) -> Result<H, NetError> {
        match self.ws.load(Ordering::SeqCst) {
            0 => Err(NetError::new(Kind::Network, format!("NetworkError: {}: the connection was closed", self.origin))),
            h => Ok(h as H),
        }
    }

    fn check(&self, code: u32) -> Result<(), NetError> {
        if code == 0 { Ok(()) } else { Err(error(code, &self.origin, None)) }
    }
}

impl Socket for WinSocket {
    fn send(&self, binary: bool, data: &[u8]) -> Result<(), NetError> {
        let h = self.handle()?;
        let kind = if binary { WS_BINARY_MESSAGE } else { WS_UTF8_MESSAGE };
        // SAFETY: a socket handle (closed by abort at worst: the call fails).
        self.check(unsafe { WinHttpWebSocketSend(h, kind, data.as_ptr().cast(), data.len() as u32) })
    }

    fn receive(&self, limit: u64) -> Result<Message, NetError> {
        let mut message = Vec::new();
        let mut buf = vec![0u8; 64 << 10];
        loop {
            let h = self.handle()?;
            let (mut read, mut kind) = (0u32, 0u32);
            // SAFETY: as above.
            self.check(unsafe { WinHttpWebSocketReceive(h, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read, &mut kind) })?;
            if kind == WS_CLOSE {
                let (mut code, mut consumed) = (0u16, 0u32);
                let mut reason = [0u8; 123];
                // SAFETY: as above; a buffer of the largest reason.
                let status = unsafe { WinHttpWebSocketQueryCloseStatus(h, &mut code, reason.as_mut_ptr().cast(), reason.len() as u32, &mut consumed) };
                let reason = if status == 0 { String::from_utf8_lossy(&reason[..(consumed as usize).min(123)]).into_owned() } else { String::new() };
                return Ok(Message::Close(if status == 0 { code } else { 1005 }, reason));
            }
            message.extend_from_slice(&buf[..read as usize]);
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
        let h = self.handle()?;
        let reason = &reason.as_bytes()[..reason.len().min(123)];
        // SAFETY: as above.
        self.check(unsafe { WinHttpWebSocketShutdown(h, code, reason.as_ptr().cast(), reason.len() as u32) })
    }

    fn abort(&self) {
        let h = self.ws.swap(0, Ordering::SeqCst);
        if h != 0 {
            // SAFETY: taken out once: closed once; a blocked call on it returns.
            unsafe { WinHttpCloseHandle(h as H) };
        }
    }
}

impl Drop for WinSocket {
    fn drop(&mut self) {
        self.abort();
        if self.connect != 0 {
            // SAFETY: the connection's handle, given to this socket alone.
            unsafe { WinHttpCloseHandle(self.connect as H) };
        }
    }
}
