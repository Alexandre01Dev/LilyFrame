//! A WKWebView shown in a window of the host's (`lfwv_view_new_in_window`), beside what the host draws there itself: Unbound
//! Browser's comparison with the system's WebKit. Not a page of the host's: it shows web addresses only, keeps nothing
//! (a data store of its own, not persistent), names itself as WebKit does, and its page reaches nothing here. The host's
//! scripts run in a world the page does not see, and answer by their result alone.
//!
//! Everything here runs on the main thread, the window's.

#![allow(unused_unsafe)] // (`send!` is its own unsafe block, called inside others.)

use crate::view::*;
use crate::wkwebview::*;
use std::ffi::CStr;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// NSWindowAbove; the width and the height following the window's while it is resized (until the next `place`).
const ABOVE: isize = 1;
const SIZABLE: usize = 2 | 16;
/// WKNavigationTypeLinkActivated; NSURLErrorCancelled; WebKit's "frame load interrupted" (a policy that said no).
const LINK: isize = 0;
const CANCELLED: isize = -999;
const INTERRUPTED: isize = 102;

struct Side {
    shared: Arc<Shared>,
    window: P,
    view: P,
    store: P,
    delegate: P,
    /// The address asked for last: what a failure before any answer is about.
    asked: String,
    /// The Accept-Language of the host's own pages, sent as it is with each page asked for; a language alone, or nothing,
    /// for WebKit to write it.
    languages: String,
}

#[derive(Clone, Copy)]
struct Handle(*mut Side);
unsafe impl Send for Handle {}

pub struct Placed {
    side: Handle,
}

fn delegate_class(m: &'static Mac) -> P {
    static CLASS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *CLASS.get_or_init(|| {
        m.new_delegate_class(c"LilyFramePlacedWebViewDelegate", &[
            (c"webView:didStartProvisionalNavigation:", started as P, c"v@:@@"),
            (c"webView:didCommitNavigation:", committed as P, c"v@:@@"),
            (c"webView:didFinishNavigation:", finished as P, c"v@:@@"),
            (c"webView:didFailNavigation:withError:", failed as P, c"v@:@@@"),
            (c"webView:didFailProvisionalNavigation:withError:", failed as P, c"v@:@@@"),
            (c"webView:decidePolicyForNavigationAction:decisionHandler:", decide as P, c"v@:@@@?"),
            (c"webViewWebContentProcessDidTerminate:", ended as P, c"v@:@"),
        ]) as usize
    }) as P
}

