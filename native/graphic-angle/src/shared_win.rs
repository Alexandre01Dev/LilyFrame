//! A surface shared by ANGLE and another Direct3D 11 device: a pbuffer whose texture has a handle
//! (EGL_ANGLE_surface_d3d_texture_2d_share_handle), bound to a texture of a context. Draw or copy into the texture, flush,
//! then open the handle (`ID3D11Device::OpenSharedResource`): nothing goes through the CPU.

use super::{Context, Display, Error, Handle};

pub struct SharedSurface<'d> {
    d: &'d Display,
    pbuffer: Handle,
    handle: Handle,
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
        let (Some(create), Some(query)) = (d.optional(b"eglCreatePbufferSurface\0"), d.optional(b"eglQuerySurfacePointerANGLE\0")) else {
            return Err(Error::Surface("no pbuffer with a handle"));
        };
        // SAFETY: the library's entry points of these names, by their C signatures; the pbuffer is bound to a texture of
        // the current context, and destroyed when it cannot be.
        unsafe {
            let create = std::mem::transmute::<Handle, unsafe extern "C" fn(Handle, Handle, *const i32) -> Handle>(create);
            let query = std::mem::transmute::<Handle, unsafe extern "C" fn(Handle, Handle, i32, *mut Handle) -> u32>(query);
            // WIDTH, HEIGHT, TEXTURE_TARGET TEXTURE_2D, TEXTURE_FORMAT TEXTURE_RGBA.
            let attrs = [0x3057, width, 0x3056, height, 0x3081, 0x305F, 0x3080, 0x305E, 0x3038];
            let pbuffer = create(display, config, attrs.as_ptr());
            if pbuffer.is_null() {
                return Err(Error::Surface("no pbuffer"));
            }
            let mut handle: Handle = std::ptr::null_mut();
            // EGL_D3D_TEXTURE_2D_SHARE_HANDLE_ANGLE
            if query(display, pbuffer, 0x3200, &mut handle) == 0 || handle.is_null() {
                (egl.DestroySurface)(display, pbuffer);
                return Err(Error::Surface("the pbuffer has no handle"));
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
                return Err(Error::Surface("the pbuffer could not be bound to a texture"));
            }
            Ok(SharedSurface { d, pbuffer, handle, texture, width, height })
        }
    }

    /// The texture of the context it is bound to.
    pub fn texture(&self) -> u32 {
        self.texture
    }
    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }
    /// What another device of the process opens it by, alive as long as this.
    pub fn handle(&self) -> u64 {
        self.handle as usize as u64
    }
}

impl Drop for SharedSurface<'_> {
    /// Its context must be current (the texture is the context's).
    fn drop(&mut self) {
        let (egl, gl) = (self.d.egl(), self.d.gl());
        let (display, _) = self.d.handles();
        // SAFETY: the pbuffer was bound to this texture (EGL_BACK_BUFFER).
        unsafe {
            (egl.ReleaseTexImage)(display, self.pbuffer, 0x3084);
            (egl.DestroySurface)(display, self.pbuffer);
            (gl.DeleteTextures)(1, &self.texture);
        }
    }
}
