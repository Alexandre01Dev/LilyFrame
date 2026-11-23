//! WebKitGTK (Linux) off screen, the same on X11 and Wayland, with no crate: GTK 3, WebKitGTK 4.1 (or 4.0), GLib,
//! GObject, cairo and JavaScriptCore loaded with `dlopen`, their functions declared by hand. The web view sits in a
//! `GtkOffscreenWindow` (no window on any display, so nothing to embed: on Wayland a client cannot place a window of its
//! own inside another's) on one GTK thread running GTK's main loop, painted in software; its surface is copied to RGBA
//! about 30 times a second while something moves (twice a second at rest). Input goes in as GDK events. WebKitGTK has
//! no suspension: a suspension is refused, and the life cycle unloads the view instead.
//!
//! NOT RUN: written on Windows and type-checked there (`cargo check --features check-backends`).

#![allow(clippy::missing_safety_doc, unused_unsafe)]
// Type-checked on other platforms too (check-backends), where nothing calls it.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use crate::view::*;
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

type P = *mut c_void;

/// Every function used, from the libraries loaded at the first view.
struct Gtk {
    gtk_init_check: unsafe extern "C" fn(P, P) -> i32,
    gtk_main: unsafe extern "C" fn(),
    gtk_offscreen_window_new: unsafe extern "C" fn() -> P,
    gtk_offscreen_window_get_surface: unsafe extern "C" fn(P) -> P,
    gtk_container_add: unsafe extern "C" fn(P, P),
    gtk_widget_set_size_request: unsafe extern "C" fn(P, i32, i32),
    gtk_window_resize: unsafe extern "C" fn(P, i32, i32),
    gtk_widget_show_all: unsafe extern "C" fn(P),
    gtk_widget_destroy: unsafe extern "C" fn(P),
    gtk_widget_get_window: unsafe extern "C" fn(P) -> P,
    gtk_main_do_event: unsafe extern "C" fn(P),
    gdk_event_new: unsafe extern "C" fn(i32) -> P,
    gdk_event_free: unsafe extern "C" fn(P),
    gdk_event_set_device: unsafe extern "C" fn(P, P),
    gdk_display_get_default: unsafe extern "C" fn() -> P,
    gdk_display_get_default_seat: unsafe extern "C" fn(P) -> P,
    gdk_seat_get_pointer: unsafe extern "C" fn(P) -> P,
    gdk_seat_get_keyboard: unsafe extern "C" fn(P) -> P,
    gdk_unicode_to_keyval: unsafe extern "C" fn(u32) -> u32,
    g_idle_add: unsafe extern "C" fn(unsafe extern "C" fn(P) -> i32, P) -> u32,
    g_timeout_add: unsafe extern "C" fn(u32, unsafe extern "C" fn(P) -> i32, P) -> u32,
    g_free: unsafe extern "C" fn(P),
    g_object_ref: unsafe extern "C" fn(P) -> P,
    g_signal_connect_data: unsafe extern "C" fn(P, *const c_char, P, P, P, u32) -> u64,
    cairo_image_surface_create: unsafe extern "C" fn(i32, i32, i32) -> P,
    cairo_create: unsafe extern "C" fn(P) -> P,
    cairo_set_source_surface: unsafe extern "C" fn(P, P, f64, f64),
    cairo_paint: unsafe extern "C" fn(P),
    cairo_destroy: unsafe extern "C" fn(P),
    cairo_surface_flush: unsafe extern "C" fn(P),
    cairo_image_surface_get_data: unsafe extern "C" fn(P) -> *mut u8,
    cairo_image_surface_get_stride: unsafe extern "C" fn(P) -> i32,
    cairo_surface_destroy: unsafe extern "C" fn(P),
    webkit_web_view_new: unsafe extern "C" fn() -> P,
    webkit_web_view_get_settings: unsafe extern "C" fn(P) -> P,
    webkit_settings_set_hardware_acceleration_policy: unsafe extern "C" fn(P, i32),
    webkit_settings_set_allow_file_access_from_file_urls: unsafe extern "C" fn(P, i32),
    webkit_web_view_set_background_color: unsafe extern "C" fn(P, *const [f64; 4]),
    webkit_web_view_get_user_content_manager: unsafe extern "C" fn(P) -> P,
    webkit_user_style_sheet_new: unsafe extern "C" fn(*const c_char, i32, i32, P, P) -> P,
    webkit_user_content_manager_add_style_sheet: unsafe extern "C" fn(P, P),
    webkit_user_script_new: unsafe extern "C" fn(*const c_char, i32, i32, P, P) -> P,
    webkit_user_content_manager_add_script: unsafe extern "C" fn(P, P),
    webkit_user_content_manager_register_script_message_handler: unsafe extern "C" fn(P, *const c_char) -> i32,
    webkit_web_view_load_html: unsafe extern "C" fn(P, *const c_char, *const c_char),
    webkit_web_view_load_uri: unsafe extern "C" fn(P, *const c_char),
    webkit_web_view_get_uri: unsafe extern "C" fn(P) -> *const c_char,
    webkit_web_view_get_title: unsafe extern "C" fn(P) -> *const c_char,
    webkit_web_view_reload: unsafe extern "C" fn(P),
    webkit_web_view_go_back: unsafe extern "C" fn(P),
    webkit_web_view_go_forward: unsafe extern "C" fn(P),
    webkit_web_view_can_go_back: unsafe extern "C" fn(P) -> i32,
    webkit_web_view_can_go_forward: unsafe extern "C" fn(P) -> i32,
    webkit_web_view_run_javascript: unsafe extern "C" fn(P, *const c_char, P, unsafe extern "C" fn(P, P, P), P),
    webkit_web_view_run_javascript_finish: unsafe extern "C" fn(P, P, *mut P) -> P,
    webkit_javascript_result_get_js_value: unsafe extern "C" fn(P) -> P,
    webkit_javascript_result_unref: unsafe extern "C" fn(P),
    jsc_value_to_json: unsafe extern "C" fn(P, u32) -> *mut c_char,
}

