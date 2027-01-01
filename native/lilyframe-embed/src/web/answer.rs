//! What a view has of the web: its cookies and its storage, in memory, the requests of its pages, and their answers.
//!
//! A page host may be the site's by now: nothing it says of itself counts. Who asks is `who`'s answer, from the library's own
//! record of the document of this link and of the frames it was given; `fetch` says what they may ask and read.
//!
//! One lock, `Web::state`, never held while the network, a file, a page host (`Sends`) or the view (`Wake`) is called.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant, SystemTime};

use lilyframe_host::files::{base64_decode, base64_encode};
use lilyframe_host::json::{self, Json, quote};

use super::cookies::Jar;
use super::files::{Files, extension, kind_of};
use super::is_address;
use super::meet::{Answers, Document, Place, Sends, Wake};
use super::net::cors::{Passed, preflight_needs};
use super::net::{self, Room, Url};
use crate::said::Line;

#[path = "answer/csp.rs"]
mod csp;
#[path = "answer/fetch.rs"]
mod fetch;
#[path = "answer/orb.rs"]
mod orb;
mod served;
#[cfg(test)]
#[path = "answer/tests.rs"]
mod tests;
#[path = "answer/text.rs"]
mod text;

use csp::Policies;
use fetch::{Answer, Asker, Credentials, Destination, Mode, Policy, Redirect, Request};
use text::Shown;

use crate::page::MEND_JS;

/// What runs in every page before its own scripts, but for its address.
static WEB_JS: LazyLock<[String; 2]> = LazyLock::new(|| {
    let whole = include_str!("../js/web.js").replacen("__MESSAGES__", include_str!("../js/messages.js"), 1);
    ["false", "true"].map(|bound| whole.replacen("__BOUND__", bound, 1))
});
/// The engine's own for a page (07-window.js): the two must agree, for sites compare them.
const USER_AGENT: &str =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) LilyFrame/1.0 Safari/537.36";

const MOST_WORKERS: usize = 32;
const MOST_AT_A_HOST: usize = 6;
const MOST_WAITING: usize = 4096;
const MOST_BYTES_WAITING: usize = 128 << 20;
/// Of the requests at their servers, what they send included: one that would be over waits for another to end.
const MOST_BYTES_ASKED: usize = if cfg!(test) { 48 << 20 } else { 128 << 20 };
const LARGE: usize = 1 << 20;
const IDLE: Duration = Duration::from_secs(5);
const STACK: usize = 512 << 10;

const MOST_FRAMES: usize = 256;
const DEEPEST_FRAME: usize = 8;
const MOST_HEADERS: usize = 256 << 10;
const MOST_STORED_BY_AN_ORIGIN: usize = 5 << 20;
const MOST_STORED: usize = 64 << 20;
/// What a stored entry costs besides its text.
const AN_ENTRY: usize = 32;
const LINES_A_SECOND: u32 = 200;
const LINES_WAITING: usize = 1000;
const LONGEST_LINE: usize = 16 << 10;
const LONGEST_COPY: usize = 1 << 20;
/// What a page says to the application and is not taken yet: as much as a page of the application's own says in one turn.
const MOST_WORDS: usize = 1024;
const MOST_WORD_BYTES: usize = 8 << 20;
const DEEPEST_JSON: u32 = 64;
/// Values in one message: an object of JSON takes many times its text in memory.
const MOST_VALUES: usize = 8192;

/// Makes the folder of a document. Any thread.
pub type Places = Box<dyn Fn() -> Result<Place, String> + Send + Sync>;

/// Whether the application gives an origin something now (`allow::Allowed`). Any thread, under no lock of the web's.
pub type Allows = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// A document asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Visit {
    pub address: String,
    /// The number of the document that sends the view there; None: the application does.
    pub from: Option<u64>,
    /// A form that is posted: its Content-Type and its body.
    pub form: Option<(String, Vec<u8>)>,
}

/// What the web, or a page of it, says to the view, with the number of the document it is about.
pub enum Heard {
    /// The answer to `go`: it is to be shown.
    Document(Document),
    /// The answer to `go`: nothing is to be shown, and why.
    Failed(u64, String),
    /// The answer to `go`: no page, a file. The document there stays.
    File(u64, String),
    /// The document wants the view to go somewhere (`Web::replaces`).
    Goes(u64, Visit),
    /// It wants to go so many steps back (below 0) or forward.
    Steps(u64, i32),
    /// It has another address, in the same origin.
    Address(u64, String),
    Copied(u64, String),
    /// 0 log, 1 warning, 2 error.
    Console(u64, u8, String),
}

/// What a page says to the application, in its order.
#[derive(Debug, PartialEq)]
pub enum Word {
    /// A line of `messages.js`, its number, and how many bytes it had.
    Said { number: i64, bytes: usize, line: Line },
    /// It took so many of the application's own words.
    Took(usize),
}

pub struct Web {
    places: Places,
    /// None: no page is given anything.
    pub allows: OnceLock<Allows>,
    wake: Wake,
    state: Mutex<State>,
    work: Condvar,
    room: Arc<Room>,
    user_agent: &'static str,
    /// Accept-Language.
    languages: String,
}

#[derive(Default)]
struct State {
    jar: Jar,
    passed: Passed,
    stored: Stored,
    /// The documents whose link may still speak.
    records: HashMap<u64, Record>,
    /// The document asked for, until it has come.
    going: Option<Arc<AtomicBool>>,
    waiting: VecDeque<Job>,
    bytes_waiting: usize,
    bytes_asked: usize,
    /// By host, how many requests are at it.
    hosts: HashMap<String, usize>,
    workers: usize,
    working: usize,
    heard: Vec<Heard>,
    lines_heard: usize,
    ended: bool,
}

struct Job {
    host: String,
    size: usize,
    /// A document's own request: before all others, and not one of a host's six.
    first: bool,
    given_up: Arc<AtomicBool>,
    run: Run,
}

type Run = Box<dyn FnOnce(&Arc<Web>) + Send>;

/// The library's own word on a document it gave to a page host.
struct Record {
    /// Its address now (a script may change it within its origin), and what follows it from `#` on.
    url: Url,
    origin: String,
    policy: Policy,
    policies: Arc<Policies>,
    home: Option<Url>,
    /// Its server says it has no origin of its own.
    sandboxed: bool,
    files: Arc<Files>,
    frames: HashMap<u64, Frame>,
    /// The frames asked for whose document has not come.
    coming: HashSet<u64>,
    last_frame: u64,
    /// `web.js` took the engine's object before any script of the page: nothing is heard before it says so.
    ready: bool,
    /// What it wanted last was to be replaced, or loaded again.
    replaces: bool,
    asked: HashMap<u64, Arc<AtomicBool>>,
    lines: Lines,
    words: Words,
    /// The picture this document is made around, which has come already.
    picture: Option<(String, PathBuf)>,
    told_full: bool,
}

struct Frame {
    url: Url,
    policy: Policy,
    policies: Arc<Policies>,
    /// The frame it is in; 0: the page.
    parent: u64,
    /// No origin: a sandbox's, or its server says so.
    opaque: bool,
    /// Somewhere around it is a page without an origin, which has no number.
    apart: bool,
}

struct Lines {
    since: Instant,
    told: u32,
    lost: u32,
}

/// What the page said to the application, until the view takes it.
#[derive(Default)]
struct Words {
    waiting: VecDeque<Word>,
    said: usize,
    bytes: usize,
    /// How many of the application's it took since the last look, whatever line of its waits before that.
    took: usize,
    /// Some were too many: it was told.
    lost: bool,
}

impl Words {
    /// False: there was no room.
    fn put(&mut self, word: Word) -> bool {
        match (word, self.waiting.back_mut()) {
            // (So there is one at most for each line, and none is ever lost.)
            (Word::Took(count), last) => {
                self.took = self.took.saturating_add(count);
                match last {
                    Some(Word::Took(last)) => *last = last.saturating_add(count),
                    _ => self.waiting.push_back(Word::Took(count)),
                }
            }
            (Word::Said { number, bytes, line }, _) => {
                if !self.has_room(bytes) {
                    return false;
                }
                (self.said, self.bytes) = (self.said + 1, self.bytes + bytes);
                self.waiting.push_back(Word::Said { number, bytes, line });
            }
        }
        true
    }

