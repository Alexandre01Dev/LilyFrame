//! Dedicated workers on threads of their own, as a browser runs them: a worker is a world of its own (its own QuickJS
//! runtime or V8 isolate, its own copy of the DOM's script in worker mode, its own native DOM) on a thread of its own,
//! never the thread of the page that made it. Before, a worker was a realm of the page's world, pumped by the page on
//! its thread: VS Code's web extension host (a worker) activated the built-in extensions on the thread that draws,
//! and the window answered nothing for some 25 s after its launch (measured 2026-11-25 with VsCompiled).
//!
//! - **Made**: `lily.worker.new` (0865-workers.js; the realm that asks gives the worker's options: its address, name,
//!   type, port, script, viewport, secure context and the page's clock). The thread makes the world (`new_world`,
//!   `__lily_worker` set before the DOM's script runs: the options without the script's text, which the scope takes
//!   once to run it, `lily.worker.source`), starts its scope (`__lily_worker_start`) and runs its event loop: it pumps
//!   the world (`__lily_pump`), then sleeps until the next task is due or it is woken.
//! - **Messages**: the native ports (ports.rs), one table for a page's world and all its workers' worlds, locked; a
//!   message to a world of another thread wakes that thread (a worker's: this module; a page's: the host, through the
//!   waker it gave with `lfjs_set_wake`).
//! - **The host**: a worker's world asks its host through the world that made it. Its own bridge checks what it asks as
//!   a worker's (trust.rs: console, script.load, fetch, resource.exists, random; the rest refused or unanswered); the
//!   request then waits for the thread of the world that made it, which serves it at its next entry from its host
//!   (`serve`, from `lfjs_call` and `lfjs_run_jobs`, outside any host call): checked again as a worker's, then given to
//!   that world's host with the realm that asks said to be a worker's (`lfjs_calling_realm`), its answer kept for the
//!   worker. So the host is only ever called on its own thread, as before, and serves a worker what it served a
//!   worker's realm. A nested worker's requests go up the same way, world by world.
//! - **Ended**: `terminate()` (`lily.worker.terminate`), the scope's `close()` (`lily.worker.close`), or the world that
//!   made it freed (`release`, from `lfjs_free`): the thread is told to stop, its engine interrupted
//!   (`lilyjs_interrupt`), and it frees its world and its ports. One whose engine does not stop sleeps for good
//!   (`sleep_for_good`).
//! - **Bounded**: at most `MAX_WORKERS` workers alive under one page (each a thread and an engine).
//!
//! There is no other way to run a worker: the worker as a realm of the page's world, called by the page on its stack,
//! is gone from both engines (C2-ter's second barrier: its stack held the page's frames).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::ports::{Hub, Ports, Waker};
use crate::world::World;
use crate::Lfjs;

/// At most this many workers alive under one page (its own and theirs): each is a thread and a JavaScript engine.
pub const MAX_WORKERS: usize = if cfg!(test) { 8 } else { 64 };

/// A worker thread's stack: the engine's own limit (`stack_size`) stays well inside it.
const THREAD_STACK: usize = 16 << 20;

/// How long the world that made a worker waits for its thread to end when that world is freed, before leaving it to
/// end on its own.
const JOIN_WAIT: Duration = Duration::from_secs(2);

/// A worker's id no realm can guess, nor count the process's workers by (what the realm that made it names it by; the
/// security audit of 2026-11-25, W6): the process's random hasher keys and the clock, as ports.rs's ids.
fn fresh_worker_id(taken: &[Child]) -> u64 {
    use std::hash::{BuildHasher, Hasher};
    loop {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_usize(taken.len());
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        let id = h.finish() & 0x001F_FFFF_FFFF_FFFF; // (exact in a JavaScript number, though it is passed as text)
        if id != 0 && !taken.iter().any(|c| c.id == id) {
            return id;
        }
    }
}

/// `LFJS_TRACE_WORKERS`: each worker started and ended, and each batch of their requests the thread that made them
/// served (how many, how long), on the error stream.
fn tracing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LFJS_TRACE_WORKERS").is_some())
}


/// A worker's request to the host, waiting for the thread of the world that made it.
struct Request {
    op: String,
    arg: Vec<u8>,
    /// Where the answer goes; None for one nothing waits for (console).
    reply: Option<Arc<Reply>>,
    /// The worker that asks: a request of a worker stopped while it waited is never served (`serve`).
    from: Option<Arc<Link>>,
    /// The worker it comes from, this one or one below it, is of an opaque origin (`Link::apart`).
    apart: bool,
}

#[derive(Default)]
struct Reply {
    /// The host's status and what it answered: None when it answered nothing (a file it does not give), which the
    /// worker sees as the page does (no result: `importScripts` a NetworkError, a nested Worker an error event), not
    /// as an empty script (the second-pass audit of worker-threads 03e9308, W11).
    answer: Mutex<Option<(c_int, Option<String>)>>,
    ready: Condvar,
}

/// At most this many requests, and this many bytes of them, wait for a world's thread: past either, the worker's
/// thread that asks waits for room (the security audit of 2026-11-25, W1: a worker logging 64 KiB lines in a loop
/// while its page was away for 5 s took 1.9 GiB outside its world's memory limit).
const MAX_QUEUED: usize = if cfg!(test) { 32 } else { 1024 };
const MAX_QUEUED_BYTES: usize = if cfg!(test) { 256 << 10 } else { 8 << 20 };

