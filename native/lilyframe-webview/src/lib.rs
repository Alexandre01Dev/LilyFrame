//! LilyFrame's web view module, native, behind the C ABI of `include/lilyframe_webview.h`, so every host (FrogEngine's
//! C# host, FrogLight without .NET, a C program) runs the same code: the platform's web view off screen (`view.rs`;
//! WebView2 on Windows in `webview2.rs`, with no crate: the SDK's COM interfaces by hand), its pictures decoded to RGBA
//! for the host's texture, and the lazy life cycle that decides when it starts, sleeps and goes (`life.rs`).

pub mod life;
mod png;
mod text;
pub mod view;
#[cfg(windows)]
mod webview2;
// The macOS and Linux backends; `--features check-backends` type-checks them on any platform (cargo check only:
// they link against their platform's libraries).
#[cfg(any(target_os = "macos", target_os = "linux", feature = "check-backends"))]
mod dl;
#[cfg(any(target_os = "linux", feature = "check-backends"))]
mod webkitgtk;
#[cfg(any(target_os = "macos", feature = "check-backends"))]
#[macro_use]
mod wkwebview;
#[cfg(any(target_os = "macos", feature = "check-backends"))]
mod wkplaced;

use life::{Command, Config, Event, Life, State, Stats};
use std::ffi::{CStr, c_char};
use view::{Pointer, PointerKind, Source, View};

pub const LFWV_ABI_VERSION: u32 = 1;

/// The delays (`include/lilyframe_webview.h`'s `lfwv_life_config`).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LfwvLifeConfig {
    /// `LFWV_ABI_VERSION`: a host built against another layout is refused.
    pub abi: u32,
    pub keep_alive: u32,
    pub suspend_after: f64,
    pub unload_after: f64,
    pub idle_after: f64,
}

impl LfwvLifeConfig {
    fn read(config: *const LfwvLifeConfig) -> Option<Config> {
        if config.is_null() {
            return Some(Config::default());
        }
        let config = unsafe { *config };
        (config.abi == LFWV_ABI_VERSION).then_some(Config {
            suspend_after: config.suspend_after,
            unload_after: config.unload_after,
            idle_after: config.idle_after,
            keep_alive: config.keep_alive != 0,
        })
    }
}

/// One web view's life cycle, with its address kept NUL-terminated for `lfwv_life_address`.
pub struct LfwvLife {
    life: Life,
    address: Vec<u8>,
}

#[unsafe(no_mangle)]
pub extern "C" fn lfwv_abi_version() -> u32 {
    LFWV_ABI_VERSION
}

/// The defaults (`config` filled in, its `abi` set).
///
/// # Safety
/// `config` points to writable memory for one `LfwvLifeConfig`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_defaults(config: *mut LfwvLifeConfig) {
    if config.is_null() {
        return;
    }
    let defaults = Config::default();
    unsafe {
        *config = LfwvLifeConfig {
            abi: LFWV_ABI_VERSION,
            keep_alive: defaults.keep_alive as u32,
            suspend_after: defaults.suspend_after,
            unload_after: defaults.unload_after,
            idle_after: defaults.idle_after,
        };
    }
}

/// A new life cycle (Cold), with these delays (null: the defaults); null if `config.abi` is not this library's.
///
/// # Safety
/// `config` is null or points to one `LfwvLifeConfig`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_new(config: *const LfwvLifeConfig) -> *mut LfwvLife {
    match LfwvLifeConfig::read(config) {
        Some(config) => Box::into_raw(Box::new(LfwvLife { life: Life::new(config), address: vec![0] })),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `life` is null or came from `lfwv_life_new` and is not used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_free(life: *mut LfwvLife) {
    if !life.is_null() {
        drop(unsafe { Box::from_raw(life) });
    }
}

fn with<R>(life: *mut LfwvLife, otherwise: R, f: impl FnOnce(&mut LfwvLife) -> R) -> R {
    match unsafe { life.as_mut() } {
        Some(life) => f(life),
        None => otherwise,
    }
}

/// New delays; 0 if `config.abi` is not this library's.
///
/// # Safety
/// `life` came from `lfwv_life_new`; `config` points to one `LfwvLifeConfig`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_configure(life: *mut LfwvLife, config: *const LfwvLifeConfig) -> u32 {
    if config.is_null() {
        return 0;
    }
    match LfwvLifeConfig::read(config) {
        Some(config) => with(life, 0, |l| {
            l.life.configure(config);
            1
        }),
        None => 0,
    }
}

