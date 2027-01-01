//! The bridge's side for V8 (feature `v8`): what lilyjs.c and dombind.c are for QuickJS, the same `lilyjs_*` functions
//! (lib.rs exports them as `lfjs_*`), in Rust over the `v8` crate.
//!
//! One world is one isolate (a `SharedIsolate`, locked and entered for the length of each call from the host, so worlds
//! may be made and freed in any order) and its main context; an iframe's realm is another context of the same isolate,
//! with the main one's security token (their objects pass between them). Script reaches its host through
//! `__lily_host(op, arg)`, the native DOM through `__dom`, as with QuickJS. What V8 has not: QuickJS's bytecode
//! envelopes (`lilyjs_compile` refuses, an envelope is not taken: the host gives sources, and V8 compiles them lazily).
//!
//! A world's memory limit (`lilyjs_new`'s, LFJS_MEMORY_MB) covers what its scripts can make V8 hold, never ending the
//! process:
//! - its JS heap: V8's heap limit; reaching it stops the script (the near-heap-limit callback always gives V8 room to
//!   unwind, even for a single allocation bigger than the heap) instead of V8's fatal out-of-memory;
//! - ArrayBuffers: an allocator of the world's refuses one past the limit (V8 throws a RangeError); a resizable or
//!   growable buffer, which V8 reserves outside the allocator, is not made in a world with a limit (src/wasm.js);
//! - WebAssembly: every memory is reserved at its maximum (src/wasm.js and src/wasm.rs bring each maximum within half
//!   the room left, and refuse what does not fit), every module counted at three times its bytes; JSPI is not there.
//! All of it is counted together (`lfjs_memory_used`: heap, ArrayBuffers, reservations). Over the limit (checked every
//! 20 ms while a script runs, and before each entry after a full collection), the script is stopped and the world is
//! finished: every later entry says so, and the host frees the world (its memory comes back then).

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, Once};
use std::time::{Duration, Instant};

use crate::dom::ffi::{self as dom, DomWorld};
use crate::fields::v8_judge;
use crate::{LFJS_BAD_BYTECODE, LFJS_EXCEPTION, LFJS_INTERRUPTED, LFJS_NO_FUNCTION, LFJS_OK, Lfjs, LfjsHost, stack_left, too_little_stack};

mod preload;

/// A world (returned to the host as its `Lfjs`).
pub struct World {
    preload: Option<preload::Pending>,
    host: LfjsHost,
    user: *mut c_void,
    /// The lock of the isolate while the host's call is in progress (dropped first: before `isolate`).
    locker: Option<v8::Locker<'static>>,
    context: Option<v8::Global<v8::Context>>,
    /// Each realm's context, by realm id - 1; None once it was let go (`release_realm_call`).
    realms: Vec<Option<v8::Global<v8::Context>>>,
    /// What each realm of `realms` is (its kind, its own DOM).
    realm_tags: Vec<RealmTag>,
    /// What the main realm is (0 the page's; a worker's world: REALM_WORKER, workers.rs).
    main_kind: i32,
    /// The page the host is in (`lilyjs_enter_page`), or whose script asks it something: 0 the world's own, else the realm
    /// of an iframe's page of the same origin that lives here too (`lilyjs_new_page`). What the host calls runs in it, and
    /// `lilyjs_user` is its.
    page: i32,
    /// The host entries each realm's DOM registered (`__lily_entries`), by realm id (0 the main one): what lilyjs_call
    /// and the module loader call, never a global of that name (lilyjs.c's).
    entries: Vec<Option<v8::Global<v8::Object>>>,
    /// The native DOMs of the workers' realms (freed with the world).
    realm_doms: Vec<*mut DomWorld>,
    /// What each realm's DOM functions were made with, by realm id - 1 (`own_dom`: the main one's): they point into these.
    page_doms: Vec<Option<Box<PageDom>>>,
    own_dom: Option<Box<PageDom>>,
    /// The realm whose script is in the host call in progress (lilyjs_calling_realm): (id, kind).
    calling: (i32, i32),
    /// Modules by their realm and name (what `__lily_resolve` gave: a worker's realm never gets another realm's module),
    /// and each module's name by its identity.
    modules: HashMap<String, v8::Global<v8::Module>>,
    module_names: HashMap<i32, String>,
    /// The scripts of the bridge's own (BUILTIN_SCRIPTS) by their id, as `function_to_string` met them.
    builtin_scripts: Vec<i32>,
    /// The current host call's result.
    result: Option<String>,
    /// Its result as bytes (lilyjs_result_bytes), an ArrayBuffer to the script.
    result_bytes: Option<crate::ResultBytes>,
    /// Its third argument's pieces, an array of typed arrays (lilyjs_body): a request's body.
    body: Option<crate::net::Body>,
    in_host: u32,
    /// The native functions around each of its entries, the innermost last (`InNative::aside`).
    native_around: Vec<u32>,
    /// V8 was given the last room there is, for its script to be stopped in (`near_heap_limit`).
    last_room: bool,
    depth: u32,
    budget: u32,
    /// The stack the host asked its scripts to have (0: DEFAULT_STACK), within what it keeps (`limit_stack`).
    stack_size: usize,
    /// The world's memory limit in bytes (0: none), what a WebAssembly module may weigh, and whether the running script
    /// was stopped for passing the limit.
    memory_limit: usize,
    wasm_module_bound: usize,
    out_of_memory: bool,
    /// Finished for passing its memory limit: nothing runs any more; the host frees it.
    dead: bool,
    /// The heap limit raised for a last-resort collection that was not the heap's (given back when the entry ends).
    heap_raised: bool,
    /// The ArrayBuffers' allocator (a world with a limit).
    buffers: Option<Arc<Budget>>,
    /// The memory it shares with its page's other worlds (memory.rs; a world with a limit), and what it last published
    /// there of its heap and WebAssembly reservations (`family_in_use`).
    family: Option<Arc<crate::memory::Family>>,
    published: std::cell::Cell<usize>,
    /// What the world reserved for WebAssembly by the id src/wasm.js gave each (a memory at its maximum, an instance's
    /// memories, a module at three times its bytes), dropped when src/wasm.js says the object was collected; their sum.
    wasm_tracked: HashMap<u64, usize>,
    wasm_reserved: usize,
    wasm_next: u64,
    /// What src/wasm.js gives each realm's DOM to clone modules with (`__dom.wasm()`), by realm id (0 the main one).
    wasm_clone: Vec<Option<v8::Global<v8::Object>>>,
    watchdog_handle: v8::IsolateHandle,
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
    /// The trim under way, in steps (`lilyjs_trim_step`).
    trimming: Option<Trimming>,
    /// When the last trim was, the bytes used after it, and whether it was whole (`lilyjs_collect_soon`'s is not).
    trimmed: Option<(Instant, usize, bool)>,
    /// The bytes its heap held from the system after it.
    held: usize,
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

/// What callbacks find the world by.
struct WorldSlot(*mut World);

/// What a realm other than the main one is: its kind (trust.rs: 1 an iframe's window, 2 a worker's scope) and its own
/// native DOM (a worker's) or null (the world's), by realm id - 1 (its index in `World::realms`). (Not a context's slot:
/// rusty_v8's slots need a weak handle, which a shared isolate has not.)
#[derive(Clone, Copy)]
struct RealmTag {
    kind: i32,
    dom: *mut DomWorld,
    /// Let go (`release_realm_call`): its global's identity hash, what its code that still runs is known by.
    released: Option<std::num::NonZeroI32>,
    /// The page it is of: itself when it is an iframe's page the host shows (`lilyjs_new_page`), else the one that made it.
    page: i32,
    /// That page's document (0: the world's own), and what the host's callback is given for it (null: the world's).
    root: u32,
    user: *mut c_void,
}

/// What a realm's DOM functions are made with (`install_dom`): the DOM, and the document of the page they are of (0: the
/// world's own).
struct PageDom {
    dom: *mut DomWorld,
    root: u32,
}

/// The document of the current realm's page (`RealmTag::root`).
fn root_of(scope: &v8::PinScope) -> u32 {
    let w = world(scope);
    if w.realms.is_empty() {
        return 0;
    }
    let (id, _, _) = current_realm(scope);
    w.realm_tags.get((id - 1) as usize).map_or(0, |t| t.root)
}

/// The page realm `id` is of.
fn page_of_realm(w: &World, id: i32) -> i32 {
    w.realm_tags.get((id - 1) as usize).map_or(0, |t| t.page)
}

/// What the host's callback is given for page `page`.
fn user_of(w: &World, page: i32) -> *mut c_void {
    w.realm_tags.get((page - 1) as usize).map(|t| t.user).filter(|u| !u.is_null()).unwrap_or(w.user)
}

/// The current context's realm: (id, kind, its own DOM or null); 0 for the main one, found by the context's identity.
fn current_realm(scope: &v8::PinScope) -> (i32, i32, *mut DomWorld) {
    let w = world(scope);
    if w.realms.is_empty() {
        return (0, w.main_kind, std::ptr::null_mut());
    }
    let current = scope.get_current_context();
    if w.context.as_ref().is_some_and(|c| v8::Local::new(scope, c) == current) {
        return (0, w.main_kind, std::ptr::null_mut());
    }
    for (i, r) in w.realms.iter().enumerate() {
        if let Some(r) = r
            && v8::Local::new(scope, r) == current
        {
            let t = w.realm_tags.get(i).copied().unwrap_or(RealmTag { kind: 1, dom: std::ptr::null_mut(), released: None, page: 0, root: 0, user: std::ptr::null_mut() });
            return (i as i32 + 1, t.kind, t.dom);
        }
    }
    // A realm let go whose code runs on (a page keeps an iframe's window after the iframe went): known by its global's
    // identity hash. Any other context is none of the page's own: an iframe's realm, never the page's.
    let hash = current.global(scope).get_identity_hash();
    if let Some(i) = w.realm_tags.iter().position(|t| t.released == Some(hash)) {
        let t = w.realm_tags[i];
        return (i as i32 + 1, t.kind, t.dom);
    }
    (w.realms.len() as i32 + 1, crate::trust::REALM_FRAME, std::ptr::null_mut())
}

/// Stops a script that runs past its entry's deadline (`lilyjs_set_budget`): a thread waits until its own has had its budget of a
/// processor's time, and asks V8 to terminate the execution.
struct Watchdog {
    state: Mutex<WatchState>,
    wake: Condvar,
    /// Told to stop from another thread (`lilyjs_interrupt`: a worker terminated): its scripts stay terminated.
    stop: std::sync::atomic::AtomicBool,
    /// When its own thread first saw that, in microseconds of its processor time (0: not yet): `told_to_end`.
    stop_seen: std::sync::atomic::AtomicU64,
    handle: v8::IsolateHandle,
}

struct WatchState {
    armed: bool,
    /// On the clock of the scripts of `thread` (dom/mod.rs, `scripts_now`), the one that entered the world.
    deadline: Option<Duration>,
    thread: Option<crate::cputime::Thread>,
    fired: bool,
    quit: bool,
    /// The native operations' deadline when the world was entered (another world's around it on this thread), put back
    /// when it is left.
    outer_native: Option<Duration>,
    /// Its script waits for the user (`stand_by`): not stopped meanwhile; and what such waits took on its thread, which its
    /// deadline does not count (dom/mod.rs, `scripts_now`).
    held: bool,
    put_off: Duration,
    /// The budget of the entry (ms), for what is told of it.
    budget: u32,
    /// The world whose memory is checked while a script runs (a world with a limit), and when next.
    memory: Option<usize>,
    next_check: Instant,
    /// How many native functions `thread` is in (`NATIVE`), while it is armed.
    native: Option<usize>,
    /// V8 was told to stop its script, and since when (the processor's time of `thread`): what is left is the last resort.
    told: Option<Told>,
    /// Asked for, not done yet: V8 runs the interrupts asked for while it runs one before the script goes on or ends, so a
    /// check longer than MEMORY_CHECK had the next one after it, for ever, and the script was never stopped.
    checking: bool,
}

/// V8 told to stop a script that passed one of its limits.
#[derive(Clone, Copy)]
struct Told {
    /// Its thread's processor time then, put off by what native functions and the host had of it since (`InNative`): V8 stops nothing
    /// while they work, a layout of a huge page or a large picture drawn, and they come back.
    at: Duration,
    /// That time when it was last looked at.
    seen: Duration,
    why: crate::Passed,
    /// It asked for a gigabyte more since: it does not stop.
    goes_on: bool,
}

thread_local! {
    /// How many native functions this thread is in, one under the other, the scripts they call aside: written by it, read by its
    /// watchdogs.
    static NATIVE: std::sync::atomic::AtomicU32 = const { std::sync::atomic::AtomicU32::new(0) };
}

/// A native function a script called, or the host, from its entry to its end (`guarded!`): its time is not the script's.
pub(crate) struct InNative;

impl InNative {
    #[inline]
    pub(crate) fn enter() -> InNative {
        NATIVE.with(|n| n.store(n.load(Ordering::Relaxed) + 1, Ordering::Relaxed));
        InNative
    }

    /// A script begins on this thread, in those it may be under: how many they were, to be put back at its end.
    fn aside() -> u32 {
        NATIVE.with(|n| n.swap(0, Ordering::Relaxed))
    }