/// What one entry of a world's thread serves of its workers' requests at most, in number and in time (the request
/// being served when the time is up is finished): the rest waits for its next entry, asked for at once. (The same
/// audit: the page's next entry after those 5 s lasted 74.7 s, serving everything queued.)
const SERVED_AT_MOST: usize = if cfg!(test) { 8 } else { 256 };
const SERVING_TIME: Duration = Duration::from_millis(8);

/// How often a thread waiting for room looks at its worker's stop (a request taken tells it at once; a stop wakes the
/// worker's own wait, not this one). Long in the tests, which tell the two apart by it.
const ROOM_LOOKED_AT: Duration = Duration::from_millis(if cfg!(test) { 2000 } else { 50 });

#[derive(Default)]
struct Queue {
    list: VecDeque<Request>,
    /// The bytes of the requests waiting (their operations' names and arguments).
    bytes: usize,
}

/// The requests of a world's workers, shared with their threads, and how that world's thread is woken for them.
#[derive(Default)]
pub struct Requests {
    queue: Mutex<Queue>,
    /// Told when a request leaves the queue: a thread waiting for room looks again.
    room: Condvar,
    count: AtomicUsize,
    waker: Mutex<Option<Waker>>,
}

impl Requests {
    /// Puts a request in the queue, waiting for room while it is full (`MAX_QUEUED`, `MAX_QUEUED_BYTES`; a request
    /// larger than the bound goes alone). False, the request dropped, when `stopped` says so while it waits.
    fn push(&self, r: Request, stopped: &dyn Fn() -> bool) -> bool {
        let size = r.op.len() + r.arg.len();
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        while !queue.list.is_empty() && (queue.list.len() >= MAX_QUEUED || queue.bytes + size > MAX_QUEUED_BYTES) {
            if stopped() {
                return false;
            }
            // (Checked again now and then: a stop wakes the worker's thread, not this wait.)
            queue = self.room.wait_timeout(queue, ROOM_LOOKED_AT).unwrap_or_else(|e| e.into_inner()).0;
        }
        queue.bytes += size;
        queue.list.push_back(r);
        drop(queue);
        self.count.fetch_add(1, Ordering::SeqCst);
        self.wake();
        true
    }

    /// The next request to serve.
    fn take(&self) -> Option<Request> {
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        let r = queue.list.pop_front()?;
        queue.bytes -= r.op.len() + r.arg.len();
        self.count.fetch_sub(1, Ordering::SeqCst);
        drop(queue);
        self.room.notify_all();
        Some(r)
    }

    /// Every request waiting, taken out (the world freed).
    fn take_all(&self) -> Vec<Request> {
        let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.bytes = 0;
        self.count.store(0, Ordering::SeqCst);
        let all = queue.list.drain(..).collect();
        drop(queue);
        self.room.notify_all();
        all
    }

    fn wake(&self) {
        let waker = self.waker.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(w) = waker {
            w();
        }
    }

    /// How many requests wait, and their bytes.
    #[cfg(test)]
    fn waiting(&self) -> (usize, usize) {
        let queue = self.queue.lock().unwrap();
        (queue.list.len(), queue.bytes)
    }

    pub fn set_waker(&self, waker: Option<Waker>) {
        *self.waker.lock().unwrap_or_else(|e| e.into_inner()) = waker;
    }

    pub fn pending(&self) -> usize {
        self.count.load(Ordering::SeqCst)
    }

    pub fn has_waker(&self) -> bool {
        self.waker.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }
}

/// A world's workers (its slot): what their threads ask of it, and the workers themselves.
#[derive(Default)]
pub struct Workers {
    pub requests: Arc<Requests>,
    children: RefCell<Vec<Child>>,
}

struct Child {
    id: u64,
    link: Arc<Link>,
    /// The realm of the world that made it: only that one names it (terminate, lower), not an iframe's realm of the
    /// same world that guessed its id (W6).
    realm: i32,
}

/// One worker, shared by its thread and the world that made it.
pub struct Link {
    /// Where its requests to the host go: the requests of the world that made it.
    parent: Arc<Requests>,
    /// Told to stop (terminate, or the world that made it freed), or its scope closed itself.
    stop: AtomicBool,
    closing: AtomicBool,
    /// The page lowered to an untrustworthy address: so is the worker (`__lily_insecure`).
    lowered: AtomicBool,
    /// Its origin is opaque whatever its page's: its script is a data: URL's, or the worker that made it is one such (HTML's
    /// "set up a worker environment settings object"). Its host is told so (`lfjs_calling_realm`): before, a text a page
    /// ran in one read the page's site with its user's cookies.
    apart: AtomicBool,
    woken: Mutex<bool>,
    wake: Condvar,
    /// Its engine's world while it runs (for `lilyjs_interrupt`), 0 before and after.
    engine: Mutex<usize>,
    done: Mutex<bool>,
    ended: Condvar,
    /// Its script's text until its scope takes it to run it (`lily.worker.source`): never in the options its scope keeps
    /// (`without_source`).
    source: Mutex<Option<String>>,
}

impl Link {
    fn new(parent: Arc<Requests>) -> Link {
        Link {
            parent,
            stop: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            lowered: AtomicBool::new(false),
            apart: AtomicBool::new(false),
            woken: Mutex::new(false),
            wake: Condvar::new(),
            engine: Mutex::new(0),
            done: Mutex::new(false),
            ended: Condvar::new(),
            source: Mutex::new(None),
        }
    }

    /// Wakes the worker's thread (a message for it, a request of its own workers, or a stop).
    pub fn wake(&self) {
        *self.woken.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.wake.notify_all();
    }

