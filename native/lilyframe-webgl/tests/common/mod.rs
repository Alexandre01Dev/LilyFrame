//! Shared by the tests: a recording executor (no GPU: the front end's checks are tested anywhere) and contexts driven
//! by their ops' names.
#![allow(dead_code)]

use lilyframe_webgl::front::OP_NAMES;
use lilyframe_webgl::graphic::*;
use lilyframe_webgl::{Arg, Pages, Ret};
use std::cell::{Cell, RefCell};

thread_local! {
    /// The device lost (make_current fails) from now on.
    pub static DEVICE_GONE: Cell<bool> = const { Cell::new(false) };
    /// No executor can be made (as when ANGLE is missing).
    pub static NO_EXECUTOR: Cell<bool> = const { Cell::new(false) };
    /// What reached the executor, one line a call.
    pub static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub fn log(s: String) {
    LOG.with(|l| l.borrow_mut().push(s));
}
/// Calls logged that start with `prefix`.
pub fn logged(prefix: &str) -> usize {
    LOG.with(|l| l.borrow().iter().filter(|s| s.starts_with(prefix)).count())
}
pub fn last(prefix: &str) -> Option<String> {
    LOG.with(|l| l.borrow().iter().rev().find(|s| s.starts_with(prefix)).cloned())
}

pub struct Fake {
    next: Name,
    version: u8,
}

pub fn fake(version: u8, _s: &Surface) -> Option<Box<dyn Executor>> {
    if NO_EXECUTOR.with(|c| c.get()) {
        return None;
    }
    Some(Box::new(Fake { next: 100, version }))
}

impl Executor for Fake {
    fn make_current(&mut self) -> bool {
        !DEVICE_GONE.with(|c| c.get())
    }
    fn get(&mut self, pname: u32, out: &mut Vec<f64>) {
        out.clear();
        match pname {
            0x0D3A => out.extend([4096.0, 4096.0]),
            _ => out.push(match pname {
                0x8869 => 16.0,
                0x8B4D => 32.0,
                0x0D33 | 0x84E8 | 0x851C => 4096.0,
                0x8073 => 1024.0,
                0x88FF => 256.0,
                0x8824 | 0x8CDF => 8.0,
                0x8D57 => 4.0,
                0x8A2F => 24.0,
                0x8A34 => 256.0,
                0x8C8B => 4.0,
                _ => 0.0,
            }),
        }
    }
    fn string(&mut self, _pname: u32) -> String {
        "fake".into()
    }
    fn extensions(&self) -> Vec<&'static str> {
        let mut v = vec!["OES_element_index_uint", "WEBGL_lose_context", "OES_texture_float", "WEBGL_compressed_texture_s3tc"];
        if self.version == 1 {
            v.push("OES_vertex_array_object");
        }
        v
    }
    fn enable_extension(&mut self, _name: &str) -> bool {
        true
    }
    fn resize(&mut self, s: &Surface) -> bool {
        log(format!("resize {} {}", s.width, s.height));
        true
    }
    fn default_framebuffer(&self) -> Name {
        1
    }
    fn present(&mut self, out: &mut [u8], _unpremultiply: bool) -> bool {
        out.fill(7);
        log("present".into());
        true
    }
    fn present_shared(&mut self, _unpremultiply: bool) -> Option<lilyframe_webgl::shared::Texture> {
        log("present_shared".into());
        Some(lilyframe_webgl::shared::Texture { handle: 77, ..Default::default() })
    }
    fn clear_drawing_buffer(&mut self) {
        log("clear_drawing_buffer".into());
    }
    fn create(&mut self, kind: Kind) -> Name {
        self.next += 1;
        log(format!("create {kind:?}"));
        self.next
    }
    fn delete(&mut self, kind: Kind, name: Name) {
        log(format!("delete {kind:?} {name}"));
    }
    fn state(&mut self, _s: State) {}
    fn bind(&mut self, _b: Bind) {}
    fn pixel_store(&mut self, _pname: u32, _value: i32) {}
    fn buffer_data(&mut self, _target: u32, size: usize, data: Option<&[u8]>, _usage: u32) {
        log(format!("buffer_data {size} {}", data.map_or(0, |d| d.len())));
    }
    fn buffer_sub_data(&mut self, _target: u32, offset: usize, data: &[u8]) {
        log(format!("buffer_sub_data {offset} {}", data.len()));
    }
    fn copy_buffer(&mut self, _read: u32, _write: u32, _ro: i64, _wo: i64, _size: i64) {}
    fn get_buffer(&mut self, _target: u32, _offset: i64, out: &mut [u8]) -> bool {
        out.fill(9);
        true
    }
    fn tex_image(&mut self, t: &TexImage) {
        let n = match t.pixels {
            Pixels::Bytes(b) => b.len() as i64,
            Pixels::Offset(o) => -(o as i64),
            Pixels::None => 0,
        };
        log(format!("tex_image {:?} {}x{}x{} {n}", t.op, t.size[0], t.size[1], t.size[2]));
    }
    fn copy_tex(&mut self, _t: u32, _l: i32, _i: u32, _o: [i32; 3], _r: [i32; 4]) {}
    fn tex_param(&mut self, _t: u32, _p: u32, _v: f64) {}
    fn sampler_param(&mut self, _s: Name, _p: u32, _v: f64) {}
    fn generate_mipmap(&mut self, _t: u32) {}
    fn renderbuffer_storage(&mut self, _s: i32, _i: u32, _w: i32, _h: i32) {}
    fn attach(&mut self, _t: u32, _a: u32, _x: Attach) {}
    fn draw_buffers(&mut self, _b: &[u32]) {}
    fn read_buffer(&mut self, _s: u32) {}
    fn blit(&mut self, _s: [i32; 4], _d: [i32; 4], _m: u32, _f: u32) {}
    fn invalidate(&mut self, _t: u32, _a: &[u32], _r: Option<[i32; 4]>) {}
    fn framebuffer_status(&mut self, _t: u32) -> u32 {
        0x8CD5
    }
    fn attrib_pointer(&mut self, _i: u32, _a: AttribPointer) {}
    fn attrib_array(&mut self, _i: u32, _e: bool) {}
    fn attrib_divisor(&mut self, _i: u32, _d: u32) {}
    fn attrib_value(&mut self, _i: u32, _v: Value4) {}
    fn compile(&mut self, _shader: Name, source: &str) -> (bool, String) {
        log(format!("compile {}", source.len()));
        (true, String::new())
    }
    /// Every program: `attribute vec2 p` at 0; `uniform vec4 c`, `uniform sampler2D t`.
    fn link(&mut self, _program: Name, _shaders: &[Name], _attribs: &[(u32, String)], _varyings: &[String], _mode: u32) -> Result<Reflection, String> {
        let u = |name: &str, ty| ActiveUniform { name: name.into(), ty, size: 1, block: -1, offset: -1, array_stride: -1, matrix_stride: -1, row_major: false };
        Ok(Reflection { attribs: vec![Active { name: "p".into(), ty: 0x8B50, size: 1, location: 0 }], uniforms: vec![u("c", 0x8B52), u("t", 0x8B5E)], blocks: Vec::new(), varyings: Vec::new() })
    }
    fn uniform_location(&mut self, _program: Name, name: &str) -> i32 {
        match name {
            "c" => 0,
            "t" => 1,
            _ => -1,
        }
    }
    fn frag_data_location(&mut self, _p: Name, _n: &str) -> i32 {
        0
    }
    fn uniform(&mut self, location: i32, _ty: u32, count: i32, _transpose: bool, data: &[u8]) {
        log(format!("uniform {location} {count} {}", data.len()));
    }
    fn get_uniform(&mut self, _p: Name, _l: i32, _t: u32, out: &mut Vec<f64>) {
        out.clear();
        out.extend([0.0; 4]);
    }
    fn uniform_block_binding(&mut self, _p: Name, _i: u32, _b: u32) {}
    fn shader_precision(&mut self, _s: u32, _p: u32) -> [i32; 3] {
        [127, 127, 23]
    }
    fn clear(&mut self, mask: u32) {
        log(format!("clear {mask:#x}"));
    }
    fn clear_buffer(&mut self, _b: u32, _d: i32, _v: Value4, _s: i32) {}
    fn draw(&mut self, d: &Draw) {
        log(format!("draw {} {} {}", d.first, d.count, d.instances));
    }
    fn read_pixels(&mut self, rect: [i32; 4], _format: u32, _ty: u32, _align: i32, out: Option<&mut [u8]>, _offset: i64) {
        if let Some(o) = out {
            o.fill(5);
        }
        log(format!("read_pixels {}x{}", rect[2], rect[3]));
    }
    fn query(&mut self, _b: bool, _t: u32, _n: Name) {}
    fn query_result(&mut self, _n: Name, _p: u32) -> u64 {
        0
    }
    fn fence(&mut self) -> Name {
        self.next += 1;
        self.next
    }
    fn sync_status(&mut self, _s: Name, _f: bool) -> u32 {
        0x911A
    }
    fn transform_feedback(&mut self, _op: u32, _mode: u32) {}
    fn object_param(&mut self, _w: u32, _t: u32, _a: u32, _p: u32, out: &mut Vec<f64>) {
        out.clear();
    }
    fn flush(&mut self) {}
    fn finish(&mut self) {}
    fn error(&mut self) -> u32 {
        0
    }
    fn lose(&mut self) {
        log("lose".into());
    }
}

