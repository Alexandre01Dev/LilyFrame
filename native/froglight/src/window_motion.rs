//! How a FrogLight window comes, changes and goes as its platform's windows do (docs/electron-compat.md, "Window
//! animations").
//!
//! macOS, where AppKit animates every one of these and an app's window is expected to look it:
//! - the window is made hidden and shown once a frame is in it: AppKit's opening animation then grows the page, not an
//!   empty window, and the window is where it was asked to be before it appears (main.rs, electron.rs);
//! - `setBounds(bounds, true)` and its twins glide to the new frame as AppKit's `setFrame:display:animate:` does (what
//!   Electron calls), the page laid out and drawn again at each step (from the resize callback, as a live resize);
//! - full screen is AppKit's own (`toggleFullScreen:`: the window's space, its transition, the green button's), followed
//!   through AppKit's notifications, a request made during a transition applied once it ends (as Electron queues them);
//! - a window that closes is ordered out first, AppKit's closing animation played to its end, then destroyed (before,
//!   the process ended under the animation and cut it);
//! - hiding, minimizing and zooming were AppKit's already (GLFW's `orderOut:`, `miniaturize:`, `zoom:`).
//!
//! Windows and Linux: their window managers animate showing, minimizing and maximizing themselves; a frame asked for is
//! set at once (Electron's `animate` is macOS's only there too); an Electron window is shown at its first frame there
//! too, never empty.

// (The full screen, closing and coordinate pieces serve macOS only.)
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::time::{Duration, Instant};

/// A rectangle in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What a `setBounds` asked for: Electron's bounds are partial (`setSize` gives the size only, `setPosition` the
/// position only), the rest is the window's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

impl Asked {
    /// The frame asked for, from the window's own `now` (x, y, width, height) for what was not given, its size kept
    /// within the window's limits as Electron keeps it (`NativeWindowMac::SetBounds`: setFrame does not check them; a
    /// size of zero or less is none).
    pub fn resolve(&self, now: (i32, i32, i32, i32), min: Option<(i32, i32)>, max: Option<(i32, i32)>) -> (i32, i32, i32, i32) {
        let (x0, y0, w0, h0) = now;
        let given = |v: Option<i32>, current: i32| v.filter(|v| *v > 0).unwrap_or(current);
        let (w, h) = clamp_size((given(self.width, w0), given(self.height, h0)), min, max);
        (self.x.unwrap_or(x0), self.y.unwrap_or(y0), w, h)
    }

    /// Two frames asked one after the other, as one: the later's sides over the earlier's (`setSize(…, true)` then
    /// `setPosition(…, true)` before the first glided: both).
    pub fn then(self, later: Asked) -> Asked {
        Asked { x: later.x.or(self.x), y: later.y.or(self.y), width: later.width.or(self.width), height: later.height.or(self.height) }
    }
}

/// FROG_WINDOW_HIDDEN_ON_CREATE as the engine reads it (set, not empty, not starting with 0): the windows of the run
/// are made hidden and left so until asked (FrogLight does not show them at their first frame).
pub fn hidden_by_env() -> bool {
    std::env::var_os("FROG_WINDOW_HIDDEN_ON_CREATE").is_some_and(|v| v.as_encoded_bytes().first().is_some_and(|b| *b != b'0'))
}

/// A size kept within a window's minimum and maximum (each side that is 0 or less has no limit).
pub fn clamp_size((w, h): (i32, i32), min: Option<(i32, i32)>, max: Option<(i32, i32)>) -> (i32, i32) {
    let (mut w, mut h) = (w, h);
    if let Some((min_w, min_h)) = min {
        w = if min_w > 0 { w.max(min_w) } else { w };
        h = if min_h > 0 { h.max(min_h) } else { h };
    }
    if let Some((max_w, max_h)) = max {
        w = if max_w > 0 { w.min(max_w) } else { w };
        h = if max_h > 0 { h.min(max_h) } else { h };
    }
    (w, h)
}

/// A content rectangle given by its top left in screen points (the primary screen's top left the origin, y down: the
/// coordinates of Electron and GLFW) in Cocoa's (the primary screen's bottom left the origin, y up), as GLFW places a
/// window (`_glfwTransformYCocoa`) and Electron flips its bounds (`NSHeight([screens firstObject].frame)`).
pub fn to_cocoa((x, y, w, h): (i32, i32, i32, i32), primary_height: f64) -> Rect {
    Rect { x: x as f64, y: primary_height - y as f64 - h as f64, width: w as f64, height: h as f64 }
}

/// Where a window is in AppKit's full screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Windowed = 0,
    Entering = 1,
    FullScreen = 2,
    Exiting = 3,
}

impl Phase {
    pub fn from_u8(v: u8) -> Phase {
        match v {
            1 => Phase::Entering,
            2 => Phase::FullScreen,
            3 => Phase::Exiting,
            _ => Phase::Windowed,
        }
    }
}

/// A transition AppKit never said the end of (a toggle it refused, a window closed under it) is taken as over after
/// this: the window's style then says where it is. AppKit's own take some 0.6 s.
pub const TRANSITION_LIMIT: Duration = Duration::from_millis(2500);

/// A window's full screen as AppKit does it: asked for (`setFullScreen`), toggled when the window is in neither
/// transition, followed through AppKit's notifications (the green button's too).
#[derive(Clone, Copy, Debug)]
pub struct FullScreen {
    phase: Phase,
    since: Instant,
    wanted: Option<bool>,
    /// The notifications' count last read: a phase set here at a toggle is not undone by older news.
    news: u64,
    /// A phase the notifications just told, not yet given to the window's events: a request waiting for the end of
    /// the transition is done at the next step (Electron sends enter-full-screen, then starts the pending transition).
    fresh: bool,
}