    /// Sleeps until woken or, with a time, until then.
    fn sleep(&self, for_at_most: Option<Duration>) {
        let mut woken = self.woken.lock().unwrap_or_else(|e| e.into_inner());
        if !*woken {
            woken = match for_at_most {
                Some(d) => self.wake.wait_timeout(woken, d).unwrap_or_else(|e| e.into_inner()).0,
                None => self.wake.wait(woken).unwrap_or_else(|e| e.into_inner()),
            };
        }
        *woken = false;
    }

    /// Told to stop: woken, and its engine interrupted if it is running a script.
    fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake();
        let engine = self.engine.lock().unwrap_or_else(|e| e.into_inner());
        if *engine != 0 {
            // SAFETY: a live world (its thread clears this under the same lock before freeing it); the interrupt is
            // thread-safe.
            unsafe { crate::lilyjs_interrupt(*engine as *mut Lfjs) };
        }
    }

    fn apart(&self) -> bool {
        self.apart.load(Ordering::SeqCst)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn wait_ended(&self, for_at_most: Duration) -> bool {
        let done = self.done.lock().unwrap_or_else(|e| e.into_inner());
        let (done, _) = self.ended.wait_timeout_while(done, for_at_most, |d| !*d).unwrap_or_else(|e| e.into_inner());
        *done
    }
}

/// A `lily.worker.*` operation from realm `realm` of `world`.
pub fn op(world: &World, realm: i32, op: &str, arg: &str) -> Result<String, String> {
    match op {
        "lily.worker.new" => spawn(world, realm, arg),
        // Whether something wakes this world's thread when a worker has news for it (a host's lfjs_set_wake, a worker's
        // own thread): else the host is told to come back soon while workers live (0865-workers.js).
        "lily.worker.woken" => Ok(if world.slot::<Workers>().requests.has_waker() { "1" } else { "0" }.into()),
        "lily.worker.terminate" => {
            if let Some(child) = find(world, realm, arg) {
                child.stop();
            }
            Ok(String::new())
        }
        "lily.worker.lower" => {
            if let Some(child) = find(world, realm, arg) {
                child.lowered.store(true, Ordering::SeqCst);
                child.wake();
            }
            Ok(String::new())
        }
        // Whether this world's page was lowered: asked as its messages are taken, for the page lowers it before it posts the next.
        "lily.worker.lowered" => Ok(if world.link.borrow().as_ref().is_some_and(|l| l.lowered.load(Ordering::SeqCst)) { "1" } else { "0" }.into()),
        // Its script's text, given to its scope once, to run (0865-workers.js): kept by nothing of the bridge's after.
        "lily.worker.source" => Ok(world.link.borrow().as_ref().and_then(|l| l.source.lock().unwrap_or_else(|e| e.into_inner()).take()).unwrap_or_default()),
        // The worker's own scope closed itself: its thread ends after this turn.
        "lily.worker.close" => {
            if let Some(link) = world.link.borrow().as_ref() {
                link.closing.store(true, Ordering::SeqCst);
            }
            Ok(String::new())
        }
        _ => Err(format!("NotSupportedError: no bridge operation {op}")),
    }
}

fn find(world: &World, realm: i32, id: &str) -> Option<Arc<Link>> {
    let id: u64 = id.trim().trim_matches('"').parse().ok()?;
    world.slot::<Workers>().children.borrow().iter().find(|c| c.id == id && c.realm == realm).map(|c| c.link.clone())
}

/// The workers realm `realm` made, of one of the worlds `from`, are world `to`'s from now on (`Hub::moves`): it ends them as it goes.
/// Their requests of the host stay those of the world that started them, its page's.
pub(crate) fn moves(realm: i32, from: &[&World], to: &World) {
    for world in from {
        let Some(workers) = world.slot_if_made::<Workers>() else { continue };
        let made: Vec<Child> = {
            let mut children = workers.children.borrow_mut();
            let (gone, stay) = children.drain(..).partition(|c| c.realm == realm);
            *children = stay;
            gone
        };
        to.slot::<Workers>().children.borrow_mut().extend(made);
    }
}

/// The workers of a world: each one's id and the realm that made it (tests).
#[cfg(test)]
pub(crate) fn children_of(world: &World) -> Vec<(u64, i32)> {
    world.slot::<Workers>().children.borrow().iter().map(|c| (c.id, c.realm)).collect()
}

