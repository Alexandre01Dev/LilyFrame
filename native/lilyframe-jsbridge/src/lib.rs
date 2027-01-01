//! LilyFrame's JS bridge: QuickJS (quickjs-ng 0.18.0, compiled in by build.rs) and an emulated DOM (`dom.js`, embedded),
//! behind the C ABI of `include/lilyframe_jsbridge.h`. The engine's side is C (`lilyjs.c`); this crate exports it under
//! the `lfjs_` names and installs the DOM, so any host (FrogEngine's C# host, FrogLight without .NET, a C program) loads
//! one library. See `include/lilyframe_jsbridge.h` for the protocol.

// As std's, but a line to a stream nobody reads any more is dropped: std's stop the program there, and the browser that
// started this one may have ended (its pipe is then closed).
#[cfg(not(test))]
#[allow(unused_macros)]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*) + "\n";
        let _ = ::std::io::Write::write_all(&mut ::std::io::stderr(), line.as_bytes());
    }};
}

pub mod caps;
pub mod code_cache;
pub(crate) mod cputime;
pub mod private_dir;
pub mod dom;
pub mod idb;
/// A canvas's pixels as PNG or JPEG (`__dom.image`): toDataURL, toBlob, convertToBlob.
pub mod image;
pub mod canvas2d;
/// What the V8 bridge checks and changes in a WebAssembly module before compiling it (its size, its memories' maximum).
pub mod wasm;
mod fields;
mod json;
mod panics;
pub mod latin1;
/// The memory a page's world and its workers share, and a site's grant of more (`capability scripts memory=…`).
pub mod memory;
mod net;
mod world;
/// Web Crypto's native side (`__dom.crypto`): the system's primitives, the worlds' keys.
pub mod crypto;
mod ports;
/// The build stamp (build.rs, `lfjs_source_stamp`): the commit this library was built from.
pub mod stamp;
mod trust;
mod workers;
/// WebGL's binding (the feature `webgl`): a world's contexts (native/lilyframe-webgl) and the bridges' one call to them.
pub mod webgl;
mod media;

use std::ffi::{c_char, c_int, c_void};

/// One isolated world (lilyjs.c's `lilyjs`).
#[repr(C)]
pub struct Lfjs {
    _private: [u8; 0],
}

/// The host's side of `__lily_host(op, arg)`.
pub type LfjsHost =
    Option<unsafe extern "C" fn(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int>;

pub const LFJS_ABI_VERSION: u32 = 1;
pub const LFJS_OK: c_int = 0;
pub const LFJS_EXCEPTION: c_int = 1;
pub const LFJS_INTERRUPTED: c_int = 2;
pub const LFJS_NO_FUNCTION: c_int = 3;
pub const LFJS_DOM: u32 = 1;

#[cfg(test)]
include!("dom_source.rs");
#[cfg(test)]
mod lighter;

/// The emulated DOM, run first in a world created with `LFJS_DOM`. Only the crate's tests install extra hooks.
#[cfg(test)]
pub static DOM_SOURCE: &str = dom_source!(cfg!(target_os = "macos"), include_str!("tests/hooks.js"));
#[cfg(all(not(test), not(feature = "compact-dom")))]
pub static DOM_SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/dom.js"));

/// The C ABI and V8 borrow this NUL-terminated source for the lifetime of the process.
#[cfg(all(not(test), feature = "compact-dom"))]
pub static DOM_SOURCE: std::sync::LazyLock<String> = std::sync::LazyLock::new(unpack_dom);

#[cfg(feature = "compact-dom")]
fn unpack_dom() -> String {
    let len: usize = include!(concat!(env!("OUT_DIR"), "/dom.len"));
    // Keep the header and the DEFLATE stream together for the launcher's feature scan.
    #[used]
    static BLOCK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dom.deflate"));
    let packed = &BLOCK[b"LFJS_DOM_v1\0".len() + 8..];
    let bytes = miniz_oxide::inflate::decompress_to_vec_with_limit(packed, len).expect("embedded DOM");
    assert!(bytes.len() == len && bytes.last() == Some(&0));
    String::from_utf8(bytes).expect("embedded DOM is UTF-8")
}

#[cfg(all(test, feature = "compact-dom"))]
#[test]
fn compact_dom_matches_the_production_script_byte_for_byte() {
    assert!(unpack_dom() == lighter::lighter(dom_source!(cfg!(target_os = "macos"), "")));
}

// The engine's side: lilyjs.c (QuickJS) or v8world.rs (V8), the same functions.
#[cfg(feature = "v8")]
mod jsprof;
// V8's pages given back dropped on macOS, as V8 asks (its madvise refused for an inaccessible page).
#[cfg(all(target_os = "macos", feature = "v8"))]
pub(crate) mod page_discard;
#[cfg(feature = "v8")]
mod v8world;
#[cfg(all(feature = "v8", unix))]
pub mod node;
#[cfg(feature = "v8")]
use v8world::*;
// JavaScriptCore or Hermes: the same functions over an engine-neutral layer (neutral.rs), ES modules rewritten (esm.rs).
#[cfg(any(feature = "jsc", feature = "hermes"))]
mod esm;
#[cfg(any(feature = "jsc", feature = "hermes"))]
mod neutral;
#[cfg(feature = "jsc")]
mod jscworld;
#[cfg(feature = "hermes")]
mod hermesworld;
#[cfg(any(feature = "jsc", feature = "hermes"))]
use neutral::*;

#[cfg(lfjs_quickjs)]
unsafe extern "C" {
    fn lilyjs_engine_version() -> *const c_char;
    fn lilyjs_new(host: LfjsHost, user: *mut c_void, memory_limit: usize, stack_size: usize, family: *const c_void) -> *mut Lfjs;
    fn lilyjs_set_memory_limit(js: *mut Lfjs, memory_limit: usize);
    fn lilyjs_free(js: *mut Lfjs);
    fn lilyjs_set_budget(js: *mut Lfjs, milliseconds: u32);
    fn lilyjs_eval(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int;
    fn lilyjs_call(js: *mut Lfjs, name: *const c_char, arg: *const c_char, length: usize) -> c_int;
    fn lilyjs_run_jobs(js: *mut Lfjs) -> c_int;
    fn lilyjs_text(js: *mut Lfjs, length: *mut usize) -> *const c_char;
    fn lilyjs_error(js: *mut Lfjs, length: *mut usize) -> *const c_char;
    fn lilyjs_result(js: *mut Lfjs, text: *const c_char, length: usize);
    fn lilyjs_result_buffer(js: *mut Lfjs, bytes: *const u8, length: usize);
    fn lilyjs_result_lent(js: *mut Lfjs, bytes: *mut u8, length: usize, keep: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, usize) -> *mut c_void, owner: *mut c_void) -> c_int;
    fn lilyjs_memory_used(js: *mut Lfjs) -> usize;
    fn lilyjs_source_hash(code: *const c_char, length: usize) -> u64;
    fn lilyjs_compile(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, flags: u32) -> c_int;
    fn lilyjs_add_bytecode(js: *mut Lfjs, data: *const u8, length: usize) -> c_int;
    fn lilyjs_add_bytecode_file(js: *mut Lfjs, path: *const c_char) -> c_int;
    fn lilyjs_run_bytecode(js: *mut Lfjs, data: *const u8, length: usize) -> c_int;
    fn lilyjs_bytecode_hits(js: *mut Lfjs) -> u32;
    fn lilyjs_user(js: *mut Lfjs) -> *mut c_void;
    fn lilyjs_new_page(js: *mut Lfjs, user: *mut c_void, realm: c_int) -> c_int;
    fn lilyjs_enter_page(js: *mut Lfjs, page: c_int) -> c_int;
    fn lilyjs_free_page(js: *mut Lfjs, page: c_int);
    fn lilyjs_set_dom_bytecode(js: *mut Lfjs, data: *const u8, length: usize);
    fn lilyjs_install_dom(js: *mut Lfjs, dom: *mut c_void);
    fn lilyjs_dom(js: *mut Lfjs) -> *mut c_void;
    fn lilyjs_calling_realm(js: *mut Lfjs, kind: *mut c_int) -> c_int;
    fn lilyjs_interrupt(js: *mut Lfjs);
    fn lilyjs_ask_turn(js: *mut Lfjs);
    fn lilyjs_set_main_kind(js: *mut Lfjs, kind: c_int);
    fn lilyjs_trim(js: *mut Lfjs);
}

/// Runs `f`, which waits for the user for as long as they take: none of that time is a script's, of any world entered on this
/// thread (their budgets).
pub(crate) fn waiting<T>(f: impl FnOnce() -> T) -> T {
    #[cfg(feature = "v8")]
    v8world::stand_by(true);
    // (What the host does meanwhile, its windows drawn: this thread's time, not the script's.)
    let begun = cputime::now();
    let answer = f();
    dom::put_off_by(cputime::now().saturating_sub(begun));
    #[cfg(feature = "v8")]
    v8world::stand_by(false);
    answer
}

/// The realm whose script is in the host call in progress, as the engine knows it (the context the call comes from):
/// its id (0 the page's) and its kind (trust.rs: REALM_MAIN, REALM_FRAME, REALM_WORKER).
pub(crate) fn calling_realm(js: *mut Lfjs) -> (i32, i32) {
    let world = world::World::of(js);
    // A worker's request served by this world's thread (workers.rs): a worker asks.
    if let Some(serving) = world.and_then(|w| w.serving.get()) {
        return serving;
    }
    let mut kind: c_int = 0;
    // SAFETY: a live world (the shim is called by its engine, inside a host call).
    let id = unsafe { lilyjs_calling_realm(js, &mut kind) };
    // A worker's world (workers.rs): its main realm is a worker's scope.
    if kind == trust::REALM_MAIN && world.is_some_and(|w| w.is_worker()) {
        return (id, trust::REALM_WORKER);
    }
    (id, kind)
}

/// For the host, during its callback: the kind of the realm whose script asks (0 the page's, 1 an iframe's realm, 2 a
/// worker's, 3 that of a worker of an opaque origin, `trust::REALM_WORKER_APART`; 0 outside a call). A host serves another
/// realm nothing the page was granted (the counter-check of 2026-11-25, R1: a worker read the page's granted folders
/// through `fetch('file:…')`).
///
/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_calling_realm(js: *mut Lfjs) -> c_int {
    let kind = calling_realm(js).1;
    let apart = kind == trust::REALM_WORKER && world::World::of(js).is_some_and(|w| w.serving_apart.get());
    if apart { trust::REALM_WORKER_APART } else { kind }
}

/// Starts a Node program on an isolate and a thread of its own (src/node): `options` is JSON (UTF-8, `length` bytes):
/// `main` (the script's path), `args`, `execPath`, `execArgv`, `env` (an object), `cwd`, `stdio` ("inherit", the
/// default, or "ignore"), `trimAfter` (ms at rest before its heap is given back; none by default), `name` (its
/// thread's). Its id, 0 when it could not start; `on_exit(user, id, code)` is called on its thread once it has ended.
///
/// # Safety
/// `options` points to `length` readable bytes; `on_exit`, when given, may be called from another thread.
#[cfg(all(feature = "v8", unix))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_node_start(options: *const std::ffi::c_char, length: usize, on_exit: node::LfjsNodeExit, user: *mut c_void) -> u32 {
    // SAFETY: as this function's own contract.
    unsafe { lfjs_node_start_piped(options, length, on_exit, None, user) }
}

