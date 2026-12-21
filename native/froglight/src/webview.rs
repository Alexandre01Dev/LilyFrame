//! The web view module (`lilyframe_webview.dll`, ABI `lfwv_*`: the platform's web view off screen, its pictures as
//! straight RGBA), loaded at run time from its Frog package (`frog add lilyframe.webview`):
//! `<iframe data-lily-webview>` and iframes at web addresses are shown by it, each picture a texture drawn in the
//! iframe's content box (`Host::frame_texture`), the pointer given to it (`Host::frame_pointer`). A view starts the
//! first time its iframe is drawn (before, nothing is spent). No .NET, no crate.

use std::collections::HashMap;
use std::ffi::{CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lilyframe_host::draw::Rect;
use lilyframe_host::page::Node;
use lilyframe_host::view::View;
use lilyframe_host::{Pointer, PointerKind};

const ABI: u32 = 1;
const POINTER_MOVE: u32 = 0;
const POINTER_DOWN: u32 = 1;
const POINTER_UP: u32 = 2;
const POINTER_WHEEL: u32 = 3;
const SHIFT: u32 = 1;

#[repr(C)]
struct Source {
    abi: u32,
    no_scrolling: u32,
    transparent: u32,
    reserved: u32,
    url: *const c_char,
    file: *const c_char,
    html: *const c_char,
    base_directory: *const c_char,
    root: *const c_char,
}

struct Api {
    new: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    load: unsafe extern "C" fn(*mut c_void, *const Source),
    resize: unsafe extern "C" fn(*mut c_void, i32, i32, f32),
    frame: unsafe extern "C" fn(*mut c_void, *mut u8, usize, *mut i32, *mut i32) -> i32,
    pointer: unsafe extern "C" fn(*mut c_void, u32, f32, f32, i32, f32, f32, u32, i32),
    animating: unsafe extern "C" fn(*mut c_void) -> u32,
    error: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    poll: unsafe extern "C" fn(*mut c_void, *mut Event) -> u32,
}

#[repr(C)]
struct Event {
    kind: u32,
    flag: u32,
    id: u64,
    text: *const c_char,
    length: usize,
}

const EVENT_NAVIGATED: u32 = 1;

/// What an iframe shows through the web view.
#[derive(Clone, Debug, PartialEq)]
pub enum FrameSource {
    /// A web address.
    Url(String),
    /// A file of the site, served from its folder (`root`).
    File { file: String, root: String },
    /// HTML given as text (srcdoc), its relative addresses from `base`, the site's folder (`root`) readable.
    Html { html: String, base: String, root: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameInfo {
    pub source: FrameSource,
    /// `scrolling="no"`: its viewport does not scroll.
    pub no_scrolling: bool,
}

struct Frame {
    view: *mut c_void,
    texture: u32,
    picture: (u32, u32),
    /// The size it was given (CSS pixels) and the scale's bits.
    size: (i32, i32, u32),
    /// Where it was drawn last (window coordinates): the pointer is placed against it.
    content: Rect,
    rgba: Vec<u8>,
    /// Its page has loaded (or failed to): input reaches a page, not the blank one before it.
    loaded: bool,
    /// When it was started: a capture waits for its first picture from then (`PENDING_AT_MOST`), not from the start of
    /// the program (a view a script adds late is waited for as long as the first ones).
    started: Instant,
}

/// How long a started view's page and first picture are waited for.
const PENDING_AT_MOST: Duration = Duration::from_secs(15);

/// The web views of a page: which iframes they show, and those started.
pub struct WebViews {
    api: Api,
    frames: HashMap<usize, FrameInfo>,
    live: HashMap<usize, Frame>,
}

/// The iframes of a page that the web view shows, by node: from each node's IFRAME record (bundle format 7, so a page
/// compiled again after its scripts added or re-pointed one gives them as they are now), as the C# host's
/// `LilyModules.HostFor` decides it: `data-lily-webview`, or a web address without a page of our own (no srcdoc, no file
/// of the site). Its source as the C# `LilyWebSource.FromIframe` takes it: the srcdoc, else the site's file, else the
/// address. An iframe of our own site without the attribute is not the web view's (FrogLight will show it natively).
/// `root` is the site's folder, `directory` the page's (a srcdoc's relative addresses start there).
pub fn frames_of(nodes: &[Node], root: &str, directory: &str) -> HashMap<usize, FrameInfo> {
    let mut out = HashMap::new();
    for (n, node) in nodes.iter().enumerate() {
        let Some(f) = node.iframe.as_deref() else { continue };
        let has_page = f.srcdoc.is_some() || f.file.is_some();
        if !(f.webview || (!has_page && f.url.is_some())) {
            continue;
        }
        let source = match (&f.srcdoc, &f.file, &f.url) {
            (Some(html), _, _) => FrameSource::Html { html: html.clone(), base: directory.to_string(), root: root.to_string() },
            (None, Some(file), _) => FrameSource::File { file: file.clone(), root: root.to_string() },
            (None, None, Some(url)) => FrameSource::Url(url.clone()),
            // A data-lily-webview naming nothing there: the web view's own blank page, as the C# host's.
            (None, None, None) => FrameSource::Url("about:blank".to_string()),
        };
        out.insert(n, FrameInfo { source, no_scrolling: f.no_scrolling });
    }
    out
}

/// Where each live view (by node) goes when the page's iframes change from `before` to `after`: its node again when it
/// shows the same thing there, else the first node left that shows what it showed (a script put something before its
/// iframe: its page is kept, unreloaded, as Edge keeps it), else none (it ends).
fn moves(before: &HashMap<usize, FrameInfo>, after: &HashMap<usize, FrameInfo>, live: &[usize]) -> Vec<(usize, Option<usize>)> {
    let mut live = live.to_vec();
    live.sort_unstable();
    let same = |n: usize, m: usize| before.get(&n).is_some_and(|info| after.get(&m) == Some(info));
    let stays: Vec<usize> = live.iter().copied().filter(|&n| same(n, n)).collect();
    let mut free: Vec<usize> = after.keys().copied().filter(|m| !stays.contains(m)).collect();
    free.sort_unstable();
    live.into_iter()
        .map(|n| {
            if stays.contains(&n) {
                return (n, Some(n));
            }
            let to = free.iter().position(|&m| same(n, m)).map(|i| free.remove(i));
            (n, to)
        })
        .collect()
}

/// The web views following the page: its iframes read again each time it is compiled again (a script added one, or
/// re-pointed it), the module loaded the first time one of them is the web view's (a page without one spends nothing).
pub struct Follow {
    /// The module, until it is loaded (or failed to).
    path: Option<PathBuf>,
    root: String,
    directory: String,
    /// The page read last (`View::page_serial`).
    serial: Option<u64>,
}

impl Follow {
    pub fn new(path: PathBuf, root: String, directory: String) -> Follow {
        Follow { path: Some(path), root, directory, serial: None }
    }

    /// The iframes the web view shows, when the page is not the one read last; `views` is loaded then if one of them is
    /// the web view's and the module is not loaded yet.
    pub fn frames(&mut self, view: &View, views: &mut Option<WebViews>) -> Option<HashMap<usize, FrameInfo>> {
        if self.serial == Some(view.page_serial) {
            return None;
        }
        self.serial = Some(view.page_serial);
        let frames = frames_of(&view.page.nodes, &self.root, &self.directory);
        if views.is_none()
            && !frames.is_empty()
            && let Some(path) = self.path.take()
        {
            match WebViews::load(&path) {
                Ok(v) => *views = Some(v),
                Err(why) => eprintln!("web view: {why}"),
            }
        }
        Some(frames)
    }
}

impl WebViews {
    /// The module at `path`, when it loads, speaks ABI 1 and finds a web view runtime here (WebView2: Edge's).
    pub fn load(path: &Path) -> Result<WebViews, String> {
        #[cfg(windows)]
        unsafe {
            use std::os::windows::ffi::OsStrExt;
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn LoadLibraryW(name: *const u16) -> *mut c_void;
                fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
            }
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let module = LoadLibraryW(wide.as_ptr());
            if module.is_null() {
                return Err(format!("the web view module did not load: {}", path.display()));
            }
            let sym = |name: &[u8]| {
                let p = GetProcAddress(module, name.as_ptr());
                (!p.is_null()).then_some(p).ok_or_else(|| format!("the web view module lacks {}", String::from_utf8_lossy(name)))
            };
            macro_rules! f {
                ($name:literal) => {
                    std::mem::transmute(sym(concat!($name, "\0").as_bytes())?)
                };
            }
            let abi_version: unsafe extern "C" fn() -> u32 = f!("lfwv_abi_version");
            let unavailable: unsafe extern "C" fn(*mut usize) -> *const c_char = f!("lfwv_unavailable");
            if abi_version() != ABI {
                return Err(format!("the web view module speaks ABI {}, FrogLight {ABI}", abi_version()));
            }
            let mut length = 0usize;
            let why = unavailable(&mut length);
            if !why.is_null() {
                return Err(String::from_utf8_lossy(std::slice::from_raw_parts(why.cast::<u8>(), length)).into_owned());
            }
            let api = Api {
                new: f!("lfwv_view_new"),
                free: f!("lfwv_view_free"),
                load: f!("lfwv_view_load"),
                resize: f!("lfwv_view_resize"),
                frame: f!("lfwv_view_frame"),
                pointer: f!("lfwv_view_pointer"),
                animating: f!("lfwv_view_animating"),
                error: f!("lfwv_view_error"),
                poll: f!("lfwv_view_poll"),
            };
            eprintln!("web view: the module from {}", path.display());
            Ok(WebViews { api, frames: HashMap::new(), live: HashMap::new() })
        }
        #[cfg(not(windows))]
        Err(format!("the web view module is loaded on Windows only so far: {}", path.display()))
    }

    /// The iframes it shows now (a page compiled again may give other nodes): views of iframes gone, or showing
    /// something else, end.
    /// A view whose iframe moved to another node (a script put something before it) but shows the same thing goes with
    /// it, unreloaded, as Edge keeps an iframe's page.
    pub fn set_frames(&mut self, frames: HashMap<usize, FrameInfo>, delete: &mut dyn FnMut(u32)) {
        let live: Vec<usize> = self.live.keys().copied().collect();
        let mut old = std::mem::take(&mut self.live);
        for (n, to) in moves(&self.frames, &frames, &live) {
            let Some(f) = old.remove(&n) else { continue };
            match to {
                Some(m) => {
                    self.live.insert(m, f);
                }
                None => self.end(f, delete),
            }
        }
        self.frames = frames;
    }

    fn end(&self, f: Frame, delete: &mut dyn FnMut(u32)) {
        if f.texture != 0 {
            delete(f.texture);
        }
        // SAFETY: a view of this module, freed once.
        unsafe { (self.api.free)(f.view) };
    }

    // A view, given its size before what it loads (as the life cycle's CREATE: new, resize, load).
    fn start(&self, info: &FrameInfo, size: (i32, i32), scale: f32) -> *mut c_void {
        // SAFETY: the strings live through the calls; the module copies what it keeps.
        unsafe {
            let view = (self.api.new)(std::ptr::null());
            (self.api.resize)(view, size.0, size.1, scale);
            let text = |s: &str| CString::new(s.replace('\0', "")).unwrap_or_default();
            let (url, file, html, base, root) = match &info.source {
                FrameSource::Url(u) => (Some(text(u)), None, None, None, None),
                FrameSource::File { file, root } => (None, Some(text(file)), None, None, Some(text(root))),
                FrameSource::Html { html, base, root } => (None, None, Some(text(html)), Some(text(base)), Some(text(root))),
            };
            let ptr = |s: &Option<CString>| s.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
            let source = Source {
                abi: ABI,
                no_scrolling: info.no_scrolling as u32,
                transparent: 1,
                reserved: 0,
                url: ptr(&url),
                file: ptr(&file),
                html: ptr(&html),
                base_directory: ptr(&base),
                root: ptr(&root),
            };
            (self.api.load)(view, &source);
            view
        }
    }

    /// The iframe's newest picture as a texture, for its content box: its view started the first time, resized when the
    /// box or the density changes, a new picture uploaded when one came. `None` when it shows nothing yet.
    pub fn texture(
        &mut self,
        node: usize,
        content: Rect,
        scale: f32,
        upload: &mut dyn FnMut(u32, u32, &[u8]) -> u32,
        delete: &mut dyn FnMut(u32),
    ) -> Option<(u32, u32, u32)> {
        let info = self.frames.get(&node)?.clone();
        let size = (content.w.round().max(1.0) as i32, content.h.round().max(1.0) as i32, scale.to_bits());
        if !self.live.contains_key(&node) {
            let view = self.start(&info, (size.0, size.1), scale);
            self.live.insert(
                node,
                Frame { view, texture: 0, picture: (0, 0), size, content, rgba: Vec::new(), loaded: false, started: Instant::now() },
            );
        }
        let api = &self.api;
        let f = self.live.get_mut(&node)?;
        f.content = content;
        // Its events, read as they come (a navigation that failed is said).
        let mut event = Event { kind: 0, flag: 0, id: 0, text: std::ptr::null(), length: 0 };
        // SAFETY: a live view; the text lives until the next poll.
        while unsafe { (api.poll)(f.view, &mut event) } == 1 {
            if event.kind == EVENT_NAVIGATED {
                f.loaded = true;
            }
            if event.kind == EVENT_NAVIGATED && event.flag == 0 {
                let text = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(event.text.cast::<u8>(), event.length)) };
                eprintln!("web view: {text} did not load");
            }
        }
        if size != f.size {
            f.size = size;
            // SAFETY: a live view.
            unsafe { (api.resize)(f.view, size.0, size.1, scale) };
        }
        let (mut w, mut h) = (0i32, 0i32);
        // SAFETY: the buffer is `rgba.len()` bytes; -1 says how large it must be.
        let mut got = unsafe { (api.frame)(f.view, f.rgba.as_mut_ptr(), f.rgba.len(), &mut w, &mut h) };
        if got < 0 && w > 0 && h > 0 {
            f.rgba.resize(w as usize * h as usize * 4, 0);
            got = unsafe { (api.frame)(f.view, f.rgba.as_mut_ptr(), f.rgba.len(), &mut w, &mut h) };
        }
        if got == 1 && w > 0 && h > 0 {
            if f.texture != 0 {
                delete(f.texture);
            }
            f.texture = upload(w as u32, h as u32, &f.rgba[..w as usize * h as usize * 4]);
            f.picture = (w as u32, h as u32);
        }
        if f.texture == 0 {
            let mut length = 0usize;
            // SAFETY: as above; the text lives until the next call on the view.
            let why = unsafe { (api.error)(f.view, &mut length) };
            if !why.is_null() {
                let text = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(why.cast::<u8>(), length)) };
                eprintln!("web view: {text}");
            }
            return None;
        }
        Some((f.texture, f.picture.0, f.picture.1))
    }

    /// The pointer over an iframe it shows: given to its view in CSS pixels from its content box (a wheel notch is 100
    /// px, as Chromium scrolls one on Windows); true when it took it.
    pub fn pointer(&mut self, node: usize, e: &Pointer) -> bool {
        let Some(f) = self.live.get(&node) else { return false };
        let (x, y) = (e.x - f.content.x, e.y - f.content.y);
        if x < 0.0 || y < 0.0 || x > f.content.w || y > f.content.h {
            return false;
        }
        let mods = if e.shift { SHIFT } else { 0 };
        let (kind, wheel) = match e.kind {
            PointerKind::Move => (POINTER_MOVE, 0.0),
            PointerKind::Down => (POINTER_DOWN, 0.0),
            PointerKind::Up => (POINTER_UP, 0.0),
            PointerKind::Scroll => (POINTER_WHEEL, e.notches * 100.0),
            PointerKind::Pixels => (POINTER_WHEEL, e.notches),
        };
        // SAFETY: a live view.
        unsafe { (self.api.pointer)(f.view, kind, x, y, e.button as i32, 0.0, wheel, mods, 1) };
        true
    }

    /// Whether a view started has not loaded its page or shows no picture yet, for at most `PENDING_AT_MOST` from its
    /// start (a capture and scripted input wait).
    pub fn pending(&self) -> bool {
        self.live.values().any(|f| (f.texture == 0 || !f.loaded) && f.started.elapsed() < PENDING_AT_MOST)
    }

    /// Whether pictures may still come (a load, a resize or input lately): frames keep being drawn.
    pub fn animating(&self) -> bool {
        // SAFETY: live views.
        self.live.values().any(|f| unsafe { (self.api.animating)(f.view) } != 0)
    }

    /// Ends every view (their browser processes end shortly after).
    pub fn close(&mut self, delete: &mut dyn FnMut(u32)) {
        for (_, f) in std::mem::take(&mut self.live) {
            self.end(f, delete);
        }
    }
}

