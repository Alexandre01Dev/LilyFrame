//! The few Win32 functions this library calls, declared by hand (the crate has no dependency).

#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::ffi::c_void;

pub type HWND = isize;
pub type HANDLE = isize;
pub type BOOL = i32;

pub const GWL_STYLE: i32 = -16;
pub const WS_CHILD: isize = 0x4000_0000;
pub const WS_POPUP: isize = 0x8000_0000u32 as i32 as isize;
pub const WS_CAPTION: isize = 0x00C0_0000;
pub const WS_THICKFRAME: isize = 0x0004_0000;
pub const WS_SYSMENU: isize = 0x0008_0000;
pub const WS_MINIMIZEBOX: isize = 0x0002_0000;
pub const WS_MAXIMIZEBOX: isize = 0x0001_0000;
pub const WS_CLIPSIBLINGS: isize = 0x0400_0000;
pub const WS_VISIBLE: isize = 0x1000_0000;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;
pub const SWP_FRAMECHANGED: u32 = 0x0020;
pub const SWP_SHOWWINDOW: u32 = 0x0040;
pub const SW_HIDE: i32 = 0;
pub const SW_SHOWNA: i32 = 8;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WS_CLIPCHILDREN: isize = 0x0200_0000;
pub const GW_CHILD: u32 = 5;

#[repr(C)]
pub struct WNDCLASSEXW {
    pub size: u32,
    pub style: u32,
    pub proc_: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
    pub class_extra: i32,
    pub window_extra: i32,
    pub instance: isize,
    pub icon: isize,
    pub cursor: isize,
    pub background: isize,
    pub menu_name: *const u16,
    pub class_name: *const u16,
    pub icon_small: isize,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    pub fn EnumWindows(f: unsafe extern "system" fn(HWND, isize) -> BOOL, l: isize) -> BOOL;
    pub fn GetWindowThreadProcessId(h: HWND, pid: *mut u32) -> u32;
    pub fn IsWindow(h: HWND) -> BOOL;
    pub fn SetParent(child: HWND, parent: HWND) -> HWND;
    pub fn GetWindowLongPtrW(h: HWND, index: i32) -> isize;
    pub fn SetWindowLongPtrW(h: HWND, index: i32, value: isize) -> isize;
    pub fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> BOOL;
    pub fn ShowWindow(h: HWND, cmd: i32) -> BOOL;
    pub fn PostMessageW(h: HWND, msg: u32, w: usize, l: isize) -> BOOL;
    pub fn GetClientRect(h: HWND, r: *mut RECT) -> BOOL;
    pub fn GetWindowRect(h: HWND, r: *mut RECT) -> BOOL;
    pub fn SetFocus(h: HWND) -> HWND;
    pub fn RegisterClassExW(class: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(ex_style: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, cx: i32, cy: i32, parent: HWND, menu: isize, instance: isize, param: *const c_void) -> HWND;
    pub fn DefWindowProcW(h: HWND, msg: u32, w: usize, l: isize) -> isize;
    pub fn GetWindow(h: HWND, cmd: u32) -> HWND;
    pub fn GetClassNameW(h: HWND, out: *mut u16, len: i32) -> i32;
    pub fn GetWindowTextW(h: HWND, out: *mut u16, len: i32) -> i32;
    pub fn MoveWindow(h: HWND, x: i32, y: i32, cx: i32, cy: i32, repaint: BOOL) -> BOOL;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    pub fn CreateJobObjectW(attrs: *const c_void, name: *const u16) -> HANDLE;
    pub fn SetInformationJobObject(job: HANDLE, class: i32, info: *const c_void, len: u32) -> BOOL;
    pub fn AssignProcessToJobObject(job: HANDLE, process: HANDLE) -> BOOL;
    pub fn GetModuleHandleExW(flags: u32, name: *const c_void, module: *mut isize) -> BOOL;
    pub fn GetModuleFileNameW(module: isize, out: *mut u16, len: u32) -> u32;
    pub fn GetModuleHandleW(name: *const u16) -> isize;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn DuplicateHandle(from_process: HANDLE, h: HANDLE, to_process: HANDLE, out: *mut HANDLE, access: u32, inherit: BOOL, options: u32) -> BOOL;
    pub fn CloseHandle(h: HANDLE) -> BOOL;
}

/// The windows of process `pid` that have no owner window above them (its top-level windows).
#[cfg(windows)]
pub fn top_windows_of(pid: u32) -> Vec<HWND> {
    struct Search {
        pid: u32,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn each(h: HWND, l: isize) -> BOOL {
        let search = unsafe { &mut *(l as *mut Search) };
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(h, &mut owner) };
        if owner == search.pid && !is_helper_window(h) {
            search.found.push(h);
        }
        1
    }
    let mut search = Search { pid, found: Vec::new() };
    unsafe { EnumWindows(each, &mut search as *mut Search as isize) };
    search.found
}

/// Windows a process has that are not the one it shows: the console's (a console program gets one), the input
/// method's, GLFW's hidden helper, and the hidden window FrogLight's engine keeps its shared context in ("SharedContext
/// (HIDDEN, ...)", a "GLFW30" as the page's window is).
#[cfg(windows)]
fn is_helper_window(h: HWND) -> bool {
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), class.len() as i32) }.max(0) as usize;
    let class = String::from_utf16_lossy(&class[..n]);
    let mut title = [0u16; 64];
    let n = unsafe { GetWindowTextW(h, title.as_mut_ptr(), title.len() as i32) }.max(0) as usize;
    let title = String::from_utf16_lossy(&title[..n]);
    matches!(class.as_str(), "PseudoConsoleWindow" | "ConsoleWindowClass" | "IME" | "MSCTFIME UI" | "GLFW3 Helper")
        || title.starts_with("SharedContext")
}

