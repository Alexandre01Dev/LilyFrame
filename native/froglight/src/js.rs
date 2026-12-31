//! The JS bridge (`lilyframe_jsbridge.dll`, ABI `lfjs_*`), loaded at run time like Engine.dll when a page has scripts:
//! an optional module, `frog add lilyframe.jsbridge` (a project's package, `choose`). No .NET, no
//! crate. The loader and the worlds are lilyframe-host's (`jsbridge`, the same the C ABI's live pages use); FrogLight
//! decides where the library comes from, what the page's world is granted and gives the window's clipboard.

use std::ffi::{c_char, c_void};
use std::sync::{OnceLock, RwLock};

use lilyframe_host::jsbridge::{Api, World};
use lilyframe_host::scripts::JsWorld;

static API: OnceLock<Option<&'static Api>> = OnceLock::new();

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

/// The engine's wake of its event wait from any thread (`window_post_empty_event`), for the loop outside Windows; none any
/// more once the program ends (`no_more_wakes`).
static POST_EMPTY_EVENT: RwLock<Option<unsafe extern "C" fn()>> = RwLock::new(None);

/// Wakes the engine's event wait, from any thread. (The lock is held through the call: the program's end waits for it.)
fn post_empty_event() {
    if let Some(f) = *POST_EMPTY_EVENT.read().unwrap_or_else(|e| e.into_inner()) {
        // SAFETY: the engine's wake, callable from any thread while the program has not ended.
        unsafe { f() };
    }
}

