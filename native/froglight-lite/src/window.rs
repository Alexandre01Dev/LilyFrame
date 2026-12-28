//! A single, resizable Win32 window. The scene uses CSS pixels for input and
//! paints a top-down BGRA buffer at the display's physical resolution.
use crate::render::Scene;
use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

type Handle = *mut c_void;
type Rect = [i32; 4];

#[repr(C)]
struct Class {
    style: u32,
    proc: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}

#[repr(C)]
struct Message {
    hwnd: Handle,
    message: u32,
    w: usize,
    l: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}

#[repr(C)]
struct Paint {
    dc: Handle,
    erase: i32,
    rect: Rect,
    restore: i32,
    incremental: i32,
    reserved: [u8; 32],
}

#[repr(C)]
struct Bitmap {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    depth: u16,
    // BI_RGB, image size, X/Y pixels per metre, palette size, important colours.
    rest: [u32; 6],
}

#[repr(C)]
struct Track {
    size: u32,
    flags: u32,
    hwnd: Handle,
    hover_time: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    fn GetDpiForWindow(hwnd: Handle) -> u32;
    fn RegisterClassW(class: *const Class) -> u16;
    fn UnregisterClassW(name: *const u16, instance: Handle) -> i32;
    fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: Handle,
    ) -> Handle;
    fn DefWindowProcW(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn IsWindow(hwnd: Handle) -> i32;
    fn ShowWindow(hwnd: Handle, mode: i32) -> i32;
    fn GetMessageW(msg: *mut Message, hwnd: Handle, first: u32, last: u32) -> i32;
    fn TranslateMessage(msg: *const Message) -> i32;
    fn DispatchMessageW(msg: *const Message) -> isize;
    fn PostQuitMessage(code: i32);
    fn GetClientRect(hwnd: Handle, rect: *mut Rect) -> i32;
    fn AdjustWindowRectExForDpi(rect: *mut Rect, style: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    fn SetWindowPos(hwnd: Handle, after: Handle, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn BeginPaint(hwnd: Handle, paint: *mut Paint) -> Handle;
    fn EndPaint(hwnd: Handle, paint: *const Paint) -> i32;
    fn InvalidateRect(hwnd: Handle, rect: *const Rect, erase: i32) -> i32;
    fn TrackMouseEvent(track: *mut Track) -> i32;
    fn ScreenToClient(hwnd: Handle, point: *mut [i32; 2]) -> i32;
    fn SetCapture(hwnd: Handle) -> Handle;
    fn GetCapture() -> Handle;
    fn ReleaseCapture() -> i32;
    fn GetKeyState(key: i32) -> i16;
    fn SystemParametersInfoW(action: u32, param: u32, out: *mut c_void, flags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn SetDIBitsToDevice(
        dc: Handle,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        sx: i32,
        sy: i32,
        start: u32,
        lines: u32,
        bits: *const c_void,
        info: *const Bitmap,
        usage: u32,
    ) -> i32;
}

struct App {
    scene: Scene,
    down: bool,
    error: Option<String>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn update(hwnd: Handle, change: impl FnOnce(&mut App) -> bool) {
    // A native call can dispatch another message before it returns.
    let redraw = APP.with(|slot| {
        let Ok(mut state) = slot.try_borrow_mut() else { return false };
        state.as_mut().is_some_and(change)
    });
    if redraw {
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

fn scale(hwnd: Handle) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

fn paint(hwnd: Handle, dc: Handle) -> Result<(), String> {
    let mut bounds = [0; 4];
    if dc.is_null() || unsafe { GetClientRect(hwnd, &mut bounds) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let [_, _, width, height] = bounds;
    if width <= 0 || height <= 0 {
        return Ok(());
    }
    let dpi_scale = scale(hwnd);
    APP.with(|slot| {
        let Ok(mut state) = slot.try_borrow_mut() else { return Ok(()) };
        let Some(app) = state.as_mut() else { return Ok(()) };
        let (w, h) = (width as u32, height as u32);
        let pixels = app.scene.render(w, h, dpi_scale)?;
        if pixels.len() as u64 != u64::from(w) * u64::from(h) * 4 {
            return Err("invalid size of the rendered BGRA frame".into());
        }
        let info = Bitmap {
            size: size_of::<Bitmap>() as u32,
            width,
            height: -height,
            planes: 1,
            depth: 32,
            rest: [0; 6],
        };
        // GDI clips the transfer to the update region. Both buffers are live
        // until the call returns and each row already has DWORD alignment.
        unsafe { SetDIBitsToDevice(dc, 0, 0, w, h, 0, 0, 0, h, pixels.as_ptr().cast(), &info, 0) };
        Ok(())
    })
}

fn point(l: isize) -> [i32; 2] {
    [l as i16 as i32, (l >> 16) as i16 as i32]
}

unsafe extern "system" fn proc(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
    // Win32 supplies a live HWND on its owner thread and the event payloads
    // below remain valid for this call only.
    unsafe {
        match msg {
            0x0002 => PostQuitMessage(0), // WM_DESTROY
            0x0014 => return 1,           // WM_ERASEBKGND: the frame covers every pixel
            0x000F => {
                // WM_PAINT
                let mut ps: Paint = zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                let result = paint(hwnd, dc);
                EndPaint(hwnd, &ps);
                if let Err(error) = result {
                    update(hwnd, |app| {
                        app.error = Some(error);
                        false
                    });
                    DestroyWindow(hwnd);
                }
            }
            0x0318 => {
                // WM_PRINTCLIENT: a preview requested by the system.
                let _ = paint(hwnd, w as Handle);
            }
            0x02E0 if l != 0 => {
                // WM_DPICHANGED: use the suggested outer rectangle.
                let [x, y, right, bottom] = *(l as *const Rect);
                SetWindowPos(hwnd, null_mut(), x, y, right - x, bottom - y, 0x0014);
                InvalidateRect(hwnd, null(), 0);
            }
            0x0200..=0x0202 => {
                // move, left down, left up
                if msg == 0x0200 {
                    TrackMouseEvent(&mut Track {
                        size: size_of::<Track>() as u32,
                        flags: 2,
                        hwnd,
                        hover_time: 0,
                    });
                } else if msg == 0x0201 {
                    SetCapture(hwnd);
                }
                let [x, y] = point(l);
                let s = scale(hwnd);
                update(hwnd, |app| {
                    if msg != 0x0200 {
                        app.down = msg == 0x0201;
                    }
                    app.scene.pointer(x as f32 / s, y as f32 / s, app.down)
                });
                if msg == 0x0202 && GetCapture() == hwnd {
                    ReleaseCapture();
                }
            }
            0x02A3 => update(hwnd, |app| app.scene.pointer(-1.0, -1.0, app.down)), // WM_MOUSELEAVE
            0x0215 => update(hwnd, |app| {
                // WM_CAPTURECHANGED during a drag
                if !app.down {
                    return false;
                }
                app.down = false;
                app.scene.pointer(-1.0, -1.0, false)
            }),
            0x020A => {
                // WM_MOUSEWHEEL carries screen coordinates, unlike mouse moves.
                let mut p = point(l);
                if ScreenToClient(hwnd, &mut p) == 0 {
                    return 0;
                }
                let s = scale(hwnd);
                let mut lines = 3u32;
                SystemParametersInfoW(0x0068, 0, (&raw mut lines).cast(), 0);
                let step = if lines == u32::MAX {
                    let mut r = [0; 4];
                    GetClientRect(hwnd, &mut r);
                    r[3] as f32 / s * 0.9
                } else {
                    lines as f32 * 16.0
                };
                let dy = -((w >> 16) as i16 as f32) * step / 120.0;
                update(hwnd, |app| {
                    app.scene.scroll(p[0] as f32 / s, p[1] as f32 / s, dy);
                    dy != 0.0
                });
            }
            0x0100 => {
                // WM_KEYDOWN. System keys, including Alt+F4, go to DefWindowProcW.
                match w {
                    9 => {
                        let backwards = GetKeyState(0x10) < 0;
                        update(hwnd, |app| {
                            app.scene.tab(backwards);
                            true
                        });
                    }
                    13 | 32 if l & (1 << 30) == 0 => update(hwnd, |app| {
                        app.scene.activate();
                        true
                    }),
                    0x21 | 0x22 | 0x26 | 0x28 => {
                        let mut r = [0; 4];
                        GetClientRect(hwnd, &mut r);
                        let s = scale(hwnd);
                        let h = r[3] as f32 / s;
                        let amount = if w <= 0x22 { h * 0.9 } else { 40.0 };
                        let dy = if w == 0x21 || w == 0x26 { -amount } else { amount };
                        update(hwnd, |app| {
                            app.scene.scroll(r[2] as f32 / (2.0 * s), h * 0.5, dy);
                            true
                        });
                    }
                    _ => return DefWindowProcW(hwnd, msg, w, l),
                }
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
    }
    0
}

pub fn run(scene: Scene, title: &str, width: u32, height: u32) -> Result<(), String> {
    const STYLE: u32 = 0x00CF_0000; // WS_OVERLAPPEDWINDOW
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let class = wide("FrogLightLite");
    let title = wide(title);
    let fail = || std::io::Error::last_os_error().to_string();
    // Each native pointer below lives through its call. Win32 copies the class
    // and title. APP is set before showing this window and cleared on exit.
    unsafe {
        SetProcessDpiAwarenessContext(-4); // Per-Monitor V2
        let instance = GetModuleHandleW(null());
        let wc = Class {
            style: 3, // Redraw the entire scene on horizontal or vertical resize.
            proc,
            class_extra: 0,
            window_extra: 0,
            instance,
            icon: null_mut(),
            cursor: LoadCursorW(null_mut(), 32512 as *const u16),
            background: null_mut(),
            menu: null(),
            name: class.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            return Err(fail());
        }
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            STYLE,
            i32::MIN,
            0,
            640,
            480,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        if hwnd.is_null() {
            let error = fail();
            UnregisterClassW(class.as_ptr(), instance);
            return Err(error);
        }
        APP.with(|slot| {
            slot.replace(Some(App {
                scene,
                down: false,
                error: None,
            }))
        });
        let result = (|| {
            let dpi = GetDpiForWindow(hwnd);
            let physical = |v: u32| (v as f32 * dpi as f32 / 96.0).round().max(1.0) as i32;
            let mut r = [0, 0, physical(width), physical(height)];
            if dpi == 0
                || AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi) == 0
                || SetWindowPos(hwnd, null_mut(), 0, 0, r[2] - r[0], r[3] - r[1], 0x0016) == 0
            {
                return Err(fail());
            }
            ShowWindow(hwnd, 5);
            // Block until a message arrives. Only a change invalidates the frame.
            let mut msg: Message = zeroed();
            loop {
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    -1 => return Err(fail()),
                    0 => return Ok(()),
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        })();
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
        UnregisterClassW(class.as_ptr(), instance);
        let error = APP.with(|slot| slot.take().and_then(|app| app.error));
        if let Some(error) = error { Err(error) } else { result }
    }
}
