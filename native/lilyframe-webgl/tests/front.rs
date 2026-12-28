//! The front end's checks, over a recording executor (no GPU): what a hostile page sends is refused before any
//! executor sees it; memory, contexts and loss are bounded and accounted for.

mod common;
use common::*;
use lilyframe_webgl::{Pages, Ret};

const ARRAY: f64 = 0x8892 as f64;
const ELEMENTS: f64 = 0x8893 as f64;
const FLOAT: f64 = 0x1406 as f64;
const TEX2D: f64 = 0x0DE1 as f64;
const RGBA: f64 = 0x1908 as f64;
const UBYTE: f64 = 0x1401 as f64;
const USHORT: f64 = 0x1403 as f64;
const INVALID_ENUM: u32 = 0x500;
const INVALID_VALUE: u32 = 0x501;
const INVALID_OPERATION: u32 = 0x502;
const OUT_OF_MEMORY: u32 = 0x505;

fn page() -> Pages {
    Pages::with_executor(fake)
}

#[test]
fn draws_check_every_attribute_against_its_buffer() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    g.ready(6); // three vec2 vertices
    g.n("drawArrays", &[4.0, 0.0, 3.0, -1.0]);
    g.expect(0, "three vertices");
    let draws = logged("draw ");
    g.n("drawArrays", &[4.0, 0.0, 4.0, -1.0]);
    g.expect(INVALID_OPERATION, "a fourth vertex past the buffer");
    g.n("drawArrays", &[4.0, 1.0, 3.0, -1.0]);
    g.expect(INVALID_OPERATION, "first + count past the buffer");
    g.n("drawArrays", &[4.0, 2147483647.0, 2147483647.0, -1.0]);
    g.expect(INVALID_OPERATION, "first + count overflowing 32 bits");
    g.n("drawArrays", &[4.0, -1.0, 3.0, -1.0]);
    g.expect(INVALID_VALUE, "a negative first");
    g.n("drawArrays", &[7.0, 0.0, 3.0, -1.0]);
    g.expect(INVALID_ENUM, "an unknown mode");
    // A stride or offset that puts the last vertex out.
    g.n("vertexAttribPointer", &[0.0, 2.0, FLOAT, 0.0, 0.0, 4.0, 0.0]);
    g.n("drawArrays", &[4.0, 0.0, 3.0, -1.0]);
    g.expect(INVALID_OPERATION, "an offset of 4 bytes");
    g.n("vertexAttribPointer", &[0.0, 2.0, FLOAT, 0.0, 0.0, 9007199254740991.0, 0.0]);
    g.expect(INVALID_OPERATION, "an offset not a multiple of 4");
    g.n("vertexAttribPointer", &[0.0, 2.0, FLOAT, 0.0, 0.0, 4294967296.0, 0.0]);
    g.n("drawArrays", &[4.0, 0.0, 1.0, -1.0]);
    g.expect(INVALID_OPERATION, "an offset of 2^32");
    assert_eq!(logged("draw "), draws, "no refused draw reached the executor");
}

#[test]
fn indices_are_checked_against_the_vertices() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    g.ready(6);
    let e = g.object(1.0);
    g.n("bindBuffer", &[ELEMENTS, e]);
    let mut idx: Vec<u8> = [0u16, 1, 2, 5].iter().flat_map(|x| x.to_ne_bytes()).collect();
    g.c("bufferData", vec![A::N(ELEMENTS), A::N(0.0), A::N(0x88E4 as f64), A::B(&mut idx, 4), A::N(2.0), A::N(0.0), A::N(0.0)]);
    g.expect(0, "indices");
    g.n("drawElements", &[4.0, 3.0, USHORT, 0.0, -1.0]);
    g.expect(0, "0, 1, 2");
    g.n("drawElements", &[4.0, 3.0, USHORT, 2.0, -1.0]);
    g.expect(INVALID_OPERATION, "index 5 of three vertices");
    g.n("drawElements", &[4.0, 3.0, USHORT, 1.0, -1.0]);
    g.expect(INVALID_OPERATION, "an offset not a multiple of 2");
    g.n("drawElements", &[4.0, 4.0, USHORT, 2.0, -1.0]);
    g.expect(INVALID_OPERATION, "past the element buffer");
    g.n("drawElements", &[4.0, 3.0, 0x1405 as f64, 0.0, -1.0]);
    g.expect(INVALID_ENUM, "UNSIGNED_INT without OES_element_index_uint");
    // The indices changed after: checked again.
    let mut small: Vec<u8> = [0u16, 1, 2, 1].iter().flat_map(|x| x.to_ne_bytes()).collect();
    g.c("bufferSubData", vec![A::N(ELEMENTS), A::N(0.0), A::B(&mut small, 4), A::N(2.0), A::N(0.0), A::N(0.0)]);
    g.n("drawElements", &[4.0, 3.0, USHORT, 2.0, -1.0]);
    g.expect(0, "index 1 now");
}