/// `lfjs_node_start`, its program talking to the caller rather than to the process's stdout and stderr: `on_output(user,
/// id, kind, bytes, length)` gets, on the program's thread, what it writes to its stdout (1) and stderr (2), the JSON of
/// each `process.send` (3) and its `process.disconnect` (4). `lfjs_node_input` gives it its stdin and its messages. Two
/// more options: `ipc` (true: `process.send`, `process.on('message')` and `process.connected`, as a child `fork` started
/// with `serialization: 'json'`) and `stdio: "pipe"` (`process.stdin` reads what `lfjs_node_input` gives it).
///
/// # Safety
/// As `lfjs_node_start`'s; `on_output`, when given, is called from another thread, its bytes valid for the call only.
#[cfg(all(feature = "v8", unix))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_node_start_piped(
    options: *const std::ffi::c_char,
    length: usize,
    on_exit: node::LfjsNodeExit,
    on_output: node::LfjsNodeOutput,
    user: *mut c_void,
) -> u32 {
    if options.is_null() {
        return 0;
    }
    // SAFETY: the caller's bytes.
    let bytes = unsafe { std::slice::from_raw_parts(options.cast::<u8>(), length) };
    let Ok(text) = std::str::from_utf8(bytes) else { return 0 };
    node::start(text, on_exit, on_output, user)
}

/// Gives the program `id` what its host sends it: `kind` 0 bytes for its stdin, 1 its stdin's end, 3 a message (JSON,
/// UTF-8: its `process.on('message')`), 4 the channel closed (its `disconnect` event). 1 when given, 0 when no such
/// program runs (it ended), -1 for a kind there is not.
///
/// # Safety
/// `bytes` points to `length` readable bytes (or is null with `length` 0).
#[cfg(all(feature = "v8", unix))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_node_input(id: u32, kind: i32, bytes: *const u8, length: usize) -> i32 {
    if !matches!(kind, node::IN_STDIN | node::IN_STDIN_END | node::IN_MESSAGE | node::IN_DISCONNECT) {
        return -1;
    }
    let data = if bytes.is_null() || length == 0 {
        Vec::new()
    } else {
        // SAFETY: the caller's bytes.
        unsafe { std::slice::from_raw_parts(bytes, length) }.to_vec()
    };
    node::input(id, kind, data) as i32
}

/// Ends a program `lfjs_node_start` started (its `on_exit` follows, on its thread).
#[cfg(all(feature = "v8", unix))]
#[unsafe(no_mangle)]
pub extern "C" fn lfjs_node_stop(id: u32) {
    node::stop(id);
}

/// Hints the JS engine that the world is idle so it can compact its heap and release unused pages (`lfjs_trim`).
///
/// # Safety
/// `js` is a live world (or null), called on its owning thread outside a nested host callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_trim(js: *mut Lfjs) {
    if !js.is_null() {
        unsafe { lilyjs_trim(js) };
    }
}

/// `lfjs_trim`, when the world let go of enough since the last one: a page that works a little at each of its rests is not
/// stopped each time by two full collections. 1 if it was trimmed (always, under the other engines than V8).
///
/// # Safety
/// `js` is a live world (or null), called on its owning thread outside a nested host callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_trim_if_worth(js: *mut Lfjs) -> c_int {
    #[cfg(feature = "v8")]
    if !js.is_null() && !unsafe { v8world::lilyjs_worth_trimming(js) } {
        return 0;
    }
    unsafe { lfjs_trim(js) };
    1
}

/// `lfjs_trim_if_worth` in small steps, for a page somebody may touch meanwhile: about `milliseconds` of work a call, then
/// how long to wait for the next one, in milliseconds; 0 when none is left. (V8 ends a collection in one go: 20 ms for a
/// heap of 200 MB.) A heap of a few megabytes, and those of the other engines, are trimmed whole by the first call.
///
/// # Safety
/// `js` is a live world (or null), called on its owning thread outside a nested host callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_trim_step(js: *mut Lfjs, milliseconds: u32) -> c_int {
    #[cfg(feature = "v8")]
    if !js.is_null() {
        return unsafe { v8world::lilyjs_trim_step(js, milliseconds) }.map_or(0, |wait| wait.as_millis().clamp(1, 60_000) as c_int);
    }
    let _ = milliseconds;
    unsafe { lfjs_trim(js) };
    0
}

/// Asks for a collection of the world's heap in small steps, for a page always moving (which `lfjs_trim` waits for in
/// vain), when the world let go of enough since the last one: 1 when one is under way, this one or another, for
/// `lfjs_trim_step` to see through, 0 when it is not worth it, -1 under the other engines than V8, whose collections stop
/// the page.
///
/// # Safety
/// `js` is a live world (or null), called on its owning thread outside a nested host callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_collect_soon(js: *mut Lfjs) -> c_int {
    #[cfg(feature = "v8")]
    if !js.is_null() {
        return c_int::from(unsafe { v8world::lilyjs_collect_soon(js) });
    }
    let _ = js;
    if cfg!(feature = "v8") { 0 } else { -1 }
}

/// Gives the bridge the host's rule for what a page's scripts may leave on the disk (code_cache.rs): `kept` is asked with
/// the address a script is loaded by, or the name an inline one has, on the thread that compiles it; 0 has neither its
/// compiled code nor its text kept, nor read there. `site` writes the 16 bytes that name whose entries the page running on
/// the thread has (another's are never read for it; zeros: every page's) and returns 1, or 0 for none. For every world of
/// the process, the first ones given.
///
/// # Safety
/// Both may be called from any thread until the process ends.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_keep_rule(kept: code_cache::KeptRule, site: code_cache::SiteRule) {
    code_cache::set_keep_rule(kept, site);
}