/// The view at `now` (seconds), shown or not: the command (`LFWV_DO_*`) the host carries out now.
///
/// # Safety
/// `life` came from `lfwv_life_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_step(life: *mut LfwvLife, now: f64, visible: u32) -> u32 {
    with(life, Command::None as u32, |l| l.life.step(now, visible != 0) as u32)
}

/// Something happened (`LFWV_EVENT_*`); unknown events are ignored.
///
/// # Safety
/// `life` came from `lfwv_life_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_note(life: *mut LfwvLife, now: f64, event: u32) {
    let event = match event {
        1 => Event::Input,
        2 => Event::Frame,
        3 => Event::Suspended,
        4 => Event::SuspendFailed,
        5 => Event::Navigate,
        _ => return,
    };
    with(life, (), |l| l.life.note(now, event));
}

/// `LFWV_STATE_*`.
///
/// # Safety
/// `life` came from `lfwv_life_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_state(life: *mut LfwvLife) -> u32 {
    with(life, State::Cold as u32, |l| l.life.state() as u32)
}

/// When `lfwv_life_step` next has something to do if nothing changes (seconds, the clock of `now`); negative: nothing.
///
/// # Safety
/// `life` came from `lfwv_life_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_deadline(life: *mut LfwvLife) -> f64 {
    with(life, -1.0, |l| l.life.deadline().unwrap_or(-1.0))
}

/// Whether the host must keep checking whether the view is shown (non-zero while it runs or sleeps).
///
/// # Safety
/// `life` came from `lfwv_life_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_watching(life: *mut LfwvLife) -> u32 {
    with(life, 0, |l| l.life.watching() as u32)
}

/// Where the page is: its address (UTF-8, `length` bytes) and its scroll in CSS pixels.
///
/// # Safety
/// `life` came from `lfwv_life_new`; `address` points to `length` bytes (it may be null when `length` is 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_remember(life: *mut LfwvLife, address: *const c_char, length: usize, scroll_x: f64, scroll_y: f64) {
    let bytes = if address.is_null() || length == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(address as *const u8, length) } };
    let text = String::from_utf8_lossy(bytes);
    with(life, (), |l| {
        l.life.remember(&text, scroll_x, scroll_y);
        l.address.clear();
        l.address.extend_from_slice(l.life.address().as_bytes());
        l.address.push(0);
    });
}

/// The remembered address, NUL-terminated (its length without the NUL in `length` when not null); valid until the next
/// `lfwv_life_remember` or `lfwv_life_free`.
///
/// # Safety
/// `life` came from `lfwv_life_new`; `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_address(life: *mut LfwvLife, length: *mut usize) -> *const c_char {
    with(life, std::ptr::null(), |l| {
        if !length.is_null() {
            unsafe { *length = l.address.len() - 1 };
        }
        l.address.as_ptr() as *const c_char
    })
}

/// The remembered scroll.
///
/// # Safety
/// `life` came from `lfwv_life_new`; `x` and `y` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_scroll(life: *mut LfwvLife, x: *mut f64, y: *mut f64) {
    with(life, (), |l| {
        let (sx, sy) = l.life.scroll();
        unsafe {
            if !x.is_null() {
                *x = sx;
            }
            if !y.is_null() {
                *y = sy;
            }
        }
    });
}

/// What happened over its life.
///
/// # Safety
/// `life` came from `lfwv_life_new`; `stats` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_life_stats(life: *mut LfwvLife, stats: *mut Stats) {
    if stats.is_null() {
        return;
    }
    with(life, (), |l| unsafe { *stats = l.life.stats() });
}

// ---- Views. ----

/// What a view shows (`lfwv_source`): NUL-terminated UTF-8 strings, null for none.
#[repr(C)]
pub struct LfwvSource {
    pub abi: u32,
    pub no_scrolling: u32,
    pub transparent: u32,
    pub reserved: u32,
    pub url: *const c_char,
    pub file: *const c_char,
    pub html: *const c_char,
    pub base_directory: *const c_char,
    pub root: *const c_char,
}

/// An event polled (`lfwv_event`): its text valid until the next poll or `lfwv_view_free`.
#[repr(C)]
pub struct LfwvEvent {
    pub kind: u32,
    pub flag: u32,
    pub id: u64,
    pub text: *const c_char,
    pub length: usize,
}

