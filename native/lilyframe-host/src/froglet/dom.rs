//! A page script's DOM (std.dom, the C# repository's Docs/froglet/dom.md): a library built from a logic that includes
//! std.dom exports `<prefix>_dom_attach`, `_dom_dispatch` and `_dom_message` (Froglet's C ABI 2), and calls one
//! function of the host's for everything it does on the page (`FrogletDomCall`: an operation, a receiver, texts and
//! numbers). This module is that function: it answers on the world's copy of the page's nodes (`FrogletWorld::nodes`),
//! records each change the page must see as the JS bridge records them (`__lily_mutations`: `attr`, `prop`, `text`,
//! `insert`, `remove`), and keeps what a browser keeps for a script: listeners by target and type, timers, the
//! message listeners, the events being dispatched.
//!
//! Every call is checked as the web build's runtime checks it (froglet-lib.js, chunk `fl`): no `on…` or `srcdoc`
//! attribute, no `javascript:`, `vbscript:` or non-raster `data:` URL, no script URL or CSS expression in a style, no
//! element of `DOM_REFUSED_ELEMENTS` made or put in the page, no child or text for one of `DOM_REFUSED_PARENTS`; and
//! bounded: nodes (`MAX_DOM_NODES`), depth (`MAX_DOM_DEPTH`), timers, listeners, text, the change records, and the work
//! one call into the logic may ask (`MAX_DOM_WORK`: nodes visited, selectors matched). A refusal is the logic's
//! FLET3305, a node the world does not have FLET3304, a bound FLET3306: a failure of the listener that asked, which the
//! console reports, as a browser reports a listener's exception.
//!
//! Nodes out of the page (made, cloned, taken out) stay the logic's to use: past `DETACHED_KEEP` of them, the ones out
//! the longest are let go at the end of a call, down to half of it (a later use of one fails with FLET3304), since the
//! host cannot see which handles the logic still holds. A page that rebuilds part of itself on a timer (scalpel's cards,
//! at every sample) makes a few hundred such nodes each time: the bound is what they may cost while the page runs.
//!
//! The library keeps each function the script gives (addEventListener, setTimeout, onMessage) in its own table and hands
//! the host an index. The host counts the places that name each index (its listeners, its timers, the message
//! listeners) and, once none does (a timer that ran or was cleared, a listener removed, its node let go), has the
//! library let it go (`<prefix>_dom_forget`, when the library has it) after the call into it returns: otherwise every
//! closure a script ever gave stayed alive until the runtime ended, and the table's 65,536 slots ran out (scalpel v3's
//! moves, eight timers each, after some 8,000).

mod media;
#[cfg_attr(not(feature = "webgl"), path = "dom/no_webgl.rs")]
mod webgl;
#[cfg(feature = "webgl")]
pub(crate) use webgl::page_file;

use super::{FrogletWorld, IdMap, IdSet, KeyDoes, Later, MAX_MARKUP_DEPTH, MIN_INTERVAL_MS, Node, Timer, short};
use crate::json::{self, Json};
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::time::Instant;

/// One call of the logic on the page (the C ABI's `FrogletDomCall`).
#[repr(C)]
pub struct DomCall {
    pub op: u32,
    pub reserved: u32,
    pub node: i64,
    pub other: i64,
    pub number: i64,
    pub text: *const u8,
    pub text_length: usize,
    pub text2: *const u8,
    pub text2_length: usize,
}

/// The host's answer (the C ABI's `FrogletDomResult`): its texts and nodes stay the world's until its next answer.
#[repr(C)]
pub struct DomResult {
    pub status: i32,
    pub has_text: i32,
    pub value: i64,
    pub text: *const u8,
    pub text_length: usize,
    pub nodes: *const i64,
    pub node_count: usize,
}

pub(super) type HostFn = unsafe extern "C" fn(*mut c_void, *const DomCall, *mut DomResult);
pub(super) type AttachFn = unsafe extern "C" fn(*mut c_void, Option<HostFn>, *mut c_void) -> i32;
pub(super) type DispatchFn = unsafe extern "C" fn(*mut c_void, i64, i64) -> i32;
pub(super) type DomMessageFn = unsafe extern "C" fn(*mut c_void, i64, *const u8, usize, *const u8, usize) -> i32;
/// `<prefix>_dom_forget(runtime, listener)`: the library lets go of a function nothing on the host names any more.
pub(super) type ForgetFn = unsafe extern "C" fn(*mut c_void, i64) -> i32;
/// A page script's `start()`: no effects returned.
pub(super) type StartVoidFn = unsafe extern "C" fn(*mut c_void) -> i32;

/// The handles of the document and the window (an element's is its host id plus one: 0 is null).
pub const DOCUMENT: i64 = 1 << 40;
pub const WINDOW: i64 = DOCUMENT + 1;
/// The handles of std.dom's `history` and `location` (ops 200 and 201).
pub const HISTORY: i64 = DOCUMENT + 2;
pub const LOCATION: i64 = DOCUMENT + 3;
/// The address of a page's first step: a page the host shows has no URL of its own, so its history starts here.
pub const PAGE_ADDRESS: &str = "app://local/";
/// The most steps a page's history holds (the oldest go first, as a browser's), and the longest address it takes.
pub const MAX_HISTORY_STEPS: usize = 256;
pub const MAX_HISTORY_ADDRESS: usize = 4096;
/// The most nodes the world holds, in the page and out of it.
pub const MAX_DOM_NODES: usize = 500_000;
/// The most work one call into the logic may ask of the page: nodes visited, selector steps.
pub const MAX_DOM_WORK: u64 = 20_000_000;
/// The work one std.system call (operation 190) counts, besides its answer's length: [`MAX_DOM_WORK`] / 200.
pub const SYSTEM_CALL_WORK: u64 = MAX_DOM_WORK / 200;
/// The most timers at once (the web build's bound).
pub const MAX_DOM_TIMERS: usize = 4096;
/// The most listeners added at once, all targets together.
pub const MAX_DOM_LISTENERS: usize = 262_144;
/// The longest text one call may give.
pub const MAX_DOM_TEXT: usize = 16 << 20;
/// The deepest the world's trees may nest.
pub const MAX_DOM_DEPTH: usize = 512;
/// `trace.measure` phases open at once (nested) in one call into the logic.
pub const MAX_TRACE_MEASURES: usize = 64;
/// `trace.mark`s and `trace.measure`s one call into the logic may give the black box: past it they record nothing
/// (a page could otherwise push the host's own last 30 seconds out of the thread's ring).
pub const MAX_TRACE_OPS: u32 = 256;

/// A `trace.mark`'s detail as the black box takes it: none when the page gave an empty one.
fn trace_detail(detail: &str) -> Option<&str> {
    (!detail.is_empty()).then_some(detail)
}
/// The most change records one turn may leave for the host.
pub const MAX_RECORD_BYTES: usize = 64 << 20;
/// The longest selector.
pub const MAX_SELECTOR: usize = 4096;
/// How many nodes out of the page are kept before the oldest are let go (down to half): under 1 MB of them. (10,000
/// held a table of 1.8 MB in Scalpel, whose logic keeps none out of the page from one call to the next: it rebuilds a
/// few hundred at a sample and finds the ones it shows again by id.)
pub const DETACHED_KEEP: usize = 2_000;
/// How many events stay readable after their dispatch.
const KEPT_EVENTS: usize = 64;

/// The elements a page script may not make or put in the page (the web build's `BT` is the same list): scripts (the
/// logic is the page's only code), frames and plug-ins, what changes how the page is read or fetched, style sheets,
/// the window's title, SVG's animations (they set attributes past the checks).
pub const DOM_REFUSED_ELEMENTS: &[&str] = &[
    "script", "iframe", "frame", "frameset", "object", "embed", "applet", "portal", "fencedframe", "base", "meta", "link",
    "noscript", "style", "title", "set", "animate", "animatemotion", "animatetransform", "discard", "handler", "listener",
];

/// The elements that take no children or text from a script (the web build's `BP`).
pub const DOM_REFUSED_PARENTS: &[&str] =
    &["script", "style", "iframe", "frame", "frameset", "object", "embed", "applet", "noscript", "title"];

/// Attributes whose value is a URL (by their local name: `xlink:href` is `href`); the web build's `URLA`.
const DOM_URL_ATTRIBUTES: &[&str] = &[
    "href", "src", "srcset", "imagesrcset", "action", "formaction", "poster", "data", "background", "cite", "ping",
    "codebase", "manifest", "longdesc", "lowsrc", "dynsrc", "archive", "classid", "icon", "profile", "usemap",
];

/// Raster images a `data:` URL may hold.
const RASTER: &[&str] = &["png", "jpeg", "gif", "webp", "bmp", "avif", "x-icon", "vnd.microsoft.icon"];

/// Events that do not bubble.
const NON_BUBBLING: &[&str] =
    &["focus", "blur", "load", "unload", "scroll", "resize", "mouseenter", "mouseleave", "pointerenter", "pointerleave"];

/// An event as the logic reads it.
#[derive(Clone, Debug, Default)]
pub struct Ev {
    pub kind: String,
    pub target: Option<i32>,
    pub current: i64,
    pub key: String,
    pub code: String,
    /// Shift, Control, Alt, Meta.
    pub mods: [bool; 4],
    pub x: i64,
    pub y: i64,
    pub button: i64,
    pub dx: i64,
    pub dy: i64,
    pub data: Option<String>,
    pub detail: i64,
    pub repeat: bool,
    /// A popstate's state: what the step it moves to was pushed with.
    pub state: Option<String>,
    pub cancelled: bool,
    pub stopped: bool,
}

impl Ev {
    /// An event of `kind` with what the host's `init` gives of it.
    pub fn from_init(kind: &str, init: Option<&Json>) -> Ev {
        let num = |k: &str| init.and_then(|i| i.get(k)).and_then(Json::num);
        let flag = |k: &str| init.and_then(|i| i.get(k)).and_then(Json::boolean).unwrap_or(false);
        let text = |k: &str| init.and_then(|i| i.get(k)).and_then(Json::str).map(str::to_string);
        let round = |v: Option<f64>| v.filter(|v| v.is_finite()).map_or(0, |v| v.round().clamp(-1e15, 1e15) as i64);
        Ev {
            kind: kind.to_string(),
            key: text("key").unwrap_or_default(),
            code: text("code").unwrap_or_default(),
            mods: [flag("shiftKey"), flag("ctrlKey"), flag("altKey"), flag("metaKey")],
            x: round(num("clientX").or_else(|| num("x"))),
            y: round(num("clientY").or_else(|| num("y"))),
            button: round(num("button")),
            dx: round(num("deltaX")),
            dy: round(num("deltaY")),
            data: text("data"),
            detail: round(num("detail")),
            repeat: flag("repeat"),
            ..Ev::default()
        }
    }
}

/// What a page script keeps on the host's side.
#[derive(Default)]
pub struct DomState {
    /// Listeners by target handle: (type, the logic's listener index).
    listeners: IdMap<i64, Vec<(String, i64)>>,
    registrations: usize,
    /// onMessage's listeners.
    messages: Vec<i64>,
    /// The timers the logic set: id → its callback's listener index.
    timer_listeners: IdMap<i64, i64>,
    next_timer: i64,
    events: IdMap<i64, Ev>,
    event_order: VecDeque<i64>,
    next_event: i64,
    /// Each template's content (a fragment of copies of its children), made when first asked.
    templates: IdMap<i32, i32>,
    /// What the user typed or the logic set in a control (`value`), and a checkbox's checkedness.
    pub(super) values: IdMap<i32, String>,
    pub(super) checked: IdMap<i32, bool>,
    /// Nodes out of the page, by the turn they left it or were made.
    detached: IdMap<i32, u64>,
    turn: u64,
    /// The nodes the last collection found in the page (or in a template's content): the next one runs once
    /// `DETACHED_KEEP` more are held, so the nodes out of the page stay near the bound, not the bound past what the last
    /// collection left.
    live_at: usize,
    /// The last answer's text and nodes (the library reads them before its next call).
    answer: String,
    answer_nodes: Vec<i64>,
    /// The work the current call into the logic asked (`MAX_DOM_WORK`).
    work: Cell<u64>,
    /// The library's error after the last call that failed, read before the host's next call into the library
    /// (detaching the page, forgetting listeners) clears it.
    failed: String,
    /// How many places above name each listener index (one function may be added to several targets and timers).
    named: IdMap<i64, u32>,
    /// The indices nothing names any more, let go (`<prefix>_dom_forget`) once no call into the library is open:
    /// otherwise the library keeps every function a page ever gave the host (every setTimeout's closure) until its
    /// runtime ends, and refuses the 65,537th.
    unnamed: Vec<i64>,
    /// Calls into the library open (a call is never made from inside one; counted all the same).
    open: u32,
    /// How many indices were let go so far (the tests').
    forgotten: u64,
    /// The black box's phases `trace.measure` opened (ops 181 and 182), innermost last: those a call into the logic
    /// left open are ended when it returns, so that a phase never spans two calls (nor a frame).
    measures: Vec<crate::blackbox::Span>,
    /// The `trace.*` calls of the current call into the logic (`MAX_TRACE_OPS`).
    trace_ops: u32,
    /// The elements that were given each `id` value, in the page or not: getElementById's candidates
    /// (`FrogletWorld::by_id`), so that it no longer walks the whole page. An entry may be stale (the element let go,
    /// its id changed, taken out of the page): each candidate is checked when asked, and the stale ones dropped.
    ids: HashMap<String, Vec<i32>>,
    /// The session history (std.dom's `history`, ops 200 to 211).
    pub(super) history: History,
    /// std.webgl (ops 220 to 227): the page's contexts, what it watches, what it loads.
    web: webgl::Web,
    /// Its `<audio>` and `<video>`, and their players.
    media: media::Media,
}

/// A page's session history, as a browser keeps it: one step per pushState (the steps after the current one dropped),
/// replaceState rewriting the current one; back moves one step and fires popstate on the window at the next pump.
/// Nothing is loaded: an address is only what `location` reads.
pub struct History {
    /// (state, address), oldest first.
    steps: Vec<(Option<String>, String)>,
    at: usize,
}

impl Default for History {
    fn default() -> History {
        History { steps: vec![(None, PAGE_ADDRESS.to_string())], at: 0 }
    }
}

impl History {
    fn address(&self) -> &str {
        &self.steps[self.at].1
    }

    fn push(&mut self, state: String, url: &str) -> Result<(), String> {
        let address = resolve_address(self.address(), url)?;
        self.steps.truncate(self.at + 1);
        self.steps.push((Some(state), address));
        if self.steps.len() > MAX_HISTORY_STEPS {
            self.steps.remove(0);
        }
        self.at = self.steps.len() - 1;
        Ok(())
    }

    fn replace(&mut self, state: String, url: &str) -> Result<(), String> {
        let address = resolve_address(self.address(), url)?;
        self.steps[self.at] = (Some(state), address);
        Ok(())
    }

    /// One step back: the state of the step it moved to, or None when it is at the first (nothing happens then).
    pub fn back(&mut self) -> Option<Option<String>> {
        if self.at == 0 {
            return None;
        }
        self.at -= 1;
        Some(self.steps[self.at].0.clone())
    }

    /// The page's own address: the query and the fragment it was opened with, on an address that says nothing of where its
    /// files are. (One that no page could give itself, too long or with a control character, is left out.)
    fn opened(&mut self, href: &str) {
        let given = href.find(['?', '#']).map_or("", |at| &href[at..]);
        if let Ok(address) = resolve_address(PAGE_ADDRESS, given) {
            self.steps[0].1 = address;
        }
    }

    /// (path, query with its '?', fragment with its '#') of the current address.
    fn parts(&self) -> (String, String, String) {
        let address = self.address();
        let rest = &address[PAGE_ADDRESS.len() - 1..];
        let (before_hash, hash) = rest.split_once('#').map_or((rest, String::new()), |(a, h)| (a, format!("#{h}")));
        let (path, query) = before_hash.split_once('?').map_or((before_hash, String::new()), |(p, q)| (p, format!("?{q}")));
        (path.to_string(), query, hash)
    }
}

/// `url` read against `base`, as a browser resolves a pushState address: a fragment, a query, a path from the root or
/// from the base's folder (`.` and `..` steps worked out), or a whole address of the page's own origin. Another origin
/// is refused (a browser's SecurityError), as is an address over MAX_HISTORY_ADDRESS bytes or with a control character.
pub fn resolve_address(base: &str, url: &str) -> Result<String, String> {
    if url.len() > MAX_HISTORY_ADDRESS || url.chars().any(|c| c.is_control()) {
        return Err(format!("history: an address is {MAX_HISTORY_ADDRESS} bytes at most, without control characters."));
    }
    let origin = &PAGE_ADDRESS[..PAGE_ADDRESS.len() - 1];
    let without_hash = base.split_once('#').map_or(base, |(a, _)| a);
    let without_query = without_hash.split_once('?').map_or(without_hash, |(a, _)| a);
    // (A scheme comes first: what a query or a fragment holds is no address of its own.)
    let whole = url.find("://").is_some_and(|at| !url[..at].contains(['/', '?', '#']));
    let resolved = if whole {
        if !url.starts_with(PAGE_ADDRESS) && url != origin {
            return Err(format!("history: '{url}' is not an address of this page ({PAGE_ADDRESS})."));
        }
        url.to_string()
    } else if url.is_empty() {
        without_hash.to_string()
    } else if url.starts_with('#') {
        format!("{without_hash}{url}")
    } else if url.starts_with('?') {
        format!("{without_query}{url}")
    } else if url.starts_with('/') {
        format!("{origin}{url}")
    } else {
        let folder = &without_query[..without_query.rfind('/').map_or(without_query.len(), |i| i + 1)];
        format!("{folder}{url}")
    };
    // The path's dot steps, worked out (never above the root).
    let rest = resolved.strip_prefix(origin).unwrap_or("/");
    let (path, tail) = match rest.find(['?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let mut out: Vec<&str> = Vec::new();
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    for (i, segment) in segments.iter().enumerate() {
        let last = i + 1 == segments.len();
        match *segment {
            "." => {
                if last {
                    out.push("");
                }
            }
            ".." => {
                out.pop();
                if last {
                    out.push("");
                }
            }
            other => out.push(other),
        }
    }
    Ok(format!("{origin}/{}{tail}", out.join("/")))
}

impl DomState {
    fn name(&mut self, listener: i64) {
        *self.named.entry(listener).or_default() += 1;
    }

    fn unname(&mut self, listener: i64) {
        if let Some(n) = self.named.get_mut(&listener) {
            *n -= 1;
            if *n == 0 {
                self.named.remove(&listener);
                self.unnamed.push(listener);
            }
        }
    }
}

type Fail = (i32, String);

fn refuse<T>(message: impl Into<String>) -> Result<T, Fail> {
    Err((1, message.into()))
}

fn missing<T>(message: impl Into<String>) -> Result<T, Fail> {
    Err((2, message.into()))
}

fn bound<T>(message: impl Into<String>) -> Result<T, Fail> {
    Err((3, message.into()))
}

/// What a call answers.
enum Answer {
    Nothing,
    Int(i64),
    Bool(bool),
    Node(Option<i64>),
    Text(Option<String>),
    /// std.webgl's answer, as it writes it.
    Bytes(Vec<u8>),
    Nodes(Vec<i64>),
}

fn handle(e: i32) -> i64 {
    e as i64 + 1
}

fn node_of(h: i64) -> Option<i32> {
    (1..=i32::MAX as i64 + 1).contains(&h).then(|| (h - 1) as i32)
}

/// `FROG_TRACE_DOM_OPS=1`: each outermost call into the logic said with the time its page calls took in the host, by
/// op (`DomCall::op`): what the library's own code took is the rest.
fn dom_ops_traced() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FROG_TRACE_DOM_OPS").is_some())
}

thread_local! {
    /// By op: how many page calls, and the nanoseconds the host took for them (`dom_ops_traced`).
    static DOM_OP_TIMES: std::cell::RefCell<Vec<(u64, u64)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The page calls' times gathered since the last report, said and cleared (`dom_ops_traced`).
fn report_dom_ops(call_ms: f64) {
    let times = DOM_OP_TIMES.with(|t| std::mem::take(&mut *t.borrow_mut()));
    let calls: u64 = times.iter().map(|t| t.0).sum();
    if calls < 100 {
        return;
    }
    let host_ms = times.iter().map(|t| t.1).sum::<u64>() as f64 / 1e6;
    let mut ops: Vec<(usize, u64, u64)> = times.iter().enumerate().filter(|t| t.1.0 > 0).map(|(op, t)| (op, t.0, t.1)).collect();
    ops.sort_unstable_by_key(|o| std::cmp::Reverse(o.2));
    let list: Vec<String> = ops.iter().take(10).map(|&(op, n, ns)| format!("op {op} x{n} {:.1} ms", ns as f64 / 1e6)).collect();
    eprintln!(
        "trace: dom ops: a call into the logic of {call_ms:.1} ms, {calls} page calls taking {host_ms:.1} ms in the host ({:.0} %): {}",
        host_ms * 100.0 / call_ms.max(0.001),
        list.join(", ")
    );
}

/// The host's function the library calls for each of its page calls.
///
/// # Safety
/// `context` is the world `with_page` attached, alive and not otherwise borrowed for the call into the library;
/// `call` and `result` are the library's.
pub(super) unsafe extern "C" fn dom_host(context: *mut c_void, call: *const DomCall, result: *mut DomResult) {
    if context.is_null() || call.is_null() || result.is_null() {
        return;
    }
    // SAFETY: the library's result, written here only.
    let result = unsafe { &mut *result };
    *result = DomResult { status: 1, has_text: 0, value: 0, text: std::ptr::null(), text_length: 0, nodes: std::ptr::null(), node_count: 0 };
    // SAFETY: as the function's contract says.
    let world = unsafe { &mut *(context as *mut FrogletWorld) };
    // SAFETY: the library's call, read here only.
    let call = unsafe { &*call };
    let traced = dom_ops_traced().then(Instant::now);
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| world.dom_call(call)));
    if let Some(t) = traced {
        let ns = t.elapsed().as_nanos() as u64;
        DOM_OP_TIMES.with(|times| {
            let mut times = times.borrow_mut();
            let op = (call.op as usize).min(1023);
            if times.len() <= op {
                times.resize(op + 1, (0, 0));
            }
            times[op].0 += 1;
            times[op].1 += ns;
        });
    }
    let Some(dom) = world.dom.as_mut() else { return };
    let answer = match outcome {
        Ok(Ok(answer)) => answer,
        Ok(Err((status, message))) => {
            dom.answer = message;
            result.status = status;
            result.text = dom.answer.as_ptr();
            result.text_length = dom.answer.len();
            return;
        }
        Err(_) => {
            dom.answer = "The page's host failed on this call.".into();
            result.text = dom.answer.as_ptr();
            result.text_length = dom.answer.len();
            return;
        }
    };
    result.status = 0;
    match answer {
        Answer::Nothing => {}
        Answer::Int(v) => result.value = v,
        Answer::Bool(v) => result.value = v as i64,
        Answer::Node(v) => result.value = v.unwrap_or(0),
        Answer::Text(Some(text)) => {
            dom.answer = text;
            result.has_text = 1;
            result.text = dom.answer.as_ptr();
            result.text_length = dom.answer.len();
        }
        Answer::Text(None) => {}
        Answer::Bytes(bytes) => {
            dom.web.answer = bytes;
            result.has_text = 1;
            result.text = dom.web.answer.as_ptr();
            result.text_length = dom.web.answer.len();
        }
        Answer::Nodes(nodes) => {
            dom.answer_nodes = nodes;
            result.nodes = dom.answer_nodes.as_ptr();
            result.node_count = dom.answer_nodes.len();
        }
    }
}

/// Whether `name` is an attribute name a page script may set, and `value` a value it may give it (the web build's
/// `attr`): Err with why not.
/// `s` in lower case, borrowed when it is already: the checks below run for each attribute and each element moved, the
/// names nearly always lower case.
fn lower(s: &str) -> std::borrow::Cow<'_, str> {
    if s.bytes().any(|b| b.is_ascii_uppercase()) { std::borrow::Cow::Owned(s.to_ascii_lowercase()) } else { std::borrow::Cow::Borrowed(s) }
}

/// Whether `tag` is one of `list`, in any case.
fn tag_in(list: &[&str], tag: &str) -> bool {
    list.iter().any(|t| t.eq_ignore_ascii_case(tag))
}

pub fn check_attribute(name: &str, value: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.len() <= 256
        && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == ':')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'));
    if !valid {
        return Err(format!("'{}' is not an attribute name.", short(name)));
    }
    let lower = lower(name);
    if lower.starts_with("on") || lower == "srcdoc" {
        return Err(format!("The attribute {name} is refused (event handler attributes and srcdoc)."));
    }
    let local = lower.rsplit(':').next().unwrap_or(&lower);
    if DOM_URL_ATTRIBUTES.contains(&local) {
        let url: String = value.chars().filter(|&c| c > ' ' && c != '\u{7f}').collect::<String>().to_ascii_lowercase();
        let candidates: Vec<&str> = if local.ends_with("srcset") { url.split(',').collect() } else { vec![url.as_str()] };
        for c in candidates {
            let raster = c.strip_prefix("data:image/").is_some_and(|rest| {
                RASTER.iter().any(|r| rest.strip_prefix(r).is_some_and(|after| after.starts_with(';') || after.starts_with(',')))
            });
            if c.starts_with("javascript:") || c.starts_with("vbscript:") || (c.starts_with("data:") && !raster) {
                return Err(format!("The URL of {name} is refused (script and non-raster data: URLs)."));
            }
        }
    }
    if lower == "style" {
        check_css(value)?;
    }
    Ok(())
}

/// `style` with `value` for what it says of `name`, when it is written as `write_style` writes one, with nothing said twice in
/// it; None otherwise, and when it says nothing of `name`.
fn with_value(style: &str, name: &str, value: &str) -> Option<String> {
    let (mut keys, mut count) = ([""; 12], 0);
    let (mut at, mut place) = (0, None);
    while at < style.len() {
        let rest = &style[at..];
        let (colon, end) = (rest.find(':')?, rest.find(';')?);
        let (key, said) = (&rest[..colon], rest.get(colon + 1..end)?.strip_prefix(' ')?);
        if key.is_empty() || key.trim() != key || said.trim() != said || count == keys.len() || keys[..count].contains(&key) {
            return None;
        }
        (keys[count], count) = (key, count + 1);
        if key == name {
            place = Some((at + colon + 2, at + end));
        }
        at += end + 1;
        if at < style.len() {
            // (A space before another, and only then.)
            at += style[at..].strip_prefix(' ').filter(|rest| !rest.is_empty()).map(|_| 1)?;
        }
    }
    let (from, to) = place?;
    let mut text = String::with_capacity(style.len() + value.len());
    text.push_str(&style[..from]);
    text.push_str(value);
    text.push_str(&style[to..]);
    Some(text)
}

/// A style's text a page script may give (the web build's `css`): no script URL, no CSS expression or binding.
pub fn check_css(value: &str) -> Result<(), String> {
    // (Each of the words refused has a j, a v, a z or an x before a p in it: most styles have none.)
    let mut before = 0;
    let none = value.bytes().all(|b| {
        let b = b.to_ascii_lowercase();
        let fine = !(matches!(b, b'j' | b'v' | b'z') || before == b'x' && b == b'p');
        before = b;
        fine
    });
    if none {
        return Ok(());
    }
    let lower = lower(value);
    let followed = |word: &str, by: char| {
        lower.match_indices(word).any(|(at, _)| lower[at + word.len()..].trim_start().starts_with(by))
    };
    if lower.contains("javascript:")
        || lower.contains("vbscript:")
        || lower.contains("-moz-binding")
        || followed("expression", '(')
        || followed("behavior", ':')
    {
        return Err("A style with a script URL or a CSS expression is refused.".into());
    }
    Ok(())
}

/// A CSS property's name: a custom property, or letters, digits and hyphens.
fn css_property(name: &str) -> bool {
    let body = name.strip_prefix("--").map(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    body.unwrap_or_else(|| {
        let plain = name.strip_prefix('-').unwrap_or(name);
        plain.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && plain.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    }) && name.len() <= 256
}

fn is_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{c}' | '\r' | ' ')
}

impl FrogletWorld {
    fn dom(&mut self) -> &mut DomState {
        self.dom.as_mut().expect("a page script's world")
    }

    /// `e` was given the `id` `value` (made with it, or set): one of getElementById's candidates for it from now on.
    /// Nothing without a page script's state.
    pub(super) fn note_id(&mut self, e: i32, value: &str) {
        let Some(dom) = self.dom.as_mut() else { return };
        let list = dom.ids.entry(value.to_string()).or_default();
        if !list.contains(&e) {
            list.push(e);
        }
    }

    /// getElementById: the first element in the page's order whose `id` is `id`, or none.
    ///
    /// It was a walk of the whole page at each call (tadpole asks some 400 a render of its graph, on a page of 28,000
    /// nodes: 11 million steps, 0.4 s, and past `MAX_DOM_WORK` on a larger file). The elements given each id are
    /// noted as they get it (`note_id`); a call checks those, as a browser's id map answers, and walks the page only
    /// when none of them is in it, noting every id the walk meets (an id the host gave the page before the logic
    /// started, or one never there: as costly as before).
    fn by_id(&mut self, id: &str) -> Result<Option<i32>, Fail> {
        let Some(top) = self.page_top() else { return Ok(None) };
        let noted = self.dom.as_ref().and_then(|d| d.ids.get(id)).cloned().unwrap_or_default();
        self.spend(1 + noted.len() as u64)?;
        let still: Vec<i32> = noted.into_iter().filter(|&e| self.is_element(e) && self.attr(e, "id") == Some(id)).collect();
        // (A template's contents are inert: getElementById never finds them, as in a browser.)
        let in_page: Vec<i32> = still.iter().copied().filter(|&e| e != top && self.top_of(e) == top && !self.in_template(e)).collect();
        if let Some(dom) = self.dom.as_mut() {
            if still.is_empty() {
                dom.ids.remove(id);
            } else {
                dom.ids.insert(id.to_string(), still);
            }
        }
        let found = match in_page.len() {
            0 => {
                let mut first = None;
                let mut met = Vec::new();
                for n in self.under(top)? {
                    if self.is_element(n)
                        && let Some(v) = self.attr(n, "id")
                    {
                        if first.is_none() && v == id && !self.in_template(n) {
                            first = Some(n);
                        }
                        met.push((n, v.to_string()));
                    }
                }
                for (n, v) in met {
                    self.note_id(n, &v);
                }
                first
            }
            1 => Some(in_page[0]),
            // (Two elements of one id: the first in the page's order, as in a browser.)
            _ => in_page.into_iter().min_by_key(|&e| self.path_of(e)),
        };
        #[cfg(test)]
        assert_eq!(found, self.by_id_walking(top, id), "getElementById({id:?}) answered from the noted ids as the walk does");
        Ok(found)
    }

