//! The network: `fetch`, `XMLHttpRequest` and `WebSocket` to origins other than the page's site, for a world whose host
//! granted the `net` capability (caps.rs). The system's HTTP stack does the transport (Windows: WinHTTP, `winhttp.rs`;
//! macOS: NSURLSession, `apple.rs`, behind the `net-apple` feature until it has run and been audited, macOS refusing the
//! network meanwhile; elsewhere `none.rs` refuses), with the system's TLS and proxy settings; no crate. Requests run on
//! threads of their own and never block the page's thread: what they bring back waits in the world's inbox until the
//! DOM's event loop takes it (`net.poll`, from `__lily_pump`), as tasks.
//!
//! # Threat model
//!
//! Not trusted: the page's JavaScript, and with it the DOM's own JavaScript (one realm: a page can replace the built-ins
//! the DOM calls, so whatever reaches these operations may be forged); every response, its headers, its body and its
//! size; every redirection; every WebSocket frame; DNS answers. Trusted: what the host declares (where a host takes it
//! from is the host's to get right: never a manifest found beside the content, audit C1, lily/trust-capabilities).
//!
//! Protected: other origins than those the host allows (the allow list stands in for CORS: a page reads what it may
//! reach, and reaches only what the host lists; no list, no origin; a page from the web, which the host lets reach
//! every origin, reads only what each lets it read: CORS itself, cors.rs); the user's machine and local network (loopback,
//! private, link-local addresses, local names, public names that resolve to them, names that do not resolve, and the
//! address really connected to: refused unless the host names that origin, or grants `localNetwork`); the user's files
//! (no `file:` here: the network takes http, https, ws and wss only; the page's own site stays the host's to serve);
//! the user's credentials (no cookies sent or kept, no authentication of the system's own: no NTLM, Negotiate or
//! Kerberos answer with the user's Windows identity, audit E1; no client certificate; `Authorization` dropped on a
//! redirection to another origin); other requests (a cancelled request's handle is never used again, whatever world
//! opens the next one: audit E2); the process (limits on response and message sizes, decompressed bytes counted; on the
//! bytes waiting for a world, a WebSocket message being assembled included, and on its threads; a removed iframe's
//! requests cancelled and their bytes freed, audit M2; strict parsing that fails cleanly; no URL read twice).
//!
//! Enforced here, natively, at each request and each redirection hop: the origin against the allow list, the address
//! (WHATWG's IPv4 spellings read as addresses, IPv6 literals, IPv4 inside IPv6), the name's resolution, and the address
//! the system connected to (before the page sees a head, a body or a socket's open), against the local network; Fetch's
//! bad ports; mixed content (an https page reaches neither http nor ws); Fetch's forbidden request headers (dropped) and
//! methods (refused); CR, LF, NUL or a character above U+00FF in a header, CR/LF/NUL in a method or a URL (refused);
//! credentials in a URL (refused); more than `maxRequests` under way, a realm the world did not issue, a WebSocket close
//! code or reason the protocol forbids (refused). TLS validation is the system's (TLS 1.2 at least) and nothing turns it
//! off: no operation takes such an option.
//!
//! Known limits: the address connected to is checked once WinHTTP has sent the request's line and headers, before its
//! body (a local service may get a request's head before it is refused, never its body; the page sees nothing of the
//! answer: audit E3); behind a proxy on the local network, a wildcard grant
//! reaches nothing (an origin named does); the poll and the mixed-content check read the realm and the page's scheme
//! from the DOM's JavaScript (a page could read its iframe's responses: one world, one trust; it can only lower its own
//! mixed-content protection); a WinHTTP call cancelled in the instant between its check and its entry (50 ms of grace:
//! a thread preempted longer) reaches its closed handle's value late: that value is quarantined until the call returns,
//! and a handle WinHTTP gives with it meanwhile is held unused (a request never sent, a socket shut down), so the late
//! call fails there or at most sends that held request's line and headers (winhttp.rs, audit E2); an aborted or timed-out
//! request's thread may wait for the server (or WinHTTP's own timeouts) before it ends, its results dropped, and counts
//! against `maxRequests` meanwhile; revocation is not checked (WinHTTP would fail closed where a CRL server cannot be
//! reached). Nothing is logged: no URL, header or body; errors name only the origin, and a refused redirection hop not
//! even that (audit F4).
//!
//! # The operations (world.rs answers them; the host never sees them)
//!
//! - `net.realm` -> a number for a realm of the world (the page's, an iframe's): its events are polled apart.
//! - `net.fetch` `{realm, url, method, headers: [[name, value]…], redirect: "follow"|"manual"|"error", secure, upload}`,
//!   a newline, then the body as a binary string (one character per byte) -> the request's id.
//! - `net.send`: `net.fetch`, its body the bytes after the newline as they are (`__lily_host`'s third argument).
//! - `net.abort` id.
//! - `net.ws.open` `{realm, url, protocols: […], secure, headers: [[name, value]…]}` -> the socket's id.
//! - `net.ws.send` `"<id> t"` or `"<id> b"`, a newline, the message (text, or a binary string).
//! - `net.ws.close` `"<id> <code> <reason>"` (code 0: none).
//! - `net.poll` realm -> the realm's events, each a JSON line `{id, e, …, n}` then `n` characters of payload:
//!   `head` {status, statusText, url, redirected, headers, opaque}, `data` (bytes), `upload` {loaded, total}, `end`,
//!   `error` {message, timeout}; `open` {protocol}, `message` {binary} (text, or bytes), `sent` {amount},
//!   `close` {code, reason, clean}.
//! - `net.poll.raw` realm -> the same, but bytes are not in the text: their event says `raw`, and `net.bytes` gives them,
//!   one event's a call in the events' order, as an ArrayBuffer (a download made text and back cost several copies of
//!   each byte). What a poll's reader did not take goes at the next poll.

