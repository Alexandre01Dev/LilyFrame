//! WebGL in a page (src/webgl.js over native/lilyframe-webgl): a context per canvas and kind, its pixels given to the
//! host as a 2D context's are, every argument checked before the driver (bounds, enums, objects of another context),
//! the page's memory bounded, context loss and restore, the contexts freed with their page. On macOS the executor is
//! the system's ANGLE; elsewhere there is none yet and getContext answers null (what the last test checks).

use super::*;

const PAGE_WITH_CANVASES: &str = r##"{"href":"file:///site/page.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"head","a":{},"c":[]},{"i":3,"t":"body","a":{},"c":[
  {"i":20,"t":"canvas","a":{"id":"a","width":"4","height":"2"},"c":[]},
  {"i":21,"t":"canvas","a":{"id":"b","width":"3","height":"3"},"c":[]}]}]}]}}"##;

fn page() -> World {
    let w = World::new();
    w.call("__lily_load", PAGE_WITH_CANVASES);
    w.call("__lily_run", "");
    w
}

/// Whether this machine has an executor (the tests of drawing need one).
fn has_webgl(w: &World) -> bool {
    w.eval("String(!!document.createElement('canvas').getContext('webgl'))") == "true"
}

/// The script gives a mark the room the crate looks for: another number, and no canvas shows anything, without an error.
#[test]
fn the_script_and_the_crate_give_a_mark_the_same_room() {
    let room = lilyframe_webgl::shared::ROOM;
    let script = include_str!("webgl.js");
    assert!(script.contains(&format!("st.mark = new Uint8ClampedArray({room})")) && script.contains(&format!("st.w * st.h * 4 === {room})")));
}

#[test]
#[cfg(target_os = "macos")]
fn a_webgl_canvas_draws_and_its_pixels_reach_the_host() {
    let w = page();
    assert!(has_webgl(&w), "the system's ANGLE: a WebGL context");
    let out = w.eval(
        "{ const gl = document.getElementById('a').getContext('webgl');
         gl.clearColor(1, 0, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT);
         const px = new Uint8Array(4); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
         [Object.prototype.toString.call(gl), gl.drawingBufferWidth, gl.drawingBufferHeight, px.join(','), gl.getError()].join(' ') }",
    );
    assert_eq!(out, "[object WebGLRenderingContext] 4 2 255,0,0,255 0");
    w.call("__lily_mutations", "");
    let shown = w.host.canvases.iter().rev().find(|c| c.id == 20).expect("the host is given the canvas");
    assert_eq!((shown.w, shown.h), (4, 2));
    assert_eq!(shown.rgba, [255, 0, 0, 255].repeat(8));
    // Read back through the 2D path: drawImage of the WebGL canvas, toDataURL.
    let out = w.eval(
        "{ const gl = document.getElementById('a').getContext('webgl');
           gl.clearColor(0, 0, 1, 1); gl.clear(gl.COLOR_BUFFER_BIT);
           const c = document.createElement('canvas'); c.width = 4; c.height = 2;
           const x = c.getContext('2d'); x.drawImage(gl.canvas, 0, 0);
           Array.from(x.getImageData(1, 1, 1, 1).data).join(',') + ' ' + gl.canvas.toDataURL().startsWith('data:image/png;base64,') }",
    );
    assert_eq!(out, "0,0,255,255 true");
}

/// An image that replaces a whole canvas ("copy"), at its size, gives it its pixels as they are.
#[test]
fn an_image_that_replaces_a_canvas_gives_it_its_pixels() {
    let w = page();
    let out = w.eval(
        "const c = (w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return c.getContext('2d'); };
         const from = c(8, 6), to = c(4, 3), px = from.createImageData(8, 6);
         for (let i = 0; i < px.data.length; i++) px.data[i] = i % 4 === 3 ? [255, 128, 1, 0][(i >> 2) % 4] : (i * 37) % 256;
         from.putImageData(px, 0, 0);
         const same = (x, y) => String(to.getImageData(0, 0, 4, 3).data) === String(from.getImageData(x, y, 4, 3).data), r = [];
         to.fillRect(0, 0, 4, 3); to.globalCompositeOperation = 'copy';
         to.drawImage(from.canvas, -2, -1); r.push(same(2, 1));
         to.drawImage(from.canvas, 4, 3, 4, 3, 0, 0, 4, 3); r.push(same(4, 3));
         to.setTransform(1, 0, 0, 1, -1, -2); to.drawImage(from.canvas, 0, 0); r.push(same(1, 2)); to.resetTransform();
         r.join(' ')",
    );
    assert_eq!(out, "true true true");
}