impl Placed {
    /// A view in the NSWindow `window`, hidden until it is placed. Called on the main thread.
    pub fn start(shared: Arc<Shared>, window: P, languages: &str) -> Result<Placed, String> {
        let m = mac()?;
        if window.is_null() {
            return Err("no window to show a web view in".into());
        }
        let class = delegate_class(m);
        unsafe {
            let side = Box::into_raw(Box::new(Side { shared, window, view: null_mut(), store: null_mut(), delegate: null_mut(), asked: String::new(), languages: languages.to_string() }));
            let s = &mut *side;
            let configuration = send!(m, fn() -> P, send!(m, fn() -> P, class_named(m, c"WKWebViewConfiguration"), c"alloc"), c"init");
            // (No page process started ahead of a need: it would serve nobody, and outlive the view.)
            let options = class_named(m, c"_WKProcessPoolConfiguration");
            if !options.is_null() {
                let options = send!(m, fn() -> P, send!(m, fn() -> P, options, c"alloc"), c"init");
                let pool = send!(m, fn() -> P, class_named(m, c"WKProcessPool"), c"alloc");
                if responds(m, options, c"setPrewarmsProcessesAutomatically:") && responds(m, pool, c"_initWithConfiguration:") {
                    send!(m, fn(i8) -> (), options, c"setPrewarmsProcessesAutomatically:", 0);
                    speak(options, &tags(languages));
                    let pool = send!(m, fn(P) -> P, pool, c"_initWithConfiguration:", options);
                    send!(m, fn(P) -> (), configuration, c"setProcessPool:", pool);
                    send!(m, fn() -> (), pool, c"release");
                }
                send!(m, fn() -> (), options, c"release");
            }
            s.store = send!(m, fn() -> P, send!(m, fn() -> P, class_named(m, c"WKWebsiteDataStore"), c"nonPersistentDataStore"), c"retain");
            send!(m, fn(P) -> (), configuration, c"setWebsiteDataStore:", s.store);
            s.delegate = send!(m, fn() -> P, send!(m, fn() -> P, class, c"alloc"), c"init");
            m.set_lily(s.delegate, class, side as P);
            let alloc = send!(m, fn() -> P, class_named(m, c"WKWebView"), c"alloc");
            s.view = send!(m, fn(CGRect, P) -> P, alloc, c"initWithFrame:configuration:", rect(0.0, 0.0, 300.0, 150.0), configuration);
            send!(m, fn() -> (), configuration, c"release");
            send!(m, fn(P) -> (), s.view, c"setNavigationDelegate:", s.delegate);
            send!(m, fn(i8) -> (), s.view, c"setAllowsBackForwardNavigationGestures:", 0);
            send!(m, fn(usize) -> (), s.view, c"setAutoresizingMask:", SIZABLE);
            send!(m, fn(i8) -> (), s.view, c"setHidden:", 1);
            // (Beside the window's content view, over it: that one is the host's, its layer drawn into directly.)
            let content = send!(m, fn() -> P, window, c"contentView");
            let frame = send!(m, fn() -> P, content, c"superview");
            send!(m, fn(P, isize, P) -> (), if frame.is_null() { content } else { frame }, c"addSubview:positioned:relativeTo:", s.view, ABOVE, if frame.is_null() { null_mut() } else { content });
            OPEN.fetch_add(1, Ordering::Relaxed);
            Ok(Placed { side: Handle(side) })
        }
    }

    fn side(&mut self) -> (&'static Mac, &mut Side) {
        // (A view was made: the frameworks are loaded; the side lives as long as this.)
        (mac().expect("WebKit is loaded"), unsafe { &mut *self.side.0 })
    }

    fn load_address(&mut self, url: &str) {
        let (m, s) = self.side();
        s.asked = url.to_string();
        unsafe {
            let address = send!(m, fn(P) -> P, class_named(m, c"NSURL"), c"URLWithString:", ns_string(m, url));
            if address.is_null() || !web(url) {
                s.shared.push(Event::Navigated { address: url.to_string(), ok: false });
                return;
            }
            let request = send!(m, fn(P) -> P, class_named(m, c"NSMutableURLRequest"), c"requestWithURL:", address);
            // (WebKit would say the usual form of a language, fr-FR for fr-BE.)
            if !tags(&s.languages).is_empty() {
                send!(m, fn(P, P) -> (), request, c"setValue:forHTTPHeaderField:", ns_string(m, &s.languages), ns_string(m, "Accept-Language"));
            }
            send!(m, fn(P) -> P, s.view, c"loadRequest:", request);
        }
    }
}

/// The languages of an Accept-Language value, without their weights: `fr-FR,fr;q=0.9` is fr-FR, fr.
fn tags(accept: &str) -> Vec<&str> {
    let tag = |t: &&str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    accept.split(',').map(|t| t.split(';').next().unwrap_or("").trim()).filter(tag).collect()
}

