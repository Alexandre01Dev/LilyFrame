//! A decoder's picture on OpenGL without its pixels passing through the CPU: the two planes of its IOSurface bound as
//! they are, one small pass that makes RGB of them into an ordinary texture, which the engine draws as any other. (It
//! takes foreign texture names; Metal's side of it does not: `Host::picture_texture` copies there.)

use lilyframe_host::media::player::Picture;
use std::ffi::{c_char, c_void};

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLGetCurrentContext() -> *mut c_void;
    fn CGLTexImageIOSurface2D(ctx: *mut c_void, target: u32, internal: u32, w: i32, h: i32, format: u32, kind: u32, surface: *mut c_void, plane: u32) -> i32;
    fn glGenTextures(n: i32, out: *mut u32);
    fn glDeleteTextures(n: i32, ids: *const u32);
    fn glBindTexture(target: u32, id: u32);
    fn glActiveTexture(unit: u32);
    fn glTexImage2D(target: u32, level: i32, internal: i32, w: i32, h: i32, border: i32, format: u32, kind: u32, pixels: *const c_void);
    fn glTexParameteri(target: u32, name: u32, value: i32);
    fn glBindSampler(unit: u32, sampler: u32);
    fn glGenFramebuffers(n: i32, out: *mut u32);
    fn glDeleteFramebuffers(n: i32, ids: *const u32);
    fn glBindFramebuffer(target: u32, id: u32);
    fn glFramebufferTexture2D(target: u32, attachment: u32, textarget: u32, tex: u32, level: i32);
    fn glCheckFramebufferStatus(target: u32) -> u32;
    fn glGenVertexArrays(n: i32, out: *mut u32);
    fn glDeleteVertexArrays(n: i32, ids: *const u32);
    fn glBindVertexArray(id: u32);
    fn glCreateShader(kind: u32) -> u32;
    fn glShaderSource(shader: u32, count: i32, text: *const *const c_char, lengths: *const i32);
    fn glCompileShader(shader: u32);
    fn glDeleteShader(shader: u32);
    fn glCreateProgram() -> u32;
    fn glDeleteProgram(program: u32);
    fn glAttachShader(program: u32, shader: u32);
    fn glLinkProgram(program: u32);
    fn glGetProgramiv(program: u32, name: u32, out: *mut i32);
    fn glUseProgram(program: u32);
    fn glGetUniformLocation(program: u32, name: *const c_char) -> i32;
    fn glUniform1i(at: i32, v: i32);
    fn glUniform2f(at: i32, x: f32, y: f32);
    fn glUniform4fv(at: i32, count: i32, v: *const f32);
    fn glGetIntegerv(name: u32, out: *mut i32);
    fn glGetBooleanv(name: u32, out: *mut u8);
    fn glIsEnabled(what: u32) -> u8;
    fn glEnable(what: u32);
    fn glDisable(what: u32);
    fn glColorMask(r: u8, g: u8, b: u8, a: u8);
    fn glViewport(x: i32, y: i32, w: i32, h: i32);
    fn glDrawArrays(mode: u32, first: i32, count: i32);
}

const TEXTURE_2D: u32 = 0x0DE1;
const TEXTURE_RECTANGLE: u32 = 0x84F5;
const TEXTURE0: u32 = 0x84C0;
const FRAMEBUFFER: u32 = 0x8D40;
const DRAW_FRAMEBUFFER: u32 = 0x8CA9;
const READ_FRAMEBUFFER: u32 = 0x8CA8;
/// What the pass turns off: blending, the scissor, depth, stencil, culling, sRGB writes.
const TESTS: [u32; 6] = [0x0BE2, 0x0C11, 0x0B71, 0x0B90, 0x0B44, 0x8DB9];

const VERTEX: &str = "#version 150\nvoid main() { gl_Position = vec4(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0, 0.0, 1.0); }\n";
/// (The picture's first row is the texture's, as an uploaded one's.)
const FRAGMENT: &str = "#version 150\n\
uniform sampler2DRect luma, chroma, veil; uniform int veiled; uniform vec2 half_; uniform vec4 rows[3]; out vec4 colour;\n\
void main() { vec4 v = vec4(texture(luma, gl_FragCoord.xy).r, texture(chroma, gl_FragCoord.xy * half_).rg, 1.0);\n\
vec3 c = clamp(vec3(dot(rows[0], v), dot(rows[1], v), dot(rows[2], v)), 0.0, 1.0);\n\
float a = veiled == 0 ? 1.0 : texture(veil, gl_FragCoord.xy).r;\n\
colour = vec4(veiled == 2 ? min(c / max(a, 1.0 / 255.0), 1.0) : c, a); }\n";

