//! Dedicated workers on threads of their own, as a browser runs them: a worker is a world of its own (its own QuickJS
//! runtime or V8 isolate, its own copy of the DOM's script in worker mode, its own native DOM) on a thread of its own,
//! never the thread of the page that made it. Before, a worker was a realm of the page's world, pumped by the page on
//! its thread: VS Code's web extension host (a worker) activated the built-in extensions on the thread that draws,
//! and the window answered nothing for some 25 s after its launch (measured 2026-11-25 with VsCompiled).
//!
//! - **Made**: `lily.worker.new` (0865-workers.js; the realm that asks gives the worker's options: its address, name,
//!   type, port, script, viewport, secure context and the page's clock). The thread makes the world (`new_world`,
//!   `__lily_worker` set before the DOM's script runs), starts its scope (`__lily_worker_start`) and runs its event loop:
//!   it pumps the world (`__lily_pump`), then sleeps until the next task is due or it is woken.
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
//!   (`lilyjs_interrupt`), and it frees its world and its ports.
//! - **Bounded**: at most `MAX_WORKERS` workers alive under one page (each a thread and an engine).
//!
//! There is no other way to run a worker: the worker as a realm of the page's world, called by the page on its stack,
//! is gone from both engines (C2-ter's second barrier: its stack held the page's frames).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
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

static NEXT_WORKER: AtomicU64 = AtomicU64::new(1);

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
}

#[derive(Default)]
struct Reply {
    answer: Mutex<Option<(c_int, String)>>,
    ready: Condvar,
}

/// The requests of a world's workers, shared with their threads, and how that world's thread is woken for them.
#[derive(Default)]
pub struct Requests {
    queue: Mutex<VecDeque<Request>>,
    count: AtomicUsize,
    waker: Mutex<Option<Waker>>,
}

