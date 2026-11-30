//! Native host plugins (`--plugin <name>=<library>`), loaded explicitly by the host at start-up and exposed to the
//! page's own realm as `lilyframe.plugins.<name>` when the `plugin` capability is granted (`grants.rs`, `trust.rs`).
//!
//! Application-specific desktop capabilities (for example, a custom language-server / extension host or archive handler
//! belonging to a specific application) live in that application's own repository as a `cdylib` plugin rather than inside
//! LilyFrame itself.
//!
//! # Security invariants
//! - Plugins are never discovered from content folders or manifests next to content; only the host's explicit `--plugin`
//!   command-line flag loads a library, and every loaded plugin's directory is added to `files::program_folders()` so no
//!   `fs` grant can overwrite it.
//! - Only `REALM_PAGE` (`REALM_MAIN` in `trust.rs`) with `capability plugin` may invoke `plugin.*`; iframes and workers
//!   receive nothing.

use crate::json;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub const LF_PLUGIN_ABI_VERSION: u32 = 1;

pub type PluginWakeFn = unsafe extern "C" fn();

type AbiVersionFn = unsafe extern "C" fn() -> u32;
type InitFn = unsafe extern "C" fn(
    wake: Option<PluginWakeFn>,
    site_ptr: *const u8,
    site_len: usize,
    read_ptr: *const u8,
    read_len: usize,
    write_ptr: *const u8,
    write_len: usize,
    deny_ptr: *const u8,
    deny_len: usize,
);
type CallFn = unsafe extern "C" fn(
    op_ptr: *const u8,
    op_len: usize,
    arg_ptr: *const u8,
    arg_len: usize,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32;
type PollFn = unsafe extern "C" fn(out_ptr: *mut *mut u8, out_len: *mut usize) -> i32;
type FreeFn = unsafe extern "C" fn(ptr: *mut u8, len: usize);
type ShutdownFn = unsafe extern "C" fn();
/// `lf_plugin_node(start, stop)` (optional): the host lends the plugin the JS bridge's Node runtime, so that a Node
/// program the plugin needs (an extension host, a language server) runs on an isolate of the host's process rather than
/// in a `node` of its own. `start` answers 0 while no bridge with that runtime is loaded: the plugin runs its `node`.
type NodeFn = unsafe extern "C" fn(start: crate::jsbridge::NodeStartFn, stop: crate::jsbridge::NodeStopFn);

struct LoadedPlugin {
    name: String,
    path: PathBuf,
    init: Option<InitFn>,
    call: CallFn,
    poll: Option<PollFn>,
    free: FreeFn,
    shutdown: Option<ShutdownFn>,
    node: Option<NodeFn>,
}

/// The bridge's `lfjs_node_start`, as lent to plugins: asked at the call (the bridge may be loaded after the plugin),
/// 0 without one, and nothing unwinds into the plugin.
unsafe extern "C" fn host_node_start(options: *const std::ffi::c_char, length: usize, on_exit: Option<crate::jsbridge::NodeExitFn>, user: *mut c_void) -> u32 {
    std::panic::catch_unwind(|| match crate::jsbridge::node_runtime() {
        // SAFETY: the plugin's options and callback, passed on as the bridge's ABI takes them.
        Some((start, _)) => unsafe { start(options, length, on_exit, user) },
        None => 0,
    })
    .unwrap_or(0)
}

/// The bridge's `lfjs_node_stop`, as lent to plugins.
unsafe extern "C" fn host_node_stop(id: u32) {
    let _ = std::panic::catch_unwind(|| {
        if let Some((_, stop)) = crate::jsbridge::node_runtime() {
            // SAFETY: an id of the bridge's (an unknown one is ignored).
            unsafe { stop(id) };
        }
    });
}

static PLUGINS: OnceLock<Mutex<Vec<LoadedPlugin>>> = OnceLock::new();
static NEWS: AtomicBool = AtomicBool::new(false);

/// A plugin the host itself provides (no library): the same `lilyframe.plugins.<name>` surface, the same grant
/// (`plugin`) and realm rule, answered by Rust code of the host (LilyFrame's Electron-compatible runtime, `electron.rs`).
pub trait BuiltinPlugin: Send + Sync {
    /// `call(op, arg)`: the answer's text ("" for none).
    fn call(&self, op: &str, arg: &str) -> String;
    /// The plugin's news since the last poll, as one JSON value the page's listener is given; None for none.
    fn poll(&self) -> Option<String>;
    /// Whether news waits that a poll has not taken: a plugin whose poll gives each page its own (Electron's, a
    /// WebContentsView's page beside the window's) keeps the loop awake for the pages whose turn has not come, which
    /// the process's one flag, cleared by the first page's poll, does not.
    fn pending(&self) -> bool {
        false
    }
}

static BUILTINS: OnceLock<Mutex<Vec<(String, &'static dyn BuiltinPlugin)>>> = OnceLock::new();

fn builtins() -> &'static Mutex<Vec<(String, &'static dyn BuiltinPlugin)>> {
    BUILTINS.get_or_init(|| Mutex::new(Vec::new()))
}

/// Registers a built-in plugin under `name` for the process's life (a name already taken, by a library or another
/// built-in, is refused).
pub fn register_builtin(name: &str, plugin: &'static dyn BuiltinPlugin) -> Result<(), String> {
    if !valid_name(name) {
        return Err(format!("plugin: invalid plugin name '{name}'"));
    }
    if registry().lock().unwrap_or_else(|e| e.into_inner()).iter().any(|p| p.name == name) {
        return Err(format!("plugin '{name}' is already loaded from a library"));
    }
    let mut list = builtins().lock().unwrap_or_else(|e| e.into_inner());
    if list.iter().any(|(n, _)| n == name) {
        return Err(format!("plugin '{name}' is already registered"));
    }
    list.push((name.to_owned(), plugin));
    Ok(())
}

/// Tells the host's loop a plugin has news (callable from any thread): what a library's wake callback does.
pub fn wake() {
    // SAFETY: the callback takes no arguments and only touches atomics and the host's wake.
    unsafe { on_plugin_wake() };
}

fn registry() -> &'static Mutex<Vec<LoadedPlugin>> {
    PLUGINS.get_or_init(|| Mutex::new(Vec::new()))
}

