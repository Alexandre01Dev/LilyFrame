//! The bridge's side for V8 (feature `v8`): what lilyjs.c and dombind.c are for QuickJS, the same `lilyjs_*` functions
//! (lib.rs exports them as `lfjs_*`), in Rust over the `v8` crate.
//!
//! One world is one isolate (a `SharedIsolate`, locked and entered for the length of each call from the host, so worlds
//! may be made and freed in any order) and its main context; an iframe's realm is another context of the same isolate,
//! with the main one's security token (their objects pass between them). Script reaches its host through
//! `__lily_host(op, arg)`, the native DOM through `__dom`, as with QuickJS. What V8 has not: QuickJS's bytecode
//! envelopes (`lilyjs_compile` refuses, an envelope is not taken: the host gives sources, and V8 compiles them lazily).

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Arc, Condvar, Mutex, Once};
use std::time::{Duration, Instant};

use crate::dom::ffi::{self as dom, DomWorld};
use crate::{LFJS_BAD_BYTECODE, LFJS_EXCEPTION, LFJS_INTERRUPTED, LFJS_NO_FUNCTION, LFJS_OK, Lfjs, LfjsHost};

/// A world (returned to the host as its `Lfjs`).
pub struct World {
    host: LfjsHost,
    user: *mut c_void,
    /// The lock of the isolate while the host's call is in progress (dropped first: before `isolate`).
    locker: Option<v8::Locker<'static>>,
    context: Option<v8::Global<v8::Context>>,
    realms: Vec<v8::Global<v8::Context>>,
    /// What each realm of `realms` is (its kind, its own DOM).
    realm_tags: Vec<RealmTag>,
    /// The host entries each realm's DOM registered (`__lily_entries`), by realm id (0 the main one): what lilyjs_call
    /// and the module loader call, never a global of that name (lilyjs.c's).
    entries: Vec<Option<v8::Global<v8::Object>>>,
    /// The native DOMs of the workers' realms (freed with the world).
    realm_doms: Vec<*mut DomWorld>,
    /// The realm whose script is in the host call in progress (lilyjs_calling_realm): (id, kind).
    calling: (i32, i32),
    /// Modules by their realm and name (what `__lily_resolve` gave: a worker's realm never gets another realm's module),
    /// and each module's name by its identity.
    modules: HashMap<String, v8::Global<v8::Module>>,
    module_names: HashMap<i32, String>,
    /// The current host call's result.
    result: Option<String>,
    in_host: u32,
    depth: u32,
    budget: u32,
    watchdog: Arc<Watchdog>,
    /// LFJS_JS_PROFILE (jsprof.rs): the world's JavaScript sampled, printed when it ends.
    profile: Option<Arc<crate::jsprof::Profile>>,
    text: Vec<u8>,
    error: Vec<u8>,
    dom: *mut DomWorld,
    /// What was compiled from its source with no code cache to use: its cache written once the page has run a while
    /// (with the functions compiled meanwhile), or when the world ends.
    uncached: Vec<Uncached>,
    cache_hits: u32,
    isolate: v8::SharedIsolate,
}

/// A module or script compiled from its source without a code cache, its cache file to write.
struct Uncached {
    code: UncachedCode,
    path: std::path::PathBuf,
    /// What its seal names the source by (the source itself is not kept the seconds the cache waits).
    id: crate::code_cache::SourceId,
    compiled: Instant,
}

enum UncachedCode {
    Module(v8::Global<v8::Module>),
    Script(v8::Global<v8::UnboundScript>),
}

/// How long after a compile its code cache is taken: a page's start runs (and V8 compiles) most of what it will need
/// in its first seconds; the cache then has those functions too, not only the outer ones.
const CODE_CACHE_AFTER: Duration = Duration::from_secs(8);

/// What callbacks find the world by.
struct WorldSlot(*mut World);

/// What a realm other than the main one is: its kind (trust.rs: 1 an iframe's window, 2 a worker's scope) and its own
/// native DOM (a worker's) or null (the world's), by realm id - 1 (its index in `World::realms`). (Not a context's slot:
/// rusty_v8's slots need a weak handle, which a shared isolate has not.)
#[derive(Clone, Copy)]
struct RealmTag {
    kind: i32,
    dom: *mut DomWorld,
}

/// The current context's realm: (id, kind, its own DOM or null); 0 for the main one, found by the context's identity.
fn current_realm(scope: &v8::PinScope) -> (i32, i32, *mut DomWorld) {
    let w = world(scope);
    if w.realms.is_empty() {
        return (0, 0, std::ptr::null_mut());
    }
    let current = scope.get_current_context();
    if w.context.as_ref().is_some_and(|c| v8::Local::new(scope, c) == current) {
        return (0, 0, std::ptr::null_mut());
    }
    for (i, r) in w.realms.iter().enumerate() {
        if v8::Local::new(scope, r) == current {
            let t = w.realm_tags.get(i).copied().unwrap_or(RealmTag { kind: 1, dom: std::ptr::null_mut() });
            return (i as i32 + 1, t.kind, t.dom);
        }
    }
    (0, 0, std::ptr::null_mut())
}

/// Stops a script that runs past its entry's deadline (`lilyjs_set_budget`): a thread waits for the deadline and asks
/// V8 to terminate the execution.
struct Watchdog {
    state: Mutex<WatchState>,
    wake: Condvar,
    /// Told to stop from another thread (`lilyjs_interrupt`: a worker terminated): its scripts stay terminated.
    stop: std::sync::atomic::AtomicBool,
    handle: v8::IsolateHandle,
}

struct WatchState {
    deadline: Option<Instant>,
    fired: bool,
    quit: bool,
}

impl Watchdog {
    fn start(handle: v8::IsolateHandle) -> Arc<Watchdog> {
        let dog = Arc::new(Watchdog {
            state: Mutex::new(WatchState { deadline: None, fired: false, quit: false }),
            wake: Condvar::new(),
            stop: std::sync::atomic::AtomicBool::new(false),
            handle: handle.clone(),
        });
        let d = dog.clone();
        std::thread::spawn(move || {
            let mut s = d.state.lock().unwrap();
            loop {
                if s.quit {
                    return;
                }
                match s.deadline {
                    None => s = d.wake.wait(s).unwrap(),
                    Some(at) => {
                        let now = Instant::now();
                        if now >= at {
                            s.deadline = None;
                            s.fired = true;
                            handle.terminate_execution();
                        } else {
                            s = d.wake.wait_timeout(s, at - now).unwrap().0;
                        }
                    }
                }
            }
        });
        dog
    }

    fn arm(&self, budget: u32) {
        let mut s = self.state.lock().unwrap();
        s.fired = false;
        s.deadline = (budget > 0).then(|| Instant::now() + Duration::from_millis(budget as u64));
        self.wake.notify_one();
    }

    /// Disarmed; whether it fired.
    fn disarm(&self) -> bool {
        let mut s = self.state.lock().unwrap();
        s.deadline = None;
        std::mem::take(&mut s.fired)
    }

    fn fired(&self) -> bool {
        self.state.lock().unwrap().fired
    }

    /// From any thread: the script running ends, and every one after.
    fn interrupt(&self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        self.handle.terminate_execution();
    }

    fn stopped(&self) -> bool {
        self.stop.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if let Some(p) = self.profile.take() {
            crate::jsprof::report(&p, &format!("world at {:p}", self as *const World));
        }
        {
            let mut s = self.watchdog.state.lock().unwrap();
            s.quit = true;
            self.watchdog.wake.notify_one();
        }
        // Handles go under the lock, then the lock, then the isolate.
        let locker = self.locker.take().unwrap_or_else(|| unsafe { std::mem::transmute(self.isolate.lock()) });
        self.modules.clear();
        self.entries.clear();
        self.realms.clear();
        self.context = None;
        drop(locker);
    }
}

static INIT: Once = Once::new();

/// The platform, for its foreground tasks to be run (a WebAssembly module compiled in the background resolves there).
static PLATFORM: std::sync::OnceLock<v8::SharedRef<v8::Platform>> = std::sync::OnceLock::new();

fn initialize() {
    INIT.call_once(|| {
        let platform = v8::new_default_platform(0, false).make_shared();
        let _ = PLATFORM.set(platform.clone());
        v8::V8::initialize_platform(platform);
        v8::V8::initialize();
    });
}

fn world<'a>(scope: &v8::Isolate) -> &'a mut World {
    // SAFETY: the slot is set when the world is made and the world outlives its isolate's use.
    unsafe { &mut *scope.get_slot::<WorldSlot>().expect("a world's isolate").0 }
}

