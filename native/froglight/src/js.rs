//! The JS bridge (`lilyframe_jsbridge.dll`, ABI `lfjs_*`), loaded at run time like Engine.dll when a page has scripts:
//! an optional module, `frog add lilyframe_jsbridge`, as for the C# host (a project's package, `choose`). No .NET, no crate.

use std::ffi::{c_char, c_void};
use std::sync::OnceLock;

use lilyframe_host::scripts::JsWorld;

type HostFn = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char, usize, *const c_char, usize) -> i32;

struct Api {
    abi_version: unsafe extern "C" fn() -> u32,
    new: unsafe extern "C" fn(Option<HostFn>, *mut c_void, usize, usize, u32) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    set_budget: unsafe extern "C" fn(*mut c_void, u32),
    call: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, usize) -> i32,
    run_jobs: unsafe extern "C" fn(*mut c_void) -> i32,
    text: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    error: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    result: unsafe extern "C" fn(*mut c_void, *const c_char, usize),
    load_bytecode: unsafe extern "C" fn(*mut c_void, *const u8, usize) -> i32,
    /// `lfjs_load_bytecode_file`, in bridges since the lazy function bodies (optional).
    load_bytecode_file: Option<unsafe extern "C" fn(*mut c_void, *const c_char) -> i32>,
    /// `lfjs_set_capabilities`, in bridges since the capabilities (optional: an older bridge grants nothing anyway).
    set_capabilities: Option<unsafe extern "C" fn(*mut c_void, *const c_char, usize) -> i32>,
    /// `lfjs_calling_realm`, in bridges since the realms of their own (optional: an older bridge runs its workers in the
    /// page's realm).
    calling_realm: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    /// `lfjs_set_wake`, in bridges since workers on threads of their own (optional: an older bridge pumps its workers
    /// with the page, which needs no wake).
    set_wake: Option<WakeSetter>,
}

type WakeFn = unsafe extern "C" fn(*mut c_void);
type WakeSetter = unsafe extern "C" fn(*mut c_void, Option<WakeFn>, *mut c_void);

/// The application's storage (IndexedDB) as one more capability line, the host's own: its data folder, which the
/// bridge makes from `app` (the folder of the project the user named and approved, as a file URL: a line's words have
/// no spaces; never the site's, nor anything its manifest says), kept in memory for a capture (a test leaves the user's
/// data alone; the memory is the application's, not shared with another); without `app`, the world's own memory. The
/// last line for a capability wins: this one, put last, over anything granted before it.
pub fn storage_line(app: Option<&str>, memory_only: bool) -> String {
    let Some(app) = app else { return "\ncapability storage\n".to_string() };
    let full = std::fs::canonicalize(app).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| app.to_string());
    let path = full.strip_prefix(r"\\?\").unwrap_or(&full).replace('\\', "/");
    let mut url = String::from(if path.starts_with('/') { "file://" } else { "file:///" });
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/:-._~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    if memory_only { format!("\ncapability storage memory=true app={url}\n") } else { format!("\ncapability storage app={url}\n") }
}

static API: OnceLock<Option<Api>> = OnceLock::new();

/// The engine's wake of its event wait from any thread (`window_post_empty_event`), for the loop outside Windows.
static POST_EMPTY_EVENT: OnceLock<unsafe extern "C" fn()> = OnceLock::new();

/// Given by main once the engine is loaded.
pub fn set_post_empty_event(f: Option<unsafe extern "C" fn()>) {
    if let Some(f) = f {
        let _ = POST_EMPTY_EVENT.set(f);
    }
}

/// The loop's thread (Windows: a message posted to it ends its wait, as a shell's output does: pty.rs).
#[cfg(windows)]
static LOOP_THREAD: OnceLock<u32> = OnceLock::new();

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn PostThreadMessageW(thread: u32, message: u32, w: usize, l: isize) -> i32;
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

/// Called by the bridge on a worker's thread: news for the page (a message, a request of the host). The page pumps at
/// the loop's next turn, which this wakes; nothing here touches the world.
unsafe extern "C" fn wake_loop(_: *mut c_void) {
    lilyframe_host::scripts::note_worker_news();
    #[cfg(windows)]
    if let Some(&thread) = LOOP_THREAD.get() {
        // SAFETY: an empty message to a thread id; harmless when the thread is gone.
        unsafe { PostThreadMessageW(thread, 0, 0, 0) };
        return;
    }
    if let Some(f) = POST_EMPTY_EVENT.get() {
        // SAFETY: the engine's wake, callable from any thread.
        unsafe { f() };
    }
}