unsafe extern "C" fn on_plugin_wake() {
    let _ = std::panic::catch_unwind(|| {
        NEWS.store(true, Ordering::Release);
        crate::scripts::note_worker_news();
        crate::pty::wake_host_loop();
    });
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Loads a native host plugin `<name>=<path>` for the lifetime of the process.
pub fn load(name: &str, path: &Path) -> Result<(), String> {
    if !valid_name(name) {
        return Err(format!("plugin: invalid plugin name '{name}' (use ASCII letters, digits, '_' or '-')"));
    }
    let raw = path.to_string_lossy();
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return Err(format!("plugin: {raw}: network shares and device paths are refused"));
    }
    let canon = std::fs::canonicalize(path).map_err(|e| format!("plugin '{name}' ({}): {e}", path.display()))?;
    if !canon.is_file() {
        return Err(format!("plugin '{name}': {} is not a file", canon.display()));
    }
    let mut list = registry().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = list.iter().find(|p| p.name == name) {
        if existing.path == canon {
            return Ok(());
        }
        return Err(format!("plugin '{name}' is already loaded from {}", existing.path.display()));
    }

    let handle = os::open(&canon)?;
    let abi_fn: AbiVersionFn = os::symbol(handle, b"lf_plugin_abi_version\0")
        .map(|p| unsafe { std::mem::transmute::<*mut c_void, AbiVersionFn>(p) })
        .ok_or_else(|| format!("plugin '{name}' ({}) misses lf_plugin_abi_version", canon.display()))?;
    // SAFETY: verified export signature returning u32.
    let abi = unsafe { abi_fn() };
    if abi != LF_PLUGIN_ABI_VERSION {
        return Err(format!(
            "plugin '{name}' ({}) has ABI {abi}, expected {LF_PLUGIN_ABI_VERSION}",
            canon.display()
        ));
    }
    let call: CallFn = os::symbol(handle, b"lf_plugin_call\0")
        .map(|p| unsafe { std::mem::transmute::<*mut c_void, CallFn>(p) })
        .ok_or_else(|| format!("plugin '{name}' ({}) misses lf_plugin_call", canon.display()))?;
    let free: FreeFn = os::symbol(handle, b"lf_plugin_free\0")
        .map(|p| unsafe { std::mem::transmute::<*mut c_void, FreeFn>(p) })
        .ok_or_else(|| format!("plugin '{name}' ({}) misses lf_plugin_free", canon.display()))?;
    let init = os::symbol(handle, b"lf_plugin_init\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, InitFn>(p) });
    let poll = os::symbol(handle, b"lf_plugin_poll\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, PollFn>(p) });
    let shutdown = os::symbol(handle, b"lf_plugin_shutdown\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, ShutdownFn>(p) });
    let node = os::symbol(handle, b"lf_plugin_node\0").map(|p| unsafe { std::mem::transmute::<*mut c_void, NodeFn>(p) });

    eprintln!("plugins: loaded '{name}' from {}", canon.display());
    list.push(LoadedPlugin { name: name.to_owned(), path: canon, init, call, poll, free, shutdown, node });
    Ok(())
}

/// Parent directories of all loaded plugins, protected against `fs` writes (`files::program_folders`).
pub fn folders() -> Vec<PathBuf> {
    let Some(reg) = PLUGINS.get() else { return Vec::new() };
    let list = reg.lock().unwrap_or_else(|e| e.into_inner());
    list.iter().filter_map(|p| p.path.parent().map(Path::to_path_buf)).collect()
}

pub fn has_any() -> bool {
    PLUGINS.get().is_some_and(|r| !r.lock().unwrap_or_else(|e| e.into_inner()).is_empty())
        || BUILTINS.get().is_some_and(|b| !b.lock().unwrap_or_else(|e| e.into_inner()).is_empty())
}

fn paths_json(paths: &[PathBuf]) -> String {
    let quoted: Vec<String> = paths.iter().map(|p| json::quote(&p.to_string_lossy())).collect();
    format!("[{}]", quoted.join(","))
}

/// Initializes loaded plugins with the active world's site root, granted read/write roots, and protected folders.
pub fn init_world(site_root: Option<&str>, read_roots: &[PathBuf], write_roots: &[PathBuf], code_roots: &[PathBuf]) {
    let Some(reg) = PLUGINS.get() else { return };
    let site = site_root
        .map(|r| {
            let os = lilyframe_compiler::site::os_path(r);
            std::fs::canonicalize(os.as_ref()).unwrap_or_else(|_| PathBuf::from(os.as_ref())).to_string_lossy().into_owned()
        })
        .unwrap_or_default();
    let read_json = paths_json(read_roots);
    let write_json = paths_json(write_roots);
    let mut deny: Vec<PathBuf> = crate::files::protected_folders();
    deny.extend(crate::files::program_folders());
    deny.extend(code_roots.iter().cloned());
    let deny_json = paths_json(&deny);

    let list = reg.lock().unwrap_or_else(|e| e.into_inner());
    for plugin in list.iter() {
        if let Some(shutdown) = plugin.shutdown {
            // Reset any previous session if the page reloaded.
            unsafe { shutdown() };
        }
        if let Some(node) = plugin.node {
            // SAFETY: two functions of the host's, alive for the process.
            unsafe { node(host_node_start, host_node_stop) };
        }
        if let Some(init) = plugin.init {
            // SAFETY: all byte slices remain valid for the duration of `lf_plugin_init`.
            unsafe {
                init(
                    Some(on_plugin_wake),
                    site.as_ptr(),
                    site.len(),
                    read_json.as_ptr(),
                    read_json.len(),
                    write_json.as_ptr(),
                    write_json.len(),
                    deny_json.as_ptr(),
                    deny_json.len(),
                );
            }
        }
    }
}

pub fn shutdown_all() {
    let Some(reg) = PLUGINS.get() else { return };
    let list = reg.lock().unwrap_or_else(|e| e.into_inner());
    for plugin in list.iter() {
        if let Some(shutdown) = plugin.shutdown {
            // SAFETY: plugin shutdown takes no arguments.
            unsafe { shutdown() };
        }
    }
    NEWS.store(false, Ordering::Release);
}

pub fn operate(op: &str, arg: &str) -> Option<String> {
    let list = registry().lock().unwrap_or_else(|e| e.into_inner());
    match op {
        "plugin.list" => {
            let mut names: Vec<String> = list.iter().map(|p| json::quote(&p.name)).collect();
            if let Some(b) = BUILTINS.get() {
                names.extend(b.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(n, _)| json::quote(n)));
            }
            Some(format!("[{}]", names.join(",")))
        }
        "plugin.call" => {
            let (name, rest) = arg.split_once('\n')?;
            let (sub_op, payload) = rest.split_once('\n')?;
            let builtin = BUILTINS
                .get()
                .and_then(|b| b.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(n, _)| n == name).map(|(_, p)| *p));
            if let Some(plugin) = builtin {
                drop(list);
                return Some(plugin.call(sub_op, payload));
            }
            let plugin = list.iter().find(|p| p.name == name)?;
            let call = plugin.call;
            let free = plugin.free;
            drop(list);

            let mut out_ptr: *mut u8 = std::ptr::null_mut();
            let mut out_len: usize = 0;
            // SAFETY: `sub_op` and `payload` slices live across `call`; buffer returned in `out_ptr` is freed via `free`.
            let status = unsafe {
                call(
                    sub_op.as_ptr(),
                    sub_op.len(),
                    payload.as_ptr(),
                    payload.len(),
                    &mut out_ptr,
                    &mut out_len,
                )
            };
            let text = if !out_ptr.is_null() && out_len > 0 {
                // SAFETY: `out_ptr..out_ptr+out_len` was allocated by the plugin and is freed immediately below.
                let s = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(out_ptr, out_len)).into_owned() };
                unsafe { free(out_ptr, out_len) };
                s
            } else {
                if !out_ptr.is_null() {
                    unsafe { free(out_ptr, out_len) };
                }
                String::new()
            };
            if status < 0 && text.is_empty() {
                Some("{\"e\":\"EIO\"}".into())
            } else {
                Some(text)
            }
        }
        _ => None,
    }
}