/// The pass and what it is drawn with, of one window's context.
pub struct Planes {
    program: u32,
    vao: u32,
    fbo: u32,
    /// Luma, chroma, alpha.
    planes: [u32; 3],
    veiled: i32,
    half: i32,
    rows: i32,
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceGetPlaneCount(s: *mut c_void) -> usize;
    fn IOSurfaceGetWidthOfPlane(s: *mut c_void, plane: usize) -> usize;
    fn IOSurfaceGetHeightOfPlane(s: *mut c_void, plane: usize) -> usize;
}

fn get(name: u32) -> i32 {
    let mut v = 0;
    // SAFETY: names of one integer each (below), a context current.
    unsafe { glGetIntegerv(name, &mut v) };
    v
}

/// What the engine had set, put back when dropped: it keeps its own account of it.
struct Saved {
    program: i32,
    vao: i32,
    draw: i32,
    read: i32,
    unit: i32,
    bound: [(i32, i32, i32); 3],
    viewport: [i32; 4],
    mask: [u8; 4],
    tests: [bool; TESTS.len()],
}

impl Saved {
    fn take() -> Saved {
        let (mut viewport, mut mask) = ([0; 4], [0u8; 4]);
        let unit = get(0x84E0);
        let bound = [0, 1, 2].map(|n| {
            // SAFETY: units every context has.
            unsafe { glActiveTexture(TEXTURE0 + n) };
            (get(0x8069), get(0x84F6), get(0x8919))
        });
        // SAFETY: four values each.
        let tests = unsafe {
            glGetIntegerv(0x0BA2, viewport.as_mut_ptr());
            glGetBooleanv(0x0C23, mask.as_mut_ptr());
            TESTS.map(|t| glIsEnabled(t) != 0)
        };
        Saved { program: get(0x8B8D), vao: get(0x85B5), draw: get(0x8CA6), read: get(0x8CAA), unit, bound, viewport, mask, tests }
    }
}

impl Drop for Saved {
    fn drop(&mut self) {
        // SAFETY: names the context gave as bound.
        unsafe {
            for (n, (flat, rectangle, sampler)) in self.bound.iter().enumerate() {
                glActiveTexture(TEXTURE0 + n as u32);
                glBindTexture(TEXTURE_2D, *flat as u32);
                glBindTexture(TEXTURE_RECTANGLE, *rectangle as u32);
                glBindSampler(n as u32, *sampler as u32);
            }
            glActiveTexture(self.unit as u32);
            glUseProgram(self.program as u32);
            glBindVertexArray(self.vao as u32);
            glBindFramebuffer(DRAW_FRAMEBUFFER, self.draw as u32);
            glBindFramebuffer(READ_FRAMEBUFFER, self.read as u32);
            let [x, y, w, h] = self.viewport;
            glViewport(x, y, w, h);
            let [r, g, b, a] = self.mask;
            glColorMask(r, g, b, a);
            for (t, on) in TESTS.iter().zip(self.tests) {
                if on { glEnable(*t) } else { glDisable(*t) }
            }
        }
    }
}

fn shader(kind: u32, text: &str) -> u32 {
    // SAFETY: a text and its length, alive through the call.
    unsafe {
        let s = glCreateShader(kind);
        glShaderSource(s, 1, &text.as_ptr().cast(), &(text.len() as i32));
        glCompileShader(s);
        s
    }
}

impl Planes {
    /// None where the context takes no such program.
    pub fn new() -> Option<Planes> {
        if !crate::view_surface::gl_current() {
            return None;
        }
        // SAFETY: a context is current; every name made here is ours.
        unsafe {
            let program = glCreateProgram();
            for s in [shader(0x8B31, VERTEX), shader(0x8B30, FRAGMENT)] {
                glAttachShader(program, s);
                glDeleteShader(s);
            }
            glLinkProgram(program);
            let mut linked = 0;
            glGetProgramiv(program, 0x8B82, &mut linked);
            if linked == 0 {
                glDeleteProgram(program);
                return None;
            }
            let was = get(0x8B8D);
            glUseProgram(program);
            glUniform1i(glGetUniformLocation(program, c"luma".as_ptr()), 0);
            glUniform1i(glGetUniformLocation(program, c"chroma".as_ptr()), 1);
            glUniform1i(glGetUniformLocation(program, c"veil".as_ptr()), 2);
            glUseProgram(was as u32);
            let mut p = Planes { program, vao: 0, fbo: 0, planes: [0; 3], veiled: glGetUniformLocation(program, c"veiled".as_ptr()), half: glGetUniformLocation(program, c"half_".as_ptr()), rows: glGetUniformLocation(program, c"rows".as_ptr()) };
            glGenVertexArrays(1, &mut p.vao);
            glGenFramebuffers(1, &mut p.fbo);
            glGenTextures(3, p.planes.as_mut_ptr());
            Some(p)
        }
    }