pub const LFWV_EVENT_NAVIGATED: u32 = 1;
pub const LFWV_EVENT_TITLE: u32 = 2;
pub const LFWV_EVENT_MESSAGE: u32 = 3;
pub const LFWV_EVENT_SCRIPT: u32 = 4;
pub const LFWV_EVENT_SUSPENDED: u32 = 5;
pub const LFWV_EVENT_HISTORY: u32 = 6;
pub const LFWV_EVENT_STARTED: u32 = 7;
pub const LFWV_EVENT_COMMITTED: u32 = 8;
pub const LFWV_EVENT_LINK: u32 = 9;

unsafe fn string(text: *const c_char) -> Option<String> {
    (!text.is_null()).then(|| unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned())
}

fn with_view<R>(view: *mut View, otherwise: R, f: impl FnOnce(&mut View) -> R) -> R {
    #[cfg(target_os = "macos")]
    let _pool = (!view.is_null()).then(wkwebview::Pool::new);
    match unsafe { view.as_mut() } {
        Some(view) => f(view),
        None => otherwise,
    }
}

fn with_backend(view: *mut View, f: impl FnOnce(&mut dyn view::Backend)) {
    with_view(view, (), |v| {
        if let Some(backend) = v.backend.as_deref_mut() {
            f(backend)
        }
    });
}

/// Why this platform shows no web view (its runtime missing), NUL-terminated; null when it can. Checking loads the
/// platform's loader (WebView2Loader.dll), nothing more.
///
/// # Safety
/// `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_unavailable(length: *mut usize) -> *const c_char {
    static REASON: std::sync::OnceLock<Option<std::ffi::CString>> = std::sync::OnceLock::new();
    let reason = REASON.get_or_init(|| view::unavailable().map(|r| std::ffi::CString::new(r.replace('\0', " ")).unwrap()));
    match reason {
        Some(reason) => {
            if !length.is_null() {
                unsafe { *length = reason.as_bytes().len() };
            }
            reason.as_ptr()
        }
        None => std::ptr::null(),
    }
}

/// A new view, its platform's view started on a thread of its own (the browser's processes start with it: create a view
/// only when it is shown). `data_folder`: the browser's profile (cookies, storage), kept across views; null for
/// LilyFrame's (under the temporary folder). Never null: when the platform has none, `lfwv_view_error` says why.
///
/// # Safety
/// `data_folder` is null or NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_new(data_folder: *const c_char) -> *mut View {
    Box::into_raw(Box::new(View::new(unsafe { string(data_folder) })))
}

/// A new view shown by the system in a window of the host's, beside what the host draws there (macOS: `window` is its
/// NSWindow; null and an error elsewhere so far): hidden until `lfwv_view_place`. It shows web addresses only, its data
/// store keeps nothing, and a script run in it (`lfwv_view_execute`: an expression, a promise waited for) is in a world its
/// page does not see. A link the user follows is not followed: the host is told (`LFWV_EVENT_LINK`). Every call on it is
/// made on the window's thread; no picture comes from it.
///
/// `languages`: what it asks sites for and tells its pages, as an Accept-Language header (null: the system's own).
///
/// # Safety
/// `window` is a live NSWindow that outlives the view, on the main thread; `languages` is null or NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_new_in_window(window: *mut std::ffi::c_void, languages: *const c_char) -> *mut View {
    let languages = unsafe { string(languages).unwrap_or_default() };
    #[cfg(target_os = "macos")]
    let _pool = wkwebview::Pool::new();
    Box::into_raw(Box::new(View::placed(window, &languages)))
}

/// The colours a view of a window asks its page for, at once: 0 the system's, 1 light, 2 dark.
///
/// # Safety
/// `view` came from `lfwv_view_new_in_window`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_set_appearance(view: *mut View, appearance: u32) {
    with_backend(view, |b| b.appearance(appearance));
}

/// Where a view of a window is in it: points, from the top left corner of the window's content.
///
/// # Safety
/// `view` came from `lfwv_view_new_in_window`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_place(view: *mut View, x: f64, y: f64, width: f64, height: f64, visible: u32) {
    with_backend(view, |b| b.place(x, y, width, height, visible != 0));
}

/// Goes to `url`, back or forward when that is the page before or after this one, else as a new page.
///
/// # Safety
/// `view` came from `lfwv_view_new_in_window`; `url` is NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_revisit(view: *mut View, url: *const c_char) {
    let url = unsafe { string(url).unwrap_or_default() };
    with_backend(view, |b| b.revisit(&url));
}