unsafe fn open(names: &[&str]) -> Result<P, String> {
    crate::dl::open(names)
}

macro_rules! load {
    ($($lib:ident: $($name:ident),+;)+) => {{
        Gtk { $($($name: {
            let f = crate::dl::symbol($lib, stringify!($name))?;
            unsafe { std::mem::transmute::<P, _>(f) }
        },)+)+ }
    }};
}

fn gtk() -> Result<&'static Gtk, String> {
    static GTK: OnceLock<Result<Gtk, String>> = OnceLock::new();
    GTK.get_or_init(|| unsafe {
        let webkit = open(&["libwebkit2gtk-4.1.so.0", "libwebkit2gtk-4.0.so.37"]).map_err(|_| "WebKitGTK (libwebkit2gtk-4.1) is not installed".to_string())?;
        let jsc = open(&["libjavascriptcoregtk-4.1.so.0", "libjavascriptcoregtk-4.0.so.18"])?;
        let gtk = open(&["libgtk-3.so.0"]).map_err(|_| "GTK 3 is not installed".to_string())?;
        let gdk = open(&["libgdk-3.so.0"])?;
        let glib = open(&["libglib-2.0.so.0"])?;
        let gobject = open(&["libgobject-2.0.so.0"])?;
        let cairo = open(&["libcairo.so.2"])?;
        Ok(load! {
            gtk: gtk_init_check, gtk_main, gtk_offscreen_window_new, gtk_offscreen_window_get_surface, gtk_container_add,
                gtk_widget_set_size_request, gtk_window_resize, gtk_widget_show_all, gtk_widget_destroy, gtk_widget_get_window,
                gtk_main_do_event;
            gdk: gdk_event_new, gdk_event_free, gdk_event_set_device, gdk_display_get_default, gdk_display_get_default_seat,
                gdk_seat_get_pointer, gdk_seat_get_keyboard, gdk_unicode_to_keyval;
            glib: g_idle_add, g_timeout_add, g_free;
            gobject: g_object_ref, g_signal_connect_data;
            cairo: cairo_image_surface_create, cairo_create, cairo_set_source_surface, cairo_paint, cairo_destroy,
                cairo_surface_flush, cairo_image_surface_get_data, cairo_image_surface_get_stride, cairo_surface_destroy;
            webkit: webkit_web_view_new, webkit_web_view_get_settings, webkit_settings_set_hardware_acceleration_policy,
                webkit_settings_set_allow_file_access_from_file_urls, webkit_web_view_set_background_color,
                webkit_web_view_get_user_content_manager, webkit_user_style_sheet_new, webkit_user_content_manager_add_style_sheet,
                webkit_user_script_new, webkit_user_content_manager_add_script,
                webkit_user_content_manager_register_script_message_handler, webkit_web_view_load_html, webkit_web_view_load_uri,
                webkit_web_view_get_uri, webkit_web_view_get_title, webkit_web_view_reload, webkit_web_view_go_back,
                webkit_web_view_go_forward, webkit_web_view_can_go_back, webkit_web_view_can_go_forward,
                webkit_web_view_run_javascript, webkit_web_view_run_javascript_finish, webkit_javascript_result_get_js_value,
                webkit_javascript_result_unref;
            jsc: jsc_value_to_json;
        })
    })
    .as_ref()
    .map_err(|e| e.clone())
}

