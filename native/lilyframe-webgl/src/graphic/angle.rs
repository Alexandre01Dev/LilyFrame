//! The OpenGL ES executor, over ANGLE (graphic-angle: on macOS the system's, WebKit's, on Metal), loaded at the
//! first WebGL context, never before (a page without WebGL pays nothing). The only file of lilyframe-webgl that knows
//! ANGLE: another executor (Metal, the engine's) replaces it and graphic-angle together. Its contexts are made in
//! WebGL's compatibility mode (ANGLE's own WebGL validation and shader translator), with robust resource
//! initialization (every object starts zeroed), robust buffer access, no client arrays and no names made by binding:
//! what the front end checks is checked a second time below it. They never touch CGL: an OpenGL context of the
//! engine current on the page's thread stays so, untouched.
//!
//! The drawing buffer is a framebuffer of its own (the page's framebuffer 0): a texture for its colours, multisampled
//! when antialiased through EXT_multisampled_render_to_texture (the samples live in the tile memory of Apple's GPUs:
//! nothing more in memory), a renderbuffer for depth and stencil. It is presented by a copy (flipped, straight alpha)
//! into a surface the CPU reads (an IOSurface, macOS), or else read with ReadPixels; or, where the page is drawn by a
//! device that opens such a surface, into one that stays on the graphics card (`present_shared`).

#![allow(non_snake_case, clippy::too_many_arguments)]

use super::*;
use graphic_angle::{Context as GlContext, Display, Gl, GlSync, Options};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::{Mutex, Once};

type P = *mut c_void;
type Sync_ = GlSync;

/// Android's executable is app_process, outside the app. AOSP's libGLESv2_angle exports both
/// EGL_* and GL_* entry points. Only ask for a system copy the normal app linker lets us load.
/// The generic GLES driver does not provide ANGLE's WebGL validation.
#[cfg(target_os = "android")]
fn system_angle() -> Option<&'static std::path::Path> {
    let paths = if cfg!(target_pointer_width = "64") {
        ["/system/lib64/libGLESv2_angle.so", "/system/lib64/egl/libGLESv2_angle.so"]
    } else {
        ["/system/lib/libGLESv2_angle.so", "/system/lib/egl/libGLESv2_angle.so"]
    };
    paths.into_iter().map(std::path::Path::new).find(|path| path.is_file())
}

/// The process's ANGLE display, opened at the first WebGL context.
fn display() -> Option<&'static Display> {
    if std::env::var_os("LFJS_NO_WEBGL").is_some() {
        return None;
    }
    static TOLD: Once = Once::new();
    #[cfg(target_os = "android")]
    let library = Some(system_angle()?);
    #[cfg(not(target_os = "android"))]
    let library = None;
    match Display::shared(library) {
        Ok(d) => Some(d),
        Err(why) => {
            TOLD.call_once(|| eprintln!("lilyframe: WebGL is unavailable: {why}"));
            None
        }
    }
}

/// Tests only: the drawing buffer presented by ReadPixels, as on every system but macOS (no IOSurface there).
#[cfg(test)]
pub(crate) static PRESENT_BY_READING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn by_reading() -> bool {
    #[cfg(test)]
    return PRESENT_BY_READING.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(test))]
    false
}

/// What the drawing buffer is presented into: a surface the CPU reads (macOS), or nothing (ReadPixels instead).
#[cfg(any(target_os = "macos", windows))]
type Shared = graphic_angle::SharedSurface<'static>;
#[cfg(not(any(target_os = "macos", windows)))]
struct Shared;
#[cfg(not(any(target_os = "macos", windows)))]
impl Shared {
    fn texture(&self) -> u32 {
        0
    }
    fn size(&self) -> (i32, i32) {
        (0, 0)
    }
    fn read(&self, _out: &mut [u8]) -> bool {
        false
    }
}

/// The state below the page's that the executor itself changes (the drawing buffer's making, its presenting and
/// clearing), kept as the page last set it so that it is put back.
#[derive(Default)]
struct Shadow {
    active_unit: u32,
    tex2d: HashMap<u32, u32>,
    renderbuffer: u32,
    draw_fb: u32,
    read_fb: u32,
    pack_buffer: u32,
    scissor_test: bool,
    rasterizer_discard: bool,
    color_mask: [bool; 4],
    /// DEPTH_TEST and STENCIL_TEST: without either, nothing drawn reads or writes the depth and the stencil.
    tests: [bool; 2],
    depth_mask: bool,
    stencil_mask: [u32; 2],
    clear_color: [f32; 4],
    clear_depth: f32,
    clear_stencil: i32,
    /// The drawing buffer's draw buffer and read buffer, as the page set them (BACK or NONE).
    default_draw: u32,
    default_read: u32,
    pack: [i32; 4],
    /// UNPACK_ALIGNMENT, ROW_LENGTH, IMAGE_HEIGHT, SKIP_PIXELS, SKIP_ROWS, SKIP_IMAGES.
    unpack: [i32; 6],
}

pub struct AngleExec {
    ctx: GlContext<'static>,
    es3: bool,
    surface: Surface,
    samples: i32,
    fb: u32,
    /// Its drawing buffer has no memory until the next call (`rest`).
    asleep: bool,
    color: u32,
    depth_stencil: u32,
    /// The drawing buffer has its depth and stencil: made once the page reads or writes them (`deepen`), and let go of when
    /// it has not for `SHALLOW_AFTER` pictures. Always, off macOS.
    deep: bool,
    /// Pictures since the page last did.
    shallow_for: u32,
    present: Option<Shared>,
    /// The surfaces its pictures are handed over in, one after the other (`present_shared`).
    #[cfg(target_os = "macos")]
    turns: Vec<Shared>,
    #[cfg(target_os = "macos")]
    unsaid: bool,
    /// The serial number of the one given last: a canvas may be shown again by it long after.
    #[cfg(target_os = "macos")]
    last: u64,
    /// The frames given to the graphics card that it may not have drawn yet, the oldest first (`keep_up`).
    #[cfg(windows)]
    given: std::collections::VecDeque<GlSync>,
    #[cfg(target_os = "macos")]
    given: std::collections::VecDeque<graphic_angle::Drawn>,
    shadow: Shadow,
    syncs: HashMap<Name, Sync_>,
    next_sync: Name,
    /// The WebGL extensions given (their GL extensions requested).
    enabled: Vec<&'static str>,
}

/// Pictures without a use of its depth or stencil before the drawing buffer has none.
const SHALLOW_AFTER: u32 = 240;

/// WebGL's extensions and the GL extensions each needs (all must be requestable), per version.
const EXTENSIONS: &[(&str, u8, &[&str])] = &[
    ("ANGLE_instanced_arrays", 1, &["GL_ANGLE_instanced_arrays"]),
    ("EXT_blend_minmax", 1, &["GL_EXT_blend_minmax"]),
    ("EXT_color_buffer_float", 2, &["GL_EXT_color_buffer_float"]),
    ("EXT_color_buffer_half_float", 3, &["GL_EXT_color_buffer_half_float"]),
    ("EXT_float_blend", 3, &["GL_EXT_float_blend"]),
    ("EXT_frag_depth", 1, &["GL_EXT_frag_depth"]),
    ("EXT_shader_texture_lod", 1, &["GL_EXT_shader_texture_lod"]),
    ("EXT_sRGB", 1, &["GL_EXT_sRGB"]),
    ("EXT_texture_compression_bptc", 3, &["GL_EXT_texture_compression_bptc"]),
    ("EXT_texture_compression_rgtc", 3, &["GL_EXT_texture_compression_rgtc"]),
    ("EXT_texture_filter_anisotropic", 3, &["GL_EXT_texture_filter_anisotropic"]),
    // (answered by the front end: its compiles and links are done when they return)
    ("KHR_parallel_shader_compile", 3, &[]),
    ("OES_element_index_uint", 1, &["GL_OES_element_index_uint"]),
    ("OES_fbo_render_mipmap", 1, &["GL_OES_fbo_render_mipmap"]),
    ("OES_standard_derivatives", 1, &["GL_OES_standard_derivatives"]),
    ("OES_texture_float", 1, &["GL_OES_texture_float"]),
    ("OES_texture_float_linear", 3, &["GL_OES_texture_float_linear"]),
    ("OES_texture_half_float", 1, &["GL_OES_texture_half_float"]),
    ("OES_texture_half_float_linear", 1, &["GL_OES_texture_half_float_linear"]),
    ("OES_vertex_array_object", 1, &["GL_OES_vertex_array_object"]),
    ("WEBGL_color_buffer_float", 1, &["GL_EXT_color_buffer_half_float", "GL_CHROMIUM_color_buffer_float_rgba"]),
    ("WEBGL_compressed_texture_astc", 3, &["GL_KHR_texture_compression_astc_ldr"]),
    ("WEBGL_compressed_texture_etc", 3, &["GL_ANGLE_compressed_texture_etc"]),
    ("WEBGL_compressed_texture_s3tc", 3, &["GL_EXT_texture_compression_dxt1", "GL_ANGLE_texture_compression_dxt3", "GL_ANGLE_texture_compression_dxt5"]),
    ("WEBGL_compressed_texture_s3tc_srgb", 3, &["GL_EXT_texture_compression_s3tc_srgb"]),
    ("WEBGL_debug_renderer_info", 3, &[]),
    ("WEBGL_depth_texture", 1, &[]),
    ("WEBGL_draw_buffers", 1, &["GL_EXT_draw_buffers"]),
    ("WEBGL_lose_context", 3, &[]),
];

fn requestable(gl: &Gl) -> String {
    // SAFETY: a current context's string (GL_REQUESTABLE_EXTENSIONS_ANGLE), copied at once.
    unsafe {
        let p = (gl.GetString)(0x93A8);
        if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
    }
}

