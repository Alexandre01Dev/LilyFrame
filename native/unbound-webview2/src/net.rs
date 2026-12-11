//! The web: an address no filter of the app and no virtual host answers is fetched here, over WinHTTP (the system's
//! HTTP stack: its proxy settings, its certificates, HTTP/2), as WebView2's network service would fetch it for the
//! page. Redirects are followed (the answer's address is the one it ended at); cookies are not WinHTTP's but the jar's
//! (cookies.rs), which the caller puts on the request and fills from the answer. Run on a thread of its own: the
//! caller hands the answer back to the UI thread.

use windows::Win32::Networking::WinHttp::*;
use windows::core::{PCWSTR, w};

/// What the web answered.
pub struct Fetched {
    pub status: i32,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The address the answer came from, after redirects.
    pub url: String,
}

struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_error(what: &str) -> String {
    format!("{what}: {}", windows::core::Error::from_thread())
}

/// A request to the web. Only http and https.
pub fn fetch(url: &str, method: &str, headers: &[(String, String)], body: &[u8]) -> Result<Fetched, String> {
    let parsed = url::Url::parse(url).map_err(|e| format!("{url}: {e}"))?;
    let secure = match parsed.scheme() {
        "https" => true,
        "http" => false,
        other => return Err(format!("{url}: {other} is not a scheme of the web")),
    };
    let host = parsed.host_str().ok_or_else(|| format!("{url}: no host"))?;
    let port = parsed.port_or_known_default().unwrap_or(if secure { 443 } else { 80 });
    let mut object = parsed.path().to_owned();
    if let Some(q) = parsed.query() {
        object.push('?');
        object.push_str(q);
    }
    let step = |what: &str| crate::com::trace(|| format!("web: {url}: {what}"));
    step("start");
    unsafe {
        let session = session()?;
        step("session");
        let host_w = wide(host);
        let connect = Handle(WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0));
        if connect.0.is_null() {
            return Err(last_error("WinHttpConnect"));
        }
        let (verb, object_w) = (wide(method), wide(&object));
        let request = Handle(WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(object_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) },
        ));
        if request.0.is_null() {
            return Err(last_error("WinHttpOpenRequest"));
        }
        let no_cookies = WINHTTP_DISABLE_COOKIES.to_le_bytes();
        let _ = WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&no_cookies));
        let mut lines = String::new();
        for (k, v) in headers {
            // (What the stack sets itself, or must not be told twice.)
            if ["host", "content-length", "connection"].iter().any(|h| k.eq_ignore_ascii_case(h)) {
                continue;
            }
            lines.push_str(&format!("{k}: {v}\r\n"));
        }
        let lines_w: Vec<u16> = lines.encode_utf16().collect();
        let sent = WinHttpSendRequest(
            request.0,
            if lines_w.is_empty() { None } else { Some(&lines_w) },
            if body.is_empty() { None } else { Some(body.as_ptr() as *const _) },
            body.len() as u32,
            body.len() as u32,
            0,
        );
        sent.map_err(|e| format!("{url}: {e}"))?;
        step("sent");
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| format!("{url}: {e}"))?;
        step("answered");
        let status = query_number(request.0, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0) as i32;
        let reason = query_text(request.0, WINHTTP_QUERY_STATUS_TEXT).unwrap_or_default();
        let raw = query_text(request.0, WINHTTP_QUERY_RAW_HEADERS_CRLF).unwrap_or_default();
        let headers = raw
            .split("\r\n")
            .skip(1)
            .filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .collect();
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(|e| format!("{url}: {e}"))?;
            if available == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + available as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, body[start..].as_mut_ptr() as *mut _, available, &mut read).map_err(|e| format!("{url}: {e}"))?;
            body.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        let ended = query_url(request.0).unwrap_or_else(|| url.to_owned());
        Ok(Fetched { status, reason, headers, body, url: ended })
    }
}

/// The process's one WinHTTP session (its connections kept and reused between requests, as a browser's), opened at
/// the first request. HTTP/2 when the server offers it (UNBOUND_WEBVIEW2_HTTP1=1: not).
fn session() -> Result<*mut core::ffi::c_void, String> {
    static SESSION: std::sync::OnceLock<Result<usize, String>> = std::sync::OnceLock::new();
    SESSION
        .get_or_init(|| unsafe {
            let session = WinHttpOpen(w!("unbound-webview2"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
            if session.is_null() {
                return Err(last_error("WinHttpOpen"));
            }
            if std::env::var_os("UNBOUND_WEBVIEW2_HTTP1").is_none() {
                let http2 = WINHTTP_PROTOCOL_FLAG_HTTP2.to_le_bytes();
                let _ = WinHttpSetOption(Some(session), WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, Some(&http2));
            }
            Ok(session as usize)
        })
        .clone()
        .map(|s| s as *mut core::ffi::c_void)
}

unsafe fn query_text(request: *mut core::ffi::c_void, level: u32) -> Option<String> {
    unsafe {
        let mut len = 0u32;
        let _ = WinHttpQueryHeaders(request, level, PCWSTR::null(), None, &mut len, std::ptr::null_mut());
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize / 2 + 1];
        WinHttpQueryHeaders(request, level, PCWSTR::null(), Some(buf.as_mut_ptr() as *mut _), &mut len, std::ptr::null_mut()).ok()?;
        buf.truncate(len as usize / 2);
        Some(String::from_utf16_lossy(&buf))
    }
}

unsafe fn query_number(request: *mut core::ffi::c_void, level: u32) -> Option<u32> {
    unsafe {
        let mut n = 0u32;
        let mut len = 4u32;
        WinHttpQueryHeaders(request, level | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut n as *mut u32 as *mut _), &mut len, std::ptr::null_mut()).ok()?;
        Some(n)
    }
}

unsafe fn query_url(request: *mut core::ffi::c_void) -> Option<String> {
    unsafe {
        let mut len = 0u32;
        let _ = WinHttpQueryOption(request, WINHTTP_OPTION_URL, None, &mut len);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize / 2 + 1];
        WinHttpQueryOption(request, WINHTTP_OPTION_URL, Some(buf.as_mut_ptr() as *mut _), &mut len).ok()?;
        buf.truncate(len as usize / 2);
        Some(String::from_utf16_lossy(&buf).trim_end_matches('\0').to_owned())
    }
}