/// A job whose processes end when the app does (JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE): FrogLight never outlives it.
#[cfg(windows)]
pub fn kill_on_close_job() -> HANDLE {
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job == 0 {
            return 0;
        }
        // JOBOBJECT_EXTENDED_LIMIT_INFORMATION (144 bytes on 64-bit): LimitFlags at 16.
        let mut info = [0u8; 144];
        info[16..20].copy_from_slice(&0x2000u32.to_le_bytes());
        SetInformationJobObject(job, 9, info.as_ptr() as *const c_void, info.len() as u32);
        job
    }
}

/// The folder of this library (libcef.dll), where FrogLight may sit beside it.
#[cfg(windows)]
pub fn library_folder() -> Option<std::path::PathBuf> {
    unsafe {
        let mut module = 0isize;
        // GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | _UNCHANGED_REFCOUNT
        if GetModuleHandleExW(0x4 | 0x2, library_folder as *const c_void, &mut module) == 0 {
            return None;
        }
        let mut buf = vec![0u16; 32768];
        let n = GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) as usize;
        let path = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n]));
        path.parent().map(|p| p.to_path_buf())
    }
}

/// The browser's own window, as CEF makes one: a child of the app's window, which the app sizes and FrogLight's window
/// fills (WM_SIZE). It exists from the browser's creation, so the app can size it before FrogLight comes.
#[cfg(windows)]
pub fn browser_window(parent: HWND, r: RECT) -> HWND {
    use std::sync::Once;
    static CLASS: Once = Once::new();
    let name: Vec<u16> = "UnboundCefBrowser\0".encode_utf16().collect();
    unsafe extern "system" fn proc_(h: HWND, msg: u32, w: usize, l: isize) -> isize {
        unsafe {
            match msg {
                WM_SIZE => {
                    let child = GetWindow(h, GW_CHILD);
                    if child != 0 {
                        MoveWindow(child, 0, 0, (l & 0xffff) as i32, ((l >> 16) & 0xffff) as i32, 1);
                    }
                    0
                }
                WM_ERASEBKGND => 1,
                _ => DefWindowProcW(h, msg, w, l),
            }
        }
    }
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        CLASS.call_once(|| {
            let class = WNDCLASSEXW {
                size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                proc_: Some(proc_),
                class_extra: 0,
                window_extra: 0,
                instance,
                icon: 0,
                cursor: 0,
                background: 0,
                menu_name: std::ptr::null(),
                class_name: name.as_ptr(),
                icon_small: 0,
            };
            RegisterClassExW(&class);
        });
        let style = (WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS) as u32;
        CreateWindowExW(0, name.as_ptr(), std::ptr::null(), style, r.left, r.top, (r.right - r.left).max(0), (r.bottom - r.top).max(0), parent, 0, instance, std::ptr::null())
    }
}

/// Another handle of this process to what `h` is (DUPLICATE_SAME_ACCESS), or None.
#[cfg(windows)]
pub fn duplicate_handle(h: HANDLE) -> Option<HANDLE> {
    let mut out = 0;
    unsafe {
        let me = GetCurrentProcess();
        (DuplicateHandle(me, h, me, &mut out, 0, 0, 2) != 0 && out != 0).then_some(out)
    }
}
