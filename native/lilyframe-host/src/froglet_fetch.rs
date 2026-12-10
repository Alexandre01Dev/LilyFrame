//! Where a native Froglet page's `send(channel, payload)` goes: the transports its script names, as the web build's
//! runtime (froglet-page.js) reads them, for those that make sense in a window of the user's own.
//!
//! The page's script names its transport with `data-channel` (all channels) and `data-route-<channel>` (one channel,
//! its name in lower case); the host may name the default one in their place (FrogLight `--channel`). Natively:
//!
//! | Transport | Natively |
//! |---|---|
//! | `console` (the default), `ws:<url>`, anything else | the host's default: an unbound-electron app's main process, else the standard output (`froglet: message …`) |
//! | `post` | to the page around the page's iframe (`{froglet:"send",channel,payload}`, as the web's `parent.postMessage`), whose `message` gets it; the host's default for a page in no iframe |
//! | `frame:<id>` | to the page of the page's `<iframe id="<id>">` (`{froglet:"message",channel,payload}`, as the web's `contentWindow.postMessage`), whose `message` gets it; what that page sends by `post` comes back to this page's `message` |
//! | `none` | dropped |
//! | `fetch:<url>` | an HTTP `POST <url>` of `{"channel","payload"}`; the answer, `{"channel","payload"}` or `[[channel, payload]…]`, goes to the page's `message` |
//!
//! `fetch:` natively reaches **this machine only**: `http://127.0.0.1`, `http://[::1]` or `http://localhost` (which is
//! never looked up: 127.0.0.1, then ::1), a port, a path. No other host, no TLS, no user name, no redirect followed, no
//! cookie, no `Origin`. A relative URL (the web's `fetch:api/message`, read against the page's address) has no meaning
//! for a page read from a folder: the host gives the absolute one (`--channel`). The page's logic is native code the
//! user granted (`froglet-native`), so this adds nothing it could not do; the bound is for what a page is meant to do:
//! talk to the tool that opened it (pond's server, for Tadpole).
//!
//! Requests run on at most [`WORKERS`] threads per URL, at most [`MAX_QUEUED`] waiting; each answer is at most
//! [`MAX_BODY`] bytes and comes within [`TIMEOUT`]. What a request brings back waits in the transport until the page's
//! next pump (`FrogletWorld::pump`), which the transport wakes the host's loop for: the page's logic only ever runs on
//! the host's thread. A request that fails is a console error, as the web build's `console.error`.
//!
//! A token: the web build sends the `#token=` of the page's address in the header the script's `data-fetch-token` names
//! (`X-Pond-Token` for `pond view`). A page read from a folder has no such address, so the host gives the token
//! (FrogLight: the environment variable `FROGLIGHT_FETCH_TOKEN`, kept out of the process list); it goes in that header
//! on every fetch request, which only ever reaches this machine.

use crate::json::{self, Json};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Threads per URL: a slow request (a large file's graph) does not hold up a quick one (a search).
pub const WORKERS: usize = 4;
/// Requests waiting for a thread, per URL; past that, a send is refused (a console error).
pub const MAX_QUEUED: usize = 1024;
/// The most bytes an answer may have (its headers apart).
pub const MAX_BODY: usize = 64 << 20;
/// The most bytes an answer's status line and headers may have.
const MAX_HEAD: usize = 64 << 10;
/// How long a request may take, connecting, writing and reading together.
pub const TIMEOUT: Duration = Duration::from_secs(120);
/// How long connecting may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Where a `fetch:` transport posts: a loopback address and a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// The host as written (`127.0.0.1`, `[::1]` or `localhost`), for the `Host` header.
    pub host: String,
    pub port: u16,
    /// From the first `/` on, the query kept, the fragment dropped.
    pub path: String,
}

impl Endpoint {
    /// The addresses to try, in order: never a lookup.
    fn addresses(&self) -> Vec<SocketAddr> {
        let v4 = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port);
        let v6 = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), self.port);
        match self.host.as_str() {
            "127.0.0.1" => vec![v4],
            "[::1]" => vec![v6],
            _ => vec![v4, v6],
        }
    }

    /// The `Host` header's value, as a browser writes it (the port left out when it is 80).
    fn host_header(&self) -> String {
        if self.port == 80 { self.host.clone() } else { format!("{}:{}", self.host, self.port) }
    }
}