mod body;
mod cors;
pub(crate) mod csp;
mod policy;
mod source;
mod url;

// NSURLSession's: compiled on every platform so that Windows type-checks it; used on macOS only with the `net-apple`
// feature, until it has run and been audited there (audit M5): macOS refuses the network meanwhile (none.rs).
mod apple;
#[cfg(not(any(windows, all(target_os = "macos", feature = "net-apple"))))]
mod none;
#[cfg(windows)]
mod winhttp;

#[cfg(all(target_os = "macos", feature = "net-apple"))]
use apple as sys;
#[cfg(not(any(windows, all(target_os = "macos", feature = "net-apple"))))]
use none as sys;
#[cfg(windows)]
use winhttp as sys;
// Chromium's network, when the process chose it (docs/cronet.md): HTTP only; WebSocket stays on `sys`.
#[cfg(feature = "net-cronet")]
mod cronet;

#[cfg(test)]
mod tests;

/// What tests substitute for the system (no DNS server of their own): a name's resolution as the bridge sees it, and
/// where the transport really connects for it (a DNS rebinding, made by hand).
#[cfg(test)]
pub(crate) mod test_hooks {
    use std::collections::HashMap;
    use std::net::IpAddr;
    use std::sync::Mutex;

    static HOSTS: Mutex<Option<HashMap<String, (Vec<IpAddr>, Option<IpAddr>)>>> = Mutex::new(None);

    /// `name` resolves to `resolved` for the bridge's check, and the transport connects to `connect` for it.
    pub fn set(name: &str, resolved: Vec<IpAddr>, connect: Option<IpAddr>) {
        HOSTS.lock().unwrap().get_or_insert_with(HashMap::new).insert(name.to_string(), (resolved, connect));
    }

    pub fn resolve(name: &str) -> Option<Vec<IpAddr>> {
        HOSTS.lock().unwrap().as_ref()?.get(name).map(|(r, _)| r.clone())
    }

    pub fn connect_to(name: &str) -> Option<IpAddr> {
        HOSTS.lock().unwrap().as_ref()?.get(name).and_then(|(_, c)| *c)
    }

    #[cfg(feature = "net-cronet")]
    static CRONET_PORTS: Mutex<Vec<u16>> = Mutex::new(Vec::new());

    /// Requests to `port` go through Chromium's transport (src/net/cronet.rs) over lilyframe_cronet's stand-in of its
    /// library, as if the process had chosen Chromium's network: that choice is the process's, made once from its
    /// environment, which tests running side by side cannot set.
    #[cfg(feature = "net-cronet")]
    pub fn through_cronet(port: u16) {
        CRONET_PORTS.lock().unwrap().push(port);
    }

    #[cfg(feature = "net-cronet")]
    pub fn is_through_cronet(port: u16) -> bool {
        CRONET_PORTS.lock().unwrap().contains(&port)
    }
}

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};

use crate::json::{quote, Json};
use crate::world::World;
pub use body::Body;
pub use policy::Policy;
#[cfg(test)]
pub use policy::DEFAULT_MAX_RESPONSE_BYTES;
pub use url::Url;

// ---- What the transports share. ----

/// One HTTP request, one hop (no redirection followed by the transport).
pub struct Request {
    pub url: Url,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Body,
    pub connect_timeout_ms: u32,
    pub idle_timeout_ms: u32,
}

/// A response's status line and headers, and the address it came from (None: the transport cannot tell).
pub struct Head {
    pub status: u16,
    pub status_text: String,
    pub headers: Vec<(String, String)>,
    pub remote: Option<std::net::IpAddr>,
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
    /// The next whole message (no larger than `limit` bytes), or the server's close. `more(assembled)` is asked before
    /// each fragment after the first (the world's budget counts a message being assembled: audit M2, R4): false stops it.
    fn receive(&self, limit: u64, more: &mut dyn FnMut(usize) -> bool) -> Result<Message, NetError>;
    /// Sends the close frame (the server's answers through `receive`).
    fn shutdown(&self, code: u16, reason: &str) -> Result<(), NetError>;
    /// Closes the connection at once (a blocked call returns).
    fn abort(&self);
    /// Whether `abort` came: nothing it receives goes to the page any more.
    fn aborted(&self) -> bool;
}

// ---- A world's network. ----

enum Payload {
    None,
    Bytes(Vec<u8>),
    Text(String),
}

impl Payload {
    fn len(&self) -> usize {
        match self {
            Payload::None => 0,
            Payload::Bytes(b) => b.len(),
            Payload::Text(t) => t.len(),
        }
    }
}

struct Event {
    realm: u32,
    id: u64,
    kind: &'static str,
    /// The JSON members after id and e, each with its leading comma.
    fields: String,
    payload: Payload,
}

/// What waits for the page: its events, and their payloads' bytes (bounded per world: audit M2).
#[derive(Default)]
struct Inbox {
    events: VecDeque<Event>,
    bytes: usize,
    /// The socket assembling a message of several fragments (one at a time: what it holds counts in the budget).
    assembler: Option<u64>,
}