/// Gives a process pool's options its pages' languages (navigator.language, and what they ask sites for), by WebKit's
/// own C functions, the only ones to say it for one view; WebKit keeps the system's where they are not there.
unsafe fn speak(options: P, languages: &[&str]) {
    unsafe extern "C" {
        fn dlsym(library: P, name: *const std::ffi::c_char) -> P;
    }
    // (RTLD_DEFAULT: WebKit is loaded.)
    let f = |name: &CStr| unsafe { dlsym(-2isize as P, name.as_ptr()) };
    let (text, list, set, release) = (f(c"WKStringCreateWithUTF8CString"), f(c"WKArrayCreateAdoptingValues"), f(c"WKContextConfigurationSetOverrideLanguages"), f(c"WKRelease"));
    if languages.is_empty() || [text, list, set, release].iter().any(|f| f.is_null()) {
        return;
    }
    unsafe {
        let text: unsafe extern "C" fn(*const std::ffi::c_char) -> P = std::mem::transmute(text);
        let list: unsafe extern "C" fn(*mut P, usize) -> P = std::mem::transmute(list);
        let set: unsafe extern "C" fn(P, P) = std::mem::transmute(set);
        let release: unsafe extern "C" fn(P) = std::mem::transmute(release);
        let mut all: Vec<P> = languages.iter().filter_map(|t| std::ffi::CString::new(*t).ok()).map(|t| text(t.as_ptr())).collect();
        let all = list(all.as_mut_ptr(), all.len());
        set(options, all);
        release(all);
    }
}

/// An address of the web: nothing else is shown here.
fn web(url: &str) -> bool {
    let start = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    start.starts_with("http://") || start.starts_with("https://")
}

fn page_of(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

unsafe fn address_of(m: &Mac, url: P) -> String {
    if url.is_null() { String::new() } else { unsafe { string_of(m, send!(m, fn() -> P, url, c"absoluteString")) } }
}

unsafe fn side_of<'a>(delegate: P) -> Option<(&'static Mac, &'a mut Side)> {
    let m = mac().ok()?;
    let side = m.lily(delegate, delegate_class(m)) as *mut Side;
    unsafe { side.as_mut() }.map(|s| (m, s))
}

unsafe fn address(m: &Mac, view: P) -> String {
    unsafe { address_of(m, send!(m, fn() -> P, view, c"URL")) }
}

unsafe fn say_history(m: &Mac, s: &Side) {
    let back = send!(m, fn() -> i8, s.view, c"canGoBack") != 0;
    let forward = send!(m, fn() -> i8, s.view, c"canGoForward") != 0;
    s.shared.push(Event::History { back, forward });
}

unsafe extern "C" fn started(this: P, _cmd: P, view: P, _navigation: P) {
    let Some((m, s)) = (unsafe { side_of(this) }) else { return };
    s.asked = unsafe { address(m, view) };
    s.shared.push(Event::Started(s.asked.clone()));
}

unsafe extern "C" fn committed(this: P, _cmd: P, view: P, _navigation: P) {
    let Some((m, s)) = (unsafe { side_of(this) }) else { return };
    s.shared.push(Event::Committed(unsafe { address(m, view) }));
    unsafe { say_history(m, s) };
}

unsafe extern "C" fn finished(this: P, _cmd: P, view: P, _navigation: P) {
    let Some((m, s)) = (unsafe { side_of(this) }) else { return };
    s.shared.push(Event::Navigated { address: unsafe { address(m, view) }, ok: true });
    s.shared.push(Event::Title(unsafe { string_of(m, send!(m, fn() -> P, view, c"title")) }));
    unsafe { say_history(m, s) };
}

unsafe extern "C" fn failed(this: P, _cmd: P, _view: P, _navigation: P, error: P) {
    let Some((m, s)) = (unsafe { side_of(this) }) else { return };
    // (One given up for the next one, or that `decide` refused, is no failure.)
    if matches!(send!(m, fn() -> isize, error, c"code"), CANCELLED | INTERRUPTED) {
        return;
    }
    s.shared.push(Event::Navigated { address: s.asked.clone(), ok: false });
}

unsafe extern "C" fn ended(this: P, _cmd: P, _view: P) {
    let Some((_, s)) = (unsafe { side_of(this) }) else { return };
    s.shared.fail("the page's process ended".into());
}