/// What the page's world is granted beyond the DOM (the bridge's capabilities: JSON or manifest lines), set once by
/// main. An iframe's world is declared nothing (`JsBridge::with_capabilities("")`).
static CAPABILITIES: OnceLock<String> = OnceLock::new();

/// The capabilities the page's world is created with (main: --grant, the approved manifest, --net).
pub fn set_capabilities(text: String) {
    let _ = CAPABILITIES.set(text);
}

const LFJS_DOM: u32 = 1;

/// Where the bridge comes from when a project says (`choose`): its package's library, or none.
enum Source {
    File(std::path::PathBuf),
    Off,
}

static SOURCE: OnceLock<Source> = OnceLock::new();

/// The window's clipboard for the scripts (navigator.clipboard: writeText, readText, write, read), the engine's GLFW
/// clipboard of the window, given once the window exists.
static CLIPBOARD: OnceLock<(unsafe extern "C" fn(i32) -> *const c_char, unsafe extern "C" fn(i32, *const c_char), i32)> = OnceLock::new();

/// Gives the scripts the window's clipboard.
pub fn set_clipboard(get: unsafe extern "C" fn(i32) -> *const c_char, set: unsafe extern "C" fn(i32, *const c_char), window: i32) {
    let _ = CLIPBOARD.set((get, set, window));
}

/// The scripts' clipboard operations: `clipboard.write` (its text) answers nothing, `clipboard.read` the text. Each
/// only when lilyframe-host says the world being called may (`clipboard_permitted`: the user's own paste or copy, or
/// the `clipboard-read` / `clipboard-write` capability during the user's gesture), whatever the page's scripts made of
/// the bridge's own check (E2, audit 2026-11-25).
fn clipboard_op(op: &str, arg: &str) -> Option<Option<String>> {
    let &(get, set, window) = CLIPBOARD.get()?;
    if (op == "clipboard.read" || op == "clipboard.write") && !lilyframe_host::scripts::clipboard_permitted(op) {
        return Some(None);
    }
    match op {
        "clipboard.write" => {
            let text = std::ffi::CString::new(arg.replace('\0', "")).ok()?;
            // SAFETY: the engine's GLFW clipboard of a live window; the string lives through the call.
            unsafe { set(window, text.as_ptr()) };
            Some(None)
        }
        "clipboard.read" => {
            // SAFETY: as above.
            let p = unsafe { get(window) };
            // SAFETY: GLFW owns the string until the next clipboard call; it is copied at once.
            Some(Some(if p.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().into_owned() }))
        }
        _ => None,
    }
}

/// The project's word on the bridge, before the first world (`lilyframe_host::project::load_project`): listed and
/// installed, the package's library (the application's own copy when the package has none for this platform); not
/// listed, none; no project, looked for as before. True unless the project leaves the bridge out.
pub fn choose(modules: &lilyframe_host::project::ProjectModules) -> bool {
    let Some(root) = &modules.project else {
        return true;
    };
    let names: Vec<&str> = modules.installed.iter().map(|m| m.package.as_str()).collect();
    eprintln!("froglight: modules of {}: {}", root.display(), if names.is_empty() { "none".to_string() } else { names.join(", ") });
    for warning in &modules.warnings {
        eprintln!("froglight: {warning}");
    }
    match modules.get(lilyframe_host::project::JSBRIDGE) {
        Some(module) => {
            if let Some(file) = module.library("lilyframe_jsbridge") {
                let _ = SOURCE.set(Source::File(file));
            }
            true
        }
        None => {
            let _ = SOURCE.set(Source::Off);
            false
        }
    }
}

fn find() -> Option<std::path::PathBuf> {
    match SOURCE.get() {
        Some(Source::File(file)) => Some(file.clone()),
        Some(Source::Off) => None,
        None => search(),
    }
}

