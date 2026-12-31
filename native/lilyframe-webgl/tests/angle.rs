//! The platform's executor (ANGLE on macOS), end to end: skipped where there is none.

mod common;
use common::*;
use lilyframe_webgl::{Pages, Ret};

#[test]
fn clear_and_triangle_on_the_platform_s_executor() {
    let mut p = Pages::default();
    let t = std::time::Instant::now();
    let Some((id, _)) = create(&mut p, 8.0, 8.0, 1.0, false) else {
        eprintln!("skipped: no executor on this system");
        return;
    };
    eprintln!("create {:?}", t.elapsed());
    let mut g = G { p: &mut p, id };
    let present = |g: &mut G| {
        let mut px = vec![0u8; 8 * 8 * 4];
        assert_eq!(g.c("present", vec![A::B(&mut px, 1), A::N(0.0)]), Ret::Bool(true));
        px
    };
    g.n("clearColor", &[1.0, 0.0, 0.0, 1.0]);
    g.n("clear", &[16384.0]);
    assert_eq!(g.err(), 0);
    assert_eq!(&present(&mut g)[0..4], &[255, 0, 0, 255]);
    let b = g.object(1.0);
    g.n("bindBuffer", &[0x8892 as f64, b]);
    let mut data: Vec<u8> = [-1.0f32, -1.0, 3.0, -1.0, -1.0, 3.0].iter().flat_map(|f| f.to_le_bytes()).collect();
    g.c("bufferData", vec![A::N(0x8892 as f64), A::N(0.0), A::N(0x88E4 as f64), A::B(&mut data, 7), A::N(4.0), A::N(0.0), A::N(0.0)]);
    let vs = g.object(6.0);
    let fs = g.object(7.0);
    g.c("shaderSource", vec![A::N(vs), A::S("attribute vec2 p; void main(){ gl_Position = vec4(p, 0.0, 1.0); }")]);
    g.c("shaderSource", vec![A::N(fs), A::S("precision mediump float; uniform vec4 c; void main(){ gl_FragColor = c; }")]);
    g.n("compileShader", &[vs]);
    g.n("compileShader", &[fs]);
    assert_eq!(g.n("getShaderParameter", &[vs, 0x8B81 as f64]), Ret::Bool(true));
    let prog = g.object(5.0);
    g.n("attachShader", &[prog, vs]);
    g.n("attachShader", &[prog, fs]);
    g.n("linkProgram", &[prog]);
    assert_eq!(g.n("getProgramParameter", &[prog, 0x8B82 as f64]), Ret::Bool(true), "{:?}", g.n("getProgramInfoLog", &[prog]));
    g.n("useProgram", &[prog]);
    let loc = g.c("getAttribLocation", vec![A::N(prog), A::S("p")]);
    let Ret::Num(loc) = loc else { panic!("{loc:?}") };
    g.n("attribArray", &[loc, 1.0]);
    g.n("vertexAttribPointer", &[loc, 2.0, 0x1406 as f64, 0.0, 0.0, 0.0, 0.0]);
    let Ret::Nums(u) = g.c("getUniformLocation", vec![A::N(prog), A::S("c")]) else { panic!() };
    let mut c: Vec<u8> = [0.0f32, 1.0, 0.0, 1.0].iter().flat_map(|f| f.to_le_bytes()).collect();
    g.c("uniform", vec![A::N(prog), A::N(u[0]), A::N(u[1]), A::N(0x8B52 as f64), A::N(0.0), A::B(&mut c, 7), A::N(0.0), A::N(0.0)]);
    assert_eq!(g.err(), 0);
    g.n("drawArrays", &[4.0, 0.0, 3.0, -1.0]);
    assert_eq!(g.err(), 0);
    g.n("drawArrays", &[4.0, 0.0, 4.0, -1.0]);
    assert_eq!(g.err(), 0x502, "past the buffer, refused before the driver");
    assert_eq!(&present(&mut g)[0..4], &[0, 255, 0, 255]);
    let mut out = vec![0u8; 4];
    g.c("readPixels", vec![A::N(0.0), A::N(0.0), A::N(1.0), A::N(1.0), A::N(0x1908 as f64), A::N(0x1401 as f64), A::B(&mut out, 1), A::N(0.0)]);
    assert_eq!(g.err(), 0);
    assert_eq!(out, [0, 255, 0, 255]);
    eprintln!("memory {}", p.memory());
    // Lost and restored on the real executor.
    call(&mut p, id, "lose", vec![]);
    assert_eq!(p.memory(), 0);
    assert_eq!(call(&mut p, id, "restore", vec![]), Ret::Bool(true));
    let mut g = G { p: &mut p, id };
    g.n("clearColor", &[0.0, 0.0, 1.0, 1.0]);
    g.n("clear", &[16384.0]);
    assert_eq!(&present(&mut g)[0..4], &[0, 0, 255, 255]);
}

