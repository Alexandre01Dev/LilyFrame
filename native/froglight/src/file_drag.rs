//! Windows file exchange for an opt-in Electron window. The main process sees the
//! paths only after a drop. During hover it receives client coordinates alone.
use lilyframe_host::{electron, json};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};

type Ptr = *mut c_void;
type Hr = i32;
type Guid = [u32; 4];
const UNKNOWN: Guid = [0, 0, 0xc0, 0x46000000];
const TARGET: Guid = [0x122, 0, 0xc0, 0x46000000];
const DATA: Guid = [0x10e, 0, 0xc0, 0x46000000];
const ITEM: Guid = [0x43826d1e, 0x42eee718, 0xe2a155bc, 0xfe7bc361];
const HANDLER: Guid = [0xb8c0bd9f, 0x455ced24, 0x39d5e683, 0xc4e84f0c];
const COPY: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Format {
    format: u16,
    device: Ptr,
    aspect: u32,
    index: i32,
    medium: u32,
}

fn files() -> Format {
    // CF_HDROP, DVASPECT_CONTENT, TYMED_HGLOBAL.
    Format { format: 15, device: null_mut(), aspect: 1, index: -1, medium: 1 }
}

#[repr(C)]
struct Medium {
    kind: u32,
    handle: Ptr,
    owner: Ptr,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn OleInitialize(reserved: Ptr) -> Hr;
    fn OleUninitialize();
    fn RegisterDragDrop(hwnd: Ptr, target: *mut Target) -> Hr;
    fn RevokeDragDrop(hwnd: Ptr) -> Hr;
    fn ReleaseStgMedium(medium: *mut Medium);
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn DragQueryFileW(drop: Ptr, index: u32, buf: *mut u16, cap: u32) -> u32;
    fn SHCreateItemFromParsingName(name: *const u16, ctx: Ptr, iid: *const Guid, item: *mut Ptr) -> Hr;
    fn SHDoDragDrop(hwnd: Ptr, data: Ptr, source: Ptr, allowed: u32, effect: *mut u32) -> Hr;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn ScreenToClient(hwnd: Ptr, pt: *mut [i32; 2]) -> i32;
    fn GetCursorPos(pt: *mut Point) -> i32;
    fn GetClientRect(hwnd: Ptr, rect: *mut [i32; 4]) -> i32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn GetForegroundWindow() -> Ptr;
    fn ReleaseCapture() -> i32;
}

#[repr(C)]
struct Unknown {
    query: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(Ptr) -> u32,
}
#[repr(C)]
struct ShellItem {
    base: Unknown,
    bind: unsafe extern "system" fn(Ptr, Ptr, *const Guid, *const Guid, *mut Ptr) -> Hr,
}
#[repr(C)]
struct DataObject {
    base: Unknown,
    get: unsafe extern "system" fn(Ptr, *const Format, *mut Medium) -> Hr,
    get_here: usize,
    query: unsafe extern "system" fn(Ptr, *const Format) -> Hr,
}

fn client(hwnd: Ptr, pt: &mut Point) -> i32 {
    let mut coords = [pt.x, pt.y];
    // SAFETY: a writable POINT on the stack, using cpu.rs's declaration.
    let ok = unsafe { ScreenToClient(hwnd, &mut coords) };
    [pt.x, pt.y] = coords;
    ok
}

fn export(hwnd: Ptr, file: &str) -> bool {
    with_file(file, |data| {
        let mut effect = 0;
        // SAFETY: data lives through the modal loop, on the window thread.
        unsafe {
            ReleaseCapture();
            SHDoDragDrop(hwnd, data, null_mut(), COPY, &mut effect) >= 0 && effect == COPY
        }
    })
}

fn with_file(file: &str, action: impl FnOnce(Ptr) -> bool) -> bool {
    if !std::path::Path::new(file).is_absolute() || file.contains('\0') {
        return false;
    }
    let name: Vec<_> = file.encode_utf16().chain([0]).collect();
    let mut item = null_mut();
    let mut data = null_mut();
    // SAFETY: the shell returns the requested interfaces and AddRefs them.
    // The modal OLE loop takes mouse capture and retains data until it returns.
    unsafe {
        if SHCreateItemFromParsingName(name.as_ptr(), null_mut(), &ITEM, &mut item) < 0 {
            return false;
        }
        let shell = &**item.cast::<*const ShellItem>();
        let hr = (shell.bind)(item, null_mut(), &HANDLER, &DATA, &mut data);
        (shell.base.release)(item);
        if hr < 0 {
            return false;
        }
        let result = action(data);
        ((**data.cast::<*const Unknown>()).release)(data);
        result
    }
}