/// Where the bridge is without a project: `FROG_JSBRIDGE`, beside the executable, the bridge's own build, the C# module's runtimes.
fn search() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Ok(p) = std::env::var("FROG_JSBRIDGE")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p));
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("lilyframe_jsbridge.dll"));
        // macOS and Linux: beside it too, then the bridge's own build in the same repository (native/froglight/target/
        // release -> native/lilyframe-jsbridge/target/release).
        for name in ["liblilyframe_jsbridge.dylib", "liblilyframe_jsbridge.so"] {
            candidates.push(dir.join(name));
            candidates.push(dir.join("../../../lilyframe-jsbridge/target/release").join(name));
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let home = PathBuf::from(home);
        candidates.push(
            home.join(r"RiderProjects\lf-wt\lily-jsbridge\native\lilyframe-jsbridge\target\release\lilyframe_jsbridge.dll"),
        );
        candidates.push(
            home.join(r"RiderProjects\lf-wt\lily-iframe\LilyFrame.JsBridge\runtimes\win-x64\native\lilyframe_jsbridge.dll"),
        );
    }
    candidates.into_iter().find(|p| p.exists())
}

fn load() -> Option<Api> {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LoadLibraryW(name: *const u16) -> *mut c_void;
            fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        }
        let path = find()?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let module = LoadLibraryW(wide.as_ptr());
        if module.is_null() {
            return None;
        }
        let sym = |name: &[u8]| {
            let p = GetProcAddress(module, name.as_ptr());
            (!p.is_null()).then_some(p)
        };
        macro_rules! f {
            ($name:literal) => {
                std::mem::transmute(sym(concat!($name, "\0").as_bytes())?)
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
            load_bytecode: f!("lfjs_load_bytecode"),
            // optional: the bridges before the lazy function bodies do not have it
            load_bytecode_file: sym(b"lfjs_load_bytecode_file\0")
                .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char) -> i32>(p)),
            set_capabilities: sym(b"lfjs_set_capabilities\0")
                .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char, usize) -> i32>(p)),
            calling_realm: sym(b"lfjs_calling_realm\0").map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(p)),
            set_wake: sym(b"lfjs_set_wake\0").map(|p| std::mem::transmute::<*mut c_void, WakeSetter>(p)),
        };
        eprintln!("scripts: the JS bridge from {}", path.display());
        if api.calling_realm.is_none() {
            eprintln!("scripts: this JS bridge does not say which realm asks (no lfjs_calling_realm): the page is served none of what it was granted");
        }
        (((api.abi_version)()) == 1).then_some(api)
    }
    // macOS and Linux: dlopen, as the engine's library (engine.rs), kept for the process.
    #[cfg(unix)]
    unsafe {
        let path = find()?;
        let library = match crate::engine::os::Library::open(&path) {
            Ok(library) => library,
            Err(why) => {
                eprintln!("scripts: {why}");
                return None;
            }
        };
        let sym = |name: &[u8]| library.symbol(name);
        macro_rules! f {
            ($name:literal) => {
                std::mem::transmute(sym(concat!($name, "\0").as_bytes())?)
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
            load_bytecode: f!("lfjs_load_bytecode"),
            load_bytecode_file: sym(b"lfjs_load_bytecode_file\0")
                .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char) -> i32>(p)),
            set_capabilities: sym(b"lfjs_set_capabilities\0")
                .map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char, usize) -> i32>(p)),
            calling_realm: sym(b"lfjs_calling_realm\0").map(|p| std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void) -> i32>(p)),
            set_wake: sym(b"lfjs_set_wake\0").map(|p| std::mem::transmute::<*mut c_void, WakeSetter>(p)),
        };
        eprintln!("scripts: the JS bridge from {}", path.display());
        if api.calling_realm.is_none() {
            eprintln!("scripts: this JS bridge does not say which realm asks (no lfjs_calling_realm): the page is served none of what it was granted");
        }
        (((api.abi_version)()) == 1).then_some(api)
    }
    #[cfg(not(any(windows, unix)))]
    None
}

fn api() -> Option<&'static Api> {
    API.get_or_init(load).as_ref()
}