    /// Where `e` is in its tree: the index of each node of its path among its parent's children, from the top.
    fn path_of(&self, e: i32) -> Vec<usize> {
        let mut path = Vec::new();
        let mut at = e;
        while let Some(parent) = self.nodes.get(&at).and_then(|n| n.parent) {
            path.push(self.nodes.get(&parent).and_then(|p| p.children.iter().position(|&c| c == at)).unwrap_or(0));
            at = parent;
            if path.len() > MAX_DOM_DEPTH * 4 {
                break;
            }
        }
        path.reverse();
        path
    }

    /// getElementById as it was, a walk of the page (uncounted): what `by_id` must answer, checked in the tests.
    #[cfg(test)]
    fn by_id_walking(&self, top: i32, id: &str) -> Option<i32> {
        let mut stack: Vec<i32> = self.nodes.get(&top).map(|n| n.children.iter().rev().copied().collect()).unwrap_or_default();
        while let Some(n) = stack.pop() {
            if self.is_element(n) && self.attr(n, "id") == Some(id) && !self.in_template(n) {
                return Some(n);
            }
            if let Some(node) = self.nodes.get(&n) {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        None
    }

    /// Whether one more `trace.mark` or `trace.measure` of this call records (`MAX_TRACE_OPS`).
    fn trace_budget(&mut self) -> bool {
        let dom = self.dom();
        dom.trace_ops = dom.trace_ops.saturating_add(1);
        dom.trace_ops <= MAX_TRACE_OPS
    }

    /// Work spent by the current call into the logic: Err past `MAX_DOM_WORK`, or when the change records outgrow theirs.
    fn spend(&self, n: u64) -> Result<(), Fail> {
        let Some(dom) = self.dom.as_ref() else { return Ok(()) };
        let work = dom.work.get().saturating_add(n);
        dom.work.set(work);
        if work > MAX_DOM_WORK {
            return bound(format!("The page's work for one call went past {MAX_DOM_WORK} steps."));
        }
        if self.records_bytes() > MAX_RECORD_BYTES {
            return bound(format!("The page's changes went past {MAX_RECORD_BYTES} bytes in one turn."));
        }
        Ok(())
    }

    /// The document's node (the html element's parent), when the host gave one.
    fn doc_node(&self) -> Option<i32> {
        self.root.and_then(|r| self.nodes.get(&r)?.parent)
    }

    /// The top of the page's tree.
    pub(super) fn page_top(&self) -> Option<i32> {
        self.doc_node().or(self.root)
    }

    pub(super) fn top_of(&self, e: i32) -> i32 {
        let mut at = e;
        let mut steps = 0;
        while let Some(p) = self.nodes.get(&at).and_then(|n| n.parent) {
            at = p;
            steps += 1;
            if steps > MAX_DOM_DEPTH * 4 {
                break;
            }
        }
        at
    }

    pub(super) fn in_page(&self, e: i32) -> bool {
        self.nodes.contains_key(&e) && Some(self.top_of(e)) == self.page_top()
    }

    fn tag_of(&self, e: i32) -> Option<&str> {
        self.nodes.get(&e).and_then(|n| n.tag.as_deref())
    }

    fn is_element(&self, e: i32) -> bool {
        self.tag_of(e).is_some_and(|t| !t.starts_with('#')) && Some(e) != self.doc_node()
    }

    fn attr(&self, e: i32, name: &str) -> Option<&str> {
        self.nodes.get(&e)?.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    /// A node of the world, by its handle. The document's own node is reached through DOCUMENT only: as a node, its
    /// text could be set, and that would take out the page's root.
    fn node_handle(&self, h: i64) -> Result<i32, Fail> {
        let n = node_of(h).filter(|n| self.nodes.contains_key(n)).map_or_else(|| missing("The page has no such node (it was let go, or never was)."), Ok)?;
        if Some(n) == self.doc_node() || self.tag_of(n) == Some("#document") {
            return refuse("The document is not an element: use document.");
        }
        Ok(n)
    }

    /// An element of the world, by its handle.
    fn element_handle(&self, h: i64) -> Result<i32, Fail> {
        let e = self.node_handle(h)?;
        if !self.is_element(e) && self.tag_of(e) != Some("#fragment") {
            return refuse("This node is not an element.");
        }
        Ok(e)
    }

    /// The nodes under `e` in the tree's order (not `e`).
    fn under(&self, e: i32) -> Result<Vec<i32>, Fail> {
        let mut out = Vec::new();
        let mut stack: Vec<i32> = self.nodes.get(&e).map(|n| n.children.iter().rev().copied().collect()).unwrap_or_default();
        while let Some(n) = stack.pop() {
            out.push(n);
            if let Some(node) = self.nodes.get(&n) {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        self.spend(out.len() as u64)?;
        Ok(out)
    }

    /// How many levels a node's subtree has (1 for a leaf), and how many nodes.
    fn extent(&self, e: i32) -> (usize, usize) {
        let mut deepest = 0;
        let mut count = 0;
        let mut stack = vec![(e, 1usize)];
        while let Some((n, d)) = stack.pop() {
            count += 1;
            deepest = deepest.max(d);
            if let Some(node) = self.nodes.get(&n) {
                stack.extend(node.children.iter().map(|&c| (c, d + 1)));
            }
        }
        (deepest, count)
    }

    /// A node put somewhere, walked once with what is under it in the tree's order (what `under` and `extent` give,
    /// without their lists): how many nodes are under it, how many levels its subtree has (1 for a leaf), and the first
    /// element of it a page may not put in the page. The worst page's build appends each row, then the list of rows:
    /// walked three times, its nodes took most of a hover's appends.
    fn moving_extent(&self, m: i32) -> (usize, usize, Option<&str>) {
        let refused_tag = |t: &&str| tag_in(DOM_REFUSED_ELEMENTS, t);
        let mut refused = self.tag_of(m).filter(refused_tag);
        let Some(node) = self.nodes.get(&m).filter(|n| !n.children.is_empty()) else { return (0, 1, refused) };
        let (mut under, mut deepest) = (0, 1);
        let mut stack: Vec<(i32, usize)> = node.children.iter().rev().map(|&c| (c, 2)).collect();
        while let Some((n, depth)) = stack.pop() {
            under += 1;
            deepest = deepest.max(depth);
            if let Some(node) = self.nodes.get(&n) {
                if refused.is_none() {
                    refused = node.tag.as_deref().filter(refused_tag);
                }
                stack.extend(node.children.iter().rev().map(|&c| (c, depth + 1)));
            }
        }
        (under, deepest, refused)
    }

    /// Whether `a` is `e` or one of the nodes above it (`ancestors(e).contains(&a)`, without the list).
    fn is_self_or_above(&self, a: i32, e: i32) -> bool {
        let (mut at, mut seen) = (e, 1);
        loop {
            if at == a {
                return true;
            }
            let Some(p) = self.nodes.get(&at).and_then(|n| n.parent) else { return false };
            if seen > 4096 {
                return false;
            }
            seen += 1;
            at = p;
        }
    }

    fn depth_above(&self, e: i32) -> usize {
        let mut depth = 0;
        let mut at = e;
        while let Some(p) = self.nodes.get(&at).and_then(|n| n.parent) {
            depth += 1;
            at = p;
            if depth > MAX_DOM_DEPTH * 4 {
                break;
            }
        }
        depth
    }

    fn text_content(&self, e: i32) -> Result<String, Fail> {
        let node = self.nodes.get(&e).ok_or((2, "no node".to_string()))?;
        if node.tag.is_none() || matches!(node.tag.as_deref(), Some("script" | "style")) {
            return Ok(node.text.clone().unwrap_or_default());
        }
        let mut out = String::new();
        for n in self.under(e)? {
            if let Some(node) = self.nodes.get(&n)
                && node.tag.is_none()
            {
                out.push_str(node.text.as_deref().unwrap_or(""));
            }
        }
        Ok(out)
    }

    fn new_node(&mut self, node: Node) -> Result<i32, Fail> {
        if self.nodes.len() >= MAX_DOM_NODES {
            return bound(format!("The page holds {MAX_DOM_NODES} nodes at most."));
        }
        let id = self.next_node;
        if id == i32::MAX {
            return bound("The page made all the nodes it may.");
        }
        self.next_node += 1;
        let html_id = node.attrs.iter().find(|(k, _)| k == "id").map(|(_, v)| v.clone());
        self.dom().media.made(id, node.tag.as_deref());
        self.nodes.insert(id, Box::new(node));
        if let Some(v) = html_id {
            self.note_id(id, &v);
        }
        Ok(id)
    }

    /// The page opened at `href` (`__lily_load`): what `location` says of it, and where its files are.
    pub(super) fn page_opened(&mut self, href: &str) {
        if let Some(dom) = self.dom.as_mut() {
            dom.history.opened(href);
            dom.media.page_is(href);
        }
    }

    /// An element of the page as it was written.
    pub(super) fn media_made(&mut self, node: i32, tag: Option<&str>) {
        if let Some(dom) = self.dom.as_mut() {
            dom.media.made(node, tag);
        }
    }

    /// `e` out of the page now: noted, for `collect`.
    fn let_go(&mut self, e: i32) {
        let turn = self.dom().turn;
        self.dom().detached.insert(e, turn);
    }

    fn is_frame_part(&self, e: i32) -> bool {
        Some(e) == self.root || Some(e) == self.doc_node() || (matches!(self.tag_of(e), Some("head" | "body")) && self.nodes.get(&e).and_then(|n| n.parent) == self.root)
    }

    /// Whether one of `e`'s children is the document's own (the root, its head or body): emptying `e` would take them
    /// out, which before, after, remove and replaceWith refuse.
    fn holds_frame_part(&self, e: i32) -> bool {
        self.nodes.get(&e).is_some_and(|n| n.children.iter().any(|&c| self.is_frame_part(c)))
    }

    /// The node's children replaced by `text` (none when ""): `textContent`.
    fn set_text(&mut self, e: i32, text: String) -> Result<(), Fail> {
        if self.holds_frame_part(e) {
            return refuse("The document's own elements stay where they are.");
        }
        self.spend(1 + text.len() as u64 / 64)?;
        let in_page = self.touch(e);
        if in_page {
            self.note_children(e);
        }
        let old = self.nodes.get_mut(&e).map(|n| std::mem::take(&mut n.children)).unwrap_or_default();
        for c in old {
            if in_page {
                self.note_removed(c);
            }
            if let Some(n) = self.nodes.get_mut(&c) {
                n.parent = None;
            }
            self.let_go(c);
        }
        let recorded = in_page.then(|| text.clone());
        let t = if text.is_empty() {
            None
        } else {
            let t = self.new_node(Node { text: Some(text), ..Node::default() })?;
            self.attach(t, e, None);
            Some(t)
        };
        if let Some(x) = recorded {
            if let Some(n) = t.and_then(|t| self.nodes.get_mut(&t)) {
                n.alias = super::Alias::Own;
            }
            self.record(crate::record::Record::Text { i: e, x, t });
        }
        Ok(())
    }

    /// An attribute set (Some) or removed (None), unchecked: the callers check.
    fn write_attr(&mut self, e: i32, name: &str, value: Option<&str>) {
        let in_page = self.touch(e);
        self.write_touched_attr(e, in_page, name, value);
    }

    /// `write_attr` once `e` was touched (`touch`, whether it is in the page).
    fn write_touched_attr(&mut self, e: i32, in_page: bool, name: &str, value: Option<&str>) {
        if let Some(node) = self.nodes.get_mut(&e) {
            match (value, node.attrs.iter().position(|(k, _)| k == name)) {
                (Some(v), Some(i)) => node.attrs[i].1 = v.to_string(),
                (Some(v), None) => node.attrs.push((name.to_string(), v.to_string())),
                (None, Some(i)) => {
                    node.attrs.remove(i);
                }
                (None, None) => return,
            }
        }
        if name == "id"
            && let Some(v) = value
        {
            self.note_id(e, v);
        }
        if in_page {
            self.record(crate::record::Record::Attr { i: e, n: name.to_string(), v: value.map(str::to_string) });
        }
        self.web_sized(e, name);
    }

    /// `set_attr` of a value given in the call's own texts (setAttribute): a new attribute of an element out of the page,
    /// what a page's build sets (42,000 a hover on the worst page), keeps them as its name and value instead of copies.
    fn set_attr_owned(&mut self, e: i32, name: String, value: String) -> Result<(), Fail> {
        if !self.is_element(e) {
            return refuse("Only an element has attributes.");
        }
        let name = if name.bytes().any(|b| b.is_ascii_uppercase()) { name.to_ascii_lowercase() } else { name };
        check_attribute(&name, &value).map_err(|m| (1, m))?;
        self.spend(1)?;
        let in_page = self.touch(e);
        if !in_page
            && name != "id"
            && let Some(node) = self.nodes.get_mut(&e)
            && !node.attrs.iter().any(|(k, _)| *k == name)
        {
            node.attrs.push((name, value));
            if matches!(self.nodes[&e].attrs.last(), Some((n, _)) if n == "width" || n == "height") {
                self.web_sized(e, "width");
            }
            return Ok(());
        }
        self.write_touched_attr(e, in_page, &name, Some(&value));
        Ok(())
    }

    fn set_attr(&mut self, e: i32, name: &str, value: Option<&str>) -> Result<(), Fail> {
        if !self.is_element(e) {
            return refuse("Only an element has attributes.");
        }
        let name = lower(name);
        if let Some(v) = value {
            check_attribute(&name, v).map_err(|m| (1, m))?;
        }
        self.spend(1)?;
        self.write_attr(e, &name, value);
        Ok(())
    }

    /// `node` (or a fragment's children) put in `parent` before its child `before` (at its end without one).
    fn insert(&mut self, parent: i32, node: i32, before: Option<i32>) -> Result<(), Fail> {
        let Some(ptag) = self.tag_of(parent) else { return refuse("A text node takes no children.") };
        if tag_in(DOM_REFUSED_PARENTS, ptag) {
            return refuse(format!("A {} element cannot take children.", ptag.to_ascii_lowercase()));
        }
        // (The document's own node: reached as the root's parent by before, after and replaceWith on the root. A
        // browser refuses a second child of the document, HierarchyRequestError.)
        if Some(parent) == self.doc_node() || ptag.eq_ignore_ascii_case("#document") {
            return refuse("The document takes no other child than its root.");
        }
        if self.is_self_or_above(node, parent) {
            return refuse("A node cannot go into itself.");
        }
        if self.is_frame_part(node) {
            return refuse("The document's own elements stay where they are.");
        }
        let mut before = before;
        if let Some(b) = before {
            if self.nodes.get(&b).and_then(|n| n.parent) != Some(parent) {
                return refuse("The node to insert before is not a child of this one.");
            }
            if b == node {
                before = self.next_sibling(node);
            }
        }
        let fragment_children;
        let moving: &[i32] = if self.tag_of(node) == Some("#fragment") {
            fragment_children = self.nodes.get(&node).map(|n| n.children.clone()).unwrap_or_default();
            &fragment_children
        } else {
            std::slice::from_ref(&node)
        };
        let above = self.depth_above(parent) + 1;
        let into_page = self.touch(parent);
        for &m in moving {
            let (under, depth, refused) = self.moving_extent(m);
            self.spend(under as u64)?;
            if let Some(tag) = refused {
                return refuse(format!("A {} element cannot be put in the page.", short(tag)));
            }
            if above + depth > MAX_DOM_DEPTH || (into_page && depth > MAX_MARKUP_DEPTH) {
                return bound(format!("The page's trees nest {MAX_DOM_DEPTH} deep at most ({MAX_MARKUP_DEPTH} for one insertion)."));
            }
        }
        for &m in moving {
            let old_parent = self.nodes.get(&m).and_then(|n| n.parent);
            // (What it leaves changes: the subtree put in the page this turn that held it written as it was, or the one
            // taken out that held it no longer matched.)
            let was_in_page = match old_parent {
                Some(p) => self.touch(p) && self.in_page(m),
                None => self.in_page(m),
            };
            self.note_placed(m);
            if was_in_page
                && !into_page
                && let Some(p) = old_parent
            {
                self.note_children(p);
                self.record(crate::record::Record::Remove { p, i: m });
            }
            self.detach(m);
            self.dom().detached.remove(&m);
            self.attach(m, parent, before);
            if into_page {
                self.note_children(parent);
                if was_in_page {
                    if let Some(p) = old_parent {
                        self.note_children(p);
                    }
                    let at = std::time::Instant::now();
                    let n = self.sent_node(m);
                    self.writing += at.elapsed();
                    self.record(crate::record::Record::Insert { p: parent, b: before, n });
                } else {
                    self.record_insert(parent, before, m);
                }
                self.show_fields(m)?;
            }
        }
        Ok(())
    }

    /// What a field holds: what was typed in it or set, else what its attribute, or a textarea's text, says.
    fn field_value(&self, e: i32) -> Result<String, Fail> {
        if let Some(v) = self.dom.as_ref().and_then(|d| d.values.get(&e)) {
            return Ok(v.clone());
        }
        match self.attr(e, "value") {
            Some(v) => Ok(v.to_string()),
            None if self.tag_of(e) == Some("textarea") => self.text_content(e),
            None => Ok(String::new()),
        }
    }

    /// The page told what a field in it holds: its value, or, a list's, which of its options is chosen.
    fn show_value(&mut self, e: i32, value: String) -> Result<(), Fail> {
        use crate::record::{PropValue, Record};
        if self.tag_of(e) != Some("select") {
            self.record(Record::Prop { i: e, n: "value".into(), v: PropValue::Text(value) });
            return Ok(());
        }
        let options: Vec<i32> = self.under(e)?.into_iter().filter(|&o| self.tag_of(o) == Some("option")).collect();
        let mut chosen = None;
        for &o in &options {
            let said = match self.attr(o, "value") {
                Some(v) => v.to_string(),
                None => self.text_content(o)?.split_ascii_whitespace().collect::<Vec<_>>().join(" "),
            };
            if said == value {
                chosen = Some(o);
                break;
            }
        }
        for o in options {
            self.record(Record::Prop { i: o, n: "selected".into(), v: PropValue::On(Some(o) == chosen) });
        }
        Ok(())
    }

    /// `m`, just put in the page, went there with its attributes alone: what its fields hold besides (a value or a check
    /// mark set before) told after it, as the scripts' world does (09-host.js, `connectedSteps`).
    fn show_fields(&mut self, m: i32) -> Result<(), Fail> {
        let Some(dom) = self.dom.as_ref() else { return Ok(()) };
        if dom.values.is_empty() && dom.checked.is_empty() {
            return Ok(());
        }
        let mut fields = Vec::new();
        let mut stack = vec![m];
        while let Some(n) = stack.pop() {
            let (value, checked) = (dom.values.get(&n), dom.checked.get(&n));
            if value.is_some() || checked.is_some() {
                let said = self.tag_of(n) == Some("input") && self.attr(n, "value") == value.map(String::as_str);
                fields.push((n, value.filter(|_| !said).cloned(), checked.copied()));
            }
            if let Some(node) = self.nodes.get(&n) {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        for (e, value, checked) in fields {
            if let Some(v) = value {
                self.show_value(e, v)?;
            }
            if let Some(on) = checked {
                self.record(crate::record::Record::Prop { i: e, n: "checked".into(), v: crate::record::PropValue::On(on) });
            }
        }
        Ok(())
    }

    fn next_sibling(&self, e: i32) -> Option<i32> {
        let p = self.nodes.get(&e)?.parent?;
        let children = &self.nodes.get(&p)?.children;
        let at = children.iter().position(|&c| c == e)?;
        children.get(at + 1).copied()
    }

    /// `e` taken out of its parent (`remove()`).
    fn take_out(&mut self, e: i32) -> Result<(), Fail> {
        let Some(p) = self.nodes.get(&e).and_then(|n| n.parent) else { return Ok(()) };
        if self.is_frame_part(e) {
            return refuse("The document's own elements stay where they are.");
        }
        if self.touch(e) {
            self.note_children(p);
            self.note_removed(e);
            self.record(crate::record::Record::Remove { p, i: e });
        }
        self.detach(e);
        self.let_go(e);
        Ok(())
    }

    fn element_children(&self, e: i32) -> Vec<i32> {
        self.nodes.get(&e).map(|n| n.children.iter().copied().filter(|&c| self.is_element(c)).collect()).unwrap_or_default()
    }

    fn parent_element(&self, e: i32) -> Option<i32> {
        self.nodes.get(&e)?.parent.filter(|&p| self.is_element(p))
    }

    fn sibling_element(&self, e: i32, step: isize) -> Option<i32> {
        let p = self.nodes.get(&e)?.parent?;
        let list = self.element_children(p);
        let at = list.iter().position(|&c| c == e)? as isize + step;
        (at >= 0).then(|| list.get(at as usize).copied()).flatten()
    }

    /// A copy of `e` (with its subtree when `deep`), out of the page, with fresh ids; listeners are not copied.
    fn clone_node(&mut self, e: i32, deep: bool) -> Result<i32, Fail> {
        let count = if deep { self.extent(e).1 } else { 1 };
        self.spend(count as u64)?;
        if self.nodes.len() + count > MAX_DOM_NODES {
            return bound(format!("The page holds {MAX_DOM_NODES} nodes at most."));
        }
        let mut stack = vec![(e, None::<i32>)];
        let mut first = None;
        while let Some((src, parent)) = stack.pop() {
            let Some(node) = self.nodes.get(&src) else { continue };
            let copy = Node { tag: node.tag.clone(), attrs: node.attrs.clone(), text: node.text.clone(), ..Node::default() };
            let children = if deep { node.children.clone() } else { Vec::new() };
            let id = self.new_node(copy)?;
            if let Some(p) = parent {
                self.attach(id, p, None);
            }
            first.get_or_insert(id);
            stack.extend(children.into_iter().rev().map(|c| (c, Some(id))));
        }
        let root = first.ok_or((2, "no node".to_string()))?;
        self.let_go(root);
        Ok(root)
    }

    /// A template's content: a fragment of copies of its children, made the first time.
    fn content(&mut self, e: i32) -> Result<i32, Fail> {
        if self.tag_of(e) != Some("template") {
            return missing("content is a template element's.");
        }
        if let Some(&f) = self.dom().templates.get(&e)
            && self.nodes.contains_key(&f)
        {
            return Ok(f);
        }
        let fragment = self.new_node(Node { tag: Some("#fragment".into()), ..Node::default() })?;
        let children = self.nodes.get(&e).map(|n| n.children.clone()).unwrap_or_default();
        for c in children {
            let copy = self.clone_node(c, true)?;
            self.dom().detached.remove(&copy);
            self.attach(copy, fragment, None);
        }
        self.dom().templates.insert(e, fragment);
        Ok(fragment)
    }

    fn tokens(&self, e: i32) -> (bool, Vec<String>) {
        let Some(class) = self.attr(e, "class") else { return (false, Vec::new()) };
        let mut out: Vec<String> = Vec::new();
        for t in class.split(is_space).filter(|t| !t.is_empty()) {
            if !out.iter().any(|o| o == t) {
                out.push(t.to_string());
            }
        }
        (true, out)
    }

    fn write_tokens(&mut self, e: i32, had: bool, tokens: &[String]) {
        if !had && tokens.is_empty() {
            return;
        }
        self.write_attr(e, "class", Some(&tokens.join(" ")));
    }

    fn style_map(&self, e: i32) -> Vec<(String, String)> {
        let mut map: Vec<(String, String)> = Vec::new();
        for part in self.attr(e, "style").unwrap_or("").split(';') {
            if let Some(i) = part.find(':')
                && i > 0
            {
                let (k, v) = (part[..i].trim().to_string(), part[i + 1..].trim().to_string());
                match map.iter_mut().find(|(n, _)| *n == k) {
                    Some(entry) => entry.1 = v,
                    None => map.push((k, v)),
                }
            }
        }
        map
    }

    fn write_style(&mut self, e: i32, map: &[(String, String)]) -> Result<(), Fail> {
        let text = map.iter().map(|(k, v)| format!("{k}: {v};")).collect::<Vec<_>>().join(" ");
        check_css(&text).map_err(|m| (1, m))?;
        let next = (!text.is_empty()).then_some(text.as_str());
        if self.attr(e, "style") != next {
            self.write_attr(e, "style", next);
        }
        Ok(())
    }

    /// A box's layout as the host gives it (`[x, y, w, h, flags, margins, borders, paddings, client w, h, scroll w, h,
    /// scroll x, y]`), or nothing before it is laid out. What the call changed so far is given to the host first, which
    /// lays the page out before it answers (a forced reflow, as the JS bridge's `forceLayout`): a box just inserted has
    /// its size at once (Tadpole measures its graph's nodes right after inserting them, to place them; it read 0 and
    /// placed them with default sizes). A host that does not reflow (no answer) keeps them for the end of the call.
    fn layout_of(&mut self, e: i32) -> Vec<f64> {
        if !self.records.is_empty() {
            crate::scripts::reflow_records(&mut self.records);
        }
        crate::scripts::host_op("layout", &self.host_id(e).to_string())
            .and_then(|l| json::parse(&l))
            .map(|l| l.array().iter().map(|v| v.num().unwrap_or(0.0)).collect())
            .unwrap_or_default()
    }

    fn layout_value(&mut self, e: i32, at: usize) -> i64 {
        self.layout_of(e).get(at).map_or(0, |v| v.round() as i64)
    }

    fn title_element(&self) -> Result<Option<i32>, Fail> {
        let Some(top) = self.page_top() else { return Ok(None) };
        Ok(self.under(top)?.into_iter().find(|&n| self.tag_of(n) == Some("title")))
    }

    fn set_title(&mut self, text: &str) -> Result<(), Fail> {
        let title = match self.title_element()? {
            Some(t) => Some(t),
            None => {
                let head = self.root.and_then(|r| self.element_children(r).into_iter().find(|&c| self.tag_of(c) == Some("head")));
                match head {
                    Some(head) => {
                        let t = self.new_node(Node { tag: Some("title".into()), ..Node::default() })?;
                        self.touch(head);
                        self.note_children(head);
                        self.attach(t, head, None);
                        let n = self.sent_node(t);
                        self.record(crate::record::Record::Insert { p: head, b: None, n });
                        Some(t)
                    }
                    None => None,
                }
            }
        };
        if let Some(t) = title {
            self.set_text(t, text.to_string())?;
        }
        crate::scripts::host_op("title", text);
        Ok(())
    }

    fn event_of(&self, h: i64) -> Result<&Ev, Fail> {
        self.dom.as_ref().and_then(|d| d.events.get(&h)).map_or_else(|| missing("The page has no such event."), Ok)
    }

    fn event_of_mut(&mut self, h: i64) -> Result<&mut Ev, Fail> {
        self.dom.as_mut().and_then(|d| d.events.get_mut(&h)).map_or_else(|| missing("The page has no such event."), Ok)
    }

    fn query(&self, scope: i32, selector: &str, all: bool) -> Result<Vec<i32>, Fail> {
        let selector = selectors::parse(selector).map_err(|m| (1, m))?;
        let mut out = Vec::new();
        // (Looked at as the tree is walked, and no further than the first where one is asked for: listing all the page's nodes
        // before was most of what a page's logic that looks for its elements at each frame took.)
        let document = self.doc_node();
        let steps = Cell::new(0u64);
        let mut stack: Vec<i32> = self.nodes.get(&scope).map(|n| n.children.iter().rev().copied().collect()).unwrap_or_default();
        while let Some(n) = stack.pop() {
            steps.set(steps.get() + 1);
            if steps.get() > 4096 {
                self.spend(steps.replace(0))?;
            }
            let Some(node) = self.nodes.get(&n) else { continue };
            let tag = node.tag.as_deref();
            if tag.is_some_and(|t| !t.starts_with('#')) && Some(n) != document && selectors::matches(self, &selector, n, &steps) {
                out.push(n);
                if !all {
                    break;
                }
            }
            // (Not what a template holds: a browser keeps it in a fragment of its own, out of the tree; the scope itself may be
            // one, its `content` queried. Tadpole's `querySelector("[data-code-scroll]")` found the template's copy before the
            // shown one, and its scroll listener went there.)
            if tag != Some("template") {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        self.spend(steps.get())?;
        Ok(out)
    }

    fn matches(&self, selector: &selectors::Selector, e: i32) -> Result<bool, Fail> {
        let steps = Cell::new(0u64);
        let yes = selectors::matches(self, selector, e, &steps);
        self.spend(steps.get())?;
        Ok(yes)
    }

    /// One call of the logic on the page.
    fn dom_call(&mut self, c: &DomCall) -> Result<Answer, Fail> {
        // (std.webgl's texts are bytes, read by it.)
        if webgl::OPERATIONS.contains(&c.op) {
            return self.web_call(c);
        }
        let text = |p: *const u8, n: usize| -> Result<String, Fail> {
            if n > MAX_DOM_TEXT {
                return bound(format!("A page call's text is {MAX_DOM_TEXT} bytes at most."));
            }
            if p.is_null() || n == 0 {
                return Ok(String::new());
            }
            // SAFETY: `n` bytes the library gave at `p`, alive for the call.
            let bytes = unsafe { std::slice::from_raw_parts(p, n) };
            std::str::from_utf8(bytes).map(str::to_string).map_err(|_| (1, "A page call's text is not UTF-8.".to_string()))
        };
        let t1 = text(c.text, c.text_length)?;
        let t2 = text(c.text2, c.text2_length)?;
        self.spend(1)?;
        let flag = |v: i64| (v >= 0).then_some(v != 0);
        Ok(match c.op {
            1 => Answer::Node(Some(DOCUMENT)),
            7 => Answer::Node(Some(WINDOW)),
            2 | 3 => {
                if self.dom().timer_listeners.len() >= MAX_DOM_TIMERS {
                    return bound(format!("More than {MAX_DOM_TIMERS} timers at once."));
                }
                let ms = c.number.clamp(0, i32::MAX as i64) as f64;
                let dom = self.dom();
                dom.next_timer += 1;
                let id = dom.next_timer;
                dom.timer_listeners.insert(id, c.other);
                dom.name(c.other);
                let every = (c.op == 3).then_some(ms.max(MIN_INTERVAL_MS));
                let due = self.now() + every.unwrap_or(ms);
                self.timers.push(Timer { id, due, every });
                Answer::Int(id)
            }
            4 => {
                if let Some(listener) = self.dom().timer_listeners.remove(&c.other) {
                    self.dom().unname(listener);
                    self.timers.retain(|t| t.id != c.other);
                }
                Answer::Nothing
            }
            5 => {
                self.send(t1, t2);
                Answer::Nothing
            }
            6 => {
                let dom = self.dom();
                if dom.messages.len() >= MAX_DOM_LISTENERS {
                    return bound("Too many message listeners.");
                }
                dom.messages.push(c.other);
                dom.name(c.other);
                Answer::Nothing
            }
            10 => {
                Answer::Node(self.by_id(&t1)?.map(handle))
            }
            11 | 12 => {
                let Some(top) = self.page_top() else { return Ok(Answer::Node(None)) };
                let found = self.query(top, &t1, c.op == 12)?;
                if c.op == 12 { Answer::Nodes(found.into_iter().map(handle).collect()) } else { Answer::Node(found.first().map(|&e| handle(e))) }
            }
            13 => {
                let valid = t1.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                    && t1.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && t1.len() <= 256;
                if !valid {
                    return refuse(format!("'{}' is not an element name.", short(&t1)));
                }
                let tag = if t1.bytes().any(|b| b.is_ascii_uppercase()) { t1.to_ascii_lowercase() } else { t1 };
                if DOM_REFUSED_ELEMENTS.contains(&tag.as_str()) {
                    return refuse(format!("A {tag} element cannot be created."));
                }
                self.spend(1)?;
                let e = self.new_node(Node { tag: Some(tag), ..Node::default() })?;
                self.let_go(e);
                Answer::Node(Some(handle(e)))
            }
            14 => Answer::Node(self.body().filter(|&b| self.tag_of(b) == Some("body")).map(handle)),
            15 => Answer::Node(self.root.map(handle)),
            16 => {
                let text = match self.title_element()? {
                    Some(t) => self.text_content(t)?,
                    None => String::new(),
                };
                Answer::Text(Some(text.split(is_space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")))
            }
            17 => {
                self.set_title(&t1)?;
                Answer::Nothing
            }
            18 => Answer::Node(
                self.active()
                    .filter(|&e| self.is_element(e) && self.in_page(e) && self.tag_of(e) != Some("body"))
                    .map(handle),
            ),
            30 | 31 => {
                if c.node != DOCUMENT && c.node != WINDOW {
                    self.node_handle(c.node)?;
                }
                let dom = self.dom();
                if c.op == 30 {
                    let list = dom.listeners.entry(c.node).or_default();
                    if !list.iter().any(|(k, l)| *k == t1 && *l == c.other) {
                        if dom.registrations >= MAX_DOM_LISTENERS {
                            return bound(format!("More than {MAX_DOM_LISTENERS} listeners at once."));
                        }
                        list.push((t1, c.other));
                        dom.registrations += 1;
                        dom.name(c.other);
                    }
                } else if let Some(list) = dom.listeners.get_mut(&c.node) {
                    let before = list.len();
                    list.retain(|(k, l)| !(*k == t1 && *l == c.other));
                    let removed = before - list.len();
                    if list.is_empty() {
                        dom.listeners.remove(&c.node);
                    }
                    dom.registrations -= removed;
                    for _ in 0..removed {
                        dom.unname(c.other);
                    }
                }
                Answer::Nothing
            }
            40 => {
                let e = self.node_handle(c.node)?;
                Answer::Text(Some(self.text_content(e)?))
            }
            41 => {
                let e = self.node_handle(c.node)?;
                if let Some(tag) = self.tag_of(e).filter(|t| tag_in(DOM_REFUSED_PARENTS, t)) {
                    return refuse(format!("The text of a {} element cannot be set.", tag.to_ascii_lowercase()));
                }
                if self.tag_of(e).is_none() {
                    // A text node's data, unless it is a refused element's (the web build's `tdata`).
                    if let Some(p) = self.nodes.get(&e).and_then(|n| n.parent)
                        && let Some(ptag) = self.tag_of(p).filter(|t| tag_in(DOM_REFUSED_PARENTS, t))
                    {
                        return refuse(format!("The text of a {} element cannot be set.", ptag.to_ascii_lowercase()));
                    }
                    let in_page = self.touch(e);
                    if let Some(n) = self.nodes.get_mut(&e) {
                        n.text = Some(t1.clone());
                    }
                    if in_page {
                        self.record(crate::record::Record::Data { i: e, x: t1.clone() });
                    }
                } else {
                    self.set_text(e, t1)?;
                }
                Answer::Nothing
            }
            42 | 44 => {
                let e = self.element_handle(c.node)?;
                Answer::Text(Some(self.attr(e, if c.op == 42 { "id" } else { "class" }).unwrap_or("").to_string()))
            }
            43 | 45 => {
                let e = self.element_handle(c.node)?;
                self.set_attr(e, if c.op == 43 { "id" } else { "class" }, Some(&t1))?;
                Answer::Nothing
            }
            46 => {
                let e = self.node_handle(c.node)?;
                let tag = self.tag_of(e).filter(|t| !t.starts_with('#')).unwrap_or("");
                Answer::Text(Some(tag.to_ascii_uppercase()))
            }
            47 => {
                let e = self.element_handle(c.node)?;
                Answer::Text(self.attr(e, &t1.to_ascii_lowercase()).map(str::to_string))
            }
            48 => {
                let e = self.element_handle(c.node)?;
                // Froglet gives a field whose `value` follows a state its value so: as in its web build, the field shows
                // it, over what was typed in it too (a textarea's attribute shows nothing by itself).
                let shown = t1 == "value" && matches!(self.tag_of(e), Some("input" | "textarea" | "select")) && self.field_value(e)? != t2;
                let value = shown.then(|| t2.clone());
                self.set_attr_owned(e, t1, t2)?;
                if let Some(v) = value {
                    self.dom().values.insert(e, v.clone());
                    if self.touch(e) {
                        self.show_value(e, v)?;
                    }
                }
                Answer::Nothing
            }
            49 => {
                let e = self.element_handle(c.node)?;
                self.set_attr(e, &t1, None)?;
                Answer::Nothing
            }
            50 => {
                let e = self.element_handle(c.node)?;
                Answer::Bool(self.attr(e, &t1.to_ascii_lowercase()).is_some())
            }
            51 => {
                let e = self.element_handle(c.node)?;
                check_attribute(&t1, "").map_err(|m| (1, m))?;
                let has = self.attr(e, &t1.to_ascii_lowercase()).is_some();
                let on = flag(c.number).unwrap_or(!has);
                if on != has {
                    self.set_attr(e, &t1, on.then_some(""))?;
                }
                Answer::Bool(on)
            }
            52 | 53 => {
                let p = self.element_handle(c.node)?;
                let n = self.node_handle(c.other)?;
                let before = if c.op == 53 { self.nodes.get(&p).and_then(|x| x.children.first().copied()) } else { None };
                self.insert(p, n, before)?;
                Answer::Node(Some(c.other))
            }
            54 => {
                let e = self.node_handle(c.node)?;
                self.take_out(e)?;
                Answer::Nothing
            }
            55 => {
                let e = self.element_handle(c.node)?;
                if self.holds_frame_part(e) {
                    return refuse("The document's own elements stay where they are.");
                }
                let in_page = self.touch(e);
                if in_page {
                    self.note_children(e);
                }
                let children = self.nodes.get_mut(&e).map(|n| std::mem::take(&mut n.children)).unwrap_or_default();
                self.spend(children.len() as u64)?;
                for child in children {
                    if let Some(n) = self.nodes.get_mut(&child) {
                        n.parent = None;
                    }
                    if in_page {
                        self.note_removed(child);
                    }
                    self.let_go(child);
                }
                if in_page {
                    self.record(crate::record::Record::Text { i: e, x: String::new(), t: None });
                }
                Answer::Nothing
            }
            56 => {
                let p = self.element_handle(c.node)?;
                let n = self.node_handle(c.other)?;
                let before = if c.number > 0 { Some(self.node_handle(c.number)?) } else { None };
                self.insert(p, n, before)?;
                Answer::Node(Some(c.other))
            }
            57..=59 => {
                let e = self.node_handle(c.node)?;
                let n = self.node_handle(c.other)?;
                let Some(p) = self.nodes.get(&e).and_then(|x| x.parent) else { return missing("The element has no parent.") };
                if c.op == 57 && n == e {
                    return Ok(Answer::Nothing);
                }
                let before = if c.op == 59 { self.next_sibling(e) } else { Some(e) };
                // (after(e): before the next sibling, which may be the node itself, moved.)
                let before = if before == Some(n) { self.next_sibling(n) } else { before };
                self.insert(p, n, before)?;
                if c.op == 57 {
                    self.take_out(e)?;
                }
                Answer::Nothing
            }
            60 | 61 => {
                let e = self.element_handle(c.node)?;
                let found = self.query(e, &t1, c.op == 61)?;
                if c.op == 61 { Answer::Nodes(found.into_iter().map(handle).collect()) } else { Answer::Node(found.first().map(|&e| handle(e))) }
            }
            62 => {
                let e = self.node_handle(c.node)?;
                let selector = selectors::parse(&t1).map_err(|m| (1, m))?;
                let mut found = None;
                for a in self.ancestors(e) {
                    if !self.is_element(a) {
                        break;
                    }
                    if self.matches(&selector, a)? {
                        found = Some(handle(a));
                        break;
                    }
                }
                Answer::Node(found)
            }
            63 => {
                let e = self.node_handle(c.node)?;
                let selector = selectors::parse(&t1).map_err(|m| (1, m))?;
                Answer::Bool(self.is_element(e) && self.matches(&selector, e)?)
            }
            64 => Answer::Node(self.parent_element(self.node_handle(c.node)?).map(handle)),
            65 => Answer::Nodes(self.element_children(self.node_handle(c.node)?).into_iter().map(handle).collect()),
            66 => Answer::Node(self.element_children(self.node_handle(c.node)?).first().map(|&e| handle(e))),
            67 => Answer::Node(self.element_children(self.node_handle(c.node)?).last().map(|&e| handle(e))),
            68 => Answer::Node(self.sibling_element(self.node_handle(c.node)?, 1).map(handle)),
            69 => Answer::Node(self.sibling_element(self.node_handle(c.node)?, -1).map(handle)),
            70 => Answer::Int(self.element_children(self.node_handle(c.node)?).len() as i64),
            71 => {
                let e = self.node_handle(c.node)?;
                if self.is_frame_part(e) {
                    return refuse("The document's own elements are not copied.");
                }
                Answer::Node(Some(handle(self.clone_node(e, c.number == 1)?)))
            }
            72 => {
                let e = self.node_handle(c.node)?;
                Answer::Node(Some(handle(self.content(e)?)))
            }
            73 => {
                let e = self.element_handle(c.node)?;
                Answer::Text(Some(self.field_value(e)?))
            }
            74 => {
                let e = self.element_handle(c.node)?;
                let control = matches!(self.tag_of(e), Some("input" | "textarea" | "select" | "option" | "button" | "output" | "data"));
                if control {
                    self.dom().values.insert(e, t1.clone());
                    if self.touch(e) {
                        self.show_value(e, t1.clone())?;
                    } else if self.tag_of(e) == Some("input") {
                        // Not in the page yet (a component's field given its value before it is appended): the page
                        // gets the element with its attributes only, so the value goes with them (the other fields',
                        // which no attribute says, after them: `show_fields`).
                        self.set_attr(e, "value", Some(&t1))?;
                    }
                } else {
                    self.set_attr(e, "value", Some(&t1))?;
                }
                Answer::Nothing
            }
            75 => {
                let e = self.element_handle(c.node)?;
                let on = self.dom().checked.get(&e).copied();
                Answer::Bool(on.unwrap_or_else(|| self.attr(e, "checked").is_some()))
            }
            76 => {
                let e = self.element_handle(c.node)?;
                let on = c.number == 1;
                self.dom().checked.insert(e, on);
                if self.touch(e) {
                    self.record(crate::record::Record::Prop { i: e, n: "checked".into(), v: crate::record::PropValue::On(on) });
                }
                Answer::Nothing
            }
            77 | 79 => {
                let e = self.element_handle(c.node)?;
                Answer::Bool(self.attr(e, if c.op == 77 { "disabled" } else { "hidden" }).is_some())
            }
            78 | 80 => {
                let e = self.element_handle(c.node)?;
                let name = if c.op == 78 { "disabled" } else { "hidden" };
                let on = c.number == 1;
                if on != self.attr(e, name).is_some() {
                    self.set_attr(e, name, on.then_some(""))?;
                }
                Answer::Nothing
            }
            81 => {
                let e = self.element_handle(c.node)?;
                if self.in_page(e) {
                    self.later.push(Later::Focus(e));
                }
                Answer::Nothing
            }
            82 => {
                let e = self.element_handle(c.node)?;
                // (Or it asked for it just before, in the same turn.)
                let asked = self.later.iter().rev().find_map(|l| match l {
                    Later::Focus(f) => Some(Some(*f)),
                    Later::Blur => Some(None),
                    _ => None,
                });
                if asked.unwrap_or_else(|| self.active()) == Some(e) {
                    self.later.push(Later::Blur);
                }
                Answer::Nothing
            }
            83 => {
                let e = self.element_handle(c.node)?;
                if self.in_page(e) {
                    self.later.push(Later::Reveal(e));
                }
                Answer::Nothing
            }
            84 => Answer::Int(self.layout_value(self.element_handle(c.node)?, 22)),
            86 => Answer::Int(self.layout_value(self.element_handle(c.node)?, 21)),
            85 | 87 => {
                let e = self.element_handle(c.node)?;
                let v = c.other.clamp(0, 1 << 24);
                if self.in_page(e) {
                    // Writing one scroll offset should not force a full layout
                    // in the middle of a batch of style and size changes.
                    self.later.push(Later::ScrollAxis { element: e, horizontal: c.op == 87, value: v });
                }
                Answer::Nothing
            }
            89 => Answer::Int(self.layout_value(self.element_handle(c.node)?, 17)),
            90 => Answer::Int(self.layout_value(self.element_handle(c.node)?, 18)),
            // offsetLeft, offsetTop (from the offset parent), offsetWidth, offsetHeight (the border box): the CSSOM
            // View's boxes as the JS bridge reads them (scripts.rs `layout`), 0 for an element without a box.
            91 => Answer::Int(self.layout_value(self.element_handle(c.node)?, 24)),
            92 => Answer::Int(self.layout_value(self.element_handle(c.node)?, 25)),
            93 => Answer::Int(self.layout_value(self.element_handle(c.node)?, 2)),
            94 => Answer::Int(self.layout_value(self.element_handle(c.node)?, 3)),
            // getBoundingClientRect()'s DOMRect (std.dom: a handle on the element under another type, read member by
            // member): left or x, top or y, width, height, right, bottom of the box as drawn, transforms included, in the
            // viewport's pixels (the layout's indices 26 to 29, what the JS bridge's getBoundingClientRect reads).
            142..=147 => Answer::Int(drawn_rect_value(&self.layout_of(self.element_handle(c.node)?), c.op)),
            100..=104 => {
                let e = self.element_handle(c.node)?;
                for t in [&t1, &t2].into_iter().take(if c.op == 104 { 2 } else { 1 }) {
                    if t.is_empty() {
                        return refuse("A class token is empty.");
                    }
                    if t.chars().any(is_space) {
                        return refuse(format!("The class token '{}' holds a space.", short(t)));
                    }
                }
                self.spend(1)?;
                let (had, mut tokens) = self.tokens(e);
                let has = tokens.iter().any(|t| *t == t1);
                match c.op {
                    100 => {
                        if !has {
                            tokens.push(t1);
                        }
                        self.write_tokens(e, had, &tokens);
                        Answer::Nothing
                    }
                    101 => {
                        tokens.retain(|t| *t != t1);
                        self.write_tokens(e, had, &tokens);
                        Answer::Nothing
                    }
                    102 => {
                        let force = flag(c.number);
                        if has {
                            if force == Some(true) {
                                return Ok(Answer::Bool(true));
                            }
                            tokens.retain(|t| *t != t1);
                            self.write_tokens(e, had, &tokens);
                            Answer::Bool(false)
                        } else {
                            if force == Some(false) {
                                return Ok(Answer::Bool(false));
                            }
                            tokens.push(t1);
                            self.write_tokens(e, had, &tokens);
                            Answer::Bool(true)
                        }
                    }
                    103 => Answer::Bool(has),
                    _ => {
                        if !has {
                            return Ok(Answer::Bool(false));
                        }
                        // (An ordered set's replace: the first of either token becomes the new one, the others go.)
                        let first = tokens.iter().position(|t| *t == t1 || *t == t2).unwrap_or(0);
                        let mut out = Vec::with_capacity(tokens.len());
                        for (i, t) in tokens.into_iter().enumerate() {
                            if i == first {
                                out.push(t2.clone());
                            } else if t != t1 && t != t2 {
                                out.push(t);
                            }
                        }
                        self.write_tokens(e, had, &out);
                        Answer::Bool(true)
                    }
                }
            }
            110..=112 => {
                let e = self.element_handle(c.node)?;
                if c.op == 110 {
                    if !css_property(&t1) {
                        return refuse(format!("'{}' is not a CSS property.", short(&t1)));
                    }
                    check_css(&t2).map_err(|m| (1, m))?;
                    // (What an animation writes at each frame: another value of what the style says already.)
                    if !t2.is_empty()
                        && let Some(text) = self.attr(e, "style").and_then(|style| with_value(style, &t1, &t2))
                    {
                        check_css(&text).map_err(|m| (1, m))?;
                        if self.attr(e, "style") != Some(text.as_str()) {
                            self.write_attr(e, "style", Some(&text));
                        }
                        return Ok(Answer::Nothing);
                    }
                }
                let mut map = self.style_map(e);
                match c.op {
                    110 => {
                        if t2.is_empty() {
                            map.retain(|(k, _)| *k != t1);
                        } else {
                            match map.iter_mut().find(|(k, _)| *k == t1) {
                                Some(entry) => entry.1 = t2,
                                None => map.push((t1, t2)),
                            }
                        }
                        self.write_style(e, &map)?;
                        Answer::Nothing
                    }
                    111 => {
                        let old = map.iter().find(|(k, _)| *k == t1).map(|(_, v)| v.clone()).unwrap_or_default();
                        map.retain(|(k, _)| *k != t1);
                        self.write_style(e, &map)?;
                        Answer::Text(Some(old))
                    }
                    _ => Answer::Text(Some(map.into_iter().find(|(k, _)| *k == t1).map(|(_, v)| v).unwrap_or_default())),
                }
            }
            120..=138 => {
                if c.op == 133 || c.op == 134 {
                    let ev = self.event_of_mut(c.node)?;
                    if c.op == 133 {
                        ev.cancelled = true;
                    } else {
                        ev.stopped = true;
                    }
                    return Ok(Answer::Nothing);
                }
                let ev = self.event_of(c.node)?;
                match c.op {
                    120 => Answer::Text(Some(ev.kind.clone())),
                    121 => Answer::Node(ev.target.map(handle)),
                    122 => Answer::Node(node_of(ev.current).filter(|_| ev.current != DOCUMENT && ev.current != WINDOW).map(handle)),
                    123 => Answer::Text(Some(ev.key.clone())),
                    124 => Answer::Text(Some(ev.code.clone())),
                    125..=128 => Answer::Bool(ev.mods[(c.op - 125) as usize]),
                    129 => Answer::Int(ev.x),
                    130 => Answer::Int(ev.y),
                    131 => Answer::Int(ev.button),
                    132 => Answer::Int(ev.dy),
                    135 => Answer::Text(ev.data.clone()),
                    136 => Answer::Int(ev.detail),
                    137 => Answer::Bool(ev.repeat),
                    _ => Answer::Int(ev.dx),
                }
            }
            140 => Answer::Int(self.viewport.map_or(0, |v| v.0.round() as i64)),
            141 => Answer::Int(self.viewport.map_or(0, |v| v.1.round() as i64)),
            150 => {
                self.console("log", &t1);
                Answer::Nothing
            }
            // std.trace (the black box, FrogEngine-CPP engine_trace.cpp; nothing when it is off): a marker with its
            // detail, a named phase begun and ended (`trace.measure`), a report asked (one a minute and five a process
            // at most). Names are cut to 120 bytes, details to 1,000; the page chooses none of the report's folder or
            // contents.
            180 => {
                if self.trace_budget() {
                    crate::blackbox::mark(crate::blackbox::froglet(), &t1, trace_detail(&t2));
                }
                Answer::Nothing
            }
            181 => {
                if self.dom().measures.len() >= MAX_TRACE_MEASURES {
                    return bound(format!("More than {MAX_TRACE_MEASURES} trace.measure phases open at once."));
                }
                let span = if self.trace_budget() {
                    crate::blackbox::span_named(crate::blackbox::froglet(), || {
                        crate::blackbox::cut(&t1, crate::blackbox::MAX_NAME).to_string()
                    })
                } else {
                    crate::blackbox::Span::none()
                };
                self.dom().measures.push(span);
                Answer::Nothing
            }
            182 => {
                // (An end without a begin ends nothing: never one of the host's own phases.)
                self.dom().measures.pop();
                Answer::Nothing
            }
            183 => Answer::Bool(crate::blackbox::report_for_page(&t1)),
            151 => {
                self.console("error", &t1);
                Answer::Nothing
            }
            19 => {
                self.spend(1)?;
                let n = self.new_node(Node { text: Some(t1), ..Node::default() })?;
                self.let_go(n);
                Answer::Node(Some(handle(n)))
            }
            20 => {
                self.spend(1)?;
                let n = self.new_node(Node { tag: Some("#fragment".into()), ..Node::default() })?;
                self.let_go(n);
                Answer::Node(Some(handle(n)))
            }
            160 | 161 => {
                // append(String), prepend(String): the text node made and put in one call.
                // (insert refuses the parents that take no text, as for any node.)
                let p = self.element_handle(c.node)?;
                self.spend(1)?;
                let n = self.new_node(Node { text: Some(t1), ..Node::default() })?;
                self.let_go(n);
                let before = if c.op == 161 { self.nodes.get(&p).and_then(|x| x.children.first().copied()) } else { None };
                self.insert(p, n, before)?;
                Answer::Nothing
            }
            165..=168 => {
                // dataset: a camel-case name read as its data-* attribute (rowId is data-row-id).
                let e = self.element_handle(c.node)?;
                let name = dataset_attribute(&t1).map_err(|m| (1, m))?;
                match c.op {
                    165 => Answer::Text(self.attr(e, &name).map(str::to_string)),
                    166 => {
                        self.set_attr(e, &name, Some(&t2))?;
                        Answer::Nothing
                    }
                    167 => {
                        self.set_attr(e, &name, None)?;
                        Answer::Nothing
                    }
                    _ => Answer::Bool(self.attr(e, &name).is_some()),
                }
            }
            170 => {
                // (A function's element is its first node argument: `other`.)
                let e = self.element_handle(c.other)?;
                if !self.is_element(e) {
                    return refuse("dom.bind takes an element.");
                }
                self.spend(1 + t1.len() as u64 / 64)?;
                let Some(value) = bind_json(&t1) else { return refuse("dom.bind was given a value that is not JSON.") };
                self.bind(e, &value)?;
                Answer::Nothing
            }
            // std.system (froglet/process.rs): what a page granted `system` reads of the machine, read-only; refused,
            // with the reason, without the grant or for an argument that is not one.
            190 => {
                if self.system.is_none() {
                    return refuse("std.system: this page is not granted `system` (FrogLight's --grant system).");
                }
                // (Reading the machine costs the host far more than a page's step: SYSTEM_CALL_WORK steps a call, and
                // its answer's length, so that one turn makes a few hundred calls at most.)
                self.spend(SYSTEM_CALL_WORK)?;
                let Some(access) = self.system.clone() else { unreachable!("std.system was granted just above") };
                // `later`: the verb (its argument after a line break) read on the host's thread; its ticket answered now,
                // its answer given at a pump as a message on std.system's channel (process::LATER_CHANNEL).
                if t1 == "later" {
                    let (verb, argument) = t2.split_once('\n').unwrap_or((t2.as_str(), ""));
                    let ticket = self.system_later.ask(access, verb.to_owned(), argument.to_owned());
                    return Ok(Answer::Text(Some(ticket.to_string())));
                }
                let answered = super::process::operate(&mut access.lock().unwrap_or_else(std::sync::PoisonError::into_inner), &t1, &t2);
                match answered {
                    Ok(text) => {
                        self.spend(text.len() as u64 / 64)?;
                        Answer::Text(Some(text))
                    }
                    Err(why) => return refuse(why),
                }
            }
            // std.project (froglet/project.rs): frog's project window has the frog that opened it run, a fixed list
            // of its commands; refused without the grant (an app's, by name only) or for a verb not on the list.
            191 => {
                if self.project.is_none() {
                    return refuse("std.project: this page is not granted `project` (FrogLight's --grant project).");
                }
                self.spend(SYSTEM_CALL_WORK)?;
                let Some(access) = self.project.as_mut() else { unreachable!("std.project was granted just above") };
                match super::project::operate(access, &t1, &t2) {
                    // (As std.system's: the answer's length is work, so that one turn cannot have frog's 4 MB (up to
                    // 24 MB once escaped) read again and again.)
                    Ok(text) => {
                        self.spend(text.len() as u64 / 64)?;
                        Answer::Text(Some(text))
                    }
                    Err(why) => return refuse(why),
                }
            }
            // std.unbound (froglet/unbound.rs): Scalpel starts an Electron app's code on unbound-electron, through the
            // one launcher FrogLight was given; refused without the grant (an app's, by name only) or for another verb.
            192 => {
                if self.unbound.is_none() {
                    return refuse("std.unbound: this page is not granted `unbound` (FrogLight's --grant unbound).");
                }
                self.spend(SYSTEM_CALL_WORK)?;
                let Some(access) = self.unbound.as_mut() else { unreachable!("std.unbound was granted just above") };
                match super::unbound::operate(access, &t1, &t2) {
                    // (As std.project's: the answer's length is work; a poll gives 500 lines at most.)
                    Ok(text) => {
                        self.spend(text.len() as u64 / 64)?;
                        Answer::Text(Some(text))
                    }
                    Err(why) => return refuse(why),
                }
            }
            // std.dom's session history (DomApi.OpHistory): the page's addresses, nothing loaded. back's popstate is
            // fired on the window at the next pump, as a browser fires it in a later task.
            200 => Answer::Node(Some(HISTORY)),
            201 => Answer::Node(Some(LOCATION)),
            202 | 203 => {
                if c.node != HISTORY {
                    return refuse("pushState and replaceState are history's.");
                }
                let history = &mut self.dom().history;
                let done = if c.op == 202 { history.push(t1, &t2) } else { history.replace(t1, &t2) };
                done.map_err(|why| (1, why))?;
                Answer::Nothing
            }
            204 => {
                if c.node != HISTORY {
                    return refuse("back is history's.");
                }
                self.history_back();
                Answer::Nothing
            }
            205 => Answer::Int(self.dom().history.steps.len() as i64),
            206 => {
                let history = &self.dom().history;
                Answer::Text(history.steps[history.at].0.clone())
            }
            207..=210 => {
                if c.node != LOCATION {
                    return refuse("pathname, search, hash and href are location's.");
                }
                let history = &self.dom().history;
                let (path, query, hash) = history.parts();
                Answer::Text(Some(match c.op {
                    207 => path,
                    208 => query,
                    209 => hash,
                    _ => history.address().to_string(),
                }))
            }
            211 => Answer::Text(self.event_of(c.node)?.state.clone()),
            other => return refuse(format!("The page has no operation {other}.")),
        })
    }

    /// dom.bind: `root` and the elements under it, down to (not into) a template's contents and an element that
    /// carries `data-key` (a dom.list item, bound by its own render), filled from `value` in document order: the web
    /// build's `$fg`, write for write.
    fn bind(&mut self, root: i32, value: &BindValue) -> Result<(), Fail> {
        let mut stack = vec![root];
        while let Some(e) = stack.pop() {
            self.spend(1)?;
            self.bind_one(e, value)?;
            if self.tag_of(e) == Some("template") {
                continue;
            }
            let children = self.element_children(e);
            for &k in children.iter().rev() {
                if self.attr(k, "data-key").is_none() {
                    stack.push(k);
                }
            }
        }
        Ok(())
    }

    /// One element's bindings, by attribute name in UTF-16 order (as the web build sorts them), each value read when
    /// its turn comes: `data-text` (textContent), `data-show` (hidden when the value is null or false),
    /// `data-attr-<name>` (removed when null or false, "" for true, checked as setAttribute is), `data-class-<name>`.
    fn bind_one(&mut self, e: i32, value: &BindValue) -> Result<(), Fail> {
        let mut names: Vec<String> = self.nodes.get(&e).map(|n| n.attrs.iter().map(|(k, _)| k.clone()).collect()).unwrap_or_default();
        names.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        for name in names {
            let Some(path) = self.attr(e, &name).map(str::to_string) else { continue };
            if name == "data-text" {
                let text = bind_show(bind_look(value, &path));
                if self.shown_text(e)? != text {
                    let tag = self.tag_of(e).unwrap_or("").to_ascii_lowercase();
                    if DOM_REFUSED_PARENTS.contains(&tag.as_str()) {
                        return refuse(format!("The text of a {tag} element cannot be set."));
                    }
                    self.set_text(e, text)?;
                }
            } else if name == "data-show" {
                let hide = !bind_on(bind_look(value, &path));
                if self.attr(e, "hidden").is_some() != hide {
                    self.set_attr(e, "hidden", hide.then_some(""))?;
                }
            } else if let Some(attribute) = name.strip_prefix("data-attr-").filter(|a| !a.is_empty()) {
                let found = bind_look(value, &path);
                if !bind_on(found) {
                    if self.attr(e, attribute).is_some() {
                        self.set_attr(e, attribute, None)?;
                    }
                } else {
                    let text = if matches!(found, Some(BindValue::Bool(true))) { String::new() } else { bind_show(found) };
                    if self.attr(e, attribute) != Some(text.as_str()) {
                        self.set_attr(e, attribute, Some(&text))?;
                    }
                }
            } else if let Some(class) = name.strip_prefix("data-class-").filter(|c| !c.is_empty()) {
                let want = bind_on(bind_look(value, &path));
                let (had, mut tokens) = self.tokens(e);
                if tokens.iter().any(|t| t == class) != want {
                    if want {
                        tokens.push(class.to_string());
                    } else {
                        tokens.retain(|t| t != class);
                    }
                    self.spend(1)?;
                    self.write_tokens(e, had, &tokens);
                }
            }
        }
        Ok(())
    }

    /// textContent as the web build reads it for a binding: a template's children are its content there, so neither the
    /// template's text nor its ancestors' takes them in.
    fn shown_text(&self, e: i32) -> Result<String, Fail> {
        match self.tag_of(e) {
            Some("template") => return Ok(String::new()),
            None | Some("script" | "style") => return self.text_content(e),
            _ => {}
        }
        let mut out = String::new();
        let mut stack: Vec<i32> = self.nodes.get(&e).map(|n| n.children.iter().rev().copied().collect()).unwrap_or_default();
        while let Some(n) = stack.pop() {
            let Some(node) = self.nodes.get(&n) else { continue };
            match node.tag.as_deref() {
                None => out.push_str(node.text.as_deref().unwrap_or("")),
                Some("template") => {}
                _ => stack.extend(node.children.iter().rev().copied()),
            }
        }
        Ok(out)
    }

    /// A call into the library with the page attached to its runtime (this world, where it is now): its status.
    fn with_page(&mut self, call: impl FnOnce(*mut c_void) -> i32) -> i32 {
        let Some(attach) = self.lib.dom_attach else { return 2 };
        let rt = self.rt;
        if let Some(dom) = self.dom.as_ref() {
            dom.work.set(0);
        }
        let started = Instant::now();
        let me: *mut FrogletWorld = &mut *self;
        // SAFETY: the runtime this world holds; the world, alive for the call and used through `me` only meanwhile
        // (dom_host), detached again after it.
        let measures = self.dom.as_mut().map_or(0, |dom| {
            if dom.open == 0 {
                dom.trace_ops = 0;
            }
            dom.open += 1;
            dom.measures.len()
        });
        let status = unsafe {
            attach(rt, Some(dom_host), me.cast());
            let status = call(rt);
            if status != 0 {
                let why = super::error_of(self.lib, rt);
                if let Some(dom) = self.dom.as_mut() {
                    dom.failed = why;
                }
            }
            attach(rt, None, std::ptr::null_mut());
            status
        };
        let outermost = self.dom.as_mut().is_none_or(|dom| {
            dom.open -= 1;
            dom.measures.truncate(measures);
            dom.open == 0
        });
        if outermost && dom_ops_traced() {
            report_dom_ops(started.elapsed().as_secs_f64() * 1000.0);
        }
        self.forget_unnamed();
        self.stats.time += started.elapsed();
        self.stats.calls += 1;
        status
    }

    /// The logic's error after a failed call, as the web build's console shows an uncaught one: its code and message.
    /// Read when the call returned, before the calls that follow it (detaching the page) clear the library's.
    fn failure(&self) -> String {
        self.dom.as_ref().map(|d| d.failed.clone()).unwrap_or_default()
    }

    fn call_listener(&mut self, listener: i64, event: i64) {
        let Some(dispatch) = self.lib.dom_dispatch else { return };
        let status = self.with_page(|rt| unsafe { dispatch(rt, listener, event) });
        if status != 0 {
            let why = self.failure();
            self.console("error", &why);
        }
    }

    /// A page script's `start()`.
    pub(super) fn dom_start(&mut self) -> Result<(), String> {
        let Some(start) = self.lib.start_void else { return Err("froglet: the library has no start".into()) };
        let status = self.with_page(|rt| unsafe { start(rt) });
        self.started = true;
        if status != 0 {
            return Err(format!("froglet: {}", self.failure()));
        }
        Ok(())
    }

    /// The host's message to the page's onMessage listeners.
    pub(super) fn dom_message(&mut self, channel: &str, payload: &str) {
        let Some(message) = self.lib.dom_message else { return };
        let listeners = self.dom().messages.clone();
        for l in listeners {
            let status =
                self.with_page(|rt| unsafe { message(rt, l, channel.as_ptr(), channel.len(), payload.as_ptr(), payload.len()) });
            if status != 0 {
                let why = self.failure();
                self.console("error", &why);
            }
        }
    }

    /// A timer of the logic's due: its callback called (and forgotten when it does not repeat).
    pub(super) fn dom_timer(&mut self, id: i64, repeats: bool) {
        let Some(&listener) = self.dom().timer_listeners.get(&id) else { return };
        if !repeats {
            self.dom().timer_listeners.remove(&id);
            // Let go after the call (with_page): the function runs first.
            self.dom().unname(listener);
        }
        self.call_listener(listener, 0);
    }

    /// An event dispatched as a browser does: at `target` (the window when None), then up its ancestors, the document
    /// and the window when it bubbles; whether a listener cancelled it.
    pub fn fire(&mut self, target: Option<i32>, mut ev: Ev, bubbles: bool) -> bool {
        let target = target.map(|t| if self.tag_of(t).is_none() { self.nodes.get(&t).and_then(|n| n.parent).unwrap_or(t) } else { t });
        let mut path: Vec<i64> = match target {
            Some(t) => {
                let mut p: Vec<i64> = self.ancestors(t).into_iter().filter(|&a| self.is_element(a)).map(handle).collect();
                if self.in_page(t) {
                    p.push(DOCUMENT);
                    p.push(WINDOW);
                }
                p
            }
            None => vec![WINDOW],
        };
        if !bubbles {
            path.truncate(1);
        }
        let Some(dom) = self.dom.as_mut() else { return false };
        if !path.iter().any(|h| dom.listeners.get(h).is_some_and(|l| l.iter().any(|(k, _)| *k == ev.kind))) {
            self.stats.skipped += 1;
            return false;
        }
        ev.target = target.filter(|&t| self.is_element(t));
        let dom = self.dom();
        dom.next_event += 1;
        let id = dom.next_event;
        let kind = ev.kind.clone();
        dom.events.insert(id, ev);
        dom.event_order.push_back(id);
        while dom.event_order.len() > KEPT_EVENTS {
            if let Some(old) = dom.event_order.pop_front() {
                dom.events.remove(&old);
            }
        }
        for h in path {
            let list: Vec<i64> =
                self.dom().listeners.get(&h).map(|l| l.iter().filter(|(k, _)| *k == kind).map(|(_, l)| *l).collect()).unwrap_or_default();
            if list.is_empty() {
                continue;
            }
            if let Some(ev) = self.dom().events.get_mut(&id) {
                ev.current = h;
            }
            for l in list {
                // A listener an earlier one removed is not called (DOM, "inner invoke": its removed flag): the host has
                // let the library forget it by now, and its slot may hold another function the page gave since.
                let still = self.dom().listeners.get(&h).is_some_and(|ls| ls.iter().any(|(k, x)| *k == kind && *x == l));
                if !still {
                    continue;
                }
                self.call_listener(l, id);
            }
            if self.dom().events.get(&id).is_some_and(|e| e.stopped) {
                break;
            }
        }
        let cancelled = self.dom().events.get(&id).is_some_and(|e| e.cancelled);
        if cancelled {
            self.prevented = true;
        }
        cancelled
    }

    /// What the user or the page scrolled since the last frame (`__lily_scrolled`: `[[element or null, x, y], ...]`, the
    /// window as null), told as a browser does at its next rendering: a `scroll` event on each element that scrolled
    /// (it does not bubble), the window's on the window. A page that draws only what its box shows (Tadpole's code
    /// pane) draws the rest from it; before, a box scrolled natively stayed as it was first drawn.
    pub(super) fn dom_scrolled(&mut self, arg: &str) {
        let Some(m) = json::parse(arg) else { return };
        for moved in m.array() {
            let target = match moved.array().first() {
                Some(Json::Null) => None,
                Some(t) => match t.int() {
                    Some(t) if self.world_id(t as i32).is_some() => self.world_id(t as i32),
                    _ => continue,
                },
                None => continue,
            };
            self.fire(target, Ev { kind: "scroll".into(), ..Ev::default() }, false);
        }
    }

    /// The host's input (`__lily_event`) as the page's events.
    pub(super) fn dom_event(&mut self, arg: &str) -> Result<String, String> {
        let Some(m) = json::parse(arg) else { return Ok(String::new()) };
        self.prevented = false;
        let kind = m.get("type").and_then(Json::str).unwrap_or("").to_string();
        let target = m.get("target").and_then(Json::int).and_then(|t| self.world_id(t as i32));
        let init = m.get("init");
        let class = m.get("class").and_then(Json::str).unwrap_or("");
        let base = Ev::from_init("", init);
        let with = |kind: &str, detail: Option<i64>| {
            let mut ev = base.clone();
            ev.kind = kind.to_string();
            if let Some(d) = detail {
                ev.detail = d;
            }
            ev
        };
        match class {
            "pointer" => match kind.as_str() {
                "down" => {
                    self.pressed = target;
                    if let Some(t) = target {
                        self.fire(Some(t), with("pointerdown", None), true);
                        self.fire(Some(t), with("mousedown", Some(1)), true);
                    }
                }
                "up" => {
                    let pressed = self.pressed.take();
                    // (Released off the page: the body has it, so that a drag the logic follows ends.)
                    if let Some(t) = target.or_else(|| self.body()) {
                        self.fire(Some(t), with("pointerup", None), true);
                        let cancelled = self.fire(Some(t), with("mouseup", Some(1)), true);
                        // The mouse's Back button (button 3), as a browser goes back on it unless the page takes it.
                        if base.button == 3 && !cancelled {
                            self.history_back();
                        }
                    }
                    if let Some(t) = target
                        && base.button == 0
                        && let Some(p) = pressed
                    {
                        let from = self.ancestors(p);
                        if let Some(&shared) = self.ancestors(t).iter().find(|e| from.contains(e)).filter(|&&e| !self.is_disabled(e)) {
                            let now = self.now();
                            let second = matches!(self.last_click, Some((e, when)) if e == shared && now - when <= super::DOUBLE_CLICK_MS);
                            self.fire(Some(shared), with("click", Some(if second { 2 } else { 1 })), true);
                            if second {
                                self.last_click = None;
                                self.fire(Some(shared), with("dblclick", Some(2)), true);
                            } else {
                                self.last_click = Some((shared, now));
                            }
                        }
                    }
                }
                "move" => {
                    if let Some(t) = target.or_else(|| self.body()) {
                        self.fire(Some(t), with("pointermove", None), true);
                        self.fire(Some(t), with("mousemove", Some(0)), true);
                    }
                }
                // Input::Pinch already supplies Ctrl and the logarithmic wheel delta.
                // Dispatch to the element under the fingers before the viewport zooms.
                "wheel" | "pinch" => {
                    if let Some(t) = target {
                        self.fire(Some(t), with("wheel", None), true);
                    }
                }
                "leave" => {
                    if let Some(r) = self.root {
                        self.fire(Some(r), with("pointerleave", None), false);
                        self.fire(Some(r), with("mouseleave", None), false);
                    }
                }
                _ => {}
            },
            "keyboard" => {
                let on = self.focused();
                let cancelled = match on {
                    Some(t) => self.fire(Some(t), with(&kind, None), true),
                    None => false,
                };
                // A browser's Back keys, when the page did not take them: Alt+← and the keyboard's Back key.
                if !cancelled && kind == "keydown" && ((base.mods[2] && base.key == "ArrowLeft") || base.key == "BrowserBack") {
                    self.history_back();
                }
                if !cancelled
                    && let Some(t) = on
                {
                    match self.key_does(t, &kind, &base.key, base.repeat, base.mods[3]) {
                        // (A button's is all the key does; the view follows a link, unless its click was cancelled.)
                        KeyDoes::Click { alone } => {
                            self.fire(Some(t), Ev { kind: "click".into(), mods: base.mods, ..Ev::default() }, true);
                            self.prevented |= alone;
                        }
                        KeyDoes::Hold => self.prevented = true,
                        KeyDoes::Nothing => {}
                    }
                }
            }
            // The focus moved, by whom ever: `blur` and `focusout` on what lost it, `focus` and `focusin` on what has it.
            "focus" => {
                self.held_by_space = None;
                for (name, kinds) in [("from", ["blur", "focusout"]), ("to", ["focus", "focusin"])] {
                    let Some(e) = m.get(name).and_then(Json::int).and_then(|e| self.world_id(e as i32)) else { continue };
                    self.focus_leaves = name == "from";
                    for (kind, bubbles) in kinds.into_iter().zip([false, true]) {
                        self.fire(Some(e), Ev { kind: kind.into(), ..Ev::default() }, bubbles);
                    }
                }
                self.focus_leaves = false;
                return Ok(String::new());
            }
            // The host's own Back (a phone's back gesture, a window's toolbar): history.back(), as a browser's button.
            "history" => {
                if kind == "back" {
                    self.history_back();
                }
            }
            "text" => {
                if let Some(t) = self.focused() {
                    self.fire(Some(t), with("beforeinput", None), true);
                }
                return Ok(if self.prevented { "handled".into() } else { String::new() });
            }
            _ => {
                if let Some(t) = target
                    && !kind.is_empty()
                {
                    if let Some(value) = init.and_then(|i| i.get("value")).and_then(Json::str) {
                        self.dom().values.insert(t, value.to_string());
                    }
                    if let Some(checked) = init.and_then(|i| i.get("checked")).and_then(Json::boolean) {
                        self.dom().checked.insert(t, checked);
                    }
                    let bubbles = !NON_BUBBLING.contains(&kind.as_str());
                    self.fire(Some(t), with(&kind, None), bubbles);
                }
            }
        }
        Ok(if self.prevented { "prevented".into() } else { String::new() })
    }

    /// The browser's Back: the history one step back, and popstate on the window at the next pump (nothing at the first
    /// step). Whether it moved.
    pub fn history_back(&mut self) -> bool {
        let Some(dom) = self.dom.as_mut() else { return false };
        match dom.history.back() {
            Some(state) => {
                self.later.push(Later::PopState(state));
                true
            }
            None => false,
        }
    }

    /// Nodes out of the page past `DETACHED_KEEP`: the ones out the longest let go, down to half of it.
    pub(super) fn collect(&mut self) {
        // (The turn's subtrees matched first: the ones it took out of the page are among the nodes let go.)
        self.settle();
        let Some(dom) = self.dom.as_mut() else { return };
        dom.turn += 1;
        if self.nodes.len() < dom.live_at + DETACHED_KEEP {
            return;
        }
        let drawn_on = self.web_canvases();
        let mut live: IdSet<i32> = IdSet::default();
        let mut stack: Vec<i32> = self.page_top().into_iter().collect();
        // (A canvas made to draw on, never put in the page: what the page shows may come from its context.)
        stack.extend(drawn_on.into_iter().map(|c| self.top_of(c)));
        stack.extend(self.dom.as_ref().expect("a page script's world").templates.iter().filter(|(t, _)| self.nodes.contains_key(t)).map(|(_, &f)| f));
        while let Some(n) = stack.pop() {
            if live.insert(n)
                && let Some(node) = self.nodes.get(&n)
            {
                stack.extend(node.children.iter().copied());
            }
        }
        let dom = self.dom.as_ref().expect("a page script's world");
        let mut roots: Vec<(u64, i32)> = self
            .nodes
            .iter()
            .filter(|(id, n)| n.parent.is_none() && !live.contains(id))
            .map(|(&id, _)| (dom.detached.get(&id).copied().unwrap_or(0), id))
            .collect();
        roots.sort_unstable();
        let mut out = self.nodes.len() - live.len();
        let mut dead = Vec::new();
        for (_, r) in roots {
            if out <= DETACHED_KEEP / 2 {
                break;
            }
            for n in self.subtree(r) {
                if let Some(node) = self.nodes.remove(&n) {
                    out -= 1;
                    if let super::Alias::Took(h) = node.alias
                        && self.took.get(&h) == Some(&n)
                    {
                        self.took.remove(&h);
                    }
                    dead.push(node);
                }
                let dom = self.dom();
                dom.values.remove(&n);
                dom.checked.remove(&n);
                dom.detached.remove(&n);
                dom.templates.remove(&n);
                if let Some(list) = dom.listeners.remove(&handle(n)) {
                    dom.registrations -= list.len();
                    for (_, l) in list {
                        dom.unname(l);
                    }
                }
                self.web_forgets(n);
            }
        }
        self.dom().live_at = live.len();
        // (The nodes let go freed on a thread of their own: a page that builds its 57,000 nodes again at each hover had
        // the main thread free them, a quarter of a million blocks, before the hover could be drawn.)
        if dead.len() >= DETACHED_KEEP {
            let _ = std::thread::Builder::new().name("froglet-collect".into()).spawn(move || drop(dead));
        }
        // (The tables given back once they are far larger than what they hold and the next collection's worth: they grew
        // to the bound. Not each time: a page that builds itself again at each turn grows them back at once.)
        let room = self.nodes.len() + DETACHED_KEEP;
        if self.nodes.capacity() > 4 * room {
            self.nodes.shrink_to(2 * room);
        }
        let dom = self.dom();
        if dom.detached.capacity() > 4 * (dom.detached.len() + DETACHED_KEEP) {
            dom.detached.shrink_to(2 * (dom.detached.len() + DETACHED_KEEP));
        }
        dom.values.shrink_to(dom.values.len());
        self.forget_unnamed();
    }

    /// The listener indices nothing names any more let go in the library, when no call into it is open.
    fn forget_unnamed(&mut self) {
        let Some(dom) = self.dom.as_mut() else { return };
        if dom.open > 0 || dom.unnamed.is_empty() {
            return;
        }
        let unnamed = std::mem::take(&mut dom.unnamed);
        let Some(forget) = self.lib.dom_forget else { return };
        for l in unnamed {
            // Named again since (the page gave the same function anew): kept.
            if self.dom().named.contains_key(&l) {
                continue;
            }
            self.dom().forgotten += 1;
            // SAFETY: the runtime the library made; no call into it open. A failure (an index it does not hold) has
            // nothing to undo.
            unsafe { forget(self.rt, l) };
        }
    }

    /// The page's tree as the web build's tests write it (mini-dom.mjs's `serialize`): one line per node, indented by
    /// depth; elements as `<name a="v" ...>`, texts with their whitespace runs as one space (trimmed, the blank ones
    /// left out), a template's content under `#content`. For the differential tests.
    #[doc(hidden)]
    pub fn dom_dump(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(root) = self.root {
            self.dump(root, 0, &mut out);
        }
        out
    }

    fn dump(&self, e: i32, depth: usize, out: &mut Vec<String>) {
        let Some(node) = self.nodes.get(&e) else { return };
        let pad = "  ".repeat(depth);
        let Some(tag) = &node.tag else {
            let text = node.text.as_deref().unwrap_or("").split(is_space).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
            if !text.is_empty() {
                out.push(format!("{pad}{}", json::quote(&text)));
            }
            return;
        };
        let escape = |v: &str| v.replace('&', "&amp;").replace('"', "&quot;").replace('\u{a0}', "&nbsp;");
        let attrs: String = node.attrs.iter().map(|(k, v)| format!(" {k}=\"{}\"", escape(v))).collect();
        out.push(format!("{pad}<{tag}{attrs}>"));
        if tag == "script" || tag == "style" {
            return;
        }
        if tag == "template" {
            out.push(format!("{pad}  #content"));
            let content = self.dom.as_ref().and_then(|d| d.templates.get(&e)).copied().unwrap_or(e);
            for &c in &self.nodes.get(&content).map(|n| n.children.clone()).unwrap_or_default() {
                self.dump(c, depth + 2, out);
            }
            return;
        }
        for &c in &node.children {
            self.dump(c, depth + 1, out);
        }
    }

    /// The first element of the page the selector matches: for the differential tests.
    #[doc(hidden)]
    pub fn dom_select(&self, selector: &str) -> Option<i32> {
        let top = self.page_top()?;
        self.query(top, selector, false).ok()?.first().copied()
    }

    /// What a page script's host keeps for it, counted: for the tests that bound it over a long session (each count
    /// must stop growing however many gestures there were).
    #[doc(hidden)]
    pub fn dom_counts(&self) -> Vec<(&'static str, usize)> {
        let mut out = vec![
            ("nodes", self.nodes.len()),
            ("in the page", self.page_top().map_or(0, |t| self.subtree(t).len())),
            ("html ids", self.by_html_id.len().max(self.html_id.len())),
            ("handlers", self.handlers.len()),
            ("timers", self.timers.len() + self.later.len()),
            ("record bytes", self.records.len()),
        ];
        if let Some(d) = self.dom.as_ref() {
            out.extend([
                ("listener targets", d.listeners.len()),
                ("listeners", d.registrations),
                ("message listeners", d.messages.len()),
                ("timer listeners", d.timer_listeners.len()),
                ("functions named", d.named.len()),
                ("events", d.events.len()),
                ("templates", d.templates.len()),
                ("values", d.values.len() + d.checked.len()),
                ("detached", d.detached.len()),
            ]);
        }
        out
    }
}

/// Selectors, the subset a page script's host matches: `*`, a type, `#id`, `.class`, `[name]`, `[name=v]` (and `~=`,
/// `|=`, `^=`, `$=`, `*=`, with ` i`), `:first-child`, `:last-child`, `:only-child`, `:empty`, `:checked`,
/// `:disabled`, `:enabled`, `:not(...)` of compounds; the descendant, child (`>`), next (`+`) and later (`~`) sibling
/// combinators; lists (`,`). Anything else is refused (FLET3305), where a browser would match more.
mod selectors {
    use super::{FrogletWorld, MAX_DOM_WORK, MAX_SELECTOR, is_space};
    use std::borrow::Cow;
    use std::cell::Cell;
    pub struct Selector(Vec<Complex>);

    struct Complex(Vec<(Compound, char)>);

    #[derive(Default)]
    struct Compound {
        tag: Option<String>,
        ids: Vec<String>,
        classes: Vec<String>,
        attrs: Vec<(String, Option<(String, String, bool)>)>,
        pseudos: Vec<Pseudo>,
    }

    enum Pseudo {
        FirstChild,
        LastChild,
        OnlyChild,
        Empty,
        Checked,
        Disabled,
        Enabled,
        Not(Vec<Compound>),
    }

    struct Reader<'a> {
        s: &'a [u8],
        at: usize,
    }

    impl Reader<'_> {
        fn peek(&self) -> Option<u8> {
            self.s.get(self.at).copied()
        }
        fn spaces(&mut self) -> bool {
            let start = self.at;
            while self.peek().is_some_and(|c| is_space(c as char)) {
                self.at += 1;
            }
            self.at > start
        }
        fn ident(&mut self) -> Option<String> {
            let start = self.at;
            while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_' || c >= 0x80) {
                self.at += 1;
            }
            (self.at > start).then(|| String::from_utf8_lossy(&self.s[start..self.at]).into_owned())
        }
        fn value(&mut self) -> Option<String> {
            match self.peek()? {
                q @ (b'"' | b'\'') => {
                    self.at += 1;
                    let start = self.at;
                    while self.peek().is_some_and(|c| c != q) {
                        if self.peek() == Some(b'\\') {
                            return None;
                        }
                        self.at += 1;
                    }
                    let v = String::from_utf8_lossy(&self.s[start..self.at]).into_owned();
                    self.at += 1;
                    (self.at <= self.s.len()).then_some(v)
                }
                _ => self.ident(),
            }
        }
    }

    pub fn parse(text: &str) -> Result<Selector, String> {
        let bad = || format!("'{}' is not a selector this page's host matches.", super::short(text));
        if text.len() > MAX_SELECTOR {
            return Err(format!("A selector is {MAX_SELECTOR} bytes at most."));
        }
        let mut r = Reader { s: text.as_bytes(), at: 0 };
        let mut list = Vec::new();
        loop {
            r.spaces();
            let mut parts: Vec<(Compound, char)> = Vec::new();
            let mut combinator = ' ';
            loop {
                let compound = compound(&mut r, 0).ok_or_else(bad)?;
                parts.push((compound, combinator));
                let spaced = r.spaces();
                match r.peek() {
                    Some(c @ (b'>' | b'+' | b'~')) => {
                        r.at += 1;
                        r.spaces();
                        combinator = c as char;
                    }
                    Some(b',') | None => break,
                    Some(_) if spaced => combinator = ' ',
                    Some(_) => return Err(bad()),
                }
                if parts.len() > 64 {
                    return Err(bad());
                }
            }
            list.push(Complex(parts));
            match r.peek() {
                Some(b',') => r.at += 1,
                None => break,
                Some(_) => return Err(bad()),
            }
        }
        Ok(Selector(list))
    }

    fn compound(r: &mut Reader, depth: usize) -> Option<Compound> {
        let mut c = Compound::default();
        let start = r.at;
        if r.peek() == Some(b'*') {
            r.at += 1;
        } else if r.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            c.tag = Some(r.ident()?.to_ascii_lowercase());
        }
        loop {
            match r.peek() {
                Some(b'#') => {
                    r.at += 1;
                    c.ids.push(r.ident()?);
                }
                Some(b'.') => {
                    r.at += 1;
                    c.classes.push(r.ident()?);
                }
                Some(b'[') => {
                    r.at += 1;
                    r.spaces();
                    let name = r.ident()?.to_ascii_lowercase();
                    r.spaces();
                    let test = match r.peek()? {
                        b']' => None,
                        op => {
                            let op = if op == b'=' {
                                r.at += 1;
                                "=".to_string()
                            } else {
                                if !matches!(op, b'~' | b'|' | b'^' | b'$' | b'*') || r.s.get(r.at + 1) != Some(&b'=') {
                                    return None;
                                }
                                r.at += 2;
                                format!("{}=", op as char)
                            };
                            r.spaces();
                            let value = r.value()?;
                            r.spaces();
                            let ci = if matches!(r.peek(), Some(b'i' | b'I')) {
                                r.at += 1;
                                r.spaces();
                                true
                            } else {
                                false
                            };
                            Some((op, value, ci))
                        }
                    };
                    if r.peek()? != b']' {
                        return None;
                    }
                    r.at += 1;
                    c.attrs.push((name, test));
                }
                Some(b':') => {
                    r.at += 1;
                    let name = r.ident()?.to_ascii_lowercase();
                    c.pseudos.push(match name.as_str() {
                        "first-child" => Pseudo::FirstChild,
                        "last-child" => Pseudo::LastChild,
                        "only-child" => Pseudo::OnlyChild,
                        "empty" => Pseudo::Empty,
                        "checked" => Pseudo::Checked,
                        "disabled" => Pseudo::Disabled,
                        "enabled" => Pseudo::Enabled,
                        "not" if depth == 0 => {
                            if r.peek()? != b'(' {
                                return None;
                            }
                            r.at += 1;
                            let mut inner = Vec::new();
                            loop {
                                r.spaces();
                                inner.push(compound(r, depth + 1)?);
                                r.spaces();
                                match r.peek()? {
                                    b',' => r.at += 1,
                                    b')' => break,
                                    _ => return None,
                                }
                            }
                            r.at += 1;
                            Pseudo::Not(inner)
                        }
                        _ => return None,
                    });
                }
                _ => break,
            }
        }
        (r.at > start).then_some(c)
    }

    pub fn matches(world: &FrogletWorld, selector: &Selector, e: i32, steps: &Cell<u64>) -> bool {
        selector.0.iter().any(|cx| complex(world, cx, cx.0.len() - 1, e, steps))
    }

    fn complex(world: &FrogletWorld, cx: &Complex, i: usize, e: i32, steps: &Cell<u64>) -> bool {
        steps.set(steps.get() + 1);
        if steps.get() > MAX_DOM_WORK || !compound_matches(world, &cx.0[i].0, e) {
            return false;
        }
        if i == 0 {
            return true;
        }
        match cx.0[i].1 {
            '>' => world.parent_element(e).is_some_and(|p| complex(world, cx, i - 1, p, steps)),
            '+' => world.sibling_element(e, -1).is_some_and(|p| complex(world, cx, i - 1, p, steps)),
            '~' => {
                let mut at = world.sibling_element(e, -1);
                while let Some(s) = at {
                    if complex(world, cx, i - 1, s, steps) {
                        return true;
                    }
                    at = world.sibling_element(s, -1);
                }
                false
            }
            _ => {
                let mut at = world.parent_element(e);
                while let Some(p) = at {
                    if complex(world, cx, i - 1, p, steps) {
                        return true;
                    }
                    at = world.parent_element(p);
                }
                false
            }
        }
    }

    fn compound_matches(world: &FrogletWorld, c: &Compound, e: i32) -> bool {
        // (The node found once: a page that asks for its elements at each picture has each of its nodes asked here.)
        let Some(node) = world.nodes.get(&e) else { return false };
        let attr = |name: &str| node.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        if let Some(tag) = &c.tag
            && !node.tag.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(tag))
        {
            return false;
        }
        if c.ids.iter().any(|id| attr("id") != Some(id.as_str())) {
            return false;
        }
        if !c.classes.is_empty() {
            let class = attr("class").unwrap_or("");
            if !c.classes.iter().all(|k| class.split(is_space).any(|t| t == k)) {
                return false;
            }
        }
        for (name, test) in &c.attrs {
            let Some(v) = attr(name) else { return false };
            let Some((op, want, ci)) = test else { continue };
            let (v, want) = if *ci { (Cow::Owned(v.to_lowercase()), Cow::Owned(want.to_lowercase())) } else { (Cow::Borrowed(v), Cow::Borrowed(want.as_str())) };
            let (v, want) = (&*v, &*want);
            let ok = match op.as_str() {
                "=" => v == want,
                "~=" => !want.is_empty() && v.split(is_space).any(|t| t == want),
                "|=" => v.strip_prefix(want).is_some_and(|rest| rest.is_empty() || rest.starts_with('-')),
                "^=" => !want.is_empty() && v.starts_with(want),
                "$=" => !want.is_empty() && v.ends_with(want),
                _ => !want.is_empty() && v.contains(want),
            };
            if !ok {
                return false;
            }
        }
        for p in &c.pseudos {
            let ok = match p {
                Pseudo::FirstChild => world.parent_element(e).is_some() && world.sibling_element(e, -1).is_none(),
                Pseudo::LastChild => world.parent_element(e).is_some() && world.sibling_element(e, 1).is_none(),
                Pseudo::OnlyChild => {
                    world.parent_element(e).is_some() && world.sibling_element(e, -1).is_none() && world.sibling_element(e, 1).is_none()
                }
                Pseudo::Empty => world.nodes.get(&e).is_some_and(|n| {
                    n.children.iter().all(|c| world.nodes.get(c).is_some_and(|x| x.tag.is_none() && x.text.as_deref().unwrap_or("").is_empty()))
                }),
                Pseudo::Checked => world.dom.as_ref().and_then(|d| d.checked.get(&e).copied()).unwrap_or_else(|| world.attr(e, "checked").is_some()),
                Pseudo::Disabled => world.attr(e, "disabled").is_some(),
                Pseudo::Enabled => world.attr(e, "disabled").is_none(),
                Pseudo::Not(inner) => !inner.iter().any(|c| compound_matches(world, c, e)),
            };
            if !ok {
                return false;
            }
        }
        true
    }
}

/// dataset's name of a data-* attribute (the web build's `dn`): `rowId` is `data-row-id`; a hyphen before a lower-case
/// letter is refused, as the web refuses it.
fn dataset_attribute(name: &str) -> Result<String, String> {
    let bytes = name.as_bytes();
    if bytes.windows(2).any(|w| w[0] == b'-' && w[1].is_ascii_lowercase()) {
        return Err(format!("'{}' is not a dataset name (a hyphen before a lower-case letter).", short(name)));
    }
    let mut out = String::with_capacity(name.len() + 8);
    out.push_str("data-");
    for c in name.chars() {
        if c.is_ascii_uppercase() {
            out.push('-');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

/// A value dom.bind reads from its JSON text, as the web build's reader (`$fj`) keeps it: a number's text as written,
/// an object's members in the text's order (a repeated name keeps its first place and its last value).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BindValue {
    Null,
    Bool(bool),
    Number(String),
    Text(String),
    Array(Vec<BindValue>),
    Object(Vec<(String, BindValue)>),
}

/// The value of bind's JSON text, or None when it is not JSON (or nests past 256 levels).
pub(crate) fn bind_json(text: &str) -> Option<BindValue> {
    let mut r = BindReader { s: text.as_bytes(), at: 0 };
    let v = r.value(1)?;
    r.ws();
    (r.at == r.s.len()).then_some(v)
}

struct BindReader<'a> {
    s: &'a [u8],
    at: usize,
}

impl BindReader<'_> {
    fn ws(&mut self) {
        while matches!(self.s.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.at).copied()
    }

    fn value(&mut self, depth: usize) -> Option<BindValue> {
        if depth > 256 {
            return None;
        }
        self.ws();
        match self.peek()? {
            b'{' => {
                self.at += 1;
                let mut members: Vec<(String, BindValue)> = Vec::new();
                let mut index: HashMap<String, usize> = HashMap::new();
                self.ws();
                if self.peek() == Some(b'}') {
                    self.at += 1;
                    return Some(BindValue::Object(members));
                }
                loop {
                    self.ws();
                    if self.peek() != Some(b'"') {
                        return None;
                    }
                    let name = self.string()?;
                    self.ws();
                    if self.peek() != Some(b':') {
                        return None;
                    }
                    self.at += 1;
                    let v = self.value(depth + 1)?;
                    match index.get(&name) {
                        Some(&at) => members[at].1 = v,
                        None => {
                            index.insert(name.clone(), members.len());
                            members.push((name, v));
                        }
                    }
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {
                            self.at += 1;
                            return Some(BindValue::Object(members));
                        }
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                self.ws();
                if self.peek() == Some(b']') {
                    self.at += 1;
                    return Some(BindValue::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.ws();
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b']') => {
                            self.at += 1;
                            return Some(BindValue::Array(items));
                        }
                        _ => return None,
                    }
                }
            }
            b'"' => self.string().map(BindValue::Text),
            _ if self.s[self.at..].starts_with(b"true") => {
                self.at += 4;
                Some(BindValue::Bool(true))
            }
            _ if self.s[self.at..].starts_with(b"false") => {
                self.at += 5;
                Some(BindValue::Bool(false))
            }
            _ if self.s[self.at..].starts_with(b"null") => {
                self.at += 4;
                Some(BindValue::Null)
            }
            _ => self.number(),
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - start
    }

    fn number(&mut self) -> Option<BindValue> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek() {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if self.digits() == 0 {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if self.digits() == 0 {
                return None;
            }
        }
        std::str::from_utf8(&self.s[start..self.at]).ok().map(|t| BindValue::Number(t.to_string()))
    }

    fn hex4(&mut self) -> Option<u32> {
        let h = self.s.get(self.at..self.at + 4)?;
        let v = u32::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()?;
        if !h.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        self.at += 4;
        Some(v)
    }

    /// A string (the reader is on its quote); a lone \u surrogate is read as U+FFFD, as the web build reads it.
    fn string(&mut self) -> Option<String> {
        self.at += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = self.peek()?;
            match c {
                b'"' => {
                    self.at += 1;
                    return String::from_utf8(out).ok();
                }
                0..=0x1f => return None,
                b'\\' => {
                    let e = *self.s.get(self.at + 1)?;
                    self.at += 2;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let u = self.hex4()?;
                            if (0xd800..=0xdbff).contains(&u) {
                                let low = (self.s.get(self.at..self.at + 2) == Some(b"\\u"))
                                    .then(|| {
                                        let save = self.at;
                                        self.at += 2;
                                        match self.hex4() {
                                            Some(l) if (0xdc00..=0xdfff).contains(&l) => Some(l),
                                            _ => {
                                                self.at = save;
                                                None
                                            }
                                        }
                                    })
                                    .flatten();
                                match low {
                                    Some(l) => char::from_u32(0x10000 + ((u - 0xd800) << 10) + (l - 0xdc00)).unwrap_or('\u{fffd}'),
                                    None => '\u{fffd}',
                                }
                            } else {
                                char::from_u32(u).unwrap_or('\u{fffd}')
                            }
                        }
                        _ => return None,
                    };
                    let mut buffer = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                }
                _ => {
                    out.push(c);
                    self.at += 1;
                }
            }
        }
    }
}

/// The member a binding names: a name, or a dotted path through objects; None when it is not there.
fn bind_look<'v>(value: &'v BindValue, path: &str) -> Option<&'v BindValue> {
    let mut at = value;
    for part in path.split('.') {
        let BindValue::Object(members) = at else { return None };
        at = &members.iter().find(|(k, _)| k == part)?.1;
    }
    Some(at)
}

/// Whether a binding's value counts as there: anything but null (or missing) and false.
fn bind_on(value: Option<&BindValue>) -> bool {
    !matches!(value, None | Some(BindValue::Null) | Some(BindValue::Bool(false)))
}

/// A binding's value as text: a String as it is, a number as written, true and false, "" for null; an array or an
/// object as JSON, as JSON.stringify writes it.
fn bind_show(value: Option<&BindValue>) -> String {
    match value {
        None | Some(BindValue::Null) => String::new(),
        Some(BindValue::Text(s)) => s.clone(),
        Some(v) => {
            let mut out = String::new();
            bind_write(v, &mut out);
            out
        }
    }
}

fn bind_write(value: &BindValue, out: &mut String) {
    match value {
        BindValue::Null => out.push_str("null"),
        BindValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        BindValue::Number(t) => out.push_str(t),
        BindValue::Text(s) => {
            out.push('"');
            for c in s.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\u{8}' => out.push_str("\\b"),
                    '\u{c}' => out.push_str("\\f"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        BindValue::Array(items) => {
            out.push('[');
            for (i, v) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                bind_write(v, out);
            }
            out.push(']');
        }
        BindValue::Object(members) => {
            out.push('{');
            for (i, (k, v)) in members.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                bind_write(&BindValue::Text(k.clone()), out);
                out.push(':');
                bind_write(v, out);
            }
            out.push('}');
        }
    }
}

/// A member of a DOMRect (op 142 left, 143 top, 144 width, 145 height, 146 right, 147 bottom) from a box's layout
/// (`layout_of`: the drawn box at 26 to 29), rounded to whole pixels; 0 without a layout.
fn drawn_rect_value(layout: &[f64], op: u32) -> i64 {
    let Some(&[x, y, w, h]) = layout.get(26..30) else { return 0 };
    let v = match op {
        142 => x,
        143 => y,
        144 => w,
        145 => h,
        146 => x + w,
        _ => y + h,
    };
    if v.is_finite() { v.round() as i64 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// A property set again is written where it was said, as the whole style written anew would have it.
    #[test]
    fn a_value_set_again_is_put_in_its_place() {
        let slow = |style: &str, name: &str, value: &str| {
            let mut map: Vec<(String, String)> = Vec::new();
            for part in style.split(';') {
                if let Some(i) = part.find(':').filter(|i| *i > 0) {
                    let (k, v) = (part[..i].trim().to_string(), part[i + 1..].trim().to_string());
                    match map.iter_mut().find(|(n, _)| *n == k) {
                        Some(entry) => entry.1 = v,
                        None => map.push((k, v)),
                    }
                }
            }
            map.iter_mut().find(|(k, _)| k == name)?.1 = value.to_string();
            Some(map.iter().map(|(k, v)| format!("{k}: {v};")).collect::<Vec<_>>().join(" "))
        };
        for (style, plain) in [
            ("transform: translate(1px,2px);", true),
            ("color: red; transform: scale(2); opacity: .5;", true),
            ("--a: ; transform: x; b: url(http://a/b);", true),
            ("transform: a", false),
            ("transform:a;", false),
            ("transform: a; ", false),
            ("transform: a;  color: b;", false),
            ("transform: a;color: b;", false),
            ("transform: a; transform: b;", false),
            ("color: a; color: b; transform: c;", false),
            ("b: url(data:a;b,c); transform: d;", false),
            (" transform: a;", false),
            ("transform:  a;", false),
            ("transform : a;", false),
            ("color: red;", false),
            ("", false),
            (";", false),
        ] {
            for value in ["translate(3.5px,4px)", "", "a; b: c", " d "] {
                let quick = super::with_value(style, "transform", value);
                assert_eq!(quick.is_some(), plain, "{style}");
                assert!(quick.is_none() || quick == slow(style, "transform", value), "{style} {value}: {quick:?}");
            }
        }
    }

    #[test]
    fn attributes_are_checked_as_the_web_build_checks_them() {
        for (name, value) in [
            ("onclick", "x"),
            ("ONload", "x"),
            ("srcdoc", "<p>"),
            ("href", "javascript:alert(1)"),
            ("href", " java\tscript:alert(1)"),
            ("xlink:href", "JAVASCRIPT:x"),
            ("src", "data:text/html,<script>"),
            ("src", "data:image/svg+xml,<svg>"),
            ("srcset", "a.png 1x, javascript:x 2x"),
            ("action", "vbscript:x"),
            ("style", "background: url(javascript:x)"),
            ("style", "width: expression (alert(1))"),
            ("style", "behavior : url(x.htc)"),
            ("style", "background: url(VBScript:x)"),
            ("style", "-MOZ-binding: url(x.xml#b)"),
            ("1a", "x"),
            ("a b", "x"),
        ] {
            assert!(check_attribute(name, value).is_err(), "{name}={value} was let through");
        }
        for (name, value) in [
            ("class", "a b"),
            ("href", "https://example.com/"),
            ("src", "data:image/png;base64,AAAA"),
            ("data-on-click", "x"),
            ("style", "color: teal;"),
            ("title", "javascript: is a word here"),
        ] {
            assert!(check_attribute(name, value).is_ok(), "{name}={value} was refused");
        }
    }

    #[test]
    fn css_property_names_are_plain() {
        assert!(css_property("color") && css_property("--accent") && css_property("-webkit-box-flex"));
        assert!(!css_property("color: red; x") && !css_property("") && !css_property("a;b") && !css_property("--"));
    }

    // ───────────── the host driven directly: a library of nothing, the calls made as its C would make them ─────────────

    use super::super::{FletString, Library};
    use crate::scripts::JsWorld;
    use std::ffi::c_char;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    unsafe extern "C" fn create(rt: *mut *mut c_void) -> i32 {
        // SAFETY: where the world asks its runtime written.
        unsafe { *rt = 8 as *mut c_void };
        0
    }
    unsafe extern "C" fn destroy(_: *mut c_void) {}
    unsafe extern "C" fn error(_: *const c_void) -> *const c_char {
        c"".as_ptr()
    }
    unsafe extern "C" fn free(_: *mut FletString) {}
    unsafe extern "C" fn start(_: *mut c_void, _: *mut FletString) -> i32 {
        0
    }
    unsafe extern "C" fn start_void(_: *mut c_void) -> i32 {
        0
    }
    unsafe extern "C" fn attach(_: *mut c_void, _: Option<HostFn>, _: *mut c_void) -> i32 {
        0
    }
    unsafe extern "C" fn dispatch(_: *mut c_void, _: i64, _: i64) -> i32 {
        0
    }
    unsafe extern "C" fn message(_: *mut c_void, _: i64, _: *const u8, _: usize, _: *const u8, _: usize) -> i32 {
        0
    }

    fn library() -> &'static Library {
        library_with(None)
    }

    fn library_with(dom_forget: Option<ForgetFn>) -> &'static Library {
        Box::leak(Box::new(Library { dom_forget, ..library_parts() }))
    }

    fn library_parts() -> Library {
        Library {
            path: PathBuf::new(),
            create,
            destroy,
            error_code: error,
            error_message: error,
            free,
            start,
            handle: None,
            handle_event: None,
            timer: None,
            message: None,
            dom_attach: Some(attach),
            dom_dispatch: Some(dispatch),
            dom_message: Some(message),
            dom_forget: None,
            start_void: Some(start_void),
            debug_live_cells: None,
            memory_collect: None,
            open_bytecode: None,
            in_use: AtomicBool::new(true),
            load_time: Duration::ZERO,
        }
    }

    fn world(load: &str) -> FrogletWorld {
        let mut w = FrogletWorld::from_parts(library(), 8 as *mut c_void, Duration::ZERO);
        w.call("__lily_load", load).unwrap();
        w
    }

    /// What the host answered: status, value, text (the refusal's too), nodes.
    type Reply = (i32, i64, Option<String>, Vec<i64>);

    fn ask(w: &mut FrogletWorld, op: u32, node: i64, other: i64, number: i64, t1: Option<&[u8]>, t2: Option<&[u8]>) -> Reply {
        if let Some(d) = w.dom.as_ref() {
            d.work.set(0);
        }
        let call = DomCall {
            op,
            reserved: 0,
            node,
            other,
            number,
            text: t1.map_or(std::ptr::null(), <[u8]>::as_ptr),
            text_length: t1.map_or(0, <[u8]>::len),
            text2: t2.map_or(std::ptr::null(), <[u8]>::as_ptr),
            text2_length: t2.map_or(0, <[u8]>::len),
        };
        let mut r = DomResult { status: -1, has_text: 0, value: 0, text: std::ptr::null(), text_length: 0, nodes: std::ptr::null(), node_count: 0 };
        // SAFETY: the world, not otherwise borrowed for the call; the call and result are this function's.
        unsafe { dom_host((w as *mut FrogletWorld).cast(), &call, &mut r) };
        let bytes = if r.text.is_null() {
            &[][..]
        } else {
            // SAFETY: what the host answered, alive until its next answer.
            unsafe { std::slice::from_raw_parts(r.text, r.text_length) }
        };
        let text = (r.has_text != 0 || r.status != 0).then(|| String::from_utf8_lossy(bytes).into_owned());
        // SAFETY: as above.
        let nodes = if r.nodes.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(r.nodes, r.node_count) }.to_vec() };
        (r.status, r.value, text, nodes)
    }