/// A WebGL 2 program links without leaving an error (a program given no transform feedback varyings has no buffer
/// mode: the executor must not pass that 0 to GL).
#[test]
fn a_webgl2_program_links_cleanly() {
    let mut p = Pages::default();
    let Some((id, _)) = create(&mut p, 4.0, 4.0, 2.0, false) else {
        eprintln!("skipped: no executor on this system");
        return;
    };
    let mut g = G { p: &mut p, id };
    let vs = g.object(6.0);
    let fs = g.object(7.0);
    g.c("shaderSource", vec![A::N(vs), A::S("#version 300 es\nin vec2 p; void main(){ gl_Position = vec4(p, 0.0, 1.0); }")]);
    g.c("shaderSource", vec![A::N(fs), A::S("#version 300 es\nprecision mediump float; layout(std140) uniform B { vec4 c; }; out vec4 o; void main(){ o = c; }")]);
    g.n("compileShader", &[vs]);
    g.n("compileShader", &[fs]);
    let prog = g.object(5.0);
    g.n("attachShader", &[prog, vs]);
    g.n("attachShader", &[prog, fs]);
    g.n("linkProgram", &[prog]);
    assert_eq!(g.n("getProgramParameter", &[prog, 0x8B82 as f64]), Ret::Bool(true), "{:?}", g.n("getProgramInfoLog", &[prog]));
    assert_eq!(g.err(), 0);
    assert_eq!(g.n("getProgramParameter", &[prog, 0x8A36 as f64]), Ret::Num(1.0), "one uniform block");
}

