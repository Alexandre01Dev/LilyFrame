//! A surface shared by ANGLE and the CPU (or Metal, or another process): an IOSurface of RGBA rows, wrapped in a
//! pbuffer (EGL_ANGLE_iosurface_client_buffer) and bound to a texture of a context. Draw or copy into the texture,
//! then read the rows (`read`) or hand the IOSurface to Metal (`io_surface`) without a copy.

use super::{Context, Display, Error, Handle};
use std::ffi::c_void;

#[link(name = "IOSurface", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceCreate(properties: Handle) -> Handle;
    fn IOSurfaceLock(s: Handle, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(s: Handle, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetBaseAddress(s: Handle) -> *mut u8;
    fn IOSurfaceGetBytesPerRow(s: Handle) -> usize;
    fn IOSurfaceIsInUse(s: Handle) -> u8;
    fn IOSurfaceGetID(s: Handle) -> u32;
    fn IOSurfaceLookup(number: u32) -> Handle;
    fn IOSurfaceSetValue(s: Handle, key: Handle, value: Handle);
    fn IOSurfaceCopyValue(s: Handle, key: Handle) -> Handle;
    fn CFStringCreateWithCString(a: Handle, text: *const std::ffi::c_char, encoding: u32) -> Handle;
    fn CFGetTypeID(p: Handle) -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(n: Handle, ty: isize, v: *mut c_void) -> u8;
    fn CFDictionaryCreateMutable(a: Handle, capacity: isize, keys: *const c_void, values: *const c_void) -> Handle;
    fn CFDictionarySetValue(d: Handle, k: *const c_void, v: *const c_void);
    fn CFNumberCreate(a: Handle, ty: isize, v: *const c_void) -> Handle;
    fn CFRelease(p: *const c_void);
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
    static kIOSurfaceWidth: *const c_void;
    static kIOSurfaceHeight: *const c_void;
    static kIOSurfaceBytesPerElement: *const c_void;
    static kIOSurfacePixelFormat: *const c_void;
}

/// The serial number of a surface, attached to it: the system gives a surface's own number again at once to the next one.
fn serial_key() -> Handle {
    static KEY: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    // SAFETY: a NUL-terminated text in UTF-8; the string is kept for good.
    *KEY.get_or_init(|| unsafe { CFStringCreateWithCString(std::ptr::null_mut(), c"LilyFrameSerial".as_ptr(), 0x0800_0100) as usize }) as Handle
}

/// A number no other surface of the process has, whatever copy of this crate made it.
fn next_serial() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static NEXT: std::sync::OnceLock<AtomicU64> = std::sync::OnceLock::new();
    // (From where the system's generator says, as each `RandomState` is made of.)
    let first = || AtomicU64::new(std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 0u8));
    NEXT.get_or_init(first).fetch_add(1, Relaxed)
}

pub struct SharedSurface<'d> {
    d: &'d Display,
    serial: u64,
    surface: Handle,
    pbuffer: Handle,
    texture: u32,
    width: i32,
    height: i32,
}

impl<'d> SharedSurface<'d> {
    /// A surface of `width` x `height` RGBA8 pixels bound to a new TEXTURE_2D of `ctx` (made current; its
    /// TEXTURE_2D binding of the active unit is put back).
    pub fn new(ctx: &Context<'d>, width: i32, height: i32) -> Result<SharedSurface<'d>, Error> {
        if width < 1 || height < 1 {
            return Err(Error::Surface("an empty size"));
        }
        if !ctx.make_current() {
            return Err(Error::Surface("the context cannot be made current"));
        }
        let d = ctx.display();
        let (egl, gl) = (d.egl(), d.gl());
        let (display, config) = d.handles();
        // SAFETY: CoreFoundation objects made and released here; the pbuffer wraps the surface and is bound to a
        // texture of the current context.
        unsafe {
            let dict = CFDictionaryCreateMutable(std::ptr::null_mut(), 0, (&raw const kCFTypeDictionaryKeyCallBacks).cast(), (&raw const kCFTypeDictionaryValueCallBacks).cast());
            if dict.is_null() {
                return Err(Error::Surface("no CoreFoundation dictionary"));
            }
            let (bpe, fmt) = (4i32, i32::from_be_bytes(*b"RGBA"));
            for (k, v) in [(kIOSurfaceWidth, width), (kIOSurfaceHeight, height), (kIOSurfaceBytesPerElement, bpe), (kIOSurfacePixelFormat, fmt)] {
                let n = CFNumberCreate(std::ptr::null_mut(), 3, (&raw const v).cast());
                CFDictionarySetValue(dict, k, n);
                CFRelease(n);
            }
            let surface = IOSurfaceCreate(dict);
            CFRelease(dict);
            if surface.is_null() {
                return Err(Error::Surface("IOSurfaceCreate failed"));
            }
            // WIDTH, HEIGHT, IOSURFACE_PLANE 0, TEXTURE_TARGET TEXTURE_2D, TEXTURE_INTERNAL_FORMAT RGBA, TEXTURE_FORMAT
            // RGBA, TEXTURE_TYPE UNSIGNED_BYTE.
            let attrs = [0x3057, width, 0x3056, height, 0x345A, 0, 0x3081, 0x305F, 0x345D, 0x1908, 0x3080, 0x305E, 0x345C, 0x1401, 0x3038];
            let pbuffer = (egl.CreatePbufferFromClientBuffer)(display, 0x3454, surface, config, attrs.as_ptr());
            if pbuffer.is_null() {
                CFRelease(surface);
                return Err(Error::Surface("no pbuffer over the IOSurface"));
            }
            let mut previous = 0;
            (gl.GetIntegerv)(0x8069, &mut previous); // TEXTURE_BINDING_2D
            let mut texture = 0;
            (gl.GenTextures)(1, &mut texture);
            (gl.BindTexture)(0x0DE1, texture);
            let bound = (egl.BindTexImage)(display, pbuffer, 0x3084) != 0; // EGL_BACK_BUFFER
            (gl.BindTexture)(0x0DE1, previous as u32);
            if !bound {
                (gl.DeleteTextures)(1, &texture);
                (egl.DestroySurface)(display, pbuffer);
                CFRelease(surface);
                return Err(Error::Surface("the pbuffer could not be bound to a texture"));
            }
            let serial = next_serial();
            let n = CFNumberCreate(std::ptr::null_mut(), 4, (&raw const serial).cast()); // kCFNumberSInt64Type
            IOSurfaceSetValue(surface, serial_key(), n);
            CFRelease(n);
            Ok(SharedSurface { d, serial, surface, pbuffer, texture, width, height })
        }
    }

    /// The texture of the context it is bound to.
    pub fn texture(&self) -> u32 {
        self.texture
    }
    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }
    /// The IOSurface (an IOSurfaceRef: for Metal's newTextureWithDescriptor:iosurface:plane:, or another process),
    /// alive as long as this.
    pub fn io_surface(&self) -> *mut c_void {
        self.surface
    }
    /// What finds it again for as long as it lives (`Kept::find`): the system's number for it, and its serial number.
    pub fn name(&self) -> (u32, u64) {
        // SAFETY: a live surface.
        (unsafe { IOSurfaceGetID(self.surface) }, self.serial)
    }
    /// Whether whoever shows the IOSurface says that it still does (`IOSurfaceIncrementUseCount`): not to be drawn into.
    pub fn in_use(&self) -> bool {
        // SAFETY: a live surface.
        unsafe { IOSurfaceIsInUse(self.surface) != 0 }
    }