#[test]
#[cfg(target_os = "macos")]
fn a_canvas_has_one_context_kind_and_the_interfaces_are_not_constructible() {
    let w = page();
    let out = w.eval(
        "const a = document.getElementById('a'), b = document.getElementById('b');
         const gl = a.getContext('webgl');
         const r = [gl === a.getContext('experimental-webgl'), a.getContext('webgl2') === null, a.getContext('2d') === null];
         const x = b.getContext('2d');
         r.push(b.getContext('webgl') === null, b.getContext('webgl2') === null);
         let thrown = ''; try { new WebGLRenderingContext(); } catch (e) { thrown = e.name; }
         const g2 = document.createElement('canvas').getContext('webgl2');
         r.push(thrown, g2 instanceof WebGL2RenderingContext, !(g2 instanceof WebGLRenderingContext), typeof WebGLBuffer, WebGLRenderingContext.TRIANGLES);
         r.join(' ')",
    );
    assert_eq!(out, "true true true true true TypeError true true function 4");
}

#[test]
#[cfg(target_os = "macos")]
fn every_argument_is_checked_before_the_driver() {
    let w = page();
    let out = w.eval(
        "const gl = document.createElement('canvas').getContext('webgl2');
         const errors = [];
         const e = () => errors.push(gl.getError().toString(16));
         const p = gl.createProgram();
         for (const [t, s] of [[gl.VERTEX_SHADER, 'attribute vec2 p; void main(){ gl_Position = vec4(p, 0.0, 1.0); }'],
                               [gl.FRAGMENT_SHADER, 'precision mediump float; void main(){ gl_FragColor = vec4(1.0); }']]) {
           const sh = gl.createShader(t); gl.shaderSource(sh, s); gl.compileShader(sh); gl.attachShader(p, sh);
         }
         gl.bindAttribLocation(p, 0, 'p'); gl.linkProgram(p); gl.useProgram(p);
         // An enabled attribute without a buffer, then one too short for the draw.
         gl.enableVertexAttribArray(0); gl.drawArrays(gl.TRIANGLES, 0, 3); e();
         const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(4), gl.STATIC_DRAW);
         gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0); gl.drawArrays(gl.TRIANGLES, 0, 3); e();
         gl.drawArrays(gl.TRIANGLES, 0, 2); e();
         // Indices past the buffer, and an index past the vertices.
         const ib = gl.createBuffer(); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ib); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array([0, 1, 7]), gl.STATIC_DRAW);
         gl.drawElements(gl.TRIANGLES, 6, gl.UNSIGNED_SHORT, 0); e();
         gl.drawElements(gl.TRIANGLES, 3, gl.UNSIGNED_SHORT, 0); e();
         gl.drawElements(gl.TRIANGLES, 2, gl.UNSIGNED_SHORT, 1); e();
         // Bounds and overflow of sub-data, enums, sizes.
         gl.bufferSubData(gl.ARRAY_BUFFER, 12, new Float32Array(2)); e();
         gl.bufferSubData(gl.ARRAY_BUFFER, 2 ** 53 - 1, new Uint8Array(1)); e();
         gl.bufferData(0x1234, 4, gl.STATIC_DRAW); e();
         gl.bufferData(gl.ARRAY_BUFFER, -1, gl.STATIC_DRAW); e();
         const t = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, t);
         // (Data too short for its size: INVALID_OPERATION, as WebGL says.)
         gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 2, 2, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(15)); e();
         gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 65536, 65536, 0, gl.RGBA, gl.UNSIGNED_BYTE, null); e();
         gl.readPixels(0, 0, 2, 2, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(15)); e();
         // Another context's object.
         const other = document.createElement('canvas').getContext('webgl2');
         other.bindBuffer(other.ARRAY_BUFFER, b); errors.push(other.getError().toString(16));
         // Data made without contents reads back as zeros.
         const z = gl.createBuffer(); gl.bindBuffer(gl.COPY_READ_BUFFER, z); gl.bufferData(gl.COPY_READ_BUFFER, 64, gl.STATIC_READ);
         const back = new Uint8Array(64).fill(7); gl.getBufferSubData(gl.COPY_READ_BUFFER, 0, back); e();
         errors.join(' ') + ' zeros ' + back.every((v) => v === 0)",
    );
    assert_eq!(out, "502 502 0 502 502 502 501 501 500 501 502 501 502 502 0 zeros true");
}

