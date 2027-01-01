//! The JS bridge (`lilyframe_jsbridge`, its C ABI `lfjs_*` 1) loaded at run time from the library a host names, and its
//! worlds as the page's scripts run in them ([`JsWorld`]). One loader for every host: FrogLight (which chooses the
//! library by its project, `FROG_JSBRIDGE` or beside itself) and the C ABI's live pages (`lfh_view_open_site`, which
//! takes the host's absolute path and looks for nothing). A library is opened once and kept for the process; a world
//! is declared its capabilities before the page loads, as the bridge requires.
//!
//! The bridge asks its host for operations (`__lily_host(op, arg)`): they are answered by `scripts::host_op` for the
//! view being run, except the clipboard's, which go to the host that owns the clipboard (`ClipboardOp`) only when
//! `scripts::clipboard_permitted` says the world may, whatever the page's scripts made of the bridge's own check (E2,
//! audit 2026-11-25). Nothing panics across the callback.

use std::cell::{Cell, RefCell};
use std::ffi::{CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

use crate::family::{Answers, Pages};
use crate::scripts::JsWorld;

/// The bridge's ABI this loader speaks (`lfjs_abi_version`).
pub const LFJS_ABI_VERSION: u32 = 1;
/// `lfjs_new`'s flag for a world with the emulated DOM.
const LFJS_DOM: u32 = 1;
/// A world's script memory at most (64 MB, as both hosts give it).
const MEMORY_LIMIT: usize = 64 << 20;

/// The most stack a world's scripts are given: 32 MiB, as deep as Chromium lets a page recurse. A frame of QuickJS
/// built by MSVC takes about 3 KiB of the thread's stack (one of V8's about 100 bytes), so QuickJS's own megabyte
/// held 330 calls where Chromium's holds some 10 000: React's commit, which recurses twice for each level of its tree,
/// overflowed it on Twitch's chat (1 200 calls deep) and the page stayed white (unbound-cef in OBS, 12 December 2026).
/// The thread commits only what the scripts touch. FrogLight's main thread (64 MiB) gives them half of it.
const SCRIPT_STACK: usize = 32 << 20;
/// The least a world is opened with: with less left for its scripts, the page runs none.
const SCRIPT_STACK_LEAST: usize = 96 << 10;

/// How much of the calling thread's stack is left below here; None where the system does not say.
fn stack_left() -> Option<usize> {
    let here = 0u8;
    let at = std::ptr::addr_of!(here) as usize;
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
        }
        let (mut low, mut high) = (0usize, 0usize);
        // SAFETY: two writable words; the call fails nowhere.
        unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
        (low != 0 && at > low && at <= high).then(|| at - low)
    }
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn pthread_self() -> *mut c_void;
            fn pthread_get_stackaddr_np(thread: *mut c_void) -> *mut c_void;
            fn pthread_get_stacksize_np(thread: *mut c_void) -> usize;
        }
        // SAFETY: the calling thread's own handle; both calls only read it.
        let (top, size) = unsafe { (pthread_get_stackaddr_np(pthread_self()) as usize, pthread_get_stacksize_np(pthread_self())) };
        (top != 0 && size != 0 && at > top.saturating_sub(size) && at <= top).then(|| at - (top - size))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = at;
        None
    }
}

/// The stack a new world's scripts may use on the calling thread (a view is called from the thread that opened it): half
/// of what the thread has left here, `SCRIPT_STACK` at most; `Some(0)` (the bridge's own) where the thread's stack
/// is not known; None when too little is left to run a script at all.
/// The host-live check's N2: the bridge was asked nothing, so QuickJS counted its megabyte from each entry, and on a
/// thread of 1 MiB or less `function f() { return f() + 1 } f()` ran off the thread's stack and ended the process
/// before QuickJS's own check said RangeError (a .NET host's main thread has 1.5 MiB, a pool's thread less). The other
/// half stays the host's, under the scripts' frames (what a script asks of it runs there).
pub fn script_stack() -> Option<usize> {
    match stack_left() {
        None => Some(0),
        Some(left) if left / 2 < SCRIPT_STACK_LEAST => None,
        Some(left) => Some((left / 2).min(SCRIPT_STACK)),
    }
}

type HostFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char, usize, *const c_char, usize) -> i32;