/// The endpoint of `url`, or why it is not one this host posts to.
pub fn parse_endpoint(url: &str) -> Result<Endpoint, String> {
    let refuse = |why: &str| Err(format!("froglet: the fetch channel's address '{}' {why}", printable(url)));
    let Some(scheme_end) = url.find("://") else {
        return refuse("is not absolute: natively, the host names it (FrogLight --channel fetch:http://127.0.0.1:<port>/<path>)");
    };
    if !url[..scheme_end].eq_ignore_ascii_case("http") {
        return refuse("is not http: natively the fetch channel reaches this machine only, by plain http");
    }
    let rest = &url[scheme_end + 3..];
    // (Every character of the address is visible ASCII: no space, no line break that would end the request's line or
    // start a header, no byte a parser could read two ways.)
    if rest.is_empty() || !rest.bytes().all(|b| (0x21..0x7f).contains(&b)) {
        return refuse("has spaces, control or non-ASCII characters");
    }
    let rest = rest.split('#').next().unwrap_or("");
    let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(authority_end);
    if authority.contains(['@', '\\', '%']) {
        return refuse("names a user, a backslash or an escape in its host");
    }
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let Some(close) = v6.find(']') else { return refuse("has an unclosed [") };
        let host = &authority[..close + 2];
        (host, &v6[close + 1..])
    } else {
        match authority.find(':') {
            Some(colon) => (&authority[..colon], &authority[colon..]),
            None => (authority, ""),
        }
    };
    let host = host.to_ascii_lowercase();
    if !matches!(host.as_str(), "127.0.0.1" | "[::1]" | "localhost") {
        return refuse("is not this machine's (127.0.0.1, [::1] or localhost)");
    }
    let port = match port {
        "" => 80,
        p => match p.strip_prefix(':') {
            Some(d) if !d.is_empty() && d.len() <= 5 && d.bytes().all(|b| b.is_ascii_digit()) => match d.parse::<u16>() {
                Ok(n) if n > 0 => n,
                _ => return refuse("has a port out of range"),
            },
            _ => return refuse("has a port that is not a number"),
        },
    };
    let path = if path.is_empty() {
        "/".to_string()
    } else if path.starts_with('?') {
        format!("/{path}")
    } else {
        path.to_string()
    };
    Ok(Endpoint { host, port, path })
}

/// `s` cut to 200 characters, controls shown escaped: for a message.
fn printable(s: &str) -> String {
    s.chars().take(200).flat_map(char::escape_default).collect()
}

/// Whether `name` may name a header: a letter, then letters, digits and `-`, 64 at most (as the web build checks it).
pub fn header_name(name: &str) -> bool {
    let b = name.as_bytes();
    !b.is_empty() && b.len() <= 64 && b[0].is_ascii_alphabetic() && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
}

/// Whether `token` may go in a header: 1 to 512 visible ASCII characters (no space, no line break).
pub fn header_value(token: &str) -> bool {
    !token.is_empty() && token.len() <= 512 && token.bytes().all(|b| (0x21..0x7f).contains(&b))
}

/// Whether `id` may name an iframe in a `frame:` transport: 1 to 64 letters, digits, `_` or `-` (as the web build
/// checks it).
pub fn is_frame_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// What a channel's sends become.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transport {
    /// The host's default (`console`, and the one it has not natively: `ws:`).
    Default,
    /// To the page around this page's iframe (`post`, the web's `parent.postMessage`); the host's default for a page
    /// that is in no iframe.
    Post,
    /// To the page of this page's iframe whose `id` is this (`frame:<id>`, the web's `iframe.contentWindow
    /// .postMessage`): what that page sends by `post` comes back to this page's `message`.
    Frame(String),
    /// Dropped (`none`).
    Drop,
    /// Posted (`fetch:<url>`): the URL, the key of its transport.
    Fetch(String),
}

/// The transports a page's script names: its `data-channel` and its `data-route-<channel>` attributes, as written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageChannels {
    pub channel: Option<String>,
    /// (channel in lower case, transport), by the channel's name.
    pub routes: Vec<(String, String)>,
    /// The header a fetch request carries the host's token in (`data-fetch-token`), when it is a header's name.
    pub token_header: Option<String>,
}

/// The transports the page's Froglet script names (the one `<script type="application/froglet">` of the DOM's JSON);
/// none when it has no such script, or several (`froglet::script_of` says why).
pub fn page_channels(document: &str) -> PageChannels {
    if !document.contains(crate::froglet::SCRIPT_TYPE) {
        return PageChannels::default();
    }
    let Some(tree) = json::parse(document) else { return PageChannels::default() };
    let mut found: Vec<&Json> = Vec::new();
    let mut stack = vec![&tree];
    while let Some(n) = stack.pop() {
        if n.get("t").and_then(Json::str) == Some("script")
            && let Some(a) = n.get("a")
            && a.get("type").and_then(Json::str).is_some_and(|t| t.trim().eq_ignore_ascii_case(crate::froglet::SCRIPT_TYPE))
        {
            found.push(a);
        }
        if let Some(c) = n.get("c") {
            stack.extend(c.array().iter().rev());
        }
    }
    let [Json::Object(attributes)] = found.as_slice() else { return PageChannels::default() };
    let mut page = PageChannels::default();
    for (name, value) in attributes {
        let Some(value) = value.str() else { continue };
        let name = name.to_ascii_lowercase();
        if name == "data-channel" {
            page.channel = Some(value.to_string());
        } else if name == "data-fetch-token" {
            page.token_header = header_name(value).then(|| value.to_string());
        } else if let Some(channel) = name.strip_prefix("data-route-")
            && !channel.is_empty()
            && !value.is_empty()
        {
            page.routes.push((channel.to_string(), value.to_string()));
        }
    }
    page
}

/// A page's channels resolved: the default transport, each route's, and a fetch transport per URL.
pub struct Channels {
    default: Transport,
    routes: HashMap<String, Transport>,
    fetchers: HashMap<String, Fetcher>,
}