/// A JavaScript string literal of `text` (JSON's escapes; U+2028 and U+2029 too, which older engines took as line
/// ends).
fn js_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A worker made on a thread of its own; its id (what the realm that made it names it by).
fn spawn(world: &World, realm: i32, options: &str) -> Result<String, String> {
    let hub = world.slot::<Ports>().hub.clone();
    let workers = world.slot::<Workers>();
    let parsed = crate::json::Json::parse(options).ok();
    // The worker's end of its port, handed to it by the realm that makes it: closed if the worker never adopts it
    // (refused here, or ended before its scope started: `run`), with what was posted to it (W4).
    let port: Option<u64> = parsed.as_ref().and_then(|o| o.get("port").and_then(|p| p.str()).and_then(|p| p.trim().parse().ok()));
    let refused = |why: String| {
        if let Some(port) = port {
            hub.close_unadopted(port);
        }
        Err(why)
    };
    // Those already ended let go.
    workers.children.borrow_mut().retain(|c| !*c.link.done.lock().unwrap_or_else(|e| e.into_inner()));
    if hub.live_workers.fetch_add(1, Ordering::SeqCst) >= MAX_WORKERS {
        hub.live_workers.fetch_sub(1, Ordering::SeqCst);
        return refused(format!("NotSupportedError: at most {MAX_WORKERS} workers run at once."));
    }
    // The page's clock when the worker starts: its own goes on from there.
    let clock = parsed.as_ref().and_then(|o| o.get("clock").and_then(|c| c.num())).unwrap_or(0.0);
    let (options, source) = without_source(options, parsed.as_ref());
    let Ok(prelude) = CString::new(format!("globalThis.__lily_worker = {};", js_string(&options))) else {
        hub.live_workers.fetch_sub(1, Ordering::SeqCst);
        return refused("DataCloneError: a NUL in the worker's options".to_string());
    };
    // Its memory is the page's: the same limit, and what it takes counts against it (memory.rs's Family), so that a
    // page has no more by starting workers.
    let (memory_limit, stack_size) = world.limits.get();
    let family = world.memory.borrow().clone();
    let link = Arc::new(Link::new(workers.requests.clone()));
    *link.source.lock().unwrap_or_else(|e| e.into_inner()) = source;
    let of_data = parsed.as_ref().and_then(|o| o.get("href").and_then(|h| h.str())).is_some_and(|h| h.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("data:")));
    link.apart.store(of_data || world.link.borrow().as_ref().is_some_and(|l| l.apart()), Ordering::SeqCst);
    let id = fresh_worker_id(&workers.children.borrow());
    let thread_link = link.clone();
    let thread_hub = hub.clone();
    // What it is called by in the window's heap stats (`lfjs_heap_stats`): its name, else its script's file.
    let label = worker_label(parsed.as_ref());
    // (Whose entries of the code cache its scripts have: its page's.)
    let site = crate::code_cache::site();
    let spawned = std::thread::Builder::new()
        .name("lily-worker".to_string())
        .stack_size(THREAD_STACK)
        .spawn(move || run(thread_link, thread_hub, prelude, clock, (memory_limit, family), stack_size, port, label, site));
    match spawned {
        Ok(_) => {
            if tracing() {
                let href = parsed.as_ref().and_then(|o| o.get("href").and_then(|h| h.str()).map(str::to_string)).unwrap_or_default();
                eprintln!("lfjs worker {id}: started on its thread ({} alive), {}", hub.live_workers.load(Ordering::SeqCst), href.chars().take(120).collect::<String>());
            }
            workers.children.borrow_mut().push(Child { id, link, realm });
            Ok(id.to_string())
        }
        Err(e) => {
            hub.live_workers.fetch_sub(1, Ordering::SeqCst);
            refused(format!("NotSupportedError: the worker's thread could not start ({e})"))
        }
    }
}

/// A worker's options (`lily.worker.new`'s JSON) without its script's text, and that text apart. The options are its
/// scope's prelude (`__lily_worker`), which its scope parses and keeps for its life; the text goes to the worker's link
/// instead, for its scope to take once and run (`lily.worker.source`). In the options, the text was kept twice for the
/// worker's life: the prelude here, the parsed options in its heap (VS Code's editor and TextMate workers: 6.6 and 6.9
/// MB of large objects each). And the prelude, unique to each start (its port, its clock), was big enough to be written
/// to the code cache's folder as a mapped source each time (code_cache::mapped_source). Options that are not an object
/// holding a `source` string are given as they are.
pub(crate) fn without_source(options: &str, parsed: Option<&crate::json::Json>) -> (String, Option<String>) {
    use crate::json::Json;
    let Some(Json::Obj(members)) = parsed else { return (options.to_string(), None) };
    let Some(source) = members.iter().find(|(k, _)| k == "source").and_then(|(_, v)| v.str()) else {
        return (options.to_string(), None);
    };
    let rest = Json::Obj(members.iter().filter(|(k, _)| k != "source").cloned().collect());
    (rest.to_text(), Some(source.to_string()))
}

/// A worker's name in its options, else the last part of its script's address (a blob's or a data URL's: its scheme),
/// at most 80 characters.
pub(crate) fn worker_label(options: Option<&crate::json::Json>) -> String {
    let get = |key: &str| options.and_then(|o| o.get(key).and_then(|v| v.str()).map(str::to_string)).filter(|v| !v.is_empty());
    let label = get("name").unwrap_or_else(|| {
        let href = get("href").unwrap_or_default();
        match href.split_once(':') {
            Some((scheme @ ("blob" | "data"), _)) => format!("{scheme}:"),
            _ => href.split(['?', '#']).next().unwrap_or("").rsplit('/').find(|p| !p.is_empty()).unwrap_or("").to_string(),
        }
    });
    label.chars().take(80).collect()
}

/// Calls an entry point of a world, its text back (None when it threw).
fn call(js: *mut Lfjs, name: &std::ffi::CStr, arg: &str) -> Option<String> {
    // SAFETY: a live world of this thread; the name is NUL-terminated, the argument (pointer, length).
    let status = unsafe { crate::lfjs_call(js, name.as_ptr(), arg.as_ptr().cast(), arg.len()) };
    if status != crate::LFJS_OK {
        return None;
    }
    let mut length = 0;
    // SAFETY: as above; the text is the call's, copied at once.
    let text = unsafe { crate::lfjs_text(js, &mut length) };
    if text.is_null() {
        return Some(String::new());
    }
    Some(String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(text as *const u8, length) }).into_owned())
}