/// The isolate of a world, locked (the outermost entry locks it; one inside a host call uses the same lock).
fn isolate_of(w: &mut World) -> &'static mut v8::Isolate {
    if w.locker.is_none() {
        // SAFETY: the lock is dropped before the isolate (Drop for World), and only while no entry is in progress.
        w.locker = Some(unsafe { std::mem::transmute::<v8::Locker<'_>, v8::Locker<'static>>(w.isolate.lock()) });
    }
    let locker = w.locker.as_mut().unwrap();
    // SAFETY: nested entries come from inside a callback of the same thread, which is not using the isolate meanwhile.
    unsafe { &mut *(&mut **locker as *mut v8::Isolate) }
}

fn enter(w: &mut World) {
    if w.depth == 0 {
        w.watchdog.arm(w.budget);
        if let Some(p) = &w.profile {
            p.running(true);
        }
    }
    w.depth += 1;
}

/// Leaves an entry; true when the budget stopped it.
fn leave(w: &mut World) -> bool {
    w.depth -= 1;
    if w.depth > 0 {
        return w.watchdog.fired();
    }
    if let Some(p) = &w.profile {
        p.running(false);
    }
    let fired = w.watchdog.disarm();
    if let Some(locker) = w.locker.as_mut() {
        // (Stopped from another thread: it stays terminated.)
        if fired && !w.watchdog.stopped() {
            locker.cancel_terminate_execution();
        }
    }
    w.locker = None;
    fired
}

fn set_text(buffer: &mut Vec<u8>, text: &[u8]) {
    buffer.clear();
    buffer.extend_from_slice(text);
    buffer.push(0);
}

fn utf8<'s>(scope: &v8::PinScope<'s, '_>, text: &[u8]) -> v8::Local<'s, v8::String> {
    v8::String::new_from_utf8(scope, text, v8::NewStringType::Normal).unwrap_or_else(|| v8::String::empty(scope))
}

fn throw_error(scope: &v8::PinScope, message: &str) {
    let m = utf8(scope, message.as_bytes());
    let e = v8::Exception::error(scope, m);
    scope.throw_exception(e);
}

/// A host entry of the current realm (`__lily_…`) from what its DOM registered (`__lily_entries`); any other name, or a
/// world without the DOM, from its global object.
fn global_function<'s>(scope: &v8::PinScope<'s, '_>, name: &str) -> Option<v8::Local<'s, v8::Function>> {
    let (id, _, _) = current_realm(scope);
    let key = utf8(scope, name.as_bytes());
    let registered = world(scope).entries.get(id as usize).and_then(|e| e.as_ref()).map(|e| v8::Local::new(scope, e));
    let f = match registered {
        Some(entries) if name.starts_with("__lily_") => entries.get(scope, key.into())?,
        _ => scope.get_current_context().global(scope).get(scope, key.into())?,
    };
    v8::Local::<v8::Function>::try_from(f).ok()
}

/// The caught exception as the world's error text: its message, and an Error's stack.
fn take_exception(w: &mut World, scope: &mut v8::PinnedRef<'_, v8::TryCatch<v8::HandleScope>>) -> c_int {
    let terminated = scope.has_terminated() || w.watchdog.fired();
    let mut text = String::new();
    if let Some(exception) = scope.exception() {
        text = exception.to_rust_string_lossy(scope);
        if let Ok(object) = v8::Local::<v8::Object>::try_from(exception) {
            let key = utf8(scope, b"stack");
            if let Some(stack) = object.get(scope, key.into()) {
                if stack.is_string() {
                    let stack = stack.to_rust_string_lossy(scope);
                    // V8's stack starts with the message: QuickJS's does not, and the hosts print message, then stack.
                    let stack = stack.strip_prefix(text.as_str()).map(|s| s.trim_start_matches('\n')).unwrap_or(&stack).to_string();
                    text.push('\n');
                    text.push_str(&stack);
                }
            }
        }
    }
    if terminated && text.is_empty() {
        text = "interrupted: the script ran past its time budget".into();
    }
    set_text(&mut w.error, text.as_bytes());
    if terminated { LFJS_INTERRUPTED } else { LFJS_EXCEPTION }
}

/// A value as the world's text (empty for undefined).
fn take_value(w: &mut World, scope: &mut v8::PinnedRef<'_, v8::TryCatch<v8::HandleScope>>, value: v8::Local<v8::Value>) -> c_int {
    if value.is_undefined() {
        set_text(&mut w.text, b"");
        return LFJS_OK;
    }
    match value.to_string(scope) {
        Some(s) => {
            let s = s.to_rust_string_lossy(scope);
            set_text(&mut w.text, s.as_bytes());
            LFJS_OK
        }
        None => take_exception(w, scope),
    }
}

// ---- The world's globals: the host, eval, the microtask checkpoint, new realms. ----

fn host_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let w = world(scope);
    if args.length() < 1 {
        throw_error(scope, "__lily_host(op, arg): no operation");
        return;
    }
    let Some(op) = args.get(0).to_string(scope) else { return };
    let op = op.to_rust_string_lossy(scope);
    let a = args.get(1);
    let arg = if a.is_undefined() || a.is_null() {
        String::new()
    } else {
        match a.to_string(scope) {
            Some(s) => s.to_rust_string_lossy(scope),
            None => return,
        }
    };
    // Which realm asks (lilyjs_calling_realm): known by the context the call comes from, not by the script.
    let (id, kind, _) = current_realm(scope);
    let saved = w.result.take();
    let saved_calling = w.calling;
    w.calling = (id, kind);
    w.in_host += 1;
    let status = match w.host {
        // SAFETY: the host's callback, with its user pointer and this world, the strings valid for the call.
        Some(host) => unsafe { host(w.user, w as *mut World as *mut Lfjs, op.as_ptr().cast(), op.len(), arg.as_ptr().cast(), arg.len()) },
        None => 1,
    };
    let w = world(scope);
    w.in_host -= 1;
    w.calling = saved_calling;
    let result = std::mem::replace(&mut w.result, saved);
    if status != 0 {
        throw_error(scope, result.as_deref().unwrap_or("the host refused the operation"));
        return;
    }
    if let Some(text) = result {
        rv.set(utf8(scope, text.as_bytes()).into());
    }
}

/// `__lily_entries(entries)`: the realm's host entries, kept the first time (lilyjs.c's entries_call).
fn entries_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(object) = v8::Local::<v8::Object>::try_from(args.get(0)) else { return };
    let (id, _, _) = current_realm(scope);
    let global = v8::Global::new(scope, object);
    let w = world(scope);
    let i = id as usize;
    if w.entries.len() <= i {
        w.entries.resize_with(i + 1, || None);
    }
    if w.entries[i].is_none() {
        w.entries[i] = Some(global);
    }
}

/// The realm id the next realm made takes, its tag set on its context.
fn tag_realm(scope: &v8::PinScope, realm: v8::Local<v8::Context>, kind: i32, dom: *mut DomWorld) -> i32 {
    let w = world(scope);
    w.realms.push(v8::Global::new(scope, realm));
    w.realm_tags.push(RealmTag { kind, dom });
    w.realms.len() as i32
}

/// The entries a realm registered, as a local value (undefined before).
fn entries_of<'s>(scope: &v8::PinScope<'s, '_>, id: i32) -> v8::Local<'s, v8::Value> {
    match world(scope).entries.get(id as usize).and_then(|e| e.as_ref()) {
        Some(e) => v8::Local::new(scope, e).into(),
        None => v8::undefined(scope).into(),
    }
}

/// `__lily_bytes(s)`: an ArrayBuffer of a binary string's characters (one per byte); `__lily_binary(view)`: the binary
/// string of a typed array's bytes (lilyjs.c's, the same).
fn bytes_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Some(s) = args.get(0).to_string(scope) else { return };
    if !s.contains_only_onebyte() {
        let m = utf8(scope, b"__lily_bytes: not a binary string (a character above 255)");
        let e = v8::Exception::type_error(scope, m);
        scope.throw_exception(e);
        return;
    }
    let mut bytes = vec![0u8; s.length()];
    s.write_one_byte_v2(scope, 0, &mut bytes, v8::WriteFlags::empty());
    let store = v8::ArrayBuffer::new_backing_store_from_vec(bytes).make_shared();
    rv.set(v8::ArrayBuffer::with_backing_store(scope, &store).into());
}

