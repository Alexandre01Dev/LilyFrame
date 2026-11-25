//! The network: `fetch`, `XMLHttpRequest` and `WebSocket` to origins other than the page's site, for a world whose host
//! granted the `net` capability (caps.rs). The system's HTTP stack does the transport (Windows: WinHTTP, `winhttp.rs`;
//! macOS: NSURLSession, `apple.rs`, written and type-checked on Windows, not yet run; elsewhere `none.rs` refuses), with
//! the system's TLS and proxy settings; no crate. Requests run on threads of
//! their own and never block the page's thread: what they bring back waits in the world's inbox until the DOM's event
//! loop takes it (`net.poll`, from `__lily_pump`), as tasks.
//!
//! # Threat model
//!
//! Not trusted: the page's JavaScript, and with it the DOM's own JavaScript (one realm: a page can replace the built-ins
//! the DOM calls, so whatever reaches these operations may be forged); every response, its headers, its body and its
//! size; every redirection; every WebSocket frame; DNS answers.
//!
//! Protected: other origins than those the host allows (the allow list stands in for CORS: a page reads what it may
//! reach, and reaches only what the host lists); the user's machine and local network (loopback, private, link-local
//! addresses, local names, and public names that resolve to them: refused unless the host names that origin, or grants
//! `localNetwork`); the user's files (no `file:` here: the network takes http, https, ws and wss only; the page's own
//! site stays the host's to serve); the user's credentials (no cookies sent or kept, no automatic Windows logon, no
//! client certificate, `Authorization` dropped on a redirection to another origin); the process (limits on response and
//! message sizes, decompressed bytes counted; strict parsing that fails cleanly; no URL read twice).
//!
//! Enforced here, natively, at each request and each redirection hop: the origin against the allow list, the address
//! (WHATWG's IPv4 spellings read as addresses, IPv6 literals, IPv4 inside IPv6) and the name's resolution against the
//! local network, Fetch's bad ports, mixed content (an https page reaches neither http nor ws), Fetch's forbidden
//! request headers (dropped) and methods (refused), CR/LF/NUL in a method, a header or a URL (refused), credentials in a
//! URL (refused), more than `maxRequests` under way (refused). TLS validation is the system's and nothing turns it off:
//! no operation takes such an option.
//!
//! Known limits: the name is resolved here and again by the system as it connects (a DNS rebinding between the two is not
//! caught); behind a proxy, what the proxy reaches is not checked; the poll reads the realm a request belongs to from the
//! DOM's JavaScript (a page could read its iframe's responses: one world, one trust); an aborted or timed-out WinHTTP
//! request's thread may wait for the server (or WinHTTP's own timeouts) before it ends, its results dropped, and counts
//! against `maxRequests` meanwhile; bodies wait in memory until the page reads them (bounded per request by
//! `maxResponseBytes`, not per world); macOS's transport is not run yet (NSURLSession's default handling of
//! authentication challenges stands there). Nothing is logged: no URL, header or body; errors name only the origin.
//!
//! # The operations (world.rs answers them; the host never sees them)
//!
//! - `net.realm` -> a number for a realm of the world (the page's, an iframe's): its events are polled apart.
//! - `net.fetch` `{realm, url, method, headers: [[name, value]…], redirect: "follow"|"manual"|"error", secure, upload}`,
//!   a newline, then the body as a binary string (one character per byte) -> the request's id.
//! - `net.abort` id.
//! - `net.ws.open` `{realm, url, protocols: […], secure}` -> the socket's id.
//! - `net.ws.send` `"<id> t"` or `"<id> b"`, a newline, the message (text, or a binary string).
//! - `net.ws.close` `"<id> <code> <reason>"` (code 0: none).
//! - `net.poll` realm -> the realm's events, each a JSON line `{id, e, …, n}` then `n` characters of payload:
//!   `head` {status, statusText, url, redirected, headers, opaque}, `data` (bytes), `upload` {loaded, total}, `end`,
//!   `error` {message, timeout}; `open` {protocol}, `message` {binary} (text, or bytes), `sent` {amount},
//!   `close` {code, reason, clean}.