    fn t(text: &str) -> Option<&[u8]> {
        Some(text.as_bytes())
    }

    mod media;
    #[cfg(feature = "webgl")]
    mod webgl;

    #[test]
    fn resize_styles_keep_the_last_box_and_respect_batch_boundaries() {
        let mut w = world(PAGE);
        let id = handle(7);
        let _ = w.take_records();
        for (k, v) in [("left", "1px"), ("width", "20px"), ("width", "30px")] {
            assert_eq!(ask(&mut w, 110, id, 0, 0, t(k), t(v)).0, 0);
        }
        assert_eq!(ask(&mut w, 112, id, 0, 0, t("width"), None).2.as_deref(), Some("30px"));
        let changes = w.take_records().unwrap();
        assert_eq!(changes.len(), 1);
        assert!(crate::record::to_json_list(&changes).contains("left: 1px; width: 30px;"));
        ask(&mut w, 110, id, 0, 0, t("width"), t("30px"));
        assert!(w.take_records().unwrap().is_empty());
        ask(&mut w, 110, id, 0, 0, t("width"), t("40px"));
        ask(&mut w, 48, id, 0, 0, t("title"), t("new"));
        ask(&mut w, 110, id, 0, 0, t("width"), t("50px"));
        assert_eq!(w.take_records().unwrap().len(), 3);
    }

