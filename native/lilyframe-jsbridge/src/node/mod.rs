//! LilyFrame's node runtime: a script written for Node (an ESM or CommonJS program, with `fs`, `child_process`, `net`
//! and the rest of Node's modules it uses) run on an isolate of its own, on a thread of its own, in the host's process
//! instead of a node process beside it. VsCompiled's extension host runs on it (docs/node-isolate.md): the isolate
//! shares the bridge's V8, its pointer cage and its code cache, and costs no process of its own.
//!
//! The split: this file runs the isolate (its event loop, its modules, the code cache) and gives the script its
//! natives (`__lf`); sys.rs makes the system calls, io.rs the streams; src/node/js is Node's API over them, in
//! JavaScript, with the npm modules Node's own are compatible with (vendor.js: events, buffer, readable-stream...).
//!
//! The C API (lib.rs): `lfjs_node_start(options, length, on_exit, user)` starts one and gives its id; `on_exit(user,
//! id, code)` is called on its thread once it has ended; `lfjs_node_stop(id)` ends one. `lfjs_node_start_piped` takes
//! an `on_output` besides, which gets what the program writes and sends (its stdout, its stderr, `process.send`), and
//! `lfjs_node_input` gives it its stdin and its messages: how a page's `lilyframe.node` talks to its program.

mod io;
pub mod napi;
mod sys;
mod tls;
#[cfg(test)]
mod tests;

use crate::code_cache;
use io::{Sock, WriteCmd, Writer};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sys::{Arg, Failure, Payload};

pub type LfjsNodeExit = Option<unsafe extern "C" fn(user: *mut c_void, id: u32, code: i32)>;

/// `on_output(user, id, kind, bytes, length)`, called on the program's own thread for what it gives its host
/// (`lfjs_node_start_piped`): `OUT_STDOUT`, `OUT_STDERR`, `OUT_MESSAGE` (`process.send`: its JSON, UTF-8) and
/// `OUT_DISCONNECT` (`process.disconnect`: no bytes).
pub type LfjsNodeOutput = Option<unsafe extern "C" fn(user: *mut c_void, id: u32, kind: i32, bytes: *const u8, length: usize)>;

/// What a program gives its host (`LfjsNodeOutput`'s kinds; the stdio ones are its descriptors' numbers).
pub const OUT_STDOUT: i32 = 1;
pub const OUT_STDERR: i32 = 2;
pub const OUT_MESSAGE: i32 = 3;
pub const OUT_DISCONNECT: i32 = 4;

/// What a host gives a program (`lfjs_node_input`'s kinds): bytes for its stdin, its stdin's end, a message for its
/// `process.on('message')` (JSON, UTF-8), the host's end of the channel.
pub const IN_STDIN: i32 = 0;
pub const IN_STDIN_END: i32 = 1;
pub const IN_MESSAGE: i32 = 3;
pub const IN_DISCONNECT: i32 = 4;

/// What reaches the isolate from the threads beside it.
pub enum Event {
    /// A pool request's result.
    Op(u32, sys::Done),
    Data(u32, Vec<u8>),
    End(u32),
    Error(u32, Failure),
    Connected(u32, Sock),
    /// A server's (the first id) new socket (the second).
    Accepted(u32, u32, Sock),
    /// A chunk of a stream's written.
    Written(u32),
    /// A child's end: its code, or the signal that ended it.
    Exited(u32, Option<i32>, Option<i32>),
    /// What the host gives the program (`input`): its kind (`IN_*`) and bytes.
    Input(i32, Vec<u8>),
    Stop,
}

/// The host a program reports to: its id and where what it writes goes (`on_output` and its pointer; None: the host
/// process's own stdout and stderr, as `stdio` says).
#[derive(Clone, Copy)]
struct Host {
    id: u32,
    output: LfjsNodeOutput,
    user: usize,
}

struct Running {
    id: u32,
    handle: v8::IsolateHandle,
    events: Sender<Event>,
    stop: Arc<AtomicBool>,
}

static RUNNING: Mutex<Vec<Running>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// The code caches of what was compiled from its source are written this long after (as the bridge's worlds do: the
/// functions run by then are in them).
const CODE_CACHE_AFTER: Duration = Duration::from_secs(8);

// The script's hooks (setHooks), by index.
const TICK: usize = 0;
const ON_EVENT: usize = 1;
const RESOLVE: usize = 2;
const IMPORT: usize = 3;
const META: usize = 4;
const REJECTION: usize = 5;
const HOOK_NAMES: [&str; 6] = ["tick", "event", "resolve", "dynamicImport", "importMeta", "rejection"];

enum Code {
    Function(v8::Global<v8::Function>),
    Module(v8::Global<v8::Module>),
    Script(v8::Global<v8::UnboundScript>),
}

struct Uncached {
    code: Code,
    path: std::path::PathBuf,
    id: code_cache::SourceId,
    compiled: Instant,
}

struct State {
    options_json: String,
    stdio: bool,
    host: Host,
    trim_after: Option<Duration>,
    events: Sender<Event>,
    stop: Arc<AtomicBool>,
    pool: io::Pool,
    hooks: Vec<Option<v8::Global<v8::Function>>>,
    modules: Vec<v8::Global<v8::Module>>,
    by_hash: HashMap<i32, Vec<u32>>,
    synthetic: HashMap<u32, (Vec<String>, v8::Global<v8::Object>)>,
    socks: HashMap<u32, Sock>,
    writers: HashMap<u32, Writer>,
    servers: HashMap<u32, io::Server>,
    fds: HashSet<i32>,
    exit_code: Option<i32>,
    uncached: Vec<Uncached>,
    started: Instant,
}

thread_local! {
    static STATE: Cell<*mut State> = const { Cell::new(std::ptr::null_mut()) };
}

fn st() -> &'static mut State {
    // SAFETY: set for the isolate's thread's life before any script runs, and only that thread runs the natives.
    unsafe { &mut *STATE.with(|s| s.get()) }
}

/// Starts a runtime; its id (0 when the options are not JSON). With `on_output`, what it writes and sends goes there
/// rather than to the host process's stdout and stderr.
pub fn start(options: &str, on_exit: LfjsNodeExit, on_output: LfjsNodeOutput, user: *mut c_void) -> u32 {
    let Ok(json) = crate::json::Json::parse(options) else { return 0 };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let host = Host { id, output: on_output, user: user as usize };
    let stdio = json.get("stdio").and_then(|s| s.str()).is_none_or(|s| s != "ignore");
    let trim_after = json.get("trimAfter").and_then(|t| t.num()).filter(|t| *t > 0.0).map(|t| Duration::from_millis(t as u64));
    let name = json.get("name").and_then(|n| n.str()).unwrap_or("lfjs-node").to_string();
    let options = options.to_string();
    let user = user as usize;
    let (tx, rx) = mpsc::channel::<Event>();
    let (ready_tx, ready_rx) = mpsc::channel::<Option<(v8::IsolateHandle, Arc<AtomicBool>)>>();
    let events = tx.clone();
    let spawned = std::thread::Builder::new().name(name).stack_size(8 * 1024 * 1024).spawn(move || {
        let code = run(options, stdio, host, trim_after, tx, rx, ready_tx);
        RUNNING.lock().unwrap_or_else(|e| e.into_inner()).retain(|r| r.id != id);
        if let Some(f) = on_exit {
            // SAFETY: the host's callback, with the pointer it gave.
            unsafe { f(user as *mut c_void, id, code) };
        }
    });
    if spawned.is_err() {
        return 0;
    }
    match ready_rx.recv() {
        Ok(Some((handle, stop))) => {
            RUNNING.lock().unwrap_or_else(|e| e.into_inner()).push(Running { id, handle, events, stop });
            id
        }
        _ => id,
    }
}

/// Ends a runtime: its script stopped wherever it is, its sockets closed.
pub fn stop(id: u32) {
    let running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = running.iter().find(|r| r.id == id) {
        r.stop.store(true, Ordering::SeqCst);
        let _ = r.events.send(Event::Stop);
        r.handle.terminate_execution();
    }
}

/// Gives a running program what its host sends it (`IN_*`); false when no program has that id (it ended).
pub fn input(id: u32, kind: i32, bytes: Vec<u8>) -> bool {
    let running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    running.iter().find(|r| r.id == id).is_some_and(|r| r.events.send(Event::Input(kind, bytes)).is_ok())
}

/// How many run (the tests wait for theirs to end).
pub fn running() -> usize {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner()).len()
}