// ---- GTK's thread: one for every view, work posted with g_idle_add. ----

type Job = Box<dyn FnOnce() + Send>;
static JOBS: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());

fn post(job: impl FnOnce() + Send + 'static) {
    let Ok(g) = gtk() else { return };
    JOBS.lock().unwrap_or_else(|e| e.into_inner()).push_back(Box::new(job));
    unsafe { (g.g_idle_add)(drain, null_mut()) };
}

unsafe extern "C" fn drain(_: P) -> i32 {
    loop {
        let job = JOBS.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
        match job {
            Some(job) => job(),
            None => return 0, // G_SOURCE_REMOVE
        }
    }
}

fn start_gtk() -> Result<(), String> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    STARTED
        .get_or_init(|| {
            let g = gtk()?;
            let (ready, started) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .name("LilyFrame GTK".into())
                .spawn(move || unsafe {
                    if (g.gtk_init_check)(null_mut(), null_mut()) == 0 {
                        let _ = ready.send(Err("GTK could not open a display (DISPLAY or WAYLAND_DISPLAY)".to_string()));
                        return;
                    }
                    let _ = ready.send(Ok(()));
                    (g.gtk_main)();
                })
                .map_err(|e| e.to_string())?;
            started.recv().map_err(|_| "GTK's thread ended".to_string())?
        })
        .clone()
}

/// Why no WebKitGTK view can start here, or None.
pub fn unavailable() -> Option<String> {
    gtk().err().or_else(|| start_gtk().err())
}

/// The view's GTK side, touched on GTK's thread only.
struct Side {
    shared: Arc<Shared>,
    window: P,
    view: P,
    size: (i32, i32),
    last_copy: Instant,
    closed: bool,
}

#[derive(Clone, Copy)]
struct Handle(*mut Side);
unsafe impl Send for Handle {}

impl Handle {
    /// Runs on GTK's thread with the view's side.
    fn with(self, f: impl FnOnce(&Gtk, &mut Side) + Send + 'static) {
        let handle = self;
        post(move || {
            let handle = handle;
            let side = unsafe { &mut *handle.0 };
            if let Ok(g) = gtk() {
                if !side.closed {
                    f(g, side);
                }
            }
        });
    }
}

pub struct WebKitGtk {
    side: Handle,
    shared: Arc<Shared>,
    size: Option<(i32, i32, f32)>,
}

impl WebKitGtk {
    pub fn start(shared: Arc<Shared>, _data_folder: Option<String>) -> Result<WebKitGtk, String> {
        start_gtk()?;
        let side = Handle(Box::into_raw(Box::new(Side {
            shared: shared.clone(),
            window: null_mut(),
            view: null_mut(),
            size: (300, 150),
            last_copy: Instant::now(),
            closed: false,
        })));
        side.with(|g, s| unsafe {
            let user = side_pointer(s);
            create_view(g, s, user)
        });
        Ok(WebKitGtk { side, shared, size: None })
    }
}