#[derive(Default)]
struct Shared {
    inbox: Mutex<Inbox>,
    /// Signalled when the page takes events (a request's thread waits for room).
    space: Condvar,
    /// The bytes the inbox may hold before a request's thread waits (the policy's maxBufferedBytes).
    budget: AtomicUsize,
    /// The preflights passed (cors.rs), while each holds.
    preflights: Mutex<cors::Passed>,
    /// Requests and sockets under way, with their realm.
    live: Mutex<HashMap<u64, (u32, Arc<Cancel>)>>,
    /// Realms gone (their iframe removed): their events are dropped (audit M2, R5).
    closed_realms: Mutex<std::collections::HashSet<u32>>,
    /// Sockets' sender threads running (each ends with its socket).
    senders: AtomicUsize,
    /// The world's network threads still running (an aborted request's may still be ending; a socket's sender and
    /// receiver count once): bounded by maxRequests.
    threads: AtomicUsize,
}

/// Counts a request's or socket's threads from before they start to their end (or a spawn that failed).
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
    /// An event for the page. One with a payload waits while the world's inbox is over its budget (the page reads, or
    /// the request is cancelled: then it is dropped).
    fn push(&self, cancel: &Cancel, realm: u32, id: u64, kind: &'static str, fields: String, payload: Payload) {
        let mut inbox = self.inbox.lock().unwrap();
        let size = payload.len();
        if size > 0 {
            let budget = self.budget.load(Ordering::SeqCst).max(1);
            while inbox.bytes > budget {
                if cancel.is_cancelled() {
                    return;
                }
                inbox = self.space.wait_timeout(inbox, std::time::Duration::from_millis(100)).unwrap().0;
            }
        }
        if cancel.is_cancelled() && kind != "close" && kind != "error" {
            return;
        }
        // A realm gone (its iframe removed): nothing more for it. Asked under the inbox's lock, which close_realm takes
        // to drain it once the realm is marked: an event is either dropped here or drained there.
        if self.closed_realms.lock().unwrap().contains(&realm) {
            return;
        }
        inbox.bytes += size;
        // Bytes that follow bytes of the same request join them: one event, one task.
        if kind == "data"
            && let Some(last) = inbox.events.back_mut()
            && last.id == id
            && last.kind == "data"
            && let (Payload::Bytes(a), Payload::Bytes(b)) = (&mut last.payload, &payload)
            && a.len() < 4 << 20
        {
            a.extend_from_slice(b);
            return;
        }
        inbox.events.push_back(Event { realm, id, kind, fields, payload });
    }

    fn finish(&self, id: u64) {
        self.live.lock().unwrap().remove(&id);
    }

    /// Waits while the inbox and `extra` bytes held elsewhere are over the budget: false once cancelled.
    fn wait_room(&self, cancel: &Cancel, extra: usize) -> bool {
        let budget = self.budget.load(Ordering::SeqCst).max(1);
        let mut inbox = self.inbox.lock().unwrap();
        while inbox.bytes + extra > budget {
            if cancel.is_cancelled() {
                return false;
            }
            inbox = self.space.wait_timeout(inbox, std::time::Duration::from_millis(100)).unwrap().0;
        }
        !cancel.is_cancelled()
    }

    /// The right to assemble a message of several fragments, one socket at a time: false once cancelled.
    fn take_assembly(&self, id: u64, cancel: &Cancel) -> bool {
        let mut inbox = self.inbox.lock().unwrap();
        while inbox.assembler.is_some_and(|a| a != id) {
            if cancel.is_cancelled() {
                return false;
            }
            inbox = self.space.wait_timeout(inbox, std::time::Duration::from_millis(100)).unwrap().0;
        }
        inbox.assembler = Some(id);
        true
    }

    fn drop_assembly(&self, id: u64) {
        let mut inbox = self.inbox.lock().unwrap();
        if inbox.assembler == Some(id) {
            inbox.assembler = None;
            drop(inbox);
            self.space.notify_all();
        }
    }

    /// A realm gone: its requests and sockets cancelled, its waiting events dropped, nothing more taken for it.
    fn close_realm(&self, realm: u32) {
        self.closed_realms.lock().unwrap().insert(realm);
        let cancels: Vec<Arc<Cancel>> = {
            let mut live = self.live.lock().unwrap();
            let ids: Vec<u64> = live.iter().filter(|(_, (r, _))| *r == realm).map(|(id, _)| *id).collect();
            ids.into_iter().filter_map(|id| live.remove(&id)).map(|(_, c)| c).collect()
        };
        for c in cancels {
            c.cancel();
        }
        let mut inbox = self.inbox.lock().unwrap();
        let (mut kept, mut freed) = (VecDeque::with_capacity(inbox.events.len()), 0usize);
        while let Some(ev) = inbox.events.pop_front() {
            if ev.realm == realm {
                freed += ev.payload.len();
            } else {
                kept.push_back(ev);
            }
        }
        inbox.events = kept;
        inbox.bytes -= freed.min(inbox.bytes);
        drop(inbox);
        self.space.notify_all();
    }
}

enum WsCommand {
    Send(bool, Vec<u8>),
    Close(u16, String),
}

/// The page's side of a socket: its sender's channel, and the bytes queued there (bounded: audit M2).
struct SocketSide {
    realm: u32,
    tx: Sender<WsCommand>,
    queued: Arc<AtomicUsize>,
    limit: usize,
}

/// The network's state in a world (`World::slot`).
#[derive(Default)]
pub struct Net {
    shared: Arc<Shared>,
    next_id: Cell<u64>,
    /// Realms issued (`net.realm`): a request names one of them, or 0.
    next_realm: Cell<u32>,
    sockets: RefCell<HashMap<u64, SocketSide>>,
    /// The bytes of the events the last `net.poll.raw` told, until `net.bytes` takes each.
    raw: RefCell<VecDeque<Vec<u8>>>,
}

impl Drop for Net {
    fn drop(&mut self) {
        // The world is going: every request and socket stops (their threads end on their own).
        let live: Vec<Arc<Cancel>> = self.shared.live.lock().unwrap().drain().map(|(_, (_, c))| c).collect();
        for c in live {
            c.cancel();
        }
        self.shared.space.notify_all();
    }
}