/// A process (`lfwv_process`): what it does for a view (1 its page, 2 the graphics, 3 the network, 0 not one of them),
/// its memory (macOS's physical footprint, bytes) and the processor time it has used so far.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LfwvProcess {
    pub kind: u32,
    pub pid: i32,
    pub memory: u64,
    pub cpu_ns: u64,
}

fn usage(kind: u32, pid: i32) -> Option<LfwvProcess> {
    #[cfg(target_os = "macos")]
    return wkplaced::usage(pid).map(|(memory, cpu_ns)| LfwvProcess { kind, pid, memory, cpu_ns });
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (kind, pid);
        None
    }
}

/// The processes serving a view of a window, no other app's, read without stopping them: how many were written.
///
/// # Safety
/// `view` came from `lfwv_view_new_in_window`; `out` has room for `capacity` of them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_processes(view: *mut View, out: *mut LfwvProcess, capacity: u32) -> u32 {
    let mut found = Vec::new();
    with_backend(view, |b| found = b.processes());
    let mut n = 0;
    for process in found.into_iter().filter_map(|(kind, pid)| usage(kind, pid)).take(capacity as usize) {
        unsafe { *out.add(n) = process };
        n += 1;
    }
    n as u32
}

/// One process of the user's, read the same way (the host's own, to compare): 1 when `out` was filled.
///
/// # Safety
/// `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_process_usage(pid: i32, out: *mut LfwvProcess) -> u32 {
    let Some(process) = usage(0, pid) else { return 0 };
    unsafe { *out = process };
    1
}

/// Ends the view and its platform's view (its processes end shortly after).
///
/// # Safety
/// `view` is null or came from `lfwv_view_new` and is not used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_free(view: *mut View) {
    if !view.is_null() {
        #[cfg(target_os = "macos")]
        let _pool = wkwebview::Pool::new();
        drop(unsafe { Box::from_raw(view) });
    }
}

/// A function the view calls (from its own thread) when a picture or an event comes, so the host's loop wakes up.
///
/// # Safety
/// `view` came from `lfwv_view_new`; `wake` is safe to call from any thread with `user`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_set_wake(view: *mut View, wake: Option<unsafe extern "C" fn(usize)>, user: usize) {
    with_view(view, (), |v| *v.shared.wake.lock().unwrap_or_else(|e| e.into_inner()) = wake.map(|f| (f, user)));
}

/// Shows a page.
///
/// # Safety
/// `view` came from `lfwv_view_new`; `source` points to one `LfwvSource` whose strings are null or NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_load(view: *mut View, source: *const LfwvSource) {
    let Some(s) = (unsafe { source.as_ref() }) else { return };
    if s.abi != LFWV_ABI_VERSION {
        return;
    }
    let source = unsafe {
        Source {
            url: string(s.url),
            file: string(s.file),
            html: string(s.html),
            base_directory: string(s.base_directory),
            root: string(s.root),
            no_scrolling: s.no_scrolling != 0,
            transparent: s.transparent != 0,
        }
    };
    with_backend(view, |b| b.load(source));
}

/// The view's size in CSS pixels and the screen's density (device pixels per CSS pixel).
///
/// # Safety
/// `view` came from `lfwv_view_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_resize(view: *mut View, width: i32, height: i32, scale: f32) {
    with_backend(view, |b| b.resize(width, height, scale));
}

/// The newest picture if one came since the last call: straight RGBA, top row first, in device pixels, copied to
/// `rgba` (`capacity` bytes). 1: copied; 0: nothing new; -1: new but `capacity` is too small (`width` and `height` say
/// its size; it waits for a bigger buffer).
///
/// # Safety
/// `view` came from `lfwv_view_new`; `rgba` has `capacity` writable bytes; `width` and `height` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_frame(view: *mut View, rgba: *mut u8, capacity: usize, width: *mut i32, height: *mut i32) -> i32 {
    with_view(view, 0, |v| {
        let mut state = v.shared.lock();
        unsafe {
            *width = state.width;
            *height = state.height;
        }
        if !state.fresh {
            return 0;
        }
        if capacity < state.frame.len() || rgba.is_null() {
            return -1;
        }
        unsafe { std::ptr::copy_nonoverlapping(state.frame.as_ptr(), rgba, state.frame.len()) };
        state.fresh = false;
        1
    })
}

