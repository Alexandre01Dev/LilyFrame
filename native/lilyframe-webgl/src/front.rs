//! The front end: one WebGL context as the page sees it, whatever draws it. Its objects (names of its own, given
//! once and never again), its state, every check the specifications make before a command reaches the executor
//! (enums, sizes, offsets and their overflow, buffer bounds of every draw, feedback loops, objects of another context),
//! the page's memory, context loss. Nothing of the page's memory goes past a call: what an executor is given is
//! copied or read before the call returns. No OpenGL here: WebGL's own numbers, and the executor trait (graphic/mod.rs).

use crate::graphic::*;
use super::formats::{self as fmt, Allowed};
use super::glsl;
use super::{Arg, Ret};
use std::collections::HashMap;

pub const INVALID_ENUM: u32 = 0x0500;
pub const INVALID_VALUE: u32 = 0x0501;
pub const INVALID_OPERATION: u32 = 0x0502;
pub const OUT_OF_MEMORY: u32 = 0x0505;
pub const INVALID_FRAMEBUFFER_OPERATION: u32 = 0x0506;
pub const CONTEXT_LOST_WEBGL: u32 = 0x9242;

const ARRAY_BUFFER: u32 = 0x8892;
const ELEMENT_ARRAY_BUFFER: u32 = 0x8893;
const COPY_READ_BUFFER: u32 = 0x8F36;
const COPY_WRITE_BUFFER: u32 = 0x8F37;
const PIXEL_PACK_BUFFER: u32 = 0x88EB;
const PIXEL_UNPACK_BUFFER: u32 = 0x88EC;
const TRANSFORM_FEEDBACK_BUFFER: u32 = 0x8C8E;
const UNIFORM_BUFFER: u32 = 0x8A11;
const TEXTURE_2D: u32 = 0x0DE1;
const TEXTURE_CUBE_MAP: u32 = 0x8513;
const TEXTURE_3D: u32 = 0x806F;
const TEXTURE_2D_ARRAY: u32 = 0x8C1A;
const FRAMEBUFFER: u32 = 0x8D40;
const READ_FRAMEBUFFER: u32 = 0x8CA8;
const DRAW_FRAMEBUFFER: u32 = 0x8CA9;
const RENDERBUFFER: u32 = 0x8D41;
const COLOR_ATTACHMENT0: u32 = 0x8CE0;
const DEPTH_ATTACHMENT: u32 = 0x8D00;
const STENCIL_ATTACHMENT: u32 = 0x8D20;
const DEPTH_STENCIL_ATTACHMENT: u32 = 0x821A;
const BACK: u32 = 0x0405;
const MAX_ATTRIBS: usize = 16;
const MAX_UNITS: usize = 32;

/// The page's limits: what its contexts may hold together (a ceiling against a hostile page, not what a page uses), and
/// how many it may have.
pub const PAGE_MEMORY: i64 = 512 << 20;
pub const PAGE_CONTEXTS: usize = 16;
/// A drawing buffer's bounds: a side, and its pixels (Context::pixel_bytes each).
pub const MAX_SIDE: i32 = 16384;
pub const MAX_PIXELS: i64 = 4096 * 4096;

pub struct Budget {
    pub used: i64,
    pub cap: i64,
}

/// The arguments of a call (the bridge's: numbers already converted as WebIDL says, views as bytes).
pub struct Args<'a>(pub &'a [Arg]);