    fn back(were: u32) {
        NATIVE.with(|n| n.store(were, Ordering::Relaxed));
    }
}

/// A script of the page's that a native function runs (one of its elements' as it loads, a module, its microtasks): its time is the
/// script's again, until it comes back.
struct InScript(u32);

impl InScript {
    fn enter() -> InScript {
        InScript(InNative::aside())
    }
}

impl Drop for InScript {
    fn drop(&mut self) {
        InNative::back(self.0);
    }
}

impl Drop for InNative {
    fn drop(&mut self) {
        NATIVE.with(|n| n.store(n.load(Ordering::Relaxed).saturating_sub(1), Ordering::Relaxed));
    }
}

/// How long V8 has, of its thread's processor time, to stop a script it was told to stop: it does so within a few milliseconds. Past
/// it, the script does not look (an endless loop that V8's last optimizer unrolled), and nothing but its process's end stops it.
const TO_STOP: Duration = Duration::from_secs(2);

/// How often it is looked at meanwhile, for whose its time is.
const TO_LOOK: Duration = Duration::from_millis(20);

thread_local! {
    /// The watchdogs of the worlds entered on this thread, the innermost last.
    static ARMED: std::cell::RefCell<Vec<Arc<Watchdog>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Their scripts wait for the user from now on, or no longer (lib.rs, `waiting`).
pub(crate) fn stand_by(on: bool) {
    ARMED.with(|armed| {
        for dog in armed.borrow().iter() {
            let mut s = dog.state.lock().unwrap();
            (s.held, s.put_off) = (on, crate::dom::put_off());
            dog.wake.notify_one();
        }
    });
}

/// How often a running script's world has its memory checked.
const MEMORY_CHECK: Duration = Duration::from_millis(20);

impl Watchdog {
    fn start(handle: v8::IsolateHandle) -> Arc<Watchdog> {
        let state = WatchState { armed: false, deadline: None, thread: None, fired: false, quit: false, outer_native: None, held: false, put_off: Duration::ZERO, budget: 0, native: None, told: None, memory: None, next_check: Instant::now(), checking: false };
        let dog = Arc::new(Watchdog {
            state: Mutex::new(state),
            wake: Condvar::new(),
            stop: std::sync::atomic::AtomicBool::new(false),
            stop_seen: std::sync::atomic::AtomicU64::new(0),
            handle: handle.clone(),
        });
        let d = dog.clone();
        std::thread::spawn(move || {
            let mut s = d.state.lock().unwrap();
            loop {
                if s.quit {
                    return;
                }
                if !s.armed {
                    s = d.wake.wait(s).unwrap();
                    continue;
                }
                let now = Instant::now();
                // The last resort: its script was told to stop and runs still. (None where the process is not its host's to end.)
                let had = s.thread.as_ref().and_then(crate::cputime::Thread::time).unwrap_or_default();
                // SAFETY: of the thread that runs its script, which disarms this, under the lock held here, before it ends.
                let in_native = s.native.is_some_and(|n| unsafe { &*(n as *const std::sync::atomic::AtomicU32) }.load(Ordering::Relaxed) > 0);
                if let Some(told) = &mut s.told {
                    if in_native {
                        told.at += had.saturating_sub(told.seen);
                    }
                    told.seen = had;
                }
                if let Some(told) = s.told.filter(|told| told.goes_on || had.saturating_sub(told.at) >= TO_STOP) {
                    s.told = None;
                    drop(s);
                    crate::end_process(told.why);
                    s = d.state.lock().unwrap();
                    continue;
                }
                // What its script has left of its budget; no less time than that on the wall goes by before it is spent. (One that
                // has nearly none and is given nothing to run on is not asked about without end.)
                const LEAST: Duration = Duration::from_millis(4);
                let left = s.deadline.filter(|_| !s.held).map(|at| (at + s.put_off).saturating_sub(had));
                if left == Some(Duration::ZERO) {
                    s.deadline = None;
                    s.fired = true;
                    s.told = s.told.or(Some(Told { at: had, seen: had, why: crate::Passed::Time(s.budget), goes_on: false }));
                    handle.terminate_execution();
                    continue;
                }
                let mut wait = left.map(|left| left.max(LEAST));
                if s.told.is_some() {
                    wait = Some(wait.map_or(TO_LOOK, |w| w.min(TO_LOOK)));
                }
                if let Some(world) = s.memory.filter(|_| !s.checking) {
                    if now >= s.next_check {
                        s.checking = true;
                        // The check runs on the world's thread, between two steps of its script.
                        handle.request_interrupt(memory_interrupt, world as *mut c_void);
                    } else {
                        let until = s.next_check - now;
                        wait = Some(wait.map_or(until, |w| w.min(until)));
                    }
                }
                s = match wait {
                    None => d.wake.wait(s).unwrap(),
                    Some(t) => d.wake.wait_timeout(s, t).unwrap().0,
                };
            }
        });
        dog
    }

    fn arm(self: &Arc<Self>, budget: u32) {
        ARMED.with(|a| a.borrow_mut().push(self.clone()));
        let mut s = self.state.lock().unwrap();
        s.put_off = crate::dom::put_off();
        s.armed = true;
        s.fired = false;
        (s.told, s.budget) = (None, budget);
        s.thread = Some(crate::cputime::Thread::current());
        s.native = Some(NATIVE.with(|n| n as *const std::sync::atomic::AtomicU32 as usize));
        // No later than a world entered around this one on this thread (lilyjs.c's enter does the same; the audit's
        // counter-check of 2026-11-26, a weak point: the innermost world's budget replaced the outer one's).
        let outer = crate::dom::native_deadline();
        s.deadline = crate::dom::earliest((budget > 0).then(|| crate::dom::scripts_now() + Duration::from_millis(budget as u64)), outer);
        s.outer_native = outer;
        s.next_check = Instant::now() + MEMORY_CHECK;
        crate::dom::set_native_deadline(s.deadline);
        self.wake.notify_one();
    }

    /// A check of the memory is done: the next one, a while from now.
    fn checked(&self) {
        let mut s = self.state.lock().unwrap();
        s.checking = false;
        s.next_check = Instant::now() + MEMORY_CHECK;
        self.wake.notify_one();
    }

    /// The world to check the memory of while it runs.
    fn watch_memory(&self, world: *mut World) {
        self.state.lock().unwrap().memory = Some(world as usize);
    }

    /// Disarmed; whether it fired.
    fn disarm(self: &Arc<Self>) -> bool {
        ARMED.with(|a| a.borrow_mut().retain(|d| !Arc::ptr_eq(d, self)));
        let mut s = self.state.lock().unwrap();
        s.armed = false;
        s.deadline = None;
        (s.told, s.native) = (None, None);
        crate::dom::set_native_deadline(s.outer_native.take());
        std::mem::take(&mut s.fired)
    }

    fn fired(&self) -> bool {
        self.state.lock().unwrap().fired
    }

    /// Its script, on this thread, passed its memory limit (bytes) and V8 is told to stop it; `goes_on`: it was before.
    fn told_for_memory(&self, limit: usize, goes_on: bool) {
        let mut s = self.state.lock().unwrap();
        if s.armed {
            let (at, seen) = s.told.map_or_else(|| (crate::cputime::now(), crate::cputime::now()), |told| (told.at, told.seen));
            s.told = Some(Told { at, seen, why: crate::Passed::Memory(limit), goes_on });
            self.wake.notify_one();
        }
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

/// What the world holds: its JS heap in use, what lies outside it that V8 counts (ArrayBuffers) and what it reserved for
/// WebAssembly (V8 counts none of that).
fn memory_in_use(isolate: &mut v8::Isolate, reserved: usize) -> usize {
    let s = isolate.get_heap_statistics();
    s.used_heap_size().saturating_add(s.external_memory()).saturating_add(reserved)
}

/// What the world's family holds (memory.rs: its page's world and workers, against one limit): what their allocators
/// counted (their ArrayBuffers, this world's among them) and what each last measured of its JS heap and WebAssembly
/// reservations, this world's measured now and published for the others' checks. Without a family, the world's own.
fn family_in_use(isolate: &mut v8::Isolate, w: &World) -> usize {
    let Some(family) = &w.family else { return memory_in_use(isolate, w.wasm_reserved) };
    let own = isolate.get_heap_statistics().used_heap_size().saturating_add(w.wasm_reserved);
    family.publish(w.published.replace(own), own);
    family.in_use()
}

/// The limit the world is held to: its family's, which an iframe's page of the same origin raises while it is there
/// (memory.rs's `join`), a worker's of that page as well; without a family, its own. 0 for none.
fn limit_of(w: &World) -> usize {
    if w.memory_limit == 0 { 0 } else { w.family.as_ref().map_or(w.memory_limit, |f| f.limit()) }
}

/// Whether the world is over its limit, after a full collection and the tasks it posted (the collected objects'
/// reservations given back by src/wasm.js's FinalizationRegistry) if it seemed so.
fn over_limit(isolate: &mut v8::Isolate, w: &World) -> bool {
    let limit = limit_of(w);
    if limit == 0 || family_in_use(isolate, w) <= limit {
        return false;
    }
    isolate.low_memory_notification();
    if let Some(platform) = PLATFORM.get() {
        while v8::Platform::pump_message_loop(platform, isolate, false) {}
    }
    family_in_use(isolate, w) > limit
}

fn out_of_memory_text(limit: usize) -> String {
    format!(
        "out of memory: the world passed its memory limit of {} MB (LFJS_MEMORY_MB); its scripts are stopped for good (the host frees the world)",
        limit >> 20
    )
}

/// The watchdog's memory check, on the world's thread while a script runs: over the limit, the script is stopped.
unsafe extern "C" fn memory_interrupt(_isolate: v8::UnsafeRawIsolatePtr, data: *mut c_void) {
    // SAFETY: the world outlives its isolate, which runs this only while it executes the world's script.
    let w = unsafe { &mut *(data as *mut World) };
    check_memory(w);
    w.watchdog.checked();
}

fn check_memory(w: &mut World) {
    if w.depth == 0 || w.locker.is_none() {
        return;
    }
    let limit = limit_of(w);
    if limit == 0 {
        return;
    }
    let isolate = isolate_of(w);
    if family_in_use(isolate, w) <= limit {
        return;
    }
    // (garbage first: a script that let go of what it made is not stopped for it)
    isolate.low_memory_notification();
    if family_in_use(isolate, w) > limit {
        w.watchdog.told_for_memory(limit, false);
        w.out_of_memory = true;
        isolate.terminate_execution();
    }
}

/// A break in the world's script, on its thread (`lilyjs_ask_turn`): the host's, which enters no script in it.
unsafe extern "C" fn turn_interrupt(_isolate: v8::UnsafeRawIsolatePtr, data: *mut c_void) {
    // SAFETY: as `memory_interrupt`'s.
    let w = unsafe { &mut *(data as *mut World) };
    let Some(host) = w.host.filter(|_| w.depth > 0 && w.locker.is_some()) else { return };
    const OP: &[u8] = b"held.turn";
    let (result, calling) = (w.result.take(), std::mem::replace(&mut w.calling, (0, w.main_kind)));
    let (user, me) = (user_of(w, w.page), w as *mut World as *mut Lfjs);
    w.in_host += 1;
    // SAFETY: the host's callback, as `host_call` calls it.
    unsafe { host(user, me, OP.as_ptr().cast(), OP.len(), c"".as_ptr(), 0) };
    // SAFETY: as above.
    let w = unsafe { &mut *(data as *mut World) };
    w.in_host -= 1;
    (w.result, w.calling) = (result, calling);
}

/// V8's heap is near the world's limit. V8 ends the process unless the limit goes up, so it always does, by more than
/// any one object can take (an array or a string of 1 GB at most), and the script is stopped: the world is finished.
/// The one exception is V8's last-resort collection for an ArrayBuffer the world's allocator just refused: the heap is
/// not what ran out, the script goes on and gets its RangeError (the limit is given back when the entry ends).
unsafe extern "C" fn near_heap_limit(data: *mut c_void, current: usize, _initial: usize) -> usize {
    // SAFETY: as above; V8 calls this on the world's thread.
    let w = unsafe { &mut *(data as *mut World) };
    let for_a_buffer = w.buffers.as_ref().is_some_and(|b| b.refused.swap(false, Ordering::Relaxed));
    // The heap's own limit is under the world's (it starts a few MB under it; a site's grant raised the world's, memory.rs), which
    // the script has not passed: it goes on, and the world's own check stops it past its limit (`check_memory`, every 20 ms). With
    // room for what it asks for now, three times the limit (said where the limit is, lfjs_new): V8 asks once, then ends the process if
    // that is not enough. One object may ask for twice what it has: the table of a Map or of an object of many names, which doubles,
    // the old one kept meanwhile (a page of 64 MB ended its program so, twelve times of eighteen).
    if !for_a_buffer && current < w.memory_limit && w.locker.is_some() {
        let heap = isolate_of(w).get_heap_statistics();
        if heap.used_heap_size() < w.memory_limit {
            return w.memory_limit.saturating_mul(3).max(heap.total_heap_size().saturating_add(1 << 20));
        }
    }
    if for_a_buffer {
        w.heap_raised = true;
    } else {
        // (Asked again: it has taken the gigabyte it was given to stop in. `out_of_memory` alone does not say so: the world's own
        // check sets it too.)
        let again = std::mem::replace(&mut w.last_room, true);
        w.watchdog.told_for_memory(limit_of(w), again);
        w.out_of_memory = true;
        w.watchdog_handle.terminate_execution();
    }
    current.saturating_add(current.max(1 << 30))
}

/// V8 is about to end the process: one object asks for more than what is left under its limit (the table of an object with many names,
/// which doubles), and it does not ask for more room before. Told as the last resort is, where the process is its host's to end; V8
/// ends it otherwise, as before.
unsafe extern "C" fn out_of_heap(_location: *const std::ffi::c_char, _details: &v8::OomDetails) {
    // (The world entered last on this thread: V8 makes nothing outside one.)
    let world = ARMED.with(|armed| armed.try_borrow().ok().and_then(|armed| armed.last().and_then(|dog| dog.state.try_lock().ok().and_then(|s| s.memory))));
    // SAFETY: a world that runs its script on this thread.
    let limit = world.map_or(0, |w| limit_of(unsafe { &*(w as *const World) }));
    crate::end_process(crate::Passed::Memory(limit));
}

/// A world without a limit of its own (a page of the browser) comes near V8's, 1.4 GB on a 64-bit computer: Chromium gives
/// a page half the computer's memory, 4 GB at most. It gets as much here, and only here, so that a page that needs less has
/// its garbage collected as often as before. Past it V8 ends the process, as in Chromium.
unsafe extern "C" fn near_default_heap_limit(_: *mut c_void, current: usize, _initial: usize) -> usize {
    current.max(v8::CreateParams::default().heap_limits_from_system_memory(physical_memory(), 0).max_old_generation_size_in_bytes())
}

/// The computer's memory in bytes, 0 when unknown (the least Chromium gives is then 256 MB: the limit stays V8's).
#[cfg(unix)]
fn physical_memory() -> u64 {
    // SAFETY: two readings of the system's own figures; -1 where it has none.
    let (pages, page) = unsafe { (libc::sysconf(libc::_SC_PHYS_PAGES), libc::sysconf(libc::_SC_PAGESIZE)) };
    u64::try_from(pages).unwrap_or(0).saturating_mul(u64::try_from(page).unwrap_or(0))
}

#[cfg(windows)]
fn physical_memory() -> u64 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetPhysicallyInstalledSystemMemory(kilobytes: *mut u64) -> i32;
    }
    let mut kilobytes = 0u64;
    // SAFETY: a writable number.
    if unsafe { GetPhysicallyInstalledSystemMemory(&mut kilobytes) } != 0 { kilobytes.saturating_mul(1024) } else { 0 }
}

/// The ArrayBuffers of a world with a memory limit, counted in its family's (memory.rs: its page's world and workers,
/// against one limit): an allocation that would pass it is refused (V8 collects garbage and tries again, then throws a
/// RangeError).
struct Budget {
    family: Arc<crate::memory::Family>,
    /// An allocation was refused since the near-heap-limit callback last looked (the collection V8 makes then is not
    /// the heap's running out).
    refused: std::sync::atomic::AtomicBool,
}

impl Budget {
    fn take(&self, n: usize) -> bool {
        if self.family.take(n) {
            return true;
        }
        self.refused.store(true, Ordering::Relaxed);
        false
    }

    fn give(&self, n: usize) {
        self.family.give(n);
    }
}

unsafe extern "C" {
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn malloc(size: usize) -> *mut c_void;
    fn free(p: *mut c_void);
}

unsafe extern "C" fn budget_allocate(b: &Budget, n: usize) -> *mut c_void {
    if !b.take(n) {
        return std::ptr::null_mut();
    }
    let p = unsafe { calloc(n.max(1), 1) };
    if p.is_null() {
        b.give(n);
    }
    p
}

unsafe extern "C" fn budget_allocate_uninitialized(b: &Budget, n: usize) -> *mut c_void {
    if !b.take(n) {
        return std::ptr::null_mut();
    }
    let p = unsafe { malloc(n.max(1)) };
    if p.is_null() {
        b.give(n);
    }
    p
}

unsafe extern "C" fn budget_free(b: &Budget, p: *mut c_void, n: usize) {
    unsafe { free(p) };
    b.give(n);
}

unsafe extern "C" fn budget_drop(b: *const Budget) {
    drop(unsafe { Arc::from_raw(b) });
}

static BUDGET_ALLOCATOR: v8::RustAllocatorVtable<Budget> = v8::RustAllocatorVtable {
    allocate: budget_allocate,
    allocate_uninitialized: budget_allocate_uninitialized,
    free: budget_free,
    drop: budget_drop,
};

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
        let mut locker = self.locker.take().unwrap_or_else(|| unsafe { std::mem::transmute(self.isolate.lock()) });
        // (Its watchdog goes before its isolate, which is asked nothing of it from here on.)
        locker.remove_gc_epilogue_callback(told_to_end, Arc::as_ptr(&self.watchdog) as *mut c_void);
        self.wasm_tracked.clear();
        self.wasm_clone.clear();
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

/// The platform, once V8 is initialized (src/node runs its isolates' foreground tasks on it).
pub(crate) fn platform() -> Option<&'static v8::SharedRef<v8::Platform>> {
    PLATFORM.get()
}

pub(crate) fn initialize() {
    INIT.call_once(|| {
        // A loop its last optimizer unrolls loses the check by which a script is stopped (V8 15.2): one that makes an array of a
        // thousand, or sorts one, at each turn went on for ever, past its budget and its memory.
        v8::V8::set_flags_from_string("--no-turboshaft-loop-unrolling");
        // LFJS_V8_FLAGS: V8's own flags, for measuring (`--max-semi-space-size=4 --optimize-for-size`, ...).
        if let Some(flags) = std::env::var("LFJS_V8_FLAGS").ok().filter(|f| !f.trim().is_empty()) {
            v8::V8::set_flags_from_string(&flags);
        }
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
        let stack_size = w.stack_size;
        limit_stack(isolate_of(w), stack_size);
    }
    w.native_around.push(InNative::aside());
    w.depth += 1;
}

/// Leaves an entry: (whether the budget or the memory limit stopped it, whether the memory limit did: the entry is
/// then reported stopped even if its script got to its end before the stop took).
fn leave(w: &mut World) -> (bool, bool) {
    InNative::back(w.native_around.pop().unwrap_or(0));
    w.depth -= 1;
    if w.depth > 0 {
        return (w.watchdog.fired(), false);
    }
    if let Some(p) = &w.profile {
        p.running(false);
    }
    let fired = w.watchdog.disarm();
    let out_of_memory = std::mem::take(&mut w.out_of_memory);
    let heap_raised = std::mem::take(&mut w.heap_raised);
    if out_of_memory {
        // Finished: nothing of the page runs again (its memory comes back when the host frees the world).
        w.dead = true;
    }
    if let Some(b) = &w.buffers {
        b.refused.store(false, Ordering::Relaxed);
    }
    let data = w as *mut World as *mut c_void;
    let limit = w.memory_limit;
    if let Some(locker) = w.locker.as_mut() {
        // (Stopped from another thread: it stays terminated.)
        if (fired || out_of_memory) && !w.watchdog.stopped() {
            locker.cancel_terminate_execution();
        }
        if heap_raised && !out_of_memory {
            // The heap limit back to the world's (V8's lowest above what is alive).
            locker.remove_near_heap_limit_callback(near_heap_limit, limit);
            locker.add_near_heap_limit_callback(near_heap_limit, data);
        }
    }
    w.locker = None;
    (fired || out_of_memory, out_of_memory)
}

fn set_text(buffer: &mut Vec<u8>, text: &[u8]) {
    buffer.clear();
    buffer.extend_from_slice(text);
    buffer.push(0);
}

fn utf8<'s>(scope: &v8::PinScope<'s, '_>, text: &[u8]) -> v8::Local<'s, v8::String> {
    v8::String::new_from_utf8(scope, text, v8::NewStringType::Normal).unwrap_or_else(|| v8::String::empty(scope))
}

/// A script's or a module's source (UTF-8) as V8 is given it: Latin-1 with its characters above U+00FF escaped where an
/// escape means the same (latin1.rs), so that V8 keeps it one byte a character for as long as the page lives instead of
/// two (VsCompiled's workbench: 59 MB -> 29.5 MB); as it is otherwise, or with LFJS_ESCAPE_SOURCES=0. With the Latin-1
/// bytes when it was escaped: the code cache is keyed by the text compiled (a bridge that does not escape, sharing the
/// cache's folder, then has files of its own instead of having each other's refused by V8).
///
/// A big one (code_cache::MIN_MAPPED), Latin-1 so or ASCII already, is not copied into the heap at all: V8 reads
/// it from its file in the code cache's folder, mapped (code_cache::mapped_source), pages the system does not count in
/// the process's footprint; one that may not be `kept` (None: code_cache::may_keep) from a file without a name.
pub(crate) fn source_text<'s>(scope: &v8::PinScope<'s, '_>, text: &[u8], kept: Option<crate::code_cache::Site>) -> (v8::Local<'s, v8::String>, Option<Vec<u8>>) {
    source_with_hint(scope, text, None, kept)
}

fn source_with_hint<'s>(scope: &v8::PinScope<'s, '_>, text: &[u8], _name_hash: Option<u64>, _kept: Option<crate::code_cache::Site>) -> (v8::Local<'s, v8::String>, Option<Vec<u8>>) {
    static ESCAPE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let latin1 = if *ESCAPE.get_or_init(|| std::env::var("LFJS_ESCAPE_SOURCES").map_or(true, |v| v != "0")) {
        crate::latin1::escaped(text)
    } else {
        None
    };
    #[cfg(any(unix, windows))]
    {
        let one_byte = match &latin1 {
            Some(l) => Some(l.as_slice()),
            None => (text.len() >= crate::code_cache::MIN_MAPPED && text.is_ascii()).then_some(text),
        };
        if let Some(bytes) = one_byte
            && let Some(m) = crate::code_cache::mapped_source(engine_tag(), bytes, _name_hash, _kept)
        {
            // SAFETY: `m` is a mapping of `m.length` Latin-1 bytes that stays until V8 calls `unmap` on it, once.
            match unsafe { v8::String::new_external_onebyte_raw(scope, m.address.cast(), m.length, crate::code_cache::unmap) } {
                Some(s) => return (s, latin1),
                // SAFETY: the mapping, which V8 did not take.
                None => unsafe { crate::code_cache::unmap(m.address.cast(), m.length) },
            }
        }
    }
    if let Some(l) = &latin1
        && let Some(s) = v8::String::new_from_one_byte(scope, l, v8::NewStringType::Normal)
    {
        return (s, latin1);
    }
    (utf8(scope, text), None)
}

pub(crate) fn throw_error(scope: &v8::PinScope, message: &str) {
    let m = utf8(scope, message.as_bytes());
    let e = v8::Exception::error(scope, m);
    scope.throw_exception(e);
}

/// After a long native operation (a query, a match, a serialisation, a copy, a parse, a tree's elements): past the
/// scripts' budget it stopped there, and the script is stopped with it, an exception thrown, as dombind.c's
/// STOPPED_AT_BUDGET does under QuickJS. Without it a native walk that stopped at the deadline came back before the
/// watchdog's thread stopped the isolate, and the script went on as if it had finished (the audit of 2026-11-25, E-3:
/// the matcher now stops at once).
fn stopped_at_budget(scope: &v8::PinScope) -> bool {
    if crate::dom::past_budget() {
        throw_error(scope, "interrupted: the script ran past its time budget");
        return true;
    }
    false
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
    let terminated = scope.has_terminated() || w.watchdog.fired() || w.out_of_memory;
    if w.out_of_memory {
        let text = out_of_memory_text(w.memory_limit);
        set_text(&mut w.error, text.as_bytes());
        return LFJS_INTERRUPTED;
    }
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
    let mut arg = if a.is_undefined() || a.is_null() {
        Vec::new()
    } else {
        match a.to_string(scope) {
            Some(s) => s.to_rust_string_lossy(scope).into_bytes(),
            None => return,
        }
    };
    // `__lily_host(op, head, bytes)`: a typed array's bytes after the text, as they are, never made text (a canvas's
    // pixels: 09-host.js's 'canvas.rgba'). lilyjs.c's host_call, the same.
    if args.length() > 2
        && let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(2))
    {
        let at = arg.len();
        // (A picture a texture stands for: its mark alone, the rest is nothing.)
        let mut length = view.byte_length();
        #[cfg(feature = "webgl")]
        if op == "canvas.rgba" {
            let mut start = [0; lilyframe_webgl::shared::MARK];
            let read = view.copy_contents(&mut start);
            if lilyframe_webgl::shared::marked(&start[..read]).is_some() {
                length = read;
            }
        }
        arg.reserve_exact(length);
        let copied = view.copy_contents_uninit(&mut arg.spare_capacity_mut()[..length]);
        // SAFETY: `copied` bytes, `length` at most, written in the room reserved right after the `at` there were.
        unsafe { arg.set_len(at + copied.min(length)) };
    }
    // `__lily_host('net.send', head, [bytes, …])`: a body's pieces, which nobody writes any more, read where they are.
    let mut pieces = None;
    if args.length() > 2
        && let Ok(list) = v8::Local::<v8::Array>::try_from(args.get(2))
    {
        pieces = body_of(scope, list);
        if pieces.is_none() {
            throw_error(scope, "__lily_host(op, head, pieces): not an array of typed arrays");
            return;
        }
    }
    // Which realm asks (lilyjs_calling_realm): known by the context the call comes from, not by the script.
    let (id, kind, _) = current_realm(scope);
    w.body = pieces;
    let saved = w.result.take();
    let saved_calling = w.calling;
    w.calling = (id, kind);
    let page = page_of_realm(w, id);
    let saved_page = std::mem::replace(&mut w.page, page);
    w.in_host += 1;
    let status = match w.host {
        // SAFETY: the host's callback, with its page's user pointer and this world, the strings valid for the call.
        Some(host) => unsafe { host(user_of(w, w.page), w as *mut World as *mut Lfjs, op.as_ptr().cast(), op.len(), arg.as_ptr().cast(), arg.len()) },
        None => 1,
    };
    let w = world(scope);
    w.in_host -= 1;
    (w.calling, w.page) = (saved_calling, saved_page);
    let result = std::mem::replace(&mut w.result, saved);
    let bytes = w.result_bytes.take();
    w.body = None;
    if status != 0 {
        throw_error(scope, result.as_deref().unwrap_or("the host refused the operation"));
        return;
    }
    if let Some(bytes) = bytes {
        unsafe extern "C" fn gone(_bytes: *mut c_void, _length: usize, owner: *mut c_void) {
            // SAFETY: the box given with the store, which goes once, on any thread (the host's `gone` may be called so).
            drop(unsafe { Box::from_raw(owner.cast::<crate::Lent>()) });
        }
        let store = match bytes {
            crate::ResultBytes::Own(bytes) => v8::ArrayBuffer::new_backing_store_from_vec(bytes),
            // SAFETY: the bytes are its own until `gone`.
            crate::ResultBytes::Lent(lent) => unsafe {
                v8::ArrayBuffer::new_backing_store_from_ptr(lent.bytes.cast(), lent.length, gone, Box::into_raw(Box::new(lent)).cast())
            },
        }
        .make_shared();
        rv.set(v8::ArrayBuffer::with_backing_store(scope, &store).into());
    } else if let Some(text) = result {
        rv.set(utf8(scope, text.as_bytes()).into());
    }
}

/// An array's typed arrays as a request's body: their buffers' memory, held until the request has let them go. None:
/// something else is in it.
fn body_of(scope: &mut v8::PinScope, list: v8::Local<v8::Array>) -> Option<crate::net::Body> {
    struct Held(#[allow(dead_code)] v8::SharedRef<v8::BackingStore>);
    // SAFETY: V8 lets a backing store go on any thread (its allocator is told from any too: BUDGET_ALLOCATOR), and
    // nothing of it is read through this.
    unsafe impl Send for Held {}
    unsafe impl Sync for Held {}
    let mut body = crate::net::Body::default();
    let mut last: Option<(*const u8, usize, Arc<Held>)> = None;
    for i in 0..list.length() {
        let view = v8::Local::<v8::ArrayBufferView>::try_from(list.get_index(scope, i)?).ok()?;
        let length = view.byte_length();
        if length == 0 {
            continue;
        }
        // (The store first: a small array's bytes move out of the heap as its buffer is made.)
        let store = view.get_backing_store()?;
        let at = view.data() as *const u8;
        let held = match &last {
            Some((a, l, held)) if (*a, *l) == (at, length) => held.clone(),
            _ => Arc::new(Held(store)),
        };
        // SAFETY: the view's bytes, in the store held; the scripts of the DOM give their own copies, which nobody
        // writes (07-window.js).
        unsafe { body.push(at, length, held.clone()) };
        last = Some((at, length, held));
    }
    Some(body)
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
    let (made_by, _, _) = current_realm(scope);
    let w = world(scope);
    let page = page_of_realm(w, made_by);
    let root = w.realm_tags.get((page - 1) as usize).map_or(0, |t| t.root);
    w.realms.push(Some(v8::Global::new(scope, realm)));
    w.realm_tags.push(RealmTag { kind, dom, released: None, page, root, user: std::ptr::null_mut() });
    w.realms.len() as i32
}

/// `__lily_release_realm(entries)`: an iframe's realm let go once its page is gone (086-frames.js's retire), found by the
/// host entries its DOM registered: the bridge keeps neither its context nor its entries, its WebAssembly cloner or its
/// modules, so that it is freed once nothing of the page holds it. Its code that runs on is still an iframe's realm's
/// (`current_realm`). Nothing for the main realm or a worker's, nor for what is no realm's entries.
fn release_realm_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(entries) = v8::Local::<v8::Object>::try_from(args.get(0)) else { return };
    let w = world(scope);
    let Some(id) = w.entries.iter().position(|e| e.as_ref().is_some_and(|e| v8::Local::new(scope, e) == entries)) else { return };
    if id == 0 || w.realm_tags.get(id - 1).is_none_or(|t| t.kind != crate::trust::REALM_FRAME) {
        return;
    }
    release_realm(scope, id);
}