    /// The worst page's build (H:\lf-build\worst: 3,000 rows of 7 nodes, 3,000 lines of 13) made through the host's
    /// page calls three times, the second and third in place of the first, each call timed by op: what the host takes
    /// for one hover's page calls. `cargo test --release --lib -- --ignored --nocapture worst_build`.
    #[test]
    #[ignore]
    fn worst_build_page_calls_timed() {
        let mut w = world(PAGE);
        let body = ask(&mut w, 14, DOCUMENT, 0, 0, None, None).1;
        for id in ["side", "main"] {
            let d = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None).1;
            ask(&mut w, 48, d, 0, 0, t("id"), t(id));
            ask(&mut w, 52, body, d, 0, None, None);
        }
        let _ = w.take_records();
        let classes = |i: usize, selected: usize| {
            let mut out = String::from("row");
            for k in 0..12 {
                out += &format!(" u{}", (i * 7 + k * 131) % 3000);
            }
            if i == selected {
                out += " sel";
            }
            out
        };
        let mut listener = 1i64;
        for round in 0..3 {
            let mut times: Vec<(u64, Duration)> = vec![(0, Duration::ZERO); 64];
            let mut op = |w: &mut FrogletWorld, op: u32, node: i64, other: i64, t1: Option<&[u8]>, t2: Option<&[u8]>| {
                let at = std::time::Instant::now();
                let r = ask(w, op, node, other, -1, t1, t2);
                times[op as usize].0 += 1;
                times[op as usize].1 += at.elapsed();
                assert_eq!(r.0, 0, "op {op}: {:?}", r.2);
                r.1
            };
            let started = std::time::Instant::now();
            let selected = round;
            let side = op(&mut w, 10, DOCUMENT, 0, t("side"), None);
            let main = op(&mut w, 10, DOCUMENT, 0, t("main"), None);
            let list = op(&mut w, 13, DOCUMENT, -1, t("div"), None);
            op(&mut w, 45, list, 0, t("list"), None);
            for i in 0..3000 {
                let r = op(&mut w, 13, DOCUMENT, -1, t("div"), None);
                op(&mut w, 45, r, 0, Some(classes(i, selected).as_bytes()), None);
                let style = format!("padding:2px 6px;border-bottom:1px solid #8884;color:{}", if i == selected { "#fff" } else { "#ccc" });
                op(&mut w, 48, r, 0, t("style"), Some(style.as_bytes()));
                let svg = op(&mut w, 13, DOCUMENT, -1, t("svg"), None);
                op(&mut w, 48, svg, 0, t("viewBox"), t("0 0 16 16"));
                op(&mut w, 48, svg, 0, t("width"), t("14"));
                op(&mut w, 48, svg, 0, t("height"), t("14"));
                let path = op(&mut w, 13, DOCUMENT, -1, t("path"), None);
                op(&mut w, 48, path, 0, t("d"), t("M2 2h12v12H2z M5 5l6 6 M11 5l-6 6"));
                op(&mut w, 48, path, 0, t("stroke"), t("currentColor"));
                op(&mut w, 48, path, 0, t("fill"), t("none"));
                op(&mut w, 52, svg, path, None, None);
                op(&mut w, 52, r, svg, None, None);
                let name = op(&mut w, 13, DOCUMENT, -1, t("span"), None);
                op(&mut w, 41, name, 0, Some(format!("item {i} of the list").as_bytes()), None);
                op(&mut w, 52, r, name, None, None);
                let badge = op(&mut w, 13, DOCUMENT, -1, t("span"), None);
                op(&mut w, 48, badge, 0, t("style"), t("margin-left:auto;font-size:11px;opacity:.7"));
                op(&mut w, 41, badge, 0, Some(((i * 37) % 101).to_string().as_bytes()), None);
                op(&mut w, 52, r, badge, None, None);
                for kind in ["pointermove", "click"] {
                    op(&mut w, 30, r, listener, t(kind), None);
                    listener += 1;
                }
                op(&mut w, 52, list, r, None, None);
            }
            op(&mut w, 55, side, 0, None, None);
            op(&mut w, 52, side, list, None, None);
            op(&mut w, 55, main, 0, None, None);
            let title = op(&mut w, 13, DOCUMENT, -1, t("h2"), None);
            op(&mut w, 41, title, 0, Some(format!("selected {selected}, clicks {round}").as_bytes()), None);
            op(&mut w, 52, main, title, None, None);
            let pre = op(&mut w, 13, DOCUMENT, -1, t("pre"), None);
            for l in 0..3000 {
                let line = op(&mut w, 13, DOCUMENT, -1, t("div"), None);
                op(&mut w, 45, line, 0, Some(classes(l + 1, selected).as_bytes()), None);
                for k in 0..6 {
                    let s = op(&mut w, 13, DOCUMENT, -1, t("span"), None);
                    let color = format!("color:#{}", if (l + k) % 2 == 0 { "9cf" } else { "fc9" });
                    op(&mut w, 48, s, 0, t("style"), Some(color.as_bytes()));
                    op(&mut w, 41, s, 0, Some(format!("word{k} ").as_bytes()), None);
                    op(&mut w, 52, line, s, None, None);
                }
                if l == selected {
                    op(&mut w, 48, line, 0, t("style"), t("background:#553"));
                }
                op(&mut w, 52, pre, line, None, None);
            }
            op(&mut w, 52, main, pre, None, None);
            let calls = started.elapsed();
            let at = std::time::Instant::now();
            let records = w.take_records().map_or(0, |r| r.len());
            let settled = at.elapsed();
            let mut list: Vec<(usize, u64, Duration)> = times.iter().enumerate().filter(|t| t.1.0 > 0).map(|(o, t)| (o, t.0, t.1)).collect();
            list.sort_by_key(|o| std::cmp::Reverse(o.2));
            let ops: Vec<String> = list.iter().map(|&(o, n, d)| format!("op {o} x{n} {:.1} ms", d.as_secs_f64() * 1e3)).collect();
            eprintln!(
                "round {round}: page calls {:.1} ms, records taken {:.1} ms ({records} records): {}",
                calls.as_secs_f64() * 1e3,
                settled.as_secs_f64() * 1e3,
                ops.join(", ")
            );
        }
    }

    /// getElementById (op 10) as a browser answers it, whatever gave the id and wherever the element went: every
    /// answer is also checked against the walk of the page it replaced (`by_id`'s test-only assertion).
    #[test]
    fn get_element_by_id_follows_ids_set_changed_removed_and_moved() {
        let mut w = world(PAGE);
        let by_id = |w: &mut FrogletWorld, id: &str| ask(w, 10, DOCUMENT, 0, 0, t(id), None).1;
        let body = ask(&mut w, 14, DOCUMENT, 0, 0, None, None).1;
        // An id the page came with.
        assert_eq!(by_id(&mut w, "a"), handle(7));
        assert_eq!(by_id(&mut w, "nothing"), 0);
        // An element made with an id: not found before it is in the page, found once it is.
        let made = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None).1;
        assert_eq!(ask(&mut w, 48, made, 0, 0, t("id"), t("m")).0, 0);
        assert_eq!(by_id(&mut w, "m"), 0);
        assert_eq!(ask(&mut w, 52, body, made, 0, None, None).0, 0);
        assert_eq!(by_id(&mut w, "m"), made);
        // Its id changed (the id property, op 43): the old one finds nothing, the new one finds it.
        assert_eq!(ask(&mut w, 43, made, 0, 0, t("n"), None).0, 0);
        assert_eq!(by_id(&mut w, "m"), 0);
        assert_eq!(by_id(&mut w, "n"), made);
        // Two elements of one id: the first in the page's order, also when the second was given it first.
        let early = ask(&mut w, 13, DOCUMENT, -1, -1, t("p"), None).1;
        assert_eq!(ask(&mut w, 48, early, 0, 0, t("id"), t("n")).0, 0);
        assert_eq!(ask(&mut w, 53, body, early, 0, None, None).0, 0);
        assert_eq!(by_id(&mut w, "n"), early);
        // Taken out of the page: the other one again; its id removed: nothing.
        assert_eq!(ask(&mut w, 54, early, 0, 0, None, None).0, 0);
        assert_eq!(by_id(&mut w, "n"), made);
        assert_eq!(ask(&mut w, 49, made, 0, 0, t("id"), None).0, 0);
        assert_eq!(by_id(&mut w, "n"), 0);
        // A deep copy of an element with an id, put in the page: found, the original being out of it.
        assert_eq!(ask(&mut w, 52, body, early, 0, None, None).0, 0);
        let copy = ask(&mut w, 71, early, 0, 1, None, None).1;
        assert_eq!(ask(&mut w, 54, early, 0, 0, None, None).0, 0);
        assert_eq!(ask(&mut w, 52, body, copy, 0, None, None).0, 0);
        assert_eq!(by_id(&mut w, "n"), copy);
    }

    /// A page of 20,000 elements: getElementById asks a few steps of work, not a walk of the page (tadpole's ~400 a
    /// render of its graph went past `MAX_DOM_WORK` on a large file).
    #[test]
    fn get_element_by_id_does_not_walk_a_large_page() {
        let mut w = world(PAGE);
        let body = ask(&mut w, 14, DOCUMENT, 0, 0, None, None).1;
        let mut last = 0;
        for i in 0..20_000 {
            let e = ask(&mut w, 13, DOCUMENT, -1, -1, t("i"), None).1;
            assert_eq!(ask(&mut w, 48, e, 0, 0, t("id"), t(&format!("e{i}"))).0, 0);
            assert_eq!(ask(&mut w, 52, body, e, 0, None, None).0, 0);
            last = e;
        }
        let (status, found, ..) = ask(&mut w, 10, DOCUMENT, 0, 0, t("e19999"), None);
        assert_eq!((status, found), (0, last));
        let work = w.dom.as_ref().unwrap().work.get();
        assert!(work < 100, "getElementById asked {work} steps of work");
    }

    const PAGE: &str = r##"{"document":{"i":0,"t":"#document","a":{},"c":[{"i":1,"t":"html","a":{},"c":[
        {"i":2,"t":"head","a":{},"c":[{"i":3,"t":"title","a":{},"c":[{"i":4,"x":"T"}]},{"i":5,"t":"style","a":{},"r":"p{}"}]},
        {"i":6,"t":"body","a":{},"c":[{"i":7,"t":"div","a":{"id":"a","class":"x y"},"c":[{"i":8,"x":"hello"}]},
        {"i":9,"t":"template","a":{"id":"tpl"},"c":[{"i":10,"t":"li","a":{"class":"item"},"c":[]}]},
        {"i":11,"t":"script","a":{"type":"application/froglet","src":"logic.flet"},"r":""},
        {"i":12,"t":"textarea","a":{},"c":[{"i":13,"x":"typed"}]}]}]}]}}"##;

    thread_local! {
        static FORGOTTEN: std::cell::RefCell<Vec<i64>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn forget(_: *mut c_void, listener: i64) -> i32 {
        FORGOTTEN.with(|f| f.borrow_mut().push(listener));
        0
    }

    fn forgotten() -> Vec<i64> {
        FORGOTTEN.with(|f| std::mem::take(&mut *f.borrow_mut()))
    }

    /// A pump at the time `next` writes finds the timer due, even one a hair past a millisecond (224736.94700000001, one
    /// ulp past what "224736.947" reads as: written .947, the test's pumps never reached it).
    #[test]
    fn a_pump_at_the_time_next_writes_finds_the_timer_due() {
        let mut w = world(PAGE);
        let past = |d: f64| f64::from_bits(d.to_bits() + 1);
        for due in [past(224736.947), 224536.947 + 200.0, 0.1 + 0.2, 1e6 / 3.0, 5.0, past(5.0), past(261136.591)] {
            w.timers = vec![super::super::Timer { id: 1, due, every: None }];
            let written = w.next();
            let at: f64 = written.parse().unwrap();
            assert!(at >= due && at - due < 0.0011, "{due:?} written {written}");
        }
    }

    #[test]
    fn a_marks_empty_detail_is_none() {
        assert_eq!(trace_detail(""), None);
        assert_eq!(trace_detail("cart"), Some("cart"));
    }

    /// Operation 191 (std.project) is refused without the `project` grant, and with it answers only the verbs of its
    /// list (here, those that run nothing; froglet/project.rs's tests run a stand-in frog).
    #[test]
    fn std_project_is_refused_without_the_grant_and_off_its_list() {
        let mut w = world(PAGE);
        let (status, _, text, _) = ask(&mut w, 191, 0, 0, 0, t("available"), t(""));
        assert_ne!(status, 0);
        assert!(text.unwrap().contains("not granted `project`"));
        assert!(!w.project_granted());
        let dir = std::env::temp_dir().join(format!("lilyframe-dom-project-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let frog = dir.join(if cfg!(windows) { "frog.exe" } else { "frog" });
        std::fs::write(&frog, b"").unwrap();
        let access = super::super::project::ProjectAccess::new(&frog, &dir, super::super::project::Mode::New, "", "", None).unwrap();
        w.grant_project(access);
        assert_eq!(ask(&mut w, 191, 0, 0, 0, t("available"), t("")).2.as_deref(), Some("true"));
        let (status, _, text, _) = ask(&mut w, 191, 0, 0, 0, t("run"), t("--version"));
        assert_ne!(status, 0);
        assert!(text.unwrap().contains("no verb"));
        let (status, _, text, _) = ask(&mut w, 191, 0, 0, 0, t("apply"), t("[]"));
        assert_ne!(status, 0);
        assert!(text.unwrap().contains("not for a window"));
        assert!(!w.project_close_requested());
        assert_eq!(ask(&mut w, 191, 0, 0, 0, t("close"), t("")).0, 0);
        assert!(w.project_close_requested());
    }

    /// Operation 192 (std.unbound) is refused without the `unbound` grant, and with it answers its verbs only
    /// (froglet/unbound.rs's tests start a stand-in launcher).
    #[test]
    fn std_unbound_is_refused_without_the_grant_and_off_its_list() {
        let mut w = world(PAGE);
        let (status, _, text, _) = ask(&mut w, 192, 0, 0, 0, t("available"), t(""));
        assert_ne!(status, 0);
        assert!(text.unwrap().contains("not granted `unbound`"));
        assert!(!w.unbound_granted());
        let (status, _, _, _) = ask(&mut w, 192, 0, 0, 0, t("probe"), t("C:/nowhere"));
        assert_ne!(status, 0, "probe is refused too without the grant");
        let dir = std::env::temp_dir().join(format!("lilyframe-dom-unbound-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let launcher = dir.join("unbound-electron.js");
        std::fs::write(&launcher, b"").unwrap();
        let node = dir.join(if cfg!(windows) { "node.exe" } else { "node" });
        std::fs::write(&node, b"").unwrap();
        let access = super::super::unbound::UnboundAccess::new(&launcher, Some(&node)).unwrap();
        w.grant_unbound(access);
        assert!(w.unbound_granted());
        assert_eq!(ask(&mut w, 192, 0, 0, 0, t("available"), t("")).2.as_deref(), Some("true"));
        assert_eq!(ask(&mut w, 192, 0, 0, 0, t("poll"), t("")).2.as_deref(), Some("[]"));
        let (status, _, text, _) = ask(&mut w, 192, 0, 0, 0, t("probe"), t(&dir.join("missing").to_string_lossy()));
        assert_eq!(status, 0);
        assert!(text.unwrap().starts_with("{\"problem\":"));
        let (status, _, text, _) = ask(&mut w, 192, 0, 0, 0, t("run"), t("node"));
        assert_ne!(status, 0);
        assert!(text.unwrap().contains("no verb"));
        let (status, _, _, _) = ask(&mut w, 192, 0, 0, 0, t("start"), t("not json"));
        assert_ne!(status, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A std.project call costs its fixed work and its answer's length (as std.system's): frog's output is not free for
    /// the page that asks again and again.
    #[cfg(unix)]
    #[test]
    fn std_project_charges_the_length_of_its_answer() {
        use std::os::unix::fs::PermissionsExt;
        let mut w = world(PAGE);
        let dir = std::env::temp_dir().join(format!("lilyframe-dom-project-work-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let frog = dir.join("frog");
        std::fs::write(&frog, "#!/bin/sh\nhead -c 640000 /dev/zero | tr '\\0' x\n").unwrap();
        std::fs::set_permissions(&frog, std::fs::Permissions::from_mode(0o755)).unwrap();
        let access = super::super::project::ProjectAccess::new(&frog, &dir, super::super::project::Mode::Config, "", "", None).unwrap();
        w.grant_project(access);
        let (status, _, text, _) = ask(&mut w, 191, 0, 0, 0, t("schema"), t(""));
        assert_eq!(status, 0);
        let length = text.unwrap().len() as u64;
        assert!(length > 640_000, "the answer is the 640000 bytes of output, quoted");
        let work = w.dom.as_ref().unwrap().work.get();
        // (What a call that runs nothing and answers "true" costs, for the part that is not the answer's.)
        assert_eq!(ask(&mut w, 191, 0, 0, 0, t("available"), t("")).0, 0);
        let fixed = w.dom.as_ref().unwrap().work.get();
        assert_eq!(work - fixed, length / 64, "the answer's length is charged by 64 bytes");
        assert!(fixed >= super::SYSTEM_CALL_WORK);
    }

    #[test]
    fn trace_marks_measures_and_reports_are_bounded_and_end_with_their_call() {
        let mut w = world(PAGE);
        // The black box is off in the tests (no engine): every call succeeds and does nothing.
        assert_eq!(ask(&mut w, 180, 0, 0, 0, t("cart loaded"), t("3 items")).0, 0);
        assert_eq!(ask(&mut w, 180, 0, 0, 0, None, None).0, 0);
        assert_eq!(ask(&mut w, 183, 0, 0, 0, t("the button does not answer"), None), (0, 0, None, vec![]));
        // An end without a begin ends nothing.
        assert_eq!(ask(&mut w, 182, 0, 0, 0, None, None).0, 0);
        assert_eq!(w.dom().measures.len(), 0);
        let long = "é".repeat(5000);
        for _ in 0..MAX_TRACE_MEASURES {
            assert_eq!(ask(&mut w, 181, 0, 0, 0, Some(long.as_bytes()), None).0, 0);
        }
        let (status, _, why, _) = ask(&mut w, 181, 0, 0, 0, t("one too many"), None);
        assert_eq!(status, 3, "{why:?}");
        assert_eq!(w.dom().measures.len(), MAX_TRACE_MEASURES);
        assert_eq!(ask(&mut w, 182, 0, 0, 0, None, None).0, 0);
        assert_eq!(w.dom().measures.len(), MAX_TRACE_MEASURES - 1);
        w.dom().measures.clear();
        // What a call into the logic left open ends when it returns; what was open before it stays.
        assert_eq!(ask(&mut w, 181, 0, 0, 0, t("outer"), None).0, 0);
        let me: *mut FrogletWorld = &mut w;
        let status = w.with_page(|_| {
            // SAFETY: the world, used only through `me` during the call, as dom_host does.
            let w = unsafe { &mut *me };
            ask(w, 181, 0, 0, 0, t("left open"), None);
            ask(w, 181, 0, 0, 0, t("left open too"), None);
            assert_eq!(w.dom().measures.len(), 3);
            0
        });
        assert_eq!(status, 0);
        assert_eq!(w.dom().measures.len(), 1, "the two the call left open were ended");
    }

    #[test]
    fn a_call_into_the_logic_has_a_budget_of_trace_calls_and_the_next_call_a_new_one() {
        let mut w = world(PAGE);
        let me: *mut FrogletWorld = &mut w;
        w.with_page(|_| {
            // SAFETY: the world, used only through `me` during the call, as dom_host does.
            let w = unsafe { &mut *me };
            for _ in 0..MAX_TRACE_OPS {
                assert_eq!(ask(w, 180, 0, 0, 0, t("mark"), None).0, 0);
            }
            assert!(!w.trace_budget(), "past the budget");
            // A measure past the budget records nothing, and its end still pairs with it.
            assert_eq!(ask(w, 181, 0, 0, 0, t("late"), None).0, 0);
            assert_eq!(w.dom().measures.len(), 1);
            assert_eq!(ask(w, 182, 0, 0, 0, None, None).0, 0);
            assert_eq!(w.dom().measures.len(), 0);
            0
        });
        w.with_page(|_| {
            // SAFETY: as above.
            let w = unsafe { &mut *me };
            assert!(w.trace_budget(), "a new call, a new budget");
            assert_eq!(w.dom().trace_ops, 1);
            0
        });
    }

    /// The library lets go of a function once nothing on the host names it: a timer fired or cleared, a listener
    /// removed from every target it was added to; never one still named, nor one named again before the call ends.
    #[test]
    fn the_host_lets_the_library_forget_the_functions_it_no_longer_names() {
        let mut w = FrogletWorld::from_parts(library_with(Some(forget)), 8 as *mut c_void, Duration::ZERO);
        w.call("__lily_load", PAGE).unwrap();
        forgotten();
        let div = handle(7);
        assert_eq!(ask(&mut w, 30, div, 5, 0, t("click"), None).0, 0);
        assert_eq!(ask(&mut w, 30, div, 5, 0, t("keyup"), None).0, 0);
        assert_eq!(ask(&mut w, 30, div, 5, 0, t("keyup"), None).0, 0, "added twice: one registration");
        let once = ask(&mut w, 2, 0, 5, 10, None, None).1;
        let cleared = ask(&mut w, 2, 0, 6, 10, None, None).1;
        let every = ask(&mut w, 3, 0, 7, 10, None, None).1;
        ask(&mut w, 4, 0, cleared, 0, None, None);
        w.forget_unnamed();
        assert_eq!(forgotten(), [6], "a cleared timer's function");
        ask(&mut w, 31, div, 5, 0, t("click"), None);
        w.dom_timer(once, false);
        assert_eq!(forgotten(), Vec::<i64>::new(), "still listening to keyup");
        ask(&mut w, 31, div, 5, 0, t("keyup"), None);
        w.forget_unnamed();
        assert_eq!(forgotten(), [5]);
        w.dom_timer(every, true);
        assert_eq!(forgotten(), Vec::<i64>::new(), "an interval keeps its function");
        ask(&mut w, 4, 0, every, 0, None, None);
        let again = ask(&mut w, 2, 0, 9, 10, None, None).1;
        ask(&mut w, 4, 0, again, 0, None, None);
        ask(&mut w, 2, 0, 9, 10, None, None);
        w.forget_unnamed();
        assert_eq!(forgotten(), [7], "9 named again before the call ended");
        let counts = w.dom_counts();
        assert!(counts.contains(&("functions named", 1)) && counts.contains(&("listener targets", 0)), "{counts:?}");
    }

    // A library whose listener 1 removes listener 2 from the div (as `div.removeEventListener("click", two)` in one),
    // and which says which listeners the host called.
    thread_local! {
        static PAGE_HOST: Cell<Option<(HostFn, usize)>> = const { Cell::new(None) };
        static DISPATCHED: std::cell::RefCell<Vec<i64>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn attach_keeping(_: *mut c_void, host: Option<HostFn>, context: *mut c_void) -> i32 {
        PAGE_HOST.with(|p| p.set(host.map(|h| (h, context as usize))));
        0
    }

    unsafe extern "C" fn dispatch_removing(_: *mut c_void, listener: i64, _: i64) -> i32 {
        DISPATCHED.with(|d| d.borrow_mut().push(listener));
        if listener == 1
            && let Some((host, context)) = PAGE_HOST.with(Cell::get)
        {
            let call = DomCall {
                op: 31,
                reserved: 0,
                node: handle(7),
                other: 2,
                number: -1,
                text: b"click".as_ptr(),
                text_length: 5,
                text2: std::ptr::null(),
                text2_length: 0,
            };
            let mut r = DomResult { status: -1, has_text: 0, value: 0, text: std::ptr::null(), text_length: 0, nodes: std::ptr::null(), node_count: 0 };
            // SAFETY: the host's function and context the world attached for this call.
            unsafe { host(context as *mut c_void, &call, &mut r) };
            assert_eq!(r.status, 0);
        }
        0
    }

    /// A listener removed by one dispatched before it, in the same dispatch, is not called (as in a browser): the host
    /// has let the library forget it after the first returned, and the library may have handed its slot to another
    /// function since.
    #[test]
    fn a_listener_removed_during_a_dispatch_is_not_called() {
        let lib: &'static Library = Box::leak(Box::new(Library {
            dom_attach: Some(attach_keeping),
            dom_dispatch: Some(dispatch_removing),
            dom_forget: Some(forget),
            ..library_parts()
        }));
        let mut w = FrogletWorld::from_parts(lib, 8 as *mut c_void, Duration::ZERO);
        w.call("__lily_load", PAGE).unwrap();
        forgotten();
        DISPATCHED.with(|d| d.borrow_mut().clear());
        let div = handle(7);
        assert_eq!(ask(&mut w, 30, div, 1, 0, t("click"), None).0, 0);
        assert_eq!(ask(&mut w, 30, div, 2, 0, t("click"), None).0, 0);
        w.fire(Some(7), Ev { kind: "click".into(), ..Ev::default() }, true);
        assert_eq!(DISPATCHED.with(|d| d.borrow().clone()), [1], "the removed listener was called");
        assert_eq!(forgotten(), [2]);
    }

    /// Enter and Space on what has the focus, as a browser: a button on Enter down (each repeat too) and on Space up where it
    /// went down, a link on Enter alone, once; nothing disabled, nothing with Command.
    #[test]
    fn a_key_clicks_a_button_or_a_link_as_a_browser_does() {
        use super::super::KeyDoes;
        let node = |i: i32, tag: &str, attrs: &str, held: &str| format!(r#"{{"i":{i},"t":"{tag}","a":{{{attrs}}},"c":[{held}]}}"#);
        let held = [
            node(3, "button", "", ""),
            node(4, "button", r#""disabled":"""#, &node(5, "span", "", "")),
            node(6, "a", r##""href":"#x""##, ""),
            node(7, "a", "", ""),
            node(8, "input", r#""type":"Submit""#, ""),
            node(9, "input", r#""type":"text""#, ""),
            node(10, "fieldset", r#""disabled":"""#, &format!("{},{}", node(11, "legend", "", &node(12, "button", "", "")), node(13, "button", "", ""))),
        ];
        let mut w = world(&format!(r##"{{"document":{{"i":0,"t":"#document","a":{{}},"c":[{}]}}}}"##, node(1, "html", "", &node(2, "body", "", &held.join(",")))));
        let mut does = |t: i32, kind: &str, key: &str, repeat: bool, command: bool| match w.key_does(t, kind, key, repeat, command) {
            KeyDoes::Nothing => "",
            KeyDoes::Click { alone: true } => "click",
            KeyDoes::Click { alone: false } => "click, and the view",
            KeyDoes::Hold => "hold",
        };
        for (t, enter, again, space) in [(3, "click", "click", "hold"), (4, "", "", ""), (6, "click, and the view", "", ""), (7, "", "", ""), (8, "click", "click", "hold"), (9, "", "", ""), (12, "click", "click", "hold"), (13, "", "", ""), (2, "", "", "")] {
            assert_eq!([does(t, "keydown", "Enter", false, false), does(t, "keydown", "Enter", true, false), does(t, "keydown", " ", false, false)], [enter, again, space], "{t}");
            assert_eq!(does(t, "keyup", " ", false, false), if space == "hold" { "click" } else { "" }, "{t}");
            assert_eq!([does(t, "keyup", " ", false, false), does(t, "keyup", "Enter", false, false), does(t, "keydown", "Enter", false, true)], [""; 3], "{t}");
        }
        // Space down on one, up on another; and down before the focus went.
        assert_eq!([does(3, "keydown", " ", false, false), does(8, "keyup", " ", false, false), does(3, "keyup", " ", false, false)], ["hold", "", ""]);
        does(3, "keydown", " ", false, false);
        w.call("__lily_event", r#"{"class":"focus","from":3,"to":8}"#).unwrap();
        assert!(matches!(w.key_does(3, "keyup", " ", false, false), KeyDoes::Nothing));
        assert_eq!([4, 5, 12, 13, 10, 2].map(|e| w.is_disabled(e)), [true, true, false, true, false, false]);
    }

    /// A selector query does not see into a `<template>` below where it starts (its content is a fragment of its own in
    /// a browser), and does from the template itself; the elements of the page are found as before.
    #[test]
    fn a_query_does_not_find_what_a_template_holds() {
        let mut w = world(PAGE);
        assert_eq!(ask(&mut w, 11, DOCUMENT, -1, -1, t("#a"), None).1, handle(7));
        assert_ne!(ask(&mut w, 11, DOCUMENT, -1, -1, t(".item"), None).1, handle(10), "the template's li, from the document");
        assert!(ask(&mut w, 12, DOCUMENT, -1, -1, t("li"), None).3.is_empty(), "querySelectorAll");
        assert_eq!(ask(&mut w, 60, handle(6), -1, -1, t("li.item"), None).1 == handle(10), false, "from the body");
        assert_eq!(ask(&mut w, 60, handle(9), -1, -1, t(".item"), None).1, handle(10), "from the template");
    }

    #[test]
    fn scroll_offsets_follow_the_layout_that_changed_in_this_batch() {
        let mut w = world(PAGE);
        assert_eq!(ask(&mut w, 85, handle(7), 120, -1, None, None).0, 0);
        assert_eq!(ask(&mut w, 87, handle(7), 31, -1, None, None).0, 0);
        assert_eq!(w.take_scroll_axes(), [(7, false, 120.0), (7, true, 31.0)]);
        assert!(w.take_scroll_axes().is_empty());
        w.later.push(Later::Reveal(7));
        assert_eq!(ask(&mut w, 85, handle(7), 25, -1, None, None).0, 0);
        assert!(w.take_scroll_axes().is_empty());
        assert_eq!(w.later.len(), 2);
    }

    /// A box the user scrolled tells its own scroll listeners (as a browser's, at the next frame), not its parents': the
    /// host's `__lily_scrolled` names it; an element nobody listens to, or one no longer in the page, costs nothing.
    #[test]
    fn a_scrolled_box_tells_its_scroll_listeners() {
        let lib: &'static Library = Box::leak(Box::new(Library {
            dom_attach: Some(attach_keeping),
            dom_dispatch: Some(dispatch_removing),
            dom_forget: Some(forget),
            ..library_parts()
        }));
        let mut w = FrogletWorld::from_parts(lib, 8 as *mut c_void, Duration::ZERO);
        w.call("__lily_load", PAGE).unwrap();
        DISPATCHED.with(|d| d.borrow_mut().clear());
        assert_eq!(ask(&mut w, 30, handle(7), 3, 0, t("scroll"), None).0, 0);
        assert_eq!(ask(&mut w, 30, handle(6), 4, 0, t("scroll"), None).0, 0);
        w.call("__lily_scrolled", "[[7,0,120],[99,0,5],[null,0,40]]").unwrap();
        assert_eq!(DISPATCHED.with(|d| d.borrow().clone()), [3], "the div's listener alone");
        w.call("__lily_scrolled", "[[6,0,10]]").unwrap();
        assert_eq!(DISPATCHED.with(|d| d.borrow().clone()), [3, 4]);
    }

    /// The root's before, after and replaceWith would give the document a second child: refused, nothing recorded.
    #[test]
    fn the_document_takes_no_other_child() {
        let mut w = world(PAGE);
        std::mem::take(&mut w.records);
        let html = handle(1);
        for op in [57, 58, 59] {
            let (_, div, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
            assert_eq!(ask(&mut w, op, html, div, -1, None, None).0, 1, "op {op} on the root");
            assert_eq!(w.nodes[&0].children, [1], "op {op}: the document's children");
        }
        assert!(w.records.is_empty(), "{}", w.records_text());
        // Beside the body, in the root: as a browser takes it.
        let (_, div, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
        assert_eq!(ask(&mut w, 59, handle(6), div, -1, None, None).0, 0);
    }

    /// The root's textContent and replaceChildren would take the head and the body out of the page, which remove and
    /// replaceWith refuse: refused, nothing recorded. The body's are emptied.
    #[test]
    fn the_document_s_own_elements_are_not_emptied_out() {
        let mut w = world(PAGE);
        std::mem::take(&mut w.records);
        let html = handle(1);
        for (op, node, text) in [(41, html, t("x")), (41, html, t("")), (55, html, None)] {
            assert_eq!(ask(&mut w, op, node, -1, -1, text, None).0, 1, "op {op} on {node:#x}");
            assert_eq!(w.nodes[&1].children, [2, 6], "op {op} on {node:#x}: the root's children");
            assert_eq!(w.nodes[&0].children, [1], "op {op} on {node:#x}: the document's children");
        }
        assert!(w.records.is_empty(), "{}", w.records_text());
        let body = handle(6);
        assert_eq!(ask(&mut w, 41, body, -1, -1, t("plain"), None).0, 0);
        assert_eq!(ask(&mut w, 55, body, -1, -1, None, None).0, 0);
        assert!(w.nodes[&6].children.is_empty());
        assert_eq!(w.nodes[&1].children, [2, 6]);
    }

    /// A template's contents are inert: `document.getElementById` (op 10) and the world's `byId` find the copy the
    /// page made of them in the body, never the original inside the template. (A page whose templates come first in
    /// the body, as fletx's do, rendered into the template's copy: nothing was drawn, the compiler looking past a
    /// template's children.)
    #[test]
    fn a_templates_contents_are_out_of_the_documents_ids() {
        const WITH_TEMPLATE: &str = r##"{"document":{"i":0,"t":"#document","a":{},"c":[{"i":1,"t":"html","a":{},"c":[
            {"i":2,"t":"head","a":{},"c":[]},
            {"i":3,"t":"body","a":{},"c":[
            {"i":4,"t":"template","a":{"id":"tpl"},"c":[{"i":5,"t":"div","a":{"id":"tree"},"c":[]}]},
            {"i":6,"t":"div","a":{"id":"tree"},"c":[]}]}]}]}}"##;
        let mut w = world(WITH_TEMPLATE);
        let (status, found, _, _) = ask(&mut w, 10, 0, 0, 0, t("tree"), t(""));
        assert_eq!(status, 0);
        assert_eq!(found, handle(6), "getElementById finds the body's, not the template's own");
        assert_eq!(w.element("tree"), Some(6), "byId finds the body's too");
        // The template's content still holds its own (a copy the page takes from, `content`).
        let content = w.content(4).expect("a template's content");
        assert_eq!(w.nodes.get(&content).map(|n| n.children.len()), Some(1), "the content holds the template's child");
    }

    /// Handles past an i32 do not wrap onto a node; the selector's length, the listeners, the message listeners and
    /// the change records of one turn are bounded, each failing closed at its bound and not before.
    #[test]
    fn the_other_bounds_hold() {
        let mut w = world(PAGE);
        let div = handle(7);
        for h in [(1 << 32) + div, div - (1 << 32), (1 << 31) + 1, i64::MIN, i64::MAX] {
            assert_eq!(ask(&mut w, 40, h, -1, -1, None, None).0, 2, "textContent of {h:#x}");
        }
        let at = "a".repeat(MAX_SELECTOR);
        assert_eq!(ask(&mut w, 11, DOCUMENT, -1, -1, t(&at), None).0, 0, "a selector of {MAX_SELECTOR} bytes");
        assert_eq!(ask(&mut w, 11, DOCUMENT, -1, -1, t(&format!("{at}a")), None).0, 1, "one byte longer");
        // Listeners: 512 a target (each target's list is searched for the same one at each addition).
        let mut targets = Vec::new();
        for _ in 0..MAX_DOM_LISTENERS / 512 {
            targets.push(ask(&mut w, 13, DOCUMENT, -1, -1, t("i"), None).1);
        }
        for (i, &target) in targets.iter().enumerate() {
            for l in 0..512 {
                assert_eq!(ask(&mut w, 30, target, (i * 512 + l) as i64 + 1, 0, t("click"), None).0, 0);
            }
        }
        assert_eq!(ask(&mut w, 30, div, 1, 0, t("click"), None).0, 3, "listener {}", MAX_DOM_LISTENERS + 1);
        assert_eq!(ask(&mut w, 31, targets[0], 1, 0, t("click"), None).0, 0);
        assert_eq!(ask(&mut w, 30, div, 1, 0, t("click"), None).0, 0, "one removed, one more taken");
        for i in 0..MAX_DOM_LISTENERS {
            assert_eq!(ask(&mut w, 6, 0, i as i64 + 1, 0, None, None).0, 0);
        }
        assert_eq!(ask(&mut w, 6, 0, 1, 0, None, None).0, 3, "message listener {}", MAX_DOM_LISTENERS + 1);
        // Change records: texts of 8 MiB set in the page, until the turn's records pass their bound.
        std::mem::take(&mut w.records);
        let text = "x".repeat(8 << 20);
        let mut taken = 0;
        loop {
            let status = ask(&mut w, 41, div, -1, -1, t(&text), None).0;
            if status != 0 {
                assert_eq!(status, 3);
                break;
            }
            taken += 1;
            assert!(taken <= MAX_RECORD_BYTES / (8 << 20) + 1, "records past {MAX_RECORD_BYTES} bytes");
        }
        assert!(taken >= MAX_RECORD_BYTES / (8 << 20), "refused at {taken}");
    }

    #[test]
    fn what_the_web_build_refuses_the_host_refuses() {
        let mut w = world(PAGE);
        let div = handle(7);
        let refused = |r: &Reply| r.0 == 1;
        for (name, value) in [("onclick", "x"), ("href", "javascript:x"), ("srcdoc", "<p>"), ("style", "x: expression(1)")] {
            assert!(refused(&ask(&mut w, 48, div, -1, -1, t(name), t(value))), "setAttribute({name}, {value})");
        }
        for tag in ["script", "SCRIPT", "iframe", "object", "embed", "base", "meta", "link", "style", "title", "animate", "a b", "", "1x"] {
            assert!(refused(&ask(&mut w, 13, DOCUMENT, -1, -1, t(tag), None)), "createElement({tag})");
        }
        // The page's own script and style, copied (deep or not) and put in the page.
        for (e, deep) in [(11, 1), (5, 0)] {
            let (status, clone, ..) = ask(&mut w, 71, handle(e), -1, deep, None, None);
            assert_eq!(status, 0);
            assert!(refused(&ask(&mut w, 52, div, clone, -1, None, None)), "the copy of {e} put in the page");
        }
        let body = handle(6);
        assert!(refused(&ask(&mut w, 52, div, body, -1, None, None)), "the body into a div");
        assert!(refused(&ask(&mut w, 52, div, handle(1), -1, None, None)), "the root into a div");
        // (Not under the div, so not one of its ancestors: the frame's own rule.)
        assert!(refused(&ask(&mut w, 52, div, handle(2), -1, None, None)), "the head into a div");
        let (_, loose, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("section"), None);
        assert!(refused(&ask(&mut w, 52, loose, body, -1, None, None)), "the body into an element out of the page");
        assert_eq!((w.nodes[&2].parent, w.nodes[&6].parent), (Some(1), Some(1)), "the head and the body where they were");
        // The same with nothing refused inside them (the head above holds a style, the body a script).
        let mut plain = world(r##"{"document":{"i":0,"t":"#document","a":{},"c":[{"i":1,"t":"html","a":{},"c":[
            {"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[{"i":4,"t":"div","a":{},"c":[]}]}]}]}}"##);
        let (_, loose, ..) = ask(&mut plain, 13, DOCUMENT, -1, -1, t("section"), None);
        assert!(refused(&ask(&mut plain, 52, handle(4), handle(2), -1, None, None)), "a plain head into a div");
        assert!(refused(&ask(&mut plain, 52, loose, handle(3), -1, None, None)), "a plain body out of the page");
        assert!(refused(&ask(&mut plain, 54, handle(3), -1, -1, None, None)), "a plain body removed");
        assert_eq!((plain.nodes[&2].parent, plain.nodes[&3].parent), (Some(1), Some(1)));
        let (_, inner, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("span"), None);
        assert_eq!(ask(&mut w, 52, div, inner, -1, None, None).0, 0);
        assert!(refused(&ask(&mut w, 52, inner, div, -1, None, None)), "a node into its own child");
        // Text and children for elements that take none.
        assert!(refused(&ask(&mut w, 41, handle(5), -1, -1, t("p{color:red}"), None)), "a style's text");
        assert!(refused(&ask(&mut w, 41, handle(11), -1, -1, t("alert(1)"), None)), "a script's text");
        assert!(refused(&ask(&mut w, 41, handle(3), -1, -1, t("title"), None)), "the title's text by textContent");
        let (_, span, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("span"), None);
        assert!(refused(&ask(&mut w, 52, handle(5), span, -1, None, None)), "a child for a style");
        // Styles and their properties.
        assert!(refused(&ask(&mut w, 110, div, -1, -1, t("color: red; background"), t("url(x)"))), "a property's name with a declaration");
        assert!(refused(&ask(&mut w, 110, div, -1, -1, t("background"), t("url(javascript:x)"))), "a script URL in a style");
        // Not UTF-8, and texts past their bound.
        assert!(refused(&ask(&mut w, 41, div, -1, -1, Some(&[0xff, 0xfe]), None)), "text that is not UTF-8");
        let long = vec![b'a'; MAX_DOM_TEXT + 1];
        assert_eq!(ask(&mut w, 41, div, -1, -1, Some(&long), None).0, 3, "a text past its bound");
        // Nodes the world does not have.
        for h in [0, -1, 1 << 50, handle(999_999)] {
            assert_eq!(ask(&mut w, 40, h, -1, -1, None, None).0, 2, "textContent of {h}");
        }
        // The page's frame stays.
        assert!(refused(&ask(&mut w, 54, body, -1, -1, None, None)), "the body removed");
        // Unknown operations.
        assert!(refused(&ask(&mut w, 9999, div, -1, -1, None, None)));
        // Nothing of it reached the page.
        let records = { let r = w.records_text(); w.records.clear(); r };
        for word in ["onclick", "javascript", "srcdoc", "expression", "\"script\"", "\"iframe\""] {
            assert!(!records.contains(word), "{word} reached the page: {records}");
        }
    }

    #[test]
    fn history_keeps_steps_and_reads_addresses() {
        let mut w = world(PAGE);
        let text = |r: Reply| r.2;
        let refused = |r: &Reply| r.0 == 1;
        let (_, history, ..) = ask(&mut w, 200, 0, -1, -1, None, None);
        let (_, location, ..) = ask(&mut w, 201, 0, -1, -1, None, None);
        assert_eq!((history, location), (HISTORY, LOCATION));
        assert_eq!(ask(&mut w, 205, history, -1, -1, None, None).1, 1);
        assert_eq!(text(ask(&mut w, 206, history, -1, -1, None, None)), None, "the first step's state");
        assert_eq!(text(ask(&mut w, 207, location, -1, -1, None, None)).as_deref(), Some("/"));
        assert_eq!(ask(&mut w, 203, history, -1, -1, t("home"), t("/?tab=1")).0, 0);
        assert_eq!(ask(&mut w, 202, history, -1, -1, t("settings"), t("/parametres")).0, 0);
        assert_eq!(ask(&mut w, 202, history, -1, -1, t("billing"), t("parametres/facturation#plan")).0, 0);
        assert_eq!(text(ask(&mut w, 207, location, -1, -1, None, None)).as_deref(), Some("/parametres/facturation"));
        assert_eq!(text(ask(&mut w, 208, location, -1, -1, None, None)).as_deref(), Some(""));
        assert_eq!(text(ask(&mut w, 209, location, -1, -1, None, None)).as_deref(), Some("#plan"));
        assert_eq!(text(ask(&mut w, 210, location, -1, -1, None, None)).as_deref(), Some("app://local/parametres/facturation#plan"));
        assert_eq!(text(ask(&mut w, 206, history, -1, -1, None, None)).as_deref(), Some("billing"));
        assert_eq!(ask(&mut w, 205, history, -1, -1, None, None).1, 3);
        // Back: the step before, its popstate waiting for the next pump.
        assert_eq!(ask(&mut w, 204, history, -1, -1, None, None).0, 0);
        assert_eq!(text(ask(&mut w, 206, history, -1, -1, None, None)).as_deref(), Some("settings"));
        assert_eq!(w.later, vec![Later::PopState(Some("settings".into()))]);
        // A push from there drops the step after.
        assert_eq!(ask(&mut w, 202, history, -1, -1, t("share"), t("#x")).0, 0);
        assert_eq!(ask(&mut w, 205, history, -1, -1, None, None).1, 3);
        assert_eq!(text(ask(&mut w, 210, location, -1, -1, None, None)).as_deref(), Some("app://local/parametres#x"));
        // Back past the first step does nothing.
        w.later.clear();
        for _ in 0..5 {
            ask(&mut w, 204, history, -1, -1, None, None);
        }
        assert_eq!(w.later.len(), 2);
        assert_eq!(text(ask(&mut w, 206, history, -1, -1, None, None)).as_deref(), Some("home"));
        // What is refused: another origin, control characters, an address past its bound, the wrong receiver.
        for url in ["https://example.com/", "app://other/", "/a\nb"] {
            assert!(refused(&ask(&mut w, 202, history, -1, -1, t("s"), t(url))), "pushState to {url:?}");
        }
        let long = "/".to_string() + &"a".repeat(MAX_HISTORY_ADDRESS);
        assert!(refused(&ask(&mut w, 202, history, -1, -1, t("s"), t(&long))));
        assert!(refused(&ask(&mut w, 202, location, -1, -1, t("s"), t("/x"))));
        assert!(refused(&ask(&mut w, 207, history, -1, -1, None, None)));
        assert_eq!(ask(&mut w, 205, history, -1, -1, None, None).1, 3, "nothing refused was kept");
        // The steps are bounded: the oldest go first.
        for i in 0..MAX_HISTORY_STEPS + 10 {
            ask(&mut w, 202, history, -1, -1, t("s"), t(&format!("/{i}")));
        }
        assert_eq!(ask(&mut w, 205, history, -1, -1, None, None).1, MAX_HISTORY_STEPS as i64);
    }

    #[test]
    fn addresses_resolve_as_a_browser_resolves_them() {
        let base = "app://local/a/b?q=1#h";
        for (url, want) in [
            ("", "app://local/a/b?q=1"),
            ("#x", "app://local/a/b?q=1#x"),
            ("?z", "app://local/a/b?z"),
            ("?to=https://a.test/#t", "app://local/a/b?to=https://a.test/#t"),
            ("#https://a.test/", "app://local/a/b?q=1#https://a.test/"),
            ("/c", "app://local/c"),
            ("c", "app://local/a/c"),
            ("./c/", "app://local/a/c/"),
            ("../c", "app://local/c"),
            ("../../../c", "app://local/c"),
            ("app://local/x?y#z", "app://local/x?y#z"),
        ] {
            assert_eq!(resolve_address(base, url).as_deref(), Ok(want), "{url}");
        }
    }

    #[test]
    fn bounds_hold() {
        let mut w = world(PAGE);
        // Timers.
        for i in 0..MAX_DOM_TIMERS {
            assert_eq!(ask(&mut w, 2, 0, 1, 1000, None, None).0, 0, "timer {i}");
        }
        assert_eq!(ask(&mut w, 2, 0, 1, 1000, None, None).0, 3);
        // Depth: a chain made downwards, then put in the page.
        let (_, top, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
        let mut at = top;
        let mut refused_at = None;
        for depth in 0..MAX_DOM_DEPTH + 10 {
            let (_, next, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
            let (status, ..) = ask(&mut w, 52, at, next, -1, None, None);
            if status != 0 {
                assert_eq!(status, 3);
                refused_at = Some(depth);
                break;
            }
            at = next;
        }
        assert!(refused_at.is_some_and(|d| d < MAX_DOM_DEPTH), "{refused_at:?}");
        assert_eq!(ask(&mut w, 52, handle(7), top, -1, None, None).0, 3, "a chain deeper than an insertion may be, into the page");
        // A chain within the trees' bound but past one insertion's (MAX_MARKUP_DEPTH), into the page: refused; out of it,
        // taken.
        let (_, mid, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
        let mut at = mid;
        for _ in 0..MAX_MARKUP_DEPTH + 50 {
            let (_, next, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
            assert_eq!(ask(&mut w, 52, at, next, -1, None, None).0, 0);
            at = next;
        }
        assert_eq!(ask(&mut w, 52, handle(7), mid, -1, None, None).0, 3, "{} levels into the page at once", MAX_MARKUP_DEPTH + 51);
        let (_, holder, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
        assert_eq!(ask(&mut w, 52, holder, mid, -1, None, None).0, 0, "the same chain out of the page");
        // The work of one call: a list of 2,000 selectors over 20,000 elements.
        let (_, grid, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
        for _ in 0..200 {
            let (_, c, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("i"), None);
            ask(&mut w, 52, grid, c, -1, None, None);
        }
        let (_, many, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
        for _ in 0..100 {
            let (_, copy, ..) = ask(&mut w, 71, grid, -1, 1, None, None);
            assert_eq!(ask(&mut w, 52, many, copy, -1, None, None).0, 0);
        }
        let list = vec!["b"; 2000].join(",");
        assert_eq!(ask(&mut w, 61, many, -1, -1, t(&list), None).0, 3, "40 million selector steps in one call");
        // Let go before the nodes' bound is tried.
        ask(&mut w, 55, many, -1, -1, None, None);
        w.collect();
        // Nodes: copies of a big subtree until the bound.
        let (_, wide, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
        for _ in 0..1000 {
            let (_, c, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("i"), None);
            ask(&mut w, 52, wide, c, -1, None, None);
        }
        let mut status = 0;
        let mut before = 0;
        for _ in 0..(MAX_DOM_NODES / 1000 + 2) {
            before = w.nodes.len();
            status = ask(&mut w, 71, wide, -1, 1, None, None).0;
            if status != 0 {
                break;
            }
        }
        assert_eq!(status, 3, "copies past {MAX_DOM_NODES} nodes");
        // A copy refused at its bound makes nothing (not a part of the copy, the nodes' bound reached on the way).
        assert_eq!(w.nodes.len(), before, "nodes left by a refused copy");
        assert!(w.nodes.len() <= MAX_DOM_NODES);
        // Then one node at a time, to the bound.
        let mut made = 0;
        loop {
            let status = ask(&mut w, 13, DOCUMENT, -1, -1, t("b"), None).0;
            if status != 0 {
                assert_eq!(status, 3);
                break;
            }
            made += 1;
            assert!(made <= 1001, "more than {MAX_DOM_NODES} nodes");
        }
        assert!(w.nodes.len() <= MAX_DOM_NODES);
        // Nodes out of the page are let go past DETACHED_KEEP, the page's own kept.
        w.collect();
        assert!(w.nodes.len() <= 20 + DETACHED_KEEP, "{} nodes after a collection", w.nodes.len());
        assert!(w.in_page(7) && w.nodes.contains_key(&10));
    }

    /// A page that puts a fresh card in place of its last one at every call (scalpel's tree panes, at each sample): the
    /// nodes out of the page stay under the bound through every collection, not only the first, and the page's own and
    /// its newest cards are kept.
    #[test]
    fn nodes_out_of_the_page_stay_under_the_bound_call_after_call() {
        const CARD: usize = 60;
        let mut w = world(PAGE);
        let page = handle(7);
        let mut shown: Option<i64> = None;
        let mut taken_out: Option<i64> = None;
        let mut most_out = 0;
        let mut collections = 0;
        let mut made = 0;
        while made < 3 * DETACHED_KEEP {
            let (_, card, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
            for _ in 1..CARD {
                let (_, c, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("i"), None);
                assert_eq!(ask(&mut w, 52, card, c, -1, None, None).0, 0);
            }
            made += CARD;
            assert_eq!(ask(&mut w, 52, page, card, -1, None, None).0, 0);
            if let Some(old) = shown.replace(card) {
                assert_eq!(ask(&mut w, 55, old, -1, -1, None, None).0, 0);
                taken_out = Some(old);
            }
            let out = |w: &FrogletWorld| w.nodes.keys().filter(|&&n| !w.in_page(n)).count();
            most_out = most_out.max(out(&w));
            let before = w.nodes.len();
            w.collect();
            if w.nodes.len() < before {
                // A collection: the oldest let go down to half the bound, the card taken out last kept.
                collections += 1;
                let left = out(&w);
                assert!((DETACHED_KEEP / 2 - CARD..=DETACHED_KEEP / 2).contains(&left), "{left} nodes left out of the page");
                assert!(w.nodes.contains_key(&taken_out.and_then(node_of).expect("a card")), "the card taken out last let go");
            }
        }
        assert!(most_out <= DETACHED_KEEP + CARD, "{most_out} nodes out of the page at once, past {DETACHED_KEEP}");
        assert!(most_out >= DETACHED_KEEP - 2 * CARD, "{most_out}: the nodes out of the page were let go before the bound");
        // About one collection for each half of the bound made: not one at every call.
        assert!((3..=8).contains(&collections), "{collections} collections for {made} nodes made");
        assert!(w.nodes.len() < made, "nothing was let go");
        let id = |h: Option<i64>| h.and_then(node_of).expect("a card");
        assert!(w.in_page(id(shown)), "the card in the page kept");
        assert!(w.nodes.contains_key(&id(taken_out)), "the card taken out last kept: the oldest are let go first");
        assert!(w.in_page(7) && w.nodes.contains_key(&10), "the page's own nodes kept");
    }

    /// The page as the host has it, rebuilt from the change records alone (live.rs's `apply`, reduced to the tree).
    #[derive(Clone, Debug, Default, PartialEq)]
    struct M {
        tag: Option<String>,
        attrs: Vec<(String, String)>,
        text: Option<String>,
        children: Vec<i64>,
        parent: Option<i64>,
    }

    #[derive(Default)]
    struct Model(HashMap<i64, M>);

    impl Model {
        fn materialize(&mut self, n: &Json) -> i64 {
            let id = n.get("i").and_then(Json::int).unwrap();
            let tag = n.get("t").and_then(Json::str).map(str::to_string);
            let attrs = match n.get("a") {
                Some(Json::Object(a)) => a.iter().map(|(k, v)| (k.clone(), v.str().unwrap_or("").to_string())).collect(),
                _ => Vec::new(),
            };
            let text = n.get("x").or_else(|| n.get("r")).and_then(Json::str).map(str::to_string);
            let kids: Vec<i64> = n.get("c").map(Json::array).unwrap_or(&[]).iter().map(|c| self.materialize(c)).collect();
            let old = self.0.get(&id).map(|m| m.children.clone()).unwrap_or_default();
            for o in old {
                if !kids.contains(&o)
                    && let Some(m) = self.0.get_mut(&o)
                {
                    m.parent = None;
                }
            }
            for &k in &kids {
                self.detach(k);
                self.0.get_mut(&k).unwrap().parent = Some(id);
            }
            let parent = self.0.get(&id).and_then(|m| m.parent);
            self.0.insert(id, M { tag, attrs, text, children: kids, parent });
            id
        }
        fn detach(&mut self, e: i64) {
            if let Some(p) = self.0.get_mut(&e).and_then(|m| m.parent.take())
                && let Some(pm) = self.0.get_mut(&p)
            {
                pm.children.retain(|&c| c != e);
            }
        }
        fn apply(&mut self, r: &Json) {
            let id = |k: &str| r.get(k).and_then(Json::int);
            match r.get("o").and_then(Json::str).unwrap() {
                "attr" => {
                    let m = self.0.get_mut(&id("i").unwrap()).expect("an attr record for a node the page has");
                    let name = r.get("n").and_then(Json::str).unwrap().to_string();
                    let at = m.attrs.iter().position(|(k, _)| *k == name);
                    match (r.get("v").and_then(Json::str), at) {
                        (Some(v), Some(i)) => m.attrs[i].1 = v.to_string(),
                        (Some(v), None) => m.attrs.push((name, v.to_string())),
                        (None, Some(i)) => {
                            m.attrs.remove(i);
                        }
                        (None, None) => {}
                    }
                }
                "text" => {
                    let e = id("i").unwrap();
                    for c in std::mem::take(&mut self.0.get_mut(&e).expect("a text record for a node the page has").children) {
                        self.0.get_mut(&c).unwrap().parent = None;
                    }
                    if let Some(t) = id("t") {
                        let x = r.get("x").and_then(Json::str).unwrap().to_string();
                        self.0.insert(t, M { text: Some(x), parent: Some(e), ..M::default() });
                        self.0.get_mut(&e).unwrap().children.push(t);
                    }
                }
                "data" => self.0.get_mut(&id("i").unwrap()).unwrap().text = r.get("x").and_then(Json::str).map(str::to_string),
                "insert" => {
                    let p = id("p").unwrap();
                    assert!(self.0.contains_key(&p), "an insert into a node the page does not have");
                    let n = self.materialize(r.get("n").unwrap());
                    self.detach(n);
                    let pm = self.0.get_mut(&p).unwrap();
                    let at = id("b").and_then(|b| pm.children.iter().position(|&c| c == b)).unwrap_or(pm.children.len());
                    pm.children.insert(at, n);
                    self.0.get_mut(&n).unwrap().parent = Some(p);
                }
                "remove" => {
                    let e = id("i").unwrap();
                    assert_eq!(self.0.get(&e).and_then(|m| m.parent), id("p"), "a remove from another parent than the node's");
                    self.detach(e);
                }
                "prop" => {}
                other => panic!("a record the host does not know: {other}"),
            }
        }
    }

    /// Attributes in name order: a node's attributes sent in a record are read back from a JSON object, its names sorted
    /// (json::Json), and no member of std.dom shows their order.
    fn sorted(attrs: &[(String, String)]) -> Vec<(String, String)> {
        let mut a = attrs.to_vec();
        a.sort();
        a
    }

    /// The page's tree under `e` as (id, tag, attributes, text) lines, in the world (by the ids the host knows its
    /// nodes by) and in the model.
    fn world_tree(w: &FrogletWorld, e: i32, out: &mut Vec<String>) {
        let n = &w.nodes[&e];
        out.push(format!("{} {:?} {:?} {:?}", w.host_id(e), n.tag, sorted(&n.attrs), n.text));
        for &c in &n.children {
            assert_eq!(w.nodes[&c].parent, Some(e), "{c}'s parent is not {e}");
            world_tree(w, c, out);
        }
    }

    fn model_tree(m: &Model, e: i64, out: &mut Vec<String>) {
        let n = &m.0[&e];
        out.push(format!("{e} {:?} {:?} {:?}", n.tag, sorted(&n.attrs), n.text));
        for &c in &n.children {
            model_tree(m, c, out);
        }
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n.max(1) as u64) as usize
        }
        fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
            &from[self.below(from.len())]
        }
    }

    /// A random page: elements of a few tags (templates, inputs, the page's own script and style among them), texts,
    /// attributes.
    fn random_page(rng: &mut Rng) -> String {
        let tags = ["div", "span", "ul", "li", "p", "button", "template", "input", "textarea", "section", "b"];
        let mut next = 7;
        fn node(rng: &mut Rng, tags: &[&str], next: &mut i64, depth: usize) -> String {
            let id = *next;
            *next += 1;
            if depth > 4 || rng.below(4) == 0 {
                return format!("{{\"i\":{id},\"x\":{}}}", json::quote(rng.pick(&["a", " ", "two words", "é😀", ""])));
            }
            let tag = *rng.pick(tags);
            let mut attrs = Vec::new();
            if rng.below(2) == 0 {
                attrs.push(format!("\"id\":\"n{id}\""));
            }
            if rng.below(2) == 0 {
                attrs.push(format!("\"class\":{}", json::quote(rng.pick(&["x", "x y", "y  x z", ""]))));
            }
            let children: Vec<String> = (0..rng.below(4)).map(|_| node(rng, tags, next, depth + 1)).collect();
            format!("{{\"i\":{id},\"t\":\"{tag}\",\"a\":{{{}}},\"c\":[{}]}}", attrs.join(","), children.join(","))
        }
        let body: Vec<String> = (0..1 + rng.below(6)).map(|_| node(rng, &tags, &mut next, 1)).collect();
        format!(
            r##"{{"document":{{"i":0,"t":"#document","a":{{}},"c":[{{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"head","a":{{}},"c":[{{"i":3,"t":"title","a":{{}},"c":[{{"i":4,"x":"T"}}]}},{{"i":5,"t":"style","a":{{}},"r":""}}]}},{{"i":6,"t":"body","a":{{}},"c":[{},{{"i":{next},"t":"script","a":{{}},"r":""}}]}}]}}]}}}}"##,
            body.join(",")
        )
    }

    const NAMES: &[&str] = &[
        "id", "class", "data-x", "title", "href", "src", "srcset", "style", "onclick", "OnLoad", "srcdoc", "xlink:href",
        "value", "hidden", "disabled", "checked", "a b", "", "1x", "formaction", "action", "data", "data-text", "data-show",
        "data-attr-href", "data-attr-onclick", "data-attr-title", "data-attr-class", "data-class-on", "data-key",
    ];
    /// What dom.bind is given (paths in VALUES: "x", "" among them).
    const BIND_VALUES: &[&str] = &[
        r#"{"x":"javascript:alert(1)"}"#,
        r#"{"x":"https://e.x/","":true}"#,
        r#"{"x":null}"#,
        r#"{"x":[1,"é😀",{"b":false}]}"#,
        r#"{"x":true}"#,
        r#"{"x":2.50e1}"#,
        r#""x""#,
        "{",
        r#"{"x":"\u0000\ud800"}"#,
    ];
    const VALUES: &[&str] = &[
        "", "x", "x y", "https://e.x/", "javascript:alert(1)", " JaVa\tScRiPt:x", "vbscript:x", "data:text/html,<script>",
        "data:image/png;base64,AA", "data:image/svg+xml,<svg>", "a.png 1x, javascript:x 2x", "color: red", "x: expression(1)",
        "background: url(javascript:x)", "é😀", "<script>alert(1)</script>", "\"quoted\"",
    ];
    const TAGS: &[&str] = &["div", "span", "li", "template", "script", "iframe", "style", "title", "img", "a", "x-y", "1", "", "animate"];
    const SELECTORS: &[&str] =
        &["div", "#n8", ".x", "li.item", "div > span", "ul li", "[id]", "[class~=y]", "*", "p, span", ":not(.x)", "li:first-child", "a[", ">"];

    /// Random pages, random calls (each operation, with handles of the page's nodes, of nodes made, of ones let go, and
    /// of none; texts the checks must refuse among them): after each call the world's trees are consistent, nothing
    /// refused is in them, the bounds hold, and the page rebuilt from the change records alone is the world's page.
    #[test]
    fn random_calls_on_random_pages_keep_the_page_and_its_records_in_step() {
        let ops: Vec<u32> = [
            1, 2, 3, 4, 5, 6, 10, 11, 12, 13, 14, 15, 16, 17, 18, 30, 31, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52,
            53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80,
            100, 101, 102, 103, 104, 110, 111, 112, 120, 133, 134, 140, 150, 0, 9999, 19, 20, 160, 161, 165, 166, 167,
            168, 170, 170, 170,
        ]
        .into();
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let mut calls = 0u64;
        let mut refusals = 0u64;
        for page in 0..150 {
            let load = random_page(&mut rng);
            let mut w = world(&load);
            let mut model = Model::default();
            let doc = json::parse(&load).unwrap();
            model.materialize(doc.get("document").unwrap());
            let mut original: HashSet<i32> = w.nodes.keys().copied().collect();
            let mut handles: Vec<i64> = w.nodes.keys().map(|&n| handle(n)).collect();
            handles.sort_unstable();
            handles.extend([0, -5, DOCUMENT, WINDOW, 1 << 45]);
            for step in 0..250 {
                let op = *rng.pick(&ops);
                let node = *rng.pick(&handles);
                let other = if rng.below(3) == 0 { rng.below(4) as i64 - 1 } else { *rng.pick(&handles) };
                let some_handle = *rng.pick(&handles);
                let number = *rng.pick(&[-1i64, 0, 1, 2, 100, some_handle]);
                let t1: Vec<u8> = match (op, rng.below(10)) {
                    (_, 0) => vec![0xc3, 0x28],
                    (11 | 12 | 60..=63, _) => rng.pick(SELECTORS).as_bytes().to_vec(),
                    (13, _) => rng.pick(TAGS).as_bytes().to_vec(),
                    (47..=51, _) => rng.pick(NAMES).as_bytes().to_vec(),
                    (100..=104, _) => rng.pick(&["x", "y", "z", "", "a b"]).as_bytes().to_vec(),
                    (110..=112, _) => rng.pick(&["color", "--v", "background", "a;b"]).as_bytes().to_vec(),
                    (165..=168, _) => rng.pick(&["x", "rowId", "on-click", "onClick", "srcdoc", "attrHref", "a-b", ""]).as_bytes().to_vec(),
                    (170, _) => rng.pick(BIND_VALUES).as_bytes().to_vec(),
                    _ => rng.pick(VALUES).as_bytes().to_vec(),
                };
                let t2 = rng.pick(VALUES).as_bytes().to_vec();
                let (status, value, text, nodes) = ask(&mut w, op, node, other, number, Some(&t1), Some(&t2));
                calls += 1;
                assert!((0..=3).contains(&status), "status {status}");
                // (The title setter makes the head's <title> when there is none, as a browser does: the host's, not the
                // logic's.)
                if op == 17 && status == 0 {
                    original.extend(w.nodes.iter().filter(|(_, n)| n.tag.as_deref() == Some("title")).map(|(&id, _)| id));
                }
                if status != 0 {
                    refusals += 1;
                    assert!(text.as_deref().is_some_and(|t| !t.is_empty() && !t.contains("failed on this call")), "op {op}: {text:?}");
                }
                if status == 0 && node_of(value).is_some_and(|n| w.nodes.contains_key(&n)) && !handles.contains(&value) {
                    handles.push(value);
                }
                for n in nodes {
                    assert!(node_of(n).is_some_and(|n| w.is_element(n)), "a list answer that is no element");
                }
                // The trees: parents and children agree, no cycle, the bounds; no attribute the checks refuse.
                assert!(w.nodes.len() <= MAX_DOM_NODES);
                for (&id, n) in &w.nodes {
                    if let Some(p) = n.parent {
                        assert_eq!(w.nodes[&p].children.iter().filter(|&&c| c == id).count(), 1, "page {page} step {step}: {id} under {p}");
                    }
                    for &c in &n.children {
                        assert_eq!(w.nodes[&c].parent, Some(id));
                    }
                    assert!(w.depth_above(id) <= MAX_DOM_DEPTH);
                    for (k, v) in &n.attrs {
                        assert!(check_attribute(k, v).is_ok(), "page {page} step {step}: {k}={v:?} on {id}");
                    }
                    // A refused element of the logic's (made, or a copy of the page's own) is never in the page.
                    let tag = n.tag.as_deref().unwrap_or("").to_ascii_lowercase();
                    if DOM_REFUSED_ELEMENTS.contains(&tag.as_str()) && w.in_page(id) {
                        assert!(original.contains(&id), "page {page} step {step}: a <{tag}> of the logic's in the page");
                    }
                }
                // The page from its records alone, taken after a few calls (a turn of several calls: the subtrees it
                // builds again matched to the ones they replace, `settle`).
                if rng.below(3) == 0 || step % 10 == 9 || step == 249 {
                    let records = { let r = w.records_text(); w.records.clear(); r };
                    let parsed = json::parse(&format!("[{records}]")).expect("the records are JSON");
                    for r in parsed.array() {
                        model.apply(r);
                    }
                }
                if step % 10 == 9 || step == 249 {
                    let (mut a, mut b) = (Vec::new(), Vec::new());
                    world_tree(&w, 0, &mut a);
                    model_tree(&model, 0, &mut b);
                    assert_eq!(a, b, "page {page} step {step}: the page rebuilt from the records differs from the world's");
                }
                if step % 50 == 49 {
                    w.collect();
                }
            }
        }
        eprintln!("{calls} calls on 150 pages, {refusals} refused, the page and its records in step after each");
    }

    /// A list of `rows` items made out of the page (worst's rows: an element, a class, a text), item `hover` marked.
    fn rows_list(w: &mut FrogletWorld, rows: usize, hover: usize, text: &str) -> (i64, Vec<i64>) {
        let ul = ask(w, 13, 0, 0, 0, Some(b"ul"), None).1;
        let mut items = Vec::new();
        for i in 0..rows {
            let li = ask(w, 13, 0, 0, 0, Some(b"li"), None).1;
            let class = if i == hover { "row hov" } else { "row" };
            assert_eq!(ask(w, 48, li, 0, 0, Some(b"class"), Some(class.as_bytes())).0, 0);
            assert_eq!(ask(w, 41, li, 0, 0, Some(format!("{text} {i}").as_bytes()), None).0, 0);
            assert_eq!(ask(w, 52, ul, li, 0, None, None).0, 0);
            items.push(li);
        }
        (ul, items)
    }

    /// The end of a turn: its records applied to the model, which must then be the world's page; their kinds.
    fn end_turn(w: &mut FrogletWorld, model: &mut Model) -> Vec<String> {
        let records = {
            let r = w.records_text();
            w.records.clear();
            r
        };
        let parsed = json::parse(&format!("[{records}]")).expect("the records are JSON");
        for r in parsed.array() {
            model.apply(r);
        }
        let (mut a, mut b) = (Vec::new(), Vec::new());
        world_tree(w, 0, &mut a);
        model_tree(model, 0, &mut b);
        assert_eq!(a, b, "the page rebuilt from the records differs from the world's");
        for (&h, &e) in &w.took {
            assert_eq!(w.host_id(e), h, "{e} is not known by {h}");
        }
        parsed.array().iter().map(|r| r.get("o").and_then(Json::str).unwrap().to_string()).collect()
    }

    /// A turn that empties a box and fills it again with a list built the same way (worst's hover) sends only what
    /// differs, whether the list went out whole (64 nodes and more) or as it was built: the new items take the ids the
    /// host knows the old ones by, and the page rebuilt from the records stays the world's.
    #[test]
    fn a_list_built_again_the_same_way_sends_only_what_differs() {
        for rows in [40, 10] {
            let mut w = world(PAGE);
            let mut model = Model::default();
            model.materialize(json::parse(PAGE).unwrap().get("document").unwrap());
            let section = ask(&mut w, 13, 0, 0, 0, Some(b"section"), None).1;
            assert_eq!(ask(&mut w, 52, handle(6), section, 0, None, None).0, 0);
            let (ul, mut items) = rows_list(&mut w, rows, 0, "row");
            assert_eq!(ask(&mut w, 52, section, ul, 0, None, None).0, 0);
            assert!(end_turn(&mut w, &mut model).iter().any(|k| k == "insert"));
            let mut hovered = 0;
            for hover in [3, 4, 4] {
                let old = items.clone();
                assert_eq!(ask(&mut w, 55, section, 0, 0, None, None).0, 0);
                let (ul, new) = rows_list(&mut w, rows, hover, "row");
                assert_eq!(ask(&mut w, 52, section, ul, 0, None, None).0, 0);
                let kinds = end_turn(&mut w, &mut model);
                let moved = if hover == hovered { 0 } else { 2 };
                assert_eq!(kinds, vec!["attr".to_string(); moved], "{rows} rows, hover {hovered} -> {hover}");
                for (o, n) in old.iter().zip(&new) {
                    let (o, n) = (node_of(*o).unwrap(), node_of(*n).unwrap());
                    assert_eq!(w.world_id(w.host_id(n)), Some(n), "the host's id of a new item names it");
                    assert_ne!(w.world_id(w.host_id(n)), Some(o));
                }
                hovered = hover;
                items = new;
            }
            // One text differs: one data record.
            assert_eq!(ask(&mut w, 55, section, 0, 0, None, None).0, 0);
            let (ul, new) = rows_list(&mut w, rows, hovered, "row");
            assert_eq!(ask(&mut w, 41, new[2], 0, 0, Some(b"other"), None).0, 0);
            assert_eq!(ask(&mut w, 52, section, ul, 0, None, None).0, 0);
            assert_eq!(end_turn(&mut w, &mut model), vec!["data".to_string()]);
            items = new;
            // A list of another length, an old item changed once out of the page, the list changed once in it: sent
            // whole, and the page still the world's; then the same list again, matched.
            let cases = [(true, false, false), (true, true, false), (true, false, true), (false, false, false)];
            for (whole, old_changed, new_changed) in cases {
                let len = rows + 1;
                assert_eq!(ask(&mut w, 55, section, 0, 0, None, None).0, 0);
                if old_changed {
                    assert_eq!(ask(&mut w, 48, items[1], 0, 0, Some(b"class"), Some(b"gone")).0, 0);
                }
                let (ul, new) = rows_list(&mut w, len, hovered, "row");
                assert_eq!(ask(&mut w, 52, section, ul, 0, None, None).0, 0);
                if new_changed {
                    assert_eq!(ask(&mut w, 48, new[1], 0, 0, Some(b"title"), Some(b"t")).0, 0);
                }
                let kinds = end_turn(&mut w, &mut model);
                assert_eq!(kinds.iter().any(|k| k == "insert"), whole, "{rows} rows, {len}: {kinds:?}");
                items = new;
            }
            // An old item put back in the page is a node of its own again, by another id than its successor's.
            let back = ask(&mut w, 13, 0, 0, 0, Some(b"li"), None).1;
            assert_eq!(ask(&mut w, 52, section, back, 0, None, None).0, 0);
            end_turn(&mut w, &mut model);
            w.collect();
            end_turn(&mut w, &mut model);
        }
    }

    /// Random pages whose elements are emptied and filled again with copies of what they held (some copies changed
    /// before or after they are put back, some old children changed once out): after each turn the page rebuilt from
    /// the records is the world's, and many of the turns were matched (`settle`).
    #[test]
    fn children_replaced_by_their_copies_keep_the_page_and_its_records_in_step() {
        fn under(w: &FrogletWorld, e: i32, out: &mut Vec<i32>) {
            out.push(e);
            for &c in &w.nodes[&e].children {
                under(w, c, out);
            }
        }
        fn change(w: &mut FrogletWorld, rng: &mut Rng, top: i64) {
            let mut nodes = Vec::new();
            under(w, node_of(top).unwrap(), &mut nodes);
            let n = *rng.pick(&nodes);
            if w.is_element(n) {
                let value = *rng.pick(&["x", "y z", ""]);
                ask(w, 48, handle(n), 0, 0, Some(b"class"), Some(value.as_bytes()));
            } else {
                ask(w, 41, handle(n), 0, 0, Some(rng.pick(&["a", "b", ""]).as_bytes()), None);
            }
        }
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        let (mut turns, mut matched) = (0, 0);
        for _ in 0..200 {
            let load = random_page(&mut rng);
            let mut w = world(&load);
            let mut model = Model::default();
            model.materialize(json::parse(&load).unwrap().get("document").unwrap());
            for turn in 0..20 {
                let mut elements: Vec<i32> = w.nodes.keys().copied().filter(|&e| w.in_page(e) && w.is_element(e)).collect();
                elements.sort_unstable();
                let p = *rng.pick(&elements);
                let kids: Vec<i64> = w.nodes[&p].children.iter().map(|&c| handle(c)).collect();
                let copies: Vec<Reply> = kids.iter().map(|&k| ask(&mut w, 71, k, 0, 1, None, None)).collect();
                if kids.is_empty() || copies.iter().any(|c| c.0 != 0) || ask(&mut w, 55, handle(p), 0, 0, None, None).0 != 0 {
                    end_turn(&mut w, &mut model);
                    continue;
                }
                let copies: Vec<i64> = copies.iter().map(|c| c.1).collect();
                for _ in 0..rng.below(3) {
                    let c = *rng.pick(&copies);
                    change(&mut w, &mut rng, c);
                }
                if rng.below(5) == 0 {
                    let k = *rng.pick(&kids);
                    change(&mut w, &mut rng, k);
                }
                for &c in &copies {
                    // (Refused for a few: a <title> or a <script> of the logic's.)
                    ask(&mut w, 52, handle(p), c, 0, None, None);
                }
                if rng.below(5) == 0 {
                    let c = *rng.pick(&copies);
                    change(&mut w, &mut rng, c);
                }
                let kinds = end_turn(&mut w, &mut model);
                turns += 1;
                if !kinds.iter().any(|k| k == "insert" || k == "remove" || k == "text") {
                    matched += 1;
                }
                if turn % 7 == 6 {
                    w.collect();
                }
            }
        }
        eprintln!("{turns} turns, {matched} matched");
        assert!(matched * 4 > turns, "{matched} of {turns} turns matched");
    }

    /// clientWidth/Height and offsetLeft/Top/Width/Height (ops 89 to 94): an element's box from the layout, 0 where
    /// there is none (no window here); refused on what is not an element (the document, the window, a node let go).
    #[test]
    fn boxes_are_an_elements_and_zero_without_a_layout() {
        let mut w = world(PAGE);
        for op in 89..=94 {
            let r = ask(&mut w, op, handle(7), 0, -1, None, None);
            assert_eq!((r.0, r.1), (0, 0), "op {op} on an element");
            for node in [DOCUMENT, WINDOW, handle(999)] {
                assert_ne!(ask(&mut w, op, node, 0, -1, None, None).0, 0, "op {op} on {node}");
            }
        }
    }

    /// getBoundingClientRect's members (ops 142 to 147): the drawn box's (26 to 29 of the layout), its right and bottom
    /// summed, 0 where there is no layout (no window here) and refused on what is not an element.
    #[test]
    fn a_bounding_rect_is_the_drawn_box() {
        let mut layout = vec![0.0; 30];
        layout[..4].copy_from_slice(&[1.0, 2.0, 3.0, 4.0]);
        layout[26..].copy_from_slice(&[12.4, 30.6, 641.0, 480.5]);
        let read: Vec<i64> = (142..=147).map(|op| drawn_rect_value(&layout, op)).collect();
        assert_eq!(read, [12, 31, 641, 481, 653, 511]);
        assert_eq!(drawn_rect_value(&[], 146), 0);
        assert_eq!(drawn_rect_value(&layout[..29], 144), 0, "a layout cut short");
        layout[28] = f64::NAN;
        assert_eq!(drawn_rect_value(&layout, 144), 0);
        let mut w = world(PAGE);
        for op in 142..=147 {
            let r = ask(&mut w, op, handle(7), 0, -1, None, None);
            assert_eq!((r.0, r.1), (0, 0), "op {op} on an element");
            for node in [DOCUMENT, WINDOW, handle(999)] {
                assert_ne!(ask(&mut w, op, node, 0, -1, None, None).0, 0, "op {op} on {node}");
            }
        }
    }

    /// A field's value set (74) before it is in the page goes into the page with it, as its attribute: a component's
    /// `<input value={…}>` shows its value. Once in the page, the value is the field's own (73 reads it back).
    #[test]
    fn a_fields_value_set_before_it_is_in_the_page_goes_with_it() {
        let mut w = world(PAGE);
        let (_, input, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("input"), None);
        assert_eq!(ask(&mut w, 74, input, -1, -1, t("my_project"), None).0, 0);
        let e = node_of(input).unwrap();
        assert_eq!(w.attr(e, "value"), Some("my_project"));
        assert_eq!(ask(&mut w, 52, handle(7), input, -1, None, None).0, 0);
        assert_eq!(ask(&mut w, 74, input, -1, -1, t("typed"), None).0, 0);
        assert_eq!(w.attr(e, "value"), Some("my_project"), "in the page, the value is a property");
        assert_eq!(ask(&mut w, 73, input, -1, -1, None, None).2.as_deref(), Some("typed"));
    }

    /// A field whose `value` follows a state (Froglet gives it as the attribute, 48) shows the state's new value, over
    /// what was typed too: a textarea, which its attribute says nothing of, kept its first text.
    #[test]
    fn a_field_follows_the_state_its_value_is_bound_to() {
        let mut w = world(PAGE);
        let area = handle(12);
        for (typed, state) in [(None, "second"), (Some("typed over"), "third")] {
            if let Some(typed) = typed {
                w.dom().values.insert(12, typed.into());
            }
            w.records.clear();
            assert_eq!(ask(&mut w, 48, area, -1, -1, t("value"), t(state)).0, 0);
            let records = w.records_text();
            assert!(records.contains(&format!(r#"{{"o":"prop","i":12,"n":"value","v":"{state}"}}"#)), "{records}");
            assert_eq!(ask(&mut w, 73, area, -1, -1, None, None).2.as_deref(), Some(state));
        }
        // The state given what was just typed: the field is left as it is, its caret too.
        w.dom().values.insert(12, "typed again".into());
        w.records.clear();
        assert_eq!(ask(&mut w, 48, area, -1, -1, t("value"), t("typed again")).0, 0);
        let records = w.records_text();
        assert!(!records.contains(r#""o":"prop""#), "{records}");
    }

    /// What a field was given before it is in the page (a textarea's value, bound or set, a list's choice, a box's check
    /// mark) is told to the page after it: the page gets the element with its attributes alone, and showed it empty.
    #[test]
    fn what_a_field_holds_before_it_is_in_the_page_is_told_after_it() {
        for op in [48, 74] {
            let mut w = world(PAGE);
            let (_, form, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("form"), None);
            let mut make = |w: &mut FrogletWorld, parent: i64, tag: &str| {
                let made = ask(w, 13, DOCUMENT, -1, -1, t(tag), None).1;
                assert_eq!(ask(w, 52, parent, made, -1, None, None).0, 0);
                made
            };
            let (area, list, tick) = (make(&mut w, form, "textarea"), make(&mut w, form, "select"), make(&mut w, form, "input"));
            let options: Vec<i32> = ["fr", "en"]
                .into_iter()
                .map(|v| {
                    let o = make(&mut w, list, "option");
                    assert_eq!(ask(&mut w, 41, o, -1, -1, t(v), None).0, 0);
                    node_of(o).unwrap()
                })
                .collect();
            for (field, value) in [(area, "Bonjour"), (list, "en")] {
                let (one, two) = if op == 48 { (t("value"), t(value)) } else { (t(value), None) };
                assert_eq!(ask(&mut w, op, field, -1, -1, one, two).0, 0);
            }
            assert_eq!(ask(&mut w, 76, tick, -1, 1, None, None).0, 0);
            w.records.clear();
            assert_eq!(ask(&mut w, 52, handle(7), form, -1, None, None).0, 0);
            let records = w.records_text();
            let (area, tick) = (node_of(area).unwrap(), node_of(tick).unwrap());
            for told in [
                format!(r#"{{"o":"prop","i":{area},"n":"value","v":"Bonjour"}}"#),
                format!(r#"{{"o":"prop","i":{},"n":"selected","v":false}}"#, options[0]),
                format!(r#"{{"o":"prop","i":{},"n":"selected","v":true}}"#, options[1]),
                format!(r#"{{"o":"prop","i":{tick},"n":"checked","v":true}}"#),
            ] {
                let at = records.find(&told).unwrap_or_else(|| panic!("op {op}: no {told} in {records}"));
                assert!(records.find(r#""o":"insert""#).is_some_and(|insert| insert < at), "op {op}: {told} before its element");
            }
        }
    }

    fn text_of(w: &mut FrogletWorld, node: i64) -> String {
        let r = ask(w, 40, node, -1, -1, None, None);
        assert_eq!(r.0, 0, "textContent of {node}: {:?}", r.2);
        r.2.unwrap_or_default()
    }

    /// createTextNode (19), createDocumentFragment (20), append/prepend of a String (160/161), a text node's data (41).
    #[test]
    fn text_nodes_fragments_and_strings() {
        let mut w = world(PAGE);
        let div = handle(7);
        let (status, text, ..) = ask(&mut w, 19, DOCUMENT, -1, -1, t("<b>hi</b>"), None);
        assert_eq!(status, 0);
        assert!(w.nodes[&node_of(text).unwrap()].tag.is_none(), "a text node");
        assert_eq!(ask(&mut w, 52, div, text, -1, None, None).0, 0);
        assert_eq!(text_of(&mut w, div), "hello<b>hi</b>");
        assert_eq!(ask(&mut w, 160, div, -1, -1, t(" end"), None).0, 0);
        assert_eq!(ask(&mut w, 161, div, -1, -1, t("start "), None).0, 0);
        assert_eq!(text_of(&mut w, div), "start hello<b>hi</b> end");
        assert_eq!(w.nodes[&7].children.len(), 4, "one text node for each string, none parsed");
        // A fragment: filled, then put in the page (its children move, it stays empty).
        let (_, fragment, ..) = ask(&mut w, 20, DOCUMENT, -1, -1, None, None);
        assert_eq!(w.nodes[&node_of(fragment).unwrap()].tag.as_deref(), Some("#fragment"));
        assert_eq!(ask(&mut w, 160, fragment, -1, -1, t("a"), None).0, 0);
        let (_, span, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("span"), None);
        assert_eq!(ask(&mut w, 52, fragment, span, -1, None, None).0, 0);
        assert_eq!(ask(&mut w, 161, fragment, -1, -1, t("z"), None).0, 0);
        assert_eq!(text_of(&mut w, fragment), "za");
        assert_eq!(ask(&mut w, 52, div, fragment, -1, None, None).0, 0);
        assert!(w.nodes[&node_of(fragment).unwrap()].children.is_empty());
        assert_eq!(text_of(&mut w, div), "start hello<b>hi</b> endza");
        // A text node's data, set.
        assert_eq!(ask(&mut w, 41, text, -1, -1, t("mid"), None).0, 0);
        assert_eq!(text_of(&mut w, div), "start hellomid endza");
        // Refused: text into the elements that take none, by any of these ways; the title's own text node.
        for op in [160, 161] {
            for e in [5, 11, 3] {
                assert_eq!(ask(&mut w, op, handle(e), -1, -1, t("alert(1)"), None).0, 1, "op {op} on {e}");
            }
        }
        let (_, loose, ..) = ask(&mut w, 19, DOCUMENT, -1, -1, t("x"), None);
        assert_eq!(ask(&mut w, 52, handle(5), loose, -1, None, None).0, 1, "a text node into a style");
        let refusal = ask(&mut w, 41, handle(4), -1, -1, t("new title"), None);
        assert_eq!((refusal.0, refusal.2.as_deref()), (1, Some("The text of a title element cannot be set.")));
        assert_eq!(w.nodes[&4].text.as_deref(), Some("T"));
        // Nodes that are not elements take no strings.
        assert_eq!(ask(&mut w, 160, text, -1, -1, t("x"), None).0, 1);
        assert_ne!(ask(&mut w, 160, DOCUMENT, -1, -1, t("x"), None).0, 0, "the document takes no strings");
    }

    /// dataset (165 get, 166 set, 167 delete, 168 has): rowId is data-row-id; names with a hyphen before a lower-case
    /// letter are refused; the value goes through setAttribute's checks (data-* takes anything).
    #[test]
    fn dataset_is_the_data_attributes() {
        let mut w = world(PAGE);
        let div = handle(7);
        assert_eq!(ask(&mut w, 166, div, -1, -1, t("rowId"), t("7")).0, 0);
        assert_eq!(w.nodes[&7].attrs.iter().find(|(k, _)| k == "data-row-id").map(|(_, v)| v.as_str()), Some("7"));
        assert_eq!(ask(&mut w, 165, div, -1, -1, t("rowId"), None).2.as_deref(), Some("7"));
        assert_eq!(ask(&mut w, 168, div, -1, -1, t("rowId"), None).1, 1);
        assert_eq!(ask(&mut w, 168, div, -1, -1, t("row"), None).1, 0);
        assert_eq!(ask(&mut w, 165, div, -1, -1, t("row"), None).2, None, "a missing entry is null");
        assert_eq!(ask(&mut w, 166, div, -1, -1, t("x"), t("javascript:alert(1)")).0, 0, "data-x is no URL");
        assert_eq!(ask(&mut w, 166, div, -1, -1, t("onClick"), t("y")).0, 0, "data-on-click is no handler");
        assert_eq!(ask(&mut w, 167, div, -1, -1, t("rowId"), None).0, 0);
        assert_eq!(ask(&mut w, 168, div, -1, -1, t("rowId"), None).1, 0);
        for name in ["row-id", "a-b", "-x"] {
            let r = ask(&mut w, 166, div, -1, -1, t(name), t("v"));
            assert_eq!(r.0, 1, "{name}");
            assert!(r.2.unwrap().contains("is not a dataset name"));
        }
        assert_eq!(ask(&mut w, 166, div, -1, -1, t("a b"), t("v")).0, 1, "data-a b is no attribute name");
        assert_eq!(ask(&mut w, 166, div, -1, -1, t("A-B"), t("v")).0, 0, "a hyphen before an upper-case letter is kept");
        assert!(w.nodes[&7].attrs.iter().any(|(k, _)| k == "data--a--b"));
        let records = { let r = w.records_text(); w.records.clear(); r };
        assert!(records.contains("data-row-id") && !records.contains("\"rowId\""), "{records}");
    }

    const BIND_PAGE: &str = r##"{"document":{"i":0,"t":"#document","a":{},"c":[{"i":1,"t":"html","a":{},"c":[
        {"i":2,"t":"head","a":{},"c":[{"i":3,"t":"title","a":{"data-text":"name"},"c":[{"i":4,"x":"T"}]}]},
        {"i":6,"t":"body","a":{},"c":[
          {"i":7,"t":"section","a":{"class":"k","data-class-on":"flag"},"c":[
            {"i":8,"t":"span","a":{"data-text":"name"},"c":[{"i":9,"x":"old"}]},
            {"i":10,"t":"a","a":{"data-attr-href":"link","data-attr-title":"n.deep","data-show":"flag"},"c":[]},
            {"i":11,"t":"li","a":{"data-key":"x","data-text":"name"},"c":[{"i":12,"x":"keep"}]},
            {"i":13,"t":"template","a":{},"c":[{"i":14,"t":"b","a":{"data-text":"name"},"c":[]}]},
            {"i":15,"t":"i","a":{"data-text":"list"},"c":[]},
            {"i":16,"t":"u","a":{"data-attr-disabled":"flag","data-attr-title":"missing"},"c":[]},
            {"i":17,"t":"p","a":{"data-text":"missing"},"c":[{"i":18,"t":"template","a":{},"c":[{"i":19,"x":"hidden text"}]}]}]},
          {"i":20,"t":"div","a":{"data-attr-onclick":"name"},"c":[]},
          {"i":21,"t":"div","a":{"data-attr-href":"name"},"c":[]}]}]}]}}"##;

    fn attr_of(w: &FrogletWorld, e: i32, name: &str) -> Option<String> {
        w.nodes[&e].attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    /// dom.bind (170): data-text, data-show, data-attr-*, data-class-*, by a member or a dotted path; not into a
    /// template's content nor an element that carries data-key; written only where something changes.
    #[test]
    fn bind_fills_an_element_and_what_is_under_it() {
        let mut w = world(BIND_PAGE);
        let section = handle(7);
        let value = "{\"name\":\"Ann\",\"flag\":true,\"link\":\"https://x/\",\"n\":{\"deep\":1.50e0},\"list\":[1,\"a\\b\\\"\",null,{\"z\":2,\"a\":false,\"z\":3}]}";
        let r = ask(&mut w, 170, 0, section, -1, t(value), None);
        assert_eq!(r.0, 0, "{:?}", r.2);
        assert_eq!(attr_of(&w, 7, "class").as_deref(), Some("k on"));
        assert_eq!(text_of(&mut w, handle(8)), "Ann");
        assert_eq!(attr_of(&w, 10, "href").as_deref(), Some("https://x/"));
        assert_eq!(attr_of(&w, 10, "title").as_deref(), Some("1.50e0"), "a number as it is written");
        assert_eq!(attr_of(&w, 10, "hidden"), None);
        assert_eq!(text_of(&mut w, handle(11)), "keep", "a dom.list item is its render's");
        assert_eq!(w.nodes[&14].children.len(), 0, "a template's content is not bound");
        assert_eq!(text_of(&mut w, handle(15)), "[1,\"a\\b\\\"\",null,{\"z\":3,\"a\":false}]", "JSON.stringify's text");
        assert_eq!(attr_of(&w, 16, "disabled").as_deref(), Some(""), "true is an empty attribute");
        assert_eq!(attr_of(&w, 16, "title"), None);
        assert_eq!(w.nodes[&17].children.len(), 1, "a template's text is not its parent's: nothing to write");
        // Again with the same value: nothing written.
        let _ = std::mem::take(&mut w.records);
        assert_eq!(ask(&mut w, 170, 0, section, -1, t(value), None).0, 0);
        assert_eq!(w.records_text(), "", "a bind that changes nothing writes nothing");
        // Another value: removed, hidden, the class off.
        let r = ask(&mut w, 170, 0, section, -1, t("{\"name\":\"Bob\",\"flag\":false,\"link\":null}"), None);
        assert_eq!(r.0, 0, "{:?}", r.2);
        assert_eq!(attr_of(&w, 7, "class").as_deref(), Some("k"));
        assert_eq!(text_of(&mut w, handle(8)), "Bob");
        assert_eq!((attr_of(&w, 10, "href"), attr_of(&w, 10, "title")), (None, None));
        assert_eq!(attr_of(&w, 10, "hidden").as_deref(), Some(""));
        assert_eq!(attr_of(&w, 16, "disabled"), None);
        assert_eq!(text_of(&mut w, handle(15)), "");
        assert_eq!(w.nodes[&15].children.len(), 0, "an empty text is no text node");
        assert_eq!(w.nodes[&17].children.len(), 1);
        // Refused: a handler attribute, a script URL, a title's text, what is not JSON, what is not an element.
        let r = ask(&mut w, 170, 0, handle(20), -1, t("{\"name\":\"alert(1)\"}"), None);
        assert_eq!(r.0, 1);
        assert!(r.2.unwrap().contains("onclick"));
        assert_eq!(ask(&mut w, 170, 0, handle(20), -1, t("{\"name\":null}"), None).0, 0, "nothing to write is no refusal");
        assert_eq!(ask(&mut w, 170, 0, handle(21), -1, t("{\"name\":\" JaVaScRiPt:x\"}"), None).0, 1);
        assert_eq!(ask(&mut w, 170, 0, handle(21), -1, t("{\"name\":\"https://e.x/\"}"), None).0, 0);
        let r = ask(&mut w, 170, 0, handle(3), -1, t("{\"name\":\"new\"}"), None);
        assert_eq!((r.0, r.2.as_deref()), (1, Some("The text of a title element cannot be set.")));
        assert_eq!(ask(&mut w, 170, 0, handle(3), -1, t("{\"name\":\"T\"}"), None).0, 0, "the same text is not written");
        for bad in ["{", "", "{\"a\":1,}", "[1 2]", "nul", "\"\\x\"", "01", "1.", "{\"a\" 1}", "\"\u{1}\""] {
            let r = ask(&mut w, 170, 0, section, -1, t(bad), None);
            assert_eq!((r.0, r.2.as_deref()), (1, Some("dom.bind was given a value that is not JSON.")), "{bad:?}");
        }
        let deep = format!("{}{}", "[".repeat(300), "]".repeat(300));
        assert_eq!(ask(&mut w, 170, 0, section, -1, t(&deep), None).0, 1, "nested past 256 levels");
        let (_, fragment, ..) = ask(&mut w, 20, DOCUMENT, -1, -1, None, None);
        assert_eq!(ask(&mut w, 170, 0, fragment, -1, t("{}"), None).0, 1);
        let (_, text, ..) = ask(&mut w, 19, DOCUMENT, -1, -1, t("x"), None);
        assert_eq!(ask(&mut w, 170, 0, text, -1, t("{}"), None).0, 1);
        let records = { let r = w.records_text(); w.records.clear(); r };
        for word in ["onclick", "javascript", "JaVaScRiPt", "alert"] {
            assert!(!records.contains(word), "{word} reached the page: {records}");
        }
    }

    #[test]
    fn bind_reads_json_as_the_web_build_does() {
        let v = bind_json(" { \"a\" : [ 1 , -0.5E+3 , true , false , null ] , \"b\" : \"\\u00e9\\ud83d\\ude00\\ud800x\\udc00\\/\" } ").unwrap();
        assert_eq!(
            v,
            BindValue::Object(vec![
                (
                    "a".into(),
                    BindValue::Array(vec![
                        BindValue::Number("1".into()),
                        BindValue::Number("-0.5E+3".into()),
                        BindValue::Bool(true),
                        BindValue::Bool(false),
                        BindValue::Null
                    ])
                ),
                ("b".into(), BindValue::Text("é😀\u{fffd}x\u{fffd}/".into())),
            ])
        );
        assert_eq!(bind_show(Some(&v)), "{\"a\":[1,-0.5E+3,true,false,null],\"b\":\"é😀\u{fffd}x\u{fffd}/\"}");
        assert_eq!(bind_show(Some(&BindValue::Text("\u{1}\u{8}\u{c}\n\r\t\"\\\u{7f}".into()))), "\u{1}\u{8}\u{c}\n\r\t\"\\\u{7f}");
        assert_eq!(
            bind_show(Some(&BindValue::Array(vec![BindValue::Text("\u{1}\u{8}\u{c}\n\r\t\"\\\u{7f}\u{1f}".into())]))),
            "[\"\\u0001\\b\\f\\n\\r\\t\\\"\\\\\u{7f}\\u001f\"]"
        );
        // A high surrogate followed by an escape that is not a low one: U+FFFD, and the escape read on its own.
        assert_eq!(bind_json(r#""\ud800\u0041\udbff\ud800\udc00""#), Some(BindValue::Text("\u{fffd}A\u{fffd}\u{10000}".into())));
        assert_eq!(bind_json("{\"a\":1,\"b\":2,\"a\":3}"), Some(BindValue::Object(vec![("a".into(), BindValue::Number("3".into())), ("b".into(), BindValue::Number("2".into()))])));
        let depth = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        assert!(bind_json(&depth(256)).is_some() && bind_json(&depth(257)).is_none());
        for bad in ["-", "+1", ".5", "1e", "tru", "\"\\u12G4\"", "\"\\u+123\"", "[1,]", "{,}", "1 2", "\"abc"] {
            assert_eq!(bind_json(bad), None, "{bad}");
        }
        assert_eq!(bind_look(&v, "a.b"), None, "a path through an array");
        assert_eq!(bind_look(&v, "b"), Some(&BindValue::Text("é😀\u{fffd}x\u{fffd}/".into())));
        assert_eq!(dataset_attribute("rowIdX").unwrap(), "data-row-id-x");
        assert_eq!(dataset_attribute("é").unwrap(), "data-é");
    }

    // ── dom.bind against a model: random elements with bindings, random values; the model is the web build's `$fg`
    // written again here, on a tree of its own ──

    #[derive(Clone, Debug, PartialEq)]
    enum MV {
        Null,
        Bool(bool),
        Num(&'static str),
        Str(String),
        Arr(Vec<MV>),
        Obj(Vec<(String, MV)>),
    }

    #[derive(Clone, Debug, PartialEq)]
    struct MNode {
        tag: Option<String>,
        attrs: Vec<(String, String)>,
        text: Option<String>,
        kids: Vec<MNode>,
    }

    fn snapshot(w: &FrogletWorld, e: i32) -> MNode {
        let n = &w.nodes[&e];
        MNode { tag: n.tag.clone(), attrs: n.attrs.clone(), text: n.text.clone(), kids: n.children.iter().map(|&c| snapshot(w, c)).collect() }
    }

    fn m_json(v: &MV, rng: &mut Rng, out: &mut String) {
        let space = |rng: &mut Rng, out: &mut String| {
            if rng.below(4) == 0 {
                out.push_str(rng.pick(&[" ", "\n", "\t ", "\r\n"]));
            }
        };
        space(rng, out);
        match v {
            MV::Null => out.push_str("null"),
            MV::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            MV::Num(n) => out.push_str(n),
            MV::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str(if rng.below(2) == 0 { "\\\\" } else { "\\u005C" }),
                        '/' if rng.below(2) == 0 => out.push_str("\\/"),
                        c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04X}", c as u32)),
                        c if (c as u32) > 0xffff && rng.below(2) == 0 => {
                            let mut units = [0u16; 2];
                            for u in c.encode_utf16(&mut units) {
                                out.push_str(&format!("\\u{u:04x}"));
                            }
                        }
                        c if c.is_ascii_alphabetic() && rng.below(6) == 0 => out.push_str(&format!("\\u{:04x}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            MV::Arr(items) => {
                out.push('[');
                for (i, x) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    m_json(x, rng, out);
                }
                space(rng, out);
                out.push(']');
            }
            MV::Obj(members) => {
                out.push('{');
                for (i, (k, x)) in members.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    m_json(&MV::Str(k.clone()), rng, out);
                    space(rng, out);
                    out.push(':');
                    m_json(x, rng, out);
                }
                space(rng, out);
                out.push('}');
            }
        }
        space(rng, out);
    }

    fn m_value(rng: &mut Rng, depth: usize) -> MV {
        match if depth == 0 { 5 } else { rng.below(if depth > 2 { 4 } else { 6 }) } {
            0 => MV::Null,
            1 => MV::Bool(rng.below(2) == 0),
            2 => MV::Num(*rng.pick(&["0", "-1.50", "1e3", "2"])),
            3 => MV::Str(rng.pick(&["x", "", "javascript:alert(1)", " JaVa\tScRiPt:x", "https://a/", "q\"\\\u{8}é😀/", "on", "data-text"]).to_string()),
            4 => MV::Arr((0..rng.below(3)).map(|_| m_value(rng, depth + 1)).collect()),
            _ => {
                let mut members: Vec<(String, MV)> = Vec::new();
                for _ in 0..rng.below(if depth == 0 { 7 } else { 4 }) {
                    let k = rng.pick(&["a", "b", "c", "d", "e"]).to_string();
                    let x = m_value(rng, depth + 1);
                    match members.iter_mut().find(|(n, _)| *n == k) {
                        Some(m) => m.1 = x,
                        None => members.push((k, x)),
                    }
                }
                MV::Obj(members)
            }
        }
    }

    fn m_look<'v>(v: &'v MV, path: &str) -> Option<&'v MV> {
        let mut at = v;
        for part in path.split('.') {
            match at {
                MV::Obj(members) => at = &members.iter().find(|(k, _)| k == part)?.1,
                _ => return None,
            }
        }
        Some(at)
    }

    fn m_on(v: Option<&MV>) -> bool {
        !matches!(v, None | Some(MV::Null) | Some(MV::Bool(false)))
    }

    fn m_stringify(v: &MV) -> String {
        match v {
            MV::Null => "null".into(),
            MV::Bool(b) => b.to_string(),
            MV::Num(n) => n.to_string(),
            MV::Str(s) => {
                let mut o = String::from("\"");
                for c in s.chars() {
                    match c {
                        '"' => o.push_str("\\\""),
                        '\\' => o.push_str("\\\\"),
                        '\n' => o.push_str("\\n"),
                        '\r' => o.push_str("\\r"),
                        '\t' => o.push_str("\\t"),
                        '\u{8}' => o.push_str("\\b"),
                        '\u{c}' => o.push_str("\\f"),
                        c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
                        c => o.push(c),
                    }
                }
                o.push('"');
                o
            }
            MV::Arr(items) => format!("[{}]", items.iter().map(m_stringify).collect::<Vec<_>>().join(",")),
            MV::Obj(members) => format!(
                "{{{}}}",
                members.iter().map(|(k, x)| format!("{}:{}", m_stringify(&MV::Str(k.clone())), m_stringify(x))).collect::<Vec<_>>().join(",")
            ),
        }
    }

    fn m_show(v: Option<&MV>) -> String {
        match v {
            None | Some(MV::Null) => String::new(),
            Some(MV::Str(s)) => s.clone(),
            Some(v) => m_stringify(v),
        }
    }

    impl MNode {
        fn get(&self, name: &str) -> Option<&str> {
            self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
        }
        fn put(&mut self, name: &str, value: Option<String>) {
            match (value, self.attrs.iter().position(|(k, _)| k == name)) {
                (Some(v), Some(i)) => self.attrs[i].1 = v,
                (Some(v), None) => self.attrs.push((name.to_string(), v)),
                (None, Some(i)) => {
                    self.attrs.remove(i);
                }
                (None, None) => {}
            }
        }
        /// textContent as a browser has it: a template's children are its content's, not under it.
        fn shown(&self) -> String {
            match self.tag.as_deref() {
                None => self.text.clone().unwrap_or_default(),
                Some("template") => String::new(),
                _ => self.kids.iter().map(MNode::shown).collect(),
            }
        }
        fn is_element(&self) -> bool {
            self.tag.as_deref().is_some_and(|t| !t.starts_with('#'))
        }
    }

    /// The model's bind: Err where the web build would throw (the writes before it stay).
    fn m_bind(n: &mut MNode, v: &MV) -> Result<(), ()> {
        let mut names: Vec<String> = n.attrs.iter().map(|(k, _)| k.clone()).collect();
        names.sort();
        for name in names {
            let Some(path) = n.get(&name).map(str::to_string) else { continue };
            if name == "data-text" {
                let s = m_show(m_look(v, &path));
                if n.shown() != s {
                    if matches!(n.tag.as_deref(), Some("title" | "script" | "style")) {
                        return Err(());
                    }
                    n.kids = if s.is_empty() { Vec::new() } else { vec![MNode { tag: None, attrs: Vec::new(), text: Some(s), kids: Vec::new() }] };
                }
            } else if name == "data-show" {
                let hide = !m_on(m_look(v, &path));
                if n.get("hidden").is_some() != hide {
                    n.put("hidden", hide.then(String::new));
                }
            } else if let Some(a) = name.strip_prefix("data-attr-").filter(|a| !a.is_empty()) {
                let x = m_look(v, &path);
                if !m_on(x) {
                    n.put(a, None);
                } else {
                    let s = if x == Some(&MV::Bool(true)) { String::new() } else { m_show(x) };
                    if n.get(a) != Some(s.as_str()) {
                        let url: String = s.chars().filter(|&c| c > ' ').collect::<String>().to_ascii_lowercase();
                        if a.starts_with("on") || (a == "href" && url.starts_with("javascript:")) {
                            return Err(());
                        }
                        n.put(a, Some(s));
                    }
                }
            } else if let Some(c) = name.strip_prefix("data-class-").filter(|c| !c.is_empty()) {
                let want = m_on(m_look(v, &path));
                let had = n.get("class").is_some();
                let mut tokens: Vec<String> = Vec::new();
                for t in n.get("class").unwrap_or("").split_ascii_whitespace() {
                    if !tokens.iter().any(|o| o == t) {
                        tokens.push(t.to_string());
                    }
                }
                if tokens.iter().any(|t| t == c) != want {
                    if want {
                        tokens.push(c.to_string());
                    } else {
                        tokens.retain(|t| t != c);
                    }
                    if had || !tokens.is_empty() {
                        n.put("class", Some(tokens.join(" ")));
                    }
                }
            }
        }
        if n.tag.as_deref() == Some("template") {
            return Ok(());
        }
        for k in &mut n.kids {
            if k.is_element() && k.get("data-key").is_none() {
                m_bind(k, v)?;
            }
        }
        Ok(())
    }

    /// Random elements with bindings (in the page, under the body), random values: the host leaves the tree the model
    /// leaves, refuses where it refuses (onclick, script URLs, a title's text), and nothing refused reaches the page.
    #[test]
    fn bind_does_what_the_model_does_on_random_elements_and_values() {
        const BINDINGS: &[&str] = &[
            "data-text", "data-show", "data-attr-title", "data-attr-href", "data-attr-onclick", "data-attr-hidden",
            "data-attr-class", "data-attr-data-text", "data-attr-data-show", "data-class-on", "data-class-x", "data-key",
            "class", "title", "hidden",
        ];
        const PATHS: &[&str] = &["a", "b", "c", "c.a", "c.d", "a.b.c", "missing", ""];
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        let (mut runs, mut refused, mut changed) = (0, 0, 0);
        for round in 0..400 {
            let mut w = world(PAGE);
            // A tree: built through the host's own calls.
            fn grow(w: &mut FrogletWorld, rng: &mut Rng, parent: i64, depth: usize) {
                for _ in 0..rng.below(if depth == 0 { 3 } else { 4 }) {
                    if rng.below(4) == 0 {
                        assert_eq!(ask(w, 160, parent, -1, -1, t(rng.pick(&["x", "", " two words ", "é😀"])), None).0, 0);
                        continue;
                    }
                    let tag = *rng.pick(&["div", "span", "template", "p", "li"]);
                    let (_, e, ..) = ask(w, 13, DOCUMENT, -1, -1, t(tag), None);
                    for _ in 0..rng.below(5) {
                        let name = *rng.pick(BINDINGS);
                        if name == "data-key" && rng.below(3) != 0 {
                            continue;
                        }
                        let value = if name.starts_with("data-") && name != "data-key" {
                            *rng.pick(PATHS)
                        } else {
                            *rng.pick(&["x", "on x", ""])
                        };
                        assert_eq!(ask(w, 48, e, -1, -1, t(name), t(value)).0, 0);
                    }
                    assert_eq!(ask(w, 52, parent, e, -1, None, None).0, 0);
                    if depth < 3 {
                        grow(w, rng, e, depth + 1);
                    }
                }
            }
            let (_, root, ..) = ask(&mut w, 13, DOCUMENT, -1, -1, t("div"), None);
            for _ in 0..rng.below(3) {
                assert_eq!(ask(&mut w, 48, root, -1, -1, t(rng.pick(BINDINGS)), t(rng.pick(PATHS))).0, 0);
            }
            grow(&mut w, &mut rng, root, 0);
            assert_eq!(ask(&mut w, 52, handle(6), root, -1, None, None).0, 0);
            // Bound several times over, each value against the tree as the previous left it.
            let r = node_of(root).unwrap();
            for _ in 0..3 {
                let value = m_value(&mut rng, 0);
                let mut text = String::new();
                m_json(&value, &mut rng, &mut text);
                let before = snapshot(&w, r);
                let mut model = before.clone();
                let expected = m_bind(&mut model, &value);
                if model != before {
                    changed += 1;
                }
                let _ = std::mem::take(&mut w.records);
                let (status, _, message, _) = ask(&mut w, 170, 0, root, -1, t(&text), None);
                runs += 1;
                assert_eq!(status == 0, expected.is_ok(), "round {round}: {text} gave {status} {message:?} on {:#?}", snapshot(&w, r));
                if status != 0 {
                    refused += 1;
                }
                assert_eq!(snapshot(&w, r), model, "round {round}: {text}");
                fn checked(n: &MNode) {
                    for (k, v) in &n.attrs {
                        assert!(check_attribute(k, v).is_ok(), "{k}={v:?}");
                    }
                    n.kids.iter().for_each(checked);
                }
                checked(&snapshot(&w, r));
                let _ = std::mem::take(&mut w.records);
            }
        }
        eprintln!("{runs} binds, {changed} that changed the tree, {refused} refused");
        assert!(changed > runs / 3 && refused > 20, "the random binds do too little");
    }
}