/// The program is ending: what the other threads hear from now on wakes nobody. `exit` destroys the engine's own statics
/// while they still run, and its wake then locks a mutex that is gone, which throws ("mutex lock failed: Invalid argument"):
/// a C++ exception no Rust frame can take. An answer of the main process that came in that instant made a crash, its report
/// with it, of a window that was closing as it should (froglight-2026-12-24-055754.ips).
#[cfg(unix)]
extern "C" fn no_more_wakes() {
    *POST_EMPTY_EVENT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Given by main, on the loop's thread, once the engine is loaded. The host's news from other threads (a plugin's, the
/// Electron main process's answers to a page, a program's output, a shell's outside Windows) wakes the loop through
/// `wake`: on Windows they waited for the loop's next turn, up to 5 s at rest, for a Froglet page (no JS world to note
/// the loop's thread).
pub fn set_post_empty_event(f: Option<unsafe extern "C" fn()>) {
    if f.is_some() {
        *POST_EMPTY_EVENT.write().unwrap_or_else(|e| e.into_inner()) = f;
        // (Whatever ends the program, a return of main or an `exit` anywhere: what was registered last runs first, so before
        // the end of the engine's statics, which its loading registered. On Windows the loop is woken without the engine.)
        #[cfg(unix)]
        {
            static ENDS: std::sync::Once = std::sync::Once::new();
            // SAFETY: a function of this program's, which takes nothing.
            ENDS.call_once(|| {
                let _ = unsafe { libc::atexit(no_more_wakes) };
            });
        }
    }
    #[cfg(windows)]
    // SAFETY: a plain call.
    let _ = LOOP_THREAD.set(unsafe { GetCurrentThreadId() });
    lilyframe_host::pty::set_wake(wake);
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

/// Wakes the loop's wait from any thread (the detached inspector window's link heard something, the host's news).
pub fn wake() {
    #[cfg(windows)]
    if let Some(&thread) = LOOP_THREAD.get() {
        // SAFETY: an empty message to a thread id; harmless when the thread is gone.
        unsafe { PostThreadMessageW(thread, 0, 0, 0) };
        return;
    }
    #[cfg(target_os = "macos")]
    if crate::page_wait::wake() {
        return;
    }
    post_empty_event();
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
    #[cfg(target_os = "macos")]
    if crate::page_wait::wake() {
        return;
    }
    post_empty_event();
}

/// What the page's world is granted beyond the DOM (the bridge's capabilities: JSON or manifest lines), set once by
/// main. An iframe's world is declared nothing (`JsBridge::with_capabilities("")`).
static CAPABILITIES: OnceLock<String> = OnceLock::new();

/// The capabilities the page's world is created with (main: --grant, the approved manifest, --net).
/// Once for the process: whether `text` is what the page's world is, or was, declared.
pub fn set_capabilities(text: String) -> bool {
    CAPABILITIES.set(text.clone()).is_ok() || CAPABILITIES.get() == Some(&text)
}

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

/// The scripts' clipboard operations: `clipboard.write` (its text) answers nothing, `clipboard.read` the text. Asked by
/// lilyframe-host's bridge only when the world being called may (`scripts::clipboard_permitted`: the user's own paste
/// or copy, or the `clipboard-read` / `clipboard-write` capability during the user's gesture), whatever the page's
/// scripts made of the bridge's own check (E2, audit 2026-11-25).
fn clipboard_op(op: &str, arg: &str) -> Option<Option<String>> {
    let &(get, set, window) = CLIPBOARD.get()?;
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
/// installed (`lilyframe.jsbridge`, or `lilyframe.jsbridge_v8`, `_jsc`, `_hermes`: the same library name), the package's library (the
/// application's own copy when the package has none for this platform); not listed, none; no project, looked for as
/// before. True unless the project leaves the bridge out. (A project listing both is refused before: `run`.)
pub fn choose(modules: &lilyframe_host::project::ProjectModules) -> bool {
    let Some(root) = &modules.project else {
        return true;
    };
    let names: Vec<&str> = modules.installed.iter().map(|m| m.package.as_str()).collect();
    eprintln!("froglight: modules of {}: {}", root.display(), if names.is_empty() { "none".to_string() } else { names.join(", ") });
    for warning in &modules.warnings {
        eprintln!("froglight: {warning}");
    }
    match modules.bridge() {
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

/// The bridge this program loads, or would.
#[cfg_attr(not(feature = "web-views"), allow(dead_code))]
pub fn file() -> Option<std::path::PathBuf> {
    find()
}

fn find() -> Option<std::path::PathBuf> {
    match SOURCE.get() {
        Some(Source::File(file)) => Some(file.clone()),
        Some(Source::Off) => None,
        None => search(),
    }
}

/// Where the bridge is without a project: `FROG_JSBRIDGE`, then beside the executable. A debug build also looks in the
/// developers' own builds (the bridge's in the same repository, the lf-wt worktrees), with a warning; a release build
/// does when it is told to (`engine::developers_too`): a forgotten old bridge there ran a page's scripts without their events (the Studio's driver, 11/12: no
/// click reached the page, so nothing changed on screen).
fn search() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Ok(p) = std::env::var("FROG_JSBRIDGE")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p));
    }
    let mut beside = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for name in ["lilyframe_jsbridge.dll", "liblilyframe_jsbridge.dylib", "liblilyframe_jsbridge.so"] {
            beside.push(dir.join(name));
        }
    }
    if let Some(found) = beside.into_iter().find(|p| p.exists()) {
        return Some(found);
    }
    if !crate::engine::developers_too() {
        return None;
    }
    let found = developer_builds().into_iter().find(|p| p.exists())?;
    eprintln!(
        "scripts: WARNING: no JS bridge in FROG_JSBRIDGE nor beside froglight: a developer's build is taken, {}, which may be older than froglight",
        found.display()
    );
    Some(found)
}

/// The developers' own builds of the bridge (debug builds only): the bridge's in the same repository (native/froglight/
/// target/debug -> native/lilyframe-jsbridge/target/release), then the lf-wt worktrees'.
fn developer_builds() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        for name in ["lilyframe_jsbridge.dll", "liblilyframe_jsbridge.dylib", "liblilyframe_jsbridge.so"] {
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
    candidates
}

/// Whether the bridge can be found and loaded (loading it if it is not yet).
pub fn available() -> bool {
    api().is_some()
}

pub(crate) fn api() -> Option<&'static Api> {
    *API.get_or_init(|| {
        let path = find()?;
        match lilyframe_host::jsbridge::load(&path) {
            Ok(api) => Some(api),
            Err(why) => {
                eprintln!("scripts: {why}");
                None
            }
        }
    })
}

/// The page's world: one isolated world with the emulated DOM (lilyframe-host's), the window's clipboard given to it;
/// or the page's logic in Froglet (lilyframe-host's `froglet`), a native library the page was granted to run.
pub struct JsBridge(Inner);

enum Inner {
    Js(World),
    Froglet(lilyframe_host::froglet::FrogletWorld),
}

impl JsBridge {
    /// The page's world, when the bridge can be found and loaded: declared what main granted it (`set_capabilities`).
    pub fn new() -> Option<JsBridge> {
        Self::with_capabilities(CAPABILITIES.get().map_or("", String::as_str))
    }