/// The bridge's functions, from one library (kept for the process: a world's callbacks point into it).
pub struct Api {
    abi_version: unsafe extern "C" fn() -> u32,
    new: unsafe extern "C" fn(Option<HostFn>, *mut c_void, usize, usize, u32) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    set_budget: unsafe extern "C" fn(*mut c_void, u32),
    call: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, usize) -> i32,
    run_jobs: unsafe extern "C" fn(*mut c_void) -> i32,
    text: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    error: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    result: unsafe extern "C" fn(*mut c_void, *const c_char, usize),
    /// `lfjs_result_buffer`, in bridges whose fetch takes a body as bytes (optional: an older one never asks for them).
    result_buffer: Option<ResultBuffer>,
    load_bytecode: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> i32,
    /// `lfjs_load_bytecode_file`, in bridges since the lazy function bodies (optional).
    load_bytecode_file: Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> i32>,
    /// `lfjs_set_capabilities`, in bridges since the capabilities (optional: an older bridge grants nothing anyway).
    set_capabilities: Option<unsafe extern "C" fn(*mut c_void, *const c_char, usize) -> i32>,
    /// `lfjs_calling_realm`, in bridges since the realms of their own (optional: an older bridge runs its workers in the
    /// page's realm, and is served no grant).
    calling_realm: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    /// `lfjs_set_wake`, in bridges since workers on threads of their own (optional: an older bridge pumps its workers
    /// with the page, which needs no wake).
    set_wake: Option<WakeSetter>,
    /// `lfjs_collect_soon`, optional: a collection in steps, for a page that moves.
    collect_soon: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    /// `lfjs_trim_step`, optional: `lfjs_trim_if_worth` in steps of some milliseconds.
    trim_step: Option<unsafe extern "C" fn(*mut c_void, u32) -> i32>,
    /// `lfjs_trim_if_worth`, optional: `lfjs_trim`, when there is garbage enough.
    trim_if_worth: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    /// `lfjs_trim`, optional idle memory compaction / GC hint.
    trim: Option<unsafe extern "C" fn(*mut c_void)>,
    /// `lfjs_heap_stats`, in bridges since a window's memory is read by scalpel (optional: an older bridge says
    /// nothing of its heaps).
    heap_stats: Option<HeapStatsFn>,
    /// `lfjs_heap_used`, in bridges since a memory budget reads it every 500 ms (optional: an older bridge gives only
    /// `lfjs_heap_stats`, whose V8 code statistics walk the whole heap).
    heap_used: Option<unsafe extern "C" fn(*mut c_void) -> u64>,
    /// `lfjs_eval` (every bridge has it; optional so that a host's script is the only thing it is needed for).
    eval: Option<EvalFn>,
    cache_script: Option<EvalFn>,
    cache_dom: Option<CacheDomFn>,
    /// `lfjs_port_hub` and `lfjs_new_in_port_hub`, in bridges since a page and its iframes pass MessagePorts to each
    /// other (optional: an older bridge's iframes have ports of their own, and a port posted to one is not delivered).
    port_hub: Option<unsafe extern "C" fn(*mut c_void) -> u64>,
    new_in_port_hub: Option<NewInHubFn>,
    /// `lfjs_ask_turn` (optional): a break asked of a script that runs, from any thread.
    ask_turn: Option<unsafe extern "C" fn(*mut c_void)>,
    /// `lfjs_pending` (optional): whether a world has news of its workers or through its ports.
    pending: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    /// `lfjs_new_page`, `lfjs_enter_page` and `lfjs_free_page` (optional, together): pages of one origin in one world.
    pages: Option<PageFns>,
}

/// The bridge's functions for the pages of a world (`lfjs_new_page`).
#[derive(Clone, Copy)]
struct PageFns {
    new: unsafe extern "C" fn(*mut c_void, Option<HostFn>, *mut c_void, i32) -> i32,
    enter: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    free: unsafe extern "C" fn(*mut c_void, i32),
}

type NewInHubFn = unsafe extern "C" fn(Option<HostFn>, *mut c_void, usize, usize, u32, u64) -> *mut c_void;

type EvalFn = unsafe extern "C" fn(*mut c_void, *const c_char, usize, *const c_char, i32) -> i32;
type CacheDomFn = unsafe extern "C" fn(*mut c_void) -> i32;
type ResultBuffer = unsafe extern "C" fn(*mut c_void, *mut u8, usize, Option<unsafe extern "C" fn(*mut c_void)>, *mut c_void);
type HeapStatsFn = unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char;

/// A wake the bridge calls from a worker's thread when it has news for the page (`lfjs_set_wake`).
pub type WakeFn = unsafe extern "C" fn(*mut c_void);
type WakeSetter = unsafe extern "C" fn(*mut c_void, Option<WakeFn>, *mut c_void);

/// The libraries tried, each with its functions or why it could not be used (tried once: a path that failed fails again
/// without being loaded again).
static LOADED: OnceLock<Mutex<Vec<(PathBuf, Result<&'static Api, String>)>>> = OnceLock::new();

/// `on_exit(user, id, code)`, called on the program's own thread once it has ended (`lfjs_node_start`).
pub type NodeExitFn = unsafe extern "C" fn(*mut c_void, u32, i32);
/// `lfjs_node_start(options, length, on_exit, user)`: a Node program on an isolate and a thread of its own, in this
/// process (the bridge's src/node, docs/node-isolate.md); its id, 0 when it could not start.
pub type NodeStartFn = unsafe extern "C" fn(*const c_char, usize, Option<NodeExitFn>, *mut c_void) -> u32;
/// `lfjs_node_stop(id)`: ends a program `lfjs_node_start` started.
pub type NodeStopFn = unsafe extern "C" fn(u32);

/// The Node runtime of the first bridge loaded that has one (optional exports: bridges since src/node, unix and V8).
static NODE: OnceLock<(NodeStartFn, NodeStopFn)> = OnceLock::new();

/// The bridge's Node runtime, once a bridge that has one is loaded (`plugins` lends it to the plugins that ask,
/// `lf_plugin_node`).
pub fn node_runtime() -> Option<(NodeStartFn, NodeStopFn)> {
    NODE.get().copied()
}

/// `on_output(user, id, kind, bytes, length)`, on the program's thread: what it writes and sends (`lfjs_node_start_piped`).
pub type NodeOutputFn = unsafe extern "C" fn(*mut c_void, u32, i32, *const u8, usize);
/// `lfjs_node_start_piped(options, length, on_exit, on_output, user)`: `lfjs_node_start`, its program talking to the
/// caller (its stdout, stderr and messages to `on_output`).
pub type NodeStartPipedFn = unsafe extern "C" fn(*const c_char, usize, Option<NodeExitFn>, Option<NodeOutputFn>, *mut c_void) -> u32;
/// `lfjs_node_input(id, kind, bytes, length)`: its stdin, its stdin's end, a message, the channel's end; 1 taken.
pub type NodeInputFn = unsafe extern "C" fn(u32, i32, *const u8, usize) -> i32;

/// The bridge's Node runtime with its programs' channel (`lilyframe.node`, node.rs).
#[derive(Clone, Copy)]
pub struct NodePipes {
    pub start: NodeStartPipedFn,
    pub input: NodeInputFn,
    pub stop: NodeStopFn,
}

static NODE_PIPES: OnceLock<NodePipes> = OnceLock::new();

/// The bridge's Node runtime with its channel, once a bridge that has one is loaded (bridges since the channel).
pub fn node_pipes() -> Option<NodePipes> {
    NODE_PIPES.get().copied()
}

/// The bridge in the library at `path`: loaded the first time, its ABI checked, and said on the standard error.
pub fn load(path: &Path) -> Result<&'static Api, String> {
    load_and(path, true)
}