impl FullScreen {
    pub fn new(now: Instant) -> FullScreen {
        FullScreen { phase: Phase::Windowed, since: now, wanted: None, news: 0, fresh: false }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// `setFullScreen(on)`: done once the window can (a transition under way first ends), nothing if it is there.
    pub fn want(&mut self, on: bool) {
        self.wanted = Some(on);
    }

    /// A request not done yet.
    pub fn pending(&self) -> bool {
        self.wanted.is_some()
    }

    /// What the notifications said (their count and the last phase they told): taken when there is news.
    pub fn observe(&mut self, news: u64, phase: Phase, now: Instant) {
        if news != self.news {
            self.news = news;
            if phase != self.phase {
                self.phase = phase;
                self.since = now;
                self.fresh = true;
            }
        }
    }

    /// Whether to toggle the window's full screen now (`can`: the window is on screen, not minimized; `in_style`: its
    /// style says full screen, read when a transition outlasted TRANSITION_LIMIT). A toggle starts its transition
    /// here, as Electron marks it before AppKit's first notification (a second request meanwhile then waits).
    pub fn step(&mut self, now: Instant, can: bool, in_style: bool) -> bool {
        if std::mem::take(&mut self.fresh) {
            return false;
        }
        if matches!(self.phase, Phase::Entering | Phase::Exiting) {
            if now.saturating_duration_since(self.since) < TRANSITION_LIMIT {
                return false;
            }
            self.phase = if in_style { Phase::FullScreen } else { Phase::Windowed };
            self.since = now;
        }
        let Some(on) = self.wanted else { return false };
        let there = self.phase == Phase::FullScreen;
        if on == there {
            self.wanted = None;
            return false;
        }
        if !can {
            return false;
        }
        self.wanted = None;
        self.phase = if on { Phase::Entering } else { Phase::Exiting };
        self.since = now;
        true
    }

    /// What `isFullScreen` and the events say: full screen from the end of entering to the end of leaving (Electron's
    /// `enter-full-screen` comes at windowDidEnterFullScreen, `leave-full-screen` at windowDidExitFullScreen).
    pub fn reported(&self) -> bool {
        matches!(self.phase, Phase::FullScreen | Phase::Exiting)
    }
}

/// Maximized as Electron tells it: in AppKit's full screen and its transitions the window fills the screen (the
/// engine's zoomed says so), which is no maximize (Electron sends no maximize events then): what it was before is kept.
pub fn maximized(phase: Phase, zoomed: impl FnOnce() -> bool, before: bool) -> bool {
    if phase == Phase::Windowed { zoomed() } else { before }
}

/// The longest a closing window is kept for AppKit's closing animation (some 0.25 s here) before it is destroyed.
pub const CLOSE_LIMIT: Duration = Duration::from_millis(500);

/// A window being ordered out as it closes: over when the window server shows it no more (off screen, or faded to
/// nothing), or after CLOSE_LIMIT whatever it shows.
#[derive(Clone, Copy, Debug)]
pub struct Closing {
    pub started: Instant,
    pub number: isize,
}

impl Closing {
    /// `seen`: the window server's (on screen, alpha) for the window, None when it lists it no more.
    pub fn over(&self, now: Instant, seen: Option<(bool, f64)>) -> bool {
        let gone = match seen {
            None => true,
            Some((on_screen, alpha)) => !on_screen || alpha <= 0.01,
        };
        gone || now.saturating_duration_since(self.started) >= CLOSE_LIMIT
    }
}

/// FROGLIGHT_TRACE_WINDOW=1: the window's comings and goings on the error output, each with the time in milliseconds
/// since the epoch (to set beside what the window server showed, sampled by another process).
pub fn trace(what: &str) {
    if std::env::var_os("FROGLIGHT_TRACE_WINDOW").is_some() {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        say(&mut std::io::stderr(), format_args!("window: {ms:.1} {what}"));
    }
}

/// A line written where nobody may read any more: the process that started the window (an Electron app quitting at
/// window-all-closed) can be gone as it closes, and a print panicking on that broken pipe would end the process under
/// its closing animation, the window gone at once.
pub fn say(out: &mut dyn std::io::Write, line: std::fmt::Arguments) {
    let _ = out.write_fmt(format_args!("{line}\n"));
}

/// Whether anything of a window can be seen, as the window server says it (macOS).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
enum Occlusion {
    /// Not on screen yet, or not known to be: its first frame is drawn before it is.
    NotSeenYet,
    Seen,
    /// Seen before, and now behind other windows, in the Dock, on another space, or the screen locked or asleep.
    Covered,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl Occlusion {
    /// How long a window on screen that nobody saw is still one that opens. Opened behind others, or with the screen
    /// asleep or locked, it is never said to be covered, and thirty seconds after its start App Nap leaves its process
    /// nothing of a busy machine: its pages went on sending it frames that it could not give back, 47 MB more for each
    /// one that moved. (Its loop turns every five seconds at least: told before the thirty.)
    const OPENS_FOR: Duration = Duration::from_secs(20);

    fn from_u8(n: u8) -> Occlusion {
        [Occlusion::NotSeenYet, Occlusion::Seen, Occlusion::Covered][usize::from(n).min(2)]
    }

    /// What the window server's news make of it: something of the window can be `seen`, or nothing.
    fn told(self, seen: bool) -> Occlusion {
        match (self, seen) {
            (_, true) => Occlusion::Seen,
            (Occlusion::NotSeenYet, false) => Occlusion::NotSeenYet,
            (_, false) => Occlusion::Covered,
        }
    }

    /// Whether nobody sees the window, `since` it was put on screen (None: it was not).
    fn covered(self, since: Option<Duration>) -> bool {
        match self {
            Occlusion::NotSeenYet => since.is_some_and(|t| t >= Self::OPENS_FOR),
            Occlusion::Seen => false,
            Occlusion::Covered => true,
        }
    }
}

/// AppKit's side, through the Objective-C runtime (the NSWindow behind GLFW's, `glfwGetCocoaWindow`). Called on the
/// main thread, the window's.
#[cfg(target_os = "macos")]
pub mod mac {
    use super::{Occlusion, Phase, Rect};
    use std::ffi::{c_char, c_void};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
    use std::time::Instant;