unsafe extern "C" fn host(
    _: *mut c_void,
    js: *mut c_void,
    op: *const c_char,
    op_len: usize,
    arg: *const c_char,
    arg_len: usize,
) -> i32 {
    // SAFETY: the bridge passes valid (pointer, length) pairs for the call.
    let text = |p: *const c_char, n: usize| unsafe {
        String::from_utf8_lossy(std::slice::from_raw_parts(p.cast::<u8>(), n)).into_owned()
    };
    let (op, arg) = (text(op, op_len), if arg.is_null() { String::new() } else { text(arg, arg_len) });
    // The realm that asks (the page's, an iframe's, a worker's): what the page was granted is served to the page only.
    // A bridge that cannot say (an older one, FROG_JSBRIDGE's) is served no grant at all (the counter-check 2 of
    // 2026-11-25): its workers may run in the page's realm.
    // SAFETY: a live world, inside its host call.
    let realm = api().and_then(|a| a.calling_realm).map_or(lilyframe_host::scripts::REALM_UNKNOWN, |f| unsafe { f(js) });
    let answer = lilyframe_host::scripts::with_calling_realm(realm, || match clipboard_op(&op, &arg) {
        Some(answer) => answer,
        None => std::panic::catch_unwind(|| lilyframe_host::scripts::host_op(&op, &arg)).ok().flatten(),
    });
    // The envelopes the answer's markers name, given by file before the bridge reads the answer.
    if let Some(load_file) = api().and_then(|a| a.load_bytecode_file) {
        for path in lilyframe_host::scripts::take_bytecode_files() {
            if let Ok(c) = std::ffi::CString::new(path) {
                // SAFETY: a live world, a NUL-terminated path.
                unsafe { load_file(js, c.as_ptr()) };
            }
        }
    }
    if let (Some(answer), Some(api)) = (answer, api()) {
        // SAFETY: as above; the bridge copies the result.
        unsafe { (api.result)(js, answer.as_ptr().cast(), answer.len()) };
    }
    0
}

/// One isolated world with the emulated DOM.
pub struct JsBridge {
    /// Null once the world was freed for passing its memory limit.
    js: *mut c_void,
}

/// What a bridge's world says when it passed its memory limit: it is finished, and freed at once (its memory back).
const OUT_OF_MEMORY: &str = "out of memory";
const LFJS_INTERRUPTED: i32 = 2;

impl JsBridge {
    /// The page's world, when the bridge can be found and loaded: declared what main granted it (`set_capabilities`).
    pub fn new() -> Option<JsBridge> {
        Self::with_capabilities(CAPABILITIES.get().map_or("", String::as_str))
    }

    /// A world declared these capabilities (an iframe's: none).
    pub fn with_capabilities(text: &str) -> Option<JsBridge> {
        let api = api()?;
        // SAFETY: the callback lives for the program; 64 MB of script memory at most.
        let js = unsafe { (api.new)(Some(host), std::ptr::null_mut(), 64 << 20, 0, LFJS_DOM) };
        if js.is_null() {
            return None;
        }
        // Declared before the page loads (the bridge seals them once the page reads them).
        if let Some(set) = api.set_capabilities
            && !text.trim().is_empty()
            // SAFETY: a live world; the text lives through the call.
            && unsafe { set(js, text.as_ptr().cast(), text.len()) } != 0
        {
            eprintln!("scripts: the JS bridge refused the capabilities (the project's capability lines, --net)");
        }
        unsafe { (api.set_budget)(js, 5000) };
        // Its workers, on threads of their own, wake the loop with their news (this is the loop's thread).
        if let Some(set_wake) = api.set_wake {
            #[cfg(windows)]
            // SAFETY: a plain call.
            let _ = LOOP_THREAD.set(unsafe { GetCurrentThreadId() });
            // SAFETY: a live world; the wake is a function of this program, callable from any thread.
            unsafe { set_wake(js, Some(wake_loop), std::ptr::null_mut()) };
        }
        Some(JsBridge { js })
    }

    pub fn set_budget(&mut self, ms: u32) {
        if self.js.is_null() {
            return;
        }
        if let Some(api) = api() {
            unsafe { (api.set_budget)(self.js, ms) };
        }
    }

    fn string(&self, f: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char) -> String {
        let mut n = 0usize;
        // SAFETY: the bridge's buffer is valid until the next call.
        let p = unsafe { f(self.js, &mut n) };
        if p.is_null() {
            String::new()
        } else {
            unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(p.cast::<u8>(), n)).into_owned() }
        }
    }
}