impl Args<'_> {
    fn n(&self, i: usize) -> f64 {
        match self.0.get(i) {
            Some(Arg::Num(v)) => *v,
            _ => 0.0,
        }
    }
    fn u(&self, i: usize) -> u32 {
        let v = self.n(i);
        if v.is_finite() { v as i64 as u32 } else { 0 }
    }
    fn i(&self, i: usize) -> i32 {
        let v = self.n(i);
        if v.is_finite() { v as i64 as i32 } else { 0 }
    }
    fn l(&self, i: usize) -> i64 {
        let v = self.n(i);
        if v.is_finite() { v as i64 } else { 0 }
    }
    fn f(&self, i: usize) -> f32 {
        self.n(i) as f32
    }
    fn b(&self, i: usize) -> bool {
        self.n(i) != 0.0
    }
    fn none(&self, i: usize) -> bool {
        matches!(self.0.get(i), None | Some(Arg::None))
    }
    fn s(&self, i: usize) -> &str {
        match self.0.get(i) {
            Some(Arg::Str(s)) => s,
            _ => "",
        }
    }
    /// A view's kind (formats::view_fits), or None when the argument is no view.
    fn kind(&self, i: usize) -> Option<u8> {
        match self.0.get(i) {
            Some(Arg::Bytes { kind, .. }) => Some(*kind),
            _ => None,
        }
    }
    fn bytes(&self, i: usize) -> Option<&[u8]> {
        match self.0.get(i) {
            // SAFETY: the bridge took the view's pointer and length after every conversion (no script runs during the
            // call) and the view is an argument: alive and unmoved until it returns.
            Some(Arg::Bytes { ptr, len, .. }) => Some(if *len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(*ptr, *len) } }),
            _ => None,
        }
    }
    #[allow(clippy::mut_from_ref)]
    fn bytes_mut(&self, i: usize) -> Option<&mut [u8]> {
        match self.0.get(i) {
            // SAFETY: as bytes; the one view written by a call (readPixels' and present's), no other slice of it made.
            Some(Arg::Bytes { ptr, len, .. }) => Some(if *len == 0 { &mut [][..] } else { unsafe { std::slice::from_raw_parts_mut(*ptr, *len) } }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Attrs {
    pub alpha: bool,
    pub depth: bool,
    pub stencil: bool,
    pub antialias: bool,
    pub premultiplied: bool,
    pub preserve: bool,
}

#[derive(Clone, Copy, Default)]
struct Attrib {
    enabled: bool,
    buffer: u32,
    size: i32,
    ty: u32,
    normalized: bool,
    integer: bool,
    stride: i32,
    offset: i64,
    divisor: u32,
}

#[derive(Clone, Default)]
struct Vao {
    attribs: [Attrib; MAX_ATTRIBS],
    element: u32,
}

#[derive(Default)]
struct BufferObj {
    size: i64,
    usage: u32,
    /// None: never bound; Some(true): an element array buffer (its bytes shadowed, for the draws' index ranges).
    element: Option<bool>,
    shadow: Vec<u8>,
    /// Largest index of (offset, count, type), for the ranges asked lately.
    max_cache: Vec<(i64, i32, u32, i64)>,
}

#[derive(Clone, Copy, Default)]
struct Level {
    w: i32,
    h: i32,
    d: i32,
    internal: u32,
    format: u32,
    ty: u32,
    bytes: i64,
}

#[derive(Default)]
struct TexObj {
    target: u32,
    /// (face 0..6, level) → its image.
    levels: HashMap<(u8, u8), Level>,
    immutable: bool,
    immutable_levels: i32,
    base_level: i32,
    max_level: i32,
    min_filter: u32,
}

#[derive(Default)]
struct RbObj {
    w: i32,
    h: i32,
    internal: u32,
    samples: i32,
    bytes: i64,
}

#[derive(Clone, Copy, PartialEq)]
enum AttachRef {
    Texture { id: u32, target: u32, level: i32, layer: i32 },
    Renderbuffer(u32),
}

#[derive(Default)]
struct FbObj {
    attachments: Vec<(u32, AttachRef)>,
}

struct UniformInfo {
    location: i32,
    ty: u32,
    /// Elements left from this location to the array's end.
    left: i32,
    /// The uniform's index (reflection), for the samplers' units.
    index: usize,
    element: i32,
}

#[derive(Default)]
struct ProgObj {
    shaders: Vec<u32>,
    linked: bool,
    /// Bumped at each link: locations of an older link are refused.
    generation: u32,
    log: String,
    info: Reflection,
    bindings: Vec<(u32, String)>,
    varyings: (Vec<String>, u32),
    locations: Vec<UniformInfo>,
    by_name: HashMap<String, u32>,
    /// The texture units its samplers read (uniform index → unit per element).
    samplers: HashMap<usize, Vec<i32>>,
    /// Its active attributes' (location, locations taken, kind 0 float / 1 int / 2 uint).
    attribs: Vec<(u32, u32, u8)>,
    validated: bool,
    block_bindings: Vec<u32>,
    /// What it was linked with (the transform feedback's varyings and their buffer mode), for the draws' checks.
    linked_varyings: usize,
    linked_mode: u32,
}

#[derive(Default)]
struct ShaderObj {
    vertex: bool,
    source: String,
    compiled: bool,
    log: String,
    parsed: Option<glsl::Parsed>,
}

#[derive(Default)]
struct TfObj {
    buffers: Vec<(u32, i64, i64)>,
    active: bool,
    paused: bool,
    program: u32,
}

enum Data {
    Buffer(BufferObj),
    Texture(TexObj),
    Renderbuffer(RbObj),
    Framebuffer(FbObj),
    Program(Box<ProgObj>),
    Shader(Box<ShaderObj>),
    VertexArray(Box<Vao>),
    Sampler,
    Query(u32),
    Sync,
    TransformFeedback(TfObj),
}

struct Obj {
    kind: Kind,
    name: Name,
    deleted: bool,
    /// Bound once (vertex arrays, transform feedbacks, queries: isX is false before).
    bound: bool,
    bytes: i64,
    data: Data,
}

#[derive(Clone, Copy, Default)]
struct Unit {
    t2d: u32,
    cube: u32,
    t3d: u32,
    t2da: u32,
    sampler: u32,
}

#[derive(Clone, Copy)]
struct Pixelstore {
    flip_y: bool,
    premultiply: bool,
    colorspace: u32,
    align: i32,
    row_length: i32,
    image_height: i32,
    skip_pixels: i32,
    skip_rows: i32,
    skip_images: i32,
    pack_align: i32,
    pack_row_length: i32,
    pack_skip_pixels: i32,
    pack_skip_rows: i32,
}

pub struct Context {
    pub version: u8,
    pub attrs: Attrs,
    exec: Option<Box<dyn Executor>>,
    pub lost: bool,
    objects: HashMap<u32, Obj>,
    next: u32,
    tombstones: usize,
    /// Tombstones past which a deletion looks for the ones nothing holds any more (twice those held at the last look).
    purge_at: usize,
    errors: Vec<u32>,
    width: i32,
    height: i32,
    /// What it was asked to be (the canvas's size): the drawing buffer is this clamped.
    asked: (i32, i32),
    bytes: i64,
    buffers: HashMap<u32, u32>,
    uniform_bindings: Vec<(u32, i64, i64)>,
    vao: u32,
    default_vao: Vao,
    active_unit: u32,
    units: Vec<Unit>,
    program: u32,
    draw_fb: u32,
    read_fb: u32,
    renderbuffer: u32,
    tf: u32,
    default_tf: TfObj,
    queries: HashMap<u32, u32>,
    pixels: Pixelstore,
    /// Generic attribute values' kinds (0 float, 1 int, 2 uint) and values.
    generic: [u8; MAX_ATTRIBS],
    generic_values: [[f64; 4]; MAX_ATTRIBS],
    /// Stencil (ref, value mask, write mask) of the front and back faces (draws refuse them different).
    stencil: [(i32, u32, u32); 2],
    default_draw: u32,
    caps: HashMap<u32, bool>,
    extensions: Vec<&'static str>,
    available: Vec<&'static str>,
    limits: Limits,
    scratch: Vec<f64>,
    /// Whether something was drawn into the drawing buffer since it was last presented.
    pub dirty: bool,
    lost_told: bool,
    /// The drawing buffer's bound in pixels (what the page's memory still allows).
    pub max_pixels: i64,
    /// Shown since the last frame's end (cleared then unless preserved).
    shown: bool,
    /// Its canvas was in the page when it was drawn, or was put there since.
    pub seen: bool,
    /// When the page last called it.
    pub used: std::time::Instant,
    /// It was lost, and made again for the page: it has a use.
    restored: bool,
}

#[derive(Default, Clone, Copy)]
struct Limits {
    attribs: usize,
    units: usize,
    texture: i32,
    cube: i32,
    texture3d: i32,
    layers: i32,
    renderbuffer: i32,
    draw_buffers: i32,
    color_attachments: i32,
    samples: i32,
    uniform_bindings: usize,
    uniform_alignment: i64,
    tf_separate: usize,
    viewport: [i32; 2],
}

fn kind_of(code: u32) -> Option<Kind> {
    Some(match code {
        1 => Kind::Buffer,
        2 => Kind::Texture,
        3 => Kind::Renderbuffer,
        4 => Kind::Framebuffer,
        5 => Kind::Program,
        6 => Kind::VertexShader,
        7 => Kind::FragmentShader,
        8 => Kind::VertexArray,
        9 => Kind::Sampler,
        10 => Kind::Query,
        11 => Kind::TransformFeedback,
        12 => Kind::Sync,
        _ => return None,
    })
}

fn same_kind(a: Kind, b: Kind) -> bool {
    a == b || matches!((a, b), (Kind::VertexShader | Kind::FragmentShader, Kind::VertexShader | Kind::FragmentShader))
}

/// Components of a uniform's type.
pub fn uniform_components(ty: u32) -> u32 {
    match ty {
        0x8B50 | 0x8B53 | 0x8DC6 | 0x8B57 => 2,
        0x8B51 | 0x8B54 | 0x8DC7 | 0x8B58 => 3,
        0x8B52 | 0x8B55 | 0x8DC8 | 0x8B59 | 0x8B5A => 4,
        0x8B5B => 9,
        0x8B5C => 16,
        0x8B65 | 0x8B67 => 6,
        0x8B66 | 0x8B69 => 8,
        0x8B68 | 0x8B6A => 12,
        _ => 1,
    }
}

/// The scalar a uniform's type is made of: FLOAT, INT (ints, bools, samplers) or UNSIGNED_INT.
pub fn uniform_base(ty: u32) -> u32 {
    match ty {
        0x1406 | 0x8B50 | 0x8B51 | 0x8B52 | 0x8B5A | 0x8B5B | 0x8B5C | 0x8B65 | 0x8B66 | 0x8B67 | 0x8B68 | 0x8B69 | 0x8B6A => 0x1406,
        0x1405 | 0x8DC6 | 0x8DC7 | 0x8DC8 => 0x1405,
        _ => 0x1404,
    }
}

fn is_bool(ty: u32) -> bool {
    matches!(ty, 0x8B56 | 0x8B57 | 0x8B58 | 0x8B59)
}

pub fn is_sampler(ty: u32) -> bool {
    matches!(ty, 0x8B5E | 0x8B5F | 0x8B60 | 0x8B62 | 0x8DC1 | 0x8DC4 | 0x8DC5 | 0x8DCA | 0x8DCB | 0x8DCC | 0x8DCF | 0x8DD2 | 0x8DD3 | 0x8DD4 | 0x8DD7 | 0x8D66)
}

/// The texture target a sampler type reads.
fn sampler_target(ty: u32) -> u32 {
    match ty {
        0x8B5F | 0x8DCB | 0x8DD3 => TEXTURE_3D,
        0x8B60 | 0x8DC5 | 0x8DCC | 0x8DD4 => TEXTURE_CUBE_MAP,
        0x8DC1 | 0x8DC4 | 0x8DCF | 0x8DD7 => TEXTURE_2D_ARRAY,
        _ => TEXTURE_2D,
    }
}

/// Whether a setter of this type (uniform3fv: FLOAT_VEC3) may set a uniform of that type.
fn setter_fits(setter: u32, ty: u32) -> bool {
    if setter == ty {
        return true;
    }
    let matrix = matches!(setter, 0x8B5A..=0x8B5C | 0x8B65..=0x8B6A);
    if is_bool(ty) {
        return !matrix && uniform_base(setter) != 0x1405 && uniform_components(setter) == uniform_components(ty);
    }
    is_sampler(ty) && setter == 0x1404
}

/// Bytes of an attribute's component.
fn attrib_bytes(ty: u32) -> Option<i64> {
    Some(match ty {
        0x1400 | 0x1401 => 1,
        0x1402 | 0x1403 | 0x140B => 2,
        0x1404 | 0x1405 | 0x1406 => 4,
        0x8D9F | 0x8368 => 4,
        _ => return None,
    })
}

/// An attribute's type: 0 float, 1 int, 2 uint.
fn attrib_kind(ty: u32) -> u8 {
    match ty {
        0x1404 | 0x8B53 | 0x8B54 | 0x8B55 => 1,
        0x1405 | 0x8DC6 | 0x8DC7 | 0x8DC8 => 2,
        _ => 0,
    }
}

/// Locations an attribute of this type takes (a matrix one a column).
fn attrib_slots(ty: u32) -> i32 {
    match ty {
        0x8B5A | 0x8B65 | 0x8B66 => 2,
        0x8B5B | 0x8B67 | 0x8B68 => 3,
        0x8B5C | 0x8B69 | 0x8B6A => 4,
        _ => 1,
    }
}

fn face_of(target: u32) -> Option<u8> {
    match target {
        TEXTURE_2D | TEXTURE_3D | TEXTURE_2D_ARRAY => Some(0),
        0x8515..=0x851A => Some((target - 0x8515) as u8),
        _ => None,
    }
}

impl Context {
    /// A context of this version over its executor, its drawing buffer of `asked` clamped.
    pub fn new(version: u8, attrs: Attrs, exec: Box<dyn Executor>, asked: (i32, i32), max_pixels: i64) -> Context {
        let mut c = Context {
            version,
            attrs,
            exec: Some(exec),
            lost: false,
            objects: HashMap::new(),
            next: 1,
            tombstones: 0,
            purge_at: PURGE_AT,
            errors: Vec::new(),
            width: 0,
            height: 0,
            asked,
            bytes: 0,
            buffers: HashMap::new(),
            uniform_bindings: Vec::new(),
            vao: 0,
            default_vao: Vao::default(),
            active_unit: 0,
            units: Vec::new(),
            program: 0,
            draw_fb: 0,
            read_fb: 0,
            renderbuffer: 0,
            tf: 0,
            default_tf: TfObj::default(),
            queries: HashMap::new(),
            pixels: Pixelstore {
                flip_y: false,
                premultiply: false,
                colorspace: 0x9244,
                align: 4,
                row_length: 0,
                image_height: 0,
                skip_pixels: 0,
                skip_rows: 0,
                skip_images: 0,
                pack_align: 4,
                pack_row_length: 0,
                pack_skip_pixels: 0,
                pack_skip_rows: 0,
            },
            generic: [0; MAX_ATTRIBS],
            generic_values: [[0.0, 0.0, 0.0, 1.0]; MAX_ATTRIBS],
            stencil: [(0, !0, !0); 2],
            default_draw: BACK,
            caps: HashMap::new(),
            extensions: Vec::new(),
            available: Vec::new(),
            limits: Limits::default(),
            scratch: Vec::new(),
            dirty: false,
            lost_told: false,
            max_pixels,
            shown: false,
            seen: false,
            used: std::time::Instant::now(),
            restored: false,
        };
        c.setup();
        c
    }

    /// The drawing buffer's size for a canvas of this size: each side within the bounds, the area within
    /// MAX_PIXELS (scaled down keeping its aspect, as browsers do).
    pub fn buffer_size(w: i32, h: i32, max_side: i32, max_pixels: i64) -> (i32, i32) {
        let (mut w, mut h) = (w.max(1) as f64, h.max(1) as f64);
        let side = max_side.min(MAX_SIDE) as f64;
        if w > side || h > side {
            let k = (side / w).min(side / h);
            w = (w * k).floor().max(1.0);
            h = (h * k).floor().max(1.0);
        }
        let max_pixels = max_pixels.clamp(1, MAX_PIXELS) as f64;
        if w * h > max_pixels {
            let k = (max_pixels / (w * h)).sqrt();
            w = (w * k).floor().max(1.0);
            h = (h * k).floor().max(1.0);
        }
        (w as i32, h as i32)
    }

    fn get1(&mut self, pname: u32) -> i32 {
        let mut v = std::mem::take(&mut self.scratch);
        if let Some(e) = self.exec.as_mut() {
            e.get(pname, &mut v);
        }
        let r = v.first().copied().unwrap_or(0.0) as i32;
        self.scratch = v;
        r
    }

    fn setup(&mut self) {
        let webgl2 = self.version == 2;
        let mut l = Limits {
            attribs: (self.get1(0x8869).clamp(1, MAX_ATTRIBS as i32)) as usize,
            units: (self.get1(0x8B4D).clamp(1, MAX_UNITS as i32)) as usize,
            texture: self.get1(0x0D33),
            cube: self.get1(0x851C),
            renderbuffer: self.get1(0x84E8),
            ..Default::default()
        };
        let mut v = Vec::new();
        if let Some(e) = self.exec.as_mut() {
            e.get(0x0D3A, &mut v);
        }
        l.viewport = [v.first().copied().unwrap_or(4096.0) as i32, v.get(1).copied().unwrap_or(4096.0) as i32];
        if webgl2 {
            l.texture3d = self.get1(0x8073);
            l.layers = self.get1(0x88FF);
            l.draw_buffers = self.get1(0x8824).clamp(1, 16);
            l.color_attachments = self.get1(0x8CDF).clamp(1, 16);
            l.samples = self.get1(0x8D57);
            l.uniform_bindings = self.get1(0x8A2F).clamp(0, 128) as usize;
            l.uniform_alignment = self.get1(0x8A34).max(1) as i64;
            l.tf_separate = self.get1(0x8C8B).clamp(0, 16) as usize;
        } else {
            l.draw_buffers = 1;
            l.color_attachments = 1;
        }
        self.limits = l;
        self.units = vec![Unit::default(); l.units];
        self.uniform_bindings = vec![(0, 0, 0); l.uniform_bindings];
        self.default_tf.buffers = vec![(0, 0, 0); l.tf_separate];
        // What the executor can do and this front end checks (no compressed formats: their checks are not written).
        const FRONT: &[&str] = &[
            "ANGLE_instanced_arrays", "EXT_blend_minmax", "EXT_color_buffer_float", "EXT_color_buffer_half_float", "EXT_float_blend",
            "EXT_frag_depth", "EXT_shader_texture_lod", "EXT_sRGB", "EXT_texture_filter_anisotropic", "OES_element_index_uint",
            "OES_fbo_render_mipmap", "OES_standard_derivatives", "OES_texture_float", "OES_texture_float_linear", "OES_texture_half_float",
            "OES_texture_half_float_linear", "OES_vertex_array_object", "WEBGL_color_buffer_float", "WEBGL_debug_renderer_info",
            "WEBGL_depth_texture", "WEBGL_draw_buffers", "WEBGL_lose_context", "KHR_parallel_shader_compile",
        ];
        let mut available = self.exec.as_ref().map(|e| e.extensions()).unwrap_or_default();
        available.retain(|e| FRONT.contains(e));
        self.available = available;
        let (w, h) = Self::buffer_size(self.asked.0, self.asked.1, l.texture.min(l.renderbuffer).min(l.viewport[0]).min(l.viewport[1]).max(1), self.max_pixels);
        self.width = w;
        self.height = h;
        if let Some(e) = self.exec.as_mut() {
            e.state(State::Viewport([0, 0, w, h]));
            e.state(State::Scissor([0, 0, w, h]));
        }
        self.caps.insert(0x0BD0, true); // DITHER
    }

    /// Bytes a pixel of a drawing buffer with these attributes takes: its colours (4, the samples of an antialiased one
    /// resolved into them), its depth and stencil (4, when asked for), the copy it is presented by (4) and the page's
    /// (4, read from that copy and given to the window). An antialiased one's samples are not in memory on Apple's GPUs
    /// (their tile memory holds them); elsewhere four of each.
    pub fn pixel_bytes(a: &Attrs) -> i64 {
        let ds = if a.depth || a.stencil { 4 } else { 0 };
        let samples = if a.antialias && !SAMPLES_IN_TILES { 4 * (4 + ds) } else { 0 };
        4 + ds + 4 + 4 + samples
    }

    /// Bytes a drawing buffer of this size with these attributes takes.
    pub fn surface_bytes(w: i32, h: i32, a: &Attrs) -> i64 {
        w as i64 * h as i64 * Self::pixel_bytes(a)
    }

    pub fn memory(&self) -> i64 {
        self.bytes + Self::surface_bytes(self.width, self.height, &self.attrs)
    }

    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    fn err(&mut self, e: u32) {
        if !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    fn ext(&self, name: &str) -> bool {
        self.extensions.iter().any(|e| *e == name)
    }

    fn allowed(&self) -> Allowed {
        Allowed {
            webgl2: self.version == 2,
            float: self.ext("OES_texture_float"),
            half_float: self.ext("OES_texture_half_float"),
            depth: self.ext("WEBGL_depth_texture"),
            srgb: self.ext("EXT_sRGB"),
        }
    }

    fn vao(&self) -> &Vao {
        if self.vao == 0 {
            return &self.default_vao;
        }
        match self.objects.get(&self.vao).map(|o| &o.data) {
            Some(Data::VertexArray(v)) => v,
            _ => &self.default_vao,
        }
    }

    fn vao_mut(&mut self) -> &mut Vao {
        if self.vao != 0
            && let Some(Obj { data: Data::VertexArray(v), .. }) = self.objects.get_mut(&self.vao)
        {
            return v;
        }
        &mut self.default_vao
    }

    fn tf_obj(&self) -> &TfObj {
        if self.tf != 0
            && let Some(Obj { data: Data::TransformFeedback(t), .. }) = self.objects.get(&self.tf)
        {
            return t;
        }
        &self.default_tf
    }

    fn tf_mut(&mut self) -> &mut TfObj {
        if self.tf != 0
            && let Some(Obj { data: Data::TransformFeedback(t), .. }) = self.objects.get_mut(&self.tf)
        {
            return t;
        }
        &mut self.default_tf
    }

    /// An object argument: 0 is null (None); an id of another context, of another kind or deleted refused
    /// (INVALID_OPERATION; deleted: `deleted_ok` lets it through, as isX and getters do).
    fn object(&self, id: u32, kind: Kind) -> Result<Option<&Obj>, u32> {
        if id == 0 {
            return Ok(None);
        }
        match self.objects.get(&id) {
            Some(o) if same_kind(o.kind, kind) && !o.deleted => Ok(Some(o)),
            _ => Err(INVALID_OPERATION),
        }
    }

    fn name_of(&self, id: u32) -> Name {
        self.objects.get(&id).map_or(0, |o| o.name)
    }

    fn exec(&mut self) -> &mut dyn Executor {
        self.exec.as_deref_mut().expect("a live context has its executor")
    }

    /// The buffer bound to a target (the element array buffer is the vertex array's).
    fn bound_buffer(&self, target: u32) -> u32 {
        if target == ELEMENT_ARRAY_BUFFER {
            self.vao().element
        } else {
            self.buffers.get(&target).copied().unwrap_or(0)
        }
    }

    fn buffer_target_ok(&self, target: u32) -> bool {
        match target {
            ARRAY_BUFFER | ELEMENT_ARRAY_BUFFER => true,
            COPY_READ_BUFFER | COPY_WRITE_BUFFER | PIXEL_PACK_BUFFER | PIXEL_UNPACK_BUFFER | TRANSFORM_FEEDBACK_BUFFER | UNIFORM_BUFFER => self.version == 2,
            _ => false,
        }
    }

    fn charge(&mut self, b: &mut Budget, delta: i64) -> bool {
        if delta > 0 && b.used + delta > b.cap {
            return false;
        }
        b.used += delta;
        self.bytes += delta;
        true
    }

    fn texture_target_ok(&self, target: u32) -> bool {
        match target {
            TEXTURE_2D | TEXTURE_CUBE_MAP => true,
            TEXTURE_3D | TEXTURE_2D_ARRAY => self.version == 2,
            _ => false,
        }
    }

    fn unit_slot(u: &mut Unit, target: u32) -> &mut u32 {
        match target {
            TEXTURE_CUBE_MAP => &mut u.cube,
            TEXTURE_3D => &mut u.t3d,
            TEXTURE_2D_ARRAY => &mut u.t2da,
            _ => &mut u.t2d,
        }
    }

    fn bound_texture(&self, target: u32) -> u32 {
        let u = self.units[self.active_unit as usize];
        match target {
            TEXTURE_CUBE_MAP | 0x8515..=0x851A => u.cube,
            TEXTURE_3D => u.t3d,
            TEXTURE_2D_ARRAY => u.t2da,
            _ => u.t2d,
        }
    }

    fn fb_target(&self, target: u32) -> Option<u32> {
        match target {
            FRAMEBUFFER => Some(self.draw_fb),
            DRAW_FRAMEBUFFER if self.version == 2 => Some(self.draw_fb),
            READ_FRAMEBUFFER if self.version == 2 => Some(self.read_fb),
            _ => None,
        }
    }
}

macro_rules! ops {
    ($($name:ident),* $(,)?) => {
        /// The calls a context takes (webgl.js reads their names: op 0 gives the list).
        #[allow(non_camel_case_types)]
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Op { $($name),* }
        pub const OP_NAMES: &[&str] = &[$(stringify!($name)),*];
        impl Op {
            pub fn from(n: u32) -> Option<Op> {
                const ALL: &[Op] = &[$(Op::$name),*];
                ALL.get(n as usize).copied()
            }
        }
    };
}

ops! {
    ops, create, destroy, resize, present, drawingSize, lose, restore, attributes, extensions, enableExtension, getError,
    createObject, deleteObject, isObject,
    bindBuffer, bindBufferBase, bindBufferRange, bindFramebuffer, bindRenderbuffer, bindTexture, bindVertexArray,
    bindSampler, bindTransformFeedback, useProgram, activeTexture,
    bufferData, bufferSubData, copyBufferSubData, getBufferSubData, getBufferParameter,
    enable, disable, isEnabled, blendColor, blendEquationSeparate, blendFuncSeparate, colorMask, cullFace, depthFunc,
    depthMask, depthRange, frontFace, lineWidth, polygonOffset, sampleCoverage, scissor, viewport, stencilFuncSeparate,
    stencilMaskSeparate, stencilOpSeparate, hint, clearColor, clearDepth, clearStencil, pixelStorei,
    clear, clearBuffer, drawArrays, drawElements,
    vertexAttribPointer, attribArray, vertexAttribDivisor, vertexAttrib, getVertexAttrib, getVertexAttribOffset,
    shaderSource, compileShader, getShaderParameter, getShaderInfoLog, getShaderSource, attachShader, detachShader,
    linkProgram, validateProgram, getProgramParameter, getProgramInfoLog, getAttachedShaders, bindAttribLocation,
    getAttribLocation, getActiveAttrib, getActiveUniform, getUniformLocation, getUniform, uniform,
    getShaderPrecisionFormat, getFragDataLocation, transformFeedbackVaryings, getTransformFeedbackVarying,
    getUniformBlockIndex, getActiveUniformBlockName, getActiveUniformBlockParameter, uniformBlockBinding,
    getUniformIndices, getActiveUniforms,
    texImage, compressedTexImage, copyTexImage2D, copyTexSubImage, texStorage, texParameter, getTexParameter,
    generateMipmap, samplerParameter, getSamplerParameter,
    renderbufferStorage, getRenderbufferParameter, framebufferRenderbuffer, framebufferTexture2D,
    framebufferTextureLayer, checkFramebufferStatus, getFramebufferAttachmentParameter, drawBuffers, readBuffer,
    blitFramebuffer, invalidateFramebuffer, getInternalformatParameter,
    readPixels, getParameter, getIndexedParameter, beginQuery, endQuery, getQuery, getQueryParameter,
    fenceSync, clientWaitSync, waitSync, getSyncParameter, transformFeedback, flush, finish, memory,
}

fn valid_name(name: &str, webgl2: bool) -> Result<(), u32> {
    if name.len() > if webgl2 { 1024 } else { 256 } {
        return Err(INVALID_VALUE);
    }
    if name.bytes().any(|c| !(c == b'\t' || c == b'\n' || c == b'\r' || (b' '..=b'~').contains(&c)) || matches!(c, b'"' | b'$' | b'\'' | b'@' | b'\\' | b'`')) {
        return Err(INVALID_VALUE);
    }
    Ok(())
}

fn reserved(name: &str) -> bool {
    name.starts_with("webgl_") || name.starts_with("_webgl_")
}

/// Bytes a client image of w×h×d pixels takes under these unpack (or pack) parameters, from its start; None on
/// overflow. (row_length, image_height, skip_pixels, skip_rows, skip_images, align).
fn image_bytes(bpp: i64, w: i64, h: i64, d: i64, p: (i64, i64, i64, i64, i64, i64)) -> Option<(i64, i64)> {
    let (row_length, image_height, skip_pixels, skip_rows, skip_images, align) = p;
    if w == 0 || h == 0 || d == 0 {
        return Some((0, 0));
    }
    let row_pixels = if row_length > 0 { row_length } else { w };
    let row = row_pixels.checked_mul(bpp)?.checked_add(align - 1)? / align * align;
    let rows = if image_height > 0 { image_height } else { h };
    let image = row.checked_mul(rows)?;
    let skip = skip_images.checked_mul(image)?.checked_add(skip_rows.checked_mul(row)?)?.checked_add(skip_pixels.checked_mul(bpp)?)?;
    let last = (d - 1).checked_mul(image)?.checked_add((h - 1).checked_mul(row)?)?.checked_add(w.checked_mul(bpp)?)?;
    Some((skip.checked_add(last)?, row))
}

fn view_elem(kind: u8) -> usize {
    match kind {
        0..=2 | 9 => 1,
        3 | 4 | 12 => 2,
        5..=7 => 4,
        _ => 8,
    }
}

/// Drawing modes (POINTS ... TRIANGLE_FAN).
fn mode_ok(mode: u32) -> bool {
    mode <= 6
}

fn index_bytes(ty: u32) -> Option<i64> {
    match ty {
        0x1401 => Some(1),
        0x1403 => Some(2),
        0x1405 => Some(4),
        _ => None,
    }
}

fn max_index(data: &[u8], ty: u32, restart: bool) -> i64 {
    let mut m: i64 = -1;
    match ty {
        0x1401 => {
            for &v in data {
                if !(restart && v == 0xFF) {
                    m = m.max(v as i64);
                }
            }
        }
        0x1403 => {
            for c in data.chunks_exact(2) {
                let v = u16::from_ne_bytes([c[0], c[1]]);
                if !(restart && v == 0xFFFF) {
                    m = m.max(v as i64);
                }
            }
        }
        _ => {
            for c in data.chunks_exact(4) {
                let v = u32::from_ne_bytes([c[0], c[1], c[2], c[3]]);
                if !(restart && v == 0xFFFF_FFFF) {
                    m = m.max(v as i64);
                }
            }
        }
    }
    m
}

impl Context {
    /// The context lost (the page asked, or the executor's device went): every object gone, calls do nothing but
    /// getError's one CONTEXT_LOST_WEBGL. Returns the bytes it held.
    pub fn lose(&mut self) -> i64 {
        if let Some(mut e) = self.exec.take() {
            e.lose();
        }
        self.lost = true;
        self.objects.clear();
        self.tombstones = 0;
        self.purge_at = PURGE_AT;
        self.errors.clear();
        self.lost_told = false;
        let held = self.bytes;
        self.bytes = 0;
        self.buffers.clear();
        self.vao = 0;
        self.default_vao = Vao::default();
        self.program = 0;
        self.draw_fb = 0;
        self.read_fb = 0;
        self.renderbuffer = 0;
        self.tf = 0;
        self.queries.clear();
        self.extensions.clear();
        held
    }

    /// The context made again over a new executor (restoreContext): its old objects stay invalid (names are never
    /// given twice), its state the initial one.
    pub fn restore(&mut self, exec: Box<dyn Executor>) {
        let next = self.next;
        let (w, h) = self.asked;
        *self = Context::new(self.version, self.attrs, exec, (w, h), self.max_pixels);
        self.next = next;
        self.restored = true;
    }

    /// Whether it was only made to look at the graphics card, as many a site does (Le Monde, YouTube, Reddit: a canvas of
    /// 300 by 150 in no page, for its name and its limits) and is kept for nothing: small, never seen, with next to nothing
    /// in it, not called for a while. It may be lost: a page that has a use for it after all is told, as by a browser with
    /// too many of them, and may have it made again, for good.
    pub fn is_a_probe(&self) -> bool {
        const PIXELS: i64 = 100_000;
        const BYTES: i64 = 1 << 20;
        const STILL: std::time::Duration = std::time::Duration::from_secs(3);
        !self.seen
            && !self.restored
            && self.width as i64 * self.height as i64 <= PIXELS
            && self.bytes < BYTES
            && self.used.elapsed() >= STILL
    }

    pub fn executor(&mut self) -> Option<&mut (dyn Executor + 'static)> {
        self.exec.as_deref_mut()
    }

    /// `Executor::rest`: its drawing buffer is kept when the page asked for that, or drew something not shown yet. Whether
    /// it was given back.
    pub fn rest(&mut self, last: bool) -> bool {
        let empty = !(self.attrs.preserve || self.dirty || self.shown);
        let Some(e) = self.exec.as_mut().and_then(|e| e.make_current().then_some(e)) else { return false };
        e.rest(empty, last);
        empty
    }
}

const OBJECT_BYTES: i64 = 256;
/// Tombstones held before a deletion looks for those nothing holds any more.
const PURGE_AT: usize = 64;
/// A deleted buffer or shader smaller than this waits for purge's next pass (others are looked at when deleted).
const SMALL_BYTES: i64 = 64 << 10;
/// Whether an antialiased drawing buffer's samples live in the GPU's tile memory (Apple's GPUs), not in memory.
const SAMPLES_IN_TILES: bool = cfg!(any(target_os = "ios", all(target_os = "macos", target_arch = "aarch64")));

impl Context {
    /// One call of the page. Errors become the context's (getError); a call that fails returns null.
    pub fn call(&mut self, op: Op, a: &Args, b: &mut Budget) -> Ret {
        if self.lost || self.exec.is_none() {
            return match op {
                Op::getError if !self.lost_told => {
                    self.lost_told = true;
                    Ret::Num(CONTEXT_LOST_WEBGL as f64)
                }
                Op::getError => Ret::Num(0.0),
                _ => Ret::Null,
            };
        }
        match self.run(op, a, b) {
            Ok(r) => r,
            Err(e) => {
                self.err(e);
                Ret::Null
            }
        }
    }

    /// Charges bytes to the page, purging deleted objects first when they would not fit.
    fn take(&mut self, b: &mut Budget, delta: i64) -> Result<(), u32> {
        if self.charge(b, delta) {
            return Ok(());
        }
        self.purge(b, true);
        if self.charge(b, delta) { Ok(()) } else { Err(OUT_OF_MEMORY) }
    }

    /// Forgets deleted objects nothing refers to any more (a vertex array, a framebuffer, a program), giving their
    /// bytes back: again while a pass forgot some (a deleted framebuffer forgotten lets its deleted texture go).
    fn purge(&mut self, b: &mut Budget, all: bool) {
        if self.tombstones == 0 || (!all && self.tombstones < self.purge_at) {
            return;
        }
        while self.tombstones > 0 && self.purge_once(b) {}
        // Those still held are not looked at again by each deletion (a pass costs every object).
        self.purge_at = (self.tombstones * 2).max(PURGE_AT);
    }

    /// Whether something still holds deleted object `id` (its bindings went with the deletion): a framebuffer its
    /// texture or renderbuffer, a vertex array, a transform feedback or a uniform block binding its buffer, a program
    /// its shader, the context its program in use. Nothing holds the other kinds.
    fn held(&self, id: u32, kind: Kind) -> bool {
        let in_vao = |v: &Vao| v.element == id || v.attribs.iter().any(|at| at.buffer == id);
        match kind {
            Kind::Program => self.program == id,
            Kind::Buffer => {
                in_vao(&self.default_vao)
                    || self.default_tf.buffers.iter().any(|x| x.0 == id)
                    || self.uniform_bindings.iter().any(|x| x.0 == id)
                    || self.objects.values().any(|o| match &o.data {
                        Data::VertexArray(v) => in_vao(v),
                        Data::TransformFeedback(t) => t.buffers.iter().any(|x| x.0 == id),
                        _ => false,
                    })
            }
            Kind::Texture | Kind::Renderbuffer => self.objects.values().any(|o| match &o.data {
                Data::Framebuffer(f) => f.attachments.iter().any(|(_, at)| match at {
                    AttachRef::Texture { id: t, .. } => *t == id,
                    AttachRef::Renderbuffer(r) => *r == id,
                }),
                _ => false,
            }),
            Kind::VertexShader | Kind::FragmentShader => self.objects.values().any(|o| matches!(&o.data, Data::Program(p) if p.shaders.contains(&id))),
            _ => false,
        }
    }

    /// Whether the context uses object `id`: it is bound, or something that is there holds it. (A program in use and the
    /// shaders of one are as good deleted, as WebGL keeps them.)
    fn in_use(&self, id: u32, kind: Kind) -> bool {
        match kind {
            Kind::Program | Kind::VertexShader | Kind::FragmentShader | Kind::Sync => false,
            Kind::Texture => self.units.iter().any(|u| [u.t2d, u.cube, u.t3d, u.t2da].contains(&id)) || self.held(id, kind),
            Kind::Buffer => self.buffers.values().any(|b| *b == id) || self.held(id, kind),
            Kind::Renderbuffer => self.renderbuffer == id || self.held(id, kind),
            Kind::Framebuffer => self.draw_fb == id || self.read_fb == id,
            Kind::VertexArray => self.vao == id,
            Kind::Sampler => self.units.iter().any(|u| u.sampler == id),
            Kind::TransformFeedback => self.tf == id,
            Kind::Query => self.queries.values().any(|q| *q == id),
        }
    }

    /// Deleted object `id` forgotten at once when nothing holds it, its bytes given back to the page (the executor
    /// freed it when it was deleted, or frees it now that nothing holds it); then the deleted ones it alone held (a
    /// framebuffer's texture, a vertex array's buffer, a program's shader).
    fn forget_unheld(&mut self, id: u32, b: &mut Budget) {
        let mut next = vec![id];
        while let Some(id) = next.pop() {
            let Some(o) = self.objects.get(&id) else { continue };
            if !o.deleted || self.held(id, o.kind) {
                continue;
            }
            let Some(o) = self.objects.remove(&id) else { continue };
            b.used -= o.bytes;
            self.bytes -= o.bytes;
            self.tombstones -= 1;
            self.free_shader(&o);
            match &o.data {
                Data::Framebuffer(f) => next.extend(f.attachments.iter().map(|(_, at)| match at {
                    AttachRef::Texture { id, .. } => *id,
                    AttachRef::Renderbuffer(r) => *r,
                })),
                Data::VertexArray(v) => {
                    next.push(v.element);
                    next.extend(v.attribs.iter().map(|at| at.buffer));
                }
                Data::Program(p) => next.extend(p.shaders.iter().copied()),
                Data::TransformFeedback(t) => next.extend(t.buffers.iter().map(|x| x.0)),
                _ => {}
            }
        }
    }

    /// One pass of purge: whether it forgot an object.
    fn purge_once(&mut self, b: &mut Budget) -> bool {
        let mut used = std::collections::HashSet::new();
        let note = |v: &Vao, used: &mut std::collections::HashSet<u32>| {
            used.insert(v.element);
            for at in &v.attribs {
                used.insert(at.buffer);
            }
        };
        note(&self.default_vao, &mut used);
        for o in self.objects.values() {
            match &o.data {
                Data::VertexArray(v) => note(v, &mut used),
                Data::Framebuffer(f) => {
                    for (_, at) in &f.attachments {
                        used.insert(match at {
                            AttachRef::Texture { id, .. } => *id,
                            AttachRef::Renderbuffer(id) => *id,
                        });
                    }
                }
                Data::Program(p) => used.extend(p.shaders.iter().copied()),
                Data::TransformFeedback(t) => used.extend(t.buffers.iter().map(|x| x.0)),
                _ => {}
            }
        }
        used.extend(self.default_tf.buffers.iter().map(|x| x.0));
        used.extend(self.uniform_bindings.iter().map(|x| x.0));
        used.insert(self.program);
        let gone: Vec<u32> = self.objects.iter().filter(|(id, o)| o.deleted && !used.contains(id)).map(|(id, _)| *id).collect();
        let forgot = !gone.is_empty();
        for id in gone {
            if let Some(o) = self.objects.remove(&id) {
                b.used -= o.bytes;
                self.bytes -= o.bytes;
                self.tombstones -= 1;
                self.free_shader(&o);
            }
        }
        forgot
    }

    /// A deleted shader the context forgets, freed by the executor now (see `delete`).
    fn free_shader(&mut self, o: &Obj) {
        if matches!(o.kind, Kind::VertexShader | Kind::FragmentShader)
            && let Some(e) = self.exec.as_deref_mut()
        {
            e.delete(o.kind, o.name);
        }
    }

    fn run(&mut self, op: Op, a: &Args, b: &mut Budget) -> Result<Ret, u32> {
        use Op::*;
        let w2 = self.version == 2;
        Ok(match op {
            getError => {
                if !self.errors.is_empty() {
                    return Ok(Ret::Num(self.errors.remove(0) as f64));
                }
                Ret::Num(self.exec().error() as f64)
            }
            attributes => {
                let t = self.attrs;
                Ret::Nums(vec![t.alpha as u8 as f64, t.depth as u8 as f64, t.stencil as u8 as f64, t.antialias as u8 as f64, t.premultiplied as u8 as f64, t.preserve as u8 as f64])
            }
            drawingSize => Ret::Nums(vec![self.width as f64, self.height as f64]),
            extensions => Ret::List(self.available.iter().map(|s| Ret::Str((*s).to_string())).collect()),
            enableExtension => {
                let name = a.s(0);
                let Some(&n) = self.available.iter().find(|e| e.eq_ignore_ascii_case(name)) else { return Ok(Ret::Null) };
                if !self.ext(n) {
                    if !self.exec().enable_extension(n) {
                        return Ok(Ret::Null);
                    }
                    self.extensions.push(n);
                }
                Ret::Str(n.to_string())
            }
            memory => Ret::Num(self.memory() as f64),
            createObject => {
                let kind = kind_of(a.u(0)).ok_or(INVALID_ENUM)?;
                if kind == Kind::Sync || self.next >= u32::MAX - 1 {
                    return Ok(Ret::Null);
                }
                self.take(b, OBJECT_BYTES)?;
                let name = self.exec().create(kind);
                if name == 0 {
                    self.charge(b, -OBJECT_BYTES);
                    return Ok(Ret::Null);
                }
                let data = match kind {
                    Kind::Buffer => Data::Buffer(BufferObj::default()),
                    Kind::Texture => Data::Texture(TexObj { max_level: 1000, min_filter: 0x2702, ..Default::default() }),
                    Kind::Renderbuffer => Data::Renderbuffer(RbObj::default()),
                    Kind::Framebuffer => Data::Framebuffer(FbObj::default()),
                    Kind::Program => Data::Program(Box::default()),
                    Kind::VertexShader | Kind::FragmentShader => Data::Shader(Box::new(ShaderObj { vertex: kind == Kind::VertexShader, ..Default::default() })),
                    Kind::VertexArray => Data::VertexArray(Box::default()),
                    Kind::Sampler => Data::Sampler,
                    Kind::Query => Data::Query(0),
                    Kind::TransformFeedback => Data::TransformFeedback(TfObj { buffers: vec![(0, 0, 0); self.limits.tf_separate], ..Default::default() }),
                    Kind::Sync => Data::Sync,
                };
                let id = self.next;
                self.next += 1;
                self.objects.insert(id, Obj { kind, name, deleted: false, bound: matches!(kind, Kind::Program | Kind::VertexShader | Kind::FragmentShader | Kind::Sampler | Kind::Sync), bytes: OBJECT_BYTES, data });
                Ret::Num(id as f64)
            }
            deleteObject => {
                let kind = kind_of(a.u(0)).ok_or(INVALID_ENUM)?;
                // (1: the page names it no more, nothing says it is to go: false where something still uses it.)
                if a.u(2) == 1 && self.in_use(a.u(1), kind) {
                    return Ok(Ret::Bool(false));
                }
                self.delete(kind, a.u(1), b)?;
                Ret::Undefined
            }
            isObject => {
                let kind = kind_of(a.u(0)).ok_or(INVALID_ENUM)?;
                Ret::Bool(match self.objects.get(&a.u(1)) {
                    Some(o) => same_kind(o.kind, kind) && !o.deleted && o.bound,
                    None => false,
                })
            }

            // Bindings.
            bindBuffer => {
                let (target, id) = (a.u(0), a.u(1));
                if !self.buffer_target_ok(target) {
                    return Err(INVALID_ENUM);
                }
                self.bind_buffer_kind(target, id)?;
                let name = self.name_of(id);
                if target == ELEMENT_ARRAY_BUFFER {
                    self.vao_mut().element = id;
                } else {
                    self.buffers.insert(target, id);
                }
                self.exec().bind(Bind::Buffer(target, name));
                Ret::Undefined
            }
            bindBufferBase | bindBufferRange => {
                let (target, index, id) = (a.u(0), a.u(1) as usize, a.u(2));
                let (offset, sz) = if op == bindBufferRange { (a.l(3), a.l(4)) } else { (0, -1) };
                let limit = match target {
                    UNIFORM_BUFFER => self.limits.uniform_bindings,
                    TRANSFORM_FEEDBACK_BUFFER => self.limits.tf_separate,
                    _ => return Err(INVALID_ENUM),
                };
                if index >= limit {
                    return Err(INVALID_VALUE);
                }
                if op == bindBufferRange && id != 0 {
                    if offset < 0 || sz <= 0 {
                        return Err(INVALID_VALUE);
                    }
                    if target == UNIFORM_BUFFER && offset % self.limits.uniform_alignment != 0 || target == TRANSFORM_FEEDBACK_BUFFER && (offset % 4 != 0 || sz % 4 != 0) {
                        return Err(INVALID_VALUE);
                    }
                }
                if target == TRANSFORM_FEEDBACK_BUFFER && self.tf_obj().active {
                    return Err(INVALID_OPERATION);
                }
                self.bind_buffer_kind(target, id)?;
                let name = self.name_of(id);
                self.buffers.insert(target, id);
                if target == UNIFORM_BUFFER {
                    self.uniform_bindings[index] = (id, offset, sz);
                } else {
                    self.tf_mut().buffers[index] = (id, offset, sz);
                }
                self.exec().bind(Bind::BufferRange(target, index as u32, name, offset, sz));
                Ret::Undefined
            }
            bindFramebuffer => {
                let (target, id) = (a.u(0), a.u(1));
                self.fb_target(target).ok_or(INVALID_ENUM)?;
                self.object(id, Kind::Framebuffer)?;
                if let Some(o) = self.objects.get_mut(&id) {
                    o.bound = true;
                }
                if target != READ_FRAMEBUFFER {
                    self.draw_fb = id;
                }
                if target != DRAW_FRAMEBUFFER {
                    self.read_fb = id;
                }
                let name = self.name_of(id);
                self.exec().bind(Bind::Framebuffer(target, name));
                Ret::Undefined
            }
            bindRenderbuffer => {
                let (target, id) = (a.u(0), a.u(1));
                if target != RENDERBUFFER {
                    return Err(INVALID_ENUM);
                }
                self.object(id, Kind::Renderbuffer)?;
                if let Some(o) = self.objects.get_mut(&id) {
                    o.bound = true;
                }
                self.renderbuffer = id;
                let name = self.name_of(id);
                self.exec().bind(Bind::Renderbuffer(name));
                Ret::Undefined
            }
            bindTexture => {
                let (target, id) = (a.u(0), a.u(1));
                if !self.texture_target_ok(target) {
                    return Err(INVALID_ENUM);
                }
                self.object(id, Kind::Texture)?;
                if let Some(Obj { data: Data::Texture(t), bound, .. }) = self.objects.get_mut(&id) {
                    if t.target != 0 && t.target != target {
                        return Err(INVALID_OPERATION);
                    }
                    t.target = target;
                    *bound = true;
                }
                let unit = self.active_unit;
                *Self::unit_slot(&mut self.units[unit as usize], target) = id;
                let name = self.name_of(id);
                self.exec().bind(Bind::Texture(unit, target, name));
                Ret::Undefined
            }
            bindVertexArray => {
                let id = a.u(0);
                self.object(id, Kind::VertexArray)?;
                if let Some(o) = self.objects.get_mut(&id) {
                    o.bound = true;
                }
                self.vao = id;
                let name = self.name_of(id);
                self.exec().bind(Bind::VertexArray(name));
                Ret::Undefined
            }
            bindSampler => {
                let (unit, id) = (a.u(0), a.u(1));
                if unit as usize >= self.units.len() {
                    return Err(INVALID_VALUE);
                }
                self.object(id, Kind::Sampler)?;
                self.units[unit as usize].sampler = id;
                let name = self.name_of(id);
                self.exec().bind(Bind::Sampler(unit, name));
                Ret::Undefined
            }
            bindTransformFeedback => {
                let (target, id) = (a.u(0), a.u(1));
                if target != 0x8E22 {
                    return Err(INVALID_ENUM);
                }
                self.object(id, Kind::TransformFeedback)?;
                let t = self.tf_obj();
                if t.active && !t.paused {
                    return Err(INVALID_OPERATION);
                }
                if let Some(o) = self.objects.get_mut(&id) {
                    o.bound = true;
                }
                self.tf = id;
                let name = self.name_of(id);
                self.exec().bind(Bind::TransformFeedback(name));
                Ret::Undefined
            }
            useProgram => {
                let id = a.u(0);
                if let Some(o) = self.object(id, Kind::Program)?
                    && let Data::Program(p) = &o.data
                    && !p.linked
                {
                    return Err(INVALID_OPERATION);
                }
                let t = self.tf_obj();
                if t.active && !t.paused {
                    return Err(INVALID_OPERATION);
                }
                let old = std::mem::replace(&mut self.program, id);
                let name = self.name_of(id);
                self.exec().bind(Bind::Program(name));
                if old != id {
                    self.forget_unheld(old, b);
                }
                Ret::Undefined
            }
            activeTexture => {
                let unit = a.u(0).wrapping_sub(0x84C0);
                if unit as usize >= self.units.len() {
                    return Err(INVALID_ENUM);
                }
                self.active_unit = unit;
                // The executor binds textures by unit: nothing to tell it.
                Ret::Undefined
            }

            // Buffers.
            bufferData => {
                let (target, usage) = (a.u(0), a.u(2));
                if !self.buffer_target_ok(target) {
                    return Err(INVALID_ENUM);
                }
                let usage_ok = matches!(usage, 0x88E0 | 0x88E4 | 0x88E8) || w2 && matches!(usage, 0x88E1 | 0x88E2 | 0x88E5 | 0x88E6 | 0x88E9 | 0x88EA);
                if !usage_ok {
                    return Err(INVALID_ENUM);
                }
                let id = self.bound_buffer(target);
                if id == 0 {
                    return Err(INVALID_OPERATION);
                }
                let data = if a.none(3) {
                    let n = a.l(1);
                    if n < 0 {
                        return Err(INVALID_VALUE);
                    }
                    None
                } else {
                    Some(Self::source(a, 3, 4, 5, 6)?)
                };
                let size = data.map_or(a.l(1), |d| d.len() as i64);
                if size > i32::MAX as i64 {
                    return Err(OUT_OF_MEMORY);
                }
                let (old, element) = match self.objects.get(&id).map(|o| &o.data) {
                    Some(Data::Buffer(bo)) => (bo.size + bo.shadow.len() as i64, bo.element == Some(true)),
                    _ => return Err(INVALID_OPERATION),
                };
                let new = size + if element { size } else { 0 };
                self.take(b, new - old)?;
                self.exec().buffer_data(target, size as usize, data, usage);
                if let Some(Obj { data: Data::Buffer(bo), bytes, .. }) = self.objects.get_mut(&id) {
                    *bytes += new - old;
                    bo.size = size;
                    bo.usage = usage;
                    bo.max_cache.clear();
                    if element {
                        bo.shadow.clear();
                        match data {
                            Some(d) => bo.shadow.extend_from_slice(d),
                            None => bo.shadow.resize(size as usize, 0),
                        }
                    }
                }
                Ret::Undefined
            }
            bufferSubData => {
                let (target, dst) = (a.u(0), a.l(1));
                if !self.buffer_target_ok(target) {
                    return Err(INVALID_ENUM);
                }
                let id = self.bound_buffer(target);
                if id == 0 {
                    return Err(INVALID_OPERATION);
                }
                if dst < 0 || a.none(2) {
                    return Err(INVALID_VALUE);
                }
                let data = Self::source(a, 2, 3, 4, 5)?;
                let Some(Obj { data: Data::Buffer(bo), .. }) = self.objects.get(&id) else { return Err(INVALID_OPERATION) };
                if dst + data.len() as i64 > bo.size {
                    return Err(INVALID_VALUE);
                }
                if data.is_empty() {
                    return Ok(Ret::Undefined);
                }
                self.exec().buffer_sub_data(target, dst as usize, data);
                if let Some(Obj { data: Data::Buffer(bo), .. }) = self.objects.get_mut(&id)
                    && bo.element == Some(true)
                {
                    bo.shadow[dst as usize..dst as usize + data.len()].copy_from_slice(data);
                    bo.max_cache.clear();
                }
                Ret::Undefined
            }
            copyBufferSubData => {
                let (rt, wt, ro, wo, n) = (a.u(0), a.u(1), a.l(2), a.l(3), a.l(4));
                if !self.buffer_target_ok(rt) || !self.buffer_target_ok(wt) {
                    return Err(INVALID_ENUM);
                }
                let (r, w) = (self.bound_buffer(rt), self.bound_buffer(wt));
                if r == 0 || w == 0 {
                    return Err(INVALID_OPERATION);
                }
                if ro < 0 || wo < 0 || n < 0 {
                    return Err(INVALID_VALUE);
                }
                let info = |id| match self.objects.get(&id).map(|o| &o.data) {
                    Some(Data::Buffer(bo)) => (bo.size, bo.element == Some(true)),
                    _ => (0, false),
                };
                let ((rs, re), (ws, we)) = (info(r), info(w));
                if ro + n > rs || wo + n > ws || r == w && (ro - wo).abs() < n {
                    return Err(INVALID_VALUE);
                }
                if re != we {
                    return Err(INVALID_OPERATION);
                }
                self.exec().copy_buffer(rt, wt, ro, wo, n);
                if we && n > 0 {
                    let src = match self.objects.get(&r).map(|o| &o.data) {
                        Some(Data::Buffer(bo)) => bo.shadow[ro as usize..(ro + n) as usize].to_vec(),
                        _ => Vec::new(),
                    };
                    if let Some(Obj { data: Data::Buffer(bo), .. }) = self.objects.get_mut(&w) {
                        bo.shadow[wo as usize..(wo + n) as usize].copy_from_slice(&src);
                        bo.max_cache.clear();
                    }
                }
                Ret::Undefined
            }
            getBufferSubData => {
                let (target, src) = (a.u(0), a.l(1));
                if !self.buffer_target_ok(target) {
                    return Err(INVALID_ENUM);
                }
                let id = self.bound_buffer(target);
                if id == 0 || self.tf_obj().active && target == TRANSFORM_FEEDBACK_BUFFER {
                    return Err(INVALID_OPERATION);
                }
                let Some(out) = a.bytes_mut(2) else { return Err(INVALID_VALUE) };
                let elem = a.l(3).max(1);
                let (off, len) = (a.l(4).saturating_mul(elem), a.l(5).saturating_mul(elem));
                if src < 0 || off < 0 || off > out.len() as i64 {
                    return Err(INVALID_VALUE);
                }
                let len = if len == 0 { out.len() as i64 - off } else { len };
                if off + len > out.len() as i64 {
                    return Err(INVALID_VALUE);
                }
                let size = match self.objects.get(&id).map(|o| &o.data) {
                    Some(Data::Buffer(bo)) => bo.size,
                    _ => 0,
                };
                if src + len > size {
                    return Err(INVALID_VALUE);
                }
                if len > 0 {
                    let dst = &mut out[off as usize..(off + len) as usize];
                    if !self.exec().get_buffer(target, src, dst) {
                        return Err(INVALID_OPERATION);
                    }
                }
                Ret::Undefined
            }
            getBufferParameter => {
                let (target, pname) = (a.u(0), a.u(1));
                if !self.buffer_target_ok(target) {
                    return Err(INVALID_ENUM);
                }
                let id = self.bound_buffer(target);
                let Some(Obj { data: Data::Buffer(bo), .. }) = self.objects.get(&id) else { return Err(INVALID_OPERATION) };
                match pname {
                    0x8764 => Ret::Num(bo.size as f64),
                    0x8765 => Ret::Num(if bo.usage == 0 { 0x88E4 } else { bo.usage } as f64),
                    _ => return Err(INVALID_ENUM),
                }
            }
            _ => return self.run_state(op, a, b),
        })
    }

    /// The bytes of a source view (bufferData, bufferSubData: elements of `elem` bytes from `offset`, `length` of
    /// them or the rest).
    fn source<'a>(a: &'a Args, view: usize, elem: usize, offset: usize, length: usize) -> Result<&'a [u8], u32> {
        let bytes = a.bytes(view).ok_or(INVALID_VALUE)?;
        let e = a.l(elem).max(1);
        let off = a.l(offset).checked_mul(e).ok_or(INVALID_VALUE)?;
        let len = a.l(length).checked_mul(e).ok_or(INVALID_VALUE)?;
        if off < 0 || len < 0 || off > bytes.len() as i64 {
            return Err(INVALID_VALUE);
        }
        let end = if len == 0 { bytes.len() as i64 } else { off.checked_add(len).ok_or(INVALID_VALUE)? };
        if end > bytes.len() as i64 {
            return Err(INVALID_VALUE);
        }
        Ok(&bytes[off as usize..end as usize])
    }

    /// WebGL's rule on buffers: one bound as ELEMENT_ARRAY_BUFFER is an index buffer for good, any other a data
    /// buffer (COPY_READ/WRITE take both).
    fn bind_buffer_kind(&mut self, target: u32, id: u32) -> Result<(), u32> {
        if id == 0 {
            return Ok(());
        }
        self.object(id, Kind::Buffer)?;
        let copy = matches!(target, COPY_READ_BUFFER | COPY_WRITE_BUFFER);
        let mut fetch = 0;
        if let Some(Obj { data: Data::Buffer(bo), bound, .. }) = self.objects.get_mut(&id) {
            *bound = true;
            match bo.element {
                Some(true) if !copy && target != ELEMENT_ARRAY_BUFFER => return Err(INVALID_OPERATION),
                Some(false) if target == ELEMENT_ARRAY_BUFFER => return Err(INVALID_OPERATION),
                None if !copy => {
                    bo.element = Some(target == ELEMENT_ARRAY_BUFFER);
                    if target == ELEMENT_ARRAY_BUFFER && bo.size > 0 {
                        fetch = bo.size;
                    }
                }
                _ => {}
            }
        }
        if fetch > 0 {
            // Its bytes came through a COPY target before: read once for the shadow (counted).
            let mut shadow = vec![0u8; fetch as usize];
            let name = self.name_of(id);
            let prev = self.buffers.get(&COPY_READ_BUFFER).copied().unwrap_or(0);
            let prev_name = self.name_of(prev);
            let e = self.exec();
            e.bind(Bind::Buffer(COPY_READ_BUFFER, name));
            e.get_buffer(COPY_READ_BUFFER, 0, &mut shadow);
            e.bind(Bind::Buffer(COPY_READ_BUFFER, prev_name));
            self.bytes += fetch;
            if let Some(Obj { data: Data::Buffer(bo), bytes, .. }) = self.objects.get_mut(&id) {
                bo.shadow = shadow;
                *bytes += fetch;
            }
        }
        Ok(())
    }

    fn delete(&mut self, kind: Kind, id: u32, b: &mut Budget) -> Result<(), u32> {
        if id == 0 {
            return Ok(());
        }
        match self.objects.get(&id) {
            Some(o) if same_kind(o.kind, kind) => {
                if o.deleted {
                    return Ok(());
                }
            }
            _ => return Err(INVALID_OPERATION),
        }
        let name = self.name_of(id);
        let kind = self.objects[&id].kind;
        match kind {
            Kind::Buffer => {
                self.buffers.retain(|_, v| *v != id);
                for u in self.uniform_bindings.iter_mut() {
                    if u.0 == id {
                        *u = (0, 0, 0);
                    }
                }
                let v = self.vao_mut();
                if v.element == id {
                    v.element = 0;
                }
                for at in v.attribs.iter_mut() {
                    if at.buffer == id {
                        at.buffer = 0;
                    }
                }
                for t in self.tf_mut().buffers.iter_mut() {
                    if t.0 == id {
                        *t = (0, 0, 0);
                    }
                }
            }
            Kind::Texture => {
                for u in self.units.iter_mut() {
                    for slot in [&mut u.t2d, &mut u.cube, &mut u.t3d, &mut u.t2da] {
                        if *slot == id {
                            *slot = 0;
                        }
                    }
                }
                self.detach_current(id);
            }
            Kind::Renderbuffer => {
                if self.renderbuffer == id {
                    self.renderbuffer = 0;
                }
                self.detach_current(id);
            }
            Kind::Framebuffer => {}
            Kind::VertexArray => {
                if self.vao == id {
                    self.vao = 0;
                }
            }
            Kind::Sampler => {
                for u in self.units.iter_mut() {
                    if u.sampler == id {
                        u.sampler = 0;
                    }
                }
            }
            Kind::TransformFeedback => {
                if let Some(Obj { data: Data::TransformFeedback(t), .. }) = self.objects.get(&id)
                    && t.active
                {
                    return Err(INVALID_OPERATION);
                }
                if self.tf == id {
                    self.tf = 0;
                }
            }
            Kind::Query => {
                self.queries.retain(|_, v| *v != id);
            }
            _ => {}
        }
        // (A shader is freed by the executor only once the context forgets it: the executor attaches a program's
        // shaders for its link only, so one deleted while a program still has it must stay for that program's next
        // link, as WebGL keeps it.)
        if !matches!(kind, Kind::VertexShader | Kind::FragmentShader) {
            self.exec().delete(kind, name);
        }
        if kind == Kind::Framebuffer {
            // The executor's framebuffer 0 is the drawing buffer: bound again where the deleted one was.
            if self.draw_fb == id {
                self.draw_fb = 0;
                let target = if w2_target(self.version) { DRAW_FRAMEBUFFER } else { FRAMEBUFFER };
                self.exec().bind(Bind::Framebuffer(target, 0));
            }
            if self.read_fb == id {
                self.read_fb = 0;
                if self.version == 2 {
                    self.exec().bind(Bind::Framebuffer(READ_FRAMEBUFFER, 0));
                }
            }
        }
        if kind == Kind::VertexArray && self.vao == 0 {
            self.exec().bind(Bind::VertexArray(0));
        }
        // Kept (a tombstone) while something still holds it (a vertex array its buffer, a framebuffer its texture),
        // forgotten at once otherwise: its bytes back to the page now. Small buffers and shaders (looking costs every
        // object, and a page deletes them by thousands) wait for the next pass of purge.
        let o = self.objects.get_mut(&id).expect("checked above");
        o.deleted = true;
        let small = matches!(kind, Kind::Buffer | Kind::VertexShader | Kind::FragmentShader) && o.bytes < SMALL_BYTES;
        self.tombstones += 1;
        if !small {
            self.forget_unheld(id, b);
        }
        self.purge(b, false);
        Ok(())
    }

    /// A texture or renderbuffer deleted: detached from the bound framebuffers (GL ES's rule).
    fn detach_current(&mut self, id: u32) {
        for fb in [self.draw_fb, self.read_fb] {
            if let Some(Obj { data: Data::Framebuffer(f), .. }) = self.objects.get_mut(&fb) {
                f.attachments.retain(|(_, at)| match at {
                    AttachRef::Texture { id: t, .. } => *t != id,
                    AttachRef::Renderbuffer(r) => *r != id,
                });
            }
        }
    }
}

/// getParameter's names (WebGL 1.0 §5.14.3, WebGL 2.0 §3.7.2, the extensions offered) not answered by the front end.
fn known_parameter(pname: u32, w2: bool) -> bool {
    const ONE: &[u32] = &[
        0x846E, 0x846D, 0x0D55, 0x0BE2, 0x8005, 0x80CA, 0x80C8, 0x883D, 0x8009, 0x80CB, 0x80C9, 0x0D54, 0x0C22, 0x0C23,
        0x0B44, 0x0B45, 0x0D56, 0x0B73, 0x0B74, 0x0B70, 0x0B71, 0x0B72, 0x0BD0, 0x0B46, 0x8192, 0x0D53, 0x8B9B, 0x8B9A,
        0x0B21, 0x8B4D, 0x851C, 0x8DFD, 0x84E8, 0x8872, 0x0D33, 0x8DFC, 0x8869, 0x8B4C, 0x8DFB, 0x0D3A, 0x8038, 0x8037,
        0x2A00, 0x0D52, 0x809E, 0x80A8, 0x80A0, 0x80AB, 0x80AA, 0x80A9, 0x0C10, 0x0C11, 0x8801, 0x8800, 0x8802, 0x8803,
        0x0D57, 0x0B91, 0x0B94, 0x0B92, 0x0B95, 0x0B96, 0x0B90, 0x0D50, 0x0BA2,
        0x84FF, 0x8B8B, 0x8CDF, 0x8824, // with their extensions (checked before)
    ];
    const TWO: &[u32] = &[
        0x0C02, 0x8073, 0x88FF, 0x8A33, 0x8A2E, 0x8A31, 0x80E9, 0x80E8, 0x9125, 0x8A2D, 0x8B49, 0x8905, 0x8D57, 0x9111,
        0x84FD, 0x8C8A, 0x8C8B, 0x8C80, 0x8A30, 0x8A2F, 0x8B4B, 0x9122, 0x8A2B, 0x8B4A, 0x8904, 0x8C89, 0x8E24, 0x8E23,
        0x8A34, 0x8D6B,
    ];
    ONE.contains(&pname) || (0x8825..=0x8834).contains(&pname) || (w2 && TWO.contains(&pname))
}

fn w2_target(version: u8) -> bool {
    version == 2
}

fn factor_ok(f: u32, w2: bool, dst: bool) -> bool {
    matches!(f, 0 | 1 | 0x0300..=0x0307 | 0x8001..=0x8004) || f == 0x0308 && (!dst || w2)
}

impl Context {
    fn run_state(&mut self, op: Op, a: &Args, b: &mut Budget) -> Result<Ret, u32> {
        use Op::*;
        let w2 = self.version == 2;
        let face = |f: u32| -> Result<u32, u32> { if matches!(f, 0x0404 | 0x0405 | 0x0408) { Ok(f) } else { Err(INVALID_ENUM) } };
        let state = match op {
            enable | disable => {
                let cap = a.u(0);
                let ok = matches!(cap, 0x0BE2 | 0x0B44 | 0x0B71 | 0x0BD0 | 0x8037 | 0x809E | 0x80A0 | 0x0C11 | 0x0B90) || w2 && cap == 0x8C89;
                if !ok {
                    return Err(INVALID_ENUM);
                }
                self.caps.insert(cap, op == enable);
                State::Enable(cap, op == enable)
            }
            isEnabled => {
                let cap = a.u(0);
                let ok = matches!(cap, 0x0BE2 | 0x0B44 | 0x0B71 | 0x0BD0 | 0x8037 | 0x809E | 0x80A0 | 0x0C11 | 0x0B90) || w2 && cap == 0x8C89;
                if !ok {
                    return Err(INVALID_ENUM);
                }
                return Ok(Ret::Bool(self.caps.get(&cap).copied().unwrap_or(false)));
            }
            blendColor => State::BlendColor([a.f(0), a.f(1), a.f(2), a.f(3)]),
            blendEquationSeparate => {
                let ok = |m: u32| matches!(m, 0x8006 | 0x800A | 0x800B) || matches!(m, 0x8007 | 0x8008) && (w2 || self.ext("EXT_blend_minmax"));
                if !ok(a.u(0)) || !ok(a.u(1)) {
                    return Err(INVALID_ENUM);
                }
                State::BlendEquation(a.u(0), a.u(1))
            }
            blendFuncSeparate => {
                let (sr, dr, sa, da) = (a.u(0), a.u(1), a.u(2), a.u(3));
                if !factor_ok(sr, w2, false) || !factor_ok(dr, w2, true) || !factor_ok(sa, w2, false) || !factor_ok(da, w2, true) {
                    return Err(INVALID_ENUM);
                }
                // CONSTANT_COLOR with CONSTANT_ALPHA (either way round) is refused.
                let cc = |f: u32| f == 0x8001 || f == 0x8002;
                let ca = |f: u32| f == 0x8003 || f == 0x8004;
                if cc(sr) && ca(dr) || ca(sr) && cc(dr) {
                    return Err(INVALID_OPERATION);
                }
                State::BlendFunc(sr, dr, sa, da)
            }
            colorMask => State::ColorMask([a.b(0), a.b(1), a.b(2), a.b(3)]),
            cullFace => State::CullFace(face(a.u(0))?),
            depthFunc => {
                if !(0x0200..=0x0207).contains(&a.u(0)) {
                    return Err(INVALID_ENUM);
                }
                State::DepthFunc(a.u(0))
            }
            depthMask => State::DepthMask(a.b(0)),
            depthRange => {
                if a.f(0) > a.f(1) {
                    return Err(INVALID_OPERATION);
                }
                State::DepthRange(a.f(0).clamp(0.0, 1.0), a.f(1).clamp(0.0, 1.0))
            }
            frontFace => {
                if !matches!(a.u(0), 0x0900 | 0x0901) {
                    return Err(INVALID_ENUM);
                }
                State::FrontFace(a.u(0))
            }
            lineWidth => {
                let w = a.f(0);
                if w.is_nan() {
                    return Ok(Ret::Undefined);
                }
                if w <= 0.0 {
                    return Err(INVALID_VALUE);
                }
                State::LineWidth(w)
            }
            polygonOffset => State::PolygonOffset(a.f(0), a.f(1)),
            sampleCoverage => State::SampleCoverage(a.f(0).clamp(0.0, 1.0), a.b(1)),
            scissor | viewport => {
                let (x, y, w, h) = (a.i(0), a.i(1), a.i(2), a.i(3));
                if w < 0 || h < 0 {
                    return Err(INVALID_VALUE);
                }
                if op == scissor {
                    State::Scissor([x, y, w, h])
                } else {
                    State::Viewport([x, y, w.min(self.limits.viewport[0]), h.min(self.limits.viewport[1])])
                }
            }
            stencilFuncSeparate => {
                let (f, func, r, m) = (face(a.u(0))?, a.u(1), a.i(2), a.u(3));
                if !(0x0200..=0x0207).contains(&func) {
                    return Err(INVALID_ENUM);
                }
                for (i, side) in [0x0404, 0x0405].iter().enumerate() {
                    if f == *side || f == 0x0408 {
                        self.stencil[i].0 = r;
                        self.stencil[i].1 = m;
                    }
                }
                State::StencilFunc(f, func, r, m)
            }
            stencilMaskSeparate => {
                let (f, m) = (face(a.u(0))?, a.u(1));
                for (i, side) in [0x0404, 0x0405].iter().enumerate() {
                    if f == *side || f == 0x0408 {
                        self.stencil[i].2 = m;
                    }
                }
                State::StencilMask(f, m)
            }
            stencilOpSeparate => {
                let ok = |o: u32| matches!(o, 0 | 0x1E00 | 0x1E01 | 0x1E02 | 0x1E03 | 0x150A | 0x8507 | 0x8508);
                if !ok(a.u(1)) || !ok(a.u(2)) || !ok(a.u(3)) {
                    return Err(INVALID_ENUM);
                }
                State::StencilOp(face(a.u(0))?, a.u(1), a.u(2), a.u(3))
            }
            hint => {
                let (t, m) = (a.u(0), a.u(1));
                let target_ok = t == 0x8192 || t == 0x8B8B && (w2 || self.ext("OES_standard_derivatives"));
                if !target_ok || !matches!(m, 0x1100..=0x1102) {
                    return Err(INVALID_ENUM);
                }
                State::Hint(t, m)
            }
            clearColor => State::ClearColor([a.f(0), a.f(1), a.f(2), a.f(3)]),
            clearDepth => State::ClearDepth(a.f(0).clamp(0.0, 1.0)),
            clearStencil => State::ClearStencil(a.i(0)),
            pixelStorei => {
                let (p, v) = (a.u(0), a.i(1));
                let px = &mut self.pixels;
                match p {
                    0x9240 => px.flip_y = v != 0,
                    0x9241 => px.premultiply = v != 0,
                    0x9243 => {
                        if v != 0 && v as u32 != 0x9244 {
                            return Err(INVALID_ENUM);
                        }
                        px.colorspace = v as u32;
                    }
                    0x0D05 | 0x0CF5 => {
                        if !matches!(v, 1 | 2 | 4 | 8) {
                            return Err(INVALID_VALUE);
                        }
                        if p == 0x0D05 {
                            px.pack_align = v;
                        } else {
                            px.align = v;
                        }
                        self.exec().pixel_store(p, v);
                    }
                    0x0D02 | 0x0D04 | 0x0D03 | 0x0CF2 | 0x806E | 0x0CF4 | 0x0CF3 | 0x806D if w2 => {
                        if v < 0 {
                            return Err(INVALID_VALUE);
                        }
                        match p {
                            0x0D02 => px.pack_row_length = v,
                            0x0D04 => px.pack_skip_pixels = v,
                            0x0D03 => px.pack_skip_rows = v,
                            0x0CF2 => px.row_length = v,
                            0x806E => px.image_height = v,
                            0x0CF4 => px.skip_pixels = v,
                            0x0CF3 => px.skip_rows = v,
                            _ => px.skip_images = v,
                        }
                        self.exec().pixel_store(p, v);
                    }
                    _ => return Err(INVALID_ENUM),
                }
                return Ok(Ret::Undefined);
            }
            _ => return self.run_draw(op, a, b),
        };
        self.exec().state(state);
        Ok(Ret::Undefined)
    }

    fn run_draw(&mut self, op: Op, a: &Args, b: &mut Budget) -> Result<Ret, u32> {
        use Op::*;
        let w2 = self.version == 2;
        match op {
            clear => {
                let mask = a.u(0);
                if mask & !(0x0100 | 0x0400 | 0x4000) != 0 {
                    return Err(INVALID_VALUE);
                }
                if self.draw_fb == 0 {
                    self.dirty = true;
                }
                self.exec().clear(mask);
            }
            clearBuffer => {
                let (kind, buffer, draw_buffer) = (a.u(0), a.u(1), a.i(2));
                let (need, view) = match (kind, buffer) {
                    (0, 0x1800) => (4, 7),
                    (0, 0x1801) => (1, 7),
                    (1, 0x1800) => (4, 5),
                    (1, 0x1802) => (1, 5),
                    (2, 0x1800) => (4, 6),
                    (3, 0x84F9) => (0, 0),
                    _ => return Err(INVALID_ENUM),
                };
                if buffer == 0x1800 && (draw_buffer < 0 || draw_buffer >= self.limits.draw_buffers) || buffer != 0x1800 && draw_buffer != 0 {
                    return Err(INVALID_VALUE);
                }
                let mut v = [0u32; 4];
                if need > 0 {
                    if a.kind(3) != Some(view) {
                        return Err(INVALID_VALUE);
                    }
                    let bytes = a.bytes(3).unwrap_or(&[]);
                    let off = a.l(4);
                    if off < 0 || (bytes.len() as i64 / 4 - off) < need as i64 {
                        return Err(INVALID_VALUE);
                    }
                    for (i, x) in v.iter_mut().take(need).enumerate() {
                        let p = (off as usize + i) * 4;
                        *x = u32::from_ne_bytes([bytes[p], bytes[p + 1], bytes[p + 2], bytes[p + 3]]);
                    }
                }
                let value = match kind {
                    0 => Value4::F(v.map(f32::from_bits)),
                    1 => Value4::I(v.map(|x| x as i32)),
                    2 => Value4::U(v),
                    _ => Value4::F([a.f(5), 0.0, 0.0, 0.0]),
                };
                if self.draw_fb == 0 {
                    self.dirty = true;
                }
                self.exec().clear_buffer(buffer, draw_buffer, value, a.i(6));
            }
            drawArrays | drawElements => {
                let mode = a.u(0);
                if !mode_ok(mode) {
                    return Err(INVALID_ENUM);
                }
                let (first, count, index_type, offset, instances) = if op == drawArrays {
                    (a.l(1), a.l(2), 0, 0, a.l(3))
                } else {
                    (0, a.l(1), a.u(2), a.l(3), a.l(4))
                };
                if first < 0 || count < 0 || offset < 0 || instances < -1 || count > i32::MAX as i64 || instances > i32::MAX as i64 {
                    return Err(INVALID_VALUE);
                }
                if op == drawElements && !a.none(5) && a.l(6) < a.l(5) {
                    return Err(INVALID_VALUE);
                }
                let max_vertex = if op == drawArrays {
                    if first + count > i32::MAX as i64 {
                        return Err(INVALID_OPERATION);
                    }
                    if count > 0 { Some(first + count - 1) } else { None }
                } else {
                    let ib = index_bytes(index_type).ok_or(INVALID_ENUM)?;
                    if index_type == 0x1405 && !w2 && !self.ext("OES_element_index_uint") {
                        return Err(INVALID_ENUM);
                    }
                    if offset % ib != 0 {
                        return Err(INVALID_OPERATION);
                    }
                    let id = self.vao().element;
                    let Some(Obj { data: Data::Buffer(bo), .. }) = self.objects.get_mut(&id) else { return Err(INVALID_OPERATION) };
                    let end = offset.checked_add(count * ib).ok_or(INVALID_OPERATION)?;
                    if end > bo.size {
                        return Err(INVALID_OPERATION);
                    }
                    if count == 0 {
                        None
                    } else if let Some(&(_, _, _, m)) = bo.max_cache.iter().find(|c| c.0 == offset && c.1 == count as i32 && c.2 == index_type) {
                        if m < 0 { None } else { Some(m) }
                    } else {
                        let m = max_index(&bo.shadow[offset as usize..end as usize], index_type, w2);
                        if bo.max_cache.len() >= 8 {
                            bo.max_cache.remove(0);
                        }
                        bo.max_cache.push((offset, count as i32, index_type, m));
                        if m < 0 { None } else { Some(m) }
                    }
                };
                self.check_draw(max_vertex, instances)?;
                if count == 0 || instances == 0 {
                    return Ok(Ret::Undefined);
                }
                if self.draw_fb == 0 && !self.caps.get(&0x8C89).copied().unwrap_or(false) {
                    self.dirty = true;
                }
                let d = Draw { mode, first: if op == drawArrays { first } else { offset }, count: count as i32, index_type, instances: instances.max(0) as i32 };
                self.exec().draw(&d);
            }
            vertexAttribPointer => {
                let (index, sz, ty, normalized, stride, offset, integer) = (a.u(0) as usize, a.i(1), a.u(2), a.b(3), a.i(4), a.l(5), a.b(6));
                if index >= self.limits.attribs {
                    return Err(INVALID_VALUE);
                }
                let type_ok = if integer {
                    matches!(ty, 0x1400..=0x1405)
                } else {
                    matches!(ty, 0x1400..=0x1403 | 0x1406) || w2 && matches!(ty, 0x140B | 0x1404 | 0x1405 | 0x8D9F | 0x8368)
                };
                if !type_ok {
                    return Err(INVALID_ENUM);
                }
                if !(1..=4).contains(&sz) || !(0..=255).contains(&stride) || offset < 0 {
                    return Err(INVALID_VALUE);
                }
                if matches!(ty, 0x8D9F | 0x8368) && sz != 4 {
                    return Err(INVALID_OPERATION);
                }
                let tb = attrib_bytes(ty).unwrap_or(1).min(4);
                let tb = if matches!(ty, 0x8D9F | 0x8368) { 4 } else { tb };
                if offset % tb != 0 || stride as i64 % tb != 0 {
                    return Err(INVALID_OPERATION);
                }
                let buffer = self.buffers.get(&ARRAY_BUFFER).copied().unwrap_or(0);
                if buffer == 0 && offset != 0 {
                    return Err(INVALID_OPERATION);
                }
                let at = &mut self.vao_mut().attribs[index];
                *at = Attrib { buffer, size: sz, ty, normalized, integer, stride, offset, ..*at };
                self.exec().attrib_pointer(index as u32, AttribPointer { size: sz, ty, normalized, integer, stride, offset });
            }
            attribArray => {
                let index = a.u(0) as usize;
                if index >= self.limits.attribs {
                    return Err(INVALID_VALUE);
                }
                self.vao_mut().attribs[index].enabled = a.b(1);
                self.exec().attrib_array(index as u32, a.b(1));
            }
            vertexAttribDivisor => {
                let index = a.u(0) as usize;
                if index >= self.limits.attribs {
                    return Err(INVALID_VALUE);
                }
                self.vao_mut().attribs[index].divisor = a.u(1);
                self.exec().attrib_divisor(index as u32, a.u(1));
            }
            vertexAttrib => {
                let (index, kind) = (a.u(0) as usize, a.u(1) as u8);
                if index >= self.limits.attribs {
                    return Err(INVALID_VALUE);
                }
                let v = [a.n(2), a.n(3), a.n(4), a.n(5)];
                self.generic[index] = kind;
                self.generic_values[index] = v;
                let value = match kind {
                    1 => Value4::I(v.map(|x| x as i64 as i32)),
                    2 => Value4::U(v.map(|x| x as i64 as u32)),
                    _ => Value4::F(v.map(|x| x as f32)),
                };
                self.exec().attrib_value(index as u32, value);
            }
            getVertexAttrib => {
                let (index, pname) = (a.u(0) as usize, a.u(1));
                if index >= self.limits.attribs {
                    return Err(INVALID_VALUE);
                }
                let at = self.vao().attribs[index];
                return Ok(match pname {
                    0x889F => Ret::Num(at.buffer as f64),
                    0x8622 => Ret::Bool(at.enabled),
                    0x8623 => Ret::Num(if at.size == 0 { 4.0 } else { at.size as f64 }),
                    0x8624 => Ret::Num(at.stride as f64),
                    0x8625 => Ret::Num(if at.ty == 0 { 0x1406 } else { at.ty } as f64),
                    0x886A => Ret::Bool(at.normalized),
                    0x88FD if w2 => Ret::Bool(at.integer),
                    0x88FE if w2 || self.ext("ANGLE_instanced_arrays") => Ret::Num(at.divisor as f64),
                    0x8626 => Ret::List(vec![Ret::Num(self.generic[index] as f64), Ret::Nums(self.generic_values[index].to_vec())]),
                    _ => return Err(INVALID_ENUM),
                });
            }
            getVertexAttribOffset => {
                let (index, pname) = (a.u(0) as usize, a.u(1));
                if index >= self.limits.attribs {
                    return Err(INVALID_VALUE);
                }
                if pname != 0x8645 {
                    return Err(INVALID_ENUM);
                }
                return Ok(Ret::Num(self.vao().attribs[index].offset as f64));
            }
            _ => return self.run_program(op, a, b),
        }
        Ok(Ret::Undefined)
    }

    /// A draw's checks, the front end's own: a linked program, every enabled attribute its program reads within its
    /// buffer for the vertices and instances drawn, the stencil's faces alike, no texture both sampled and drawn into.
    fn check_draw(&mut self, max_vertex: Option<i64>, instances: i64) -> Result<(), u32> {
        let w2 = self.version == 2;
        let Some(Obj { data: Data::Program(p), .. }) = self.objects.get(&self.program) else { return Err(INVALID_OPERATION) };
        if !p.linked {
            return Err(INVALID_OPERATION);
        }
        let s = self.stencil;
        if (s[0].0.clamp(0, 255), s[0].1 & 0xFF, s[0].2 & 0xFF) != (s[1].0.clamp(0, 255), s[1].1 & 0xFF, s[1].2 & 0xFF) {
            return Err(INVALID_OPERATION);
        }
        let vao = self.vao();
        let inst = instances.max(1);
        for &(loc, slots, kind) in &p.attribs {
            for k in 0..slots {
                let i = (loc + k) as usize;
                if i >= MAX_ATTRIBS {
                    break;
                }
                let at = &vao.attribs[i];
                if !at.enabled {
                    if w2 && self.generic[i] != kind {
                        return Err(INVALID_OPERATION);
                    }
                    continue;
                }
                if w2 && (kind != 0) != at.integer {
                    return Err(INVALID_OPERATION);
                }
                let size = match self.objects.get(&at.buffer).map(|o| &o.data) {
                    Some(Data::Buffer(bo)) => bo.size,
                    _ => return Err(INVALID_OPERATION),
                };
                let n = if at.divisor == 0 {
                    match max_vertex {
                        Some(m) => m + 1,
                        None => 0,
                    }
                } else {
                    (inst + at.divisor as i64 - 1) / at.divisor as i64
                };
                if n == 0 {
                    continue;
                }
                let elem = match at.ty {
                    0x8D9F | 0x8368 => 4,
                    t => attrib_bytes(t).unwrap_or(4) * at.size as i64,
                };
                let stride = if at.stride == 0 { elem } else { at.stride as i64 };
                let need = (n - 1).checked_mul(stride).and_then(|x| x.checked_add(at.offset)).and_then(|x| x.checked_add(elem)).ok_or(INVALID_OPERATION)?;
                if need > size {
                    return Err(INVALID_OPERATION);
                }
            }
        }
        if self.draw_fb != 0 && !p.samplers.is_empty() {
            self.check_feedback(self.draw_fb)?;
        }
        Ok(())
    }

    /// No texture level both attached to the framebuffer and read by the current program's samplers.
    fn check_feedback(&self, fb: u32) -> Result<(), u32> {
        let Some(Obj { data: Data::Framebuffer(f), .. }) = self.objects.get(&fb) else { return Ok(()) };
        let Some(Obj { data: Data::Program(p), .. }) = self.objects.get(&self.program) else { return Ok(()) };
        for (_, at) in &f.attachments {
            let AttachRef::Texture { id, level, .. } = *at else { continue };
            for (index, units) in &p.samplers {
                let target = sampler_target(p.info.uniforms.get(*index).map_or(0, |u| u.ty));
                for &u in units {
                    let Some(unit) = self.units.get(u as usize) else { continue };
                    let bound = match target {
                        TEXTURE_CUBE_MAP => unit.cube,
                        TEXTURE_3D => unit.t3d,
                        TEXTURE_2D_ARRAY => unit.t2da,
                        _ => unit.t2d,
                    };
                    if bound != id {
                        continue;
                    }
                    let Some(Obj { data: Data::Texture(t), .. }) = self.objects.get(&id) else { continue };
                    let mip = matches!(t.min_filter, 0x2700..=0x2703);
                    let sampled = if mip { level >= t.base_level && level <= t.max_level } else { level == t.base_level };
                    if sampled {
                        return Err(INVALID_OPERATION);
                    }
                }
            }
        }
        Ok(())
    }
}

impl Context {
    fn program(&self, id: u32) -> Result<&ProgObj, u32> {
        match self.object(id, Kind::Program)? {
            Some(Obj { data: Data::Program(p), .. }) => Ok(p),
            _ => Err(INVALID_VALUE),
        }
    }

    fn program_mut(&mut self, id: u32) -> Result<&mut ProgObj, u32> {
        self.program(id)?;
        match self.objects.get_mut(&id) {
            Some(Obj { data: Data::Program(p), .. }) => Ok(p),
            _ => Err(INVALID_VALUE),
        }
    }

    fn shader(&self, id: u32) -> Result<&ShaderObj, u32> {
        match self.object(id, Kind::VertexShader)? {
            Some(Obj { data: Data::Shader(s), .. }) => Ok(s),
            _ => Err(INVALID_VALUE),
        }
    }

    fn linked(&self, id: u32) -> Result<&ProgObj, u32> {
        let p = self.program(id)?;
        if !p.linked {
            return Err(INVALID_OPERATION);
        }
        Ok(p)
    }

    /// The active uniform a name designates (its index and the element of an array), as getUniformLocation finds it.
    fn find_uniform(p: &ProgObj, name: &str) -> Option<(usize, i32)> {
        let (base, element) = match name.strip_suffix(']').and_then(|n| n.rsplit_once('[')) {
            Some((base, i)) if !i.is_empty() && i.bytes().all(|c| c.is_ascii_digit()) && (i == "0" || !i.starts_with('0')) => (base, i.parse::<i32>().ok()?),
            _ => (name, -1),
        };
        for (k, u) in p.info.uniforms.iter().enumerate() {
            if u.block != -1 {
                continue;
            }
            if let Some(ub) = u.name.strip_suffix("[0]") {
                if name == u.name || name == ub {
                    return Some((k, 0));
                }
                if element >= 0 && base == ub && element < u.size {
                    return Some((k, element));
                }
            } else if name == u.name {
                return Some((k, 0));
            }
        }
        None
    }

    fn run_program(&mut self, op: Op, a: &Args, b: &mut Budget) -> Result<Ret, u32> {
        use Op::*;
        let w2 = self.version == 2;
        Ok(match op {
            shaderSource => {
                let id = a.u(0);
                self.shader(id)?;
                let src = a.s(1);
                if src.len() > glsl::MAX_SOURCE {
                    return Err(INVALID_VALUE);
                }
                let old = match self.objects.get(&id).map(|o| &o.data) {
                    Some(Data::Shader(s)) => s.source.len() as i64,
                    _ => 0,
                };
                self.take(b, src.len() as i64 - old)?;
                if let Some(Obj { data: Data::Shader(s), bytes, .. }) = self.objects.get_mut(&id) {
                    *bytes += src.len() as i64 - old;
                    s.source = src.to_string();
                }
                Ret::Undefined
            }
            compileShader => {
                let id = a.u(0);
                let (vertex, source) = {
                    let s = self.shader(id)?;
                    (s.vertex, s.source.clone())
                };
                let mut macros = Vec::new();
                for (ext, m) in [("OES_standard_derivatives", "GL_OES_standard_derivatives"), ("EXT_frag_depth", "GL_EXT_frag_depth"), ("EXT_shader_texture_lod", "GL_EXT_shader_texture_lod"), ("WEBGL_draw_buffers", "GL_EXT_draw_buffers")] {
                    if !w2 && self.ext(ext) {
                        macros.push(m);
                    }
                }
                let (ok, log, parsed) = match glsl::check(&source, w2) {
                    Err(log) => (false, log, None),
                    Ok(()) => {
                        let name = self.name_of(id);
                        let (ok, log) = self.exec().compile(name, &source);
                        // The parsed form: best effort (the executor's compiler is the judge of the rest).
                        let parsed = if ok { glsl::parse(&source, vertex, w2, &macros).ok() } else { None };
                        (ok, log, parsed)
                    }
                };
                if let Some(Obj { data: Data::Shader(s), .. }) = self.objects.get_mut(&id) {
                    s.compiled = ok;
                    s.log = log;
                    s.parsed = parsed;
                }
                Ret::Undefined
            }
            getShaderParameter => {
                let (id, pname) = (a.u(0), a.u(1));
                let deleted = self.objects.get(&id).is_some_and(|o| o.deleted);
                let s = match self.objects.get(&id) {
                    Some(Obj { data: Data::Shader(s), .. }) => s,
                    _ => return Err(INVALID_OPERATION),
                };
                match pname {
                    0x8B4F => Ret::Num(if s.vertex { 0x8B31 } else { 0x8B30 } as f64),
                    0x8B80 => Ret::Bool(deleted),
                    0x8B81 => Ret::Bool(s.compiled),
                    // (compiled when compileShader returned: KHR_parallel_shader_compile's status is always done)
                    0x91B1 if self.ext("KHR_parallel_shader_compile") => Ret::Bool(true),
                    _ => return Err(INVALID_ENUM),
                }
            }
            getShaderInfoLog => Ret::Str(self.shader(a.u(0))?.log.clone()),
            getShaderSource => Ret::Str(self.shader(a.u(0))?.source.clone()),
            attachShader | detachShader => {
                let (pid, sid) = (a.u(0), a.u(1));
                self.program(pid)?;
                let vertex = self.shader(sid)?.vertex;
                let kinds: Vec<bool> = self.program(pid)?.shaders.iter().filter_map(|s| match self.objects.get(s).map(|o| &o.data) {
                    Some(Data::Shader(x)) => Some(x.vertex),
                    _ => None,
                }).collect();
                let p = self.program_mut(pid)?;
                if op == attachShader {
                    if p.shaders.contains(&sid) || kinds.contains(&vertex) {
                        return Err(INVALID_OPERATION);
                    }
                    p.shaders.push(sid);
                } else {
                    let Some(i) = p.shaders.iter().position(|s| *s == sid) else { return Err(INVALID_OPERATION) };
                    p.shaders.remove(i);
                }
                Ret::Undefined
            }
            linkProgram => {
                let id = a.u(0);
                self.program(id)?;
                let t = self.tf_obj();
                if t.active && self.program == id {
                    return Err(INVALID_OPERATION);
                }
                let (shaders, bindings, varyings) = {
                    let p = self.program(id)?;
                    (p.shaders.clone(), p.bindings.clone(), p.varyings.clone())
                };
                let mut names = Vec::new();
                let mut problem = None;
                let mut stages = (false, false);
                for sid in &shaders {
                    if let Some(Obj { data: Data::Shader(s), name, .. }) = self.objects.get(sid) {
                        if !s.compiled {
                            problem = Some("a shader attached is not compiled");
                        }
                        if s.vertex { stages.0 = true } else { stages.1 = true }
                        names.push(*name);
                    }
                }
                if !(stages.0 && stages.1) {
                    problem = Some("a program needs a vertex and a fragment shader");
                }
                let name = self.name_of(id);
                let result = match problem {
                    Some(m) => Err(m.to_string()),
                    None => self.exec().link(name, &names, &bindings, &varyings.0, varyings.1),
                };
                let units = self.units.len();
                let p = self.program_mut(id)?;
                p.generation = p.generation.wrapping_add(1);
                p.locations.clear();
                p.by_name.clear();
                p.samplers.clear();
                p.validated = false;
                match result {
                    Ok(info) => {
                        p.linked = true;
                        p.log.clear();
                        p.attribs = info.attribs.iter().filter(|x| x.location >= 0).map(|x| (x.location as u32, attrib_slots(x.ty) as u32 * x.size.max(1) as u32, attrib_kind(x.ty))).collect();
                        for (k, u) in info.uniforms.iter().enumerate() {
                            if is_sampler(u.ty) && u.block == -1 {
                                p.samplers.insert(k, vec![0; u.size.clamp(1, units as i32 * 4) as usize]);
                            }
                        }
                        p.block_bindings = vec![0; info.blocks.len()];
                        p.linked_varyings = varyings.0.len();
                        p.linked_mode = varyings.1;
                        p.info = info;
                    }
                    Err(log) => {
                        p.linked = false;
                        p.log = log;
                        p.info = Reflection::default();
                        p.attribs.clear();
                    }
                }
                Ret::Undefined
            }
            validateProgram => {
                let units = self.units.clone();
                let p = self.program(a.u(0))?;
                // Two samplers of different types on one unit make a program invalid.
                let mut seen: HashMap<i32, u32> = HashMap::new();
                let mut ok = p.linked;
                for (k, us) in &p.samplers {
                    let t = sampler_target(p.info.uniforms[*k].ty);
                    for u in us {
                        if *seen.entry(*u).or_insert(t) != t {
                            ok = false;
                        }
                    }
                }
                let _ = units;
                self.program_mut(a.u(0))?.validated = ok;
                Ret::Undefined
            }
            getProgramParameter => {
                let (id, pname) = (a.u(0), a.u(1));
                let deleted = self.objects.get(&id).is_some_and(|o| o.deleted);
                let p = match self.objects.get(&id) {
                    Some(Obj { data: Data::Program(p), .. }) => p,
                    _ => return Err(INVALID_OPERATION),
                };
                match pname {
                    0x8B80 => Ret::Bool(deleted),
                    0x8B82 => Ret::Bool(p.linked),
                    0x8B83 => Ret::Bool(p.validated),
                    0x8B85 => Ret::Num(p.shaders.len() as f64),
                    0x8B89 => Ret::Num(p.info.attribs.len() as f64),
                    0x8B86 => Ret::Num(p.info.uniforms.len() as f64),
                    0x8C7F if w2 => Ret::Num(if p.linked_mode == 0 { 0x8C8C } else { p.linked_mode } as f64),
                    0x8C83 if w2 => Ret::Num(p.info.varyings.len() as f64),
                    0x8A36 if w2 => Ret::Num(p.info.blocks.len() as f64),
                    0x91B1 if self.ext("KHR_parallel_shader_compile") => Ret::Bool(true),
                    _ => return Err(INVALID_ENUM),
                }
            }
            getProgramInfoLog => Ret::Str(self.program(a.u(0))?.log.clone()),
            getAttachedShaders => Ret::Nums(self.program(a.u(0))?.shaders.iter().map(|&s| s as f64).collect()),
            bindAttribLocation => {
                let (id, index, name) = (a.u(0), a.u(1), a.s(2));
                self.program(id)?;
                if index as usize >= self.limits.attribs {
                    return Err(INVALID_VALUE);
                }
                valid_name(name, w2)?;
                if reserved(name) || name.starts_with("gl_") {
                    return Err(INVALID_OPERATION);
                }
                let p = self.program_mut(id)?;
                p.bindings.retain(|(_, n)| n != name);
                p.bindings.push((index, name.to_string()));
                Ret::Undefined
            }
            getAttribLocation => {
                let (id, name) = (a.u(0), a.s(1));
                valid_name(name, w2)?;
                let p = self.linked(id)?;
                if reserved(name) {
                    return Ok(Ret::Num(-1.0));
                }
                Ret::Num(p.info.attribs.iter().find(|x| x.name == name).map_or(-1, |x| x.location) as f64)
            }
            getActiveAttrib | getActiveUniform | getTransformFeedbackVarying => {
                let (id, index) = (a.u(0), a.u(1) as usize);
                let p = self.program(id)?;
                let (size, ty, name) = match op {
                    getActiveAttrib => p.info.attribs.get(index).map(|x| (x.size, x.ty, x.name.clone())),
                    getActiveUniform => p.info.uniforms.get(index).map(|x| (x.size, x.ty, x.name.clone())),
                    _ => p.info.varyings.get(index).map(|x| (x.size, x.ty, x.name.clone())),
                }
                .ok_or(INVALID_VALUE)?;
                Ret::List(vec![Ret::Num(size as f64), Ret::Num(ty as f64), Ret::Str(name)])
            }
            getUniformLocation => {
                let (id, name) = (a.u(0), a.s(1));
                valid_name(name, w2)?;
                let p = self.linked(id)?;
                if reserved(name) {
                    return Ok(Ret::Null);
                }
                let generation = p.generation;
                if let Some(&k) = p.by_name.get(name) {
                    return Ok(Ret::Nums(vec![k as f64, generation as f64]));
                }
                let Some((index, element)) = Self::find_uniform(p, name) else { return Ok(Ret::Null) };
                let u = &p.info.uniforms[index];
                let (ty, left) = (u.ty, u.size - element);
                let pname = self.name_of(id);
                let location = self.exec().uniform_location(pname, name);
                if location < 0 {
                    return Ok(Ret::Null);
                }
                let p = self.program_mut(id)?;
                let k = p.locations.len() as u32;
                p.locations.push(UniformInfo { location, ty, left, index, element });
                if p.by_name.len() < 4096 {
                    p.by_name.insert(name.to_string(), k);
                }
                Ret::Nums(vec![k as f64, generation as f64])
            }
            getUniform => {
                let (id, k, generation) = (a.u(0), a.u(1) as usize, a.u(2));
                let p = self.linked(id)?;
                if p.generation != generation {
                    return Err(INVALID_OPERATION);
                }
                let u = p.locations.get(k).ok_or(INVALID_OPERATION)?;
                let (location, ty) = (u.location, u.ty);
                let name = self.name_of(id);
                let mut out = Vec::new();
                self.exec().get_uniform(name, location, ty, &mut out);
                Ret::List(vec![Ret::Num(ty as f64), Ret::Nums(out)])
            }
            uniform => {
                let (id, k, generation, setter, transpose) = (a.u(0), a.u(1) as usize, a.u(2), a.u(3), a.b(4));
                if id != self.program || id == 0 {
                    return Err(INVALID_OPERATION);
                }
                let units = self.units.len() as i32;
                let p = self.linked(id)?;
                if p.generation != generation {
                    return Err(INVALID_OPERATION);
                }
                let u = p.locations.get(k).ok_or(INVALID_OPERATION)?;
                if !setter_fits(setter, u.ty) {
                    return Err(INVALID_OPERATION);
                }
                let view = match uniform_base(setter) {
                    0x1406 => 7,
                    0x1405 => 6,
                    _ => 5,
                };
                if a.kind(5) != Some(view) {
                    return Err(INVALID_VALUE);
                }
                let bytes = a.bytes(5).unwrap_or(&[]);
                let (off, len) = (a.l(6), a.l(7));
                let total = bytes.len() as i64 / 4;
                if off < 0 || len < 0 || off > total {
                    return Err(INVALID_VALUE);
                }
                let len = if len == 0 { total - off } else { len };
                if off + len > total {
                    return Err(INVALID_VALUE);
                }
                let n = uniform_components(setter) as i64;
                if len == 0 || len % n != 0 {
                    return Err(INVALID_VALUE);
                }
                if transpose && !w2 {
                    return Err(INVALID_VALUE);
                }
                let is_array = p.info.uniforms.get(u.index).is_some_and(|x| x.name.ends_with("[0]") || x.size > 1);
                let mut count = len / n;
                if count > 1 && !is_array {
                    return Err(INVALID_OPERATION);
                }
                count = count.min(u.left as i64);
                let data = &bytes[(off * 4) as usize..((off + count * n) * 4) as usize];
                let (location, index, element) = (u.location, u.index, u.element);
                if is_sampler(u.ty) {
                    let mut values = Vec::with_capacity(count as usize);
                    for c in data.chunks_exact(4) {
                        let v = i32::from_ne_bytes([c[0], c[1], c[2], c[3]]);
                        if v < 0 || v >= units {
                            return Err(INVALID_VALUE);
                        }
                        values.push(v);
                    }
                    if let Some(slots) = self.program_mut(id)?.samplers.get_mut(&index) {
                        for (i, v) in values.into_iter().enumerate() {
                            if let Some(s) = slots.get_mut(element as usize + i) {
                                *s = v;
                            }
                        }
                    }
                }
                if data.as_ptr() as usize % 4 == 0 {
                    self.exec().uniform(location, setter, count as i32, transpose, data);
                } else {
                    let copy: Vec<u32> = data.chunks_exact(4).map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]])).collect();
                    // SAFETY: the u32s' own bytes.
                    let bytes = unsafe { std::slice::from_raw_parts(copy.as_ptr().cast::<u8>(), copy.len() * 4) };
                    self.exec().uniform(location, setter, count as i32, transpose, bytes);
                }
                Ret::Undefined
            }
            getShaderPrecisionFormat => {
                let (shader, precision) = (a.u(0), a.u(1));
                if !matches!(shader, 0x8B30 | 0x8B31) || !(0x8DF0..=0x8DF5).contains(&precision) {
                    return Err(INVALID_ENUM);
                }
                let r = self.exec().shader_precision(shader, precision);
                Ret::Nums(r.iter().map(|&x| x as f64).collect())
            }
            getFragDataLocation => {
                let (id, name) = (a.u(0), a.s(1));
                valid_name(name, w2)?;
                self.linked(id)?;
                if reserved(name) {
                    return Ok(Ret::Num(-1.0));
                }
                let pname = self.name_of(id);
                Ret::Num(self.exec().frag_data_location(pname, name) as f64)
            }
            transformFeedbackVaryings => {
                let (id, mode) = (a.u(0), a.u(1));
                if !matches!(mode, 0x8C8C | 0x8C8D) {
                    return Err(INVALID_ENUM);
                }
                let names: Vec<String> = (2..a.0.len()).map(|i| a.s(i).to_string()).collect();
                if mode == 0x8C8D && names.len() > self.limits.tf_separate {
                    return Err(INVALID_VALUE);
                }
                for n in &names {
                    valid_name(n, w2)?;
                }
                self.program_mut(id)?.varyings = (names, mode);
                Ret::Undefined
            }
            getUniformBlockIndex => {
                let (id, name) = (a.u(0), a.s(1));
                valid_name(name, w2)?;
                let p = self.linked(id)?;
                Ret::Num(p.info.blocks.iter().position(|x| x.name == name).map_or(u32::MAX, |i| i as u32) as f64)
            }
            getActiveUniformBlockName => {
                let p = self.linked(a.u(0))?;
                Ret::Str(p.info.blocks.get(a.u(1) as usize).ok_or(INVALID_VALUE)?.name.clone())
            }
            getActiveUniformBlockParameter => {
                let (id, index, pname) = (a.u(0), a.u(1) as usize, a.u(2));
                let p = self.linked(id)?;
                let bl = p.info.blocks.get(index).ok_or(INVALID_VALUE)?;
                match pname {
                    0x8A3F => Ret::Num(p.block_bindings.get(index).copied().unwrap_or(0) as f64),
                    0x8A40 => Ret::Num(bl.size as f64),
                    0x8A42 => Ret::Num(bl.uniforms.len() as f64),
                    0x8A43 => Ret::Nums(bl.uniforms.iter().map(|&x| x as f64).collect()),
                    0x8A44 => Ret::Bool(bl.vertex),
                    0x8A46 => Ret::Bool(bl.fragment),
                    _ => return Err(INVALID_ENUM),
                }
            }
            uniformBlockBinding => {
                let (id, index, binding) = (a.u(0), a.u(1), a.u(2));
                let count = self.linked(id)?.info.blocks.len();
                if index as usize >= count || binding as usize >= self.limits.uniform_bindings {
                    return Err(INVALID_VALUE);
                }
                self.program_mut(id)?.block_bindings[index as usize] = binding;
                let name = self.name_of(id);
                self.exec().uniform_block_binding(name, index, binding);
                Ret::Undefined
            }
            getUniformIndices => {
                let p = self.linked(a.u(0))?;
                Ret::Nums((1..a.0.len()).map(|i| {
                    let n = a.s(i);
                    p.info.uniforms.iter().position(|u| u.name == n || u.name.strip_suffix("[0]") == Some(n)).map_or(u32::MAX as f64, |k| k as f64)
                }).collect())
            }
            getActiveUniforms => {
                let (id, pname) = (a.u(0), a.u(1));
                let p = self.linked(id)?;
                let mut out = Vec::new();
                for i in 2..a.0.len() {
                    let u = p.info.uniforms.get(a.u(i) as usize).ok_or(INVALID_VALUE)?;
                    out.push(match pname {
                        0x8A37 => u.ty as f64,
                        0x8A38 => u.size as f64,
                        0x8A3A => u.block as f64,
                        0x8A3B => u.offset as f64,
                        0x8A3C => u.array_stride as f64,
                        0x8A3D => u.matrix_stride as f64,
                        0x8A3E => u.row_major as u8 as f64,
                        _ => return Err(INVALID_ENUM),
                    });
                }
                Ret::Nums(out)
            }
            _ => return self.run_texture(op, a, b),
        })
    }
}