/// The runtime's script (src/node/js), with what it shares with the DOM's (07-window.js: URL, TextEncoder, atob), made
/// once per process and kept: V8 reads it where it is (an external string) rather than copying it into each heap.
fn runtime_source() -> &'static [u8] {
    static SOURCE: std::sync::OnceLock<&'static [u8]> = std::sync::OnceLock::new();
    SOURCE.get_or_init(|| {
        let window = include_str!("../dom/js/07-window.js");
        let part = |from: &str, to: &str| -> &str {
            let a = window.find(from).expect("07-window.js has the part the node runtime shares");
            let b = window[a..].find(to).map_or(window.len(), |b| a + b);
            &window[a..b]
        };
        let mut text = String::with_capacity(512 * 1024);
        text.push_str(include_str!("js/00-prelude.js"));
        text.push_str("\n  // ---- From the DOM's 07-window.js (its parts that are not the DOM's): ----\n");
        text.push_str(part("  // ---- atob and btoa", "  // ---- structuredClone"));
        text.push_str(part("  // ---- URL and URLSearchParams", "  // ---- Blob, File"));
        text.push_str(include_str!("js/vendor.js"));
        text.push_str(include_str!("js/01-process.js"));
        text.push_str("\n  // ---- From the DOM's 075-streams.js: the WHATWG streams (stream/web, and globals as Node's). ----\n");
        text.push_str(include_str!("../dom/js/075-streams.js"));
        text.push_str(include_str!("js/02-util.js"));
        text.push_str(include_str!("js/03-fs.js"));
        text.push_str(include_str!("js/04-net.js"));
        text.push_str(include_str!("js/041-tls.js"));
        text.push_str(include_str!("js/042-http.js"));
        text.push_str(include_str!("js/05-child.js"));
        text.push_str(include_str!("js/06-misc.js"));
        text.push_str(include_str!("js/065-fetch.js"));
        text.push_str(include_str!("js/07-module.js"));
        text.push_str(include_str!("js/99-end.js"));
        let bytes = if text.is_ascii() { text.into_bytes() } else { crate::latin1::escaped(text.as_bytes()).unwrap_or_else(|| text.into_bytes()) };
        Box::leak(bytes.into_boxed_slice())
    })
}

fn run(
    options_json: String,
    stdio: bool,
    host: Host,
    trim_after: Option<Duration>,
    tx: Sender<Event>,
    rx: mpsc::Receiver<Event>,
    ready: Sender<Option<(v8::IsolateHandle, Arc<AtomicBool>)>>,
) -> i32 {
    crate::v8world::initialize();
    let mut isolate = v8::Isolate::new(v8::CreateParams::default());
    isolate.set_microtasks_policy(v8::MicrotasksPolicy::Explicit);
    isolate.set_host_initialize_import_meta_object_callback(import_meta);
    isolate.set_host_import_module_dynamically_callback(dynamic_import);
    isolate.set_promise_reject_callback(promise_reject);
    let stop = Arc::new(AtomicBool::new(false));
    let _ = ready.send(Some((isolate.thread_safe_handle(), stop.clone())));
    let mut state = Box::new(State {
        options_json,
        stdio,
        host,
        trim_after,
        events: tx,
        stop,
        pool: io::Pool::new(),
        hooks: vec![None, None, None, None, None, None],
        modules: Vec::new(),
        by_hash: HashMap::new(),
        synthetic: HashMap::new(),
        socks: HashMap::new(),
        writers: HashMap::new(),
        servers: HashMap::new(),
        fds: HashSet::new(),
        exit_code: None,
        uncached: Vec::new(),
        started: Instant::now(),
    });
    STATE.with(|s| s.set(&mut *state));
    let context = {
        v8::scope!(let hs, &mut isolate);
        let context = v8::Context::new(hs, Default::default());
        let global = v8::Global::new(hs, context);
        let scope = &mut v8::ContextScope::new(hs, context);
        v8::tc_scope!(let tc, scope);
        // A script that exits while it starts (process.exit, an uncaught error) is not a runtime that failed to.
        if boot(tc).is_none() && st().exit_code.is_none() {
            report(tc, "the node runtime could not start");
            st().exit_code.get_or_insert(1);
        }
        tc.perform_microtask_checkpoint();
        global
    };
    // At rest is judged by how long scripts ran in the last `trimAfter`, not by whether anything came: a program
    // talking to a peer gets its keep-alives (VS Code's IPC sends one every 5 s each way), and they cost it nothing.
    let mut window = Instant::now();
    let mut busy = Duration::ZERO;
    let mut trimmed = false;
    let rx = rx;
    while st().exit_code.is_none() && !st().stop.load(Ordering::SeqCst) {
        let ran = Instant::now();
        let next = {
            v8::scope!(let hs, &mut isolate);
            let ctx = v8::Local::new(hs, &context);
            let scope = &mut v8::ContextScope::new(hs, ctx);
            v8::tc_scope!(let tc, scope);
            let next = tick(tc);
            write_code_caches(tc, false);
            next
        };
        if st().exit_code.is_some() || st().stop.load(Ordering::SeqCst) {
            break;
        }
        if let Some(platform) = crate::v8world::platform() {
            while v8::Platform::pump_message_loop(platform, &mut isolate, false) {}
        }
        busy += ran.elapsed();
        // Wakes for the next timer, the platform's delayed tasks (at most a second away: V8's memory reducer, its
        // GC's idle work) and the idle trim.
        let mut wait = Duration::from_secs(1);
        if next >= 0.0 {
            let now = st().started.elapsed().as_secs_f64() * 1000.0;
            wait = wait.min(Duration::from_secs_f64(((next - now).max(0.0)) / 1000.0));
        }
        let first = match rx.recv_timeout(wait) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if let Some(first) = first {
            let ran = Instant::now();
            v8::scope!(let hs, &mut isolate);
            let ctx = v8::Local::new(hs, &context);
            let scope = &mut v8::ContextScope::new(hs, ctx);
            v8::tc_scope!(let tc, scope);
            deliver(tc, first);
            let mut n = 0;
            while n < 256 && st().exit_code.is_none() {
                match rx.try_recv() {
                    Ok(e) => deliver(tc, e),
                    Err(_) => break,
                }
                n += 1;
            }
            busy += ran.elapsed();
        }
        if let Some(after) = st().trim_after
            && window.elapsed() >= after
        {
            // At rest (scripts ran under 1 % of the window): the heap given back to the system, once until the
            // program works again (the bridge's pages are trimmed so, lilyjs_trim).
            let rest = busy < after / 100;
            if rest && !trimmed {
                isolate.low_memory_notification();
            }
            trimmed = rest;
            window = Instant::now();
            busy = Duration::ZERO;
        }
    }
    let code = st().exit_code.unwrap_or(if st().stop.load(Ordering::SeqCst) { 143 } else { 0 });
    // The end: its sockets closed (the other side sees it at once), its descriptors, its code caches written.
    {
        let s = st();
        for (_, sock) in s.socks.drain() {
            sock.shutdown(std::net::Shutdown::Both);
        }
        s.writers.clear();
        for (_, server) in s.servers.drain() {
            server.close();
        }
        for fd in s.fds.drain() {
            // SAFETY: descriptors the script opened and did not close.
            unsafe { libc::close(fd) };
        }
    }
    {
        isolate.cancel_terminate_execution();
        v8::scope!(let hs, &mut isolate);
        let ctx = v8::Local::new(hs, &context);
        let scope = &mut v8::ContextScope::new(hs, ctx);
        write_code_caches(scope, true);
    }
    {
        let s = st();
        s.hooks.clear();
        s.modules.clear();
        s.synthetic.clear();
        s.uncached.clear();
    }
    drop(context);
    drop(isolate);
    STATE.with(|s| s.set(std::ptr::null_mut()));
    drop(state);
    code
}


/// Says what failed and why on the host's standard error, the exception then dropped.
fn report(tc: &mut v8::PinnedRef<'_, v8::TryCatch<v8::HandleScope>>, what: &str) {
    let text = match tc.exception() {
        Some(e) => tc.stack_trace().filter(|s| s.is_string()).map(|s| s.to_rust_string_lossy(tc)).unwrap_or_else(|| e.to_rust_string_lossy(tc)),
        None => "(no exception)".to_string(),
    };
    tc.reset();
    eprintln!("lilyframe node: {what}: {text}");
}

fn boot(scope: &mut v8::PinScope<'_, '_>) -> Option<()> {
    let source = runtime_source();
    let code = v8::String::new_external_onebyte_static(scope, source)?;
    // Named as Node's own modules are (`node:internal/...`): scripts that read their stack (to find their caller, to
    // trim the runtime's frames) skip those frames, as they skip Node's.
    let script = compile_script(scope, code, Some(source), "node:internal/lilyframe/runtime")?;
    let f = script.run(scope)?;
    let f = v8::Local::<v8::Function>::try_from(f).ok()?;
    let natives = natives(scope);
    let options = s(scope, &st().options_json.clone());
    let global = scope.get_current_context().global(scope);
    f.call(scope, global.into(), &[natives.into(), options.into()])?;
    Some(())
}

fn hook<'s>(scope: &v8::PinScope<'s, '_>, which: usize) -> Option<v8::Local<'s, v8::Function>> {
    st().hooks.get(which)?.as_ref().map(|g| v8::Local::new(scope, g))
}

/// The script's timers and immediates run; the time of its next timer (ms on `now`'s clock), -1 for none.
fn tick(scope: &mut v8::PinnedRef<'_, v8::TryCatch<v8::HandleScope>>) -> f64 {
    let Some(f) = hook(scope, TICK) else { return -1.0 };
    let undefined = v8::undefined(scope);
    let now = v8::Number::new(scope, st().started.elapsed().as_secs_f64() * 1000.0);
    let r = f.call(scope, undefined.into(), &[now.into()]);
    match r {
        Some(v) => v.number_value(scope).unwrap_or(-1.0),
        None => {
            if st().exit_code.is_none() && !st().stop.load(Ordering::SeqCst) {
                report(scope, "the event loop's tick failed");
            }
            -1.0
        }
    }
}