/// What the world's JS engine holds, and its workers' (each on its thread, a JS engine of its own), as one JSON object
/// in UTF-8: `{"engine", "at" (ms since 1970), "worlds": [the world's own first ("world": "page"), then each worker's
/// ("world": "worker", "label": its name or script), its own workers' too]}`, each with its heap's totals and spaces in
/// bytes as unbound-electron's heap stats give a Node isolate's (lib/heap-stats.cjs; V8's code and bytecode besides). A
/// worker's is the one it gave last: at each rest (`lfjs_trim`), and every two seconds while it runs once this was asked
/// for. Only this world's workers are given, not those of another world of the process.
/// The text is the thread's until its next call; `length` (when not null) gets its length.
///
/// # Safety
/// `js` is a live world, called on its owning thread outside a host callback; `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_heap_stats(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    HEAPS_WANTED.store(true, std::sync::atomic::Ordering::Relaxed);
    let mut worlds = vec![unsafe { heap_json(js, "page", "") }];
    // Its workers share its hub (workers.rs `run`): theirs and their own workers', none of another world's.
    if let Some(hub) = world::World::of(js).and_then(|w| w.slot_if_made::<ports::Ports>()).map(|p| hub_key(&p.hub)) {
        worlds.extend(
            HEAPS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|h| h.hub == hub && h.js != js as usize && !h.json.is_empty()).map(|h| h.json.clone()),
        );
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let engine = if cfg!(feature = "v8") { "v8" } else if cfg!(feature = "jsc") { "javascriptcore" } else if cfg!(feature = "hermes") { "hermes" } else { "quickjs" };
    let text = format!("{{\"engine\":\"{engine}\",\"at\":{at},\"worlds\":[{}]}}\0", worlds.join(","));
    HEAP_TEXT.with(|t| {
        let mut t = t.borrow_mut();
        *t = text.into_bytes();
        if !length.is_null() {
            unsafe { *length = t.len() - 1 };
        }
        t.as_ptr().cast()
    })
}

/// The last heap each worker gave (`record_heap`): what `lfjs_heap_stats` gives besides the world's own.
static HEAPS: std::sync::Mutex<Vec<GivenHeap>> = std::sync::Mutex::new(Vec::new());

/// A worker's heap as it last gave it: its world, the hub it shares with the page that made it, the JSON (empty until
/// it gave one: only its use was asked for), and the bytes it uses (`heap_used`).
struct GivenHeap {
    hub: usize,
    js: usize,
    json: String,
    used: u64,
}

/// The bytes the world's JS heap and its workers' use (the sum of `lfjs_heap_stats`'s `heap.used`), read cheaply: the
/// engine's totals only. `lfjs_heap_stats` gives V8's code statistics, which walk the whole heap (10 to 36 ms a page's
/// heap, on its thread) and made every running worker walk its own every two seconds: a memory budget asking every
/// 500 ms paused VsCompiled's window so. A worker's is the one it gave last: at each rest, and every two seconds while it
/// runs once this was asked for.
///
/// # Safety
/// `js` is a live world, called on its owning thread outside a host callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_heap_used(js: *mut Lfjs) -> u64 {
    USED_WANTED.store(true, std::sync::atomic::Ordering::Relaxed);
    let own = unsafe { heap_used(js) };
    let Some(hub) = world::World::of(js).and_then(|w| w.slot_if_made::<ports::Ports>()).map(|p| hub_key(&p.hub)) else { return own };
    let heaps = HEAPS.lock().unwrap_or_else(|e| e.into_inner());
    own + heaps.iter().filter(|h| h.hub == hub && h.js != js as usize).map(|h| h.used).sum::<u64>()
}

/// Whether `lfjs_heap_used` was asked for: a running worker then gives what its heap uses every two seconds too (its
/// totals, not its JSON).
static USED_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The bytes one world's heap uses, from its engine's totals.
unsafe fn heap_used(js: *mut Lfjs) -> u64 {
    #[cfg(feature = "v8")]
    return unsafe { lilyjs_heap_used(js) };
    #[cfg(not(feature = "v8"))]
    return unsafe { lilyjs_memory_used(js) } as u64;
}

/// A hub by its address: what a page and its workers share.
pub(crate) fn hub_key(hub: &std::sync::Arc<ports::Hub>) -> usize {
    std::sync::Arc::as_ptr(hub) as usize
}
/// Whether `lfjs_heap_stats` was asked for: a running worker then gives its heap every two seconds too, not only at
/// its rests.
static HEAPS_WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

thread_local! {
    /// The text the last `lfjs_heap_stats` of this thread gave.
    static HEAP_TEXT: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// One world's heap as JSON (`lfjs_heap_stats`); an engine that cannot say more gives what it uses.
unsafe fn heap_json(js: *mut Lfjs, world: &str, label: &str) -> String {
    #[cfg(feature = "v8")]
    return unsafe { lilyjs_heap_json(js, world, label) };
    #[cfg(not(feature = "v8"))]
    return format!(
        "{{\"world\":{},\"label\":{},\"heap\":{{\"used\":{}}}}}",
        json::quote(world),
        json::quote(label),
        unsafe { lilyjs_memory_used(js) }
    );
}

/// A worker's heap given from its thread, now when `at_rest`, else when it was asked for and two seconds have gone
/// since the last; `hub` is its page's (`hub_key`), `last` when it last gave it. Its JSON (`lfjs_heap_stats`, which
/// walks the heap under V8) at rest and when that was asked for; else only what it uses (`lfjs_heap_used`).
pub(crate) fn record_heap(js: *mut Lfjs, hub: usize, label: &str, at_rest: bool, last: &mut Option<std::time::Instant>) {
    use std::sync::atomic::Ordering::Relaxed;
    let (json_wanted, used_wanted) = (HEAPS_WANTED.load(Relaxed), USED_WANTED.load(Relaxed));
    let due = at_rest || ((json_wanted || used_wanted) && last.is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(2)));
    if !due {
        return;
    }
    *last = Some(std::time::Instant::now());
    let json = (at_rest || json_wanted).then(|| unsafe { heap_json(js, "worker", label) });
    let used = unsafe { heap_used(js) };
    let mut heaps = HEAPS.lock().unwrap_or_else(|e| e.into_inner());
    match heaps.iter_mut().find(|h| h.js == js as usize) {
        Some(h) => {
            if let Some(json) = json {
                h.json = json;
            }
            h.used = used;
        }
        None => heaps.push(GivenHeap { hub, js: js as usize, json: json.unwrap_or_default(), used }),
    }
}

/// A worker's world freed: its heap no longer given.
pub(crate) fn forget_heap(js: *mut Lfjs) {
    HEAPS.lock().unwrap_or_else(|e| e.into_inner()).retain(|h| h.js != js as usize);
}

pub const LFJS_BAD_BYTECODE: c_int = 4;
pub const LFJS_BYTECODE_MODULE: u32 = 1;
pub const LFJS_BYTECODE_STRIP: u32 = 2;

/// The DOM's bytecode, loaded or compiled by the first world of the process and shared with its frames.
static DOM_BYTECODE: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();

fn dom_compile_flags() -> u32 {
    if std::env::var_os("LFJS_DOM_DEBUG").is_some() { 0 } else { LFJS_BYTECODE_STRIP }
}

/// QuickJS compiles the embedded source without evaluating it. The envelope
/// is copied before the next engine call can replace the result buffer.
unsafe fn compile_dom(js: *mut Lfjs, flags: u32) -> Result<Vec<u8>, c_int> {
    let status = unsafe { lilyjs_compile(js, DOM_SOURCE.as_ptr().cast(), DOM_SOURCE.len() - 1, c"lily-dom.js".as_ptr(), flags) };
    if status != LFJS_OK {
        return Err(status);
    }
    let mut length = 0;
    let text = unsafe { lilyjs_text(js, &mut length) };
    if text.is_null() || length == 0 {
        return Err(LFJS_EXCEPTION);
    }
    Ok(unsafe { std::slice::from_raw_parts(text.cast::<u8>(), length) }.to_vec())
}

#[cfg(lfjs_quickjs)]
fn cached_dom(flags: u32) -> Option<Vec<u8>> {
    let (path, tag) = code_cache::dom_key(flags)?;
    // (No folder nor key made for looking only.)
    if !path.is_file() {
        return None;
    }
    let id = code_cache::source_id(&path, &DOM_SOURCE.as_bytes()[..DOM_SOURCE.len() - 1])?;
    let bytes = code_cache::load(&path, &tag, false, &id)?;
    code_cache::trace("hit", &path, bytes.len());
    Some(bytes)
}