mod policy;
mod url;

// NSURLSession's: compiled on every platform so that Windows type-checks it; only macOS uses it.
mod apple;
#[cfg(not(any(windows, target_os = "macos")))]
mod none;
#[cfg(windows)]
mod winhttp;

#[cfg(target_os = "macos")]
use apple as sys;
#[cfg(not(any(windows, target_os = "macos")))]
use none as sys;
#[cfg(windows)]
use winhttp as sys;

#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

use crate::json::{quote, Json};
use crate::world::World;
pub use policy::Policy;
pub use url::Url;

// ---- What the transports share. ----

/// One HTTP request, one hop (no redirection followed by the transport).
pub struct Request {
    pub url: Url,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub connect_timeout_ms: u32,
    pub idle_timeout_ms: u32,
}

/// A response's status line and headers.
pub struct Head {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// A response's body, read as it arrives (decompressed by the system).
pub trait BodyReader: Send {
    /// Bytes into `buf`; 0 at the end.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, NetError>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Network,
    Timeout,
    Aborted,
    Tls,
    TooBig,
}

#[derive(Debug)]
pub struct NetError {
    pub kind: Kind,
    pub message: String,
}

impl NetError {
    pub fn new(kind: Kind, message: impl Into<String>) -> NetError {
        NetError { kind, message: message.into() }
    }
}

/// A request's or socket's cancellation: a flag, and what unblocks the transport (closing its system handle).
#[derive(Default)]
pub struct Cancel {
    cancelled: AtomicBool,
    timed_out: AtomicBool,
    /// When the watchdog cancels it (ms of `now_ms`), 0 for never.
    deadline: AtomicU64,
    watched: AtomicBool,
    closer: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// What the watchdog reports when it cancels for a timeout: the page hears of it at once, whatever the system call
    /// blocked in the request's thread does (WinHTTP's synchronous calls may finish their wait after their handle is
    /// closed; their late results are dropped).
    timeout_report: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Cancel {
    /// Cancels: nothing more is reported, and the system handle is closed on a thread of its own (closing a WinHTTP
    /// handle can wait for the synchronous call it interrupts: the page's thread and the watchdog never wait).
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let closer = self.closer.lock().unwrap().take();
        if let Some(close) = closer
            && let Err(e) = std::thread::Builder::new().name("lfjs-net-close".into()).stack_size(64 << 10).spawn(close)
        {
            // No thread left in the process: the handle stays open until the request ends on its own.
            drop(e);
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// What `cancel` runs. False (not kept) when already cancelled: the caller stops at once.
    pub fn set_closer(&self, close: Box<dyn FnOnce() + Send>) -> bool {
        let mut c = self.closer.lock().unwrap();
        if self.is_cancelled() {
            return false;
        }
        *c = Some(close);
        true
    }

    /// Takes the closer back (the transport closes its handle itself): None when `cancel` already ran it.
    pub fn take_closer(&self) -> Option<Box<dyn FnOnce() + Send>> {
        self.closer.lock().unwrap().take()
    }

    /// The request must make progress within `ms` from now, or the watchdog cancels it as timed out. The system's own
    /// timeouts are set too, but WinHTTP's do not fire below about 1.5 s: this one is exact to 50 ms.
    pub fn arm(self: &Arc<Self>, ms: u32) {
        self.deadline.store(now_ms() + ms as u64, Ordering::SeqCst);
        if !self.watched.swap(true, Ordering::SeqCst) {
            watch(Arc::downgrade(self));
        }
    }

    /// No deadline (an open socket waits for its server as long as it likes).
    pub fn disarm(&self) {
        self.deadline.store(0, Ordering::SeqCst);
    }

    /// What the page hears when the watchdog cancels this.
    pub fn on_timeout(&self, report: Box<dyn FnOnce() + Send>) {
        *self.timeout_report.lock().unwrap() = Some(report);
    }

    /// Cancelled by the watchdog, not by the page.
    pub fn timed_out(&self) -> bool {
        self.timed_out.load(Ordering::SeqCst)
    }

    /// Cancelled by the page or the world (nothing to report), not by a timeout.
    pub fn aborted(&self) -> bool {
        self.is_cancelled() && !self.timed_out()
    }
}

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// The process's watchdog: one thread (started on the first request) that cancels what passed its deadline.
fn watch(cancel: std::sync::Weak<Cancel>) {
    static WATCHED: Mutex<Vec<std::sync::Weak<Cancel>>> = Mutex::new(Vec::new());
    static STARTED: std::sync::Once = std::sync::Once::new();
    WATCHED.lock().unwrap().push(cancel);
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("lfjs-net-watchdog".into()).stack_size(64 << 10).spawn(|| {
            loop {
                std::thread::sleep(std::time::Duration::from_millis(50));
                let now = now_ms();
                let expired: Vec<Arc<Cancel>> = {
                    let mut list = WATCHED.lock().unwrap();
                    let mut expired = Vec::new();
                    list.retain(|w| match w.upgrade() {
                        Some(c) if c.is_cancelled() => false,
                        Some(c) => {
                            let d = c.deadline.load(Ordering::SeqCst);
                            if d != 0 && now > d {
                                expired.push(c);
                                false
                            } else {
                                true
                            }
                        }
                        None => false,
                    });
                    expired
                };
                for c in expired {
                    c.timed_out.store(true, Ordering::SeqCst);
                    c.cancelled.store(true, Ordering::SeqCst);
                    let report = c.timeout_report.lock().unwrap().take();
                    if let Some(report) = report {
                        report();
                    }
                    c.cancel();
                }
            }
        });
    });
}

pub enum Message {
    Text(String),
    Binary(Vec<u8>),
    Close(u16, String),
}

/// A WebSocket once open: one thread receives while another sends.
pub trait Socket: Send + Sync {
    fn send(&self, binary: bool, data: &[u8]) -> Result<(), NetError>;
    /// The next whole message (no larger than `limit` bytes), or the server's close.
    fn receive(&self, limit: u64) -> Result<Message, NetError>;
    /// Sends the close frame (the server's answers through `receive`).
    fn shutdown(&self, code: u16, reason: &str) -> Result<(), NetError>;
    /// Closes the connection at once (a blocked call returns).
    fn abort(&self);
}

// ---- A world's network. ----

enum Payload {
    None,
    Bytes(Vec<u8>),
    Text(String),
}

struct Event {
    realm: u32,
    id: u64,
    kind: &'static str,
    /// The JSON members after id and e, each with its leading comma.
    fields: String,
    payload: Payload,
}

#[derive(Default)]
struct Shared {
    inbox: Mutex<VecDeque<Event>>,
    live: Mutex<HashMap<u64, Arc<Cancel>>>,
    /// The world's network threads still running (an aborted request's may still be ending): bounded by maxRequests.
    threads: std::sync::atomic::AtomicUsize,
}

/// Counts a network thread from before it starts to its end (or a spawn that failed).
struct Running(Arc<Shared>);

impl Running {
    fn new(shared: &Arc<Shared>, policy: &Policy) -> Result<Running, String> {
        let n = shared.threads.fetch_add(1, Ordering::SeqCst);
        if n >= policy.max_requests {
            shared.threads.fetch_sub(1, Ordering::SeqCst);
            return Err(format!("NetworkError: more than {} requests and sockets at once (the 'net' capability's maxRequests)", policy.max_requests));
        }
        Ok(Running(shared.clone()))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.threads.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Shared {
    fn push(&self, realm: u32, id: u64, kind: &'static str, fields: String, payload: Payload) {
        let mut inbox = self.inbox.lock().unwrap();
        // Bytes that follow bytes of the same request join them: one event, one task.
        if kind == "data"
            && let Some(last) = inbox.back_mut()
            && last.id == id
            && last.kind == "data"
            && let (Payload::Bytes(a), Payload::Bytes(b)) = (&mut last.payload, &payload)
            && a.len() < 4 << 20
        {
            a.extend_from_slice(b);
            return;
        }
        inbox.push_back(Event { realm, id, kind, fields, payload });
    }

    fn finish(&self, id: u64) {
        self.live.lock().unwrap().remove(&id);
    }
}

enum WsCommand {
    Send(bool, Vec<u8>),
    Close(u16, String),
}

/// The network's state in a world (`World::slot`).
#[derive(Default)]
pub struct Net {
    shared: Arc<Shared>,
    next_id: Cell<u64>,
    next_realm: Cell<u32>,
    sockets: RefCell<HashMap<u64, Sender<WsCommand>>>,
}

impl Drop for Net {
    fn drop(&mut self) {
        // The world is going: every request and socket stops (their threads end on their own).
        let live: Vec<Arc<Cancel>> = self.shared.live.lock().unwrap().drain().map(|(_, c)| c).collect();
        for c in live {
            c.cancel();
        }
    }
}

impl Net {
    fn id(&self) -> u64 {
        let id = self.next_id.get() + 1;
        self.next_id.set(id);
        id
    }
}

const MAX_REDIRECTS: usize = 20;
const STACK: usize = 256 << 10;

/// A binary string (one character per byte, as the DOM sends bytes) back to bytes.
fn binary_bytes(s: &str) -> Result<Vec<u8>, String> {
    s.chars().map(|c| u8::try_from(c as u32).map_err(|_| "TypeError: a body that is not a binary string".to_string())).collect()
}

pub fn op(world: &World, op: &str, arg: &str) -> Result<String, String> {
    let net = world.slot::<Net>();
    match op {
        "net.realm" => {
            let r = net.next_realm.get() + 1;
            net.next_realm.set(r);
            return Ok(r.to_string());
        }
        "net.poll" => return Ok(poll(net, arg.trim().parse().unwrap_or(0))),
        "net.abort" => {
            if let Ok(id) = arg.trim().parse::<u64>() {
                let c = net.shared.live.lock().unwrap().remove(&id);
                if let Some(c) = c {
                    c.cancel();
                }
                net.sockets.borrow_mut().remove(&id);
            }
            return Ok(String::new());
        }
        "net.ws.send" => {
            let (head, payload) = arg.split_once('\n').unwrap_or((arg, ""));
            let mut words = head.split(' ');
            let id: u64 = words.next().and_then(|w| w.parse().ok()).ok_or("InvalidStateError: no such socket")?;
            let binary = words.next() == Some("b");
            let bytes = if binary { binary_bytes(payload)? } else { payload.as_bytes().to_vec() };
            if let Some(tx) = net.sockets.borrow().get(&id) {
                let _ = tx.send(WsCommand::Send(binary, bytes));
            }
            return Ok(String::new());
        }
        "net.ws.close" => {
            let mut words = arg.splitn(3, ' ');
            let id: u64 = words.next().and_then(|w| w.parse().ok()).ok_or("InvalidStateError: no such socket")?;
            let code: u16 = words.next().and_then(|w| w.parse().ok()).unwrap_or(0);
            let reason = words.next().unwrap_or("").chars().take(123).collect::<String>();
            if let Some(tx) = net.sockets.borrow().get(&id) {
                let _ = tx.send(WsCommand::Close(code, reason));
            }
            return Ok(String::new());
        }
        _ => {}
    }
    // Opening something: the capability first.
    let policy = Policy::of(&world.caps()).ok_or_else(|| crate::caps::refusal("net", op))?;
    match op {
        "net.fetch" => start_fetch(net, policy, arg),
        "net.ws.open" => start_socket(net, policy, arg),
        _ => Err(format!("NotSupportedError: no network operation {op}")),
    }
}

fn poll(net: &Net, realm: u32) -> String {
    let mut out = String::new();
    let mut closed = Vec::new();
    let mut inbox = net.shared.inbox.lock().unwrap();
    let mut kept = VecDeque::with_capacity(inbox.len());
    while let Some(ev) = inbox.pop_front() {
        if ev.realm != realm || out.len() > 16 << 20 {
            kept.push_back(ev);
            continue;
        }
        let n = match &ev.payload {
            Payload::None => 0,
            Payload::Bytes(b) => b.len(),
            Payload::Text(t) => t.encode_utf16().count(),
        };
        if ev.kind == "close" {
            closed.push(ev.id);
        }
        let _ = write!(out, "{{\"id\":{},\"e\":\"{}\"{},\"n\":{n}}}\n", ev.id, ev.kind, ev.fields);
        match ev.payload {
            Payload::None => {}
            Payload::Bytes(b) => out.extend(b.iter().map(|&c| c as char)),
            Payload::Text(t) => out.push_str(&t),
        }
    }
    *inbox = kept;
    drop(inbox);
    // A closed socket's sender thread ends with its channel.
    for id in closed {
        net.sockets.borrow_mut().remove(&id);
    }
    out
}

fn str_field<'a>(j: &'a Json, k: &str) -> &'a str {
    j.get(k).and_then(Json::str).unwrap_or("")
}

fn start_fetch(net: &Net, policy: Policy, arg: &str) -> Result<String, String> {
    let (head, body) = arg.split_once('\n').unwrap_or((arg, ""));
    let j = Json::parse(head).map_err(|e| format!("TypeError: {e}"))?;
    let realm = j.get("realm").and_then(Json::num).unwrap_or(0.0) as u32;
    let url = Url::parse(str_field(&j, "url")).map_err(|e| format!("TypeError: {e}"))?;
    let method = policy::method(j.get("method").and_then(Json::str).unwrap_or("GET"))?;
    let pairs: Vec<(String, String)> = j
        .get("headers")
        .map(|h| h.array().iter().filter_map(|p| Some((p.array().first()?.str()?.to_string(), p.array().get(1)?.str()?.to_string()))).collect())
        .unwrap_or_default();
    let headers = policy::request_headers(&pairs)?;
    let body = binary_bytes(body)?;
    if (method == "GET" || method == "HEAD") && !body.is_empty() {
        return Err("TypeError: a GET or HEAD request cannot have a body".into());
    }
    let redirect = match str_field(&j, "redirect") {
        "manual" => "manual",
        "error" => "error",
        _ => "follow",
    };
    let secure_page = j.get("secure").and_then(Json::bool) == Some(true);
    let upload = j.get("upload").and_then(Json::bool) == Some(true);
    policy.check(&url, secure_page)?;
    let running = Running::new(&net.shared, &policy)?;
    let id = net.id();
    let cancel = Arc::new(Cancel::default());
    net.shared.live.lock().unwrap().insert(id, cancel.clone());
    let shared = net.shared.clone();
    let request = Request {
        url,
        method,
        headers,
        body,
        connect_timeout_ms: policy.connect_timeout_ms,
        idle_timeout_ms: policy.idle_timeout_ms,
    };
    let spawned = std::thread::Builder::new().name("lfjs-net".into()).stack_size(STACK).spawn(move || {
        let _running = running;
        run_fetch(&shared, realm, id, &cancel, &policy, request, redirect, secure_page, upload);
        shared.finish(id);
    });
    if spawned.is_err() {
        net.shared.finish(id);
        return Err("NetworkError: no thread for the request".into());
    }
    Ok(id.to_string())
}

fn error_fields(e: &NetError) -> String {
    format!(",\"message\":{},\"timeout\":{}", quote(&e.message), e.kind == Kind::Timeout)
}

#[allow(clippy::too_many_arguments)]
fn run_fetch(shared: &Arc<Shared>, realm: u32, id: u64, cancel: &Arc<Cancel>, policy: &Policy, mut req: Request, redirect: &str, secure_page: bool, upload: bool) {
    // Once cancelled (by the page, the world, or a timeout the watchdog reported), nothing more is said.
    let origin = Arc::new(Mutex::new(req.url.origin()));
    {
        let (shared, origin) = (shared.clone(), origin.clone());
        cancel.on_timeout(Box::new(move || {
            let e = NetError::new(Kind::Timeout, format!("NetworkError: {}: timed out", origin.lock().unwrap()));
            shared.push(realm, id, "error", error_fields(&e), Payload::None);
        }));
    }
    let emit = |kind: &'static str, fields: String, payload: Payload| {
        if !cancel.is_cancelled() {
            shared.push(realm, id, kind, fields, payload);
        }
    };
    let fail = |e: NetError| emit("error", error_fields(&e), Payload::None);
    let mut redirected = false;
    for hop in 0..=MAX_REDIRECTS {
        if hop > 0
            && let Err(e) = policy.check(&req.url, secure_page)
        {
            return fail(NetError::new(Kind::Network, e));
        }
        if let Err(e) = policy.check_resolved(&req.url) {
            return fail(NetError::new(Kind::Network, e));
        }
        let mut last_reported = 0u64;
        // The connection, the body sent and the head received: each step within its time (the watchdog).
        cancel.arm(policy.connect_timeout_ms.saturating_add(policy.idle_timeout_ms));
        let mut progress = |loaded: u64, total: u64| {
            if upload && (loaded == total || loaded - last_reported >= 64 << 10) {
                last_reported = loaded;
                emit("upload", format!(",\"loaded\":{loaded},\"total\":{total}"), Payload::None);
            }
        };
        let (head, mut body) = match sys::send(&req, cancel, &mut progress) {
            Ok(r) => r,
            Err(e) => return fail(e),
        };
        if matches!(head.status, 301 | 302 | 303 | 307 | 308)
            && let Some(location) = head.header("location").map(str::to_owned)
        {
            match redirect {
                "manual" => {
                    emit("head", format!(",\"status\":0,\"statusText\":\"\",\"url\":{},\"redirected\":{redirected},\"headers\":[],\"opaque\":true", quote(&req.url.href())), Payload::None);
                    emit("end", String::new(), Payload::None);
                    return;
                }
                "error" => return fail(NetError::new(Kind::Network, format!("NetworkError: {}: a redirection, and the request's redirect mode is 'error'", req.url.origin()))),
                _ => {}
            }
            drop(body);
            if hop == MAX_REDIRECTS {
                return fail(NetError::new(Kind::Network, format!("NetworkError: {}: more than {MAX_REDIRECTS} redirections", req.url.origin())));
            }
            let next = match req.url.join(&location) {
                Ok(u) => u,
                Err(e) => return fail(NetError::new(Kind::Network, format!("NetworkError: {}: a redirection to a bad address ({e})", req.url.origin()))),
            };
            if next.scheme != "http" && next.scheme != "https" {
                return fail(NetError::new(Kind::Network, format!("NetworkError: {}: a redirection to another scheme than http(s)", req.url.origin())));
            }
            // Fetch: 303 (but HEAD), and 301/302 after POST, go on as GET without a body.
            if (head.status == 303 && req.method != "HEAD") || (matches!(head.status, 301 | 302) && req.method == "POST") {
                req.method = "GET".into();
                req.body.clear();
                req.headers.retain(|(k, _)| !matches!(k.to_ascii_lowercase().as_str(), "content-type" | "content-encoding" | "content-language" | "content-location"));
            }
            // Credentials do not follow to another origin.
            if next.origin() != req.url.origin() {
                req.headers.retain(|(k, _)| !k.eq_ignore_ascii_case("authorization"));
            }
            req.url = next;
            *origin.lock().unwrap() = req.url.origin();
            redirected = true;
            continue;
        }
        let mut fields = format!(
            ",\"status\":{},\"statusText\":{},\"url\":{},\"redirected\":{redirected},\"headers\":[",
            head.status,
            quote(&head.status_text),
            quote(&req.url.href())
        );
        for (i, (k, v)) in head.headers.iter().enumerate() {
            let _ = write!(fields, "{}[{},{}]", if i > 0 { "," } else { "" }, quote(k), quote(v));
        }
        fields.push(']');
        emit("head", fields, Payload::None);
        let mut buf = vec![0u8; 64 << 10];
        let mut received = 0u64;
        loop {
            cancel.arm(policy.idle_timeout_ms);
            match body.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    received += n as u64;
                    if received > policy.max_response_bytes {
                        return fail(NetError::new(
                            Kind::TooBig,
                            format!("NetworkError: {}: the response is larger than the 'net' capability allows ({} bytes)", req.url.origin(), policy.max_response_bytes),
                        ));
                    }
                    emit("data", String::new(), Payload::Bytes(buf[..n].to_vec()));
                }
                Err(e) => return fail(e),
            }
        }
        cancel.disarm();
        // A body cut short of its declared length (the connection closed early) is an error, not an end.
        let declared = head.header("content-length").and_then(|v| v.trim().parse::<u64>().ok());
        let bodiless = req.method == "HEAD" || matches!(head.status, 204 | 304) || head.header("content-encoding").is_some();
        if let Some(length) = declared
            && !bodiless
            && received < length
        {
            return fail(NetError::new(Kind::Network, format!("NetworkError: {}: the connection was closed before the end of the body", req.url.origin())));
        }
        emit("end", String::new(), Payload::None);
        return;
    }
}