fn register(id: u32, sock: Sock) {
    let s = st();
    let (Ok(keep), Ok(end)) = (sock.try_clone(), sock.try_clone()) else { return };
    let w = io::writer(id, Box::new(sock), Some(Box::new(move || end.shutdown(std::net::Shutdown::Write))), s.events.clone());
    s.socks.insert(id, keep);
    s.writers.insert(id, w);
}

fn deliver(scope: &mut v8::PinnedRef<'_, v8::TryCatch<v8::HandleScope>>, e: Event) {
    let null: v8::Local<v8::Value> = v8::null(scope).into();
    let (kind, id, a, b): (u32, u32, v8::Local<v8::Value>, v8::Local<v8::Value>) = match e {
        Event::Op(req, Ok(p)) => (1, req, null, payload(scope, p)),
        Event::Op(req, Err(f)) => (1, req, failure(scope, &f), null),
        Event::Data(id, bytes) => (2, id, bytes_value(scope, bytes).into(), null),
        Event::End(id) => (3, id, null, null),
        Event::Error(id, f) => (4, id, failure(scope, &f), null),
        Event::Connected(id, sock) => {
            if st().stop.load(Ordering::SeqCst) {
                sock.shutdown(std::net::Shutdown::Both);
                return;
            }
            register(id, sock);
            (5, id, null, null)
        }
        Event::Accepted(server, id, sock) => {
            register(id, sock);
            (6, server, v8::Number::new(scope, id as f64).into(), null)
        }
        Event::Written(id) => (7, id, null, null),
        Event::Exited(id, code, signal) => {
            let c: v8::Local<v8::Value> = match code {
                Some(c) => v8::Number::new(scope, c as f64).into(),
                None => null,
            };
            let sg: v8::Local<v8::Value> = match signal {
                Some(sg) => s(scope, sys::signal_name(sg)).into(),
                None => null,
            };
            (8, id, c, sg)
        }
        // The host's input (01-process.js: 9 stdin's bytes, 10 its end, 11 a message's JSON, 12 the channel closed).
        Event::Input(kind, bytes) => match kind {
            IN_STDIN => (9, 0, bytes_value(scope, bytes).into(), null),
            IN_STDIN_END => (10, 0, null, null),
            IN_MESSAGE => (11, 0, s(scope, &String::from_utf8_lossy(&bytes)).into(), null),
            IN_DISCONNECT => (12, 0, null, null),
            _ => return,
        },
        Event::Stop => {
            st().stop.store(true, Ordering::SeqCst);
            return;
        }
    };
    let Some(f) = hook(scope, ON_EVENT) else { return };
    let undefined = v8::undefined(scope);
    let k = v8::Number::new(scope, kind as f64);
    let i = v8::Number::new(scope, id as f64);
    if f.call(scope, undefined.into(), &[k.into(), i.into(), a, b]).is_none() && st().exit_code.is_none() && !st().stop.load(Ordering::SeqCst) {
        report(scope, "an event's handler failed");
    }
}

// ---- Values ----

fn s<'s>(scope: &v8::PinScope<'s, '_>, text: &str) -> v8::Local<'s, v8::String> {
    v8::String::new_from_utf8(scope, text.as_bytes(), v8::NewStringType::Normal).unwrap_or_else(|| v8::String::empty(scope))
}

fn bytes_value<'s>(scope: &v8::PinScope<'s, '_>, bytes: Vec<u8>) -> v8::Local<'s, v8::Uint8Array> {
    let len = bytes.len();
    let store = v8::ArrayBuffer::new_backing_store_from_vec(bytes).make_shared();
    let ab = v8::ArrayBuffer::with_backing_store(scope, &store);
    v8::Uint8Array::new(scope, ab, 0, len).expect("a Uint8Array over its own buffer")
}

/// A view's bytes, copied.
fn view_bytes(view: v8::Local<v8::ArrayBufferView>, from: usize, to: usize) -> Vec<u8> {
    let len = view.byte_length();
    let (from, to) = (from.min(len), to.min(len).max(from.min(len)));
    if len <= 128 {
        let mut all = vec![0u8; len];
        view.copy_contents(&mut all);
        return all[from..to].to_vec();
    }
    // SAFETY: a view over a buffer outside the heap (V8 keeps a view this big off it), alive while the call is.
    unsafe { std::slice::from_raw_parts((view.data() as *const u8).add(from), to - from) }.to_vec()
}

/// Calls the closure with a view's bytes, in place when they are outside V8's heap.
fn with_view<R>(view: v8::Local<v8::ArrayBufferView>, from: usize, to: usize, f: impl FnOnce(&[u8]) -> R) -> R {
    let len = view.byte_length();
    let (from, to) = (from.min(len), to.min(len).max(from.min(len)));
    if len <= 128 || view.data().is_null() {
        let mut all = vec![0u8; len];
        view.copy_contents(&mut all);
        return f(&all[from..to]);
    }
    // SAFETY: as in view_bytes; `f` makes no JavaScript value before it is done with the bytes.
    f(unsafe { std::slice::from_raw_parts((view.data() as *const u8).add(from), to - from) })
}

fn arg_of(scope: &mut v8::PinScope<'_, '_>, v: v8::Local<v8::Value>) -> Arg {
    if v.is_null_or_undefined() {
        Arg::Nil
    } else if v.is_boolean() {
        Arg::Bool(v.is_true())
    } else if v.is_number() {
        Arg::Num(v.number_value(scope).unwrap_or(0.0))
    } else if let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(v) {
        Arg::Bytes(view_bytes(view, 0, usize::MAX))
    } else {
        Arg::Str(v.to_rust_string_lossy(scope))
    }
}

fn args_from(scope: &mut v8::PinScope<'_, '_>, args: &v8::FunctionCallbackArguments, from: i32) -> Vec<Arg> {
    (from..args.length()).map(|i| arg_of(scope, args.get(i))).collect()
}

fn str_arg(scope: &mut v8::PinScope<'_, '_>, args: &v8::FunctionCallbackArguments, i: i32) -> String {
    if i >= args.length() || args.get(i).is_null_or_undefined() { String::new() } else { args.get(i).to_rust_string_lossy(scope) }
}

fn num_arg(scope: &mut v8::PinScope<'_, '_>, args: &v8::FunctionCallbackArguments, i: i32) -> f64 {
    if i >= args.length() { 0.0 } else { args.get(i).number_value(scope).unwrap_or(0.0) }
}

fn set<'s>(scope: &mut v8::PinScope<'s, '_>, o: v8::Local<'s, v8::Object>, key: &str, v: v8::Local<'s, v8::Value>) {
    let k = s(scope, key);
    o.set(scope, k.into(), v);
}

fn num<'s>(scope: &v8::PinScope<'s, '_>, n: f64) -> v8::Local<'s, v8::Value> {
    v8::Number::new(scope, n).into()
}

fn payload<'s>(scope: &mut v8::PinScope<'s, '_>, p: Payload) -> v8::Local<'s, v8::Value> {
    match p {
        Payload::Undefined => v8::undefined(scope).into(),
        Payload::Bool(b) => v8::Boolean::new(scope, b).into(),
        Payload::Num(n) => num(scope, n),
        Payload::Str(t) => s(scope, &t).into(),
        Payload::Utf8(b) => v8::String::new_from_utf8(scope, &b, v8::NewStringType::Normal).unwrap_or_else(|| v8::String::empty(scope)).into(),
        Payload::Bytes(b) => bytes_value(scope, b).into(),
        Payload::Stat(st) => {
            // [dev, mode, nlink, uid, gid, rdev, blksize, ino, size, blocks, atimeMs, mtimeMs, ctimeMs, birthtimeMs]
            let values = [
                st.dev, st.mode, st.nlink, st.uid, st.gid, st.rdev, st.blksize, st.ino, st.size, st.blocks, st.atime_ms, st.mtime_ms, st.ctime_ms,
                st.birthtime_ms,
            ];
            let elements: Vec<v8::Local<v8::Value>> = values.iter().map(|n| num(scope, *n)).collect();
            v8::Array::new_with_elements(scope, &elements).into()
        }
        Payload::Names(names) => {
            let elements: Vec<v8::Local<v8::Value>> = names.iter().map(|n| s(scope, n).into()).collect();
            v8::Array::new_with_elements(scope, &elements).into()
        }
        Payload::Dirents(d) | Payload::Addrs(d) => {
            let mut elements: Vec<v8::Local<v8::Value>> = Vec::with_capacity(d.len() * 2);
            for (name, t) in d {
                elements.push(s(scope, &name).into());
                elements.push(num(scope, t as f64));
            }
            v8::Array::new_with_elements(scope, &elements).into()
        }
    }
}