fn log2(v: i32) -> i32 {
    31 - (v.max(1) as u32).leading_zeros() as i32
}

fn pot(v: i32) -> bool {
    v > 0 && v & (v - 1) == 0
}

impl Context {
    /// The texture bound to a target of texImage & co (a cube's face: the cube map), its id and object.
    fn tex_for(&self, target: u32, dims: u8) -> Result<u32, u32> {
        let ok = match dims {
            2 => target == TEXTURE_2D || (0x8515..=0x851A).contains(&target),
            _ => self.version == 2 && (target == TEXTURE_3D || target == TEXTURE_2D_ARRAY),
        };
        if !ok {
            return Err(INVALID_ENUM);
        }
        let id = self.bound_texture(target);
        if id == 0 {
            return Err(INVALID_OPERATION);
        }
        Ok(id)
    }

    fn tex(&self, id: u32) -> &TexObj {
        match self.objects.get(&id).map(|o| &o.data) {
            Some(Data::Texture(t)) => t,
            _ => unreachable!("a bound texture is a texture"),
        }
    }

    fn tex_mut(&mut self, id: u32) -> &mut TexObj {
        match self.objects.get_mut(&id).map(|o| &mut o.data) {
            Some(Data::Texture(t)) => t,
            _ => unreachable!("a bound texture is a texture"),
        }
    }