pub fn op(name: &str) -> f64 {
    OP_NAMES.iter().position(|n| *n == name).unwrap_or_else(|| panic!("no op {name}")) as f64
}

/// An argument: a number, bytes with their view kind, a string, nothing.
pub enum A<'a> {
    N(f64),
    B(&'a mut [u8], u8),
    S(&'a str),
    Z,
}

pub fn call(p: &mut Pages, ctx: f64, name: &str, args: Vec<A>) -> Ret {
    let mut v = vec![Arg::Num(ctx), Arg::Num(op(name))];
    for a in args {
        v.push(match a {
            A::N(x) => Arg::Num(x),
            A::B(b, kind) => Arg::Bytes { ptr: b.as_mut_ptr(), len: b.len(), kind },
            A::S(s) => Arg::Str(s.to_string()),
            A::Z => Arg::None,
        });
    }
    p.call(&v)
}

/// create(width, height, version, alpha, depth, stencil, antialias, premultiplied, preserve): [id, lost] or None.
pub fn create(p: &mut Pages, w: f64, h: f64, version: f64, preserve: bool) -> Option<(f64, f64)> {
    let args = [w, h, version, 1.0, 1.0, 1.0, 0.0, 1.0, preserve as u8 as f64];
    match call(p, 0.0, "create", args.iter().map(|x| A::N(*x)).collect()) {
        Ret::Nums(v) => Some((v[0], v[1])),
        _ => None,
    }
}

/// A context of a page.
pub struct G<'a> {
    pub p: &'a mut Pages,
    pub id: f64,
}