impl Net {
    fn id(&self) -> u64 {
        let id = self.next_id.get() + 1;
        self.next_id.set(id);
        id
    }

    /// A realm the request names: one this world issued, or 0 (audit M2: no events for a realm nobody polls).
    fn realm(&self, j: &Json) -> Result<u32, String> {
        let r = j.get("realm").and_then(Json::num).unwrap_or(0.0);
        if r < 0.0 || r.fract() != 0.0 || r > self.next_realm.get() as f64 || self.shared.closed_realms.lock().unwrap().contains(&(r as u32)) {
            return Err("TypeError: no such realm".into());
        }
        Ok(r as u32)
    }
}

const MAX_REDIRECTS: usize = 20;
const STACK: usize = 256 << 10;

/// A binary string (one character per byte, as the DOM sends bytes) back to bytes.
fn binary_bytes(s: &str) -> Result<Vec<u8>, String> {
    s.chars().map(|c| u8::try_from(c as u32).map_err(|_| "TypeError: a body that is not a binary string".to_string())).collect()
}

/// A close's code and reason as WebSocket allows them from a page (audit F5): 1000 or 3000 to 4999, a reason of 123
/// bytes at most.
fn close_frame(code: &str, reason: &str) -> Result<(u16, String), String> {
    let code: u16 = match code.parse::<u32>() {
        Ok(0) | Err(_) => 1000,
        Ok(c @ (1000 | 3000..=4999)) => c as u16,
        Ok(c) => return Err(format!("InvalidAccessError: the close code {c} is not 1000 nor between 3000 and 4999")),
    };
    if reason.len() > 123 {
        return Err("SyntaxError: the close reason is longer than 123 bytes".into());
    }
    Ok((code, reason.to_string()))
}

/// `net.bytes`: the bytes of the next event the last `net.poll.raw` told, handed over whole.
pub fn take_bytes(world: &World) -> Option<Vec<u8>> {
    world.slot::<Net>().raw.borrow_mut().pop_front()
}

/// The isolate reads its default locale once, before the page's language is known: told to read it again
/// (`v8::Isolate::LocaleConfigurationChangeNotification`, which the v8 crate links and does not declare).
#[cfg(feature = "v8")]
fn locale_changed() {
    unsafe extern "C" {
        fn v8__Isolate__GetCurrent() -> *mut std::ffi::c_void;
        #[cfg_attr(target_env = "msvc", link_name = "?LocaleConfigurationChangeNotification@Isolate@v8@@QEAAXXZ")]
        #[cfg_attr(not(target_env = "msvc"), link_name = "_ZN2v87Isolate37LocaleConfigurationChangeNotificationEv")]
        fn locale_configuration_change(isolate: *mut std::ffi::c_void);
    }
    // SAFETY: a method of the isolate this thread has entered, without argument or result.
    unsafe {
        let isolate = v8__Isolate__GetCurrent();
        if !isolate.is_null() {
            locale_configuration_change(isolate);
        }
    }
}

pub fn op(world: &World, op: &str, arg: &str, body: Body) -> Result<String, String> {
    let net = world.slot::<Net>();
    match op {
        // Whether `net.send` takes its body as an array of typed arrays, read where they are (V8: v8world.rs's host_call).
        "net.pieces" => return Ok(if cfg!(feature = "v8") { "1" } else { "" }.into()),
        // The language of the world's pages (a BCP 47 tag), as they load: their `Intl`'s and `toLocaleString`'s default.
        "net.language" => {
            #[cfg(feature = "v8")]
            {
                v8::icu::set_default_locale(arg);
                locale_changed();
            }
            return Ok(String::new());
        }
        "net.realm" => {
            let r = net.next_realm.get() + 1;
            net.next_realm.set(r);
            return Ok(r.to_string());
        }
        "net.poll" => return Ok(poll(net, arg.trim().parse().unwrap_or(0), false)),
        "net.poll.raw" => return Ok(poll(net, arg.trim().parse().unwrap_or(0), true)),
        "net.realm.close" => {
            if let Ok(realm) = arg.trim().parse::<u32>()
                && realm != 0
            {
                net.shared.close_realm(realm);
                net.sockets.borrow_mut().retain(|_, side| side.realm != realm);
            }
            return Ok(String::new());
        }
        "net.abort" => {
            if let Ok(id) = arg.trim().parse::<u64>() {
                let c = net.shared.live.lock().unwrap().remove(&id);
                if let Some((_, c)) = c {
                    c.cancel();
                }
                // What a request had brought and nobody read yet goes with it (cancelled above: nothing follows); a
                // socket's close is still to be told.
                if net.sockets.borrow_mut().remove(&id).is_none() {
                    let mut inbox = net.shared.inbox.lock().unwrap();
                    let mut gone = 0;
                    inbox.events.retain(|e| {
                        let keep = e.id != id || e.kind == "close";
                        gone += if keep { 0 } else { e.payload.len() };
                        keep
                    });
                    inbox.bytes = inbox.bytes.saturating_sub(gone);
                }
                net.shared.space.notify_all();
            }
            return Ok(String::new());
        }
        "net.ws.send" => {
            let (head, payload) = arg.split_once('\n').unwrap_or((arg, ""));
            let mut words = head.split(' ');
            let id: u64 = words.next().and_then(|w| w.parse().ok()).ok_or("InvalidStateError: no such socket")?;
            let binary = words.next() == Some("b");
            let bytes = if binary { binary_bytes(payload)? } else { payload.as_bytes().to_vec() };
            if let Some(side) = net.sockets.borrow().get(&id) {
                if side.queued.load(Ordering::SeqCst) + bytes.len() > side.limit {
                    return Err(format!("NetworkError: the socket's messages waiting to be sent exceed the 'net' capability's maxBufferedBytes ({} bytes)", side.limit));
                }
                side.queued.fetch_add(bytes.len(), Ordering::SeqCst);
                let _ = side.tx.send(WsCommand::Send(binary, bytes));
            }
            return Ok(String::new());
        }
        "net.ws.close" => {
            let mut words = arg.splitn(3, ' ');
            let id: u64 = words.next().and_then(|w| w.parse().ok()).ok_or("InvalidStateError: no such socket")?;
            let (code, reason) = close_frame(words.next().unwrap_or("0"), words.next().unwrap_or(""))?;
            if let Some(side) = net.sockets.borrow().get(&id) {
                let _ = side.tx.send(WsCommand::Close(code, reason));
            }
            return Ok(String::new());
        }
        _ => {}
    }
    // Opening something: the capability first.
    let mut policy = Policy::of(&world.caps()).ok_or_else(|| crate::caps::refusal("net", op))?;
    policy.connects.clone_from(&world.policies.borrow());
    // (The origin of a page from the web, as the host gave its address: its requests are under CORS.)
    let web = world.web_origin.borrow().clone();
    net.shared.budget.store(policy.max_buffered_bytes, Ordering::SeqCst);
    match op {
        "net.fetch" => {
            let (head, body) = arg.split_once('\n').unwrap_or((arg, ""));
            start_fetch(net, policy, web, head, binary_bytes(body)?.into())
        }
        "net.send" => start_fetch(net, policy, web, arg, body),
        "net.ws.open" => start_socket(net, policy, web, arg),
        _ => Err(format!("NotSupportedError: no network operation {op}")),
    }
}

