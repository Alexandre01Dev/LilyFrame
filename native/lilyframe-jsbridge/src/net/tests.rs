//! The network from a page's scripts, against servers of the test's own on the loopback (std::net: HTTP/1.1 and
//! WebSocket in the clear; no internet). Functional cases, error cases, the security checks of the module's threat model
//! (each a test), and seeded fuzzing of the parsers.


use std::ffi::{c_char, c_int, c_void, CString};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use crate::*;

// The independent audit's probes (2026-11-25), replayed with their assertions (WinHTTP hooks).
#[cfg(windows)]
#[path = "audit_counter.rs"]
mod audit_counter;
#[cfg(windows)]
#[path = "audit_probes.rs"]
mod audit_probes;

// ---- A world with the DOM, its capabilities, and a host that serves the site's files. ----

#[derive(Default)]
struct HostLog {
    console: Vec<String>,
    /// URLs the host was asked to fetch (its own operation: the site's files).
    fetched: Vec<String>,
    /// Operations of the bridge's own that reached the host (there must be none).
    leaked: Vec<String>,
    /// Every operation but the console's, with what it was given.
    said: Vec<(String, String)>,
    /// What the host was given to show in canvases ('canvas': host id, width, height, RGBA in base64).
    canvases: Vec<String>,
    /// What the page's answer, then its `<meta name=referrer>`, let be said of it.
    answers_policy: String,
    page_policy: String,
    /// The page's session listens to its requests, and what it answers a WebSocket about to open.
    filtered: bool,
    sockets: String,
}

unsafe extern "C" fn host(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    let log = unsafe { &*(user as *const Mutex<HostLog>) };
    let op = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(op as *const u8, op_length)).into_owned() };
    let arg = if arg.is_null() { String::new() } else { unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(arg as *const u8, arg_length)).into_owned() } };
    let mut log = log.lock().unwrap();
    if op.starts_with("net.") || op.starts_with("lily.") {
        log.leaked.push(op.clone());
    }
    if op != "console" {
        log.said.push((op.clone(), arg.clone()));
    }
    let answer = match op.as_str() {
        "console" => {
            log.console.push(arg);
            None
        }
        "canvas" => {
            log.canvases.push(arg);
            Some("1".to_string())
        }
        "fetch" => {
            let url = crate::json::Json::parse(&arg).ok().and_then(|j| j.get("url").and_then(|u| u.str().map(str::to_owned))).unwrap_or_default();
            log.fetched.push(url.clone());
            if arg.contains(r#""socket":true"#) {
                let said = log.sockets.clone();
                unsafe { lfjs_result(js, said.as_ptr().cast(), said.len()) };
                return 0;
            }
            (url == "file:///site/data.json").then(|| r#"{"status":200,"statusText":"OK","headers":{"content-type":"application/json"},"body":"{\"local\":true}"}"#.to_string())
        }
        "page.filtered" => Some(if log.filtered { "1" } else { "0" }.into()),
        "page.policy" => {
            log.page_policy = arg;
            None
        }
        "page.says" => Some([&arg, &log.page_policy, &log.answers_policy].into_iter().find(|p| !p.is_empty()).cloned().unwrap_or_default()),
        _ => None,
    };
    if let Some(text) = answer {
        unsafe { lfjs_result(js, text.as_ptr().cast(), text.len()) };
    }
    0
}

struct Page {
    js: *mut Lfjs,
    log: Box<Mutex<HostLog>>,
    started: Instant,
}

const EMPTY_DOCUMENT: &str = r##"{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[]}]}]}"##;

impl Page {
    /// A page at `href` whose host declared `caps` (None: nothing declared).
    fn new(caps: Option<&str>, href: &str) -> Page {
        Page::with(caps, href, false)
    }

    /// A page from the web, its network every origin (an Electron app's window: its host says `network`).
    fn web(href: &str) -> Page {
        Page::web_with(href, "")
    }

    fn web_with(href: &str, more: &str) -> Page {
        Page::said(href, &format!(",\"network\":true{more}"))
    }

    /// A page of an Electron app's window, what its host says of it in `said`.
    fn said(href: &str, said: &str) -> Page {
        let caps = r#"{"net":{"allow":["*"],"localNetwork":true}}"#;
        let log = Box::new(Mutex::new(HostLog::default()));
        let js = unsafe { lfjs_new(Some(host), (&*log) as *const Mutex<HostLog> as *mut c_void, 128 << 20, 1 << 20, LFJS_DOM) };
        assert!(!js.is_null());
        unsafe { lfjs_set_budget(js, 5000) };
        assert_eq!(unsafe { lfjs_set_capabilities(js, caps.as_ptr().cast(), caps.len()) }, 0);
        let p = Page { js, log, started: Instant::now() };
        p.call("__lily_load", &format!("{{\"href\":{}{said},\"document\":{EMPTY_DOCUMENT}}}", crate::json::quote(href)));
        p.call("__lily_run", "");
        p
    }

    /// The same, its iframes given realms of their own (`frameScripts`) when asked.
    fn with(caps: Option<&str>, href: &str, frame_scripts: bool) -> Page {
        Page::of(caps, href, frame_scripts, EMPTY_DOCUMENT)
    }

    /// A page of this document (the host's JSON of it).
    fn of(caps: Option<&str>, href: &str, frame_scripts: bool, document: &str) -> Page {
        let log = Box::new(Mutex::new(HostLog::default()));
        let js = unsafe { lfjs_new(Some(host), (&*log) as *const Mutex<HostLog> as *mut c_void, 128 << 20, 1 << 20, LFJS_DOM) };
        assert!(!js.is_null());
        unsafe { lfjs_set_budget(js, 5000) };
        if let Some(c) = caps {
            assert_eq!(unsafe { lfjs_set_capabilities(js, c.as_ptr().cast(), c.len()) }, 0, "{c}");
        }
        let p = Page { js, log, started: Instant::now() };
        p.call("__lily_load", &format!("{{\"href\":{},\"frameScripts\":{frame_scripts},\"document\":{document}}}", crate::json::quote(href)));
        p.call("__lily_run", "");
        p
    }

    fn call(&self, name: &str, arg: &str) -> String {
        let name = CString::new(name).unwrap();
        let arg = format!("{arg}\0");
        let status = unsafe { lfjs_call(self.js, name.as_ptr(), arg.as_ptr().cast(), arg.len() - 1) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.error());
        self.text()
    }

    fn eval(&self, code: &str) -> String {
        let code = format!("{code}\0");
        let status = unsafe { lfjs_eval(self.js, code.as_ptr().cast(), code.len() - 1, c"net-test.js".as_ptr(), 0) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.error());
        self.text()
    }

    fn text(&self) -> String {
        let mut n = 0usize;
        let p = unsafe { lfjs_text(self.js, &mut n) };
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned() }
    }

    fn error(&self) -> String {
        let mut n = 0usize;
        let p = unsafe { lfjs_error(self.js, &mut n) };
        unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned() }
    }

    /// Runs an async function body on the page and pumps its event loop on the real clock (as a host does) until it
    /// settles: what it returned (JSON), or `threw <name>: <message>`.
    fn run(&self, body: &str) -> String {
        self.eval(&format!(
            "globalThis.__done = false; (async () => {{ {body} }})().then((v) => {{ globalThis.__result = JSON.stringify(v); globalThis.__done = true; }}, (e) => {{ globalThis.__result = 'threw ' + (e && e.name) + ': ' + (e && e.message); globalThis.__done = true; }}); undefined"
        ));
        self.wait("globalThis.__done", 15);
        self.eval("globalThis.__result")
    }

    /// Pumps until `cond` is true (or panics after `secs`).
    fn wait(&self, cond: &str, secs: u64) {
        let start = Instant::now();
        loop {
            let now = self.started.elapsed().as_secs_f64() * 1000.0;
            self.call("__lily_pump", &format!("{now:.3}"));
            if self.eval(cond) == "true" {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(secs), "timed out waiting for {cond}; console: {:?}", self.log.lock().unwrap().console);
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn assert_no_leak(&self) {
        let log = self.log.lock().unwrap();
        assert!(log.leaked.is_empty(), "the bridge's operations reached the host: {:?}", log.leaked);
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        unsafe { lfjs_free(self.js) };
    }
}

// ---- The loopback server: HTTP/1.1 routes and a WebSocket echo. ----

struct Server {
    port: u16,
}

fn server() -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            thread::spawn(move || {
                let _ = handle(stream, port);
            });
        }
    });
    Server { port }
}

struct HttpRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
    fn query(&self, name: &str) -> Option<String> {
        let q = self.path.split_once('?')?.1;
        q.split('&').find_map(|kv| kv.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| percent_decode(v)))
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn read_request(s: &mut TcpStream) -> Option<HttpRequest> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read(&mut byte).ok()? == 0 || head.len() > 65536 || (head.is_empty() && !byte[0].is_ascii_alphabetic()) {
            return None;
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head).into_owned();
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
    let headers: Vec<(String, String)> =
        lines.filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))).collect();
    let length: usize = headers.iter().find(|(k, _)| k == "content-length").and_then(|(_, v)| v.parse().ok()).unwrap_or(0);
    let mut body = vec![0u8; length];
    s.read_exact(&mut body).ok()?;
    Some(HttpRequest { method, path, headers, body })
}

/// `/pattern`'s body from `from` to `to`: it says whose it is and where each byte stands. Records of 8 bytes, the
/// request's seed then the record's number (7 bytes, big-endian): a byte of another body, or out of place, shows.
fn pattern(seed: u8, from: usize, to: usize) -> Vec<u8> {
    (from..to)
        .map(|i| match i % 8 {
            0 => seed,
            j => ((i / 8) as u64 >> (8 * (7 - j))) as u8,
        })
        .collect()
}

fn respond(s: &mut TcpStream, status: &str, headers: &[(&str, String)], body: &[u8]) {
    let mut out = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (k, v) in headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    let _ = s.write_all(out.as_bytes());
    let _ = s.write_all(body);
    let _ = s.flush();
}

fn handle(mut s: TcpStream, port: u16) -> std::io::Result<()> {
    let Some(req) = read_request(&mut s) else { return Ok(()) };
    let route = req.path.split('?').next().unwrap_or("").to_string();
    match route.as_str() {
        "/text" => respond(&mut s, "200 OK", &[("Content-Type", "text/plain".into()), ("Set-Cookie", "secret=1".into()), ("X-Multi", "a".into()), ("X-Multi", "b".into())], b"hello"),
        "/echo" => {
            let mut j = format!("{{\"method\":{},\"path\":{},\"headers\":{{", crate::json::quote(&req.method), crate::json::quote(&req.path));
            for (i, (k, v)) in req.headers.iter().enumerate() {
                j.push_str(&format!("{}{}:{}", if i > 0 { "," } else { "" }, crate::json::quote(k), crate::json::quote(v)));
            }
            let sum: u64 = req.body.iter().map(|&b| b as u64).sum();
            j.push_str(&format!("}},\"length\":{},\"sum\":{sum},\"text\":{}}}", req.body.len(), crate::json::quote(&if req.body.len() < 65536 { String::from_utf8_lossy(&req.body).into_owned() } else { String::new() })));
            respond(&mut s, "200 OK", &[("Content-Type", "application/json".into())], j.as_bytes());
        }
        "/redirect" => {
            let to = req.query("to").unwrap_or_else(|| "/text".into());
            let code = req.query("code").unwrap_or_else(|| "302".into());
            respond(&mut s, &format!("{code} Moved"), &[("Location", to)], b"");
        }
        "/status" => {
            let code = req.query("code").unwrap_or_else(|| "404".into());
            respond(&mut s, &format!("{code} Whatever"), &[], b"nope");
        }
        "/big" => {
            let n: usize = req.query("n").and_then(|v| v.parse().ok()).unwrap_or(1000);
            respond(&mut s, "200 OK", &[], &vec![b'x'; n]);
        }
        "/pattern" => {
            let n: usize = req.query("n").and_then(|v| v.parse().ok()).unwrap_or(1000);
            let seed: u8 = req.query("seed").and_then(|v| v.parse().ok()).unwrap_or(0);
            respond(&mut s, "200 OK", &[], &pattern(seed, 0, n));
        }
        "/gzip" => {
            let n: usize = req.query("n").and_then(|v| v.parse().ok()).unwrap_or(1000);
            respond(&mut s, "200 OK", &[("Content-Encoding", "gzip".into())], &gzip_zeros(n));
        }
        "/stream" => {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n");
            for part in ["one,", "two,", "three"] {
                let _ = s.write_all(format!("{:x}\r\n{part}\r\n", part.len()).as_bytes());
                let _ = s.flush();
                thread::sleep(Duration::from_millis(60));
            }
            let _ = s.write_all(b"0\r\n\r\n");
        }
        "/slow-head" => {
            thread::sleep(Duration::from_millis(3000));
            respond(&mut s, "200 OK", &[], b"late");
        }
        "/slow-body" => {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 2048\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(&[b'1'; 1024]);
            let _ = s.flush();
            thread::sleep(Duration::from_millis(3000));
            let _ = s.write_all(&[b'2'; 1024]);
        }
        "/cut" => {
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 2048\r\nConnection: close\r\n\r\n");
            let _ = s.write_all(&[b'0'; 1024]);
            let _ = s.flush();
            thread::sleep(Duration::from_millis(50));
            let _ = s.shutdown(Shutdown::Both);
        }
        "/image.png" => respond(&mut s, "200 OK", &[("Content-Type", "image/png".into())], &crate::image::png::encode(&IMAGE_RGBA.concat(), 2, 2)),
        "/ws" => websocket(s, &req)?,
        // An answer under CORS, its headers the query's (`allow`, `methods`, `headers`, `expose`, `age`; `preflight`, the
        // status of an OPTIONS), each request kept for the test (`cors_seen`).
        "/cors" => {
            let line = |k: &str| req.header(k).unwrap_or("-").to_string();
            REFERERS_SEEN.lock().unwrap().push((port, format!("{} {}", req.method, line("referer"))));
            CORS_SEEN.lock().unwrap().push((
                port,
                format!("{} {} {} {} {}", req.method, line("origin"), line("access-control-request-method"), line("access-control-request-headers"), line("cookie")),
            ));
            let mut headers = vec![("X-Secret", "s".to_string()), ("X-Shown", "yes".to_string()), ("Content-Type", "text/plain".to_string())];
            for (name, key) in [
                ("Access-Control-Allow-Origin", "allow"),
                ("Access-Control-Allow-Methods", "methods"),
                ("Access-Control-Allow-Headers", "headers"),
                ("Access-Control-Expose-Headers", "expose"),
                ("Access-Control-Max-Age", "age"),
                ("Location", "to"),
                ("Referrer-Policy", "policy"),
            ] {
                if let Some(v) = req.query(key) {
                    headers.push((name, v));
                }
            }
            let status = match req.method.as_str() {
                "OPTIONS" => req.query("preflight").unwrap_or_else(|| "204".into()),
                _ if req.query("to").is_some() => "302".into(),
                _ => "200".into(),
            };
            respond(&mut s, &format!("{status} Said"), &headers, if req.method == "OPTIONS" { b"" } else { b"secret" });
        }
        _ => respond(&mut s, "404 Not Found", &[], format!("no route {route} on {port}").as_bytes()),
    }
    Ok(())
}