/// The DOM's bytecode kept for the next start, sealed as a script's is (code_cache.rs): compiling it is the longest thing a
/// page with scripts waits for. Written by a thread of its own, the page not waiting for the disk. Not by the tests, whose
/// worlds would write in the user's cache.
#[cfg(lfjs_quickjs)]
fn keep_dom(flags: u32, bytes: Option<&[u8]>) {
    if cfg!(test) {
        return;
    }
    let (Some(bytes), Some((path, tag))) = (bytes.map(<[u8]>::to_vec), code_cache::dom_key(flags)) else { return };
    let write = move || {
        if let Some(id) = code_cache::source_id(&path, &DOM_SOURCE.as_bytes()[..DOM_SOURCE.len() - 1]) {
            code_cache::store(&path, &tag, false, &id, &bytes);
        }
    };
    let _ = std::thread::Builder::new().name("lilyframe-dom".into()).spawn(write);
}

#[unsafe(no_mangle)]
pub extern "C" fn lfjs_abi_version() -> u32 {
    LFJS_ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn lfjs_engine_version() -> *const c_char {
    unsafe { lilyjs_engine_version() }
}

/// A new world; with `LFJS_DOM` the emulated DOM is installed first (null when either fails).
///
/// # Safety
/// `host` must stay callable, with `user`, for the world's life.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_new(host: LfjsHost, user: *mut c_void, memory_limit: usize, stack_size: usize, flags: u32) -> *mut Lfjs {
    let memory_limit = env_number("LFJS_MEMORY_MB").map_or(memory_limit, |mb| mb << 20);
    // Too little stack left to make a world (V8 overflowed a thread of 64 KiB doing it): none.
    if too_little_stack() {
        return std::ptr::null_mut();
    }
    // SAFETY: as the caller promises.
    unsafe { new_world(host, user, memory_limit, stack_size, flags, &|_| {}, None) }
}

/// A new world (`lfjs_new`'s): `setup` given the bridge's World before its engine runs anything, `prelude` run before
/// the DOM's script (a worker's options: workers.rs).
///
/// # Safety
/// `host` must stay callable, with `user`, for the world's life.
pub(crate) unsafe fn new_world(
    host: LfjsHost,
    user: *mut c_void,
    memory_limit: usize,
    stack_size: usize,
    flags: u32,
    setup: &dyn Fn(&world::World),
    prelude: Option<&std::ffi::CStr>,
) -> *mut Lfjs {
    unsafe {
        // The engine calls the bridge's shim, which answers the bridge's own operations (capabilities, the network) and
        // passes the rest to the host's callback (world.rs).
        let world = world::World::new(host, user);
        (*world).limits.set((memory_limit, stack_size));
        // Its memory, against its limit: a page's own (a family of its own), a worker's its page's (`setup`).
        *(*world).memory.borrow_mut() = memory::Family::new(memory_limit);
        setup(&*world);
        // (No limit, nothing to count: no allocator of the family's.)
        let family = if memory_limit > 0 { std::sync::Arc::as_ptr(&(*world).memory.borrow()) as *const c_void } else { std::ptr::null() };
        let js = lilyjs_new(Some(world::shim), world.cast(), memory_limit, stack_size, family);
        if js.is_null() {
            // (A world made in its page's hub leaves it: lfjs_new_in_port_hub.)
            if !(*world).is_worker()
                && let Some(ports) = (*world).slot_if_made::<ports::Ports>()
            {
                ports.hub.leave_page();
            }
            world::World::discard(world);
            return js;
        }
        world::World::register(world, js);
        // A worker's world: its main realm is a worker's scope for every check by realm (trust.rs, IndexedDB's).
        if (*world).is_worker() {
            lilyjs_set_main_kind(js, trust::REALM_WORKER);
        }
        if flags & LFJS_DOM == 0 {
            return js;
        }
        let dom_world = dom::ffi::lfdom_new();
        // (IndexedDB reads the world's storage capability through it: world.rs)
        (*dom_world).idb.js = js as usize;
        lilyjs_install_dom(js, dom_world as *mut c_void);
        if let Some(options) = pump_options() {
            lilyjs_eval(js, options.as_ptr(), options.to_bytes().len(), c"lily-pump-options.js".as_ptr(), 0);
        }
        if let Some(prelude) = prelude
            && lilyjs_eval(js, prelude.as_ptr(), prelude.to_bytes().len(), c"lily-worker-options.js".as_ptr(), 0) != LFJS_OK
        {
            lfjs_free(js);
            return std::ptr::null_mut();
        }
        let bytecode = DOM_BYTECODE.get_or_init(|| {
            let flags = dom_compile_flags();
            #[cfg(lfjs_quickjs)]
            if let Some(bytes) = cached_dom(flags) {
                return Some(bytes);
            }
            let bytes = compile_dom(js, flags).ok();
            #[cfg(lfjs_quickjs)]
            keep_dom(flags, bytes.as_deref());
            bytes
        });
        if let Some(bytes) = bytecode {
            // Kept for the process: iframes' realms run it too.
            lilyjs_set_dom_bytecode(js, bytes.as_ptr(), bytes.len());
        }
        let mut status = match bytecode {
            Some(bytes) => lilyjs_run_bytecode(js, bytes.as_ptr(), bytes.len()),
            None => LFJS_BAD_BYTECODE,
        };
        if status == LFJS_BAD_BYTECODE {
            status = lilyjs_eval(js, DOM_SOURCE.as_ptr().cast(), DOM_SOURCE.len() - 1, c"lily-dom.js".as_ptr(), 0);
        }
        if status != LFJS_OK {
            // (LFJS_DOM_DEBUG: why the DOM did not start, on stderr.)
            if std::env::var_os("LFJS_DOM_DEBUG").is_some() {
                let mut length = 0;
                let text = lilyjs_error(js, &mut length);
                if !text.is_null() {
                    eprintln!("lily-dom.js: {}", String::from_utf8_lossy(std::slice::from_raw_parts(text as *const u8, length)));
                }
            }
            lfjs_free(js);
            return std::ptr::null_mut();
        }
        js
    }
}

/// The event loop's options from the environment, for the DOM to read as it starts (src/dom/js/07-window.js):
/// `LFJS_PUMP_SLICE_MS`, how long a pump runs the page's tasks before the host gets its turn back (0: no limit), and
/// `LFJS_TRACE_PUMP`, each pump of 50 ms or more summed up on the console. None when neither is set.
fn pump_options() -> Option<&'static std::ffi::CStr> {
    static OPTIONS: std::sync::OnceLock<Option<std::ffi::CString>> = std::sync::OnceLock::new();
    OPTIONS
        .get_or_init(|| {
            let slice = env_number("LFJS_PUMP_SLICE_MS");
            let trace = std::env::var_os("LFJS_TRACE_PUMP").is_some();
            (slice.is_some() || trace).then(|| {
                let slice = slice.map_or(-1, |ms| ms as i64);
                std::ffi::CString::new(format!("globalThis.__lily_pump_options = {{ slice: {slice}, trace: {trace} }};")).unwrap()
            })
        })
        .as_deref()
}

/// # Safety
/// `js` comes from `lfjs_new` and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_free(js: *mut Lfjs) {
    // (A panic would cross the C interface, and end the program with the world.)
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { free_world(js) }));
}

/// # Safety
/// As [`lfjs_free`].
unsafe fn free_world(js: *mut Lfjs) {
    // What the bridge keeps for the world is keyed by its id, never reused, and let go before the engine's world: a
    // world made on another thread meanwhile may get this address, never this one's grants, keys or jobs (the
    // integration's F3-e). The World itself goes last: the engine's host calls, while its world goes, still reach it.
    if !js.is_null() {
        unsafe { lilyjs_enter_page(js, 0) };
    }
    let world = world::World::take(js);
    // (Its iframes' pages that the host has not let go before it.)
    let pages: Vec<*mut world::World> = unsafe { world.as_ref() }.map(|w| w.pages.take().into_iter().map(|(_, p)| p).collect()).unwrap_or_default();
    for &page in &pages {
        let_go(unsafe { &*page });
    }
    if let Some(w) = unsafe { world.as_ref() } {
        let_go(w);
    }
    unsafe { lilyjs_free(js) };
    for page in pages {
        world::World::release(page);
    }
    world::World::release(world);
}

/// What a worker's world holds let go of, its engine aside, which does not stop (workers.rs, `sleep_for_good`): what the bridge keeps for
/// it, and its modules' states, whose connections and databases end with them. On its own thread, no native function under way.
pub(crate) fn let_go_but_the_engine(js: *mut Lfjs) {
    let _ = std::panic::catch_unwind(|| {
        let Some(w) = world::World::of(js) else { return };
        let_go(w);
        drop(w.take_slots());
    });
}