    pub type Id = *mut c_void;
    type Sel = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    struct NSRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
        #[cfg(target_arch = "x86_64")]
        fn objc_msgSend_stret();
        fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra: usize) -> Id;
        fn class_addMethod(class: Id, name: Sel, imp: *const c_void, types: *const c_char) -> bool;
        fn objc_registerClassPair(class: Id);
        fn objc_getAssociatedObject(object: Id, key: *const c_void) -> Id;
        fn objc_setAssociatedObject(object: Id, key: *const c_void, value: Id, policy: usize);
    }

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        static NSWindowWillEnterFullScreenNotification: Id;
        static NSWindowDidEnterFullScreenNotification: Id;
        static NSWindowWillExitFullScreenNotification: Id;
        static NSWindowDidExitFullScreenNotification: Id;
        static NSWindowDidChangeOcclusionStateNotification: Id;
    }

    #[link(name = "QuartzCore", kind = "framework")]
    unsafe extern "C" {}

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGMainDisplayID() -> u32;
        fn CGDisplayBounds(display: u32) -> NSRect;
        fn CGDisplayRegisterReconfigurationCallback(said: unsafe extern "C" fn(u32, u32, *mut c_void), of: *mut c_void) -> i32;
        fn CGDisplayCopyDisplayMode(display: u32) -> *const c_void;
        fn CGDisplayModeGetWidth(mode: *const c_void) -> usize;
        fn CGDisplayModeGetPixelWidth(mode: *const c_void) -> usize;
        fn CGDisplayModeGetRefreshRate(mode: *const c_void) -> f64;
        fn CGDisplayModeRelease(mode: *const c_void);
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *const c_void;
        static kCGWindowIsOnscreen: *const c_void;
        static kCGWindowAlpha: *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFDictionaryGetValue(dict: *const c_void, key: *const c_void) -> *const c_void;
        fn CFBooleanGetValue(boolean: *const c_void) -> bool;
        fn CFNumberGetValue(number: *const c_void, kind: isize, out: *mut c_void) -> bool;
        fn CFRelease(object: *const c_void);
    }

    /// kCGWindowListOptionIncludingWindow; kCFNumberDoubleType; NSWindowStyleMaskFullScreen.
    const INCLUDING_WINDOW: u32 = 1 << 3;
    const CF_DOUBLE: isize = 13;
    const STYLE_FULL_SCREEN: u64 = 1 << 14;

    /// `[obj sel args…]`, objc_msgSend called as the method's own type (arm64 has no variadic call for it).
    macro_rules! msg {
        ($ret:ty; $obj:expr, $sel:literal $(, $arg:expr => $t:ty)*) => {{
            // (Its own unsafe blocks: called inside another one, they are not needed.)
            #[allow(unused_unsafe)]
            let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $ret =
                unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
            #[allow(unused_unsafe)]
            let r = unsafe { f($obj, sel_registerName(concat!($sel, "\0").as_ptr().cast()) $(, $arg)*) };
            r
        }};
    }

    /// A method answering a rectangle (x86_64 returns a structure that large through memory: objc_msgSend_stret).
    unsafe fn rect_msg(obj: Id, sel: &'static [u8], arg: Option<NSRect>) -> NSRect {
        #[cfg(target_arch = "x86_64")]
        let send = objc_msgSend_stret as unsafe extern "C" fn();
        #[cfg(not(target_arch = "x86_64"))]
        let send = objc_msgSend as unsafe extern "C" fn();
        unsafe {
            let sel = sel_registerName(sel.as_ptr().cast());
            match arg {
                Some(r) => std::mem::transmute::<_, unsafe extern "C" fn(Id, Sel, NSRect) -> NSRect>(send)(obj, sel, r),
                None => std::mem::transmute::<_, unsafe extern "C" fn(Id, Sel) -> NSRect>(send)(obj, sel),
            }
        }
    }

    /// The NSWindow behind a GLFW window (None without GLFW's export).
    pub fn ns_window(glfw: *mut c_void) -> Option<Id> {
        if glfw.is_null() {
            return None;
        }
        type GetCocoa = unsafe extern "C" fn(*mut c_void) -> Id;
        let get = crate::engine::symbol(b"glfwGetCocoaWindow\0")?;
        // SAFETY: GLFW's signature (glfw3native.h); a live GLFW window.
        let ns = unsafe { std::mem::transmute::<*mut c_void, GetCocoa>(get)(glfw) };
        (!ns.is_null()).then_some(ns)
    }

    /// Create the shared AppKit object on the main thread while a worker is
    /// reading a packed site. GLFW still installs its delegate and finishes launch.
    pub fn prepare_application() {
        if !msg![bool; objc_getClass(c"NSThread".as_ptr()), "isMainThread"] {
            return;
        }
        let pool = msg![Id; objc_getClass(c"NSAutoreleasePool".as_ptr()), "new"];
        msg![Id; objc_getClass(c"NSApplication".as_ptr()), "sharedApplication"];
        msg![(); pool, "drain"];
    }

    // LilyFrame installs a complete menu (including Services) before showing
    // the first window. Avoid having AppKit create and customize a throwaway
    // GLFW menu. GLFW couples this hint to activation policy, restored below.
    type InitHint = unsafe extern "C" fn(i32, i32);
    const GLFW_COCOA_MENUBAR: i32 = 0x0005_1002;

    pub fn use_app_menu() -> bool {
        let Some(hint) = crate::engine::symbol(b"glfwInitHint\0") else { return false };
        // SAFETY: GLFW's init hint on the main thread, before glfwInit.
        unsafe { std::mem::transmute::<*mut c_void, InitHint>(hint)(GLFW_COCOA_MENUBAR, 0) };
        true
    }

    pub fn finish_app_init() {
        if let Some(hint) = crate::engine::symbol(b"glfwInitHint\0") {
            unsafe { std::mem::transmute::<*mut c_void, InitHint>(hint)(GLFW_COCOA_MENUBAR, 1) };
        }
        let app = msg![Id; objc_getClass(c"NSApplication".as_ptr()), "sharedApplication"];
        if msg![isize; app, "activationPolicy"] != 0 {
            msg![bool; app, "setActivationPolicy:", 0isize => isize];
        }
    }

    // The app already requested overlay controls. Avoid creating a system
    // title bar just to discard it on the next AppKit layout.
    const DECORATED: i32 = 0x0002_0005;
    const RESIZABLE: i32 = 0x0002_0003;
    type WindowHint = unsafe extern "C" fn(i32, i32);
    type ResizeEdges = unsafe extern "C" fn(Id, i32) -> i32;

    type WindowAttrib = unsafe extern "C" fn(Id, i32, i32);
    pub struct OverlayHint(WindowHint, ResizeEdges, WindowAttrib);

    impl OverlayHint {
        pub fn begin() -> Option<Self> {
            let hint = crate::engine::symbol(b"glfwWindowHint\0")?;
            let resize = crate::engine::symbol(b"frog_macos_set_borderless_resizable\0")?;
            let set = crate::engine::symbol(b"glfwSetWindowAttrib\0")?;
            // SAFETY: the initialized engine's own GLFW ABI and its Cocoa
            // bridge. Both are called only from the main window thread.
            unsafe {
                let hint = std::mem::transmute::<*mut c_void, WindowHint>(hint);
                hint(DECORATED, 0);
                Some(Self(hint, std::mem::transmute::<*mut c_void, ResizeEdges>(resize),
                          std::mem::transmute::<*mut c_void, WindowAttrib>(set)))
            }
        }

        pub fn finish(self, e: &crate::engine::Engine, window: i32) -> bool {
            if window <= 0 { return false; }
            let Some(get) = e.optional.glfw_get_window_attrib else { return false };
            // SAFETY: verify the resulting window. A fallback backend can
            // have restored the default hints.
            unsafe {
                let gl = (e.window_get_glfw_handle)(window);
                if gl.is_null() || get(gl, DECORATED) != 0 { return false; }
                if (self.1)(gl.cast(), get(gl, RESIZABLE)) == 0 {
                    // The normal chrome pass can retry once the Cocoa peer is ready.
                    (self.2)(gl.cast(), DECORATED, 1);
                    return false;
                }
                true
            }
        }
    }

    impl Drop for OverlayHint {
        fn drop(&mut self) {
            // Restore GLFW's default for later windows, including after a
            // failed creation or transparency retry.
            unsafe { (self.0)(DECORATED, 1) };
        }
    }

    /// A fast first order-in only. Later minimize, fullscreen and close animations
    /// keep the window's previous behavior. GLFW's show honors focusOnShow.
    pub fn show_first(glfw: *mut c_void, fast_default: bool) -> bool {
        let fast = match std::env::var("FROGLIGHT_OPEN_ANIMATION").as_deref() {
            Ok("0") => true,
            Ok("1") => false,
            _ => fast_default,
        };
        if !fast || glfw.is_null() || !msg![bool; objc_getClass(c"NSThread".as_ptr()), "isMainThread"] {
            return false;
        }
        let Some(ns) = ns_window(glfw) else { return false };
        let Some(show) = crate::engine::symbol(b"glfwShowWindow\0") else { return false };
        let old = msg![isize; ns, "animationBehavior"];
        flush();
        msg![(); ns, "setAnimationBehavior:", 2isize => isize]; // NSWindowAnimationBehaviorNone
        // SAFETY: GLFW's window on its UI thread, after a frame was presented.
        unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Id)>(show)(glfw) };
        flush();
        msg![(); ns, "setAnimationBehavior:", old => isize];
        true
    }

    /// Opt in after window chrome is installed. Metal draws directly into GLFW's content view's layer.
    /// Put the material *behind that view* so GLFW keeps its responders, drag regions and window buttons.
    /// Safe to repeat after the window frame or its corner radius changes.
    pub fn install_glass(glfw: *mut c_void, style: &str) -> bool {
        if glfw.is_null() || !matches!(style, "regular" | "clear" | "sidebar" | "transparent") {
            return false;
        }
        if !msg![bool; objc_getClass(c"NSThread".as_ptr()), "isMainThread"] {
            return false;
        }
        let Some(window) = ns_window(glfw) else { return false };
        let content = msg![Id; window, "contentView"];
        let parent = msg![Id; content, "superview"];
        let layer = msg![Id; content, "layer"];
        if parent.is_null() || layer.is_null() || !msg![bool; layer, "isKindOfClass:", objc_getClass(c"CAMetalLayer".as_ptr()) => Id] {
            return false;
        }

        static BACKDROP: u8 = 0;
        const RETAIN_NONATOMIC: usize = 1;
        const WIDTH_HEIGHT_SIZABLE: usize = 2 | 16;
        const BELOW: isize = -1;
        let key = std::ptr::addr_of!(BACKDROP).cast::<c_void>();
        let nil = std::ptr::null_mut::<c_void>();
        // SAFETY: the association is private to this function. The window retains the effect even if
        // AppKit replaces the frame view, in which case we attach it to the new frame below.
        let mut effect = unsafe { objc_getAssociatedObject(window, key) };
        let workspace = msg![Id; objc_getClass(c"NSWorkspace".as_ptr()), "sharedWorkspace"];
        let reduce = msg![bool; workspace, "accessibilityDisplayShouldReduceTransparency"];
        // NSGlassEffectView is available from macOS 26. Look up the class at runtime on older systems.
        let glass = unsafe { objc_getClass(c"NSGlassEffectView".as_ptr()) };
        let class = if reduce || style == "transparent" {
            nil
        } else if style != "sidebar" && !glass.is_null() {
            glass
        } else {
            unsafe { objc_getClass(c"NSVisualEffectView".as_ptr()) }
        };
        if !effect.is_null() && (class.is_null() || !msg![bool; effect, "isKindOfClass:", class => Id]) {
            msg![(); effect, "removeFromSuperview"];
            unsafe { objc_setAssociatedObject(window, key, nil, RETAIN_NONATOMIC) };
            effect = nil;
        }
        if !class.is_null() {
            let frame = unsafe { rect_msg(content, b"frame\0", None) };
            if effect.is_null() {
                effect = msg![Id; msg![Id; class, "alloc"], "initWithFrame:", frame => NSRect];
                if !effect.is_null() {
                    msg![(); effect, "setAutoresizingMask:", WIDTH_HEIGHT_SIZABLE => usize];
                    if class != glass {
                        msg![(); effect, "setMaterial:", 7 => isize];     // Sidebar
                        msg![(); effect, "setBlendingMode:", 0 => isize]; // BehindWindow
                        msg![(); effect, "setState:", 1 => isize];        // Active
                        msg![(); effect, "setWantsLayer:", true => bool];
                    }
                    unsafe { objc_setAssociatedObject(window, key, effect, RETAIN_NONATOMIC) };
                    msg![(); effect, "release"];
                }
            }
            if !effect.is_null() {
                let radius = msg![f64; layer, "cornerRadius"];
                if class == glass {
                    msg![(); effect, "setStyle:", (style == "clear") as isize => isize];
                    msg![(); effect, "setCornerRadius:", radius => f64];
                } else {
                    let backdrop = msg![Id; effect, "layer"];
                    msg![(); backdrop, "setCornerRadius:", radius => f64];
                    msg![(); backdrop, "setMasksToBounds:", radius > 0.0 => bool];
                }
                if msg![Id; effect, "superview"] != parent {
                    msg![(); effect, "removeFromSuperview"];
                    msg![(); parent, "addSubview:positioned:relativeTo:", effect => Id, BELOW => isize, content => Id];
                }
                msg![(); effect, "setFrame:", frame => NSRect];
            }
        }
        let enabled = !reduce && (style == "transparent" || !effect.is_null());
        let color = unsafe { objc_getClass(c"NSColor".as_ptr()) };
        let background = if enabled { msg![Id; color, "clearColor"] } else { msg![Id; color, "windowBackgroundColor"] };
        // Even the opaque fallback composites the page's translucent pixels onto that solid system color.
        msg![(); window, "setBackgroundColor:", background => Id];
        msg![(); window, "setOpaque:", !enabled => bool];
        msg![(); layer, "setOpaque:", false => bool];
        enabled
    }

    /// The primary screen's height in points (Cocoa's coordinates are flipped against it).
    pub fn primary_height() -> f64 {
        // SAFETY: plain CoreGraphics calls.
        unsafe { CGDisplayBounds(CGMainDisplayID()).height }
    }

    /// The primary screen's pixels a point (2 on a Retina one; 1 when there is none): what a window's page is laid out
    /// for before the window is there to ask.
    pub fn primary_scale() -> f64 {
        // SAFETY: plain CoreGraphics calls; the mode is a copy, released here.
        unsafe {
            let mode = CGDisplayCopyDisplayMode(CGMainDisplayID());
            if mode.is_null() {
                return 1.0;
            }
            let (width, pixels) = (CGDisplayModeGetWidth(mode), CGDisplayModeGetPixelWidth(mode));
            CGDisplayModeRelease(mode);
            if width == 0 { 1.0 } else { pixels as f64 / width as f64 }
        }
    }

    /// The frames a second the primary screen shows, as its mode says (0 for some screens: None).
    pub fn primary_refresh_rate() -> Option<f32> {
        // SAFETY: as `primary_scale`.
        let hz = unsafe {
            let mode = CGDisplayCopyDisplayMode(CGMainDisplayID());
            if mode.is_null() {
                return None;
            }
            let hz = CGDisplayModeGetRefreshRate(mode);
            CGDisplayModeRelease(mode);
            hz
        };
        (hz >= 1.0).then_some(hz as f32)
    }

    /// `said` is called on this thread's run loop when a screen comes, goes, or changes its size or its rate.
    pub fn screens_changed(said: unsafe extern "C" fn(u32, u32, *mut c_void)) {
        // SAFETY: a plain CoreGraphics call; the function is there as long as the process.
        unsafe { CGDisplayRegisterReconfigurationCallback(said, std::ptr::null_mut()) };
    }

    /// The primary screen's rectangle and its work area's (without the menu bar and the Dock), x, y, width and height in
    /// points from its top left corner, as GLFW's `glfwGetMonitorPos`, `glfwGetVideoMode` and `glfwGetMonitorWorkarea` say
    /// them.
    pub fn primary_screen() -> Option<([i32; 4], [i32; 4])> {
        // SAFETY: a plain CoreGraphics call.
        let whole = unsafe { CGDisplayBounds(CGMainDisplayID()) };
        if whole.width < 1.0 || whole.height < 1.0 {
            return None;
        }
        let pool = msg![Id; objc_getClass(c"NSAutoreleasePool".as_ptr()), "new"];
        let screens = msg![Id; objc_getClass(c"NSScreen".as_ptr()), "screens"];
        let first = if !screens.is_null() && msg![usize; screens, "count"] > 0 { msg![Id; screens, "objectAtIndex:", 0 => usize] } else { std::ptr::null_mut() };
        let free = if first.is_null() {
            whole
        } else {
            // SAFETY: a method answering a rectangle, whose origin is the screen's bottom left corner.
            let free = unsafe { rect_msg(first, b"visibleFrame\0", None) };
            NSRect { x: free.x, y: whole.height - free.y - free.height, ..free }
        };
        msg![(); pool, "drain"];
        let of = |r: &NSRect| [r.x as i32, r.y as i32, r.width as i32, r.height as i32];
        Some((of(&whole), of(&free)))
    }

    /// The pasteboard's text (`NSPasteboardTypeString`); None when it has none.
    pub fn pasteboard_text() -> Option<String> {
        let pool = msg![Id; objc_getClass(c"NSAutoreleasePool".as_ptr()), "new"];
        let board = msg![Id; objc_getClass(c"NSPasteboard".as_ptr()), "generalPasteboard"];
        let kind = msg![Id; objc_getClass(c"NSString".as_ptr()), "stringWithUTF8String:", TEXT.as_ptr() => *const c_char];
        let text = if board.is_null() { std::ptr::null_mut() } else { msg![Id; board, "stringForType:", kind => Id] };
        let bytes = if text.is_null() { std::ptr::null() } else { msg![*const c_char; text, "UTF8String"] };
        // SAFETY: the string's own bytes, ended by 0, until the pool goes.
        let said = (!bytes.is_null()).then(|| unsafe { std::ffi::CStr::from_ptr(bytes) }.to_string_lossy().into_owned());
        msg![(); pool, "drain"];
        said
    }

    /// Puts `text`, and nothing else, on the pasteboard.
    pub fn set_pasteboard_text(text: &std::ffi::CStr) {
        let pool = msg![Id; objc_getClass(c"NSAutoreleasePool".as_ptr()), "new"];
        let board = msg![Id; objc_getClass(c"NSPasteboard".as_ptr()), "generalPasteboard"];
        let kind = msg![Id; objc_getClass(c"NSString".as_ptr()), "stringWithUTF8String:", TEXT.as_ptr() => *const c_char];
        let string = msg![Id; objc_getClass(c"NSString".as_ptr()), "stringWithUTF8String:", text.as_ptr() => *const c_char];
        if !board.is_null() && !string.is_null() {
            msg![isize; board, "clearContents"];
            msg![bool; board, "setString:forType:", string => Id, kind => Id];
        }
        msg![(); pool, "drain"];
    }

    /// NSPasteboardTypeString.
    const TEXT: &std::ffi::CStr = c"public.utf8-plain-text";

    /// The frames a second the screen a window is on shows (120 on a ProMotion display; `NSScreen.maximumFramesPerSecond`,
    /// macOS 12); None for a window on no screen.
    pub fn refresh_rate(window: Id) -> Option<f32> {
        let screen = msg![Id; window, "screen"];
        if screen.is_null() {
            return None;
        }
        // SAFETY: a selector's name.
        let sel = unsafe { sel_registerName(c"maximumFramesPerSecond".as_ptr()) };
        if !msg![bool; screen, "respondsToSelector:", sel => Sel] {
            return None;
        }
        let hz = msg![isize; screen, "maximumFramesPerSecond"];
        (1..=1000).contains(&hz).then_some(hz as f32)
    }

    /// Glides the window's content to `content` (Cocoa's coordinates) as AppKit animates a frame: blocks until the
    /// animation ends (AppKit runs it in a loop of its own, resizing the window at each step: the resize callback draws
    /// the page at each one).
    pub fn glide(window: Id, content: Rect) {
        let r = NSRect { x: content.x, y: content.y, width: content.width, height: content.height };
        // SAFETY: a live NSWindow on the main thread.
        unsafe {
            let frame = rect_msg(window, b"frameRectForContentRect:\0", Some(r));
            msg![(); window, "setFrame:display:animate:", frame => NSRect, true => bool, true => bool];
        }
    }

    /// What AppKit has not given the window server yet, given now (Core Animation's transaction, a frame changed
    /// outside the run loop among it): a window ordered in after it opens where its frame says.
    pub fn flush() {
        msg![(); objc_getClass(c"CATransaction".as_ptr()), "flush"];
    }

    /// The window's style says full screen (from the start of entering to the start of leaving: Electron's
    /// `IsFullscreen`).
    pub fn in_full_screen(window: Id) -> bool {
        msg![u64; window, "styleMask"] & STYLE_FULL_SCREEN != 0
    }

    /// On screen: ordered in and not in the Dock.
    pub fn on_screen(window: Id) -> bool {
        msg![bool; window, "isVisible"] && !msg![bool; window, "isMiniaturized"]
    }

    pub fn toggle_full_screen(window: Id) {
        msg![(); window, "toggleFullScreen:", std::ptr::null_mut::<c_void>() => Id];
    }

    /// Shown in front without taking the focus (Electron's `showInactive`).
    pub fn order_front_regardless(window: Id) {
        msg![(); window, "orderFrontRegardless"];
    }

    /// Ordered out, AppKit's animation with it (the window's default animation behavior: the closing one).
    pub fn order_out(window: Id) {
        msg![(); window, "orderOut:", std::ptr::null_mut::<c_void>() => Id];
    }

    /// Ordered out for good, off the screen when this returns whatever this thread does next: it runs that animation, and
    /// a window whose page took 600 ms over its last events left the screen after 929, once they were over.
    pub fn order_out_at_once(window: Id) {
        msg![(); window, "setAnimationBehavior:", 2isize => isize]; // NSWindowAnimationBehaviorNone
        order_out(window);
        flush();
    }

    pub fn window_number(window: Id) -> isize {
        msg![isize; window, "windowNumber"]
    }

    /// The window server's (on screen, alpha) for a window, None when it lists it no more.
    pub fn server_state(number: isize) -> Option<(bool, f64)> {
        // SAFETY: CoreGraphics' copy, released here; its values read by their documented types.
        unsafe {
            let list = CGWindowListCopyWindowInfo(INCLUDING_WINDOW, number as u32);
            if list.is_null() {
                return None;
            }
            let state = (CFArrayGetCount(list) > 0).then(|| {
                let d = CFArrayGetValueAtIndex(list, 0);
                let on = CFDictionaryGetValue(d, kCGWindowIsOnscreen);
                let on = !on.is_null() && CFBooleanGetValue(on);
                let a = CFDictionaryGetValue(d, kCGWindowAlpha);
                let mut alpha = 1.0f64;
                if !a.is_null() {
                    CFNumberGetValue(a, CF_DOUBLE, (&mut alpha as *mut f64).cast());
                }
                (on, alpha)
            });
            CFRelease(list);
            state
        }
    }

    static PHASE: AtomicU8 = AtomicU8::new(0);
    static NEWS: AtomicU64 = AtomicU64::new(0);
    static WATCHING: AtomicBool = AtomicBool::new(false);
    static OCCLUSION: AtomicU8 = AtomicU8::new(Occlusion::NotSeenYet as u8);
    /// When the window was last put on screen before anything of it was seen.
    static PUT_ON_SCREEN: Mutex<Option<Instant>> = Mutex::new(None);

    fn occlusion() -> Occlusion {
        Occlusion::from_u8(OCCLUSION.load(Ordering::SeqCst))
    }

    /// The window is put on screen now (`show`): `covered` counts from here until something of it is seen.
    pub fn put_on_screen() {
        if occlusion() == Occlusion::NotSeenYet {
            *PUT_ON_SCREEN.lock().unwrap() = Some(Instant::now());
        }
    }

    extern "C" fn occlusion_changed(_: Id, _: Sel, notification: Id) {
        const VISIBLE: u64 = 1 << 1; // NSWindowOcclusionStateVisible
        let seen = msg![u64; msg![Id; notification, "object"], "occlusionState"] & VISIBLE != 0;
        let next = occlusion().told(seen);
        if next == Occlusion::NotSeenYet {
            return;
        }
        OCCLUSION.store(next as u8, Ordering::SeqCst);
        super::trace(if seen { "window: seen" } else { "window: covered" });
        crate::js::wake();
    }

    /// Whether nothing of the window can be seen now (`Occlusion::covered`). Never with FROGLIGHT_OCCLUDED=0 (a run whose
    /// frames are read on a locked session).
    pub fn covered() -> bool {
        static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        occlusion().covered(PUT_ON_SCREEN.lock().unwrap().map(|t| t.elapsed()))
            && !*OFF.get_or_init(|| std::env::var_os("FROGLIGHT_OCCLUDED").is_some_and(|v| v == "0"))
    }

    fn note(phase: Phase, what: &str) {
        PHASE.store(phase as u8, Ordering::SeqCst);
        NEWS.fetch_add(1, Ordering::SeqCst);
        super::trace(what);
    }
    extern "C" fn will_enter(_: Id, _: Sel, _: Id) {
        note(Phase::Entering, "full screen: will enter");
    }
    extern "C" fn did_enter(_: Id, _: Sel, _: Id) {
        note(Phase::FullScreen, "full screen: did enter");
    }
    extern "C" fn will_exit(_: Id, _: Sel, _: Id) {
        note(Phase::Exiting, "full screen: will exit");
    }
    extern "C" fn did_exit(_: Id, _: Sel, _: Id) {
        note(Phase::Windowed, "full screen: did exit");
    }

    /// AppKit's full-screen and occlusion notifications for the window followed from now on (one window a process:
    /// FrogLight's).
    pub fn watch(window: Id) {
        if WATCHING.swap(true, Ordering::SeqCst) {
            return;
        }
        // SAFETY: a class of ours registered once; the observer object lives as long as the process.
        unsafe {
            let sel = |name: &'static [u8]| sel_registerName(name.as_ptr().cast());
            let mut class = objc_allocateClassPair(objc_getClass(c"NSObject".as_ptr()), c"FrogLightFullScreenWatch".as_ptr(), 0);
            if class.is_null() {
                class = objc_getClass(c"FrogLightFullScreenWatch".as_ptr());
            } else {
                let types = c"v@:@".as_ptr();
                class_addMethod(class, sel(b"willEnter:\0"), will_enter as *const c_void, types);
                class_addMethod(class, sel(b"didEnter:\0"), did_enter as *const c_void, types);
                class_addMethod(class, sel(b"willExit:\0"), will_exit as *const c_void, types);
                class_addMethod(class, sel(b"didExit:\0"), did_exit as *const c_void, types);
                class_addMethod(class, sel(b"occlusionChanged:\0"), occlusion_changed as *const c_void, types);
                objc_registerClassPair(class);
            }
            let observer = msg![Id; msg![Id; class, "alloc"], "init"];
            let center = msg![Id; objc_getClass(c"NSNotificationCenter".as_ptr()), "defaultCenter"];
            for (name, method) in [
                (NSWindowWillEnterFullScreenNotification, &b"willEnter:\0"[..]),
                (NSWindowDidEnterFullScreenNotification, b"didEnter:\0"),
                (NSWindowWillExitFullScreenNotification, b"willExit:\0"),
                (NSWindowDidExitFullScreenNotification, b"didExit:\0"),
                (NSWindowDidChangeOcclusionStateNotification, b"occlusionChanged:\0"),
            ] {
                msg![(); center, "addObserver:selector:name:object:", observer => Id, sel(method) => Sel, name => Id, window => Id];
            }
        }
        // (A window already in full screen when followed: its style says so.)
        if in_full_screen(window) {
            note(Phase::FullScreen, "full screen: already");
        }
    }

    /// The notifications' count so far and the last phase they told.
    pub fn full_screen_news() -> (u64, Phase) {
        (NEWS.load(Ordering::SeqCst), Phase::from_u8(PHASE.load(Ordering::SeqCst)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window opened behind others or with the screen locked, never seen, rests as a covered one twenty seconds after
    /// it was put on screen, not before (its first frames are drawn for the moment it is seen) and not while it is
    /// hidden; seen at last, its pages are drawn at once, and covered again they rest at once.
    #[test]
    fn a_window_nobody_saw_is_covered_once_it_had_the_time_to_open() {
        let (opening, long) = (Some(Duration::from_secs(19)), Some(Duration::from_secs(20)));
        let never = Occlusion::NotSeenYet;
        assert!(!never.covered(None), "hidden: its pages are drawn before it is shown");
        assert!(!never.covered(opening), "it opens");
        assert!(never.covered(long), "nobody looks");
        assert!(never.told(false).covered(long) && !never.told(false).covered(opening), "said unseen while it opens");
        let seen = never.told(false).told(true);
        assert!(!seen.covered(long), "seen at last, however late");
        assert!(seen.told(false).covered(opening), "seen, then covered: at once");
        assert!(!seen.told(false).told(true).covered(long), "and seen again");
    }

    /// setBounds's partial bounds: what was not given is the window's; the size within its limits (Electron's check,
    /// as setFrame makes none); a side of 0 is no limit.
    #[test]
    fn a_frame_asked_is_completed_and_kept_within_the_limits() {
        let now = (300, 260, 640, 400);
        let all = Asked { x: Some(200), y: Some(160), width: Some(900), height: Some(560) };
        assert_eq!(all.resolve(now, None, None), (200, 160, 900, 560));
        // setSize: the top left stays; setPosition: the size stays.
        assert_eq!(Asked { width: Some(800), height: Some(500), ..Asked::default() }.resolve(now, None, None), (300, 260, 800, 500));
        assert_eq!(Asked { x: Some(420), y: Some(300), ..Asked::default() }.resolve(now, None, None), (420, 300, 640, 400));
        // A width of 0 is none given.
        assert_eq!(Asked { width: Some(0), height: Some(300), ..Asked::default() }.resolve(now, None, None), (300, 260, 640, 300));
        // Limits: min 700 x 450, max 800 (height free).
        let (min, max) = (Some((700, 450)), Some((800, 0)));
        assert_eq!(all.resolve(now, min, max), (200, 160, 800, 560));
        assert_eq!(Asked { width: Some(100), height: Some(100), ..Asked::default() }.resolve(now, min, max), (300, 260, 700, 450));
        assert_eq!(clamp_size((5000, 5000), Some((0, 0)), Some((0, 900))), (5000, 900));
    }

    /// Two frames asked before the first glided are one: the later's sides over the earlier's.
    #[test]
    fn frames_asked_one_after_the_other_are_merged() {
        let size = Asked { width: Some(800), height: Some(500), ..Asked::default() };
        let position = Asked { x: Some(420), y: Some(300), ..Asked::default() };
        assert_eq!(size.then(position), Asked { x: Some(420), y: Some(300), width: Some(800), height: Some(500) });
        let wider = Asked { width: Some(1000), ..Asked::default() };
        assert_eq!(size.then(position).then(wider).width, Some(1000));
        assert_eq!(size.then(position).then(wider).height, Some(500));
    }

    /// Cocoa's y counts up from the primary screen's bottom: a window whose content's top left is 260 points under the
    /// screen's top, 400 tall, on a screen 982 tall, has its content's bottom 322 points over the screen's bottom.
    #[test]
    fn top_left_bounds_are_flipped_into_cocoa_coordinates() {
        assert_eq!(to_cocoa((300, 260, 640, 400), 982.0), Rect { x: 300.0, y: 322.0, width: 640.0, height: 400.0 });
        // A window above the primary screen (a screen placed over it): negative y, higher in Cocoa's.
        assert_eq!(to_cocoa((10, -500, 100, 100), 1000.0).y, 1400.0);
    }

    /// setFullScreen(true): toggled at once from windowed, the transition marked before AppKit's first notification; the
    /// notifications move it on; reported full screen from did-enter to did-exit.
    #[test]
    fn full_screen_is_toggled_and_followed_through_its_transition() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut f = FullScreen::new(t0);
        assert!(!f.step(ms(0), true, false), "nothing asked");
        f.want(true);
        assert!(f.step(ms(1), true, false));
        assert_eq!(f.phase(), Phase::Entering);
        assert!(!f.reported());
        // Older news (none yet: count 0) does not undo the transition marked here.
        f.observe(0, Phase::Windowed, ms(2));
        assert_eq!(f.phase(), Phase::Entering);
        f.observe(1, Phase::Entering, ms(5));
        f.observe(2, Phase::FullScreen, ms(600));
        assert!(f.reported());
        assert!(!f.step(ms(601), true, true), "there already");
        f.want(true);
        assert!(!f.step(ms(602), true, true), "asked again: nothing");
        f.want(false);
        assert!(f.step(ms(700), true, true));
        assert_eq!(f.phase(), Phase::Exiting);
        assert!(f.reported(), "full screen until did-exit");
        f.observe(3, Phase::Exiting, ms(701));
        f.observe(4, Phase::Windowed, ms(1300));
        assert!(!f.reported());
    }

    /// A request during a transition waits for its end (AppKit ignores a toggle meanwhile, Electron queues it); the last
    /// request wins; a window that cannot (hidden, minimized) keeps the request for later.
    #[test]
    fn a_full_screen_request_during_a_transition_waits_for_its_end() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut f = FullScreen::new(t0);
        f.want(true);
        assert!(f.step(ms(0), true, false));
        f.want(false);
        assert!(!f.step(ms(100), true, true), "entering: the exit waits");
        f.observe(1, Phase::Entering, ms(101));
        assert!(!f.step(ms(200), true, true));
        f.observe(2, Phase::FullScreen, ms(600));
        assert!(!f.step(ms(601), true, true), "entered: told first (the window's events see it)");
        assert!(f.reported());
        assert!(f.step(ms(617), true, true), "then the exit");
        assert_eq!(f.phase(), Phase::Exiting);
        f.observe(3, Phase::Exiting, ms(602));
        f.observe(4, Phase::Windowed, ms(1200));
        // Hidden: kept until the window can.
        f.want(true);
        assert!(!f.step(ms(1300), false, false));
        assert!(f.step(ms(1400), true, false));
        // Asked and taken back before the window could: nothing.
        let mut g = FullScreen::new(t0);
        g.want(true);
        g.want(false);
        assert!(!g.step(ms(0), true, false));
    }

    /// The green button: AppKit's notifications alone move it (nothing asked).
    #[test]
    fn the_green_buttons_full_screen_is_followed() {
        let t0 = Instant::now();
        let mut f = FullScreen::new(t0);
        f.observe(1, Phase::Entering, t0);
        assert!(!f.step(t0, true, true));
        f.observe(2, Phase::FullScreen, t0 + Duration::from_millis(600));
        assert!(f.reported());
    }

    /// A transition AppKit never ends (a refused toggle) is over after TRANSITION_LIMIT, where the window's style says.
    #[test]
    fn a_transition_never_ended_is_taken_back_from_the_style() {
        let t0 = Instant::now();
        let mut f = FullScreen::new(t0);
        f.want(true);
        assert!(f.step(t0, true, false));
        let late = t0 + TRANSITION_LIMIT + Duration::from_millis(1);
        assert!(!f.step(t0 + Duration::from_millis(2000), true, false));
        assert_eq!(f.phase(), Phase::Entering);
        assert!(!f.step(late, true, false));
        assert_eq!(f.phase(), Phase::Windowed);
        // Asked again then: toggled again.
        f.want(true);
        assert!(f.step(late, true, false));
    }

    /// A closing window is kept until the window server shows it no more, CLOSE_LIMIT at most.
    #[test]
    fn a_closing_window_waits_for_its_animation_and_no_longer() {
        let t0 = Instant::now();
        let c = Closing { started: t0, number: 1 };
        let at = |n: u64| t0 + Duration::from_millis(n);
        assert!(!c.over(at(50), Some((true, 0.6))));
        assert!(c.over(at(200), Some((true, 0.0))));
        assert!(c.over(at(200), Some((false, 1.0))));
        assert!(c.over(at(10), None));
        assert!(c.over(at(500), Some((true, 0.9))));
    }

    /// Going full screen and back sends no maximize or unmaximize: the window zoomed to the screen meanwhile is not
    /// maximized; windowed again, it is what the engine says.
    #[test]
    fn full_screen_is_no_maximize() {
        for phase in [Phase::Entering, Phase::FullScreen, Phase::Exiting] {
            assert!(!maximized(phase, || true, false), "{phase:?}");
            assert!(maximized(phase, || false, true), "{phase:?}");
        }
        assert!(maximized(Phase::Windowed, || true, false));
        assert!(!maximized(Phase::Windowed, || false, true));
    }

    /// A line said to a pipe nobody reads (the Electron app's process ended as its window closes) is dropped: the
    /// window's process goes on, its closing animation with it (a print panicked there, the window gone at once).
    #[test]
    fn a_line_said_to_nobody_does_not_end_the_process() {
        struct Gone;
        impl std::io::Write for Gone {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
        }
        say(&mut Gone, format_args!("froglight: start-up snapshot taken on closing ({} KB)", 12));
        let mut read = Vec::new();
        say(&mut read, format_args!("window: {} closing", 1));
        assert_eq!(read, b"window: 1 closing\n");
    }
}