/// Node's error for a failed call: its message, `code`, `errno` (negative, as libuv's), `syscall`, `path`, `dest`.
fn failure<'s>(scope: &mut v8::PinScope<'s, '_>, f: &Failure) -> v8::Local<'s, v8::Value> {
    let m = s(scope, &f.message());
    let e = v8::Exception::error(scope, m);
    if let Ok(o) = v8::Local::<v8::Object>::try_from(e) {
        let code = s(scope, f.code());
        set(scope, o, "code", code.into());
        let errno = num(scope, -(f.errno as f64));
        set(scope, o, "errno", errno);
        if !f.syscall.is_empty() {
            let sc = s(scope, f.syscall);
            set(scope, o, "syscall", sc.into());
        }
        if let Some(p) = &f.path {
            let p = s(scope, p);
            set(scope, o, "path", p.into());
        }
        if let Some(d) = &f.dest {
            let d = s(scope, d);
            set(scope, o, "dest", d.into());
        }
    }
    e
}

fn throw(scope: &mut v8::PinScope<'_, '_>, f: &Failure) {
    let e = failure(scope, f);
    scope.throw_exception(e);
}

fn throw_text(scope: &mut v8::PinScope<'_, '_>, text: &str) {
    let m = s(scope, text);
    let e = v8::Exception::error(scope, m);
    scope.throw_exception(e);
}

// ---- Code: compiled through the code cache ----

fn origin<'s>(scope: &v8::PinScope<'s, '_>, name: &str, module: bool) -> v8::ScriptOrigin<'s> {
    let name = s(scope, name);
    v8::ScriptOrigin::new(scope, name.into(), 0, 0, false, 0, None, false, false, module, None)
}

struct CacheFile {
    path: std::path::PathBuf,
    id: code_cache::SourceId,
    data: Option<Vec<u8>>,
}

/// The cache file of a source keyed by `key` (the bytes compiled, and what else tells two compiles of them apart).
fn cache_file(key: Option<&[u8]>, module: bool, name: &str) -> Option<CacheFile> {
    let key = key?;
    if code_cache::dir().is_none() || key.len() < code_cache::MIN_SOURCE || !code_cache::cacheable(name) {
        return None;
    }
    let tag = crate::v8world::engine_tag();
    let path = code_cache::path(tag, key, module, code_cache::EVERY)?;
    let id = code_cache::source_id(&path, key)?;
    let data = code_cache::load(&path, tag, module, &id);
    Some(CacheFile { path, id, data })
}

fn after_compile(file: Option<CacheFile>, used: bool, code: Code) {
    let Some(f) = file else { return };
    if used {
        code_cache::trace("hit", &f.path, f.data.as_ref().map_or(0, Vec::len));
        return;
    }
    if f.data.is_some() {
        code_cache::trace("refused by V8", &f.path, 0);
        code_cache::forget(&f.path);
    } else {
        code_cache::trace("miss", &f.path, 0);
    }
    st().uncached.push(Uncached { code, path: f.path, id: f.id, compiled: Instant::now() });
}

fn compile_script<'s>(scope: &mut v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, key: Option<&[u8]>, name: &str) -> Option<v8::Local<'s, v8::Script>> {
    use v8::script_compiler::{CachedData, CompileOptions, NoCacheReason, Source};
    let origin = origin(scope, name, false);
    let file = cache_file(key, false, name);
    let (script, used) = match file.as_ref().and_then(|f| f.data.as_ref()) {
        Some(data) => {
            let mut source = Source::new_with_cached_data(code, Some(&origin), CachedData::new(data));
            let s = v8::script_compiler::compile(scope, &mut source, CompileOptions::ConsumeCodeCache, NoCacheReason::NoReason)?;
            (s, !source.get_cached_data().is_some_and(|c| c.rejected()))
        }
        None => {
            let mut source = Source::new(code, Some(&origin));
            (v8::script_compiler::compile(scope, &mut source, CompileOptions::NoCompileOptions, NoCacheReason::NoReason)?, false)
        }
    };
    let unbound = v8::Global::new(scope, script.get_unbound_script(scope));
    after_compile(file, used, Code::Script(unbound));
    Some(script)
}

fn compile_function<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    code: v8::Local<'s, v8::String>,
    key: Option<&[u8]>,
    name: &str,
    params: &[v8::Local<'s, v8::String>],
    param_names: &str,
) -> Option<v8::Local<'s, v8::Function>> {
    use v8::script_compiler::{CachedData, CompileOptions, NoCacheReason, Source};
    let origin = origin(scope, name, false);
    // A function's cache is keyed by its parameters too: the same body with others is other code.
    let keyed = key.map(|k| [b"function(", param_names.as_bytes(), b")\n", k].concat());
    let file = cache_file(keyed.as_deref(), false, name);
    let (f, used) = match file.as_ref().and_then(|f| f.data.as_ref()) {
        Some(data) => {
            let mut source = Source::new_with_cached_data(code, Some(&origin), CachedData::new(data));
            let f = v8::script_compiler::compile_function(scope, &mut source, params, &[], CompileOptions::ConsumeCodeCache, NoCacheReason::NoReason)?;
            (f, !source.get_cached_data().is_some_and(|c| c.rejected()))
        }
        None => {
            let mut source = Source::new(code, Some(&origin));
            (v8::script_compiler::compile_function(scope, &mut source, params, &[], CompileOptions::NoCompileOptions, NoCacheReason::NoReason)?, false)
        }
    };
    after_compile(file, used, Code::Function(v8::Global::new(scope, f)));
    Some(f)
}

fn compile_module<'s>(scope: &mut v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, key: Option<&[u8]>, name: &str) -> Option<v8::Local<'s, v8::Module>> {
    use v8::script_compiler::{CachedData, CompileOptions, NoCacheReason, Source};
    let origin = origin(scope, name, true);
    let file = cache_file(key, true, name);
    let (m, used) = match file.as_ref().and_then(|f| f.data.as_ref()) {
        Some(data) => {
            let mut source = Source::new_with_cached_data(code, Some(&origin), CachedData::new(data));
            let m = v8::script_compiler::compile_module2(scope, &mut source, CompileOptions::ConsumeCodeCache, NoCacheReason::NoReason)?;
            (m, !source.get_cached_data().is_some_and(|c| c.rejected()))
        }
        None => {
            let mut source = Source::new(code, Some(&origin));
            (v8::script_compiler::compile_module(scope, &mut source)?, false)
        }
    };
    after_compile(file, used, Code::Module(v8::Global::new(scope, m)));
    Some(m)
}

fn write_code_caches(scope: &mut v8::PinScope<'_, '_>, all: bool) {
    let s = st();
    if s.uncached.is_empty() {
        return;
    }
    let now = Instant::now();
    let due: Vec<Uncached>;
    (due, s.uncached) = std::mem::take(&mut s.uncached).into_iter().partition(|u| all || now.duration_since(u.compiled) >= CODE_CACHE_AFTER);
    for u in due {
        let data = match &u.code {
            Code::Function(f) => v8::Local::new(scope, f).create_code_cache(),
            Code::Module(m) => v8::Local::new(scope, m).get_unbound_module_script(scope).create_code_cache(),
            Code::Script(sc) => v8::Local::new(scope, sc).create_code_cache(),
        };
        let Some(data) = data else { continue };
        let bytes = data.to_vec();
        let module = matches!(u.code, Code::Module(_));
        let (path, id) = (u.path, u.id);
        let write = move || {
            code_cache::store(&path, crate::v8world::engine_tag(), module, &id, &bytes);
        };
        if all {
            write();
        } else {
            std::thread::spawn(write);
        }
    }
}

/// A file's source as V8 is given it (the bridge's source_text: Latin-1, mapped from the code cache's folder when big)
/// and the bytes its cache is keyed by. A function's `#!` line is made a comment (a module's V8 takes as it is).
fn file_source<'s>(scope: &mut v8::PinScope<'s, '_>, path: &str, function: bool) -> Result<(v8::Local<'s, v8::String>, Vec<u8>), Failure> {
    let mut bytes = std::fs::read(path).map_err(|e| Failure::io(&e, "open").path(path))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes.drain(..3);
    }
    if function && bytes.starts_with(b"#!") {
        bytes[0] = b'/';
        bytes[1] = b'/';
    }
    let (code, latin1) = crate::v8world::source_text(scope, &bytes, Some(code_cache::EVERY));
    Ok((code, latin1.unwrap_or(bytes)))
}

fn text_source<'s>(scope: &mut v8::PinScope<'s, '_>, v: v8::Local<v8::Value>) -> (v8::Local<'s, v8::String>, Vec<u8>) {
    let text = v.to_rust_string_lossy(scope);
    let (code, latin1) = crate::v8world::source_text(scope, text.as_bytes(), Some(code_cache::EVERY));
    (code, latin1.unwrap_or_else(|| text.into_bytes()))
}

fn add_module(scope: &mut v8::PinScope<'_, '_>, m: v8::Local<v8::Module>) -> u32 {
    let s = st();
    let id = s.modules.len() as u32 + 1;
    s.modules.push(v8::Global::new(scope, m));
    s.by_hash.entry(m.get_identity_hash().get()).or_default().push(id);
    id
}

fn module_id(scope: &v8::PinScope<'_, '_>, m: v8::Local<v8::Module>) -> Option<u32> {
    let s = st();
    for id in s.by_hash.get(&m.get_identity_hash().get())? {
        if v8::Local::new(scope, &s.modules[*id as usize - 1]) == m {
            return Some(*id);
        }
    }
    None
}