fn poll(net: &Net, realm: u32, raw: bool) -> String {
    let mut out = String::new();
    let mut closed = Vec::new();
    let mut inbox = net.shared.inbox.lock().unwrap();
    let mut kept = VecDeque::with_capacity(inbox.events.len());
    let mut taken = 0usize;
    let mut apart = VecDeque::new();
    while let Some(ev) = inbox.events.pop_front() {
        if ev.realm != realm || out.len() > 16 << 20 || (raw && taken > 16 << 20) {
            kept.push_back(ev);
            continue;
        }
        taken += ev.payload.len();
        let n = match &ev.payload {
            Payload::None => 0,
            Payload::Bytes(b) => b.len(),
            Payload::Text(t) => t.encode_utf16().count(),
        };
        if ev.kind == "close" {
            closed.push(ev.id);
        }
        let out_of_text = raw && matches!(ev.payload, Payload::Bytes(_));
        let mark = if out_of_text { ",\"raw\":true" } else { "" };
        let _ = write!(out, "{{\"id\":{},\"e\":\"{}\"{}{mark},\"n\":{n}}}\n", ev.id, ev.kind, ev.fields);
        match ev.payload {
            Payload::None => {}
            Payload::Bytes(b) if raw => apart.push_back(b),
            Payload::Bytes(b) => out.extend(b.iter().map(|&c| c as char)),
            Payload::Text(t) => out.push_str(&t),
        }
    }
    inbox.events = kept;
    inbox.bytes -= taken.min(inbox.bytes);
    drop(inbox);
    if raw {
        *net.raw.borrow_mut() = apart;
    }
    if taken > 0 {
        net.shared.space.notify_all();
    }
    // A closed socket's channel goes (its sender thread ended with the socket).
    for id in closed {
        net.sockets.borrow_mut().remove(&id);
    }
    out
}

fn str_field<'a>(j: &'a Json, k: &str) -> &'a str {
    j.get(k).and_then(Json::str).unwrap_or("")
}

/// A request's headers as the bridge's script writes them, `[[name, value], …]`.
fn pairs(j: &Json) -> Vec<(String, String)> {
    let pair = |p: &Json| Some((p.array().first()?.str()?.to_string(), p.array().get(1)?.str()?.to_string()));
    j.get("headers").map(|h| h.array().iter().filter_map(pair).collect()).unwrap_or_default()
}

fn start_fetch(net: &Net, policy: Policy, web: Option<String>, head: &str, body: Body) -> Result<String, String> {
    let j = Json::parse(head).map_err(|e| format!("TypeError: {e}"))?;
    let realm = net.realm(&j)?;
    let url = Url::parse(str_field(&j, "url")).map_err(|e| format!("TypeError: {e}"))?;
    if url.scheme != "http" && url.scheme != "https" {
        return Err("TypeError: fetch and XMLHttpRequest take http: and https: URLs (a WebSocket's are its own)".into());
    }
    let method = policy::method(j.get("method").and_then(Json::str).unwrap_or("GET"))?;
    let headers = policy::request_headers(&pairs(&j))?;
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
    let web = web.map(|page| cors::Crossing::new(page, str_field(&j, "from"), str_field(&j, "policy")));
    policy.check(&url, secure_page)?;
    let running = Running::new(&net.shared, &policy)?;
    let id = net.id();
    let cancel = Arc::new(Cancel::default());
    net.shared.live.lock().unwrap().insert(id, (realm, cancel.clone()));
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
        run_fetch(&shared, realm, id, &cancel, &policy, web, request, redirect, secure_page, upload);
        shared.finish(id);
    });
    if spawned.is_err() {
        net.shared.finish(id);
        return Err("NetworkError: no thread for the request".into());
    }
    Ok(id.to_string())
}