impl Requests {
    fn push(&self, r: Request) {
        self.queue.lock().unwrap_or_else(|e| e.into_inner()).push_back(r);
        self.count.fetch_add(1, Ordering::SeqCst);
        let waker = self.waker.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(w) = waker {
            w();
        }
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
    woken: Mutex<bool>,
    wake: Condvar,
    /// Its engine's world while it runs (for `lilyjs_interrupt`), 0 before and after.
    engine: Mutex<usize>,
    done: Mutex<bool>,
    ended: Condvar,
}

impl Link {
    fn new(parent: Arc<Requests>) -> Link {
        Link {
            parent,
            stop: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            lowered: AtomicBool::new(false),
            woken: Mutex::new(false),
            wake: Condvar::new(),
            engine: Mutex::new(0),
            done: Mutex::new(false),
            ended: Condvar::new(),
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
pub fn op(world: &World, op: &str, arg: &str) -> Result<String, String> {
    match op {
        "lily.worker.new" => spawn(world, arg),
        // Whether something wakes this world's thread when a worker has news for it (a host's lfjs_set_wake, a worker's
        // own thread): else the host is told to come back soon while workers live (0865-workers.js).
        "lily.worker.woken" => Ok(if world.slot::<Workers>().requests.has_waker() { "1" } else { "0" }.into()),
        "lily.worker.terminate" => {
            if let Some(child) = find(world, arg) {
                child.stop();
            }
            Ok(String::new())
        }
        "lily.worker.lower" => {
            if let Some(child) = find(world, arg) {
                child.lowered.store(true, Ordering::SeqCst);
                child.wake();
            }
            Ok(String::new())
        }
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

fn find(world: &World, id: &str) -> Option<Arc<Link>> {
    let id: u64 = id.trim().trim_matches('"').parse().ok()?;
    world.slot::<Workers>().children.borrow().iter().find(|c| c.id == id).map(|c| c.link.clone())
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
fn spawn(world: &World, options: &str) -> Result<String, String> {
    let hub = world.slot::<Ports>().hub.clone();
    let workers = world.slot::<Workers>();
    // Those already ended let go.
    workers.children.borrow_mut().retain(|c| !*c.link.done.lock().unwrap_or_else(|e| e.into_inner()));
    if hub.live_workers.fetch_add(1, Ordering::SeqCst) >= MAX_WORKERS {
        hub.live_workers.fetch_sub(1, Ordering::SeqCst);
        return Err(format!("NotSupportedError: at most {MAX_WORKERS} workers run at once."));
    }
    // The page's clock when the worker starts: its own goes on from there.
    let clock = crate::json::Json::parse(options).ok().and_then(|o| o.get("clock").and_then(|c| c.num())).unwrap_or(0.0);
    let prelude = CString::new(format!("globalThis.__lily_worker = {};", js_string(options))).map_err(|_| "DataCloneError: a NUL in the worker's options".to_string())?;
    let (memory_limit, stack_size) = world.limits.get();
    let link = Arc::new(Link::new(workers.requests.clone()));
    let id = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let thread_link = link.clone();
    let thread_hub = hub.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("lily-worker-{id}"))
        .stack_size(THREAD_STACK)
        .spawn(move || run(thread_link, thread_hub, prelude, clock, memory_limit, stack_size));
    match spawned {
        Ok(_) => {
            if tracing() {
                let href = crate::json::Json::parse(options).ok().and_then(|o| o.get("href").and_then(|h| h.str()).map(str::to_string)).unwrap_or_default();
                eprintln!("lfjs worker {id}: started on its thread ({} alive), {}", hub.live_workers.load(Ordering::SeqCst), href.chars().take(120).collect::<String>());
            }
            workers.children.borrow_mut().push(Child { id, link });
            Ok(id.to_string())
        }
        Err(e) => {
            hub.live_workers.fetch_sub(1, Ordering::SeqCst);
            Err(format!("NotSupportedError: the worker's thread could not start ({e})"))
        }
    }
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

/// The worker's thread: its world made, its scope started, its event loop run until it is stopped or closes itself.
fn run(link: Arc<Link>, hub: Arc<Hub>, prelude: CString, clock: f64, memory_limit: usize, stack_size: usize) {
    let user = Arc::into_raw(link.clone()) as *mut c_void;
    let waker: Waker = {
        let l = link.clone();
        Arc::new(move || l.wake())
    };
    let setup = |w: &World| {
        *w.link.borrow_mut() = Some(link.clone());
        w.put_slot(Ports::shared(hub.clone()));
        hub.set_waker(w.id, Some(waker.clone()));
        w.slot::<Workers>().requests.set_waker(Some(waker.clone()));
    };
    // SAFETY: the host callback is this module's, its user the link, which lives until the world is freed below.
    let js = unsafe { crate::new_world(Some(worker_host), user, memory_limit, stack_size, crate::LFJS_DOM, &setup, Some(&prelude)) };
    if !js.is_null() {
        let world_id = World::of(js).map_or(0, |w| w.id);
        *link.engine.lock().unwrap_or_else(|e| e.into_inner()) = js as usize;
        let started = Instant::now();
        let now = || clock + started.elapsed().as_secs_f64() * 1000.0;
        if !link.stopped() {
            call(js, c"__lily_worker_start", &format!("{:.3}", now()));
            // SAFETY: a live world of this thread.
            unsafe { crate::lfjs_run_jobs(js) };
        }
        let mut lowered = false;
        while !link.stopped() && !link.closing.load(Ordering::SeqCst) {
            if !lowered && link.lowered.load(Ordering::SeqCst) {
                lowered = true;
                call(js, c"__lily_insecure", "");
            }
            let due: Option<f64> = call(js, c"__lily_pump", &format!("{:.3}", now())).and_then(|t| t.trim().parse().ok());
            // SAFETY: as above.
            unsafe { crate::lfjs_run_jobs(js) };
            if link.stopped() || link.closing.load(Ordering::SeqCst) {
                break;
            }
            // Asleep until its next task is due, or a message, a request of its own workers or a stop wakes it.
            link.sleep(due.map(|d| Duration::from_secs_f64(((d - now()) / 1000.0).clamp(0.0, 3600.0))));
        }
        *link.engine.lock().unwrap_or_else(|e| e.into_inner()) = 0;
        // SAFETY: made above on this thread, not used again (its own workers are stopped by it).
        unsafe { crate::lfjs_free(js) };
        hub.forget_world(world_id);
    }
    hub.live_workers.fetch_sub(1, Ordering::SeqCst);
    // SAFETY: the reference given to the world as its host's user, which is gone.
    drop(unsafe { Arc::from_raw(user as *const Link) });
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
    if op == "console" {
        link.parent.push(Request { op, arg, reply: None });
        return 0;
    }
    let reply = Arc::new(Reply::default());
    link.parent.push(Request { op, arg, reply: Some(reply.clone()) });
    let mut answer = reply.answer.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some((status, text)) = answer.take() {
            // SAFETY: inside this world's host call; the text is copied.
            unsafe { crate::lfjs_result(js, text.as_ptr().cast(), text.len()) };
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
    let batch: Vec<Request> = {
        let mut queue = workers.requests.queue.lock().unwrap_or_else(|e| e.into_inner());
        workers.requests.count.store(0, Ordering::SeqCst);
        queue.drain(..).collect()
    };
    let started = Instant::now();
    let count = batch.len();
    let mut ops: Vec<String> = Vec::new();
    for r in batch {
        if tracing() && ops.len() < 6 {
            ops.push(format!("{} {}", r.op, String::from_utf8_lossy(&r.arg[..r.arg.len().min(60)])));
        }
        let answer = serve_one(world, js, &r.op, &r.arg);
        if let Some(reply) = r.reply {
            *reply.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
            reply.ready.notify_all();
        }
    }
    if tracing() {
        eprintln!("lfjs workers: {count} requests served in {:.1} ms: {}", started.elapsed().as_secs_f64() * 1000.0, ops.join(" | "));
    }
}

fn serve_one(world: &World, js: *mut Lfjs, op: &str, arg: &[u8]) -> (c_int, String) {
    // (Checked again here, as a worker's, whatever its own bridge did.)
    match crate::trust::check(world, crate::trust::REALM_WORKER, op, arg) {
        Err(refused) => return (1, refused),
        Ok(false) => return (0, String::new()),
        Ok(true) => {}
    }
    world.serving.set(Some((-1, crate::trust::REALM_WORKER)));
    *world.served.borrow_mut() = None;
    let status = world.call_host(js, op, arg);
    world.serving.set(None);
    let text = world.served.borrow_mut().take().unwrap_or_default();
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
    let queue: Vec<Request> = workers.requests.queue.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect();
    for r in queue {
        if let Some(reply) = r.reply {
            *reply.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some((0, String::new()));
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
    world.slot::<Workers>().requests.push(Request { op: op.to_string(), arg: arg.as_bytes().to_vec(), reply: Some(reply.clone()) });
    serve(world, js);
    reply.answer.lock().unwrap().take().expect("the request served")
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

    #[test]
    fn a_workers_options_become_a_string_literal_whatever_they_hold() {
        assert_eq!(js_string("a\"b\\c\nd\u{2028}\u{1}"), "\"a\\\"b\\\\c\\nd\\u2028\\u0001\"");
    }
}