fn binary_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(0)) else {
        let m = utf8(scope, b"__lily_binary: not a typed array");
        let e = v8::Exception::type_error(scope, m);
        scope.throw_exception(e);
        return;
    };
    let mut bytes = vec![0u8; view.byte_length()];
    view.copy_contents(&mut bytes);
    if let Some(s) = v8::String::new_from_one_byte(scope, &bytes, v8::NewStringType::Normal) {
        rv.set(s.into());
    }
}

fn eval_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    if args.length() < 1 {
        throw_error(scope, "__lily_eval(code, filename, module): no code");
        return;
    }
    let Some(code) = args.get(0).to_string(scope) else { return };
    let name = if args.length() > 1 && !args.get(1).is_undefined() { args.get(1).to_rust_string_lossy(scope) } else { "<script>".into() };
    let module = args.length() > 2 && args.get(2).boolean_value(scope);
    if let Some(value) = evaluate(scope, code, &name, module) {
        rv.set(value);
    }
}

fn microtasks_call(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    scope.perform_microtask_checkpoint();
}

fn new_realm_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let w = world(scope);
    if w.dom.is_null() {
        throw_error(scope, "this world has no DOM for a realm");
        return;
    }
    let main = args.get(0);
    let parent = args.get(1);
    let shared = args.get(2);
    let secure = args.length() > 3 && args.get(3).boolean_value(scope);
    let token = scope.get_current_context().get_security_token(scope);
    let realm = v8::Context::new(scope, Default::default());
    realm.set_security_token(token);
    let id = tag_realm(scope, realm, crate::trust::REALM_FRAME, std::ptr::null_mut());
    let global = realm.global(scope);
    {
        let scope = &mut v8::ContextScope::new(scope, realm);
        install_globals(scope, false);
        install_dom(scope);
        let g = realm.global(scope);
        let k = utf8(scope, b"__lily_realm_main");
        g.set(scope, k.into(), main);
        let k = utf8(scope, b"__lily_realm_parent");
        g.set(scope, k.into(), parent);
        let k = utf8(scope, b"__lily_realm_shared");
        g.set(scope, k.into(), shared);
        // Its secure context as the parent decided it (Web Crypto reads it as it starts: 076-crypto.js).
        let k = utf8(scope, b"__lily_realm_secure");
        let secure = v8::Boolean::new(scope, secure);
        g.set(scope, k.into(), secure.into());
        let source = utf8(scope, &crate::DOM_SOURCE.as_bytes()[..crate::DOM_SOURCE.len() - 1]);
        if evaluate(scope, source, "lily-dom.js", false).is_none() {
            return; // its exception goes on to the caller
        }
    }
    // [its global, its host entries] (lilyjs.c's).
    let entries = entries_of(scope, id);
    let pair = v8::Array::new_with_elements(scope, &[global.into(), entries]);
    rv.set(pair.into());
}

/// `__lily_new_worker_realm(options)`: a Worker's global scope, isolated from the realm that makes it (lilyjs.c's: C2,
/// audit 2026-11-25): a context with a native DOM of its own and its own copy of the DOM's script in worker mode
/// (`__lily_worker`: the options), reaching the realm that made it through strings only. Its host entries are returned,
/// never its global object.
fn new_worker_realm_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    if !args.get(0).is_string() {
        throw_error(scope, "__lily_new_worker_realm(options): the options as a string");
        return;
    }
    let options = args.get(0).to_rust_string_lossy(scope);
    // (The page's security token: the realm that makes the worker calls its entries, which V8's access checks would
    // refuse under a token of its own. The isolation holds by what passes, strings only.)
    let token = scope.get_current_context().get_security_token(scope);
    let realm = v8::Context::new(scope, Default::default());
    realm.set_security_token(token);
    let dom_world = dom::lfdom_new();
    world(scope).realm_doms.push(dom_world);
    let id = tag_realm(scope, realm, crate::trust::REALM_WORKER, dom_world);
    let failed: Option<String> = {
        let scope = &mut v8::ContextScope::new(scope, realm);
        v8::tc_scope!(let tc, scope);
        install_globals(tc, true);
        install_dom(tc);
        let g = realm.global(tc);
        let k = utf8(tc, b"__lily_worker");
        let v = utf8(tc, options.as_bytes());
        g.set(tc, k.into(), v.into());
        let source = utf8(tc, &crate::DOM_SOURCE.as_bytes()[..crate::DOM_SOURCE.len() - 1]);
        if evaluate(tc, source, "lily-dom.js", false).is_none() {
            // Its error's message only, a string: no object of the worker's passes.
            Some(tc.exception().map(|e| e.to_rust_string_lossy(tc)).unwrap_or_default())
        } else {
            None
        }
    };
    if let Some(m) = failed {
        throw_error(scope, &format!("the worker's scope could not be made: {m}"));
        return;
    }
    let entries = entries_of(scope, id);
    if entries.is_undefined() {
        throw_error(scope, "the worker's scope registered no entries");
        return;
    }
    rv.set(entries);
}

/// The globals a realm's DOM takes (and deletes); a worker's realm makes nested workers only.
fn install_globals(scope: &mut v8::PinScope, worker: bool) {
    let global = scope.get_current_context().global(scope);
    put_functions!(scope, global, "__lily_host" => host_call, "__lily_eval" => eval_call, "__lily_microtasks" => microtasks_call,
        "__lily_entries" => entries_call, "__lily_new_worker_realm" => new_worker_realm_call,
        "__lily_bytes" => bytes_call, "__lily_binary" => binary_call);
    if !worker {
        put_functions!(scope, global, "__lily_new_realm" => new_realm_call);
    }
}

/// The realm whose script is in the host call in progress (lilyjs.c's lilyjs_calling_realm).
pub unsafe fn lilyjs_calling_realm(js: *mut Lfjs, kind: *mut c_int) -> c_int {
    let w = unsafe { &*(js as *mut World) };
    let (id, k) = if w.in_host > 0 { w.calling } else { (0, 0) };
    if !kind.is_null() {
        unsafe { *kind = k };
    }
    id
}

/// Each function on the object under its name (V8 takes a callback by its type: each one its own call).
macro_rules! put_functions {
    ($scope:expr, $object:expr, $($name:literal => $f:ident),* $(,)?) => {
        $(if let Some(function) = v8::Function::new($scope, $f) {
            let k = utf8($scope, $name.as_bytes());
            $object.set($scope, k.into(), function.into());
        })*
    };
}
use put_functions;

// ---- Scripts and modules. ----

fn origin<'s>(scope: &v8::PinScope<'s, '_>, name: &str, module: bool) -> v8::ScriptOrigin<'s> {
    let name = utf8(scope, name.as_bytes());
    v8::ScriptOrigin::new(scope, name.into(), 0, 0, false, 0, None, false, false, module, None)
}

/// A classic script (in the global scope, its declarations shared with the others) or a module, in the current
/// context; None with an exception pending.
fn evaluate<'s>(scope: &mut v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, name: &str, module: bool) -> Option<v8::Local<'s, v8::Value>> {
    if !module {
        let script = compile_script(scope, code, name)?;
        return script.run(scope);
    }
    let m = compile_module(scope, code, name, None)?;
    m.instantiate_module(scope, resolve_module)?;
    m.evaluate(scope)
}

/// A module's key in the world's map: its realm and its name (a realm gets its own modules, never another's).
fn module_key(scope: &v8::PinScope, name: &str) -> String {
    let (id, _, _) = current_realm(scope);
    format!("{id}\u{0}{name}")
}

/// This V8's name in the code cache's files (src/code_cache.rs).
fn engine_tag() -> &'static str {
    static TAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TAG.get_or_init(|| format!("v8-{}", v8::V8::get_version()))
}

/// The code cache file of a source (its UTF-8 bytes when the caller has them) and what its seal names the source by;
/// None when the cache is off, the source is too small for one, or `name`s one a page makes up (code_cache::cacheable).
fn cache_file(scope: &v8::PinScope, code: v8::Local<v8::String>, bytes: Option<&[u8]>, module: bool, name: &str) -> Option<(std::path::PathBuf, crate::code_cache::SourceId)> {
    // (A string of fewer UTF-16 units than a third of the threshold cannot have its bytes.)
    if crate::code_cache::dir().is_none() || code.length() * 3 < crate::code_cache::MIN_SOURCE || !crate::code_cache::cacheable(name) {
        return None;
    }
    let owned;
    let b = match bytes {
        Some(b) => b,
        None => {
            owned = code.to_rust_string_lossy(scope);
            // A string with a lone surrogate gives U+FFFD as a real one would: two sources, one id. Neither is cached
            // (V8 itself checks only a source's length against its cache).
            if owned.contains('�') {
                return None;
            }
            owned.as_bytes()
        }
    };
    let path = crate::code_cache::path(engine_tag(), b, module)?;
    let id = crate::code_cache::source_id(&path, b)?;
    Some((path, id))
}