/// One hop through the process's network: Chromium's when it was chosen at start-up, the system's otherwise. When
/// Chromium's was asked for and cannot be used, the request fails rather than go out through another stack.
fn send(
    req: &Request,
    cancel: &Arc<Cancel>,
    progress: &mut dyn FnMut(u64, u64),
    connected: &dyn Fn(Option<std::net::IpAddr>) -> Result<(), NetError>,
) -> Result<(Head, Box<dyn BodyReader>), NetError> {
    #[cfg(all(test, feature = "net-cronet"))]
    if test_hooks::is_through_cronet(req.url.port) {
        return cronet::send(lilyframe_cronet::testing::engine(), req, cancel, progress, connected);
    }
    #[cfg(feature = "net-cronet")]
    match cronet::chosen() {
        Ok(Some(engine)) => return cronet::send(engine, req, cancel, progress, connected),
        Ok(None) => {}
        Err(why) => return Err(cronet::unavailable(&req.url.origin(), &why)),
    }
    sys::send(req, cancel, progress, connected)
}

/// CORS's preflight of a request (cors.rs): OPTIONS at its address, before it, nothing of it but its method and its
/// headers' names. How long the answer holds, or why the console says it refuses; an error of the network's own apart.
fn preflight(c: &cors::Crossing, req: &Request, names: &[String], cancel: &Arc<Cancel>, policy: &Policy) -> Result<Result<std::time::Duration, String>, NetError> {
    let mut headers = c.headers();
    headers.push(("Accept".into(), "*/*".into()));
    headers.push(("Access-Control-Request-Method".into(), req.method.clone()));
    if !names.is_empty() {
        headers.push(("Access-Control-Request-Headers".into(), names.join(",")));
    }
    headers.extend(req.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("user-agent")).cloned());
    let ask = Request {
        url: req.url.clone(),
        method: "OPTIONS".into(),
        headers,
        body: Body::default(),
        connect_timeout_ms: req.connect_timeout_ms,
        idle_timeout_ms: req.idle_timeout_ms,
    };
    cancel.arm(policy.connect_timeout_ms.saturating_add(policy.idle_timeout_ms));
    let reached = |remote: Option<std::net::IpAddr>| check_remote(policy, &ask.url, remote).map_err(|e| NetError::new(Kind::Network, e));
    let (head, _body) = send(&ask, cancel, &mut |_, _| {}, &reached)?;
    reached(head.remote)?;
    Ok(c.check_preflight(&ask.url, &head, &req.method, names))
}

fn error_fields(e: &NetError) -> String {
    format!(",\"message\":{},\"timeout\":{}", quote(&e.message), e.kind == Kind::Timeout)
}

/// The address a response came from, checked as its name's would be (audit E3): what the system really connected to,
/// after its own resolution. On Windows the transport always says it; elsewhere a transport that cannot is not used.
/// An `error` whose request the page's own Content-Security-Policy refuses (csp.rs): the console says why.
fn refused_by_page(why: &str) -> String {
    format!(",\"message\":\"NetworkError: refused by the page's Content Security Policy\",\"timeout\":false,\"console\":{}", quote(why))
}