impl JsBridge {
    /// After an entry: a world that passed its memory limit runs nothing more, so it is freed now rather than when the
    /// page goes (its scripts stop; the page stays as it is).
    fn finished(&mut self, status: i32, error: &str) {
        if status == LFJS_INTERRUPTED && error.starts_with(OUT_OF_MEMORY) && !self.js.is_null() {
            eprintln!("froglight: the page's scripts were stopped and their world freed: {error}");
            if let Some(api) = api() {
                // SAFETY: a live world, not used again.
                unsafe { (api.free)(self.js) };
            }
            self.js = std::ptr::null_mut();
        }
    }

    fn gone() -> String {
        format!("{OUT_OF_MEMORY}: the page's scripts were stopped (their world passed its memory limit)")
    }
}

impl Drop for JsBridge {
    fn drop(&mut self) {
        if self.js.is_null() {
            return;
        }
        if let Some(api) = api() {
            unsafe { (api.free)(self.js) };
        }
    }
}

impl JsWorld for JsBridge {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        let api = api().ok_or("no JS bridge")?;
        if self.js.is_null() {
            return Err(Self::gone());
        }
        let name = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
        // NUL-terminated: QuickJS reads one byte past what it is given.
        let mut buffer = Vec::with_capacity(arg.len() + 1);
        buffer.extend_from_slice(arg.as_bytes());
        buffer.push(0);
        // SAFETY: both strings live through the call.
        let status = unsafe { (api.call)(self.js, name.as_ptr(), buffer.as_ptr().cast(), arg.len()) };
        if status == 0 {
            return Ok(self.string(api.text));
        }
        let error = self.string(api.error);
        self.finished(status, &error);
        Err(error)
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        let api = api().ok_or("no JS bridge")?;
        if self.js.is_null() {
            return Err(Self::gone());
        }
        // SAFETY: a live world.
        let status = unsafe { (api.run_jobs)(self.js) };
        if status == LFJS_INTERRUPTED {
            let error = self.string(api.error);
            self.finished(status, &error);
            return if self.js.is_null() { Err(error) } else { Ok(()) };
        }
        if status < 0 { Err(self.string(api.error)) } else { Ok(()) }
    }

    fn load_bytecode(&mut self, envelope: &[u8]) -> bool {
        let Some(api) = api() else { return false };
        if self.js.is_null() {
            return false;
        }
        // SAFETY: the envelope lives through the call; it came from our own bundle, checked.
        unsafe { (api.load_bytecode)(self.js, envelope.as_ptr(), envelope.len()) == 0 }
    }

    fn loads_bytecode_files(&self) -> bool {
        api().is_some_and(|a| a.load_bytecode_file.is_some())
    }
}

/// A GLFW key as the DOM names it (KeyboardEvent.key), for the keys a page listens to.
/// A printable key on the user's keyboard layout: its virtual key (KeyboardEvent.keyCode, as browsers give it on
/// Windows) and the character it types without Shift (KeyboardEvent.key for Ctrl+A on an AZERTY keyboard is "a",
/// though GLFW names the key by its US place, Q). GLFW's keys are places: their scan codes (set 1) on the layout.
pub fn layout_key(key: i32) -> Option<(u32, Option<char>)> {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MapVirtualKeyW(code: u32, map: u32) -> u32;
        }
        const LETTERS: [u32; 26] = [
            0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F,
            0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C,
        ];
        let scan = match key {
            k @ 65..=90 => LETTERS[(k - 65) as usize],
            48 => 0x0B,
            k @ 49..=57 => (k - 49 + 2) as u32,
            39 => 0x28,
            44 => 0x33,
            45 => 0x0C,
            46 => 0x34,
            47 => 0x35,
            59 => 0x27,
            61 => 0x0D,
            91 => 0x1A,
            92 => 0x2B,
            93 => 0x1B,
            96 => 0x29,
            161 | 162 => 0x56,
            _ => return None,
        };
        // SAFETY: plain lookups in the current keyboard layout.
        let vk = unsafe { MapVirtualKeyW(scan, 1) };
        if vk == 0 {
            return None;
        }
        let ch = unsafe { MapVirtualKeyW(vk, 2) };
        // (A dead key has its top bit set: it types nothing by itself.)
        let typed = (ch & 0x8000_0000 == 0).then(|| char::from_u32(ch & 0xFFFF)).flatten().filter(|c| !c.is_control());
        Some((vk, typed))
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        None
    }
}