#[test]
fn buffer_bounds_and_overflow() {
    let mut p = page();
    let mut g = context(&mut p, 2.0);
    g.buffer(0x8892, 16);
    let mut four = vec![1u8; 4];
    g.c("bufferSubData", vec![A::N(ARRAY), A::N(12.0), A::B(&mut four, 1), A::N(1.0), A::N(0.0), A::N(0.0)]);
    g.expect(0, "the last 4 bytes");
    g.c("bufferSubData", vec![A::N(ARRAY), A::N(13.0), A::B(&mut four, 1), A::N(1.0), A::N(0.0), A::N(0.0)]);
    g.expect(INVALID_VALUE, "one byte past");
    g.c("bufferSubData", vec![A::N(ARRAY), A::N(9007199254740991.0), A::B(&mut four, 1), A::N(1.0), A::N(0.0), A::N(0.0)]);
    g.expect(INVALID_VALUE, "2^53");
    g.c("bufferSubData", vec![A::N(ARRAY), A::N(-1.0), A::B(&mut four, 1), A::N(1.0), A::N(0.0), A::N(0.0)]);
    g.expect(INVALID_VALUE, "a negative offset");
    // srcOffset and length (WebGL 2) within the view only.
    let mut eight = vec![0u8; 8];
    g.c("bufferSubData", vec![A::N(ARRAY), A::N(0.0), A::B(&mut eight, 4), A::N(2.0), A::N(3.0), A::N(2.0)]);
    g.expect(INVALID_VALUE, "elements 3 and 4 of a view of 4");
    // getBufferSubData into a view too short.
    let mut out = vec![0u8; 8];
    g.c("getBufferSubData", vec![A::N(ARRAY), A::N(12.0), A::B(&mut out, 1), A::N(1.0), A::N(0.0), A::N(0.0)]);
    g.expect(INVALID_VALUE, "8 bytes from 12 of 16");
    g.c("getBufferSubData", vec![A::N(ARRAY), A::N(8.0), A::B(&mut out, 1), A::N(1.0), A::N(0.0), A::N(0.0)]);
    g.expect(0, "8 bytes from 8");
    assert_eq!(out, [9; 8]);
    g.n("bindBuffer", &[ARRAY, 0.0]);
    g.c("bufferSubData", vec![A::N(ARRAY), A::N(0.0), A::B(&mut four, 1), A::N(1.0), A::N(0.0), A::N(0.0)]);
    g.expect(INVALID_OPERATION, "no buffer bound");
}

#[test]
fn memory_is_bounded_per_page() {
    let mut p = page();
    let (a, _) = create(&mut p, 16.0, 16.0, 1.0, false).unwrap();
    let mut g = G { p: &mut p, id: a };
    let b = g.object(1.0);
    g.n("bindBuffer", &[ARRAY, b]);
    let mb = |n: f64| n * 1048576.0;
    g.n("bufferData", &[ARRAY, mb(600.0), 0x88E4 as f64]);
    g.expect(OUT_OF_MEMORY, "600 MB");
    g.n("bufferData", &[ARRAY, mb(250.0), 0x88E4 as f64]);
    g.expect(0, "250 MB");
    let c = g.object(1.0);
    g.n("bindBuffer", &[ARRAY, c]);
    g.n("bufferData", &[ARRAY, mb(250.0), 0x88E4 as f64]);
    g.expect(0, "500 MB");
    let d = g.object(1.0);
    g.n("bindBuffer", &[ARRAY, d]);
    g.n("bufferData", &[ARRAY, mb(250.0), 0x88E4 as f64]);
    g.expect(OUT_OF_MEMORY, "750 MB");
    assert!(p.memory() > (500 << 20) && p.memory() <= (512 << 20), "{}", p.memory());
    // Another context of the page shares the bound.
    let (other, _) = create(&mut p, 16.0, 16.0, 1.0, false).unwrap();
    let mut h = G { p: &mut p, id: other };
    let e = h.object(1.0);
    h.n("bindBuffer", &[ARRAY, e]);
    h.n("bufferData", &[ARRAY, mb(20.0), 0x88E4 as f64]);
    h.expect(OUT_OF_MEMORY, "20 MB more in another context");
    // Deleting gives the bytes back.
    let mut g = G { p: &mut p, id: a };
    g.n("deleteObject", &[1.0, b]);
    g.n("bindBuffer", &[ARRAY, d]);
    g.n("bufferData", &[ARRAY, mb(250.0), 0x88E4 as f64]);
    g.expect(0, "250 MB after a deletion");
    // A canvas past the bound is made smaller, never refused nor allowed past.
    let (big, _) = create(&mut p, 100000.0, 100000.0, 1.0, false).unwrap();
    let g = G { p: &mut p, id: big };
    let Ret::Nums(s) = call(g.p, big, "drawingSize", vec![]) else { panic!() };
    assert!(s[0] <= 4096.0 && s[1] <= 4096.0 && s[0] * s[1] * 16.0 <= (12 << 20) as f64, "{s:?}");
    // Destroying them gives everything back.
    for id in [a, other, big] {
        call(&mut p, id, "destroy", vec![]);
    }
    assert_eq!(p.memory(), 0);
    assert_eq!(p.count(), 0);
}