unsafe fn paths(data: Ptr) -> Vec<String> {
    let mut result = Vec::new();
    if data.is_null() {
        return result;
    }
    let mut medium = Medium { kind: 0, handle: null_mut(), owner: null_mut() };
    // SAFETY: data is the live IDataObject passed to IDropTarget::Drop. Windows
    // owns the medium until our one ReleaseStgMedium for a successful GetData.
    unsafe {
        let v = &**data.cast::<*const DataObject>();
        if (v.get)(data, &files(), &mut medium) < 0 {
            return result;
        }
        if medium.kind == 1 && !medium.handle.is_null() {
            let count = DragQueryFileW(medium.handle, u32::MAX, null_mut(), 0);
            let mut chars = 0;
            for i in 0..count.min(180) {
                let n = DragQueryFileW(medium.handle, i, null_mut(), 0);
                if n == 0 || n > 32767 {
                    continue;
                }
                chars += n;
                if chars > 128 * 1024 {
                    break;
                }
                let mut buf = vec![0; n as usize + 1];
                if DragQueryFileW(medium.handle, i, buf.as_mut_ptr(), n + 1) == n
                    && let Ok(path) = String::from_utf16(&buf[..n as usize])
                {
                    result.push(path);
                }
            }
        }
        ReleaseStgMedium(&mut medium);
    }
    result
}

fn notify(phase: &str, pt: Point, paths: &[String]) {
    let names = paths.iter().map(|name| json::quote(name)).collect::<Vec<_>>().join(",");
    electron::send_event(&format!(
        "{{\"ev\":\"file-drag\",\"phase\":\"{phase}\",\"x\":{},\"y\":{},\"paths\":[{names}]}}",
        pt.x, pt.y
    ));
}

#[repr(C)]
struct Callbacks {
    query: unsafe extern "system" fn(*mut Target, *const Guid, *mut Ptr) -> Hr,
    retain: unsafe extern "system" fn(*mut Target) -> u32,
    release: unsafe extern "system" fn(*mut Target) -> u32,
    enter: unsafe extern "system" fn(*mut Target, Ptr, u32, Point, *mut u32) -> Hr,
    over: unsafe extern "system" fn(*mut Target, u32, Point, *mut u32) -> Hr,
    leave: unsafe extern "system" fn(*mut Target) -> Hr,
    drop: unsafe extern "system" fn(*mut Target, Ptr, u32, Point, *mut u32) -> Hr,
}

#[repr(C)]
struct Target {
    callbacks: &'static Callbacks,
    refs: AtomicU32,
    hwnd: Ptr,
    accepts: bool,
}
static METHODS: Callbacks = Callbacks { query, retain, release, enter, over, leave, drop: dropped };

// SAFETY: OLE supplies live COM interface and out pointers on the registering
// thread. The boxed target lives until its last Release, including revocation.
unsafe extern "system" fn query(t: *mut Target, iid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        if *iid == UNKNOWN || *iid == TARGET {
            retain(t);
            *out = t.cast();
            return 0;
        }
        *out = null_mut();
        0x80004002u32 as Hr
    }
}
unsafe extern "system" fn retain(t: *mut Target) -> u32 {
    unsafe { (*t).refs.fetch_add(1, Ordering::Relaxed) + 1 }
}
unsafe extern "system" fn release(t: *mut Target) -> u32 {
    unsafe {
        let count = (*t).refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if count == 0 {
            drop(Box::from_raw(t));
        }
        count
    }
}
unsafe extern "system" fn enter(t: *mut Target, data: Ptr, keys: u32, pt: Point, effect: *mut u32) -> Hr {
    unsafe {
        (*t).accepts = !data.is_null() && ((**data.cast::<*const DataObject>()).query)(data, &files()) == 0;
        over(t, keys, pt, effect)
    }
}
unsafe extern "system" fn over(t: *mut Target, _: u32, mut pt: Point, effect: *mut u32) -> Hr {
    unsafe {
        *effect &= if (*t).accepts { COPY } else { 0 };
        if *effect != 0 && client((*t).hwnd, &mut pt) != 0 {
            notify("over", pt, &[]);
        }
    }
    0
}
unsafe extern "system" fn leave(t: *mut Target) -> Hr {
    unsafe {
        (*t).accepts = false;
    }
    notify("leave", Point::default(), &[]);
    0
}
unsafe extern "system" fn dropped(t: *mut Target, data: Ptr, _: u32, mut pt: Point, effect: *mut u32) -> Hr {
    unsafe {
        let names = if (*t).accepts && *effect & COPY != 0 { paths(data) } else { Vec::new() };
        if names.is_empty() || client((*t).hwnd, &mut pt) == 0 {
            *effect = 0;
            return leave(t);
        }
        *effect = COPY;
        (*t).accepts = false;
        notify("drop", pt, &names);
    }
    0
}