thread_local! {
    /// What this worker's thread says when it ends, for those who count it or wait for it.
    static ENDS: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

/// How many of the process's workers sleep for good.
pub(crate) static ASLEEP: AtomicUsize = AtomicUsize::new(0);

/// The most of them: each keeps what its engine holds. Past it the page is ended, where its process is its host's to end
/// (`lfjs_set_last_resort`).
const MAX_ASLEEP: usize = if cfg!(test) { 8 } else { 16 };

/// This thread's worker was told to end and its engine does not stop (v8world.rs, `told_to_end`): it has ended for everybody else, and
/// its thread runs no more. What its engine holds stays until the process ends. From within one of its collections, where nothing may be
/// asked of the engine. Nothing is done on a thread that is no worker's.
pub(crate) fn sleep_for_good() {
    let Some(ends) = ENDS.with(|ends| ends.try_borrow_mut().ok().and_then(|mut ends| ends.take())) else { return };
    ends();
    eprintln!("lilyframe_jsbridge: a worker told to end did not stop: its thread sleeps from now on");
    let asleep = ASLEEP.fetch_add(1, Ordering::SeqCst) + 1;
    if asleep >= MAX_ASLEEP {
        crate::end_process(crate::Passed::Workers(asleep));
    }
    loop {
        std::thread::park();
    }
}

/// The worker's thread: its world made, its scope started, its event loop run until it is stopped or closes itself.
#[allow(clippy::too_many_arguments)]
fn run(
    link: Arc<Link>,
    hub: Arc<Hub>,
    prelude: CString,
    clock: f64,
    (memory_limit, family): (usize, Arc<crate::memory::Family>),
    stack_size: usize,
    port: Option<u64>,
    label: String,
    site: Option<crate::code_cache::Site>,
) {
    crate::code_cache::made_by(site);
    let user = Arc::into_raw(link.clone()) as *mut c_void;
    let waker: Waker = {
        let l = link.clone();
        Arc::new(move || l.wake())
    };
    let setup = |w: &World| {
        *w.link.borrow_mut() = Some(link.clone());
        *w.memory.borrow_mut() = family.clone();
        w.put_slot(Ports::shared(hub.clone()));
        hub.set_waker(w.id, Some(waker.clone()));
        w.slot::<Workers>().requests.set_waker(Some(waker.clone()));
    };
    // SAFETY: the host callback is this module's, its user the link, which lives until the world is freed below.
    let js = unsafe { crate::new_world(Some(worker_host), user, memory_limit, stack_size, crate::LFJS_DOM, &setup, Some(&prelude)) };
    // (Run: not kept for the worker's life.)
    drop(prelude);
    if !js.is_null() {
        let world_id = World::of(js).map_or(0, |w| w.id);
        *link.engine.lock().unwrap_or_else(|e| e.into_inner()) = js as usize;
        let (its_link, its_hub, its_js) = (link.clone(), hub.clone(), js as usize);
        let ends: Box<dyn FnOnce()> = Box::new(move || {
            *its_link.engine.lock().unwrap_or_else(|e| e.into_inner()) = 0;
            // (What it held is let go of, as at any end, but its engine: its workers, its ports, its connections, its databases, its keys.)
            crate::let_go_but_the_engine(its_js as *mut Lfjs);
            its_hub.forget_world(world_id);
            ended(&its_link, &its_hub, port);
        });
        ENDS.with(|e| *e.borrow_mut() = Some(ends));
        let started = Instant::now();
        let now = || clock + started.elapsed().as_secs_f64() * 1000.0;
        if !link.stopped() {
            call(js, c"__lily_worker_start", &format!("{:.3}", now()));
            // SAFETY: a live world of this thread.
            unsafe { crate::lfjs_run_jobs(js) };
        }
        let mut lowered = false;
        let mut dirty_since_trim = true;
        let mut heap_given = None;
        while !link.stopped() && !link.closing.load(Ordering::SeqCst) {
            if !lowered && link.lowered.load(Ordering::SeqCst) {
                lowered = true;
                call(js, c"__lily_insecure", "");
            }
            // (A test's worker, whose page is lowered and posts between the two.)
            #[cfg(test)]
            if label == "lowered late" {
                std::thread::sleep(Duration::from_millis(120));
            }
            let due: Option<f64> = call(js, c"__lily_pump", &format!("{:.3}", now())).and_then(|t| t.trim().parse().ok());
            // SAFETY: as above.
            unsafe { crate::lfjs_run_jobs(js) };
            if link.stopped() || link.closing.load(Ordering::SeqCst) {
                break;
            }
            let wait_ms = due.map(|d| (d - now()).clamp(0.0, 3_600_000.0));
            let rests = dirty_since_trim && wait_ms.is_none_or(|ms| ms >= 2000.0);
            if rests {
                dirty_since_trim = false;
                unsafe { crate::lfjs_trim(js) };
            }
            crate::record_heap(js, crate::hub_key(&hub), &label, rests, &mut heap_given);
            // Asleep until its next task is due, or a message, a request of its own workers or a stop wakes it.
            link.sleep(wait_ms.map(|ms| Duration::from_secs_f64(ms / 1000.0)));
            dirty_since_trim = true;
        }
        *link.engine.lock().unwrap_or_else(|e| e.into_inner()) = 0;
        // (Its end is the usual one: what its engine still does, it is not to be put to sleep for.)
        ENDS.with(|ends| ends.borrow_mut().take());
        crate::forget_heap(js);
        // SAFETY: made above on this thread, not used again (its own workers are stopped by it).
        unsafe { crate::lfjs_free(js) };
        hub.forget_world(world_id);
    }
    // SAFETY: the reference given to the world as its host's user, which is gone.
    drop(unsafe { Arc::from_raw(user as *const Link) });
    ended(&link, &hub, port);
}

/// A worker ended: said to those who count it or wait for it.
fn ended(link: &Link, hub: &Hub, port: Option<u64>) {
    // Its end of its port, if it never adopted it (stopped before its scope started, or its world not made): closed,
    // with what its page posted there (W4). Adopted, it was closed with the world's ports (`Hub::forget_world`).
    if let Some(port) = port {
        hub.close_unadopted(port);
    }
    hub.live_workers.fetch_sub(1, Ordering::SeqCst);
    *link.done.lock().unwrap_or_else(|e| e.into_inner()) = true;
    link.ended.notify_all();
}

/// A worker's world's host: what it asks (already checked by its own bridge as a worker's) waits for the thread of the
/// world that made it, which serves it (`serve`); console lines go without waiting.
unsafe extern "C" fn worker_host(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    // SAFETY: the link given as this world's user, alive until the world is freed.
    let link = unsafe { &*(user as *const Link) };
    let op = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(op as *const u8, op_length) }).into_owned();
    let arg = if arg.is_null() || arg_length == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(arg as *const u8, arg_length) }.to_vec() };
    if link.stopped() {
        return 0;
    }
    // (Either waits for room in the queue of the world that made the worker, until the worker is stopped.)
    let stopped = || link.stopped();
    // SAFETY: the pointer is an Arc's (Arc::into_raw in the worker's thread), alive while this world is: one more
    // reference, for the request to know whether its worker was stopped since.
    let from = Some(unsafe {
        Arc::increment_strong_count(user as *const Link);
        Arc::from_raw(user as *const Link)
    });
    // (One of a worker of its own, on its way up: that one's.)
    let apart = link.apart() || World::of(js).is_some_and(|w| w.serving_apart.get());
    if op == "console" {
        link.parent.push(Request { op, arg, reply: None, from, apart }, &stopped);
        return 0;
    }
    let reply = Arc::new(Reply::default());
    if !link.parent.push(Request { op, arg, reply: Some(reply.clone()), from, apart }, &stopped) {
        return 0;
    }
    let mut answer = reply.answer.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some((status, text)) = answer.take() {
            if let Some(text) = text {
                // SAFETY: inside this world's host call; the text is copied.
                unsafe { crate::lfjs_result(js, text.as_ptr().cast(), text.len()) };
            }
            return status;
        }
        if link.stopped() {
            return 0;
        }
        // (Checked again now and then: a stop wakes the worker's thread, not this wait.)
        answer = reply.ready.wait_timeout(answer, Duration::from_millis(50)).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// Serves the requests the world's workers made of its host, on its own thread, at an entry from its host (outside any