    /// A level's size checks: its number, its sides within the limits (a cube's square), WebGL 1's powers of two.
    fn check_level(&self, target: u32, level: i32, w: i32, h: i32, d: i32) -> Result<(), u32> {
        let max = match target {
            TEXTURE_3D => self.limits.texture3d,
            0x8515..=0x851A | TEXTURE_CUBE_MAP => self.limits.cube,
            _ => self.limits.texture,
        };
        if level < 0 || level > log2(max) || w < 0 || h < 0 || d < 0 {
            return Err(INVALID_VALUE);
        }
        let side = max >> level;
        if w > side || h > side || target == TEXTURE_3D && d > side || target == TEXTURE_2D_ARRAY && d > self.limits.layers {
            return Err(INVALID_VALUE);
        }
        if (0x8515..=0x851A).contains(&target) && w != h {
            return Err(INVALID_VALUE);
        }
        if self.version == 1 && level > 0 && (!pot(w) && w != 0 || !pot(h) && h != 0) {
            return Err(INVALID_VALUE);
        }
        Ok(())
    }

    fn unpack(&self) -> (i64, i64, i64, i64, i64, i64) {
        let p = self.pixels;
        (p.row_length as i64, p.image_height as i64, p.skip_pixels as i64, p.skip_rows as i64, p.skip_images as i64, p.align as i64)
    }