pub struct Transfers {
    hwnd: Ptr,
    initialized: bool,
    registered: bool,
    pending: Option<String>,
}

impl Transfers {
    pub fn new(hwnd: Ptr) -> Self {
        Self { hwnd, initialized: false, registered: false, pending: None }
    }

    pub fn update(&mut self, accept: Option<bool>, start: Option<String>) {
        if self.hwnd.is_null() {
            return;
        }
        if !self.initialized && (accept == Some(true) || start.is_some()) {
            // SAFETY: Initialize and balance OLE on the window thread only.
            let hr = unsafe { OleInitialize(null_mut()) };
            if hr < 0 {
                eprintln!("FrogLight: initializing OLE for file drops failed ({hr:#x})");
                return;
            }
            self.initialized = true;
        }
        if let Some(on) = accept
            && self.registered != on
        {
            if on {
                let target = Box::into_raw(Box::new(Target {
                    callbacks: &METHODS,
                    refs: AtomicU32::new(1),
                    hwnd: self.hwnd,
                    accepts: false,
                }));
                // RegisterDragDrop retains one reference until RevokeDragDrop.
                let hr = unsafe { RegisterDragDrop(self.hwnd, target) };
                unsafe {
                    release(target);
                }
                self.registered = hr >= 0;
                if hr < 0 {
                    eprintln!("FrogLight: registering a file drop target failed ({hr:#x})");
                }
            } else {
                unsafe {
                    RevokeDragDrop(self.hwnd);
                }
                self.registered = false;
            }
        }
        if let Some(path) = start {
            self.pending = (!path.is_empty()).then_some(path);
        }
        if self.pending.is_none() {
            return;
        }
        // Wait until the pointer leaves the client so in-app docking remains
        // interactive and never enters a modal shell drag loop.
        let mut pt = Point::default();
        let mut rect = [0; 4];
        let pressed = unsafe {
            GetForegroundWindow() == self.hwnd
                && GetAsyncKeyState(1) < 0
                && GetAsyncKeyState(27) >= 0
                && GetCursorPos(&mut pt) != 0
                && client(self.hwnd, &mut pt) != 0
                && GetClientRect(self.hwnd, &mut rect) != 0
        };
        if !pressed {
            self.pending = None;
            return;
        }
        if pt.x >= 0 && pt.y >= 0 && pt.x < rect[2] && pt.y < rect[3] {
            return;
        }
        if let Some(file) = self.pending.take() {
            notify("outside", pt, &[]);
            let copied = export(self.hwnd, &file);
            notify(if copied { "copied" } else { "cancel" }, pt, &[]);
        }
    }
}

impl Drop for Transfers {
    fn drop(&mut self) {
        // SAFETY: both resources were created on this thread, only on success.
        unsafe {
            if self.registered {
                RevokeDragDrop(self.hwnd);
            }
            if self.initialized {
                OleUninitialize();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn CreateWindowExW(
            style: u32,
            class: *const u16,
            title: *const u16,
            flags: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: Ptr,
            menu: Ptr,
            instance: Ptr,
            param: Ptr,
        ) -> Ptr;
        fn DestroyWindow(hwnd: Ptr) -> i32;
    }

    #[test]
    fn shell_object_is_a_copyable_drop_on_a_registered_window() {
        let class: Vec<_> = "STATIC\0".encode_utf16().collect();
        // SAFETY: this test owns a hidden static window on the current thread.
        let hwnd = unsafe {
            CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 20, 20, null_mut(), null_mut(), null_mut(), null_mut())
        };
        assert!(!hwnd.is_null());
        let mut window = Transfers::new(hwnd);
        window.update(Some(true), None);
        assert!(window.registered);
        let path = std::env::current_dir().unwrap().join("Cargo.toml");
        assert!(with_file(path.to_str().unwrap(), |data| {
            assert_eq!(unsafe { paths(data) }, vec![path.to_string_lossy()]);
            let mut effect = 7;
            let mut t = Target { callbacks: &METHODS, refs: AtomicU32::new(1), hwnd, accepts: false };
            // SAFETY: both objects remain live for all three calls.
            unsafe {
                enter(&mut t, data, 0, Point::default(), &mut effect);
                assert_eq!(effect, COPY);
                effect = 2;
                over(&mut t, 0, Point::default(), &mut effect);
                assert_eq!(effect, 0);
                effect = 7;
                dropped(&mut t, data, 0, Point::default(), &mut effect);
                assert_eq!(effect, COPY);
            }
            true
        }));
        window.update(Some(false), None);
        assert!(!window.registered);
        drop(window);
        unsafe {
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn refuse_relative_or_nul_terminated_exports() {
        for name in ["..\\test.txt", "C:\\test.txt\0more"] {
            assert!(!with_file(name, |_| panic!("unexpected shell access")));
        }
    }
}