impl Channels {
    /// The transports of `page`, the host's `channel` (FrogLight `--channel`) in place of its `data-channel` when given,
    /// the host's `token` sent in the header the page names (`data-fetch-token`); with what to tell the user (a
    /// transport refused, one the host does not have natively, a token missing or refused).
    pub fn resolve(page: &PageChannels, channel: Option<&str>, token: Option<&str>) -> (Channels, Vec<String>) {
        let mut notes = Vec::new();
        let header: Option<(String, String)> = match (&page.token_header, token) {
            (Some(name), Some(t)) if header_value(t) => Some((name.clone(), t.to_string())),
            (Some(_), Some(_)) => {
                notes.push("froglet: the fetch token is not 1 to 512 visible ASCII characters; it is not sent".into());
                None
            }
            (Some(name), None) => {
                notes.push(format!("froglet: the page sends a token in {name}, and the host gives none (FROGLIGHT_FETCH_TOKEN)"));
                None
            }
            (None, _) => None,
        };
        let mut fetchers: HashMap<String, Fetcher> = HashMap::new();
        let mut transport = |spec: &str, notes: &mut Vec<String>| -> Transport {
            let spec = spec.trim();
            match spec {
                "" | "console" => Transport::Default,
                "none" => Transport::Drop,
                "post" => Transport::Post,
                _ if spec.starts_with("frame:") => {
                    let id = &spec["frame:".len()..];
                    if is_frame_id(id) {
                        Transport::Frame(id.to_string())
                    } else {
                        notes.push(format!(
                            "froglet: '{}' names no iframe (an id of 1 to 64 letters, digits, _ or -); its messages go to the standard output",
                            printable(spec)
                        ));
                        Transport::Default
                    }
                }
                _ => match spec.strip_prefix("fetch:") {
                    Some(url) => match parse_endpoint(url) {
                        Ok(endpoint) => {
                            fetchers.entry(url.to_string()).or_insert_with(|| Fetcher::with_header(endpoint, header.clone()));
                            Transport::Fetch(url.to_string())
                        }
                        Err(why) => {
                            notes.push(format!("{why}; its messages go to the standard output"));
                            Transport::Default
                        }
                    },
                    None => {
                        notes.push(format!(
                            "froglet: the transport '{}' is the web's; natively its messages go to the host",
                            printable(spec)
                        ));
                        Transport::Default
                    }
                },
            }
        };
        let default = transport(channel.or(page.channel.as_deref()).unwrap_or("console"), &mut notes);
        let mut routes = HashMap::new();
        for (name, spec) in &page.routes {
            let t = transport(spec, &mut notes);
            routes.entry(name.clone()).or_insert(t);
        }
        (Channels { default, routes, fetchers }, notes)
    }

    /// The transport of `channel`: its route (by its name in lower case), else the default.
    pub fn transport(&self, channel: &str) -> &Transport {
        self.routes.get(&channel.to_ascii_lowercase()).unwrap_or(&self.default)
    }

    /// Posts `payload` on `channel` by the fetch transport `url`; Err (for the console) when it cannot be queued.
    pub fn fetch(&self, url: &str, channel: &str, payload: &str) -> Result<(), String> {
        match self.fetchers.get(url) {
            Some(f) => f.send(channel, payload),
            None => Err("froglet: no such fetch transport".into()),
        }
    }

    /// What the requests brought back since the last call, in the order they came: messages for the page, and errors
    /// for its console.
    pub fn take(&self) -> Vec<Arrival> {
        let mut all = Vec::new();
        for f in self.fetchers.values() {
            all.extend(f.take());
        }
        all
    }

    /// Whether any transport has an answer waiting: the host's frame pump must run for them even when a timer
    /// is the next thing due.
    pub fn has_arrivals(&self) -> bool {
        self.fetchers.values().any(|f| f.has_arrivals())
    }

    /// Whether a request of any transport is still queued or on the wire: what the page waits for.
    pub fn in_flight(&self) -> bool {
        self.fetchers.values().any(|f| f.in_flight())
    }
}

/// What a request brought back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arrival {
    Message(String, String),
    Error(String),
}

/// One URL's transport: its threads, the requests they wait on, what they brought back.
pub struct Fetcher {
    endpoint: Arc<Endpoint>,
    /// A header every request carries (the host's token), its name and value checked.
    header: Arc<Option<(String, String)>>,
    queue: Mutex<Option<SyncSender<String>>>,
    jobs: Arc<Mutex<Receiver<String>>>,
    threads: Mutex<usize>,
    inbox: Arc<Mutex<VecDeque<Arrival>>>,
    /// Set when the transport is dropped (its page closed): the requests still queued are not sent.
    closed: Arc<AtomicBool>,
    /// The requests queued or on the wire whose answer has not come back: a page waiting for one is not idle.
    in_flight: Arc<AtomicUsize>,
}

impl Fetcher {
    pub fn new(endpoint: Endpoint) -> Fetcher {
        Fetcher::with_header(endpoint, None)
    }