    fn run_texture(&mut self, op: Op, a: &Args, b: &mut Budget) -> Result<Ret, u32> {
        use Op::*;
        let w2 = self.version == 2;
        Ok(match op {
            texImage => {
                let sub = a.u(0) == 1;
                let (target, level, internal) = (a.u(1), a.i(2), a.u(3));
                let (x, y, z, w, h, d) = (a.i(4), a.i(5), a.i(6), a.i(7), a.i(8), a.i(9));
                let (border, format, ty, src_kind) = (a.i(10), a.u(11), a.u(12), a.u(13));
                let dims = if a.u(16) == 3 { 3 } else { 2 };
                let id = self.tex_for(target, dims)?;
                let face = face_of(target).unwrap_or(0);
                let bpp = fmt::pixel_bytes(format, ty).ok_or(INVALID_ENUM)? as i64;
                let allowed = self.allowed();
                let texel;
                if sub {
                    if x < 0 || y < 0 || z < 0 || w < 0 || h < 0 || d < 0 {
                        return Err(INVALID_VALUE);
                    }
                    let l = *self.tex(id).levels.get(&(face, level.clamp(0, 255) as u8)).ok_or(INVALID_OPERATION)?;
                    if x as i64 + w as i64 > l.w as i64 || y as i64 + h as i64 > l.h as i64 || z as i64 + d as i64 > l.d as i64 {
                        return Err(INVALID_VALUE);
                    }
                    let fits = if w2 { fmt::texel_bytes(allowed, l.internal, format, ty).is_some() } else { format == l.format && ty == l.ty };
                    if !fits {
                        return Err(INVALID_OPERATION);
                    }
                    texel = 0;
                } else {
                    if border != 0 {
                        return Err(INVALID_VALUE);
                    }
                    self.check_level(target, level, w, h, d)?;
                    if self.tex(id).immutable {
                        return Err(INVALID_OPERATION);
                    }
                    texel = fmt::texel_bytes(allowed, internal, format, ty).ok_or(if fmt::components(format).is_some() { INVALID_OPERATION } else { INVALID_ENUM })? as i64;
                    let depth = matches!(format, fmt::DEPTH_COMPONENT | fmt::DEPTH_STENCIL);
                    if depth && !w2 && (target != TEXTURE_2D || level != 0 || src_kind != 0) {
                        return Err(INVALID_OPERATION);
                    }
                    if depth && target == TEXTURE_3D {
                        return Err(INVALID_OPERATION);
                    }
                }
                let pbo = if w2 { self.buffers.get(&PIXEL_UNPACK_BUFFER).copied().unwrap_or(0) } else { 0 };
                if pbo != 0 && src_kind != 2 || pbo == 0 && src_kind == 2 {
                    return Err(INVALID_OPERATION);
                }
                let mut owned: Option<Vec<u8>> = None;
                let mut align = self.pixels.align;
                let mut row = 0;
                let mut rows = 0;
                let pixels = match src_kind {
                    0 => {
                        if sub {
                            return Err(INVALID_VALUE);
                        }
                        Pixels::None
                    }
                    1 => {
                        let kind = a.kind(14).ok_or(INVALID_VALUE)?;
                        if !fmt::view_fits(ty, kind as u32) {
                            return Err(INVALID_OPERATION);
                        }
                        let bytes = a.bytes(14).unwrap_or(&[]);
                        let off = a.l(15).checked_mul(view_elem(kind) as i64).ok_or(INVALID_VALUE)?;
                        if off < 0 || off > bytes.len() as i64 {
                            return Err(INVALID_VALUE);
                        }
                        let p = self.unpack();
                        let (need, stride) = image_bytes(bpp, w as i64, h as i64, d as i64, p).ok_or(INVALID_OPERATION)?;
                        if (bytes.len() as i64 - off) < need {
                            return Err(INVALID_OPERATION);
                        }
                        let data = &bytes[off as usize..(off + need) as usize];
                        let flip = self.pixels.flip_y;
                        let premultiply = self.pixels.premultiply && ty == fmt::UNSIGNED_BYTE && matches!(format, fmt::RGBA | fmt::LUMINANCE_ALPHA);
                        let plain = p.0 == 0 && p.1 == 0 && p.2 == 0 && p.3 == 0 && p.4 == 0;
                        if plain && !flip && !premultiply {
                            Pixels::Bytes(data)
                        } else {
                            // Repacked tight (align 1), then flipped and premultiplied.
                            let line = (w as i64 * bpp) as usize;
                            let rows_per_image = if p.1 > 0 { p.1 } else { h as i64 };
                            let skip = (p.4 * rows_per_image * stride + p.3 * stride + p.2 * bpp) as usize;
                            let mut v = Vec::with_capacity(line * h as usize * d as usize);
                            for img in 0..d as i64 {
                                for r in 0..h as i64 {
                                    let s = skip + ((img * rows_per_image + r) * stride) as usize;
                                    v.extend_from_slice(&data[s..s + line]);
                                }
                            }
                            let alpha = if premultiply { Some((if format == fmt::RGBA { 4 } else { 2 }, if format == fmt::RGBA { 3 } else { 1 })) } else { None };
                            fmt::flip_premultiply(&mut v, line, h as usize, d as usize, flip, alpha);
                            align = 1;
                            owned = Some(v);
                            Pixels::None
                        }
                    }
                    2 => {
                        let off = a.l(15);
                        let tb = attrib_bytes(ty).unwrap_or(1).min(4);
                        if off < 0 || off % tb != 0 {
                            return Err(INVALID_OPERATION);
                        }
                        let p = self.unpack();
                        let (need, _) = image_bytes(bpp, w as i64, h as i64, d as i64, p).ok_or(INVALID_OPERATION)?;
                        let size = match self.objects.get(&pbo).map(|o| &o.data) {
                            Some(Data::Buffer(bo)) => bo.size,
                            _ => 0,
                        };
                        if off + need > size {
                            return Err(INVALID_OPERATION);
                        }
                        row = self.pixels.row_length;
                        rows = self.pixels.image_height;
                        Pixels::Offset(off as u64)
                    }
                    3 | 4 => {
                        // Straight RGBA rows (an image's, a canvas's, an ImageData's; 4: an ImageBitmap's, which the
                        // unpack flags leave alone); a 3D image's slices one under the other.
                        let px = a.bytes(14).ok_or(INVALID_VALUE)?;
                        let rows = h as i64 * if dims == 3 { d.max(0) as i64 } else { 1 };
                        if (px.len() as i64) < w as i64 * rows * 4 || d != 1 && dims == 2 {
                            return Err(INVALID_VALUE);
                        }
                        let (premultiply, flip) = if src_kind == 4 { (false, false) } else { (self.pixels.premultiply, self.pixels.flip_y) };
                        let v = fmt::convert(px, w as usize, rows as usize, format, ty, premultiply, flip).ok_or(INVALID_OPERATION)?;
                        align = 1;
                        owned = Some(v);
                        Pixels::None
                    }
                    _ => return Err(INVALID_ENUM),
                };
                let pixels = match &owned {
                    Some(v) => Pixels::Bytes(v),
                    None => pixels,
                };
                if !sub {
                    let faces = 1;
                    let bytes = (w as i64 * h as i64 * d.max(1) as i64).checked_mul(texel * faces).ok_or(OUT_OF_MEMORY)?;
                    let old = self.tex(id).levels.get(&(face, level as u8)).map_or(0, |l| l.bytes);
                    self.take(b, bytes - old)?;
                    if let Some(o) = self.objects.get_mut(&id) {
                        o.bytes += bytes - old;
                    }
                    self.tex_mut(id).levels.insert((face, level as u8), Level { w, h, d: d.max(1), internal, format, ty, bytes });
                }
                let t = TexImage {
                    op: if sub { TexOp::SubImage } else { TexOp::Image },
                    target,
                    level,
                    internal,
                    offset: [x, y, z],
                    size: [w, h, d.max(1)],
                    format,
                    ty,
                    align,
                    row,
                    rows,
                    pixels,
                };
                self.exec().tex_image(&t);
                Ret::Undefined
            }
            compressedTexImage => return Err(INVALID_ENUM),
            copyTexImage2D | copyTexSubImage => {
                let sub = op == copyTexSubImage;
                let target = a.u(0);
                let level = a.i(1);
                let id = self.tex_for(target, if target == TEXTURE_3D || target == TEXTURE_2D_ARRAY { 3 } else { 2 })?;
                let face = face_of(target).unwrap_or(0);
                let (internal, offset, rect) = if sub {
                    let (xo, yo, zo, x, y, w, h) = (a.i(2), a.i(3), a.i(4), a.i(5), a.i(6), a.i(7), a.i(8));
                    if xo < 0 || yo < 0 || zo < 0 || w < 0 || h < 0 {
                        return Err(INVALID_VALUE);
                    }
                    let l = *self.tex(id).levels.get(&(face, level.clamp(0, 255) as u8)).ok_or(INVALID_OPERATION)?;
                    if xo as i64 + w as i64 > l.w as i64 || yo as i64 + h as i64 > l.h as i64 || zo >= l.d {
                        return Err(INVALID_VALUE);
                    }
                    (0, [xo, yo, zo], [x, y, w, h])
                } else {
                    let (internal, x, y, w, h, border) = (a.u(2), a.i(3), a.i(4), a.i(5), a.i(6), a.i(7));
                    if border != 0 {
                        return Err(INVALID_VALUE);
                    }
                    self.check_level(target, level, w, h, 1)?;
                    if self.tex(id).immutable {
                        return Err(INVALID_OPERATION);
                    }
                    let ok = matches!(internal, fmt::ALPHA | fmt::LUMINANCE | fmt::LUMINANCE_ALPHA | fmt::RGB | fmt::RGBA) || w2 && fmt::sized_bytes(internal).is_some();
                    if !ok {
                        return Err(INVALID_ENUM);
                    }
                    (internal, [0, 0, 0], [x, y, w, h])
                };
                // Reading from the framebuffer the level is attached to.
                if let Some(Obj { data: Data::Framebuffer(f), .. }) = self.objects.get(&self.read_fb)
                    && f.attachments.iter().any(|(_, at)| matches!(at, AttachRef::Texture { id: t, level: l, target: tt, .. } if *t == id && *l == level && (*tt == target || *tt == 0)))
                {
                    return Err(INVALID_OPERATION);
                }
                if !sub {
                    let (w, h) = (rect[2], rect[3]);
                    let bytes = w as i64 * h as i64 * 4;
                    let old = self.tex(id).levels.get(&(face, level as u8)).map_or(0, |l| l.bytes);
                    self.take(b, bytes - old)?;
                    if let Some(o) = self.objects.get_mut(&id) {
                        o.bytes += bytes - old;
                    }
                    let (f, t) = fmt::sized_format(internal).unwrap_or((internal, fmt::UNSIGNED_BYTE));
                    self.tex_mut(id).levels.insert((face, level as u8), Level { w, h, d: 1, internal, format: f, ty: t, bytes });
                }
                self.exec().copy_tex(target, level, internal, offset, rect);
                Ret::Undefined
            }
            texStorage => {
                let (target, levels, internal, w, h, d) = (a.u(0), a.i(1), a.u(2), a.i(3), a.i(4), a.i(5));
                if !self.texture_target_ok(target) {
                    return Err(INVALID_ENUM);
                }
                let id = self.bound_texture(target);
                if id == 0 || self.tex(id).immutable {
                    return Err(INVALID_OPERATION);
                }
                let three = target == TEXTURE_3D || target == TEXTURE_2D_ARRAY;
                if levels < 1 || w < 1 || h < 1 || three && d < 1 {
                    return Err(INVALID_VALUE);
                }
                let texel = fmt::sized_bytes(internal).ok_or(INVALID_ENUM)? as i64;
                let biggest = if target == TEXTURE_3D { w.max(h).max(d) } else { w.max(h) };
                if levels > log2(biggest) + 1 {
                    return Err(INVALID_OPERATION);
                }
                self.check_level(if target == TEXTURE_CUBE_MAP { 0x8515 } else { target }, 0, w, h, if three { d } else { 1 })?;
                let faces = if target == TEXTURE_CUBE_MAP { 6 } else { 1 };
                let mut total: i64 = 0;
                let mut made = Vec::new();
                for l in 0..levels {
                    let (lw, lh) = ((w >> l).max(1), (h >> l).max(1));
                    let ld = if target == TEXTURE_3D { (d >> l).max(1) } else if three { d } else { 1 };
                    let bytes = lw as i64 * lh as i64 * ld as i64 * texel;
                    total = total.checked_add(bytes * faces).ok_or(OUT_OF_MEMORY)?;
                    made.push((l, lw, lh, ld, bytes));
                }
                let old: i64 = self.tex(id).levels.values().map(|l| l.bytes).sum();
                self.take(b, total - old)?;
                if let Some(o) = self.objects.get_mut(&id) {
                    o.bytes += total - old;
                }
                let (format, ty) = fmt::sized_format(internal).unwrap_or((fmt::DEPTH_COMPONENT, fmt::UNSIGNED_INT));
                let t = self.tex_mut(id);
                t.levels.clear();
                for (l, lw, lh, ld, bytes) in made {
                    for f in 0..faces as u8 {
                        t.levels.insert((f, l as u8), Level { w: lw, h: lh, d: ld, internal, format, ty, bytes });
                    }
                }
                t.immutable = true;
                t.immutable_levels = levels;
                let ti = TexImage { op: TexOp::Storage, target, level: levels, internal, offset: [0; 3], size: [w, h, d.max(1)], format, ty, align: 4, row: 0, rows: 0, pixels: Pixels::None };
                self.exec().tex_image(&ti);
                Ret::Undefined
            }
            texParameter | samplerParameter => {
                let sampler = op == samplerParameter;
                let (first, pname, v) = (a.u(0), a.u(1), a.n(2));
                let id = if sampler {
                    if self.object(first, Kind::Sampler)?.is_none() {
                        return Err(INVALID_OPERATION);
                    }
                    first
                } else {
                    if !self.texture_target_ok(first) {
                        return Err(INVALID_ENUM);
                    }
                    let id = self.bound_texture(first);
                    if id == 0 {
                        return Err(INVALID_OPERATION);
                    }
                    id
                };
                let e = v as i64 as u32;
                let ok = match pname {
                    0x2800 => matches!(e, 0x2600 | 0x2601),
                    0x2801 => matches!(e, 0x2600 | 0x2601 | 0x2700..=0x2703),
                    0x2802 | 0x2803 => matches!(e, 0x2901 | 0x812F | 0x8370),
                    0x8072 if w2 => matches!(e, 0x2901 | 0x812F | 0x8370),
                    0x813C | 0x813D if w2 && !sampler => {
                        if v < 0.0 {
                            return Err(INVALID_VALUE);
                        }
                        true
                    }
                    0x813A | 0x813B if w2 => true,
                    0x884C if w2 => matches!(e, 0 | 0x884E),
                    0x884D if w2 => (0x0200..=0x0207).contains(&e),
                    0x84FE if self.ext("EXT_texture_filter_anisotropic") => {
                        if v < 1.0 {
                            return Err(INVALID_VALUE);
                        }
                        true
                    }
                    _ => return Err(INVALID_ENUM),
                };
                if !ok {
                    return Err(INVALID_ENUM);
                }
                if sampler {
                    let name = self.name_of(id);
                    self.exec().sampler_param(name, pname, v);
                } else {
                    let t = self.tex_mut(id);
                    match pname {
                        0x2801 => t.min_filter = e,
                        0x813C => t.base_level = v as i32,
                        0x813D => t.max_level = v as i32,
                        _ => {}
                    }
                    self.exec().tex_param(first, pname, v);
                }
                Ret::Undefined
            }
            getTexParameter | getSamplerParameter => {
                let sampler = op == getSamplerParameter;
                let (first, pname) = (a.u(0), a.u(1));
                let ok = matches!(pname, 0x2800..=0x2803) || w2 && matches!(pname, 0x8072 | 0x813A | 0x813B | 0x884C | 0x884D) || w2 && !sampler && matches!(pname, 0x813C | 0x813D | 0x912F | 0x82DF) || pname == 0x84FE && self.ext("EXT_texture_filter_anisotropic");
                if !ok {
                    return Err(INVALID_ENUM);
                }
                let mut out = Vec::new();
                if sampler {
                    if self.object(first, Kind::Sampler)?.is_none() {
                        return Err(INVALID_OPERATION);
                    }
                    let name = self.name_of(first);
                    self.exec().object_param(5, 0, name, pname, &mut out);
                } else {
                    if !self.texture_target_ok(first) {
                        return Err(INVALID_ENUM);
                    }
                    let id = self.bound_texture(first);
                    if id == 0 {
                        return Err(INVALID_OPERATION);
                    }
                    let t = self.tex(id);
                    match pname {
                        0x912F => return Ok(Ret::Bool(t.immutable)),
                        0x82DF => return Ok(Ret::Num(t.immutable_levels as f64)),
                        _ => {}
                    }
                    self.exec().object_param(1, first, 0, pname, &mut out);
                }
                Ret::Num(out.first().copied().unwrap_or(0.0))
            }
            generateMipmap => {
                let target = a.u(0);
                if !self.texture_target_ok(target) {
                    return Err(INVALID_ENUM);
                }
                let id = self.bound_texture(target);
                if id == 0 {
                    return Err(INVALID_OPERATION);
                }
                let t = self.tex(id);
                let base = t.base_level.clamp(0, 255) as u8;
                let Some(l) = t.levels.get(&(0, base)).copied() else { return Err(INVALID_OPERATION) };
                if self.version == 1 && (!pot(l.w) || !pot(l.h)) {
                    return Err(INVALID_OPERATION);
                }
                if target == TEXTURE_CUBE_MAP && (l.w != l.h || (1..6).any(|f| t.levels.get(&(f, base)).is_none_or(|x| x.w != l.w || x.internal != l.internal))) {
                    return Err(INVALID_OPERATION);
                }
                if matches!(l.format, fmt::DEPTH_COMPONENT | fmt::DEPTH_STENCIL) {
                    return Err(INVALID_OPERATION);
                }
                if !t.immutable {
                    let faces = if target == TEXTURE_CUBE_MAP { 6 } else { 1 };
                    let texel = if l.w > 0 && l.h > 0 { l.bytes / (l.w as i64 * l.h as i64 * l.d.max(1) as i64).max(1) } else { 4 };
                    let top = log2(l.w.max(l.h).max(if target == TEXTURE_3D { l.d } else { 1 }));
                    let mut add = Vec::new();
                    let mut delta = 0;
                    for k in 1..=top {
                        let lv = base as i32 + k;
                        if lv > 255 {
                            break;
                        }
                        let (lw, lh) = ((l.w >> k).max(1), (l.h >> k).max(1));
                        let ld = if target == TEXTURE_3D { (l.d >> k).max(1) } else { l.d };
                        let bytes = lw as i64 * lh as i64 * ld as i64 * texel;
                        for f in 0..faces as u8 {
                            delta += bytes - t.levels.get(&(f, lv as u8)).map_or(0, |x| x.bytes);
                            add.push(((f, lv as u8), Level { w: lw, h: lh, d: ld, bytes, ..l }));
                        }
                    }
                    self.take(b, delta)?;
                    if let Some(o) = self.objects.get_mut(&id) {
                        o.bytes += delta;
                    }
                    let t = self.tex_mut(id);
                    for (k, v) in add {
                        t.levels.insert(k, v);
                    }
                }
                self.exec().generate_mipmap(target);
                Ret::Undefined
            }
            _ => return self.run_framebuffer(op, a, b),
        })
    }
}