fn websocket(mut s: TcpStream, req: &HttpRequest) -> std::io::Result<()> {
    // ?origin=X: refused (403) unless the handshake's Origin is X, as servers that check it do.
    if let Some(want) = req.query("origin")
        && req.header("origin") != Some(want.as_str())
    {
        respond(&mut s, "403 Forbidden", &[], format!("origin {:?}", req.header("origin")).as_bytes());
        return Ok(());
    }
    // ?app=X: the same of the header an app's listener adds.
    if let Some(want) = req.query("app")
        && req.header("x-app") != Some(want.as_str())
    {
        respond(&mut s, "403 Forbidden", &[], b"no x-app");
        return Ok(());
    }
    let key = req.header("sec-websocket-key").unwrap_or("");
    let accept = base64(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()));
    let offered: Vec<&str> = req.header("sec-websocket-protocol").map(|p| p.split(',').map(str::trim).collect()).unwrap_or_default();
    let mut head = format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n");
    if offered.contains(&"chat") {
        head.push_str("Sec-WebSocket-Protocol: chat\r\n");
    }
    if req.query("rogue").is_some() {
        head.push_str("Sec-WebSocket-Protocol: rogue\r\n");
    }
    head.push_str("\r\n");
    s.write_all(head.as_bytes())?;
    loop {
        let (opcode, payload) = read_frame(&mut s)?;
        match opcode {
            1 if payload == b"close-me" => {
                let mut p = 4001u16.to_be_bytes().to_vec();
                p.extend_from_slice(b"bye");
                write_frame(&mut s, 8, &p)?;
                let _ = read_frame(&mut s);
                return Ok(());
            }
            1 if payload == b"drop" => {
                s.shutdown(Shutdown::Both)?;
                return Ok(());
            }
            1 if payload == b"big" => write_frame(&mut s, 2, &vec![7u8; 2000])?,
            1 if payload.starts_with(b"later:") => {
                let ms: u64 = String::from_utf8_lossy(&payload[6..]).parse().unwrap_or(0);
                thread::sleep(Duration::from_millis(ms));
                write_frame(&mut s, 1, b"late")?;
            }
            1 | 2 => write_frame(&mut s, opcode, &payload)?,
            8 => {
                write_frame(&mut s, 8, &payload)?;
                return Ok(());
            }
            9 => write_frame(&mut s, 10, &payload)?,
            _ => {}
        }
    }
}

fn read_frame(s: &mut TcpStream) -> std::io::Result<(u8, Vec<u8>)> {
    let mut h = [0u8; 2];
    s.read_exact(&mut h)?;
    let opcode = h[0] & 0x0f;
    let mut len = (h[1] & 0x7f) as u64;
    if len == 126 {
        let mut b = [0u8; 2];
        s.read_exact(&mut b)?;
        len = u16::from_be_bytes(b) as u64;
    } else if len == 127 {
        let mut b = [0u8; 8];
        s.read_exact(&mut b)?;
        len = u64::from_be_bytes(b);
    }
    let mut mask = [0u8; 4];
    if h[1] & 0x80 != 0 {
        s.read_exact(&mut mask)?;
    }
    let mut payload = vec![0u8; len as usize];
    s.read_exact(&mut payload)?;
    for (i, b) in payload.iter_mut().enumerate() {
        *b ^= mask[i % 4];
    }
    Ok((opcode, payload))
}

fn write_frame(s: &mut TcpStream, opcode: u8, payload: &[u8]) -> std::io::Result<()> {
    let mut f = vec![0x80 | opcode];
    match payload.len() {
        n if n < 126 => f.push(n as u8),
        n if n < 65536 => {
            f.push(126);
            f.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            f.push(127);
            f.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    f.extend_from_slice(payload);
    s.write_all(&f)?;
    s.flush()
}

fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn base64(data: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// `n` zero bytes, gzipped with deflate's fixed codes (a literal, then matches of 258 at distance 1): about 160 to 1,
/// a decompression bomb in a few lines.
fn gzip_zeros(n: usize) -> Vec<u8> {
    struct Bits {
        out: Vec<u8>,
        acc: u32,
        count: u32,
    }
    impl Bits {
        fn put(&mut self, value: u32, n: u32) {
            for i in 0..n {
                self.acc |= ((value >> i) & 1) << self.count;
                self.count += 1;
                if self.count == 8 {
                    self.out.push(self.acc as u8);
                    self.acc = 0;
                    self.count = 0;
                }
            }
        }
        /// A Huffman code, most significant bit first.
        fn code(&mut self, code: u32, n: u32) {
            for i in (0..n).rev() {
                self.put((code >> i) & 1, 1);
            }
        }
    }
    let mut b = Bits { out: vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255], acc: 0, count: 0 };
    b.put(1, 1);
    b.put(1, 2);
    let mut left = n;
    let literal_zero = |b: &mut Bits| b.code(0x30, 8);
    if left > 0 {
        literal_zero(&mut b);
        left -= 1;
    }
    while left >= 258 {
        b.code(0xC5, 8); // length 258 (code 285)
        b.code(0, 5); // distance 1
        left -= 258;
    }
    for _ in 0..left {
        literal_zero(&mut b);
    }
    b.code(0, 7); // end of block
    if b.count > 0 {
        b.out.push(b.acc as u8);
    }
    let mut crc = 0xFFFF_FFFFu32;
    for _ in 0..n {
        crc ^= 0;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    b.out.extend_from_slice(&(!crc).to_le_bytes());
    b.out.extend_from_slice(&(n as u32).to_le_bytes());
    b.out
}

/// `/image.png`'s pixels (2 x 2, one half transparent).
const IMAGE_RGBA: [[u8; 4]; 4] = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [10, 20, 30, 0]];

fn allow(server: &Server) -> String {
    format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"]}}}}"#, server.port)
}

/// A server that keeps the paths it is asked for, and answers each with a picture (404 without `there`), one with `slow`
/// in its address after 300 ms.
fn pictures(there: bool) -> (u16, std::sync::Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = std::sync::Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let seen = seen.clone();
            thread::spawn(move || {
                let Some(request) = read_request(&mut stream) else { return };
                if request.path.contains("slow") {
                    thread::sleep(Duration::from_millis(300));
                }
                seen.lock().unwrap().push(request.path);
                let kind = [("Content-Type", "image/png".into()), ("Cache-Control", "no-store".into())];
                let picture = crate::image::png::encode(&IMAGE_RGBA.concat(), 2, 2);
                _ = if there { respond(&mut stream, "200 OK", &kind, &picture) } else { respond(&mut stream, "404 Not Found", &[], b"") };
            });
        }
    });
    (port, asked)
}