// ---- The system's web view in the window itself. ----

/// A process as the module reads it (`lfwv_process`).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Process {
    kind: u32,
    pid: i32,
    memory: u64,
    cpu_ns: u64,
}

struct SystemApi {
    new_in: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    appearance: unsafe extern "C" fn(*mut c_void, u32),
    free: unsafe extern "C" fn(*mut c_void),
    set_wake: unsafe extern "C" fn(*mut c_void, Option<unsafe extern "C" fn(usize)>, usize),
    load: unsafe extern "C" fn(*mut c_void, *const Source),
    revisit: unsafe extern "C" fn(*mut c_void, *const c_char),
    place: unsafe extern "C" fn(*mut c_void, f64, f64, f64, f64, u32),
    reload: unsafe extern "C" fn(*mut c_void),
    back: unsafe extern "C" fn(*mut c_void),
    forward: unsafe extern "C" fn(*mut c_void),
    execute: unsafe extern "C" fn(*mut c_void, u64, *const c_char),
    processes: unsafe extern "C" fn(*mut c_void, *mut Process, u32) -> u32,
    usage: unsafe extern "C" fn(i32, *mut Process) -> u32,
    error: unsafe extern "C" fn(*mut c_void, *mut usize) -> *const c_char,
    poll: unsafe extern "C" fn(*mut c_void, *mut Event) -> u32,
}