/// After a compile through the cache: a cache file V8 refused forgotten, and the code compiled from its source kept for
/// its cache to be written (`write_code_caches`).
fn after_compile(scope: &v8::PinScope, file: Option<(std::path::PathBuf, crate::code_cache::SourceId)>, had: Option<usize>, used: bool, code: UncachedCode) {
    let Some((path, id)) = file else { return };
    if used {
        crate::code_cache::trace("hit", &path, had.unwrap_or(0));
        world(scope).cache_hits += 1;
        return;
    }
    if had.is_some() {
        crate::code_cache::trace("refused by V8", &path, had.unwrap_or(0));
        crate::code_cache::forget(&path);
    } else {
        crate::code_cache::trace("miss", &path, 0);
    }
    world(scope).uncached.push(Uncached { code, path, id, compiled: Instant::now() });
}

/// A classic script compiled, from its code cache when it has one V8 takes.
fn compile_script<'s>(scope: &mut v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, name: &str) -> Option<v8::Local<'s, v8::Script>> {
    use v8::script_compiler::{CachedData, CompileOptions, NoCacheReason, Source};
    let origin = origin(scope, name, false);
    let path = cache_file(scope, code, None, false, name);
    let cached = path.as_ref().and_then(|(p, id)| crate::code_cache::load(p, engine_tag(), false, id));
    let had = cached.as_ref().map(Vec::len);
    let (script, used) = match &cached {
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
    after_compile(scope, path, had, used, UncachedCode::Script(unbound));
    Some(script)
}

/// A module compiled, from its code cache when it has one V8 takes (`bytes`: its source's, when the caller has them).
fn compile_module<'s>(scope: &mut v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, name: &str, bytes: Option<&[u8]>) -> Option<v8::Local<'s, v8::Module>> {
    use v8::script_compiler::{CachedData, CompileOptions, NoCacheReason, Source};
    let origin = origin(scope, name, true);
    let path = cache_file(scope, code, bytes, true, name);
    let cached = path.as_ref().and_then(|(p, id)| crate::code_cache::load(p, engine_tag(), true, id));
    let had = cached.as_ref().map(Vec::len);
    let (m, used) = match &cached {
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
    after_compile(scope, path, had, used, UncachedCode::Module(v8::Global::new(scope, m)));
    let key = module_key(scope, name);
    let w = world(scope);
    w.module_names.insert(m.get_identity_hash().get(), name.to_string());
    w.modules.insert(key, v8::Global::new(scope, m));
    Some(m)
}

/// Writes the code caches of what was compiled from its source `CODE_CACHE_AFTER` ago (all of them with `all`, and
/// then before returning: the world ends), each on a thread of its own otherwise (the page goes on).
fn write_code_caches(scope: &v8::PinScope, all: bool) {
    let w = world(scope);
    if w.uncached.is_empty() {
        return;
    }
    let now = Instant::now();
    let due: Vec<Uncached>;
    (due, w.uncached) = std::mem::take(&mut w.uncached).into_iter().partition(|u| all || now.duration_since(u.compiled) >= CODE_CACHE_AFTER);
    for u in due {
        let data = match &u.code {
            UncachedCode::Module(m) => v8::Local::new(scope, m).get_unbound_module_script(scope).create_code_cache(),
            UncachedCode::Script(s) => v8::Local::new(scope, s).create_code_cache(),
        };
        let Some(data) = data else { continue };
        let bytes = data.to_vec();
        let module = matches!(u.code, UncachedCode::Module(_));
        let (path, id) = (u.path, u.id);
        let write = move || {
            crate::code_cache::store(&path, engine_tag(), module, &id, &bytes);
        };
        if all {
            write();
        } else {
            std::thread::spawn(write);
        }
    }
}

/// A specifier as a module's name: the DOM's __lily_resolve(specifier, base) (its import map, URLs); without it, a
/// path relative to the base's folder. None with an exception pending.
fn normalize(scope: &mut v8::PinScope, specifier: &str, base: &str) -> Option<String> {
    if let Some(resolve) = global_function(scope, "__lily_resolve") {
        let a = utf8(scope, specifier.as_bytes());
        let b = utf8(scope, base.as_bytes());
        let undefined = v8::undefined(scope);
        let r = resolve.call(scope, undefined.into(), &[a.into(), b.into()])?;
        return Some(r.to_rust_string_lossy(scope));
    }
    if !specifier.starts_with('.') || base.is_empty() {
        return Some(specifier.to_string());
    }
    let mut out: Vec<&str> = base.split('/').collect();
    out.pop();
    let mut rest = specifier;
    loop {
        if let Some(r) = rest.strip_prefix("./") {
            rest = r;
        } else if let Some(r) = rest.strip_prefix("../") {
            out.pop();
            rest = r;
        } else {
            break;
        }
    }
    out.push(rest);
    Some(out.join("/"))
}

/// A module by its name: the one made already, else its source (the DOM's __lily_module_source, else the host's
/// "module.load") compiled. None with an exception pending.
fn load_module<'s>(scope: &mut v8::PinScope<'s, '_>, name: &str) -> Option<v8::Local<'s, v8::Module>> {
    if let Some(m) = world(scope).modules.get(&module_key(scope, name)) {
        return Some(v8::Local::new(scope, m));
    }
    let source: Option<String> = if let Some(give) = global_function(scope, "__lily_module_source") {
        let arg = utf8(scope, name.as_bytes());
        let undefined = v8::undefined(scope);
        let s = give.call(scope, undefined.into(), &[arg.into()])?;
        s.is_string().then(|| s.to_rust_string_lossy(scope))
    } else {
        let w = world(scope);
        let saved = w.result.take();
        w.in_host += 1;
        let op = "module.load";
        let status = match w.host {
            // SAFETY: as in host_call.
            Some(host) => unsafe { host(w.user, w as *mut World as *mut Lfjs, op.as_ptr().cast(), op.len(), name.as_ptr().cast(), name.len()) },
            None => 1,
        };
        let w = world(scope);
        w.in_host -= 1;
        let result = std::mem::replace(&mut w.result, saved);
        if status == 0 { result } else { None }
    };
    let Some(source) = source else {
        throw_reference_error(scope, &format!("could not load the module '{name}'"));
        return None;
    };
    let code = utf8(scope, source.as_bytes());
    compile_module(scope, code, name, Some(source.as_bytes()))
}

fn throw_reference_error(scope: &v8::PinScope, message: &str) {
    let m = utf8(scope, message.as_bytes());
    let e = v8::Exception::reference_error(scope, m);
    scope.throw_exception(e);
}

fn resolve_module<'s>(
    context: v8::Local<'s, v8::Context>,
    specifier: v8::Local<'s, v8::String>,
    _attributes: v8::Local<'s, v8::FixedArray>,
    referrer: v8::Local<'s, v8::Module>,
) -> Option<v8::Local<'s, v8::Module>> {
    v8::callback_scope!(unsafe scope, context);
    let base = world(scope).module_names.get(&referrer.get_identity_hash().get()).cloned().unwrap_or_default();
    let specifier = specifier.to_rust_string_lossy(scope);
    let name = normalize(scope, &specifier, &base)?;
    load_module(scope, &name)
}

/// import.meta.url: the module's address (the DOM's __lily_module_url), its name otherwise.
extern "C" fn import_meta(context: v8::Local<v8::Context>, module: v8::Local<v8::Module>, meta: v8::Local<v8::Object>) {
    v8::callback_scope!(unsafe scope, context);
    v8::scope!(let scope, scope);
    let name = world(scope).module_names.get(&module.get_identity_hash().get()).cloned().unwrap_or_default();
    let mut url: Option<v8::Local<v8::Value>> = None;
    if let Some(address) = global_function(scope, "__lily_module_url") {
        v8::tc_scope!(let tc, scope);
        let arg = utf8(tc, name.as_bytes());
        let undefined = v8::undefined(tc);
        url = address.call(tc, undefined.into(), &[arg.into()]).filter(|u| u.is_string());
    }
    let url = url.unwrap_or_else(|| utf8(scope, name.as_bytes()).into());
    let key = utf8(scope, b"url");
    meta.create_data_property(scope, key.into(), url);
}