/// Markup in a document without a window asks for nothing and runs nothing: a template's contents, whatever put it there,
/// DOMParser's documents and createHTMLDocument's. A page that cleans markup reads it there first. (Chromium 152 asks for
/// the page's own image alone, of the same script: 2026-12-23, a server on this machine counting the requests.)
#[test]
fn security_inert_markup_asks_for_nothing_and_runs_nothing() {
    let (port, asked) = pictures(false);
    let origin = format!("http://127.0.0.1:{port}");
    // Files of the page's own origin, which its host is asked for, and of another's, which the bridge asks itself.
    let own_page = Page::web(&format!("{origin}/"));
    let other_page = Page::new(Some(&format!(r#"{{"net":{{"allow":["{origin}"]}}}}"#)), "file:///site/index.html");
    for (p, base) in [(own_page, ""), (other_page, &*origin)] {
        p.eval(&format!("globalThis.base = '{base}';"));
        p.eval(include_str!("inert_markup.js"));
        p.wait("fired.includes('page')", 15);
        p.run("await new Promise((r) => setTimeout(r, 300)); return 0;");
        p.call("__lily_mutations", "");
        let own = |text: &str| text.contains("/page/img.png");
        let files = |text: &str| [".png", ".html", ".css", ".js", ".mp"].iter().any(|kind| text.contains(kind));
        // (A style's value is judged by its text: nothing is asked for.)
        let host: Vec<String> = p.log.lock().unwrap().said.iter().filter(|(op, arg)| op != "css.refused" && files(arg)).map(|(op, arg)| format!("{op} {arg:.200}")).collect();
        let server: Vec<String> = asked.lock().unwrap().drain(..).collect();
        assert!(host.iter().chain(&server).all(|said| own(said)), "the host: {host:#?}, the server: {server:?}");
        // (The page's own image is seen asked for: the others would be.)
        assert!(host.iter().any(|said| said.starts_with("fetch")) && server.is_empty() == base.is_empty(), "{host:?} {server:?}");
        assert_eq!(p.eval("JSON.stringify(fired)"), r#"["page"]"#);
    }
}

/// The pictures of a style and of an svg `image` are asked for as they come out of a template: moved, cloned, imported.
#[test]
fn the_pictures_of_styles_and_svgs_are_asked_for_as_they_leave_a_template() {
    let (port, asked) = pictures(true);
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"]}}}}"#)), "file:///site/index.html");
    let asked_now = || {
        p.run("await new Promise((r) => setTimeout(r, 300)); return 0;");
        let mut paths: Vec<String> = asked.lock().unwrap().drain(..).collect();
        paths.sort();
        paths
    };
    let make = "(name) => { const t = document.createElement('template'), at = 'http://127.0.0.1:PORT/' + name;
        t.innerHTML = `<div style=\"background-image: url(${at}-style.png)\"><svg><image href=\"${at}-svg.png\"/></svg></div>`; return t.content; }";
    p.eval(&format!("globalThis.make = {}; globalThis.made = ['moved', 'cloned', 'imported'].map(make); 0", make.replace("PORT", &port.to_string())));
    assert_eq!(asked_now(), Vec::<String>::new());
    p.eval("document.body.append(made[0]); document.body.append(made[1].cloneNode(true)); document.body.append(document.importNode(made[2], true)); 0");
    assert_eq!(asked_now(), ["/cloned-style.png", "/cloned-svg.png", "/imported-style.png", "/imported-svg.png", "/moved-style.png", "/moved-svg.png"]);
}

/// What nodes going between the page and a template ask for, and their events: an image is let go of as it goes in and
/// asked for again as it comes out. (The frame's and the sheet's are the host's: not here.)
#[test]
fn security_an_image_put_in_a_template_is_let_go_of_and_asked_for_again_out_of_it() {
    let (port, asked) = pictures(true);
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"]}}}}"#)), "file:///site/index.html");
    let run = include_str!("moved_nodes.js").trim_end();
    let said = p.run(&format!("return (await {run}('http://127.0.0.1:{port}')).split('\\n').filter((l) => !/^(frame|sheet) /.test(l));"));
    let chromium: Vec<String> = include_str!("moved_nodes.txt").lines().filter(|l| !l.starts_with("frame ") && !l.starts_with("sheet ")).map(crate::json::quote).collect();
    assert_eq!(said, format!("[{}]", chromium.join(",")));
    // (Each once: the bridge keeps the pictures it had by their address. Chromium, told `no-store`, asks again for the
    // two that had been asked for before they went in.)
    let mut asked = asked.lock().unwrap().clone();
    asked.sort();
    let names = ["adopted", "cloned", "copied", "documentParsed", "imported", "loaded", "loading", "parsed", "set", "srcset"];
    assert_eq!(asked, names.map(|name| format!("/{name}.png{}", if name == "loading" { "?slow" } else { "" })));
}

/// What `/cors` was asked, by the server's port: `<method> <origin> <method asked> <headers asked> <cookie>`.
static CORS_SEEN: Mutex<Vec<(u16, String)>> = Mutex::new(Vec::new());

fn cors_seen(s: &Server) -> Vec<String> {
    let mut all = CORS_SEEN.lock().unwrap();
    let mine = all.iter().filter(|(p, _)| *p == s.port).map(|(_, t)| t.clone()).collect();
    all.retain(|(p, _)| *p != s.port);
    mine
}

/// What `/cors` was told of the page that asked, by the server's port: `<method> <referer>`.
static REFERERS_SEEN: Mutex<Vec<(u16, String)>> = Mutex::new(Vec::new());

fn referers_seen(s: &Server) -> Vec<String> {
    let mut all = REFERERS_SEEN.lock().unwrap();
    let mine = all.iter().filter(|(p, _)| *p == s.port).map(|(_, t)| t.clone()).collect();
    all.retain(|(p, _)| *p != s.port);
    mine
}

// ---- What works. ----

/// A page's Content-Security-Policy, as its host says it, holds for what it asks for over the bridge's own network: a fetch, an
/// XMLHttpRequest, where a redirection leads, a WebSocket. What it refuses reaches no server; the console says why in
/// Chromium's words (unbound-electron's test/fixtures/policy-text/chromium.json).
#[test]
fn security_a_page_from_the_web_connects_where_its_policy_lets_it() {
    let (s, other) = (server(), server());
    let (at, there) = (format!("http://127.0.0.1:{}", s.port), format!("http://127.0.0.1:{}", other.port));
    let ask = |policies: &str, script: &str| {
        let more = if policies.is_empty() { String::new() } else { format!(",\"policies\":{}", crate::json::quote(policies)) };
        let p = Page::web_with("http://page.test/a/index.html", &more);
        let said = p.run(&format!("const read = (a) => fetch(a).then((r) => r.status, () => 'refused'); return await Promise.all([{script}]);"));
        p.assert_no_leak();
        let console = p.log.lock().unwrap().console.join("\n");
        (said, cors_seen(&s).len(), cors_seen(&other).len(), console)
    };
    let fetches = format!("read('{at}/cors?allow=*'), read('{there}/cors?allow=*')");
    let (said, here, elsewhere, console) = ask("", &fetches);
    assert_eq!((said.as_str(), console.contains("Content Security Policy")), ("[200,200]", false));
    assert!(here > 0 && elsewhere > 0);
    for policies in [format!("connect-src {at}"), format!("default-src {at}"), format!("connect-src {at}; default-src *"), format!("connect-src *, connect-src {at}")] {
        let (said, here, elsewhere, console) = ask(&policies, &fetches);
        assert_eq!((said.as_str(), here > 0, elsewhere), ("[200,\"refused\"]", true, 0), "{policies}");
        assert!(console.contains(&format!("Connecting to '{there}/cors?allow=*' violates the following Content Security Policy directive: ")), "{policies}: {console}");
    }
    // Sent on: refused where it may not go, let through where it may, whatever the path the policy says.
    let sent_on = format!("read('{at}/cors?allow=*&to={}')", format!("{there}/cors?allow=*").replace(':', "%3A").replace('/', "%2F").replace('?', "%3F").replace('*', "%2A"));
    for (policies, came) in [(String::new(), ("[200]", 1)), (format!("connect-src {at}"), ("[\"refused\"]", 0)), (format!("connect-src {at} {there}/elsewhere"), ("[200]", 1))] {
        let (said, _, elsewhere, _) = ask(&policies, &sent_on);
        assert_eq!((said.as_str(), elsewhere), came, "{policies}");
    }
    let xhr = format!("new Promise((d) => {{ const x = new XMLHttpRequest(); x.open('GET', '{there}/cors?allow=*'); x.onload = () => d('read'); x.onerror = () => d('refused'); x.send(); }})");
    assert_eq!(ask("connect-src 'self'", &xhr).0, "[\"refused\"]");
    let socket = |policies: &str| ask(policies, &format!("new Promise((d) => {{ const w = new WebSocket('ws://127.0.0.1:{}/ws'); const e = []; w.onopen = () => d('open'); w.onerror = () => e.push('error'); w.onclose = (c) => d(e + ' ' + c.code); }})", s.port)).0;
    assert_eq!([socket(""), socket(&format!("connect-src {at}")), socket(&format!("connect-src ws://127.0.0.1:{}", s.port))], ["[\"open\"]", "[\"error 1006\"]", "[\"open\"]"]);
}

/// A page's Content-Security-Policy, as its host says it, keeps the texts of its markup that are scripts from being run: an
/// element's a script puts in, an attribute's, an address's. The console says why, no event does.
#[test]
fn security_a_page_from_the_web_runs_the_texts_its_policy_lets_it() {
    let run = |policies: &str| {
        let p = Page::web_with("http://page.test/a/index.html", &format!(",\"policies\":{}", crate::json::quote(policies)));
        let said = p.run(
            "const put = (text, nonce) => { const s = document.createElement('script'); s.textContent = text; if (nonce) s.nonce = nonce; s.onerror = () => out.push('error'); document.head.append(s); };
             globalThis.out = []; put(\"out.push('text')\"); put(\"out.push('nonce')\", 'good'); put(\"out.push('bad')\", 'go\\nod');
             const b = document.createElement('button'); b.setAttribute('onclick', \"out.push('attribute')\"); document.body.append(b); b.click();
             b.onclick = () => out.push('function'); b.click();
             const a = document.createElement('a'); a.href = \"javascript:void out.push('address')\"; document.body.append(a); a.click();
             await new Promise((d) => setTimeout(d, 30)); return out;",
        );
        p.assert_no_leak();
        let refused = p.log.lock().unwrap().console.iter().filter(|l| l.contains("Content Security Policy")).count();
        (said, refused)
    };
    let all = r#"["text","nonce","bad","attribute","function","address"]"#;
    assert_eq!([run(""), run("script-src 'unsafe-inline'"), run("img-src 'none'")], [(all.to_owned(), 0), (all.to_owned(), 0), (all.to_owned(), 0)]);
    assert_eq!(run("script-src 'self'"), (r#"["function"]"#.to_owned(), 5));
    assert_eq!(run("default-src 'self'; style-src 'unsafe-inline'"), (r#"["function"]"#.to_owned(), 5));
    assert_eq!(run("script-src 'nonce-good'"), (r#"["nonce","function"]"#.to_owned(), 4));
    assert_eq!(run("script-src 'nonce-good' 'strict-dynamic'"), (r#"["text","nonce","bad","function"]"#.to_owned(), 2));
}

/// What a page's fetch and XMLHttpRequest say of its address to another origin, over the bridge's own network: what their
/// policy lets, the request's own, else the page's as its script asks, else its answer's. (Chromium 152's lines, as
/// unbound-electron's test/fixtures/referrer-policies/chromium.txt has them. It was the page's origin, whatever the policy.)
#[test]
fn security_a_page_from_the_web_says_of_itself_what_its_policy_lets_it() {
    let (s, other) = (server(), server());
    let at = |query: &str| format!("http://127.0.0.1:{}/cors?allow=*{query}", s.port);
    const WHOLE: &str = "http://page.test/a/index.html?q=1";
    const ORIGIN: &str = "http://page.test/";
    let ask = |answer: &str, script: &str| {
        let p = Page::web(&format!("{WHOLE}#part"));
        p.log.lock().unwrap().answers_policy = answer.into();
        p.run(&format!("const at = '{}'; {script}; return 0;", at("")));
        p.assert_no_leak();
        referers_seen(&s)
    };
    let xhr = "await new Promise((d) => { const x = new XMLHttpRequest(); x.open('GET', at); x.onloadend = d; x.send(); })";
    let meta = |policy: &str| format!("{{ const m = document.createElement('meta'); m.name = 'referrer'; m.content = '{policy}'; document.head.append(m); }}");
    for (policy, said) in [("", ORIGIN), ("no-referrer", "-"), ("same-origin", "-"), ("origin", ORIGIN), ("strict-origin", ORIGIN), ("unsafe-url", WHOLE), ("no-referrer-when-downgrade", WHOLE)] {
        let twice = [format!("GET {said}"), format!("GET {said}")];
        assert_eq!(ask(policy, &format!("await fetch(at); {xhr}")), twice, "its answer's, {policy:?}");
        assert_eq!(ask("same-origin", &format!("{} await fetch(at); {xhr}", meta(policy))), if policy.is_empty() { ["GET -", "GET -"].map(String::from) } else { twice }, "its page's, {policy:?}");
        let own = format!("await fetch(at, {{ referrerPolicy: '{policy}' }}); await fetch(new Request(at, {{ referrerPolicy: '{policy}' }}))");
        assert_eq!(ask("", &own), [format!("GET {said}"), format!("GET {said}")], "its own, {policy:?}");
    }
    // As its script asks, not once its body is read.
    let later = format!("const asked = fetch(at, {{ method: 'POST', body: new Blob(['a']).stream(), duplex: 'half' }}); {} await asked", meta("unsafe-url"));
    assert_eq!(ask("no-referrer", &later), ["POST -"]);
    // An address its script says instead, of the page's own origin; nobody.
    assert_eq!(ask("unsafe-url", "await fetch(at, { referrer: '/other?of=mine#x' }); await fetch(at, { referrer: '' })"), ["GET http://page.test/other?of=mine", "GET -"]);
    // The question asked first says it too.
    assert_eq!(ask("unsafe-url", &format!("await fetch('{}', {{ method: 'PUT' }})", at("&methods=PUT"))), [format!("OPTIONS {WHOLE}"), format!("PUT {WHOLE}")]);
    // Sent on, by the policy of the answer that sends it, and never more than was said.
    let to = |policy: &str| format!("{}&to=http%3A%2F%2F127.0.0.1%3A{}%2Fcors%3Fallow%3D*", at(&format!("&policy={policy}")), other.port);
    for (page, policy, first, then) in [("unsafe-url", "origin", WHOLE, ORIGIN), ("unsafe-url", "no-referrer", WHOLE, "-"), ("origin", "unsafe-url", ORIGIN, ORIGIN), ("unsafe-url", "nonsense", WHOLE, WHOLE)] {
        assert_eq!(ask(page, &format!("await fetch('{}')", to(policy))), [format!("GET {first}")]);
        assert_eq!(referers_seen(&other), [format!("GET {then}")], "{page}, then {policy}");
    }
}

/// A page from the web (the host's `network`, an address of the web) reads of another origin what that origin lets it,
/// as in a browser: natively checked on each answer, a question asked first for a request no form could send, and why it
/// was refused told to the console alone.
#[test]
fn security_a_page_from_the_web_reads_of_another_origin_what_it_lets_it() {
    let (s, other) = (server(), server());
    let p = Page::web("https://page.test/a/index.html");
    // (`https` pages reach no http address: the page of these tests is an http one.)
    assert_eq!(p.run(&format!("try {{ await fetch('http://127.0.0.1:{}/cors?allow=*'); return 'read'; }} catch (e) {{ return e.message; }}", s.port)), r#""Failed to fetch""#);
    let p = Page::web("http://page.test/a/index.html");
    let get = |url: &str, init: &str| {
        p.run(&format!("try {{ const r = await fetch('{url}', {init}); return [r.type, r.status, await r.text(), r.headers.get('x-secret'), r.headers.get('x-shown')]; }} catch (e) {{ return e.name + ': ' + e.message; }}"))
    };
    let at = |query: &str| format!("http://127.0.0.1:{}/cors?{query}", s.port);
    let said = |n: usize| p.log.lock().unwrap().console.iter().skip(n).cloned().collect::<Vec<_>>().join(" | ");
    const REFUSED: &str = r#""TypeError: Failed to fetch""#;

    // Not let in: the request went, nothing of its answer came, whatever the page says of itself.
    assert_eq!(get(&at("x=1"), "{}"), REFUSED);
    assert!(said(0).contains("from origin 'http://page.test' has been blocked by CORS policy: No 'Access-Control-Allow-Origin' header"), "{}", said(0));
    assert_eq!(get(&at("allow=http://elsewhere.test"), "{ headers: { Origin: 'http://elsewhere.test' } }"), REFUSED);
    assert_eq!(cors_seen(&s), ["GET http://page.test - - -"; 2]);
    // Everyone, or the page: read, with the headers exposed.
    assert_eq!(get(&at("allow=*"), "{}"), r#"["cors",200,"secret",null,null]"#);
    assert_eq!(get(&at("allow=http://page.test&expose=X-Shown"), "{ method: 'POST', body: 'a' }"), r#"["cors",200,"secret",null,"yes"]"#);
    assert_eq!(cors_seen(&s), ["GET http://page.test - - -", "POST http://page.test - - -"]);

    // A request no form could send asks first, and does not go when it is refused.
    assert_eq!(get(&at("allow=*"), "{ method: 'DELETE' }"), REFUSED);
    assert_eq!(get(&at("allow=*&preflight=404"), "{ headers: { 'X-A': '1' } }"), REFUSED);
    assert_eq!(get(&at("allow=*&headers=x-b"), "{ method: 'POST', body: '{}', headers: { 'Content-Type': 'application/json' } }"), REFUSED);
    assert_eq!(
        cors_seen(&s),
        ["OPTIONS http://page.test DELETE - -", "OPTIONS http://page.test GET x-a -", "OPTIONS http://page.test POST content-type -"]
    );
    // Let through, and not asked again while it holds.
    let init = "{ method: 'PUT', body: 'b', headers: { 'X-A': '1' } }";
    for _ in 0..2 {
        assert_eq!(get(&at("allow=*&methods=PUT&headers=X-A&age=60"), init), r#"["cors",200,"secret",null,null]"#);
    }
    assert_eq!(cors_seen(&s), ["OPTIONS http://page.test PUT x-a -", "PUT http://page.test - - -", "PUT http://page.test - - -"]);

    // A redirection is an answer too; to a third origin, the request is from nowhere.
    let to = |allow: &str| format!("http%3A%2F%2F127.0.0.1%3A{}%2Fcors%3Fallow%3D{allow}", other.port);
    assert_eq!(get(&at(&format!("to={}", to("*"))), "{}"), REFUSED);
    assert!(cors_seen(&other).is_empty(), "not followed");
    assert_eq!(get(&at(&format!("allow=*&to={}", to("http%3A%2F%2Fpage.test"))), "{}"), REFUSED);
    assert_eq!(get(&at(&format!("allow=*&to={}", to("null"))), "{}"), r#"["cors",200,"secret",null,null]"#);
    assert_eq!(cors_seen(&other), ["GET null - - -"; 2]);

    // An XMLHttpRequest, the same; its refusal is an error event.
    let xhr = |query: &str| {
        p.run(&format!("return await new Promise((d) => {{ const x = new XMLHttpRequest(); x.open('GET', '{}'); x.onload = () => d([x.status, x.responseText, x.getResponseHeader('x-secret')]); x.onerror = () => d(['error', x.status, x.responseText]); x.send(); }});", at(query)))
    };
    assert_eq!(xhr("allow=*"), r#"[200,"secret",null]"#);
    assert_eq!(xhr("x=1"), r#"["error",0,""]"#);

    // A window whose app turned web security off reads them all (said once, as every flag of the host's).
    let read = format!("try {{ return await (await fetch('{}')).text(); }} catch (e) {{ return e.message; }}", at("x=1"));
    assert_eq!(Page::web_with("http://page.test/", r#","noWebSecurity":true"#).run(&read), r#""secret""#);
    assert_eq!(Page::web_with("http://page.test/", r#","noWebSecurity":true,"noWebSecurity":true"#).run(&read), r#""Failed to fetch""#);

    // With its cookies, or opaque: the host's to make, never the bridge's own network's.
    cors_seen(&s);
    p.run(&format!("for (const init of [{{ credentials: 'include' }}, {{ mode: 'no-cors' }}, {{ mode: 'same-origin' }}]) await fetch('{}', init).catch(() => {{}}); return 1;", at("allow=*")));
    p.run(&format!("await new Promise((d) => {{ const x = new XMLHttpRequest(); x.withCredentials = true; x.open('GET', '{}'); x.onloadend = d; x.send(); }}); return 1;", at("allow=*")));
    assert_eq!(p.log.lock().unwrap().fetched.len(), 4);
    assert!(cors_seen(&s).is_empty());
    p.assert_no_leak();
}

/// A page of an application's own scheme is held to CORS as one of the web is, its origin the host's word; a page on the disk is not, as in
/// Electron. With its cookies, or opaque, a request is the host's to make.
#[test]
fn security_a_page_of_an_own_scheme_reads_of_another_origin_what_it_lets_it() {
    let s = server();
    let at = |query: &str| format!("http://127.0.0.1:{}/cors?{query}", s.port);
    let get = |p: &Page, url: &str, init: &str| {
        p.run(&format!("try {{ const r = await fetch('{url}', {init}); return [r.type, await r.text(), r.headers.get('x-secret')]; }} catch (e) {{ return e.name + ': ' + e.message; }}"))
    };
    const REFUSED: &str = r#""TypeError: Failed to fetch""#;
    let own = |origin: &str| Page::said("app-x://host/index.html", &format!(r#","standardSchemes":["app-x"],"corsOrigin":"{origin}""#));
    let p = own("app-x://host");
    assert_eq!(get(&p, &at("x=1"), "{}"), REFUSED);
    assert!(p.log.lock().unwrap().console.join("").contains("from origin 'app-x://host' has been blocked by CORS policy"), "{:?}", p.log.lock().unwrap().console);
    assert_eq!(get(&p, &at("allow=null"), "{}"), REFUSED);
    assert_eq!(get(&p, &at("allow=*"), "{}"), r#"["cors","secret",null]"#);
    assert_eq!(get(&p, &at("allow=app-x://host"), "{}"), r#"["cors","secret",null]"#);
    assert_eq!(get(&p, &at("allow=*"), "{ headers: { 'X-A': '1' } }"), REFUSED);
    assert_eq!(cors_seen(&s), ["GET app-x://host - - -", "GET app-x://host - - -", "GET app-x://host - - -", "GET app-x://host - - -", "OPTIONS app-x://host GET x-a -"]);
    // A WebSocket says where it is from.
    let open = |p: &Page, query: &str| p.run(&format!("return await new Promise((d) => {{ const w = new WebSocket('ws://127.0.0.1:{}/ws?{query}'); w.onopen = () => d('open'); w.onerror = () => d('error'); }});", s.port));
    assert_eq!(open(&p, "origin=app-x%3A%2F%2Fhost"), r#""open""#);
    // (Its cookies, an opaque answer, a picture.)
    for init in ["{ credentials: 'include' }", "{ mode: 'no-cors' }", "{ keepalive: true }"] {
        get(&p, &at("allow=*"), init);
    }
    assert_eq!(p.log.lock().unwrap().fetched.len(), 3);
    assert!(cors_seen(&s).is_empty());
    // A scheme that is not standard: from nowhere. Said twice, or with web security off: as the host's silence.
    assert_eq!(get(&own("null"), &at("allow=null"), "{}"), r#"["cors","secret",null]"#);
    let read = |said: &str, href: &str| get(&Page::said(href, said), &at("x=1"), "{}");
    assert_eq!(read(r#","corsOrigin":"app-x://host","noWebSecurity":true"#, "app-x://host/"), r#"["cors","secret","s"]"#);
    assert_eq!(read("", "file:///site/index.html"), r#"["cors","secret","s"]"#);
    p.assert_no_leak();
}

/// A page whose session listens to its requests sends none itself, whatever it is: each is the host's. A WebSocket opens once the session
/// said so, with the headers it adds, and not at all when it cancels it.
#[test]
fn security_a_filtered_page_sends_nothing_of_its_own() {
    let s = server();
    for (href, said) in [("file:///site/index.html", ""), ("app-x://host/", r#","corsOrigin":"app-x://host""#), ("http://page.test/", r#","network":true"#)] {
        let p = Page::said(href, said);
        p.log.lock().unwrap().filtered = true;
        let url = format!("http://127.0.0.1:{}/cors?allow=*", s.port);
        p.run(&format!("for (const init of [{{}}, {{ mode: 'no-cors' }}, {{ credentials: 'include' }}, {{ keepalive: true }}, {{ method: 'POST', body: 'a' }}]) await fetch('{url}', init).catch(() => {{}}); return 1;"));
        p.run(&format!("await new Promise((d) => {{ const x = new XMLHttpRequest(); x.open('GET', '{url}'); x.onloadend = d; x.send(); }}); navigator.sendBeacon('{url}', 'x'); return 1;"));
        assert!(cors_seen(&s).is_empty(), "{href}");
        assert_eq!(p.log.lock().unwrap().fetched.len(), 6, "{href}: {:?}", p.log.lock().unwrap().fetched);
        let open = |answer: &str| {
            p.log.lock().unwrap().sockets = answer.into();
            p.run(&format!("return await new Promise((d) => {{ const w = new WebSocket('ws://127.0.0.1:{}/ws?app=7'), e = []; w.onopen = () => {{ e.push('open'); w.close(); }}; w.onerror = () => e.push('error'); w.onclose = () => d([...e, w.readyState]); }});", s.port))
        };
        assert_eq!(open(r#"{"status":101,"headers":{"x-app":"7"}}"#), r#"["open",3]"#, "{href}");
        assert_eq!(open(r#"{"status":101,"headers":{}}"#), r#"["error",3]"#, "{href}: the server is not given what it asks");
        assert_eq!(open("null"), r#"["error",3]"#, "{href}: cancelled");
        // Closed before its session answered: it never opens.
        p.log.lock().unwrap().sockets = r#"{"status":101,"headers":{"x-app":"7"}}"#.into();
        let closed = p.run(&format!("return await new Promise((d) => {{ const w = new WebSocket('ws://127.0.0.1:{}/ws?app=7'), e = []; w.onopen = () => e.push('open'); w.onclose = () => d([...e, w.readyState]); w.close(); }});", s.port));
        assert_eq!(closed, "[3]", "{href}");
        // Its session listens no more: the page's own network again.
        p.log.lock().unwrap().filtered = false;
        p.run(&format!("await fetch('{url}').catch(() => {{}}); return 1;"));
        assert_eq!(cors_seen(&s).len(), 1, "{href}");
        p.assert_no_leak();
    }
}

#[test]
fn fetch_reaches_an_allowed_origin_with_its_method_headers_and_bodies_and_streams_the_response() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let base = format!("http://127.0.0.1:{}", s.port);
    let r = p.run(&format!(
        "const r = await fetch('{base}/text');
         return [r.status, r.ok, r.statusText, r.url, r.type, r.headers.get('content-type'), r.headers.get('set-cookie'), r.headers.get('x-multi'), await r.text()];"
    ));
    assert_eq!(r, format!(r#"[200,true,"OK","{base}/text","cors","text/plain",null,"a, b","hello"]"#));

    // A POST with headers, the forbidden ones dropped, each kind of body.
    let r = p.run(&format!(
        "const send = async (body) => (await (await fetch('{base}/echo', {{ method: 'post', body, headers: {{ 'X-Token': 'abc', 'Cookie': 'sid=1', 'Host': 'evil.test', 'Content-Length': '1', 'Connection': 'upgrade', 'Sec-Fetch-Site': 'none' }} }})).json());
         const fd = new FormData(); fd.append('a', '1');
         const text = await send('héllo');
         const out = [text.method, text.headers['x-token'], text.headers.cookie, text.headers.host, text.headers['content-length'], text.headers.connection !== 'upgrade', text.headers['sec-fetch-site'], text.text, text.headers['user-agent'].includes('LilyFrame')];
         out.push((await send(new Uint8Array([1, 2, 250]).buffer)).sum);
         out.push((await send(new Blob(['ab', new Uint8Array([200])]))).sum);
         out.push((await send(fd)).text.includes('name=\"a\"'));
         out.push((await send(new ReadableStream({{ start(c) {{ c.enqueue(new Uint8Array([5, 6])); c.enqueue(new Uint8Array([7])); c.close(); }} }}))).sum);
         return out;"
    ));
    assert_eq!(r, format!(r#"["POST","abc",null,"127.0.0.1:{}","6",true,null,"héllo",true,253,395,true,18]"#, s.port));

    // The body as a stream, chunk by chunk as the server sends them.
    let r = p.run(&format!(
        "const r = await fetch('{base}/stream'); const reader = r.body.getReader(); const parts = [];
         for (;;) {{ const {{ value, done }} = await reader.read(); if (done) break; parts.push(new TextDecoder().decode(value)); }}
         return parts.join('');"
    ));
    assert_eq!(r, r#""one,two,three""#);

    // Redirections: followed (each hop checked), 303 turns a POST into a GET, manual, error.
    let r = p.run(&format!(
        "const a = await fetch('{base}/redirect?to=/text');
         const b = await (await fetch('{base}/redirect?to=/echo&code=303', {{ method: 'POST', body: 'x' }})).json();
         const c = await fetch('{base}/redirect?to=/text', {{ redirect: 'manual' }});
         let d; try {{ await fetch('{base}/redirect?to=/text', {{ redirect: 'error' }}); d = 'resolved'; }} catch (e) {{ d = e.name; }}
         const e = await fetch('{base}/status?code=404');
         return [a.redirected, a.url, await a.text(), b.method, b.length, c.type, c.status, d, e.status, e.ok, await e.text()];"
    ));
    assert_eq!(r, format!(r#"[true,"{base}/text","hello","GET",0,"opaqueredirect",0,"TypeError",404,false,"nope"]"#));

    // The site's own files stay the host's.
    assert_eq!(p.run("return (await (await fetch('/site/data.json')).json()).local;"), "true");
    assert!(p.log.lock().unwrap().fetched.iter().all(|u| u.starts_with("file:")), "{:?}", p.log.lock().unwrap().fetched);
    p.assert_no_leak();
}

/// Chromium's network (docs/cronet.md): the same page, its requests through src/net/cronet.rs, over lilyframe_cronet's
/// stand-in of Chromium's library (plain HTTP/1.1; it answers `Connection: close`, which NSURLSession and WinHTTP do not
/// send). The bridge's rules stay the bridge's: its headers, its redirections, its limits.
#[cfg(feature = "net-cronet")]
#[test]
fn fetch_through_chromiums_network_when_the_process_chose_it() {
    if super::cronet::chromium_chosen() {
        return;
    }
    let s = server();
    super::test_hooks::through_cronet(s.port);
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let base = format!("http://127.0.0.1:{}", s.port);
    let r = p.run(&format!(
        "const a = await fetch('{base}/text');
         const b = await (await fetch('{base}/echo', {{ method: 'POST', body: 'héllo', headers: {{ 'X-Token': 'abc', 'Cookie': 'sid=1' }} }})).json();
         const c = await fetch('{base}/redirect?to=/echo&code=303', {{ method: 'POST', body: 'x' }});
         const cj = await c.json();
         const d = new Uint8Array(await (await fetch('{base}/pattern?n=300000&seed=7')).arrayBuffer());
         const e = await fetch('{base}/status?code=404');
         return [a.status, a.statusText, a.headers.get('set-cookie'), a.headers.get('x-multi'), await a.text(),
                 b.method, b.headers['x-token'], b.headers.cookie, b.text, b.headers.connection, b.headers['user-agent'].includes('LilyFrame'),
                 c.redirected, c.url, cj.method, cj.length, d.length, d.reduce((x, y) => x + y, 0), e.status, await e.text()];"
    ));
    let sum: u64 = pattern(7, 0, 300_000).iter().map(|&b| b as u64).sum();
    assert_eq!(
        r,
        format!(r#"[200,"OK",null,"a, b","hello","POST","abc",null,"héllo","close",true,true,"{base}/echo","GET",0,300000,{sum},404,"nope"]"#)
    );

    // A refused connection is Chromium's error, as a page sees any network failure: a TypeError.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    super::test_hooks::through_cronet(closed);
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{closed}"]}}}}"#)), "file:///site/index.html");
    let r = p.run(&format!("try {{ await fetch('http://127.0.0.1:{closed}/'); return 'resolved'; }} catch (e) {{ return [e.name, e.message]; }}"));
    assert!(r.starts_with(r#"["TypeError","#), "{r}");
    p.assert_no_leak();
}

/// A body made of large parts goes piece by piece (body.rs, 07-window.js's BlobRecord): what the server hears is the
/// blob's bytes as it was made, whatever its parts became since, over a redirection too, and by fetch as by an
/// XMLHttpRequest.
#[test]
fn a_blob_of_large_parts_is_sent_piece_by_piece_and_read_as_one() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let base = format!("http://127.0.0.1:{}", s.port);
    let r = p.run(&format!(
        "const send = (path, body) => new Promise((d) => {{ const x = new XMLHttpRequest(); x.open('POST', '{base}' + path); x.responseType = 'json'; x.onloadend = () => d([x.response.length, x.response.sum]); x.send(body); }});
         const total = (b) => b.reduce((m, n) => m + n, 0);
         const part = new Uint8Array(100000).fill(3), odd = Uint8Array.from({{ length: 70001 }}, (_, i) => i);
         const blob = new Blob([part, 'ab', part, odd.subarray(1), part.buffer, new Blob([odd]), 'c']);
         part.fill(0); odd.fill(0);
         const whole = new Uint8Array(await blob.arrayBuffer());
         const cut = blob.slice(99990, 200010), tail = new Uint8Array(await blob.slice(-3).arrayBuffer());
         const sent = await send('/echo', blob), again = await send('/redirect?to=/echo&code=307', blob);
         const partial = await send('/echo', cut), f = await (await fetch('{base}/echo', {{ method: 'POST', body: blob }})).json();
         return [blob.size, whole.length, total(whole), whole[0], whole[100000], whole[200002], whole[200003], [...tail],
                 sent, again, cut.size, partial, total(new Uint8Array(await cut.arrayBuffer())), f.length, f.sum, (await blob.slice(100000, 100002).text()), new Blob([]).size, (await new Blob([]).text())];"
    ));
    let odd: u64 = (0..70001u64).map(|i| i % 256).sum();
    let sum = 300_000 * 3 + 97 + 98 + 99 + 2 * odd;
    let cut = 100_010 * 3 + 97 + 98 + (0..=8u64).sum::<u64>();
    assert_eq!(
        r,
        format!(
            r#"[440004,440004,{sum},3,97,1,2,[111,112,99],[440004,{sum}],[440004,{sum}],100020,[100020,{cut}],{cut},440004,{sum},"ab",0,""]"#
        )
    );
    p.assert_no_leak();
}

#[test]
fn xml_http_request_over_the_network_with_response_types_upload_progress_timeout_and_abort() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let base = format!("http://127.0.0.1:{}", s.port);
    let xhr = |method: &str, path: &str, setup: &str, body: &str| {
        format!(
            "await new Promise((resolve) => {{ const x = new XMLHttpRequest(); const ev = []; x.open('{method}', '{base}{path}');
               {setup}
               for (const t of ['loadstart', 'progress', 'load', 'error', 'timeout', 'abort', 'loadend']) x.addEventListener(t, () => ev.push(t));
               for (const t of ['loadstart', 'progress', 'load', 'loadend']) x.upload.addEventListener(t, (e) => ev.push('up-' + t + (t === 'load' ? e.loaded : '')));
               x.onreadystatechange = () => ev.push('rs' + x.readyState);
               x.onloadend = () => resolve([x.status, x.getResponseHeader('content-type'), x.responseType === 'arraybuffer' ? x.response.byteLength : x.responseType === 'json' ? x.response.method : x.responseText.length, ev.filter((e, i) => e !== ev[i - 1]).join()]);
               x.send({body}); }})"
        )
    };
    let r = p.run(&format!("return {};", xhr("GET", "/text", "", "null")));
    assert_eq!(r, r#"[200,"text/plain",5,"loadstart,rs2,rs3,progress,rs4,load,loadend"]"#);
    let r = p.run(&format!("return {};", xhr("GET", "/big?n=70000", "x.responseType = 'arraybuffer';", "null")));
    assert!(r.starts_with(r#"[200,null,70000,"loadstart,rs2,rs3,progress"#), "{r}");
    let r = p.run(&format!("return {};", xhr("POST", "/echo", "x.responseType = 'json';", "new Uint8Array(300000)")));
    assert!(r.starts_with(r#"[200,"application/json","POST","loadstart,up-loadstart,up-progress"#) && r.contains("up-load300000,up-loadend,rs2"), "{r}");
    // A timeout, an abort.
    let r = p.run(&format!("return {};", xhr("GET", "/slow-head", "x.timeout = 200;", "null")));
    assert_eq!(r, r#"[0,null,0,"loadstart,rs4,timeout,loadend"]"#);
    let r = p.run(&format!("return {};", xhr("GET", "/slow-head", "setTimeout(() => x.abort(), 50);", "null")));
    assert_eq!(r, r#"[0,null,0,"loadstart,rs4,abort,loadend"]"#);
    // Aborted once some of its body came: a network error, nothing of the body kept, by the page nor by the bridge.
    let r = p.run(&format!(
        "const x = new XMLHttpRequest(); x.open('GET', '{base}/big?n=9000000');
         const before = await new Promise((d) => {{ x.onprogress = () => {{ if (x.readyState === 3) d(x.responseText.length); }}; x.send(); }});
         const seen = []; x.onabort = () => seen.push(x.status, x.responseText, x.getResponseHeader('content-length'));
         x.abort();
         await new Promise((d) => setTimeout(d, 50));
         return [before > 0, seen, x.readyState, x.status, x.response, x._state.parts];"
    ));
    assert_eq!(r, r#"[true,[0,"",null],0,0,"",null]"#);
    {
        let world = crate::world::World::of(p.js).unwrap();
        let inbox = world.slot::<super::Net>().shared.inbox.lock().unwrap();
        assert_eq!((inbox.bytes, inbox.events.len()), (0, 0));
    }
    // As a blob: the same bytes; an address of a blob's gives a copy the page may write, the blob left as it was.
    let r = p.run(&format!(
        "const get = (url, type) => new Promise((d) => {{ const x = new XMLHttpRequest(); x.open('GET', url); x.responseType = type; x.onloadend = () => d(x.response); x.send(); }});
         const a = new Uint8Array(await get('{base}/pattern?n=200000&seed=7', 'arraybuffer')), blob = await get('{base}/pattern?n=200000&seed=7', 'blob');
         const b = new Uint8Array(await blob.arrayBuffer()), url = URL.createObjectURL(blob);
         const mine = new Uint8Array(await get(url, 'arraybuffer')), first = mine[0]; mine.fill(first ^ 255);
         const after = new Uint8Array(await blob.arrayBuffer());
         return [a.length, blob.size, b.every((v, i) => v === a[i]), mine.length, after.every((v, i) => v === a[i]), (await get('{base}/big?n=0', 'blob')).size];"
    ));
    assert_eq!(r, "[200000,200000,true,200000,true,0]");
    // Every byte value both ways, one object at each read, an empty body, and nothing left of the request before it.
    let r = p.run(&format!(
        "const send = (method, path, type, body) => new Promise((d) => {{ x.open(method, '{base}' + path); x.responseType = type; x.onloadend = () => d(x.response); x.send(body); }});
         const x = new XMLHttpRequest();
         const a = await send('GET', '/pattern?n=3000&seed=7', 'arraybuffer', null), same = a === x.response;
         const b = new Uint8Array(await (await fetch('{base}/pattern?n=3000&seed=7')).arrayBuffer());
         const every = Uint8Array.from({{ length: 512 }}, (_, i) => i), sum = every.reduce((m, n) => m + n, 0);
         const e = await send('POST', '/echo', 'json', every);
         const none = await send('GET', '/big?n=0', 'arraybuffer', null);
         const text = await send('GET', '/text', '', null);
         return [a.byteLength, same, new Uint8Array(a).every((v, i) => v === b[i]), new Set(b).size > 200, e.length, e.sum === sum, none && none.byteLength, text, x.responseText === text];"
    ));
    assert_eq!(r, r#"[3000,true,true,true,512,true,0,"hello",true]"#);
    // Synchronous to the network: refused, the thread never blocks.
    let r = p.run(&format!("const x = new XMLHttpRequest(); x.open('GET', '{base}/text', false); try {{ x.send(); return 'sent'; }} catch (e) {{ return e.name; }}"));
    assert_eq!(r, r#""InvalidAccessError""#);
    p.assert_no_leak();
}

#[test]
fn a_websocket_handshake_carries_the_pages_origin() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "http://app.test:8080/index.html");
    let r = p.run(&format!(
        "const open = (u) => new Promise((resolve) => {{ const ws = new WebSocket(u); ws.onopen = () => {{ ws.close(); resolve('open'); }}; ws.onclose = (e) => resolve('closed ' + e.code); }});
         return [await open('ws://127.0.0.1:{0}/ws?origin=http://app.test:8080'), await open('ws://127.0.0.1:{0}/ws?origin=http://other.test')];",
        s.port
    ));
    assert_eq!(r, r#"["open","closed 1006"]"#);
    p.assert_no_leak();
}

#[test]
fn a_websocket_sends_text_and_binary_closes_with_its_code_and_reason_and_counts_what_it_buffers() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let base = format!("ws://127.0.0.1:{}/ws", s.port);
    let r = p.run(&format!(
        "const ws = new WebSocket('{base}', ['superchat', 'chat']); ws.binaryType = 'arraybuffer';
         const got = [];
         await new Promise((resolve) => {{ ws.onopen = resolve; }});
         got.push(ws.readyState, ws.protocol, ws.extensions);
         const next = () => new Promise((resolve) => {{ ws.onmessage = (e) => resolve(e.data); }});
         ws.send('héllo'); got.push(ws.bufferedAmount);
         got.push(await next());
         ws.send(new Uint8Array([1, 2, 3])); const b = await next(); got.push(b instanceof ArrayBuffer, Array.from(new Uint8Array(b)).join('.'));
         ws.binaryType = 'blob'; ws.send(new Blob(['xy'])); const blob = await next(); got.push(blob instanceof Blob, await blob.text());
         // Back to 0 once sent (the echo may come in before the sender thread says so).
         await new Promise((resolve) => {{ const drained = () => (ws.bufferedAmount === 0 ? resolve() : setTimeout(drained, 5)); drained(); }}); got.push(ws.bufferedAmount);
         const closed = new Promise((resolve) => {{ ws.onclose = (e) => resolve([e.code, e.reason, e.wasClean]); }});
         ws.close(4000, 'done'); got.push(ws.readyState);
         got.push(...await closed, ws.readyState);
         try {{ ws.close(1001); }} catch (e) {{ got.push(e.name); }}
         return got;"
    ));
    assert_eq!(r, r#"[1,"chat","",6,"héllo",true,"1.2.3",true,"xy",0,2,4000,"done",true,3,"InvalidAccessError"]"#);

    // The server closes first; then one that drops the connection; a message larger than allowed; a long wait.
    let r = p.run(&format!(
        "const open = (u) => new Promise((resolve) => {{ const ws = new WebSocket(u); const ev = []; ws.onopen = () => ws.send(u.split('#')[0].endsWith('ws') ? 'close-me' : ''); ws.onerror = () => ev.push('error'); ws.onclose = (e) => resolve([...ev, e.code, e.reason, e.wasClean]); }});
         const a = await open('{base}');
         const b = await new Promise((resolve) => {{ const ws = new WebSocket('{base}'); const ev = []; ws.onopen = () => ws.send('drop'); ws.onerror = () => ev.push('error'); ws.onclose = (e) => resolve([...ev, e.code, e.wasClean]); }});
         return [a, b];"
    ));
    assert_eq!(r, r#"[[4001,"bye",true],["error",1006,false]]"#);
    p.assert_no_leak();
}

// ---- What fails, and how. ----

/// `__lily_awaits`, what the host asks before it takes a page for settled (froglight's start-up snapshot).
#[test]
fn the_requests_under_way_are_counted_and_an_open_socket_is_none() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    assert_eq!(p.call("__lily_awaits", ""), "0");
    let r = p.run(&format!(
        "globalThis.c = new AbortController(); fetch('http://127.0.0.1:{0}/slow-head', {{ signal: c.signal }}).catch(() => {{}});
         globalThis.w = new WebSocket('ws://127.0.0.1:{0}/ws'); await new Promise((d) => {{ w.onopen = d; }}); return w.readyState;",
        s.port
    ));
    assert_eq!((r.as_str(), p.call("__lily_awaits", "").as_str()), ("1", "1"));
    p.eval("c.abort(); 0");
    assert_eq!((p.eval("String(w.readyState)").as_str(), p.call("__lily_awaits", "").as_str()), ("1", "0"));
}

#[test]
fn errors_name_the_missing_capability_and_timeouts_aborts_and_closed_connections_fail_cleanly() {
    let s = server();
    let base = format!("http://127.0.0.1:{}", s.port);
    // Nothing declared: the host is asked as before, and the error names the capability.
    let p = Page::new(None, "file:///site/index.html");
    let r = p.run(&format!("try {{ await fetch('{base}/text'); return 'fetched'; }} catch (e) {{ return e.name + ': ' + e.message; }}"));
    assert!(r.contains("TypeError") && r.contains("'net' capability"), "{r}");
    let r = p.run(&format!("try {{ new WebSocket('ws://127.0.0.1:{}/ws'); return 'opened'; }} catch (e) {{ return e.name + ': ' + e.message; }}", s.port));
    assert!(r.contains("NotAllowedError") && r.contains("'net' capability"), "{r}");
    drop(p);

    // Granted for another origin only.
    let p = Page::new(Some(r#"{"net":{"allow":["https://marketplace.visualstudio.com"]}}"#), "file:///site/index.html");
    let r = p.run(&format!("try {{ await fetch('{base}/text'); return 'fetched'; }} catch (e) {{ return e.name + ': ' + e.message; }}"));
    assert!(r.contains("TypeError") && r.contains(&format!("{base}: the host did not grant the 'net' capability")), "{r}");
    drop(p);

    // An idle timeout from the capability, an abort, a connection cut mid-body, nothing listening.
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:*"],"idleTimeoutMs":400,"connectTimeoutMs":1500}}}}"#)), "file:///site/index.html");
    let started = Instant::now();
    let r = p.run(&format!("try {{ await fetch('{base}/slow-head'); return 'fetched'; }} catch (e) {{ return e.name + ': ' + e.message; }}"));
    assert!(r.contains("TypeError") && r.contains("timed out"), "{r}");
    // (Timed out, not fetched: the deadline came before the server's answer at 3 s. Not timed here: a loaded machine
    // delays the pumps, not the deadline.)
    let _ = started;
    let r = p.run(&format!(
        "const c = new AbortController(); setTimeout(() => c.abort(), 50);
         try {{ await fetch('{base}/slow-head', {{ signal: c.signal }}); return 'fetched'; }} catch (e) {{ return e.name; }}"
    ));
    assert_eq!(r, r#""AbortError""#);
    let r = p.run(&format!(
        "const r = await fetch('{base}/slow-body'); const c = new AbortController();
         const reader = r.body.getReader(); const first = await reader.read();
         try {{ await reader.read(); return 'read'; }} catch (e) {{ return [first.value.length, e.name, e.message.includes('timed out')]; }}"
    ));
    assert_eq!(r, r#"[1024,"TypeError",true]"#);
    let r = p.run(&format!("const r = await fetch('{base}/cut'); try {{ await r.text(); return 'read'; }} catch (e) {{ return e.name; }}"));
    assert_eq!(r, r#""TypeError""#);
    // A port no test server takes (not ephemeral, not a bad one), nothing listening there.
    let dead = 47;
    let r = p.run(&format!("try {{ await fetch('http://127.0.0.1:{dead}/'); return 'fetched'; }} catch (e) {{ return e.name + ': ' + e.message; }}"));
    // (Windows takes about 2 s to give up on a closed port of the loopback: the connection timeout may come first.)
    assert!(r.contains("TypeError") && (r.contains("could not connect") || r.contains("timed out")), "{r}");
    let r = p.run(&format!(
        "return await new Promise((resolve) => {{ const ws = new WebSocket('ws://127.0.0.1:{dead}/'); const ev = []; ws.onerror = () => ev.push('error'); ws.onclose = (e) => resolve([...ev, e.code, e.wasClean]); }});"
    ));
    assert_eq!(r, r#"["error",1006,false]"#);
    p.assert_no_leak();
}

// ---- Security: each check of the threat model (net/mod.rs). ----

#[test]
fn security_each_redirection_hop_is_checked_against_the_allow_list() {
    let a = server();
    let b = server();
    let p = Page::new(Some(&allow(&a)), "file:///site/index.html");
    let base = format!("http://127.0.0.1:{}", a.port);
    for (to, expect) in [
        // A refused hop does not say where the server sent the page (audit F4).
        (format!("http://127.0.0.1:{}/text", b.port), "a redirection to an address the 'net' capability does not reach".to_string()),
        (format!("http://localhost:{}/text", a.port), "a redirection to an address the 'net' capability does not reach".to_string()),
        ("file:///C:/Windows/win.ini".to_string(), "not a network one".to_string()),
        (format!("http://127.0.0.1:{}@evil.test/", a.port), "credentials".to_string()),
    ] {
        let r = p.run(&format!("try {{ await fetch('{base}/redirect?to=' + encodeURIComponent('{to}')); return 'fetched'; }} catch (e) {{ return e.name + ': ' + e.message; }}"));
        assert!(r.contains("TypeError") && r.contains(&expect), "{to}: {r}");
        assert!(!r.contains(&b.port.to_string()) && !r.contains("localhost"), "{to}: {r}");
    }
    // Twenty-one hops: refused.
    let r = p.run(&format!(
        "let u = '/text'; for (let i = 0; i < 21; i++) u = '/redirect?to=' + encodeURIComponent(u);
         try {{ await fetch('{base}' + u); return 'fetched'; }} catch (e) {{ return e.message; }}"
    ));
    assert!(r.contains("more than 20 redirections"), "{r}");
    p.assert_no_leak();
    // Every origin allowed but the local network: a redirection there is refused all the same.
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}","*"]}}}}"#, a.port)), "file:///site/index.html");
    for to in [format!("http://localhost:{}/text", a.port), format!("http://127.0.0.1:{}/text", b.port), format!("http://2130706433:{}/text", b.port), "http://169.254.169.254/latest/meta-data/".to_string()] {
        let r = p.run(&format!("try {{ await fetch('{base}/redirect?to=' + encodeURIComponent('{to}')); return 'fetched'; }} catch (e) {{ return e.message; }}"));
        assert!(r.contains("a redirection to an address the 'net' capability does not reach"), "{to}: {r}");
    }
}

#[test]
fn security_the_allow_list_sees_through_spellings_and_keeps_the_local_network_out_unless_named() {
    let s = server();
    let port = s.port;
    let refused = |p: &Page, url: &str, what: &str| {
        let r = p.run(&format!("try {{ await fetch('{url}'); return 'fetched'; }} catch (e) {{ return e.name + ': ' + e.message; }}"));
        assert!(r.contains(what), "{url}: {r}");
    };
    // Everything granted but the local network.
    let p = Page::new(Some(r#"{"net":"*"}"#), "file:///site/index.html");
    for url in [
        format!("http://127.0.0.1:{port}/text"),
        format!("http://2130706433:{port}/text"),
        format!("http://0177.0.0.1:{port}/text"),
        format!("http://0x7f.1:{port}/text"),
        format!("http://[::1]:{port}/text"),
        format!("http://[::ffff:127.0.0.1]:{port}/text"),
        format!("http://0.0.0.0:{port}/text"),
        format!("http://localhost:{port}/text"),
        format!("http://LOCALHOST.:{port}/text"),
        format!("http://a.localhost:{port}/text"),
        format!("http://10.0.0.1:{port}/text"),
        format!("http://192.168.1.1:{port}/text"),
        format!("http://172.16.0.1:{port}/text"),
        "http://169.254.169.254/latest/meta-data/".to_string(),
        "http://printer/".to_string(),
    ] {
        refused(&p, &url, "local network");
    }
    // A public-looking name that resolves to this machine (its own name, through the system's resolver).
    if let Ok(name) = std::env::var("COMPUTERNAME") {
        let name = name.to_ascii_lowercase();
        refused(&p, &format!("http://{name}:{port}/text"), "local network");
    }
    // The same address named explicitly: every spelling of it reaches it, and no other.
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"]}}}}"#)), "file:///site/index.html");
    for url in [format!("http://2130706433:{port}/text"), format!("http://0x7F.0.0.1:{port}/text"), format!("HTTP://127.0.0.1.:{port}/text")] {
        assert_eq!(p.run(&format!("return await (await fetch('{url}')).text();")), r#""hello""#, "{url}");
    }
    refused(&p, &format!("http://127.0.0.2:{port}/text"), "'net' capability");
    refused(&p, &format!("http://localhost:{port}/text"), "'net' capability");
    // localNetwork grants it whole.
    let p = Page::new(Some(r#"{"net":{"allow":["*"],"localNetwork":true}}"#), "file:///site/index.html");
    assert_eq!(p.run(&format!("return await (await fetch('http://localhost:{port}/text')).text();")), r#""hello""#);
    // International names, credentials, bad ports.
    let p = Page::new(Some(r#"{"net":{"allow":["http://example.com"]}}"#), "file:///site/index.html");
    refused(&p, "http://exаmple.com/", "TypeError");
    refused(&p, "http://example.com@127.0.0.1/", "TypeError");
    refused(&p, "http://example.com:25/", "bad ports");
}

#[test]
fn security_file_data_and_blob_never_reach_the_network_and_the_bridge_refuses_them_itself() {
    let p = Page::new(Some(r#"{"net":"*"}"#), "file:///site/index.html");
    // data: and blob: are the page's own bytes; file: is the host's to serve or refuse (here: refused).
    let r = p.run(
        "const a = await (await fetch('data:text/plain,abc')).text();
         const b = await (await fetch(URL.createObjectURL(new Blob(['xyz'])))).text();
         let c; try { await fetch('file:///C:/Windows/win.ini'); c = 'fetched'; } catch (e) { c = e.name; }
         const d = await new Promise((resolve) => { const x = new XMLHttpRequest(); x.open('GET', 'file:///C:/Windows/win.ini'); x.onloadend = () => resolve(x.status); x.send(); });
         const e = await new Promise((resolve) => { const x = new XMLHttpRequest(); x.open('GET', 'data:text/plain,q'); x.onloadend = () => resolve(x.responseText); x.send(); });
         return [a, b, c, d, e];",
    );
    assert_eq!(r, r#"["abc","xyz","TypeError",0,"q"]"#);
    assert_eq!(p.log.lock().unwrap().fetched, vec!["file:///C:/Windows/win.ini".to_string(), "file:///C:/Windows/win.ini".to_string()]);
    p.assert_no_leak();
}

/// The bridge's operations asked directly, as a page that replaced the DOM's built-ins could forge them (a world
/// without the DOM keeps `__lily_host`).
struct Raw(*mut Lfjs);

impl Raw {
    fn new(caps: &str) -> Raw {
        let js = unsafe { lfjs_new(None, std::ptr::null_mut(), 16 << 20, 0, 0) };
        assert_eq!(unsafe { lfjs_set_capabilities(js, caps.as_ptr().cast(), caps.len()) }, 0);
        Raw(js)
    }
    /// `__lily_host(op, arg)`: Ok(its value) or Err(the error).
    fn op(&self, op: &str, arg: &str) -> Result<String, String> {
        let code = format!("__lily_host({}, {})\0", crate::json::quote(op), crate::json::quote(arg));
        let status = unsafe { lfjs_eval(self.0, code.as_ptr().cast(), code.len() - 1, c"raw.js".as_ptr(), 0) };
        let mut n = 0usize;
        let p = if status == LFJS_OK { unsafe { lfjs_text(self.0, &mut n) } } else { unsafe { lfjs_error(self.0, &mut n) } };
        let text = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned() };
        if status == LFJS_OK { Ok(text) } else { Err(text) }
    }
    /// The events of realm 0 until `until` shows up (or 10 s).
    fn events(&self, until: &str) -> String {
        let start = Instant::now();
        let mut all = String::new();
        while !all.contains(until) && start.elapsed() < Duration::from_secs(10) {
            all.push_str(&self.op("net.poll", "0").unwrap());
            thread::sleep(Duration::from_millis(5));
        }
        all
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        unsafe { lfjs_free(self.0) };
    }
}

#[test]
fn security_forged_requests_crlf_forbidden_methods_and_headers_and_no_tls_switch() {
    let s = server();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{0}","https://127.0.0.1:{0}"]}}}}"#, s.port));
    let base = format!("http://127.0.0.1:{}", s.port);
    let fetch = |head: String| raw.op("net.fetch", &format!("{head}\n"));
    for (head, what) in [
        (format!(r#"{{"url":"{base}/echo","method":"GET","headers":[["X-A","1\r\nHost: evil"]]}}"#), "CR, LF, NUL"),
        (format!(r#"{{"url":"{base}/echo","method":"GET","headers":[["X-A\r\nHost","1"]]}}"#), "not a valid header name"),
        (format!(r#"{{"url":"{base}/echo","method":"GET /x HTTP/1.1\r\nHost: evil\r\n","headers":[]}}"#), "not a valid HTTP method"),
        (format!(r#"{{"url":"{base}/echo","method":"TRACE","headers":[]}}"#), "forbidden"),
        (format!(r#"{{"url":"{base}/echo\r\nHost: evil","method":"GET","headers":[]}}"#), "path"),
        (format!(r#"{{"url":"{base}/e cho","method":"GET","headers":[]}}"#), "path"),
        (r#"{"url":"file:///C:/Windows/win.ini","method":"GET","headers":[]}"#.to_string(), "not a network one"),
        (r#"{"url":"data:text/plain,x","method":"GET","headers":[]}"#.to_string(), "not an absolute"),
        (format!(r#"{{"url":"http://u:p@127.0.0.1:{}/","method":"GET","headers":[]}}"#, s.port), "credentials"),
        (format!(r#"{{"url":"{base}/echo","method":"GET","headers":[]}}"#), ""),
    ] {
        match fetch(head.clone()) {
            Err(e) => assert!(!what.is_empty() && e.contains(what), "{head}: {e}"),
            Ok(id) => assert!(what.is_empty() && id.parse::<u64>().is_ok(), "{head}: {id}"),
        }
    }
    assert!(raw.events("\"e\":\"end\"").contains("\"status\":200"));
    // A body that is not a binary string: refused.
    assert!(raw.op("net.fetch", &format!("{{\"url\":\"{base}/echo\",\"method\":\"POST\"}}\n\u{263a}")).unwrap_err().contains("binary string"));
    // Fields a page might hope for to turn TLS validation off do nothing: TLS to a server that speaks none fails.
    raw.op("net.fetch", &(format!(r#"{{"url":"https://127.0.0.1:{}/text","method":"GET","insecure":true,"rejectUnauthorized":false,"ignoreCertificateErrors":true,"securityFlags":13056}}"#, s.port) + "\n")).unwrap();
    let events = raw.events("\"e\":\"error\"");
    assert!(events.contains("\"e\":\"error\"") && !events.contains("\"e\":\"head\""), "{events}");
    // The forbidden headers a forged request names are dropped all the same (the server's view).
    raw.op("net.fetch", &(format!(r#"{{"url":"{base}/echo","method":"POST","headers":[["Host","evil.test"],["Cookie","a=b"],["Content-Length","99"],["Transfer-Encoding","chunked"],["Proxy-Authorization","x"],["X-Ok","1"]]}}"#) + "\nab")).unwrap();
    let events = raw.events("\"e\":\"end\"");
    assert!(events.contains(&format!(r#""host":"127.0.0.1:{}""#, s.port)) && events.contains(r#""content-length":"2""#) && events.contains(r#""x-ok":"1""#), "{events:?}");
    assert!(!events.contains("cookie") && !events.contains("evil") && !events.contains("chunked") && !events.contains("proxy-authorization"), "{events}");
}

#[test]
fn security_response_and_message_sizes_are_limited_decompressed_bytes_included() {
    let s = server();
    let caps = format!(r#"{{"net":{{"allow":["http://127.0.0.1:{}"],"maxResponseBytes":100000,"maxMessageBytes":1000}}}}"#, s.port);
    let p = Page::new(Some(&caps), "file:///site/index.html");
    let base = format!("http://127.0.0.1:{}", s.port);
    let r = p.run(&format!(
        "const ok = (await (await fetch('{base}/big?n=99000')).arrayBuffer()).byteLength;
         const small = (await (await fetch('{base}/gzip?n=5000')).arrayBuffer()).byteLength;
         const tooBig = async (u) => {{ try {{ await (await fetch(u)).arrayBuffer(); return 'read'; }} catch (e) {{ return e.message.includes('larger than') ? 'limited' : e.message; }} }};
         return [ok, small, await tooBig('{base}/big?n=100001'), await tooBig('{base}/gzip?n=10000000')];"
    ));
    assert_eq!(r, r#"[99000,5000,"limited","limited"]"#);
    // A WebSocket message over the limit: an error, then a close (1009).
    let r = p.run(&format!(
        "return await new Promise((resolve) => {{ const ws = new WebSocket('ws://127.0.0.1:{}/ws'); const ev = []; ws.onopen = () => ws.send('big'); ws.onmessage = () => ev.push('message'); ws.onerror = () => ev.push('error'); ws.onclose = (e) => resolve([...ev, e.code, e.wasClean]); }});",
        s.port
    ));
    assert_eq!(r, r#"["error",1009,false]"#);
}

#[test]
fn security_mixed_content_websocket_policy_and_protocols_the_page_did_not_offer() {
    let s = server();
    let p = Page::new(Some(r#"{"net":{"allow":["*"],"localNetwork":true}}"#), "https://app.test/index.html");
    let r = p.run(&format!("try {{ await fetch('http://127.0.0.1:{}/text'); return 'fetched'; }} catch (e) {{ return e.message; }}", s.port));
    assert!(r.contains("mixed content"), "{r}");
    let r = p.run(&format!("try {{ new WebSocket('ws://127.0.0.1:{}/ws'); return 'opened'; }} catch (e) {{ return e.name + ': ' + e.message; }}", s.port));
    assert!(r.contains("SecurityError") && r.contains("mixed content"), "{r}");
    drop(p);
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let r = p.run(&format!(
        "const refused = (u) => {{ try {{ new WebSocket(u); return 'opened'; }} catch (e) {{ return e.name; }} }};
         const rogue = await new Promise((resolve) => {{ const ws = new WebSocket('ws://127.0.0.1:{0}/ws?rogue=1', ['chat']); const ev = []; ws.onopen = () => ev.push('open'); ws.onerror = () => ev.push('error'); ws.onclose = (e) => resolve([...ev, e.code]); }});
         return [refused('ws://localhost:{0}/ws'), refused('ws://127.0.0.1:{0}/ws#x'), refused('ftp://127.0.0.1/'), rogue];",
        s.port
    ));
    // A server that picks a protocol the page did not offer is cut off.
    assert_eq!(r, r#"["NotAllowedError","SyntaxError","SyntaxError",["error",1006]]"#);
}

#[test]
fn security_workers_are_granted_no_network() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let other = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let r = p.run(&format!(
        "const code = `onmessage = async (e) => {{ const out = []; for (const u of e.data) {{ try {{ out.push(await (await fetch(u)).text()); }} catch (x) {{ out.push(x.message.includes(\"'net' capability\") ? 'refused' : x.message); }} }} postMessage([...out, typeof __lily_host, typeof __lily_bytes, typeof __lily_new_worker_realm]); }};`;
         const w = new Worker(URL.createObjectURL(new Blob([code], {{ type: 'text/javascript' }})));
         return await new Promise((resolve) => {{ w.onmessage = (e) => resolve(e.data); w.postMessage(['http://127.0.0.1:{}/text', 'http://127.0.0.1:{other}/text']); }});",
        s.port
    ));
    // (C2, audit 2026-11-25: a worker is granted nothing; its realm has no host function of its own in reach.)
    assert_eq!(r, r#"["refused","refused","undefined","undefined","undefined"]"#);
}

#[test]
fn a_world_freed_with_requests_and_sockets_under_way_stops_them() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    p.eval(&format!(
        "fetch('http://127.0.0.1:{0}/slow-head'); globalThis.ws = new WebSocket('ws://127.0.0.1:{0}/ws'); ws.onopen = () => ws.send('later:5000');",
        s.port
    ));
    p.wait("ws.readyState === 1", 10);
    let started = Instant::now();
    drop(p);
    assert!(started.elapsed() < Duration::from_millis(500), "{:?}", started.elapsed());
}

// ---- Seeded fuzzing of the parsers: never a panic, a clean error. ----

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn mutate(rng: &mut Rng, seed: &str, alphabet: &[char]) -> String {
    let mut chars: Vec<char> = seed.chars().collect();
    for _ in 0..1 + rng.below(6) {
        let at = if chars.is_empty() { 0 } else { rng.below(chars.len() + 1) };
        match rng.below(4) {
            0 if at < chars.len() => {
                chars.remove(at);
            }
            1 => chars.insert(at, alphabet[rng.below(alphabet.len())]),
            2 if at < chars.len() => chars[at] = alphabet[rng.below(alphabet.len())],
            _ => {
                let piece: Vec<char> = seed.chars().skip(rng.below(seed.len().max(1))).take(rng.below(8)).collect();
                for (i, c) in piece.into_iter().enumerate() {
                    chars.insert((at + i).min(chars.len()), c);
                }
            }
        }
    }
    chars.into_iter().collect()
}

#[test]
fn fuzz_urls_redirections_headers_and_responses_never_panic() {
    use super::policy::{parse_response_headers, request_headers};
    use super::url::{parse_ipv4, Url};
    let mut rng = Rng(0x5eed_1234_abcd_0042);
    let alphabet: Vec<char> = "abcxyz019.:/?#@[]%\\ \t\r\n\0-_~!$&'()*+,;=EFXé日\u{7f}\u{fffd}0x".chars().collect();
    let seeds = [
        "http://example.com/a/b?c=d#e",
        "https://user:pw@[::1]:8080/x",
        "ws://127.0.0.1:9/",
        "http://0x7f.0.0.1./..//./a",
        "wss://a.b.c.d.e/%2e%2e/",
        "http://[::ffff:10.0.0.1]:65535",
        "//evil.test/p",
        "../../x?y",
    ];
    let base = Url::parse("https://a.test/dir/page?q").unwrap();
    for i in 0..30_000 {
        let text = mutate(&mut rng, seeds[i % seeds.len()], &alphabet);
        if let Ok(u) = Url::parse(&text) {
            // What parses is ASCII, free of controls and spaces, and reads back to itself.
            let href = u.href();
            assert!(href.is_ascii() && !href.bytes().any(|b| b <= b' ' || b == 0x7f), "{text:?} -> {href:?}");
            assert_eq!(Url::parse(&href).as_ref(), Ok(&u), "{text:?}");
        }
        if let Ok(u) = base.join(&text) {
            assert!(!u.href().bytes().any(|b| b <= b' '), "{text:?}");
        }
        let _ = parse_ipv4(&text);
    }
    let header_seeds = ["HTTP/1.1 200 OK\r\nA: b\r\nSet-Cookie: x\r\n c\r\n\r\n", "HTTP/1.1 302\r\nLocation: /x\r\n\r\n", ""];
    for i in 0..20_000 {
        let raw = mutate(&mut rng, header_seeds[i % header_seeds.len()], &alphabet);
        for (k, v) in parse_response_headers(&raw) {
            assert!(!k.is_empty() && k != "set-cookie" && !v.contains(['\r', '\n', '\0']), "{raw:?}");
        }
        let name = mutate(&mut rng, "X-Name", &alphabet);
        let value = mutate(&mut rng, "value 1", &alphabet);
        if let Ok(h) = request_headers(&[(name.clone(), value.clone())]) {
            for (k, v) in h {
                assert!(!k.contains(['\r', '\n', ':', ' ']) && !v.contains(['\r', '\n', '\0']), "{name:?}: {value:?}");
            }
        }
    }
    let cap_seeds = [r#"{"net":{"allow":["https://*.a.b:*"],"idleTimeoutMs":5}}"#, "capability net * x=1\ncapability storage", "{\"a\":[1,{\"b\":\"\\u00e9\"}]}"];
    for i in 0..10_000 {
        let text = mutate(&mut rng, cap_seeds[i % cap_seeds.len()], &alphabet);
        if let Ok(c) = crate::caps::Capabilities::parse(&text) {
            let _ = c.allows_origin("net", "https", "x.a.b", 443);
            let _ = super::Policy::of(&c);
        }
        let _ = crate::json::Json::parse(&text);
    }
    // The operations themselves, fed garbage: an error or an id, never a crash.
    let raw = Raw::new(r#"{"net":{"allow":["http://192.0.2.1:9"]}}"#);
    for i in 0..400 {
        let head = mutate(&mut rng, r#"{"url":"http://192.0.2.1:9/x","method":"GET","headers":[["a","b"]],"realm":1}"#, &alphabet);
        let op = ["net.fetch", "net.ws.open", "net.abort", "net.ws.send", "net.ws.close", "net.poll", "net.nope"][i % 7];
        let _ = raw.op(op, &head);
    }
}


#[test]
fn an_abort_never_waits_for_the_system_call_it_interrupts() {
    let s = server();
    let raw = Raw::new(&allow(&s));
    let id = raw.op("net.fetch", &format!("{{\"url\":\"http://127.0.0.1:{}/slow-head\",\"method\":\"GET\"}}\n", s.port)).unwrap();
    thread::sleep(Duration::from_millis(200));
    let started = Instant::now();
    raw.op("net.abort", &id).unwrap();
    assert!(started.elapsed() < Duration::from_millis(100), "{:?}", started.elapsed());
    // Nothing is reported after the abort.
    thread::sleep(Duration::from_millis(3300));
    assert_eq!(raw.op("net.poll", "0").unwrap(), "");
}

/// The calling thread's CPU time (user and kernel): what the page's thread spent, whatever the machine's load.
#[cfg(windows)]
fn thread_cpu() -> Duration {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn GetThreadTimes(h: *mut std::ffi::c_void, creation: *mut [u32; 2], exit: *mut [u32; 2], kernel: *mut [u32; 2], user: *mut [u32; 2]) -> i32;
    }
    let (mut c, mut e, mut k, mut u) = ([0u32; 2], [0u32; 2], [0u32; 2], [0u32; 2]);
    // SAFETY: the current thread's pseudo-handle; four FILETIMEs of ours.
    unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) };
    let ticks = |t: [u32; 2]| ((t[1] as u64) << 32) | t[0] as u64;
    Duration::from_nanos((ticks(k) + ticks(u)) * 100)
}

#[cfg(unix)]
fn thread_cpu() -> Duration {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) };
    Duration::new(ts.tv_sec.max(0) as u64, ts.tv_nsec.max(0) as u32)
}

#[test]
fn a_large_body_arrives_whole_and_quickly() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let t = Instant::now();
    let cpu = thread_cpu();
    let r = p.run(&format!(
        "const b = new Uint8Array(await (await fetch('http://127.0.0.1:{}/big?n=10000000')).arrayBuffer()); return [b.length, b[0], b[9999999]];",
        s.port
    ));
    assert_eq!(r, "[10000000,120,120]");
    // (2.9 s with a loop in script over each byte; the engine's native conversion: a fraction of that.) The page's
    // thread's CPU time, not the wall clock, which the tests beside this one stretch.
    let spent = thread_cpu() - cpu;
    eprintln!("10 MB fetched and read in {:?}, the page's thread busy {spent:?}", t.elapsed());
    assert!(spent < Duration::from_millis(1500), "{spent:?}");
    // An XMLHttpRequest nobody reads before its end: joined once, not at each chunk (a speed test froze its page so).
    let cpu = thread_cpu();
    let r = p.run(&format!(
        "const x = new XMLHttpRequest(); x.open('GET', 'http://127.0.0.1:{}/big?n=24000000'); x.responseType = 'arraybuffer'; let told = 0;
         x.onprogress = () => told++; await new Promise((d) => {{ x.onloadend = d; x.send(); }}); return [x.response.byteLength, told > 0];",
        s.port
    ));
    assert_eq!(r, "[24000000,true]");
    let spent = thread_cpu() - cpu;
    eprintln!("24 MB by XMLHttpRequest: the page's thread busy {spent:?}");
    assert!(spent < Duration::from_millis(1500), "{spent:?}");
    // Bytes the other way: a 1 MB binary body, every byte value.
    let r = p.run(&format!(
        "const body = new Uint8Array(1 << 20); for (let i = 0; i < body.length; i++) body[i] = i * 7; const e = await (await fetch('http://127.0.0.1:{}/echo', {{ method: 'POST', body }})).json(); return [e.length, e.sum === body.reduce((a, b) => a + b, 0)];",
        s.port
    ));
    assert_eq!(r, "[1048576,true]");
}


/// A page that measures its upload: a body of the same part many times over, a Blob of Blobs, sent and read back.
#[test]
fn blobs_share_their_bytes_and_give_them_every_way() {
    let s = server();
    let p = Page::new(Some(&allow(&s)), "file:///site/index.html");
    let r = p.run(&format!(
        "const part = Uint8Array.from({{ length: 1 << 16 }}, (_, i) => i * 7), one = new Blob([part]);
         part[0] = 99; // (A blob keeps the bytes it was made with.)
         const body = new Blob(Array(64).fill(one)), same = new Blob([one], {{ type: 'Text/Plain' }}), cut = body.slice(-3, -1, 'a/b');
         const sum = (b) => b.reduce((m, n) => m + n, 0), bytes = new Uint8Array(await body.arrayBuffer());
         const e = await (await fetch('http://127.0.0.1:{}/echo', {{ method: 'POST', body }})).json();
         const taken = new Uint8Array(await one.arrayBuffer()); taken[1] = 200;
         const again = new Uint8Array(await same.arrayBuffer());
         const read = (how, b) => new Promise((d) => {{ const r = new FileReader(); r.onload = () => d(r.result); r[how](b); }});
         const url = await read('readAsDataURL', body);
         const reader = body.stream().getReader(); let streamed = 0; for (;;) {{ const c = await reader.read(); if (c.done) break; streamed += c.value.length; }}
         return [body.size, e.length, e.sum === sum(bytes), again[0], again[1], same.type, cut.size, cut.type, sum(new Uint8Array(await cut.arrayBuffer())) === bytes.at(-3) + bytes.at(-2),
           url.length, url.slice(0, 40), (await read('readAsBinaryString', cut)).length, streamed];",
        s.port
    ));
    assert_eq!(r, r#"[4194304,4194304,true,0,7,"text/plain",2,"a/b",true,5592445,"data:application/octet-stream;base64,AAc",2,4194304]"#);
}

#[test]
fn security_iframes_are_granted_no_network() {
    let s = server();
    let p = Page::with(Some(&allow(&s)), "file:///site/index.html", true);
    // Another origin, not allowed (its server need not exist: the refusal comes first).
    let other = s.port.wrapping_add(1);
    // The iframe's page runs in a realm of its own, granted nothing (the security audit of 2026-11-25: no capability is
    // inherited; lily-trust): even the origin its page may reach is refused it.
    p.eval(&format!(
        "globalThis.__frame = null; const f = document.createElement('iframe');
         f.srcdoc = `<script>const get = (u) => fetch(u).then((r) => r.text(), (e) => e.message.includes(\"'net' capability\") ? 'refused' : e.message);
           get('http://127.0.0.1:{}/text').then((a) => get('http://127.0.0.1:{other}/text').then((b) => {{ parent.__frame = [a, b, typeof __lily_host]; }}));<\\/script>`;
         document.body.append(f);",
        s.port
    ));
    p.wait("globalThis.__frame !== null", 10);
    assert_eq!(p.eval("JSON.stringify(globalThis.__frame)"), r#"["refused","refused","undefined"]"#);
    p.assert_no_leak();
}

#[test]
fn security_errors_name_the_origin_only_never_the_path_query_or_headers() {
    let dead = 47;
    let p = Page::new(Some(r#"{"net":{"allow":["http://127.0.0.1:*"],"connectTimeoutMs":1500}}"#), "file:///site/index.html");
    let r = p.run(&format!(
        "const out = [];
         for (const u of ['http://127.0.0.1:{dead}/secret-path?token=SECRET1', 'http://evil.test/x?token=SECRET2', 'http://127.0.0.1:{dead}/a b?token=SECRET3']) {{
           try {{ await fetch(u, {{ headers: {{ Authorization: 'Bearer SECRET4', 'X-Key': 'SECRET5' }} }}); }} catch (e) {{ out.push(e.message); }}
         }}
         try {{ new WebSocket('ws://evil.test/socket?token=SECRET6'); }} catch (e) {{ out.push(e.message); }}
         return out;"
    ));
    assert!(!r.contains("SECRET") && !r.contains("secret-path"), "{r}");
    assert!(r.contains(&format!("http://127.0.0.1:{dead}")) && r.contains("http://evil.test"), "{r}");
    // And nothing reached the host's console.
    assert!(p.log.lock().unwrap().console.iter().all(|m| !m.contains("SECRET")));
}

fn openssl() -> Option<std::path::PathBuf> {
    ["openssl", "C:/Program Files/Git/usr/bin/openssl.exe", "/usr/bin/openssl"].into_iter().map(std::path::PathBuf::from).find(|c| {
        std::process::Command::new(c).arg("version").output().is_ok_and(|o| o.status.success())
    })
}

/// TLS against a server of the test's own with a self-signed certificate (the system's openssl when it has one: Git for
/// Windows', macOS's; skipped otherwise): the system refuses it, and nothing the page passes turns that off.
#[test]
fn security_tls_validation_refuses_a_self_signed_certificate() {
    // (Audit F9: not skipped in silence. Without openssl it fails, unless LFJS_NO_OPENSSL says to skip it.)
    let Some(openssl) = openssl() else {
        assert!(std::env::var_os("LFJS_NO_OPENSSL").is_some(), "no openssl to make a certificate and serve TLS (LFJS_NO_OPENSSL=1 skips this test)");
        eprintln!("skipped (LFJS_NO_OPENSSL): no openssl to make a certificate and serve TLS");
        return;
    };
    let dir = std::env::temp_dir().join(format!("lfjs-tls-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let made = std::process::Command::new(&openssl)
        .current_dir(&dir)
        .args(["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "k.pem", "-out", "c.pem", "-days", "1", "-subj", "/CN=127.0.0.1"])
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut server = std::process::Command::new(&openssl)
        .current_dir(&dir)
        .args(["s_server", "-accept", &format!("127.0.0.1:{port}"), "-cert", "c.pem", "-key", "k.pem", "-www", "-quiet"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() && started.elapsed() < Duration::from_secs(10) {
        thread::sleep(Duration::from_millis(50));
    }
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["https://127.0.0.1:{port}","wss://127.0.0.1:{port}"]}}}}"#));
    raw.op("net.fetch", &(format!(r#"{{"url":"https://127.0.0.1:{port}/","method":"GET","insecure":true,"rejectUnauthorized":false}}"#) + "\n")).unwrap();
    let events = raw.events("\"e\":\"error\"");
    raw.op("net.ws.open", &format!(r#"{{"url":"wss://127.0.0.1:{port}/","protocols":[]}}"#)).unwrap();
    let socket = raw.events("\"e\":\"close\"");
    let _ = server.kill();
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(events.contains("TLS failed") && !events.contains("\"e\":\"head\""), "{events}");
    assert!(socket.contains("TLS failed") && socket.contains("\"code\":1006") && !socket.contains("\"e\":\"open\""), "{socket}");
}

/// The bound itself, with no request ended: none counts past `maxRequests`, whatever the system's library.
#[test]
fn security_a_world_has_no_more_requests_at_once_than_its_declaration_says() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"],"maxRequests":3}}}}"#));
    // (No answer: the connections wait in the listener's queue.)
    let slow = format!("{{\"url\":\"http://127.0.0.1:{port}/slow-head\",\"method\":\"GET\"}}\n");
    let ids: Vec<String> = (0..3).map(|_| raw.op("net.fetch", &slow).unwrap()).collect();
    assert!(raw.op("net.fetch", &slow).unwrap_err().contains("maxRequests"));
    // One aborted, its place is free once its thread has ended, and it is one place.
    raw.op("net.abort", &ids[0]).unwrap();
    let started = Instant::now();
    while raw.op("net.fetch", &slow).is_err() {
        assert!(started.elapsed() < Duration::from_secs(10), "the aborted request's place is not given back");
        thread::sleep(Duration::from_millis(5));
    }
    assert!(raw.op("net.fetch", &slow).unwrap_err().contains("maxRequests"));
}

#[test]
#[cfg_attr(not(windows), ignore = "WinHTTP's own: elsewhere an aborted request's thread ends at once, its place free")]
fn security_a_world_has_a_bounded_number_of_requests_at_once() {
    // A server of its own that counts the requests it holds (their heads read, no answer for 3 s).
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let held = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let h2 = held.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let held = h2.clone();
            thread::spawn(move || {
                let mut s = stream;
                if read_request(&mut s).is_some() {
                    held.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(3000));
                }
            });
        }
    });
    let raw = Raw::new(&format!(r#"{{"net":{{"allow":["http://127.0.0.1:{port}"],"maxRequests":3}}}}"#));
    let slow = format!("{{\"url\":\"http://127.0.0.1:{port}/slow-head\",\"method\":\"GET\"}}\n");
    let ids: Vec<String> = (0..3).map(|_| raw.op("net.fetch", &slow).unwrap()).collect();
    assert!(raw.op("net.fetch", &slow).unwrap_err().contains("maxRequests"));
    // Once the three wait in WinHTTP for their heads (the server holds them), aborted: their threads end only when
    // their calls are interrupted, after the grace, and count until they do.
    let started = Instant::now();
    while held.load(std::sync::atomic::Ordering::SeqCst) < 3 && started.elapsed() < Duration::from_secs(10) {
        thread::sleep(Duration::from_millis(5));
    }
    for id in &ids {
        raw.op("net.abort", id).unwrap();
    }
    assert!(raw.op("net.fetch", &slow).is_err());
}

/// Audit E3: the address really connected to is checked, not only the bridge's own resolution. A name the bridge sees
/// resolve to a public address while the system connects to the loopback (a DNS rebinding, made by the test's hooks):
/// the page sees neither head nor body, for a request nor a WebSocket. A name that does not resolve is refused.
#[test]
fn security_the_address_really_connected_to_is_checked_against_the_local_network() {
    // Chromium's network resolves names itself, out of the test's hooks' reach. Over the real library, the connected
    // address is checked by lilyframe_cronet's tests/real.rs (`a_hop_through_chromium`: the endpoint Chromium reports,
    // and a connection refused before anything is sent), and the bridge answers it as here (src/net/cronet.rs).
    #[cfg(feature = "net-cronet")]
    if super::cronet::chromium_chosen() {
        return;
    }
    let s = server();
    let public: std::net::IpAddr = "93.184.216.34".parse().unwrap();
    let loopback: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    super::test_hooks::set("rebind.test", vec![public], Some(loopback));
    super::test_hooks::set("public.test", vec![public], None);
    let p = Page::new(Some(r#"{"net":"*"}"#), "file:///site/index.html");
    let r = p.run(&format!("try {{ const r = await fetch('http://rebind.test:{}/text'); return 'fetched ' + r.status; }} catch (e) {{ return e.message; }}", s.port));
    assert!(r.contains("the connection reached the user's machine or local network"), "{r}");
    let r = p.run(&format!(
        "return await new Promise((resolve) => {{ const ws = new WebSocket('ws://rebind.test:{}/ws'); const ev = []; ws.onopen = () => ev.push('open'); ws.onerror = () => ev.push('error'); ws.onclose = (e) => resolve([...ev, e.code]); }});",
        s.port
    ));
    assert_eq!(r, r#"["error",1006]"#);
    // Named, the same origin may: the user said so.
    let p = Page::new(Some(&format!(r#"{{"net":{{"allow":["http://rebind.test:{}"]}}}}"#, s.port)), "file:///site/index.html");
    assert_eq!(p.run(&format!("return await (await fetch('http://rebind.test:{}/text')).text();", s.port)), r#""hello""#);
    // Does not resolve here: refused before anything is sent.
    let p = Page::new(Some(r#"{"net":"*"}"#), "file:///site/index.html");
    let r = p.run("try { await fetch('http://does-not-resolve.invalid/'); return 'fetched'; } catch (e) { return e.message; }");
    assert!(r.contains("the name does not resolve"), "{r}");
    p.assert_no_leak();
}

/// An image of another origin the 'net' capability reaches is fetched natively, decoded and drawn into a canvas as
/// Chromium draws it, and taints it (the host does not say whether a CORS check passed: none is taken as passed): the
/// host is given its pixels to show, the page cannot read them back. (Before: the img fired error when the host kept no
/// copy of its bytes, and a canvas drew nothing of an image anyway.)
#[cfg(any(target_os = "macos", windows))]
#[test]
fn an_image_of_another_origin_is_drawn_into_a_canvas_and_taints_it() {
    let s = server();
    let document = r##"{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[{"i":20,"t":"canvas","a":{"id":"cv","width":"2","height":"2"},"c":[]}]}]}]}"##;
    let p = Page::of(Some(&allow(&s)), "file:///site/index.html", false, document);
    let r = p.run(&format!(
        "const i = await new Promise((r) => {{ const i = new Image(); i.onload = () => r(i); i.onerror = () => r(null); i.src = 'http://127.0.0.1:{}/image.png'; }});
         if (!i) return 'error';
         const x = document.getElementById('cv').getContext('2d'); x.drawImage(i, 0, 0);
         let read; try {{ x.getImageData(0, 0, 1, 1); read = 'none'; }} catch (e) {{ read = e.name; }}
         return [i.naturalWidth, i.naturalHeight, i.currentSrc.endsWith('/image.png'), read];",
        s.port
    ));
    assert_eq!(r, r#"[2,2,true,"SecurityError"]"#);
    p.call("__lily_mutations", "");
    let log = p.log.lock().unwrap();
    let shown = log.canvases.iter().rev().find(|a| a.starts_with("20 ")).expect("the host is given the canvas to show");
    let parts: Vec<&str> = shown.split(' ').collect();
    assert_eq!((parts[1], parts[2]), ("2", "2"));
    let drawn = crate::image::unbase64(parts[3].as_bytes()).unwrap();
    // (The transparent pixel draws nothing: transparent black stays.)
    assert_eq!(drawn, [&IMAGE_RGBA[..3].concat()[..], &[0, 0, 0, 0]].concat());
}