    /// A transport whose requests all carry `header` (name, value) when [`header_name`] and [`header_value`] accept
    /// it; one they refuse is not sent.
    pub fn with_header(endpoint: Endpoint, header: Option<(String, String)>) -> Fetcher {
        let header = header.filter(|(n, v)| header_name(n) && header_value(v));
        let (tx, rx) = sync_channel(MAX_QUEUED);
        Fetcher {
            endpoint: Arc::new(endpoint),
            header: Arc::new(header),
            queue: Mutex::new(Some(tx)),
            jobs: Arc::new(Mutex::new(rx)),
            threads: Mutex::new(0),
            inbox: Arc::new(Mutex::new(VecDeque::new())),
            closed: Arc::new(AtomicBool::new(false)),
            in_flight: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Queues a request carrying `{"channel","payload"}`; a thread is started for it while there are fewer than
    /// [`WORKERS`].
    pub fn send(&self, channel: &str, payload: &str) -> Result<(), String> {
        let body = format!("{{\"channel\":{},\"payload\":{}}}", json::quote(channel), json::quote(payload));
        let queue = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        let Some(tx) = queue.as_ref() else { return Err("froglet: the fetch transport is closed".into()) };
        match tx.try_send(body) {
            Ok(()) => {
                self.in_flight.fetch_add(1, Ordering::SeqCst);
            }
            Err(TrySendError::Full(_)) => {
                return Err(format!("froglet: {MAX_QUEUED} requests already wait on the fetch channel; this one is dropped"));
            }
            Err(TrySendError::Disconnected(_)) => return Err("froglet: the fetch transport is closed".into()),
        }
        let mut threads = self.threads.lock().unwrap_or_else(|p| p.into_inner());
        if *threads < WORKERS {
            let (endpoint, header, jobs, inbox, closed, in_flight) = (
                self.endpoint.clone(),
                self.header.clone(),
                self.jobs.clone(),
                self.inbox.clone(),
                self.closed.clone(),
                self.in_flight.clone(),
            );
            let started = std::thread::Builder::new()
                .name("froglet-fetch".into())
                .spawn(move || worker(&endpoint, (*header).as_ref(), &jobs, &inbox, &closed, &in_flight));
            if started.is_ok() {
                *threads += 1;
            } else if *threads == 0 {
                return Err("froglet: no thread could be started for the fetch channel".into());
            }
        }
        Ok(())
    }

    /// What came back since the last call.
    pub fn take(&self) -> Vec<Arrival> {
        self.inbox.lock().unwrap_or_else(|p| p.into_inner()).drain(..).collect()
    }

    /// Whether an answer waits in the inbox.
    pub fn has_arrivals(&self) -> bool {
        !self.inbox.lock().unwrap_or_else(|p| p.into_inner()).is_empty()
    }

    /// Whether a request is still queued or on the wire: its answer has not come back.
    pub fn in_flight(&self) -> bool {
        self.in_flight.load(Ordering::SeqCst) > 0
    }
}

impl Drop for Fetcher {
    /// The queue closed: each thread ends once the request it is on is done (its answer then goes nowhere), the
    /// requests still queued dropped unsent.
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        self.queue.lock().unwrap_or_else(|p| p.into_inner()).take();
    }
}

/// A transport's thread: takes requests until the queue closes, puts what each brought back in the inbox and wakes
/// the host's loop.
fn worker(
    endpoint: &Endpoint,
    header: Option<&(String, String)>,
    jobs: &Mutex<Receiver<String>>,
    inbox: &Mutex<VecDeque<Arrival>>,
    closed: &AtomicBool,
    in_flight: &AtomicUsize,
) {
    loop {
        let job = jobs.lock().unwrap_or_else(|p| p.into_inner()).recv();
        let Ok(body) = job else { return };
        if closed.load(Ordering::SeqCst) {
            in_flight.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let answered = post_with(endpoint, header, &body);
        // (Its answer is here, whatever it holds: the page is no longer waiting for this one.)
        in_flight.fetch_sub(1, Ordering::SeqCst);
        let arrivals = match answered {
            Ok(answer) => read_answer(&answer),
            Err(why) => vec![Arrival::Error(format!(
                "froglet: the fetch channel's request to http://{}{} failed: {why}",
                endpoint.host_header(),
                printable(&endpoint.path)
            ))],
        };
        if arrivals.is_empty() {
            continue;
        }
        inbox.lock().unwrap_or_else(|p| p.into_inner()).extend(arrivals);
        crate::scripts::note_worker_news();
        crate::pty::wake_host_loop();
    }
}

/// The messages of an answer, as the web build reads one: `{"channel","payload"}` or `[[channel, payload]…]`; anything
/// else (not JSON, an error page) brings none. A payload that is not a text is given as its JSON.
pub fn read_answer(answer: &str) -> Vec<Arrival> {
    let Some(value) = json::parse(answer) else { return Vec::new() };
    let message = |channel: Option<&Json>, payload: Option<&Json>| -> Option<Arrival> {
        let channel = channel?.str()?.to_string();
        let payload = match payload {
            Some(Json::String(s)) => s.clone(),
            Some(other) => json::stringify(other),
            None => String::new(),
        };
        Some(Arrival::Message(channel, payload))
    };
    match &value {
        Json::Array(list) => list
            .iter()
            .filter_map(|pair| {
                let pair = pair.array();
                message(pair.first(), pair.get(1))
            })
            .collect(),
        Json::Object(_) => message(value.get("channel"), value.get("payload")).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Posts `body` (JSON) to `endpoint` and gives the answer's body as text: whatever its status (the web build's fetch
/// reads it too), not a redirect's target.
pub fn post(endpoint: &Endpoint, body: &str) -> Result<String, String> {
    post_with(endpoint, None, body)
}

/// [`post`], the request carrying `header` (name, value) when given: the caller checked both.
pub fn post_with(endpoint: &Endpoint, header: Option<&(String, String)>, body: &str) -> Result<String, String> {
    let deadline = Instant::now() + TIMEOUT;
    let mut stream = None;
    let mut last = String::from("no address");
    for address in endpoint.addresses() {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last = format!("{address}: {e}"),
        }
    }
    let mut stream = stream.ok_or(last)?;
    let left = |deadline: Instant| deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
    stream.set_write_timeout(Some(left(deadline))).map_err(|e| e.to_string())?;
    let request = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nAccept: application/json\r\n{}Content-Length: {}\r\nConnection: close\r\n\r\n",
        endpoint.path,
        endpoint.host_header(),
        header.map(|(n, v)| format!("{n}: {v}\r\n")).unwrap_or_default(),
        body.len()
    );
    stream.write_all(request.as_bytes()).and_then(|_| stream.write_all(body.as_bytes())).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    let mut buffer = [0u8; 16 << 10];
    let mut head_end = None;
    loop {
        stream.set_read_timeout(Some(left(deadline))).map_err(|e| e.to_string())?;
        if Instant::now() >= deadline {
            return Err("no answer in time".into());
        }
        let n = match stream.read(&mut buffer) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        };
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buffer[..n]);
        if head_end.is_none() {
            head_end = find(&raw, b"\r\n\r\n").map(|at| at + 4);
            if head_end.is_none() && raw.len() > MAX_HEAD {
                return Err("the answer's headers are too long".into());
            }
        }
        if let Some(h) = head_end {
            if raw.len() - h > MAX_BODY + MAX_HEAD {
                return Err(format!("the answer is longer than {} MiB", MAX_BODY >> 20));
            }
            if let Some(done) = complete(&raw[..h], &raw[h..])? {
                return answer_text(done);
            }
        }
    }
    let h = head_end.ok_or("the answer ended before its headers did")?;
    match complete(&raw[..h], &raw[h..])? {
        Some(done) => answer_text(done),
        None if framing(&raw[..h])? == Framing::ToEnd => answer_text(raw[h..].to_vec()),
        None => Err("the answer ended before its body did".into()),
    }
}