/// host call: `lfjs_call`, `lfjs_run_jobs`).
pub fn serve(world: &World, js: *mut Lfjs) {
    let Some(workers) = world.slot_if_made::<Workers>() else { return };
    if workers.requests.pending() == 0 {
        return;
    }
    let started = Instant::now();
    let mut count = 0;
    let mut ops: Vec<String> = Vec::new();
    // (One at a time: each taken makes room for a worker waiting to ask.)
    while count < SERVED_AT_MOST && (count == 0 || started.elapsed() < SERVING_TIME) {
        let Some(r) = workers.requests.take() else { break };
        count += 1;
        if tracing() && ops.len() < 6 {
            ops.push(format!("{} {}", r.op, String::from_utf8_lossy(&r.arg[..r.arg.len().min(60)])));
        }
        // A worker stopped since it asked (terminate(), or the world that made it freed) has nothing served, its
        // console included: once terminate() returns, nothing of it reaches the host (Blink runs nothing of a worker
        // whose shutdown is asked, WorkerThread::PrepareForShutdownOnWorkerThread). Its lines asked before arrived
        // after it under V8 (the microtask-realms-suite's F2 test, one run in three).
        let answer = if r.from.as_ref().is_some_and(|l| l.stopped()) { (0, None) } else { serve_one(world, js, &r.op, &r.arg, r.apart) };
        if let Some(reply) = r.reply {
            *reply.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
            reply.ready.notify_all();
        }
    }
    // What is left waits for this thread's next entry, asked for now (a host with no way to be woken comes back by
    // itself while the page has workers).
    let left = workers.requests.pending();
    if left > 0 {
        workers.requests.wake();
    }
    if tracing() {
        eprintln!("lfjs workers: {count} requests served in {:.1} ms, {left} left: {}", started.elapsed().as_secs_f64() * 1000.0, ops.join(" | "));
    }
}

fn serve_one(world: &World, js: *mut Lfjs, op: &str, arg: &[u8], apart: bool) -> (c_int, Option<String>) {
    // (Checked again here, as a worker's, whatever its own bridge did.)
    match crate::trust::check(world, crate::trust::REALM_WORKER, op, arg) {
        Err(refused) => return (1, Some(refused)),
        Ok(false) => return (0, Some(String::new())),
        Ok(true) => {}
    }
    // (What the world was serving before is put back after: a host that enters the world again while it serves a
    // worker, and serves another request there, must not leave the page's realm named for the rest of the first.)
    let before = (world.serving.replace(Some((-1, crate::trust::REALM_WORKER))), world.serving_apart.replace(apart));
    let outer = world.served.borrow_mut().take();
    let status = world.call_host(js, op, arg);
    world.serving.set(before.0);
    world.serving_apart.set(before.1);
    let text = std::mem::replace(&mut *world.served.borrow_mut(), outer);
    (status, text)
}

/// The world is being freed: its workers are told to stop (and theirs, by them), waited for a while, then left to end
/// on their own; what waits for them is answered with nothing.
pub fn release(world: &World) {
    let Some(workers) = world.slot_if_made::<Workers>() else { return };
    let children: Vec<Arc<Link>> = workers.children.borrow_mut().drain(..).map(|c| c.link).collect();
    for link in &children {
        link.stop();
    }
    let deadline = Instant::now() + JOIN_WAIT;
    for link in &children {
        let left = deadline.saturating_duration_since(Instant::now());
        if !link.wait_ended(left) {
            eprintln!("lilyframe_jsbridge: a worker's thread did not end within {} s; left to end on its own", JOIN_WAIT.as_secs());
        }
    }
    // Requests still waiting: answered with nothing (their workers are stopped).
    for r in workers.requests.take_all() {
        if let Some(reply) = r.reply {
            *reply.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some((0, None));
            reply.ready.notify_all();
        }
    }
    workers.requests.set_waker(None);
}