fn start_socket(net: &Net, policy: Policy, arg: &str) -> Result<String, String> {
    let j = Json::parse(arg).map_err(|e| format!("SyntaxError: {e}"))?;
    let realm = j.get("realm").and_then(Json::num).unwrap_or(0.0) as u32;
    let url = Url::parse(str_field(&j, "url")).map_err(|e| format!("SyntaxError: {e}"))?;
    if url.scheme != "ws" && url.scheme != "wss" {
        return Err("SyntaxError: a WebSocket's URL is ws: or wss:".into());
    }
    let protocols: Vec<String> = j.get("protocols").map(|p| p.array().iter().filter_map(|s| s.str().map(str::to_owned)).collect()).unwrap_or_default();
    if let Some(bad) = protocols.iter().find(|p| !policy::is_token(p)) {
        return Err(format!("SyntaxError: '{}' is not a valid WebSocket protocol", bad.escape_debug()));
    }
    let secure_page = j.get("secure").and_then(Json::bool) == Some(true);
    policy.check(&url, secure_page)?;
    let running = Running::new(&net.shared, &policy)?;
    let id = net.id();
    let cancel = Arc::new(Cancel::default());
    net.shared.live.lock().unwrap().insert(id, cancel.clone());
    let (tx, rx) = channel::<WsCommand>();
    net.sockets.borrow_mut().insert(id, tx);
    let shared = net.shared.clone();
    let spawned = std::thread::Builder::new().name("lfjs-ws".into()).stack_size(STACK).spawn(move || {
        let _running = running;
        run_socket(&shared, realm, id, &cancel, &policy, url, protocols, rx);
        shared.finish(id);
    });
    if spawned.is_err() {
        net.shared.finish(id);
        net.sockets.borrow_mut().remove(&id);
        return Err("NetworkError: no thread for the socket".into());
    }
    Ok(id.to_string())
}