/// What the page may go to: web addresses. A link the user follows is the host's to follow (it is told, `Event::Link`),
/// so that what it shows beside goes there too; one within the page is the page's.
unsafe extern "C" fn decide(this: P, _cmd: P, view: P, action: P, handler: *mut Block) {
    let allow = unsafe { side_of(this) }.is_some_and(|(m, s)| unsafe {
        let to = address_of(m, send!(m, fn() -> P, send!(m, fn() -> P, action, c"request"), c"URL"));
        let target = send!(m, fn() -> P, action, c"targetFrame");
        if !target.is_null() && send!(m, fn() -> i8, target, c"isMainFrame") == 0 {
            return web(&to) || ["about:", "data:", "blob:"].iter().any(|p| to.starts_with(p));
        }
        let link = send!(m, fn() -> isize, action, c"navigationType") == LINK && page_of(&to) != page_of(&address(m, view));
        if link || target.is_null() {
            if web(&to) {
                s.shared.push(Event::Link(to));
            }
            return false;
        }
        web(&to)
    });
    // SAFETY: WebKit's own block, `void (^)(WKNavigationActionPolicy)`, called once.
    unsafe {
        let answer: unsafe extern "C" fn(*mut Block, isize) = std::mem::transmute((*handler).invoke);
        answer(handler, allow as isize);
    }
}

/// A script's answer to come, from whatever is left of its view then.
struct Answer {
    shared: Arc<Shared>,
    id: u64,
}

unsafe extern "C" fn answered(block: *mut Block, result: P, error: P) {
    // SAFETY: a block of `execute`, called once.
    let answer = unsafe { Box::from_raw((*block).context as *mut Answer) };
    let Ok(m) = mac() else { return };
    if !error.is_null() {
        // (Why not, for the host's own scripts: the exception's message, or WebKit's.)
        let said = send!(m, fn(P) -> P, send!(m, fn() -> P, error, c"userInfo"), c"objectForKey:", unsafe { ns_string(m, "WKJavaScriptExceptionMessage") });
        let said = if said.is_null() { send!(m, fn() -> P, error, c"localizedDescription") } else { said };
        answer.shared.push(Event::Script { id: answer.id, ok: false, json: crate::text::json_string(&unsafe { string_of(m, said) }) });
        return;
    }
    // (The script's own JSON.stringify: a string, or nothing when it gave no value.)
    let json = if !result.is_null() && send!(m, fn(P) -> i8, result, c"isKindOfClass:", unsafe { class_named(m, c"NSString") }) != 0 { unsafe { string_of(m, result) } } else { String::new() };
    answer.shared.push(Event::Script { id: answer.id, ok: true, json: if json.is_empty() { "null".into() } else { json } });
}

/// The views open in this process: they share its graphics process.
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// WebKit's graphics process of this process, stopped once no view is left. (WebKit has no way to ask for it, and starts
/// another when a view comes.)
unsafe extern "C" fn end_graphics(pid: P) {
    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
    }
    if OPEN.load(Ordering::Relaxed) == 0 {
        unsafe { kill(pid as usize as i32, 9) };
    }
}

impl Drop for Placed {
    /// Its processes end with it: WebKit ends the page's, and the network's with the store; the graphics' would stay as
    /// long as this process, so it is stopped (`end_graphics`).
    fn drop(&mut self) {
        let graphics = self.processes().into_iter().find(|p| p.0 == 2);
        let (m, s) = self.side();
        m.set_lily(s.delegate, delegate_class(m), null_mut());
        unsafe {
            send!(m, fn(P) -> (), s.view, c"setNavigationDelegate:", null_mut());
            send!(m, fn() -> (), s.view, c"stopLoading");
            // (The keys back to the window's own view, if the page had them.)
            send!(m, fn(P) -> i8, s.window, c"makeFirstResponder:", send!(m, fn() -> P, s.window, c"contentView"));
            send!(m, fn() -> (), s.view, c"removeFromSuperview");
            if responds(m, s.view, c"_close") {
                send!(m, fn() -> (), s.view, c"_close");
            }
            send!(m, fn() -> (), s.view, c"release");
            send!(m, fn() -> (), s.store, c"release");
            OPEN.fetch_sub(1, Ordering::Relaxed);
            if let Some((_, pid)) = graphics {
                // (Half a second later: a page still ending would have WebKit start another.)
                m.later(500, pid as usize as P, end_graphics);
            }
            send!(m, fn() -> (), s.delegate, c"release");
            drop(Box::from_raw(self.side.0));
        }
    }
}