    /// A world declared these capabilities (an iframe's: none).
    pub fn with_capabilities(text: &str) -> Option<JsBridge> {
        Self::in_port_hub(text, None)
    }

    /// `with_capabilities`, the world sharing the ports of the world whose hub is `hub` (`port_hub`: an iframe's page's
    /// world in its page's): MessagePorts pass between them in their messages.
    pub fn in_port_hub(text: &str, hub: Option<u64>) -> Option<JsBridge> {
        let world = World::open_in(api()?, text, Some(clipboard_op), hub)?;
        // Its workers, on threads of their own, wake the loop with their news (this is the loop's thread).
        #[cfg(windows)]
        // SAFETY: a plain call.
        let _ = LOOP_THREAD.set(unsafe { GetCurrentThreadId() });
        world.set_wake(wake_loop);
        Some(JsBridge(Inner::Js(world)))
    }

    /// The page's Froglet logic as its world (no JS bridge: the page has no JavaScript).
    pub fn froglet(world: lilyframe_host::froglet::FrogletWorld) -> JsBridge {
        JsBridge(Inner::Froglet(world))
    }

    /// Whether the page's Froglet logic runs from its bytecode on FletVm (--fletvm): a new build of it is a new world.
    pub fn froglet_on_fletvm(&self) -> bool {
        match &self.0 {
            Inner::Froglet(f) => f.on_fletvm(),
            Inner::Js(_) => false,
        }
    }

    /// Whether the page's Froglet logic may read the machine (std.system): false for a JavaScript page.
    pub fn system_granted(&self) -> bool {
        match &self.0 {
            Inner::Froglet(f) => f.system_granted(),
            Inner::Js(_) => false,
        }
    }

    /// Whether the page's Froglet logic may run frog (std.project): false for a JavaScript page.
    pub fn project_granted(&self) -> bool {
        match &self.0 {
            Inner::Froglet(f) => f.project_granted(),
            Inner::Js(_) => false,
        }
    }

    /// Whether the page asked std.project to close its window.
    pub fn project_close_requested(&self) -> bool {
        match &self.0 {
            Inner::Froglet(f) => f.project_close_requested(),
            Inner::Js(_) => false,
        }
    }

    /// What the calls into the page's Froglet logic cost, for a Froglet page.
    pub fn froglet_stats(&self) -> Option<lilyframe_host::froglet::Stats> {
        match &self.0 {
            Inner::Froglet(f) => Some(f.stats()),
            Inner::Js(_) => None,
        }
    }

    pub fn set_budget(&mut self, ms: u32) {
        if let Inner::Js(w) = &mut self.0 {
            w.set_budget(ms);
        }
    }

    pub fn trim(&mut self) {
        if let Inner::Js(w) = &mut self.0 {
            w.trim();
        }
    }

    pub fn trim_step(&mut self, milliseconds: u32) -> Option<std::time::Duration> {
        if let Inner::Js(w) = &mut self.0 { w.trim_step(milliseconds) } else { None }
    }

    pub fn trim_if_worth(&mut self) {
        if let Inner::Js(w) = &mut self.0 {
            w.trim_if_worth();
        }
    }

    pub fn collect_soon(&mut self) -> Option<bool> {
        if let Inner::Js(w) = &mut self.0 { w.collect_soon() } else { None }
    }

    /// The bridge's heaps (`lfjs_heap_stats`): the page's world and its workers', as JSON. None from an older bridge
    /// (and for a Froglet page).
    pub fn heap_stats(&mut self) -> Option<String> {
        match &mut self.0 {
            Inner::Js(w) => w.heap_stats(),
            Inner::Froglet(_) => None,
        }
    }

    /// The bytes the bridge's heaps use (`lfjs_heap_used`: no walk of the heap). None from an older bridge (and for a
    /// Froglet page).
    pub fn heap_used(&mut self) -> Option<u64> {
        match &mut self.0 {
            Inner::Js(w) => w.heap_used(),
            Inner::Froglet(_) => None,
        }
    }

    /// The id of the world's ports' hub, for its iframes' pages' worlds (`in_port_hub`).
    pub fn port_hub(&self) -> Option<u64> {
        match &self.0 {
            Inner::Js(w) => w.port_hub(),
            Inner::Froglet(_) => None,
        }
    }

