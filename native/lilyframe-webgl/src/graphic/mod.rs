//! The executor: what carries out a WebGL context's commands on a graphics API, behind one trait, and the choice of
//! one for the platform (`executor`). Each executor is a file of this module, the only one that knows its API.
//!
//! The front end (front.rs) owns everything a page can reach: objects and their names, state, validation and bounds,
//! memory, context loss, the shaders' parsed form (glsl.rs). An executor only receives commands the front end has
//! already checked, in WebGL's own numeric constants (which are OpenGL ES's): a backend other than OpenGL maps them.
//! Its duties, which the front end relies on:
//! - every object it makes starts zeroed (buffers, textures' levels, renderbuffers, the drawing buffer);
//! - shaders arrive as GLSL ES source (WebGL's dialect, already parsed and checked); translating them is its business;
//! - nothing it is given points into the page's memory past the call (bytes are copied before it returns);
//! - errors it meets are kept and given by `error`, never thrown at the page.
//!
//! The only executor so far is angle.rs (OpenGL ES over ANGLE, using a system copy on macOS and Android
//! or one shipped beside the executable elsewhere, on a backend from graphic_angle::backends).
//! Another (metal.rs, frogengine.rs) goes beside it and is chosen in `executor`.

#[cfg(any(unix, windows))]
mod angle;
#[cfg(all(test, feature = "ffi", target_os = "macos"))]
pub(crate) use angle::PRESENT_BY_READING;

/// The executor's turn for this thread (ANGLE is used by one thread at a time in a process: angle.rs), taken before any
/// call into it; false when another thread kept it too long (answer as without an executor). Always true elsewhere.
pub fn take_turn() -> bool {
    #[cfg(any(unix, windows))]
    {
        angle::take_turn()
    }
    #[cfg(not(any(unix, windows)))]
    {
        true
    }
}

/// After a call: the turn handed to a thread that waits for it.
pub fn end_call() {
    #[cfg(any(unix, windows))]
    angle::end_call();
}

/// With the turn: the graphics device let go of when the process has no context left (`graphic_angle::rest`).
pub fn close_unused() -> bool {
    #[cfg(windows)]
    return graphic_angle::rest();
    #[cfg(not(windows))]
    return false;
}

/// This thread's turn let go (its contexts gone).
pub fn release_turn() {
    #[cfg(any(unix, windows))]
    angle::release_turn();
}

/// What another library of this process that draws with ANGLE is handed, so that there is one ANGLE for both
/// (graphic_angle::owner); null where there is none.
pub fn owner() -> *const std::ffi::c_void {
    #[cfg(any(unix, windows))]
    return graphic_angle::owner();
    #[cfg(not(any(unix, windows)))]
    std::ptr::null()
}

/// The graphics device of the program's engine lent to WebGL's contexts (`graphic_angle::set_lender`), from the engine's
/// thread, before the first of them.
///
/// # Safety
/// As `graphic_angle::set_lender`.
#[cfg(windows)]
pub unsafe fn set_lender(lender: graphic_angle::Lender) -> bool {
    // SAFETY: as the caller says.
    unsafe { graphic_angle::set_lender(lender) }
}
#[cfg(windows)]
pub use graphic_angle::{Lender, is_lent, keep_stages, stages};

/// Goes by the ANGLE another library of this process holds (its `owner()`), from before the first context; false when
/// it cannot (graphic_angle::adopt).
///
/// # Safety
/// `owner` is NULL or what `owner()`, or graphic-angle's, gave in a library that is never unloaded.
pub unsafe fn adopt(owner: *const std::ffi::c_void) -> bool {
    #[cfg(any(unix, windows))]
    // SAFETY: as the caller says.
    return unsafe { graphic_angle::adopt(owner) };
    #[cfg(not(any(unix, windows)))]
    {
        let _ = owner;
        false
    }
}

/// Makes an executor for a context of WebGL `version` (1 or 2) over a drawing buffer like `Surface`, or None (no
/// context: getContext gives null, restoreContext fails).
pub type Maker = fn(u8, &Surface) -> Option<Box<dyn Executor>>;

