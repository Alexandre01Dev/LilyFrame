//! Windows: pages of the web (slice 4). A browser's page at an address of the web is fetched here, over WinHTTP (the
//! system's HTTP stack, unbound-webview2's net.rs), kept in this process's spool folder at a place that mirrors its
//! address (unbound-webview2's scheme.rs), and FrogLight is started on it, linked to this library by the frames
//! unbound-electron's main process speaks (unbound-webview2's link.rs; FrogLight's end is lilyframe-host's
//! electron.rs). Its INIT says the spool's folder stands for the page's origin (`schemeSite`) and that the page is of
//! the web (`network`): every file the page names that the spool has not is asked of this library (a `protocol`
//! request: fetched, kept, its path answered), and so are the page's own requests (`protocol-fetch`, `--net site`).
//! A page that goes elsewhere (`navigate`: a link followed, `location` set) is loaded again by its browser.
//!
//! Cookies are the process's jar (unbound-webview2's cookies.rs): put on every request, filled from every answer and
//! every script's `document.cookie`, and the ones with an expiry kept in the app's profile folder (`cache_path`, else
//! `root_cache_path`: `unbound-cef-cookies.json`) each time they change, so a login outlives the app's run as it does
//! in CEF. Session cookies end with the process, as CEF's `persist_session_cookies` off.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use serde_json::{json, Value};

use crate::browser::Inner;
use crate::link::{self, Link};
use crate::process::trace;
use crate::{cookies, net, scheme};

/// A document of the web, fetched and kept in the spool.
pub struct Document {
    /// Its address, after redirects.
    pub url: String,
    pub status: i32,
    /// The spool's folder that stands for its origin, and that origin (`scheme://host[:port]`).
    pub site: PathBuf,
    pub base: String,
    /// Its file in that folder.
    pub page: String,
}

/// What FrogLight is started with to link to this library: `--electron <endpoint> --electron-window <window>`, the
/// token in UNBOUND_ELECTRON_TOKEN.
pub struct Launch {
    pub endpoint: String,
    pub token: String,
    pub window: u32,
}

/// One FrogLight of a browser's, on a page of the web.
struct Window {
    browser: Weak<Inner>,
    browser_id: i32,
    /// Its page's address (the requests' origin, and what a relative `navigate` is resolved against).
    url: String,
    /// Its INIT, until it links.
    init: Option<String>,
    link: Option<Arc<Link>>,
}

struct Host {
    endpoint: String,
    token: String,
    spool: PathBuf,
    windows: Mutex<HashMap<u32, Window>>,
    next: AtomicU32,
}

static HOST: OnceLock<Result<Host, String>> = OnceLock::new();

/// The process's host: its link server listening, made the first time a page of the web is loaded.
fn host() -> Result<&'static Host, String> {
    HOST.get_or_init(|| {
        let server = link::Server::bind().map_err(|e| format!("no link server for FrogLight: {e}"))?;
        let spool = std::env::temp_dir().join(format!("unbound-cef-{}", std::process::id()));
        let host = Host { endpoint: server.endpoint.clone(), token: server.token.clone(), spool, windows: Mutex::new(HashMap::new()), next: AtomicU32::new(1) };
        let listener = server.listener;
        std::thread::Builder::new()
            .name("unbound-cef link".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let _ = std::thread::Builder::new().name("unbound-cef window".into()).spawn(move || serve(stream));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(host)
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// `url` fetched (GET, the jar's cookies on it, its answer's put in the jar).
fn fetch(url: &str, method: &str, mut headers: Vec<(String, String)>, body: &[u8]) -> Result<net::Fetched, String> {
    let parsed = url::Url::parse(url).map_err(|e| format!("{url}: {e}"))?;
    // (A browser's own headers, when the page gave none: without them a site answers as to an old browser.)
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("user-agent")) {
        headers.push(("User-Agent".into(), crate::process::user_agent()));
    }
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("accept-language")) {
        headers.push(("Accept-Language".into(), crate::process::accept_language()));
    }
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("cookie")) {
        let jar = cookies::with(|jar| jar.header(&parsed, false, cookies::now()));
        if !jar.is_empty() {
            headers.push(("Cookie".into(), jar));
        }
    }
    let fetched = net::fetch(url, method, &headers, body)?;
    if let Ok(ended) = url::Url::parse(&fetched.url) {
        cookies::with(|jar| {
            let mut changed = false;
            for (_, line) in fetched.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie")) {
                changed |= jar.set_line(&ended, line, false, cookies::now());
            }
            if changed {
                jar.save();
            }
        });
    }
    trace(&format!("web: {method} {url}: {} {} ({} bytes)", fetched.status, fetched.reason, fetched.body.len()));
    Ok(fetched)
}