impl Backend for Placed {
    fn appearance(&mut self, appearance: u32) {
        let (m, s) = self.side();
        let name = ["", "NSAppearanceNameAqua", "NSAppearanceNameDarkAqua"].get(appearance as usize).copied().unwrap_or("");
        unsafe {
            // (None: the window's, which is the system's.)
            let named = if name.is_empty() { null_mut() } else { send!(m, fn(P) -> P, class_named(m, c"NSAppearance"), c"appearanceNamed:", ns_string(m, name)) };
            send!(m, fn(P) -> (), s.view, c"setAppearance:", named);
        }
    }

    fn load(&mut self, source: Source) {
        self.load_address(source.url.as_deref().unwrap_or(""));
    }

    fn place(&mut self, x: f64, y: f64, width: f64, height: f64, visible: bool) {
        let (m, s) = self.side();
        unsafe {
            let content = send!(m, fn() -> P, s.window, c"contentView");
            let area = rect_of(m, content, c"frame");
            // (From the content's top left corner, as the host lays its window out; AppKit counts from the bottom.)
            let at = rect(area.origin.x + x, area.origin.y + area.size.height - y - height, width.max(1.0), height.max(1.0));
            send!(m, fn(CGRect) -> (), s.view, c"setFrame:", at);
            send!(m, fn(i8) -> (), s.view, c"setHidden:", (!visible) as i8);
        }
    }

    /// Back or forward as WebKit's own buttons, when that is where `url` is; else loaded.
    fn revisit(&mut self, url: &str) {
        let (m, s) = self.side();
        unsafe {
            let list = send!(m, fn() -> P, s.view, c"backForwardList");
            for item in [send!(m, fn() -> P, list, c"backItem"), send!(m, fn() -> P, list, c"forwardItem")] {
                if !item.is_null() && address_of(m, send!(m, fn() -> P, item, c"URL")) == url {
                    s.asked = url.to_string();
                    send!(m, fn(P) -> P, s.view, c"goToBackForwardListItem:", item);
                    return;
                }
            }
        }
        self.load_address(url);
    }

    fn reload(&mut self) {
        let (m, s) = self.side();
        send!(m, fn() -> P, s.view, c"reload");
    }

    fn back(&mut self) {
        let (m, s) = self.side();
        send!(m, fn() -> P, s.view, c"goBack");
    }

    fn forward(&mut self) {
        let (m, s) = self.side();
        send!(m, fn() -> P, s.view, c"goForward");
    }

    /// `script` is an expression, a promise waited for; its value comes as JSON.
    fn execute(&mut self, id: u64, script: &str) {
        let (m, s) = self.side();
        unsafe {
            let body = ns_string(m, &format!("return JSON.stringify(await (\n{script}\n));"));
            let world = send!(m, fn() -> P, class_named(m, c"WKContentWorld"), c"defaultClientWorld");
            let done = block(m, answered as P, Box::into_raw(Box::new(Answer { shared: s.shared.clone(), id })) as P);
            send!(m, fn(P, P, P, P, P) -> (), s.view, c"callAsyncJavaScript:arguments:inFrame:inContentWorld:completionHandler:",
                body, null_mut(), null_mut(), world, done as P);
            send!(m, fn() -> (), done as P, c"release");
        }
    }

    /// WebKit's processes serving this view: its page's, and the graphics' and the network's, which are this process's
    /// alone (each app has its own).
    fn processes(&mut self) -> Vec<(u32, i32)> {
        let (m, s) = self.side();
        let pid = |object: P, selector: &CStr| if unsafe { responds(m, object, selector) } { send!(m, fn() -> i32, object, selector) } else { 0 };
        [(1, pid(s.view, c"_webProcessIdentifier")), (2, pid(s.view, c"_gpuProcessIdentifier")), (3, pid(s.store, c"_networkProcessIdentifier"))]
            .into_iter()
            .filter(|&(_, pid)| pid > 0)
            .collect()
    }