fn check_remote(policy: &Policy, url: &Url, remote: Option<std::net::IpAddr>) -> Result<(), String> {
    match remote {
        Some(ip) => policy.check_connected(url, ip),
        None if cfg!(windows) => Err(format!("NetworkError: {}: the system did not say which address it reached", url.origin())),
        None => Ok(()),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_fetch(shared: &Arc<Shared>, realm: u32, id: u64, cancel: &Arc<Cancel>, policy: &Policy, web: Option<cors::Crossing>, mut req: Request, redirect: &str, secure_page: bool, upload: bool) {
    // Once cancelled (by the page, the world, or a timeout the watchdog reported), nothing more is said nor done.
    let origin = Arc::new(Mutex::new(req.url.origin()));
    {
        let (shared, origin, c) = (shared.clone(), origin.clone(), Arc::downgrade(cancel));
        cancel.on_timeout(Box::new(move || {
            let e = NetError::new(Kind::Timeout, format!("NetworkError: {}: timed out", origin.lock().unwrap()));
            if let Some(c) = c.upgrade() {
                shared.push(&c, realm, id, "error", error_fields(&e), Payload::None);
            }
        }));
    }
    let emit = |kind: &'static str, fields: String, payload: Payload| {
        if !cancel.is_cancelled() {
            shared.push(cancel, realm, id, kind, fields, payload);
        }
    };
    let fail = |e: NetError| emit("error", error_fields(&e), Payload::None);
    // A hop the page did not ask for is refused without naming where the server sent it (audit F4).
    let refused_hop = || NetError::new(Kind::Network, "NetworkError: a redirection to an address the 'net' capability does not reach".to_string());
    // (CORS's refusal: what the page is told says nothing of the answer, the console says why.)
    let forbidden = |why: String| emit("error", format!(",\"message\":\"NetworkError: refused by CORS\",\"timeout\":false,\"console\":{}", quote(&why)), Payload::None);
    let unasked = |why: &str| emit("error", refused_by_page(why), Payload::None);
    let mut crossing = web;
    let mut redirected = false;
    for hop in 0..=MAX_REDIRECTS {
        if let Some(why) = policy.connects.refuses_to_connect(&req.url, hop > 0) {
            return unasked(&why);
        }
        if hop > 0
            && policy.check(&req.url, secure_page).is_err()
        {
            return fail(refused_hop());
        }
        if let Err(e) = policy.check_resolved(&req.url) {
            return fail(if hop > 0 { refused_hop() } else { NetError::new(Kind::Network, e) });
        }
        // What the browser says of the request itself (a page's own Origin and Referer were dropped), and the question
        // asked first for one no form could send.
        let own = req.headers.len();
        if let Some(c) = &mut crossing {
            c.hop(&req.url);
            if c.crossed {
                if let Some(names) = cors::preflight_needs(&req.method, &req.headers) {
                    let key = cors::Passed::key(&c.origin, &req.url, &req.method, &names);
                    if !shared.preflights.lock().unwrap().holds(&key) {
                        match preflight(c, &req, &names, cancel, policy) {
                            Ok(Ok(age)) => shared.preflights.lock().unwrap().keep(key, age),
                            Ok(Err(why)) => return forbidden(why),
                            Err(e) => return fail(if hop > 0 { refused_hop() } else { e }),
                        }
                    }
                }
                req.headers.extend(c.headers());
            }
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
        // The address connected to, checked before the request's body goes (audit E3: the head is sent, not the body).
        let connected = |remote: Option<std::net::IpAddr>| {
            check_remote(policy, &req.url, remote).map_err(|e| if hop > 0 { refused_hop() } else { NetError::new(Kind::Network, e) })
        };
        let (head, mut body) = match send(&req, cancel, &mut progress, &connected) {
            Ok(r) => r,
            Err(e) => return fail(e),
        };
        if cancel.is_cancelled() {
            return;
        }
        // Where the answer really came from, before the page sees any of it.
        if let Err(e) = check_remote(policy, &req.url, head.remote) {
            return fail(if hop > 0 { refused_hop() } else { NetError::new(Kind::Network, e) });
        }
        req.headers.truncate(own);
        // Another origin's answer, a redirection too: read only as it says.
        let crossed = crossing.as_ref().filter(|c| c.crossed);
        if let Some(c) = crossed
            && let Err(why) = c.check(&req.url, &head)
        {
            return forbidden(why);
        }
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
            if let Some(c) = &mut crossing {
                c.sent_on(&head);
            }
            continue;
        }
        let mut fields = format!(
            ",\"status\":{},\"statusText\":{},\"url\":{},\"redirected\":{redirected},\"headers\":[",
            head.status,
            quote(&head.status_text),
            quote(&req.url.href())
        );
        let shown = if crossed.is_some() { cors::exposed(&head) } else { head.headers.clone() };
        for (i, (k, v)) in shown.iter().enumerate() {
            let _ = write!(fields, "{}[{},{}]", if i > 0 { "," } else { "" }, quote(k), quote(v));
        }
        fields.push(']');
        emit("head", fields, Payload::None);
        let mut buf = vec![0u8; 64 << 10];
        let mut received = 0u64;
        loop {
            // Cancelled: no more reads (audit E2: the request's handle is the cancellation's to close, not to use).
            if cancel.is_cancelled() {
                return;
            }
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

/// The `Origin` a WebSocket's handshake carries: the page's origin as the bridge's script gives it, kept only when it is
/// an http(s) URL's origin (nothing past it). A page of no such origin (a file, `null`) sends none, as the audit's
/// P13 asks of a page on the disk; anything else sends none.
fn page_origin(given: Option<&str>) -> Option<String> {
    let given = given?;
    let url = Url::parse(given).ok()?;
    ((url.scheme == "http" || url.scheme == "https") && url.origin() == given).then(|| given.to_string())
}

fn start_socket(net: &Net, policy: Policy, web: Option<String>, arg: &str) -> Result<String, String> {
    let j = Json::parse(arg).map_err(|e| format!("SyntaxError: {e}"))?;
    let realm = net.realm(&j)?;
    let url = Url::parse(str_field(&j, "url")).map_err(|e| format!("SyntaxError: {e}"))?;
    if url.scheme != "ws" && url.scheme != "wss" {
        return Err("SyntaxError: a WebSocket's URL is ws: or wss:".into());
    }
    let protocols: Vec<String> = j.get("protocols").map(|p| p.array().iter().filter_map(|s| s.str().map(str::to_owned)).collect()).unwrap_or_default();
    if let Some(bad) = protocols.iter().find(|p| !policy::is_token(p)) {
        return Err(format!("SyntaxError: '{}' is not a valid WebSocket protocol", bad.escape_debug()));
    }
    // (Those an Electron app's webRequest listeners add to the handshake. Its own, a cookie and the origin are not theirs to say here.)
    let headers = policy::request_headers(&pairs(&j))?;
    let secure_page = j.get("secure").and_then(Json::bool) == Some(true);
    policy.check(&url, secure_page)?;
    let page_origin = web.or_else(|| page_origin(j.get("origin").and_then(Json::str)));
    let running = Arc::new(Running::new(&net.shared, &policy)?);
    let id = net.id();
    let cancel = Arc::new(Cancel::default());
    net.shared.live.lock().unwrap().insert(id, (realm, cancel.clone()));
    let (tx, rx) = channel::<WsCommand>();
    let queued = Arc::new(AtomicUsize::new(0));
    net.sockets.borrow_mut().insert(id, SocketSide { realm, tx, queued: queued.clone(), limit: policy.max_buffered_bytes });
    let shared = net.shared.clone();
    let spawned = std::thread::Builder::new().name("lfjs-ws".into()).stack_size(STACK).spawn(move || {
        run_socket(&shared, realm, id, &cancel, &policy, url, protocols, page_origin, headers, rx, queued, &running);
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
fn run_socket(
    shared: &Arc<Shared>,
    realm: u32,
    id: u64,
    cancel: &Arc<Cancel>,
    policy: &Policy,
    url: Url,
    protocols: Vec<String>,
    page_origin: Option<String>,
    headers: Vec<(String, String)>,
    rx: Receiver<WsCommand>,
    queued: Arc<AtomicUsize>,
    running: &Arc<Running>,
) {
    let closed = |code: u16, reason: &str, clean: bool| {
        shared.push(cancel, realm, id, "close", format!(",\"code\":{code},\"reason\":{},\"clean\":{clean}", quote(reason)), Payload::None);
    };
    let failed = |e: &NetError| {
        if !cancel.is_cancelled() {
            shared.push(cancel, realm, id, "error", error_fields(e), Payload::None);
        }
        // A timeout was reported, its close with it; an abort still owes the page its close.
        if !cancel.timed_out() {
            closed(1006, "", false);
        }
    };
    {
        let (shared, origin, c) = (shared.clone(), url.origin(), Arc::downgrade(cancel));
        cancel.on_timeout(Box::new(move || {
            let e = NetError::new(Kind::Timeout, format!("NetworkError: {origin}: timed out"));
            if let Some(c) = c.upgrade() {
                shared.push(&c, realm, id, "error", error_fields(&e), Payload::None);
                shared.push(&c, realm, id, "close", ",\"code\":1006,\"reason\":\"\",\"clean\":false".into(), Payload::None);
            }
        }));
    }
    if let Some(why) = policy.connects.refuses_to_connect(&url, false) {
        shared.push(cancel, realm, id, "error", refused_by_page(&why), Payload::None);
        return closed(1006, "", false);
    }
    if let Err(e) = policy.check_resolved(&url) {
        return failed(&NetError::new(Kind::Network, e));
    }
    cancel.arm(policy.connect_timeout_ms.saturating_add(policy.idle_timeout_ms));
    let connected = |remote: Option<std::net::IpAddr>| check_remote(policy, &url, remote).map_err(|e| NetError::new(Kind::Network, e));
    let (socket, protocol, remote) = match sys::connect_socket(&url, &protocols, page_origin.as_deref(), &headers, policy, cancel, &connected) {
        Ok(s) => s,
        Err(e) => return failed(&e),
    };
    // Where the handshake really went, before the page hears of it (audit E3).
    if let Err(e) = check_remote(policy, &url, remote) {
        socket.abort();
        return failed(&NetError::new(Kind::Network, e));
    }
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
    shared.push(cancel, realm, id, "open", format!(",\"protocol\":{}", quote(&protocol)), Payload::None);
    // The sender: the page's messages in order, then its close; a server that does not answer a close within 10 s is
    // cut off. It ends with the socket (audit M2), counted with it.
    let done = Arc::new(AtomicBool::new(false));
    let we_closed = Arc::new(AtomicBool::new(false));
    {
        let (socket, shared, done, we_closed, cancel, running) = (socket.clone(), shared.clone(), done.clone(), we_closed.clone(), cancel.clone(), running.clone());
        shared.senders.fetch_add(1, Ordering::SeqCst);
        let ended = SenderEnd(shared.clone());
        let _ = std::thread::Builder::new().name("lfjs-ws-send".into()).stack_size(STACK).spawn(move || {
            let _running = running;
            let _ended = ended;
            loop {
                let command = match rx.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) if !done.load(Ordering::SeqCst) && !cancel.is_cancelled() => continue,
                    Err(_) => return,
                };
                match command {
                    WsCommand::Send(binary, data) => {
                        let amount = data.len();
                        let sent = !cancel.is_cancelled() && socket.send(binary, &data).is_ok();
                        queued.fetch_sub(amount.min(queued.load(Ordering::SeqCst)), Ordering::SeqCst);
                        if !sent {
                            return;
                        }
                        shared.push(&cancel, realm, id, "sent", format!(",\"amount\":{amount}"), Payload::None);
                    }
                    WsCommand::Close(code, reason) => {
                        we_closed.store(true, Ordering::SeqCst);
                        let _ = socket.shutdown(code, &reason);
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
    // What the server sends goes to the page only while the socket stands (audit E2). A message is no larger than the
    // world's budget, the socket is not read while the inbox is over it, and a message of several fragments counts in
    // it as it is assembled, one socket at a time (audit M2, R4).
    let standing = || !cancel.is_cancelled() && !socket.aborted();
    let limit = policy.max_message_bytes.min(policy.max_buffered_bytes as u64);
    loop {
        if !shared.wait_room(cancel, 0) {
            done.store(true, Ordering::SeqCst);
            closed(1006, "", false);
            break;
        }
        let mut assembling = false;
        let mut more = |assembled: usize| {
            if !assembling {
                if !shared.take_assembly(id, cancel) {
                    return false;
                }
                assembling = true;
            }
            shared.wait_room(cancel, assembled)
        };
        let received = socket.receive(limit, &mut more);
        shared.drop_assembly(id);
        match received {
            Ok(Message::Text(t)) if standing() => shared.push(cancel, realm, id, "message", ",\"binary\":false".into(), Payload::Text(t)),
            Ok(Message::Binary(b)) if standing() => shared.push(cancel, realm, id, "message", ",\"binary\":true".into(), Payload::Bytes(b)),
            Ok(Message::Text(_) | Message::Binary(_)) => {
                done.store(true, Ordering::SeqCst);
                closed(1006, "", false);
                break;
            }
            Ok(Message::Close(code, reason)) => {
                if !we_closed.load(Ordering::SeqCst) {
                    // The server closed first: its close answered (its code echoed, a reserved one as 1000).
                    let echo = if matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999) { code } else { 1000 };
                    let _ = socket.shutdown(echo, "");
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
                    shared.push(cancel, realm, id, "error", error_fields(&e), Payload::None);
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

/// A socket's sender thread ending (counted in `Shared::senders`).
struct SenderEnd(Arc<Shared>);

impl Drop for SenderEnd {
    fn drop(&mut self) {
        self.0.senders.fetch_sub(1, Ordering::SeqCst);
    }
}