/// `bytes` written to `file`, its folder made.
fn keep(file: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
}

/// The process's jar kept in `folder` (the app's profile folder): what earlier runs kept read now, written again as
/// it changes.
pub fn keep_cookies_in(folder: &std::path::Path) {
    if folder.as_os_str().is_empty() || std::fs::create_dir_all(folder).is_err() {
        return;
    }
    let file = folder.join("unbound-cef-cookies.json");
    trace(&format!("cookies kept in {}", file.display()));
    cookies::with(|jar| jar.keep_in(file, cookies::now()));
}

/// The document at `url`, fetched and kept in the spool (on a thread of the caller's: this waits for the web).
pub fn document(url: &str) -> Result<Document, String> {
    let host = host()?;
    let fetched = fetch(url, "GET", vec![("Accept".into(), "text/html,application/xhtml+xml,*/*".into())], &[])?;
    let ended = url::Url::parse(&fetched.url).map_err(|e| format!("{}: {e}", fetched.url))?;
    let (site, base) = scheme::site_of(&host.spool, &ended).ok_or_else(|| format!("{}: no place in the spool", fetched.url))?;
    let file = scheme::file_of(&site, &ended).ok_or_else(|| format!("{}: the address leaves its site", fetched.url))?;
    keep(&file, &fetched.body)?;
    let page = scheme::page_name(&site, &file).ok_or("the page is not in its site")?;
    Ok(Document { url: fetched.url, status: fetched.status, site, base, page })
}

/// A FrogLight for `browser`'s page `doc`, of `width` x `height`: its window known to the link, its INIT kept until it
/// links.
pub fn launch(browser: &Arc<Inner>, browser_id: i32, doc: &Document, width: i32, height: i32) -> Result<Launch, String> {
    let host = host()?;
    let window = host.next.fetch_add(1, Ordering::Relaxed);
    let init = json!({
        "site": doc.site.to_string_lossy(),
        "page": doc.page,
        "width": width,
        "height": height,
        "show": false,
        "url": doc.url,
        // (The spool's folder stands for the page's origin: its other files are asked of this library.)
        "schemeSite": { "root": doc.site.to_string_lossy(), "base": doc.base },
        "network": true,
        "appName": "unbound-cef",
        // (navigator.userAgent: the one the page's requests carry.)
        "userAgent": crate::process::user_agent(),
    });
    host.windows.lock().unwrap_or_else(|e| e.into_inner()).insert(
        window,
        Window { browser: Arc::downgrade(browser), browser_id, url: doc.url.clone(), init: Some(init.to_string()), link: None },
    );
    Ok(Launch { endpoint: host.endpoint.clone(), token: host.token.clone(), window })
}

/// A browser closed, or loading another page: its FrogLights' windows forgotten (their links closed).
pub fn forget(browser_id: i32) {
    // (No page of the web was loaded: nothing to forget, and no host made for nothing.)
    let Some(Ok(host)) = HOST.get() else { return };
    let mut windows = host.windows.lock().unwrap_or_else(|e| e.into_inner());
    windows.retain(|_, w| {
        let keep = w.browser_id != browser_id;
        if !keep {
            if let Some(link) = &w.link {
                link.close();
            }
        }
        keep
    });
}

/// A window's link: its HELLO, its INIT, then its requests, each answered on a thread of its own.
fn serve(stream: std::net::TcpStream) {
    let Ok(host) = host() else { return };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(link::HELLO_TIMEOUT));
    let Ok(mut reader) = stream.try_clone() else { return };
    let hello = match link::read_frame(&mut reader) {
        Ok(Some((link::HELLO, body))) => serde_json::from_slice::<Value>(&body).ok(),
        _ => None,
    };
    let Some(hello) = hello else { return };
    let token_ok = hello.get("token").and_then(Value::as_str).is_some_and(|t| link::same_token(t, &host.token));
    let window = hello.get("window").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let link = Arc::new(Link::new(stream));
    let init = match (token_ok, window) {
        (true, Some(id)) => {
            let mut windows = host.windows.lock().unwrap_or_else(|e| e.into_inner());
            match windows.get_mut(&id) {
                Some(w) => {
                    w.link = Some(link.clone());
                    w.init.take()
                }
                None => None,
            }
        }
        _ => None,
    };
    let (Some(id), Some(init)) = (window, init) else {
        link.close();
        return;
    };
    let _ = reader.set_read_timeout(None);
    trace(&format!("web: window {id} linked"));
    link.send(link::INIT, init.as_bytes());
    loop {
        let (kind, body) = match link::read_frame(&mut reader) {
            Ok(Some(f)) => f,
            _ => break,
        };
        match kind {
            link::REQUEST if body.len() >= 8 => {
                let request = u64::from_le_bytes(body[..8].try_into().unwrap_or_default());
                let msg = serde_json::from_slice::<Value>(&body[8..]).unwrap_or(Value::Null);
                let link = link.clone();
                let _ = std::thread::Builder::new().name("unbound-cef request".into()).spawn(move || answer(id, &link, request, &msg));
            }
            // (The page's messages and events: slice 5.)
            other => trace(&format!("web: window {id}: frame {other} {}", String::from_utf8_lossy(&body[..body.len().min(120)]))),
        }
    }
    trace(&format!("web: window {id}: link ended"));
    host.windows.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
}