/// The platform's executor; None where there is none (no WebGL there).
pub fn executor(version: u8, s: &Surface) -> Option<Box<dyn Executor>> {
    #[cfg(any(unix, windows))]
    {
        angle::AngleExec::new(version, s).map(|e| Box::new(e) as Box<dyn Executor>)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (version, s);
        None
    }
}

pub type Name = u32;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Buffer,
    Texture,
    Renderbuffer,
    Framebuffer,
    Program,
    VertexShader,
    FragmentShader,
    VertexArray,
    Sampler,
    Query,
    TransformFeedback,
    Sync,
}

/// The drawing buffer asked for (the context's attributes) and its size.
#[derive(Clone, Copy, Debug, Default)]
pub struct Surface {
    pub width: i32,
    pub height: i32,
    pub alpha: bool,
    pub depth: bool,
    pub stencil: bool,
    pub antialias: bool,
}

/// A piece of fixed-function state (WebGL's enums).
#[derive(Clone, Copy, Debug)]
pub enum State {
    Enable(u32, bool),
    BlendColor([f32; 4]),
    BlendEquation(u32, u32),
    BlendFunc(u32, u32, u32, u32),
    ColorMask([bool; 4]),
    CullFace(u32),
    DepthFunc(u32),
    DepthMask(bool),
    DepthRange(f32, f32),
    FrontFace(u32),
    LineWidth(f32),
    PolygonOffset(f32, f32),
    SampleCoverage(f32, bool),
    Scissor([i32; 4]),
    Viewport([i32; 4]),
    StencilFunc(u32, u32, i32, u32),
    StencilMask(u32, u32),
    StencilOp(u32, u32, u32, u32),
    Hint(u32, u32),
    ClearColor([f32; 4]),
    ClearDepth(f32),
    ClearStencil(i32),
}

/// A binding (names are the executor's; 0 is none; a framebuffer of 0 is the drawing buffer).
#[derive(Clone, Copy, Debug)]
pub enum Bind {
    Buffer(u32, Name),
    BufferRange(u32, u32, Name, i64, i64),
    Texture(u32, u32, Name),
    Sampler(u32, Name),
    Renderbuffer(Name),
    Framebuffer(u32, Name),
    VertexArray(Name),
    Program(Name),
    TransformFeedback(Name),
}