fn module_of<'s>(scope: &v8::PinScope<'s, '_>, id: u32) -> Option<v8::Local<'s, v8::Module>> {
    let g = st().modules.get((id as usize).checked_sub(1)?)?;
    Some(v8::Local::new(scope, g))
}

fn resolve_module<'s>(
    context: v8::Local<'s, v8::Context>,
    specifier: v8::Local<'s, v8::String>,
    _attributes: v8::Local<'s, v8::FixedArray>,
    referrer: v8::Local<'s, v8::Module>,
) -> Option<v8::Local<'s, v8::Module>> {
    v8::callback_scope!(unsafe scope, context);
    let from = module_id(scope, referrer).unwrap_or(0);
    let f = hook(scope, RESOLVE)?;
    let undefined = v8::undefined(scope);
    let from = num(scope, from as f64);
    let id = f.call(scope, undefined.into(), &[specifier.into(), from])?;
    let id = id.uint32_value(scope)?;
    module_of(scope, id)
}

extern "C" fn import_meta(context: v8::Local<v8::Context>, module: v8::Local<v8::Module>, meta: v8::Local<v8::Object>) {
    v8::callback_scope!(unsafe scope, context);
    v8::scope!(let scope, scope);
    let id = module_id(scope, module).unwrap_or(0);
    let Some(f) = hook(scope, META) else { return };
    let undefined = v8::undefined(scope);
    let id = num(scope, id as f64);
    let _ = f.call(scope, undefined.into(), &[id, meta.into()]);
}

fn dynamic_import<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    _options: v8::Local<'s, v8::Data>,
    resource: v8::Local<'s, v8::Value>,
    specifier: v8::Local<'s, v8::String>,
    _attributes: v8::Local<'s, v8::FixedArray>,
) -> Option<v8::Local<'s, v8::Promise>> {
    let f = hook(scope, IMPORT)?;
    let undefined = v8::undefined(scope);
    let r = f.call(scope, undefined.into(), &[specifier.into(), resource])?;
    v8::Local::<v8::Promise>::try_from(r).ok()
}

fn synthetic_steps<'s>(context: v8::Local<'s, v8::Context>, module: v8::Local<'s, v8::Module>) -> Option<v8::Local<'s, v8::Value>> {
    v8::callback_scope!(unsafe scope, context);
    let id = module_id(scope, module)?;
    let (names, values) = st().synthetic.remove(&id)?;
    let values = v8::Local::new(scope, &values);
    for name in names {
        let k = s(scope, &name);
        let v = values.get(scope, k.into()).unwrap_or_else(|| v8::undefined(scope).into());
        module.set_synthetic_module_export(scope, k, v)?;
    }
    let resolver = v8::PromiseResolver::new(scope)?;
    let undefined = v8::undefined(scope);
    resolver.resolve(scope, undefined.into());
    Some(resolver.get_promise(scope).into())
}

extern "C" fn promise_reject(message: v8::PromiseRejectMessage) {
    let kind = match message.get_event() {
        v8::PromiseRejectEvent::PromiseRejectWithNoHandler => 0.0,
        v8::PromiseRejectEvent::PromiseHandlerAddedAfterReject => 1.0,
        _ => return,
    };
    let promise = message.get_promise();
    let value = message.get_value();
    v8::callback_scope!(unsafe scope, &message);
    v8::scope!(let scope, scope);
    let Some(f) = hook(scope, REJECTION) else { return };
    let undefined = v8::undefined(scope);
    let k = num(scope, kind);
    let v = value.unwrap_or_else(|| v8::undefined(scope).into());
    let _ = f.call(scope, undefined.into(), &[k, promise.into(), v]);
}

// ---- The natives (__lf) ----

macro_rules! natives {
    ($scope:expr, $object:expr, $($name:literal => $f:ident),* $(,)?) => {
        $(if let Some(function) = v8::Function::new($scope, crate::v8world::guarded!($f)) {
            let k = s($scope, $name);
            $object.set($scope, k.into(), function.into());
        })*
    };
}

fn natives<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Object> {
    let o = v8::Object::new(scope);
    natives!(scope, o,
        "setHooks" => n_set_hooks,
        "info" => n_info,
        "print" => n_print,
        "exit" => n_exit,
        "now" => n_now,
        "hrtime" => n_hrtime,
        "runMicrotasks" => n_run_microtasks,
        "queueMicrotask" => n_queue_microtask,
        "freemem" => n_freemem,
        "loadavg" => n_loadavg,
        "uptime" => n_uptime,
        "memoryUsage" => n_memory_usage,
        "heapStatistics" => n_heap_statistics,
        "gc" => n_gc,
        "kill" => n_kill,
        "types" => n_types,
        "utf8Encode" => n_utf8_encode,
        "utf8Write" => n_utf8_write,
        "utf8Length" => n_utf8_length,
        "utf8Decode" => n_utf8_decode,
        "latin1Decode" => n_latin1_decode,
        "randomFill" => n_random_fill,
        "digest" => n_digest,
        "fs" => n_fs,
        "fsAsync" => n_fs_async,
        "connect" => n_connect,
        "listen" => n_listen,
        "closeServer" => n_close_server,
        "write" => n_write,
        "shutdown" => n_shutdown,
        "close" => n_close,
        "address" => n_address,
        "setNoDelay" => n_set_no_delay,
        "spawn" => n_spawn,
        "spawnSync" => n_spawn_sync,
        "lookup" => n_lookup,
        "compileFunction" => n_compile_function,
        "compileFunctionFile" => n_compile_function_file,
        "runScript" => n_run_script,
        "compileModule" => n_compile_module,
        "compileModuleFile" => n_compile_module_file,
        "syntheticModule" => n_synthetic_module,
        "instantiate" => n_instantiate,
        "evaluate" => n_evaluate,
        "namespace" => n_namespace,
        "moduleStatus" => n_module_status,
        "moduleError" => n_module_error,
        "moduleRequests" => n_module_requests,
        "promiseState" => n_promise_state,
        "dlopen" => n_dlopen,
        "tlsCreate" => n_tls_create,
        "tlsFeed" => n_tls_feed,
        "tlsWrite" => n_tls_write,
        "tlsClose" => n_tls_close,
        "tlsInfo" => n_tls_info,
        "tlsFree" => n_tls_free,
        "tlsRoots" => n_tls_roots,
    );
    o
}

/// `dlopen(filename, exports)`: loads the native addon at `filename` (napi.rs) onto `exports`, and answers its module's
/// exports. What it cannot load throws an Error with the code ERR_DLOPEN_FAILED, as Node's.
fn n_dlopen(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let path = str_arg(scope, &args, 0);
    let exports = match v8::Local::<v8::Object>::try_from(args.get(1)) {
        Ok(o) => o,
        Err(_) => v8::Object::new(scope),
    };
    match napi::load(scope, &path, exports) {
        Ok(v) => rv.set(v),
        // What the addon threw is already pending.
        Err(why) if why.is_empty() => {}
        Err(why) => {
            let m = s(scope, &why);
            let e = v8::Exception::error(scope, m);
            if let Ok(o) = v8::Local::<v8::Object>::try_from(e) {
                let code = s(scope, "ERR_DLOPEN_FAILED");
                set(scope, o, "code", code.into());
            }
            scope.throw_exception(e);
        }
    }
}

fn n_set_hooks(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(o) = v8::Local::<v8::Object>::try_from(args.get(0)) else { return };
    for (i, name) in HOOK_NAMES.iter().enumerate() {
        let k = s(scope, name);
        if let Some(v) = o.get(scope, k.into())
            && let Ok(f) = v8::Local::<v8::Function>::try_from(v)
        {
            st().hooks[i] = Some(v8::Global::new(scope, f));
        }
    }
}

/// What the script knows of its process and system, as JSON.
fn n_info(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    use crate::json::quote;
    let u = sys::uname();
    let user = sys::user();
    let errnos: Vec<String> = sys::ERRNOS.iter().map(|(n, v)| format!("{}:{v}", quote(n))).collect();
    let signals: Vec<String> = sys::SIGNALS.iter().map(|(n, v)| format!("{}:{v}", quote(n))).collect();
    let files: Vec<String> = sys::FILE_CONSTANTS.iter().map(|(n, v)| format!("{}:{v}", quote(n))).collect();
    // SAFETY: getpid, getppid, umask's read (set back at once), geteuid, getegid.
    let (pid, ppid, umask, euid, egid) = unsafe {
        let m = libc::umask(0o022);
        libc::umask(m);
        (libc::getpid(), libc::getppid(), m, libc::geteuid(), libc::getegid())
    };
    let exe = std::env::current_exe().map(|p| sys::os_str(&p)).unwrap_or_default();
    let text = format!(
        "{{\"pid\":{pid},\"ppid\":{ppid},\"umask\":{umask},\"uid\":{},\"gid\":{},\"euid\":{euid},\"egid\":{egid},\"user\":{},\"home\":{},\"shell\":{},\"hostname\":{},\"sysname\":{},\"release\":{},\"version\":{},\"machine\":{},\"cpus\":{},\"cpuModel\":{},\"cpuSpeed\":{},\"totalmem\":{},\"cwd\":{},\"hostExecPath\":{},\"v8\":{},\"errno\":{{{}}},\"signals\":{{{}}},\"fs\":{{{}}}}}",
        user.uid,
        user.gid,
        quote(&user.name),
        quote(&user.home),
        quote(&user.shell),
        quote(&sys::hostname()),
        quote(&u.sysname),
        quote(&u.release),
        quote(&u.version),
        quote(&u.machine),
        sys::cpu_count(),
        quote(&sys::cpu_model()),
        sys::cpu_speed(),
        sys::total_memory(),
        quote(&std::env::current_dir().map(|p| sys::os_str(&p)).unwrap_or_else(|_| "/".into())),
        quote(&exe),
        quote(v8::V8::get_version()),
        errnos.join(","),
        signals.join(","),
        files.join(","),
    );
    rv.set(s(scope, &text).into());
}

