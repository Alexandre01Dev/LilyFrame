//! Pictures of a page.

#[cfg(target_os = "macos")]
use crate::native::Held;

/// The order of a pixel's four bytes. Both are 8 bits a channel, sRGB, premultiplied by alpha as they are stored: over a
/// scene, the result is `page + scene * (1 - page's alpha)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Format {
    /// Blue, green, red, alpha.
    #[default]
    Bgra,
    /// Red, green, blue, alpha.
    Rgba,
}

/// A rectangle of a picture, in its own pixels.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// What is known of a picture.
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct Frame {
    /// Larger for a later picture; 0 is no picture.
    pub number: u64,
    /// Its pixels.
    pub width: u32,
    /// Its pixels.
    pub height: u32,
    /// Bytes from a row to the next.
    pub stride: u32,
    /// The order of its bytes.
    pub format: Format,
    /// Its pixels per CSS pixel.
    pub scale: f32,
    /// What changed since the picture the application had; the whole picture when its size changed.
    pub dirty: Vec<Rect>,
}

/// The application's own copy of a view's newest picture, brought up to date by [`View::refresh`](crate::View::refresh).
#[derive(Debug, Default)]
pub struct Picture {
    pub(crate) view: u64,
    pub(crate) frame: Frame,
    pub(crate) pixels: Vec<u8>,
}

impl Picture {
    /// No picture yet.
    pub fn new() -> Picture {
        Picture::default()
    }

    /// Its size, its number, and what the last refresh changed.
    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// `frame().height` rows of `frame().stride` bytes, the top one first.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels[..self.frame.stride as usize * self.frame.height as usize]
    }
}

/// A picture held in an IOSurface, which Metal, OpenGL and Core Animation read where it is: as [`Held`], unchanged until
/// this is dropped. Drop it once the graphics card has finished reading it (a completed command buffer).
#[cfg(target_os = "macos")]
pub struct Surface(pub(crate) Held);

#[cfg(target_os = "macos")]
impl Surface {
    /// Its size, its number, and what changed.
    pub fn frame(&self) -> &Frame {
        self.0.frame()
    }

    /// The `IOSurfaceRef`, BGRA. Whoever keeps it longer than this retains it, and sees later pictures drawn in it.
    pub fn as_ptr(&self) -> *mut std::ffi::c_void {
        self.0.surface()
    }
}