fn side_pointer(side: &mut Side) -> P {
    side as *mut Side as P
}

unsafe fn create_view(g: &Gtk, s: &mut Side, user: P) {
    unsafe {
        s.window = (g.gtk_offscreen_window_new)();
        s.view = (g.webkit_web_view_new)();
        let settings = (g.webkit_web_view_get_settings)(s.view);
        // Painted in software: the offscreen window's surface then holds the page.
        (g.webkit_settings_set_hardware_acceleration_policy)(settings, 2);
        (g.webkit_settings_set_allow_file_access_from_file_urls)(settings, 1);
        // The page's messages: window.chrome.webview.postMessage as WebView2 has it, through a handler named lily.
        let manager = (g.webkit_web_view_get_user_content_manager)(s.view);
        let name = c"lily";
        (g.webkit_user_content_manager_register_script_message_handler)(manager, name.as_ptr());
        let bridge = c"window.chrome = window.chrome || {}; window.chrome.webview = { postMessage: (v) => window.webkit.messageHandlers.lily.postMessage(JSON.stringify(v)), addEventListener: (t, f) => window.addEventListener('lily-' + t, f) };";
        let script = (g.webkit_user_script_new)(bridge.as_ptr(), 0, 0, null_mut(), null_mut());
        (g.webkit_user_content_manager_add_script)(manager, script);
        (g.g_signal_connect_data)(manager, c"script-message-received::lily".as_ptr(), on_message as P, user, null_mut(), 0);
        (g.g_signal_connect_data)(s.view, c"load-changed".as_ptr(), on_load as P, user, null_mut(), 0);
        (g.g_signal_connect_data)(s.view, c"notify::title".as_ptr(), on_title as P, user, null_mut(), 0);
        (g.gtk_container_add)(s.window, s.view);
        (g.gtk_widget_set_size_request)(s.view, s.size.0, s.size.1);
        (g.gtk_window_resize)(s.window, s.size.0, s.size.1);
        (g.gtk_widget_show_all)(s.window);
        (g.g_timeout_add)(33, tick, user);
    }
}

unsafe fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
}

unsafe extern "C" fn on_load(view: P, event: i32, user: P) {
    // WEBKIT_LOAD_FINISHED
    if event != 3 {
        return;
    }
    let s = unsafe { &mut *(user as *mut Side) };
    let Ok(g) = gtk() else { return };
    let address = unsafe { text((g.webkit_web_view_get_uri)(view)) };
    s.shared.push(Event::Navigated { address, ok: true });
    let (back, forward) = unsafe { ((g.webkit_web_view_can_go_back)(view) != 0, (g.webkit_web_view_can_go_forward)(view) != 0) };
    s.shared.push(Event::History { back, forward });
}

unsafe extern "C" fn on_title(view: P, _spec: P, user: P) {
    let s = unsafe { &mut *(user as *mut Side) };
    let Ok(g) = gtk() else { return };
    s.shared.push(Event::Title(unsafe { text((g.webkit_web_view_get_title)(view)) }));
}

unsafe extern "C" fn on_message(_manager: P, result: P, user: P) {
    let s = unsafe { &mut *(user as *mut Side) };
    let Ok(g) = gtk() else { return };
    unsafe {
        // The page sent JSON.stringify(value): a JS string whose own JSON is the value's JSON quoted once more.
        let value = (g.webkit_javascript_result_get_js_value)(result);
        let json = (g.jsc_value_to_json)(value, 0);
        let quoted = text(json);
        (g.g_free)(json as P);
        s.shared.push(Event::Message(crate::text::parse_string(&quoted).unwrap_or(quoted)));
    }
}

/// A script's completion: the view's side and the script's id.
struct Script {
    side: *mut Side,
    id: u64,
}