impl SystemApi {
    #[cfg(target_os = "macos")]
    fn load() -> Result<SystemApi, String> {
        unsafe extern "C" {
            fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
            fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
        }
        let file = lilyframe_host::project::library_file("lilyframe_webview");
        let path = std::env::var_os("FROG_WEBVIEW")
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| Some(std::env::current_exe().ok()?.parent()?.join(&file)))
            .filter(|p| p.is_file())
            .ok_or_else(|| format!("{file} is not beside FrogLight"))?;
        let name = CString::new(path.to_string_lossy().into_owned()).map_err(|e| e.to_string())?;
        // SAFETY: the module's own functions, of the types its header gives (checked by its ABI's number), kept loaded.
        unsafe {
            let library = dlopen(name.as_ptr(), 2 /* RTLD_NOW */);
            if library.is_null() {
                return Err(format!("the web view module did not load: {}", path.display()));
            }
            macro_rules! f {
                ($name:literal) => {{
                    let p = dlsym(library, $name.as_ptr());
                    if p.is_null() {
                        return Err(format!("the web view module lacks {}", $name.to_string_lossy()));
                    }
                    std::mem::transmute(p)
                }};
            }
            let abi_version: unsafe extern "C" fn() -> u32 = f!(c"lfwv_abi_version");
            if abi_version() != ABI {
                return Err(format!("the web view module speaks ABI {}, FrogLight {ABI}", abi_version()));
            }
            Ok(SystemApi {
                new_in: f!(c"lfwv_view_new_in_window"),
                appearance: f!(c"lfwv_view_set_appearance"),
                free: f!(c"lfwv_view_free"),
                set_wake: f!(c"lfwv_view_set_wake"),
                load: f!(c"lfwv_view_load"),
                revisit: f!(c"lfwv_view_revisit"),
                place: f!(c"lfwv_view_place"),
                reload: f!(c"lfwv_view_reload"),
                back: f!(c"lfwv_view_back"),
                forward: f!(c"lfwv_view_forward"),
                execute: f!(c"lfwv_view_execute"),
                processes: f!(c"lfwv_view_processes"),
                usage: f!(c"lfwv_process_usage"),
                error: f!(c"lfwv_view_error"),
                poll: f!(c"lfwv_view_poll"),
            })
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn load() -> Result<SystemApi, String> {
        Err("no system web view in a window on this platform yet".into())
    }
}

unsafe extern "C" fn wake_loop(_user: usize) {
    crate::js::wake();
}

/// The system's own web view (macOS: WKWebView) in this window, over a rectangle the main process gives: what Unbound
/// Browser compares FrogLight with. Asked with the window command `webview` (`do`: open, place, load, revisit, reload,
/// back, forward, eval, processes, appearance, close), its answers and what happens there as the event `webview` (`kind`).
/// Nothing is loaded nor started before `open`, which says its pages' `languages` (an Accept-Language header; none: the
/// system's); `appearance` (system, light, dark) shows at once; `close` ends its processes.
pub struct SystemView {
    api: SystemApi,
    view: *mut c_void,
}

impl SystemView {
    /// Carries out a command; what is to be told the main process at once. `window`: the NSWindow, null elsewhere.
    pub fn command(slot: &mut Option<SystemView>, text: &str, window: *mut c_void) -> Option<String> {
        use lilyframe_host::json::{self, Json};
        let cmd = json::parse(text)?;
        let string = |k: &str| cmd.get(k).and_then(Json::str).unwrap_or("");
        let what = string("do");
        if what == "open" && slot.is_none() {
            let opened = SystemApi::load().and_then(|api| {
                // SAFETY: the window outlives the view (`main` drops it first), on its own thread.
                let languages = CString::new(string("languages").replace('\0', "")).unwrap_or_default();
                let view = unsafe { (api.new_in)(window, languages.as_ptr()) };
                let v = SystemView { api, view };
                match v.error() {
                    Some(why) => Err(why),
                    None => Ok(v),
                }
            });
            match opened {
                Ok(v) => {
                    // SAFETY: a wake callable from any thread.
                    unsafe { (v.api.set_wake)(v.view, Some(wake_loop), 0) };
                    *slot = Some(v);
                }
                Err(why) => return Some(said("unavailable", &format!(",\"error\":{}", json::quote(&why)))),
            }
        }
        if what == "close" {
            *slot = None;
            return Some(said("closed", ""));
        }
        let v = slot.as_ref()?;
        let c = |s: &str| CString::new(s.replace('\0', "")).unwrap_or_default();
        let number = |k: &str| cmd.get(k).and_then(Json::num).filter(|n| n.is_finite()).unwrap_or(0.0);
        // SAFETY (each call): a live view, on the window's thread; the module copies the strings.
        unsafe {
            match what {
                "appearance" => (v.api.appearance)(v.view, ["system", "light", "dark"].iter().position(|a| *a == string("appearance")).unwrap_or(0) as u32),
                "open" | "place" => {
                    let visible = cmd.get("visible").and_then(Json::boolean).unwrap_or(false);
                    (v.api.place)(v.view, number("x"), number("y"), number("width"), number("height"), visible as u32);
                    return (what == "open").then(|| said("opened", ""));
                }
                "load" => {
                    let url = c(string("url"));
                    let none = std::ptr::null();
                    let source = Source { abi: ABI, no_scrolling: 0, transparent: 0, reserved: 0, url: url.as_ptr(), file: none, html: none, base_directory: none, root: none };
                    (v.api.load)(v.view, &source);
                }
                "revisit" => (v.api.revisit)(v.view, c(string("url")).as_ptr()),
                "reload" => (v.api.reload)(v.view),
                "back" => (v.api.back)(v.view),
                "forward" => (v.api.forward)(v.view),
                "eval" => (v.api.execute)(v.view, number("id") as u64, c(string("code")).as_ptr()),
                // (`pid`: FrogLight's process for the page beside, read by the same call.)
                "processes" => {
                    let mut all = [Process::default(); 4];
                    let n = (v.api.processes)(v.view, all.as_mut_ptr(), 3) as usize;
                    let own = (v.api.usage)(number("pid") as i32, &mut all[n]) as usize;
                    let list: Vec<String> = all[..n + own]
                        .iter()
                        .map(|p| format!("{{\"kind\":{},\"pid\":{},\"memory\":{},\"cpu\":{}}}", p.kind, p.pid, p.memory, p.cpu_ns as f64 / 1e6))
                        .collect();
                    return Some(said("processes", &format!(",\"id\":{},\"list\":[{}]", number("id"), list.join(","))));
                }
                _ => {}
            }
        }
        None
    }

