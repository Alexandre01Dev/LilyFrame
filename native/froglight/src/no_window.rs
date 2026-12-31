//! A page host without a window (macOS). Its page is drawn into surfaces its window shows (`view_surface`), its input
//! and its answers come by its link: of the engine's window it only ever used the OpenGL context. That window, hidden,
//! cost AppKit's start, an NSWindow and the drawable of a context that shows on a screen, in each page's process and in
//! the spare one. Here the engine is started without a window, on Metal (`engine_init_headless_metal`), or where that
//! cannot be on an OpenGL context made alone (CGL, `engine_init_headless`); what FrogLight asks of a window is answered by
//! the functions below, put in the engine's table in place of its own before anything uses it.

use crate::engine::{CharFn, CursorPosFn, Engine, GlfwWindow, KeyFn, MouseButtonFn, ResizeFn, ScrollFn};
use crate::window_motion::mac;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::time::{Duration, Instant};

/// The window FrogLight believes it has: its number, and its side in points.
const WINDOW: i32 = 1;
const SIDE: i32 = 32;

const PFA_COLOR_SIZE: i32 = 8;
const PFA_ALPHA_SIZE: i32 = 11;
const PFA_ACCELERATED: i32 = 73;
const PFA_CLOSEST_POLICY: i32 = 74;
const PFA_PROFILE: i32 = 99;
/// kCGLOGLPVersion_3_2_Core: the engine's windows ask for the same, and get the newest core version there is.
const PROFILE_CORE: i32 = 0x3200;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(attributes: *const i32, format: *mut *mut c_void, screens: *mut i32) -> i32;
    fn CGLDestroyPixelFormat(format: *mut c_void) -> i32;
    fn CGLCreateContext(format: *mut c_void, share: *mut c_void, context: *mut *mut c_void) -> i32;
    fn CGLSetCurrentContext(context: *mut c_void) -> i32;
    fn CGLDestroyContext(context: *mut c_void) -> i32;
}

static CONTEXT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static HERE: AtomicBool = AtomicBool::new(false);

/// An OpenGL context that shows nowhere, current on this thread; None when the system has none.
fn make_context() -> Option<*mut c_void> {
    // SAFETY: a list ended by 0; the format is destroyed once the context, which keeps what it needs of it, is made.
    unsafe {
        let wanted = [PFA_ACCELERATED, PFA_CLOSEST_POLICY, PFA_PROFILE, PROFILE_CORE, PFA_COLOR_SIZE, 24, PFA_ALPHA_SIZE, 8, 0];
        let (mut format, mut screens, mut context) = (std::ptr::null_mut(), 0, std::ptr::null_mut());
        if CGLChoosePixelFormat(wanted.as_ptr(), &mut format, &mut screens) != 0 || format.is_null() {
            return None;
        }
        let made = CGLCreateContext(format, std::ptr::null_mut(), &mut context);
        CGLDestroyPixelFormat(format);
        if made != 0 || context.is_null() {
            return None;
        }
        if CGLSetCurrentContext(context) != 0 {
            CGLDestroyContext(context);
            return None;
        }
        Some(context)
    }
}

/// Starts the engine without a window by its export `init`: whether it did.
pub(crate) fn start(init: &[u8]) -> bool {
    let Some(init) = crate::engine::symbol(init) else { return false };
    // SAFETY: the engine's export, of that signature, on the thread that will draw, once.
    unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn(i32, i32) -> i32>(init)(SIDE, SIDE) == 0 }
}

/// The same on an OpenGL context of its own.
fn start_on_opengl() -> bool {
    let Some(context) = make_context() else { return false };
    if !start(b"engine_init_headless\0") {
        // SAFETY: the context made above, used by nothing.
        unsafe {
            CGLSetCurrentContext(std::ptr::null_mut());
            CGLDestroyContext(context);
        }
        return false;
    }
    CONTEXT.store(context, Ordering::Relaxed);
    true
}