    /// The picture drawn into `texture` (0: one is made; one of another size is made again under its name). None when its
    /// surface is not of planes of 8 bits, or a step was refused: its pixels are then copied. Straight colours, as the
    /// engine blends every texture.
    pub fn draw(&self, picture: &dyn Picture, texture: u32, same_size: bool) -> Option<u32> {
        let surface = picture.surface();
        let (w, h) = picture.size();
        // SAFETY: the surface lives as long as the picture; a context is current (its owner's window).
        let ctx = unsafe { CGLGetCurrentContext() };
        let veil = picture.veil();
        let planes = if surface.is_null() { 0 } else { unsafe { IOSurfaceGetPlaneCount(surface) } };
        if ctx.is_null() || w == 0 || h == 0 || !(2..=3).contains(&planes) {
            return None;
        }
        // SAFETY: as above.
        let size = |surface, plane| unsafe { (IOSurfaceGetWidthOfPlane(surface, plane), IOSurfaceGetHeightOfPlane(surface, plane)) };
        let (luma, chroma) = (size(surface, 0), size(surface, 1));
        if luma.0 < w as usize || luma.1 < h as usize || chroma.0 == 0 || chroma.1 == 0 {
            return None;
        }
        // (An opaque picture's third unit is given its luma: a sampler without a texture is told of at each draw.)
        let (veil_of, plane, veiled) = match veil {
            Some(v) if v.surface.is_null() => return None,
            Some(v) => (v.surface, v.plane, 1 + i32::from(v.premultiplied)),
            None => (surface, 0, 0),
        };
        let alpha = size(veil_of, plane as usize);
        if alpha.0 < w as usize || alpha.1 < h as usize {
            return None;
        }
        let _saved = Saved::take();
        let made = texture == 0;
        let mut texture = texture;
        // SAFETY: names of ours, sizes the surface told; the texture has the size of the viewport.
        unsafe {
            glActiveTexture(TEXTURE0);
            if made {
                glGenTextures(1, &mut texture);
            }
            if made || !same_size {
                glBindTexture(TEXTURE_2D, texture);
                glTexImage2D(TEXTURE_2D, 0, 0x8058, w as i32, h as i32, 0, 0x1908, 0x1401, std::ptr::null());
                for (name, value) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] {
                    glTexParameteri(TEXTURE_2D, name, value);
                }
            }
            let mut bound = true;
            let all = [(surface, 0, luma, 0x8229, 0x1903), (surface, 1, chroma, 0x822B, 0x8227), (veil_of, plane, alpha, 0x8229, 0x1903)];
            for (n, (from, plane, (pw, ph), internal, format)) in all.into_iter().enumerate() {
                glActiveTexture(TEXTURE0 + n as u32);
                glBindSampler(n as u32, 0);
                glBindTexture(TEXTURE_RECTANGLE, self.planes[n]);
                bound &= CGLTexImageIOSurface2D(ctx, TEXTURE_RECTANGLE, internal, pw as i32, ph as i32, format, 0x1401, from, plane) == 0;
                for (name, value) in [(0x2801, 0x2601), (0x2800, 0x2601), (0x2802, 0x812F), (0x2803, 0x812F)] {
                    glTexParameteri(TEXTURE_RECTANGLE, name, value);
                }
            }
            glBindFramebuffer(FRAMEBUFFER, self.fbo);
            glFramebufferTexture2D(FRAMEBUFFER, 0x8CE0, TEXTURE_2D, texture, 0);
            let drawn = bound && glCheckFramebufferStatus(FRAMEBUFFER) == 0x8CD5;
            if drawn {
                for t in TESTS {
                    glDisable(t);
                }
                glColorMask(1, 1, 1, 1);
                glViewport(0, 0, w as i32, h as i32);
                glUseProgram(self.program);
                glUniform1i(self.veiled, veiled);
                glUniform2f(self.half, chroma.0 as f32 / luma.0 as f32, chroma.1 as f32 / luma.1 as f32);
                glUniform4fv(self.rows, 3, picture.colour().rows().as_ptr().cast());
                glBindVertexArray(self.vao);
                glDrawArrays(4, 0, 3);
            }
            glFramebufferTexture2D(FRAMEBUFFER, 0x8CE0, TEXTURE_2D, 0, 0);
            if !drawn {
                if made {
                    glDeleteTextures(1, &texture);
                }
                return None;
            }
        }
        Some(texture)
    }
}

/// A texture `draw` made, let go of.
pub fn delete(texture: u32) {
    if crate::view_surface::gl_current() {
        // SAFETY: a name of ours.
        unsafe { glDeleteTextures(1, &texture) };
    }
}

impl Drop for Planes {
    fn drop(&mut self) {
        if !crate::view_surface::gl_current() {
            return;
        }
        // SAFETY: names of ours, in the window's context (one of another window ignores names it has not).
        unsafe {
            glDeleteProgram(self.program);
            glDeleteVertexArrays(1, &self.vao);
            glDeleteFramebuffers(1, &self.fbo);
            glDeleteTextures(3, self.planes.as_ptr());
        }
    }
}
