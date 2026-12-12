//! Slice 3a: a browser (include/capi/cef_browser_capi.h, cef_frame_capi.h, cef_client_capi.h and its handlers).
//!
//! `cef_browser_host_create_browser_sync` makes the browser's three structures, `cef_browser_t`, its
//! `cef_browser_host_t` and its main `cef_frame_t`, tells the client's life span handler (`on_after_created`), then
//! shows the page:
//! - **A local page** (`file://`): a FrogLight window runs it (`--site` its folder, `--page` its file), set inside the
//!   window the app gave (`parent_window`, `bounds`) as a child, as unbound-webview2 does. The load handler hears
//!   `on_loading_state_change`, `on_load_start`, and `on_load_end` once FrogLight's window is there.
//! - **A page of the web** (slice 4, src/web.rs): its document fetched (WinHTTP, the browser's cookies), kept in a
//!   spool folder that stands for its origin, and FrogLight started on it, linked to this library as unbound-webview2's
//!   are: the page's other files, its requests and its cookies come here; a link it follows loads again here.
//!   `on_load_end` has the web's status; a page that does not come, `on_load_error` with `ERR_CONNECTION_FAILED`.
//! - **Windowless** (`windowless_rendering_enabled`, OBS's browser source, slice 3b): FrogLight's hidden window hands
//!   its frames through a shared section (src/frames.rs), each in a shared D3D texture of FrogLight's when the app takes
//!   textures, painted with `on_accelerated_paint` (else `on_paint`'s pixels); the page's background is transparent.
//!
//! Closing (`close_browser`, `try_close_browser`, `cef_shutdown`): `do_close`, FrogLight ended, `on_before_close`, and
//! the browser lets go of what it held (the client, its structures).
//!
//! The structures' members come from the headers (src/vtables.rs, tools/vtables.py): those this slice does answer
//! nothing (0, null, 0.0) as CEF answers on a browser that cannot do it.

use crate::process::{self, trace};
use crate::objects::{data_of, object, slot, BASE};
use crate::refcount::{add_ref, release, CefBase};
use crate::strings::{self, CefStringUtf16, List};
use crate::vtables;
use crate::win32::{HWND, RECT};
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

const N_BROWSER: usize = vtables::BROWSER.len();
const N_HOST: usize = vtables::BROWSER_HOST.len();
const N_FRAME: usize = vtables::FRAME.len();

/// cef_errorcode_t's ERR_NOT_IMPLEMENTED.
pub const ERR_NOT_IMPLEMENTED: i32 = -11;
/// cef_errorcode_t's ERR_FAILED and ERR_CONNECTION_FAILED (a page of the web that did not come).
pub const ERR_FAILED: i32 = -2;
pub const ERR_CONNECTION_FAILED: i32 = -104;

unsafe fn inner_of<'a, const N: usize>(at: *mut c_void) -> &'a Arc<Inner> {
    unsafe { data_of::<N, Arc<Inner>>(at) }
}

// ---- where the page comes from ----

#[derive(Debug, PartialEq)]
pub enum Source {
    /// A page on disk: its folder and its file in it.
    Local { site: PathBuf, page: String },
    Web(String),
    Blank,
}