impl Context {
    fn attachment_ok(&self, at: u32) -> bool {
        let colors = if self.version == 2 { self.limits.color_attachments } else if self.ext("WEBGL_draw_buffers") { self.limits.color_attachments.max(1) } else { 1 };
        (COLOR_ATTACHMENT0..COLOR_ATTACHMENT0 + colors as u32).contains(&at) || matches!(at, DEPTH_ATTACHMENT | STENCIL_ATTACHMENT | DEPTH_STENCIL_ATTACHMENT)
    }

    /// Records an attachment of the framebuffer bound to `target` (DEPTH_STENCIL_ATTACHMENT in WebGL 2: both); returns
    /// what the attachment points held before.
    fn record_attachment(&mut self, fb: u32, at: u32, what: Option<AttachRef>) -> Vec<u32> {
        let w2 = self.version == 2;
        let mut before = Vec::new();
        if let Some(Obj { data: Data::Framebuffer(f), .. }) = self.objects.get_mut(&fb) {
            let points: &[u32] = if w2 && at == DEPTH_STENCIL_ATTACHMENT { &[DEPTH_ATTACHMENT, STENCIL_ATTACHMENT, DEPTH_STENCIL_ATTACHMENT] } else { std::slice::from_ref(&at) };
            for p in points {
                // WebGL 1: DEPTH, STENCIL and DEPTH_STENCIL exclude one another (the last one wins).
                let excluded = |x: u32| x == *p || (!w2 && matches!(*p, DEPTH_ATTACHMENT | STENCIL_ATTACHMENT | DEPTH_STENCIL_ATTACHMENT) && matches!(x, DEPTH_ATTACHMENT | STENCIL_ATTACHMENT | DEPTH_STENCIL_ATTACHMENT));
                before.extend(f.attachments.iter().filter(|(x, _)| excluded(*x)).map(|(_, a)| match a {
                    AttachRef::Texture { id, .. } => *id,
                    AttachRef::Renderbuffer(r) => *r,
                }));
                f.attachments.retain(|(x, _)| !excluded(*x));
                if let Some(w) = what {
                    f.attachments.push((*p, w));
                }
            }
        }
        before
    }