/// `print(kind, text | bytes)`: the program's stdout (1) and stderr (2) and, piped, its messages (3, `process.send`'s
/// JSON) and its channel's end (4): to the host's `on_output` when it gave one, else stdout and stderr to the host
/// process's own (as `stdio` says) and the rest nowhere.
fn n_print(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    use std::io::Write;
    let fd = num_arg(scope, &args, 0) as i32;
    let host = st().host;
    let piped = host.output.is_some() && (OUT_STDOUT..=OUT_DISCONNECT).contains(&fd);
    if !piped && (!st().stdio || fd > OUT_STDERR) {
        return;
    }
    if piped && fd <= OUT_STDERR && !st().stdio {
        return;
    }
    let v = args.get(1);
    let bytes = if let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(v) { view_bytes(view, 0, usize::MAX) } else { v.to_rust_string_lossy(scope).into_bytes() };
    if let (true, Some(f)) = (piped, host.output) {
        // SAFETY: the host's callback with the pointer it gave, the bytes alive for the call.
        unsafe { f(host.user as *mut c_void, host.id, fd, bytes.as_ptr(), bytes.len()) };
        return;
    }
    if fd == 1 {
        let _ = std::io::stdout().write_all(&bytes);
        let _ = std::io::stdout().flush();
    } else {
        let _ = std::io::stderr().write_all(&bytes);
    }
}

fn n_exit(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let code = num_arg(scope, &args, 0) as i32;
    st().exit_code = Some(code);
    scope.terminate_execution();
}

fn n_now(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    rv.set(num(scope, st().started.elapsed().as_secs_f64() * 1000.0));
}

fn n_hrtime(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let e = EPOCH.get_or_init(Instant::now);
    // Nanoseconds from a point of the process's (exact to the nanosecond for 104 days).
    rv.set(num(scope, e.elapsed().as_nanos() as f64 + 1e9));
}

fn n_run_microtasks(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    scope.perform_microtask_checkpoint();
}

fn n_queue_microtask(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    if let Ok(f) = v8::Local::<v8::Function>::try_from(args.get(0)) {
        scope.enqueue_microtask(f);
    }
}

fn n_freemem(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    rv.set(num(scope, sys::free_memory()));
}

fn n_loadavg(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let l = sys::load_average();
    let e = [num(scope, l[0]), num(scope, l[1]), num(scope, l[2])];
    rv.set(v8::Array::new_with_elements(scope, &e).into());
}

fn n_uptime(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    rv.set(num(scope, sys::uptime()));
}

fn n_memory_usage(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let h = scope.get_heap_statistics();
    let e = [
        num(scope, sys::resident_size()),
        num(scope, h.total_heap_size() as f64),
        num(scope, h.used_heap_size() as f64),
        num(scope, h.external_memory() as f64),
        num(scope, h.malloced_memory() as f64),
    ];
    rv.set(v8::Array::new_with_elements(scope, &e).into());
}

fn n_heap_statistics(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let h = scope.get_heap_statistics();
    let e = [
        num(scope, h.total_heap_size() as f64),
        num(scope, h.total_heap_size_executable() as f64),
        num(scope, h.total_physical_size() as f64),
        num(scope, h.total_available_size() as f64),
        num(scope, h.used_heap_size() as f64),
        num(scope, h.heap_size_limit() as f64),
        num(scope, h.malloced_memory() as f64),
        num(scope, h.external_memory() as f64),
    ];
    rv.set(v8::Array::new_with_elements(scope, &e).into());
}

fn n_gc(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    scope.low_memory_notification();
}

fn n_kill(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let pid = num_arg(scope, &args, 0) as libc::pid_t;
    let signal = num_arg(scope, &args, 1) as libc::c_int;
    // SAFETY: kill.
    let r = unsafe { libc::kill(pid, signal) };
    let errno = if r < 0 { std::io::Error::last_os_error().raw_os_error().unwrap_or(libc::ESRCH) } else { 0 };
    rv.set(num(scope, errno as f64));
}

/// util.types' checks V8 alone can make, as bits.
fn n_types(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let v = args.get(0);
    let bits = (v.is_proxy() as u32)
        | (v.is_async_function() as u32) << 1
        | (v.is_generator_function() as u32) << 2
        | (v.is_generator_object() as u32) << 3
        | (v.is_module_namespace_object() as u32) << 4
        | (v.is_external() as u32) << 5
        | (v.is_map_iterator() as u32) << 6
        | (v.is_set_iterator() as u32) << 7
        | (v.is_native_error() as u32) << 8
        | ((v.is_number_object() || v.is_string_object() || v.is_boolean_object() || v.is_big_int_object() || v.is_symbol_object()) as u32) << 9
        | (v.is_promise() as u32) << 10
        | (v.is_arguments_object() as u32) << 11;
    rv.set(num(scope, bits as f64));
}

fn n_utf8_encode(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Some(text) = args.get(0).to_string(scope) else { return };
    let len = text.utf8_length(scope);
    let mut out = vec![0u8; len];
    let n = text.write_utf8_v2(scope, &mut out, v8::WriteFlags::kReplaceInvalidUtf8, None);
    out.truncate(n);
    rv.set(bytes_value(scope, out).into());
}

/// Writes a string's UTF-8 into a view from `offset`, at most `max` bytes and whole characters; what it wrote.
fn n_utf8_write(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Some(text) = args.get(0).to_string(scope) else { return };
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(1)) else { return };
    let offset = (num_arg(scope, &args, 2).max(0.0) as usize).min(view.byte_length());
    let room = view.byte_length() - offset;
    let max = if args.length() > 3 && !args.get(3).is_undefined() { (num_arg(scope, &args, 3).max(0.0) as usize).min(room) } else { room };
    let mut out = vec![0u8; max];
    let n = text.write_utf8_v2(scope, &mut out, v8::WriteFlags::kReplaceInvalidUtf8, None);
    // Copy through the view's own buffer: a view on V8's heap moves when it collects.
    let ab = view.buffer(scope);
    if let Some(ab) = ab
        && let Some(data) = ab.data()
    {
        // SAFETY: `n` <= max <= the view's length from `offset`; no JavaScript value made since `data` was taken.
        unsafe { std::ptr::copy_nonoverlapping(out.as_ptr(), (data.as_ptr() as *mut u8).add(view.byte_offset() + offset), n) };
    }
    rv.set(num(scope, n as f64));
}

fn n_utf8_length(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Some(text) = args.get(0).to_string(scope) else { return };
    let n = text.utf8_length(scope);
    rv.set(num(scope, n as f64));
}

fn n_utf8_decode(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(0)) else { return };
    let from = if args.length() > 1 && !args.get(1).is_undefined() { num_arg(scope, &args, 1).max(0.0) as usize } else { 0 };
    let to = if args.length() > 2 && !args.get(2).is_undefined() { num_arg(scope, &args, 2).max(0.0) as usize } else { usize::MAX };
    let bytes = view_bytes(view, from, to);
    let r = v8::String::new_from_utf8(scope, &bytes, v8::NewStringType::Normal).unwrap_or_else(|| v8::String::empty(scope));
    rv.set(r.into());
}

fn n_latin1_decode(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(0)) else { return };
    let from = if args.length() > 1 && !args.get(1).is_undefined() { num_arg(scope, &args, 1).max(0.0) as usize } else { 0 };
    let to = if args.length() > 2 && !args.get(2).is_undefined() { num_arg(scope, &args, 2).max(0.0) as usize } else { usize::MAX };
    let bytes = view_bytes(view, from, to);
    let r = v8::String::new_from_one_byte(scope, &bytes, v8::NewStringType::Normal).unwrap_or_else(|| v8::String::empty(scope));
    rv.set(r.into());
}

fn n_random_fill(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(0)) else { return };
    let mut bytes = vec![0u8; view.byte_length()];
    sys::random_fill(&mut bytes);
    if let Some(ab) = view.buffer(scope)
        && let Some(data) = ab.data()
    {
        // SAFETY: the view's bytes, in its buffer; no JavaScript value made since `data` was taken.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (data.as_ptr() as *mut u8).add(view.byte_offset()), bytes.len()) };
    }
}

