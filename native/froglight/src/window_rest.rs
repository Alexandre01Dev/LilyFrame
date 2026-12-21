//! The window of an app whose views cover its page but for a strip at its top (a browser's bar over its tabs), at rest.
//!
//! Its Metal layer keeps the drawable on screen, the window's size (17 MB at 2400x1800), for the strip alone: the rest
//! of it is under the views' layers (view_surface.rs). Once the window has been at rest for the trim's two seconds, the
//! strip is drawn again (`strip` target of main.rs) into a Metal layer of its size put *below* the window's, and the
//! window's layer, no longer opaque, presents a transparent drawable of one pixel: the strip shows through, the large
//! drawable is let go. The next frame of the window is presented as any other, opaque, over the strip, whatever its
//! timing: nothing waits for the strip to go, which is taken away later.
//!
//! The strip is a Metal layer and not a surface or an image: the same pixels then go through the same colours to the
//! screen (a Metal layer without a colour space is not matched, an image is).

use crate::view_surface::objc::{autoreleased, class, msg, CGRect, CGSize, Id};
use std::ffi::c_void;
use std::time::{Duration, Instant};

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {}

#[repr(C)]
#[derive(Clone, Copy)]
struct Size3 {
    w: usize,
    h: usize,
    d: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Color {
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

/// MTLPixelFormatBGRA8Unorm: the window's layer's, unless it shows an extended range.
const BGRA8: usize = 80;
/// Between the first drawable of one pixel and the second, which lets the large one go (Core Animation keeps the one
/// before the one it shows), and between a frame of the window's and the strip's end.
const SETTLE: Duration = Duration::from_millis(120);

enum State {
    Awake,
    /// The strip shown (its layer, +1), of this height in points; `settle`: when the second drawable is due.
    Resting { strip: Id, height: f32, settle: Option<Instant> },
    /// The window's frames are back over it: taken away then.
    Waking { strip: Id, at: Instant },
}

pub struct WindowRest {
    /// The window's Metal layer, its content view's.
    root: Id,
    state: State,
    trace: bool,
}

impl WindowRest {
    /// None: the content view's layer is not a Metal one over another (OpenGL's).
    pub fn new(glfw: *mut c_void) -> Option<WindowRest> {
        let view = msg![Id; crate::window_motion::mac::ns_window(glfw)?, "contentView"];
        if view.is_null() {
            return None;
        }
        let root = msg![Id; view, "layer"];
        if root.is_null() || !msg![bool; root, "isKindOfClass:", class(c"CAMetalLayer") => Id] {
            return None;
        }
        Some(WindowRest { root, state: State::Awake, trace: std::env::var_os("FROGLIGHT_TRACE_FRAMES").is_some() })
    }

    pub fn awake(&self) -> bool {
        matches!(self.state, State::Awake)
    }

    /// The window rests on the strip `pixels`: `w`x`h` of BGRA rows, its top row first, at `scale` pixels a point.
    /// Whether it does (not for a layer in another format, or in no window).
    pub fn rest(&mut self, pixels: &[u8], w: usize, h: usize, scale: f32, now: Instant) -> bool {
        if !self.awake() || w == 0 || h == 0 || pixels.len() != w * h * 4 || scale <= 0.0 {
            return false;
        }
        let (under, device) = (msg![Id; self.root, "superlayer"], msg![Id; self.root, "device"]);
        if under.is_null() || device.is_null() || msg![usize; self.root, "pixelFormat"] != BGRA8 {
            return false;
        }
        autoreleased(|| {
            let frame = crate::view_surface::objc::layer_frame(self.root);
            let height = h as f64 / scale as f64;
            let y = if msg![bool; under, "contentsAreFlipped"] { frame.y } else { frame.y + frame.h - height };
            let strip = msg![Id; msg![Id; class(c"CAMetalLayer"), "alloc"], "init"];
            msg![(); strip, "setDevice:", device => Id];
            msg![(); strip, "setPixelFormat:", BGRA8 => usize];
            msg![(); strip, "setColorspace:", msg![*mut c_void; self.root, "colorspace"] => *mut c_void];
            msg![(); strip, "setFramebufferOnly:", false => bool];
            msg![(); strip, "setOpaque:", true => bool];
            msg![(); strip, "setMaximumDrawableCount:", 2 => usize];
            msg![(); strip, "setContentsScale:", scale as f64 => f64];
            msg![(); strip, "setDrawableSize:", CGSize { w: w as f64, h: h as f64 } => CGSize];
            msg![(); strip, "setFrame:", CGRect { x: frame.x, y, w: w as f64 / scale as f64, h: height } => CGRect];
            // (Kept at the window's top while it is resized: flexible below, NSViewMinYMargin of a layer's.)
            transaction(|| {
                msg![(); under, "insertSublayer:below:", strip => Id, self.root => Id];
                msg![(); self.root, "setOpaque:", false => bool];
            });
            if !show_pixels(device, strip, pixels, w, h) {
                self.end(strip);
                return false;
            }
            show_nothing(device, self.root);
            if self.trace {
                eprintln!("window: at rest on its strip of {w}x{h}");
            }
            self.state = State::Resting { strip, height: h as f32 / scale, settle: Some(now + SETTLE) };
            true
        })
    }

    /// A frame of the window's presented (over the strip, wherever it is).
    pub fn drawn(&mut self, now: Instant) {
        if let State::Resting { strip, .. } = self.state {
            self.state = State::Waking { strip, at: now + SETTLE };
        }
    }

    /// What is due, `uncovered` the height of the window no view covers now: whether the window must draw a frame (a
    /// view no longer covers what the strip does not show).
    pub fn turn(&mut self, uncovered: Option<f32>, now: Instant) -> bool {
        match &mut self.state {
            State::Awake => false,
            State::Resting { strip, height, settle } => {
                if settle.is_some_and(|t| now >= t) {
                    *settle = None;
                    let (strip, device) = (*strip, msg![Id; self.root, "device"]);
                    autoreleased(|| {
                        show_nothing(device, self.root);
                        // (Its spare, never drawn.)
                        msg![(); strip, "setDrawableSize:", CGSize { w: 1.0, h: 1.0 } => CGSize];
                        msg![Id; strip, "nextDrawable"];
                    });
                }
                uncovered.is_none_or(|h| h > *height + 0.5)
            }
            State::Waking { strip, at } => {
                if now >= *at {
                    let strip = *strip;
                    self.end(strip);
                }
                false
            }
        }
    }

    pub fn wake_at(&self) -> Option<Instant> {
        match self.state {
            State::Resting { settle, .. } => settle,
            State::Waking { at, .. } => Some(at),
            State::Awake => None,
        }
    }

    /// The window's layer opaque again, the strip gone.
    fn end(&mut self, strip: Id) {
        transaction(|| {
            msg![(); self.root, "setOpaque:", true => bool];
            msg![(); strip, "removeFromSuperlayer"];
        });
        msg![(); strip, "release"];
        self.state = State::Awake;
    }
}

/// The layers changed at once, without their implicit animations.
fn transaction(change: impl FnOnce()) {
    let ca = class(c"CATransaction");
    msg![(); ca, "begin"];
    msg![(); ca, "setDisableActions:", true => bool];
    change();
    msg![(); ca, "commit"];
    msg![(); ca, "flush"];
}

/// The layer's next drawable, drawn by `encode` in a command buffer of its own, presented.
fn present(device: Id, layer: Id, encode: impl FnOnce(Id, Id)) -> bool {
    let drawable = msg![Id; layer, "nextDrawable"];
    if drawable.is_null() {
        return false;
    }
    let queue = msg![Id; device, "newCommandQueue"];
    if queue.is_null() {
        return false;
    }
    let commands = msg![Id; queue, "commandBuffer"];
    encode(commands, msg![Id; drawable, "texture"]);
    msg![(); commands, "presentDrawable:", drawable => Id];
    msg![(); commands, "commit"];
    // (The command buffer keeps its queue until it is done.)
    msg![(); queue, "release"];
    true
}

fn show_pixels(device: Id, layer: Id, pixels: &[u8], w: usize, h: usize) -> bool {
    // MTLResourceStorageModeShared.
    let bytes = msg![Id; device, "newBufferWithBytes:length:options:", pixels.as_ptr().cast() => *const c_void, pixels.len() => usize, 0 => usize];
    if bytes.is_null() {
        return false;
    }
    let done = present(device, layer, |commands, texture| {
        let copy = msg![Id; commands, "blitCommandEncoder"];
        msg![(); copy, "copyFromBuffer:sourceOffset:sourceBytesPerRow:sourceBytesPerImage:sourceSize:toTexture:destinationSlice:destinationLevel:destinationOrigin:",
            bytes => Id, 0 => usize, w * 4 => usize, w * h * 4 => usize, Size3 { w, h, d: 1 } => Size3,
            texture => Id, 0 => usize, 0 => usize, Size3 { w: 0, h: 0, d: 0 } => Size3];
        msg![(); copy, "endEncoding"];
    });
    msg![(); bytes, "release"];
    done
}

/// A transparent drawable of one pixel in the window's layer (the engine asks for the window's size again as it draws
/// its next frame).
fn show_nothing(device: Id, layer: Id) {
    msg![(); layer, "setDrawableSize:", CGSize { w: 1.0, h: 1.0 } => CGSize];
    present(device, layer, |commands, texture| {
        let pass = msg![Id; class(c"MTLRenderPassDescriptor"), "renderPassDescriptor"];
        let color = msg![Id; msg![Id; pass, "colorAttachments"], "objectAtIndexedSubscript:", 0 => usize];
        msg![(); color, "setTexture:", texture => Id];
        // MTLLoadActionClear, MTLStoreActionStore.
        msg![(); color, "setLoadAction:", 2 => usize];
        msg![(); color, "setStoreAction:", 1 => usize];
        msg![(); color, "setClearColor:", Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } => Color];
        msg![(); msg![Id; commands, "renderCommandEncoderWithDescriptor:", pass => Id], "endEncoding"];
    });
}

/// The strip's pixels as the engine reads a target back (RGBA, its bottom row first), as a drawable has them (BGRA, its
/// top row first).
pub fn rows_for_a_drawable(rgba: &mut [u8], w: usize) {
    let row = w * 4;
    if row == 0 {
        return;
    }
    let h = rgba.len() / row;
    for y in 0..h / 2 {
        let (top, bottom) = rgba.split_at_mut((h - 1 - y) * row);
        top[y * row..(y + 1) * row].swap_with_slice(&mut bottom[..row]);
    }
    for p in rgba.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_target_read_back_is_turned_over_with_its_colours_in_the_drawables_order() {
        let row = |a: u8| [a, a + 1, a + 2, 255, a + 3, a + 4, a + 5, 254];
        let mut px = [row(10), row(20), row(30)].concat();
        super::rows_for_a_drawable(&mut px, 2);
        assert_eq!(&px[..8], &[32, 31, 30, 255, 35, 34, 33, 254]);
        assert_eq!(&px[8..12], &[22, 21, 20, 255]);
        assert_eq!(&px[16..20], &[12, 11, 10, 255]);
        super::rows_for_a_drawable(&mut [], 0);
    }
}