pub fn source_of(url: &str) -> Source {
    let url = url.trim();
    if url.is_empty() || url.eq_ignore_ascii_case("about:blank") {
        return Source::Blank;
    }
    let lower = url.to_ascii_lowercase();
    // OBS's local files (a browser source's "Local file"): http://absolute/<path>, which its scheme handler factory
    // serves (slice 4 calls the factories): a page on disk.
    let local = if lower.starts_with("file://") {
        Some(&url[7..])
    } else if lower.starts_with("http://absolute/") {
        Some(&url[16..])
    } else {
        None
    };
    if let Some(rest) = local {
        // file:///C:/a/b.html (or file://C:/...): the path, %-decoded, query and fragment dropped.
        let rest = rest.trim_start_matches('/');
        let rest = rest.split(['?', '#']).next().unwrap_or("");
        let path = PathBuf::from(percent_decode(rest).replace('/', "\\"));
        let page = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let site = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        return Source::Local { site, page };
    }
    Source::Web(url.to_owned())
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---- a browser ----

#[derive(Default)]
struct Shown {
    url: String,
    loading: bool,
    has_document: bool,
    closed: bool,
    child: Option<Child>,
    /// FrogLight's window, once set in the app's.
    frog: HWND,
    /// A windowless browser's FrogLight window: the size it was last given (`fit`), and the size of a frame that
    /// came at another, already answered (once for each such size).
    fitted: Option<(i32, i32)>,
    misfit: Option<(i32, i32)>,
    /// Which FrogLight this is: a later load starts another, and the earlier one's news are then dropped.
    generation: u32,
    /// The page's HTTP status (`on_load_end`'s): 200 for a local page, the web's answer for a page of the web.
    status: i32,
}

pub struct Inner {
    id: i32,
    /// The app's cef_client_t (this browser's reference).
    client: usize,
    windowless: bool,
    parent: HWND,
    bounds: RECT,
    /// The browser's own window in the app's (windowed browsers): FrogLight's goes in it.
    window: HWND,
    shown: Mutex<Shown>,
    browser: AtomicUsize,
    host: AtomicUsize,
    frame: AtomicUsize,
    /// Whether the browser let go of its own reference to itself (close).
    released: AtomicBool,
    /// Windowless: the app takes its frames as a shared texture (`shared_texture_enabled`), else as pixels.
    shared_texture: bool,
    /// Windowless: the most frames a second the app takes (`windowless_frame_rate`); FrogLight's others are dropped.
    frame_rate: i32,
    /// Windowless: FrogLight's frames (frames.rs), the last one not painted yet, and the frames painted.
    #[cfg(windows)]
    frames: Mutex<Option<Arc<crate::frames::Section>>>,
    #[cfg(windows)]
    unpainted: Mutex<Option<crate::frames::Frame>>,
    painted: Mutex<Painted>,
    /// Windowless: the keys the app said are down (input.rs: one down again before it is up repeats).
    keys_down: Mutex<Vec<i32>>,
}

#[derive(Default)]
struct Painted {
    count: u32,
    since: Option<Instant>,
}

/// What the browser structure is of: its last release lets go of the host and the frame.
#[repr(transparent)]
struct BrowserData(Arc<Inner>);

impl Drop for BrowserData {
    fn drop(&mut self) {
        self.0.browser.store(0, Ordering::Release);
        for at in [&self.0.frame, &self.0.host] {
            let at = at.swap(0, Ordering::AcqRel);
            unsafe { release(at as *mut CefBase) };
        }
    }
}

static NEXT_ID: AtomicI32 = AtomicI32::new(1);

/// The UI thread's Direct3D device and each windowless browser's shared texture (d3d.rs: used on that thread only).
#[cfg(windows)]
#[derive(Default)]
struct Textures {
    device: Option<Result<crate::d3d::Device, String>>,
    /// Each browser's ring of textures, and the next one to write: OBS holds the last one painted open, and draws it,
    /// until the next paint, so a frame is written into another one, as Chromium's pool of textures does.
    textures: std::collections::HashMap<i32, (Vec<crate::d3d::SharedTexture>, usize)>,
    /// Each browser's FrogLight texture (frames of kind 2), opened by its name: a new size, a new one.
    named: std::collections::HashMap<i32, crate::d3d::NamedTexture>,
    /// The number of the last frame taken from it: a frame after a gap is taken from its name opened again, since a
    /// frame not seen may have been of another size, and FrogLight's texture of this size made again under the same
    /// name (the one held would then never be given its frames, and FrogLight would wait for it).
    taken: std::collections::HashMap<i32, u32>,
}
/// The textures a windowless browser paints into in turn.
#[cfg(windows)]
const RING: usize = 3;
#[cfg(windows)]
thread_local! {
    static TEXTURES: std::cell::RefCell<Textures> = std::cell::RefCell::default();
}
static OPEN: LazyLock<Mutex<Vec<Arc<Inner>>>> = LazyLock::new(|| Mutex::new(Vec::new()));
#[cfg(windows)]
static JOB: LazyLock<isize> = LazyLock::new(crate::win32::kill_on_close_job);

/// cef_window_info_t (include/internal/cef_types_win.h), what this library reads of it.
#[repr(C)]
pub struct WindowInfo {
    pub ex_style: u32,
    pub window_name: CefStringUtf16,
    pub style: u32,
    pub bounds: [i32; 4],
    pub parent_window: HWND,
    pub menu: isize,
    pub windowless_rendering_enabled: i32,
    pub shared_texture_enabled: i32,
    pub external_begin_frame_enabled: i32,
    pub window: HWND,
    pub runtime_style: i32,
}

// ---- calling the app ----

/// A member of the app's structure at `at` (whose members are `names`), if the structure is long enough to have it.
unsafe fn app_member(at: usize, names: &[&str], name: &str) -> Option<usize> {
    let offset = BASE + 8 * slot(names, name);
    unsafe {
        if at == 0 || !crate::refcount::has_member(at as *const c_void, offset, 8) {
            return None;
        }
        let f = ((at + offset) as *const usize).read();
        (f != 0).then_some(f)
    }
}

/// The client's handler got by `getter` (a reference the caller releases), or 0.
unsafe fn handler(client: usize, getter: &str) -> usize {
    unsafe {
        match app_member(client, vtables::CLIENT, getter) {
            Some(f) => {
                let get: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(f);
                get(client)
            }
            None => 0,
        }
    }
}

impl Inner {
    fn browser(&self) -> usize {
        self.browser.load(Ordering::Acquire)
    }
    fn frame(&self) -> usize {
        self.frame.load(Ordering::Acquire)
    }

    /// A reference to one of this browser's structures, for the app.
    fn given(&self, at: usize) -> usize {
        unsafe { add_ref(at as *mut CefBase) };
        at
    }

    /// Calls a member of one of the client's handlers with the browser (and the frame) given to it.
    unsafe fn tell(&self, getter: &str, names: &[&str], member: &str, call: impl FnOnce(usize, usize)) {
        unsafe {
            let h = handler(self.client, getter);
            if h == 0 {
                return;
            }
            if let Some(f) = app_member(h, names, member) {
                call(h, f);
            }
            release(h as *mut CefBase);
        }
    }

    fn on_after_created(&self) {
        unsafe {
            self.tell("get_life_span_handler", vtables::LIFE_SPAN_HANDLER, "on_after_created", |h, f| {
                let f: unsafe extern "system" fn(usize, usize) = std::mem::transmute(f);
                f(h, self.given(self.browser()));
            });
        }
    }

    fn loading_state(&self, loading: bool) {
        self.shown.lock().unwrap().loading = loading;
        unsafe {
            self.tell("get_load_handler", vtables::LOAD_HANDLER, "on_loading_state_change", |h, f| {
                let f: unsafe extern "system" fn(usize, usize, i32, i32, i32) = std::mem::transmute(f);
                f(h, self.given(self.browser()), loading as i32, 0, 0);
            });
        }
    }

    fn load_start(&self) {
        unsafe {
            self.tell("get_load_handler", vtables::LOAD_HANDLER, "on_load_start", |h, f| {
                let f: unsafe extern "system" fn(usize, usize, usize, i32) = std::mem::transmute(f);
                // TT_EXPLICIT (1): the app asked for it.
                f(h, self.given(self.browser()), self.given(self.frame()), 1);
            });
        }
    }

    fn load_end(&self, status: i32) {
        self.shown.lock().unwrap().has_document = true;
        unsafe {
            self.tell("get_load_handler", vtables::LOAD_HANDLER, "on_load_end", |h, f| {
                let f: unsafe extern "system" fn(usize, usize, usize, i32) = std::mem::transmute(f);
                f(h, self.given(self.browser()), self.given(self.frame()), status);
            });
        }
    }

    fn load_error(&self, code: i32, why: &str, url: &str) {
        trace(&format!("browser {}: {url} not loaded: {why}", self.id));
        let text = utf16(why);
        let failed = utf16(url);
        unsafe {
            self.tell("get_load_handler", vtables::LOAD_HANDLER, "on_load_error", |h, f| {
                let f: unsafe extern "system" fn(usize, usize, usize, i32, *const CefStringUtf16, *const CefStringUtf16) = std::mem::transmute(f);
                f(h, self.given(self.browser()), self.given(self.frame()), code, &text.0, &failed.0);
            });
        }
    }

    fn address(&self, url: &str) {
        let s = utf16(url);
        unsafe {
            self.tell("get_display_handler", vtables::DISPLAY_HANDLER, "on_address_change", |h, f| {
                let f: unsafe extern "system" fn(usize, usize, usize, *const CefStringUtf16) = std::mem::transmute(f);
                f(h, self.given(self.browser()), self.given(self.frame()), &s.0);
            });
        }
    }

    /// Loads `url`: the earlier page's FrogLight ends, the new one starts (see the module's notes).
    fn load(self: &Arc<Inner>, url: &str) {
        let generation = {
            let mut shown = self.shown.lock().unwrap();
            if shown.closed {
                return;
            }
            end_child(&mut shown);
            shown.url = url.to_owned();
            shown.has_document = false;
            shown.status = 200;
            shown.generation += 1;
            shown.generation
        };
        // (The earlier page's links to this library, if it was of the web, closed.)
        #[cfg(windows)]
        crate::web::forget(self.id);
        self.address(url);
        self.loading_state(true);
        self.load_start();
        match source_of(url) {
            Source::Blank => {
                self.load_end(200);
                self.loading_state(false);
            }
            Source::Web(url) => self.load_web(url, generation),
            Source::Local { site, page } => match self.start_local(&site, &page, url, generation) {
                Ok(()) => {}
                Err(why) => {
                    self.load_error(ERR_NOT_IMPLEMENTED, &why, url);
                    self.loading_state(false);
                }
            },
        }
    }

    /// A page on disk: FrogLight on its file, linked to this library for the page's messages (slice 5).
    #[cfg(windows)]
    fn start_local(self: &Arc<Inner>, site: &std::path::Path, page: &str, url: &str, generation: u32) -> Result<(), String> {
        let (w, h) = self.size_for_froglight();
        // (No link to be had: the page still shows, without its messages.)
        // A windowless browser's page on disk (OBS's browser source) is not linked unless UNBOUND_CEF_SOURCE_LINK is set:
        // linked, its FrogLight's window grows by a frame's border at ready-to-show and its frames stop coming after
        // the first ones (an animation freezes), a fault of FrogLight's linked windows with --frames-out not found yet.
        // Such a page has no `window.obsstudio` meanwhile.
        let launch = if self.windowless && std::env::var_os("UNBOUND_CEF_SOURCE_LINK").is_none() {
            None
        } else {
            crate::web::launch_local(self, self.id, site, page, url, w, h)
                .inspect_err(|why| trace(&format!("browser {}: no link for the page's messages: {why}", self.id)))
                .ok()
        };
        self.start_froglight(site, page, generation, launch.as_ref())
    }

    #[cfg(not(windows))]
    fn start_local(self: &Arc<Inner>, site: &std::path::Path, page: &str, _: &str, generation: u32) -> Result<(), String> {
        self.start_froglight(site, page, generation, None)
    }

    /// The browser and its main frame, each with a reference for whom they are given to (an app's scheme handler
    /// factory, schemes.rs).
    pub(crate) fn cef_pointers(&self) -> (usize, usize) {
        (self.given(self.browser()), self.given(self.frame()))
    }

    /// A message of the page (a call of its `window.obsstudio`, page_messages.rs), heard by the client's
    /// `on_process_message_received` as the app's render process had sent it.
    pub(crate) fn message_from_page(&self, name: &str, args: Vec<crate::values::Value>) {
        unsafe {
            let Some(f) = app_member(self.client, vtables::CLIENT, "on_process_message_received") else {
                trace(&format!("browser {}: page message {name} not heard: the client hears none", self.id));
                return;
            };
            let f: unsafe extern "system" fn(usize, usize, usize, i32, usize) -> i32 = std::mem::transmute(f);
            let message = crate::values::message(name, args);
            let heard = f(self.client, self.given(self.browser()), self.given(self.frame()), crate::page_messages::PID_RENDERER, message);
            trace(&format!("browser {}: page message {name} heard ({heard})", self.id));
        }
    }

    /// A page of the web followed (a link, `location` set: web.rs's `navigate`): loaded as the app's `load_url` would.
    #[cfg(windows)]
    pub(crate) fn navigate(self: &Arc<Inner>, url: &str) {
        self.load(url);
    }

    /// A page of the web: its document fetched on a thread of its own (this waits for the web), then FrogLight started on
    /// it, linked to this library for the page's other files, its requests and its cookies (web.rs).
    #[cfg(windows)]
    fn load_web(self: &Arc<Inner>, url: String, generation: u32) {
        let me = self.clone();
        let spawned = std::thread::Builder::new().name("unbound-cef fetch".into()).spawn(move || {
            let doc = crate::web::asked_by(&Arc::downgrade(&me), || crate::web::document(&url));
            process::post_own(process::TID_UI, move || me.web_answered(&url, doc, generation));
        });
        if let Err(e) = spawned {
            let url = self.shown.lock().unwrap().url.clone();
            self.load_error(ERR_FAILED, &format!("no thread to fetch the page: {e}"), &url);
            self.loading_state(false);
        }
    }

    #[cfg(not(windows))]
    fn load_web(self: &Arc<Inner>, url: String, _: u32) {
        self.load_error(ERR_NOT_IMPLEMENTED, "pages of the web are fetched on Windows only", &url);
        self.loading_state(false);
    }

    /// The web answered `url`'s fetch (on the browser's thread): FrogLight on the document kept, or the load's error.
    #[cfg(windows)]
    fn web_answered(self: &Arc<Inner>, url: &str, doc: Result<crate::web::Document, String>, generation: u32) {
        {
            let shown = self.shown.lock().unwrap();
            if shown.closed || shown.generation != generation {
                return;
            }
        }
        let doc = match doc {
            Ok(doc) => doc,
            Err(why) => {
                trace(&format!("browser {}: {url} was not fetched: {why}", self.id));
                self.load_error(ERR_CONNECTION_FAILED, &why, url);
                self.loading_state(false);
                return;
            }
        };
        trace(&format!("browser {}: {} fetched ({}), kept as {}", self.id, doc.url, doc.status, doc.site.join(&doc.page).display()));
        {
            let mut shown = self.shown.lock().unwrap();
            shown.status = doc.status;
            if doc.url != url {
                shown.url = doc.url.clone();
            }
        }
        // (Redirected: the address the app shows is where the page ended.)
        if doc.url != url {
            self.address(&doc.url);
        }
        let (w, h) = self.size_for_froglight();
        let started = crate::web::launch(self, self.id, &doc, w, h)
            .and_then(|launch| self.start_froglight(&doc.site, &doc.page, generation, Some(&launch)));
        if let Err(why) = started {
            crate::web::forget(self.id);
            self.load_error(ERR_FAILED, &why, &doc.url);
            self.loading_state(false);
        }
    }

    /// FrogLight's size: the view's (windowless), else the bounds the app gave.
    fn size_for_froglight(&self) -> (i32, i32) {
        if self.windowless {
            self.view_size()
        } else {
            (self.bounds.right - self.bounds.left, self.bounds.bottom - self.bounds.top)
        }
    }

    #[cfg(windows)]
    fn start_froglight(self: &Arc<Inner>, site: &std::path::Path, page: &str, generation: u32, web: Option<&crate::web::Launch>) -> Result<(), String> {
        use std::os::windows::io::AsRawHandle;
        let exe = froglight_path().ok_or("FrogLight was not found (UNBOUND_CEF_FROGLIGHT, or froglight.exe beside libcef.dll)")?;
        let (w, h) = self.size_for_froglight();
        let mut command = std::process::Command::new(&exe);
        command.arg("--site").arg(site).arg("--page").arg(page).arg("--hidden");
        if w > 0 && h > 0 {
            command.arg("--size").arg(format!("{w}x{h}"));
        }
        // A page of the web: linked to this library (web.rs), which fetches its other files and its requests (`--net
        // site`: they all come here), as unbound-webview2 does; no budget on its scripts, as a browser's have none.
        // A page on disk is linked too, for its messages only (slice 5).
        if let Some(web) = web {
            command.arg("--electron").arg(&web.endpoint).arg("--electron-window").arg(web.window.to_string());
            command.env("UNBOUND_ELECTRON_TOKEN", &web.token);
            if web.web {
                command.arg("--net").arg("site");
                for (name, value) in [("LFJS_MEMORY_MB", "0"), ("LFJS_BUDGET_MS", "0")] {
                    if std::env::var_os(name).is_none() {
                        command.env(name, value);
                    }
                }
            }
        }
        // Windowless: its frames come through a shared section, read by a thread of the browser's.
        let section = if self.windowless {
            let section = Arc::new(crate::frames::Section::new(self.id, self.shared_texture)?);
            command.arg("--frames-out").arg(&section.name).arg("--frames-rate").arg(self.frame_rate.to_string());
            *self.frames.lock().unwrap() = Some(section.clone());
            // (The earlier FrogLight's texture let go: this one shares its own under the same name.)
            let _ = TEXTURES.try_with(|t| t.borrow_mut().named.remove(&self.id));
            Some(section)
        } else {
            None
        };
        // FrogLight is a console program: no console at all for it (DETACHED_PROCESS; CREATE_NO_WINDOW still started a
        // conhost.exe for each FrogLight), its output dropped as a GUI app's.
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0000_0008);
        command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        // UNBOUND_CEF_FROGLIGHT_LOG: FrogLight's output appended to that file instead.
        let log = std::env::var_os("UNBOUND_CEF_FROGLIGHT_LOG").filter(|l| !l.is_empty());
        if let Some(file) = log.and_then(|l| std::fs::OpenOptions::new().create(true).append(true).open(l).ok()) {
            if let Ok(again) = file.try_clone() {
                command.stdout(file).stderr(again);
            }
        }
        let child = command.spawn().map_err(|e| format!("{}: {e}", exe.display()))?;
        unsafe { crate::win32::AssignProcessToJobObject(*JOB, child.as_raw_handle() as isize) };
        let pid = child.id();
        trace(&format!("browser {}: FrogLight {} (pid {pid}) for {}", self.id, exe.display(), site.join(page).display()));
        self.shown.lock().unwrap().child = Some(child);
        let me = self.clone();
        let _ = std::thread::Builder::new().name("unbound-cef attach".into()).spawn(move || me.attach(pid, generation));
        if let Some(section) = section {
            let me = self.clone();
            let _ = std::thread::Builder::new().name("unbound-cef frames".into()).spawn(move || me.read_frames(section, generation));
        }
        Ok(())
    }

    #[cfg(not(windows))]
    fn start_froglight(self: &Arc<Inner>, _: &std::path::Path, _: &str, _: u32, _: Option<&()>) -> Result<(), String> {
        Err("FrogLight windows are set in the app's on Windows only".into())
    }

    /// FrogLight's window found (it opens hidden), made a child of the app's window and placed; the load then ends.
    #[cfg(windows)]
    fn attach(self: Arc<Inner>, pid: u32, generation: u32) {
        use crate::win32::*;
        let deadline = Instant::now() + Duration::from_secs(30);
        let frog = loop {
            {
                let shown = self.shown.lock().unwrap();
                if shown.closed || shown.generation != generation {
                    return;
                }
            }
            if let Some(h) = top_windows_of(pid).into_iter().next() {
                break h;
            }
            if Instant::now() > deadline {
                let me = self.clone();
                process::post_own(process::TID_UI, move || {
                    let url = me.shown.lock().unwrap().url.clone();
                    me.load_error(-7, "FrogLight's window did not come within 30 s", &url);
                    me.loading_state(false);
                });
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        unsafe {
            // (A windowless browser's FrogLight window is fitted to the view at its first frame, `fit`, once FrogLight
            // has made and placed it.)
            if !self.windowless && self.window != 0 && IsWindow(self.window) != 0 {
                let style = GetWindowLongPtrW(frog, GWL_STYLE);
                let style = (style & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX)) | WS_CHILD | WS_CLIPSIBLINGS;
                SetWindowLongPtrW(frog, GWL_STYLE, style);
                SetParent(frog, self.window);
                let mut r = RECT::default();
                GetClientRect(self.window, &mut r);
                SetWindowPos(frog, 0, 0, 0, r.right, r.bottom, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            }
            if !self.windowless {
                ShowWindow(frog, SW_SHOWNA);
            }
        }
        {
            let mut shown = self.shown.lock().unwrap();
            if shown.closed || shown.generation != generation {
                return;
            }
            shown.frog = frog;
            // (This FrogLight's window, fitted at its first frame.)
            shown.fitted = None;
            shown.misfit = None;
        }
        trace(&format!("browser {}: FrogLight's window {frog:#x} set in {:#x} (in the app's {:#x})", self.id, self.window, self.parent));
        let me = self.clone();
        process::post_own(process::TID_UI, move || {
            let status = me.shown.lock().unwrap().status;
            me.load_end(status);
            me.loading_state(false);
        });
    }

    #[cfg(not(windows))]
    fn attach(self: Arc<Inner>, _: u32, _: u32) {}

    /// The app's input over a windowless browser (input.rs), handed to its FrogLight (frames.rs), whose window is posted
    /// a message to wake its loop. Nothing before FrogLight's section is made.
    #[cfg(windows)]
    fn give_input(&self, inputs: Vec<String>) {
        if !self.windowless || inputs.is_empty() {
            return;
        }
        let Some(section) = self.frames.lock().unwrap().clone() else { return };
        let mut sent = false;
        for json in &inputs {
            sent |= section.send_input(json);
        }
        let frog = self.shown.lock().unwrap().frog;
        if sent && frog != 0 {
            // WM_NULL: FrogLight's wait on its messages ends.
            unsafe { crate::win32::PostMessageW(frog, 0, 0, 0) };
        }
    }

    #[cfg(not(windows))]
    fn give_input(&self, _: Vec<String>) {}

    /// The view's size the app's render handler gives (`get_view_rect`), 800 x 600 when it gives none.
    fn view_size(&self) -> (i32, i32) {
        let mut rect = [0i32; 4];
        unsafe {
            self.tell("get_render_handler", vtables::RENDER_HANDLER, "get_view_rect", |h, f| {
                let f: unsafe extern "system" fn(usize, usize, *mut [i32; 4]) = std::mem::transmute(f);
                f(h, self.given(self.browser()), &mut rect);
            });
        }
        if rect[2] > 0 && rect[3] > 0 { (rect[2], rect[3]) } else { (800, 600) }
    }

    /// FrogLight's frames, as they come: the last one kept, and a paint posted to the UI thread when none is pending.
    #[cfg(windows)]
    fn read_frames(self: Arc<Inner>, section: Arc<crate::frames::Section>, generation: u32) {
        let mut seen = 0;
        let pace = Duration::from_secs_f64(1.0 / self.frame_rate.max(1) as f64);
        let mut due = Instant::now();
        // (Traced: the first frames, and frames that stop coming, for 5 s, after some came.)
        let (mut count, mut last_new, mut said_none) = (0u32, Instant::now(), false);
        loop {
            let came = section.wait(250);
            {
                let shown = self.shown.lock().unwrap();
                if shown.closed || shown.generation != generation {
                    return;
                }
            }
            if !came || section.published() == seen {
                if count > 0 && !said_none && last_new.elapsed() >= Duration::from_secs(5) {
                    said_none = true;
                    trace(&format!("browser {}: no frame from FrogLight for 5 s, after frame {seen} ({count} seen)", self.id));
                }
                continue;
            }
            // No more than the app's frame rate: the frame due then, the last FrogLight drew by that time.
            let now = Instant::now();
            if now < due {
                std::thread::sleep(due - now);
            }
            due = due.max(now) + pace;
            let reuse = self.unpainted.lock().unwrap().take().map(|f| f.pixels).unwrap_or_default();
            let Some(frame) = section.latest(reuse) else { continue };
            seen = frame.number;
            count += 1;
            last_new = Instant::now();
            said_none = false;
            if count <= 3 {
                trace(&format!("browser {}: frame {} seen ({}x{}{})", self.id, frame.number, frame.width, frame.height, if frame.texture.is_some() { ", a texture" } else { "" }));
            }
            let posted = self.unpainted.lock().unwrap().replace(frame).is_some();
            if !posted {
                let me = self.clone();
                process::post_own(process::TID_UI, move || me.paint());
            }
        }
    }

    /// The last frame given to the app: a shared texture (`on_accelerated_paint`) or its pixels (`on_paint`).
    #[cfg(windows)]
    fn paint(self: &Arc<Inner>) {
        let Some(frame) = self.unpainted.lock().unwrap().take() else { return };
        if self.shown.lock().unwrap().closed {
            return;
        }
        self.fit_to_frame((frame.width as i32, frame.height as i32));
        let rect = [0, 0, frame.width as i32, frame.height as i32];
        unsafe {
            if self.shared_texture {
                let handle = TEXTURES.with(|t| {
                    let mut t = t.borrow_mut();
                    let t = &mut *t;
                    let device = t.device.get_or_insert_with(|| crate::d3d::Device::new().map_err(|why| {
                        trace(&format!("browser {}: no Direct3D 11 device: {why}", self.id));
                        why
                    }));
                    let Ok(device) = device.as_ref() else { return None };
                    let fits = t.textures.get(&self.id).is_some_and(|(ring, _)| ring.iter().all(|x| x.width == frame.width && x.height == frame.height));
                    if !fits {
                        let ring: Result<Vec<_>, _> = (0..RING).map(|_| device.shared_texture(frame.width, frame.height)).collect();
                        match ring {
                            Ok(ring) => {
                                t.textures.insert(self.id, (ring, 0));
                            }
                            Err(why) => {
                                trace(&format!("browser {}: {why}", self.id));
                                return None;
                            }
                        }
                    }
                    let (ring, next) = t.textures.get_mut(&self.id)?;
                    let texture = &ring[*next];
                    *next = (*next + 1) % ring.len();
                    match &frame.texture {
                        // FrogLight's own texture: copied on the GPU.
                        Some(name) => {
                            let gap = t.taken.get(&self.id).is_some_and(|&last| frame.number != last.wrapping_add(1));
                            if gap || t.named.get(&self.id).is_none_or(|n| &n.name != name) {
                                match device.open_named(name) {
                                    Ok(n) => {
                                        t.named.insert(self.id, n);
                                    }
                                    Err(why) => {
                                        trace(&format!("browser {}: {why}", self.id));
                                        return None;
                                    }
                                }
                            }
                            if !device.copy_named(t.named.get(&self.id)?, texture) {
                                // (Opened again by its name at the next frame: a FrogLight started since, on another
                                // page of this browser's, shares a texture of the same name.)
                                t.named.remove(&self.id);
                                t.taken.remove(&self.id);
                                trace(&format!("browser {}: frame {} not taken from {name}", self.id, frame.number));
                                return None;
                            }
                            t.taken.insert(self.id, frame.number);
                        }
                        None => device.upload(texture, &frame.pixels),
                    }
                    Some(texture.handle)
                });
                let Some(handle) = handle else { return };
                // cef_accelerated_paint_info_t: the handle, then cef_color_type_t's CEF_COLOR_TYPE_BGRA_8888.
                #[repr(C)]
                struct Info {
                    handle: isize,
                    format: i32,
                }
                // A handle of its own for each frame, closed once the app has opened it, as CEF hands them: valid for the
                // call only (OBS opens a texture from it at each paint, gs_texture_open_nt_shared).
                let Some(handle) = crate::win32::duplicate_handle(handle) else { return };
                let info = Info { handle, format: 1 };
                self.tell("get_render_handler", vtables::RENDER_HANDLER, "on_accelerated_paint", |h, f| {
                    let f: unsafe extern "system" fn(usize, usize, i32, usize, *const [i32; 4], *const Info) = std::mem::transmute(f);
                    f(h, self.given(self.browser()), 0, 1, &rect, &info);
                });
                crate::win32::CloseHandle(handle);
            } else {
                self.tell("get_render_handler", vtables::RENDER_HANDLER, "on_paint", |h, f| {
                    let f: unsafe extern "system" fn(usize, usize, i32, usize, *const [i32; 4], *const u8, i32, i32) = std::mem::transmute(f);
                    f(h, self.given(self.browser()), 0, 1, &rect, frame.pixels.as_ptr(), frame.width as i32, frame.height as i32);
                });
            }
        }
        // Frames painted, said every 5 s (what a measure reads: FrogLight draws a frame when the page changes).
        let mut p = self.painted.lock().unwrap();
        p.count += 1;
        let since = *p.since.get_or_insert_with(Instant::now);
        if since.elapsed() >= Duration::from_secs(5) {
            let secs = since.elapsed().as_secs_f64();
            let how = match (self.shared_texture, frame.texture.is_some()) {
                (true, true) => "shared texture, from FrogLight's on the GPU",
                (true, false) => "shared texture, from pixels",
                (false, _) => "pixels",
            };
            trace(&format!("browser {}: {} frames painted in {secs:.1} s ({:.1} a second, {}x{}, {how})", self.id, p.count, p.count as f64 / secs, frame.width, frame.height));
            *p = Painted { count: 0, since: Some(Instant::now()) };
        }
    }

    /// The app's view changed size (`was_resized`): FrogLight's window follows, and draws its frames at that size.
    fn resized(&self) {
        #[cfg(windows)]
        if self.windowless {
            self.fit();
        }
    }

    /// A windowless browser's FrogLight window given a client area of the view's size (a frame is its client area),
    /// in one move: its frame kept, the window sized by the frame's border (restyled from another process, a window
    /// is frameless over its old rectangle for a moment, and its frames take that size). Made frameless only when a
    /// framed window cannot be that small. False when its window is not known yet.
    #[cfg(windows)]
    fn fit(&self) -> bool {
        use crate::win32::*;
        let frog = self.shown.lock().unwrap().frog;
        if frog == 0 {
            return false;
        }
        let (w, h) = self.view_size();
        let (w, h) = (w.max(1), h.max(1));
        let client = |frog: HWND| {
            let mut r = RECT::default();
            unsafe { GetClientRect(frog, &mut r) };
            (r.right - r.left, r.bottom - r.top)
        };
        unsafe {
            if client(frog) != (w, h) {
                let mut outer = RECT::default();
                GetWindowRect(frog, &mut outer);
                let (cw, ch) = client(frog);
                let (dx, dy) = ((outer.right - outer.left) - cw, (outer.bottom - outer.top) - ch);
                SetWindowPos(frog, 0, 0, 0, w + dx, h + dy, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            // (A framed window has a least size: below it, frameless.)
            if client(frog) != (w, h) {
                let style = GetWindowLongPtrW(frog, GWL_STYLE);
                let frameless = (style & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX)) | WS_POPUP;
                SetWindowLongPtrW(frog, GWL_STYLE, frameless);
                SetWindowPos(frog, 0, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
                trace(&format!("browser {}: FrogLight's window made frameless for {w}x{h}", self.id));
            }
        }
        self.shown.lock().unwrap().fitted = Some((w, h));
        true
    }

    /// A frame of FrogLight's at `size`: its window fitted at the first (GLFW has placed it by then), and again when a
    /// frame comes at a size it was not given (once for each such size).
    #[cfg(windows)]
    fn fit_to_frame(&self, size: (i32, i32)) {
        let (fitted, misfit) = {
            let shown = self.shown.lock().unwrap();
            (shown.fitted, shown.misfit)
        };
        match fitted {
            None => {
                self.fit();
            }
            Some(given) if given != size && misfit != Some(size) => {
                self.shown.lock().unwrap().misfit = Some(size);
                trace(&format!("browser {}: a frame of {}x{}, the window was given {}x{}: fitted again", self.id, size.0, size.1, given.0, given.1));
                self.fit();
            }
            _ => {}
        }
    }

    /// Closes the browser: the life span handler asked (`do_close`), FrogLight ended, `on_before_close`, and what the
    /// browser held let go.
    fn close(self: &Arc<Inner>) {
        {
            let mut shown = self.shown.lock().unwrap();
            if shown.closed {
                return;
            }
            shown.closed = true;
            end_child(&mut shown);
        }
        trace(&format!("browser {}: closed", self.id));
        #[cfg(windows)]
        {
            crate::web::closed(self.id);
            let _ = TEXTURES.try_with(|t| {
                let mut t = t.borrow_mut();
                t.textures.remove(&self.id);
                t.named.remove(&self.id);
            });
            self.frames.lock().unwrap().take();
            self.unpainted.lock().unwrap().take();
        }
        unsafe {
            self.tell("get_life_span_handler", vtables::LIFE_SPAN_HANDLER, "do_close", |h, f| {
                let f: unsafe extern "system" fn(usize, usize) -> i32 = std::mem::transmute(f);
                f(h, self.given(self.browser()));
            });
            self.tell("get_life_span_handler", vtables::LIFE_SPAN_HANDLER, "on_before_close", |h, f| {
                let f: unsafe extern "system" fn(usize, usize) = std::mem::transmute(f);
                f(h, self.given(self.browser()));
            });
        }
        OPEN.lock().unwrap().retain(|b| !Arc::ptr_eq(b, self));
        // The browser's own reference to itself: it goes once the app has let go of its own too, and with it the
        // host and the frame (BrowserData), which answer the app until then as CEF's do on a closed browser.
        if !self.released.swap(true, Ordering::AcqRel) {
            unsafe { release(self.browser() as *mut CefBase) };
        }
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        end_child(&mut self.shown.lock().unwrap());
        #[cfg(windows)]
        if self.window != 0 {
            // Destroyed by its own thread, which a post reaches (DefWindowProc's WM_CLOSE).
            unsafe { crate::win32::PostMessageW(self.window, crate::win32::WM_CLOSE, 0, 0) };
        }
        unsafe { release(self.client as *mut CefBase) };
    }
}

fn end_child(shown: &mut Shown) {
    if let Some(mut child) = shown.child.take() {
        #[cfg(windows)]
        if shown.frog != 0 {
            unsafe { crate::win32::PostMessageW(shown.frog, crate::win32::WM_CLOSE, 0, 0) };
        }
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline && matches!(child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    shown.frog = 0;
}

/// FrogLight: UNBOUND_CEF_FROGLIGHT, else froglight.exe in the `froglight` folder beside this library (as
/// tools/package.ps1 lays it out, with its engine and its JS bridge beside it: an app such as OBS then keeps only
/// libcef.dll among its own files), else beside this library, else beside the app.
#[cfg(windows)]
fn froglight_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("UNBOUND_CEF_FROGLIGHT") {
        candidates.push(PathBuf::from(p));
    }
    if let Some(dir) = crate::win32::library_folder() {
        candidates.push(dir.join("froglight").join("froglight.exe"));
        candidates.push(dir.join("froglight.exe"));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        candidates.push(dir.join("froglight.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

struct Utf16(CefStringUtf16);
impl Drop for Utf16 {
    fn drop(&mut self) {
        unsafe { strings::cef_string_utf16_clear(&mut self.0) };
    }
}
fn utf16(text: &str) -> Utf16 {
    let mut s = CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None };
    unsafe { strings::put16(&mut s, &text.encode_utf16().collect::<Vec<u16>>()) };
    Utf16(s)
}

// ---- cef_browser_t ----

unsafe extern "system" fn b_is_valid(at: *mut c_void) -> i32 {
    unsafe { !inner_of::<N_BROWSER>(at).shown.lock().unwrap().closed as i32 }
}
unsafe extern "system" fn b_get_host(at: *mut c_void) -> usize {
    unsafe {
        let me = inner_of::<N_BROWSER>(at);
        me.given(me.host.load(Ordering::Acquire))
    }
}
unsafe extern "system" fn b_is_loading(at: *mut c_void) -> i32 {
    unsafe { inner_of::<N_BROWSER>(at).shown.lock().unwrap().loading as i32 }
}
unsafe extern "system" fn b_reload(at: *mut c_void) {
    unsafe {
        let me = inner_of::<N_BROWSER>(at).clone();
        let url = me.shown.lock().unwrap().url.clone();
        me.load(&url);
    }
}
unsafe extern "system" fn b_get_identifier(at: *mut c_void) -> i32 {
    unsafe { inner_of::<N_BROWSER>(at).id }
}
unsafe extern "system" fn b_is_same(at: *mut c_void, that: *mut c_void) -> i32 {
    let ours = |p: *mut c_void| unsafe { (*(p as *const CefBase)).release.map(|f| f as usize) };
    let same = !that.is_null() && ours(that) == ours(at) && unsafe { Arc::ptr_eq(inner_of::<N_BROWSER>(at), inner_of::<N_BROWSER>(that)) };
    unsafe { release(that as *mut CefBase) };
    same as i32
}
unsafe extern "system" fn b_has_document(at: *mut c_void) -> i32 {
    unsafe { inner_of::<N_BROWSER>(at).shown.lock().unwrap().has_document as i32 }
}
unsafe extern "system" fn b_main_frame(at: *mut c_void) -> usize {
    unsafe {
        let me = inner_of::<N_BROWSER>(at);
        me.given(me.frame())
    }
}
unsafe extern "system" fn b_frame_by(at: *mut c_void, key: *const CefStringUtf16) -> usize {
    unsafe {
        let me = inner_of::<N_BROWSER>(at);
        let key = strings::to_string(key);
        if key.is_empty() || key == frame_identifier(me) {
            me.given(me.frame())
        } else {
            0
        }
    }
}
unsafe extern "system" fn b_frame_count(_: *mut c_void) -> usize {
    1
}
unsafe extern "system" fn b_frame_identifiers(at: *mut c_void, list: *mut List) {
    unsafe {
        if let Some(list) = list.as_mut() {
            list.push(frame_identifier(inner_of::<N_BROWSER>(at)).encode_utf16().collect());
        }
    }
}
unsafe extern "system" fn b_frame_names(_: *mut c_void, list: *mut List) {
    unsafe {
        if let Some(list) = list.as_mut() {
            list.push(Vec::new());
        }
    }
}

fn frame_identifier(me: &Inner) -> String {
    format!("{}-main", me.id)
}

// ---- cef_browser_host_t ----

unsafe extern "system" fn h_get_browser(at: *mut c_void) -> usize {
    unsafe {
        let me = inner_of::<N_HOST>(at);
        me.given(me.browser())
    }
}
unsafe extern "system" fn h_close_browser(at: *mut c_void, _force: i32) {
    unsafe { inner_of::<N_HOST>(at).clone().close() }
}
unsafe extern "system" fn h_try_close_browser(at: *mut c_void) -> i32 {
    unsafe { inner_of::<N_HOST>(at).clone().close() };
    1
}
unsafe extern "system" fn h_set_focus(at: *mut c_void, focus: i32) {
    #[cfg(windows)]
    unsafe {
        let frog = inner_of::<N_HOST>(at).shown.lock().unwrap().frog;
        if focus != 0 && frog != 0 {
            crate::win32::SetFocus(frog);
        }
    }
    #[cfg(not(windows))]
    let _ = (at, focus);
}
unsafe extern "system" fn h_window_handle(at: *mut c_void) -> HWND {
    unsafe { inner_of::<N_HOST>(at).window }
}
unsafe extern "system" fn h_was_resized(at: *mut c_void) {
    unsafe { inner_of::<N_HOST>(at).resized() }
}
unsafe extern "system" fn h_get_client(at: *mut c_void) -> usize {
    unsafe {
        let me = inner_of::<N_HOST>(at);
        add_ref(me.client as *mut CefBase);
        me.client
    }
}
unsafe extern "system" fn h_was_hidden(at: *mut c_void, hidden: i32) {
    #[cfg(windows)]
    unsafe {
        let frog = inner_of::<N_HOST>(at).shown.lock().unwrap().frog;
        if frog != 0 {
            crate::win32::ShowWindow(frog, if hidden != 0 { crate::win32::SW_HIDE } else { crate::win32::SW_SHOWNA });
        }
    }
    #[cfg(not(windows))]
    let _ = (at, hidden);
}
unsafe extern "system" fn h_is_windowless(at: *mut c_void) -> i32 {
    unsafe { inner_of::<N_HOST>(at).windowless as i32 }
}
unsafe extern "system" fn h_send_key_event(at: *mut c_void, event: *const crate::input::KeyEvent) {
    unsafe {
        let Some(e) = event.as_ref() else { return };
        let me = inner_of::<N_HOST>(at);
        let inputs = crate::input::key(e, &mut me.keys_down.lock().unwrap());
        me.give_input(inputs);
    }
}
unsafe extern "system" fn h_send_mouse_click_event(at: *mut c_void, event: *const crate::input::MouseEvent, button: i32, up: i32, _clicks: i32) {
    unsafe {
        if let Some(e) = event.as_ref() {
            inner_of::<N_HOST>(at).give_input(crate::input::mouse_click(e, button, up != 0));
        }
    }
}
unsafe extern "system" fn h_send_mouse_move_event(at: *mut c_void, event: *const crate::input::MouseEvent, leave: i32) {
    unsafe {
        if let Some(e) = event.as_ref() {
            inner_of::<N_HOST>(at).give_input(crate::input::mouse_move(e, leave != 0));
        }
    }
}
unsafe extern "system" fn h_send_mouse_wheel_event(at: *mut c_void, event: *const crate::input::MouseEvent, dx: i32, dy: i32) {
    unsafe {
        if let Some(e) = event.as_ref() {
            inner_of::<N_HOST>(at).give_input(crate::input::mouse_wheel(e, dx, dy));
        }
    }
}
/// The app lost the mouse's capture: the buttons it held are let go by the moves and releases that follow.
unsafe extern "system" fn h_send_capture_lost_event(_: *mut c_void) {}

// ---- cef_frame_t ----

/// A message for the page (OBS's callbacks, events, visibility): given to its preload on the page's link
/// (page_messages.rs), then released (the frame owns what it is sent).
unsafe extern "system" fn f_send_process_message(at: *mut c_void, target: i32, message: *mut c_void) {
    unsafe {
        if message.is_null() {
            return;
        }
        let (name, args) = crate::values::read_message(message);
        release(message);
        let id = inner_of::<N_FRAME>(at).id;
        let sent = match crate::page_messages::to_page(&name, &args) {
            #[cfg(windows)]
            Some(msg) if target == crate::page_messages::PID_RENDERER => crate::web::to_page(id, &msg),
            _ => false,
        };
        if !sent {
            trace(&format!("browser {id}: message {name} ({} arguments) for process {target} not sent", args.len()));
        }
    }
}

unsafe extern "system" fn f_is_valid(at: *mut c_void) -> i32 {
    unsafe { !inner_of::<N_FRAME>(at).shown.lock().unwrap().closed as i32 }
}
unsafe extern "system" fn f_load_url(at: *mut c_void, url: *const CefStringUtf16) {
    unsafe {
        let url = strings::to_string(url);
        inner_of::<N_FRAME>(at).clone().load(&url);
    }
}
/// The code run in the page by its preload (page_messages.rs), once it is linked.
unsafe extern "system" fn f_execute_java_script(at: *mut c_void, code: *const CefStringUtf16, _url: *const CefStringUtf16, _line: i32) {
    unsafe {
        let code = strings::to_string(code);
        let id = inner_of::<N_FRAME>(at).id;
        #[cfg(windows)]
        let sent = crate::web::to_page(id, &crate::page_messages::exec(&code));
        #[cfg(not(windows))]
        let sent = false;
        if !sent {
            trace(&format!("browser {id}: execute_java_script ({} characters) not run: the page has no link", code.chars().count()));
        }
    }
}
unsafe extern "system" fn f_yes(_: *mut c_void) -> i32 {
    1
}
unsafe extern "system" fn f_get_name(_: *mut c_void) -> *mut CefStringUtf16 {
    strings::userfree("")
}
unsafe extern "system" fn f_get_identifier(at: *mut c_void) -> *mut CefStringUtf16 {
    unsafe { strings::userfree(&frame_identifier(inner_of::<N_FRAME>(at))) }
}
unsafe extern "system" fn f_get_url(at: *mut c_void) -> *mut CefStringUtf16 {
    unsafe { strings::userfree(&inner_of::<N_FRAME>(at).shown.lock().unwrap().url) }
}
unsafe extern "system" fn f_get_browser(at: *mut c_void) -> usize {
    unsafe {
        let me = inner_of::<N_FRAME>(at);
        me.given(me.browser())
    }
}

// ---- making one ----

fn own_window(info: Option<&WindowInfo>, bounds: RECT) -> HWND {
    let Some(i) = info else { return 0 };
    #[cfg(windows)]
    if i.windowless_rendering_enabled == 0 && i.parent_window != 0 && unsafe { crate::win32::IsWindow(i.parent_window) } != 0 {
        return crate::win32::browser_window(i.parent_window, bounds);
    }
    let _ = (i, bounds);
    0
}

/// A browser for `client` (whose reference it takes) in `info`'s window, its structures made, not yet told to anyone.
pub unsafe fn make(info: *const WindowInfo, client: usize, frame_rate: i32) -> Arc<Inner> {
    let info = unsafe { info.as_ref() };
    let bounds = info.map(|i| RECT { left: i.bounds[0], top: i.bounds[1], right: i.bounds[0] + i.bounds[2], bottom: i.bounds[1] + i.bounds[3] }).unwrap_or_default();
    let inner = Arc::new(Inner {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        client,
        windowless: info.is_some_and(|i| i.windowless_rendering_enabled != 0),
        parent: info.map(|i| i.parent_window).unwrap_or(0),
        bounds,
        window: own_window(info, bounds),
        shown: Mutex::new(Shown::default()),
        browser: AtomicUsize::new(0),
        host: AtomicUsize::new(0),
        frame: AtomicUsize::new(0),
        released: AtomicBool::new(false),
        shared_texture: info.is_some_and(|i| i.shared_texture_enabled != 0),
        frame_rate,
        #[cfg(windows)]
        frames: Mutex::new(None),
        #[cfg(windows)]
        unpainted: Mutex::new(None),
        painted: Mutex::new(Painted::default()),
        keys_down: Mutex::new(Vec::new()),
    });
    let b = vtables::BROWSER;
    let browser = object::<N_BROWSER, _>(b, vtables::BROWSER_FLOAT, BrowserData(inner.clone()), &[
        ("is_valid", b_is_valid as *const () as usize),
        ("get_host", b_get_host as *const () as usize),
        ("is_loading", b_is_loading as *const () as usize),
        ("reload", b_reload as *const () as usize),
        ("reload_ignore_cache", b_reload as *const () as usize),
        ("get_identifier", b_get_identifier as *const () as usize),
        ("is_same", b_is_same as *const () as usize),
        ("has_document", b_has_document as *const () as usize),
        ("get_main_frame", b_main_frame as *const () as usize),
        ("get_focused_frame", b_main_frame as *const () as usize),
        ("get_frame_by_identifier", b_frame_by as *const () as usize),
        ("get_frame_by_name", b_frame_by as *const () as usize),
        ("get_frame_count", b_frame_count as *const () as usize),
        ("get_frame_identifiers", b_frame_identifiers as *const () as usize),
        ("get_frame_names", b_frame_names as *const () as usize),
    ]);
    let host = object::<N_HOST, _>(vtables::BROWSER_HOST, vtables::BROWSER_HOST_FLOAT, inner.clone(), &[
        ("get_browser", h_get_browser as *const () as usize),
        ("close_browser", h_close_browser as *const () as usize),
        ("try_close_browser", h_try_close_browser as *const () as usize),
        ("set_focus", h_set_focus as *const () as usize),
        ("get_window_handle", h_window_handle as *const () as usize),
        ("get_client", h_get_client as *const () as usize),
        ("was_hidden", h_was_hidden as *const () as usize),
        ("was_resized", h_was_resized as *const () as usize),
        ("is_window_rendering_disabled", h_is_windowless as *const () as usize),
        ("send_key_event", h_send_key_event as *const () as usize),
        ("send_mouse_click_event", h_send_mouse_click_event as *const () as usize),
        ("send_mouse_move_event", h_send_mouse_move_event as *const () as usize),
        ("send_mouse_wheel_event", h_send_mouse_wheel_event as *const () as usize),
        ("send_capture_lost_event", h_send_capture_lost_event as *const () as usize),
    ]);
    let frame = object::<N_FRAME, _>(vtables::FRAME, vtables::FRAME_FLOAT, inner.clone(), &[
        ("is_valid", f_is_valid as *const () as usize),
        ("load_url", f_load_url as *const () as usize),
        ("execute_java_script", f_execute_java_script as *const () as usize),
        ("is_main", f_yes as *const () as usize),
        ("is_focused", f_yes as *const () as usize),
        ("get_name", f_get_name as *const () as usize),
        ("get_identifier", f_get_identifier as *const () as usize),
        ("get_url", f_get_url as *const () as usize),
        ("get_browser", f_get_browser as *const () as usize),
        ("send_process_message", f_send_process_message as *const () as usize),
    ]);
    inner.browser.store(browser, Ordering::Release);
    inner.host.store(host, Ordering::Release);
    inner.frame.store(frame, Ordering::Release);
    OPEN.lock().unwrap().push(inner.clone());
    inner
}

/// Every browser still open, closed (cef_shutdown).
pub fn close_all() {
    let open: Vec<Arc<Inner>> = OPEN.lock().unwrap().clone();
    for b in open {
        b.close();
    }
}

/// cef_browser_settings_t's windowless_frame_rate (after its size): 30 when the settings give none, as CEF.
unsafe fn frame_rate_of(settings: *const c_void) -> i32 {
    unsafe {
        let rate = if crate::refcount::has_member(settings, 8, 4) { (settings as *const u8).add(8).cast::<i32>().read() } else { 0 };
        if rate > 0 { rate.min(240) } else { 30 }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_browser_host_create_browser_sync(
    info: *const WindowInfo,
    client: *mut c_void,
    url: *const CefStringUtf16,
    settings: *const c_void,
    extra_info: *mut c_void,
    request_context: *mut c_void,
) -> *mut c_void {
    unsafe { create(info, client, &strings::to_string(url), frame_rate_of(settings), extra_info, request_context) }
}

unsafe fn create(info: *const WindowInfo, client: *mut c_void, url: &str, frame_rate: i32, extra_info: *mut c_void, request_context: *mut c_void) -> *mut c_void {
    unsafe {
        release(extra_info as *mut CefBase);
        release(request_context as *mut CefBase);
        let me = make(info, client as usize, frame_rate);
        trace(&format!("browser {}: created for {url} ({})", me.id, if me.windowless { "windowless" } else { "windowed" }));
        me.on_after_created();
        me.load(url);
        me.given(me.browser()) as *mut c_void
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_browser_host_create_browser(
    info: *const WindowInfo,
    client: *mut c_void,
    url: *const CefStringUtf16,
    settings: *const c_void,
    extra_info: *mut c_void,
    request_context: *mut c_void,
) -> i32 {
    unsafe {
        // The window info is the app's until this returns: what is read of it is copied now (its name aside).
        let copy = info.as_ref().map(|i| (i.ex_style, i.style, i.bounds, i.parent_window, i.menu, i.windowless_rendering_enabled, i.shared_texture_enabled, i.external_begin_frame_enabled, i.window, i.runtime_style));
        let url = strings::to_string(url);
        let (client, extra_info, request_context) = (client as usize, extra_info as usize, request_context as usize);
        let frame_rate = frame_rate_of(settings);
        process::post_own(process::TID_UI, move || {
            let info = copy.map(|c| WindowInfo {
                ex_style: c.0,
                window_name: CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None },
                style: c.1,
                bounds: c.2,
                parent_window: c.3,
                menu: c.4,
                windowless_rendering_enabled: c.5,
                shared_texture_enabled: c.6,
                external_begin_frame_enabled: c.7,
                window: c.8,
                runtime_style: c.9,
            });
            let info = info.as_ref().map_or(std::ptr::null(), |c| c as *const WindowInfo);
            let b = create(info, client as *mut c_void, &url, frame_rate, extra_info as *mut c_void, request_context as *mut c_void);
            release(b as *mut CefBase);
        })
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicI32;

    #[test]
    fn where_pages_come_from() {
        assert_eq!(source_of("file:///C:/Users/me/My%20Page/index.html?x=1#top"), Source::Local { site: PathBuf::from(r"C:\Users\me\My Page"), page: "index.html".into() });
        assert_eq!(source_of("about:blank"), Source::Blank);
        assert_eq!(source_of(""), Source::Blank);
        assert_eq!(source_of("https://obsproject.com/"), Source::Web("https://obsproject.com/".into()));
        assert_eq!(source_of("http://absolute/H:/obs/overlay.html"), Source::Local { site: PathBuf::from(r"H:\obs"), page: "overlay.html".into() });
    }

    #[test]
    fn the_structures_are_the_headers() {
        assert_eq!(N_BROWSER, 21);
        assert_eq!(N_HOST, 68);
        assert_eq!(N_FRAME, 25);
        assert_eq!(vtables::BROWSER_HOST_FLOAT, ["get_default_zoom_level", "get_zoom_level"]);
    }

    // ---- an app's client, counting what it hears ----

    static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static REFS: AtomicI32 = AtomicI32::new(0);

    unsafe extern "system" fn add(_: *mut CefBase) {
        REFS.fetch_add(1, Ordering::SeqCst);
    }
    unsafe extern "system" fn rel(_: *mut CefBase) -> i32 {
        REFS.fetch_sub(1, Ordering::SeqCst);
        0
    }
    fn base(size: usize) -> CefBase {
        CefBase { size, add_ref: Some(add), release: Some(rel), has_one_ref: None, has_at_least_one_ref: None }
    }

    #[repr(C)]
    struct Vt<const N: usize> {
        base: CefBase,
        slots: [usize; N],
    }
    fn vt<const N: usize>(names: &[&str], members: &[(&str, usize)]) -> &'static mut Vt<N> {
        let mut slots = [0usize; N];
        for (n, f) in members {
            slots[slot(names, n)] = *f;
        }
        REFS.fetch_add(1, Ordering::SeqCst);
        Box::leak(Box::new(Vt { base: base(BASE + 8 * N), slots }))
    }

    static LIFE: AtomicUsize = AtomicUsize::new(0);
    static LOAD: AtomicUsize = AtomicUsize::new(0);

    unsafe fn browser_id(b: usize) -> i32 {
        unsafe {
            let f: unsafe extern "system" fn(usize) -> i32 = std::mem::transmute(((b + BASE) as *const usize).add(slot(vtables::BROWSER, "get_identifier")).read());
            f(b)
        }
    }
    unsafe extern "system" fn get_life(_: usize) -> usize {
        REFS.fetch_add(1, Ordering::SeqCst);
        LIFE.load(Ordering::SeqCst)
    }
    unsafe extern "system" fn get_load(_: usize) -> usize {
        REFS.fetch_add(1, Ordering::SeqCst);
        LOAD.load(Ordering::SeqCst)
    }
    unsafe extern "system" fn after_created(_: usize, b: usize) {
        HEARD.lock().unwrap().push(format!("after_created {}", unsafe { browser_id(b) }));
        unsafe { release(b as *mut CefBase) };
    }
    unsafe extern "system" fn do_close(_: usize, b: usize) -> i32 {
        HEARD.lock().unwrap().push("do_close".into());
        unsafe { release(b as *mut CefBase) };
        0
    }
    unsafe extern "system" fn before_close(_: usize, b: usize) {
        HEARD.lock().unwrap().push("before_close".into());
        unsafe { release(b as *mut CefBase) };
    }
    unsafe extern "system" fn loading(_: usize, b: usize, is: i32, _: i32, _: i32) {
        HEARD.lock().unwrap().push(format!("loading {is}"));
        unsafe { release(b as *mut CefBase) };
    }
    unsafe extern "system" fn load_start(_: usize, b: usize, f: usize, _: i32) {
        HEARD.lock().unwrap().push("load_start".into());
        unsafe {
            release(b as *mut CefBase);
            release(f as *mut CefBase);
        }
    }
    unsafe extern "system" fn load_end(_: usize, b: usize, f: usize, status: i32) {
        HEARD.lock().unwrap().push(format!("load_end {status}"));
        unsafe {
            release(b as *mut CefBase);
            release(f as *mut CefBase);
        }
    }
    unsafe extern "system" fn load_error(_: usize, b: usize, f: usize, code: i32, _: *const CefStringUtf16, url: *const CefStringUtf16) {
        HEARD.lock().unwrap().push(format!("load_error {code} {}", unsafe { strings::to_string(url) }));
        unsafe {
            release(b as *mut CefBase);
            release(f as *mut CefBase);
        }
    }

    #[test]
    fn a_windowless_browser_lives_and_closes() {
        // (Not while a test of process.rs shuts the runtime down: that closes every browser.)
        let _serial = crate::process::tests::SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        HEARD.lock().unwrap().clear();
        let life = vt::<5>(vtables::LIFE_SPAN_HANDLER, &[("on_after_created", after_created as *const () as usize), ("do_close", do_close as *const () as usize), ("on_before_close", before_close as *const () as usize)]);
        let load = vt::<4>(vtables::LOAD_HANDLER, &[("on_loading_state_change", loading as *const () as usize), ("on_load_start", load_start as *const () as usize), ("on_load_end", load_end as *const () as usize), ("on_load_error", load_error as *const () as usize)]);
        LIFE.store(life as *mut Vt<5> as usize, Ordering::SeqCst);
        LOAD.store(load as *mut Vt<4> as usize, Ordering::SeqCst);
        let client = vt::<19>(vtables::CLIENT, &[("get_life_span_handler", get_life as *const () as usize), ("get_load_handler", get_load as *const () as usize)]);
        let info = WindowInfo {
            ex_style: 0,
            window_name: CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None },
            style: 0,
            bounds: [0, 0, 800, 600],
            parent_window: 0,
            menu: 0,
            windowless_rendering_enabled: 1,
            shared_texture_enabled: 1,
            external_begin_frame_enabled: 0,
            window: 0,
            runtime_style: 0,
        };
        let refs_before = REFS.load(Ordering::SeqCst);
        unsafe {
            let url = utf16("file:///C:/obs/page.html");
            let b = cef_browser_host_create_browser_sync(&info, client as *mut Vt<19> as *mut c_void, &url.0, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut()) as usize;
            assert_ne!(b, 0);
            let id = browser_id(b);
            // The browser's members: its host, its frame and the frame's URL.
            let call = |at: usize, names: &[&str], name: &str| -> usize {
                let f: unsafe extern "system" fn(usize) -> usize = std::mem::transmute(((at + BASE) as *const usize).add(slot(names, name)).read());
                f(at)
            };
            let host = call(b, vtables::BROWSER, "get_host");
            let frame = call(b, vtables::BROWSER, "get_main_frame");
            assert_eq!(call(host, vtables::BROWSER_HOST, "is_window_rendering_disabled"), 1);
            assert_eq!(call(host, vtables::BROWSER_HOST, "get_browser"), b);
            release(b as *mut CefBase);
            let url = call(frame, vtables::FRAME, "get_url") as *mut CefStringUtf16;
            assert_eq!(strings::to_string(url), "file:///C:/obs/page.html");
            strings::cef_string_userfree_utf16_free(url);
            // A member it does not do answers nothing, a double one 0.0.
            assert_eq!(call(host, vtables::BROWSER_HOST, "get_request_context"), 0);
            let zoom: unsafe extern "system" fn(usize) -> f64 = std::mem::transmute(((host + BASE) as *const usize).add(slot(vtables::BROWSER_HOST, "get_zoom_level")).read());
            assert_eq!(zoom(host), 0.0);
            let close: unsafe extern "system" fn(usize) -> i32 = std::mem::transmute(((host + BASE) as *const usize).add(slot(vtables::BROWSER_HOST, "try_close_browser")).read());
            assert_eq!(close(host), 1);
            assert_eq!(call(b, vtables::BROWSER, "is_valid"), 0, "closed");
            release(host as *mut CefBase);
            release(frame as *mut CefBase);
            release(b as *mut CefBase);
            assert_eq!(
                *HEARD.lock().unwrap(),
                [
                    format!("after_created {id}"),
                    "loading 1".to_string(),
                    "load_start".to_string(),
                    format!("load_error {ERR_NOT_IMPLEMENTED} file:///C:/obs/page.html"),
                    "loading 0".to_string(),
                    "do_close".to_string(),
                    "before_close".to_string(),
                ]
            );
        }
        // Every reference given to the app came back; the client's own went with the browser.
        assert_eq!(REFS.load(Ordering::SeqCst), refs_before - 1);
    }
}