/// Realm `id` (not the main one) let go by the bridge: `release_realm_call`, `lilyjs_free_page`.
fn release_realm(scope: &mut v8::PinScope, id: usize) {
    let w = world(scope);
    let Some(Some(context)) = w.realms.get(id - 1) else { return };
    let context = v8::Local::new(scope, context);
    w.realm_tags[id - 1].released = Some(context.global(scope).get_identity_hash());
    w.realms[id - 1] = None;
    w.entries[id] = None;
    if let Some(cloner) = w.wasm_clone.get_mut(id) {
        *cloner = None;
    }
    let prefix = format!("{id}\u{0}");
    w.modules.retain(|k, _| !k.starts_with(&prefix));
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

/// `__lily_utf8(s)`: an ArrayBuffer of a string's UTF-8, a lone surrogate as U+FFFD (TextEncoder's encode);
/// `__lily_from_utf8(view)`: the string of a typed array's UTF-8, each invalid sequence as U+FFFD (TextDecoder's decode,
/// neither fatal nor streaming; a byte order mark kept, the script drops it). A script loop costs a page some 50 ns a
/// byte and a string or array as large again: VS Code decodes every file it reads with TextDecoder, and a Blob of a
/// worker's 1.6 MB bootstrap was encoded and decoded so on the page's thread.
fn utf8_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Some(s) = args.get(0).to_string(scope) else { return };
    let mut bytes = vec![0u8; s.utf8_length(scope)];
    let written = s.write_utf8_v2(scope, &mut bytes, v8::WriteFlags::kReplaceInvalidUtf8, None);
    bytes.truncate(written);
    let store = v8::ArrayBuffer::new_backing_store_from_vec(bytes).make_shared();
    rv.set(v8::ArrayBuffer::with_backing_store(scope, &store).into());
}

fn from_utf8_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(0)) else {
        let m = utf8(scope, b"__lily_from_utf8: not a typed array");
        let e = v8::Exception::type_error(scope, m);
        scope.throw_exception(e);
        return;
    };
    let mut bytes = vec![0u8; view.byte_length()];
    view.copy_contents(&mut bytes);
    // (A string past V8's longest is an exception, as the script's loop would have met.)
    match v8::String::new_from_utf8(scope, &bytes, v8::NewStringType::Normal) {
        Some(s) => rv.set(s.into()),
        None => {
            let m = utf8(scope, b"__lily_from_utf8: the text is longer than a string can be");
            let e = v8::Exception::range_error(scope, m);
            scope.throw_exception(e);
        }
    }
}

fn base64_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(0)) else {
        let m = utf8(scope, b"__lily_base64: not a typed array");
        let e = v8::Exception::type_error(scope, m);
        scope.throw_exception(e);
        return;
    };
    let len = view.byte_length();
    if len == 0 {
        if let Some(s) = v8::String::new_from_one_byte(scope, b"", v8::NewStringType::Normal) {
            rv.set(s.into());
        }
        return;
    }
    let mut bytes = vec![0u8; len];
    view.copy_contents(&mut bytes);
    let mut out = vec![0u8; len.div_ceil(3) * 4];
    let main = len - (len % 3);
    let (mut i, mut o) = (0usize, 0usize);
    while i < main {
        let v = ((bytes[i] as u32) << 16) | ((bytes[i + 1] as u32) << 8) | (bytes[i + 2] as u32);
        out[o] = B64[((v >> 18) & 63) as usize];
        out[o + 1] = B64[((v >> 12) & 63) as usize];
        out[o + 2] = B64[((v >> 6) & 63) as usize];
        out[o + 3] = B64[(v & 63) as usize];
        i += 3;
        o += 4;
    }
    if main < len {
        let a = bytes[main] as u32;
        let b = if main + 1 < len { bytes[main + 1] as u32 } else { 0 };
        let v = (a << 16) | (b << 8);
        out[o] = B64[((v >> 18) & 63) as usize];
        out[o + 1] = B64[((v >> 12) & 63) as usize];
        out[o + 2] = if main + 1 < len { B64[((v >> 6) & 63) as usize] } else { b'=' };
        out[o + 3] = b'=';
    }
    if let Some(s) = v8::String::new_from_one_byte(scope, &out, v8::NewStringType::Normal) {
        rv.set(s.into());
    }
}

/// `__lily_value_kind(v)`: what a value is by its internal type, as V8 itself tells it (v8::Value's brand checks, which
/// run no getter, trap or toString of the page's), for the console's text and an exception's (01-core.js's textOf, as
/// V8's own V8ValueStringBuilder and Object::NoSideEffectsToString tell them apart). lilyjs.c's value_kind_call, the
/// same names.
fn value_kind_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let v = args.get(0);
    let kind: &[u8] = if !v.is_object() {
        b"primitive"
    } else if v.is_proxy() {
        b"proxy"
    } else if v.is_native_error() {
        b"error"
    } else if v.is_array() {
        b"array"
    } else if v.is_function() {
        b"function"
    } else if v.is_date() {
        b"date"
    } else if v.is_reg_exp() {
        b"regexp"
    } else if v.is_arguments_object() {
        b"arguments"
    } else if v.is_number_object() {
        b"number"
    } else if v.is_string_object() {
        b"string"
    } else if v.is_boolean_object() {
        b"boolean"
    } else if v.is_symbol_object() {
        b"symbol"
    } else if v.is_big_int_object() {
        b"bigint"
    } else {
        b"object"
    };
    rv.set(utf8(scope, kind).into());
}

/// `__lily_error_where(error)`: where a native error was made, `[file, line, column]` (1-based), from the stack V8
/// captured as it was made (v8::Exception::CreateMessage, what V8 builds an uncaught exception's message from: no
/// `stack` getter, no Error.prepareStackTrace runs); nothing for what is not a native error. The location of an
/// ErrorEvent (05-events.js's reportException), as Blink takes it from that message.
fn error_where_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let e = args.get(0);
    if !e.is_native_error() {
        return;
    }
    let message = v8::Exception::create_message(scope, e);
    let Some(line) = message.get_line_number(scope) else { return };
    let column = message.get_start_column() + 1;
    let file: v8::Local<v8::Value> = match message.get_script_resource_name(scope) {
        Some(name) if name.is_string() => name,
        _ => utf8(scope, b"").into(),
    };
    let line = v8::Number::new(scope, line as f64);
    let column = v8::Number::new(scope, column as f64);
    let place = v8::Array::new_with_elements(scope, &[file, line.into(), column.into()]);
    rv.set(place.into());
}

/// Whether the console's text is the developer's detailed one (LFJS_CONSOLE_DETAIL set, and not "0"; 07-window.js):
/// told to every realm of every world as it is made (`__lily_console_detail`).
fn console_detail() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LFJS_CONSOLE_DETAIL").is_ok_and(|v| !v.trim().is_empty() && v.trim() != "0"))
}

/// A big script's text given as a string (a worker's, `importScripts`'): compiled as the page's own sources are
/// (source_text: one byte a character, from its mapped file), so that V8 keeps no copy of it in the heap for as long as
/// the script lives, and the caller's string can go. VS Code's editor and TextMate workers held their sources as 6.6 and
/// 6.9 MB of large objects. As it is when it is smaller than code_cache::MIN_MAPPED, external already, or holds a lone
/// surrogate (which UTF-8, source_text's input, cannot carry).
fn big_source<'s>(scope: &v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, kept: Option<crate::code_cache::Site>) -> v8::Local<'s, v8::String> {
    if code.length() < crate::code_cache::MIN_MAPPED || code.is_external() {
        return code;
    }
    let mut units = vec![0u16; code.length()];
    code.write_v2(scope, 0, &mut units, v8::WriteFlags::empty());
    match String::from_utf16(&units) {
        Ok(text) => source_text(scope, text.as_bytes(), kept).0,
        Err(_) => code,
    }
}

fn eval_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    if args.length() < 1 {
        throw_error(scope, "__lily_eval(code, filename, module, asked): no code");
        return;
    }
    let Some(code) = args.get(0).to_string(scope) else { return };
    let name = if args.length() > 1 && !args.get(1).is_undefined() { args.get(1).to_rust_string_lossy(scope) } else { "<script>".into() };
    let module = args.length() > 2 && args.get(2).boolean_value(scope);
    // (What the host was asked for, when the script is not named so: a relative `src`.)
    let kept = if args.length() > 3 && args.get(3).is_string() {
        crate::code_cache::may_keep(&args.get(3).to_rust_string_lossy(scope))
    } else {
        crate::code_cache::may_keep(&name)
    };
    let code = big_source(scope, code, kept);
    if let Some(value) = evaluate(scope, code, &name, module, kept) {
        rv.set(value);
    }
}

/// V8's word of a promise rejected with no handler, or handled after that: told to the DOM of the promise's own realm
/// (its `__lily_rejection` entry, 05-events.js), which makes the page's `unhandledrejection` and `rejectionhandled`.
extern "C" fn promise_reject(message: v8::PromiseRejectMessage) {
    let handled = match message.get_event() {
        v8::PromiseRejectEvent::PromiseRejectWithNoHandler => false,
        v8::PromiseRejectEvent::PromiseHandlerAddedAfterReject => true,
        _ => return,
    };
    let promise = message.get_promise();
    let value = message.get_value();
    v8::callback_scope!(unsafe scope, &message);
    v8::scope!(let scope, scope);
    let value = value.unwrap_or_else(|| if handled { promise.result(scope) } else { v8::undefined(scope).into() });
    tell_rejection(scope, promise, value, handled);
}

fn tell_rejection(scope: &mut v8::PinScope, promise: v8::Local<v8::Promise>, value: v8::Local<v8::Value>, handled: bool) {
    let Some(f) = global_function(scope, "__lily_rejection") else { return };
    v8::tc_scope!(let tc, scope);
    let this = v8::undefined(tc);
    let handled = v8::Boolean::new(tc, handled);
    let _script = InScript::enter();
    let _ = f.call(tc, this.into(), &[promise.into(), value, handled.into()]);
}

fn microtasks_call(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let _script = InScript::enter();
    scope.perform_microtask_checkpoint();
}

fn new_realm_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let w = world(scope);
    if w.dom.is_null() {
        throw_error(scope, "this world has no DOM for a realm");
        return;
    }
    let (main, parent, shared) = (v8::Local::new(scope, args.get(0)), v8::Local::new(scope, args.get(1)), v8::Local::new(scope, args.get(2)));
    let secure = args.length() > 3 && args.get(3).boolean_value(scope);
    let Some((id, global)) = make_realm(scope, None, main, parent, shared, secure) else { return }; // its exception goes on to the caller
    // [its global, its host entries] (lilyjs.c's).
    let entries = entries_of(scope, id);
    let number = v8::Integer::new(scope, id);
    let pair = v8::Array::new_with_elements(scope, &[global.into(), entries, number.into()]);
    rv.set(pair.into());
}

/// A realm of the world's DOM made and its script run in it: an iframe's window that a page's script makes (`page` None),
/// or an iframe's page of the same origin, which the host shows (`page`: what its callback is given for it; its document
/// `main` is that page's). Its id and its global; None with an exception pending.
fn make_realm<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    page: Option<*mut c_void>,
    main: v8::Local<'s, v8::Value>,
    parent: v8::Local<'s, v8::Value>,
    shared: v8::Local<'s, v8::Value>,
    secure: bool,
) -> Option<(i32, v8::Local<'s, v8::Object>)> {
    let token = scope.get_current_context().get_security_token(scope);
    let realm = v8::Context::new(scope, Default::default());
    realm.set_security_token(token);
    let id = tag_realm(scope, realm, if page.is_some() { crate::trust::REALM_MAIN } else { crate::trust::REALM_FRAME }, std::ptr::null_mut());
    if let Some(user) = page {
        let root = main.uint32_value(scope).unwrap_or(0);
        page_shown(world(scope), id, root, user);
    }
    let global = realm.global(scope);
    {
        let scope = &mut v8::ContextScope::new(scope, realm);
        install_globals(scope, false);
        install_dom(scope);
        let g = realm.global(scope);
        if page.is_some() {
            let k = utf8(scope, b"__lily_realm_page");
            let number = v8::Integer::new(scope, id);
            g.set(scope, k.into(), number.into());
        }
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
        let (source, _) = source_text(scope, &crate::DOM_SOURCE.as_bytes()[..crate::DOM_SOURCE.len() - 1], Some(crate::code_cache::EVERY));
        evaluate(scope, source, "lily-dom.js", false, Some(crate::code_cache::EVERY))?;
    }
    Some((id, global))
}

/// Realm `id` is an iframe's page the host shows from now on, of document `root`, its host's callback given `user`.
fn page_shown(w: &mut World, id: i32, root: u32, user: *mut c_void) {
    if let Some(t) = w.realm_tags.get_mut((id - 1) as usize) {
        (t.kind, t.page, t.root, t.user) = (crate::trust::REALM_MAIN, id, root, user);
        unsafe { dom::lfdom_page(w.dom, root, 1) };
        // (What its DOM's functions were made with follows it: `install_dom`.)
        if let Some(Some(given)) = w.page_doms.get_mut((id - 1) as usize) {
            given.root = root;
        }
    }
}

/// An iframe's page of the world's origin, in this world: a realm of its own that the host enters (`lilyjs_enter_page`)
/// and shows as it does the world's page, its callback given `user`. `realm`: 0 to make one, its document asked of the
/// world's DOM (`__lily_new_page`: [the document, the DOM's shared state]); else that of an iframe's window a page's script
/// made (`make_realm`), which the host shows from now on. Its number, 0 when it cannot be made.
pub unsafe fn lilyjs_new_page(js: *mut Lfjs, user: *mut c_void, realm: c_int) -> c_int {
    let mut made = 0;
    let own = unsafe { &mut *(js as *mut World) };
    let page = std::mem::replace(&mut own.page, 0);
    entry(js, |w, tc| {
        if realm > 0 {
            let known = w.realms.get((realm - 1) as usize).is_some_and(Option::is_some);
            if known && w.realm_tags[(realm - 1) as usize].kind == crate::trust::REALM_FRAME
                && let Some(root) = realm_document(tc, realm)
            {
                page_shown(w, realm, root, user);
                made = realm;
            }
            return LFJS_OK;
        }
        let Some(seed) = global_function(tc, "__lily_new_page") else { return LFJS_NO_FUNCTION };
        let undefined = v8::undefined(tc);
        let Some(pair) = seed.call(tc, undefined.into(), &[]).and_then(|p| v8::Local::<v8::Array>::try_from(p).ok()) else { return take_exception(w, tc) };
        let (Some(document), Some(shared)) = (pair.get_index(tc, 0), pair.get_index(tc, 1)) else { return LFJS_EXCEPTION };
        match make_realm(tc, Some(user), document, undefined.into(), shared, false) {
            Some((id, _)) => made = id,
            None => return take_exception(w, tc),
        }
        LFJS_OK
    });
    unsafe { (*(js as *mut World)).page = page };
    made
}

/// The document realm `id` was made with, as its DOM says it (`__lily_document`).
fn realm_document(scope: &mut v8::PinScope, id: i32) -> Option<u32> {
    let entries = world(scope).entries.get(id as usize)?.as_ref()?;
    let entries = v8::Local::new(scope, entries);
    let k = utf8(scope, b"__lily_document");
    let f = v8::Local::<v8::Function>::try_from(entries.get(scope, k.into())?).ok()?;
    let undefined = v8::undefined(scope);
    f.call(scope, undefined.into(), &[])?.uint32_value(scope).filter(|&d| d != 0)
}

/// The page the host's next calls are for (0 the world's own); the one it was in.
pub unsafe fn lilyjs_enter_page(js: *mut Lfjs, page: c_int) -> c_int {
    let w = unsafe { &mut *(js as *mut World) };
    std::mem::replace(&mut w.page, page)
}

/// An iframe's page let go (never the world's own): its realm, which goes once no script holds it, and its document.
pub unsafe fn lilyjs_free_page(js: *mut Lfjs, page: c_int) {
    let root = unsafe { &*(js as *mut World) }.realm_tags.get((page - 1) as usize).filter(|t| t.page == page).map(|t| t.root);
    let Some(root) = root else { return };
    unsafe { (*(js as *mut World)).page = 0 };
    entry(js, |w, tc| {
        release_realm(tc, page as usize);
        unsafe { dom::lfdom_page(w.dom, root, 0) };
        LFJS_OK
    });
    let w = unsafe { &mut *(js as *mut World) };
    let t = &mut w.realm_tags[(page - 1) as usize];
    // (Its code that runs on asks the world's own page.)
    (t.kind, t.page, t.user) = (crate::trust::REALM_FRAME, 0, std::ptr::null_mut());
}

/// The globals a realm's DOM takes (and deletes). (A worker is a world of its own on a thread of its own, made by the
/// bridge: workers.rs; no realm of this world is ever a worker's scope.)
fn install_globals(scope: &mut v8::PinScope, worker: bool) {
    let global = scope.get_current_context().global(scope);
    put_functions!(scope, global, "__lily_host" => host_call, "__lily_eval" => eval_call, "__lily_microtasks" => microtasks_call,
        "__lily_entries" => entries_call,
        "__lily_bytes" => bytes_call, "__lily_binary" => binary_call, "__lily_base64" => base64_call,
        "__lily_utf8" => utf8_call, "__lily_from_utf8" => from_utf8_call,
        "__lily_value_kind" => value_kind_call, "__lily_error_where" => error_where_call);
    if console_detail() {
        let k = utf8(scope, b"__lily_console_detail");
        let on = v8::Boolean::new(scope, true);
        global.set(scope, k.into(), on.into());
    }
    if !worker {
        put_functions!(scope, global, "__lily_new_realm" => new_realm_call, "__lily_release_realm" => release_realm_call);
    }
    install_function_to_string(scope);
    install_wasm(scope);
}

/// The scripts of the bridge's own, by the name they are compiled under: the DOM, WebAssembly's, the media elements',
/// WebGL's. Their functions are the page's built-ins (`function_to_string`).
const BUILTIN_SCRIPTS: &[&str] = &["lily-dom.js", "lily-wasm.js", "lilyframe:media.js", "lilyframe:webgl.js"];

/// The current realm's Function.prototype.toString made `function_to_string`, the engine's own kept as its data (each
/// realm its own: its errors are that realm's).
fn install_function_to_string(scope: &mut v8::PinScope) {
    let global = scope.get_current_context().global(scope);
    let k = utf8(scope, b"Function");
    let Some(function) = global.get(scope, k.into()).and_then(|v| v8::Local::<v8::Object>::try_from(v).ok()) else { return };
    let k = utf8(scope, b"prototype");
    let Some(proto) = function.get(scope, k.into()).and_then(|v| v8::Local::<v8::Object>::try_from(v).ok()) else { return };
    let k = utf8(scope, b"toString");
    let Some(engine) = proto.get(scope, k.into()).filter(|v| v.is_function()) else { return };
    let Some(ours) = v8::Function::builder(guarded!(function_to_string)).data(engine).length(0).constructor_behavior(v8::ConstructorBehavior::Throw).build(scope) else { return };
    ours.set_name(k);
    proto.define_own_property(scope, k.into(), ours.into(), v8::PropertyAttribute::DONT_ENUM);
}

/// Function.prototype.toString: the engine's, except for a function of the bridge's own scripts (the DOM's methods,
/// getters and interfaces, WebGL's, the media elements'), which reads as a built-in, as ECMAScript asks of one (its
/// NativeFunction form) and as Chromium's DOM reads: `function querySelector() { [native code] }`. A page's function
/// is unchanged; nothing is kept per function (its script's id is asked, and the bridge's few kept).
fn function_to_string(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let this = args.this();
    if let Ok(f) = v8::Local::<v8::Function>::try_from(this)
        && builtin_function(scope, f)
    {
        let mut name = f.get_name(scope).to_rust_string_lossy(scope);
        // (A function made anonymous and named after: its own `name`, a getter of the page's never run.)
        if name.is_empty() {
            let k = utf8(scope, b"name");
            if let Some(d) = f.get_own_property_descriptor(scope, k.into()).and_then(|d| v8::Local::<v8::Object>::try_from(d).ok()) {
                let k = utf8(scope, b"value");
                if d.has_own_property(scope, k.into()) == Some(true)
                    && let Some(v) = d.get(scope, k.into()).and_then(|v| v8::Local::<v8::String>::try_from(v).ok())
                {
                    name = v.to_rust_string_lossy(scope);
                }
            }
        }
        if let Some(text) = v8::String::new(scope, &format!("function {name}() {{ [native code] }}")) {
            rv.set(text.into());
        }
        return;
    }
    let Ok(engine) = v8::Local::<v8::Function>::try_from(args.data()) else { return };
    // (Its exception, for a receiver that is no function, goes on to the caller.)
    if let Some(text) = engine.call(scope, this.into(), &[]) {
        rv.set(text);
    }
}