/// A frame whose last pass left the page's own framebuffer bound (a render target, as three.js's shadow maps and
/// postprocessing do) still shows what was drawn into the drawing buffer; one that drew only into the page's
/// framebuffer shows nothing new. Antialiased, as most pages ask.
#[test]
fn the_drawing_buffer_is_presented_while_a_framebuffer_of_the_page_is_bound() {
    let mut p = Pages::default();
    // create(width, height, version, alpha, depth, stencil, antialias, premultiplied, preserve)
    let args = [8.0, 8.0, 2.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0];
    let Ret::Nums(v) = call(&mut p, 0.0, "create", args.iter().map(|x| A::N(*x)).collect()) else {
        eprintln!("skipped: no executor on this system");
        return;
    };
    let mut g = G { p: &mut p, id: v[0] };
    let present = |g: &mut G, mode: f64| {
        let mut px = vec![0u8; 8 * 8 * 4];
        let r = g.c("present", vec![A::B(&mut px, 1), A::N(mode)]);
        (r, px)
    };
    g.n("clearColor", &[1.0, 0.0, 0.0, 1.0]);
    g.n("clear", &[16384.0]);
    let t = g.object(2.0);
    g.n("bindTexture", &[0x0DE1 as f64, t]);
    g.c("texImage", vec![A::N(0.0), A::N(0x0DE1 as f64), A::N(0.0), A::N(0x8058 as f64), A::N(0.0), A::N(0.0), A::N(0.0), A::N(8.0), A::N(8.0), A::N(1.0), A::N(0.0), A::N(0x1908 as f64), A::N(0x1401 as f64), A::N(0.0), A::Z, A::N(0.0), A::N(2.0)]);
    let fb = g.object(4.0);
    g.n("bindFramebuffer", &[0x8D40 as f64, fb]);
    g.n("framebufferTexture2D", &[0x8D40 as f64, 0x8CE0 as f64, 0x0DE1 as f64, t, 0.0]);
    g.n("clearColor", &[0.0, 1.0, 0.0, 1.0]);
    g.n("clear", &[16384.0]);
    assert_eq!(g.err(), 0);
    // The frame ends with the page's framebuffer bound: the drawing buffer is shown, red.
    let (r, px) = present(&mut g, 2.0);
    assert_eq!(r, Ret::Bool(true));
    assert_eq!(&px[0..4], &[255, 0, 0, 255]);
    assert!(px.chunks_exact(4).all(|p| p == [255, 0, 0, 255]));
    // Its framebuffer still the page's: a clear there is not the drawing buffer's (nothing new to show).
    g.n("clear", &[16384.0]);
    assert_eq!(present(&mut g, 1.0).0, Ret::Bool(false));
    // Bound back to the drawing buffer (null): drawn into and shown again; cleared after the frame shown.
    g.n("bindFramebuffer", &[0x8D40 as f64, 0.0]);
    g.n("clearColor", &[0.0, 0.0, 1.0, 1.0]);
    g.n("clear", &[16384.0]);
    let (r, px) = present(&mut g, 2.0);
    assert_eq!(r, Ret::Bool(true));
    assert_eq!(&px[0..4], &[0, 0, 255, 255]);
    let (r, px) = present(&mut g, 0.0);
    assert_eq!(r, Ret::Bool(true));
    assert_eq!(&px[0..4], &[0, 0, 0, 0], "not preserved: cleared once shown");
    // The page's texture kept the green it was cleared to.
    g.n("bindFramebuffer", &[0x8D40 as f64, fb]);
    let mut out = vec![0u8; 4];
    g.c("readPixels", vec![A::N(0.0), A::N(0.0), A::N(1.0), A::N(1.0), A::N(0x1908 as f64), A::N(0x1401 as f64), A::B(&mut out, 1), A::N(0.0)]);
    assert_eq!(g.err(), 0);
    assert_eq!(out, [0, 255, 0, 255]);
}

/// A program linked again after its shaders were deleted (attached, linked, deleted, linked again: three.js and tdl
/// do it) still links: a deleted shader stays while a program has it. Forgotten with the program, it is freed.
#[test]
fn a_program_links_again_after_its_shaders_were_deleted() {
    let mut p = Pages::default();
    let Some((id, _)) = create(&mut p, 4.0, 4.0, 1.0, false) else {
        eprintln!("skipped: no executor on this system");
        return;
    };
    let mut g = G { p: &mut p, id };
    let vs = g.object(6.0);
    let fs = g.object(7.0);
    g.c("shaderSource", vec![A::N(vs), A::S("attribute vec2 p; void main(){ gl_Position = vec4(p, 0.0, 1.0); }")]);
    g.c("shaderSource", vec![A::N(fs), A::S("precision mediump float; void main(){ gl_FragColor = vec4(1.0); }")]);
    g.n("compileShader", &[vs]);
    g.n("compileShader", &[fs]);
    let prog = g.object(5.0);
    g.n("attachShader", &[prog, vs]);
    g.n("attachShader", &[prog, fs]);
    g.n("linkProgram", &[prog]);
    assert_eq!(g.n("getProgramParameter", &[prog, 0x8B82 as f64]), Ret::Bool(true));
    // Linked again as it is.
    g.n("linkProgram", &[prog]);
    assert_eq!(g.n("getProgramParameter", &[prog, 0x8B82 as f64]), Ret::Bool(true), "again: {:?} {}", g.n("getProgramInfoLog", &[prog]), g.err());
    g.n("deleteObject", &[6.0, vs]);
    g.n("deleteObject", &[7.0, fs]);
    g.c("bindAttribLocation", vec![A::N(prog), A::N(3.0), A::S("p")]);
    g.n("linkProgram", &[prog]);
    assert_eq!(g.n("getProgramParameter", &[prog, 0x8B82 as f64]), Ret::Bool(true), "after the deletes: {:?} {}", g.n("getProgramInfoLog", &[prog]), g.err());
    assert_eq!(g.c("getAttribLocation", vec![A::N(prog), A::S("p")]), Ret::Num(3.0));
    assert_eq!(g.err(), 0);
    // The program deleted too: everything forgotten, nothing left to the driver, no error.
    g.n("deleteObject", &[5.0, prog]);
    assert_eq!(g.err(), 0);
}