    fn has_room(&self, bytes: usize) -> bool {
        self.said < MOST_WORDS && self.bytes + bytes <= MOST_WORD_BYTES
    }

    fn take(&mut self) -> Option<Word> {
        let word = self.waiting.pop_front()?;
        if let Word::Said { bytes, .. } = word {
            (self.said, self.bytes) = (self.said - 1, self.bytes - bytes);
        }
        Some(word)
    }
}

/// Local and session storage, by origin.
#[derive(Default)]
struct Stored {
    by_origin: HashMap<String, Origin>,
    bytes: usize,
}

#[derive(Default)]
struct Origin {
    kinds: [BTreeMap<String, String>; 2],
    bytes: usize,
}

impl Stored {
    fn entry(key: &str, value: &str) -> usize {
        key.len() + value.len() + AN_ENTRY
    }

    /// Whether there was room.
    fn set(&mut self, origin: &str, kind: usize, key: &str, value: &str) -> bool {
        let there = self.by_origin.get(origin);
        let old = there.and_then(|o| o.kinds[kind].get(key)).map_or(0, |old| Stored::entry(key, old));
        let new = Stored::entry(key, value);
        let of_origin = there.map_or(0, |o| o.bytes) - old + new;
        let of_all = self.bytes - old + new;
        if new > old && (of_origin > MOST_STORED_BY_AN_ORIGIN || of_all > MOST_STORED) {
            return false;
        }
        let origin = self.by_origin.entry(origin.to_owned()).or_default();
        origin.kinds[kind].insert(key.to_owned(), value.to_owned());
        (origin.bytes, self.bytes) = (of_origin, of_all);
        true
    }

    /// One key, or all of them.
    fn remove(&mut self, origin: &str, kind: usize, key: Option<&str>) {
        let Some(there) = self.by_origin.get_mut(origin) else { return };
        let gone: usize = match key {
            Some(key) => there.kinds[kind].remove_entry(key).map_or(0, |(k, v)| Stored::entry(&k, &v)),
            None => std::mem::take(&mut there.kinds[kind]).iter().map(|(k, v)| Stored::entry(k, v)).sum(),
        };
        there.bytes -= gone;
        self.bytes -= gone;
        if there.bytes == 0 {
            self.by_origin.remove(origin);
        }
    }

    fn all(&self, origin: &str, kind: usize) -> BTreeMap<String, String> {
        self.by_origin.get(origin).map(|o| o.kinds[kind].clone()).unwrap_or_default()
    }
}

/// Who asks.
enum Who<'a> {
    Page,
    Frame(&'a Frame),
    /// Nobody known, or one without an origin (the frame it is, or is in, when that is known): `null`, no cookies, no storage.
    Nobody(Option<&'a Frame>),
}

/// By the library's record. A message may make its sender less than that, never more.
fn who<'a>(record: &'a Record, message: &Json) -> Who<'a> {
    let who = match message.get("frame") {
        None => record.who(0),
        Some(number) => {
            let number = number.int().and_then(|n| u64::try_from(n).ok()).filter(|n| *n > 0);
            number.map_or(Who::Nobody(None), |n| record.who(n))
        }
    };
    match who {
        _ if message.get("opaque").is_none_or(|said| *said == Json::Bool(false)) => who,
        Who::Frame(frame) => Who::Nobody(Some(frame)),
        Who::Page => Who::Nobody(None),
        nobody => nobody,
    }
}

impl Record {
    fn who(&self, frame: u64) -> Who<'_> {
        match self.frames.get(&frame) {
            None if frame == 0 && !self.sandboxed => Who::Page,
            Some(frame) if !self.sandboxed && !frame.opaque => Who::Frame(frame),
            frame => Who::Nobody(frame),
        }
    }

    /// The frames from the page's own down to this one.
    fn down_to<'a>(&'a self, mut frame: &'a Frame) -> Vec<&'a Frame> {
        let mut out = vec![frame];
        // (A parent's number is always the smaller one, so this ends.)
        while let Some(parent) = self.frames.get(&frame.parent) {
            out.push(parent);
            frame = parent;
        }
        out.reverse();
        out
    }

    fn asker(&self, who: &Who) -> Asker {
        let mut asker = Asker {
            origin: self.origin.clone(),
            address: Some(self.url.clone()),
            policy: self.policy,
            policies: self.policies.clone(),
            chain: vec![self.url.clone()],
            apart: false,
            secure: self.url.secure(),
            home: self.home.clone(),
        };
        if let Who::Frame(frame) | Who::Nobody(Some(frame)) = who {
            let round = self.down_to(frame);
            asker.chain.extend(round.iter().map(|f| f.url.clone()));
            asker.secure |= round.iter().any(|f| f.url.secure());
            asker.apart = round.iter().any(|f| f.opaque || f.apart);
            (asker.address, asker.policy, asker.policies) = (Some(frame.url.clone()), frame.policy, frame.policies.clone());
            asker.origin = frame.url.origin();
            // (It was let in from this machine only by a page of this machine: its own origin is its home.)
            let near = |home: &Url| home.origin() == asker.origin || (net::is_loopback(home) && net::is_loopback(&frame.url));
            asker.home = asker.home.as_ref().filter(|home| near(home)).map(|_| frame.url.clone());
        }
        if let Who::Nobody(frame) = who {
            (asker.origin, asker.address, asker.apart) = ("null".to_owned(), None, true);
            if frame.is_none() {
                // (It may be in any of them.)
                (asker.home, asker.secure) = (None, asker.secure || self.frames.values().any(|f| f.url.secure()));
            }
        }
        asker
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What an address may not hold as it is, as browsers write it.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b <= b' ' || b >= 0x7F || matches!(b, b'"' | b'<' | b'>') {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(char::from(b));
        }
    }
    out
}

/// What follows an address's `#`, with it; nothing for nothing.
fn fragment(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!("#{}", encoded(text)) }
}

/// An address of the web, and its fragment.
fn address(text: &str) -> Result<(Url, String), String> {
    let text = text.trim_matches(|c: char| c <= ' ');
    if text.len() > net::LONGEST_ADDRESS {
        return Err(format!("an address over {} KB", net::LONGEST_ADDRESS >> 10));
    }
    if !is_address(text) {
        return Err("not an address of the web".into());
    }
    let (text, part) = text.split_once('#').unwrap_or((text, ""));
    // (The host is left as it is, for the parser to refuse: a name is not to be guessed at.)
    let host = text.find("://").map_or(0, |i| i + 3);
    let path = text[host..].find(['/', '?']).map_or(text.len(), |i| host + i);
    let url =
        Url::parse(&format!("{}{}", &text[..path], encoded(&text[path..]))).map_err(|why| format!("not an address: {why}"))?;
    Ok((url, fragment(part)))
}

fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// A message read, or None: no JSON, too deep, or too many values for its size.
fn read(text: &str) -> Option<Json> {
    let (mut values, mut quoted, mut escaped) = (0, false, false);
    for b in text.bytes() {
        match b {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b',' | b'[' | b'{' if !quoted => values += 1,
            _ => {}
        }
    }
    if values > MOST_VALUES { None } else { json::parse_limited(text, DEEPEST_JSON) }
}

/// Headers a page may not write (Fetch's forbidden ones), and User-Agent, which is the view's.
fn is_ours(name: &str) -> bool {
    const OURS: [&str; 23] = [
        "accept-charset",
        "accept-encoding",
        "access-control-request-headers",
        "access-control-request-method",
        "connection",
        "content-length",
        "cookie",
        "cookie2",
        "date",
        "dnt",
        "expect",
        "host",
        "keep-alive",
        "origin",
        "referer",
        "set-cookie",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
        "user-agent",
        "via",
        "access-control-request-private-network",
    ];
    OURS.contains(&name) || name.starts_with("sec-") || name.starts_with("proxy-")
}