/// The page's scroll in CSS pixels, as of its last picture.
///
/// # Safety
/// `view` came from `lfwv_view_new`; `x` and `y` are writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_scroll(view: *mut View, x: *mut f64, y: *mut f64) {
    with_view(view, (), |v| {
        let (sx, sy) = v.shared.lock().scroll;
        unsafe {
            *x = sx;
            *y = sy;
        }
    });
}

/// The pointer, in CSS pixels from the view's top left corner: `LFWV_POINTER_*`, `button` 0 left, 1 right, 2 middle,
/// a wheel turn in CSS pixels (positive down and right), modifiers `LFWV_SHIFT | ...`.
///
/// # Safety
/// `view` came from `lfwv_view_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_pointer(view: *mut View, kind: u32, x: f32, y: f32, button: i32, wheel_x: f32, wheel_y: f32, modifiers: u32, clicks: i32) {
    let kind = match kind {
        1 => PointerKind::Down,
        2 => PointerKind::Up,
        3 => PointerKind::Wheel,
        4 => PointerKind::Leave,
        _ => PointerKind::Move,
    };
    with_backend(view, |b| b.pointer(Pointer { kind, x, y, button, wheel_x, wheel_y, modifiers, clicks: clicks.max(1) }));
}

/// A key pressed or released, as the DOM names it (`key`, `code`) and as Windows does.
///
/// # Safety
/// `view` came from `lfwv_view_new`; `key` and `code` are NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_key(view: *mut View, down: u32, key: *const c_char, code: *const c_char, windows_key_code: i32, modifiers: u32, repeat: u32) {
    let (key, code) = unsafe { (string(key).unwrap_or_default(), string(code).unwrap_or_default()) };
    with_backend(view, |b| b.key(down != 0, &key, &code, windows_key_code, modifiers, repeat != 0));
}

/// Characters typed.
///
/// # Safety
/// `view` came from `lfwv_view_new`; `text` is NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_text(view: *mut View, text: *const c_char) {
    let text = unsafe { string(text).unwrap_or_default() };
    with_backend(view, |b| b.text(&text));
}

/// # Safety
/// `view` came from `lfwv_view_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_reload(view: *mut View) {
    with_backend(view, |b| b.reload());
}

/// # Safety
/// `view` came from `lfwv_view_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_back(view: *mut View) {
    with_backend(view, |b| b.back());
}

/// # Safety
/// `view` came from `lfwv_view_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_forward(view: *mut View) {
    with_backend(view, |b| b.forward());
}

/// Runs a script in the page; its result comes as an `LFWV_EVENT_SCRIPT` event with this `id` (JSON).
///
/// # Safety
/// `view` came from `lfwv_view_new`; `script` is NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_execute(view: *mut View, id: u64, script: *const c_char) {
    let script = unsafe { string(script).unwrap_or_default() };
    with_backend(view, |b| b.execute(id, &script));
}

/// Sends the page a message (JSON): its `window.chrome.webview` `message` event.
///
/// # Safety
/// `view` came from `lfwv_view_new`; `json` is NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_post_message(view: *mut View, json: *const c_char) {
    let json = unsafe { string(json).unwrap_or_default() };
    with_backend(view, |b| b.post_message(&json));
}

/// Suspends it (low memory, scripts and timers stopped; it must be hidden); the answer comes as `LFWV_EVENT_SUSPENDED`.
///
/// # Safety
/// `view` came from `lfwv_view_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_suspend(view: *mut View) {
    with_backend(view, |b| b.suspend());
}

/// # Safety
/// `view` came from `lfwv_view_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_resume(view: *mut View) {
    with_backend(view, |b| b.resume());
}

/// Whether pictures are still coming (a load, a resize or input in the last 1.5 s, or a picture waiting).
///
/// # Safety
/// `view` came from `lfwv_view_new`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_animating(view: *mut View) -> u32 {
    with_view(view, 0, |v| v.animating() as u32)
}

/// Why it shows nothing (no web view on this platform, it failed to start), NUL-terminated; null while all is well.
/// Valid until the next call on the view.
///
/// # Safety
/// `view` came from `lfwv_view_new`; `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_error(view: *mut View, length: *mut usize) -> *const c_char {
    with_view(view, std::ptr::null(), |v| {
        let Some(error) = v.shared.lock().error.clone() else { return std::ptr::null() };
        v.error_text = error.replace('\0', " ").into_bytes();
        if !length.is_null() {
            unsafe { *length = v.error_text.len() };
        }
        v.error_text.push(0);
        v.error_text.as_ptr() as *const c_char
    })
}