/// A texture of 4096 x 4096 (64 MB, null data: zeroed) made and bound.
fn big_texture(g: &mut G) -> f64 {
    let t = g.object(2.0);
    g.n("bindTexture", &[TEX2D, t]);
    g.c("texImage", vec![A::N(0.0), A::N(TEX2D), A::N(0.0), A::N(RGBA), A::N(0.0), A::N(0.0), A::N(0.0), A::N(4096.0), A::N(4096.0), A::N(1.0), A::N(0.0), A::N(RGBA), A::N(UBYTE), A::N(0.0), A::Z, A::N(0.0), A::N(2.0)]);
    g.expect(0, "64 MB");
    t
}

#[test]
fn a_deleted_texture_gives_its_memory_back_at_once() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    let empty = g.p.memory();
    let t = big_texture(&mut g);
    assert!(g.p.memory() >= empty + (64 << 20));
    g.n("deleteObject", &[2.0, t]);
    assert_eq!(g.p.memory(), empty, "back as soon as it is deleted");
    // Twelve of them in a row (768 MB in all, past the page's bound), each deleted: never refused, never held.
    for _ in 0..12 {
        let t = big_texture(&mut g);
        g.n("deleteObject", &[2.0, t]);
        assert_eq!(g.p.memory(), empty);
    }
}

#[test]
fn a_deleted_texture_attached_to_a_framebuffer_comes_back_with_it() {
    const FB: f64 = 0x8D40 as f64;
    const COLOR0: f64 = 0x8CE0 as f64;
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    let empty = g.p.memory();
    // Deleted while a framebuffer (not bound) holds it: kept, as GL keeps it, until the framebuffer goes.
    let t = big_texture(&mut g);
    let fb = g.object(4.0);
    g.n("bindFramebuffer", &[FB, fb]);
    g.n("framebufferTexture2D", &[FB, COLOR0, TEX2D, t, 0.0]);
    g.n("bindFramebuffer", &[FB, 0.0]);
    g.n("deleteObject", &[2.0, t]);
    assert!(g.p.memory() >= empty + (64 << 20), "held by the framebuffer");
    g.n("deleteObject", &[4.0, fb]);
    assert_eq!(g.p.memory(), empty, "the framebuffer and its texture back together");
    // Deleted while attached, then another texture attached in its place: back then.
    let t = big_texture(&mut g);
    let fb = g.object(4.0);
    g.n("bindFramebuffer", &[FB, fb]);
    g.n("framebufferTexture2D", &[FB, COLOR0, TEX2D, t, 0.0]);
    g.n("bindFramebuffer", &[FB, 0.0]);
    g.n("deleteObject", &[2.0, t]);
    g.n("bindFramebuffer", &[FB, fb]);
    let small = g.object(2.0);
    g.n("bindTexture", &[TEX2D, small]);
    g.c("texImage", vec![A::N(0.0), A::N(TEX2D), A::N(0.0), A::N(RGBA), A::N(0.0), A::N(0.0), A::N(0.0), A::N(4.0), A::N(4.0), A::N(1.0), A::N(0.0), A::N(RGBA), A::N(UBYTE), A::N(0.0), A::Z, A::N(0.0), A::N(2.0)]);
    g.n("framebufferTexture2D", &[FB, COLOR0, TEX2D, small, 0.0]);
    g.expect(0, "a small texture attached");
    assert!(g.p.memory() < empty + (1 << 20), "the replaced texture back: {}", g.p.memory() - empty);
    // Deleted while the bound framebuffer holds it: detached (GL ES's rule), back at once.
    let before = g.p.memory();
    let t = big_texture(&mut g);
    g.n("framebufferTexture2D", &[FB, COLOR0, TEX2D, t, 0.0]);
    g.expect(0, "attached to the bound framebuffer");
    g.n("deleteObject", &[2.0, t]);
    assert_eq!(g.p.memory(), before);
    g.n("bindFramebuffer", &[FB, 0.0]);
}

#[test]
fn the_drawing_buffer_is_charged_what_it_takes() {
    let mut p = page();
    // create(width, height, version, alpha, depth, stencil, antialias, premultiplied, preserve)
    let make = |p: &mut Pages, depth: f64, stencil: f64| match call(p, 0.0, "create", [100.0, 50.0, 1.0, 1.0, depth, stencil, 0.0, 1.0, 0.0].iter().map(|x| A::N(*x)).collect()) {
        Ret::Nums(v) => v[0],
        _ => panic!("a context"),
    };
    let a = make(&mut p, 1.0, 1.0);
    assert_eq!(p.memory(), 100 * 50 * 16, "colours, depth and stencil, the presented copy, the page's");
    call(&mut p, a, "destroy", vec![]);
    let a = make(&mut p, 0.0, 0.0);
    assert_eq!(p.memory(), 100 * 50 * 12, "no depth nor stencil: 4 bytes less a pixel");
    // Its size set again: charged at the new one.
    call(&mut p, a, "resize", vec![A::N(200.0), A::N(100.0)]);
    assert_eq!(p.memory(), 200 * 100 * 12);
    call(&mut p, a, "destroy", vec![]);
    assert_eq!(p.memory(), 0);
    assert_eq!(lilyframe_webgl::front::PAGE_MEMORY, 512 << 20);
}

