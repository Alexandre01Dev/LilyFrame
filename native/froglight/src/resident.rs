//! --resident: a page that takes seconds to start (VS Code) started once and kept. Closing its window hides it (the page
//! goes on, its snapshot saved, its memory trimmed); starting FrogLight again on the same site and page, with
//! --resident, shows that window again (tens of milliseconds) instead of starting the page again; --quit-resident ends
//! it. Windows: the running FrogLight owns two named events per site and page, "show" and "quit" (Local\FrogLight-...),
//! which a new FrogLight sets and exits; its window's WM_CLOSE is caught (the window subclassed) and hides it. Elsewhere:
//! nothing (each start is a start).

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The events of the running FrogLight (as usize: raw handles, which OnceLock wants Send).
struct Events {
    show: usize,
    quit: usize,
}

static EVENTS: OnceLock<Events> = OnceLock::new();
static ORIGINAL_PROC: AtomicUsize = AtomicUsize::new(0);
static CLOSE_ASKED: AtomicBool = AtomicBool::new(false);

/// The name the events of this site and page share: FNV-1a of the site's full path (lower case) and the page.
pub fn key(site: &str, page: &str) -> String {
    let full = std::fs::canonicalize(site).unwrap_or_else(|_| std::path::PathBuf::from(site));
    let text = format!("{}|{page}", full.to_string_lossy().to_lowercase());
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        hash = (hash ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    pub type Proc = unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn CreateEventW(attributes: *mut c_void, manual: i32, initial: i32, name: *const u16) -> *mut c_void;
        pub fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
        pub fn SetEvent(event: *mut c_void) -> i32;
        pub fn ResetEvent(event: *mut c_void) -> i32;
        pub fn CloseHandle(handle: *mut c_void) -> i32;
        pub fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
        pub fn GetLastError() -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn AllowSetForegroundWindow(process: u32) -> i32;
        pub fn ShowWindow(window: *mut c_void, command: i32) -> i32;
        pub fn SetForegroundWindow(window: *mut c_void) -> i32;
        pub fn SetWindowLongPtrW(window: *mut c_void, index: i32, value: isize) -> isize;
        pub fn CallWindowProcW(previous: isize, window: *mut c_void, message: u32, w: usize, l: isize) -> isize;
        pub fn IsIconic(window: *mut c_void) -> i32;
    }

    pub const EVENT_MODIFY_STATE: u32 = 0x0002;
    pub const ERROR_ALREADY_EXISTS: u32 = 183;
    pub const ASFW_ANY: u32 = u32::MAX;
    pub const GWLP_WNDPROC: i32 = -4;
    pub const WM_CLOSE: u32 = 0x0010;
    pub const SW_HIDE: i32 = 0;
    pub const SW_SHOW: i32 = 5;
    pub const SW_RESTORE: i32 = 9;

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
}

/// A FrogLight already running this site and page, told to show its window (`quit`: to end): true when there is one
/// (this FrogLight then has nothing more to do).
pub fn signal(key: &str, quit: bool) -> bool {
    #[cfg(windows)]
    unsafe {
        let name = win::wide(&format!("Local\\FrogLight-{key}-{}", if quit { "quit" } else { "show" }));
        let event = win::OpenEventW(win::EVENT_MODIFY_STATE, 0, name.as_ptr());
        if event.is_null() {
            return false;
        }
        // The running FrogLight may bring its window to the front: this one was started by the user.
        win::AllowSetForegroundWindow(win::ASFW_ANY);
        win::SetEvent(event);
        win::CloseHandle(event);
        true
    }
    #[cfg(not(windows))]
    {
        let _ = (key, quit);
        false
    }
}

/// This FrogLight the one others signal for this site and page: its events made (false when another made them first).
pub fn become_resident(key: &str) -> bool {
    #[cfg(windows)]
    unsafe {
        let make = |kind: &str| {
            let name = win::wide(&format!("Local\\FrogLight-{key}-{kind}"));
            // Manual reset: the event loop's wait wakes for it without clearing it; `taken` clears it.
            let event = win::CreateEventW(std::ptr::null_mut(), 1, 0, name.as_ptr());
            let existed = !event.is_null() && win::GetLastError() == win::ERROR_ALREADY_EXISTS;
            (event, existed)
        };
        let (show, show_existed) = make("show");
        let (quit, quit_existed) = make("quit");
        if show.is_null() || quit.is_null() || show_existed || quit_existed {
            return false;
        }
        EVENTS.set(Events { show: show as usize, quit: quit as usize }).is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = key;
        false
    }
}

/// Whether this FrogLight is resident.
pub fn active() -> bool {
    EVENTS.get().is_some()
}

/// The handles the event loop's wait wakes for (none when not resident).
pub fn handles() -> Vec<*mut std::ffi::c_void> {
    EVENTS.get().map(|e| vec![e.show as *mut std::ffi::c_void, e.quit as *mut std::ffi::c_void]).unwrap_or_default()
}

fn taken(handle: usize) -> bool {
    #[cfg(windows)]
    unsafe {
        let h = handle as *mut std::ffi::c_void;
        let set = win::WaitForSingleObject(h, 0) == 0;
        if set {
            win::ResetEvent(h);
        }
        set
    }
    #[cfg(not(windows))]
    {
        let _ = handle;
        false
    }
}

/// Another FrogLight asked for the window since the last call.
pub fn take_show() -> bool {
    EVENTS.get().is_some_and(|e| taken(e.show))
}

/// Another FrogLight asked this one to end since the last call.
pub fn take_quit() -> bool {
    EVENTS.get().is_some_and(|e| taken(e.quit))
}

/// The window closed (its WM_CLOSE caught, the window hidden) since the last call.
pub fn take_close() -> bool {
    CLOSE_ASKED.swap(false, Ordering::SeqCst)
}

#[cfg(windows)]
unsafe extern "system" fn window_proc(window: *mut std::ffi::c_void, message: u32, w: usize, l: isize) -> isize {
    if message == win::WM_CLOSE {
        // Hidden, not closed: the page goes on for the next start.
        unsafe { win::ShowWindow(window, win::SW_HIDE) };
        CLOSE_ASKED.store(true, Ordering::SeqCst);
        return 0;
    }
    unsafe { win::CallWindowProcW(ORIGINAL_PROC.load(Ordering::SeqCst) as isize, window, message, w, l) }
}

/// The window's closing caught: it hides instead (`window`: its HWND).
pub fn catch_close(window: usize) {
    #[cfg(windows)]
    unsafe {
        let proc: win::Proc = window_proc;
        let previous = win::SetWindowLongPtrW(window as *mut std::ffi::c_void, win::GWLP_WNDPROC, proc as usize as isize);
        ORIGINAL_PROC.store(previous as usize, Ordering::SeqCst);
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// The window shown again and brought to the front.
pub fn show_window(window: usize) {
    #[cfg(windows)]
    unsafe {
        let w = window as *mut std::ffi::c_void;
        win::ShowWindow(w, if win::IsIconic(w) != 0 { win::SW_RESTORE } else { win::SW_SHOW });
        win::SetForegroundWindow(w);
    }
    #[cfg(not(windows))]
    let _ = window;
}