    fn world(&mut self) -> &mut dyn JsWorld {
        match &mut self.0 {
            Inner::Js(w) => w,
            Inner::Froglet(f) => f,
        }
    }

    fn world_ref(&self) -> &dyn JsWorld {
        match &self.0 {
            Inner::Js(w) => w,
            Inner::Froglet(f) => f,
        }
    }
}

impl JsWorld for JsBridge {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        self.world().call(name, arg)
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        self.world().run_jobs()
    }

    fn load_bytecode(&mut self, envelope: &[u8]) -> bool {
        self.world().load_bytecode(envelope)
    }

    fn loads_bytecode_files(&self) -> bool {
        self.world_ref().loads_bytecode_files()
    }

    fn set_budget(&mut self, ms: u32) {
        self.world().set_budget(ms);
    }

    fn trim(&mut self) {
        self.world().trim();
    }

    fn trim_step(&mut self, milliseconds: u32) -> Option<std::time::Duration> {
        JsBridge::trim_step(self, milliseconds)
    }

    fn eval(&mut self, code: &str, filename: &str) -> Result<(), String> {
        self.world().eval(code, filename)
    }

    fn pending(&self) -> bool {
        self.world_ref().pending()
    }

    fn asker(&self) -> Option<lilyframe_host::held::Asker> {
        self.world_ref().asker()
    }

    /// The pages of its iframes in this same world, each waking the loop as this one does (`in_port_hub`).
    fn pages(&self) -> Option<lilyframe_host::family::Pages> {
        let pages = self.world_ref().pages()?;
        let Inner::Js(_) = &self.0 else { return Some(pages) };
        Some(std::rc::Rc::new(move |realm| {
            let page = pages(realm)?;
            page.set_wake(wake_loop);
            Some(page)
        }))
    }

    fn page_number(&self) -> Option<i32> {
        self.world_ref().page_number()
    }

    fn answers(&mut self, page: &std::rc::Rc<lilyframe_host::family::Answers>) {
        self.world().answers(page);
    }

    fn runs_host_scripts(&self) -> bool {
        self.world_ref().runs_host_scripts()
    }

    /// The Froglet world's records as they are: without this the host fell back to `__lily_mutations`, and a page
    /// building 60,000 rows again at each hover wrote 3.7 MB of JSON there for the host to parse back.
    fn take_records(&mut self) -> Option<Vec<lilyframe_host::record::Record>> {
        self.world().take_records()
    }

    fn take_scroll_axes(&mut self) -> Vec<(i32, bool, f64)> {
        self.world().take_scroll_axes()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
    use std::time::Duration;

    const ENDING: &str = "FROGLIGHT_TEST_A_PROGRAM_THAT_ENDS";

    /// The test runs itself again as a program that ends while another of its threads hears news without end: the engine is one
    /// whose own end is registered as it is loaded, as a C++ library's statics are, and that ends the program with a code of its
    /// own when it is woken after it, where the real one throws.
    #[test]
    fn news_that_comes_as_the_program_ends_does_not_wake_the_engine() {
        static GONE: AtomicBool = AtomicBool::new(false);
        static WOKEN: AtomicU32 = AtomicU32::new(0);
        extern "C" fn engine_ends() {
            GONE.store(true, SeqCst);
            std::thread::sleep(Duration::from_millis(50));
        }
        unsafe extern "C" fn engine_wake() {
            if GONE.load(SeqCst) {
                // SAFETY: ends the program at once.
                unsafe { libc::_exit(77) };
            }
            WOKEN.fetch_add(1, SeqCst);
        }
        if std::env::var_os(ENDING).is_some() {
            // SAFETY: a function of this program's, which takes nothing.
            assert_eq!(unsafe { libc::atexit(engine_ends) }, 0);
            super::set_post_empty_event(Some(engine_wake));
            std::thread::spawn(|| loop { super::wake() });
            while WOKEN.load(SeqCst) < 100 {
                std::thread::yield_now();
            }
            std::process::exit(0);
        }
        let itself = "js::tests::news_that_comes_as_the_program_ends_does_not_wake_the_engine";
        let program = std::env::current_exe().unwrap();
        let ended = std::process::Command::new(program).args(["--exact", itself, "--nocapture"]).env(ENDING, "1").output().unwrap();
        assert_eq!(ended.status.code(), Some(0), "77: the engine was woken after its end\n{}", String::from_utf8_lossy(&ended.stderr));
    }
}