/// What the bridge keeps for a page let go: its workers, its ports, its keys. Once: a page that left before its world does.
fn let_go(w: &world::World) {
    if w.left.replace(true) {
        return;
    }
    {
        // Its workers stopped, on their threads (workers.rs), and its own ports closed.
        workers::release(w);
        if let Some(ports) = w.slot_if_made::<ports::Ports>() {
            ports.hub.forget_world(w.id);
        }
        // Its Web Crypto keys wiped, its jobs dropped; a page's keys in transit to its workers too, once the last of
        // the page's worlds sharing the hub goes (its iframes' pages' are made in it: lfjs_new_in_port_hub).
        crypto::release_world(w.id as usize);
        let last_page = !w.is_worker() && w.slot_if_made::<ports::Ports>().is_some_and(|p| p.hub.leave_page());
        if last_page && let Some(ports) = w.slot_if_made::<ports::Ports>() {
            crypto::release_world(ports.hub.id as usize);
        }
        // (V8: a page's Modules in transit between its worlds, and what was owed to this world for those it parked. A
        // worker's own ports were closed just above: the Modules of the messages dropped with them are forgotten at
        // the next entry of a world of its page, v8world.rs's forget_parked.)
        #[cfg(feature = "v8")]
        if let Some(hub) = w.slot_if_made::<ports::Ports>().map(|p| p.hub.id) {
            v8world::release_wasm_transit(hub, w.id, last_page);
        }
    }
}

/// An iframe's page of the origin of world `js`'s page, in that same world: its window and its page's reach each other's
/// objects, as HTML's similar-origin window agent has them. The host tells which pages are of one origin; one of another
/// origin gets a world of its own (`lfjs_new_in_port_hub`). `host` and `user` are this page's own, as `lfjs_new`'s; it is
/// granted nothing until `lfjs_set_capabilities`, and shares its page's ports, memory limit and stack. `realm`: 0, or what a
/// `frame.blank` operation named: an iframe's empty page that the page around it wrote in, which the host shows from now on.
///
/// Every other function called with `js` is for the page last entered (`lfjs_enter_page`): its number is the answer, 0 when
/// no page can be made here (an engine without realms: the page then gets a world of its own).
///
/// # Safety
/// `js` is a live world of `LFJS_DOM`, outside any entry of its scripts but a host call; `host` stays callable, with `user`,
/// until `lfjs_free_page`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_new_page(js: *mut Lfjs, host: LfjsHost, user: *mut c_void, realm: c_int) -> c_int {
    if js.is_null() || too_little_stack() {
        return 0;
    }
    let was = unsafe { lilyjs_enter_page(js, 0) };
    let Some(first) = world::World::of(js) else { return 0 };
    let world = world::World::new(host, user);
    // SAFETY: just made.
    let w = unsafe { &*world };
    w.first.set(first);
    w.limits.set(first.limits.get());
    *w.memory.borrow_mut() = first.memory.borrow().clone();
    let hub = first.slot::<ports::Ports>().hub.clone();
    ports::register(&hub);
    hub.join_page();
    w.put_slot(ports::Ports::shared(hub));
    world::World::register(world, js);
    let page = unsafe { lilyjs_new_page(js, world.cast(), realm) };
    if page == 0 {
        let_go(w);
        world::World::release(world);
    } else {
        if realm != 0 {
            // (A realm that ran scripts already, its iframe's page written by the one around it: what it made goes with it.)
            // SAFETY: the pages of a live world, each freed once it is out of the list.
            let before: Vec<&world::World> = std::iter::once(first).chain(first.pages.borrow().iter().map(|(_, w)| unsafe { &**w })).collect();
            w.slot::<ports::Ports>().hub.moves(realm, &before.iter().map(|w| w.id).collect::<Vec<_>>(), w.id);
            workers::moves(realm, &before, w);
        }
        first.pages.borrow_mut().push((page, world));
        share_memory(js, first, true);
    }
    unsafe { lilyjs_enter_page(js, was) };
    page
}

/// A page comes in the world of page `first`, or goes from it: the memory its scripts may use comes and goes with it, as
/// when each page was a world of its own. (All of a page's iframes had the 64 MB of the page alone: a dozen of them, and its
/// workers did not start, its pictures did not come, a word of it nowhere.)
fn share_memory(js: *mut Lfjs, first: &world::World, comes: bool) {
    let family = first.memory.borrow().clone();
    let limit = family.join(first.limits.get().0, comes);
    if limit > 0 {
        // SAFETY: a live world, on its thread.
        unsafe { lilyjs_set_memory_limit(js, limit) };
    }
}

/// The page of world `js` the next calls are for (`lfjs_new_page`'s number, 0 the world's own); the one they were for.
///
/// # Safety
/// `js` is a live world, `page` one of its pages.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_enter_page(js: *mut Lfjs, page: c_int) -> c_int {
    if js.is_null() { 0 } else { unsafe { lilyjs_enter_page(js, page) } }
}

/// A page of world `js` gone (navigated away, its iframe taken out): its workers, ports and keys, its window once no script
/// holds it. The world's own (0) may go before the others: it runs nothing any more, and is freed with the world.
///
/// # Safety
/// `js` is a live world, outside any entry; `page` is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_free_page(js: *mut Lfjs, page: c_int) {
    if js.is_null() {
        return;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        lilyjs_enter_page(js, 0);
        let Some(first) = world::World::of(js) else { return };
        lilyjs_enter_page(js, page);
        lilyjs_call(js, c"__lily_gone".as_ptr(), c"".as_ptr(), 0);
        lilyjs_enter_page(js, 0);
        if page == 0 {
            let_go(first);
            return;
        }
        let at = first.pages.borrow().iter().position(|(p, _)| *p == page);
        let Some(at) = at else { return };
        let (_, world) = first.pages.borrow_mut().remove(at);
        let_go(&*world);
        lilyjs_free_page(js, page);
        world::World::release(world);
        share_memory(js, first, false);
    }));
}

/// What the host grants the world's scripts beyond the DOM (caps.rs: the network now; storage, crypto, the GPU, audio
/// next): JSON or a project manifest's `capability` lines, declared right after `lfjs_new`, before the page loads.
/// 0: taken; -1: malformed (nothing taken); -2: too late (the host already ran something in it, or a script used the bridge). Nothing declared:
/// nothing granted.
///
/// # Safety
/// `js` is a live world; `text` has `length` bytes of UTF-8 (or is null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_set_capabilities(js: *mut Lfjs, text: *const c_char, length: usize) -> c_int {
    let Some(world) = world::World::of(js) else { return -1 };
    let bytes = if text.is_null() || length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(text as *const u8, length) } };
    match std::str::from_utf8(bytes) {
        Ok(t) => world.declare(t),
        Err(_) => -1,
    }
}

/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_set_budget(js: *mut Lfjs, milliseconds: u32) {
    let milliseconds = env_number("LFJS_BUDGET_MS").map_or(milliseconds, |ms| ms.min(u32::MAX as usize) as u32);
    unsafe { lilyjs_set_budget(js, milliseconds) }
}

/// Which of its limits a script passed: its time (ms), its memory (bytes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Passed {
    Time(u32),
    Memory(usize),
    /// How many of its workers were told to end, and did not.
    Workers(usize),
}

/// Ends the process, as its host does it: `why` 1 the time of a call passed (`amount` in milliseconds), 2 the memory of a page's
/// scripts (in bytes; 0 for one without a limit of its own), 3 the number of its workers that did not end when they were told to. Called from any thread, a script's own or the bridge's, while the script is
/// in the middle of what it does: it waits for nothing, and does not come back.
pub type LfjsLastResort = unsafe extern "C" fn(user: *mut c_void, why: c_int, amount: u64);

static LAST_RESORT: std::sync::OnceLock<(LfjsLastResort, usize)> = std::sync::OnceLock::new();

/// This process is its host's to end, for a script that V8 was told to stop and that runs still, two seconds of a processor after
/// (`TO_STOP`): said once, before the first world, by a host whose page has the process. Never by a library in somebody's program: such
/// a script then goes on, as before.
///
/// # Safety
/// `end` may be called from any thread, with `user`, as long as the process lives.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_set_last_resort(end: LfjsLastResort, user: *mut c_void) {
    let _ = LAST_RESORT.set((end, user as usize));
}

#[cfg_attr(not(feature = "v8"), allow(dead_code))]
pub(crate) fn end_process(why: Passed) {
    let Some(&(end, user)) = LAST_RESORT.get() else { return };
    let (why, amount) = match why {
        Passed::Time(ms) => (1, u64::from(ms)),
        Passed::Memory(bytes) => (2, bytes as u64),
        Passed::Workers(many) => (3, many as u64),
    };
    // SAFETY: as its host said it (`lfjs_set_last_resort`).
    unsafe { end(user as *mut c_void, why, amount) };
}