#[test]
fn objects_of_another_context_are_refused() {
    let mut p = page();
    let (a, _) = create(&mut p, 8.0, 8.0, 2.0, false).unwrap();
    let (b, _) = create(&mut p, 8.0, 8.0, 2.0, false).unwrap();
    let mut ga = G { p: &mut p, id: a };
    let buf = ga.object(1.0);
    let mut gb = G { p: &mut p, id: b };
    // webgl.js passes another context's object as 0xFFFFFFFF; an id this context never gave is refused alike.
    gb.n("bindBuffer", &[ARRAY, 4294967295.0]);
    gb.expect(INVALID_OPERATION, "a foreign buffer");
    gb.n("bindBuffer", &[ARRAY, buf + 1000.0]);
    gb.expect(INVALID_OPERATION, "an id never given");
    gb.n("deleteObject", &[1.0, 4294967295.0]);
    gb.expect(INVALID_OPERATION, "deleting a foreign buffer");
    assert_eq!(gb.n("isObject", &[1.0, 4294967295.0]), Ret::Bool(false));
    // A buffer bound as an element buffer cannot become an array buffer (WebGL's rule).
    let mut ga = G { p: &mut p, id: a };
    ga.n("bindBuffer", &[ELEMENTS, buf]);
    ga.n("bindBuffer", &[ARRAY, buf]);
    ga.expect(INVALID_OPERATION, "an element buffer bound as an array buffer");
}

#[test]
fn unknown_enums_never_reach_the_executor() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    for (op, args) in [("getParameter", vec![0x1234 as f64]), ("enable", vec![0x0DE1 as f64]), ("getParameter", vec![0x8C8F as f64]),
        ("blendFuncSeparate", vec![0x1234 as f64, 1.0, 1.0, 1.0]), ("hint", vec![0x8B8B as f64, 0x1100 as f64]), ("pixelStorei", vec![0x0CF2 as f64, 0.0]),
        ("createObject", vec![99.0]), ("bindBuffer", vec![0x8C8E as f64, 0.0])]
    {
        g.n(op, &args);
        g.expect(INVALID_ENUM, op);
    }
    // A WebGL 2 name in a WebGL 1 context.
    g.n("getParameter", &[0x8D57 as f64]);
    g.expect(INVALID_ENUM, "MAX_SAMPLES in WebGL 1");
    // Extensions only as the front end checks them (no compressed formats), and only once enabled.
    let Ret::List(names) = g.n("extensions", &[]) else { panic!() };
    assert!(!names.contains(&Ret::Str("WEBGL_compressed_texture_s3tc".into())));
    assert_eq!(g.c("enableExtension", vec![A::S("WEBGL_compressed_texture_s3tc")]), Ret::Null);
    assert_eq!(g.c("enableExtension", vec![A::S("oes_element_index_uint")]), Ret::Str("OES_element_index_uint".into()));
}

#[test]
fn textures_check_sizes_levels_and_data() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    let t = g.object(2.0);
    g.n("bindTexture", &[TEX2D, t]);
    // texImage(op, target, level, internal, x, y, z, w, h, d, border, format, type, srcKind, src, srcOffset, dims)
    let tex = |g: &mut G, level: f64, w: f64, h: f64, data: Option<(&mut Vec<u8>, u8)>| {
        let (kind, src) = match data {
            Some((d, k)) => (1.0, A::B(d, k)),
            None => (0.0, A::Z),
        };
        g.c("texImage", vec![A::N(0.0), A::N(TEX2D), A::N(level), A::N(RGBA), A::N(0.0), A::N(0.0), A::N(0.0), A::N(w), A::N(h), A::N(1.0), A::N(0.0), A::N(RGBA), A::N(UBYTE), A::N(kind), src, A::N(0.0), A::N(2.0)]);
    };
    let mut d64 = vec![0u8; 64];
    let mut d63 = vec![0u8; 63];
    tex(&mut g, 0.0, 4.0, 4.0, Some((&mut d64, 1)));
    g.expect(0, "4x4 from 64 bytes");
    assert_eq!(last("tex_image").unwrap(), "tex_image Image 4x4x1 64");
    tex(&mut g, 0.0, 4.0, 4.0, Some((&mut d63, 1)));
    g.expect(INVALID_OPERATION, "63 bytes");
    tex(&mut g, 0.0, 4.0, 4.0, Some((&mut d64, 7)));
    g.expect(INVALID_OPERATION, "a Float32Array for UNSIGNED_BYTE");
    tex(&mut g, 0.0, 5000.0, 4.0, None);
    g.expect(INVALID_VALUE, "past MAX_TEXTURE_SIZE");
    tex(&mut g, 13.0, 1.0, 1.0, None);
    g.expect(INVALID_VALUE, "a level past log2(MAX_TEXTURE_SIZE)");
    tex(&mut g, 0.0, -1.0, 4.0, None);
    g.expect(INVALID_VALUE, "a negative width");
    tex(&mut g, 1.0, 3.0, 3.0, None);
    g.expect(INVALID_VALUE, "a level of a size other than WebGL 1 allows for NPOT");
    // The unpack alignment counts: 3 RGB pixels a row of 4-aligned rows need 12 + 9 bytes for two rows.
    g.n("pixelStorei", &[0x0CF5 as f64, 3.0]);
    g.expect(INVALID_VALUE, "an alignment of 3");
    g.n("bindTexture", &[TEX2D, 0.0]);
    tex(&mut g, 0.0, 4.0, 4.0, None);
    g.expect(INVALID_OPERATION, "no texture bound");
}