unsafe extern "C" fn on_script(view: P, task: P, user: P) {
    let script = unsafe { Box::from_raw(user as *mut Script) };
    let s = unsafe { &mut *script.side };
    let Ok(g) = gtk() else { return };
    unsafe {
        let mut error = null_mut();
        let result = (g.webkit_web_view_run_javascript_finish)(view, task, &mut error);
        if result.is_null() {
            s.shared.push(Event::Script { id: script.id, ok: false, json: "null".into() });
            return;
        }
        let json = (g.jsc_value_to_json)((g.webkit_javascript_result_get_js_value)(result), 0);
        let text = text(json);
        (g.g_free)(json as P);
        (g.webkit_javascript_result_unref)(result);
        s.shared.push(Event::Script { id: script.id, ok: true, json: if text.is_empty() { "null".into() } else { text } });
    }
}

// The offscreen window's surface, copied to straight RGBA, top row first: often while something moves, else rarely.
unsafe extern "C" fn tick(user: P) -> i32 {
    let s = unsafe { &mut *(user as *mut Side) };
    if s.closed {
        // The view is gone: its side with it, and this timer.
        drop(unsafe { Box::from_raw(user as *mut Side) });
        return 0;
    }
    let Ok(g) = gtk() else { return 0 };
    let active = s.shared.lock().active_at.elapsed() < Duration::from_millis(1500);
    if !active && s.last_copy.elapsed() < Duration::from_millis(500) {
        return 1;
    }
    s.last_copy = Instant::now();
    unsafe {
        let surface = (g.gtk_offscreen_window_get_surface)(s.window);
        if surface.is_null() {
            return 1;
        }
        let (width, height) = s.size;
        let image = (g.cairo_image_surface_create)(0, width, height); // CAIRO_FORMAT_ARGB32
        let cr = (g.cairo_create)(image);
        (g.cairo_set_source_surface)(cr, surface, 0.0, 0.0);
        (g.cairo_paint)(cr);
        (g.cairo_destroy)(cr);
        (g.cairo_surface_flush)(image);
        let data = (g.cairo_image_surface_get_data)(image);
        let stride = (g.cairo_image_surface_get_stride)(image) as usize;
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for y in 0..height as usize {
            let row = std::slice::from_raw_parts(data.add(y * stride) as *const u32, width as usize);
            for (x, &p) in row.iter().enumerate() {
                // Premultiplied ARGB in a native 32-bit word.
                let a = p >> 24;
                let (mut r, mut gg, mut b) = ((p >> 16) & 255, (p >> 8) & 255, p & 255);
                if a > 0 && a < 255 {
                    (r, gg, b) = (r * 255 / a, gg * 255 / a, b * 255 / a);
                }
                let at = (y * width as usize + x) * 4;
                rgba[at..at + 4].copy_from_slice(&[r as u8, gg as u8, b as u8, a as u8]);
            }
        }
        (g.cairo_surface_destroy)(image);
        let mut state = s.shared.lock();
        if state.frame != rgba {
            state.frame = rgba;
            (state.width, state.height, state.fresh) = (width, height, true);
            drop(state);
            s.shared.wake();
        }
    }
    1
}

fn state(m: u32) -> u32 {
    (if m & SHIFT != 0 { 1 } else { 0 }) | (if m & CTRL != 0 { 4 } else { 0 }) | (if m & ALT != 0 { 8 } else { 0 }) | (if m & META != 0 { 1 << 26 } else { 0 })
}

fn keyval(g: &Gtk, key: &str) -> u32 {
    match key {
        "Enter" => 0xff0d,
        "Tab" => 0xff09,
        "Backspace" => 0xff08,
        "Escape" => 0xff1b,
        "Delete" => 0xffff,
        "ArrowLeft" => 0xff51,
        "ArrowUp" => 0xff52,
        "ArrowRight" => 0xff53,
        "ArrowDown" => 0xff54,
        "Home" => 0xff50,
        "End" => 0xff57,
        "PageUp" => 0xff55,
        "PageDown" => 0xff56,
        "Shift" => 0xffe1,
        "Control" => 0xffe3,
        "Alt" => 0xffe9,
        "Meta" => 0xffeb,
        k if k.chars().count() == 1 => unsafe { (g.gdk_unicode_to_keyval)(k.chars().next().unwrap() as u32) },
        _ => 0,
    }
}