    fn run_framebuffer(&mut self, op: Op, a: &Args, b: &mut Budget) -> Result<Ret, u32> {
        use Op::*;
        let w2 = self.version == 2;
        Ok(match op {
            renderbufferStorage => {
                let (target, samples, internal, w, h) = (a.u(0), a.i(1), a.u(2), a.i(3), a.i(4));
                if target != RENDERBUFFER {
                    return Err(INVALID_ENUM);
                }
                let id = self.renderbuffer;
                if id == 0 {
                    return Err(INVALID_OPERATION);
                }
                let color_float = self.ext("EXT_color_buffer_float") || self.ext("WEBGL_color_buffer_float");
                let color_half = self.ext("EXT_color_buffer_half_float") || color_float && w2;
                let bpp = fmt::renderbuffer_format(self.allowed(), internal, color_float, color_half).ok_or(INVALID_ENUM)? as i64;
                if w < 0 || h < 0 || w > self.limits.renderbuffer || h > self.limits.renderbuffer {
                    return Err(INVALID_VALUE);
                }
                if samples < -1 || samples > self.limits.samples.max(0) && samples > 0 {
                    return Err(if samples < 0 { INVALID_VALUE } else { INVALID_OPERATION });
                }
                let samples = samples.max(0);
                let bytes = w as i64 * h as i64 * bpp * samples.max(1) as i64;
                let old = match self.objects.get(&id).map(|o| &o.data) {
                    Some(Data::Renderbuffer(r)) => r.bytes,
                    _ => 0,
                };
                self.take(b, bytes - old)?;
                if let Some(Obj { data: Data::Renderbuffer(r), bytes: ob, .. }) = self.objects.get_mut(&id) {
                    *ob += bytes - old;
                    *r = RbObj { w, h, internal, samples, bytes };
                }
                self.exec().renderbuffer_storage(samples, internal, w, h);
                Ret::Undefined
            }
            getRenderbufferParameter => {
                let (target, pname) = (a.u(0), a.u(1));
                if target != RENDERBUFFER {
                    return Err(INVALID_ENUM);
                }
                let Some(Obj { data: Data::Renderbuffer(r), .. }) = self.objects.get(&self.renderbuffer) else { return Err(INVALID_OPERATION) };
                match pname {
                    0x8D42 => Ret::Num(r.w as f64),
                    0x8D43 => Ret::Num(r.h as f64),
                    0x8D44 => Ret::Num(if r.internal == 0 { 0x8056 } else { r.internal } as f64),
                    0x8CAB if w2 => Ret::Num(r.samples as f64),
                    0x8D50..=0x8D55 => {
                        let mut out = Vec::new();
                        self.exec().object_param(2, target, 0, pname, &mut out);
                        Ret::Num(out.first().copied().unwrap_or(0.0))
                    }
                    _ => return Err(INVALID_ENUM),
                }
            }
            framebufferRenderbuffer | framebufferTexture2D | framebufferTextureLayer => {
                let (target, at) = (a.u(0), a.u(1));
                let fb = self.fb_target(target).ok_or(INVALID_ENUM)?;
                if !self.attachment_ok(at) {
                    return Err(INVALID_ENUM);
                }
                if fb == 0 {
                    return Err(INVALID_OPERATION);
                }
                let (attach, record) = match op {
                    framebufferRenderbuffer => {
                        if a.u(2) != RENDERBUFFER {
                            return Err(INVALID_ENUM);
                        }
                        let id = a.u(3);
                        self.object(id, Kind::Renderbuffer)?;
                        if id == 0 { (Attach::None, None) } else { (Attach::Renderbuffer(self.name_of(id)), Some(AttachRef::Renderbuffer(id))) }
                    }
                    framebufferTexture2D => {
                        let (tt, id, level) = (a.u(2), a.u(3), a.i(4));
                        if tt != TEXTURE_2D && !(0x8515..=0x851A).contains(&tt) {
                            return Err(INVALID_ENUM);
                        }
                        if id == 0 {
                            (Attach::None, None)
                        } else {
                            self.object(id, Kind::Texture)?;
                            let t = self.tex(id).target;
                            if t != 0 && (t == TEXTURE_CUBE_MAP) != (tt != TEXTURE_2D) || t == 0 {
                                return Err(INVALID_OPERATION);
                            }
                            if level < 0 || !w2 && level != 0 || level > log2(self.limits.texture) {
                                return Err(INVALID_VALUE);
                            }
                            (Attach::Texture { target: tt, name: self.name_of(id), level }, Some(AttachRef::Texture { id, target: tt, level, layer: 0 }))
                        }
                    }
                    _ => {
                        let (id, level, layer) = (a.u(2), a.i(3), a.i(4));
                        if id == 0 {
                            (Attach::None, None)
                        } else {
                            self.object(id, Kind::Texture)?;
                            let t = self.tex(id).target;
                            if t != TEXTURE_3D && t != TEXTURE_2D_ARRAY {
                                return Err(INVALID_OPERATION);
                            }
                            let max_layer = if t == TEXTURE_3D { self.limits.texture3d } else { self.limits.layers };
                            if level < 0 || layer < 0 || layer >= max_layer || level > log2(if t == TEXTURE_3D { self.limits.texture3d } else { self.limits.texture }) {
                                return Err(INVALID_VALUE);
                            }
                            (Attach::Layer { name: self.name_of(id), level, layer }, Some(AttachRef::Texture { id, target: t, level, layer }))
                        }
                    }
                };
                let before = self.record_attachment(fb, at, record);
                self.exec().attach(target, at, attach);
                for id in before {
                    self.forget_unheld(id, b);
                }
                Ret::Undefined
            }
            checkFramebufferStatus => {
                let target = a.u(0);
                self.fb_target(target).ok_or(INVALID_ENUM)?;
                Ret::Num(self.exec().framebuffer_status(target) as f64)
            }
            getFramebufferAttachmentParameter => {
                let (target, at, pname) = (a.u(0), a.u(1), a.u(2));
                let fb = self.fb_target(target).ok_or(INVALID_ENUM)?;
                if fb == 0 {
                    if !w2 || !matches!(at, BACK | 0x1801 | 0x1802) {
                        return Err(if w2 { INVALID_ENUM } else { INVALID_OPERATION });
                    }
                    if pname == 0x8CD0 {
                        let has = match at {
                            0x1801 => self.attrs.depth,
                            0x1802 => self.attrs.stencil,
                            _ => true,
                        };
                        return Ok(Ret::Num(if has { 0x8218 } else { 0 } as f64));
                    }
                    let mut out = Vec::new();
                    let mapped = match at {
                        BACK => COLOR_ATTACHMENT0,
                        0x1801 => DEPTH_ATTACHMENT,
                        _ => STENCIL_ATTACHMENT,
                    };
                    self.exec().object_param(3, target, mapped, pname, &mut out);
                    return Ok(Ret::Num(out.first().copied().unwrap_or(0.0)));
                }
                if !self.attachment_ok(at) {
                    return Err(INVALID_ENUM);
                }
                let Some(Obj { data: Data::Framebuffer(f), .. }) = self.objects.get(&fb) else { return Err(INVALID_OPERATION) };
                let found = f.attachments.iter().find(|(x, _)| *x == at).map(|x| x.1);
                match (pname, found) {
                    (0x8CD0, None) => Ret::Num(0.0),
                    (0x8CD0, Some(AttachRef::Texture { .. })) => Ret::Num(0x1702 as f64),
                    (0x8CD0, Some(AttachRef::Renderbuffer(_))) => Ret::Num(RENDERBUFFER as f64),
                    (0x8CD1, None) if w2 => Ret::Null,
                    (_, None) => return Err(if w2 && pname != 0x8CD1 { INVALID_OPERATION } else { INVALID_ENUM }),
                    (0x8CD1, Some(AttachRef::Texture { id, .. })) => Ret::List(vec![Ret::Num(2.0), Ret::Num(id as f64)]),
                    (0x8CD1, Some(AttachRef::Renderbuffer(id))) => Ret::List(vec![Ret::Num(3.0), Ret::Num(id as f64)]),
                    (0x8CD2, Some(AttachRef::Texture { level, .. })) => Ret::Num(level as f64),
                    (0x8CD3, Some(AttachRef::Texture { target, .. })) => Ret::Num(if (0x8515..=0x851A).contains(&target) { target } else { 0 } as f64),
                    (0x8CD4, Some(AttachRef::Texture { layer, .. })) if w2 => Ret::Num(layer as f64),
                    (0x8CD2..=0x8CD4, _) => return Err(INVALID_ENUM),
                    _ if w2 || pname == 0x8210 && self.ext("EXT_sRGB") || pname == 0x8211 && (self.ext("WEBGL_color_buffer_float") || self.ext("EXT_color_buffer_half_float")) => {
                        if w2 && at == DEPTH_STENCIL_ATTACHMENT && pname == 0x8211 {
                            return Err(INVALID_OPERATION);
                        }
                        let ok = matches!(pname, 0x8210 | 0x8211 | 0x8212..=0x8217);
                        if !ok {
                            return Err(INVALID_ENUM);
                        }
                        let mut out = Vec::new();
                        self.exec().object_param(3, target, at, pname, &mut out);
                        Ret::Num(out.first().copied().unwrap_or(0.0))
                    }
                    _ => return Err(INVALID_ENUM),
                }
            }
            drawBuffers => {
                let bufs: Vec<u32> = (0..a.0.len()).map(|i| a.u(i)).collect();
                if self.draw_fb == 0 {
                    if bufs.len() != 1 || !matches!(bufs[0], BACK | 0) {
                        return Err(INVALID_OPERATION);
                    }
                    self.default_draw = bufs[0];
                } else {
                    if bufs.len() > self.limits.draw_buffers as usize {
                        return Err(INVALID_VALUE);
                    }
                    for (i, &x) in bufs.iter().enumerate() {
                        if x != 0 && x != COLOR_ATTACHMENT0 + i as u32 {
                            return Err(if x == BACK || (COLOR_ATTACHMENT0..COLOR_ATTACHMENT0 + 16).contains(&x) { INVALID_OPERATION } else { INVALID_ENUM });
                        }
                    }
                }
                self.exec().draw_buffers(&bufs);
                Ret::Undefined
            }
            readBuffer => {
                let src = a.u(0);
                if self.read_fb == 0 {
                    if !matches!(src, BACK | 0) {
                        return Err(INVALID_OPERATION);
                    }
                } else if src != 0 && !(COLOR_ATTACHMENT0..COLOR_ATTACHMENT0 + self.limits.color_attachments as u32).contains(&src) {
                    return Err(if src == BACK { INVALID_OPERATION } else { INVALID_ENUM });
                }
                self.exec().read_buffer(src);
                Ret::Undefined
            }
            blitFramebuffer => {
                let src = [a.i(0), a.i(1), a.i(2), a.i(3)];
                let dst = [a.i(4), a.i(5), a.i(6), a.i(7)];
                let (mask, filter) = (a.u(8), a.u(9));
                if mask & !(0x0100 | 0x0400 | 0x4000) != 0 {
                    return Err(INVALID_VALUE);
                }
                if !matches!(filter, 0x2600 | 0x2601) {
                    return Err(INVALID_ENUM);
                }
                if filter == 0x2601 && mask & (0x0100 | 0x0400) != 0 {
                    return Err(INVALID_OPERATION);
                }
                if self.draw_fb == 0 {
                    self.dirty = true;
                }
                self.exec().blit(src, dst, mask, filter);
                Ret::Undefined
            }
            invalidateFramebuffer => {
                let target = a.u(0);
                let fb = self.fb_target(target).ok_or(INVALID_ENUM)?;
                let rect = if a.b(1) {
                    let r = [a.i(2), a.i(3), a.i(4), a.i(5)];
                    if r[2] < 0 || r[3] < 0 {
                        return Err(INVALID_VALUE);
                    }
                    Some(r)
                } else {
                    None
                };
                let list: Vec<u32> = (6..a.0.len()).map(|i| a.u(i)).collect();
                for &x in &list {
                    let ok = if fb == 0 { matches!(x, 0x1800..=0x1802) } else { self.attachment_ok(x) };
                    if !ok {
                        return Err(if fb == 0 || (COLOR_ATTACHMENT0..COLOR_ATTACHMENT0 + 16).contains(&x) { INVALID_OPERATION } else { INVALID_ENUM });
                    }
                }
                self.exec().invalidate(target, &list, rect);
                Ret::Undefined
            }
            getInternalformatParameter => {
                let (target, internal, pname) = (a.u(0), a.u(1), a.u(2));
                if target != RENDERBUFFER || pname != 0x80A9 {
                    return Err(INVALID_ENUM);
                }
                let color_float = self.ext("EXT_color_buffer_float");
                if fmt::renderbuffer_format(self.allowed(), internal, color_float, color_float).is_none() {
                    return Err(INVALID_ENUM);
                }
                let mut out = Vec::new();
                self.exec().object_param(4, target, internal, pname, &mut out);
                Ret::Nums(out)
            }
            readPixels => {
                let (x, y, w, h, format, ty) = (a.i(0), a.i(1), a.i(2), a.i(3), a.u(4), a.u(5));
                if w < 0 || h < 0 {
                    return Err(INVALID_VALUE);
                }
                let bpp = fmt::pixel_bytes(format, ty).ok_or(INVALID_ENUM)? as i64;
                let pbo = if w2 { self.buffers.get(&PIXEL_PACK_BUFFER).copied().unwrap_or(0) } else { 0 };
                let px = self.pixels;
                let pack = (px.pack_row_length as i64, 0, px.pack_skip_pixels as i64, px.pack_skip_rows as i64, 0, px.pack_align as i64);
                let (need, stride) = image_bytes(bpp, w as i64, h as i64, 1, pack).ok_or(INVALID_OPERATION)?;
                match a.bytes_mut(6) {
                    Some(out) => {
                        if pbo != 0 {
                            return Err(INVALID_OPERATION);
                        }
                        let kind = a.kind(6).unwrap_or(1);
                        if !fmt::view_fits(ty, kind as u32) {
                            return Err(INVALID_OPERATION);
                        }
                        let off = a.l(7).checked_mul(view_elem(kind) as i64).ok_or(INVALID_VALUE)?;
                        if off < 0 || off > out.len() as i64 {
                            return Err(INVALID_VALUE);
                        }
                        if (out.len() as i64 - off) < need {
                            return Err(INVALID_OPERATION);
                        }
                        if need == 0 {
                            return Ok(Ret::Undefined);
                        }
                        let dst = &mut out[off as usize..(off + need) as usize];
                        if pack.0 == 0 && pack.2 == 0 && pack.3 == 0 {
                            self.exec().read_pixels([x, y, w, h], format, ty, px.pack_align, Some(dst), 0);
                        } else {
                            // Rows read tight, then put where the pack parameters say.
                            let line = (w as i64 * bpp) as usize;
                            let mut tmp = vec![0u8; line * h as usize];
                            self.exec().read_pixels([x, y, w, h], format, ty, 1, Some(&mut tmp), 0);
                            let skip = (pack.3 * stride + pack.2 * bpp) as usize;
                            for r in 0..h as usize {
                                let s = skip + r * stride as usize;
                                dst[s..s + line].copy_from_slice(&tmp[r * line..(r + 1) * line]);
                            }
                        }
                    }
                    None => {
                        if pbo == 0 {
                            return Err(INVALID_OPERATION);
                        }
                        let off = a.l(7);
                        let size = match self.objects.get(&pbo).map(|o| &o.data) {
                            Some(Data::Buffer(bo)) => bo.size,
                            _ => 0,
                        };
                        if off < 0 || off % attrib_bytes(ty).unwrap_or(1).min(4) != 0 {
                            return Err(INVALID_OPERATION);
                        }
                        if off + need > size {
                            return Err(INVALID_OPERATION);
                        }
                        self.exec().read_pixels([x, y, w, h], format, ty, px.pack_align, None, off);
                    }
                }
                Ret::Undefined
            }
            _ => return self.run_query(op, a, b),
        })
    }
}