impl AngleExec {
    /// A context of this WebGL version (1 or 2) with its drawing buffer; None when the system has no ANGLE or the
    /// context or its buffer cannot be made.
    pub fn new(version: u8, s: &Surface) -> Option<AngleExec> {
        static MAKING: Mutex<()> = Mutex::new(());
        let d = display()?;
        let _one = MAKING.lock().unwrap_or_else(|e| e.into_inner());
        // ANGLE's strict mode (its own WebGL validation and shader translator), robust resource initialization and
        // robust access (out-of-bounds reads of shaders give zeros or in-bounds values).
        let ctx = GlContext::new(d, Options { major: if version == 2 { 3 } else { 2 }, strict: true, robust: true }).ok()?;
        let mut e = AngleExec {
            ctx,
            es3: version == 2,
            surface: Surface::default(),
            samples: 0,
            fb: 0,
            asleep: false,
            color: 0,
            depth_stencil: 0,
            deep: !cfg!(target_os = "macos"),
            shallow_for: 0,
            present: None,
            #[cfg(target_os = "macos")]
            turns: Vec::new(),
            #[cfg(target_os = "macos")]
            unsaid: false,
            #[cfg(target_os = "macos")]
            last: 0,
            #[cfg(any(target_os = "macos", windows))]
            given: Default::default(),
            shadow: Shadow { color_mask: [true; 4], depth_mask: true, stencil_mask: [!0, !0], clear_depth: 1.0, default_draw: 0x0405, default_read: 0x0405, pack: [4, 0, 0, 0], unpack: [4, 0, 0, 0, 0, 0], ..Default::default() },
            syncs: HashMap::new(),
            next_sync: 1,
            enabled: Vec::new(),
        };
        if !e.make_current() {
            return None;
        }
        let gl = e.gl();
        // SAFETY: the context is current.
        unsafe {
            if s.antialias && requestable(gl).contains("GL_EXT_multisampled_render_to_texture") {
                (gl.RequestExtensionANGLE)(c"GL_EXT_multisampled_render_to_texture".as_ptr());
                e.samples = 4;
            }
            let mut fb = 0;
            (gl.GenFramebuffers)(1, &mut fb);
            e.fb = fb;
            (gl.BindFramebuffer)(0x8D40, fb);
        }
        if !e.resize(s) {
            return None;
        }
        #[cfg(target_os = "android")]
        if !e.check_readback() {
            return None;
        }
        Some(e)
    }

    /// Prove the offscreen buffer can actually be drawn and read before exposing this context.
    /// Use the initial pack state and restore the transparent black clear color and contents.
    #[cfg(any(target_os = "android", test))]
    fn check_readback(&self) -> bool {
        let gl = self.gl();
        let mut pixel = [0u8; 4];
        // SAFETY: fresh current context, complete framebuffer, no pixel pack buffer, one RGBA8 pixel.
        unsafe {
            (gl.ClearColor)(1.0, 0.0, 1.0, 1.0);
            (gl.Clear)(0x4000);
            (gl.ReadPixels)(0, 0, 1, 1, 0x1908, 0x1401, pixel.as_mut_ptr().cast());
            (gl.ClearColor)(0.0, 0.0, 0.0, 0.0);
            (gl.Clear)(0x4000);
            (gl.GetError)() == 0 && pixel == [255, 0, 255, 255]
        }
    }