/// The same without a word: for a library in someone else's program, whose terminal is not ours.
pub fn load_quietly(path: &Path) -> Result<&'static Api, String> {
    load_and(path, false)
}

fn load_and(path: &Path, says: bool) -> Result<&'static Api, String> {
    let loaded = LOADED.get_or_init(|| Mutex::new(Vec::new()));
    let mut loaded = loaded.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, api)) = loaded.iter().find(|(p, _)| p == path) {
        return api.clone();
    }
    let api = open(path).map(|api| &*Box::leak(Box::new(api)));
    if api.is_ok() && says {
        eprintln!("scripts: the JS bridge from {}", path.display());
    }
    loaded.push((path.to_path_buf(), api.clone()));
    api
}

#[cfg(windows)]
pub(crate) mod os {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    /// The library, loaded for the process (never freed).
    pub fn open(path: &std::path::Path) -> Result<*mut c_void, String> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: a NUL-terminated path.
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() { Err(format!("cannot load {}", path.display())) } else { Ok(module) }
    }

    /// An export, by its NUL-terminated name.
    pub fn symbol(module: *mut c_void, name: &[u8]) -> Option<*mut c_void> {
        // SAFETY: a loaded module, a NUL-terminated name.
        let p = unsafe { GetProcAddress(module, name.as_ptr()) };
        (!p.is_null()).then_some(p)
    }
}

/// macOS and Linux: dlopen (libSystem / libc: nothing to link).
#[cfg(unix)]
pub(crate) mod os {
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }
    const RTLD_NOW: c_int = 0x2;
    #[cfg(target_os = "macos")]
    const RTLD_LOCAL: c_int = 0x4;
    #[cfg(not(target_os = "macos"))]
    const RTLD_LOCAL: c_int = 0;

    pub fn open(path: &std::path::Path) -> Result<*mut c_void, String> {
        use std::os::unix::ffi::OsStrExt;
        let c = CString::new(path.as_os_str().as_bytes()).map_err(|_| format!("bad path {}", path.display()))?;
        // SAFETY: a NUL-terminated path; the library stays loaded for the process.
        unsafe {
            let handle = dlopen(c.as_ptr(), RTLD_NOW | RTLD_LOCAL);
            if handle.is_null() {
                let why = dlerror();
                let why = if why.is_null() { String::new() } else { CStr::from_ptr(why).to_string_lossy().into_owned() };
                return Err(format!("cannot load {}: {why}", path.display()));
            }
            Ok(handle)
        }
    }

    pub fn symbol(handle: *mut c_void, name: &[u8]) -> Option<*mut c_void> {
        // SAFETY: a loaded library, a NUL-terminated name.
        let p = unsafe { dlsym(handle, name.as_ptr() as *const c_char) };
        (!p.is_null()).then_some(p)
    }
}

#[cfg(not(any(windows, unix)))]
pub(crate) mod os {
    pub fn open(path: &std::path::Path) -> Result<*mut std::ffi::c_void, String> {
        Err(format!("cannot load {} on this platform", path.display()))
    }
    pub fn symbol(_: *mut std::ffi::c_void, _: &[u8]) -> Option<*mut std::ffi::c_void> {
        None
    }
}