pub fn context(p: &mut Pages, version: f64) -> G<'_> {
    let (id, _) = create(p, 16.0, 16.0, version, false).expect("a context");
    G { p, id }
}

impl G<'_> {
    pub fn c(&mut self, name: &str, args: Vec<A>) -> Ret {
        call(self.p, self.id, name, args)
    }
    pub fn n(&mut self, name: &str, args: &[f64]) -> Ret {
        call(self.p, self.id, name, args.iter().map(|x| A::N(*x)).collect())
    }
    pub fn num(&mut self, name: &str, args: &[f64]) -> f64 {
        match self.n(name, args) {
            Ret::Num(v) => v,
            r => panic!("{name} gave {r:?}"),
        }
    }
    pub fn err(&mut self) -> u32 {
        self.num("getError", &[]) as u32
    }
    /// The calls just made left exactly `code`.
    pub fn expect(&mut self, code: u32, what: &str) {
        assert_eq!(self.err(), code, "{what}");
        assert_eq!(self.err(), 0, "{what}: an error left");
    }
    pub fn object(&mut self, kind: f64) -> f64 {
        self.num("createObject", &[kind])
    }
    /// A buffer bound to `target` with `bytes` zeroed bytes.
    pub fn buffer(&mut self, target: u32, bytes: usize) -> f64 {
        let b = self.object(1.0);
        self.n("bindBuffer", &[target as f64, b]);
        let mut data = vec![0u8; bytes];
        self.c("bufferData", vec![A::N(target as f64), A::N(0.0), A::N(0x88E4 as f64), A::B(&mut data, 1), A::N(1.0), A::N(0.0), A::N(0.0)]);
        b
    }
    /// A linked program (the fake's: `p` at 0, `c` a vec4, `t` a sampler) in use, and an array buffer of `floats`
    /// floats at attribute 0 (vec2), enabled.
    pub fn ready(&mut self, floats: usize) -> (f64, f64) {
        let vs = self.object(6.0);
        let fs = self.object(7.0);
        self.c("shaderSource", vec![A::N(vs), A::S("attribute vec2 p; void main() { gl_Position = vec4(p, 0.0, 1.0); }")]);
        self.c("shaderSource", vec![A::N(fs), A::S("precision mediump float; uniform vec4 c; uniform sampler2D t; void main() { gl_FragColor = c + texture2D(t, vec2(0.0)); }")]);
        self.n("compileShader", &[vs]);
        self.n("compileShader", &[fs]);
        let p = self.object(5.0);
        self.n("attachShader", &[p, vs]);
        self.n("attachShader", &[p, fs]);
        self.n("linkProgram", &[p]);
        assert_eq!(self.n("getProgramParameter", &[p, 0x8B82 as f64]), Ret::Bool(true));
        self.n("useProgram", &[p]);
        let b = self.buffer(0x8892, floats * 4);
        self.n("attribArray", &[0.0, 1.0]);
        self.n("vertexAttribPointer", &[0.0, 2.0, 0x1406 as f64, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(self.err(), 0, "ready");
        (p, b)
    }
}