#[test]
fn feedback_loops_are_refused() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    g.ready(6);
    let t = g.object(2.0);
    g.n("bindTexture", &[TEX2D, t]);
    g.c("texImage", vec![A::N(0.0), A::N(TEX2D), A::N(0.0), A::N(RGBA), A::N(0.0), A::N(0.0), A::N(0.0), A::N(4.0), A::N(4.0), A::N(1.0), A::N(0.0), A::N(RGBA), A::N(UBYTE), A::N(0.0), A::Z, A::N(0.0), A::N(2.0)]);
    let fb = g.object(4.0);
    g.n("bindFramebuffer", &[0x8D40 as f64, fb]);
    g.n("framebufferTexture2D", &[0x8D40 as f64, 0x8CE0 as f64, TEX2D, t, 0.0]);
    g.expect(0, "a framebuffer of the texture");
    // The sampler `t` reads unit 0, where the texture is bound: drawn into and sampled at once.
    g.n("drawArrays", &[4.0, 0.0, 3.0, -1.0]);
    g.expect(INVALID_OPERATION, "a feedback loop");
    g.n("bindTexture", &[TEX2D, 0.0]);
    g.n("drawArrays", &[4.0, 0.0, 3.0, -1.0]);
    g.expect(0, "the texture unbound");
    // copyTexImage2D from the framebuffer the level is attached to.
    g.n("bindTexture", &[TEX2D, t]);
    g.n("copyTexImage2D", &[TEX2D, 0.0, RGBA, 0.0, 0.0, 4.0, 4.0, 0.0]);
    g.expect(INVALID_OPERATION, "copying a level into itself");
}

#[test]
fn read_pixels_checks_the_destination() {
    let mut p = page();
    let mut g = context(&mut p, 2.0);
    let rp = |g: &mut G, w: f64, h: f64, dst: &mut Vec<u8>, kind: u8, off: f64| {
        g.c("readPixels", vec![A::N(0.0), A::N(0.0), A::N(w), A::N(h), A::N(RGBA), A::N(UBYTE), A::B(dst, kind), A::N(off)]);
    };
    let mut small = vec![0u8; 63];
    rp(&mut g, 4.0, 4.0, &mut small, 1, 0.0);
    g.expect(INVALID_OPERATION, "63 bytes for 4x4");
    let mut ok = vec![0u8; 68];
    rp(&mut g, 4.0, 4.0, &mut ok, 1, 4.0);
    g.expect(0, "64 bytes from 4");
    assert_eq!(&ok[..4], &[0; 4], "nothing written before dstOffset");
    assert_eq!(&ok[4..], &[5; 64][..]);
    rp(&mut g, 4.0, 4.0, &mut ok, 1, 5.0);
    g.expect(INVALID_OPERATION, "64 bytes from 5 of 68");
    rp(&mut g, 4.0, 4.0, &mut ok, 7, 0.0);
    g.expect(INVALID_OPERATION, "a Float32Array for UNSIGNED_BYTE");
    rp(&mut g, -1.0, 4.0, &mut ok, 1, 0.0);
    g.expect(INVALID_VALUE, "a negative width");
    // A huge rectangle: refused by its size, never allocated.
    rp(&mut g, 2147483647.0, 2147483647.0, &mut ok, 1, 0.0);
    assert_ne!(g.err(), 0);
}