/// An array's start (srcOffset, dstOffset: Web IDL's unsigned long long) at 2^32 and past it is past the array, refused
/// (INVALID_VALUE), never taken modulo 2^32 (`>>> 0` made 2^32 + 4 the start 4); a negative one too; NaN and infinities
/// are 0, as Web IDL converts them. Byte offsets in a buffer (GLintptr) likewise.
#[test]
#[cfg(target_os = "macos")]
fn array_starts_past_2_32_are_refused_not_wrapped() {
    let w = page();
    let out = w.eval(
        "const gl = document.createElement('canvas').getContext('webgl2');
         const r = [];
         const e = (what) => r.push(what + ':' + gl.getError().toString(16));
         const starts = [2 ** 32, 2 ** 32 + 4, 2 ** 53, -1, -(2 ** 32), NaN, Infinity, 0];
         for (const at of starts) { gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(8), at); e('read ' + at); }
         const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, 16, gl.STATIC_DRAW);
         for (const at of starts) { gl.bufferSubData(gl.ARRAY_BUFFER, 0, new Uint8Array(8), at, 4); e('sub ' + at); }
         for (const at of [2 ** 32, -1, NaN]) { gl.bufferSubData(gl.ARRAY_BUFFER, at, new Uint8Array(4)); e('dst ' + at); }
         for (const at of starts) { gl.getBufferSubData(gl.ARRAY_BUFFER, 0, new Uint8Array(8), at, 4); e('get ' + at); }
         for (const at of [2 ** 32, -1, NaN]) { gl.getBufferSubData(gl.ARRAY_BUFFER, at, new Uint8Array(4)); e('src ' + at); }
         gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
         for (const at of starts) { gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(8), at); e('tex ' + at); }
         r.join(' ')",
    );
    let mut want = Vec::new();
    for op in ["read", "sub"] {
        for (at, code) in [("4294967296", "501"), ("4294967300", "501"), ("9007199254740992", "501"), ("-1", "501"), ("-4294967296", "501"), ("NaN", "0"), ("Infinity", "0"), ("0", "0")] {
            want.push(format!("{op} {at}:{code}"));
        }
    }
    for at in ["4294967296:501", "-1:501", "NaN:0"] {
        want.push(format!("dst {at}"));
    }
    for (at, code) in [("4294967296", "501"), ("4294967300", "501"), ("9007199254740992", "501"), ("-1", "501"), ("-4294967296", "501"), ("NaN", "0"), ("Infinity", "0"), ("0", "0")] {
        want.push(format!("get {at}:{code}"));
    }
    for at in ["4294967296:501", "-1:501", "NaN:0"] {
        want.push(format!("src {at}"));
    }
    for (at, code) in [("4294967296", "501"), ("4294967300", "501"), ("9007199254740992", "501"), ("-1", "501"), ("-4294967296", "501"), ("NaN", "0"), ("Infinity", "0"), ("0", "0")] {
        want.push(format!("tex {at}:{code}"));
    }
    assert_eq!(out, want.join(" "));
}