pub fn pending() -> bool {
    NEWS.load(Ordering::Acquire) || BUILTINS.get().is_some_and(|b| b.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(_, p)| p.pending()))
}

/// Polls loaded plugins for asynchronous batches: `[["<pluginName>", <eventsJson>], ...]`.
pub fn take_events() -> Option<String> {
    NEWS.store(false, Ordering::Release);
    let mut batches: Vec<String> = Vec::new();
    if let Some(b) = BUILTINS.get() {
        let list: Vec<(String, &'static dyn BuiltinPlugin)> = b.lock().unwrap_or_else(|e| e.into_inner()).clone();
        for (name, plugin) in list {
            if let Some(news) = plugin.poll() {
                batches.push(format!("[{},{}]", json::quote(&name), news));
            }
        }
    }
    let Some(reg) = PLUGINS.get() else { return if batches.is_empty() { None } else { Some(format!("[{}]", batches.join(","))) } };
    let list = reg.lock().unwrap_or_else(|e| e.into_inner());
    for plugin in list.iter() {
        let Some(poll) = plugin.poll else { continue };
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        // SAFETY: `poll` writes a plugin-allocated buffer freed with `plugin.free`.
        let status = unsafe { poll(&mut out_ptr, &mut out_len) };
        if !out_ptr.is_null() && out_len > 0 {
            let s = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(out_ptr, out_len)).into_owned() };
            unsafe { (plugin.free)(out_ptr, out_len) };
            if status >= 0 && !s.is_empty() {
                batches.push(format!("[{},{}]", json::quote(&plugin.name), s));
            }
        } else if !out_ptr.is_null() {
            unsafe { (plugin.free)(out_ptr, out_len) };
        }
    }
    if batches.is_empty() { None } else { Some(format!("[{}]", batches.join(","))) }
}

