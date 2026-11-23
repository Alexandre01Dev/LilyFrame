//! The web view module (`lilyframe_webview.dll`, ABI `lfwv_*`: the platform's web view off screen, its pictures as
//! straight RGBA), loaded at run time from its Frog package (`frog add lilyframe_webview`) as on the C# host:
//! `<iframe data-lily-webview>` and iframes at web addresses are shown by it, each picture a texture drawn in the
//! iframe's content box (`Host::frame_texture`), the pointer given to it (`Host::frame_pointer`). A view starts the
//! first time its iframe is drawn (before, nothing is spent). No .NET, no crate.

use std::collections::HashMap;
use std::ffi::{CString, c_char, c_void};
use std::path::Path;

use lilyframe_host::draw::Rect;
use lilyframe_host::json::{self, Json};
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
    /// HTML given as text (srcdoc), its relative addresses from `base`.
    Html { html: String, base: String },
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
}

/// The web views of a page: which iframes they show, and those started.
pub struct WebViews {
    api: Api,
    frames: HashMap<usize, FrameInfo>,
    live: HashMap<usize, Frame>,
}

/// The iframes of a page that the web view shows, by node: from the page's DOM (`DOMS`: its NODE tree and each element's
/// node), as the C# host's `LilyModules.HostFor` decides it: `data-lily-webview` (its src as a site file or a web
/// address, its srcdoc as HTML), or a src at a web address. An iframe of our own site without the attribute is not the web
/// view's (FrogLight will show it natively). `site` is the site's folder.
pub fn frames_of(document: &str, map: &[(i32, i32)], site: &str) -> HashMap<usize, FrameInfo> {
    let node_of: HashMap<i64, usize> = map.iter().filter(|(_, n)| *n >= 0).map(|&(e, n)| (e as i64, n as usize)).collect();
    let mut out = HashMap::new();
    let Some(tree) = json::parse(document) else { return out };
    let mut stack = vec![&tree];
    while let Some(n) = stack.pop() {
        stack.extend(n.get("c").map(Json::array).unwrap_or(&[]));
        if n.get("t").and_then(Json::str) != Some("iframe") {
            continue;
        }
        let attr = |name: &str| n.get("a").and_then(|a| a.get(name)).and_then(Json::str);
        let web_view = n.get("a").and_then(|a| a.get("data-lily-webview")).is_some();
        let src = attr("src").map(str::trim).filter(|s| !s.is_empty());
        let at_web = |s: &str| s.starts_with("http://") || s.starts_with("https://");
        let source = match (web_view, attr("srcdoc"), src) {
            (true, Some(html), _) => FrameSource::Html { html: html.to_string(), base: site.to_string() },
            (_, None, Some(s)) if at_web(s) => FrameSource::Url(s.to_string()),
            (true, None, Some(s)) => {
                FrameSource::File { file: Path::new(site).join(s.trim_start_matches('/')).to_string_lossy().into_owned(), root: site.to_string() }
            }
            _ => continue,
        };
        let Some(&node) = n.get("i").and_then(Json::int).and_then(|i| node_of.get(&i)) else { continue };
        let no_scrolling = attr("scrolling").is_some_and(|s| s.eq_ignore_ascii_case("no"));
        out.insert(node, FrameInfo { source, no_scrolling });
    }
    out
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
    pub fn set_frames(&mut self, frames: HashMap<usize, FrameInfo>, delete: &mut dyn FnMut(u32)) {
        let stale: Vec<usize> = self.live.keys().copied().filter(|n| frames.get(n) != self.frames.get(n)).collect();
        for n in stale {
            if let Some(f) = self.live.remove(&n) {
                self.end(f, delete);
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
                FrameSource::Html { html, base } => (None, None, Some(text(html)), Some(text(base)), Some(text(base))),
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
            self.live.insert(node, Frame { view, texture: 0, picture: (0, 0), size, content, rgba: Vec::new(), loaded: false });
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
        };
        // SAFETY: a live view.
        unsafe { (self.api.pointer)(f.view, kind, x, y, e.button as i32, 0.0, wheel, mods, 1) };
        true
    }

    /// Whether a view started has not loaded its page or shows no picture yet (a capture and scripted input wait).
    pub fn pending(&self) -> bool {
        self.live.values().any(|f| f.texture == 0 || !f.loaded)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_web_view_takes_marked_iframes_and_web_addresses_not_our_own_pages() {
        let document = r##"{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
            {"i":3,"t":"iframe","a":{"src":"https://example.com/"}},
            {"i":4,"t":"iframe","a":{"src":"page.html"}},
            {"i":5,"t":"iframe","a":{"src":"/docs/a.html","data-lily-webview":"","scrolling":"NO"}},
            {"i":6,"t":"iframe","a":{"srcdoc":"<p>x","data-lily-webview":""}},
            {"i":7,"t":"iframe","a":{"srcdoc":"<p>ours"}}]}]}]}"##;
        let map = [(3, 10), (4, 11), (5, 12), (6, 13), (7, 14)];
        let frames = frames_of(document, &map, "C:/site");
        assert_eq!(frames.get(&10), Some(&FrameInfo { source: FrameSource::Url("https://example.com/".into()), no_scrolling: false }));
        assert!(!frames.contains_key(&11), "a page of our own site is not the web view's");
        let file = &frames[&12];
        assert!(file.no_scrolling);
        assert!(matches!(&file.source, FrameSource::File { file, root } if file.ends_with("a.html") && root == "C:/site"));
        assert!(matches!(&frames[&13].source, FrameSource::Html { html, .. } if html == "<p>x"));
        assert!(!frames.contains_key(&14));
        assert_eq!(frames.len(), 3);
    }
}

impl Drop for WebViews {
    /// Its views end with it (their browser processes too); the engine takes its textures along at exit.
    fn drop(&mut self) {
        self.close(&mut |_| {});
    }
}