#[test]
fn uniforms_check_program_type_and_length() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    let (prog, _) = g.ready(6);
    let Ret::Nums(c) = g.c("getUniformLocation", vec![A::N(prog), A::S("c")]) else { panic!() };
    let set = |g: &mut G, setter: f64, data: &mut Vec<u8>, kind: u8| {
        g.c("uniform", vec![A::N(prog), A::N(c[0]), A::N(c[1]), A::N(setter), A::N(0.0), A::B(data, kind), A::N(0.0), A::N(0.0)]);
    };
    let mut four = vec![0u8; 16];
    let mut three = vec![0u8; 12];
    set(&mut g, 0x8B52 as f64, &mut four, 7);
    g.expect(0, "a vec4");
    assert!(last("uniform").unwrap().starts_with("uniform 0 1 16"));
    set(&mut g, 0x8B52 as f64, &mut three, 7);
    g.expect(INVALID_VALUE, "three floats for a vec4");
    set(&mut g, 0x8B51 as f64, &mut three, 7);
    g.expect(INVALID_OPERATION, "a vec3 setter for a vec4");
    set(&mut g, 0x8B52 as f64, &mut four, 5);
    g.expect(INVALID_VALUE, "an Int32Array for floats");
    g.n("useProgram", &[0.0]);
    set(&mut g, 0x8B52 as f64, &mut four, 7);
    g.expect(INVALID_OPERATION, "a program not in use");
    // A location of the program before it was linked again.
    g.n("useProgram", &[prog]);
    g.n("linkProgram", &[prog]);
    set(&mut g, 0x8B52 as f64, &mut four, 7);
    g.expect(INVALID_OPERATION, "a location of an earlier link");
    // A sampler set past the units.
    let Ret::Nums(t) = g.c("getUniformLocation", vec![A::N(prog), A::S("t")]) else { panic!() };
    let mut unit: Vec<u8> = 99i32.to_ne_bytes().to_vec();
    g.c("uniform", vec![A::N(prog), A::N(t[0]), A::N(t[1]), A::N(0x1404 as f64), A::N(0.0), A::B(&mut unit, 5), A::N(0.0), A::N(0.0)]);
    g.expect(INVALID_VALUE, "unit 99 of 32");
    // Names: too long, reserved, or of characters GLSL does not have.
    assert_eq!(g.c("getUniformLocation", vec![A::N(prog), A::S("webgl_x")]), Ret::Null);
    assert_eq!(g.c("getUniformLocation", vec![A::N(prog), A::S("c$")]), Ret::Null);
    g.expect(INVALID_VALUE, "a name with $");
    let long = "a".repeat(257);
    g.c("getAttribLocation", vec![A::N(prog), A::S(&long)]);
    g.expect(INVALID_VALUE, "a name of 257 characters");
}

#[test]
fn shaders_are_checked_before_their_compiler() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    let vs = g.object(6.0);
    let before = logged("compile");
    let long = format!("void main() {{ float {}; }}", "a".repeat(257));
    for bad in ["void main() { float webgl_x = 1.0; }", "#version 300 es\nvoid main() {}", "void main() { gl_Position = vec4(\"\"); }", "void main() {} $", &long] {
        g.c("shaderSource", vec![A::N(vs), A::S(bad)]);
        g.n("compileShader", &[vs]);
        assert_eq!(g.n("getShaderParameter", &[vs, 0x8B81 as f64]), Ret::Bool(false), "{bad}");
        let Ret::Str(log) = g.n("getShaderInfoLog", &[vs]) else { panic!() };
        assert!(log.contains("ERROR"), "{bad}: {log}");
    }
    assert_eq!(logged("compile"), before, "none reached the compiler");
}

#[test]
fn a_lost_context_answers_as_webgl_says_and_is_restored_empty() {
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    let (_, buf) = g.ready(6);
    let id = g.id;
    assert!(p.memory() > 0);
    call(&mut p, id, "lose", vec![]);
    let mut g = G { p: &mut p, id };
    assert_eq!(g.n("createObject", &[1.0]), Ret::Null);
    assert_eq!(g.n("drawArrays", &[4.0, 0.0, 3.0, -1.0]), Ret::Null);
    assert_eq!(g.err(), 0x9242, "CONTEXT_LOST_WEBGL once");
    assert_eq!(g.err(), 0);
    let mut out = vec![0u8; 16 * 16 * 4];
    assert_eq!(g.c("present", vec![A::B(&mut out, 1), A::N(2.0)]), Ret::Null, "a lost context presents nothing");
    assert_eq!(p.memory(), 0, "its memory given back");
    // Restored: a new context, its old objects invalid.
    assert_eq!(call(&mut p, id, "restore", vec![]), Ret::Bool(true));
    let mut g = G { p: &mut p, id };
    g.n("bindBuffer", &[ARRAY, buf]);
    g.expect(INVALID_OPERATION, "a buffer of before the loss");
    let b = g.object(1.0);
    assert!(b > buf, "names never given twice");
    assert_eq!(call(&mut p, id, "restore", vec![]), Ret::Bool(false), "not lost");
}

#[test]
fn a_device_gone_loses_the_context() {
    let mut p = page();
    let mut g = context(&mut p, 2.0);
    g.ready(6);
    DEVICE_GONE.with(|c| c.set(true));
    assert_eq!(g.n("drawArrays", &[4.0, 0.0, 3.0, -1.0]), Ret::Null);
    let mut out = vec![0u8; 16 * 16 * 4];
    assert_eq!(g.c("present", vec![A::B(&mut out, 1), A::N(2.0)]), Ret::Null);
    assert_eq!(g.err(), 0x9242);
    DEVICE_GONE.with(|c| c.set(false));
    assert_eq!(p.memory(), 0);
}