// The fields every pointer event starts with (GdkEventButton, Motion and Scroll share them; 64-bit layout).
unsafe fn fill(g: &Gtk, event: P, window: P, x: f64, y: f64) {
    unsafe {
        *(event.add(8) as *mut P) = (g.g_object_ref)(window);
        *(event.add(16) as *mut i8) = 1;
        *(event.add(20) as *mut u32) = 0; // GDK_CURRENT_TIME
        *(event.add(24) as *mut f64) = x;
        *(event.add(32) as *mut f64) = y;
    }
}

unsafe fn send_key(g: &Gtk, s: &Side, keyval: u32, down: bool, modifiers: u32) {
    unsafe {
        let window = (g.gtk_widget_get_window)(s.view);
        if window.is_null() {
            return;
        }
        let event = (g.gdk_event_new)(if down { 8 } else { 9 }); // GDK_KEY_PRESS, _RELEASE
        *(event.add(8) as *mut P) = (g.g_object_ref)(window);
        *(event.add(16) as *mut i8) = 1;
        *(event.add(24) as *mut u32) = modifiers;
        *(event.add(28) as *mut u32) = keyval;
        (g.gdk_event_set_device)(event, (g.gdk_seat_get_keyboard)((g.gdk_display_get_default_seat)((g.gdk_display_get_default)())));
        (g.gtk_main_do_event)(event);
        (g.gdk_event_free)(event);
    }
}

impl Drop for WebKitGtk {
    fn drop(&mut self) {
        // The window goes on GTK's thread; the side is freed by its timer once it sees it closed.
        self.side.with(|g, s| unsafe {
            if !s.window.is_null() {
                (g.gtk_widget_destroy)(s.window);
            }
            s.window = null_mut();
            s.view = null_mut();
            s.closed = true;
        });
    }
}

impl Backend for WebKitGtk {
    fn load(&mut self, source: Source) {
        self.shared.touch();
        self.side.with(move |g, s| unsafe {
            if s.view.is_null() {
                return;
            }
            // Transparent where the page has no background (an iframe), else white.
            let background = if source.transparent { [0.0; 4] } else { [1.0; 4] };
            (g.webkit_web_view_set_background_color)(s.view, &background);
            if source.no_scrolling {
                let manager = (g.webkit_web_view_get_user_content_manager)(s.view);
                let sheet = (g.webkit_user_style_sheet_new)(c"html { overflow: hidden !important; }".as_ptr(), 1, 1, null_mut(), null_mut());
                (g.webkit_user_content_manager_add_style_sheet)(manager, sheet);
            }
            if let Some(html) = &source.html {
                let base = source.base_directory.as_ref().map(|d| file_uri(d, true)).unwrap_or_else(|| "about:blank".into());
                let (html, base) = (CString::new(html.replace('\0', " ")).unwrap(), CString::new(base).unwrap());
                (g.webkit_web_view_load_html)(s.view, html.as_ptr(), base.as_ptr());
            } else {
                let uri = match (&source.file, &source.url) {
                    (Some(file), _) => file_uri(file, false),
                    (_, Some(url)) => url.clone(),
                    _ => "about:blank".into(),
                };
                let uri = CString::new(uri).unwrap();
                (g.webkit_web_view_load_uri)(s.view, uri.as_ptr());
            }
        });
    }

    fn resize(&mut self, width: i32, height: i32, scale: f32) {
        let size = (width.max(1), height.max(1), scale.max(1.0));
        if self.size == Some(size) {
            return;
        }
        self.size = Some(size);
        self.shared.touch();
        self.side.with(move |g, s| unsafe {
            s.size = (size.0, size.1);
            if !s.view.is_null() {
                (g.gtk_widget_set_size_request)(s.view, size.0, size.1);
                (g.gtk_window_resize)(s.window, size.0, size.1);
            }
        });
    }