fn is_token(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

impl Web {
    pub fn new(places: Places, wake: Wake) -> Arc<Web> {
        let locale = lilyframe_host::language::system();
        let languages = match locale.split_once('-') {
            Some((language, _)) => format!("{locale},{language};q=0.9"),
            None => locale.to_owned(),
        };
        let (state, work, room) = (Mutex::default(), Condvar::new(), Arc::default());
        Arc::new(Web { places, allows: OnceLock::new(), wake, state, work, room, user_agent: USER_AGENT, languages })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks for a document, on a thread of its own. The one asked before, if it has not come, is given up without a word.
    pub fn go(self: &Arc<Web>, number: u64, visit: Visit) {
        self.visit(number, visit, false);
    }

    /// The same, where nothing of this machine nor of the local network is reached.
    pub fn go_away(self: &Arc<Web>, number: u64, visit: Visit) {
        self.visit(number, visit, true);
    }

    /// The same, for a document the view showed before: the application asks for it, by its address alone. `home`: as it was
    /// (`steps::Step`); else nothing of this machine nor of the local network is reached by it, whatever its name says now.
    pub fn again(self: &Arc<Web>, number: u64, address: String, home: bool) {
        self.visit(number, Visit { address, from: None, form: None }, !home);
    }

    /// The document asked for is given up without a word.
    pub fn stop(&self) {
        let gone = {
            let mut state = self.state();
            if let Some(going) = state.going.take() {
                going.store(true, Ordering::Relaxed);
            }
            state.take_given_up()
        };
        drop(gone);
    }

    fn visit(self: &Arc<Web>, number: u64, visit: Visit, away: bool) {
        let given_up = Arc::new(AtomicBool::new(false));
        let (asker, gone) = {
            let mut state = self.state();
            if state.ended {
                return;
            }
            if let Some(before) = state.going.replace(given_up.clone()) {
                before.store(true, Ordering::Relaxed);
            }
            let asker = visit.from.map(|from| match state.records.get(&from) {
                Some(record) => record.asker(&record.who(0)),
                None => nobody(),
            });
            (asker, state.take_given_up())
        };
        drop(gone);
        let mut going = Going { web: Arc::downgrade(self), number, given_up: given_up.clone(), said: false };
        let size = visit.address.len() + visit.form.as_ref().map_or(0, |(_, body)| body.len());
        let run = Box::new(move |web: &Arc<Web>| match visit_to(web, number, visit, asker, away, &going.given_up) {
            Ok(heard) => going.told(heard),
            Err(why) => going.told(Some(Heard::Failed(number, why))),
        });
        self.push(Job { host: String::new(), size, first: true, given_up, run });
    }

    pub fn heard(&self) -> Vec<Heard> {
        let mut state = self.state();
        state.lines_heard = 0;
        std::mem::take(&mut state.heard)
    }

    /// The next thing the document `number` says to the application.
    pub fn word(&self, number: u64) -> Option<Word> {
        self.state().records.get_mut(&number)?.words.take()
    }

    /// How many words of the application's the document `number` took since the last look.
    pub fn takes(&self, number: u64) -> usize {
        self.state().records.get_mut(&number).map_or(0, |r| std::mem::take(&mut r.words.took))
    }

    /// Whether the page of the document `number` takes what the application says.
    pub fn is_ready(&self, number: u64) -> bool {
        self.state().records.get(&number).is_some_and(|r| r.ready)
    }

    /// Whether the document is not to be gone back to from where it goes (`Heard::Goes`).
    pub fn replaces(&self, number: u64) -> bool {
        self.state().records.get(&number).is_some_and(|r| r.replaces)
    }

    pub fn has_words(&self, number: u64) -> bool {
        self.state().records.get(&number).is_some_and(|r| !r.words.waiting.is_empty())
    }

    /// Whether an address the document `number` opens may be told to the application.
    pub fn may_open(&self, number: u64, address: &str) -> bool {
        let Some(address) = lilyframe_host::external::allowed(address) else { return false };
        if !is_address(address) {
            return true;
        }
        let Ok(url) = Url::parse(address) else { return false };
        // (A page the application opened on this machine may open another of its own origin.)
        let own = self.state().records.get(&number).and_then(|r| r.home.as_ref().map(Url::origin));
        !net::is_near(&url) || own == Some(url.origin())
    }

    /// Everything under way is given up. Waits for nothing.
    pub fn end(&self) {
        let gone = {
            let mut state = self.state();
            state.ended = true;
            state.going.take().inspect(|going| going.store(true, Ordering::Relaxed));
            let records = std::mem::take(&mut state.records);
            records.values().for_each(Record::give_up);
            state.bytes_waiting = 0;
            (records, std::mem::take(&mut state.waiting), std::mem::take(&mut state.heard))
        };
        self.work.notify_all();
        drop(gone);
    }

    // ---- The workers. ----

    fn push(self: &Arc<Web>, job: Job) {
        let mut state = self.state();
        if state.ended {
            drop(state);
            return;
        }
        let free = job.first || state.hosts.get(&job.host).is_none_or(|n| *n < MOST_AT_A_HOST);
        let most = MOST_WORKERS + usize::from(job.first);
        state.bytes_waiting += job.size;
        if job.first {
            state.waiting.push_front(job)
        } else {
            state.waiting.push_back(job)
        }
        let mut unmade = None;
        if free && state.workers - state.working < state.waiting.len() && state.workers < most {
            let web = self.clone();
            let made = std::thread::Builder::new().name("lfe-web".into()).stack_size(STACK).spawn(move || web.worker());
            match made {
                Ok(_) => state.workers += 1,
                // (No thread to be had and none there: nobody would ever take it.)
                Err(_) if state.workers == 0 => {
                    state.bytes_waiting = 0;
                    unmade = Some(std::mem::take(&mut state.waiting));
                }
                Err(_) => {}
            }
        }
        drop(state);
        drop(unmade);
        self.work.notify_one();
    }

    fn worker(self: Arc<Web>) {
        net::hurry();
        let mut state = self.state();
        loop {
            if let Some(job) = state.next() {
                state.working += 1;
                state.bytes_asked += job.size;
                *state.hosts.entry(job.host.clone()).or_default() += 1;
                drop(state);
                let Job { host, size, given_up, run, .. } = job;
                // (What was to be answered is refused when its guard goes: here, without the lock.)
                if given_up.load(Ordering::Relaxed) {
                    drop(run);
                } else {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&self)));
                }
                state = self.state();
                state.working -= 1;
                state.bytes_asked -= size;
                if size > LARGE && !state.waiting.is_empty() {
                    // (More than the one this thread takes may have room now.)
                    self.work.notify_all();
                }
                if let Some(at) = state.hosts.get_mut(&host) {
                    *at -= 1;
                    if *at == 0 {
                        state.hosts.remove(&host);
                    }
                }
                continue;
            }
            if state.ended {
                break;
            }
            let (after, waited) = self.work.wait_timeout(state, IDLE).unwrap_or_else(PoisonError::into_inner);
            state = after;
            if waited.timed_out() && state.waiting.is_empty() {
                break;
            }
        }
        state.workers -= 1;
    }

    fn tell(&self, what: Heard) {
        let first = {
            let mut state = self.state();
            if state.ended {
                drop(state);
                drop(what);
                return;
            }
            let first = state.heard.is_empty();
            // (Of an address, a way and a copy, the last one counts: a page that says a thousand is heard once.)
            match &what {
                Heard::Address(n, _) => state.heard.retain(|h| !matches!(h, Heard::Address(of, _) if of == n)),
                Heard::Goes(n, _) | Heard::Steps(n, _) => {
                    state.heard.retain(|h| !matches!(h, Heard::Goes(of, _) | Heard::Steps(of, _) if of == n))
                }
                Heard::Copied(n, _) => state.heard.retain(|h| !matches!(h, Heard::Copied(of, _) if of == n)),
                Heard::Console(..) => state.lines_heard += 1,
                _ => {}
            }
            state.heard.push(what);
            first
        };
        if first {
            (self.wake)();
        }
    }

    /// The page speaks to the application.
    fn said(&self, number: u64, word: Word) {
        let (first, lost) = {
            let mut state = self.state();
            let Some(record) = state.records.get_mut(&number) else { return };
            // (What it took makes room for what waits for it, also where its lines are not heard until then.)
            let first = record.words.waiting.is_empty() || matches!(word, Word::Took(_));
            let lost = !record.words.put(word) && !std::mem::replace(&mut record.words.lost, true);
            (first, lost)
        };
        if first {
            (self.wake)();
        }
        if lost {
            let said = "the page says more to the application than it takes: what is over 1024 messages or 8 MB at once is lost";
            self.line(number, 1, said);
        }
    }

    /// A line of a page's console, or about it. So many a second are told; then how many were not.
    pub fn line(&self, number: u64, level: u8, text: &str) {
        let more = {
            let mut state = self.state();
            let full = state.lines_heard >= LINES_WAITING;
            let Some(record) = state.records.get_mut(&number) else { return };
            let lines = &mut record.lines;
            let mut more = None;
            if lines.since.elapsed() >= Duration::from_secs(1) {
                more = Some(lines.lost).filter(|n| *n > 0 && !full);
                (lines.since, lines.told, lines.lost) = (Instant::now(), 0, if full { lines.lost } else { 0 });
            }
            if lines.told >= LINES_A_SECOND || full {
                lines.lost = lines.lost.saturating_add(1);
                return;
            }
            lines.told += 1;
            more
        };
        if let Some(more) = more {
            self.tell(Heard::Console(number, 1, format!("{more} more lines of the page's console came too fast to be told")));
        }
        self.tell(Heard::Console(number, level.min(2), cut(text, LONGEST_LINE).to_owned()));
    }

    // ---- What a page host asks. ----

    /// Takes a request in: who asks, and the answer that is due. None when nobody waits for it any more.
    fn take(
        self: &Arc<Web>,
        number: u64,
        to: &Arc<dyn Sends>,
        id: u64,
        message: &Json,
        refusal: &'static str,
    ) -> Option<(Due, Asker)> {
        let given_up = Arc::new(AtomicBool::new(false));
        let mut state = self.state();
        let record = state.records.get_mut(&number)?;
        let asker = record.asker(&who(record, message));
        if let Some(before) = record.asked.insert(id, given_up.clone()) {
            before.store(true, Ordering::Relaxed);
        }
        Some((Due { web: Arc::downgrade(self), number, id, frame: 0, to: to.clone(), given_up, refusal, sent: false }, asker))
    }

    /// Puts a request on its way, or ends a page host that has too many.
    fn later(self: &Arc<Web>, due: Due, host: String, size: usize, run: impl FnOnce(&Arc<Web>, Due) + Send + 'static) {
        let full = {
            let state = self.state();
            state.waiting.len() >= MOST_WAITING || state.bytes_waiting.saturating_add(size) > MOST_BYTES_WAITING
        };
        if full {
            due.to.end("the page has more requests waiting than any page needs");
            return;
        }
        let given_up = due.given_up.clone();
        self.push(Job { host, size, first: false, given_up, run: Box::new(move |web| run(web, due)) });
    }

    /// The address a message names, froglight's own names in it read back.
    fn address_in(&self, number: u64, message: &Json) -> Result<(Url, String), String> {
        let said = message.get("url").and_then(Json::str).ok_or("no address")?;
        let files = self.state().records.get(&number).map(|r| r.files.clone()).ok_or("no document")?;
        address(&files.real(said))
    }

    /// A file the page names: its script, sheet, picture, font.
    fn asked_file(self: &Arc<Web>, number: u64, to: &Arc<dyn Sends>, id: u64, message: &Json, size: usize) {
        let Some((due, asker)) = self.take(number, to, id, message, NOT_FOUND) else { return };
        let (url, fragment) = match self.address_in(number, message) {
            Ok(address) => address,
            Err(why) => return self.line(number, 2, &why),
        };
        let kept = self.state().records.get(&number).and_then(|r| {
            r.picture.as_ref().filter(|(at, _)| *at == url.href() && asker.origin == r.origin).map(|(_, file)| file.clone())
        });
        if let Some(file) = kept {
            return due.answer(&file_answer(&file));
        }
        let module = message.get("module").and_then(Json::str);
        // (What it is for, by what asks: a script at `/collect.png` is one, and an address with no ending too.)
        let used = message.get("for").and_then(Json::str);
        let destination = match extension(&url).as_str() {
            _ if module.is_some() => Destination::Script,
            _ if message.get("image").is_some() => Destination::Image,
            _ if matches!(used, Some("script" | "imported")) => Destination::Script,
            _ if used == Some("worker") => Destination::Worker,
            _ if used == Some("style") => Destination::Style,
            _ if used == Some("font") => Destination::Font,
            _ if matches!(used, Some("video" | "audio")) => Destination::Media,
            "js" | "mjs" | "cjs" => Destination::Script,
            "css" => Destination::Style,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" | "bmp" | "avif" => Destination::Image,
            "woff" | "woff2" | "ttf" | "otf" => Destination::Font,
            "mp4" | "webm" | "mp3" | "ogg" | "wav" | "m4a" => Destination::Media,
            _ => Destination::Unsaid,
        };
        let (mode, credentials) = match (module, destination) {
            (Some("include"), _) => (Mode::Cors, Credentials::Include),
            (Some(_), _) | (None, Destination::Font) => (Mode::Cors, Credentials::SameOrigin),
            _ => (Mode::NoCors, Credentials::Include),
        };
        let host = url.host.text();
        let request = Request { fragment, mode, credentials, destination, asker: Some(asker), ..Request::get(url) };
        let (module, imported) = (module.is_some(), used == Some("imported"));
        self.later(due, host, size, move |web, due| match web.write(number, request, (module, imported), &due.given_up) {
            Ok(file) => due.answer(&file_answer(&file)),
            Err(why) => due.refuse(&why),
        });
    }

    /// `module`, `imported`: what more a script is asked as (`served.rs`).
    fn write(&self, number: u64, request: Request, (module, imported): (bool, bool), given_up: &AtomicBool) -> Result<PathBuf, String> {
        let (mode, destination) = (request.mode, request.destination);
        let answer = fetch::fetch(self, request, given_up)?;
        if !(200..300).contains(&answer.head.status) {
            return Err(format!("{}: {} {}", answer.url.href(), answer.head.status, answer.head.status_text));
        }
        if mode == Mode::NoCors && answer.crossed && !fetch::may_be_held(&answer, destination) {
            return Err(format!("{}: another site's document or data, not what the page asked for", answer.url.href()));
        }
        let empty = match served::served(destination, imported, module, answer.crossed, &answer.url, &answer.head) {
            served::Served::AsAsked => false,
            served::Served::Refused(why) => return Err(why),
            served::Served::Empty(why) => {
                self.line(number, 1, &why);
                true
            }
        };
        let (kind, charset) = text::kind(&answer.head);
        let ending = kind_of(&kind, &answer.url);
        let worded = matches!(&*ending, "css" | "js" | "mjs");
        let bytes = match worded {
            _ if empty => Default::default(),
            true => text::in_utf8(&answer.body, charset.as_deref(), false),
            false => (&*answer.body).into(),
        };
        let files = self.state().records.get(&number).map(|r| r.files.clone()).ok_or(net::GIVEN_UP)?;
        files.other(&answer.url, &ending, &bytes)
    }

    /// A script's own request, or a picture's whose script must not read it.
    fn asked_fetch(self: &Arc<Web>, number: u64, to: &Arc<dyn Sends>, id: u64, message: &Json, size: usize) {
        let empty = Json::Null;
        let asked = message.get("request").unwrap_or(&empty);
        let destination = match asked.get("destination").and_then(Json::str) {
            Some("image") => Destination::Image,
            Some("video" | "audio") => Destination::Media,
            _ => Destination::Empty,
        };
        // (A picture that is refused must be told apart from a host that asks nothing of the web.)
        let refusal =
            if destination == Destination::Empty { "null" } else { r#"{"status":0,"statusText":"","headers":{},"failed":true}"# };
        let Some((due, asker)) = self.take(number, to, id, message, refusal) else { return };
        let raw = message.get("raw").and_then(Json::boolean) == Some(true);
        let request = self.address_in(number, asked).and_then(|at| script_request(asked, at, destination, asker));
        let request = match request {
            Ok(request) => request,
            Err(why) => return self.line(number, 2, &why),
        };
        let host = request.url.host.text();
        self.later(due, host, size, move |web, due| {
            let (asked, mode, credentials) = (request.url.href(), request.mode, request.credentials);
            match fetch::fetch(web, request, &due.given_up) {
                Ok(answer) => due.fetched(&answer, &asked, mode, credentials, destination, raw),
                Err(why) => due.refuse(&why),
            }
        });
    }

    fn asked_frame(self: &Arc<Web>, number: u64, to: &Arc<dyn Sends>, id: u64, message: &Json, size: usize) {
        let Some((mut due, _)) = self.take(number, to, id, message, NOT_FOUND) else { return };
        let (url, fragment) = match self.address_in(number, message) {
            Ok(address) => address,
            Err(why) => {
                due.refusal = r#"{"error":"not an address of the web"}"#;
                return self.line(number, 2, &why);
            }
        };
        let parent = message.get("parent").map_or(Some(0), |n| n.int().and_then(|n| u64::try_from(n).ok()));
        let said = |name| message.get(name).is_some_and(|said| *said != Json::Bool(false));
        let (mut opaque, apart) = (said("opaque"), said("apart"));
        let asker = {
            let mut state = self.state();
            let Some((record, parent)) = state.records.get_mut(&number).zip(parent) else { return };
            let around = record.frames.get(&parent);
            if parent != 0 && around.is_none() {
                return;
            }
            let deep = around.map_or(0, |frame| record.down_to(frame).len());
            if record.frames.len() + record.coming.len() >= MOST_FRAMES || deep >= DEEPEST_FRAME {
                drop(state);
                return self.line(number, 1, "a frame more than a page may have, or one too deep in others");
            }
            // (What is in a sandbox has its walls too.)
            opaque |= matches!(record.who(parent), Who::Nobody(_));
            let mut asker = record.asker(&if apart { Who::Nobody(None) } else { record.who(parent) });
            asker.policy = message.get("policy").and_then(Json::str).and_then(Policy::read).unwrap_or(asker.policy);
            record.last_frame += 1;
            due.frame = record.last_frame;
            record.coming.insert(due.frame);
            asker
        };
        let host = url.host.text();
        let (mode, credentials, destination) = (Mode::Navigate, Credentials::Include, Destination::Frame);
        let request = Request { fragment, mode, credentials, destination, asker: Some(asker), ..Request::get(url) };
        let parent = parent.unwrap_or(0);
        self.later(due, host, size, move |web, due| match web.frame(number, request, parent, (opaque, apart), &due) {
            Ok(answer) => due.answer(&answer),
            Err(why) => due.refuse(&why),
        });
    }

    fn frame(
        &self,
        number: u64,
        request: Request,
        parent: u64,
        (opaque, apart): (bool, bool),
        due: &Due,
    ) -> Result<String, String> {
        let by = request.asker.clone().unwrap_or_else(nobody);
        let answer = fetch::fetch(self, request, &due.given_up)?;
        if !fetch::may_be_framed(&answer, &by) {
            return Err(format!("{}: this page does not let itself be shown in this one", answer.url.origin()));
        }
        let page = match text::shown(&answer.url, &answer.head, &answer.body) {
            Shown::Page(page) => page,
            Shown::Picture(page) => page.into_bytes().into(),
            Shown::File | Shown::Nothing => return Err(format!("{}: nothing a frame can show", answer.url.href())),
        };
        let files = self.state().records.get(&number).map(|r| r.files.clone()).ok_or(net::GIVEN_UP)?;
        let written = files.document(&answer.url, &page)?;
        let (url, policy) = (answer.url.clone(), Policy::of(&answer.head));
        let policies = Arc::new(Policies::of(&answer.head, &answer.url));
        let opaque = opaque || fetch::sandboxed(&answer.head);
        {
            let mut state = self.state();
            let record = state.records.get_mut(&number).filter(|_| !due.given_up.load(Ordering::Relaxed)).ok_or(net::GIVEN_UP)?;
            if parent != 0 && !record.frames.contains_key(&parent) {
                return Err(net::GIVEN_UP.into());
            }
            record.coming.remove(&due.frame);
            record.frames.insert(due.frame, Frame { url, policy, policies, parent, opaque, apart });
        }
        let text = |path: &std::path::Path| quote(&path.to_string_lossy());
        Ok(format!(
            r#"{{"frame":{},"url":{},"file":{},"root":{root},"base":{},"files":{},"status":{},"referrer":{},"policies":{},"disk":{{"root":{root},"folder":{},"keeps":false}}}}"#,
            due.frame,
            quote(&format!("{}{}", answer.url.href(), answer.fragment)),
            text(&written.file),
            quote(&answer.url.origin()),
            text(&files.root(&answer.url)),
            answer.head.status,
            quote(&answer.referrer),
            quote(&csp::text(&answer.head)),
            text(&files.fonts()),
            root = text(&written.root),
        ))
    }

    fn cookie(&self, number: u64, message: &Json, set: bool) -> String {
        let mut state = self.state();
        let Some(record) = state.records.get(&number) else { return "null".into() };
        let who = who(record, message);
        let asker = record.asker(&who);
        let Some(at) = asker.address.clone().filter(|_| !matches!(who, Who::Nobody(_))) else {
            return if set { "0".into() } else { "\"\"".into() };
        };
        let near = asker.near(&at);
        if !set {
            return quote(&state.jar.header(&at, near, true, now()));
        }
        let line = message.get("cookie").and_then(Json::str).unwrap_or("");
        state.jar.set(&at, near, line, true, now());
        "1".into()
    }

    fn storage_get(&self, number: u64, message: &Json) -> String {
        let all = {
            let state = self.state();
            let origin = state.records.get(&number).map(|r| (who(r, message), r)).filter(|(who, _)| !matches!(who, Who::Nobody(_)));
            match (origin, storage_kind(message)) {
                (Some((who, record)), Some(kind)) => state.stored.all(&record.asker(&who).origin, kind),
                _ => return r#"{"error":"no storage"}"#.into(),
            }
        };
        // `{"items":[[k,v],...]}`, as froglight reads it: letter by letter. (Without the lock, which the application's thread
        // takes at each frame: 5 MB of it are written.)
        let items: Vec<_> = all.iter().map(|(k, v)| format!("[{},{}]", quote(k), quote(v))).collect();
        format!("{{\"items\":[{}]}}", items.join(","))
    }

    fn storage_set(&self, number: u64, message: &Json) {
        let Some((change, kind)) = message.get("change").and_then(|c| Some((c, storage_kind(c)?))) else { return };
        let full = {
            let mut state = self.state();
            let Some(record) = state.records.get(&number) else { return };
            let who = who(record, message);
            if matches!(who, Who::Nobody(_)) {
                return;
            }
            let origin = record.asker(&who).origin;
            let (key, value) = (change.get("key"), change.get("value"));
            match (key.and_then(Json::str), value.and_then(Json::str)) {
                (Some(key), Some(value)) => {
                    let full = !state.stored.set(&origin, kind, key, value);
                    let told = state.records.get_mut(&number).is_some_and(|r| full && std::mem::replace(&mut r.told_full, true));
                    full && !told
                }
                (Some(key), None) => {
                    state.stored.remove(&origin, kind, Some(key));
                    false
                }
                (None, _) if key.is_some_and(Json::is_null) => {
                    state.stored.remove(&origin, kind, None);
                    false
                }
                _ => false,
            }
        };
        if full {
            self.line(number, 1, "the page's storage is full: what it writes now is gone with its document");
        }
    }

    /// `stays`: the document there may be gone back to from where it goes.
    fn goes(&self, number: u64, to: &str, form: Option<(String, Vec<u8>)>, stays: bool) {
        let resolved = {
            let mut state = self.state();
            let Some(record) = state.records.get_mut(&number) else { return };
            record.replaces = !stays;
            let to = record.files.real(to);
            if is_address(&to) {
                address(&to)
            } else {
                // (web.js and froglight write it whole; whoever does not is read against the document's address.)
                let (path, part) = to.split_once('#').unwrap_or((&to, ""));
                record.url.join(path).map(|url| (url, fragment(part)))
            }
        };
        match resolved {
            Ok((url, part)) if matches!(url.scheme.as_str(), "http" | "https") && url.path.len() <= net::LONGEST_ADDRESS => {
                let visit = Visit { address: format!("{}{part}", url.href()), from: Some(number), form };
                self.tell(Heard::Goes(number, visit));
            }
            Ok(_) => self.line(number, 1, "the page asked to go to an address that is not of the web"),
            Err(why) => self.line(number, 1, &format!("the page asked to go nowhere: {why}")),
        }
    }

    fn form(&self, number: u64, message: &Json) {
        let said = |name| message.get(name).and_then(Json::str).unwrap_or("");
        let (action, body) = (said("action"), said("body"));
        if said("method") != "post" {
            let (path, part) = action.split_once('#').unwrap_or((action, ""));
            let path = path.split('?').next().unwrap_or("");
            return self.goes(number, &format!("{path}?{body}{}", fragment(part)), None, true);
        }
        let kind = said("type");
        let known = ["application/x-www-form-urlencoded", "multipart/form-data; boundary=", "text/plain"];
        let safe = kind.len() < 200 && kind.bytes().all(|b| (0x20..0x7F).contains(&b));
        if safe && known.iter().any(|k| kind.starts_with(k)) {
            self.goes(number, action, Some((kind.to_owned(), body.as_bytes().to_vec())), true);
        }
    }

    fn readdressed(&self, number: u64, text: &str) {
        let Ok((url, part)) = address(text) else { return };
        let whole = format!("{}{part}", url.href());
        {
            let mut state = self.state();
            let Some(record) = state.records.get_mut(&number).filter(|r| r.origin == url.origin()) else { return };
            record.url = url;
        }
        self.tell(Heard::Address(number, whole));
    }
}