#[test]
#[cfg(target_os = "macos")]
fn a_pages_webgl_memory_is_bounded() {
    let w = page();
    let out = w.eval(
        "const gl = document.createElement('canvas').getContext('webgl');
         const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b);
         gl.bufferData(gl.ARRAY_BUFFER, 600 * 2 ** 20, gl.STATIC_DRAW);
         const r = [gl.getError().toString(16)];
         gl.bufferData(gl.ARRAY_BUFFER, 1e15, gl.STATIC_DRAW); r.push(gl.getError().toString(16));
         // A canvas past what the page may have: a smaller drawing buffer, as browsers give.
         const c = document.createElement('canvas'); c.width = 16384; c.height = 16384;
         const big = c.getContext('webgl');
         r.push(big.drawingBufferWidth * big.drawingBufferHeight * 16 <= 512 * 2 ** 20, big.drawingBufferWidth < 16384);
         r.join(' ')",
    );
    assert_eq!(out, "505 505 true true");
}

#[test]
#[cfg(target_os = "macos")]
fn a_lost_context_tells_its_page_and_comes_back_when_asked() {
    let w = page();
    let out = settle(
        &w,
        "const c = document.getElementById('a'); const gl = c.getContext('webgl');
         const log = [];
         c.addEventListener('webglcontextlost', (e) => { log.push('lost ' + e.statusMessage.length + ' ' + e.cancelable); e.preventDefault(); });
         c.addEventListener('webglcontextrestored', () => log.push('restored'));
         const b = gl.createBuffer();
         const ext = gl.getExtension('WEBGL_lose_context');
         ext.loseContext();
         log.push(gl.isContextLost(), gl.getError().toString(16), gl.getError(), gl.createBuffer() === null, gl.getExtension('WEBGL_lose_context') === null);
         await new Promise((r) => setTimeout(r, 10));
         ext.restoreContext();
         await new Promise((r) => setTimeout(r, 10));
         log.push(gl.isContextLost());
         gl.bindBuffer(gl.ARRAY_BUFFER, b); log.push(gl.getError().toString(16));
         gl.clearColor(0, 1, 0, 1); gl.clear(gl.COLOR_BUFFER_BIT);
         const px = new Uint8Array(4); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
         log.push(px.join(','));
         return log.join(' ');",
    );
    assert_eq!(out, r#""true 9242 0 true true lost 0 true restored false 502 0,255,0,255""#);
}

#[test]
#[cfg(target_os = "macos")]
fn two_canvases_draw_apart_and_their_contexts_go_with_the_page() {
    let mut w = page();
    w.eval(
        "const a = document.getElementById('a').getContext('webgl'), b = document.getElementById('b').getContext('webgl2');
         a.clearColor(1, 0, 0, 1); a.clear(a.COLOR_BUFFER_BIT); b.clearColor(0, 0, 1, 1); b.clear(b.COLOR_BUFFER_BIT); 0",
    );
    w.call("__lily_mutations", "");
    let last = |id: u32| w.host.canvases.iter().rev().find(|c| c.id == id).cloned().expect("shown");
    assert_eq!(last(20).rgba, [255, 0, 0, 255].repeat(8));
    assert_eq!(last(21).rgba, [0, 0, 255, 255].repeat(9));
    // Past 16 contexts a page's oldest is lost (as browsers do), the page told so.
    let out = settle(
        &w,
        "const first = document.getElementById('a').getContext('webgl'); let lost = 0;
         document.getElementById('a').addEventListener('webglcontextlost', () => lost++);
         const keep = []; for (let i = 0; i < 16; i++) keep.push(document.createElement('canvas').getContext('webgl'));
         await new Promise((r) => setTimeout(r, 10));
         return [first.isContextLost(), lost, keep.every((g) => g && !g.isContextLost())].join(' ');",
    );
    assert_eq!(out, r#""true 1 true""#);
    // The page goes: its world freed with its contexts (nothing left behind to crash later).
    w.host.canvases.clear();
    drop(w);
    let w = page();
    assert!(has_webgl(&w));
}

/// The bridge without an executor (LFJS_NO_WEBGL, or a system without one): getContext answers null, never throws.
#[test]
#[cfg(not(target_os = "macos"))]
fn without_an_executor_get_context_is_null() {
    let w = page();
    assert!(!has_webgl(&w));
    assert_eq!(w.eval("String(document.getElementById('a').getContext('2d') !== null)"), "true");
}