fn answer_text(body: Vec<u8>) -> Result<String, String> {
    if body.len() > MAX_BODY {
        return Err(format!("the answer is longer than {} MiB", MAX_BODY >> 20));
    }
    String::from_utf8(body).map_err(|_| "the answer is not UTF-8 text".to_string())
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[derive(Debug, PartialEq, Eq)]
enum Framing {
    Length(usize),
    Chunked,
    ToEnd,
}

/// How the answer's body ends, from its status line and headers.
fn framing(head: &[u8]) -> Result<Framing, String> {
    let head = std::str::from_utf8(head).map_err(|_| "the answer's headers are not text")?;
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap_or("");
    let mut parts = status.split(' ');
    let version = parts.next().unwrap_or("");
    let code = parts.next().unwrap_or("");
    if !version.starts_with("HTTP/1.") || code.len() != 3 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err("the answer is not HTTP/1".into());
    }
    // (1xx, 204 and 304 have no body.)
    if code.starts_with('1') || code == "204" || code == "304" {
        return Ok(Framing::Length(0));
    }
    let mut length = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let (name, value) = (name.trim(), value.trim());
        if name.eq_ignore_ascii_case("transfer-encoding") {
            // (Chunked last means chunked; anything else this host does not read.)
            if value.rsplit(',').next().is_some_and(|v| v.trim().eq_ignore_ascii_case("chunked")) {
                return Ok(Framing::Chunked);
            }
            return Err(format!("the answer's transfer encoding '{}' is not read", printable(value)));
        }
        if name.eq_ignore_ascii_case("content-length") {
            let n: usize = value.parse().map_err(|_| "the answer's length is not a number")?;
            if length.is_some_and(|l| l != n) {
                return Err("the answer gives two lengths".into());
            }
            length = Some(n);
        }
    }
    match length {
        Some(n) if n > MAX_BODY => Err(format!("the answer is longer than {} MiB", MAX_BODY >> 20)),
        Some(n) => Ok(Framing::Length(n)),
        None => Ok(Framing::ToEnd),
    }
}

/// The body when `rest` (what followed the headers) holds all of it; None while more is to come.
fn complete(head: &[u8], rest: &[u8]) -> Result<Option<Vec<u8>>, String> {
    match framing(head)? {
        Framing::Length(n) => Ok((rest.len() >= n).then(|| rest[..n].to_vec())),
        Framing::ToEnd => Ok(None),
        Framing::Chunked => dechunk(rest),
    }
}