/// Whether `f` is of one of the bridge's own scripts (BUILTIN_SCRIPTS): known by its script's id, else by its script's
/// name, then kept by its id.
fn builtin_function(scope: &mut v8::PinScope, f: v8::Local<v8::Function>) -> bool {
    let id = f.script_id();
    if id <= 0 {
        return false;
    }
    if world(scope).builtin_scripts.contains(&id) {
        return true;
    }
    let Some(name) = f.get_script_origin(scope).resource_name().and_then(|n| v8::Local::<v8::String>::try_from(n).ok()) else { return false };
    let name = name.to_rust_string_lossy(scope);
    if !BUILTIN_SCRIPTS.contains(&name.as_str()) {
        return false;
    }
    world(scope).builtin_scripts.push(id);
    true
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

// ---- WebAssembly (src/wasm.js over V8's own): its natives, given to that script alone. ----

/// What a module may weigh in a world: LFJS_WASM_MODULE_MB (64 MB by default), and at most a quarter of a world's
/// memory limit (its compiled code takes several times its size).
fn wasm_module_bound(memory_limit: usize) -> usize {
    let bound = crate::env_number("LFJS_WASM_MODULE_MB").map_or(64 << 20, |mb| mb.saturating_mul(1 << 20));
    if memory_limit > 0 { bound.min(memory_limit / 4) } else { bound }
}

/// What a module counts for while it lives: its bytes, which V8 keeps, and its code and metadata (three times its bytes).
const MODULE_WEIGHT: usize = 3;

/// How far a new memory may reserve in a world with `room` bytes left: half of it, and no more than its initial size
/// doubled or a sixteenth of the world's limit more than it, whichever is more (so that a few memories share a world
/// rather than the first taking half of all there is). Each memory taking at most half of the room left, the
/// reservations together never pass the limit, no module without a maximum starves the JS heap, and a module that wants
/// to grow further gets a RangeError, as in a browser out of memory. A world without a limit (VsCompiled's,
/// LFJS_MEMORY_MB=0) never comes here: its modules keep their own maximum.
fn clamp_for(w: &World, room: usize) -> crate::wasm::Clamp {
    crate::wasm::Clamp { room: ((room / 2) as u64).max(crate::wasm::PAGE), growth: (w.memory_limit / 16) as u64 }
}

/// src/wasm.js run in the current context, with its natives.
fn install_wasm(scope: &mut v8::PinScope) {
    let code = utf8(scope, include_str!("wasm.js").as_bytes());
    let origin = origin(scope, "lily-wasm.js", false);
    v8::tc_scope!(let tc, scope);
    let Some(script) = v8::Script::compile(tc, code, Some(&origin)) else { return };
    let Some(setup) = script.run(tc) else { return };
    let Ok(setup) = v8::Local::<v8::Function>::try_from(setup) else { return };
    let native = v8::Object::new(tc);
    // LFJS_TRACE_WASM=1: each module's compilation and instantiation on the console, with its time.
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let trace = *TRACE.get_or_init(|| std::env::var_os("LFJS_TRACE_WASM").is_some());
    let limited = world(tc).memory_limit > 0;
    for (name, value) in [(&b"trace"[..], trace), (&b"limited"[..], limited)] {
        let (k, v) = (utf8(tc, name), v8::Boolean::new(tc, value));
        native.set(tc, k.into(), v.into());
    }
    put_functions!(tc, native, "now" => wasm_now, "prepare" => wasm_prepare, "room" => wasm_room, "clampPages" => wasm_clamp_pages,
        "reserveOf" => wasm_reserve_of, "fit" => wasm_fit, "count" => wasm_count, "uncount" => wasm_uncount, "park" => wasm_park,
        "claim" => wasm_claim, "release" => wasm_release, "handOver" => wasm_hand_over);
    let undefined = v8::undefined(tc);
    setup.call(tc, undefined.into(), &[native.into()]);
}

/// The bytes the world may still take (none past its limit); None for a world without a limit.
fn room_of(isolate: &mut v8::Isolate, w: &World) -> Option<usize> {
    (w.memory_limit > 0).then(|| limit_of(w).saturating_sub(family_in_use(isolate, w)))
}

/// prepare(bytes, validateOnly): a copy of the BufferSource's bytes made ready under the world's bounds (src/wasm.rs):
/// [ArrayBuffer, what the module counts for (0 without a limit)], or "Name:message". Its memories' maximum is brought
/// within half of the room left once the module is counted; validateOnly: only the bound on its size.
fn wasm_prepare(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let v = args.get(0);
    let validate_only = args.get(1).is_true();
    let bytes: Option<Vec<u8>> = if let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(v) {
        let mut b = vec![0u8; view.byte_length()];
        let n = view.copy_contents(&mut b);
        b.truncate(n);
        Some(b)
    } else if let Ok(buffer) = v8::Local::<v8::ArrayBuffer>::try_from(v) {
        let n = buffer.byte_length();
        Some(match buffer.data() {
            // SAFETY: the buffer's own bytes, alive during the call; nothing runs meanwhile.
            Some(p) if n > 0 => unsafe { std::slice::from_raw_parts(p.as_ptr() as *const u8, n) }.to_vec(),
            _ => Vec::new(),
        })
    } else {
        None
    };
    let Some(bytes) = bytes else {
        rv.set(utf8(scope, b"TypeError:Argument 0 must be a buffer source").into());
        return;
    };
    let w = world(scope);
    let (mut cost, mut clamp) = (0usize, crate::wasm::Clamp::NONE);
    if !validate_only && let Some(room) = room_of(scope, w) {
        cost = bytes.len().saturating_mul(MODULE_WEIGHT);
        if bytes.len() <= w.wasm_module_bound && cost > room {
            let text = format!(
                "RangeError:Out of memory: the module ({} bytes, counted three times for its code) would pass the world's memory limit ({} bytes left).",
                bytes.len(),
                room
            );
            rv.set(utf8(scope, text.as_bytes()).into());
            return;
        }
        clamp = clamp_for(w, room - cost.min(room));
    }
    match crate::wasm::prepare(&bytes, w.wasm_module_bound, clamp) {
        Ok(p) => {
            let store = v8::ArrayBuffer::new_backing_store_from_vec(p.bytes).make_shared();
            let buffer = v8::ArrayBuffer::with_backing_store(scope, &store);
            let c = v8::Number::new(scope, cost as f64);
            rv.set(v8::Array::new_with_elements(scope, &[buffer.into(), c.into()]).into());
        }
        Err(e) => rv.set(utf8(scope, format!("CompileError:{e}").as_bytes()).into()),
    }
}

/// now(): milliseconds of the machine's clock (the page's clock is the host's, and stands still within a task).
fn wasm_now(_: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    rv.set_double(START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0);
}

/// room(): the bytes the world may still take (-1: no limit). Also __dom.imageRoom(), the room a canvas's cache of
/// decoded images measures its budget by (src/dom/js/0864-canvas.js).
fn wasm_room(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let w = world(scope);
    rv.set_double(room_of(scope, w).map_or(-1.0, |r| r as f64));
}

/// clampPages(initial): the most pages a new memory of `initial` pages may reserve (clamp_for; -1: no limit).
fn wasm_clamp_pages(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let initial = args.get(0).number_value(scope).unwrap_or(0.0);
    let initial = if initial.is_finite() && initial > 0.0 { initial.min(u64::MAX as f64) as u64 } else { 0 };
    let w = world(scope);
    rv.set_double(room_of(scope, w).map_or(-1.0, |r| clamp_for(w, r).pages(initial) as f64));
}

/// reserveOf(module): what an instance of the module reserves (its memories at their maximum); -1 when the argument is
/// not a WebAssembly.Module (a check of its internal slots, not of what the page can change).
fn wasm_reserve_of(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(module) = v8::Local::<v8::WasmModuleObject>::try_from(args.get(0)) else {
        rv.set_double(-1.0);
        return;
    };
    if world(scope).memory_limit == 0 {
        rv.set_double(0.0);
        return;
    }
    let compiled = module.get_compiled_module();
    rv.set_double(crate::wasm::weight(compiled.get_wire_bytes_ref()) as f64);
}

/// fit(module): the module as an instance of it can reserve now: [module, what the instance reserves, what a module
/// made again counts for (0: the same module)]; "Name:message" when nothing fits; undefined for what is not a module
/// (V8 refuses it with its own TypeError). A module whose memories' maximum was brought within half of what the world had
/// when it was compiled may not fit any more (another instance took that room): it is made again from its bytes, its
/// memories' maximum within half of the room left now.
fn wasm_fit(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(module) = v8::Local::<v8::WasmModuleObject>::try_from(args.get(0)) else { return };
    let w = world(scope);
    let compiled = module.get_compiled_module();
    let wire = compiled.get_wire_bytes_ref();
    let reserve = crate::wasm::weight(wire) as usize;
    let room = room_of(scope, w);
    let fits = room.is_none_or(|room| reserve <= room);
    if fits {
        let r = v8::Number::new(scope, if room.is_some() { reserve as f64 } else { 0.0 });
        let zero = v8::Number::new(scope, 0.0);
        rv.set(v8::Array::new_with_elements(scope, &[module.into(), r.into(), zero.into()]).into());
        return;
    }
    let room = room.unwrap_or(0);
    let cost = wire.len().saturating_mul(MODULE_WEIGHT);
    let again = match crate::wasm::prepare(wire, usize::MAX, clamp_for(w, room.saturating_sub(cost))) {
        Ok(p) if (p.reserve as usize).saturating_add(cost) <= room => p,
        Ok(p) => {
            let text = format!(
                "RangeError:Out of memory: an instance would reserve {} bytes of WebAssembly memory, more than the world has left ({} bytes).",
                p.reserve, room
            );
            rv.set(utf8(scope, text.as_bytes()).into());
            return;
        }
        Err(e) => {
            rv.set(utf8(scope, format!("CompileError:{e}").as_bytes()).into());
            return;
        }
    };
    let Some(copy) = v8::WasmModuleObject::compile(scope, &again.bytes) else { return };
    let (r, c) = (v8::Number::new(scope, again.reserve as f64), v8::Number::new(scope, cost as f64));
    rv.set(v8::Array::new_with_elements(scope, &[copy.into(), r.into(), c.into()]).into());
}

/// count(bytes): these bytes reserved in the world's memory until uncount(id), the id returned (src/wasm.js registers
/// the object with a FinalizationRegistry that calls uncount when it is collected).
fn wasm_count(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let bytes = args.get(0).number_value(scope).unwrap_or(0.0);
    if !(bytes.is_finite() && bytes > 0.0) {
        return;
    }
    let bytes = bytes.min(usize::MAX as f64) as usize;
    let w = world(scope);
    let id = w.wasm_next;
    w.wasm_next += 1;
    w.wasm_tracked.insert(id, bytes);
    w.wasm_reserved = w.wasm_reserved.saturating_add(bytes);
    rv.set_double(id as f64);
}

fn wasm_uncount(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = args.get(0).number_value(scope).unwrap_or(0.0) as u64;
    let w = world(scope);
    if let Some(bytes) = w.wasm_tracked.remove(&id) {
        w.wasm_reserved = w.wasm_reserved.saturating_sub(bytes);
    }
}

// ---- A Module's structured clone (audit of lily/wasm-canvas, E7): its compiled code parked natively under a random
// token, which is all the message between two realms carries, and claimed once by the realm that receives it. The two
// realms share no object: the receiving one makes a Module of its own of the same code (V8 shares the compiled code). ----

/// How many modules may wait in a page's worlds to be claimed at once (a message posted to a port that is gone never
/// claims its own).
const MAX_PARKED: usize = 4096;

/// How long a parked module waits for the realm its message goes to (the check of lily/wasm-canvas, N3). A message is
/// taken at the receiving realm's next turn, milliseconds later; one that waits longer goes to a realm that no longer
/// runs (a worker gone wrong), and its modules are forgotten (it is a `messageerror` if it is taken after all).
const PARK_LIFETIME: Duration = Duration::from_secs(120);

#[cfg(test)]
thread_local! {
    /// A test's own lifetime of parked modules (looked at on the thread of the world that forgets them: the test's).
    pub(crate) static PARK_LIFETIME_FOR_TESTS: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

fn park_lifetime() -> Duration {
    #[cfg(test)]
    if let Some(d) = PARK_LIFETIME_FOR_TESTS.with(|c| c.get()) {
        return d;
    }
    PARK_LIFETIME
}

/// A module in transit: its compiled code, what it counts for in the world that parked it, that world's id, and when it
/// was parked.
struct Parked {
    compiled: v8::CompiledWasmModule,
    cost: usize,
    parker: u64,
    at: Instant,
}

// SAFETY: V8's CompiledWasmModule is a shared handle to compiled code made to be shared between the isolates of a process
// (WasmModuleObject::FromCompiledModule in another isolate); nothing else is in it.
unsafe impl Send for Parked {}

/// Modules in transit between the realms of a page's worlds (a structured clone: postMessage to a worker, which runs in a
/// world of its own on its own thread, workers.rs; structuredClone): by the page's hub (ports.rs) and the random token the
/// message carries. Their cost counts in the world that parked them until a realm claims them or they are forgotten
/// (`forget_parked`); when that happens in another world, it is given back to the parker by `TRANSIT_RELEASED` (by hub
/// and world), settled at its next entry, park or claim.
static TRANSIT: std::sync::LazyLock<Mutex<HashMap<(u64, String), Parked>>> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
static TRANSIT_RELEASED: std::sync::LazyLock<Mutex<HashMap<(u64, u64), usize>>> = std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

/// The bridge's ids of this V8 world: its own (World::id) and its page's hub's (ports.rs).
fn transit_ids(w: &mut World) -> (u64, u64) {
    crate::world::World::of(w as *mut World as *mut Lfjs).map_or((0, 0), |b| (b.id, b.slot::<crate::ports::Ports>().hub.id))
}

/// What claims and forgettings in other worlds gave back to this one.
fn settle_released(w: &mut World, id: u64, hub: u64) {
    if let Some(back) = TRANSIT_RELEASED.lock().unwrap_or_else(|e| e.into_inner()).remove(&(hub, id)) {
        w.wasm_reserved = w.wasm_reserved.saturating_sub(back);
    }
}

/// A module in transit taken out of it, and what it was counted for given back to the world that parked it (this one:
/// now; another: when it next settles).
fn unpark(w: &mut World, id: u64, hub: u64, token: &str) -> Option<(v8::CompiledWasmModule, usize)> {
    let Parked { compiled, cost, parker, .. } = TRANSIT.lock().unwrap_or_else(|e| e.into_inner()).remove(&(hub, token.to_string()))?;
    if parker == id {
        w.wasm_reserved = w.wasm_reserved.saturating_sub(cost);
    } else {
        *TRANSIT_RELEASED.lock().unwrap_or_else(|e| e.into_inner()).entry((hub, parker)).or_default() += cost;
    }
    Some((compiled, cost))
}

/// The parked modules no realm will claim forgotten (N3): those of the messages ports.rs dropped (posted to a port whose
/// peer was closed, or waiting for a port that was closed: a worker's world that ends closes its own, a Worker
/// terminated has its page's end closed), and those of the page's worlds that waited past their lifetime. At each entry
/// of the host's in any world of the page, and before a module is parked. (The security audit of 2026-11-25, W2: the
/// modules a terminated worker had posted stayed in transit, counted nowhere, until the page was freed.)
fn forget_parked(w: &mut World) {
    let (id, hub) = transit_ids(w);
    if hub == 0 {
        return;
    }
    settle_released(w, id, hub);
    let js = w as *mut World as *mut Lfjs;
    if let Some(bridge) = crate::world::World::of(js) {
        for token in crate::ports::take_released(bridge.slot::<crate::ports::Ports>()) {
            unpark(w, id, hub, &token);
        }
    }
    let (now, lifetime) = (Instant::now(), park_lifetime());
    let expired: Vec<String> = {
        let transit = TRANSIT.lock().unwrap_or_else(|e| e.into_inner());
        if transit.is_empty() {
            return;
        }
        transit.iter().filter(|((h, _), p)| *h == hub && now.duration_since(p.at) >= lifetime).map(|((_, t), _)| t.clone()).collect()
    };
    for token in expired {
        unpark(w, id, hub, &token);
    }
}

/// A world freed: what was owed to it forgotten; a page's (`page`), the modules still in transit between its worlds
/// and what was owed to any of them too.
pub fn release_wasm_transit(hub: u64, world: u64, page: bool) {
    if page {
        TRANSIT.lock().unwrap_or_else(|e| e.into_inner()).retain(|(h, _), _| *h != hub);
        TRANSIT_RELEASED.lock().unwrap_or_else(|e| e.into_inner()).retain(|(h, _), _| *h != hub);
    } else {
        TRANSIT_RELEASED.lock().unwrap_or_else(|e| e.into_inner()).remove(&(hub, world));
    }
}

/// How many modules wait to be claimed between the worlds of this world's page, and what they are counted for (tests).
#[cfg(test)]
pub(crate) fn parked_modules(js: *mut Lfjs) -> (usize, usize) {
    let (_, hub) = transit_ids(unsafe { &mut *(js as *mut World) });
    let transit = TRANSIT.lock().unwrap();
    let mine = transit.iter().filter(|((h, _), _)| *h == hub);
    (mine.clone().count(), mine.map(|(_, p)| p.cost).sum())
}

/// The bytes a world may still take, as its limit is judged: with its family's (tests).
#[cfg(test)]
pub(crate) fn room(js: *mut Lfjs) -> usize {
    let w = unsafe { &mut *(js as *mut World) };
    let isolate = isolate_of(w);
    let room = room_of(isolate, w).expect("a world with a limit");
    w.locker = None;
    room
}

/// The tokens of the modules waiting to be claimed (tests).
#[cfg(test)]
pub(crate) fn parked_tokens(js: *mut Lfjs) -> Vec<String> {
    let (_, hub) = transit_ids(unsafe { &mut *(js as *mut World) });
    TRANSIT.lock().unwrap().keys().filter(|(h, _)| *h == hub).map(|(_, t)| t.clone()).collect()
}

/// A token no realm can guess: 128 bits of the system's randomness, in hex (the process's random hasher keys and the
/// clock, as ports.rs's ids, should the system refuse).
fn fresh_token() -> String {
    let mut b = [0u8; 16];
    if crate::crypto::fill(&mut b).is_err() {
        use std::hash::{BuildHasher, Hasher};
        for (i, chunk) in b.chunks_mut(8).enumerate() {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_usize(i);
            h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
            chunk.copy_from_slice(&h.finish().to_le_bytes());
        }
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// park(module): the module's compiled code kept for the realm a message goes to: its token; undefined for what is not
/// a WebAssembly.Module (by its internal slots); null when the world refuses (MAX_PARKED waiting, or, in a world with a
/// limit, no room left for it). While it waits it counts in the world as a module does (three times its bytes).
fn wasm_park(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(module) = v8::Local::<v8::WasmModuleObject>::try_from(args.get(0)) else { return };
    let compiled = module.get_compiled_module();
    let w = world(scope);
    forget_parked(w);
    let (id, hub) = transit_ids(w);
    let cost = if w.memory_limit > 0 { compiled.get_wire_bytes_ref().len().saturating_mul(MODULE_WEIGHT) } else { 0 };
    let mut transit = TRANSIT.lock().unwrap_or_else(|e| e.into_inner());
    if transit.keys().filter(|(h, _)| *h == hub).count() >= MAX_PARKED || room_of(scope, w).is_some_and(|room| cost > room) {
        rv.set_null();
        return;
    }
    let token = loop {
        let t = fresh_token();
        if !transit.contains_key(&(hub, t.clone())) {
            break t;
        }
    };
    w.wasm_reserved = w.wasm_reserved.saturating_add(cost);
    transit.insert((hub, token.clone()), Parked { compiled, cost, parker: id, at: Instant::now() });
    drop(transit);
    rv.set(utf8(scope, token.as_bytes()).into());
}

/// claim(token): the module parked under the token as a Module of the current context (the one this function belongs
/// to), forgotten from the world's transit: [module, what it counts for]; undefined for a token that names none (made up,
/// or claimed already).
fn wasm_claim(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let token = args.get(0);
    if !token.is_string() {
        return;
    }
    let token = token.to_rust_string_lossy(scope);
    let w = world(scope);
    let (id, hub) = transit_ids(w);
    settle_released(w, id, hub);
    let Some((compiled, cost)) = unpark(w, id, hub, &token) else { return };
    let Some(copy) = v8::WasmModuleObject::from_compiled_module(scope, &compiled) else { return };
    let c = v8::Number::new(scope, cost as f64);
    rv.set(v8::Array::new_with_elements(scope, &[copy.into(), c.into()]).into());
}

/// release(token): the module parked under the token forgotten (a message that was not sent, or that its realm dropped
/// without reading it).
fn wasm_release(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let token = args.get(0);
    if token.is_string() {
        let token = token.to_rust_string_lossy(scope);
        let w = world(scope);
        let (id, hub) = transit_ids(w);
        unpark(w, id, hub, &token);
    }
}

/// handOver(cloner): what src/wasm.js gives the current realm's DOM to clone modules with (its park and claim), kept the
/// first time; the DOM's script takes it with `__dom.wasm()`, so that it is never on a global a page reads.
fn wasm_hand_over(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(object) = v8::Local::<v8::Object>::try_from(args.get(0)) else { return };
    let (id, _, _) = current_realm(scope);
    let global = v8::Global::new(scope, object);
    let w = world(scope);
    let i = id as usize;
    if w.wasm_clone.len() <= i {
        w.wasm_clone.resize_with(i + 1, || None);
    }
    if w.wasm_clone[i].is_none() {
        w.wasm_clone[i] = Some(global);
    }
}

/// __dom.wasm(): what src/wasm.js handed over to the current realm (wasm_hand_over); undefined before.
fn dom_wasm(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (id, _, _) = current_realm(scope);
    if let Some(Some(o)) = world(scope).wasm_clone.get(id as usize) {
        let o = v8::Local::new(scope, o);
        rv.set(o.into());
    }
}

/// __dom.image(kind, pixels, width, height, quality, base64), as dombind.c's: a canvas's bitmap as PNG or JPEG
/// (src/image), the pixels read in place; [the file as an ArrayBuffer, or its base64], or "Name:message".
fn image_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let kind = u(scope, &args, 0);
    let (width, height) = (u(scope, &args, 2), u(scope, &args, 3));
    let quality = f64_arg(scope, &args, 4);
    let in_base64 = b(scope, &args, 5);
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(args.get(1)) else {
        rv.set(utf8(scope, b"TypeError:The pixels are not a typed array.").into());
        return;
    };
    let n = view.byte_length();
    let p = view.data() as *const u8;
    // SAFETY: the view's own bytes, alive while it is (an argument of this call); nothing runs meanwhile.
    let pixels = if n == 0 || p.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(p, n) } };
    match crate::image::run(kind, pixels, width, height, quality, in_base64) {
        Ok(out) => {
            let item: v8::Local<v8::Value> = if in_base64 {
                match v8::String::new_from_utf8(scope, &out, v8::NewStringType::Normal) {
                    Some(text) => text.into(),
                    None => {
                        rv.set(utf8(scope, b"IndexSizeError:The image is too large for a string.").into());
                        return;
                    }
                }
            } else {
                let store = v8::ArrayBuffer::new_backing_store_from_vec(out).make_shared();
                v8::ArrayBuffer::with_backing_store(scope, &store).into()
            };
            rv.set(v8::Array::new_with_elements(scope, &[item]).into());
        }
        Err(e) => rv.set(utf8(scope, e.as_bytes()).into()),
    }
}

/// An image file as __dom.imageInfo and __dom.imageDecode take it: a typed array's own bytes (read in place: its
/// buffer neither shared nor detached), or a string of its base64 (`Text`, copied).
enum ImageSource {
    View(*const u8, usize),
    Text(Vec<u8>),
}

impl ImageSource {
    fn of(scope: &mut v8::PinScope, v: v8::Local<v8::Value>) -> Option<ImageSource> {
        if v.is_string() {
            return Some(ImageSource::Text(v.to_rust_string_lossy(scope).into_bytes()));
        }
        let view = v8::Local::<v8::ArrayBufferView>::try_from(v).ok()?;
        let buffer = view.buffer(scope)?;
        if buffer.was_detached() || buffer.get_backing_store().is_shared() {
            return None;
        }
        let (p, n) = (view.data() as *const u8, view.byte_length());
        (n == 0 || !p.is_null()).then_some(ImageSource::View(p, n))
    }

    /// The bytes, and whether they are base64.
    fn bytes(&self) -> (&[u8], bool) {
        match self {
            // SAFETY: the view's own bytes, alive while it is (an argument of the call); nothing runs meanwhile.
            ImageSource::View(p, n) => (if *n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(*p, *n) } }, false),
            ImageSource::Text(t) => (t, true),
        }
    }
}