    fn gl(&self) -> &'static Gl {
        self.ctx.gl()
    }

    fn fb_name(&self, name: Name) -> u32 {
        if name == 0 { self.fb } else { name }
    }

    /// The drawing buffer's attachments made again at its size.
    fn make_buffers(&mut self) -> bool {
        let gl = self.gl();
        let s = self.surface;
        // SAFETY: the context is current; every binding changed here is put back from the shadow.
        unsafe {
            if self.color != 0 {
                (gl.DeleteTextures)(1, &self.color);
                self.color = 0;
            }
            if self.depth_stencil != 0 {
                (gl.DeleteRenderbuffers)(1, &self.depth_stencil);
                self.depth_stencil = 0;
            }
            let (w, h) = (s.width.max(1), s.height.max(1));
            let mut t = 0;
            (gl.GenTextures)(1, &mut t);
            self.color = t;
            (gl.BindTexture)(0x0DE1, t);
            let format = if s.alpha { 0x1908 } else { 0x1907 };
            if cfg!(windows) && self.es3 {
                // (RGBA8, else RGB8, in one level: ANGLE made all of them on Direct3D 11, a third more.)
                (gl.TexStorage2D)(0x0DE1, 1, if s.alpha { 0x8058 } else { 0x8051 }, w, h);
            } else {
                (gl.TexImage2D)(0x0DE1, 0, format as i32, w, h, 0, format, 0x1401, std::ptr::null());
            }
            for (p, v) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] {
                (gl.TexParameteri)(0x0DE1, p, v);
            }
            (gl.BindTexture)(0x0DE1, self.shadow.tex2d.get(&self.shadow.active_unit).copied().unwrap_or(0));
            (gl.BindFramebuffer)(0x8D40, self.fb);
            if self.samples > 0 {
                (gl.FramebufferTexture2DMultisampleEXT)(0x8D40, 0x8CE0, 0x0DE1, t, 0, self.samples);
            } else {
                (gl.FramebufferTexture2D)(0x8D40, 0x8CE0, 0x0DE1, t, 0);
            }
            self.attach_depth();
            let ok = (gl.CheckFramebufferStatus)(0x8D40) == 0x8CD5;
            (gl.BindFramebuffer)(0x8CA9, self.fb_name(self.shadow.draw_fb));
            (gl.BindFramebuffer)(0x8CA8, self.fb_name(self.shadow.read_fb));
            ok
        }
    }

    /// The drawing buffer's depth and stencil made and attached at its size, when the page has used them; else none. (The
    /// context is current and the drawing buffer bound; its renderbuffer's binding is put back.)
    ///
    /// # Safety
    /// As said.
    unsafe fn attach_depth(&mut self) {
        let (gl, s) = (self.gl(), self.surface);
        let (w, h) = (s.width.max(1), s.height.max(1));
        // SAFETY: the caller's.
        unsafe {
            let ds = match (s.depth, s.stencil) {
                (true, true) => 0x88F0,  // DEPTH24_STENCIL8
                (true, false) => 0x81A6, // DEPTH_COMPONENT24
                (false, true) => 0x8D48, // STENCIL_INDEX8
                _ => 0,
            };
            if ds != 0 && self.deep {
                let mut r = 0;
                (gl.GenRenderbuffers)(1, &mut r);
                self.depth_stencil = r;
                (gl.BindRenderbuffer)(0x8D41, r);
                if self.samples > 0 {
                    (gl.RenderbufferStorageMultisampleEXT)(0x8D41, self.samples, ds, w, h);
                } else {
                    (gl.RenderbufferStorage)(0x8D41, ds, w, h);
                }
                (gl.BindRenderbuffer)(0x8D41, self.shadow.renderbuffer);
                let at = match (s.depth, s.stencil) {
                    (true, true) => 0x821A,
                    (true, false) => 0x8D00,
                    _ => 0x8D20,
                };
                (gl.FramebufferRenderbuffer)(0x8D40, at, 0x8D41, r);
            } else {
                (gl.FramebufferRenderbuffer)(0x8D40, 0x821A, 0x8D41, 0);
            }
        }
    }

    /// The page is about to read or write the drawing buffer's depth or stencil: given to it now if it has none yet, clear.
    /// (A picture of 1920x1200 has 11 MB of them, and a page that draws a shader over its canvas, or sprites, uses neither,
    /// though WebGL gives a canvas a depth unless told otherwise.)
    fn deepen(&mut self) {
        self.shallow_for = 0;
        if self.deep {
            return;
        }
        self.deep = true;
        if self.asleep || !(self.surface.depth || self.surface.stencil) {
            return;
        }
        let (gl, sh) = (self.gl(), &self.shadow);
        let (depth_mask, stencil_mask, clear_depth, clear_stencil) = (sh.depth_mask, sh.stencil_mask, sh.clear_depth, sh.clear_stencil);
        let (scissor, discard, draw, read) = (sh.scissor_test, sh.rasterizer_discard, sh.draw_fb, sh.read_fb);
        // SAFETY: the context is current; every piece of state changed is put back from the shadow.
        unsafe {
            (gl.BindFramebuffer)(0x8D40, self.fb);
            self.attach_depth();
            if scissor {
                (gl.Disable)(0x0C11);
            }
            if discard {
                (gl.Disable)(0x8C89);
            }
            (gl.DepthMask)(1);
            (gl.StencilMaskSeparate)(0x0408, !0);
            (gl.ClearDepthf)(1.0);
            (gl.ClearStencil)(0);
            (gl.Clear)(0x0100 | 0x0400);
            (gl.ClearDepthf)(clear_depth);
            (gl.ClearStencil)(clear_stencil);
            (gl.StencilMaskSeparate)(0x0404, stencil_mask[0]);
            (gl.StencilMaskSeparate)(0x0405, stencil_mask[1]);
            (gl.DepthMask)(depth_mask as u8);
            if discard {
                (gl.Enable)(0x8C89);
            }
            if scissor {
                (gl.Enable)(0x0C11);
            }
            (gl.BindFramebuffer)(0x8CA9, self.fb_name(draw));
            (gl.BindFramebuffer)(0x8CA8, self.fb_name(read));
        }
    }

    /// The drawing buffer was just cleared after a picture: its depth and stencil go when the page has not used them for a
    /// while.
    fn shallow(&mut self) {
        if cfg!(not(target_os = "macos")) || !self.deep || self.depth_stencil == 0 {
            return;
        }
        if self.shadow.tests.contains(&true) {
            self.shallow_for = 0;
            return;
        }
        self.shallow_for += 1;
        if self.shallow_for < SHALLOW_AFTER {
            return;
        }
        self.deep = false;
        let (gl, sh) = (self.gl(), &self.shadow);
        // SAFETY: the context is current; the bindings changed are put back from the shadow. (Taken off the framebuffer
        // first: it would live as long as it.)
        unsafe {
            (gl.BindFramebuffer)(0x8D40, self.fb);
            for at in [0x8D00, 0x8D20] {
                (gl.FramebufferRenderbuffer)(0x8D40, at, 0x8D41, 0);
            }
            (gl.DeleteRenderbuffers)(1, &self.depth_stencil);
            (gl.BindFramebuffer)(0x8CA9, self.fb_name(sh.draw_fb));
            (gl.BindFramebuffer)(0x8CA8, self.fb_name(sh.read_fb));
        }
        self.depth_stencil = 0;
    }

    /// The drawing buffer's attachments deleted: some 40 MB for a window's, four samples a pixel with their depths.
    #[cfg(any(windows, target_os = "macos"))]
    fn drop_buffers(&mut self) {
        let gl = self.gl();
        // SAFETY: the context is current; the bindings changed are put back from the shadow. (Taken off the framebuffer
        // first: they would live as long as it.)
        unsafe {
            (gl.BindFramebuffer)(0x8D40, self.fb);
            (gl.FramebufferTexture2D)(0x8D40, 0x8CE0, 0x0DE1, 0, 0);
            for at in [0x8D00, 0x8D20] {
                (gl.FramebufferRenderbuffer)(0x8D40, at, 0x8D41, 0);
            }
            (gl.DeleteTextures)(1, &self.color);
            (gl.DeleteRenderbuffers)(1, &self.depth_stencil);
            (self.color, self.depth_stencil) = (0, 0);
            (gl.BindFramebuffer)(0x8CA9, self.fb_name(self.shadow.draw_fb));
            (gl.BindFramebuffer)(0x8CA8, self.fb_name(self.shadow.read_fb));
        }
        self.asleep = true;
    }

    /// Waits for the graphics card when it is two frames late. The driver keeps what each frame sent until it is drawn, in
    /// memory it never gives back: a scene that sends pictures took as much as it could get ahead.
    #[cfg(windows)]
    fn keep_up(&mut self) {
        const AHEAD: usize = 2;
        const NANOSECONDS: u64 = 100_000_000;
        if !self.es3 {
            return;
        }
        let gl = self.gl();
        // SAFETY: the context is current; each sync is its own, deleted once. SYNC_GPU_COMMANDS_COMPLETE; SYNC_FLUSH.
        unsafe {
            let sync = (gl.FenceSync)(0x9117, 0);
            if !sync.is_null() {
                self.given.push_back(sync);
            }
            while self.given.len() > AHEAD {
                let Some(oldest) = self.given.pop_front() else { break };
                (gl.ClientWaitSync)(oldest, 1, NANOSECONDS);
                (gl.DeleteSync)(oldest);
            }
        }
    }

    /// The same on macOS, where glFinish kept the scene with the graphics card: `drawn`, the frame just sent, is the third
    /// it may have to draw.
    #[cfg(target_os = "macos")]
    fn keep_up(&mut self, drawn: graphic_angle::Drawn) {
        const AHEAD: usize = 2;
        const MILLISECONDS: u64 = 100;
        self.given.push_back(drawn);
        while self.given.len() > AHEAD
            && let Some(oldest) = self.given.pop_front()
        {
            oldest.wait(MILLISECONDS);
        }
    }

    /// The surfaces presented into let go (the context is current: their textures are deleted).
    fn drop_present(&mut self) {
        self.present = None;
        #[cfg(target_os = "macos")]
        self.turns.clear();
    }

    /// A surface of the drawing buffer's size that nobody shows, made when all are shown: its place among `turns`. The
    /// graphics card draws the page some frames late (three, the engine's most): the one shown, the two before it and the
    /// next make four. None when more are held than that: the picture goes by copy.
    #[cfg(target_os = "macos")]
    fn turn(&mut self) -> Option<usize> {
        const MOST: usize = 6;
        let (w, h) = (self.surface.width, self.surface.height);
        if self.turns.first().is_some_and(|s| s.size() != (w, h)) {
            self.turns.clear();
        }
        if let Some(at) = self.turns.iter().position(|s| !s.in_use()) {
            return Some(at);
        }
        if self.turns.len() >= MOST {
            return None;
        }
        self.turns.push(graphic_angle::SharedSurface::new(&self.ctx, w, h).ok()?);
        Some(self.turns.len() - 1)
    }

    /// The surface presented into, at the drawing buffer's size; None where there is none.
    fn present_target(&mut self) -> Option<&Shared> {
        let (w, h) = (self.surface.width, self.surface.height);
        if self.present.as_ref().is_some_and(|p| p.size() != (w, h)) {
            self.drop_present();
        }
        #[cfg(any(target_os = "macos", windows))]
        if self.present.is_none() {
            self.present = graphic_angle::SharedSurface::new(&self.ctx, w, h).ok();
        }
        self.present.as_ref()
    }

    /// The drawing buffer read by ReadPixels (when no IOSurface could be made): flipped and unpremultiplied here.
    fn present_by_reading(&mut self, out: &mut [u8], unpremultiply: bool) -> bool {
        let gl = self.gl();
        let (w, h) = (self.surface.width as usize, self.surface.height as usize);
        if out.len() < w * h * 4 {
            return false;
        }
        // SAFETY: the context is current; `out` holds w * h * 4 bytes; the bindings and pack state put back.
        unsafe {
            (gl.BindFramebuffer)(0x8CA8, self.fb);
            if self.es3 {
                (gl.BindBuffer)(0x88EB, 0);
                (gl.PixelStorei)(0x0D02, 0);
                (gl.PixelStorei)(0x0D03, 0);
                (gl.PixelStorei)(0x0D04, 0);
            }
            (gl.PixelStorei)(0x0D05, 4);
            (gl.ReadPixels)(0, 0, w as i32, h as i32, 0x1908, 0x1401, out.as_mut_ptr().cast());
            (gl.BindFramebuffer)(0x8CA8, self.fb_name(self.shadow.read_fb));
            if self.es3 {
                (gl.BindBuffer)(0x88EB, self.shadow.pack_buffer);
                (gl.PixelStorei)(0x0D02, self.shadow.pack[1]);
                (gl.PixelStorei)(0x0D03, self.shadow.pack[2]);
                (gl.PixelStorei)(0x0D04, self.shadow.pack[3]);
            }
            (gl.PixelStorei)(0x0D05, self.shadow.pack[0]);
        }
        let row = w * 4;
        for y in 0..h / 2 {
            let (a, b) = out.split_at_mut((h - 1 - y) * row);
            a[y * row..y * row + row].swap_with_slice(&mut b[..row]);
        }
        if unpremultiply {
            for p in out[..w * h * 4].chunks_exact_mut(4) {
                let a = p[3] as u32;
                if a != 0 && a != 255 {
                    for c in &mut p[..3] {
                        *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
        }
        true
    }
}

impl Drop for AngleExec {
    fn drop(&mut self) {
        if self.make_current() {
            self.drop_present();
            let gl = self.gl();
            // SAFETY: the context is current: its syncs deleted (the rest goes with it, `ctx` dropped after this).
            unsafe {
                for (_, s) in self.syncs.drain() {
                    (gl.DeleteSync)(s);
                }
                #[cfg(windows)]
                for s in self.given.drain(..) {
                    (gl.DeleteSync)(s);
                }
                (gl.Finish)();
            }
        } else {
            // Its device gone: the surface's texture is not deleted in whatever context is current instead.
            std::mem::forget(self.present.take());
            #[cfg(target_os = "macos")]
            std::mem::forget(std::mem::take(&mut self.turns));
        }
    }
}

fn read_string(f: impl FnOnce(i32, *mut i32, *mut c_char), cap: i32) -> String {
    let mut buf = vec![0u8; cap.max(1) as usize];
    let mut n = 0;
    f(cap.max(1), &mut n, buf.as_mut_ptr().cast());
    buf.truncate(n.clamp(0, cap) as usize);
    String::from_utf8_lossy(&buf).into_owned()
}

fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// How many numbers a GL query gives and in which type: 0 ints, 1 floats, 2 booleans, 3 int64.
fn shape(pname: u32) -> (usize, u8) {
    match pname {
        0x0BA2 | 0x0C10 => (4, 0),                                  // VIEWPORT, SCISSOR_BOX
        0x0D3A | 0x846D | 0x846E => (2, if pname == 0x0D3A { 0 } else { 1 }), // MAX_VIEWPORT_DIMS, ALIASED_*_RANGE
        0x0B70 => (2, 1),                                           // DEPTH_RANGE
        0x0C22 | 0x8005 => (4, 1),                                  // COLOR_CLEAR_VALUE, BLEND_COLOR
        0x0C23 => (4, 2),                                           // COLOR_WRITEMASK
        0x0B21 | 0x0B73 | 0x8038 | 0x2A00 | 0x80AA | 0x84FD | 0x84FF => (1, 1), // LINE_WIDTH, DEPTH_CLEAR_VALUE, POLYGON_OFFSET_*, SAMPLE_COVERAGE_VALUE, MAX_TEXTURE_LOD_BIAS, MAX_TEXTURE_MAX_ANISOTROPY
        0x0B72 | 0x80AB | 0x8E23 | 0x8E24 => (1, 2),                // DEPTH_WRITEMASK, SAMPLE_COVERAGE_INVERT, TF paused/active
        0x8D6B | 0x9111 | 0x8A30 | 0x8A33 | 0x8A32 | 0x8A31 => (1, 3), // MAX_ELEMENT_INDEX, MAX_SERVER_WAIT_TIMEOUT, MAX_UNIFORM_BLOCK_SIZE, MAX_COMBINED_*_UNIFORM_COMPONENTS
        _ => (1, 0),
    }
}

impl Executor for AngleExec {
    fn make_current(&mut self) -> bool {
        if !self.ctx.make_current() {
            return false;
        }
        if std::mem::take(&mut self.asleep) {
            if !self.make_buffers() {
                return false;
            }
            self.clear_drawing_buffer();
        }
        true
    }

    /// (Metal gives back by itself what it sent the scene through. The surfaces that nobody shows go: three or four of a
    /// window's size for a scene that stands still.)
    #[cfg(target_os = "macos")]
    fn rest(&mut self, empty: bool, _last: bool) {
        if empty && !self.asleep {
            self.drop_buffers();
            self.deep = self.shadow.tests.contains(&true);
        }
        let last = self.last;
        self.turns.retain(|s| s.in_use() || s.name().1 == last);
        self.present = None;
    }

    #[cfg(windows)]
    fn rest(&mut self, empty: bool, last: bool) {
        if empty && !self.asleep {
            self.drop_buffers();
        }
        if last {
            // SAFETY: the context is current (the caller's).
            unsafe { (self.gl().Finish)() };
            self.ctx.display().give_back();
        }
    }

    fn get(&mut self, pname: u32, out: &mut Vec<f64>) {
        let gl = self.gl();
        let (n, ty) = shape(pname);
        out.clear();
        // (The drawing buffer's own, whether it has them yet or not. DEPTH_BITS, STENCIL_BITS.)
        if !self.deep && self.shadow.draw_fb == 0 && matches!(pname, 0x0D56 | 0x0D57) {
            out.push(match pname {
                0x0D56 if self.surface.depth => 24.0,
                0x0D57 if self.surface.stencil => 8.0,
                _ => 0.0,
            });
            return;
        }
        // SAFETY: the context is current; each query writes at most 16 values (COMPRESSED_TEXTURE_FORMATS: its count).
        unsafe {
            match ty {
                1 => {
                    let mut v = [0f32; 16];
                    (gl.GetFloatv)(pname, v.as_mut_ptr());
                    out.extend(v[..n].iter().map(|&x| x as f64));
                }
                2 => {
                    let mut v = [0u8; 16];
                    (gl.GetBooleanv)(pname, v.as_mut_ptr());
                    out.extend(v[..n].iter().map(|&x| (x != 0) as u8 as f64));
                }
                3 => {
                    let mut v = [0i64; 16];
                    (gl.GetInteger64v)(pname, v.as_mut_ptr());
                    out.push(v[0] as f64);
                }
                _ if pname == 0x86A3 => {
                    // COMPRESSED_TEXTURE_FORMATS
                    let mut count = 0;
                    (gl.GetIntegerv)(0x86A2, &mut count);
                    let mut v = vec![0i32; count.clamp(0, 4096) as usize];
                    if !v.is_empty() {
                        (gl.GetIntegerv)(pname, v.as_mut_ptr());
                    }
                    out.extend(v.iter().map(|&x| x as u32 as f64));
                }
                _ => {
                    let mut v = [0i32; 16];
                    (gl.GetIntegerv)(pname, v.as_mut_ptr());
                    out.extend(v[..n].iter().map(|&x| x as f64));
                }
            }
        }
    }

    fn string(&mut self, pname: u32) -> String {
        // SAFETY: the context is current; the string copied at once.
        unsafe {
            let p = (self.gl().GetString)(pname);
            if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        }
    }

    fn extensions(&self) -> Vec<&'static str> {
        let have = requestable(self.gl());
        let version = if self.es3 { 2 } else { 1 };
        EXTENSIONS
            .iter()
            .filter(|(_, v, needs)| v & version != 0 && needs.iter().all(|n| have.split(' ').any(|h| h == *n)))
            .map(|(name, _, _)| *name)
            .collect()
    }

    fn enable_extension(&mut self, name: &str) -> bool {
        if self.enabled.contains(&name) {
            return true;
        }
        let version = if self.es3 { 2 } else { 1 };
        let Some((n, _, needs)) = EXTENSIONS.iter().find(|(n, v, _)| *n == name && v & version != 0) else { return false };
        let have = requestable(self.gl());
        if !needs.iter().all(|x| have.split(' ').any(|h| h == *x)) {
            return false;
        }
        for x in needs.iter() {
            // SAFETY: the context is current; a requestable extension's name.
            unsafe { (self.gl().RequestExtensionANGLE)(cstr(x).as_ptr()) };
        }
        self.enabled.push(n);
        true
    }

    fn resize(&mut self, s: &Surface) -> bool {
        self.surface = *s;
        self.make_buffers()
    }

    fn default_framebuffer(&self) -> Name {
        self.fb
    }

    fn present(&mut self, out: &mut [u8], unpremultiply: bool) -> bool {
        let (w, h) = (self.surface.width as usize, self.surface.height as usize);
        if w == 0 || h == 0 || out.len() < w * h * 4 {
            return false;
        }
        // (Windows's surface is no memory of the CPU's: it is another device's to draw, `present_shared`.)
        let by_reading = by_reading() || cfg!(windows) || self.present_target().is_none();
        if by_reading {
            if !self.present_by_reading(out, unpremultiply) {
                return false;
            }
        }
        #[cfg(not(windows))]
        if !by_reading {
            let (gl, color) = (self.gl(), self.color);
            let Some(p) = self.present.as_ref() else { return false };
            // SAFETY: the context is current; both textures are its own.
            unsafe {
                (gl.CopySubTextureCHROMIUM)(color, 0, 0x0DE1, p.texture(), 0, 0, 0, 0, 0, w as i32, h as i32, 1, 0, unpremultiply as u8);
                (gl.Finish)();
            }
            if !p.read(out) {
                return false;
            }
        }
        if !self.surface.alpha {
            for p in out[..w * h * 4].chunks_exact_mut(4) {
                p[3] = 255;
            }
        }
        true
    }

    #[cfg(target_os = "macos")]
    fn present_shared(&mut self, unpremultiply: bool) -> Option<crate::shared::Texture> {
        let (w, h) = (self.surface.width, self.surface.height);
        if by_reading() || w < 1 || h < 1 {
            return None;
        }
        // (Nothing says when a picture is whole on this system: by copy, from the first one on.)
        if self.unsaid {
            return None;
        }
        let at = self.turn()?;
        let to = &self.turns[at];
        // SAFETY: the context is current; both textures are its own. (An opaque canvas's colours have no alpha: 1 is written.)
        unsafe { (self.gl().CopySubTextureCHROMIUM)(self.color, 0, 0x0DE1, to.texture(), 0, 0, 0, 0, 0, w, h, 1, 0, unpremultiply as u8) };
        let Some(drawn) = self.ctx.send() else {
            self.unsaid = true;
            self.turns.clear();
            return None;
        };
        let (number, serial) = to.name();
        self.last = serial;
        let texture = crate::shared::Texture { handle: number.into(), serial, ready: (drawn.event(), drawn.value()) };
        self.keep_up(drawn);
        Some(texture)
    }

    #[cfg(windows)]
    fn present_shared(&mut self, unpremultiply: bool) -> Option<crate::shared::Texture> {
        let (w, h) = (self.surface.width, self.surface.height);
        if by_reading() || w < 1 || h < 1 {
            return None;
        }
        let (gl, color) = (self.gl(), self.color);
        let to = self.present_target()?;
        // SAFETY: the context is current; both textures are its own. Flushed: the device that draws it next has it whole.
        unsafe {
            (gl.CopySubTextureCHROMIUM)(color, 0, 0x0DE1, to.texture(), 0, 0, 0, 0, 0, w, h, 1, 0, unpremultiply as u8);
            (gl.Flush)();
        }
        let handle = to.handle();
        self.keep_up();
        Some(crate::shared::Texture { handle, ..Default::default() })
    }

    fn clear_drawing_buffer(&mut self) {
        let gl = self.gl();
        let sh = &self.shadow;
        // SAFETY: the context is current; every piece of state changed is put back from the shadow.
        unsafe {
            (gl.BindFramebuffer)(0x8CA9, self.fb);
            if self.es3 && sh.default_draw != 0x0405 {
                (gl.DrawBuffers)(1, &0x8CE0);
            } else if !self.es3 && sh.default_draw != 0x0405 && self.enabled.contains(&"WEBGL_draw_buffers") {
                (gl.DrawBuffersEXT)(1, &0x8CE0);
            }
            if sh.scissor_test {
                (gl.Disable)(0x0C11);
            }
            if sh.rasterizer_discard {
                (gl.Disable)(0x8C89);
            }
            (gl.ColorMask)(1, 1, 1, 1);
            (gl.DepthMask)(1);
            (gl.StencilMaskSeparate)(0x0408, !0);
            (gl.ClearColor)(0.0, 0.0, 0.0, 0.0);
            (gl.ClearDepthf)(1.0);
            (gl.ClearStencil)(0);
            (gl.Clear)(0x4000 | 0x0100 | 0x0400);
            (gl.ClearColor)(sh.clear_color[0], sh.clear_color[1], sh.clear_color[2], sh.clear_color[3]);
            (gl.ClearDepthf)(sh.clear_depth);
            (gl.ClearStencil)(sh.clear_stencil);
            (gl.StencilMaskSeparate)(0x0404, sh.stencil_mask[0]);
            (gl.StencilMaskSeparate)(0x0405, sh.stencil_mask[1]);
            (gl.DepthMask)(sh.depth_mask as u8);
            let m = sh.color_mask;
            (gl.ColorMask)(m[0] as u8, m[1] as u8, m[2] as u8, m[3] as u8);
            if sh.rasterizer_discard {
                (gl.Enable)(0x8C89);
            }
            if sh.scissor_test {
                (gl.Enable)(0x0C11);
            }
            if sh.default_draw != 0x0405 {
                if self.es3 {
                    (gl.DrawBuffers)(1, &sh.default_draw);
                } else if self.enabled.contains(&"WEBGL_draw_buffers") {
                    (gl.DrawBuffersEXT)(1, &sh.default_draw);
                }
            }
            (gl.BindFramebuffer)(0x8CA9, self.fb_name(sh.draw_fb));
        }
        self.shallow();
    }

    fn create(&mut self, kind: Kind) -> Name {
        let gl = self.gl();
        let mut n = 0;
        // SAFETY: the context is current; one name written.
        unsafe {
            match kind {
                Kind::Buffer => (gl.GenBuffers)(1, &mut n),
                Kind::Texture => (gl.GenTextures)(1, &mut n),
                Kind::Renderbuffer => (gl.GenRenderbuffers)(1, &mut n),
                Kind::Framebuffer => (gl.GenFramebuffers)(1, &mut n),
                Kind::Program => n = (gl.CreateProgram)(),
                Kind::VertexShader => n = (gl.CreateShader)(0x8B31),
                Kind::FragmentShader => n = (gl.CreateShader)(0x8B30),
                Kind::VertexArray => {
                    if self.es3 { (gl.GenVertexArrays)(1, &mut n) } else { (gl.GenVertexArraysOES)(1, &mut n) }
                }
                Kind::Sampler => (gl.GenSamplers)(1, &mut n),
                Kind::Query => (gl.GenQueries)(1, &mut n),
                Kind::TransformFeedback => (gl.GenTransformFeedbacks)(1, &mut n),
                Kind::Sync => n = self.fence(),
            }
        }
        n
    }

    fn delete(&mut self, kind: Kind, name: Name) {
        let gl = self.gl();
        // SAFETY: the context is current; a name of its own.
        unsafe {
            match kind {
                Kind::Buffer => {
                    (gl.DeleteBuffers)(1, &name);
                    if self.shadow.pack_buffer == name {
                        self.shadow.pack_buffer = 0;
                    }
                }
                Kind::Texture => {
                    (gl.DeleteTextures)(1, &name);
                    self.shadow.tex2d.retain(|_, t| *t != name);
                }
                Kind::Renderbuffer => {
                    (gl.DeleteRenderbuffers)(1, &name);
                    if self.shadow.renderbuffer == name {
                        self.shadow.renderbuffer = 0;
                    }
                }
                Kind::Framebuffer => {
                    (gl.DeleteFramebuffers)(1, &name);
                    if self.shadow.draw_fb == name {
                        self.shadow.draw_fb = 0;
                        (gl.BindFramebuffer)(0x8CA9, self.fb);
                    }
                    if self.shadow.read_fb == name {
                        self.shadow.read_fb = 0;
                        (gl.BindFramebuffer)(0x8CA8, self.fb);
                    }
                }
                Kind::Program => (gl.DeleteProgram)(name),
                Kind::VertexShader | Kind::FragmentShader => (gl.DeleteShader)(name),
                Kind::VertexArray => {
                    if self.es3 { (gl.DeleteVertexArrays)(1, &name) } else { (gl.DeleteVertexArraysOES)(1, &name) }
                }
                Kind::Sampler => (gl.DeleteSamplers)(1, &name),
                Kind::Query => (gl.DeleteQueries)(1, &name),
                Kind::TransformFeedback => (gl.DeleteTransformFeedbacks)(1, &name),
                Kind::Sync => {
                    if let Some(s) = self.syncs.remove(&name) {
                        (gl.DeleteSync)(s);
                    }
                }
            }
        }
    }

    fn state(&mut self, s: State) {
        if let State::Enable(cap @ (0x0B71 | 0x0B90), on) = s {
            self.shadow.tests[(cap == 0x0B90) as usize] = on;
            if on {
                self.deepen();
            }
        }
        let gl = self.gl();
        let sh = &mut self.shadow;
        // SAFETY: the context is current; values the front end checked.
        unsafe {
            match s {
                State::Enable(cap, on) => {
                    if cap == 0x0C11 {
                        sh.scissor_test = on;
                    } else if cap == 0x8C89 {
                        sh.rasterizer_discard = on;
                    }
                    if on { (gl.Enable)(cap) } else { (gl.Disable)(cap) }
                }
                State::BlendColor(c) => (gl.BlendColor)(c[0], c[1], c[2], c[3]),
                State::BlendEquation(a, b) => (gl.BlendEquationSeparate)(a, b),
                State::BlendFunc(a, b, c, d) => (gl.BlendFuncSeparate)(a, b, c, d),
                State::ColorMask(m) => {
                    sh.color_mask = m;
                    (gl.ColorMask)(m[0] as u8, m[1] as u8, m[2] as u8, m[3] as u8)
                }
                State::CullFace(m) => (gl.CullFace)(m),
                State::DepthFunc(f) => (gl.DepthFunc)(f),
                State::DepthMask(m) => {
                    sh.depth_mask = m;
                    (gl.DepthMask)(m as u8)
                }
                State::DepthRange(a, b) => (gl.DepthRangef)(a, b),
                State::FrontFace(m) => (gl.FrontFace)(m),
                State::LineWidth(w) => (gl.LineWidth)(w),
                State::PolygonOffset(a, b) => (gl.PolygonOffset)(a, b),
                State::SampleCoverage(v, i) => (gl.SampleCoverage)(v, i as u8),
                State::Scissor(r) => (gl.Scissor)(r[0], r[1], r[2], r[3]),
                State::Viewport(r) => (gl.Viewport)(r[0], r[1], r[2], r[3]),
                State::StencilFunc(face, f, r, m) => (gl.StencilFuncSeparate)(face, f, r, m),
                State::StencilMask(face, m) => {
                    if face != 0x0405 {
                        sh.stencil_mask[0] = m;
                    }
                    if face != 0x0404 {
                        sh.stencil_mask[1] = m;
                    }
                    (gl.StencilMaskSeparate)(face, m)
                }
                State::StencilOp(face, a, b, c) => (gl.StencilOpSeparate)(face, a, b, c),
                State::Hint(t, m) => (gl.Hint)(t, m),
                State::ClearColor(c) => {
                    sh.clear_color = c;
                    (gl.ClearColor)(c[0], c[1], c[2], c[3])
                }
                State::ClearDepth(d) => {
                    sh.clear_depth = d;
                    (gl.ClearDepthf)(d)
                }
                State::ClearStencil(v) => {
                    sh.clear_stencil = v;
                    (gl.ClearStencil)(v)
                }
            }
        }
    }

    fn bind(&mut self, b: Bind) {
        let gl = self.gl();
        // SAFETY: the context is current; names of its own (0 for the drawing buffer's framebuffer).
        unsafe {
            match b {
                Bind::Buffer(t, n) => {
                    if t == 0x88EB {
                        self.shadow.pack_buffer = n;
                    }
                    (gl.BindBuffer)(t, n)
                }
                Bind::BufferRange(t, i, n, off, size) => {
                    if size < 0 { (gl.BindBufferBase)(t, i, n) } else { (gl.BindBufferRange)(t, i, n, off as isize, size as isize) }
                }
                Bind::Texture(unit, t, n) => {
                    if unit != self.shadow.active_unit {
                        self.shadow.active_unit = unit;
                        (gl.ActiveTexture)(0x84C0 + unit);
                    }
                    if t == 0x0DE1 {
                        self.shadow.tex2d.insert(unit, n);
                    }
                    (gl.BindTexture)(t, n)
                }
                Bind::Sampler(unit, n) => (gl.BindSampler)(unit, n),
                Bind::Renderbuffer(n) => {
                    self.shadow.renderbuffer = n;
                    (gl.BindRenderbuffer)(0x8D41, n)
                }
                Bind::Framebuffer(t, n) => {
                    if t != 0x8CA8 {
                        self.shadow.draw_fb = n;
                    }
                    if t != 0x8CA9 {
                        self.shadow.read_fb = n;
                    }
                    (gl.BindFramebuffer)(t, self.fb_name(n))
                }
                Bind::VertexArray(n) => {
                    if self.es3 { (gl.BindVertexArray)(n) } else { (gl.BindVertexArrayOES)(n) }
                }
                Bind::Program(n) => (gl.UseProgram)(n),
                Bind::TransformFeedback(n) => (gl.BindTransformFeedback)(0x8E22, n),
            }
        }
    }

    fn pixel_store(&mut self, pname: u32, value: i32) {
        match pname {
            0x0D05 => self.shadow.pack[0] = value,
            0x0D02 => self.shadow.pack[1] = value,
            0x0D03 => self.shadow.pack[2] = value,
            0x0D04 => self.shadow.pack[3] = value,
            0x0CF5 => self.shadow.unpack[0] = value,
            0x0CF2 => self.shadow.unpack[1] = value,
            0x806E => self.shadow.unpack[2] = value,
            0x0CF4 => self.shadow.unpack[3] = value,
            0x0CF3 => self.shadow.unpack[4] = value,
            0x806D => self.shadow.unpack[5] = value,
            _ => {}
        }
        // SAFETY: the context is current; a pname and value the front end checked.
        unsafe { (self.gl().PixelStorei)(pname, value) };
    }

    fn buffer_data(&mut self, target: u32, size: usize, data: Option<&[u8]>, usage: u32) {
        let p = data.map_or(std::ptr::null(), |d| d.as_ptr().cast());
        let size = data.map_or(size, |d| d.len().min(size));
        // SAFETY: the context is current; `data` holds `size` bytes, copied by the call.
        unsafe { (self.gl().BufferData)(target, size as isize, p, usage) };
    }

    fn buffer_sub_data(&mut self, target: u32, offset: usize, data: &[u8]) {
        // SAFETY: as buffer_data.
        unsafe { (self.gl().BufferSubData)(target, offset as isize, data.len() as isize, data.as_ptr().cast()) };
    }

    fn copy_buffer(&mut self, read: u32, write: u32, read_offset: i64, write_offset: i64, size: i64) {
        // SAFETY: the context is current; ranges the front end checked.
        unsafe { (self.gl().CopyBufferSubData)(read, write, read_offset as isize, write_offset as isize, size as isize) };
    }

    fn get_buffer(&mut self, target: u32, offset: i64, out: &mut [u8]) -> bool {
        if out.is_empty() {
            return true;
        }
        let gl = self.gl();
        // SAFETY: the context is current; the range mapped for reading is within the buffer (front end), copied
        // into `out` (its length) and unmapped.
        unsafe {
            let p = (gl.MapBufferRange)(target, offset as isize, out.len() as isize, 0x0001);
            if p.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(p as *const u8, out.as_mut_ptr(), out.len());
            (gl.UnmapBuffer)(target);
        }
        true
    }

    fn tex_image(&mut self, t: &TexImage) {
        let gl = self.gl();
        let p = match t.pixels {
            Pixels::None => std::ptr::null(),
            Pixels::Bytes(b) => b.as_ptr().cast(),
            Pixels::Offset(o) => o as usize as *const c_void,
        };
        let is3d = t.target == 0x806F || t.target == 0x8C1A;
        // SAFETY: the context is current; client bytes hold what the arguments describe at UNPACK_ALIGNMENT `align`
        // (front end), the other unpack state the page's (zero for client bytes: set below).
        unsafe {
            let client = matches!(t.pixels, Pixels::Bytes(_));
            if client {
                (gl.PixelStorei)(0x0CF5, t.align);
                if self.es3 {
                    (gl.PixelStorei)(0x0CF2, 0);
                    (gl.PixelStorei)(0x806E, 0);
                    (gl.PixelStorei)(0x0CF4, 0);
                    (gl.PixelStorei)(0x0CF3, 0);
                    (gl.PixelStorei)(0x806D, 0);
                }
            }
            let [x, y, z] = t.offset;
            let [w, h, d] = t.size;
            let n = match t.pixels {
                Pixels::Bytes(b) => b.len() as i32,
                _ => 0,
            };
            match (t.op, is3d) {
                (TexOp::Image, false) => (gl.TexImage2D)(t.target, t.level, t.internal as i32, w, h, 0, t.format, t.ty, p),
                (TexOp::Image, true) => (gl.TexImage3D)(t.target, t.level, t.internal as i32, w, h, d, 0, t.format, t.ty, p),
                (TexOp::SubImage, false) => (gl.TexSubImage2D)(t.target, t.level, x, y, w, h, t.format, t.ty, p),
                (TexOp::SubImage, true) => (gl.TexSubImage3D)(t.target, t.level, x, y, z, w, h, d, t.format, t.ty, p),
                (TexOp::Compressed, false) => (gl.CompressedTexImage2D)(t.target, t.level, t.internal, w, h, 0, n, p),
                (TexOp::Compressed, true) => (gl.CompressedTexImage3D)(t.target, t.level, t.internal, w, h, d, 0, n, p),
                (TexOp::CompressedSub, false) => (gl.CompressedTexSubImage2D)(t.target, t.level, x, y, w, h, t.format, n, p),
                (TexOp::CompressedSub, true) => (gl.CompressedTexSubImage3D)(t.target, t.level, x, y, z, w, h, d, t.format, n, p),
                (TexOp::Storage, false) => (gl.TexStorage2D)(t.target, t.level, t.internal, w, h),
                (TexOp::Storage, true) => (gl.TexStorage3D)(t.target, t.level, t.internal, w, h, d),
            }
            if client {
                // The page's unpack state back (what PIXEL_UNPACK_BUFFER uploads read with).
                let u = self.shadow.unpack;
                (gl.PixelStorei)(0x0CF5, u[0]);
                if self.es3 {
                    for (p, v) in [(0x0CF2, u[1]), (0x806E, u[2]), (0x0CF4, u[3]), (0x0CF3, u[4]), (0x806D, u[5])] {
                        (gl.PixelStorei)(p, v);
                    }
                }
            }
        }
    }

    fn copy_tex(&mut self, target: u32, level: i32, internal: u32, offset: [i32; 3], rect: [i32; 4]) {
        let gl = self.gl();
        let [x, y, w, h] = rect;
        // SAFETY: the context is current; arguments the front end checked.
        unsafe {
            if internal != 0 {
                (gl.CopyTexImage2D)(target, level, internal, x, y, w, h, 0);
            } else if target == 0x806F || target == 0x8C1A {
                (gl.CopyTexSubImage3D)(target, level, offset[0], offset[1], offset[2], x, y, w, h);
            } else {
                (gl.CopyTexSubImage2D)(target, level, offset[0], offset[1], x, y, w, h);
            }
        }
    }

    fn tex_param(&mut self, target: u32, pname: u32, value: f64) {
        let gl = self.gl();
        // SAFETY: the context is current.
        unsafe {
            if matches!(pname, 0x813A | 0x813B | 0x84FE) {
                (gl.TexParameterf)(target, pname, value as f32)
            } else {
                (gl.TexParameteri)(target, pname, value as i32)
            }
        }
    }

    fn sampler_param(&mut self, sampler: Name, pname: u32, value: f64) {
        let gl = self.gl();
        // SAFETY: the context is current.
        unsafe {
            if matches!(pname, 0x813A | 0x813B | 0x84FE) {
                (gl.SamplerParameterf)(sampler, pname, value as f32)
            } else {
                (gl.SamplerParameteri)(sampler, pname, value as i32)
            }
        }
    }

    fn generate_mipmap(&mut self, target: u32) {
        // SAFETY: the context is current.
        unsafe { (self.gl().GenerateMipmap)(target) };
    }

    fn renderbuffer_storage(&mut self, samples: i32, internal: u32, w: i32, h: i32) {
        let gl = self.gl();
        // SAFETY: the context is current.
        unsafe {
            if samples > 0 && self.es3 {
                (gl.RenderbufferStorageMultisample)(0x8D41, samples, internal, w, h)
            } else {
                (gl.RenderbufferStorage)(0x8D41, internal, w, h)
            }
        }
    }

    fn attach(&mut self, target: u32, attachment: u32, a: Attach) {
        let gl = self.gl();
        // SAFETY: the context is current; names of its own.
        unsafe {
            match a {
                Attach::None => (gl.FramebufferRenderbuffer)(target, attachment, 0x8D41, 0),
                Attach::Renderbuffer(n) => (gl.FramebufferRenderbuffer)(target, attachment, 0x8D41, n),
                Attach::Texture { target: t, name, level } => (gl.FramebufferTexture2D)(target, attachment, t, name, level),
                Attach::Layer { name, level, layer } => (gl.FramebufferTextureLayer)(target, attachment, name, level, layer),
            }
        }
    }

    fn draw_buffers(&mut self, bufs: &[u32]) {
        let gl = self.gl();
        let default = self.shadow.draw_fb == 0;
        let mapped: Vec<u32> = bufs.iter().map(|&b| if default && b == 0x0405 { 0x8CE0 } else { b }).collect();
        if default {
            self.shadow.default_draw = bufs.first().copied().unwrap_or(0x0405);
        }
        // SAFETY: the context is current; the list's own length.
        unsafe {
            if self.es3 { (gl.DrawBuffers)(mapped.len() as i32, mapped.as_ptr()) } else { (gl.DrawBuffersEXT)(mapped.len() as i32, mapped.as_ptr()) }
        }
    }

    fn read_buffer(&mut self, src: u32) {
        let default = self.shadow.read_fb == 0;
        if default {
            self.shadow.default_read = src;
        }
        // SAFETY: the context is current.
        unsafe { (self.gl().ReadBuffer)(if default && src == 0x0405 { 0x8CE0 } else { src }) };
    }

    fn blit(&mut self, s: [i32; 4], d: [i32; 4], mask: u32, filter: u32) {
        if mask & (0x0100 | 0x0400) != 0 && (self.shadow.read_fb == 0 || self.shadow.draw_fb == 0) {
            self.deepen();
        }
        // SAFETY: the context is current.
        unsafe { (self.gl().BlitFramebuffer)(s[0], s[1], s[2], s[3], d[0], d[1], d[2], d[3], mask, filter) };
    }

    fn invalidate(&mut self, target: u32, attachments: &[u32], rect: Option<[i32; 4]>) {
        let default = (if target == 0x8CA8 { self.shadow.read_fb } else { self.shadow.draw_fb }) == 0;
        let list: Vec<u32> = attachments
            .iter()
            .map(|&a| match (default, a) {
                (true, 0x1800) => 0x8CE0,
                (true, 0x1801) => 0x8D00,
                (true, 0x1802) => 0x8D20,
                _ => a,
            })
            .collect();
        let gl = self.gl();
        // SAFETY: the context is current; the list's own length.
        unsafe {
            match rect {
                Some(r) => (gl.InvalidateSubFramebuffer)(target, list.len() as i32, list.as_ptr(), r[0], r[1], r[2], r[3]),
                None => (gl.InvalidateFramebuffer)(target, list.len() as i32, list.as_ptr()),
            }
        }
    }

    fn framebuffer_status(&mut self, target: u32) -> u32 {
        // SAFETY: the context is current.
        unsafe { (self.gl().CheckFramebufferStatus)(target) }
    }

    fn attrib_pointer(&mut self, index: u32, a: AttribPointer) {
        let gl = self.gl();
        // SAFETY: the context is current; an offset into the bound ARRAY_BUFFER (no client arrays).
        unsafe {
            if a.integer {
                (gl.VertexAttribIPointer)(index, a.size, a.ty, a.stride, a.offset as usize as *const c_void)
            } else {
                (gl.VertexAttribPointer)(index, a.size, a.ty, a.normalized as u8, a.stride, a.offset as usize as *const c_void)
            }
        }
    }

    fn attrib_array(&mut self, index: u32, enabled: bool) {
        let gl = self.gl();
        // SAFETY: the context is current.
        unsafe {
            if enabled { (gl.EnableVertexAttribArray)(index) } else { (gl.DisableVertexAttribArray)(index) }
        }
    }

    fn attrib_divisor(&mut self, index: u32, divisor: u32) {
        let gl = self.gl();
        // SAFETY: the context is current.
        unsafe {
            if self.es3 { (gl.VertexAttribDivisor)(index, divisor) } else { (gl.VertexAttribDivisorANGLE)(index, divisor) }
        }
    }

    fn attrib_value(&mut self, index: u32, v: Value4) {
        let gl = self.gl();
        // SAFETY: the context is current; four values.
        unsafe {
            match v {
                Value4::F(f) => (gl.VertexAttrib4fv)(index, f.as_ptr()),
                Value4::I(i) => (gl.VertexAttribI4iv)(index, i.as_ptr()),
                Value4::U(u) => (gl.VertexAttribI4uiv)(index, u.as_ptr()),
            }
        }
    }

    fn compile(&mut self, shader: Name, source: &str) -> (bool, String) {
        let gl = self.gl();
        // SAFETY: the context is current; the source given with its length.
        unsafe {
            let p = source.as_ptr() as *const c_char;
            let n = source.len() as i32;
            (gl.ShaderSource)(shader, 1, &p, &n);
            (gl.CompileShader)(shader);
            let mut ok = 0;
            (gl.GetShaderiv)(shader, 0x8B81, &mut ok);
            let mut len = 0;
            (gl.GetShaderiv)(shader, 0x8B84, &mut len);
            let log = read_string(|cap, n, buf| (gl.GetShaderInfoLog)(shader, cap, n, buf), len.clamp(1, 1 << 16));
            (ok != 0, log)
        }
    }

    fn link(&mut self, program: Name, shaders: &[Name], attribs: &[(u32, String)], varyings: &[String], mode: u32) -> Result<Reflection, String> {
        let gl = self.gl();
        // SAFETY: the context is current; names of its own; strings given NUL-terminated; every list read within the
        // counts the program reports (bounded).
        unsafe {
            let mut attached = [0u32; 8];
            let mut count = 0;
            // (GetAttachedShaders is not in the table: the program's shaders are detached by name below.)
            for &s in shaders {
                (gl.AttachShader)(program, s);
                attached[count] = s;
                count += 1;
            }
            for (i, name) in attribs {
                (gl.BindAttribLocation)(program, *i, cstr(name).as_ptr());
            }
            if self.es3 {
                let names: Vec<CString> = varyings.iter().map(|v| cstr(v)).collect();
                let ptrs: Vec<*const c_char> = names.iter().map(|c| c.as_ptr()).collect();
                // (A program never given varyings has mode 0: still set an empty list, with a mode GL takes.)
                let mode = if mode == 0x8C8D { mode } else { 0x8C8C };
                (gl.TransformFeedbackVaryings)(program, ptrs.len() as i32, ptrs.as_ptr(), mode);
            }
            (gl.LinkProgram)(program);
            for &s in &attached[..count] {
                (gl.DetachShader)(program, s);
            }
            let mut ok = 0;
            (gl.GetProgramiv)(program, 0x8B82, &mut ok);
            if ok == 0 {
                let mut len = 0;
                (gl.GetProgramiv)(program, 0x8B84, &mut len);
                return Err(read_string(|cap, n, buf| (gl.GetProgramInfoLog)(program, cap, n, buf), len.clamp(1, 1 << 16)));
            }
            let mut r = Reflection::default();
            let get = |p: u32| {
                let mut v = 0;
                (gl.GetProgramiv)(program, p, &mut v);
                v.clamp(0, 4096)
            };
            let (n, cap) = (get(0x8B89), get(0x8B8A).clamp(1, 1024));
            for i in 0..n as u32 {
                let (mut size, mut ty) = (0, 0);
                let name = read_string(|c, len, buf| (gl.GetActiveAttrib)(program, i, c, len, &mut size, &mut ty, buf), cap);
                let location = (gl.GetAttribLocation)(program, cstr(&name).as_ptr());
                r.attribs.push(Active { name, ty, size, location });
            }
            let (n, cap) = (get(0x8B86), get(0x8B87).clamp(1, 1024));
            for i in 0..n as u32 {
                let (mut size, mut ty) = (0, 0);
                let name = read_string(|c, len, buf| (gl.GetActiveUniform)(program, i, c, len, &mut size, &mut ty, buf), cap);
                r.uniforms.push(ActiveUniform { name, ty, size, block: -1, offset: -1, array_stride: -1, matrix_stride: -1, row_major: false });
            }
            if self.es3 && !r.uniforms.is_empty() {
                let idx: Vec<u32> = (0..r.uniforms.len() as u32).collect();
                let mut vals = vec![0i32; idx.len()];
                for (p, which) in [(0x8A3A, 0), (0x8A3B, 1), (0x8A3C, 2), (0x8A3D, 3), (0x8A3E, 4)] {
                    (gl.GetActiveUniformsiv)(program, idx.len() as i32, idx.as_ptr(), p, vals.as_mut_ptr());
                    for (u, v) in r.uniforms.iter_mut().zip(&vals) {
                        match which {
                            0 => u.block = *v,
                            1 => u.offset = *v,
                            2 => u.array_stride = *v,
                            3 => u.matrix_stride = *v,
                            _ => u.row_major = *v != 0,
                        }
                    }
                }
            }
            if self.es3 {
                let (n, cap) = (get(0x8A36), get(0x8A35).clamp(1, 1024));
                for i in 0..n as u32 {
                    let name = read_string(|c, len, buf| (gl.GetActiveUniformBlockName)(program, i, c, len, buf), cap);
                    let bget = |p: u32| {
                        let mut v = 0;
                        (gl.GetActiveUniformBlockiv)(program, i, p, &mut v);
                        v
                    };
                    let count = bget(0x8A42).clamp(0, 4096);
                    let mut list = vec![0i32; count as usize];
                    if count > 0 {
                        (gl.GetActiveUniformBlockiv)(program, i, 0x8A43, list.as_mut_ptr());
                    }
                    r.blocks.push(Block {
                        name,
                        size: bget(0x8A40),
                        uniforms: list.into_iter().map(|v| v as u32).collect(),
                        vertex: bget(0x8A44) != 0,
                        fragment: bget(0x8A46) != 0,
                    });
                }
                let (n, cap) = (get(0x8C83), get(0x8C76).clamp(1, 1024));
                for i in 0..n as u32 {
                    let (mut size, mut ty) = (0, 0);
                    let name = read_string(|c, len, buf| (gl.GetTransformFeedbackVarying)(program, i, c, len, &mut size, &mut ty, buf), cap);
                    r.varyings.push(Active { name, ty, size, location: -1 });
                }
            }
            Ok(r)
        }
    }

    fn uniform_location(&mut self, program: Name, name: &str) -> i32 {
        // SAFETY: the context is current; a NUL-terminated name.
        unsafe { (self.gl().GetUniformLocation)(program, cstr(name).as_ptr()) }
    }

    fn frag_data_location(&mut self, program: Name, name: &str) -> i32 {
        // SAFETY: as uniform_location.
        unsafe { (self.gl().GetFragDataLocation)(program, cstr(name).as_ptr()) }
    }

    fn uniform(&mut self, l: i32, ty: u32, count: i32, transpose: bool, data: &[u8]) {
        let gl = self.gl();
        let (f, i, u) = (data.as_ptr() as *const f32, data.as_ptr() as *const i32, data.as_ptr() as *const u32);
        let t = transpose as u8;
        // SAFETY: the context is current; `data` holds `count` elements of the type (front end), 4-byte aligned
        // (copied so when the page's view was not).
        unsafe {
            match ty {
                0x1406 => (gl.Uniform1fv)(l, count, f),
                0x8B50 => (gl.Uniform2fv)(l, count, f),
                0x8B51 => (gl.Uniform3fv)(l, count, f),
                0x8B52 => (gl.Uniform4fv)(l, count, f),
                0x1404 => (gl.Uniform1iv)(l, count, i),
                0x8B53 => (gl.Uniform2iv)(l, count, i),
                0x8B54 => (gl.Uniform3iv)(l, count, i),
                0x8B55 => (gl.Uniform4iv)(l, count, i),
                0x1405 => (gl.Uniform1uiv)(l, count, u),
                0x8DC6 => (gl.Uniform2uiv)(l, count, u),
                0x8DC7 => (gl.Uniform3uiv)(l, count, u),
                0x8DC8 => (gl.Uniform4uiv)(l, count, u),
                0x8B5A => (gl.UniformMatrix2fv)(l, count, t, f),
                0x8B5B => (gl.UniformMatrix3fv)(l, count, t, f),
                0x8B5C => (gl.UniformMatrix4fv)(l, count, t, f),
                0x8B65 => (gl.UniformMatrix2x3fv)(l, count, t, f),
                0x8B66 => (gl.UniformMatrix2x4fv)(l, count, t, f),
                0x8B67 => (gl.UniformMatrix3x2fv)(l, count, t, f),
                0x8B68 => (gl.UniformMatrix3x4fv)(l, count, t, f),
                0x8B69 => (gl.UniformMatrix4x2fv)(l, count, t, f),
                0x8B6A => (gl.UniformMatrix4x3fv)(l, count, t, f),
                _ => {}
            }
        }
    }

    fn get_uniform(&mut self, program: Name, location: i32, ty: u32, out: &mut Vec<f64>) {
        let gl = self.gl();
        let n = crate::front::uniform_components(ty) as usize;
        out.clear();
        // SAFETY: the context is current; a uniform of `n` (at most 16) components.
        unsafe {
            match crate::front::uniform_base(ty) {
                0x1406 => {
                    let mut v = [0f32; 16];
                    (gl.GetUniformfv)(program, location, v.as_mut_ptr());
                    out.extend(v[..n].iter().map(|&x| x as f64));
                }
                0x1405 => {
                    let mut v = [0u32; 16];
                    (gl.GetUniformuiv)(program, location, v.as_mut_ptr());
                    out.extend(v[..n].iter().map(|&x| x as f64));
                }
                _ => {
                    let mut v = [0i32; 16];
                    (gl.GetUniformiv)(program, location, v.as_mut_ptr());
                    out.extend(v[..n].iter().map(|&x| x as f64));
                }
            }
        }
    }

    fn uniform_block_binding(&mut self, program: Name, index: u32, binding: u32) {
        // SAFETY: the context is current.
        unsafe { (self.gl().UniformBlockBinding)(program, index, binding) };
    }

    fn shader_precision(&mut self, shader: u32, precision: u32) -> [i32; 3] {
        let (mut range, mut p) = ([0i32; 2], 0);
        // SAFETY: the context is current; two values and one.
        unsafe { (self.gl().GetShaderPrecisionFormat)(shader, precision, range.as_mut_ptr(), &mut p) };
        [range[0], range[1], p]
    }

    fn clear(&mut self, mask: u32) {
        // (To what it is given with, a depth it does not have yet needs nothing.)
        let sh = &self.shadow;
        if sh.draw_fb == 0 && (mask & 0x0100 != 0 && sh.clear_depth != 1.0 || mask & 0x0400 != 0 && sh.clear_stencil != 0) {
            self.deepen();
        }
        // SAFETY: the context is current.
        unsafe { (self.gl().Clear)(mask) };
    }

    fn clear_buffer(&mut self, buffer: u32, draw_buffer: i32, v: Value4, stencil: i32) {
        // (All but a colour.)
        if buffer != 0x1800 && self.shadow.draw_fb == 0 {
            self.deepen();
        }
        let gl = self.gl();
        // SAFETY: the context is current; four values.
        unsafe {
            match (buffer, v) {
                (0x84F9, Value4::F(f)) => (gl.ClearBufferfi)(buffer, draw_buffer, f[0], stencil),
                (_, Value4::F(f)) => (gl.ClearBufferfv)(buffer, draw_buffer, f.as_ptr()),
                (_, Value4::I(i)) => (gl.ClearBufferiv)(buffer, draw_buffer, i.as_ptr()),
                (_, Value4::U(u)) => (gl.ClearBufferuiv)(buffer, draw_buffer, u.as_ptr()),
            }
        }
    }

    fn draw(&mut self, d: &Draw) {
        let gl = self.gl();
        // SAFETY: the context is current; ranges the front end checked against its buffers (and ANGLE again).
        unsafe {
            let off = d.first as usize as *const c_void;
            match (d.index_type, d.instances > 0, self.es3) {
                (0, false, _) => (gl.DrawArrays)(d.mode, d.first as i32, d.count),
                (0, true, true) => (gl.DrawArraysInstanced)(d.mode, d.first as i32, d.count, d.instances),
                (0, true, false) => (gl.DrawArraysInstancedANGLE)(d.mode, d.first as i32, d.count, d.instances),
                (t, false, _) => (gl.DrawElements)(d.mode, d.count, t, off),
                (t, true, true) => (gl.DrawElementsInstanced)(d.mode, d.count, t, off, d.instances),
                (t, true, false) => (gl.DrawElementsInstancedANGLE)(d.mode, d.count, t, off, d.instances),
            }
        }
    }

    fn read_pixels(&mut self, r: [i32; 4], format: u32, ty: u32, align: i32, out: Option<&mut [u8]>, offset: i64) {
        let gl = self.gl();
        // SAFETY: the context is current; `out` holds the rows the front end computed for this alignment (its row
        // length and skips zero, set here and put back), or the offset is within the PIXEL_PACK_BUFFER.
        unsafe {
            match out {
                Some(o) => {
                    (gl.PixelStorei)(0x0D05, align);
                    if self.es3 {
                        (gl.PixelStorei)(0x0D02, 0);
                        (gl.PixelStorei)(0x0D03, 0);
                        (gl.PixelStorei)(0x0D04, 0);
                        (gl.BindBuffer)(0x88EB, 0);
                    }
                    (gl.ReadPixels)(r[0], r[1], r[2], r[3], format, ty, o.as_mut_ptr().cast());
                    (gl.PixelStorei)(0x0D05, self.shadow.pack[0]);
                    if self.es3 {
                        (gl.PixelStorei)(0x0D02, self.shadow.pack[1]);
                        (gl.PixelStorei)(0x0D03, self.shadow.pack[2]);
                        (gl.PixelStorei)(0x0D04, self.shadow.pack[3]);
                        (gl.BindBuffer)(0x88EB, self.shadow.pack_buffer);
                    }
                }
                None => (gl.ReadPixels)(r[0], r[1], r[2], r[3], format, ty, offset as usize as P),
            }
        }
    }

    fn query(&mut self, begin: bool, target: u32, name: Name) {
        let gl = self.gl();
        // SAFETY: the context is current.
        unsafe {
            if begin { (gl.BeginQuery)(target, name) } else { (gl.EndQuery)(target) }
        }
    }

    fn query_result(&mut self, name: Name, pname: u32) -> u64 {
        let mut v = 0u32;
        // SAFETY: the context is current; one value.
        unsafe { (self.gl().GetQueryObjectuiv)(name, pname, &mut v) };
        v as u64
    }

    fn fence(&mut self) -> Name {
        // SAFETY: the context is current.
        let s = unsafe { (self.gl().FenceSync)(0x9117, 0) };
        if s.is_null() {
            return 0;
        }
        let n = self.next_sync;
        self.next_sync += 1;
        self.syncs.insert(n, s);
        n
    }

    fn sync_status(&mut self, sync: Name, flush: bool) -> u32 {
        let Some(&s) = self.syncs.get(&sync) else { return 0x911D };
        // SAFETY: the context is current; a sync of its own, never waited on (a timeout of 0).
        unsafe { (self.gl().ClientWaitSync)(s, if flush { 1 } else { 0 }, 0) }
    }

    fn transform_feedback(&mut self, op: u32, mode: u32) {
        let gl = self.gl();
        // SAFETY: the context is current.
        unsafe {
            match op {
                1 => (gl.BeginTransformFeedback)(mode),
                2 => (gl.EndTransformFeedback)(),
                3 => (gl.PauseTransformFeedback)(),
                _ => (gl.ResumeTransformFeedback)(),
            }
        }
    }

    fn object_param(&mut self, what: u32, target: u32, a: u32, pname: u32, out: &mut Vec<f64>) {
        let gl = self.gl();
        out.clear();
        // SAFETY: the context is current; each query writes one value (getInternalformatParameter: at most 16).
        unsafe {
            match what {
                1 => {
                    let mut v = 0f32;
                    (gl.GetTexParameterfv)(target, pname, &mut v);
                    out.push(v as f64);
                }
                2 => {
                    let mut v = 0;
                    (gl.GetRenderbufferParameteriv)(target, pname, &mut v);
                    out.push(v as f64);
                }
                3 => {
                    let mut v = 0;
                    (gl.GetFramebufferAttachmentParameteriv)(target, a, pname, &mut v);
                    out.push(v as f64);
                }
                4 => {
                    let mut n = 0;
                    (gl.GetInternalformativ)(target, a, 0x9380, 1, &mut n);
                    let mut v = [0i32; 16];
                    let n = n.clamp(0, 16);
                    if n > 0 {
                        (gl.GetInternalformativ)(target, a, pname, n, v.as_mut_ptr());
                    }
                    out.extend(v[..n as usize].iter().map(|&x| x as f64));
                }
                5 => {
                    let mut v = 0f32;
                    (gl.GetSamplerParameterfv)(a, pname, &mut v);
                    out.push(v as f64);
                }
                6 => {
                    if let Some(&s) = self.syncs.get(&a) {
                        let (mut n, mut v) = (0, 0);
                        (gl.GetSynciv)(s, pname, 1, &mut n, &mut v);
                        out.push(v as f64);
                    }
                }
                _ => {}
            }
        }
    }

    fn flush(&mut self) {
        // SAFETY: the context is current.
        unsafe { (self.gl().Flush)() };
    }

    fn finish(&mut self) {
        // SAFETY: the context is current.
        unsafe { (self.gl().Finish)() };
    }

    fn error(&mut self) -> u32 {
        // SAFETY: the context is current.
        unsafe { (self.gl().GetError)() }
    }

    fn lose(&mut self) {}
}

/// ANGLE by one thread at a time (graphic_angle::take_turn): a thread waits at most 5 s for another to hand it over.
pub fn take_turn() -> bool {
    graphic_angle::take_turn(std::time::Duration::from_secs(5))
}

pub fn end_call() {
    graphic_angle::end_call();
}

pub fn release_turn() {
    graphic_angle::release_turn();
}

#[test]
fn readback_probe_leaves_the_new_drawing_buffer_clear() {
    assert!(take_turn());
    let display = display();
    for version in [1, 2] {
        let surface = Surface { width: 3, height: 2, alpha: true, depth: true, ..Default::default() };
        let context = AngleExec::new(version, &surface);
        if display.is_none() {
            assert!(context.is_none());
            continue;
        }
        let Some(mut gl) = context else {
            assert!(display.is_some_and(|d| d.max_major() < version + 1), "WebGL {version} unavailable");
            continue;
        };
        assert!(gl.check_readback(), "WebGL {version}");
        let mut pixels = [255; 24];
        assert!(gl.present_by_reading(&mut pixels, false));
        assert_eq!(pixels, [0; 24]);
        assert_eq!(gl.error(), 0);
    }
    release_turn();
}