/// import(specifier) from a script or a module: the module loaded, linked and run; a promise of its namespace.
fn dynamic_import<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    _options: v8::Local<'s, v8::Data>,
    resource: v8::Local<'s, v8::Value>,
    specifier: v8::Local<'s, v8::String>,
    _attributes: v8::Local<'s, v8::FixedArray>,
) -> Option<v8::Local<'s, v8::Promise>> {
    let resolver = v8::PromiseResolver::new(scope)?;
    let promise = resolver.get_promise(scope);
    let base = if resource.is_string() { resource.to_rust_string_lossy(scope) } else { String::new() };
    let specifier = specifier.to_rust_string_lossy(scope);
    v8::tc_scope!(let tc, scope);
    let loaded = (|| {
        let name = normalize(tc, &specifier, &base)?;
        let m = load_module(tc, &name)?;
        m.instantiate_module(tc, resolve_module)?;
        let done = m.evaluate(tc)?;
        Some((m, done))
    })();
    match loaded {
        Some((m, done)) => {
            let namespace = m.get_module_namespace();
            match v8::Local::<v8::Promise>::try_from(done) {
                Ok(p) if p.state() == v8::PromiseState::Rejected => {
                    let e = p.result(tc);
                    resolver.reject(tc, e);
                }
                Ok(p) if p.state() == v8::PromiseState::Pending => {
                    // top-level await: settled when the module's evaluation is
                    let then = then_namespace(tc)?;
                    let undefined = v8::undefined(tc);
                    let chained = then.call(tc, undefined.into(), &[p.into(), namespace])?;
                    resolver.resolve(tc, chained);
                }
                _ => {
                    resolver.resolve(tc, namespace);
                }
            }
        }
        None => {
            let e = tc.exception().unwrap_or_else(|| v8::undefined(tc).into());
            tc.reset();
            resolver.reject(tc, e);
        }
    }
    Some(promise)
}

/// `(p, ns) => p.then(() => ns)`, made once per context.
fn then_namespace<'s>(scope: &mut v8::PinScope<'s, '_>) -> Option<v8::Local<'s, v8::Function>> {
    let code = utf8(scope, b"(function (p, ns) { return p.then(function () { return ns; }); })");
    let script = v8::Script::compile(scope, code, None)?;
    v8::Local::<v8::Function>::try_from(script.run(scope)?).ok()
}

// ---- The native DOM's glue (dombind.c's): __dom's functions over src/dom's lfdom_*. ----

fn dom_of(scope: &v8::PinScope) -> *mut DomWorld {
    // A worker's realm has a native DOM of its own; the others the world's.
    let (_, _, own) = current_realm(scope);
    if own.is_null() { world(scope).dom } else { own }
}

fn u(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, i: i32) -> u32 {
    if i >= args.length() {
        return 0;
    }
    args.get(i).uint32_value(scope).unwrap_or(0)
}

fn f64_arg(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, i: i32) -> f64 {
    if i >= args.length() {
        return 0.0;
    }
    args.get(i).number_value(scope).unwrap_or(0.0)
}

fn b(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, i: i32) -> bool {
    i < args.length() && args.get(i).boolean_value(scope)
}

/// A string argument as UTF-8 (none when absent, null or undefined); Err with an exception pending.
fn s(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, i: i32) -> Result<Option<String>, ()> {
    if i >= args.length() {
        return Ok(None);
    }
    let v = args.get(i);
    if v.is_undefined() || v.is_null() {
        return Ok(None);
    }
    match v.to_string(scope) {
        Some(s) => Ok(Some(s.to_rust_string_lossy(scope))),
        None => Err(()),
    }
}

/// A string's (pointer, length) as the C side passes them: null and 0 for none.
fn pn(s: &Option<String>) -> (*const c_char, usize) {
    match s {
        Some(s) => (s.as_ptr().cast(), s.len()),
        None => (std::ptr::null(), 0),
    }
}

fn string_of<'s>(scope: &v8::PinScope<'s, '_>, p: *const c_char, n: usize) -> v8::Local<'s, v8::String> {
    let bytes = if p.is_null() || n == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(p.cast::<u8>(), n) } };
    utf8(scope, bytes)
}

fn array_of<'s>(scope: &v8::PinScope<'s, '_>, p: *const u32, n: usize) -> v8::Local<'s, v8::Array> {
    let ids = if p.is_null() || n == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(p, n) } };
    let elements: Vec<v8::Local<v8::Value>> = ids.iter().map(|&id| v8::Integer::new_from_unsigned(scope, id).into()).collect();
    v8::Array::new_with_elements(scope, &elements)
}

macro_rules! link {
    ($($name:ident),*) => {
        $(fn $name(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
            let id = u(scope, &args, 0);
            rv.set_uint32(unsafe { paste_lfdom!($name)(dom_of(scope), id) });
        })*
    };
}

macro_rules! paste_lfdom {
    (parent) => { dom::lfdom_parent };
    (first) => { dom::lfdom_first };
    (last) => { dom::lfdom_last };
    (prev) => { dom::lfdom_prev };
    (next) => { dom::lfdom_next };
    (owner) => { dom::lfdom_owner };
    (kind) => { dom::lfdom_kind };
    (ns) => { dom::lfdom_ns };
    (root) => { dom::lfdom_root };
    (index) => { dom::lfdom_index };
    (child_count) => { dom::lfdom_child_count };
    (template_content) => { dom::lfdom_template_content };
    (quirks) => { dom::lfdom_quirks };
}

link!(parent, first, last, prev, next, owner, kind, ns, root, index, child_count, template_content, quirks);

fn main_fn(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    rv.set_uint32(unsafe { dom::lfdom_main(dom_of(scope)) });
}

fn contains(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (a, c) = (u(scope, &args, 0), u(scope, &args, 1));
    rv.set_bool(unsafe { dom::lfdom_contains(dom_of(scope), a, c) } != 0);
}

fn compare(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (a, c) = (u(scope, &args, 0), u(scope, &args, 1));
    rv.set_uint32(unsafe { dom::lfdom_compare(dom_of(scope), a, c) });
}

fn child_at(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (a, c) = (u(scope, &args, 0), u(scope, &args, 1));
    rv.set_uint32(unsafe { dom::lfdom_child_at(dom_of(scope), a, c) });
}

fn string(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (id, which) = (u(scope, &args, 0), u(scope, &args, 1));
    let mut n = 0usize;
    let p = unsafe { dom::lfdom_string(dom_of(scope), id, which, &mut n) };
    rv.set(string_of(scope, p, n).into());
}

fn set_data(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(t) = s(scope, &args, 1) else { return };
    let id = u(scope, &args, 0);
    let (p, n) = pn(&t);
    unsafe { dom::lfdom_set_data(dom_of(scope), id, p, n) };
}

fn set_text_content(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(t) = s(scope, &args, 1) else { return };
    let id = u(scope, &args, 0);
    let (p, n) = pn(&t);
    rv.set_uint32(unsafe { dom::lfdom_set_text_content(dom_of(scope), id, p, n) });
}

fn attr_count(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = u(scope, &args, 0);
    rv.set_uint32(unsafe { dom::lfdom_attr_count(dom_of(scope), id) });
}

fn attr_at(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (id, i, which) = (u(scope, &args, 0), u(scope, &args, 1), u(scope, &args, 2));
    let mut n = 0usize;
    let p = unsafe { dom::lfdom_attr_at(dom_of(scope), id, i, which, &mut n) };
    rv.set(string_of(scope, p, n).into());
}

fn get_attr(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(name) = s(scope, &args, 1) else { return };
    let id = u(scope, &args, 0);
    let (np, nn) = pn(&name);
    let (mut found, mut n) = (0u32, 0usize);
    let p = unsafe { dom::lfdom_get_attr(dom_of(scope), id, np, nn, &mut found, &mut n) };
    if found != 0 { rv.set(string_of(scope, p, n).into()) } else { rv.set_null() }
}

fn get_attr_ns(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(ns) = s(scope, &args, 1) else { return };
    let Ok(local) = s(scope, &args, 2) else { return };
    let id = u(scope, &args, 0);
    let ((a, an), (l, ln)) = (pn(&ns), pn(&local));
    let (mut found, mut n) = (0u32, 0usize);
    let p = unsafe { dom::lfdom_get_attr_ns(dom_of(scope), id, a, an, l, ln, &mut found, &mut n) };
    if found != 0 { rv.set(string_of(scope, p, n).into()) } else { rv.set_null() }
}