#[allow(clippy::too_many_arguments)]
fn run_socket(shared: &Arc<Shared>, realm: u32, id: u64, cancel: &Arc<Cancel>, policy: &Policy, url: Url, protocols: Vec<String>, rx: std::sync::mpsc::Receiver<WsCommand>) {
    let closed = |code: u16, reason: &str, clean: bool| {
        shared.push(realm, id, "close", format!(",\"code\":{code},\"reason\":{},\"clean\":{clean}", quote(reason)), Payload::None);
    };
    let failed = |e: &NetError| {
        if !cancel.is_cancelled() {
            shared.push(realm, id, "error", error_fields(e), Payload::None);
        }
        // A timeout was reported, its close with it; an abort still owes the page its close.
        if !cancel.timed_out() {
            closed(1006, "", false);
        }
    };
    {
        let shared = shared.clone();
        let origin = url.origin();
        cancel.on_timeout(Box::new(move || {
            let e = NetError::new(Kind::Timeout, format!("NetworkError: {origin}: timed out"));
            shared.push(realm, id, "error", error_fields(&e), Payload::None);
            shared.push(realm, id, "close", ",\"code\":1006,\"reason\":\"\",\"clean\":false".into(), Payload::None);
        }));
    }
    if let Err(e) = policy.check_resolved(&url) {
        return failed(&NetError::new(Kind::Network, e));
    }
    cancel.arm(policy.connect_timeout_ms.saturating_add(policy.idle_timeout_ms));
    let (socket, protocol) = match sys::connect_socket(&url, &protocols, policy, cancel) {
        Ok(s) => s,
        Err(e) => return failed(&e),
    };
    if !protocol.is_empty() && !protocols.contains(&protocol) {
        socket.abort();
        return failed(&NetError::new(Kind::Network, format!("NetworkError: {}: the server chose a protocol the page did not offer", url.origin())));
    }
    {
        let s = socket.clone();
        if !cancel.set_closer(Box::new(move || s.abort())) {
            socket.abort();
            return closed(1006, "", false);
        }
    }
    // Open: it waits for its server as long as it stays open.
    cancel.disarm();
    shared.push(realm, id, "open", format!(",\"protocol\":{}", quote(&protocol)), Payload::None);
    // The sender: the page's messages in order, then its close; a server that does not answer a close within 10 s is
    // cut off.
    let done = Arc::new(AtomicBool::new(false));
    let we_closed = Arc::new(AtomicBool::new(false));
    {
        let (socket, shared, done, we_closed) = (socket.clone(), shared.clone(), done.clone(), we_closed.clone());
        let _ = std::thread::Builder::new().name("lfjs-ws-send".into()).stack_size(STACK).spawn(move || {
            for command in rx {
                match command {
                    WsCommand::Send(binary, data) => {
                        let amount = data.len();
                        if socket.send(binary, &data).is_err() {
                            break;
                        }
                        shared.push(realm, id, "sent", format!(",\"amount\":{amount}"), Payload::None);
                    }
                    WsCommand::Close(code, reason) => {
                        we_closed.store(true, Ordering::SeqCst);
                        let _ = socket.shutdown(if code == 0 { 1000 } else { code }, &reason);
                        for _ in 0..200 {
                            if done.load(Ordering::SeqCst) {
                                return;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(50));
                        }
                        socket.abort();
                        return;
                    }
                }
            }
        });
    }
    loop {
        match socket.receive(policy.max_message_bytes) {
            Ok(Message::Text(t)) => shared.push(realm, id, "message", ",\"binary\":false".into(), Payload::Text(t)),
            Ok(Message::Binary(b)) => shared.push(realm, id, "message", ",\"binary\":true".into(), Payload::Bytes(b)),
            Ok(Message::Close(code, reason)) => {
                if !we_closed.load(Ordering::SeqCst) {
                    // The server closed first: its close answered (its code echoed).
                    let _ = socket.shutdown(if code == 1005 || code == 0 { 1000 } else { code }, "");
                }
                done.store(true, Ordering::SeqCst);
                closed(if code == 0 { 1005 } else { code }, &reason, true);
                break;
            }
            Err(e) if e.kind == Kind::TooBig => {
                let _ = socket.shutdown(1009, "message too big");
                socket.abort();
                done.store(true, Ordering::SeqCst);
                if !cancel.aborted() {
                    shared.push(realm, id, "error", error_fields(&e), Payload::None);
                }
                closed(1009, "", false);
                break;
            }
            Err(e) => {
                done.store(true, Ordering::SeqCst);
                socket.abort();
                failed(&e);
                break;
            }
        }
    }
    cancel.take_closer();
}
