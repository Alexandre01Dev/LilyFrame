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

pub struct SharedSurface<'d> {
    d: &'d Display,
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
            Ok(SharedSurface { d, surface, pbuffer, texture, width, height })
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