/// A chunked body's bytes once its last chunk came; None while more is to come.
fn dechunk(mut rest: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let mut body = Vec::new();
    loop {
        let Some(line_end) = find(rest, b"\r\n") else {
            return if rest.len() > 1024 { Err("a chunk's size line is too long".into()) } else { Ok(None) };
        };
        let line = std::str::from_utf8(&rest[..line_end]).map_err(|_| "a chunk's size is not text")?;
        let hex = line.split(';').next().unwrap_or("").trim();
        if hex.is_empty() || hex.len() > 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("a chunk's size is not a number".into());
        }
        let size = usize::from_str_radix(hex, 16).map_err(|_| "a chunk's size is not a number")?;
        if body.len() + size > MAX_BODY {
            return Err(format!("the answer is longer than {} MiB", MAX_BODY >> 20));
        }
        rest = &rest[line_end + 2..];
        if size == 0 {
            // (The trailers, if any, and the last line: the body is whole once they end.)
            return Ok(if rest.starts_with(b"\r\n") || find(rest, b"\r\n\r\n").is_some() { Some(body) } else { None });
        }
        if rest.len() < size + 2 {
            return Ok(None);
        }
        if &rest[size..size + 2] != b"\r\n" {
            return Err("a chunk does not end where its size says".into());
        }
        body.extend_from_slice(&rest[..size]);
        rest = &rest[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn loopback_addresses_are_the_only_ones() {
        let e = parse_endpoint("http://127.0.0.1:8123/T0k3n/api/message").unwrap();
        assert_eq!(e, Endpoint { host: "127.0.0.1".into(), port: 8123, path: "/T0k3n/api/message".into() });
        assert_eq!(parse_endpoint("HTTP://LocalHost/x?a=1#frag").unwrap().path, "/x?a=1");
        assert_eq!(parse_endpoint("http://localhost").unwrap(), Endpoint { host: "localhost".into(), port: 80, path: "/".into() });
        assert_eq!(parse_endpoint("http://[::1]:9/?q").unwrap(), Endpoint { host: "[::1]".into(), port: 9, path: "/?q".into() });
        assert_eq!(parse_endpoint("http://localhost:8080?q").unwrap().path, "/?q");
        for url in [
            "api/message",
            "/api/message",
            "https://127.0.0.1/x",
            "ws://127.0.0.1/x",
            "file:///etc/passwd",
            "http://example.com/x",
            "http://127.0.0.2/x",
            "http://127.1/x",
            "http://2130706433/x",
            "http://0x7f.0.0.1/x",
            "http://0.0.0.0/x",
            "http://[::]/x",
            "http://[::ffff:127.0.0.1]/x",
            "http://localhost.example.com/x",
            "http://127.0.0.1.nip.io/x",
            "http://user@127.0.0.1/x",
            "http://127.0.0.1@example.com/x",
            "http://example.com\\@127.0.0.1/x",
            "http://127.0.0.1\\@example.com/x",
            "http://127.0.0.1%2f@example.com/x",
            "http://%31%32%37.0.0.1/x",
            "http://127.0.0.1:/x",
            "http://127.0.0.1:0/x",
            "http://127.0.0.1:65536/x",
            "http://127.0.0.1:+80/x",
            "http://127.0.0.1:8a/x",
            "http://127.0.0.1:80:80/x",
            "http://[::1/x",
            "http://[::1]x/x",
            "http:///x",
            "http://",
            "http://127.0.0.1/a b",
            "http://127.0.0.1/a\r\nX-Evil: 1",
            "http://127.0.0.1/\u{e9}",
            "http://127.0.0.1\t/x",
        ] {
            assert!(parse_endpoint(url).is_err(), "{url} was taken");
        }
    }

    #[test]
    fn the_page_s_script_names_its_transports() {
        let doc = r#"{"t":"html","c":[{"t":"body","c":[{"t":"script","a":{"type":"application/froglet","src":"tadpole.fletx",
            "data-channel":"fetch:api/message","data-route-Pond":"post","data-route-x":"","data-other":"1"}}]}]}"#;
        let page = page_channels(doc);
        assert_eq!(page.channel.as_deref(), Some("fetch:api/message"));
        assert_eq!(page.routes, vec![("pond".to_string(), "post".to_string())]);
        assert_eq!(page_channels(&doc.replace("application/froglet", "module")), PageChannels::default());
        let two = doc.replace(r#"{"t":"body","c":["#, r#"{"t":"body","c":[{"t":"script","a":{"type":"application/froglet","src":"b.flet"}},"#);
        assert_eq!(page_channels(&two), PageChannels::default(), "two scripts: none (script_of refuses the page)");
    }

    #[test]
    fn channels_resolve_as_the_web_build_routes_them() {
        let page = PageChannels {
            channel: Some("fetch:api/message".into()),
            routes: vec![("pond".into(), "post".into()), ("quiet".into(), "none".into()), ("log".into(), "console".into())],
            token_header: None,
        };
        let (c, notes) = Channels::resolve(&page, None, None);
        assert_eq!(c.transport("api"), &Transport::Default, "a relative URL natively: the host's default");
        assert!(notes.iter().any(|n| n.contains("not absolute")), "{notes:?}");
        assert!(!notes.iter().any(|n| n.contains("'post'")), "post is the host's natively too: {notes:?}");
        let url = "http://127.0.0.1:1/t/api/message";
        let (c, _) = Channels::resolve(&page, Some(&format!("fetch:{url}")), None);
        assert_eq!(c.transport("api"), &Transport::Fetch(url.into()), "the host's channel in place of the page's");
        assert_eq!(c.transport("anything"), &Transport::Fetch(url.into()));
        assert_eq!(c.transport("POND"), &Transport::Post, "a route, by its name in lower case");
        assert_eq!(c.transport("quiet"), &Transport::Drop);
        assert_eq!(c.transport("log"), &Transport::Default);
        let (c, notes) = Channels::resolve(&PageChannels::default(), Some("fetch:http://example.com/x"), None);
        assert_eq!(c.transport("api"), &Transport::Default, "a host that is not this machine's");
        assert_eq!(notes.len(), 1);
        let (c, notes) = Channels::resolve(&PageChannels::default(), None, None);
        assert_eq!((c.transport("x"), notes.len()), (&Transport::Default, 0), "console by default");
        let framed = PageChannels {
            channel: None,
            routes: vec![("tadpole".into(), "frame:vue".into()), ("bad".into(), "frame:<b>".into())],
            token_header: None,
        };
        let (c, notes) = Channels::resolve(&framed, None, None);
        assert_eq!(c.transport("Tadpole"), &Transport::Frame("vue".into()));
        assert_eq!(c.transport("bad"), &Transport::Default, "an id that is no iframe's");
        assert!(notes.iter().any(|n| n.contains("names no iframe")), "{notes:?}");
    }

    #[test]
    fn answers_read_as_the_web_build_reads_them() {
        assert_eq!(
            read_answer(r#"{"channel":"api","payload":"{\"id\":1,\"ok\":true}"}"#),
            vec![Arrival::Message("api".into(), "{\"id\":1,\"ok\":true}".into())]
        );
        assert_eq!(
            read_answer(r#"[["a","1"],["b",{"x":2}],[3,"no"],["c"]]"#),
            vec![
                Arrival::Message("a".into(), "1".into()),
                Arrival::Message("b".into(), "{\"x\":2}".into()),
                Arrival::Message("c".into(), "".into())
            ]
        );
        for none in ["", "not json", "\"text\"", "12", "{\"payload\":\"x\"}", "<html>"] {
            assert!(read_answer(none).is_empty(), "{none}");
        }
    }

    /// A server on a free loopback port that reads one request and answers `answer`; gives its port and what it read.
    fn serve_once(answer: Vec<u8>) -> (u16, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            let mut got = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let n = s.read(&mut buffer).unwrap_or(0);
                got.extend_from_slice(&buffer[..n]);
                if n == 0 {
                    break;
                }
                if let Some(h) = find(&got, b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&got[..h]).to_string();
                    let length: usize = head
                        .lines()
                        .find_map(|l| l.strip_prefix("Content-Length: "))
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    if got.len() >= h + 4 + length {
                        break;
                    }
                }
            }
            // (A client that stopped reading, the endless header's, may close first.)
            let _ = s.write_all(&answer);
            String::from_utf8_lossy(&got).to_string()
        });
        (port, handle)
    }

    fn at(port: u16) -> Endpoint {
        parse_endpoint(&format!("http://127.0.0.1:{port}/tok/api/message")).unwrap()
    }

    #[test]
    fn a_post_sends_the_envelope_and_reads_each_framing() {
        let body = r#"{"channel":"api","payload":"x"}"#;
        let (port, server) = serve_once(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}trailing", body.len()).into_bytes());
        assert_eq!(post(&at(port), r#"{"channel":"api","payload":"{}"}"#).unwrap(), body);
        let request = server.join().unwrap();
        assert!(request.starts_with("POST /tok/api/message HTTP/1.1\r\n"), "{request}");
        assert!(request.contains(&format!("\r\nHost: 127.0.0.1:{port}\r\n")), "{request}");
        assert!(request.contains("\r\nContent-Type: application/json\r\n"), "{request}");
        assert!(!request.to_ascii_lowercase().contains("origin:"), "{request}");
        assert!(request.ends_with("\r\n\r\n{\"channel\":\"api\",\"payload\":\"{}\"}"), "{request}");

        let (port, _s) = serve_once(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4;x=1\r\nab\xc3\xa9\r\n3\r\ncd\n\r\n0\r\n\r\n".to_vec());
        assert_eq!(post(&at(port), "{}").unwrap(), "ab\u{e9}cd\n");
        let (port, _s) = serve_once(b"HTTP/1.0 200 OK\r\n\r\nto the end".to_vec());
        assert_eq!(post(&at(port), "{}").unwrap(), "to the end");
        let (port, _s) = serve_once(b"HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\n\r\nnope".to_vec());
        assert_eq!(post(&at(port), "{}").unwrap(), "nope", "any status: the web's fetch reads it too");
        let (port, _s) = serve_once(b"HTTP/1.1 302 Found\r\nLocation: http://example.com/\r\nContent-Length: 0\r\n\r\n".to_vec());
        assert_eq!(post(&at(port), "{}").unwrap(), "", "a redirect is not followed");
        let (port, _s) = serve_once(b"HTTP/1.1 204 No Content\r\n\r\n".to_vec());
        assert_eq!(post(&at(port), "{}").unwrap(), "");
    }

    #[test]
    fn broken_answers_are_errors() {
        for answer in [
            &b"SSH-2.0-OpenSSH\r\n\r\n"[..],
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort",
            b"HTTP/1.1 200 OK\r\nContent-Length: x\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab",
            b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip\r\n\r\nzz",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\nab\r\n0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nabc\r\n0\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffff\r\n",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n\xff\xfe",
            b"HTTP/1.1 200 OK\r\n",
        ] {
            let (port, _s) = serve_once(answer.to_vec());
            assert!(post(&at(port), "{}").is_err(), "{}", String::from_utf8_lossy(answer));
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        assert!(post(&at(port), "{}").is_err(), "nobody listening");
    }

    #[test]
    fn an_endless_header_is_cut() {
        let mut answer = b"HTTP/1.1 200 OK\r\n".to_vec();
        answer.extend(std::iter::repeat_n(b'a', MAX_HEAD + 10));
        let (port, _s) = serve_once(answer);
        assert_eq!(post(&at(port), "{}").unwrap_err(), "the answer's headers are too long");
    }

    #[test]
    fn a_transport_brings_answers_back_for_the_next_pump() {
        let answer = r#"[["api","{\"id\":1}"],["api","{\"id\":2}"]]"#;
        let (port, server) =
            serve_once(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{answer}", answer.len()).into_bytes());
        let url = format!("http://127.0.0.1:{port}/tok/api/message");
        let (c, notes) = Channels::resolve(&PageChannels::default(), Some(&format!("fetch:{url}")), None);
        assert!(notes.is_empty(), "{notes:?}");
        c.fetch(&url, "api", "{\"id\":1,\"op\":\"files\"}").unwrap();
        assert!(server.join().unwrap().ends_with(r#"{"channel":"api","payload":"{\"id\":1,\"op\":\"files\"}"}"#));
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut got = Vec::new();
        while got.len() < 2 && Instant::now() < deadline {
            got.extend(c.take());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got, vec![Arrival::Message("api".into(), "{\"id\":1}".into()), Arrival::Message("api".into(), "{\"id\":2}".into())]);
        assert!(c.fetch("http://other", "api", "x").is_err(), "only the transports it resolved");

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let url = format!("http://127.0.0.1:{port}/x");
        let (c, _) = Channels::resolve(&PageChannels::default(), Some(&format!("fetch:{url}")), None);
        c.fetch(&url, "api", "{}").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut got = Vec::new();
        while got.is_empty() && Instant::now() < deadline {
            got.extend(c.take());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(got.as_slice(), [Arrival::Error(e)] if e.contains("failed")), "{got:?}");
    }

    #[test]
    fn the_page_names_the_token_s_header_and_the_host_gives_the_token() {
        let doc = r#"{"t":"script","a":{"type":"application/froglet","src":"t.fletx","data-fetch-token":"X-Pond-Token"}}"#;
        assert_eq!(page_channels(doc).token_header.as_deref(), Some("X-Pond-Token"));
        for bad in ["", "1X", "X Pond", "X-Pond-Token: x", "X\\r\\nEvil: 1", "X_Pond", "\u{e9}"] {
            let doc = doc.replace("X-Pond-Token", bad);
            assert_eq!(page_channels(&doc).token_header, None, "{bad:?} taken as a header's name");
        }
        assert!(header_name(&"a".repeat(64)) && !header_name(&"a".repeat(65)));
        assert!(header_value("3q2-7wAAAAAAAAAAAAAAAA") && header_value(&"t".repeat(512)));
        for bad in ["", "a b", "a\r\nX: 1", "a\tb", "\u{e9}", &"t".repeat(513)] {
            assert!(!header_value(bad), "{bad:?} taken as a header's value");
        }

        let page = PageChannels { token_header: Some("X-Pond-Token".into()), ..PageChannels::default() };
        let channel = "fetch:http://127.0.0.1:1/api/message";
        let (_, notes) = Channels::resolve(&page, Some(channel), Some("3q2-7wAAAAAAAAAAAAAAAA"));
        assert!(notes.is_empty(), "{notes:?}");
        let (_, notes) = Channels::resolve(&page, Some(channel), None);
        assert!(notes.iter().any(|n| n.contains("FROGLIGHT_FETCH_TOKEN")), "a token asked for and none given: {notes:?}");
        let (_, notes) = Channels::resolve(&page, Some(channel), Some("a\r\nX-Evil: 1"));
        assert!(notes.iter().any(|n| n.contains("not sent")), "{notes:?}");
        let (_, notes) = Channels::resolve(&PageChannels::default(), Some(channel), Some("secret"));
        assert!(notes.is_empty(), "a token the page does not ask for is simply not sent: {notes:?}");
    }

    /// What one request through a resolved transport looked like on the wire.
    fn request_through(page: &PageChannels, token: Option<&str>) -> String {
        let (port, server) = serve_once(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]".to_vec());
        let url = format!("http://127.0.0.1:{port}/api/message");
        let (c, _) = Channels::resolve(page, Some(&format!("fetch:{url}")), token);
        c.fetch(&url, "api", "{}").unwrap();
        server.join().unwrap()
    }

    #[test]
    fn the_token_goes_in_its_header_on_every_request() {
        let page = PageChannels { token_header: Some("X-Pond-Token".into()), ..PageChannels::default() };
        let request = request_through(&page, Some("3q2-7wAAAAAAAAAAAAAAAA"));
        assert!(request.contains("\r\nX-Pond-Token: 3q2-7wAAAAAAAAAAAAAAAA\r\n"), "{request}");
        assert!(request.ends_with("\r\n\r\n{\"channel\":\"api\",\"payload\":\"{}\"}"), "{request}");
        let none = PageChannels::default();
        for (page, token) in [(&page, None), (&page, Some("a\r\nX-Evil: 1")), (&none, Some("secret"))] {
            let request = request_through(page, token);
            assert!(!request.contains("X-Pond-Token") && !request.contains("secret") && !request.contains("X-Evil"), "{request}");
        }
        let f = Fetcher::with_header(at(1), Some(("Bad Name".into(), "v".into())));
        assert!(f.header.is_none(), "a header the checks refuse is dropped");
    }

    #[test]
    fn a_full_queue_refuses_a_send() {
        // (Nobody accepts on this listener: the threads wait on their connections while the queue fills.)
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let f = Fetcher::new(at(port));
        let mut refused = 0;
        for _ in 0..MAX_QUEUED + WORKERS + 8 {
            if f.send("api", "{}").is_err() {
                refused += 1;
            }
        }
        assert!(refused >= 1 && refused <= WORKERS + 8, "{refused} refused");
        assert!(*f.threads.lock().unwrap() <= WORKERS);
        drop(listener);
    }
}