/// Starts the engine without a window, on Metal if `metal` and it can be had, else on OpenGL, and has `e` say so to whoever
/// asks for a window. False when it cannot (an engine without that mode, no context): nothing is changed then, and the page
/// host has its hidden window.
pub fn take_over(e: &mut Engine, memory_profile: bool, metal: bool) -> bool {
    // (Its thread mode and its memory profile first: what it makes goes by them.)
    // SAFETY: the engine's exports, on the thread that will draw.
    unsafe {
        (e.engine_set_threading_mode)(1);
        if let Some(profile) = e.optional.engine_set_ui_memory_profile {
            profile(memory_profile as i32);
        }
    }
    let on_metal = metal && crate::view_surface::Metal::has(e) && start(b"engine_init_headless_metal\0");
    if on_metal {
        crate::view_surface::Metal::take(e);
    } else if !start_on_opengl() {
        return false;
    }
    HERE.store(true, Ordering::Relaxed);
    e.engine_init = started_already;
    e.window_create = create;
    e.window_make_context_current = make_current;
    e.render_make_context_current = make_current_said;
    e.window_get_size = size;
    e.window_get_framebuffer_size = pixels;
    e.window_poll_events = poll;
    e.window_should_close = zero;
    e.window_is_focused = zero;
    e.window_destroy = nothing;
    e.window_swap_buffers = nothing;
    e.render_swap_buffers = nothing;
    e.window_show = nothing;
    e.window_set_hidden_hint = nothing;
    e.render_set_viewport = nothing;
    e.window_clear = nothing;
    e.window_set_vsync = nothing_to_set;
    e.window_set_title = no_title;
    e.window_set_resize_callback = no_resize;
    e.window_get_glfw_handle = no_handle;
    e.glfw_set_key_callback = no_key;
    e.glfw_set_char_callback = no_char;
    e.glfw_set_mouse_button_callback = no_button;
    e.glfw_set_cursor_pos_callback = no_move;
    e.glfw_set_scroll_callback = no_scroll;
    e.glfw_get_cursor_pos = no_cursor;
    e.glfw_get_clipboard = clipboard;
    e.glfw_set_clipboard = set_clipboard;
    e.frog_cursor_css = no_shape;
    e.frog_cursor_set = no_shape_set;
    let o = &mut e.optional;
    o.window_get_screen = Some(screen);
    o.window_wait_events_timeout = Some(wait);
    o.window_post_empty_event = Some(wake);
    o.window_set_transparency_hint = None;
    o.glfw_get_window_attrib = None;
    o.engine_prepare_context = None;
    o.glfw_set_cursor_enter_callback = None;
    o.glfw_set_cursor_captured = None;
    o.window_scroll_event = None;
    o.engine_debug_post_scroll = None;
    o.window_text_input = None;
    o.window_set_magnify_callback = None;
    o.engine_debug_post_magnify = None;
    o.window_set_decorated = None;
    o.window_is_maximized = None;
    o.window_set_title_regions = None;
    o.window_title_button_state = None;
    o.window_begin_drag = None;
    o.window_install_system_buttons = None;
    o.window_set_corner_radius = None;
    o.window_default_corner_radius = None;
    o.window_maximize = None;
    o.window_restore = None;
    o.window_iconify = None;
    o.window_set_icon_rgba = None;
    o.frog_cursor_from_rgba = None;
    crate::page_wait::start();
    true
}

/// What the page asks of the screen at each of its turns. Each answer is a round trip to the window server, some
/// milliseconds: asked anew every time, they took more than half of a film's page (85 frames a second for 120).
struct Screen {
    scale: f64,
    /// Its rectangle and its work area's.
    areas: Option<([i32; 4], [i32; 4])>,
    hz: Option<f32>,
}

/// The screen, and since when it may be another (`screen_may_differ`).
static SCREEN: Mutex<(Option<Screen>, Option<Instant>)> = Mutex::new((None, None));

/// How long what the screen said is still answered once it may differ: the time a page takes to come. (Asked again at
/// once, macOS's window server answered after 7 to 15 ms, while the first picture of the page waited.)
const SAID_BEFORE: Duration = Duration::from_secs(1);

fn screen_said<T>(of: impl FnOnce(&Screen) -> T) -> T {
    static WATCHED: std::sync::Once = std::sync::Once::new();
    WATCHED.call_once(|| mac::screens_changed(screens_changed));
    let mut said = SCREEN.lock().unwrap_or_else(|e| e.into_inner());
    let (screen, since) = &mut *said;
    if since.is_some_and(|since| since.elapsed() > SAID_BEFORE) {
        (*screen, *since) = (None, None);
    }
    of(screen.get_or_insert_with(|| Screen { scale: mac::primary_scale(), areas: mac::primary_screen(), hz: mac::primary_refresh_rate() }))
}

/// The screen is asked again, soon: its window came to the front, was shown, or is on another one (its Dock is changed
/// from another application's window).
pub fn screen_may_differ() {
    SCREEN.lock().unwrap_or_else(|e| e.into_inner()).1.get_or_insert_with(Instant::now);
}

/// macOS says that a screen came, went, or has another size or rate: asked again at the next turn.
unsafe extern "C" fn screens_changed(_: u32, _: u32, _: *mut c_void) {
    if let Ok(mut said) = SCREEN.try_lock() {
        *said = (None, None);
    }
}