/// The drawing buffer's depth and stencil do what WebGL says whenever a page comes to them, though macOS's are made only
/// then, and go when the page has not used them for some pictures (angle.rs, `deepen`): their bits before any use, a first
/// use in the middle of a picture, one after many pictures without, a clear to another depth before the test is on.
#[test]
fn a_depth_and_a_stencil_are_there_whenever_they_are_used() {
    let (color_bit, depth_bit, stencil_bit) = (16384.0, 256.0, 1024.0);
    let (depth_test, stencil_test) = (0x0B71 as f64, 0x0B90 as f64);
    let (red, green, blue) = ([1.0f32, 0.0, 0.0], [0.0f32, 1.0, 0.0], [0.0f32, 0.0, 1.0]);
    for version in [1.0, 2.0] {
        for antialias in [0.0, 1.0] {
            let mut p = Pages::default();
            // create(width, height, version, alpha, depth, stencil, antialias, premultiplied, preserve)
            let args = [8.0, 8.0, version, 1.0, 1.0, 1.0, antialias, 1.0, 0.0];
            let Ret::Nums(v) = call(&mut p, 0.0, "create", args.iter().map(|x| A::N(*x)).collect()) else {
                eprintln!("skipped: no executor on this system");
                return;
            };
            let mut g = G { p: &mut p, id: v[0] };
            assert_eq!((g.n("getParameter", &[0x0D56 as f64]), g.n("getParameter", &[0x0D57 as f64])), (Ret::Nums(vec![24.0]), Ret::Nums(vec![8.0])));
            let b = g.object(1.0);
            g.n("bindBuffer", &[0x8892 as f64, b]);
            let mut data: Vec<u8> = [-1.0f32, -1.0, 3.0, -1.0, -1.0, 3.0].iter().flat_map(|f| f.to_le_bytes()).collect();
            g.c("bufferData", vec![A::N(0x8892 as f64), A::N(0.0), A::N(0x88E4 as f64), A::B(&mut data, 7), A::N(4.0), A::N(0.0), A::N(0.0)]);
            let (vs, fs) = (g.object(6.0), g.object(7.0));
            g.c("shaderSource", vec![A::N(vs), A::S("attribute vec2 p; uniform highp vec4 c; void main(){ gl_Position = vec4(p, c.w, 1.0); }")]);
            g.c("shaderSource", vec![A::N(fs), A::S("precision highp float; uniform highp vec4 c; void main(){ gl_FragColor = vec4(c.xyz, 1.0); }")]);
            g.n("compileShader", &[vs]);
            g.n("compileShader", &[fs]);
            let prog = g.object(5.0);
            g.n("attachShader", &[prog, vs]);
            g.n("attachShader", &[prog, fs]);
            g.n("linkProgram", &[prog]);
            assert_eq!(g.n("getProgramParameter", &[prog, 0x8B82 as f64]), Ret::Bool(true), "{:?}", g.n("getProgramInfoLog", &[prog]));
            g.n("useProgram", &[prog]);
            let Ret::Num(loc) = g.c("getAttribLocation", vec![A::N(prog), A::S("p")]) else { panic!() };
            g.n("attribArray", &[loc, 1.0]);
            g.n("vertexAttribPointer", &[loc, 2.0, 0x1406 as f64, 0.0, 0.0, 0.0, 0.0]);
            let Ret::Nums(u) = g.c("getUniformLocation", vec![A::N(prog), A::S("c")]) else { panic!() };
            // The whole canvas in a colour, at a depth from -1 (near) to 1.
            let fill = |g: &mut G, c: [f32; 3], z: f32| {
                let mut c: Vec<u8> = [c[0], c[1], c[2], z].iter().flat_map(|f| f.to_le_bytes()).collect();
                g.c("uniform", vec![A::N(prog), A::N(u[0]), A::N(u[1]), A::N(0x8B52 as f64), A::N(0.0), A::B(&mut c, 7), A::N(0.0), A::N(0.0)]);
                g.n("drawArrays", &[4.0, 0.0, 3.0, -1.0]);
            };
            let shows = |g: &mut G, c: [f32; 3], when: &str| {
                assert_eq!(g.err(), 0, "{when}");
                let mut px = vec![0u8; 8 * 8 * 4];
                assert_eq!(g.c("present", vec![A::B(&mut px, 1), A::N(2.0)]), Ret::Bool(true));
                let want = [c[0], c[1], c[2], 1.0].map(|v| (v * 255.0) as u8);
                assert!(px.chunks_exact(4).all(|p| p == want), "{when} (WebGL {version}, antialias {antialias}): {:?} in place of {want:?}", &px[..4]);
            };
            let near_hides_far = |g: &mut G, when: &str| {
                g.n("disable", &[depth_test]);
                fill(g, blue, 0.0); // Without the test: no trace in the depth.
                g.n("enable", &[depth_test]);
                fill(g, red, 0.5);
                fill(g, green, 0.8);
                shows(g, red, when);
            };
            near_hides_far(&mut g, "first used in the middle of a picture");
            near_hides_far(&mut g, "again, cleared with the picture");
            g.n("disable", &[depth_test]);
            for _ in 0..300 {
                fill(&mut g, green, 0.0);
                shows(&mut g, green, "without it");
            }
            assert_eq!((g.n("getParameter", &[0x0D56 as f64]), g.n("getParameter", &[0x0D57 as f64])), (Ret::Nums(vec![24.0]), Ret::Nums(vec![8.0])));
            near_hides_far(&mut g, "used again after 300 pictures without");
            g.n("disable", &[depth_test]);
            for _ in 0..300 {
                fill(&mut g, green, 0.0);
                shows(&mut g, green, "without it");
            }
            // Cleared to a depth of its own before the test is on: what is further than that is hidden.
            g.n("clearDepth", &[0.5]);
            g.n("clearColor", &[0.0, 0.0, 1.0, 1.0]);
            g.n("clear", &[color_bit + depth_bit]);
            g.n("enable", &[depth_test]);
            fill(&mut g, green, 0.4);
            shows(&mut g, blue, "behind the depth it was cleared to");
            g.n("clear", &[color_bit + depth_bit]);
            fill(&mut g, green, -0.4);
            shows(&mut g, green, "in front of it");
            g.n("disable", &[depth_test]);
            for _ in 0..300 {
                fill(&mut g, green, 0.0);
                shows(&mut g, green, "without it");
            }
            // The stencil the same.
            g.n("clearStencil", &[1.0]);
            g.n("clear", &[color_bit + stencil_bit]);
            g.n("enable", &[stencil_test]);
            g.n("stencilFuncSeparate", &[0x0408 as f64, 0x0202 as f64, 0.0, 255.0]); // EQUAL
            fill(&mut g, green, 0.0);
            shows(&mut g, blue, "where the stencil is not 0");
            g.n("clear", &[color_bit + stencil_bit]);
            g.n("stencilFuncSeparate", &[0x0408 as f64, 0x0202 as f64, 1.0, 255.0]);
            fill(&mut g, red, 0.0);
            shows(&mut g, red, "where it is 1");
            // At rest, and back.
            p.rest();
            let mut g = G { p: &mut p, id: v[0] };
            g.n("clear", &[color_bit + stencil_bit]);
            fill(&mut g, red, 0.0);
            shows(&mut g, red, "after a rest, the test still on");
        }
    }
}