fn set_attr(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(name) = s(scope, &args, 1) else { return };
    let Ok(value) = s(scope, &args, 2) else { return };
    let id = u(scope, &args, 0);
    let ((a, an), (v, vn)) = (pn(&name), pn(&value));
    unsafe { dom::lfdom_set_attr(dom_of(scope), id, a, an, v, vn) };
}

fn set_attr_ns(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(ns) = s(scope, &args, 1) else { return };
    let Ok(q) = s(scope, &args, 2) else { return };
    let Ok(value) = s(scope, &args, 3) else { return };
    let id = u(scope, &args, 0);
    let ((a, an), (qp, qn), (v, vn)) = (pn(&ns), pn(&q), pn(&value));
    unsafe { dom::lfdom_set_attr_ns(dom_of(scope), id, a, an, qp, qn, v, vn) };
}

fn remove_attr(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(name) = s(scope, &args, 1) else { return };
    let id = u(scope, &args, 0);
    let (a, an) = pn(&name);
    rv.set_bool(unsafe { dom::lfdom_remove_attr(dom_of(scope), id, a, an) } != 0);
}

fn remove_attr_ns(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(ns) = s(scope, &args, 1) else { return };
    let Ok(local) = s(scope, &args, 2) else { return };
    let id = u(scope, &args, 0);
    let ((a, an), (l, ln)) = (pn(&ns), pn(&local));
    rv.set_bool(unsafe { dom::lfdom_remove_attr_ns(dom_of(scope), id, a, an, l, ln) } != 0);
}

fn create_element(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(ns) = s(scope, &args, 1) else { return };
    let Ok(q) = s(scope, &args, 2) else { return };
    let doc = u(scope, &args, 0);
    // A fourth argument, true: the name is a local name as it is (createElement), not a qualified name.
    let local = b(scope, &args, 3);
    let ((a, an), (qp, qn)) = (pn(&ns), pn(&q));
    let w = dom_of(scope);
    let id = unsafe { if local { dom::lfdom_create_element_local(w, doc, a, an, qp, qn) } else { dom::lfdom_create_element(w, doc, a, an, qp, qn) } };
    rv.set_uint32(id);
}

fn create_text(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(text) = s(scope, &args, 2) else { return };
    let Ok(target) = s(scope, &args, 3) else { return };
    let (doc, kind) = (u(scope, &args, 0), u(scope, &args, 1));
    let ((t, tn), (g, gn)) = (pn(&text), pn(&target));
    rv.set_uint32(unsafe { dom::lfdom_create_text(dom_of(scope), doc, kind, t, tn, g, gn) });
}

fn create_fragment(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let doc = u(scope, &args, 0);
    rv.set_uint32(unsafe { dom::lfdom_create_fragment(dom_of(scope), doc) });
}

fn create_document(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    rv.set_uint32(unsafe { dom::lfdom_create_document(dom_of(scope)) });
}

fn create_doctype(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(name) = s(scope, &args, 1) else { return };
    let Ok(public) = s(scope, &args, 2) else { return };
    let Ok(system) = s(scope, &args, 3) else { return };
    let doc = u(scope, &args, 0);
    let ((a, an), (p, pnn), (y, yn)) = (pn(&name), pn(&public), pn(&system));
    rv.set_uint32(unsafe { dom::lfdom_create_doctype(dom_of(scope), doc, a, an, p, pnn, y, yn) });
}

fn insert(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (p, n, before) = (u(scope, &args, 0), u(scope, &args, 1), u(scope, &args, 2));
    unsafe { dom::lfdom_insert(dom_of(scope), p, n, before) };
}

fn remove(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let n = u(scope, &args, 0);
    unsafe { dom::lfdom_remove(dom_of(scope), n) };
}

fn clone(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (id, deep, owner) = (u(scope, &args, 0), u(scope, &args, 1), u(scope, &args, 2));
    rv.set_uint32(unsafe { dom::lfdom_clone(dom_of(scope), id, deep, owner) });
}

fn adopt(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (id, doc) = (u(scope, &args, 0), u(scope, &args, 1));
    unsafe { dom::lfdom_adopt(dom_of(scope), id, doc) };
}

fn parse_fragment(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(html) = s(scope, &args, 2) else { return };
    let (context, owner, no_scripting) = (u(scope, &args, 0), u(scope, &args, 1), u(scope, &args, 3));
    let (h, hn) = pn(&html);
    rv.set_uint32(unsafe { dom::lfdom_parse_fragment(dom_of(scope), context, owner, h, hn, no_scripting) });
}

fn stream_open(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let a: Vec<u32> = (0..6).map(|i| u(scope, &args, i)).collect();
    rv.set_uint32(unsafe { dom::lfdom_stream_open(dom_of(scope), a[0], a[1], a[2], a[3], a[4], a[5]) });
}

/// A chunk for a streaming parse: [log..., status, script].
fn stream_write(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(chunk) = s(scope, &args, 1) else { return };
    let (handle, last) = (u(scope, &args, 0), u(scope, &args, 2));
    let (c, cn) = pn(&chunk);
    let mut n = 0usize;
    let out = unsafe { dom::lfdom_stream_write(dom_of(scope), handle, c, cn, last, &mut n) };
    rv.set(array_of(scope, out, n).into());
}

fn stream_no_shadow_hosts(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(names) = s(scope, &args, 1) else { return };
    let handle = u(scope, &args, 0);
    let (p, n) = pn(&names);
    unsafe { dom::lfdom_stream_no_shadow_hosts(dom_of(scope), handle, p, n) };
}

fn stream_free(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let handle = u(scope, &args, 0);
    unsafe { dom::lfdom_stream_free(dom_of(scope), handle) };
}

fn template_host(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let f = u(scope, &args, 0);
    rv.set_uint32(unsafe { dom::lfdom_template_host(dom_of(scope), f) });
}

fn parse_document(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(html) = s(scope, &args, 1) else { return };
    let (doc, no_scripting) = (u(scope, &args, 0), u(scope, &args, 2));
    let (h, hn) = pn(&html);
    rv.set_uint32(unsafe { dom::lfdom_parse_document(dom_of(scope), doc, h, hn, no_scripting) });
}

fn set_quirks(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (doc, mode) = (u(scope, &args, 0), u(scope, &args, 1));
    unsafe { dom::lfdom_set_quirks(dom_of(scope), doc, mode) };
}

fn set_host_id(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (id, host) = (u(scope, &args, 0), f64_arg(scope, &args, 1));
    unsafe { dom::lfdom_set_host_id(dom_of(scope), id, host) };
}

fn host_id(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = u(scope, &args, 0);
    rv.set_double(unsafe { dom::lfdom_host_id(dom_of(scope), id) });
}

fn by_host_id(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let host = f64_arg(scope, &args, 0);
    rv.set_uint32(unsafe { dom::lfdom_by_host_id(dom_of(scope), host) });
}

fn set_recording(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let on = b(scope, &args, 0);
    unsafe { dom::lfdom_set_recording(dom_of(scope), on as u32) };
}

fn take_records(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let mut n = 0usize;
    let p = unsafe { dom::lfdom_take_records(dom_of(scope), &mut n) };
    rv.set(string_of(scope, p, n).into());
}

fn version(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    rv.set_double(unsafe { dom::lfdom_version(dom_of(scope)) });
}

fn elements(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(arg) = s(scope, &args, 2) else { return };
    let (root, how) = (u(scope, &args, 0), u(scope, &args, 1));
    let (a, an) = pn(&arg);
    let mut n = 0usize;
    let ids = unsafe { dom::lfdom_elements(dom_of(scope), root, how, a, an, &mut n) };
    rv.set(array_of(scope, ids, n).into());
}

/// A selector error: a SyntaxError DOMException is thrown by the surface when this returns null.
fn query(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(sel) = s(scope, &args, 1) else { return };
    let (root, all) = (u(scope, &args, 0), b(scope, &args, 2));
    let (p, n0) = pn(&sel);
    let (mut error, mut n) = (0u32, 0usize);
    let ids = unsafe { dom::lfdom_query(dom_of(scope), root, p, n0, all as u32, &mut error, &mut n) };
    if error != 0 { rv.set_null() } else { rv.set(array_of(scope, ids, n).into()) }
}

fn matches(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(sel) = s(scope, &args, 1) else { return };
    let id = u(scope, &args, 0);
    let (p, n) = pn(&sel);
    let r = unsafe { dom::lfdom_matches(dom_of(scope), id, p, n) };
    if r == 2 { rv.set_null() } else { rv.set_bool(r != 0) }
}