impl State {
    /// The first job there is room for, at its host and among all.
    fn next(&mut self) -> Option<Job> {
        let (hosts, asked) = (&self.hosts, self.bytes_asked);
        let at = self.waiting.iter().position(|job| {
            job.first
                || (asked == 0 || asked + job.size <= MOST_BYTES_ASKED)
                    && hosts.get(&job.host).is_none_or(|n| *n < MOST_AT_A_HOST)
        })?;
        let job = self.waiting.remove(at)?;
        self.bytes_waiting = self.bytes_waiting.saturating_sub(job.size);
        Some(job)
    }

    /// The jobs nobody waits for, taken out: to be dropped once the lock is gone, for each still has an answer to refuse.
    fn take_given_up(&mut self) -> Vec<Job> {
        let (gone, kept): (Vec<Job>, Vec<Job>) =
            std::mem::take(&mut self.waiting).into_iter().partition(|job| job.given_up.load(Ordering::Relaxed));
        self.waiting = kept.into();
        self.bytes_waiting = self.bytes_waiting.saturating_sub(gone.iter().map(|job| job.size).sum());
        gone
    }
}

impl Record {
    fn give_up(&self) {
        self.asked.values().for_each(|asked| asked.store(true, Ordering::Relaxed));
    }
}

fn nobody() -> Asker {
    let (origin, chain) = ("null".to_owned(), Vec::new());
    Asker { origin, address: None, policy: Policy::Usual, policies: Arc::default(), chain, apart: true, secure: false, home: None }
}