/// Pixels given to a texture: none (zeroed), tightly packed bytes (rows of `align`), or an offset into the bound
/// PIXEL_UNPACK_BUFFER (the unpack state the front end set with `unpack`).
#[derive(Clone, Copy, Debug)]
pub enum Pixels<'a> {
    None,
    Bytes(&'a [u8]),
    Offset(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexOp {
    Image,
    SubImage,
    Compressed,
    CompressedSub,
    Storage,
}

#[derive(Clone, Copy, Debug)]
pub struct TexImage<'a> {
    pub op: TexOp,
    /// TEXTURE_2D, a cube face, TEXTURE_3D or TEXTURE_2D_ARRAY.
    pub target: u32,
    /// The level (the number of levels for Storage).
    pub level: i32,
    pub internal: u32,
    pub offset: [i32; 3],
    pub size: [i32; 3],
    pub format: u32,
    pub ty: u32,
    /// The row alignment of `pixels` (1, 2, 4 or 8); rows of `row` pixels and images of `rows` rows (0: as wide/high).
    pub align: i32,
    pub row: i32,
    pub rows: i32,
    pub pixels: Pixels<'a>,
}

/// An attachment of a framebuffer.
#[derive(Clone, Copy, Debug)]
pub enum Attach {
    None,
    Texture { target: u32, name: Name, level: i32 },
    Layer { name: Name, level: i32, layer: i32 },
    Renderbuffer(Name),
}

#[derive(Clone, Copy, Debug)]
pub struct AttribPointer {
    pub size: i32,
    pub ty: u32,
    pub normalized: bool,
    pub integer: bool,
    pub stride: i32,
    pub offset: i64,
}

#[derive(Clone, Copy, Debug)]
pub enum Value4 {
    F([f32; 4]),
    I([i32; 4]),
    U([u32; 4]),
}

#[derive(Clone, Copy, Debug)]
pub struct Draw {
    pub mode: u32,
    /// The first vertex (arrays) or the byte offset in the element buffer (elements).
    pub first: i64,
    pub count: i32,
    /// UNSIGNED_BYTE, UNSIGNED_SHORT or UNSIGNED_INT for elements; 0 for arrays.
    pub index_type: u32,
    /// 0: not instanced.
    pub instances: i32,
}

/// What a program's link made: its active attributes, uniforms, uniform blocks and varyings (from the executor's
/// compiler: the authority on what is active).
#[derive(Clone, Debug, Default)]
pub struct Reflection {
    pub attribs: Vec<Active>,
    pub uniforms: Vec<ActiveUniform>,
    pub blocks: Vec<Block>,
    pub varyings: Vec<Active>,
}

#[derive(Clone, Debug)]
pub struct Active {
    pub name: String,
    pub ty: u32,
    pub size: i32,
    pub location: i32,
}

#[derive(Clone, Debug)]
pub struct ActiveUniform {
    pub name: String,
    pub ty: u32,
    pub size: i32,
    pub block: i32,
    pub offset: i32,
    pub array_stride: i32,
    pub matrix_stride: i32,
    pub row_major: bool,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub name: String,
    pub size: i32,
    pub uniforms: Vec<u32>,
    pub vertex: bool,
    pub fragment: bool,
}

pub trait Executor {
    /// Made current on this thread (before each call into the context); false when the device is gone.
    fn make_current(&mut self) -> bool;
    /// A limit or a piece of state, by its WebGL enum: its numbers (none when unknown).
    fn get(&mut self, pname: u32, out: &mut Vec<f64>);
    fn string(&mut self, pname: u32) -> String;
    /// The WebGL extensions it can give (their WebGL names), and giving one.
    fn extensions(&self) -> Vec<&'static str>;
    fn enable_extension(&mut self, name: &str) -> bool;

    /// The drawing buffer made again at this size (cleared); false when it could not be.
    fn resize(&mut self, s: &Surface) -> bool;
    /// The drawing buffer's framebuffer (bound for the page's framebuffer 0).
    fn default_framebuffer(&self) -> Name;
    /// The drawing buffer, as RGBA rows from the top, straight alpha when `unpremultiply`, into `out` (w * h * 4).
    fn present(&mut self, out: &mut [u8], unpremultiply: bool) -> bool;
    /// The same in a texture another graphics device of the process opens, the first row at the top: None where there is
    /// none, or it could not be.
    fn present_shared(&mut self, _unpremultiply: bool) -> Option<crate::shared::Texture> {
        None
    }
    /// The drawing buffer cleared to its defaults, the page's state untouched (after a present that does not keep it).
    fn clear_drawing_buffer(&mut self);

    fn create(&mut self, kind: Kind) -> Name;
    fn delete(&mut self, kind: Kind, name: Name);
    fn state(&mut self, s: State);
    fn bind(&mut self, b: Bind);
    /// The pixel store state the page's PIXEL_UNPACK/PACK buffers read and write with (the front end packs client
    /// bytes itself: those arrive tight).
    fn pixel_store(&mut self, pname: u32, value: i32);

    fn buffer_data(&mut self, target: u32, size: usize, data: Option<&[u8]>, usage: u32);
    fn buffer_sub_data(&mut self, target: u32, offset: usize, data: &[u8]);
    fn copy_buffer(&mut self, read: u32, write: u32, read_offset: i64, write_offset: i64, size: i64);
    fn get_buffer(&mut self, target: u32, offset: i64, out: &mut [u8]) -> bool;

    fn tex_image(&mut self, t: &TexImage);
    /// copyTexImage2D (`internal` non-zero) or copyTex(Sub)Image (2D or 3D: offset[2] the layer).
    fn copy_tex(&mut self, target: u32, level: i32, internal: u32, offset: [i32; 3], rect: [i32; 4]);
    fn tex_param(&mut self, target: u32, pname: u32, value: f64);
    fn sampler_param(&mut self, sampler: Name, pname: u32, value: f64);
    fn generate_mipmap(&mut self, target: u32);
    fn renderbuffer_storage(&mut self, samples: i32, internal: u32, w: i32, h: i32);

    fn attach(&mut self, target: u32, attachment: u32, a: Attach);
    fn draw_buffers(&mut self, bufs: &[u32]);
    fn read_buffer(&mut self, src: u32);
    fn blit(&mut self, src: [i32; 4], dst: [i32; 4], mask: u32, filter: u32);
    fn invalidate(&mut self, target: u32, attachments: &[u32], rect: Option<[i32; 4]>);
    fn framebuffer_status(&mut self, target: u32) -> u32;

    fn attrib_pointer(&mut self, index: u32, a: AttribPointer);
    fn attrib_array(&mut self, index: u32, enabled: bool);
    fn attrib_divisor(&mut self, index: u32, divisor: u32);
    fn attrib_value(&mut self, index: u32, v: Value4);

    fn compile(&mut self, shader: Name, source: &str) -> (bool, String);
    /// Attach, bind attribute locations and transform feedback varyings, link: what is active, or the log.
    fn link(&mut self, program: Name, shaders: &[Name], attribs: &[(u32, String)], varyings: &[String], mode: u32) -> Result<Reflection, String>;
    fn uniform_location(&mut self, program: Name, name: &str) -> i32;
    fn frag_data_location(&mut self, program: Name, name: &str) -> i32;
    /// Values for a uniform: `ty` the setter's type (FLOAT_VEC3, INT, FLOAT_MAT4...), `count` elements of it.
    fn uniform(&mut self, location: i32, ty: u32, count: i32, transpose: bool, data: &[u8]);
    fn get_uniform(&mut self, program: Name, location: i32, ty: u32, out: &mut Vec<f64>);
    fn uniform_block_binding(&mut self, program: Name, index: u32, binding: u32);
    fn shader_precision(&mut self, shader: u32, precision: u32) -> [i32; 3];

    fn clear(&mut self, mask: u32);
    fn clear_buffer(&mut self, buffer: u32, draw_buffer: i32, v: Value4, stencil: i32);
    fn draw(&mut self, d: &Draw);
    /// Pixels read into `out` (tight rows of the pack alignment the front end gives), or into the PIXEL_PACK_BUFFER
    /// at `offset` when `out` is None.
    fn read_pixels(&mut self, rect: [i32; 4], format: u32, ty: u32, align: i32, out: Option<&mut [u8]>, offset: i64);

    fn query(&mut self, begin: bool, target: u32, name: Name);
    fn query_result(&mut self, name: Name, pname: u32) -> u64;
    fn fence(&mut self) -> Name;
    fn sync_status(&mut self, sync: Name, flush: bool) -> u32;
    fn transform_feedback(&mut self, op: u32, mode: u32);
    /// A parameter of an object (getTexParameter, getRenderbufferParameter, getFramebufferAttachmentParameter,
    /// getInternalformatParameter, getSamplerParameter...), by the query's own pname.
    fn object_param(&mut self, what: u32, target: u32, a: u32, pname: u32, out: &mut Vec<f64>);

    fn flush(&mut self);
    fn finish(&mut self);
    /// The page draws nothing for now: the drawing buffer's memory given back when nothing of it is to be kept (`empty`: it
    /// is made again, cleared, by the next call), and with `last`, once for all the contexts, what the graphics driver keeps
    /// for the frames to come.
    fn rest(&mut self, _empty: bool, _last: bool) {}
    /// Its first error since asked last (WebGL's codes), or 0.
    fn error(&mut self) -> u32;
    /// Bytes it holds beyond what the front end counts (its own, the drawing buffer's).
    fn lose(&mut self);
}