/// A developer's override of what the host asked for, read from the environment so both hosts have it:
/// `LFJS_MEMORY_MB` (a world's memory limit, 0 for none) and `LFJS_BUDGET_MS` (an entry's time budget, 0 for none).
/// A heavy site (VS Code's workbench: 160 MB and 5 s to start) runs with them until a site can say what it needs.
pub(crate) fn env_number(name: &str) -> Option<usize> {
    std::env::var(name).ok()?.trim().parse().ok()
}

/// The least stack a thread must have left to make a world or enter one from the host: under it a world is not made
/// (`lfjs_new` gives null) and V8 refuses the entry. On a thread of 64 or 48 KiB V8 overflowed the thread making the
/// world (its own C++ takes more than the half the host keeps); 128 KiB threads ran (the audit's counter-check of
/// 2026-11-26, a weak point, which suggested 128 KiB left: a thread of 128 KiB has some 120 left here).
pub(crate) const MIN_STACK: usize = 96 << 10;

/// How much of this thread's stack is left below here (0: not known), as lilyjs.c's stack_left.
#[inline(never)]
pub(crate) fn stack_left() -> usize {
    let here = 0u8;
    let at = std::hint::black_box(&here) as *const u8 as usize;
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
        }
        let (mut low, mut high) = (0usize, 0usize);
        // SAFETY: two out-parameters.
        unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
        if low != 0 && at > low { at - low } else { 0 }
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: the attributes are initialised by pthread_getattr_np and destroyed after.
        unsafe {
            let mut attr: libc::pthread_attr_t = std::mem::zeroed();
            if libc::pthread_getattr_np(libc::pthread_self(), &mut attr) != 0 {
                return 0;
            }
            let (mut low, mut size) = (std::ptr::null_mut(), 0usize);
            libc::pthread_attr_getstack(&attr, &mut low, &mut size);
            libc::pthread_attr_destroy(&mut attr);
            let low = low as usize;
            if low != 0 && at > low { at - low } else { 0 }
        }
    }
    #[cfg(target_os = "macos")]
    {
        // SAFETY: the calling thread's own attributes.
        unsafe {
            let top = libc::pthread_get_stackaddr_np(libc::pthread_self()) as usize;
            let size = libc::pthread_get_stacksize_np(libc::pthread_self());
            let low = top.saturating_sub(size);
            if top != 0 && at > low { at - low } else { 0 }
        }
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = at;
        0
    }
}

/// Whether this thread has too little stack left to make or enter a world (`MIN_STACK`; a stack not known is not refused).
pub(crate) fn too_little_stack() -> bool {
    let left = stack_left();
    left != 0 && left < MIN_STACK
}

/// # Safety
/// `js` is a live world; `code` has `length` bytes; `filename` is null or NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_eval(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int {
    // The host runs something: its declaration is over (audit F8).
    if let Some(w) = world::World::of(js) {
        w.seal();
    }
    unsafe { lilyjs_eval(js, code, length, filename, module) }
}

/// # Safety
/// `js` is a live world; `name` is NUL-terminated; `arg` has `length` bytes (or is null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_call(js: *mut Lfjs, name: *const c_char, arg: *const c_char, length: usize) -> c_int {
    if let Some(w) = world::World::of(js) {
        w.seal();
    }
    // The page's address as the host gives it (not as the page's own script may later claim it): the origin whose
    // storage the world gets (src/idb).
    if !name.is_null() && unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes() == b"__lily_load" {
        let dom = unsafe { lilyjs_dom(js) } as *mut dom::ffi::DomWorld;
        if !dom.is_null() {
            let text = if arg.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(arg as *const u8, length) } };
            let idb::LoadSaid { href, network, no_web_security, cors_origin, opaque, policies, policies_of } = std::str::from_utf8(text).map(idb::load_said).unwrap_or_default();
            let first = world::World::of(js).and_then(world::World::beside);
            // (An opaque origin's page, as the host says it: no origin's storage, whatever its address, as if opaque.)
            if first.is_none() {
                unsafe { (*dom).idb.host_loaded(if opaque { None } else { href.as_deref() }) };
            }
            // Its own policies, else (a page without an answer of its own) those of the page it is in.
            if let Some(w) = world::World::of(js) {
                *w.policies.borrow_mut() = match (&policies, first) {
                    (Some(said), _) => net::csp::Policies::of(said, policies_of.as_deref().or(href.as_deref()).unwrap_or_default()),
                    (None, Some(first)) => first.policies.borrow().clone(),
                    (None, None) => Default::default(),
                };
            }
            // A page from the web whose network is its app's: as the host says it (trust.rs's `navigate`).
            if let (Some(w), Some(first)) = (world::World::of(js), first) {
                // (An iframe's page in its page's world is of its origin, whatever its address: a srcdoc's has none.)
                w.network_page.set(first.network_page.get());
                w.web_origin.borrow_mut().clone_from(&first.web_origin.borrow());
            } else if let Some(w) = world::World::of(js) {
                // (And no `storage` capability at all, whatever the host declared: a second guard beside the origin
                // pinned with none, so that no later code reading the capability alone gives such a page a storage.)
                if opaque && w.withdraw("storage") {
                    eprintln!("lilyframe_jsbridge: an opaque origin's page has no storage: its world's `storage` capability is withdrawn");
                }
                let web = href.as_deref().is_some_and(|h| matches!(h.split(':').next().map(str::to_ascii_lowercase).as_deref(), Some("http" | "https")));
                w.network_page.set(web && network);
                let own = || href.as_deref().and_then(|h| net::Url::parse(h).ok()).filter(|_| !opaque).map(|u| u.origin());
                // (A page of an application's own scheme is held to CORS too, its origin the host's word.)
                let own_scheme = || cors_origin.filter(|_| !web).map(|origin| if opaque { "null".into() } else { origin });
                *w.web_origin.borrow_mut() = if no_web_security {
                    None
                } else if w.network_page.get() {
                    Some(own().unwrap_or_else(|| "null".into()))
                } else {
                    own_scheme()
                };
            }
        }
    }
    // The user's input the host gives the page (`__lily_event`): its gesture, known here from the host's call alone
    // (trust.rs; a page's script cannot make this call), and its own paste or copy held for the call.
    // An item the user chose in the app's menu bar (`__lily_menu`) is a gesture too, as a click in the page is.
    let called = if name.is_null() { &[][..] } else { unsafe { std::ffi::CStr::from_ptr(name) }.to_bytes() };
    let gesture = match called {
        b"__lily_event" if !arg.is_null() => {
            Some(trust::Gesture::of_event(&String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(arg as *const u8, length) })))
        }
        b"__lily_menu" => Some(trust::Gesture { activation: true, ..trust::Gesture::default() }),
        _ => None,
    };
    let world = gesture.and_then(|_| world::World::of(js));
    let before = match (world, gesture) {
        (Some(w), Some(g)) => Some(w.begin_gesture(g)),
        _ => None,
    };
    let status = entered(js, || unsafe { lilyjs_call(js, name, arg, length) });
    if let (Some(w), Some(b)) = (world, before) {
        w.end_gesture(b);
    }
    status
}

/// An entry from the host into the world: at the outermost, what its workers asked of the host served first and after
/// (workers.rs), on this thread, outside any host call.
fn entered(js: *mut Lfjs, f: impl FnOnce() -> c_int) -> c_int {
    let Some(w) = world::World::of(js) else { return f() };
    // (Counted as entered before its workers are served: a host that enters the world again while it answers one of
    // their requests is inside an entry, and serves no other request there. The security audit of 2026-11-25, W5 and
    // its mutant X1.)
    // (Of all the world's pages: one entered while another's script asks the host something is inside that entry.)
    let all = w.beside().unwrap_or(w);
    let outermost = all.entries.get() == 0;
    all.entries.set(all.entries.get() + 1);
    if outermost {
        workers::serve(w, js);
    }
    let status = f();
    if outermost {
        workers::serve(w, js);
    }
    all.entries.set(all.entries.get() - 1);
    status
}

/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_run_jobs(js: *mut Lfjs) -> c_int {
    entered(js, || unsafe { lilyjs_run_jobs(js) })
}