const NOT_FOUND: &str = r#"{"error":"not found"}"#;

fn file_answer(file: &std::path::Path) -> String {
    format!(r#"{{"path":{},"keep":false}}"#, quote(&file.to_string_lossy()))
}

fn storage_kind(message: &Json) -> Option<usize> {
    match message.get("kind").and_then(Json::str) {
        Some("local") => Some(0),
        Some("session") => Some(1),
        _ => None,
    }
}

impl Request {
    fn get(url: Url) -> Request {
        Request {
            url,
            fragment: String::new(),
            method: "GET".into(),
            headers: Vec::new(),
            body: Arc::default(),
            mode: Mode::Navigate,
            credentials: Credentials::Include,
            destination: Destination::Document,
            asker: None,
            away: false,
            redirect: Redirect::Follow,
        }
    }
}

/// A script's request as it may be made.
fn script_request(
    asked: &Json,
    (url, fragment): (Url, String),
    destination: Destination,
    asker: Asker,
) -> Result<Request, String> {
    let text = |name| asked.get(name).and_then(Json::str);
    let method = text("method").unwrap_or("GET");
    let known = ["GET", "HEAD", "POST", "PUT", "DELETE", "OPTIONS"].into_iter().find(|m| m.eq_ignore_ascii_case(method));
    let method = known.unwrap_or(method).to_owned();
    if !is_token(&method) || method.len() > 32 || ["CONNECT", "TRACE", "TRACK"].iter().any(|m| m.eq_ignore_ascii_case(&method)) {
        return Err(format!("a request by a method no page may use: {}", cut(&method, 32)));
    }
    let mut headers = Vec::new();
    if let Some(Json::Object(all)) = asked.get("headers") {
        for (name, value) in all {
            let value = value.str().unwrap_or("").trim_matches([' ', '\t']);
            if is_ours(&name.to_ascii_lowercase()) {
                continue;
            }
            if !is_token(name) || value.chars().any(|c| (c.is_control() && c != '\t') || c > '\u{FF}') {
                return Err(format!("a request with a header that is none: {}", cut(name, 64)));
            }
            headers.push((name.clone(), value.to_owned()));
        }
    }
    if headers.iter().map(|(k, v)| k.len() + v.len() + 4).sum::<usize>() > MOST_HEADERS {
        return Err(format!("a request with more than {} KB of headers", MOST_HEADERS >> 10));
    }
    let mode = match text("mode") {
        Some("no-cors") => Mode::NoCors,
        Some("same-origin") => Mode::SameOrigin,
        _ => Mode::Cors,
    };
    let redirect = match text("redirect") {
        Some("error") => Redirect::Error,
        Some("manual") => Redirect::Told,
        _ => Redirect::Follow,
    };
    let credentials = match text("credentials") {
        Some("include") => Credentials::Include,
        Some("omit") => Credentials::Omit,
        _ => Credentials::SameOrigin,
    };
    // (Without a question to the other origin, only what a form could send.)
    if mode == Mode::NoCors
        && let Some(names) = preflight_needs(&method, &headers)
    {
        if !matches!(method.as_str(), "GET" | "HEAD" | "POST") {
            return Err(format!("a no-cors request by {method}"));
        }
        headers.retain(|(name, _)| !names.contains(&name.to_ascii_lowercase()));
    }
    let mut body = match (text("body64"), text("body")) {
        (Some(coded), _) => base64_decode(coded).ok_or("a request whose body cannot be read")?,
        (None, plain) => plain.unwrap_or("").as_bytes().to_vec(),
    };
    if matches!(method.as_str(), "GET" | "HEAD") {
        body.clear();
    }
    Ok(Request {
        url,
        fragment,
        method,
        headers,
        body: Arc::new(body),
        mode,
        credentials,
        destination,
        asker: Some(asker),
        away: false,
        redirect,
    })
}

/// The document of a visit. None: nothing happens, and nobody waits for a word.
fn visit_to(
    web: &Arc<Web>,
    number: u64,
    visit: Visit,
    asker: Option<Asker>,
    away: bool,
    given_up: &AtomicBool,
) -> Result<Option<Heard>, String> {
    let (url, fragment) = address(&visit.address)?;
    let by_the_application = asker.is_none();
    let mut request = Request { fragment, asker, away, ..Request::get(url) };
    let posted = visit.form.is_some();
    if let Some((kind, body)) = visit.form {
        (request.method, request.body) = ("POST".into(), Arc::new(body));
        request.headers.push(("Content-Type".into(), kind));
    }
    let Answer { url, fragment, head, body, referrer, home, plain, .. } = fetch::fetch(web, request, given_up)?;
    let whole = format!("{}{fragment}", url.href());
    let shown = text::shown(&url, &head, &body);
    let page = match &shown {
        Shown::Page(page) => &page[..],
        Shown::Picture(page) => page.as_bytes(),
        Shown::File => return Ok(Some(Heard::File(number, whole))),
        Shown::Nothing if by_the_application => {
            return Err(format!("{}: the server has nothing to show ({})", url.origin(), head.status));
        }
        Shown::Nothing => return Ok(None),
    };
    let place = Arc::new((web.places)()?);
    let files = Arc::new(Files::new(place.clone()));
    let written = files.document(&url, page)?;
    let picture = match &shown {
        Shown::Picture(_) => Some((url.href(), files.other(&url, &kind_of(&text::kind(&head).0, &url), &body)?)),
        _ => None,
    };
    let question = url.path.find('?').map_or("", |i| &url.path[i..]);
    let page = format!("{}{question}{fragment}", written.name);
    // What the application may have bound: a page its server says is one, with an origin of its own, that nobody on the way
    // could have written in its place.
    let sandboxed = fetch::sandboxed(&head);
    let is_page = matches!(text::kind(&head).0.as_str(), "text/html" | "application/xhtml+xml");
    let sound = is_page && fetch::may_run(&head) && !sandboxed && !plain;
    let bound = sound && web.allows.get().is_some_and(|allows| allows(&url.origin()));
    let init = init(web, &whole, &page, &url, &files, &written.root, &place, &referrer, bound, &csp::text(&head));
    let at_home = home.is_some();
    let policies = Policies::of(&head, &url);
    let no_store = head.header("cache-control").is_some_and(|v| v.split(',').any(|w| w.trim().eq_ignore_ascii_case("no-store")));
    let may_keep = !posted && !no_store;
    let record = Record {
        origin: url.origin(),
        url,
        policy: Policy::of(&head),
        policies: Arc::new(policies),
        home,
        sandboxed,
        files,
        frames: HashMap::new(),
        coming: HashSet::new(),
        last_frame: 0,
        ready: false,
        replaces: false,
        asked: HashMap::new(),
        lines: Lines { since: Instant::now(), told: 0, lost: 0 },
        words: Words::default(),
        picture,
        told_full: false,
    };
    let answers = Arc::new(Voice { web: Arc::downgrade(web), number });
    {
        let mut state = web.state();
        if state.ended || given_up.load(Ordering::Relaxed) {
            drop(state);
            return Ok(None);
        }
        state.records.insert(number, record);
    }
    let root = written.root;
    Ok(Some(Heard::Document(Document { number, address: whole, place, root, page, init, answers, sound, bound, home: at_home, may_keep, kept: None })))
}

#[allow(clippy::too_many_arguments)]
fn init(
    web: &Web,
    whole: &str,
    page: &str,
    url: &Url,
    files: &Files,
    root: &std::path::Path,
    place: &Place,
    referrer: &str,
    bound: bool,
    policies: &str,
) -> String {
    let path = |path: &std::path::Path| quote(&path.to_string_lossy());
    let root = path(root);
    // (web.js first: it takes the engine's own object away. The address last: it is the site's word.)
    let ours = WEB_JS[usize::from(bound)].replacen("'__ADDRESS__'", &quote(whole), 1);
    let script = format!("{ours}\n{MEND_JS}");
    [
        format!(r#""url":{},"page":{}"#, quote(whole), quote(page)),
        format!(r#""schemeSite":{{"root":{root},"base":{},"files":{}}}"#, quote(&url.origin()), path(&files.root(url))),
        format!(r#""disk":{{"root":{root},"folder":{},"keeps":false}}"#, path(&place.fonts())),
        // (Its own process holds to them what it alone sees: the scripts in its markup.)
        format!(r#""policies":{}"#, quote(policies)),
        format!(r#""network":true,"restFiles":"off","referrer":{},"userAgent":{}"#, quote(referrer), quote(web.user_agent)),
        format!(r#""locale":{},"standardSchemes":[],"secureSchemes":[]"#, quote(lilyframe_host::language::system())),
        format!(r#""preload":{}"#, quote(&script)),
    ]
    .join(",")
}

/// The word on a visit: said once, unless it was given up.
struct Going {
    web: Weak<Web>,
    number: u64,
    given_up: Arc<AtomicBool>,
    said: bool,
}

impl Going {
    fn told(&mut self, heard: Option<Heard>) {
        self.said = true;
        let Some(web) = self.web.upgrade() else { return };
        let there = {
            let mut state = web.state();
            let there = !self.given_up.load(Ordering::Relaxed);
            if there {
                state.going = None;
            }
            there
        };
        if let Some(heard) = heard.filter(|_| there) {
            web.tell(heard);
        }
    }
}

impl Drop for Going {
    fn drop(&mut self) {
        if !self.said {
            self.told(Some(Heard::Failed(self.number, "the request could not be made".into())));
        }
    }
}

/// An answer that is due: a page's thread may wait for it, so it is refused when nobody gives it.
struct Due {
    web: Weak<Web>,
    number: u64,
    id: u64,
    /// The frame whose document it is; 0: none.
    frame: u64,
    to: Arc<dyn Sends>,
    given_up: Arc<AtomicBool>,
    refusal: &'static str,
    sent: bool,
}

impl Due {
    /// Whether it is still waited for; it is not from now on.
    fn close(&mut self) -> bool {
        if std::mem::replace(&mut self.sent, true) {
            return false;
        }
        if let Some(web) = self.web.upgrade() {
            let mut state = web.state();
            if let Some(record) = state.records.get_mut(&self.number) {
                record.coming.remove(&self.frame);
                if record.asked.get(&self.id).is_some_and(|flag| Arc::ptr_eq(flag, &self.given_up)) {
                    record.asked.remove(&self.id);
                }
            }
        }
        !self.given_up.load(Ordering::Relaxed)
    }

    fn answer(mut self, text: &str) {
        if self.close() {
            self.to.reply(self.id, text);
        }
    }

    /// The page is told no; why is the application's to know.
    fn refuse(mut self, why: &str) {
        if !self.close() {
            return;
        }
        self.to.reply(self.id, self.refusal);
        if let Some(web) = self.web.upgrade().filter(|_| why != net::GIVEN_UP) {
            web.line(self.number, 2, why);
        }
    }

    fn fetched(
        mut self,
        answer: &Answer,
        asked: &str,
        mode: Mode,
        credentials: Credentials,
        destination: Destination,
        raw: bool,
    ) {
        // (A redirect the page asked to see: no more than that there is one.)
        if answer.sent_on {
            const TOLD: &str = r#"{"status":0,"statusText":"","headers":{},"type":"opaqueredirect"}"#;
            if !raw {
                self.answer(TOLD);
            } else if self.close() {
                self.to.reply_bytes(self.id, TOLD, &[]);
            }
            return;
        }
        let opaque = mode == Mode::NoCors && answer.crossed;
        let shown = destination != Destination::Empty;
        if opaque && shown && !fetch::may_be_held(answer, destination) {
            return self.refuse(&format!("{}: no picture, but another site's document or data", answer.url.href()));
        }
        let mut head = String::from("{");
        if opaque {
            head.push_str(r#""status":0,"statusText":"","headers":{},"type":"opaque""#);
        } else {
            let headers = fetch::readable(answer, mode, credentials);
            let headers: BTreeMap<String, Json> = headers.into_iter().map(|(k, v)| (k, Json::String(v))).collect();
            let kind = if answer.crossed { "cors" } else { "basic" };
            let (status, words) = (answer.head.status, quote(&answer.head.status_text));
            let headers = json::stringify(&Json::Object(headers));
            head.push_str(&format!(r#""status":{status},"statusText":{words},"headers":{headers},"type":"{kind}""#));
        }
        // (Where a request that nobody may read ended is not told either.)
        if answer.redirected && !(opaque && !shown) {
            head.push_str(&format!(r#","redirected":true,"url":{}"#, quote(&answer.url.href())));
        } else if !opaque && answer.url.href() != asked {
            head.push_str(&format!(r#","url":{}"#, quote(&answer.url.href())));
        }
        if destination == Destination::Media {
            // (The player of the page host's own needs to know which part of the film this is.)
            let range = quote(answer.head.header("content-range").unwrap_or(""));
            head.push_str(&format!(r#","behind":{{"status":{},"range":{range}}}"#, answer.head.status));
        }
        // (A script's own request learns nothing of it; a picture's bytes are for the page host to draw.)
        let body: &[u8] = if opaque && !shown { &[] } else { &answer.body };
        if !self.close() {
            return;
        }
        if raw {
            self.to.reply_bytes(self.id, &(head + "}"), body);
        } else {
            self.to.reply(self.id, &format!(r#"{head},"body64":"{}"}}"#, base64_encode(body)));
        }
    }
}

impl Drop for Due {
    fn drop(&mut self) {
        if self.close() {
            self.to.reply(self.id, self.refusal);
        }
    }
}

/// Who answers one document's page host.
struct Voice {
    web: Weak<Web>,
    number: u64,
}

impl Answers for Voice {
    fn asked(&self, to: &Arc<dyn Sends>, id: u64, text: &str) {
        let Some(web) = self.web.upgrade() else { return };
        let Some(message) = read(text) else { return to.end(NOT_READ) };
        let (n, m) = (self.number, &message);
        let kind = message.get("t").and_then(Json::str).unwrap_or("");
        // (These are asked by scripts only: one that ran before web.js took what is not for it.)
        if matches!(kind, "cookie-get" | "cookie-set" | "storage-get" | "navigate") && !self.is_ready(&web, to) {
            return;
        }
        match kind {
            "protocol" => web.asked_file(n, to, id, m, text.len()),
            "protocol-fetch" => web.asked_fetch(n, to, id, m, text.len()),
            "frame-load" => web.asked_frame(n, to, id, m, text.len()),
            "cookie-get" => to.reply(id, &web.cookie(n, m, false)),
            "cookie-set" => to.reply(id, &web.cookie(n, m, true)),
            "storage-get" => to.reply(id, &web.storage_get(n, m)),
            "navigate" => {
                to.reply(id, "1");
                let request = m.get("request").unwrap_or(m);
                if let Some(address) = request.get("url").and_then(Json::str) {
                    let set = |name| request.get(name) == Some(&Json::Bool(true));
                    web.goes(n, address, None, !set("replace") && !set("reload"));
                }
            }
            _ => to.reply(id, r#"{"error":"no request"}"#),
        }
    }

    fn forgotten(&self, id: u64) {
        let Some(web) = self.web.upgrade() else { return };
        let gone = {
            let mut state = web.state();
            let asked = state.records.get_mut(&self.number).and_then(|r| r.asked.remove(&id));
            asked.map(|asked| {
                asked.store(true, Ordering::Relaxed);
                state.take_given_up()
            })
        };
        drop(gone);
    }

    fn said(&self, to: &Arc<dyn Sends>, text: &str) {
        let Some(web) = self.web.upgrade() else { return };
        let Some(message) = read(text) else { return to.end(NOT_READ) };
        let said = |name| message.get(name).and_then(Json::str).unwrap_or("");
        if said("t") == "ready" {
            let first = web.state().records.get_mut(&self.number).is_some_and(|r| !std::mem::replace(&mut r.ready, true));
            if first {
                (web.wake)();
            }
            return;
        }
        if !self.is_ready(&web, to) {
            return;
        }
        match said("t") {
            "storage-set" => web.storage_set(self.number, &message),
            "console" => {
                let level = message.get("level").and_then(Json::int).map_or(0, |level| level.clamp(0, 2) as u8);
                web.line(self.number, level, said("message"));
            }
            "address" => web.readdressed(self.number, said("url")),
            "copy" if said("text").len() <= LONGEST_COPY => web.tell(Heard::Copied(self.number, said("text").to_owned())),
            "form" => web.form(self.number, &message),
            "word" => {
                let number = message.get("n").and_then(Json::int).unwrap_or(0);
                // (Taken out: it may have 8 MB.)
                if let Json::Object(mut all) = message
                    && let Some(Json::String(line)) = all.remove("line")
                {
                    // (Read here, on the thread of this link: the view's takes what is read.)
                    let bytes = line.len();
                    web.said(self.number, Word::Said { number, bytes, line: Line::read(line) });
                }
            }
            "took" => {
                let count = message.get("count").and_then(Json::int).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
                web.said(self.number, Word::Took(count));
            }
            "go" => {
                let by = message.get("by").and_then(Json::int).and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
                web.tell(Heard::Steps(self.number, by));
            }
            _ => {}
        }
    }

    fn event(&self, name: &str, text: &str) {
        let Some(web) = self.web.upgrade().filter(|_| name == "frame-gone") else { return };
        let Some(number) = read(text).and_then(|m| m.get("frame")?.int()).and_then(|n| u64::try_from(n).ok()) else { return };
        let mut state = web.state();
        let Some(record) = state.records.get_mut(&self.number) else { return };
        // (With all that is in it.)
        let mut gone = vec![number];
        while let Some(number) = gone.pop() {
            record.frames.remove(&number);
            gone.extend(record.frames.iter().filter(|(_, frame)| frame.parent == number && number != 0).map(|(n, _)| *n));
        }
    }

    fn over(&self) {
        let Some(web) = self.web.upgrade() else { return };
        let gone = {
            let mut state = web.state();
            let record = state.records.remove(&self.number);
            record.iter().for_each(Record::give_up);
            (record, state.take_given_up())
        };
        drop(gone);
    }
}

const NOT_READ: &str = "the page host sent a message that cannot be read";

/// For the tests of `guest`: a document nobody fetched, and what its page says.
#[cfg(test)]
impl Web {
    pub fn knows(&self, number: u64) {
        let place = Arc::new((self.places)().expect("a place"));
        let record = Record {
            url: Url::parse("https://a.example/").expect("an address"),
            origin: "https://a.example".to_owned(),
            policy: Policy::default(),
            policies: Arc::default(),
            home: None,
            sandboxed: false,
            files: Arc::new(Files::new(place)),
            frames: HashMap::new(),
            coming: HashSet::new(),
            last_frame: 0,
            ready: true,
            replaces: false,
            asked: HashMap::new(),
            lines: Lines { since: Instant::now(), told: 0, lost: 0 },
            words: Words::default(),
            picture: None,
            told_full: false,
        };
        self.state().records.insert(number, record);
    }

    pub fn says(&self, document: u64, number: i64, line: &str) {
        self.said(document, Word::Said { number, bytes: line.len(), line: Line::read(line.to_owned()) });
    }

    pub fn took(&self, document: u64, count: usize) {
        self.said(document, Word::Took(count));
    }
}

impl Voice {
    /// Whether the page's own runtime said it is there; else the page host is ended.
    fn is_ready(&self, web: &Web, to: &Arc<dyn Sends>) -> bool {
        let ready = web.state().records.get(&self.number).map(|r| r.ready);
        if ready == Some(false) {
            to.end("a script of the page spoke before the library's own had run");
        }
        ready == Some(true)
    }
}

impl Drop for Voice {
    /// (A document that never had a page host.)
    fn drop(&mut self) {
        self.over();
    }
}