fn n_digest(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let algorithm = str_arg(scope, &args, 0);
    let Ok(data) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(1)) else { return };
    let key = v8::Local::<v8::ArrayBufferView>::try_from(args.get(2)).ok().map(|k| view_bytes(k, 0, usize::MAX));
    let out = with_view(data, 0, usize::MAX, |d| sys::digest(&algorithm, d, key.as_deref()));
    match out {
        Some(d) => rv.set(bytes_value(scope, d).into()),
        None => throw_text(scope, &format!("Digest method not supported: {algorithm}")),
    }
}

fn n_fs(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let op = str_arg(scope, &args, 0);
    let a = args_from(scope, &args, 1);
    match sys::fs(&op, &a) {
        Ok(p) => {
            match (&p, op.as_str()) {
                (Payload::Num(fd), "open") => {
                    st().fds.insert(*fd as i32);
                }
                (_, "close") => {
                    st().fds.remove(&(a.first().map_or(-1, |f| f.int() as i32)));
                }
                _ => {}
            }
            let v = payload(scope, p);
            rv.set(v);
        }
        Err(f) => throw(scope, &f),
    }
}

fn n_fs_async(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let req = num_arg(scope, &args, 0) as u32;
    let op = str_arg(scope, &args, 1);
    let a = args_from(scope, &args, 2);
    let s = st();
    // A descriptor is known open or closed from the request on (its result follows).
    if op == "close" {
        s.fds.remove(&(a.first().map_or(-1, |f| f.int() as i32)));
    }
    s.pool.run(&s.events, req, move || sys::fs(&op, &a));
}

fn n_connect(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let path = (!args.get(1).is_null_or_undefined()).then(|| str_arg(scope, &args, 1));
    let host = str_arg(scope, &args, 2);
    let port = num_arg(scope, &args, 3) as u16;
    io::connect(id, path, host, port, st().events.clone());
}

fn n_listen(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let path = (!args.get(1).is_null_or_undefined()).then(|| str_arg(scope, &args, 1));
    let host = str_arg(scope, &args, 2);
    let port = num_arg(scope, &args, 3) as u16;
    match io::listen(id, path, host, port, st().events.clone()) {
        Ok((server, port)) => {
            st().servers.insert(id, server);
            rv.set(num(scope, port as f64));
        }
        Err(f) => throw(scope, &f),
    }
}

fn n_close_server(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    if let Some(server) = st().servers.remove(&id) {
        server.close();
    }
}

fn n_write(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let v = args.get(1);
    let bytes = if let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(v) { view_bytes(view, 0, usize::MAX) } else { v.to_rust_string_lossy(scope).into_bytes() };
    let ok = st().writers.get(&id).is_some_and(|w| w.tx.send(WriteCmd::Data(bytes)).is_ok());
    rv.set(v8::Boolean::new(scope, ok).into());
}

fn n_shutdown(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    if let Some(w) = st().writers.remove(&id) {
        let _ = w.tx.send(WriteCmd::End);
    }
}

fn n_close(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let s = st();
    s.writers.remove(&id);
    if let Some(sock) = s.socks.remove(&id) {
        sock.shutdown(std::net::Shutdown::Both);
    }
}

fn n_address(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let remote = args.get(1).boolean_value(scope);
    let Some((a, port, family)) = st().socks.get(&id).and_then(|sk| sk.address(remote)) else { return };
    let e = [s(scope, &a).into(), num(scope, port as f64), num(scope, family as f64)];
    rv.set(v8::Array::new_with_elements(scope, &e).into());
}

fn n_set_no_delay(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let on = args.get(1).boolean_value(scope);
    if let Some(sk) = st().socks.get(&id) {
        sk.set_no_delay(on);
    }
}

// ---- TLS (tls.rs): sessions in memory, fed by the JavaScript TLSSocket with what its transport received. ----

fn byte_arrays(scope: &mut v8::PinScope<'_, '_>, v: v8::Local<v8::Value>) -> Vec<Vec<u8>> {
    let Ok(a) = v8::Local::<v8::Array>::try_from(v) else { return Vec::new() };
    (0..a.length())
        .filter_map(|i| a.get_index(scope, i))
        .filter_map(|e| v8::Local::<v8::ArrayBufferView>::try_from(e).ok())
        .map(|view| view_bytes(view, 0, usize::MAX))
        .collect()
}

fn tls_error<'s>(scope: &mut v8::PinScope<'s, '_>, code: i32, message: &str) -> v8::Local<'s, v8::Value> {
    let m = s(scope, message);
    let e = v8::Exception::error(scope, m);
    if let Ok(o) = v8::Local::<v8::Object>::try_from(e) {
        let c = num(scope, code as f64);
        set(scope, o, "osstatus", c);
    }
    e
}

/// `tlsCreate(server, servername, alpn[], min, max, chain[], keyKind ('rsa' | 'ec' | ''), keyBytes, ca[] | null,
/// caOnly, requestCert)`: a session's id; what the engine refuses (a key that does not go with its certificate) throws.
fn n_tls_create(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let servername = str_arg(scope, &args, 1);
    let alpn = strings(scope, args.get(2));
    let chain = byte_arrays(scope, args.get(5));
    let kind = str_arg(scope, &args, 6);
    let key = match v8::Local::<v8::ArrayBufferView>::try_from(args.get(7)) {
        Ok(view) if !kind.is_empty() => Some((kind == "rsa", view_bytes(view, 0, usize::MAX))),
        _ => None,
    };
    let ca = if args.get(8).is_array() { Some(byte_arrays(scope, args.get(8))) } else { None };
    let o = tls::Options {
        server: args.get(0).is_true(),
        servername: if servername.is_empty() { None } else { Some(servername) },
        alpn,
        min: num_arg(scope, &args, 3) as u32,
        max: num_arg(scope, &args, 4) as u32,
        chain,
        key,
        ca,
        ca_only: args.get(9).is_true(),
        request_cert: args.get(10).is_true(),
    };
    match tls::create(o) {
        Ok(id) => rv.set(num(scope, id as f64)),
        Err(why) => throw_text(scope, &why),
    }
}

/// `tlsFeed(id, bytes | null)`: [state, bytes to send | null, plaintext | null, error | null] (tls::Fed).
fn n_tls_feed(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let fed = match v8::Local::<v8::ArrayBufferView>::try_from(args.get(1)) {
        Ok(view) => with_view(view, 0, usize::MAX, |b| tls::feed(id, Some(b))),
        Err(_) => tls::feed(id, None),
    };
    let null: v8::Local<v8::Value> = v8::null(scope).into();
    let state = num(scope, fed.state as f64);
    let out: v8::Local<v8::Value> = if fed.out.is_empty() { null } else { bytes_value(scope, fed.out).into() };
    let plain: v8::Local<v8::Value> = if fed.plain.is_empty() { null } else { bytes_value(scope, fed.plain).into() };
    let error = match &fed.error {
        Some((code, m)) => tls_error(scope, *code, m),
        None => null,
    };
    rv.set(v8::Array::new_with_elements(scope, &[state, out, plain, error]).into());
}

/// `tlsWrite(id, plaintext)`: the records to send.
fn n_tls_write(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(1)) else { return };
    match with_view(view, 0, usize::MAX, |b| tls::write(id, b)) {
        Ok(out) => rv.set(bytes_value(scope, out).into()),
        Err((code, m)) => {
            let e = tls_error(scope, code, &m);
            scope.throw_exception(e);
        }
    }
}

fn n_tls_close(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let out = tls::close(id);
    rv.set(bytes_value(scope, out).into());
}

/// `tlsInfo(id)`: {protocol, cipher, alpn, peer: [DER...], verifyCode, verifyMessage, servername}.
fn n_tls_info(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let Some(i) = tls::info(id) else { return };
    let o = v8::Object::new(scope);
    let null: v8::Local<v8::Value> = v8::null(scope).into();
    let v = num(scope, i.protocol as f64);
    set(scope, o, "protocol", v);
    let v = num(scope, i.cipher as f64);
    set(scope, o, "cipher", v);
    let v: v8::Local<v8::Value> = match &i.alpn {
        Some(a) => s(scope, a).into(),
        None => null,
    };
    set(scope, o, "alpn", v);
    let peer: Vec<v8::Local<v8::Value>> = i.peer.into_iter().map(|d| bytes_value(scope, d).into()).collect();
    let v = v8::Array::new_with_elements(scope, &peer);
    set(scope, o, "peer", v.into());
    let (code, message): (v8::Local<v8::Value>, v8::Local<v8::Value>) = match &i.verify {
        Some((c, m)) => (num(scope, *c as f64), s(scope, m).into()),
        None => (null, null),
    };
    set(scope, o, "verifyCode", code);
    set(scope, o, "verifyMessage", message);
    let v: v8::Local<v8::Value> = match &i.servername {
        Some(n) => s(scope, n).into(),
        None => null,
    };
    set(scope, o, "servername", v);
    rv.set(o.into());
}

fn n_tls_free(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    tls::free(id);
}

fn n_tls_roots(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let roots: Vec<v8::Local<v8::Value>> = tls::roots().into_iter().map(|d| bytes_value(scope, d).into()).collect();
    rv.set(v8::Array::new_with_elements(scope, &roots).into());
}