#[cfg(windows)]
mod os {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }

    pub fn open(path: &std::path::Path) -> Result<*mut c_void, String> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: NUL-terminated UTF-16 path.
        let module = unsafe { LoadLibraryW(wide.as_ptr()) };
        if module.is_null() { Err(format!("cannot load {}", path.display())) } else { Ok(module) }
    }

    pub fn symbol(module: *mut c_void, name: &[u8]) -> Option<*mut c_void> {
        // SAFETY: valid module handle and NUL-terminated symbol name.
        let p = unsafe { GetProcAddress(module, name.as_ptr()) };
        (!p.is_null()).then_some(p)
    }
}

#[cfg(unix)]
mod os {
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
        // SAFETY: NUL-terminated path; plugin remains loaded for process lifetime.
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
        // SAFETY: valid library handle and NUL-terminated symbol name.
        let p = unsafe { dlsym(handle, name.as_ptr() as *const c_char) };
        (!p.is_null()).then_some(p)
    }
}

#[cfg(not(any(windows, unix)))]
mod os {
    pub fn open(path: &std::path::Path) -> Result<*mut std::ffi::c_void, String> {
        Err(format!("cannot load {} on this platform", path.display()))
    }
    pub fn symbol(_: *mut std::ffi::c_void, _: &[u8]) -> Option<*mut std::ffi::c_void> {
        None
    }
}