/// __dom.imageInfo(source), as dombind.c's: an image file's [width, height as it shows, orientation, format]
/// (src/image: `info`), or null for what is no image file of a format the bridge decodes.
fn image_info_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Some(source) = ImageSource::of(scope, args.get(0)) else { return rv.set_null() };
    let (bytes, in_base64) = source.bytes();
    match crate::image::info(bytes, in_base64) {
        Some(found) => {
            let items: Vec<v8::Local<v8::Value>> = found.iter().map(|&x| v8::Number::new(scope, f64::from(x)).into()).collect();
            rv.set(v8::Array::new_with_elements(scope, &items).into());
        }
        None => rv.set_null(),
    }
}

/// __dom.imageDecode(source, out), as dombind.c's: the image's pixels as they show into `out`, a Uint8ClampedArray the
/// surface made of their size (src/image: `decode_into`); true, or false with `out` as it was (not decoded; `out`
/// another kind of array, shared, detached or over the source's bytes).
fn image_decode_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let target = args.get(1);
    let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(target) else { return rv.set_bool(false) };
    if !target.is_uint8_clamped_array() && !target.is_uint8_array() {
        return rv.set_bool(false);
    }
    let Some(buffer) = view.buffer(scope) else { return rv.set_bool(false) };
    if buffer.was_detached() || buffer.get_backing_store().is_shared() {
        return rv.set_bool(false);
    }
    let (p, n) = (view.data() as *mut u8, view.byte_length());
    if n > 0 && p.is_null() {
        return rv.set_bool(false);
    }
    let Some(source) = ImageSource::of(scope, args.get(0)) else { return rv.set_bool(false) };
    let (bytes, in_base64) = source.bytes();
    let (s0, o0) = (bytes.as_ptr() as usize, p as usize);
    if n > 0 && !bytes.is_empty() && s0 < o0 + n && o0 < s0 + bytes.len() {
        return rv.set_bool(false);
    }
    // SAFETY: the view's own bytes, alive while it is (an argument of this call), apart from the source's (checked
    // above); nothing runs meanwhile.
    let out: &mut [u8] = if n == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(p, n) } };
    rv.set_bool(crate::image::decode_into(bytes, in_base64, out));
}

/// __dom.svgInfo(source), as dombind.c's: an SVG image's [width, height, ratio] as its root says them, -1 where it says none
/// (src/image/svg.rs: `info`), or null for what is no SVG.
fn svg_info_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Some(source) = ImageSource::of(scope, args.get(0)) else { return rv.set_null() };
    let (bytes, in_base64) = source.bytes();
    match crate::image::svg::info(bytes, in_base64) {
        Some(found) => {
            let items: Vec<v8::Local<v8::Value>> = found.iter().map(|&x| v8::Number::new(scope, x).into()).collect();
            rv.set(v8::Array::new_with_elements(scope, &items).into());
        }
        None => rv.set_null(),
    }
}

/// __dom.svgDraw(source, spec, out), as dombind.c's: an area of an SVG image into `out`, a Uint8ClampedArray of its pixels
/// (src/image/svg.rs: `draw_into`); true, or false with `out` as it was.
fn svg_draw_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (Some(spec), Some(out)) = (canvas_view(scope, args.get(1), true), canvas_view(scope, args.get(2), false)) else { return rv.set_bool(false) };
    let Some(source) = ImageSource::of(scope, args.get(0)) else { return rv.set_bool(false) };
    let (bytes, in_base64) = source.bytes();
    if canvas_overlap(out, spec) || canvas_overlap(out, (bytes.as_ptr() as *mut u8, bytes.len())) || spec.0 as usize % 8 != 0 {
        return rv.set_bool(false);
    }
    // SAFETY: the views' own bytes, alive while they are (arguments of this call), the pixels apart from the others (checked
    // above), the numbers aligned; nothing runs meanwhile.
    let (spec, out) = unsafe {
        (
            if spec.1 == 0 { &[][..] } else { std::slice::from_raw_parts(spec.0 as *const f64, spec.1 / 8) },
            if out.1 == 0 { &mut [][..] } else { std::slice::from_raw_parts_mut(out.0, out.1) },
        )
    };
    rv.set_bool(crate::image::svg::draw_into(bytes, in_base64, spec, out));
}

/// A typed array's own bytes for a canvas's natives: the view's data and length, None when it is not a typed array of
/// `bytes` per element, or is shared or detached.
fn canvas_view(scope: &mut v8::PinScope, v: v8::Local<v8::Value>, f64s: bool) -> Option<(*mut u8, usize)> {
    let ok = if f64s { v.is_float64_array() } else { v.is_uint8_clamped_array() || v.is_uint8_array() };
    if !ok {
        return None;
    }
    let view = v8::Local::<v8::ArrayBufferView>::try_from(v).ok()?;
    let buffer = view.buffer(scope)?;
    if buffer.was_detached() || buffer.get_backing_store().is_shared() {
        return None;
    }
    let (p, n) = (view.data() as *mut u8, view.byte_length());
    (n == 0 || !p.is_null()).then_some((p, n))
}

/// Whether two views' bytes overlap.
fn canvas_overlap(a: (*mut u8, usize), b: (*mut u8, usize)) -> bool {
    let (a0, b0) = (a.0 as usize, b.0 as usize);
    a.1 > 0 && b.1 > 0 && a0 < b0 + b.1 && b0 < a0 + a.1
}

/// A canvas's clip, `v` when there is one (else Some(None)): its bytes; None for another kind of value, or for the
/// bitmap's own bytes.
fn canvas_clip<'a>(scope: &mut v8::PinScope, v: v8::Local<v8::Value>, px: (*mut u8, usize)) -> Option<Option<&'a [u8]>> {
    if v.is_null_or_undefined() {
        return Some(None);
    }
    let clip = canvas_view(scope, v, false).filter(|&c| !canvas_overlap(px, c))?;
    // SAFETY: the view's own bytes, alive while it is (an argument of the call that asks), apart from the bitmap's;
    // nothing runs meanwhile.
    Some(Some(if clip.1 == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(clip.0 as *const u8, clip.1) } }))
}

/// __dom.canvasFill(px, width, path, spec, clip), as dombind.c's: a path filled into a canvas's bitmap, within its clip
/// if any (src/canvas2d.rs: `fill`); true when drawn.
fn canvas_fill_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let w = args.get(1).uint32_value(scope).unwrap_or(0) as usize;
    let (Some(px), Some(path), Some(spec)) =
        (canvas_view(scope, args.get(0), false), canvas_view(scope, args.get(2), true), canvas_view(scope, args.get(3), true))
    else {
        return rv.set_bool(false);
    };
    if canvas_overlap(px, path) || canvas_overlap(px, spec) || path.0 as usize % 8 != 0 || spec.0 as usize % 8 != 0 {
        return rv.set_bool(false);
    }
    let Some(clip) = canvas_clip(scope, args.get(4), px) else { return rv.set_bool(false) };
    // SAFETY: the views' own bytes, alive while they are (arguments of this call), the bitmap apart from the others
    // (checked above), the numbers aligned; nothing runs meanwhile.
    let (out, path, spec) = unsafe {
        (
            if px.1 == 0 { &mut [][..] } else { std::slice::from_raw_parts_mut(px.0, px.1) },
            if path.1 == 0 { &[][..] } else { std::slice::from_raw_parts(path.0 as *const f64, path.1 / 8) },
            if spec.1 == 0 { &[][..] } else { std::slice::from_raw_parts(spec.0 as *const f64, spec.1 / 8) },
        )
    };
    rv.set_bool(crate::canvas2d::flatten(path).is_some_and(|polygons| crate::canvas2d::fill(out, w, &polygons, spec, clip)));
}

/// __dom.cssColor(text), as dombind.c's: a colour as 0xRRGGBBAA, -1 when it is none, -2 for currentcolor
/// (src/canvas2d.rs: `color`).
fn css_color_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let v = args.get(0);
    rv.set_double(if v.is_string() { crate::canvas2d::color(&v.to_rust_string_lossy(scope)) as f64 } else { -1.0 });
}

/// __dom.canvasImage(px, width, src, srcWidth, spec, clip), as dombind.c's: an image drawn into a canvas's bitmap, within
/// its clip if any (src/canvas2d.rs: `image`); true when drawn.
fn canvas_image_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let w = args.get(1).uint32_value(scope).unwrap_or(0) as usize;
    let sw = args.get(3).uint32_value(scope).unwrap_or(0) as usize;
    let (Some(px), Some(src), Some(spec)) =
        (canvas_view(scope, args.get(0), false), canvas_view(scope, args.get(2), false), canvas_view(scope, args.get(4), true))
    else {
        return rv.set_bool(false);
    };
    if canvas_overlap(px, src) || canvas_overlap(px, spec) || spec.0 as usize % 8 != 0 {
        return rv.set_bool(false);
    }
    let Some(clip) = canvas_clip(scope, args.get(5), px) else { return rv.set_bool(false) };
    // SAFETY: as canvas_fill_call's.
    let (out, src, spec) = unsafe {
        (
            if px.1 == 0 { &mut [][..] } else { std::slice::from_raw_parts_mut(px.0, px.1) },
            if src.1 == 0 { &[][..] } else { std::slice::from_raw_parts(src.0 as *const u8, src.1) },
            if spec.1 == 0 { &[][..] } else { std::slice::from_raw_parts(spec.0 as *const f64, spec.1 / 8) },
        )
    };
    rv.set_bool(crate::canvas2d::image(out, w, src, sw, spec, clip));
}

/// __dom.canvasText(spec, outline, out), as dombind.c's: a text's metrics, then its outline when `outline`, into the
/// Float64Array `out` (src/canvas_text.rs: `lfcanvas_text`); how many numbers, -(how many) when `out` is too short, 0
/// when none (`spec` not a string, or longer than a million characters).
fn canvas_text_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let v = args.get(0);
    // (a string only: nothing of the page's runs between the view taken and the call)
    if !v.is_string() {
        return rv.set_int32(0);
    }
    let Some(spec) = v.to_string(scope) else { return rv.set_int32(0) };
    if spec.length() > 1 << 20 {
        return rv.set_int32(0);
    }
    let spec = spec.to_rust_string_lossy(scope);
    let outline = args.get(1).boolean_value(scope);
    let Some(out) = canvas_view(scope, args.get(2), true) else { return rv.set_int32(0) };
    if out.0 as usize % 8 != 0 {
        return rv.set_int32(0);
    }
    // SAFETY: the view's own bytes, alive while it is (an argument of this call), aligned; nothing runs meanwhile.
    let n = unsafe { crate::canvas2d::text::lfcanvas_text(spec.as_ptr(), spec.len(), outline as u32, out.0 as *mut f64, out.1 / 8) };
    rv.set_double(n as f64);
}

/// The function `$f` as V8 is given it: a panic in it, or in one of the native DOM's under it, is thrown (panics.rs).
macro_rules! guarded {
    ($f:ident) => {{
        fn called<'s>(scope: &mut v8::PinScope<'s, '_>, args: v8::FunctionCallbackArguments<'s>, rv: v8::ReturnValue<'s, v8::Value>) {
            let _native = $crate::v8world::InNative::enter();
            if $crate::panics::caught(stringify!($f), || $f(scope, args, rv)).is_none() {
                $crate::v8world::throw_error(scope, $crate::panics::MESSAGE);
            }
        }
        called
    }};
}
pub(crate) use guarded;