fn strings(scope: &mut v8::PinScope<'_, '_>, v: v8::Local<v8::Value>) -> Vec<String> {
    let Ok(a) = v8::Local::<v8::Array>::try_from(v) else { return Vec::new() };
    (0..a.length()).filter_map(|i| a.get_index(scope, i)).map(|e| e.to_rust_string_lossy(scope)).collect()
}

fn spawn_options(scope: &mut v8::PinScope<'_, '_>, args: &v8::FunctionCallbackArguments, at: i32) -> io::SpawnOptions {
    // (file, args, cwd, env ["K=V"...] | null, stdin, stdout, stderr, detached, argv0)
    let file = str_arg(scope, args, at);
    let argv = strings(scope, args.get(at + 1));
    let cwd = (!args.get(at + 2).is_null_or_undefined()).then(|| str_arg(scope, args, at + 2));
    let env = (!args.get(at + 3).is_null_or_undefined()).then(|| {
        strings(scope, args.get(at + 3)).into_iter().filter_map(|kv| kv.split_once('=').map(|(k, v)| (k.to_string(), v.to_string()))).collect()
    });
    let stdio = [0, 1, 2].map(|i| io::Stdio3::of(&arg_of(scope, args.get(at + 4 + i))));
    let detached = args.get(at + 7).boolean_value(scope);
    let argv0 = (!args.get(at + 8).is_null_or_undefined()).then(|| str_arg(scope, args, at + 8));
    io::SpawnOptions { file, args: argv, argv0, cwd, env, stdio, detached }
}

fn n_spawn(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let o = spawn_options(scope, &args, 1);
    match io::spawn(id, &o, &st().events) {
        Ok((pid, stdin)) => {
            if let Some((sid, w)) = stdin {
                st().writers.insert(sid, w);
            }
            rv.set(num(scope, pid as f64));
        }
        Err(f) => throw(scope, &f),
    }
}

fn n_spawn_sync(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let o = spawn_options(scope, &args, 0);
    let input = v8::Local::<v8::ArrayBufferView>::try_from(args.get(9)).ok().map(|v| view_bytes(v, 0, usize::MAX));
    let timeout = num_arg(scope, &args, 10);
    let timeout = (timeout > 0.0).then(|| Duration::from_secs_f64(timeout / 1000.0));
    let kill_signal = if args.length() > 11 && args.get(11).is_number() { num_arg(scope, &args, 11) as i32 } else { libc::SIGTERM };
    match io::spawn_sync(&o, input, timeout, kill_signal) {
        Ok(r) => {
            let o = v8::Object::new(scope);
            let pid = num(scope, r.pid as f64);
            set(scope, o, "pid", pid);
            let null: v8::Local<v8::Value> = v8::null(scope).into();
            let status = r.status.map_or(null, |c| num(scope, c as f64));
            set(scope, o, "status", status);
            let signal: v8::Local<v8::Value> = r.signal.map_or(null, |sg| s(scope, sys::signal_name(sg)).into());
            set(scope, o, "signal", signal);
            let out = bytes_value(scope, r.stdout);
            set(scope, o, "stdout", out.into());
            let err = bytes_value(scope, r.stderr);
            set(scope, o, "stderr", err.into());
            let t = v8::Boolean::new(scope, r.timed_out);
            set(scope, o, "timedOut", t.into());
            rv.set(o.into());
        }
        Err(f) => throw(scope, &f),
    }
}

fn n_lookup(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let req = num_arg(scope, &args, 0) as u32;
    let host = str_arg(scope, &args, 1);
    let family = num_arg(scope, &args, 2) as u8;
    let s = st();
    s.pool.run(&s.events, req, move || io::lookup(&host, family));
}

fn params_of<'s>(scope: &mut v8::PinScope<'s, '_>, v: v8::Local<v8::Value>) -> (Vec<v8::Local<'s, v8::String>>, String) {
    let names = strings(scope, v);
    let joined = names.join(",");
    (names.iter().map(|n| s(scope, n)).collect(), joined)
}

/// compileFunction(source, filename, params): the function of that body.
fn n_compile_function(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let name = str_arg(scope, &args, 1);
    let (code, key) = text_source(scope, args.get(0));
    let (params, joined) = params_of(scope, args.get(2));
    if let Some(f) = compile_function(scope, code, Some(&key), &name, &params, &joined) {
        rv.set(f.into());
    }
}

/// compileFunctionFile(path, filename, params): the function of that file's text.
fn n_compile_function_file(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let path = str_arg(scope, &args, 0);
    let name = str_arg(scope, &args, 1);
    let (params, joined) = params_of(scope, args.get(2));
    match file_source(scope, &path, true) {
        Ok((code, key)) => {
            if let Some(f) = compile_function(scope, code, Some(&key), &name, &params, &joined) {
                rv.set(f.into());
            }
        }
        Err(f) => throw(scope, &f),
    }
}

/// runScript(source, filename): a classic script run in the global scope; its completion value.
fn n_run_script(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let name = str_arg(scope, &args, 1);
    let (code, key) = text_source(scope, args.get(0));
    if let Some(script) = compile_script(scope, code, Some(&key), &name)
        && let Some(v) = script.run(scope)
    {
        rv.set(v);
    }
}

fn n_compile_module(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let url = str_arg(scope, &args, 1);
    let (code, key) = text_source(scope, args.get(0));
    if let Some(m) = compile_module(scope, code, Some(&key), &url) {
        let id = add_module(scope, m);
        rv.set(num(scope, id as f64));
    }
}

fn n_compile_module_file(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let path = str_arg(scope, &args, 0);
    let url = str_arg(scope, &args, 1);
    match file_source(scope, &path, false) {
        Ok((code, key)) => {
            if let Some(m) = compile_module(scope, code, Some(&key), &url) {
                let id = add_module(scope, m);
                rv.set(num(scope, id as f64));
            }
        }
        Err(f) => throw(scope, &f),
    }
}

/// syntheticModule(url, names, values): a module exporting `names`, each its value in `values` when it is evaluated.
fn n_synthetic_module(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let url = str_arg(scope, &args, 0);
    let url = s(scope, &url);
    let names = strings(scope, args.get(1));
    let Ok(values) = v8::Local::<v8::Object>::try_from(args.get(2)) else { return };
    let exports: Vec<v8::Local<v8::String>> = names.iter().map(|n| s(scope, n)).collect();
    let m = v8::Module::create_synthetic_module(scope, url, &exports, synthetic_steps);
    let id = add_module(scope, m);
    st().synthetic.insert(id, (names, v8::Global::new(scope, values)));
    rv.set(num(scope, id as f64));
}

fn n_instantiate(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let Some(m) = module_of(scope, id) else { return };
    if m.get_status() != v8::ModuleStatus::Uninstantiated {
        rv.set(v8::Boolean::new(scope, true).into());
        return;
    }
    if let Some(ok) = m.instantiate_module(scope, resolve_module) {
        rv.set(v8::Boolean::new(scope, ok).into());
    }
}

fn n_evaluate(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let Some(m) = module_of(scope, id) else { return };
    if let Some(v) = m.evaluate(scope) {
        rv.set(v);
    }
}

fn n_namespace(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let Some(m) = module_of(scope, id) else { return };
    if matches!(m.get_status(), v8::ModuleStatus::Uninstantiated | v8::ModuleStatus::Instantiating) {
        return;
    }
    rv.set(m.get_module_namespace());
}

fn n_module_status(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let Some(m) = module_of(scope, id) else { return };
    let n = match m.get_status() {
        v8::ModuleStatus::Uninstantiated => 0,
        v8::ModuleStatus::Instantiating => 1,
        v8::ModuleStatus::Instantiated => 2,
        v8::ModuleStatus::Evaluating => 3,
        v8::ModuleStatus::Evaluated => 4,
        v8::ModuleStatus::Errored => 5,
    };
    rv.set(num(scope, n as f64));
}

fn n_module_error(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let Some(m) = module_of(scope, id) else { return };
    if m.get_status() == v8::ModuleStatus::Errored {
        rv.set(m.get_exception());
    }
}

/// The specifiers a module imports statically.
fn n_module_requests(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = num_arg(scope, &args, 0) as u32;
    let Some(m) = module_of(scope, id) else { return };
    let requests = m.get_module_requests();
    let mut out: Vec<v8::Local<v8::Value>> = Vec::new();
    for i in 0..requests.length() {
        if let Some(r) = requests.get(scope, i)
            && let Ok(r) = v8::Local::<v8::ModuleRequest>::try_from(r)
        {
            out.push(r.get_specifier().into());
        }
    }
    rv.set(v8::Array::new_with_elements(scope, &out).into());
}

/// promiseState(p): [0 pending | 1 fulfilled | 2 rejected, its value]; require() of an ES module needs it settled.
fn n_promise_state(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(p) = v8::Local::<v8::Promise>::try_from(args.get(0)) else { return };
    let (state, value): (f64, v8::Local<v8::Value>) = match p.state() {
        v8::PromiseState::Pending => (0.0, v8::undefined(scope).into()),
        v8::PromiseState::Fulfilled => (1.0, p.result(scope)),
        v8::PromiseState::Rejected => {
            p.mark_as_handled();
            (2.0, p.result(scope))
        }
    };
    let e = [num(scope, state), value];
    rv.set(v8::Array::new_with_elements(scope, &e).into());
}
