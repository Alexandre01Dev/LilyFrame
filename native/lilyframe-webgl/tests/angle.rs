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