fn open(path: &Path) -> Result<Api, String> {
    let module = os::open(path)?;
    let sym = |name: &[u8]| os::symbol(module, name);
    macro_rules! f {
        ($name:literal) => {
            // SAFETY: the export's signature is the bridge's (include/lilyframe_jsbridge.h, ABI 1, checked below).
            unsafe {
                std::mem::transmute::<*mut c_void, _>(
                    sym(concat!($name, "\0").as_bytes()).ok_or_else(|| format!("{}: no {}", path.display(), $name))?,
                )
            }
        };
    }
    let api = Api {
        abi_version: f!("lfjs_abi_version"),
        new: f!("lfjs_new"),
        free: f!("lfjs_free"),
        set_budget: f!("lfjs_set_budget"),
        call: f!("lfjs_call"),
        run_jobs: f!("lfjs_run_jobs"),
        text: f!("lfjs_text"),
        error: f!("lfjs_error"),
        result: f!("lfjs_result"),
        result_buffer: sym(b"lfjs_result_buffer\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, ResultBuffer>(p) }),
        load_bytecode: f!("lfjs_load_bytecode"),
        // SAFETY: as above (optional exports).
        load_bytecode_file: sym(b"lfjs_load_bytecode_file\0")
            .map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char) -> i32>(p) }),
        set_capabilities: sym(b"lfjs_set_capabilities\0")
            .map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char, usize) -> i32>(p) }),
        calling_realm: sym(b"lfjs_calling_realm\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(p) }),
        set_wake: sym(b"lfjs_set_wake\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, WakeSetter>(p) }),
        collect_soon: sym(b"lfjs_collect_soon\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(p) }),
        trim_step: sym(b"lfjs_trim_step\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, u32) -> i32>(p) }),
        trim_if_worth: sym(b"lfjs_trim_if_worth\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(p) }),
        trim: sym(b"lfjs_trim\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void)>(p) }),
        heap_used: sym(b"lfjs_heap_used\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> u64>(p) }),
        heap_stats: sym(b"lfjs_heap_stats\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, HeapStatsFn>(p) }),
        eval: sym(b"lfjs_eval\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, EvalFn>(p) }),
        cache_script: sym(b"lfjs_cache_script\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, EvalFn>(p) }),
        cache_dom: sym(b"lfjs_cache_dom\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, CacheDomFn>(p) }),
        port_hub: sym(b"lfjs_port_hub\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> u64>(p) }),
        new_in_port_hub: sym(b"lfjs_new_in_port_hub\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, NewInHubFn>(p) }),
        ask_turn: sym(b"lfjs_ask_turn\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void)>(p) }),
        pending: sym(b"lfjs_pending\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(p) }),
        pages: match (sym(b"lfjs_new_page\0"), sym(b"lfjs_enter_page\0"), sym(b"lfjs_free_page\0")) {
            // SAFETY: as above.
            (Some(new), Some(enter), Some(free)) => Some(unsafe {
                PageFns {
                    new: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, Option<HostFn>, *mut c_void, i32) -> i32>(new),
                    enter: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32) -> i32>(enter),
                    free: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32)>(free),
                }
            }),
            _ => None,
        },
    };
    if api.calling_realm.is_none() {
        eprintln!("scripts: {} does not say which realm asks (no lfjs_calling_realm): the page is served none of what it was granted", path.display());
    }
    // SAFETY: a function of no arguments.
    let abi = unsafe { (api.abi_version)() };
    if abi != LFJS_ABI_VERSION {
        return Err(format!("{}: JS bridge ABI {abi}, not {LFJS_ABI_VERSION}", path.display()));
    }
    // What a page's scripts leave on the disk: by what the main process said of each. (An older bridge asks nothing.)
    if let Some(keep_rule) = sym(b"lfjs_keep_rule\0") {
        type Rule = unsafe extern "C" fn(unsafe extern "C" fn(*const u8, usize) -> i32, unsafe extern "C" fn(*mut u8) -> i32);
        // SAFETY: the export's signature is the bridge's; the functions given are this program's, called from any thread.
        unsafe { std::mem::transmute::<*mut c_void, Rule>(keep_rule)(keeps_script, scripts_site) };
    }
    // Whether this process is its page's, to be ended for a script that nothing stops. (An older bridge ends nothing.)
    if let Some(set) = sym(b"lfjs_set_last_resort\0") {
        // SAFETY: the export's signature is the bridge's.
        crate::last_resort::tell(unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(unsafe extern "C" fn(*mut c_void, i32, u64), *mut c_void)>(set) });
    }
    // One ANGLE for the pages in JavaScript and the pages in Froglet (std.webgl), which each have WebGL's code: the
    // host's. (An older bridge keeps one of its own.)
    #[cfg(feature = "webgl")]
    if let Some(use_angle) = sym(b"lfjs_use_angle\0") {
        // SAFETY: the export's signature is the bridge's; the table is this program's, never unloaded.
        let taken = unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const c_void) -> i32>(use_angle)(lilyframe_webgl::graphic::owner()) };
        if taken == 0 {
            eprintln!("scripts: {} keeps an ANGLE of its own", path.display());
        }
    }
    if let (Some(start), Some(stop)) = (sym(b"lfjs_node_start\0"), sym(b"lfjs_node_stop\0")) {
        // SAFETY: the exports' signatures are the bridge's (its src/lib.rs).
        let _ = NODE.set(unsafe { (std::mem::transmute::<*mut c_void, NodeStartFn>(start), std::mem::transmute::<*mut c_void, NodeStopFn>(stop)) });
        if let (Some(piped), Some(input)) = (sym(b"lfjs_node_start_piped\0"), sym(b"lfjs_node_input\0")) {
            // SAFETY: as above.
            let _ = NODE_PIPES.set(unsafe {
                NodePipes {
                    start: std::mem::transmute::<*mut c_void, NodeStartPipedFn>(piped),
                    input: std::mem::transmute::<*mut c_void, NodeInputFn>(input),
                    stop: std::mem::transmute::<*mut c_void, NodeStopFn>(stop),
                }
            });
        }
    }
    Ok(api)
}

/// The clipboard of the host that owns it, for the scripts' `clipboard.read` (the text it answers) and `clipboard.write`
/// (its text, nothing answered): asked only once `scripts::clipboard_permitted` allowed the operation. None: not a
/// clipboard of this host's (the view's own answer, `scripts::host_op`, is asked instead).
pub type ClipboardOp = fn(op: &str, arg: &str) -> Option<Option<String>>;

/// What a world's callback needs (owned by the world, at a fixed address for its life).
struct Context {
    api: &'static Api,
    clipboard: Option<ClipboardOp>,
    /// The page its operations are answered from (`JsWorld::answers`), whichever page's script is under way in its world.
    page: RefCell<Option<Rc<Answers>>>,
    /// That page is gone.
    gone: Cell<bool>,
}

impl Context {
    fn new(api: &'static Api, clipboard: Option<ClipboardOp>) -> Box<Context> {
        Box::new(Context { api, clipboard, page: RefCell::new(None), gone: Cell::new(false) })
    }
}

/// The bridge's `lfjs_keep_rule`: `electron::scripts_site`.
///
/// # Safety
/// `site` has room for 16 bytes.
unsafe extern "C" fn scripts_site(site: *mut u8) -> i32 {
    let Some(of) = crate::electron::scripts_site() else { return 0 };
    // SAFETY: per the caller.
    unsafe { std::ptr::copy_nonoverlapping(of.as_ptr(), site, of.len()) };
    1
}

/// The bridge's `lfjs_keep_rule`: `electron::keeps_script`.
///
/// # Safety
/// `name` has `length` bytes.
unsafe extern "C" fn keeps_script(name: *const u8, length: usize) -> i32 {
    // SAFETY: per the caller.
    let name = unsafe { std::slice::from_raw_parts(name, length) };
    i32::from(std::str::from_utf8(name).is_ok_and(crate::electron::keeps_script))
}

/// The realm of the world `js` whose script asks, as its bridge says (`lfjs_calling_realm`); a bridge that cannot say
/// is `REALM_UNKNOWN`, served none of what the page was granted (its workers may run in the page's realm: the host-live
/// audit's MA).
///
/// # Safety
/// `js` is a live world of the bridge that gave `calling_realm`, inside its host call.
unsafe fn realm_asking(calling_realm: Option<unsafe extern "C" fn(*mut c_void) -> i32>, js: *mut c_void) -> i32 {
    // SAFETY: as documented.
    calling_realm.map_or(crate::scripts::REALM_UNKNOWN, |f| unsafe { f(js) })
}

/// The bridge's call for an operation of its host's (`lfjs_host`).
unsafe extern "C" fn host(ctx: *mut c_void, js: *mut c_void, op: *const c_char, op_len: usize, arg: *const c_char, arg_len: usize) -> i32 {
    // Nothing unwinds into the bridge's C.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if ctx.is_null() || js.is_null() || op.is_null() {
            return;
        }
        // SAFETY: the context is the world's own (`World::open`), alive while the world is.
        let ctx = unsafe { &*(ctx as *const Context) };
        if ctx.gone.get() {
            return;
        }
        // SAFETY: the bridge passes valid (pointer, length) pairs for the call.
        let bytes = |p: *const c_char, n: usize| if p.is_null() || n == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(p.cast::<u8>(), n) } };
        let op = String::from_utf8_lossy(bytes(op, op_len)).into_owned();
        let raw = bytes(arg, arg_len);
        // The realm that asks (the page's, an iframe's, a worker's): what the page was granted is served to the page only
        // (trust's counter-check 2 of 2026-11-25); a bridge that cannot say is served no grant (its workers may run in
        // the page's realm).
        // SAFETY: a live world, inside its host call.
        let realm = unsafe { realm_asking(ctx.api.calling_realm, js) };
        let page = ctx.page.borrow().clone();
        let answer = crate::scripts::with_calling_realm(realm, || crate::scripts::answered_from(page.as_deref(), || {
            // (An argument that ends with bytes as they are, never read as text: a canvas's pixels.)
            if crate::scripts::takes_bytes(&op) {
                return crate::scripts::host_op_bytes(&op, raw);
            }
            let arg = String::from_utf8_lossy(raw).into_owned();
            if op == "clipboard.read" || op == "clipboard.write" {
                if !crate::scripts::clipboard_permitted(&op) {
                    None
                } else {
                    match ctx.clipboard.and_then(|f| f(&op, &arg)) {
                        Some(answer) => answer,
                        None => crate::scripts::host_op(&op, &arg),
                    }
                }
            } else {
                crate::scripts::host_op(&op, &arg)
            }
        }));
        // The envelopes the answer's markers name, given by file before the bridge reads the answer.
        if let Some(load_file) = ctx.api.load_bytecode_file {
            for path in crate::scripts::answered_from(page.as_deref(), crate::scripts::take_bytecode_files) {
                if let Ok(c) = CString::new(path) {
                    // SAFETY: a live world, a NUL-terminated path.
                    unsafe { load_file(js, c.as_ptr()) };
                }
            }
        }
        if let Some(answer) = answer {
            // SAFETY: a live world; the bridge copies the result.
            unsafe { (ctx.api.result)(js, answer.as_ptr().cast(), answer.len()) };
        }
        // (`fetch.body`'s answer, an ArrayBuffer to the script.)
        if let (Some(bytes), Some(result_buffer)) = (crate::scripts::answered_from(page.as_deref(), crate::scripts::take_answer_bytes), ctx.api.result_buffer) {
            unsafe extern "C" fn gone(owner: *mut c_void) {
                // SAFETY: the box given with the buffer, given back once.
                drop(unsafe { Box::from_raw(owner.cast::<Vec<u8>>()) });
            }
            let mut body = Box::new(bytes);
            let (bytes, length) = (body.as_mut_ptr(), body.len());
            // SAFETY: a live world; the bytes are the script's own until `gone`.
            unsafe { result_buffer(js, bytes, length, Some(gone), Box::into_raw(body).cast()) };
        }
    }));
    0
}

/// What a bridge's world says when it passed its memory limit: it is finished, and freed at once (its memory back).
const OUT_OF_MEMORY: &str = "out of memory";
const LFJS_INTERRUPTED: i32 = 2;

/// An isolated world of the bridge, for as long as a page lives in it.
struct Engine {
    api: &'static Api,
    /// Null once the world was freed, for passing its memory limit or with its last page.
    js: Cell<*mut c_void>,
    /// The calls into it under way: it is not freed within one.
    calls: Cell<u32>,
}

impl Engine {
    /// Frees the world. (Nothing is called in it from here on.)
    fn free(&self) {
        let js = self.js.replace(std::ptr::null_mut());
        if !js.is_null() {
            // SAFETY: a live world, not used again, no call into it under way.
            unsafe { (self.api.free)(js) };
        }
    }
}

/// A page's own world of the bridge, with the emulated DOM: a world of its own, or its place in that of the pages of its
/// origin (`JsWorld::pages`).
pub struct World {
    engine: Rc<Engine>,
    /// Its number there (0: the first).
    page: i32,
    /// Boxed: its address is the callback's context for the page's life.
    context: Box<Context>,
    /// The bridge refused the capabilities it was declared (malformed): the world has none of them.
    pub capabilities_refused: bool,
}

/// The script's route through the bridge. Imports may use different source encoding in V8.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(i32)]
pub enum ScriptKind {
    Classic = 0,
    Module = 1,
    Import = 2,
}

impl Api {
    /// Compile external (name, source, kind) scripts into the bridge's own sealed cache.
    /// This transient world has no DOM, host callback or capabilities. Never fall back to eval.
    pub fn cache_scripts(&'static self, scripts: &[(&str, &str, ScriptKind)]) -> Result<usize, String> {
        if scripts.is_empty() {
            return Ok(0);
        }
        let compile = self.cache_script.ok_or("JS bridge has no script compiler")?;
        let stack = script_stack().ok_or("too little stack to compile scripts")?;
        // SAFETY: no callback or context is registered. World owns the handle on all exit paths.
        let js = unsafe { (self.new)(None, std::ptr::null_mut(), MEMORY_LIMIT, stack, 0) };
        if js.is_null() {
            return Err("could not create JS compiler world".into());
        }
        let engine = Rc::new(Engine { api: self, js: Cell::new(js), calls: Cell::new(0) });
        let mut world = World { engine, page: 0, context: Context::new(self, None), capabilities_refused: false };
        world.set_budget(5000);
        if let Some(bootstrap) = self.cache_dom {
            // SAFETY: this is the same empty, live world that owns the script compiler.
            if unsafe { bootstrap(js) } != 0 {
                eprintln!("scripts: cannot precompile the DOM bootstrap, using the normal startup path");
            }
        }
        for &(name, source, kind) in scripts {
            let filename = CString::new(name).map_err(|_| "NUL in script name")?;
            // SAFETY: the world and both buffers live through the synchronous compile.
            let status = unsafe { compile(js, source.as_ptr().cast(), source.len(), filename.as_ptr(), kind as i32) };
            if status < 0 {
                return Err("JS engine does not support script preparation".into());
            }
            if status != 0 {
                return Err(format!("{}: {}", crate::files::printable(name), crate::files::printable(&world.string(self.error))));
            }
        }
        Ok(scripts.len())
    }
}

impl World {
    /// A world of the bridge `api`, declared `capabilities` (the bridge's JSON or manifest lines; "" for none, as an
    /// iframe's) before the page loads, with the host's clipboard. None when the bridge cannot make one.
    pub fn open(api: &'static Api, capabilities: &str, clipboard: Option<ClipboardOp>) -> Option<World> {
        Self::open_in(api, capabilities, clipboard, None)
    }

    /// `open`, the world sharing the ports of the world whose hub is `hub` (`port_hub`: an iframe's page's world in
    /// its page's), so that MessagePorts pass between them in their messages. A bridge that cannot, or a hub gone: a
    /// world of its own.
    pub fn open_in(api: &'static Api, capabilities: &str, clipboard: Option<ClipboardOp>, hub: Option<u64>) -> Option<World> {
        // (No more stack for its scripts than the thread has: `script_stack`.)
        let Some(stack) = script_stack() else {
            eprintln!("scripts: too little of the thread's stack is left to run any ({} KiB at least): the page runs none", 2 * SCRIPT_STACK_LEAST >> 10);
            return None;
        };
        let mut context = Context::new(api, clipboard);
        let ctx = &mut *context as *mut Context as *mut c_void;
        // SAFETY: the callback and its context live as long as the world; 64 MB of script memory at most.
        let in_hub = match (hub, api.new_in_port_hub) {
            (Some(hub), Some(new_in)) => unsafe { new_in(Some(host), ctx, MEMORY_LIMIT, stack, LFJS_DOM, hub) },
            _ => std::ptr::null_mut(),
        };
        let js = if in_hub.is_null() { unsafe { (api.new)(Some(host), ctx, MEMORY_LIMIT, stack, LFJS_DOM) } } else { in_hub };
        if js.is_null() {
            return None;
        }
        let mut capabilities_refused = false;
        if !capabilities.trim().is_empty() {
            capabilities_refused = match api.set_capabilities {
                // SAFETY: a live world; the text lives through the call.
                Some(set) => (unsafe { set(js, capabilities.as_ptr().cast(), capabilities.len()) }) != 0,
                // An older bridge grants nothing beyond the DOM.
                None => true,
            };
            if capabilities_refused {
                eprintln!("scripts: the JS bridge refused the capabilities it was declared: the page's world has none");
            }
        }
        // SAFETY: a live world.
        unsafe { (api.set_budget)(js, 5000) };
        let engine = Rc::new(Engine { api, js: Cell::new(js), calls: Cell::new(0) });
        Some(World { engine, page: 0, context, capabilities_refused })
    }

    /// Another page in this world, of its origin (`lfjs_new_page`): the realm the bridge named, or a new one (0). It is
    /// granted nothing, and shares the world's ports and memory limit.
    pub fn page_beside(&self, realm: i32) -> Option<World> {
        Self::page_in(&self.engine, self.context.clipboard, realm)
    }

    fn page_in(engine: &Rc<Engine>, clipboard: Option<ClipboardOp>, realm: i32) -> Option<World> {
        let (pages, js) = (engine.api.pages?, engine.js.get());
        if js.is_null() {
            return None;
        }
        let mut context = Context::new(engine.api, clipboard);
        let ctx = &mut *context as *mut Context as *mut c_void;
        // SAFETY: a live world on its thread; the callback and its context live as long as the page.
        let page = unsafe { (pages.new)(js, Some(host), ctx, realm) };
        (page > 0).then(|| World { engine: engine.clone(), page, context, capabilities_refused: false })
    }

    /// `f` with the world, this page the one its calls are for; None once the world is gone.
    fn within<T>(&self, f: impl FnOnce(*mut c_void) -> T) -> Option<T> {
        struct Back<'a>(&'a Engine, Option<(PageFns, i32)>);
        impl Drop for Back<'_> {
            fn drop(&mut self) {
                self.0.calls.set(self.0.calls.get() - 1);
                if let Some((pages, was)) = self.1.filter(|_| !self.0.js.get().is_null()) {
                    // SAFETY: a live world.
                    unsafe { (pages.enter)(self.0.js.get(), was) };
                }
            }
        }
        let js = self.engine.js.get();
        if js.is_null() {
            return None;
        }
        // SAFETY: a live world, a page of it.
        let was = self.engine.api.pages.map(|pages| (pages, unsafe { (pages.enter)(js, self.page) }));
        self.engine.calls.set(self.engine.calls.get() + 1);
        let _back = Back(&self.engine, was);
        Some(f(js))
    }

    fn api(&self) -> &'static Api {
        self.engine.api
    }

    /// Gives the bridge the wake its workers call from their threads with news for the page (a function of the
    /// program, callable from any thread); false when the bridge has none (an older one pumps its workers with the page).
    pub fn set_wake(&self, wake: WakeFn) -> bool {
        // SAFETY: a live world; the wake lives for the program.
        self.api().set_wake.is_some_and(|set| self.within(|js| unsafe { set(js, Some(wake), std::ptr::null_mut()) }).is_some())
    }

    /// The id of the world's ports' hub, for its iframes' pages' worlds to be made in it (`open_in`); None from a
    /// bridge that cannot share one.
    pub fn port_hub(&self) -> Option<u64> {
        let f = self.api().port_hub?;
        // SAFETY: a live world.
        self.within(|js| unsafe { f(js) }).filter(|&h| h != 0)
    }

    /// How long a call may run, in milliseconds.
    pub fn set_budget(&mut self, ms: u32) {
        // SAFETY: a live world.
        self.within(|js| unsafe { (self.api().set_budget)(js, ms) });
    }

    /// Asks the bridge for a collection in steps, when there is garbage enough (`lfjs_collect_soon`): whether one is under
    /// way, for `trim_step`. None under an engine whose collections come whole.
    pub fn collect_soon(&mut self) -> Option<bool> {
        let collect = self.api().collect_soon.filter(|_| self.api().trim_step.is_some())?;
        // SAFETY: a live world on its owning thread, outside any host callback.
        let under_way = self.within(|js| unsafe { collect(js) })?;
        (under_way >= 0).then_some(under_way > 0)
    }

    /// `trim_if_worth` in steps of about `milliseconds`: how long to wait for the next, None when none is left. (Whole at
    /// once under a bridge without them.)
    pub fn trim_step(&mut self, milliseconds: u32) -> Option<std::time::Duration> {
        // SAFETY: a live world on its owning thread, outside any host callback.
        match self.api().trim_step.and_then(|step| self.within(|js| unsafe { step(js, milliseconds) })) {
            Some(wait) => u64::try_from(wait).ok().filter(|&ms| ms > 0).map(std::time::Duration::from_millis),
            None => {
                self.trim_if_worth();
                None
            }
        }
    }

    /// `trim`, when the world let go of enough since the last one (at once under a bridge that cannot tell).
    pub fn trim_if_worth(&mut self) {
        // SAFETY: a live world on its owning thread, outside any host callback.
        if self.api().trim_if_worth.and_then(|trim| self.within(|js| unsafe { trim(js) })).is_none() {
            self.trim();
        }
    }

    /// Hints the bridge that the world is at rest so it can compact its heap.
    pub fn trim(&mut self) {
        if let Some(trim) = self.api().trim {
            // SAFETY: a live world on its owning thread, outside any host callback.
            self.within(|js| unsafe { trim(js) });
        }
    }

    /// What the world's JS engine holds, and its workers', as the bridge's JSON (`lfjs_heap_stats`: the page's world
    /// first, then each worker's, each with its heap's totals and spaces in bytes). None when the bridge cannot say, or
    /// the world is gone.
    pub fn heap_stats(&mut self) -> Option<String> {
        let stats = self.api().heap_stats?;
        let mut length = 0usize;
        // SAFETY: a live world on its owning thread, outside any host callback; the text is the bridge's until its next
        // call on this thread, copied at once.
        let text = self.within(|js| unsafe { stats(js, &mut length) })?;
        if text.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(text.cast::<u8>(), length) };
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    /// The bytes the world's JS heap and its workers' use (`lfjs_heap_used`: the engines' totals, no walk of the heap). None
    /// when the bridge cannot say so cheaply (then `heap_stats`), or the world is gone.
    pub fn heap_used(&mut self) -> Option<u64> {
        let used = self.api().heap_used?;
        // SAFETY: a live world on its owning thread, outside any host callback.
        self.within(|js| unsafe { used(js) })
    }

    /// After an entry: a world that passed its memory limit runs nothing more, so it is freed now rather than when the
    /// page goes (its scripts stop; the page stays as it is). Not within another page's call, which is stopped too and
    /// frees it.
    fn finished(&mut self, status: i32, error: &str) {
        if status == LFJS_INTERRUPTED && error.starts_with(OUT_OF_MEMORY) && self.engine.calls.get() == 0 && !self.engine.js.get().is_null() {
            eprintln!("scripts: the page's scripts were stopped and their world freed: {error}");
            self.engine.free();
        }
    }

    fn gone() -> String {
        format!("{OUT_OF_MEMORY}: the page's scripts were stopped (their world passed its memory limit)")
    }

    fn string(&self, f: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char) -> String {
        let mut n = 0usize;
        // SAFETY: the bridge's buffer is valid until its next call.
        let p = if self.engine.js.get().is_null() { std::ptr::null() } else { unsafe { f(self.engine.js.get(), &mut n) } };
        if p.is_null() { String::new() } else { unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p.cast::<u8>(), n)).into_owned() } }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        // (Its scripts, held by another page of its world, are answered nothing from here on.)
        self.context.gone.set(true);
        self.context.page.borrow_mut().take();
        if Rc::strong_count(&self.engine) == 1 {
            self.engine.free();
        } else if let Some(pages) = self.api().pages
            && !self.engine.js.get().is_null()
        {
            // SAFETY: a live world, a page of it, not used again.
            unsafe { (pages.free)(self.engine.js.get(), self.page) };
        }
    }
}

