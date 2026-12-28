//! One resizable X11 window. XWayland works through the same Xlib connection.
use crate::render::Scene;
use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::ptr::{null, null_mut};

type Handle = *mut c_void;
type Id = c_ulong;

// Xlib uses C long for XIDs, timestamps and the 24-word XEvent union.
#[repr(C)]
#[derive(Clone, Copy)]
struct Header {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: Handle,
    window: Id,
}

// XKeyEvent, XButtonEvent and XMotionEvent share the fields through state.
#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    header: Header,
    root: Id,
    child: Id,
    time: c_ulong,
    x: c_int,
    y: c_int,
    root_x: c_int,
    root_y: c_int,
    state: c_uint,
    detail: c_uint,
    same_screen: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Configure {
    header: Header,
    window: Id,
    x: c_int,
    y: c_int,
    width: c_int,
    height: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Client {
    header: Header,
    message_type: Id,
    format: c_int,
    data: [c_long; 5],
}

#[repr(C)]
union Event {
    kind: c_int,
    input: Input,
    configure: Configure,
    client: Client,
    pad: [c_long; 24],
}

// Public prefix of XImage. Xlib allocates the full structure, including the
// trailing operation table used by XPutPixel and XDestroyImage.
#[repr(C)]
struct Image {
    width: c_int,
    height: c_int,
    offset: c_int,
    format: c_int,
    data: *mut c_char,
    byte_order: c_int,
    unit: c_int,
    bit_order: c_int,
    pad: c_int,
    depth: c_int,
    stride: c_int,
    bits: c_int,
    red: c_ulong,
    green: c_ulong,
    blue: c_ulong,
}

#[link(name = "X11")]
unsafe extern "C" {
    fn XOpenDisplay(name: *const c_char) -> Handle;
    fn XCloseDisplay(display: Handle) -> c_int;
    fn XDefaultScreen(display: Handle) -> c_int;
    fn XDefaultRootWindow(display: Handle) -> Id;
    fn XDefaultGC(display: Handle, screen: c_int) -> Handle;
    fn XDefaultVisual(display: Handle, screen: c_int) -> Handle;
    fn XDefaultDepth(display: Handle, screen: c_int) -> c_int;
    fn XResourceManagerString(display: Handle) -> *const c_char;
    fn XCreateSimpleWindow(
        display: Handle, parent: Id, x: c_int, y: c_int, width: c_uint, height: c_uint,
        border_width: c_uint, border: c_ulong, background: c_ulong,
    ) -> Id;
    fn XStoreName(display: Handle, window: Id, name: *const c_char) -> c_int;
    fn XInternAtom(display: Handle, name: *const c_char, only_if_exists: c_int) -> Id;
    fn XChangeProperty(
        display: Handle, window: Id, property: Id, kind: Id, format: c_int,
        mode: c_int, data: *const u8, len: c_int,
    ) -> c_int;
    fn XSetWMProtocols(display: Handle, window: Id, protocols: *mut Id, count: c_int) -> c_int;
    fn XSelectInput(display: Handle, window: Id, mask: c_long) -> c_int;
    fn XMapWindow(display: Handle, window: Id) -> c_int;
    fn XNextEvent(display: Handle, event: *mut Event) -> c_int;
    fn XPending(display: Handle) -> c_int;
    fn XLookupKeysym(event: *mut Input, index: c_int) -> Id;
    fn XCreateImage(
        display: Handle, visual: Handle, depth: c_uint, format: c_int, offset: c_int,
        data: *mut c_char, width: c_uint, height: c_uint, pad: c_int, stride: c_int,
    ) -> *mut Image;
    fn XPutPixel(image: *mut Image, x: c_int, y: c_int, pixel: c_ulong) -> c_int;
    fn XPutImage(
        display: Handle, window: Id, gc: Handle, image: *mut Image,
        sx: c_int, sy: c_int, dx: c_int, dy: c_int, width: c_uint, height: c_uint,
    ) -> c_int;
    fn XDestroyImage(image: *mut Image) -> c_int;
    fn XFlush(display: Handle) -> c_int;
}

struct Display(Handle);

impl Drop for Display {
    fn drop(&mut self) {
        // Closing the connection destroys its window and default GC.
        unsafe { XCloseDisplay(self.0) };
    }
}

struct Frame(*mut Image);

impl Drop for Frame {
    fn drop(&mut self) {
        // Neither the scene's BGRA buffer nor our conversion buffer belongs to Xlib.
        unsafe {
            (*self.0).data = null_mut();
            XDestroyImage(self.0);
        }
    }
}

impl Display {
    fn scale(&self) -> f32 {
        let resources = unsafe { XResourceManagerString(self.0) };
        if resources.is_null() { return 1.0; }
        let text = unsafe { CStr::from_ptr(resources) }.to_string_lossy();
        text.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            if key.trim() != "Xft.dpi" { return None; }
            let scale = value.trim().parse::<f32>().ok()? / 96.0;
            (0.5..=8.0).contains(&scale).then_some(scale)
        }).unwrap_or(1.0)
    }

    fn paint(&self, window: Id, w: u32, h: u32, pixels: &[u8]) -> Result<(), String> {
        if pixels.len() as u64 != u64::from(w) * u64::from(h) * 4 {
            return Err("invalid size of the rendered BGRA frame".into());
        }
        // XPutImage copies its input into the request before returning.
        unsafe {
            let d = self.0;
            let screen = XDefaultScreen(d);
            let depth = XDefaultDepth(d, screen);
            let ptr = XCreateImage(d, XDefaultVisual(d, screen), depth as u32, 2, 0,
                                   null_mut(), w, h, 32, 0); // ZPixmap
            if ptr.is_null() { return Err("XCreateImage failed".into()); }
            let mut converted = Vec::<u8>::new();
            let _frame = Frame(ptr);
            let masks = [(*ptr).blue, (*ptr).green, (*ptr).red];
            let stride = (*ptr).stride;
            if (*ptr).bits == 32 && (*ptr).byte_order == 0 && stride == (w * 4) as i32
                && masks == [0xff, 0xff00, 0xff0000] {
                (*ptr).data = pixels.as_ptr().cast_mut().cast();
            } else {
                // Other TrueColor visuals, including 16-bit remote displays.
                if masks.contains(&0) || stride <= 0 || stride as u64 > u64::from(w) * 4 {
                    return Err("FrogLight requires an X11 TrueColor visual".into());
                }
                converted.resize(stride as usize * h as usize, 0);
                (*ptr).data = converted.as_mut_ptr().cast();
                for (i, p) in pixels.chunks_exact(4).enumerate() {
                    let mut color = 0;
                    for (channel, mask) in p.iter().zip(masks) {
                        let shift = mask.trailing_zeros();
                        let value = (u64::from(*channel) * ((mask >> shift) as u64) + 127) / 255;
                        color |= (value as c_ulong) << shift;
                    }
                    XPutPixel(ptr, (i % w as usize) as i32, (i / w as usize) as i32, color);
                }
            }
            XPutImage(d, window, XDefaultGC(d, screen), ptr, 0, 0, 0, 0, w, h);
            XFlush(d);
        }
        Ok(())
    }
}