    fn error(&self) -> Option<String> {
        let mut length = 0usize;
        // SAFETY: the text lives until the next call on the view.
        unsafe {
            let why = (self.api.error)(self.view, &mut length);
            (!why.is_null()).then(|| String::from_utf8_lossy(std::slice::from_raw_parts(why.cast::<u8>(), length)).into_owned())
        }
    }

    /// What happened there since last asked, for the main process. What comes of the page is quoted, never put in as it is.
    pub fn events(&self) -> Vec<String> {
        use lilyframe_host::json::quote;
        let mut out = Vec::new();
        let mut event = Event { kind: 0, flag: 0, id: 0, text: std::ptr::null(), length: 0 };
        // SAFETY: a live view; the text lives until the next poll.
        while unsafe { (self.api.poll)(self.view, &mut event) } == 1 {
            let text = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(event.text.cast::<u8>(), event.length)) };
            let address = |kind: &str| said(kind, &format!(",\"url\":{}", quote(&text)));
            out.push(match event.kind {
                EVENT_NAVIGATED => address(if event.flag != 0 { "finished" } else { "failed" }),
                2 => said("title", &format!(",\"title\":{}", quote(&text))),
                4 => said("result", &format!(",\"id\":{},\"ok\":{},\"json\":{}", event.id, event.flag != 0, quote(&text))),
                6 => said("history", &format!(",\"back\":{},\"forward\":{}", event.flag & 1 != 0, event.flag & 2 != 0)),
                7 => address("started"),
                8 => address("committed"),
                9 => address("link"),
                _ => continue,
            });
        }
        out
    }
}