/// How the host's loop is woken from another thread: a worker's message for the page, or a worker's request of the host
/// (workers.rs). `wake` is called on any thread with `user`; it must only make the host's loop come back to the world
/// (`lfjs_pending` then says whether it has news), never call into it. None: the host finds news when it pumps.
///
/// # Safety
/// `js` is a live world; `wake` stays callable, with `user`, from any thread, for the world's life.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_set_wake(js: *mut Lfjs, wake: Option<unsafe extern "C" fn(*mut c_void)>, user: *mut c_void) {
    let Some(w) = world::World::of(js) else { return };
    let user = user as usize;
    let waker: Option<ports::Waker> = wake.map(|f| -> ports::Waker {
        // SAFETY: as the host promises.
        std::sync::Arc::new(move || unsafe { f(user as *mut c_void) })
    });
    w.slot::<ports::Ports>().hub.set_waker(w.id, waker.clone());
    w.slot::<workers::Workers>().requests.set_waker(waker);
}

/// The id of the world's ports' hub, for the worlds of its iframes' pages to be made in it (`lfjs_new_in_port_hub`): a port
/// posted between a page and its frames goes from one world to the other as between a page and its workers. 0 for no
/// world.
///
/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_port_hub(js: *mut Lfjs) -> u64 {
    let Some(w) = world::World::of(js) else { return 0 };
    let ports = w.slot::<ports::Ports>();
    ports::register(&ports.hub);
    ports.hub.id
}

/// A new world (`lfjs_new`'s) sharing the ports of the world whose hub is `hub` (`lfjs_port_hub`: its page's), it and
/// its workers: an iframe's page's, which passes MessagePorts to and from its page in its messages. Null when either
/// fails, or no such hub lives.
///
/// # Safety
/// As `lfjs_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_new_in_port_hub(host: LfjsHost, user: *mut c_void, memory_limit: usize, stack_size: usize, flags: u32, hub: u64) -> *mut Lfjs {
    let memory_limit = env_number("LFJS_MEMORY_MB").map_or(memory_limit, |mb| mb << 20);
    if too_little_stack() {
        return std::ptr::null_mut();
    }
    let Some(hub) = ports::find(hub) else { return std::ptr::null_mut() };
    // (Its ports given before anything runs in it: the DOM's start asks for them already, Web Crypto's keys in transit
    // between the page's worlds being kept under the hub. It counts among the page's worlds from then on: lfjs_free.)
    let setup = |w: &world::World| {
        hub.join_page();
        w.put_slot(ports::Ports::shared(hub.clone()));
    };
    // SAFETY: as the caller promises.
    unsafe { new_world(host, user, memory_limit, stack_size, flags, &setup, None) }
}

/// Whether the world has news from its workers: messages for its realms, or requests of the host (served at its next
/// entry). The host's loop asks it when woken (`lfjs_set_wake`).
///
/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_pending(js: *mut Lfjs) -> c_int {
    let Some(w) = world::World::of(js) else { return 0 };
    let messages = w.slot_if_made::<ports::Ports>().map_or(0, |p| p.hub.pending_for(w.id));
    let requests = w.slot_if_made::<workers::Workers>().map_or(0, |r| r.requests.pending());
    (messages + requests).min(c_int::MAX as usize) as c_int
}

/// Asks the script the world runs now for a break, from any thread: the host then has a `held.turn` operation on the
/// world's own thread, between two steps of the script, in which it must not call into the world. None comes if no script
/// runs (or it comes in the next one); two asked close together may come as one.
///
/// # Safety
/// `js` is a live world, which outlives the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_ask_turn(js: *mut Lfjs) {
    if !js.is_null() {
        // SAFETY: as the caller promises.
        unsafe { lilyjs_ask_turn(js) };
    }
}

/// The host draws with ANGLE too (std.webgl of a page written in Froglet): its ANGLE is this bridge's from now on
/// (`owner`: graphic_angle::owner's table), asked before the first WebGL context. 1, or 0 when it cannot be, or
/// without the feature `webgl`.
///
/// # Safety
/// `owner` is NULL or that table, of a library that is never unloaded.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_use_angle(owner: *const c_void) -> c_int {
    #[cfg(feature = "webgl")]
    // SAFETY: as the caller says.
    return unsafe { lilyframe_webgl::graphic::adopt(owner) } as c_int;
    #[cfg(not(feature = "webgl"))]
    {
        let _ = owner;
        0
    }
}

/// # Safety
/// `js` is a live world; `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_text(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    unsafe { lilyjs_text(js, length) }
}

/// # Safety
/// `js` is a live world; `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_error(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    unsafe { lilyjs_error(js, length) }
}

/// Inside a host call: `__lily_host` returns an ArrayBuffer of these bytes (the other engines': taken, not copied).
///
/// # Safety
/// `js` is a live world inside a host call.
#[cfg(lfjs_quickjs)]
pub(crate) unsafe fn lilyjs_result_bytes(js: *mut Lfjs, bytes: ResultBytes) {
    if let ResultBytes::Own(bytes) = bytes {
        return unsafe { lilyjs_result_buffer(js, bytes.as_ptr(), bytes.len()) };
    }
    let (at, length) = (bytes.as_slice().as_ptr().cast_mut(), bytes.as_slice().len());
    let owner = Box::into_raw(Box::new(bytes));
    // SAFETY: `owner` keeps the bytes until `keep_result_bytes` is told they go; not taken, it is let go here.
    unsafe {
        if lilyjs_result_lent(js, at, length, keep_result_bytes, owner.cast()) == 0 {
            drop(Box::from_raw(owner));
        }
    }
}

/// QuickJS's word on bytes it holds over an owner: they go (`size` 0), or `transfer(size)` wants another length of them,
/// which only a copy has; null: no memory for it, the script told.
#[cfg(lfjs_quickjs)]
unsafe extern "C" fn keep_result_bytes(_runtime: *mut c_void, owner: *mut c_void, _at: *mut c_void, size: usize) -> *mut c_void {
    let owner = owner.cast::<ResultBytes>();
    if size == 0 {
        // SAFETY: the box given with the buffer, told once that it goes.
        drop(unsafe { Box::from_raw(owner) });
        return std::ptr::null_mut();
    }
    // SAFETY: the same box, still the buffer's.
    let bytes = unsafe { &mut *owner };
    let mut other = Vec::new();
    if other.try_reserve_exact(size).is_err() {
        return std::ptr::null_mut();
    }
    let old = bytes.as_slice();
    other.extend_from_slice(&old[..old.len().min(size)]);
    other.resize(size, 0);
    let at = other.as_mut_ptr();
    *bytes = ResultBytes::Own(other);
    at.cast()
}

/// The bytes a host call gives its script as an ArrayBuffer: this library's own, or the host's.
pub(crate) enum ResultBytes {
    Own(Vec<u8>),
    Lent(Lent),
}

/// The host's bytes under a script's ArrayBuffer (`lfjs_result_buffer`), the host told once the engine lets it go.
pub(crate) struct Lent {
    pub(crate) bytes: *mut u8,
    pub(crate) length: usize,
    gone: Option<unsafe extern "C" fn(*mut c_void)>,
    owner: *mut c_void,
}

impl Drop for Lent {
    fn drop(&mut self) {
        if let Some(gone) = self.gone {
            // SAFETY: the host's function and owner, called once.
            unsafe { gone(self.owner) };
        }
    }
}

impl ResultBytes {
    #[cfg_attr(feature = "v8", allow(dead_code))]
    fn as_slice(&self) -> &[u8] {
        match self {
            ResultBytes::Own(bytes) => bytes,
            // SAFETY: the host's until `lent` goes.
            ResultBytes::Lent(lent) => unsafe { std::slice::from_raw_parts(lent.bytes, lent.length) },
        }
    }

    /// The same as this library's own: a copy of the host's, for an engine that takes no other's memory.
    #[cfg(not(lfjs_quickjs))]
    #[cfg_attr(feature = "v8", allow(dead_code))]
    pub(crate) fn into_vec(self) -> Vec<u8> {
        match self {
            ResultBytes::Own(bytes) => bytes,
            lent => lent.as_slice().to_vec(),
        }
    }
}

/// # Safety
/// `js` is a live world inside a host call; `text` has `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_result(js: *mut Lfjs, text: *const c_char, length: usize) {
    // A worker's request served (workers.rs): the answer is the worker's.
    if let Some(w) = world::World::of(js)
        && w.serving.get().is_some()
    {
        let bytes = if text.is_null() || length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(text as *const u8, length) } };
        *w.served.borrow_mut() = Some(String::from_utf8_lossy(bytes).into_owned());
        return;
    }
    unsafe { lilyjs_result(js, text, length) }
}

