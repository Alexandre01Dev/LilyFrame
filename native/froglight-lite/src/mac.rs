//! A single AppKit window. AppKit owns the event loop and coalesces redraws.
//! Window coordinates are in points. The scene paints in Retina pixels.
use crate::render::Scene;
use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::ptr::{null, null_mut};

type Id = *mut c_void;
type Ref = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    w: f64,
    h: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    origin: Point,
    size: Size,
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn objc_allocateClassPair(parent: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(class: Id, sel: Id, imp: *const c_void, types: *const c_char) -> bool;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret(out: *mut Rect, receiver: Id, sel: Id);
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataCreate(allocator: Ref, data: *const u8, size: isize) -> Ref;
    fn CFRelease(value: Ref);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: Ref;
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGColorSpaceRelease(space: Ref);
    fn CGDataProviderCreateWithCFData(data: Ref) -> Ref;
    fn CGDataProviderRelease(provider: Ref);
    fn CGImageCreate(
        w: usize,
        h: usize,
        component: usize,
        bits: usize,
        stride: usize,
        space: Ref,
        info: u32,
        provider: Ref,
        decode: *const f64,
        interpolate: bool,
        intent: i32,
    ) -> Ref;
    fn CGImageRelease(image: Ref);
    fn CGContextDrawImage(context: Id, bounds: Rect, image: Ref);
}

// Use each selector's actual C signature, including struct arguments on arm64.
macro_rules! send {
    ($ret:ty; $receiver:expr, $selector:literal $(, $arg:expr => $ty:ty)*) => {{
        let call: unsafe extern "C" fn(Id, Id $(, $ty)*) -> $ret =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        let receiver = $receiver;
        let sel = unsafe { sel_registerName($selector.as_ptr()) };
        #[allow(unused_unsafe)]
        unsafe { call(receiver, sel $(, $arg)*) }
    }};
}

fn app() -> Id {
    send![Id; unsafe { objc_getClass(c"NSApplication".as_ptr()) }, c"sharedApplication"]
}