impl Context {
    fn run_query(&mut self, op: Op, a: &Args, _b: &mut Budget) -> Result<Ret, u32> {
        use Op::*;
        let w2 = self.version == 2;
        Ok(match op {
            getParameter => return self.parameter(a.u(0)),
            getIndexedParameter => {
                let (target, index) = (a.u(0), a.u(1) as usize);
                let (list, which) = match target {
                    0x8C8F => (self.tf_obj().buffers.clone(), 0),
                    0x8C84 => (self.tf_obj().buffers.clone(), 1),
                    0x8C85 => (self.tf_obj().buffers.clone(), 2),
                    0x8A28 => (self.uniform_bindings.clone(), 0),
                    0x8A29 => (self.uniform_bindings.clone(), 1),
                    0x8A2A => (self.uniform_bindings.clone(), 2),
                    _ => return Err(INVALID_ENUM),
                };
                let e = list.get(index).ok_or(INVALID_VALUE)?;
                Ret::Num(match which {
                    0 => e.0 as f64,
                    1 => e.1 as f64,
                    _ => e.2.max(0) as f64,
                })
            }
            beginQuery => {
                let (target, id) = (a.u(0), a.u(1));
                if !matches!(target, 0x8C2F | 0x8D6A | 0x8C88) {
                    return Err(INVALID_ENUM);
                }
                if id == 0 || self.queries.contains_key(&target) || self.queries.values().any(|q| *q == id) {
                    return Err(INVALID_OPERATION);
                }
                let o = self.object(id, Kind::Query)?.ok_or(INVALID_OPERATION)?;
                if let Data::Query(t) = o.data
                    && t != 0
                    && t != target
                {
                    return Err(INVALID_OPERATION);
                }
                if let Some(o) = self.objects.get_mut(&id) {
                    o.bound = true;
                    o.data = Data::Query(target);
                }
                self.queries.insert(target, id);
                let name = self.name_of(id);
                self.exec().query(true, target, name);
                Ret::Undefined
            }
            endQuery => {
                let target = a.u(0);
                if !matches!(target, 0x8C2F | 0x8D6A | 0x8C88) {
                    return Err(INVALID_ENUM);
                }
                if self.queries.remove(&target).is_none() {
                    return Err(INVALID_OPERATION);
                }
                self.exec().query(false, target, 0);
                Ret::Undefined
            }
            getQuery => {
                let (target, pname) = (a.u(0), a.u(1));
                if !matches!(target, 0x8C2F | 0x8D6A | 0x8C88) || pname != 0x8865 {
                    return Err(INVALID_ENUM);
                }
                Ret::Num(self.queries.get(&target).copied().unwrap_or(0) as f64)
            }
            getQueryParameter => {
                let (id, pname) = (a.u(0), a.u(1));
                if !matches!(pname, 0x8866 | 0x8867) {
                    return Err(INVALID_ENUM);
                }
                let o = self.object(id, Kind::Query)?.ok_or(INVALID_OPERATION)?;
                if !o.bound || self.queries.values().any(|q| *q == id) {
                    return Err(INVALID_OPERATION);
                }
                let name = o.name;
                let v = self.exec().query_result(name, pname);
                if pname == 0x8867 { Ret::Bool(v != 0) } else { Ret::Num(v as f64) }
            }
            fenceSync => {
                if a.u(0) != 0x9117 {
                    return Err(INVALID_ENUM);
                }
                if a.u(1) != 0 {
                    return Err(INVALID_VALUE);
                }
                let name = self.exec().fence();
                if name == 0 {
                    return Ok(Ret::Null);
                }
                let id = self.next;
                self.next += 1;
                self.objects.insert(id, Obj { kind: Kind::Sync, name, deleted: false, bound: true, bytes: 0, data: Data::Sync });
                Ret::Num(id as f64)
            }
            clientWaitSync | waitSync | getSyncParameter => {
                let id = a.u(0);
                let name = self.object(id, Kind::Sync)?.ok_or(INVALID_VALUE)?.name;
                match op {
                    clientWaitSync => {
                        if a.u(1) & !1 != 0 {
                            return Err(INVALID_VALUE);
                        }
                        if a.n(2) > 0.0 {
                            return Err(INVALID_OPERATION);
                        }
                        Ret::Num(self.exec().sync_status(name, a.u(1) & 1 != 0) as f64)
                    }
                    waitSync => {
                        if a.u(1) != 0 || a.n(2) != -1.0 {
                            return Err(INVALID_VALUE);
                        }
                        Ret::Undefined
                    }
                    _ => match a.u(1) {
                        0x9112 => Ret::Num(0x9116 as f64),
                        0x9113 => Ret::Num(0x9117 as f64),
                        0x9115 => Ret::Num(0.0),
                        0x9114 => {
                            let mut out = Vec::new();
                            self.exec().object_param(6, 0, name, 0x9114, &mut out);
                            Ret::Num(out.first().copied().unwrap_or(0x9118 as f64))
                        }
                        _ => return Err(INVALID_ENUM),
                    },
                }
            }
            transformFeedback => {
                let (what, mode) = (a.u(0), a.u(1));
                let t = self.tf_obj();
                let (active, paused) = (t.active, t.paused);
                match what {
                    1 => {
                        if !matches!(mode, 0 | 1 | 4) {
                            return Err(INVALID_ENUM);
                        }
                        if active {
                            return Err(INVALID_OPERATION);
                        }
                        let p = self.linked(self.program).map_err(|_| INVALID_OPERATION)?;
                        let n = p.linked_varyings;
                        if n == 0 {
                            return Err(INVALID_OPERATION);
                        }
                        let need = if p.linked_mode == 0x8C8D { n } else { 1 };
                        if self.tf_obj().buffers.iter().take(need).any(|x| x.0 == 0) {
                            return Err(INVALID_OPERATION);
                        }
                        let program = self.program;
                        let t = self.tf_mut();
                        t.active = true;
                        t.paused = false;
                        t.program = program;
                    }
                    2 => {
                        if !active {
                            return Err(INVALID_OPERATION);
                        }
                        let t = self.tf_mut();
                        t.active = false;
                        t.paused = false;
                    }
                    3 | 4 => {
                        if !active || (what == 3) == paused {
                            return Err(INVALID_OPERATION);
                        }
                        self.tf_mut().paused = what == 3;
                    }
                    _ => return Err(INVALID_ENUM),
                }
                let _ = w2;
                self.exec().transform_feedback(what, mode);
                Ret::Undefined
            }
            flush => {
                self.exec().flush();
                Ret::Undefined
            }
            finish => {
                self.exec().finish();
                Ret::Undefined
            }
            _ => return Err(INVALID_ENUM),
        })
    }

    /// getParameter: the state the front end keeps (bindings as ids, the pixel store, WebGL's strings), the rest
    /// asked of the executor.
    fn parameter(&mut self, pname: u32) -> Result<Ret, u32> {
        let w2 = self.version == 2;
        let id = |v: u32| Ok(Ret::Num(v as f64));
        let u = self.units[self.active_unit as usize];
        match pname {
            0x8894 => return id(self.buffers.get(&ARRAY_BUFFER).copied().unwrap_or(0)),
            0x8895 => return id(self.vao().element),
            0x8B8D => return id(self.program),
            0x8CA6 => return id(self.draw_fb),
            0x8CAA if w2 => return id(self.read_fb),
            0x8CA7 => return id(self.renderbuffer),
            0x8069 => return id(u.t2d),
            0x8514 => return id(u.cube),
            0x806A if w2 => return id(u.t3d),
            0x8C1D if w2 => return id(u.t2da),
            0x8919 if w2 => return id(u.sampler),
            0x85B5 if w2 || self.ext("OES_vertex_array_object") => return id(self.vao),
            0x8E25 if w2 => return id(self.tf),
            0x8F36 | 0x8F37 | 0x8C8F | 0x8A28 if w2 => {
                let t = match pname {
                    0x8C8F => TRANSFORM_FEEDBACK_BUFFER,
                    0x8A28 => UNIFORM_BUFFER,
                    x => x,
                };
                return id(self.buffers.get(&t).copied().unwrap_or(0));
            }
            0x88ED if w2 => return id(self.buffers.get(&PIXEL_PACK_BUFFER).copied().unwrap_or(0)),
            0x88EF if w2 => return id(self.buffers.get(&PIXEL_UNPACK_BUFFER).copied().unwrap_or(0)),
            0x84E0 => return Ok(Ret::Num((0x84C0 + self.active_unit) as f64)),
            0x9240 => return Ok(Ret::Bool(self.pixels.flip_y)),
            0x9241 => return Ok(Ret::Bool(self.pixels.premultiply)),
            0x9243 => return Ok(Ret::Num(self.pixels.colorspace as f64)),
            0x0D05 => return Ok(Ret::Num(self.pixels.pack_align as f64)),
            0x0CF5 => return Ok(Ret::Num(self.pixels.align as f64)),
            0x0D02 if w2 => return Ok(Ret::Num(self.pixels.pack_row_length as f64)),
            0x0D04 if w2 => return Ok(Ret::Num(self.pixels.pack_skip_pixels as f64)),
            0x0D03 if w2 => return Ok(Ret::Num(self.pixels.pack_skip_rows as f64)),
            0x0CF2 if w2 => return Ok(Ret::Num(self.pixels.row_length as f64)),
            0x806E if w2 => return Ok(Ret::Num(self.pixels.image_height as f64)),
            0x0CF4 if w2 => return Ok(Ret::Num(self.pixels.skip_pixels as f64)),
            0x0CF3 if w2 => return Ok(Ret::Num(self.pixels.skip_rows as f64)),
            0x806D if w2 => return Ok(Ret::Num(self.pixels.skip_images as f64)),
            0x1F00 => return Ok(Ret::Str("WebKit".into())),
            0x1F01 => return Ok(Ret::Str("WebKit WebGL".into())),
            0x1F02 => return Ok(Ret::Str(if w2 { "WebGL 2.0 (OpenGL ES 3.0)" } else { "WebGL 1.0 (OpenGL ES 2.0)" }.into())),
            0x8B8C => return Ok(Ret::Str(if w2 { "WebGL GLSL ES 3.00 (OpenGL ES GLSL ES 3.0)" } else { "WebGL GLSL ES 1.0 (OpenGL ES GLSL ES 1.0)" }.into())),
            0x9245 | 0x9246 => {
                if !self.ext("WEBGL_debug_renderer_info") {
                    return Err(INVALID_ENUM);
                }
                let s = self.exec().string(if pname == 0x9245 { 0x1F00 } else { 0x1F01 });
                return Ok(Ret::Str(s));
            }
            0x86A3 => return Ok(Ret::Nums(Vec::new())),
            0x8CDF if !w2 && !self.ext("WEBGL_draw_buffers") => return Err(INVALID_ENUM),
            0x8824 if !w2 && !self.ext("WEBGL_draw_buffers") => return Err(INVALID_ENUM),
            0x8825..=0x8834 => {
                // DRAW_BUFFERi.
                if !w2 && !self.ext("WEBGL_draw_buffers") || pname - 0x8825 >= self.limits.draw_buffers as u32 {
                    return Err(INVALID_ENUM);
                }
                if self.draw_fb == 0 {
                    return Ok(Ret::Num(if pname == 0x8825 { self.default_draw } else { 0 } as f64));
                }
            }
            0x0C02 if w2 && self.read_fb == 0 => {
                return Ok(Ret::Num(BACK as f64));
            }
            0x84FF if !self.ext("EXT_texture_filter_anisotropic") => return Err(INVALID_ENUM),
            0x8B8B if !w2 && !self.ext("OES_standard_derivatives") => return Err(INVALID_ENUM),
            0x0D3A => {
                return Ok(Ret::Nums(vec![self.limits.viewport[0] as f64, self.limits.viewport[1] as f64]));
            }
            0x8869 => return Ok(Ret::Num(self.limits.attribs as f64)),
            0x8B4D => return Ok(Ret::Num(self.units.len() as f64)),
            0x9247 if w2 => return Ok(Ret::Num(0.0)), // MAX_CLIENT_WAIT_TIMEOUT_WEBGL
            // The stencil's references and masks as the page set them (unsigned, unclamped).
            0x0B97 => return Ok(Ret::Num(self.stencil[0].0 as f64)),
            0x8CA3 => return Ok(Ret::Num(self.stencil[1].0 as f64)),
            0x0B93 => return Ok(Ret::Num(self.stencil[0].1 as f64)),
            0x8CA4 => return Ok(Ret::Num(self.stencil[1].1 as f64)),
            0x0B98 => return Ok(Ret::Num(self.stencil[0].2 as f64)),
            0x8CA5 => return Ok(Ret::Num(self.stencil[1].2 as f64)),
            _ => {}
        }
        // Only the names WebGL lists reach the executor.
        if !known_parameter(pname, w2) {
            return Err(INVALID_ENUM);
        }
        let mut out = std::mem::take(&mut self.scratch);
        self.exec().get(pname, &mut out);
        let r = Ret::Nums(out.clone());
        self.scratch = out;
        Ok(r)
    }

    /// The drawing buffer at a new canvas size: made again (cleared), its viewport left as the page set it.
    pub fn resize(&mut self, w: i32, h: i32) -> bool {
        self.asked = (w, h);
        if self.lost {
            return true;
        }
        let max = self.limits.texture.min(self.limits.renderbuffer).min(self.limits.viewport[0]).min(self.limits.viewport[1]).max(1);
        let (nw, nh) = Self::buffer_size(w, h, max, self.max_pixels);
        if (nw, nh) == (self.width, self.height) {
            // The same buffer: cleared, as a canvas's size set again clears it.
            if let Some(e) = self.exec.as_mut() {
                e.clear_drawing_buffer();
            }
            self.dirty = true;
            return true;
        }
        let s = Surface { width: nw, height: nh, alpha: self.attrs.alpha, depth: self.attrs.depth, stencil: self.attrs.stencil, antialias: self.attrs.antialias };
        let ok = self.exec.as_mut().is_some_and(|e| e.resize(&s));
        if ok {
            self.width = nw;
            self.height = nh;
        }
        self.dirty = true;
        ok
    }

    /// The drawing buffer read into `out` (its size, straight RGBA rows from the top): mode 0 a snapshot (toDataURL,
    /// drawImage); 1 shown in its canvas if drawn into since (in the middle of a frame: kept); 2 the same at a frame's
    /// end, after which a buffer not preserved is cleared if it was shown (as a browser does once it composited it).
    /// Whether `out` was written.
    pub fn present(&mut self, out: &mut [u8], mode: u8) -> bool {
        self.presented(out, mode, false)
    }

    /// `present`, `out` going to the canvas's box alone: a texture may stand for its pixels (`shared::mark`).
    pub fn present_shown(&mut self, out: &mut [u8], mode: u8) -> bool {
        self.presented(out, mode, true)
    }

    /// Whether `out` is room for a mark alone, not for this drawing buffer's pixels.
    pub fn marks_only(&self, out: &[u8]) -> bool {
        out.len() == crate::shared::ROOM && !self.holds(out)
    }

    fn holds(&self, out: &[u8]) -> bool {
        out.len() as i64 == self.width as i64 * self.height as i64 * 4
    }

    /// `present_shown` where `out` is room for a mark alone (`marks_only`): a canvas shown by its texture has no need of a
    /// picture's bytes, 33 MB for a screen's at 4K. None: the pixels themselves are needed, and nothing was done.
    pub fn present_marked(&mut self, out: &mut [u8], mode: u8) -> Option<bool> {
        if self.lost {
            return Some(false);
        }
        let read = self.dirty;
        if read {
            let unpremultiply = self.attrs.premultiplied && self.attrs.alpha;
            if !crate::shared::wanted() || !crate::shared::mark(out, self.exec.as_mut()?.present_shared(unpremultiply)?) {
                return None;
            }
        }
        self.gave(read, mode);
        Some(read)
    }

    fn presented(&mut self, out: &mut [u8], mode: u8, shown: bool) -> bool {
        if self.lost || !self.holds(out) {
            return false;
        }
        let read = mode == 0 || self.dirty;
        let unpremultiply = self.attrs.premultiplied && self.attrs.alpha;
        let Some(e) = self.exec.as_mut() else { return false };
        // (By the GPU alone, where the program that shows it says it can.)
        let shared = read && shown && crate::shared::wanted() && e.present_shared(unpremultiply).is_some_and(|texture| crate::shared::mark(out, texture));
        let ok = shared || read && e.present(out, unpremultiply);
        self.gave(read, mode);
        ok
    }

    /// After a present of `mode`, which `read` the drawing buffer or not.
    fn gave(&mut self, read: bool, mode: u8) {
        if mode != 0 && read {
            self.dirty = false;
            self.shown = true;
        }
        if mode == 2 && self.shown {
            self.shown = false;
            if !self.attrs.preserve
                && let Some(e) = self.exec.as_mut()
            {
                e.clear_drawing_buffer();
            }
        }
    }
}