/// `lfjs_result`, its result an ArrayBuffer over these bytes themselves, a fetch's body: they are the script's to read and
/// write until `gone(owner)`, called once, from any thread, when no script has them any more (at once when they are not
/// taken). Copied, a body of 100 MB stopped its page for the time of the copy.
///
/// # Safety
/// `js` is a live world inside a host call; `bytes` has `length` bytes, nobody else's until `gone` is called.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_result_buffer(js: *mut Lfjs, bytes: *mut u8, length: usize, gone: Option<unsafe extern "C" fn(*mut c_void)>, owner: *mut c_void) {
    let lent = Lent { bytes, length, gone, owner };
    // (A worker's request served has a text for answer: no operation of its answers bytes.)
    if world::World::of(js).is_some_and(|w| w.serving.get().is_some()) {
        return;
    }
    let bytes = if bytes.is_null() || length == 0 { ResultBytes::Own(Vec::new()) } else { ResultBytes::Lent(lent) };
    unsafe { lilyjs_result_bytes(js, bytes) }
}

/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_memory_used(js: *mut Lfjs) -> usize {
    unsafe { lilyjs_memory_used(js) }
}

/// # Safety
/// `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_dom_source(length: *mut usize) -> *const c_char {
    if !length.is_null() {
        unsafe { *length = DOM_SOURCE.len() - 1 };
    }
    DOM_SOURCE.as_ptr().cast()
}

/// FNV-1a (64 bits) of a script's UTF-8 source: what its bytecode is known by.
///
/// # Safety
/// `code` has `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_source_hash(code: *const c_char, length: usize) -> u64 {
    unsafe { lilyjs_source_hash(code, length) }
}

/// Compiles a script (nothing runs) into a bytecode envelope, in `lfjs_text` (binary: use its length). Flags:
/// `LFJS_BYTECODE_MODULE`, `LFJS_BYTECODE_STRIP` (no source text, no debug information).
///
/// # Safety
/// `js` is a live world; `code` has `length` bytes; `filename` is null or NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_compile_to_bytecode(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, flags: u32) -> c_int {
    unsafe { lilyjs_compile(js, code, length, filename, flags) }
}

/// Whether the host trusts the content's bytecode for this world (`trusted-bytecode`, caps.rs): the engine reads an
/// envelope as code, not as a hostile input (E1, audit 2026-11-25: a bundle's or a site's forged bytecode corrupted the
/// host's memory). The bridge's own sealed code cache does not come this way.
fn bytecode_trusted(js: *mut Lfjs) -> bool {
    // (Not while a worker's request is served, workers.rs: the envelope would go to this world, not the worker's, and
    // a host answering its marker would give the worker a script it cannot run; refused, the host answers the text.)
    world::World::of(js).is_some_and(|w| w.serving.get().is_none() && w.caps().granted("trusted-bytecode"))
}

/// Gives the world a script's bytecode (the content's: a bundle's or a site's, never the network's) when the host
/// granted it `trusted-bytecode`: when a script with that very source is evaluated, the bytecode runs instead.
/// -1: not trusted (the source will be compiled). `LFJS_BAD_BYTECODE`: another QuickJS, or damaged.
///
/// # Safety
/// `js` is a live world; `data` has `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_load_bytecode(js: *mut Lfjs, data: *const u8, length: usize) -> c_int {
    if !bytecode_trusted(js) {
        return -1;
    }
    unsafe { lilyjs_add_bytecode(js, data, length) }
}

/// The same, the envelope mapped from its file (`path`: UTF-8): its pages are the file's, shared and given back by the
/// system, not the world's own memory; the functions not yet called read their bodies from it. Prefer it for a site's
/// `.lily/bytecode` files: VS Code's workbench is a 24 MB envelope.
///
/// Only quickjs-ng's bridge has it: a host that finds it answers markers for the scripts whose envelopes it gives by
/// file, and a site's envelopes are quickjs-ng's (another engine's bridge gets the sources).
///
/// # Safety
/// `js` is a live world; `path` is NUL-terminated.
#[cfg(all(lfjs_quickjs, not(feature = "bellard")))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_load_bytecode_file(js: *mut Lfjs, path: *const c_char) -> c_int {
    if !bytecode_trusted(js) {
        return -1;
    }
    unsafe { lilyjs_add_bytecode_file(js, path) }
}

#[cfg(lfjs_quickjs)]
unsafe extern "C" {
    fn lilyjs_cache_script(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int;
    fn lilyjs_give_cached(js: *mut Lfjs, code: *const c_char, length: usize, module: c_int) -> c_int;
}

/// Optional host build step. Prepare the bridge's own bootstrap without
/// installing a DOM, executing scripts, or accepting any caller-supplied bytes.
/// LFJS_OK on success, -1 if unsupported, or the engine's compilation error.
///
/// # Safety
/// The caller owns a live compiler world for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_cache_dom(js: *mut Lfjs) -> c_int {
    #[cfg(feature = "v8")]
    {
        // The runtime evaluates this as a classic script with the same name.
        unsafe { v8world::cache_script(js, DOM_SOURCE.as_ptr().cast(), DOM_SOURCE.len() - 1, c"lily-dom.js".as_ptr(), 0) }
    }
    #[cfg(lfjs_quickjs)]
    {
        let flags = dom_compile_flags();
        let Some((path, tag)) = code_cache::dom_key(flags) else { return LFJS_EXCEPTION };
        let Some(id) = code_cache::source_id(&path, &DOM_SOURCE.as_bytes()[..DOM_SOURCE.len() - 1]) else { return LFJS_EXCEPTION };
        let bytes = match unsafe { compile_dom(js, flags) } {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        if code_cache::store(&path, &tag, false, &id, &bytes) { LFJS_OK } else { LFJS_EXCEPTION }
    }
    #[cfg(not(any(lfjs_quickjs, feature = "v8")))]
    {
        let _ = js;
        -1
    }
}

/// A host's ahead-of-time build of its site's script (C#'s `LilyScriptBytecode.CompileSite`): the bridge compiles `code`
/// (the source as the host read it from the site) itself, and keeps its bytecode in the host's own sealed code cache
/// (code_cache.rs: LilyFrame's protected folder, the file bound to that very source, engine and build).
/// Nothing the content gave is read: there is no bytecode to give here. `LFJS_OK`; `LFJS_EXCEPTION` (the source does
/// not compile, its error in lfjs_error; or no cache); -1 where the engine has no such cache.
/// V8 prepares external scripts eligible for its automatic cache and reads them on ordinary evaluation.
/// `module` is 0 for a classic script, 1 for a module element, 2 for an imported module.
///
/// # Safety
/// `js` is a live world; `code` has `length` bytes; `filename` is null or NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_cache_script(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int {
    #[cfg(lfjs_quickjs)]
    {
        unsafe { lilyjs_cache_script(js, code, length, filename, c_int::from(module != 0)) }
    }
    #[cfg(feature = "v8")]
    {
        unsafe { v8world::cache_script(js, code, length, filename, module) }
    }
    #[cfg(not(any(lfjs_quickjs, feature = "v8")))]
    {
        let _ = (js, code, length, filename, module);
        -1
    }
}

/// Gives the world the bytecode `lfjs_cache_script` kept for this very source, from the host's sealed cache: when a
/// script of that source (or its marker) is evaluated, it runs instead. A host's own path, needing no capability: what
/// it reads is the host's file, sealed with its key for this source, and the bytecode is bound to the source (another
/// source with the same hash is not given it). A site's `.lily/bytecode` envelope stays the content's
/// (`lfjs_load_bytecode_file`, `trusted-bytecode`). 1 given; 0 none (the source will be compiled); `LFJS_BAD_BYTECODE`
/// refused (the file forgotten); -1 where the engine has no such cache (V8).
///
/// # Safety
/// `js` is a live world; `code` has `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_give_cached_script(js: *mut Lfjs, code: *const c_char, length: usize, module: c_int) -> c_int {
    // (Not while a worker's request is served, workers.rs: the bytecode would go to this world, not the worker's; not
    // given, the host answers the source.)
    if world::World::of(js).is_some_and(|w| w.serving.get().is_some()) {
        return 0;
    }
    #[cfg(lfjs_quickjs)]
    {
        unsafe { lilyjs_give_cached(js, code, length, module) }
    }
    #[cfg(not(lfjs_quickjs))]
    {
        let _ = (js, code, length, module);
        -1
    }
}

/// Runs an envelope's script now, when the host trusts the content's bytecode (`trusted-bytecode`); -1 otherwise.
///
/// # Safety
/// `js` is a live world; `data` has `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_run_bytecode(js: *mut Lfjs, data: *const u8, length: usize) -> c_int {
    if !bytecode_trusted(js) {
        return -1;
    }
    unsafe { lilyjs_run_bytecode(js, data, length) }
}

/// How many of the world's evaluations ran bytecode instead of their source.
///
/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_bytecode_hits(js: *mut Lfjs) -> u32 {
    unsafe { lilyjs_bytecode_hits(js) }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_idb;