pub fn run(mut scene: Scene, title: &str, width: u32, height: u32) -> Result<(), String> {
    let title = CString::new(title).map_err(|_| "window title contains NUL")?;
    // This thread owns the display and is the only one calling Xlib.
    unsafe {
        let d = XOpenDisplay(null());
        if d.is_null() { return Err("cannot open DISPLAY (X11 or XWayland required)".into()); }
        let display = Display(d);
        let scale = display.scale();
        let physical = |v: u32| (v as f32 * scale).round().clamp(1.0, 32767.0) as u32;
        let (mut w, mut h) = (physical(width), physical(height));
        let window = XCreateSimpleWindow(d, XDefaultRootWindow(d), 0, 0, w, h, 0, 0, 0);
        if window == 0 { return Err("XCreateSimpleWindow failed".into()); }
        let atom = |name: &CStr| XInternAtom(d, name.as_ptr(), 0);
        let wm = atom(c"WM_PROTOCOLS");
        let mut close = atom(c"WM_DELETE_WINDOW");
        XSetWMProtocols(d, window, &mut close, 1);
        XStoreName(d, window, title.as_ptr());
        XChangeProperty(d, window, atom(c"_NET_WM_NAME"), atom(c"UTF8_STRING"), 8, 0,
                        title.as_bytes().as_ptr(), title.as_bytes().len() as i32);
        // KeyPress, button presses/releases, LeaveWindow, PointerMotion,
        // Exposure, StructureNotify and FocusChange.
        XSelectInput(d, window, 1 | 4 | 8 | 32 | 64 | (1 << 15) | (1 << 17) | (1 << 21));
        XMapWindow(d, window);
        let mut down = false;
        loop {
            let mut dirty = false;
            // Block when idle. Bound the number of events per frame so continuous
            // resize and pointer motion still produce visible updates.
            for _ in 0..64 {
                let mut event = Event { pad: [0; 24] };
                XNextEvent(d, &mut event);
                match event.kind {
                    12 => dirty = true, // Expose
                    17 => return Ok(()), // DestroyNotify
                    33 if event.client.message_type == wm && event.client.format == 32
                        && event.client.data[0] as Id == close => return Ok(()),
                    22 => { // ConfigureNotify
                        let next = (event.configure.width as u32, event.configure.height as u32);
                        if next != (w, h) && next.0 != 0 && next.1 != 0 {
                            (w, h) = next;
                            dirty = true;
                        }
                    }
                    4..=6 => { // ButtonPress, ButtonRelease or MotionNotify
                        let x = event.input.x as f32 / scale;
                        let y = event.input.y as f32 / scale;
                        if event.kind == 6 {
                            dirty |= scene.pointer(x, y, down);
                        } else if event.input.detail == 1 {
                            down = event.kind == 4;
                            dirty |= scene.pointer(x, y, down);
                        } else if event.kind == 4 && matches!(event.input.detail, 4 | 5) {
                            scene.scroll(x, y, if event.input.detail == 4 { -48.0 } else { 48.0 });
                            dirty = true;
                        }
                    }
                    8 | 10 => { // LeaveNotify or FocusOut
                        if event.kind == 10 { down = false; }
                        dirty |= scene.pointer(-1.0, -1.0, down);
                    }
                    2 => { // KeyPress
                        let key = XLookupKeysym(&raw mut event.input, 0);
                        match key {
                            0xff09 | 0xfe20 => {
                                scene.tab(key == 0xfe20 || event.input.state & 1 != 0);
                                dirty = true;
                            }
                            0xff0d | 0xff8d | 0x20 => { scene.activate(); dirty = true; }
                            0xff52 | 0xff54 | 0xff55 | 0xff56 => {
                                let height = h as f32 / scale;
                                let amount = if key >= 0xff55 { height * 0.9 } else { 40.0 };
                                let dy = if matches!(key, 0xff52 | 0xff55) { -amount } else { amount };
                                scene.scroll(w as f32 / (2.0 * scale), height * 0.5, dy);
                                dirty = true;
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
                if XPending(d) == 0 { break; }
            }
            if dirty {
                display.paint(window, w, h, scene.render(w, h, scale)?)?;
            }
        }
    }
}