    // (AppKit gives the view its input itself, and draws it.)
    fn resize(&mut self, _width: i32, _height: i32, _scale: f32) {}
    fn pointer(&mut self, _pointer: Pointer) {}
    fn key(&mut self, _down: bool, _key: &str, _code: &str, _windows_key_code: i32, _modifiers: u32, _repeat: bool) {}
    fn text(&mut self, _text: &str) {}
    fn post_message(&mut self, _json: &str) {}
    fn suspend(&mut self) {
        self.side().1.shared.push(Event::Suspended(false));
    }
    fn resume(&mut self) {}
}

/// A process's memory (its physical footprint, what Activity Monitor calls Memory) and the processor time it has used
/// (ns), read without stopping it; None when it ended or is not the user's.
pub fn usage(pid: i32) -> Option<(u64, u64)> {
    #[repr(C)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut std::ffi::c_void) -> i32;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
    }
    // rusage_info_v4 (296 bytes): the user's and the system's time at 16 and 24, the footprint at 72.
    let mut info = [0u64; 37];
    let mut base = Timebase { numer: 1, denom: 1 };
    // SAFETY: a buffer of that structure's size.
    if pid <= 0 || unsafe { proc_pid_rusage(pid, 4, info.as_mut_ptr().cast()) } != 0 {
        return None;
    }
    unsafe { mach_timebase_info(&mut base) };
    let time = (info[2] + info[3]) as u128 * base.numer as u128 / base.denom.max(1) as u128;
    Some((info[9], time as u64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_of_a_header() {
        assert_eq!(tags("fr-FR,fr;q=0.9, en;q=0.8"), ["fr-FR", "fr", "en"]);
        assert_eq!(tags("en"), ["en"]);
        assert!(tags("").is_empty() && tags(";q=1,é,a b").is_empty());
    }

    #[test]
    fn web_addresses_only() {
        for url in ["https://example.com/", "http://127.0.0.1:8931/", "HTTPS://EXAMPLE.COM"] {
            assert!(web(url), "{url}");
        }
        for url in ["file:///etc/passwd", "about:blank", "data:text/html,x", "javascript:1", "", "é", "httpsé"] {
            assert!(!web(url), "{url}");
        }
        assert_eq!(page_of("https://a/b#c#d"), "https://a/b");
    }

    /// WebKit keeps the block it is given and lets it go after its call: it must be counted, not freed by that call.
    #[test]
    fn a_block_lives_as_long_as_it_is_held() {
        let Ok(m) = mac() else { return };
        unsafe extern "C" fn called(block: *mut Block) {
            unsafe { *((*block).context as *mut u32) += 1 };
        }
        let mut calls = 0u32;
        unsafe {
            let made = block(m, called as P, &mut calls as *mut u32 as P);
            // (As WebKit does: copied, let go by its maker, called, then released.)
            let kept = send!(m, fn() -> P, made as P, c"copy") as *mut Block;
            assert_eq!(kept, made);
            send!(m, fn() -> (), made as P, c"release");
            let invoke: unsafe extern "C" fn(*mut Block) = std::mem::transmute((*kept).invoke);
            invoke(kept);
            assert_eq!(send!(m, fn() -> usize, kept as P, c"retainCount"), 1);
            send!(m, fn() -> (), kept as P, c"release");
        }
        assert_eq!(calls, 1);
    }

    #[test]
    fn a_process_is_read_and_one_that_is_not_there_is_not() {
        let (memory, _) = usage(std::process::id() as i32).unwrap();
        assert!(memory > 100_000, "{memory}");
        let before = usage(std::process::id() as i32).unwrap().1;
        let started = std::time::Instant::now();
        while started.elapsed().as_millis() < 60 {
            std::hint::spin_loop();
        }
        let spent = usage(std::process::id() as i32).unwrap().1 - before;
        assert!((30_000_000..2_000_000_000).contains(&spent), "{spent} ns for 60 ms of work");
        assert_eq!(usage(0), None);
        assert_eq!(usage(i32::MAX), None);
    }
}