    fn pointer(&mut self, p: Pointer) {
        self.shared.touch();
        self.side.with(move |g, s| unsafe {
            let window = (g.gtk_widget_get_window)(s.view);
            if window.is_null() {
                return;
            }
            let modifiers = state(p.modifiers);
            let event = match p.kind {
                PointerKind::Wheel => {
                    let e = (g.gdk_event_new)(31); // GDK_SCROLL
                    fill(g, e, window, p.x as f64, p.y as f64);
                    *(e.add(40) as *mut u32) = modifiers;
                    *(e.add(44) as *mut i32) = 4; // GDK_SCROLL_SMOOTH, in lines of the wheel
                    *(e.add(72) as *mut f64) = p.wheel_x as f64 / 53.0;
                    *(e.add(80) as *mut f64) = p.wheel_y as f64 / 53.0;
                    e
                }
                PointerKind::Down | PointerKind::Up => {
                    let e = (g.gdk_event_new)(if p.kind == PointerKind::Down { 4 } else { 7 });
                    fill(g, e, window, p.x as f64, p.y as f64);
                    *(e.add(48) as *mut u32) = modifiers;
                    *(e.add(52) as *mut u32) = match p.button {
                        1 => 3,
                        2 => 2,
                        _ => 1,
                    };
                    e
                }
                _ => {
                    let e = (g.gdk_event_new)(3); // GDK_MOTION_NOTIFY
                    let (x, y) = if p.kind == PointerKind::Leave { (-1.0, -1.0) } else { (p.x as f64, p.y as f64) };
                    fill(g, e, window, x, y);
                    *(e.add(48) as *mut u32) = modifiers;
                    e
                }
            };
            (g.gdk_event_set_device)(event, (g.gdk_seat_get_pointer)((g.gdk_display_get_default_seat)((g.gdk_display_get_default)())));
            (g.gtk_main_do_event)(event);
            (g.gdk_event_free)(event);
        });
    }

    fn key(&mut self, down: bool, key: &str, _code: &str, _windows_key_code: i32, modifiers: u32, _repeat: bool) {
        self.shared.touch();
        let key = key.to_string();
        self.side.with(move |g, s| unsafe {
            let k = keyval(g, &key);
            if k != 0 {
                send_key(g, s, k, down, state(modifiers));
            }
        });
    }

    fn text(&mut self, text: &str) {
        self.shared.touch();
        let text = text.to_string();
        self.side.with(move |g, s| unsafe {
            for c in text.chars() {
                let k = (g.gdk_unicode_to_keyval)(c as u32);
                send_key(g, s, k, true, 0);
                send_key(g, s, k, false, 0);
            }
        });
    }

    fn reload(&mut self) {
        self.side.with(|g, s| unsafe { (g.webkit_web_view_reload)(s.view) });
    }

    fn back(&mut self) {
        self.side.with(|g, s| unsafe { (g.webkit_web_view_go_back)(s.view) });
    }

    fn forward(&mut self) {
        self.side.with(|g, s| unsafe { (g.webkit_web_view_go_forward)(s.view) });
    }

    fn execute(&mut self, id: u64, script: &str) {
        let script = CString::new(script.replace('\0', " ")).unwrap();
        self.side.with(move |g, s| unsafe {
            let done = Box::into_raw(Box::new(Script { side: s as *mut Side, id }));
            (g.webkit_web_view_run_javascript)(s.view, script.as_ptr(), null_mut(), on_script, done as P);
        });
    }

    fn post_message(&mut self, json: &str) {
        // The page's window.chrome.webview 'message' event, as WebView2 gives it.
        let script = format!("window.dispatchEvent(Object.assign(new Event('lily-message'), {{ data: {json} }}))");
        self.execute(0, &script);
    }

    fn suspend(&mut self) {
        // WebKitGTK cannot suspend a view: refused, and the life cycle unloads it after its delay.
        self.shared.push(Event::Suspended(false));
    }

    fn resume(&mut self) {}
}

/// A file:// address for a local path (a folder ending in '/').
fn file_uri(path: &str, folder: bool) -> String {
    let mut uri = String::from("file://");
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    if folder && !uri.ends_with('/') {
        uri.push('/');
    }
    uri
}