impl JsWorld for World {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        let name = CString::new(name).map_err(|e| e.to_string())?;
        // NUL-terminated: QuickJS reads one byte past what it is given.
        let mut buffer = Vec::with_capacity(arg.len() + 1);
        buffer.extend_from_slice(arg.as_bytes());
        buffer.push(0);
        // SAFETY: both strings live through the call.
        let status = self.within(|js| unsafe { (self.api().call)(js, name.as_ptr(), buffer.as_ptr().cast(), arg.len()) }).ok_or_else(Self::gone)?;
        if status == 0 {
            return Ok(self.string(self.api().text));
        }
        let error = self.string(self.api().error);
        self.finished(status, &error);
        Err(error)
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        // SAFETY: a live world.
        let status = self.within(|js| unsafe { (self.api().run_jobs)(js) }).ok_or_else(Self::gone)?;
        if status == LFJS_INTERRUPTED {
            let error = self.string(self.api().error);
            self.finished(status, &error);
            return if self.engine.js.get().is_null() { Err(error) } else { Ok(()) };
        }
        if status < 0 { Err(self.string(self.api().error)) } else { Ok(()) }
    }

    fn load_bytecode(&mut self, envelope: &[u8]) -> bool {
        // SAFETY: the envelope lives through the call; the bridge checks it (its version and checksum).
        self.within(|js| unsafe { (self.api().load_bytecode)(js, envelope.as_ptr(), envelope.len()) }) == Some(0)
    }

    fn loads_bytecode_files(&self) -> bool {
        self.api().load_bytecode_file.is_some()
    }

    fn asker(&self) -> Option<crate::held::Asker> {
        self.api().ask_turn.filter(|_| !self.engine.js.get().is_null()).map(|ask| crate::held::Asker(ask, self.engine.js.get()))
    }

    fn pending(&self) -> bool {
        // SAFETY: a live world.
        self.api().pending.and_then(|f| self.within(|js| unsafe { f(js) })).is_some_and(|n| n > 0)
    }

    fn pages(&self) -> Option<Pages> {
        self.api().pages?;
        let (engine, clipboard) = (Rc::downgrade(&self.engine), self.context.clipboard);
        Some(Rc::new(move |realm| Some(Box::new(World::page_in(&engine.upgrade()?, clipboard, realm)?) as Box<dyn JsWorld>)))
    }

    fn set_wake(&self, wake: WakeFn) {
        World::set_wake(self, wake);
    }

    fn page_number(&self) -> Option<i32> {
        self.api().pages.map(|_| self.page)
    }

    fn answers(&mut self, page: &Rc<Answers>) {
        *self.context.page.borrow_mut() = Some(page.clone());
    }

    fn set_budget(&mut self, ms: u32) {
        World::set_budget(self, ms);
    }

    fn trim(&mut self) {
        World::trim(self);
    }

    fn trim_step(&mut self, milliseconds: u32) -> Option<std::time::Duration> {
        World::trim_step(self, milliseconds)
    }

    fn eval(&mut self, code: &str, filename: &str) -> Result<(), String> {
        let Some(eval) = self.api().eval else { return Err("the JS bridge has no lfjs_eval".into()) };
        let name = CString::new(filename).map_err(|e| e.to_string())?;
        // NUL-terminated: QuickJS reads one byte past what it is given.
        let mut buffer = Vec::with_capacity(code.len() + 1);
        buffer.extend_from_slice(code.as_bytes());
        buffer.push(0);
        // SAFETY: both strings live through the call; a classic script (module 0).
        let status = self.within(|js| unsafe { eval(js, buffer.as_ptr().cast(), code.len(), name.as_ptr(), 0) }).ok_or_else(Self::gone)?;
        if status == 0 {
            return Ok(());
        }
        let error = self.string(self.api().error);
        self.finished(status, &error);
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" fn a_worker(_: *mut c_void) -> i32 {
        crate::scripts::REALM_WORKER
    }

    #[test]
    fn a_bridge_that_cannot_say_which_realm_asks_is_not_taken_for_the_page() {
        // SAFETY: neither reads the world.
        unsafe {
            assert_eq!(realm_asking(None, std::ptr::null_mut()), crate::scripts::REALM_UNKNOWN);
            assert_eq!(realm_asking(Some(a_worker), std::ptr::null_mut()), crate::scripts::REALM_WORKER);
        }
        assert_ne!(crate::scripts::REALM_UNKNOWN, crate::scripts::REALM_PAGE);
    }
}