fn closest(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(sel) = s(scope, &args, 1) else { return };
    let id = u(scope, &args, 0);
    let (p, n) = pn(&sel);
    let mut error = 0u32;
    let r = unsafe { dom::lfdom_closest(dom_of(scope), id, p, n, &mut error) };
    if error != 0 { rv.set_null() } else { rv.set_uint32(r) }
}

fn set_state(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (id, bits, on) = (u(scope, &args, 0), u(scope, &args, 1), b(scope, &args, 2));
    unsafe { dom::lfdom_set_state(dom_of(scope), id, bits, on as u32) };
}

fn set_html_document(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (doc, html) = (u(scope, &args, 0), b(scope, &args, 1));
    unsafe { dom::lfdom_set_html_document(dom_of(scope), doc, html as u32) };
}

fn set_shadow(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (host, root) = (u(scope, &args, 0), u(scope, &args, 1));
    unsafe { dom::lfdom_set_shadow(dom_of(scope), host, root) };
}

/// __dom.crypto(op, ...args), as dombind.c's: Web Crypto's native side for this world (src/crypto). A string argument
/// gives its UTF-8, a typed array its bytes (copied, then wiped); the result is an array of the outputs (an ArrayBuffer
/// each, or a string for a text), or the "Name:message" string of the DOMException to throw. Nothing of the page runs meanwhile: only
/// primitives are converted, the array is made with its elements.
fn crypto_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let op = if args.length() > 0 && args.get(0).is_string() { args.get(0).to_rust_string_lossy(scope) } else { String::new() };
    if op == "fill" {
        crypto_fill(scope, &args, rv);
        return;
    }
    let mut owned: Vec<crate::crypto::Secret> = Vec::new();
    for i in 0..args.length().min(8) {
        let v = args.get(i);
        if v.is_undefined() || v.is_null() {
            owned.push(crate::crypto::Secret::default());
        } else if let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(v) {
            let mut bytes = crate::crypto::Secret::zeroed(view.byte_length());
            view.copy_contents(&mut bytes);
            owned.push(bytes);
        } else if v.is_string() || v.is_number() || v.is_boolean() {
            match v.to_string(scope) {
                Some(text) => owned.push(crate::crypto::Secret::new(text.to_rust_string_lossy(scope).into_bytes())),
                None => return,
            }
        } else {
            rv.set(utf8(scope, b"TypeError:crypto: an argument is neither a string nor a typed array").into());
            return;
        }
    }
    let list: Vec<&[u8]> = owned.iter().map(|b| &b[..]).collect();
    let owner = world(scope) as *mut World as usize;
    let (status, out) = crate::crypto::run_in(crate::crypto::world_id(owner), crate::crypto::transit_id(owner), &list);
    if status != 0 {
        rv.set(utf8(scope, &out[0].0).into());
        return;
    }
    let items: Vec<v8::Local<v8::Value>> = out
        .iter()
        .map(|(o, text)| {
            if *text {
                utf8(scope, &o[..]).into()
            } else {
                let store = v8::ArrayBuffer::new_backing_store_from_vec(o.to_vec()).make_shared();
                v8::ArrayBuffer::with_backing_store(scope, &store).into()
            }
        })
        .collect();
    rv.set(v8::Array::new_with_elements(scope, &items).into());
}

/// getRandomValues: the typed array's own memory filled by the system's CSPRNG, its type, buffer, offset and length
/// read from its internal slots (not from getters a page may replace); undefined, or "Name:message".
fn crypto_fill(scope: &mut v8::PinScope, args: &v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let v = args.get(1);
    let fail = |scope: &mut v8::PinScope, rv: &mut v8::ReturnValue<v8::Value>, text: &str| rv.set(utf8(scope, text.as_bytes()).into());
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(v) else {
        return fail(scope, &mut rv, "TypeError:The argument is not an ArrayBufferView.");
    };
    let integer = v.is_int8_array()
        || v.is_uint8_array()
        || v.is_uint8_clamped_array()
        || v.is_int16_array()
        || v.is_uint16_array()
        || v.is_int32_array()
        || v.is_uint32_array()
        || v.is_big_int64_array()
        || v.is_big_uint64_array();
    if !integer {
        return fail(scope, &mut rv, "TypeMismatchError:The array is not an integer typed array.");
    }
    let Some(buffer) = view.buffer(scope) else {
        return fail(scope, &mut rv, "OperationError:The array has no buffer.");
    };
    if buffer.was_detached() {
        return fail(scope, &mut rv, "TypeError:The array's buffer is detached.");
    }
    if buffer.get_backing_store().is_shared() {
        return fail(scope, &mut rv, "TypeError:The array's buffer is shared.");
    }
    let n = view.byte_length();
    let p = view.data() as *mut u8;
    if n > 0 && p.is_null() {
        return fail(scope, &mut rv, "OperationError:The array has no memory.");
    }
    // SAFETY: the view's own bytes, alive while it is (it is an argument of this call); nothing runs meanwhile.
    let out: &mut [u8] = if n == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(p, n) } };
    match crate::crypto::fill(out) {
        Ok(()) => rv.set_undefined(),
        Err((name, message)) => fail(scope, &mut rv, &format!("{name}:{message}")),
    }
}

/// Puts __dom on the current context's global object (the DOM's script takes it and deletes it).
fn install_dom(scope: &mut v8::PinScope) {
    let object = v8::Object::new(scope);
    put_functions!(scope, object,
        "query" => query, "matches" => matches, "closest" => closest, "setState" => set_state,
        "setHtmlDocument" => set_html_document, "setShadow" => set_shadow, "parent" => parent, "first" => first,
        "last" => last, "prev" => prev, "next" => next, "owner" => owner, "kind" => kind, "ns" => ns, "root" => root,
        "index" => index, "childCount" => child_count, "templateContent" => template_content, "quirks" => quirks,
        "main" => main_fn, "contains" => contains, "compare" => compare, "childAt" => child_at, "string" => string,
        "setData" => set_data, "setTextContent" => set_text_content, "attrCount" => attr_count, "attrAt" => attr_at,
        "getAttr" => get_attr, "getAttrNS" => get_attr_ns, "setAttr" => set_attr, "setAttrNS" => set_attr_ns,
        "removeAttr" => remove_attr, "removeAttrNS" => remove_attr_ns, "createElement" => create_element,
        "createText" => create_text, "createFragment" => create_fragment, "createDocument" => create_document,
        "createDoctype" => create_doctype, "insert" => insert, "remove" => remove, "clone" => clone, "adopt" => adopt,
        "parseFragment" => parse_fragment, "streamOpen" => stream_open, "streamWrite" => stream_write,
        "streamFree" => stream_free, "streamNoShadowHosts" => stream_no_shadow_hosts, "templateHost" => template_host,
        "parseDocument" => parse_document, "setQuirks" => set_quirks, "setHostId" => set_host_id, "hostId" => host_id,
        "byHostId" => by_host_id, "setRecording" => set_recording, "takeRecords" => take_records, "version" => version,
        "elements" => elements, "crypto" => crypto_call);
    let global = scope.get_current_context().global(scope);
    let k = utf8(scope, b"__dom");
    global.set(scope, k.into(), object.into());
}

// ---- The C ABI's functions (lilyjs.h), as lib.rs calls them. ----

fn fnv1a(data: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub unsafe fn lilyjs_engine_version() -> *const c_char {
    static VERSION: std::sync::OnceLock<std::ffi::CString> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| std::ffi::CString::new(format!("v8 {}", v8::V8::get_version())).unwrap()).as_ptr()
}

pub unsafe fn lilyjs_new(host: LfjsHost, user: *mut c_void, memory_limit: usize, _stack_size: usize) -> *mut Lfjs {
    if host.is_none() {
        return std::ptr::null_mut();
    }
    initialize();
    let mut params = v8::CreateParams::default();
    if memory_limit > 0 {
        params = params.heap_limits(0, memory_limit);
    }
    let mut isolate = v8::Isolate::new(params);
    isolate.set_microtasks_policy(v8::MicrotasksPolicy::Explicit);
    isolate.set_host_initialize_import_meta_object_callback(import_meta);
    isolate.set_host_import_module_dynamically_callback(dynamic_import);
    let Ok(shared) = isolate.try_into_shared() else { return std::ptr::null_mut() };
    let watchdog = Watchdog::start(shared.thread_safe_handle());
    let profile = crate::jsprof::enabled().then(|| crate::jsprof::start(shared.thread_safe_handle()));
    let w = Box::into_raw(Box::new(World {
        host,
        user,
        locker: None,
        context: None,
        realms: Vec::new(),
        realm_tags: Vec::new(),
        entries: Vec::new(),
        realm_doms: Vec::new(),
        calling: (0, 0),
        modules: HashMap::new(),
        module_names: HashMap::new(),
        result: None,
        in_host: 0,
        depth: 0,
        budget: 0,
        watchdog,
        profile,
        text: vec![0],
        error: vec![0],
        dom: std::ptr::null_mut(),
        uncached: Vec::new(),
        cache_hits: 0,
        isolate: shared,
    }));
    let world = unsafe { &mut *w };
    {
        let isolate = isolate_of(world);
        isolate.set_slot(WorldSlot(w));
        v8::scope!(let hs, isolate);
        let context = v8::Context::new(hs, Default::default());
        world.context = Some(v8::Global::new(hs, context));
        let scope = &mut v8::ContextScope::new(hs, context);
        // Its realms take this token: their objects pass between them.
        let token = v8::Object::new(scope);
        context.set_security_token(token.into());
        install_globals(scope, false);
    }
    world.locker = None;
    w as *mut Lfjs
}