/// The frames a second the screen shows; None when it does not say.
pub fn refresh_rate() -> Option<f32> {
    screen_said(|s| s.hz)
}

/// The screen's pixels a point; None in a process with a window, whose own screen it is. All of the screen is asked for,
/// ahead of the page: the first time AppKit is asked for it, it answers after some ten milliseconds, a hundred on a busy
/// machine, while the first picture of the page waited.
pub fn scale() -> Option<f64> {
    here().then(|| screen_said(|s| s.scale))
}

/// Whether this process has no window (`take_over`).
pub fn here() -> bool {
    HERE.load(Ordering::Relaxed)
}

unsafe extern "C" fn started_already() -> i32 {
    1
}
unsafe extern "C" fn create(_: i32, _: i32, _: *const c_char, _: i32) -> i32 {
    WINDOW
}
unsafe extern "C" fn make_current(_: i32) {
    let context = CONTEXT.load(Ordering::Relaxed);
    if !context.is_null() {
        // SAFETY: the process's one context, which lives as long as it.
        unsafe { CGLSetCurrentContext(context) };
    }
}
unsafe extern "C" fn make_current_said(window: i32) -> i32 {
    // SAFETY: as above.
    unsafe { make_current(window) };
    1
}
unsafe extern "C" fn size(_: i32, width: *mut i32, height: *mut i32) {
    // SAFETY: the caller's two numbers.
    unsafe { (*width, *height) = (SIDE, SIDE) };
}
unsafe extern "C" fn pixels(_: i32, width: *mut i32, height: *mut i32) {
    let side = (f64::from(SIDE) * screen_said(|s| s.scale)).round() as i32;
    // SAFETY: the caller's two numbers.
    unsafe { (*width, *height) = (side, side) };
}
unsafe extern "C" fn poll() {
    crate::page_wait::turn();
}
unsafe extern "C" fn wait(seconds: f64) {
    crate::page_wait::wait(std::time::Duration::from_secs_f64(seconds.max(0.0)));
}
unsafe extern "C" fn wake() {
    crate::page_wait::wake();
}
unsafe extern "C" fn screen(_: i32, monitor: *mut i32, work: *mut i32) -> i32 {
    let Some((whole, free)) = screen_said(|s| s.areas) else { return 0 };
    // SAFETY: four numbers each, as the engine's export writes.
    unsafe {
        std::ptr::copy_nonoverlapping(whole.as_ptr(), monitor, 4);
        std::ptr::copy_nonoverlapping(free.as_ptr(), work, 4);
    }
    1
}
unsafe extern "C" fn clipboard(_: i32) -> *const c_char {
    static LAST: Mutex<Option<CString>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    *last = mac::pasteboard_text().and_then(|text| CString::new(text.replace('\0', "")).ok());
    // (Until the next call, as GLFW's.)
    last.as_ref().map_or(std::ptr::null(), |text| text.as_ptr())
}
unsafe extern "C" fn set_clipboard(_: i32, text: *const c_char) {
    if !text.is_null() {
        // SAFETY: the caller's string, ended by 0.
        mac::set_pasteboard_text(unsafe { CStr::from_ptr(text) });
    }
}

unsafe extern "C" fn zero(_: i32) -> i32 {
    0
}
unsafe extern "C" fn nothing(_: i32) {}
unsafe extern "C" fn nothing_to_set(_: i32, _: i32) {}
unsafe extern "C" fn no_title(_: i32, _: *const c_char) {}
unsafe extern "C" fn no_resize(_: Option<ResizeFn>) {}
unsafe extern "C" fn no_handle(_: i32) -> *mut GlfwWindow {
    std::ptr::null_mut()
}
unsafe extern "C" fn no_key(_: i32, _: Option<KeyFn>) -> Option<KeyFn> {
    None
}
unsafe extern "C" fn no_char(_: i32, _: Option<CharFn>) -> Option<CharFn> {
    None
}
unsafe extern "C" fn no_button(_: i32, _: Option<MouseButtonFn>) -> Option<MouseButtonFn> {
    None
}
unsafe extern "C" fn no_move(_: i32, _: Option<CursorPosFn>) -> Option<CursorPosFn> {
    None
}
unsafe extern "C" fn no_scroll(_: i32, _: Option<ScrollFn>) -> Option<ScrollFn> {
    None
}
unsafe extern "C" fn no_cursor(_: i32, x: *mut f64, y: *mut f64) {
    // SAFETY: the caller's two numbers.
    unsafe { (*x, *y) = (0.0, 0.0) };
}
unsafe extern "C" fn no_shape(_: i32) -> *mut c_void {
    std::ptr::null_mut()
}
unsafe extern "C" fn no_shape_set(_: i32, _: *mut c_void) {}