    /// Its rows, top to bottom as stored, into `out` (width * height * 4 bytes); after the GPU finished drawing into
    /// it (glFinish). False when `out` is too small or the surface cannot be locked.
    pub fn read(&self, out: &mut [u8]) -> bool {
        let (w, h) = (self.width as usize, self.height as usize);
        let row = w * 4;
        if out.len() < row * h {
            return false;
        }
        // SAFETY: the surface is locked while read, its rows of BytesPerRow bytes each, at least `row` long.
        unsafe {
            if IOSurfaceLock(self.surface, 1, std::ptr::null_mut()) != 0 {
                return false;
            }
            let base = IOSurfaceGetBaseAddress(self.surface);
            let stride = IOSurfaceGetBytesPerRow(self.surface);
            if stride == row {
                std::ptr::copy_nonoverlapping(base, out.as_mut_ptr(), row * h);
            } else {
                for y in 0..h {
                    std::ptr::copy_nonoverlapping(base.add(y * stride), out.as_mut_ptr().add(y * row), row);
                }
            }
            IOSurfaceUnlock(self.surface, 1, std::ptr::null_mut());
        }
        true
    }
}

impl Drop for SharedSurface<'_> {
    /// Its context must be current (the texture is the context's).
    fn drop(&mut self) {
        let (egl, gl) = (self.d.egl(), self.d.gl());
        let (display, _) = self.d.handles();
        // SAFETY: the pbuffer was bound to this texture (EGL_BACK_BUFFER); the surface is ours to release.
        unsafe {
            (egl.ReleaseTexImage)(display, self.pbuffer, 0x3084);
            (egl.DestroySurface)(display, self.pbuffer);
            (gl.DeleteTextures)(1, &self.texture);
            CFRelease(self.surface);
        }
    }
}

/// An IOSurface kept alive, by whoever shows it, past the `SharedSurface` that made it.
#[derive(Debug)]
pub struct Kept(usize);

impl Kept {
    /// The surface of this name (`SharedSurface::name`), made by any copy of this crate in the process; None once it is gone.
    pub fn find((number, serial): (u32, u64)) -> Option<Kept> {
        // SAFETY: the lookup answers a reference of ours or none, released in `drop`; the value read is copied, and is a
        // number of 64 bits when it says so.
        unsafe {
            let surface = IOSurfaceLookup(number);
            if surface.is_null() {
                return None;
            }
            let kept = Kept(surface as usize);
            let said = IOSurfaceCopyValue(surface, serial_key());
            if said.is_null() {
                return None;
            }
            let mut its = 0u64;
            let read = CFGetTypeID(said) == CFNumberGetTypeID() && CFNumberGetValue(said, 4, (&raw mut its).cast()) != 0;
            CFRelease(said);
            (read && its == serial).then_some(kept)
        }
    }
    /// The IOSurface (an IOSurfaceRef), alive as long as this.
    pub fn io_surface(&self) -> *mut c_void {
        self.0 as *mut c_void
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        // SAFETY: the reference taken in `of`.
        unsafe { CFRelease(self.0 as *const c_void) };
    }
}