/// Each function on the object under its name (V8 takes a callback by its type: each one its own call).
macro_rules! put_functions {
    ($scope:expr, $object:expr, $($name:literal => $f:ident),* $(,)?) => {
        $(if let Some(function) = v8::Function::new($scope, $crate::v8world::guarded!($f)) {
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
fn evaluate<'s>(scope: &mut v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, name: &str, module: bool, kept: Option<crate::code_cache::Site>) -> Option<v8::Local<'s, v8::Value>> {
    if !module {
        let script = compile_script(scope, code, name, kept)?;
        let _script = InScript::enter();
        return script.run(scope);
    }
    let m = compile_module(scope, code, name, None, None, kept)?;
    ask_ahead(scope, m, name);
    m.instantiate_module(scope, resolve_module)?;
    let _script = InScript::enter();
    m.evaluate(scope)
}

/// A module's key in the world's map: its realm and its name (a realm gets its own modules, never another's).
fn module_key(scope: &v8::PinScope, name: &str) -> String {
    let (id, _, _) = current_realm(scope);
    format!("{id}\u{0}{name}")
}

/// Whether this V8 compresses its pointers: the v8 crate's ptrcomp build, which Cargo.toml takes on macOS on ARM64 (and
/// only there: the crate says nothing of it at run time).
pub const POINTER_COMPRESSION: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// This V8's name in the code cache's files (src/code_cache.rs). The ptrcomp build has a name of its own: V8 refuses the
/// other build's cache (its read-only snapshot differs), and two builds sharing a folder would each throw the other's
/// files away and write them again at every start.
pub(crate) fn engine_tag() -> &'static str {
    static TAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TAG.get_or_init(|| format!("v8-{}{}", v8::V8::get_version(), if POINTER_COMPRESSION { "-ptrcomp" } else { "" }))
}

/// The code cache file of a source (the bytes of the text V8 compiles, when the caller has them: a module's UTF-8, or its
/// Latin-1 once escaped) and what its seal names the source by;
/// None when the cache is off, the source is too small for one, `name`s one a page makes up (code_cache::cacheable) or may
/// not be `kept`.
fn cache_file(scope: &v8::PinScope, code: v8::Local<v8::String>, bytes: Option<&[u8]>, module: bool, name: &str, kept: Option<crate::code_cache::Site>) -> Option<(std::path::PathBuf, crate::code_cache::SourceId)> {
    // (A string of fewer UTF-16 units than a third of the threshold cannot have its bytes.)
    let site = kept?;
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
    let path = crate::code_cache::path(engine_tag(), b, module, site)?;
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
fn compile_script<'s>(scope: &mut v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, name: &str, kept: Option<crate::code_cache::Site>) -> Option<v8::Local<'s, v8::Script>> {
    use v8::script_compiler::{CachedData, CompileOptions, NoCacheReason, Source};
    let origin = origin(scope, name, false);
    let path = cache_file(scope, code, None, false, name, kept);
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
fn compile_module<'s>(scope: &mut v8::PinScope<'s, '_>, code: v8::Local<'s, v8::String>, name: &str, bytes: Option<&[u8]>, ready: Option<preload::Ready>, kept: Option<crate::code_cache::Site>) -> Option<v8::Local<'s, v8::Module>> {
    use v8::script_compiler::{CachedData, CompileOptions, NoCacheReason, Source};
    let origin = origin(scope, name, true);
    let mut times = SourceTimes::start();
    let (path, cached) = if let Some(prepared) = ready {
        times.lap(0);
        (Some(prepared.file), prepared.cached)
    } else {
        let path = cache_file(scope, code, bytes, true, name, kept);
        times.lap(0);
        let cached = path.as_ref().and_then(|(p, id)| crate::code_cache::load(p, engine_tag(), true, id));
        (path, cached)
    };
    times.lap(1);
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
    times.lap(2);
    if path.is_some() {
        times.report(name, ["named and digested", "read and checked", "compiled"]);
    }
    after_compile(scope, path, had, used, UncachedCode::Module(v8::Global::new(scope, m)));
    let key = module_key(scope, name);
    let w = world(scope);
    w.module_names.insert(m.get_identity_hash().get(), name.to_string());
    w.modules.insert(key, v8::Global::new(scope, m));
    Some(m)
}

/// Writes the code caches of what was compiled from its source: at the page's first rest, or as the world ends for one
/// that never rested. Its start ran (and V8 compiled) most of what it needs by then, and the cache has those functions
/// too, not only the outer ones. V8 makes each on this thread, which only a page at rest does not feel (40 ms for
/// YouTube's largest script, 275 ms for VsCompiled's workbench); its file is written on a thread of its own, or before
/// returning with `wait` (the world ends).
fn write_code_caches(scope: &v8::PinScope, wait: bool) {
    let w = world(scope);
    let now = Instant::now();
    for u in std::mem::take(&mut w.uncached) {
        let started = Instant::now();
        let data = match &u.code {
            UncachedCode::Module(m) => v8::Local::new(scope, m).get_unbound_module_script(scope).create_code_cache(),
            UncachedCode::Script(s) => v8::Local::new(scope, s).create_code_cache(),
        };
        let Some(data) = data else { continue };
        let bytes = data.to_vec();
        if crate::code_cache::tracing() {
            eprintln!("lfjs code cache: taken in {:.1} ms, {:.1} s after its compile ({} KB)", started.elapsed().as_secs_f64() * 1000.0, now.duration_since(u.compiled).as_secs_f64(), bytes.len() / 1024);
        }
        let module = matches!(u.code, UncachedCode::Module(_));
        let (path, id) = (u.path, u.id);
        let write = move || {
            crate::code_cache::store(&path, engine_tag(), module, &id, &bytes);
        };
        if wait {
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

/// A module by its name: the one made already, else its source compiled: the host's answer where the DOM says where
/// the host reads it (__lily_module_place, then `script.load`), else the DOM's __lily_module_source, else the host's
/// "module.load". None with an exception pending.
///
/// (Asked of the host here, the text goes from its answer to V8's without being a JS string in between: one of two
/// bytes a character for a source with a character above U+00FF, made and thrown away, VsCompiled's 18.9 MB
/// workbench's 60 ms and 38 MB. __lily_module_source when the host has nothing there: it says what failed.)
fn load_module<'s>(scope: &mut v8::PinScope<'s, '_>, name: &str) -> Option<v8::Local<'s, v8::Module>> {
    if let Some(m) = world(scope).modules.get(&module_key(scope, name)) {
        return Some(v8::Local::new(scope, m));
    }
    let mut times = SourceTimes::start();
    let placed = module_place(scope, name).and_then(|place| host_text(scope, "script.load", place.as_bytes()));
    let source: Option<String> = if placed.is_some() {
        times.lap(0);
        placed
    } else if let Some(give) = global_function(scope, "__lily_module_source") {
        let arg = utf8(scope, name.as_bytes());
        let undefined = v8::undefined(scope);
        let s = give.call(scope, undefined.into(), &[arg.into()])?;
        times.lap(0);
        s.is_string().then(|| s.to_rust_string_lossy(scope))
    } else {
        host_text(scope, "module.load", name.as_bytes())
    };
    let Some(source) = source else {
        throw_reference_error(scope, &format!("could not load the module '{name}'"));
        return None;
    };
    times.lap(1);
    let kept = crate::code_cache::may_keep(name);
    // (The one read ahead is every page's: an app's.)
    let ready = if kept == Some(crate::code_cache::EVERY) { preload::Pending::take(&mut world(scope).preload, name, source.as_bytes()) } else { None };
    let (code, latin1) = source_with_hint(scope, source.as_bytes(), ready.as_ref().map(|p| p.hash), kept);
    times.lap(2);
    if source.len() >= crate::code_cache::MIN_SOURCE {
        times.report(name, ["fetched", "made UTF-8", "made V8's text"]);
    }
    let m = compile_module(scope, code, name, Some(latin1.as_deref().unwrap_or(source.as_bytes())), ready, kept)?;
    ask_ahead(scope, m, name);
    Some(m)
}

/// Where the host reads a module's source, as the DOM tells it (__lily_module_place: `script.load`'s argument); None
/// when the DOM cannot tell (a blob: or data: module), has no such entry (an older one) or throws.
fn module_place(scope: &mut v8::PinScope, name: &str) -> Option<String> {
    let place = global_function(scope, "__lily_module_place")?;
    v8::tc_scope!(let tc, scope);
    let arg = utf8(tc, name.as_bytes());
    let undefined = v8::undefined(tc);
    let p = place.call(tc, undefined.into(), &[arg.into()])?;
    p.is_string().then(|| p.to_rust_string_lossy(tc))
}

/// A host operation asked from here, as a script's `__lily_host(op, arg)` asks it (host_call: the realm that asks
/// named): its answer's text, or None when the host refused it or gave none.
fn host_text(scope: &v8::PinScope, op: &str, arg: &[u8]) -> Option<String> {
    let (id, kind, _) = current_realm(scope);
    let w = world(scope);
    let saved = w.result.take();
    let saved_calling = w.calling;
    w.calling = (id, kind);
    let page = page_of_realm(w, id);
    let saved_page = std::mem::replace(&mut w.page, page);
    w.in_host += 1;
    let status = match w.host {
        // SAFETY: as in host_call.
        Some(host) => unsafe { host(user_of(w, w.page), w as *mut World as *mut Lfjs, op.as_ptr().cast(), op.len(), arg.as_ptr().cast(), arg.len()) },
        None => 1,
    };
    let w = world(scope);
    w.in_host -= 1;
    (w.calling, w.page) = (saved_calling, saved_page);
    let result = std::mem::replace(&mut w.result, saved);
    if status == 0 { result } else { None }
}

/// What LFJS_TRACE_CODE_CACHE says of a big source's way to V8: each step's milliseconds (none taken without it).
struct SourceTimes {
    last: Option<Instant>,
    ms: [f64; 3],
}

impl SourceTimes {
    fn start() -> Self {
        SourceTimes { last: crate::code_cache::tracing().then(Instant::now), ms: [0.0; 3] }
    }

    /// The time since the last lap, as step `i`'s.
    fn lap(&mut self, i: usize) {
        if let Some(last) = self.last {
            let now = Instant::now();
            self.ms[i] += now.duration_since(last).as_secs_f64() * 1000.0;
            self.last = Some(now);
        }
    }

    fn report(&self, name: &str, steps: [&str; 3]) {
        if self.last.is_some() {
            let parts: Vec<String> = steps.iter().zip(self.ms).map(|(s, ms)| format!("{s} in {ms:.1} ms")).collect();
            eprintln!("lfjs code cache: {name}: {}", parts.join(", "));
        }
    }
}

/// A module's imports, given to the DOM's __lily_module_ahead (its specifiers and its name) as soon as it is compiled
/// (a page's `<script type=module>`, a module it imports): a page from the web asks its host for all of them at once,
/// before the graph's loading (one module at a time) reaches each, as Chromium fetches a module graph. Before, each module was fetched when it was reached: Claude's
/// sign-in page waited for its 174 modules one after the other (7 s of a white window). Nothing it throws is kept.
fn ask_ahead(scope: &mut v8::PinScope, m: v8::Local<v8::Module>, name: &str) {
    let Some(ahead) = global_function(scope, "__lily_module_ahead") else { return };
    let requests = m.get_module_requests();
    if requests.length() == 0 {
        return;
    }
    v8::tc_scope!(let tc, scope);
    let mut specifiers: Vec<v8::Local<v8::Value>> = Vec::new();
    for i in 0..requests.length() {
        if let Some(r) = requests.get(tc, i)
            && let Ok(r) = v8::Local::<v8::ModuleRequest>::try_from(r)
        {
            specifiers.push(r.get_specifier().into());
        }
    }
    let list = v8::Array::new_with_elements(tc, &specifiers);
    let base = utf8(tc, name.as_bytes());
    let undefined = v8::undefined(tc);
    let _ = ahead.call(tc, undefined.into(), &[list.into(), base.into()]);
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
    let found = crate::panics::caught("resolve_module", || {
        let base = world(scope).module_names.get(&referrer.get_identity_hash().get()).cloned().unwrap_or_default();
        let specifier = specifier.to_rust_string_lossy(scope);
        let name = normalize(scope, &specifier, &base)?;
        load_module(scope, &name)
    });
    found.unwrap_or_else(|| {
        throw_error(scope, crate::panics::MESSAGE);
        None
    })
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

/// import(specifier) from a script or a module: a promise of the module's namespace. The specifier is resolved now (an
/// error rejects the promise, never throws) and the module asked of the host ahead (`__lily_module_ahead`: no round trip
/// later); it is loaded, linked and run in a later task of the realm (`__lily_later`), as a browser's fetch ends in one,
/// never inside the call: dreamnetwork.cloud's planet.js put its canvas in the page before Next.js hydrated it, then
/// React's client render took it away. A module already in the map waits for that task too. The tasks a pump queues run
/// in that pump: a chain of imports costs no frame each. (A world without `__lily_later`, no DOM: at once, as before.)
fn dynamic_import<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    _options: v8::Local<'s, v8::Data>,
    resource: v8::Local<'s, v8::Value>,
    specifier: v8::Local<'s, v8::String>,
    _attributes: v8::Local<'s, v8::FixedArray>,
) -> Option<v8::Local<'s, v8::Promise>> {
    let promise = crate::panics::caught("import()", || import_asked(scope, resource, specifier));
    if promise.is_none() {
        throw_error(scope, crate::panics::MESSAGE);
    }
    promise.flatten()
}

fn import_asked<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    resource: v8::Local<'s, v8::Value>,
    specifier: v8::Local<'s, v8::String>,
) -> Option<v8::Local<'s, v8::Promise>> {
    let resolver = v8::PromiseResolver::new(scope)?;
    let promise = resolver.get_promise(scope);
    let base = if resource.is_string() { resource.to_rust_string_lossy(scope) } else { String::new() };
    let Some(later) = global_function(scope, "__lily_later") else {
        let specifier = specifier.to_rust_string_lossy(scope);
        import_now(scope, resolver, &specifier, &base);
        return Some(promise);
    };
    let queued = {
        v8::tc_scope!(let tc, scope);
        let base_value = utf8(tc, base.as_bytes());
        if let Some(ahead) = global_function(tc, "__lily_module_ahead") {
            let list = v8::Array::new_with_elements(tc, &[specifier.into()]);
            let undefined = v8::undefined(tc);
            let _ = ahead.call(tc, undefined.into(), &[list.into(), base_value.into()]);
            tc.reset();
        }
        let data = v8::Array::new_with_elements(tc, &[resolver.into(), specifier.into(), base_value.into()]);
        let mut queued = false;
        if let Some(task) = v8::Function::builder(guarded!(import_task)).data(data.into()).build(tc) {
            let undefined = v8::undefined(tc);
            queued = later.call(tc, undefined.into(), &[task.into()]).is_some();
        }
        tc.reset();
        queued
    };
    if !queued {
        let specifier = specifier.to_rust_string_lossy(scope);
        import_now(scope, resolver, &specifier, &base);
    }
    Some(promise)
}

/// The task import() queued (its data: [resolver, specifier, base]): the module resolved, loaded, linked and run now.
fn import_task(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _rv: v8::ReturnValue<v8::Value>) {
    let Ok(data) = v8::Local::<v8::Array>::try_from(args.data()) else { return };
    let (Some(r), Some(specifier), Some(base)) = (data.get_index(scope, 0), data.get_index(scope, 1), data.get_index(scope, 2)) else {
        return;
    };
    if !r.is_object() || !specifier.is_string() || !base.is_string() {
        return;
    }
    // SAFETY: dynamic_import put a PromiseResolver there, in the function's data, which no script can reach or change.
    let resolver = unsafe { v8::Local::<v8::PromiseResolver>::cast_unchecked(r) };
    let specifier = specifier.to_rust_string_lossy(scope);
    let base = base.to_rust_string_lossy(scope);
    import_now(scope, resolver, &specifier, &base);
}

/// import()'s module resolved (its error rejects the promise), loaded, linked and run; the promise settled with its
/// namespace, or rejected with what failed.
fn import_now<'s>(scope: &mut v8::PinScope<'s, '_>, resolver: v8::Local<'s, v8::PromiseResolver>, specifier: &str, base: &str) {
    v8::tc_scope!(let tc, scope);
    let loaded = (|| {
        let name = normalize(tc, specifier, base)?;
        let m = load_module(tc, &name)?;
        m.instantiate_module(tc, resolve_module)?;
        let script = InScript::enter();
        let done = m.evaluate(tc)?;
        drop(script);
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
                    if let Some(then) = then_namespace(tc) {
                        let undefined = v8::undefined(tc);
                        if let Some(chained) = then.call(tc, undefined.into(), &[p.into(), namespace]) {
                            resolver.resolve(tc, chained);
                        }
                    }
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
    (inert) => { dom::lfdom_inert };
    (inert_of) => { dom::lfdom_inert_of };
    (brings) => { dom::lfdom_brings };
    (name_key) => { dom::lfdom_name_key };
}

link!(parent, first, last, prev, next, owner, kind, ns, root, index, child_count, template_content, quirks, inert, inert_of, brings, name_key);

/// The functions a page's scripts call the most, from a node's number (or nothing) to a number: V8's optimised code calls
/// each straight, with its arguments in registers, and one called otherwise (`$slow`) takes the DOM it was made with
/// (`install_dom`) instead of looking for its realm's. A page with an iframe looked for it at each of the thousands of
/// calls of a turn.
macro_rules! quick {
    ($($name:ident, $slow:ident, $fast:ident, ($($id:ident)?), $ret:ty, $kind:ident, $set:ident, $given:ident, $call:path);* $(;)?) => {
        $(fn $slow(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
            let Some(dom) = $given(args.data()) else { return };
            $(let $id = u(scope, &args, 0);)?
            let _ = &scope;
            // SAFETY: the DOM the function was made with, which lives as long as its world.
            rv.$set(unsafe { $call(dom $(, $id)?) });
        }

        extern "C" fn $fast(_: v8::Local<v8::Object>, $($id: u32,)? options: *const v8::fast_api::FastApiCallbackOptions) -> $ret {
            // SAFETY: V8 gives the options of the call, valid for its time; the DOM, as above. Nothing here touches V8's heap.
            match $given(unsafe { (*options).data }) {
                Some(dom) => unsafe { $call(dom $(, $id)?) },
                None => <$ret>::default(),
            }
        })*

        /// Puts these functions on `object`, over `dom`.
        fn install_quick(scope: &mut v8::PinScope, object: v8::Local<v8::Object>, dom: *const PageDom) {
            use v8::fast_api::{CFunction, CFunctionInfo, CTypeInfo, Int64Representation, Type};
            let data: v8::Local<v8::Value> = v8::External::new(scope, dom.cast_mut().cast()).into();
            $({
                const FAST: &[CFunction] = &[CFunction::new(
                    $fast as *const c_void,
                    &CFunctionInfo::new(
                        CTypeInfo::new(Type::$kind, v8::fast_api::Flags::empty()),
                        &[
                            CTypeInfo::new(Type::V8Value, v8::fast_api::Flags::empty()),
                            $(CTypeInfo::new(quick!(@argument $id), v8::fast_api::Flags::empty()),)?
                            CTypeInfo::new(Type::CallbackOptions, v8::fast_api::Flags::empty()),
                        ],
                        Int64Representation::Number,
                    ),
                )];
                let template = v8::FunctionTemplate::builder($slow).data(data).build_fast(scope, FAST);
                if let Some(function) = template.get_function(scope) {
                    let k = utf8(scope, stringify!($name).as_bytes());
                    object.set(scope, k.into(), function.into());
                }
            })*
        }
    };
    (@argument $id:ident) => { Type::Uint32 };
}

/// The DOM a function was made with (`install_quick`).
fn dom_given(data: v8::Local<v8::Value>) -> Option<*mut DomWorld> {
    // SAFETY: the realm's own (`World::page_doms`), which lives as long as its world.
    page_given(data).map(|page| unsafe { (*page).dom })
}

/// The DOM and the page a function was made with.
fn page_given(data: v8::Local<v8::Value>) -> Option<*const PageDom> {
    let page = v8::Local::<v8::External>::try_from(data).ok()?.value().cast::<PageDom>().cast_const();
    (!page.is_null()).then_some(page)
}

unsafe fn page_main(page: *const PageDom) -> u32 {
    // SAFETY: as `dom_given`.
    let (dom, root) = unsafe { ((*page).dom, (*page).root) };
    if root != 0 { root } else { unsafe { dom::lfdom_main(dom) } }
}

unsafe fn page_host_id(page: *const PageDom, id: u32) -> f64 {
    // SAFETY: as `dom_given`.
    unsafe { dom::lfdom_host_id((*page).dom, (*page).root, id) }
}

quick! {
    parent, parent_slow, parent_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_parent;
    first, first_slow, first_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_first;
    last, last_slow, last_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_last;
    prev, prev_slow, prev_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_prev;
    next, next_slow, next_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_next;
    owner, owner_slow, owner_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_owner;
    kind, kind_slow, kind_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_kind;
    ns, ns_slow, ns_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_ns;
    nameKey, name_key_slow, name_key_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_name_key;
    root, root_slow, root_fast, (id), u32, Uint32, set_uint32, dom_given, dom::lfdom_root;
    main, main_slow, main_fast, (), u32, Uint32, set_uint32, page_given, page_main;
    hostId, host_id_slow, host_id_fast, (id), f64, Float64, set_double, page_given, page_host_id;
    version, version_slow, version_fast, (), f64, Float64, set_double, dom_given, dom::lfdom_version;
    moved, moved_slow, moved_fast, (id), f64, Float64, set_double, dom_given, dom::lfdom_moved;
}

fn main_fn(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let root = root_of(scope);
    rv.set_uint32(if root != 0 { root } else { unsafe { dom::lfdom_main(dom_of(scope)) } });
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
    // A tree's text and serialisations walk it.
    if (4..=6).contains(&which) && stopped_at_budget(scope) {
        return;
    }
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
    let copy = unsafe { dom::lfdom_clone(dom_of(scope), id, deep, owner) };
    if stopped_at_budget(scope) {
        return;
    }
    rv.set_uint32(copy);
}

fn adopt(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let (id, doc) = (u(scope, &args, 0), u(scope, &args, 1));
    rv.set_uint32(unsafe { dom::lfdom_adopt(dom_of(scope), id, doc) });
}

fn parse_fragment(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(html) = s(scope, &args, 2) else { return };
    let (context, owner, no_scripting) = (u(scope, &args, 0), u(scope, &args, 1), u(scope, &args, 3));
    let (h, hn) = pn(&html);
    let id = unsafe { dom::lfdom_parse_fragment(dom_of(scope), context, owner, h, hn, no_scripting) };
    if stopped_at_budget(scope) {
        return;
    }
    rv.set_uint32(id);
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
    // A parse the budget stopped (status 4) is not answered as wanting more input: the script is stopped.
    if stopped_at_budget(scope) {
        return;
    }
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
    let id = unsafe { dom::lfdom_parse_document(dom_of(scope), doc, h, hn, no_scripting) };
    if stopped_at_budget(scope) {
        return;
    }
    rv.set_uint32(id);
}

fn set_quirks(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (doc, mode) = (u(scope, &args, 0), u(scope, &args, 1));
    unsafe { dom::lfdom_set_quirks(dom_of(scope), doc, mode) };
}

fn set_host_id(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let (id, host) = (u(scope, &args, 0), f64_arg(scope, &args, 1));
    unsafe { dom::lfdom_set_host_id(dom_of(scope), root_of(scope), id, host) };
}

fn host_id(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = u(scope, &args, 0);
    rv.set_double(unsafe { dom::lfdom_host_id(dom_of(scope), root_of(scope), id) });
}

fn by_host_id(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let host = f64_arg(scope, &args, 0);
    rv.set_uint32(unsafe { dom::lfdom_by_host_id(dom_of(scope), root_of(scope), host) });
}

fn set_recording(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let on = b(scope, &args, 0);
    unsafe { dom::lfdom_set_recording(dom_of(scope), on as u32) };
}

fn take_records(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let mut n = 0usize;
    let p = unsafe { dom::lfdom_take_records(dom_of(scope), root_of(scope), &mut n) };
    rv.set(string_of(scope, p, n).into());
}

fn waiting(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    rv.set_bool(unsafe { dom::lfdom_waiting(dom_of(scope), root_of(scope)) } != 0);
}

fn version(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    rv.set_double(unsafe { dom::lfdom_version(dom_of(scope)) });
}

/// The user's own user agent (`LILYFRAME_USER_AGENT`), or undefined: `dom::lfdom_user_agent`.
fn user_agent(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let mut n = 0usize;
    let p = unsafe { dom::lfdom_user_agent(dom_of(scope), &mut n) };
    if !p.is_null() {
        rv.set(string_of(scope, p, n).into());
    }
}

fn hold(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = u(scope, &args, 0);
    rv.set_uint32(unsafe { dom::lfdom_hold(dom_of(scope), id) });
}

/// The node's wrapper was collected (src/dom/mod.rs, Dom::unhold).
fn unhold(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = u(scope, &args, 0);
    unsafe { dom::lfdom_unhold(dom_of(scope), id) };
}

/// The node's WEAK subtree made strong again: its root, or 0 (Dom::promote).
fn promote(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let id = u(scope, &args, 0);
    rv.set_uint32(unsafe { dom::lfdom_promote(dom_of(scope), id) });
}

/// The roots of the WEAK subtrees made strong again since the last call (Dom::take_promoted).
fn promoted(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let mut n = 0usize;
    let ids = unsafe { dom::lfdom_promoted(dom_of(scope), &mut n) };
    rv.set(array_of(scope, ids, n).into());
}

/// What the last reclaim found of the subtrees kept by their held nodes (Dom::held_report).
fn held(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let mut n = 0usize;
    let ids = unsafe { dom::lfdom_held(dom_of(scope), &mut n) };
    rv.set(array_of(scope, ids, n).into());
}

/// A collection, when enough nodes wait for their wrappers to be collected (Dom::take_collect_advice): 1 if one was
/// asked for. Moderate memory pressure starts an incremental marking (no pause of a full collection); it ends in the
/// next steps and tasks, and the registry's cleanup task, pumped with the jobs, names the wrappers it found collected.
fn collect(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    if unsafe { dom::lfdom_collect_advised(dom_of(scope)) } == 0 {
        rv.set_uint32(0);
        return;
    }
    ask_for_marking(scope);
    rv.set_uint32(1);
}

/// Wrappers of subtrees out of every document held weakly from now on (Dom::weak_wrappers).
fn weak_wrappers(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let on = u(scope, &args, 0);
    unsafe { dom::lfdom_weak_wrappers(dom_of(scope), on) };
}

/// A node kept by raw id for now: the next reclaim keeps its subtree, that time only.
fn keep(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = u(scope, &args, 0);
    unsafe { dom::lfdom_keep(dom_of(scope), id) };
}

/// The nodes nothing reaches any more, freed: their ids (src/dom/mod.rs, Dom::reclaim).
fn reclaim(scope: &mut v8::PinScope, _: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let mut n = 0usize;
    let ids = unsafe { dom::lfdom_reclaim(dom_of(scope), &mut n) };
    rv.set(array_of(scope, ids, n).into());
}

fn elements(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(arg) = s(scope, &args, 2) else { return };
    let (root, how) = (u(scope, &args, 0), u(scope, &args, 1));
    let (a, an) = pn(&arg);
    let mut n = 0usize;
    let ids = unsafe { dom::lfdom_elements(dom_of(scope), root, how, a, an, &mut n) };
    if stopped_at_budget(scope) {
        return;
    }
    rv.set(array_of(scope, ids, n).into());
}

/// A selector error: a SyntaxError DOMException is thrown by the surface when this returns null.
fn query(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(sel) = s(scope, &args, 1) else { return };
    let (root, all) = (u(scope, &args, 0), b(scope, &args, 2));
    let (p, n0) = pn(&sel);
    let (mut error, mut n) = (0u32, 0usize);
    let ids = unsafe { dom::lfdom_query(dom_of(scope), root, p, n0, all as u32, &mut error, &mut n) };
    if stopped_at_budget(scope) {
        return;
    }
    if error != 0 { rv.set_null() } else { rv.set(array_of(scope, ids, n).into()) }
}

fn matches(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(sel) = s(scope, &args, 1) else { return };
    let id = u(scope, &args, 0);
    let (p, n) = pn(&sel);
    let r = unsafe { dom::lfdom_matches(dom_of(scope), id, p, n) };
    if stopped_at_budget(scope) {
        return;
    }
    if r == 2 { rv.set_null() } else { rv.set_bool(r != 0) }
}

fn field_name(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(name) = s(scope, &args, 0) else { return };
    let (p, n) = pn(&name);
    rv.set_bool(unsafe { dom::lfdom_field_name(dom_of(scope), p, n) } != 0);
}

fn closest(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let Ok(sel) = s(scope, &args, 1) else { return };
    let id = u(scope, &args, 0);
    let (p, n) = pn(&sel);
    let mut error = 0u32;
    let r = unsafe { dom::lfdom_closest(dom_of(scope), id, p, n, &mut error) };
    if stopped_at_budget(scope) {
        return;
    }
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

fn resend(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let id = u(scope, &args, 0);
    unsafe { dom::lfdom_resend(dom_of(scope), id) };
}

/// adoptSheets(root, ...numbers).
fn adopt_sheets(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let root = u(scope, &args, 0);
    let sheets: Vec<u32> = (1..args.length()).map(|i| u(scope, &args, i)).collect();
    unsafe { dom::lfdom_adopt_sheets(dom_of(scope), root, sheets.as_ptr(), sheets.len()) };
}

fn sheet_text(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, _: v8::ReturnValue<v8::Value>) {
    let Ok(t) = s(scope, &args, 1) else { return };
    let sheet = u(scope, &args, 0);
    let (p, n) = pn(&t);
    unsafe { dom::lfdom_set_sheet_text(dom_of(scope), sheet, p, n) };
}

/// IndexedDB (src/idb): idb(op, ArrayBuffer) -> ArrayBuffer, the request's and the response's bytes.
fn idb(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let op = u(scope, &args, 0);
    let request: Vec<u8> = match v8::Local::<v8::ArrayBuffer>::try_from(args.get(1)) {
        Ok(buffer) => match buffer.data() {
            // SAFETY: the buffer's bytes, alive through the call; copied before anything runs.
            Some(p) if buffer.byte_length() > 0 => unsafe { std::slice::from_raw_parts(p.as_ptr() as *const u8, buffer.byte_length()) }.to_vec(),
            _ => Vec::new(),
        },
        Err(_) => {
            throw_error(scope, "idb(op, ArrayBuffer): not an ArrayBuffer");
            return;
        }
    };
    // (the realm the call comes from, by its context: an iframe's or a worker's gets no storage, src/idb)
    let (_, kind, _) = current_realm(scope);
    let w = dom_of(scope);
    // SAFETY: the world's live DOM.
    let out = unsafe { (*w).idb.call_out(kind, op, &request) }.to_vec();
    let buffer = v8::ArrayBuffer::new(scope, out.len());
    if let Some(p) = buffer.data()
        && !out.is_empty()
    {
        // SAFETY: a new buffer of exactly that length.
        unsafe { std::ptr::copy_nonoverlapping(out.as_ptr(), p.as_ptr() as *mut u8, out.len()) };
    }
    rv.set(buffer.into());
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
        "setHtmlDocument" => set_html_document, "setShadow" => set_shadow, "adoptSheets" => adopt_sheets, "resend" => resend,
        "sheetText" => sheet_text, "parent" => parent, "first" => first,
        "last" => last, "prev" => prev, "next" => next, "owner" => owner, "kind" => kind, "ns" => ns, "root" => root,
        "index" => index, "childCount" => child_count, "templateContent" => template_content, "quirks" => quirks, "inert" => inert, "inertOf" => inert_of, "brings" => brings,
        "nameKey" => name_key,
        "main" => main_fn, "contains" => contains, "compare" => compare, "childAt" => child_at, "string" => string,
        "setData" => set_data, "setTextContent" => set_text_content, "attrCount" => attr_count, "attrAt" => attr_at,
        "getAttr" => get_attr, "getAttrNS" => get_attr_ns, "setAttr" => set_attr, "setAttrNS" => set_attr_ns,
        "removeAttr" => remove_attr, "removeAttrNS" => remove_attr_ns, "createElement" => create_element,
        "createText" => create_text, "createFragment" => create_fragment, "createDocument" => create_document,
        "svgInfo" => svg_info_call, "svgDraw" => svg_draw_call,
        "createDoctype" => create_doctype, "insert" => insert, "remove" => remove, "clone" => clone, "adopt" => adopt,
        "parseFragment" => parse_fragment, "streamOpen" => stream_open, "streamWrite" => stream_write,
        "streamFree" => stream_free, "streamNoShadowHosts" => stream_no_shadow_hosts, "templateHost" => template_host,
        "parseDocument" => parse_document, "setQuirks" => set_quirks, "setHostId" => set_host_id, "hostId" => host_id,
        "byHostId" => by_host_id, "setRecording" => set_recording, "takeRecords" => take_records, "waiting" => waiting, "version" => version, "fieldName" => field_name,
        "judge" => v8_judge,
        "userAgent" => user_agent, "hold" => hold, "unhold" => unhold, "promote" => promote, "promoted" => promoted, "held" => held,
        "weakWrappers" => weak_wrappers, "collect" => collect, "keep" => keep, "reclaim" => reclaim, "elements" => elements, "idb" => idb, "crypto" => crypto_call, "image" => image_call, "wasm" => dom_wasm,
        "imageInfo" => image_info_call, "imageDecode" => image_decode_call, "imageRoom" => wasm_room,
        "canvasFill" => canvas_fill_call, "canvasImage" => canvas_image_call, "canvasText" => canvas_text_call, "cssColor" => css_color_call, "webgl" => webgl_call, "webglSetup" => webgl_setup, "mediaSetup" => media_setup);
    let dom = dom_of(scope);
    if !dom.is_null() {
        let given = Box::new(PageDom { dom, root: root_of(scope) });
        install_quick(scope, object, &*given);
        let (id, _, _) = current_realm(scope);
        let w = world(scope);
        if id == 0 {
            w.own_dom = Some(given);
        } else {
            let at = (id - 1) as usize;
            if w.page_doms.len() <= at {
                w.page_doms.resize_with(at + 1, || None);
            }
            w.page_doms[at] = Some(given);
        }
    }
    let global = scope.get_current_context().global(scope);
    let k = utf8(scope, b"__dom");
    global.set(scope, k.into(), object.into());
}

/// __dom.webgl(context, op, ...args), as dombind.c's: WebGL's one call (src/webgl.rs, native/lilyframe-webgl). A
/// number or a boolean is a number, a string its text, a typed array or a DataView its bytes where they are (by its
/// internal slots, never its getters) and its kind, an ArrayBuffer its bytes; anything else no value. Nothing of the
/// page runs during the call, so the bytes stay where they are until it returns.
fn webgl_call(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    #[cfg(feature = "webgl")]
    {
        let w = dom_of(scope);
        // SAFETY: the world's live DOM (the call's realm's); nothing else reaches it during the call.
        let mut list = std::mem::take(&mut crate::webgl::world(unsafe { &mut *w }).args);
        for i in 0..args.length() {
            list.push(webgl_arg(scope, args.get(i)));
        }
        // SAFETY: as above.
        let world = crate::webgl::world(unsafe { &mut *w });
        let r = world.pages.call(&list);
        list.clear();
        world.args = list;
        let v = webgl_value(scope, &r);
        rv.set(v);
    }
    #[cfg(not(feature = "webgl"))]
    {
        let _ = (scope, args);
        rv.set_null();
    }
}

#[cfg(feature = "webgl")]
fn webgl_arg(scope: &mut v8::PinScope, v: v8::Local<v8::Value>) -> lilyframe_webgl::Arg {
    use lilyframe_webgl::Arg;
    let empty = |kind| Arg::Bytes { ptr: std::ptr::NonNull::<u8>::dangling().as_ptr(), len: 0, kind };
    if v.is_number() {
        return Arg::Num(v.number_value(scope).unwrap_or(f64::NAN));
    }
    if v.is_boolean() {
        return Arg::Num(if v.is_true() { 1.0 } else { 0.0 });
    }
    if v.is_string() {
        return Arg::Str(v.to_rust_string_lossy(scope));
    }
    if let Ok(view) = v8::Local::<v8::ArrayBufferView>::try_from(v) {
        // (formats::view_fits's kinds)
        let kind = if v.is_int8_array() {
            0
        } else if v.is_uint8_array() {
            1
        } else if v.is_uint8_clamped_array() {
            2
        } else if v.is_int16_array() {
            3
        } else if v.is_uint16_array() {
            4
        } else if v.is_int32_array() {
            5
        } else if v.is_uint32_array() {
            6
        } else if v.is_float32_array() {
            7
        } else if v.is_float64_array() {
            8
        } else if v.is_data_view() {
            9
        } else if v.is_big_int64_array() {
            10
        } else if v.is_big_uint64_array() {
            11
        } else if v.is_float16_array() {
            12
        } else {
            255
        };
        let (offset, length) = (view.byte_offset(), view.byte_length());
        let Some(buffer) = view.buffer(scope) else { return empty(kind) };
        let size = buffer.byte_length();
        return match buffer.data() {
            Some(p) if length > 0 && offset <= size && length <= size - offset => Arg::Bytes { ptr: (p.as_ptr() as *mut u8).wrapping_add(offset), len: length, kind },
            _ => empty(kind),
        };
    }
    if let Ok(buffer) = v8::Local::<v8::ArrayBuffer>::try_from(v) {
        return match buffer.data() {
            Some(p) if buffer.byte_length() > 0 => Arg::Bytes { ptr: p.as_ptr() as *mut u8, len: buffer.byte_length(), kind: 1 },
            _ => empty(1),
        };
    }
    if let Ok(buffer) = v8::Local::<v8::SharedArrayBuffer>::try_from(v) {
        // (its backing store held by the buffer, an argument: alive during the call)
        let store = buffer.get_backing_store();
        return match store.data() {
            Some(p) if store.byte_length() > 0 => Arg::Bytes { ptr: p.as_ptr() as *mut u8, len: store.byte_length(), kind: 1 },
            _ => empty(1),
        };
    }
    Arg::None
}

#[cfg(feature = "webgl")]
fn webgl_value<'s>(scope: &mut v8::PinScope<'s, '_>, r: &lilyframe_webgl::Ret) -> v8::Local<'s, v8::Value> {
    use lilyframe_webgl::Ret;
    match r {
        Ret::Undefined => v8::undefined(scope).into(),
        Ret::Null => v8::null(scope).into(),
        Ret::Bool(b) => v8::Boolean::new(scope, *b).into(),
        Ret::Num(x) => v8::Number::new(scope, *x).into(),
        Ret::Str(s) => utf8(scope, s.as_bytes()).into(),
        Ret::Nums(v) => {
            let items: Vec<v8::Local<v8::Value>> = v.iter().map(|x| v8::Number::new(scope, *x).into()).collect();
            v8::Array::new_with_elements(scope, &items).into()
        }
        Ret::List(v) => {
            let items: Vec<v8::Local<v8::Value>> = v.iter().map(|x| webgl_value(scope, x)).collect();
            v8::Array::new_with_elements(scope, &items).into()
        }
    }
}

/// __dom.mediaSetup(), as dombind.c's: the media elements' script (src/media.js) compiled in the calling realm.
fn media_setup(scope: &mut v8::PinScope, _args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let code = utf8(scope, crate::media::source().as_bytes());
    let origin = origin(scope, "lilyframe:media.js", false);
    let Some(script) = v8::Script::compile(scope, code, Some(&origin)) else { return };
    if let Some(f) = script.run(scope) {
        rv.set(f);
    }
}

/// __dom.webglSetup(), as dombind.c's: WebGL's Web IDL surface (src/webgl.js) compiled in the calling realm, its
/// setup function; null without the feature (getContext('webgl') then gives null).
fn webgl_setup(scope: &mut v8::PinScope, _args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue<v8::Value>) {
    let source = crate::webgl::source();
    if source.is_empty() {
        rv.set_null();
        return;
    }
    let code = utf8(scope, source.as_bytes());
    let origin = origin(scope, "lilyframe:webgl.js", false);
    let Some(script) = v8::Script::compile(scope, code, Some(&origin)) else { return };
    if let Some(f) = script.run(scope) {
        rv.set(f);
    }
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

/// What the host keeps of the stack left when scripts are entered, under their frames, and what they may use when the host
/// gives no size: lilyjs.c's HOST_RESERVE and DEFAULT_STACK (half of what is left, 4 MiB once that is more than 8; 1 MiB),
/// set at each outermost entry (`enter`). V8 left the host 79 KiB at the scripts' deepest on a thread of 1 MiB, and
/// ignored the size asked (the audit's counter-check of 2026-11-25).
const HOST_RESERVE: usize = 4 << 20;
const DEFAULT_STACK: usize = 1 << 20;

// v8::Isolate::SetStackLimit, which the crate does not bind (its CreateParams' limit, given when the isolate is made, is
// overwritten when V8 sets up the thread's stack guard): a member function, `this` first (the x64 conventions).
#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
unsafe extern "C" {
    #[link_name = "?SetStackLimit@Isolate@v8@@QEAAX_K@Z"]
    fn v8_isolate_set_stack_limit(isolate: *mut c_void, limit: usize);
}
#[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
unsafe extern "C" {
    #[link_name = "_ZN2v87Isolate13SetStackLimitEm"]
    fn v8_isolate_set_stack_limit(isolate: *mut c_void, limit: usize);
}

/// The scripts' stack limit from here: what the host asked (`stack_size`, DEFAULT_STACK for 0), no more than the thread
/// has left less what the host keeps (HOST_RESERVE). Nothing when what is left is not known.
#[inline(never)]
fn limit_stack(isolate: &mut v8::Isolate, stack_size: usize) {
    let left = stack_left();
    if left == 0 {
        return;
    }
    let here = 0u8;
    let at = std::hint::black_box(&here) as *const u8 as usize;
    let reserve = (left / 2).min(HOST_RESERVE);
    let room = (if stack_size == 0 { DEFAULT_STACK } else { stack_size }).min(left - reserve);
    // SAFETY: a live isolate, locked and run on this thread (its C++ object: the crate's Isolate holds a pointer to it,
    // UnsafeRawIsolatePtr is that pointer, transparent); an address on this thread's stack, below here.
    unsafe {
        let real = std::mem::transmute::<v8::UnsafeRawIsolatePtr, *mut c_void>(isolate.as_raw_isolate_ptr());
        v8_isolate_set_stack_limit(real, at - room);
    }
}

pub unsafe fn lilyjs_new(host: LfjsHost, user: *mut c_void, memory_limit: usize, stack_size: usize, family: *const c_void) -> *mut Lfjs {
    let family = family as *const crate::memory::Family;
    if host.is_none() {
        return std::ptr::null_mut();
    }
    initialize();
    let preload = preload::Pending::start(engine_tag());
    let mut params = v8::CreateParams::default();
    let mut buffers = None;
    // Its family's memory (memory.rs): the world holds a reference of its own (lib.rs's World holds the other).
    let family = (memory_limit > 0).then(|| {
        if family.is_null() {
            crate::memory::Family::new(memory_limit)
        } else {
            // SAFETY: a live Family of an Arc (the caller's World holds it): one more reference, given back on drop.
            unsafe {
                Arc::increment_strong_count(family);
                Arc::from_raw(family)
            }
        }
    });
    if let Some(family) = &family {
        params = params.heap_limits(0, memory_limit);
        let budget = Arc::new(Budget { family: family.clone(), refused: Default::default() });
        buffers = Some(budget.clone());
        // SAFETY: the vtable's functions take the Budget the handle points to; its drop gives the Arc back.
        params = params.array_buffer_allocator(unsafe { v8::new_rust_allocator(Arc::into_raw(budget), &BUDGET_ALLOCATOR) });
    }
    let mut isolate = v8::Isolate::new(params);
    isolate.set_microtasks_policy(v8::MicrotasksPolicy::Explicit);
    isolate.set_oom_error_handler(out_of_heap);
    isolate.add_gc_epilogue_callback(marked, std::ptr::null_mut(), v8::GCType::kGCTypeMarkSweepCompact);
    isolate.set_host_initialize_import_meta_object_callback(import_meta);
    isolate.set_host_import_module_dynamically_callback(dynamic_import);
    isolate.set_promise_reject_callback(promise_reject);
    // SAFETY: this new isolate is on its creating thread, with no open handles. The
    // world keeps it on its owner thread under its Locker. Other threads use only
    // thread-safe handles, and the allocator's state is shared through Arc.
    let watchdog = Watchdog::start(isolate.thread_safe_handle());
    let collected = v8::GCType::kGCTypeScavenge | v8::GCType::kGCTypeMinorMarkSweep | v8::GCType::kGCTypeMarkSweepCompact;
    isolate.add_gc_epilogue_callback(told_to_end, Arc::as_ptr(&watchdog) as *mut c_void, collected);
    let Ok(shared) = (unsafe { isolate.try_into_shared() }) else { return std::ptr::null_mut() };
    let profile = crate::jsprof::enabled().then(|| crate::jsprof::start(shared.thread_safe_handle()));
    let watchdog_handle = shared.thread_safe_handle();
    let w = Box::into_raw(Box::new(World {
        preload,
        host,
        user,
        locker: None,
        context: None,
        realms: Vec::new(),
        realm_tags: Vec::new(),
        main_kind: 0,
        entries: Vec::new(),
        realm_doms: Vec::new(),
        page_doms: Vec::new(),
        own_dom: None,
        page: 0,
        calling: (0, 0),
        modules: HashMap::new(),
        module_names: HashMap::new(),
        builtin_scripts: Vec::new(),
        result: None,
        result_bytes: None,
        body: None,
        in_host: 0,
        native_around: Vec::new(),
        last_room: false,
        depth: 0,
        budget: 0,
        stack_size,
        memory_limit,
        wasm_module_bound: wasm_module_bound(memory_limit),
        out_of_memory: false,
        dead: false,
        heap_raised: false,
        buffers,
        family,
        published: std::cell::Cell::new(0),
        wasm_tracked: HashMap::new(),
        wasm_reserved: 0,
        wasm_next: 1,
        wasm_clone: Vec::new(),
        watchdog_handle,
        watchdog,
        profile,
        text: vec![0],
        error: vec![0],
        dom: std::ptr::null_mut(),
        uncached: Vec::new(),
        cache_hits: 0,
        trimming: None,
        trimmed: None,
        held: 0,
        isolate: shared,
    }));
    let world = unsafe { &mut *w };
    {
        let isolate = isolate_of(world);
        isolate.set_slot(WorldSlot(w));
        if memory_limit > 0 {
            isolate.add_near_heap_limit_callback(near_heap_limit, w as *mut c_void);
            world.watchdog.watch_memory(w);
        } else {
            isolate.add_near_heap_limit_callback(near_default_heap_limit, std::ptr::null_mut());
        }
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
    // What it published in its family goes with it (its ArrayBuffers are given back as V8 frees them).
    if let Some(family) = &w.family {
        family.publish(w.published.replace(0), 0);
    }
    drop(w);
    if !dom.is_null() {
        unsafe { dom::lfdom_free(dom) };
    }
    for d in realm_doms {
        unsafe { dom::lfdom_free(d) };
    }
}

/// A site's grant raised the world's limit (memory.rs, which set its family's): its own checks and WebAssembly's
/// bound follow; the heap grows to it when it reaches the limit it was made with (`near_heap_limit`). A world made
/// without a limit stays without one.
pub unsafe fn lilyjs_set_memory_limit(js: *mut Lfjs, memory_limit: usize) {
    let w = unsafe { &mut *(js as *mut World) };
    if w.memory_limit == 0 || memory_limit == 0 {
        return;
    }
    w.memory_limit = memory_limit;
    w.wasm_module_bound = wasm_module_bound(memory_limit);
}

pub unsafe fn lilyjs_set_budget(js: *mut Lfjs, milliseconds: u32) {
    unsafe { (*(js as *mut World)).budget = milliseconds };
}

/// One collection for a page that moves (`lfjs_collect_soon`), when there is garbage enough: whether one is under way,
/// which `lilyjs_trim_step` sees through. One asked again meanwhile goes on. (No code cache is taken with it: that is for
/// a page at rest.)
pub unsafe fn lilyjs_collect_soon(js: *mut Lfjs) -> bool {
    let w = unsafe { &mut *(js as *mut World) };
    if w.dead || w.depth > 0 {
        return false;
    }
    if w.trimming.is_none() && garbage_enough(w) {
        begin_trimming(w, 0);
    }
    w.locker = None;
    w.trimming.is_some()
}

/// The garbage a trim is worth: an eighth of the heap, or what half a minute left. (YouTube's page, still, works a little
/// every two seconds: it was stopped 270 ms every 2.3 s, for 2 to 5 MB.)
const GARBAGE_WORTH: usize = 4 << 20;
/// Or this much more room than its last trim left it, whatever is in it: a page somebody used keeps V8's young generation
/// as large as it became (GitHub's: 58 MB held for 34 used, 33 after a trim).
const ROOM_WORTH: usize = 12 << 20;
const TRIM_AGAIN: Duration = Duration::from_secs(30);

/// Whether a heap trimmed to `kept` bytes `since` ago, that uses `used` now, is worth collecting.
fn worth_trimming(used: usize, kept: usize, since: Duration) -> bool {
    used >= kept.saturating_add(if since >= TRIM_AGAIN { GARBAGE_WORTH } else { GARBAGE_WORTH.max(kept / 8) })
}

/// Whether `lilyjs_trim` has something to give back: never trimmed whole, code caches to take, or garbage enough. (The one
/// collection of a page that moved leaves its pages half empty: 8.2 MB for 5.4 used on an MDN page, 5.7 after two.)
pub unsafe fn lilyjs_worth_trimming(js: *mut Lfjs) -> bool {
    let w = unsafe { &mut *(js as *mut World) };
    if w.dead || w.depth > 0 {
        return false;
    }
    let whole = matches!(w.trimmed, Some((_, _, true)));
    let worth = !whole || !w.uncached.is_empty() || garbage_enough(w) || room_enough(w);
    w.locker = None;
    worth
}

/// Whether the world let go of enough since its heap was last trimmed, or never was.
fn garbage_enough(w: &mut World) -> bool {
    let Some((at, kept, _)) = w.trimmed else { return true };
    worth_trimming(isolate_of(w).get_heap_statistics().used_heap_size(), kept, at.elapsed())
}

/// The bytes the heap holds now, and held after its last trim (the tests').
#[cfg(test)]
pub unsafe fn held_and_trimmed(js: *mut Lfjs) -> (usize, usize) {
    let w = unsafe { &mut *(js as *mut World) };
    let now = isolate_of(w).get_heap_statistics().total_physical_size();
    w.locker = None;
    (now, w.held)
}

/// The last trim said to be `ago` old, with as much used as now (the tests').
#[cfg(test)]
pub unsafe fn trimmed_ago(js: *mut Lfjs, ago: Duration) {
    let w = unsafe { &mut *(js as *mut World) };
    let used = isolate_of(w).get_heap_statistics().used_heap_size();
    w.locker = None;
    w.uncached.clear();
    w.trimmed = Some((Instant::now() - ago, used, true));
}

/// Whether the heap has ROOM_WORTH to give back, some time after its last trim: for a page at rest, not one that moves,
/// which would take the room again at once.
fn room_enough(w: &mut World) -> bool {
    let held = w.held;
    w.trimmed.is_some_and(|(at, ..)| at.elapsed() >= TRIM_AGAIN) && isolate_of(w).get_heap_statistics().total_physical_size() >= held.saturating_add(ROOM_WORTH)
}

thread_local! {
    /// The full collections of this thread's isolate so far.
    static MARKED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// How many (the tests').
#[cfg(test)]
pub fn collections() -> u32 {
    MARKED.get()
}

/// After each collection, on the thread of its world: a worker told to end, that has run two seconds of a processor since and that V8 has
/// not stopped (a loop it unrolled: each of those makes something at every turn), sleeps here for good. Ending its process, the last
/// resort of a page, would be too much: the page is well. Not within a native function, which may hold what others wait for. (So does one
/// that V8 had busy so long in a function of its own, a JSON.parse of hundreds of megabytes, and that would have ended by itself. And
/// V8's collector of WebAssembly's code asks every isolate of the process: it waits for this one from then on, which hangs nothing, but
/// the code that better code replaced stays as long as its module.)
unsafe extern "C" fn told_to_end(_: v8::UnsafeRawIsolatePtr, _: v8::GCType, _: v8::GCCallbackFlags, dog: *mut c_void) {
    // SAFETY: the world's watchdog, which it holds as long as its isolate lives.
    let dog = unsafe { &*(dog as *const Watchdog) };
    if !dog.stopped() || NATIVE.with(|n| n.load(Ordering::Relaxed)) > 0 {
        return;
    }
    let now = (crate::cputime::now().as_micros() as u64).max(1);
    match dog.stop_seen.load(Ordering::Relaxed) {
        0 => dog.stop_seen.store(now, Ordering::Relaxed),
        seen if now - seen.min(now) >= TO_STOP.as_micros() as u64 => crate::workers::sleep_for_good(),
        _ => {}
    }
}

unsafe extern "C" fn marked(_: v8::UnsafeRawIsolatePtr, _: v8::GCType, _: v8::GCCallbackFlags, _: *mut c_void) {
    MARKED.set(MARKED.get().wrapping_add(1));
}

/// A trim in steps: its collections, each marked on V8's threads and in the tasks V8 posts to this one.
struct Trimming {
    /// The collections still to come after this one, and when the next may; whether there were any.
    left: u8,
    next: Option<Instant>,
    whole: bool,
    /// `MARKED` when this one was asked for.
    marked: u32,
    since: Instant,
    /// For the trace: the heap before, the steps taken and the longest.
    before: usize,
    steps: u32,
    longest: Duration,
}

/// Under this much used, the two collections of `lilyjs_trim` take a frame's time at most.
const TRIMMED_AT_ONCE: usize = 6 << 20;
/// Between two steps, and between two collections: V8 sweeps the first one's pages on its threads, and the next would wait
/// for them on this one.
const TRIM_STEPS_APART: Duration = Duration::from_millis(2);
const TRIMS_APART: Duration = Duration::from_millis(500);
/// Left to V8's threads once a collection is asked for: a task run at once ends the marking here, which waits for them all
/// (64 ms for YouTube's heap).
const MARKING: Duration = Duration::from_millis(50);
/// A collection V8 has not ended by then is left to it.
const TRIM_PATIENCE: Duration = Duration::from_secs(5);

unsafe extern "C" {
    /// The v8 crate's own binding, its level as wide as C++ reads it (`enum class MemoryPressureLevel`, an int).
    #[link_name = "v8__Isolate__MemoryPressureNotification"]
    fn memory_pressure(isolate: *mut c_void, level: c_int);
}

/// Moderate memory pressure: V8 starts an incremental marking that shrinks the heap, unless one is under way. (The crate's
/// `memory_pressure_notification` gives the level as a byte, of which C++ reads four: Apple's ABI has them zero, Windows'
/// leaves in them what the register held, and V8 took no notice. A page that always moves was never collected.)
fn ask_for_marking(isolate: &mut v8::Isolate) {
    const MODERATE: c_int = 1;
    // SAFETY: as the crate's own (isolate.rs, `as_real_ptr`): a raw isolate pointer is the isolate's address, which this
    // thread holds.
    unsafe {
        let real = std::mem::transmute::<v8::UnsafeRawIsolatePtr, *mut c_void>(isolate.as_raw_isolate_ptr());
        memory_pressure(real, MODERATE);
    }
}

/// Asks V8 for a trim's first collection, with `left` to come after it: moderate memory pressure starts a marking that
/// shrinks the heap, done on V8's threads and in small steps.
fn begin_trimming(w: &mut World, left: u8) {
    let isolate = isolate_of(w);
    let before = isolate.get_heap_statistics().total_physical_size();
    let t = Trimming { left, next: None, whole: left > 0, marked: MARKED.get(), since: Instant::now(), before, steps: 0, longest: Duration::ZERO };
    ask_for_marking(isolate);
    w.trimming = Some(t);
}

/// `lilyjs_trim`, about `milliseconds` of it: how long to wait for the next step, None when none is left. (Its two full collections stop the page 240 to
/// 280 ms for YouTube's 230 MB, two seconds after its last frame, when it may well be scrolled again.)
pub unsafe fn lilyjs_trim_step(js: *mut Lfjs, milliseconds: u32) -> Option<Duration> {
    let w = unsafe { &mut *(js as *mut World) };
    if w.dead || w.depth > 0 {
        return None;
    }
    // (One script's cache a step: V8 makes each in one go.)
    if w.trimming.is_none() && !w.uncached.is_empty() {
        let others = w.uncached.split_off(1);
        entry(js, |_, tc| {
            write_code_caches(tc, false);
            LFJS_OK
        });
        let w = unsafe { &mut *(js as *mut World) };
        w.uncached.extend(others);
        w.locker = None;
        return Some(TRIM_STEPS_APART);
    }
    let begun = Instant::now();
    let budget = Duration::from_millis(u64::from(milliseconds));
    let mut t = match w.trimming.take() {
        Some(t) => t,
        None => {
            if !unsafe { lilyjs_worth_trimming(js) } {
                return None;
            }
            let used = isolate_of(w).get_heap_statistics().used_heap_size();
            if used < TRIMMED_AT_ONCE {
                unsafe { lilyjs_trim(js) };
                return None;
            }
            trim_doms(w);
            begin_trimming(w, 1);
            w.locker = None;
            return Some(MARKING);
        }
    };
    let w = unsafe { &mut *(js as *mut World) };
    if MARKED.get() == t.marked && let Some(wait) = MARKING.checked_sub(t.since.elapsed()).filter(|wait| !wait.is_zero()) {
        w.trimming = Some(t);
        return Some(wait);
    }
    let isolate = isolate_of(w);
    if let Some(platform) = PLATFORM.get() {
        while begun.elapsed() < budget && v8::Platform::pump_message_loop(platform, isolate, false) {}
    }
    if MARKED.get() != t.marked && t.left > 0 {
        let next = *t.next.get_or_insert_with(|| Instant::now() + TRIMS_APART);
        if Instant::now() >= next {
            (t.left, t.next, t.marked, t.since) = (t.left - 1, None, MARKED.get(), Instant::now());
            ask_for_marking(isolate);
        }
    }
    t.steps += 1;
    t.longest = t.longest.max(begun.elapsed());
    let more = if MARKED.get() == t.marked { t.since.elapsed() < TRIM_PATIENCE } else { t.left > 0 };
    let wait = t.next.map_or(TRIM_STEPS_APART, |next| next.saturating_duration_since(Instant::now()));
    if !more && trace_heap() {
        eprintln!("{}; trimmed in {} steps, the longest {:.1} ms", heap_report(isolate, js as usize, t.before), t.steps, t.longest.as_secs_f64() * 1000.0);
    }
    if !more {
        let s = isolate.get_heap_statistics();
        w.trimmed = Some((Instant::now(), s.used_heap_size(), t.whole));
        w.held = s.total_physical_size();
    }
    w.trimming = more.then_some(t);
    w.locker = None;
    more.then_some(wait)
}

/// What the page's DOM and its workers' realms' keep to be quicker, given back.
fn trim_doms(w: &mut World) {
    for dom in std::iter::once(w.dom).chain(w.realm_doms.iter().copied()) {
        // SAFETY: the world's own and its workers' realms', live as long as it; no script of its is running.
        if let Some(dom) = unsafe { dom.as_mut() } {
            dom.trim();
            #[cfg(feature = "webgl")]
            crate::webgl::rest(dom);
        }
    }
}

pub unsafe fn lilyjs_trim(js: *mut Lfjs) {
    if js.is_null() {
        return;
    }
    let w = unsafe { &mut *(js as *mut World) };
    if w.dead || w.depth > 0 {
        return;
    }
    // The code caches not taken yet: now, the page at rest, rather than at a host entry of a busy one.
    if !w.uncached.is_empty() {
        entry(js, |_, tc| {
            write_code_caches(tc, false);
            LFJS_OK
        });
    }
    let w = unsafe { &mut *(js as *mut World) };
    w.trimming = None;
    trim_doms(w);
    {
        let isolate = isolate_of(w);
        let before = trace_heap().then(|| isolate.get_heap_statistics().total_physical_size());
        if let Some(platform) = PLATFORM.get() {
            while v8::Platform::pump_message_loop(platform, isolate, false) {}
        }
        isolate.low_memory_notification();
        if let Some(platform) = PLATFORM.get() {
            while v8::Platform::pump_message_loop(platform, isolate, false) {}
        }
        if let Some(before) = before {
            eprintln!("{}", heap_report(isolate, js as usize, before));
        }
        let s = isolate.get_heap_statistics();
        w.trimmed = Some((Instant::now(), s.used_heap_size(), true));
        w.held = s.total_physical_size();
    }
    w.locker = None;
}

/// Whether LFJS_TRACE_HEAP asks for each world's heap on the error output at each trim.
fn trace_heap() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LFJS_TRACE_HEAP").is_some())
}

/// One line on a world's heap: its physical size before the trim and after, what is used, what V8 mallocs, what lies
/// outside it (ArrayBuffers), its code, bytecode and script sources, and each space's physical size.
fn heap_report(isolate: &mut v8::Isolate, id: usize, before: usize) -> String {
    let mb = |b: usize| b as f64 / 1048576.0;
    let s = isolate.get_heap_statistics();
    let mut line = format!(
        "lfjs heap {id:x}: physical {:.1} -> {:.1} MB (total {:.1}, used {:.1}, malloced {:.1}, external {:.1}, contexts {} + {} detached)",
        mb(before),
        mb(s.total_physical_size()),
        mb(s.total_heap_size()),
        mb(s.used_heap_size()),
        mb(s.malloced_memory()),
        mb(s.external_memory()),
        s.number_of_native_contexts(),
        s.number_of_detached_contexts()
    );
    if let Some(c) = isolate.get_heap_code_and_metadata_statistics() {
        line += &format!(
            "; code {:.1}, bytecode {:.1}, external sources {:.1}",
            mb(c.code_and_metadata_size()),
            mb(c.bytecode_and_metadata_size()),
            mb(c.external_script_source_size())
        );
    }
    line += ";";
    for i in 0..isolate.number_of_heap_spaces() {
        if let Some(space) = isolate.get_heap_space_statistics(i) {
            if space.physical_space_size() >= 64 * 1024 {
                line += &format!(" {} {:.1}/{:.1}", space.space_name().to_string_lossy(), mb(space.space_used_size()), mb(space.physical_space_size()));
            }
        }
    }
    line
}

/// A world's heap as one JSON object, for `lfjs_heap_stats`: `world` (what it is: "page", "worker") and `label` (a
/// worker's name or script), then the keys unbound-electron's heap stats give a Node isolate (lib/heap-stats.cjs:
/// `heap` totals, each of `spaces`, in bytes), and `code` (compiled code, bytecode, script sources outside the heap).
pub unsafe fn lilyjs_heap_json(js: *mut Lfjs, world: &str, label: &str) -> String {
    let w = unsafe { &mut *(js as *mut World) };
    let outer = w.depth == 0;
    let isolate = isolate_of(w);
    let s = isolate.get_heap_statistics();
    let mut json = format!(
        "{{\"world\":{},\"label\":{},\"heap\":{{\"total\":{},\"used\":{},\"physical\":{},\"malloced\":{},\"external\":{},\"limit\":{},\"contexts\":{},\"detached\":{}}}",
        crate::json::quote(world),
        crate::json::quote(label),
        s.total_heap_size(),
        s.used_heap_size(),
        s.total_physical_size(),
        s.malloced_memory(),
        s.external_memory(),
        s.heap_size_limit(),
        s.number_of_native_contexts(),
        s.number_of_detached_contexts()
    );
    if let Some(c) = isolate.get_heap_code_and_metadata_statistics() {
        json += &format!(
            ",\"code\":{{\"code\":{},\"bytecode\":{},\"sources\":{}}}",
            c.code_and_metadata_size(),
            c.bytecode_and_metadata_size(),
            c.external_script_source_size()
        );
    }
    json += ",\"spaces\":[";
    for i in 0..isolate.number_of_heap_spaces() {
        if let Some(space) = isolate.get_heap_space_statistics(i) {
            if i > 0 {
                json.push(',');
            }
            json += &format!(
                "{{\"name\":{},\"size\":{},\"used\":{},\"physical\":{}}}",
                crate::json::quote(&space.space_name().to_string_lossy()),
                space.space_size(),
                space.space_used_size(),
                space.physical_space_size()
            );
        }
    }
    json += "]}";
    if outer {
        w.locker = None;
    }
    json
}

/// Runs `f` in the world's main context under a TryCatch, as an entry point from the host.
fn entry(js: *mut Lfjs, f: impl FnOnce(&mut World, &mut v8::PinnedRef<'_, v8::TryCatch<v8::HandleScope>>) -> c_int) -> c_int {
    let w = unsafe { &mut *(js as *mut World) };
    // An outermost entry from a thread with too little stack left for V8's own C++ under the scripts (lib.rs,
    // MIN_STACK): refused, where it overflowed the thread (the audit's counter-check of 2026-11-26).
    if w.depth == 0 && too_little_stack() {
        set_text(&mut w.error, b"too little stack left on this thread to run scripts");
        return LFJS_EXCEPTION;
    }
    enter(w);
    let status = 'run: {
        if w.dead {
            let text = out_of_memory_text(w.memory_limit);
            set_text(&mut w.error, text.as_bytes());
            break 'run LFJS_INTERRUPTED;
        }
        if w.depth == 1 {
            forget_parked(w);
        }
        let isolate = isolate_of(w);
        if w.depth == 1 && over_limit(isolate, w) {
            w.dead = true;
            let text = out_of_memory_text(w.memory_limit);
            set_text(&mut w.error, text.as_bytes());
            break 'run LFJS_INTERRUPTED;
        }
        v8::scope!(let hs, isolate);
        let own = w.realms.get((w.page - 1) as usize).and_then(Option::as_ref);
        let context = v8::Local::new(hs, own.or(w.context.as_ref()).unwrap());
        let scope = &mut v8::ContextScope::new(hs, context);
        v8::tc_scope!(let tc, scope);
        let w = world(tc);
        let status = crate::panics::caught("entry", || f(w, tc));
        let w = world(tc);
        let status = status.unwrap_or_else(|| {
            set_text(&mut w.error, crate::panics::MESSAGE.as_bytes());
            LFJS_EXCEPTION
        });
        if w.depth == 1 && w.preload.as_ref().is_some_and(preload::Pending::expired) {
            w.preload = None;
        }
        status
    };
    let w = unsafe { &mut *(js as *mut World) };
    let (stopped, out_of_memory) = leave(w);
    if out_of_memory {
        let text = out_of_memory_text(w.memory_limit);
        set_text(&mut w.error, text.as_bytes());
        return LFJS_INTERRUPTED;
    }
    if stopped && status != LFJS_OK {
        return LFJS_INTERRUPTED;
    }
    status
}

/// Prepare the same source and seal as eval_call. Never register or instantiate a module,
/// resolve its imports, run a script or pump jobs during a host build.
pub(crate) unsafe fn cache_script(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int {
    use v8::script_compiler::{CompileOptions, NoCacheReason, Source};
    let bytes = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let name = if filename.is_null() { "<script>".into() } else { unsafe { CStr::from_ptr(filename) }.to_string_lossy() };
    let imported = module == 2;
    let module = module != 0;
    entry(js, |w, tc| {
        // Imports go through source_text even below MIN_MAPPED and are keyed
        // by the bytes it produced. Script elements instead follow eval_call.
        let (text, file) = if imported {
            let (text, latin1) = source_text(tc, bytes, Some(crate::code_cache::EVERY));
            (text, cache_file(tc, text, Some(latin1.as_deref().unwrap_or(bytes)), true, &name, Some(crate::code_cache::EVERY)))
        } else {
            let text = utf8(tc, bytes);
            let text = big_source(tc, text, Some(crate::code_cache::EVERY));
            (text, cache_file(tc, text, None, module, &name, Some(crate::code_cache::EVERY)))
        };
        let Some((path, id)) = file else {
            set_text(&mut w.error, b"no code cache for this source");
            return LFJS_EXCEPTION;
        };
        let origin = origin(tc, &name, module);
        let mut source = Source::new(text, Some(&origin));
        let data = if module {
            let Some(m) = v8::script_compiler::compile_module2(tc, &mut source, CompileOptions::EagerCompile, NoCacheReason::NoReason) else {
                return take_exception(w, tc);
            };
            m.get_unbound_module_script(tc).create_code_cache()
        } else {
            let Some(s) = v8::script_compiler::compile(tc, &mut source, CompileOptions::EagerCompile, NoCacheReason::NoReason) else {
                return take_exception(w, tc);
            };
            s.get_unbound_script(tc).create_code_cache()
        };
        if data.is_some_and(|data| crate::code_cache::store(&path, engine_tag(), module, &id, &data)) {
            LFJS_OK
        } else {
            set_text(&mut w.error, b"could not write code cache");
            LFJS_EXCEPTION
        }
    })
}

pub unsafe fn lilyjs_eval(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int {
    let code = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let name = if filename.is_null() { "<script>".to_string() } else { unsafe { CStr::from_ptr(filename) }.to_string_lossy().into_owned() };
    entry(js, |w, tc| {
        let kept = crate::code_cache::may_keep(&name);
        let (source, _) = source_text(tc, code, kept);
        match evaluate(tc, source, &name, module != 0, kept) {
            None => take_exception(w, tc),
            Some(value) if module != 0 => {
                // A module evaluates to a promise (top-level await): its jobs run now, its rejection is the error.
                tc.perform_microtask_checkpoint();
                match v8::Local::<v8::Promise>::try_from(value) {
                    Ok(p) if p.state() == v8::PromiseState::Rejected => {
                        let e = p.result(tc);
                        // (Given to the host as the error: not a rejection left unhandled too.)
                        p.mark_as_handled();
                        tell_rejection(tc, p, e, true);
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

/// Inside a host call: `__lily_host` returns an ArrayBuffer of these bytes, taken as they are, not copied.
pub unsafe fn lilyjs_result_bytes(js: *mut Lfjs, bytes: crate::ResultBytes) {
    let w = unsafe { &mut *(js as *mut World) };
    if w.in_host > 0 {
        w.result_bytes = Some(bytes);
    }
}

/// Inside a host call: its third argument's pieces, when it was an array of typed arrays; taken.
pub unsafe fn lilyjs_body(js: *mut Lfjs) -> Option<crate::net::Body> {
    let w = unsafe { &mut *(js as *mut World) };
    w.body.take()
}

/// The bytes a world's heap uses (`lfjs_heap_stats`'s `heap.used`), from the isolate's totals only: no walk of the heap.
pub unsafe fn lilyjs_heap_used(js: *mut Lfjs) -> u64 {
    let w = unsafe { &mut *(js as *mut World) };
    let outer = w.depth == 0;
    let used = isolate_of(w).get_heap_statistics().used_heap_size() as u64;
    if outer {
        w.locker = None;
    }
    used
}

pub unsafe fn lilyjs_memory_used(js: *mut Lfjs) -> usize {
    let w = unsafe { &mut *(js as *mut World) };
    let outer = w.depth == 0;
    let reserved = w.wasm_reserved;
    let isolate = isolate_of(w);
    let used = memory_in_use(isolate, reserved);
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

/// The main realm's kind (a worker's world is a worker's scope), set before its scripts run.
pub unsafe fn lilyjs_set_main_kind(js: *mut Lfjs, kind: i32) {
    unsafe { (*(js as *mut World)).main_kind = kind };
}

/// From any thread, the world alive: its scripts stopped now and from now on (a worker terminated, workers.rs).
pub unsafe fn lilyjs_interrupt(js: *mut Lfjs) {
    // SAFETY: a live world; its watchdog is set when it is made and never changes.
    unsafe { (*(js as *const World)).watchdog.interrupt() };
}

/// From any thread, the world alive: a break for the host in the script it runs (`turn_interrupt`), or in the next one.
pub unsafe fn lilyjs_ask_turn(js: *mut Lfjs) {
    // SAFETY: as `lilyjs_interrupt`'s.
    let w = unsafe { &*(js as *const World) };
    w.watchdog.handle.request_interrupt(turn_interrupt, js.cast());
}

/// The user pointer given for the page the host is in (the bridge's World: lilyjs_new's, lilyjs_new_page's), as lilyjs.c's.
pub unsafe fn lilyjs_user(js: *mut Lfjs) -> *mut c_void {
    if js.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: a live world.
    let w = unsafe { &*(js as *const World) };
    user_of(w, w.page)
}

pub unsafe fn lilyjs_set_dom_bytecode(_js: *mut Lfjs, _data: *const u8, _length: usize) {}

/// The world's native DOM (null for a world without it).
pub unsafe fn lilyjs_dom(js: *mut Lfjs) -> *mut c_void {
    unsafe { (*(js as *mut World)).dom as *mut c_void }
}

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