fn said(kind: &str, more: &str) -> String {
    format!("{{\"ev\":\"webview\",\"kind\":\"{kind}\"{more}}}")
}

impl Drop for SystemView {
    fn drop(&mut self) {
        // SAFETY: a view of this module, freed once.
        unsafe { (self.api.free)(self.view) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_view_is_not_there_before_it_is_opened_and_without_a_window_says_why() {
        let mut slot = None;
        let none = std::ptr::null_mut();
        for text in ["", "{}", r#"{"op":"webview","do":"load","url":"https://a/"}"#, r#"{"do":"eval","id":1,"code":"1"}"#] {
            assert_eq!(SystemView::command(&mut slot, text, none), None, "{text}");
        }
        let answer = SystemView::command(&mut slot, r#"{"do":"open"}"#, none).unwrap();
        assert!(slot.is_none() && answer.starts_with(r#"{"ev":"webview","kind":"unavailable","error":""#), "{answer}");
        assert!(lilyframe_host::json::parse(&answer).is_some());
        assert_eq!(SystemView::command(&mut slot, r#"{"do":"close"}"#, none).as_deref(), Some(r#"{"ev":"webview","kind":"closed"}"#));
    }

    #[test]
    fn the_web_view_takes_marked_iframes_and_web_addresses_not_our_own_pages() {
        use lilyframe_host::page::Iframe;
        let s = |v: &str| Some(v.to_string());
        let iframe = |f: Iframe| {
            let mut node = Node::default();
            node.iframe = Some(Box::new(f));
            node
        };
        let nodes = vec![
            Node::default(),
            iframe(Iframe { source: s("https://example.com/"), url: s("https://example.com/"), ..Default::default() }),
            iframe(Iframe { source: s("page.html"), file: s("C:/site/page.html"), ..Default::default() }),
            iframe(Iframe {
                source: s("/docs/a.html"),
                file: s("C:/site/docs/a.html"),
                webview: true,
                no_scrolling: true,
                ..Default::default()
            }),
            iframe(Iframe { srcdoc: s("<p>x"), webview: true, ..Default::default() }),
            iframe(Iframe { srcdoc: s("<p>ours"), ..Default::default() }),
            // A web address with a srcdoc: the srcdoc is our own page, shown natively.
            iframe(Iframe { srcdoc: s("<p>ours too"), url: s("https://example.com/"), ..Default::default() }),
            iframe(Iframe { webview: true, ..Default::default() }),
        ];
        let frames = frames_of(&nodes, "C:/site", "C:/site/sub");
        assert_eq!(frames.get(&1), Some(&FrameInfo { source: FrameSource::Url("https://example.com/".into()), no_scrolling: false }));
        assert!(!frames.contains_key(&2), "a page of our own site is not the web view's");
        let file = &frames[&3];
        assert!(file.no_scrolling);
        assert!(matches!(&file.source, FrameSource::File { file, root } if file == "C:/site/docs/a.html" && root == "C:/site"));
        assert!(matches!(&frames[&4].source, FrameSource::Html { html, base, root } if html == "<p>x" && base == "C:/site/sub" && root == "C:/site"));
        assert!(!frames.contains_key(&5));
        assert!(!frames.contains_key(&6));
        assert_eq!(frames[&7].source, FrameSource::Url("about:blank".into()));
        assert_eq!(frames.len(), 4);
    }

    #[test]
    fn a_view_follows_its_iframe_to_another_node_and_ends_when_it_is_re_pointed_or_removed() {
        let url = |u: &str| FrameInfo { source: FrameSource::Url(u.into()), no_scrolling: false };
        let before = HashMap::from([(3, url("https://a/")), (5, url("https://b/")), (8, url("https://c/")), (9, url("https://d/"))]);
        // A node put before them all (each one node further), b re-pointed, d removed, e added.
        let after = HashMap::from([(4, url("https://a/")), (6, url("https://b2/")), (9, url("https://c/")), (12, url("https://e/"))]);
        let mut m = moves(&before, &after, &[9, 3, 5, 8]);
        m.sort_unstable();
        assert_eq!(m, vec![(3, Some(4)), (5, None), (8, Some(9)), (9, None)]);
        // Nothing changed: every view stays.
        assert_eq!(moves(&before, &before, &[3, 5]), vec![(3, Some(3)), (5, Some(5))]);
    }
}

impl Drop for WebViews {
    /// Its views end with it (their browser processes too); the engine takes its textures along at exit.
    fn drop(&mut self) {
        self.close(&mut |_| {});
    }
}