pub unsafe fn lilyjs_free(js: *mut Lfjs) {
    if js.is_null() {
        return;
    }
    // The code caches not written yet: now, before the world goes.
    if !unsafe { &*(js as *mut World) }.uncached.is_empty() {
        entry(js, |_, tc| {
            write_code_caches(tc, true);
            LFJS_OK
        });
    }
    let mut w = unsafe { Box::from_raw(js as *mut World) };
    let dom = w.dom;
    let realm_doms = std::mem::take(&mut w.realm_doms);
    drop(w);
    if !dom.is_null() {
        unsafe { dom::lfdom_free(dom) };
    }
    for d in realm_doms {
        unsafe { dom::lfdom_free(d) };
    }
}

pub unsafe fn lilyjs_set_budget(js: *mut Lfjs, milliseconds: u32) {
    unsafe { (*(js as *mut World)).budget = milliseconds };
}

/// Runs `f` in the world's main context under a TryCatch, as an entry point from the host.
fn entry(js: *mut Lfjs, f: impl FnOnce(&mut World, &mut v8::PinnedRef<'_, v8::TryCatch<v8::HandleScope>>) -> c_int) -> c_int {
    let w = unsafe { &mut *(js as *mut World) };
    enter(w);
    let status = {
        let isolate = isolate_of(w);
        v8::scope!(let hs, isolate);
        let context = v8::Local::new(hs, w.context.as_ref().unwrap());
        let scope = &mut v8::ContextScope::new(hs, context);
        v8::tc_scope!(let tc, scope);
        let w = world(tc);
        let status = f(w, tc);
        // (The host's own entry, not one made from inside it: the code caches due written.)
        if world(tc).depth == 1 {
            write_code_caches(tc, false);
        }
        status
    };
    let w = unsafe { &mut *(js as *mut World) };
    if leave(w) && status != LFJS_OK {
        return LFJS_INTERRUPTED;
    }
    status
}

pub unsafe fn lilyjs_eval(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int {
    let code = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let name = if filename.is_null() { "<script>".to_string() } else { unsafe { CStr::from_ptr(filename) }.to_string_lossy().into_owned() };
    entry(js, |w, tc| {
        let source = utf8(tc, code);
        match evaluate(tc, source, &name, module != 0) {
            None => take_exception(w, tc),
            Some(value) if module != 0 => {
                // A module evaluates to a promise (top-level await): its jobs run now, its rejection is the error.
                tc.perform_microtask_checkpoint();
                match v8::Local::<v8::Promise>::try_from(value) {
                    Ok(p) if p.state() == v8::PromiseState::Rejected => {
                        let e = p.result(tc);
                        tc.throw_exception(e);
                        take_exception(w, tc)
                    }
                    _ => {
                        set_text(&mut w.text, b"");
                        LFJS_OK
                    }
                }
            }
            Some(value) => take_value(w, tc, value),
        }
    })
}

pub unsafe fn lilyjs_call(js: *mut Lfjs, name: *const c_char, arg: *const c_char, length: usize) -> c_int {
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
    let arg = if arg.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(arg.cast::<u8>(), length) } };
    entry(js, |w, tc| {
        let Some(f) = global_function(tc, &name) else {
            set_text(&mut w.text, b"");
            return LFJS_NO_FUNCTION;
        };
        let a = utf8(tc, arg);
        let global = tc.get_current_context().global(tc);
        match f.call(tc, global.into(), &[a.into()]) {
            Some(value) => take_value(w, tc, value),
            None => take_exception(w, tc),
        }
    })
}

pub unsafe fn lilyjs_run_jobs(js: *mut Lfjs) -> c_int {
    entry(js, |w, tc| {
        // The platform's tasks for this isolate first (WebAssembly.instantiate's compilation finishing), then the jobs.
        if let Some(platform) = PLATFORM.get() {
            while v8::Platform::pump_message_loop(platform, tc, false) {}
        }
        tc.perform_microtask_checkpoint();
        if tc.has_caught() {
            take_exception(w, tc);
            -1
        } else {
            0
        }
    })
}

pub unsafe fn lilyjs_text(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    let w = unsafe { &*(js as *mut World) };
    if !length.is_null() {
        unsafe { *length = w.text.len() - 1 };
    }
    w.text.as_ptr().cast()
}

pub unsafe fn lilyjs_error(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    let w = unsafe { &*(js as *mut World) };
    if !length.is_null() {
        unsafe { *length = w.error.len() - 1 };
    }
    w.error.as_ptr().cast()
}

pub unsafe fn lilyjs_result(js: *mut Lfjs, text: *const c_char, length: usize) {
    let w = unsafe { &mut *(js as *mut World) };
    if w.in_host == 0 {
        return;
    }
    let bytes = if text.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(text.cast::<u8>(), length) } };
    w.result = Some(String::from_utf8_lossy(bytes).into_owned());
}

pub unsafe fn lilyjs_memory_used(js: *mut Lfjs) -> usize {
    let w = unsafe { &mut *(js as *mut World) };
    let outer = w.depth == 0;
    let isolate = isolate_of(w);
    let used = isolate.get_heap_statistics().used_heap_size();
    if outer {
        w.locker = None;
    }
    used
}

pub unsafe fn lilyjs_source_hash(code: *const c_char, length: usize) -> u64 {
    fnv1a(unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) })
}

pub unsafe fn lilyjs_compile(js: *mut Lfjs, _code: *const c_char, _length: usize, _filename: *const c_char, _flags: u32) -> c_int {
    let w = unsafe { &mut *(js as *mut World) };
    set_text(&mut w.error, b"V8 has no bytecode envelopes: give the source");
    LFJS_EXCEPTION
}

pub unsafe fn lilyjs_add_bytecode(_js: *mut Lfjs, _data: *const u8, _length: usize) -> c_int {
    LFJS_BAD_BYTECODE
}

pub unsafe fn lilyjs_run_bytecode(_js: *mut Lfjs, _data: *const u8, _length: usize) -> c_int {
    LFJS_BAD_BYTECODE
}

/// The scripts and modules compiled from their code cache (V8's counterpart of QuickJS's bytecode run).
pub unsafe fn lilyjs_bytecode_hits(js: *mut Lfjs) -> u32 {
    unsafe { (*(js as *mut World)).cache_hits }
}

/// From any thread, the world alive: its scripts stopped now and from now on (a worker terminated, workers.rs).
pub unsafe fn lilyjs_interrupt(js: *mut Lfjs) {
    // SAFETY: a live world; its watchdog is set when it is made and never changes.
    unsafe { (*(js as *const World)).watchdog.interrupt() };
}

/// The user pointer given to lilyjs_new (the bridge's World), as lilyjs.c's.
pub unsafe fn lilyjs_user(js: *mut Lfjs) -> *mut c_void {
    if js.is_null() { std::ptr::null_mut() } else { unsafe { (*(js as *mut World)).user } }
}

pub unsafe fn lilyjs_set_dom_bytecode(_js: *mut Lfjs, _data: *const u8, _length: usize) {}

pub unsafe fn lilyjs_install_dom(js: *mut Lfjs, dom_world: *mut c_void) {
    let w = unsafe { &mut *(js as *mut World) };
    w.dom = dom_world as *mut DomWorld;
    let outer = w.depth == 0;
    {
        let isolate = isolate_of(w);
        v8::scope!(let hs, isolate);
        let context = v8::Local::new(hs, w.context.as_ref().unwrap());
        let scope = &mut v8::ContextScope::new(hs, context);
        install_dom(scope);
    }
    if outer {
        w.locker = None;
    }
}