#[test]
fn contexts_are_bounded_and_need_an_executor() {
    let mut p = page();
    let ids: Vec<f64> = (0..16).map(|_| create(&mut p, 4.0, 4.0, 1.0, false).unwrap().0).collect();
    assert_eq!(p.count(), 16);
    let (_, lost) = create(&mut p, 4.0, 4.0, 1.0, false).unwrap();
    assert_eq!(lost, ids[0], "the oldest is lost for the seventeenth");
    assert_eq!(p.count(), 16);
    NO_EXECUTOR.with(|c| c.set(true));
    assert_eq!(call(&mut p, 0.0, "create", [4.0, 4.0, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 0.0].iter().map(|x| A::N(*x)).collect()), Ret::Null);
    assert_eq!(call(&mut p, ids[0], "restore", vec![]), Ret::Bool(false));
    NO_EXECUTOR.with(|c| c.set(false));
    // Unknown contexts and ops: null, nothing else.
    assert_eq!(call(&mut p, 12345.0, "clear", vec![A::N(16384.0)]), Ret::Null);
    assert_eq!(p.call(&[lilyframe_webgl::Arg::Num(ids[1]), lilyframe_webgl::Arg::Num(99999.0)]), Ret::Null);
    // Nothing at all asks for the ops' names (op 0), as webgl.js's setup does.
    assert!(matches!(p.call(&[]), Ret::List(_)));
}

#[test]
fn frames_present_only_what_was_drawn_and_clear_after() {
    for preserve in [false, true] {
        let mut p = page();
        let (id, _) = create(&mut p, 4.0, 4.0, 1.0, preserve).unwrap();
        let mut g = G { p: &mut p, id };
        let mut out = vec![0u8; 64];
        let present = |g: &mut G, out: &mut Vec<u8>, mode: f64| g.c("present", vec![A::B(out, 1), A::N(mode)]);
        let shown = logged("present");
        assert_eq!(present(&mut g, &mut out, 1.0), Ret::Bool(false), "nothing drawn yet");
        g.n("clear", &[16384.0]);
        assert_eq!(present(&mut g, &mut out, 1.0), Ret::Bool(true), "drawn: shown mid-frame");
        assert_eq!(present(&mut g, &mut out, 1.0), Ret::Bool(false), "not drawn since");
        let cleared = logged("clear_drawing_buffer");
        present(&mut g, &mut out, 2.0);
        assert_eq!(logged("clear_drawing_buffer") - cleared, if preserve { 0 } else { 1 }, "preserve {preserve}");
        present(&mut g, &mut out, 2.0);
        assert_eq!(logged("clear_drawing_buffer") - cleared, if preserve { 0 } else { 1 }, "cleared once a frame shown");
        assert_eq!(present(&mut g, &mut out, 0.0), Ret::Bool(true), "a snapshot whenever asked");
        assert_eq!(logged("present") - shown, 2);
        let mut wrong = vec![0u8; 60];
        assert_eq!(present(&mut g, &mut wrong, 0.0), Ret::Bool(false), "a destination of another size");
    }
}

/// A canvas shown is given as a mark, for which no room of the picture's size is asked; the pixels are when no texture may
/// stand for them, and nothing was done before they are.
#[test]
fn a_canvas_shown_by_its_texture_asks_no_room_for_its_pixels() {
    use lilyframe_webgl::shared;
    let mut p = page();
    let (id, _) = create(&mut p, 5.0, 4.0, 1.0, false).unwrap();
    let mut g = G { p: &mut p, id };
    let mut mark = vec![0u8; shared::ROOM];
    let show = |g: &mut G, out: &mut Vec<u8>, mode: f64| g.c("present", vec![A::B(out, 1), A::N(mode), A::N(1.0)]);
    assert_eq!(show(&mut g, &mut mark, 1.0), Ret::Bool(false), "nothing drawn yet");
    g.n("clear", &[16384.0]);
    let cleared = logged("clear_drawing_buffer");
    assert_eq!(show(&mut g, &mut mark, 2.0), Ret::Num(1.0), "nobody opens such textures: the pixels are asked for");
    assert_eq!(logged("clear_drawing_buffer"), cleared, "and are still there");
    assert_eq!(show(&mut g, &mut vec![0u8; 80], 2.0), Ret::Bool(true));
    #[cfg(windows)]
    {
        // SAFETY: Windows's environment may be written while other threads read it; no other test asks for it.
        unsafe { std::env::set_var(shared::WANTED, "0123456789abcdef0123456789abcdef") };
        g.n("clear", &[16384.0]);
        // (The log is looked through by the beginnings of its lines.)
        let read = || logged("present") - logged("present_shared");
        let (pixels, cleared) = (read(), logged("clear_drawing_buffer"));
        assert_eq!(show(&mut g, &mut mark, 1.0), Ret::Bool(true));
        assert_eq!(shared::marked(&mark).map(|t| t.handle), Some(77));
        assert_eq!(show(&mut g, &mut mark, 1.0), Ret::Bool(false), "not drawn since");
        assert_eq!(show(&mut g, &mut mark, 2.0), Ret::Bool(false), "the frame's end");
        assert_eq!((read(), logged("clear_drawing_buffer")), (pixels, cleared + 1), "never read, cleared once shown");
    }
}