/// The window's page's address, and its browser.
fn window_of(id: u32) -> Option<(String, Weak<Inner>)> {
    let host = host().ok()?;
    let windows = host.windows.lock().unwrap_or_else(|e| e.into_inner());
    windows.get(&id).map(|w| (w.url.clone(), w.browser.clone()))
}

/// A request of the window's FrogLight answered (on a thread of its own: it may wait for the web).
fn answer(id: u32, link: &Link, request: u64, msg: &Value) {
    let Some((page, browser)) = window_of(id) else {
        link.reply(request, r#"{"error":"the browser is gone"}"#);
        return;
    };
    let t = msg.get("t").and_then(Value::as_str).unwrap_or("");
    trace(&format!("web: window {id}: request {request} {}", msg.to_string().chars().take(200).collect::<String>()));
    let reply = match t {
        // A file the page names (a script, a sheet, a picture): fetched into the spool, its path answered.
        "protocol" => {
            let url = msg.get("url").and_then(Value::as_str).unwrap_or("");
            protocol(url).unwrap_or_else(|e| json!({ "error": e }))
        }
        // The page's own request (fetch, XMLHttpRequest): the answer whole.
        "protocol-fetch" => {
            let r = msg.get("request").cloned().unwrap_or(Value::Null);
            protocol_fetch(&page, &r)
        }
        // The page goes elsewhere: its browser loads that address (FrogLight takes its page at its start).
        "navigate" => {
            let r = msg.get("request").unwrap_or(msg);
            if let Some(to) = r.get("url").and_then(Value::as_str) {
                let to = url::Url::parse(&page).ok().and_then(|base| base.join(to).ok()).map(|u| u.to_string()).unwrap_or_else(|| to.to_owned());
                if let Some(b) = browser.upgrade() {
                    crate::process::post_own(crate::process::TID_UI, move || b.navigate(&to));
                }
            }
            json!(1)
        }
        "cookie-get" => {
            let header = url_of(msg).map(|u| cookies::with(|jar| jar.header(&u, true, cookies::now()))).unwrap_or_default();
            Value::String(header)
        }
        "cookie-set" => {
            let line = msg.get("cookie").and_then(Value::as_str).unwrap_or("");
            if let Some(u) = url_of(msg) {
                cookies::with(|jar| {
                    if jar.set_line(&u, line, true, cookies::now()) {
                        jar.save();
                    }
                });
            }
            json!(1)
        }
        other => json!({ "error": format!("no request {other}") }),
    };
    link.reply(request, &reply.to_string());
}

fn url_of(msg: &Value) -> Option<url::Url> {
    url::Url::parse(msg.get("url")?.as_str()?).ok()
}

/// A `protocol` request: `url` fetched into its place in the spool, `{"path": ...}`.
fn protocol(url: &str) -> Result<Value, String> {
    let host = host()?;
    let parsed = url::Url::parse(url).map_err(|e| format!("{url}: {e}"))?;
    let (site, _) = scheme::site_of(&host.spool, &parsed).ok_or("not of the web")?;
    let file = scheme::file_of(&site, &parsed).ok_or("the address leaves its site")?;
    let fetched = fetch(url, "GET", Vec::new(), &[])?;
    if !(200..300).contains(&fetched.status) {
        return Err(format!("{} {}", fetched.status, fetched.reason));
    }
    keep(&file, &fetched.body)?;
    Ok(json!({ "path": file.to_string_lossy() }))
}

/// A `protocol-fetch` request (`r`: url, method, headers, body), made from the page at `page`: its status, its
/// headers (lowercased) and its body as base64; a 502 when the web did not answer.
fn protocol_fetch(page: &str, r: &Value) -> Value {
    let url = r.get("url").and_then(Value::as_str).unwrap_or("");
    let method = r.get("method").and_then(Value::as_str).unwrap_or("GET");
    let mut headers: Vec<(String, String)> = r
        .get("headers")
        .and_then(Value::as_object)
        .map(|h| h.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect())
        .unwrap_or_default();
    // (The page's origin, as a browser sends it on a request of another origin.)
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("origin")) {
        if let Ok(p) = url::Url::parse(page) {
            let origin = p.origin().ascii_serialization();
            if origin != "null" {
                headers.push(("Origin".into(), origin));
            }
        }
    }
    let body = r.get("body").and_then(Value::as_str).unwrap_or("").as_bytes().to_vec();
    match fetch(url, method, headers, &body) {
        Ok(a) => {
            let mut h = serde_json::Map::new();
            for (k, v) in a.headers {
                h.insert(k.to_ascii_lowercase(), Value::String(v));
            }
            json!({ "status": a.status, "statusText": a.reason, "headers": h, "body64": link::base64(&a.body) })
        }
        Err(e) => json!({ "status": 502, "statusText": format!("unbound-cef: {e}"), "headers": {} }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A server of the machine's own, answering each connection with `answer` for any request: its address.
    fn serve_once(answers: Vec<String>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (stream, answer) in listener.incoming().zip(answers) {
                let mut stream = stream.unwrap();
                let mut seen = Vec::new();
                let mut buf = [0u8; 4096];
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = stream.read(&mut buf).unwrap();
                    if n == 0 {
                        break;
                    }
                    seen.extend_from_slice(&buf[..n]);
                }
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        address
    }

    fn http(status: &str, kind: &str, body: &str, extra: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}", body.len())
    }

    /// A page of the web is fetched and kept in the spool at a place that mirrors its address; its cookie goes into
    /// the jar; a file it names is fetched into the same site (`protocol`); a page's own request comes back whole,
    /// its body as base64 (`protocol-fetch`).
    #[test]
    fn a_page_of_the_web_is_kept_with_its_files() {
        let page = "<!doctype html><title>t</title><script src=\"app.js\"></script>";
        let base = serve_once(vec![
            http("200 OK", "text/html", page, "Set-Cookie: seen=1; Path=/\r\n"),
            http("200 OK", "text/javascript", "console.log(1)", ""),
            http("201 Created", "application/json", "{\"ok\":true}", "X-Thing: yes\r\n"),
        ]);
        let doc = document(&format!("{base}/a/index.html")).unwrap();
        assert_eq!(doc.status, 200);
        assert_eq!(doc.url, format!("{base}/a/index.html"));
        assert_eq!(doc.base, base);
        assert_eq!(std::fs::read_to_string(doc.site.join(&doc.page)).unwrap(), page);
        assert!(doc.page.replace('\\', "/").ends_with("a/index.html"), "{}", doc.page);
        let cookie = cookies::with(|jar| jar.header(&url::Url::parse(&doc.url).unwrap(), false, cookies::now()));
        assert_eq!(cookie, "seen=1");
        let kept = protocol(&format!("{base}/a/app.js")).unwrap();
        let path = kept.get("path").and_then(Value::as_str).unwrap();
        assert!(path.starts_with(&*doc.site.to_string_lossy()), "{path}");
        assert_eq!(std::fs::read_to_string(path).unwrap(), "console.log(1)");
        let r = json!({ "url": format!("{base}/api"), "method": "POST", "headers": { "Content-Type": "application/json" }, "body": "{}" });
        let a = protocol_fetch(&doc.url, &r);
        assert_eq!(a.get("status").and_then(Value::as_i64), Some(201));
        assert_eq!(a.get("headers").and_then(|h| h.get("x-thing")).and_then(Value::as_str), Some("yes"));
        assert_eq!(a.get("body64").and_then(Value::as_str), Some(link::base64(b"{\"ok\":true}").as_str()));
    }

    /// The web unreachable: no document, an error; a page's request gets a 502.
    #[test]
    fn an_unreachable_page_is_an_error() {
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", closed.local_addr().unwrap());
        drop(closed);
        assert!(document(&address).is_err());
        let a = protocol_fetch("https://page.test/", &json!({ "url": address }));
        assert_eq!(a.get("status").and_then(Value::as_i64), Some(502));
    }
}