/// The oldest event not polled yet: 1 when `event` was filled.
///
/// # Safety
/// `view` came from `lfwv_view_new`; `event` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwv_view_poll(view: *mut View, event: *mut LfwvEvent) -> u32 {
    with_view(view, 0, |v| {
        let Some(next) = v.shared.lock().events.pop_front() else { return 0 };
        let (kind, flag, id, text) = match next {
            view::Event::Navigated { address, ok } => (LFWV_EVENT_NAVIGATED, ok as u32, 0, address),
            view::Event::Title(title) => (LFWV_EVENT_TITLE, 0, 0, title),
            view::Event::Message(json) => (LFWV_EVENT_MESSAGE, 0, 0, json),
            view::Event::Script { id, ok, json } => (LFWV_EVENT_SCRIPT, ok as u32, id, json),
            view::Event::Suspended(ok) => (LFWV_EVENT_SUSPENDED, ok as u32, 0, String::new()),
            view::Event::Started(address) => (LFWV_EVENT_STARTED, 0, 0, address),
            view::Event::Committed(address) => (LFWV_EVENT_COMMITTED, 0, 0, address),
            view::Event::Link(address) => (LFWV_EVENT_LINK, 0, 0, address),
            view::Event::History { back, forward } => (LFWV_EVENT_HISTORY, back as u32 | (forward as u32) << 1, 0, String::new()),
        };
        v.event_text = text.into_bytes();
        let length = v.event_text.len();
        v.event_text.push(0);
        unsafe { *event = LfwvEvent { kind, flag, id, text: v.event_text.as_ptr() as *const c_char, length } };
        1
    })
}

#[cfg(test)]
mod abi_tests {
    use super::*;

    #[test]
    fn the_c_abi_runs_a_whole_life() {
        unsafe {
            let mut config = std::mem::zeroed::<LfwvLifeConfig>();
            lfwv_life_defaults(&mut config);
            assert_eq!(config.abi, LFWV_ABI_VERSION);
            config.suspend_after = 1.0;
            config.unload_after = 2.0;
            let life = lfwv_life_new(&config);
            assert!(!life.is_null());
            assert_eq!(lfwv_life_step(life, 0.0, 1), Command::Create as u32);
            let address = "https://example.com/é";
            lfwv_life_remember(life, address.as_ptr() as *const c_char, address.len(), 3.0, 4.0);
            assert_eq!(lfwv_life_step(life, 1.0, 0), 0);
            assert_eq!(lfwv_life_deadline(life), 2.0);
            assert_eq!(lfwv_life_step(life, 2.0, 0), Command::Suspend as u32);
            lfwv_life_note(life, 2.0, 3);
            assert_eq!(lfwv_life_state(life), State::Suspended as u32);
            assert_eq!(lfwv_life_step(life, 3.0, 0), Command::Unload as u32);
            assert_eq!(lfwv_life_watching(life), 0);
            assert_eq!(lfwv_life_step(life, 4.0, 1), Command::Restore as u32);
            let mut length = 0usize;
            let text = lfwv_life_address(life, &mut length);
            assert_eq!(std::slice::from_raw_parts(text as *const u8, length), address.as_bytes());
            assert_eq!(*text.add(length), 0);
            let (mut x, mut y) = (0.0, 0.0);
            lfwv_life_scroll(life, &mut x, &mut y);
            assert_eq!((x, y), (3.0, 4.0));
            let mut stats = Stats::default();
            lfwv_life_stats(life, &mut stats);
            assert_eq!((stats.created, stats.suspended, stats.unloaded, stats.restored), (1, 1, 1, 1));
            lfwv_life_free(life);
        }
    }

    #[test]
    fn another_abi_is_refused() {
        unsafe {
            let mut config = std::mem::zeroed::<LfwvLifeConfig>();
            lfwv_life_defaults(&mut config);
            config.abi = 99;
            assert!(lfwv_life_new(&config).is_null());
            let life = lfwv_life_new(std::ptr::null());
            assert!(!life.is_null());
            assert_eq!(lfwv_life_configure(life, &config), 0);
            lfwv_life_free(life);
        }
    }
}