#[test]
fn a_shader_deleted_while_attached_stays_for_the_next_link() {
    // The executor attaches a program's shaders for its link only: a shader the page deleted while a program has it
    // reaches the executor's delete only once no program has it.
    let mut p = page();
    let mut g = context(&mut p, 1.0);
    let (prog, _) = g.ready(6);
    let Ret::Nums(sh) = g.n("getAttachedShaders", &[prog]) else { panic!() };
    let freed = || logged("delete VertexShader") + logged("delete FragmentShader");
    let before = freed();
    g.n("deleteObject", &[6.0, sh[0]]);
    g.n("deleteObject", &[7.0, sh[1]]);
    g.n("linkProgram", &[prog]);
    assert_eq!(g.n("getProgramParameter", &[prog, 0x8B82 as f64]), Ret::Bool(true));
    g.expect(0, "linked again after its shaders were deleted");
    assert_eq!(freed(), before, "freed while the program has them");
    // The program deleted, not in use: it goes, and its shaders with it.
    g.n("useProgram", &[0.0]);
    g.n("deleteObject", &[5.0, prog]);
    g.expect(0, "the program deleted");
    assert_eq!(freed(), before + 2, "its shaders freed with it");
}

/// A page at rest loses the contexts it made only to know the graphics card (small, never shown, empty, not called for a
/// while), not the others; one it had made again is kept.
#[cfg(windows)]
#[test]
fn a_context_made_for_nothing_is_lost_at_rest() {
    let still = std::time::Duration::from_millis(3100);
    let mut p = page();
    let (probe, _) = create(&mut p, 300.0, 150.0, 1.0, false).expect("a probe");
    let (shown, _) = create(&mut p, 300.0, 150.0, 1.0, false).expect("one that is seen");
    let (large, _) = create(&mut p, 400.0, 400.0, 1.0, false).expect("a large one");
    let mut out = vec![0u8; 300 * 150 * 4];
    G { p: &mut p, id: shown }.c("present", vec![A::B(&mut out, 1), A::N(2.0), A::N(2.0)]);
    p.rest();
    assert_eq!(p.count(), 3, "just called: each may be in use");
    std::thread::sleep(still);
    p.rest();
    assert_eq!(p.count(), 2, "the probe alone");
    for (id, what) in [(shown, "the one seen"), (large, "the large one")] {
        assert_eq!(G { p: &mut p, id }.err(), 0, "{what}");
    }
    assert_eq!(G { p: &mut p, id: probe }.err(), 0x9242, "CONTEXT_LOST_WEBGL, as from a browser with too many");
    assert_eq!(call(&mut p, probe, "restore", vec![]), Ret::Bool(true));
    std::thread::sleep(still);
    p.rest();
    assert_eq!(p.count(), 3, "made again for the page: it has a use");
}

/// An object the page names no more (its wrapper collected) goes only once nothing uses it: a texture made in the call that
/// binds it, as many a page does, was deleted at the first collection, and every call about it failed from then on.
#[test]
fn what_a_page_names_no_more_stays_while_it_is_used() {
    let mut p = page();
    let mut g = context(&mut p, 2.0);
    let kept = |g: &mut G, kind: f64, o: f64| g.n("deleteObject", &[kind, o, 1.0]) == Ret::Bool(false);
    const FRAMEBUFFER: f64 = 0x8D40 as f64;
    let (t, other) = (g.object(2.0), g.object(2.0));
    g.n("bindTexture", &[TEX2D, t]);
    assert!(kept(&mut g, 2.0, t), "bound");
    assert!(!kept(&mut g, 2.0, other), "used by nothing");
    // (Attached to a framebuffer, bound no more.)
    let f = g.object(4.0);
    g.n("bindFramebuffer", &[FRAMEBUFFER, f]);
    g.n("framebufferTexture2D", &[FRAMEBUFFER, 0x8CE0 as f64, TEX2D, t, 0.0]);
    g.n("bindTexture", &[TEX2D, 0.0]);
    assert!(kept(&mut g, 2.0, t), "attached");
    assert!(kept(&mut g, 4.0, f), "the framebuffer bound");
    g.n("bindFramebuffer", &[FRAMEBUFFER, 0.0]);
    assert!(!kept(&mut g, 4.0, f), "bound no more");
    assert!(!kept(&mut g, 2.0, t), "gone with it");
    // (A buffer of a vertex array.)
    let (b, v) = (g.object(1.0), g.object(8.0));
    g.n("bindVertexArray", &[v]);
    g.n("bindBuffer", &[ARRAY, b]);
    assert!(kept(&mut g, 1.0, b), "bound");
    g.n("vertexAttribPointer", &[0.0, 2.0, 0x1406 as f64, 0.0, 0.0, 0.0, 0.0]);
    g.n("bindBuffer", &[ARRAY, 0.0]);
    g.n("bindVertexArray", &[0.0]);
    assert!(kept(&mut g, 1.0, b), "read by a vertex array");
    assert!(!kept(&mut g, 8.0, v), "a vertex array bound no more");
    assert!(!kept(&mut g, 1.0, b), "read by none");
    // (Deleted by the page: gone from where it was bound, as ever.)
    let t = g.object(2.0);
    g.n("bindTexture", &[TEX2D, t]);
    assert_ne!(g.n("deleteObject", &[2.0, t]), Ret::Bool(false));
    assert_eq!(g.err(), 0);
}