/// A request put in the world's queue as one of its workers' threads would (whatever that worker's own bridge checked),
/// served, and its answer: what the relay does of a request it is given, for the tests.
#[cfg(test)]
pub(crate) fn serve_forged(world: &World, js: *mut Lfjs, op: &str, arg: &str) -> (c_int, String) {
    let reply = Arc::new(Reply::default());
    world.slot::<Workers>().requests.push(Request { op: op.to_string(), arg: arg.as_bytes().to_vec(), reply: Some(reply.clone()), from: None, apart: false }, &|| false);
    serve(world, js);
    let (status, text) = reply.answer.lock().unwrap().take().expect("the request served");
    (status, text.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn counting_host(user: *mut c_void, _: *mut Lfjs, _: *const c_char, _: usize, _: *const c_char, _: usize) -> c_int {
        // SAFETY: the counter the test gave as the world's user.
        unsafe { *(user as *mut u32) += 1 };
        0
    }

    /// A worker's world's own bridge checks what its scope asks as a worker's (the first of the two checks; the relay's
    /// is the second, tests.rs): what a worker has no use for never leaves its world, nor the host's files or programs;
    /// its console does.
    #[test]
    fn a_workers_own_bridge_checks_what_it_asks_as_a_workers() {
        let mut asked: u32 = 0;
        let link = Arc::new(Link::new(Arc::new(Requests::default())));
        let setup = |w: &World| *w.link.borrow_mut() = Some(link.clone());
        // SAFETY: the host and its counter live through the world's life.
        let js = unsafe { crate::new_world(Some(counting_host), (&mut asked) as *mut u32 as *mut c_void, 16 << 20, 1 << 20, 0, &setup, None) };
        assert!(!js.is_null());
        assert_eq!(crate::calling_realm(js).1, crate::trust::REALM_WORKER);
        let world = unsafe { crate::lilyjs_user(js) };
        let ask = |op: &str, arg: &str| unsafe { crate::world::shim(world, js, op.as_ptr().cast(), op.len(), arg.as_ptr().cast(), arg.len()) };
        for op in ["title", "layout", "reflow", "canvas", "box", "focus"] {
            assert_eq!(ask(op, "1"), 0, "{op}");
        }
        for op in ["fs.read", "pty.spawn", "clipboard.read", "open"] {
            assert_eq!(ask(op, "{}"), 1, "{op}");
        }
        assert_eq!(asked, 0, "an operation a worker has no use for left its world");
        assert_eq!(ask("console", "[\"log\",\"x\"]"), 0);
        assert_eq!(asked, 1, "its console did not");
        unsafe { crate::lfjs_free(js) };
    }

    /// A worker's thread asking faster than the world that made it serves (console lines in a loop, the page away)
    /// waits for room: the queue stays within its bounds, in number and in bytes; a stop ends the wait, the request
    /// dropped (the security audit of 2026-11-25, W1).
    #[test]
    fn a_workers_requests_wait_for_room_in_the_queue_of_the_world_that_made_it() {
        let requests = Arc::new(Requests::default());
        let link = Arc::new(Link::new(requests.clone()));
        let pushed = Arc::new(AtomicUsize::new(0));
        let line = |n: usize| Request { op: "console".into(), arg: vec![b'x'; n], reply: None, from: None, apart: false };
        let (their_link, their_count) = (link.clone(), pushed.clone());
        let flood = std::thread::spawn(move || {
            let stopped = || their_link.stopped();
            // (Lines of 64 KiB, as the audit's worker logged: four fill the test's 256 KiB.)
            while their_link.parent.push(line(64 << 10), &stopped) {
                their_count.fetch_add(1, Ordering::SeqCst);
            }
        });
        let settle = |what: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !what() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        // The world away: the queue fills to its bound in bytes, and no further.
        settle(&|| requests.waiting().1 + (64 << 10) > MAX_QUEUED_BYTES);
        std::thread::sleep(Duration::from_millis(150));
        let (count, bytes) = requests.waiting();
        assert!(bytes <= MAX_QUEUED_BYTES, "{bytes} bytes waiting");
        assert_eq!(count, pushed.load(Ordering::SeqCst), "what was pushed waits");
        assert_eq!(requests.pending(), count);
        // One taken: room for one more, taken at once by the thread that waited (told so: it does not wait for its next
        // look at its worker's stop, two seconds apart here), five times.
        for _ in 0..5 {
            let before = pushed.load(Ordering::SeqCst);
            let taken = Instant::now();
            assert!(requests.take().is_some());
            settle(&|| pushed.load(Ordering::SeqCst) > before);
            assert_eq!(pushed.load(Ordering::SeqCst), before + 1);
            assert!(taken.elapsed() < Duration::from_millis(600), "the thread waiting for room was not told of it: {:?}", taken.elapsed());
            assert!(requests.waiting().1 <= MAX_QUEUED_BYTES);
            // (Waiting again before the next is taken.)
            std::thread::sleep(Duration::from_millis(30));
        }
        // Stopped while it waits: the wait ends, the request dropped.
        link.stop();
        flood.join().unwrap();
        assert_eq!(requests.waiting().0, pushed.load(Ordering::SeqCst) - 5);
        // In number: small requests, no more than the bound; one larger than the bound in bytes goes alone.
        let small = Arc::new(Requests::default());
        let theirs = small.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let many = std::thread::spawn(move || {
            let mut n = 0;
            while theirs.push(Request { op: "console".into(), arg: vec![b'x'; 8], reply: None, from: None, apart: false }, &|| stopping.load(Ordering::SeqCst)) {
                n += 1;
            }
            n
        });
        settle(&|| small.waiting().0 >= MAX_QUEUED);
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(small.waiting().0, MAX_QUEUED);
        stop.store(true, Ordering::SeqCst);
        assert_eq!(many.join().unwrap(), MAX_QUEUED);
        assert_eq!(small.take_all().len(), MAX_QUEUED);
        assert_eq!((small.waiting(), small.pending()), ((0, 0), 0));
        assert!(small.push(line(MAX_QUEUED_BYTES * 2), &|| true), "a request larger than the bound goes alone");
        assert!(!small.push(line(1), &|| true), "and nothing beside it");
    }

    /// The world that made the workers serves a bounded share of their requests at each entry of its thread, and asks
    /// to be entered again for the rest (the same audit: everything queued was served in one entry, 74.7 s of it).
    #[test]
    fn a_world_serves_its_workers_requests_a_share_at_each_entry() {
        let mut asked: u32 = 0;
        // SAFETY: the host and its counter live through the world's life.
        let js = unsafe { crate::new_world(Some(counting_host), (&mut asked) as *mut u32 as *mut c_void, 16 << 20, 1 << 20, 0, &|_: &World| {}, None) };
        assert!(!js.is_null());
        let world = unsafe { &*(crate::lilyjs_user(js) as *const World) };
        let requests = world.slot::<Workers>().requests.clone();
        let woken = Arc::new(AtomicUsize::new(0));
        let counting = woken.clone();
        requests.set_waker(Some(Arc::new(move || {
            counting.fetch_add(1, Ordering::SeqCst);
        })));
        let total = SERVED_AT_MOST * 2 + 3;
        for _ in 0..total {
            assert!(requests.push(Request { op: "console".into(), arg: b"[\"log\",\"x\"]".to_vec(), reply: None, from: None, apart: false }, &|| false));
        }
        assert_eq!(woken.load(Ordering::SeqCst), total, "woken for each request");
        let before = asked;
        serve(world, js);
        assert_eq!(asked - before, SERVED_AT_MOST as u32, "one entry serves its share");
        assert_eq!(requests.pending(), total - SERVED_AT_MOST);
        assert_eq!(woken.load(Ordering::SeqCst), total + 1, "and asks for the next");
        serve(world, js);
        serve(world, js);
        assert_eq!(asked - before, total as u32);
        assert_eq!(requests.pending(), 0);
        assert_eq!(woken.load(Ordering::SeqCst), total + 2, "nothing left: not woken again");
        // What the world was serving is what it serves again once a request served inside another is done (W5).
        world.serving.set(Some((7, crate::trust::REALM_MAIN)));
        serve_forged(world, js, "console", "[\"log\",\"x\"]");
        assert_eq!(world.serving.get(), Some((7, crate::trust::REALM_MAIN)));
        world.serving.set(None);
        requests.set_waker(None);
        unsafe { crate::lfjs_free(js) };
    }

    /// (calls, how deep now, how deep at most)
    unsafe extern "C" fn reentering_host(user: *mut c_void, js: *mut Lfjs, _: *const c_char, _: usize, _: *const c_char, _: usize) -> c_int {
        // SAFETY: the counters the test gave as the world's user.
        let state = unsafe { &mut *(user as *mut (u32, u32, u32)) };
        state.0 += 1;
        state.1 += 1;
        state.2 = state.2.max(state.1);
        // The host comes back into the world while it answers (a script it runs for the request).
        // SAFETY: a live world of this thread.
        unsafe { crate::lfjs_run_jobs(js) };
        state.1 -= 1;
        0
    }

    /// A host that enters the world again while it answers a worker's request is inside an entry: no other request is
    /// served there, under the first one's host call (the security audit of 2026-11-25, W5 and its mutant X1).
    #[test]
    fn a_host_entering_the_world_again_while_it_serves_a_worker_serves_no_other_request_there() {
        let mut state: (u32, u32, u32) = (0, 0, 0);
        // SAFETY: the host and its counters live through the world's life.
        let js = unsafe { crate::new_world(Some(reentering_host), (&mut state) as *mut (u32, u32, u32) as *mut c_void, 16 << 20, 1 << 20, 0, &|_: &World| {}, None) };
        assert!(!js.is_null());
        let world = unsafe { &*(crate::lilyjs_user(js) as *const World) };
        let requests = world.slot::<Workers>().requests.clone();
        for _ in 0..3 {
            assert!(requests.push(Request { op: "console".into(), arg: b"[\"log\",\"x\"]".to_vec(), reply: None, from: None, apart: false }, &|| false));
        }
        // SAFETY: a live world of this thread.
        unsafe { crate::lfjs_run_jobs(js) };
        assert_eq!(state.0, 3, "the three requests served by the entry");
        assert_eq!(state.2, 1, "a request served inside another's host call");
        assert_eq!(requests.pending(), 0);
        unsafe { crate::lfjs_free(js) };
    }

    #[test]
    fn a_workers_options_become_a_string_literal_whatever_they_hold() {
        assert_eq!(js_string("a\"b\\c\nd\u{2028}\u{1}"), "\"a\\\"b\\\\c\\nd\\u2028\\u0001\"");
    }
}