fn bounds(view: Id) -> Rect {
    #[cfg(target_arch = "x86_64")]
    {
        let mut out = std::mem::MaybeUninit::uninit();
        // Intel returns the 32-byte NSRect through a hidden first argument.
        unsafe {
            objc_msgSend_stret(out.as_mut_ptr(), view, sel_registerName(c"bounds".as_ptr()));
            out.assume_init()
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    send![Rect; view, c"bounds"]
}

struct App {
    scene: Scene,
    down: bool,
    error: Option<String>,
}

thread_local! {
    static STATE: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn update(view: Id, change: impl FnOnce(&mut App) -> bool) {
    let redraw = STATE.with(|slot| {
        let Ok(mut state) = slot.try_borrow_mut() else { return false };
        state.as_mut().is_some_and(change)
    });
    if redraw {
        send![(); view, c"setNeedsDisplay:", true => bool];
    }
}

fn present(ctx: Id, rect: Rect, w: u32, h: u32, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 != u64::from(w) * u64::from(h) * 4 {
        return Err("invalid size of the rendered BGRA frame".into());
    }
    // Quartz can retain the image after drawRect:. Give its provider a copy,
    // so the scene is free to repaint the same buffer for the next event.
    unsafe {
        let data = CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize);
        if data.is_null() {
            return Err("could not copy the frame".into());
        }
        let provider = CGDataProviderCreateWithCFData(data);
        CFRelease(data);
        if provider.is_null() {
            return Err("could not create the frame provider".into());
        }
        let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        if space.is_null() {
            CGDataProviderRelease(provider);
            return Err("could not create the display colour space".into());
        }
        // Little-endian, skip the first component (opaque BGRX).
        let image = CGImageCreate(
            w as usize,
            h as usize,
            8,
            32,
            w as usize * 4,
            space,
            0x2006,
            provider,
            null(),
            false,
            0,
        );
        CGColorSpaceRelease(space);
        CGDataProviderRelease(provider);
        if image.is_null() {
            return Err("could not create the display image".into());
        }
        CGContextDrawImage(ctx, rect, image);
        CGImageRelease(image);
    }
    Ok(())
}

extern "C" fn draw(view: Id, _: Id, _: Rect) {
    let rect = bounds(view);
    let window = send![Id; view, c"window"];
    let scale = send![f64; window, c"backingScaleFactor"].max(1.0);
    let w = (rect.size.w * scale).round() as u32;
    let h = (rect.size.h * scale).round() as u32;
    if w == 0 || h == 0 {
        return;
    }
    let class = unsafe { objc_getClass(c"NSGraphicsContext".as_ptr()) };
    let current = send![Id; class, c"currentContext"];
    let ctx = send![Id; current, c"CGContext"];
    let failed = STATE.with(|slot| {
        let Ok(mut state) = slot.try_borrow_mut() else { return false };
        let Some(app) = state.as_mut() else { return false };
        let result = if ctx.is_null() {
            Err("missing AppKit graphics context".into())
        } else {
            app.scene
                .render(w, h, scale as f32)
                .and_then(|pixels| present(ctx, rect, w, h, pixels))
        };
        if let Err(error) = result {
            app.error = Some(error);
            return true;
        }
        false
    });
    if failed {
        send![(); app(), c"stop:", view => Id];
    }
}

extern "C" fn accepts(_: Id, _: Id) -> bool {
    true
}

extern "C" fn resized(view: Id, _: Id, _: Id) {
    send![(); view, c"setNeedsDisplay:", true => bool];
}

extern "C" fn closed(view: Id, _: Id, _: Id) {
    send![(); app(), c"stop:", view => Id];
}

fn position(view: Id, event: Id) -> (f32, f32) {
    let loc = send![Point; event, c"locationInWindow"];
    let p = send![Point; view, c"convertPoint:fromView:", loc => Point, null_mut() => Id];
    // NSView's default origin is bottom left, the scene's is top left.
    (p.x as f32, (bounds(view).size.h - p.y) as f32)
}

extern "C" fn mouse(view: Id, _: Id, event: Id) {
    let (x, y) = position(view, event);
    let kind = send![usize; event, c"type"];
    update(view, |app| {
        if kind == 1 || kind == 2 {
            app.down = kind == 1;
        }
        if kind == 9 {
            return app.scene.pointer(-1.0, -1.0, app.down);
        } // mouseExited
        app.scene.pointer(x, y, app.down)
    });
}

extern "C" fn wheel(view: Id, _: Id, event: Id) {
    let (x, y) = position(view, event);
    let unit = if send![bool; event, c"hasPreciseScrollingDeltas"] {
        1.0
    } else {
        16.0
    };
    let dy = -send![f64; event, c"scrollingDeltaY"] as f32 * unit;
    if dy != 0.0 {
        update(view, |app| {
            app.scene.scroll(x, y, dy);
            true
        });
    }
}

extern "C" fn key(view: Id, _: Id, event: Id) {
    let code = send![u16; event, c"keyCode"];
    let mods = send![usize; event, c"modifierFlags"];
    if mods & (1 << 20) != 0 {
        if code == 12 || code == 13 {
            // Command-Q / Command-W
            let window = send![Id; view, c"window"];
            send![(); window, c"performClose:", view => Id];
        }
        return;
    }
    let repeat = send![bool; event, c"isARepeat"];
    let size = bounds(view).size;
    update(view, |app| {
        match code {
            48 => app.scene.tab(mods & (1 << 17) != 0),
            36 | 49 | 76 if !repeat => app.scene.activate(),
            116 | 121 | 125 | 126 => {
                let dy = if code < 125 { size.h as f32 * 0.9 } else { 40.0 };
                let dy = if code == 116 || code == 126 { -dy } else { dy };
                app.scene.scroll(size.w as f32 / 2.0, size.h as f32 / 2.0, dy);
            }
            _ => return false,
        }
        true
    });
}

fn view_class() -> Result<Id, String> {
    // Only the main AppKit thread calls this function. Its registered class
    // and callbacks have process lifetime.
    unsafe {
        let name = c"FrogLightLiteView".as_ptr();
        let existing = objc_getClass(name);
        if !existing.is_null() {
            return Ok(existing);
        }
        let class = objc_allocateClassPair(objc_getClass(c"NSView".as_ptr()), name, 0);
        if class.is_null() {
            return Err("cannot allocate NSView class".into());
        }
        let yes = if cfg!(target_arch = "x86_64") { c"c@:" } else { c"B@:" };
        for (selector, imp, types) in [
            (c"drawRect:", draw as *const c_void, c"v@:{CGRect={CGPoint=dd}{CGSize=dd}}"),
            (c"acceptsFirstResponder", accepts as *const c_void, yes),
            (c"mouseMoved:", mouse as *const c_void, c"v@:@"),
            (c"mouseEntered:", mouse as *const c_void, c"v@:@"),
            (c"mouseExited:", mouse as *const c_void, c"v@:@"),
            (c"mouseDragged:", mouse as *const c_void, c"v@:@"),
            (c"mouseDown:", mouse as *const c_void, c"v@:@"),
            (c"mouseUp:", mouse as *const c_void, c"v@:@"),
            (c"scrollWheel:", wheel as *const c_void, c"v@:@"),
            (c"keyDown:", key as *const c_void, c"v@:@"),
            (c"windowDidChangeBackingProperties:", resized as *const c_void, c"v@:@"),
            (c"windowDidResize:", resized as *const c_void, c"v@:@"),
            (c"windowWillClose:", closed as *const c_void, c"v@:@"),
        ] {
            if !class_addMethod(class, sel_registerName(selector.as_ptr()), imp, types.as_ptr()) {
                return Err("cannot register the AppKit window callbacks".into());
            }
        }
        objc_registerClassPair(class);
        Ok(class)
    }
}

fn show(scene: Scene, title: &str, width: u32, height: u32) -> Result<(), String> {
    let application = app();
    send![bool; application, c"setActivationPolicy:", 0isize => isize];
    let class = view_class()?;
    let rect = Rect {
        origin: Point { x: 0.0, y: 0.0 },
        size: Size {
            w: width as f64,
            h: height as f64,
        },
    };
    let allocated = send![Id; unsafe { objc_getClass(c"NSWindow".as_ptr()) }, c"alloc"];
    let window = send![Id; allocated, c"initWithContentRect:styleMask:backing:defer:",
                       rect => Rect, 15usize => usize, 2usize => usize, false => bool];
    if window.is_null() {
        return Err("cannot create an AppKit window".into());
    }
    send![(); window, c"setReleasedWhenClosed:", false => bool];
    let view = send![Id; send![Id; class, c"alloc"], c"initWithFrame:", rect => Rect];
    if view.is_null() {
        send![(); window, c"release"];
        return Err("cannot create the content view".into());
    }
    let string = send![Id; unsafe { objc_getClass(c"NSString".as_ptr()) }, c"alloc"];
    let name = send![Id; string, c"initWithBytes:length:encoding:",
                     title.as_ptr() => *const u8, title.len() => usize, 4usize => usize];
    send![(); window, c"setTitle:", name => Id];
    send![(); name, c"release"];
    STATE.with(|slot| {
        slot.replace(Some(App {
            scene,
            down: false,
            error: None,
        }))
    });
    send![(); window, c"setContentView:", view => Id];
    send![(); window, c"setDelegate:", view => Id];
    send![(); window, c"setAcceptsMouseMovedEvents:", true => bool];
    let tracking = send![Id; unsafe { objc_getClass(c"NSTrackingArea".as_ptr()) }, c"alloc"];
    // Mouse in/out and moves, while the window is key, following its visible rectangle.
    let area = send![Id; tracking, c"initWithRect:options:owner:userInfo:",
                     rect => Rect, 0x223usize => usize, view => Id, null_mut() => Id];
    send![(); view, c"addTrackingArea:", area => Id];
    send![(); area, c"release"];
    send![(); window, c"center"];
    send![(); window, c"makeKeyAndOrderFront:", null_mut() => Id];
    send![bool; window, c"makeFirstResponder:", view => Id];
    send![(); application, c"activateIgnoringOtherApps:", true => bool];
    if STATE.with(|slot| slot.borrow().as_ref().is_some_and(|app| app.error.is_none())) {
        send![(); application, c"run"];
    }
    send![(); window, c"setDelegate:", null_mut() => Id];
    send![(); window, c"orderOut:", null_mut() => Id];
    send![(); view, c"release"];
    send![(); window, c"release"];
    let error = STATE.with(|slot| slot.take().and_then(|app| app.error));
    if let Some(error) = error { Err(error) } else { Ok(()) }
}

pub fn run(scene: Scene, title: &str, width: u32, height: u32) -> Result<(), String> {
    let thread = unsafe { objc_getClass(c"NSThread".as_ptr()) };
    if !send![bool; thread, c"isMainThread"] {
        return Err("AppKit needs the main thread".into());
    }
    let pool = send![Id; unsafe { objc_getClass(c"NSAutoreleasePool".as_ptr()) }, c"new"];
    let result = show(scene, title, width, height);
    send![(); pool, c"drain"];
    result
}
