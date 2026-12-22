//! std.webgl for a page script, driven as the library drives it (`ask`): bytes in, bytes out, over the WebGL crate's
//! recording executor (no graphics card). What a hostile page may send comes first.

#[path = "../../../../../lilyframe-webgl/tests/common/mod.rs"]
mod common;

use super::*;
use common::{LOG, fake, last, logged};

const CALL: u32 = 220;
const METHOD: u32 = 221;
const FRAME: u32 = 222;
const WATCH: u32 = 223;
const LOAD: u32 = 224;
const IMAGE: u32 = 225;
const NEWS: u32 = 226;

const CANVAS_PAGE: &str = r##"{"document":{"i":0,"t":"#document","a":{},"c":[{"i":1,"t":"html","a":{},"c":[
    {"i":2,"t":"body","a":{},"c":[{"i":3,"t":"canvas","a":{"id":"a","width":"40","height":"20"},"c":[]},
    {"i":4,"t":"div","a":{"id":"b"},"c":[]},{"i":5,"t":"canvas","a":{},"c":[]}]}]}]}}"##;

fn page() -> FrogletWorld {
    LOG.with(|l| l.borrow_mut().clear());
    let mut w = world(CANVAS_PAGE);
    w.dom().web.pages = Some(Box::new(lilyframe_webgl::Pages::with_executor(fake)));
    w
}

/// The arguments of a call, written as the library writes them.
#[derive(Clone, Default)]
struct Words(Vec<u8>);

impl Words {
    fn int(mut self, v: i64) -> Words {
        self.0.push(2);
        self.0.extend(v.to_le_bytes());
        self
    }
    fn float(mut self, v: f64) -> Words {
        self.0.push(3);
        self.0.extend(v.to_le_bytes());
        self
    }
    fn null(mut self) -> Words {
        self.0.push(0);
        self
    }
    fn text(mut self, t: &str) -> Words {
        self.0.push(4);
        self.0.extend((t.len() as u32).to_le_bytes());
        self.0.extend(t.as_bytes());
        self
    }
    fn node(mut self, n: i64) -> Words {
        self.0.push(8);
        self.0.extend(n.to_le_bytes());
        self
    }
    fn list(mut self, n: u32) -> Words {
        self.0.push(6);
        self.0.extend(n.to_le_bytes());
        self
    }
    fn array(mut self, kind: u8, bytes: u32) -> Words {
        self.0.extend([7, kind]);
        self.0.extend(bytes.to_le_bytes());
        self
    }
    /// An object as an answer gave it (its tag first).
    fn thing(mut self, answer: &[u8]) -> Words {
        assert_eq!((answer.first(), answer.len()), (Some(&5), 22), "an object: {answer:?}");
        self.0.extend(answer);
        self
    }
}

fn words() -> Words {
    Words::default()
}

fn send(w: &mut FrogletWorld, op: u32, node: i64, other: i64, number: i64, call: &[u8], array: Option<&[u8]>) -> Result<Vec<u8>, String> {
    w.dom().work.set(0);
    let array = array.unwrap_or(&[]);
    let call = DomCall { op, reserved: 0, node, other, number, text: call.as_ptr(), text_length: call.len(), text2: array.as_ptr(), text2_length: array.len() };
    let mut r = DomResult { status: -1, has_text: 0, value: 0, text: std::ptr::null(), text_length: 0, nodes: std::ptr::null(), node_count: 0 };
    // SAFETY: the world, not otherwise borrowed for the call; the call and result are this function's.
    unsafe { dom_host((w as *mut FrogletWorld).cast(), &call, &mut r) };
    // SAFETY: what the host answered, alive until its next answer.
    let bytes = if r.text.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(r.text, r.text_length) }.to_vec() };
    if r.status != 0 { Err(String::from_utf8(bytes).unwrap()) } else { Ok(if r.has_text != 0 { bytes } else { r.value.to_le_bytes().to_vec() }) }
}

fn number_of(w: &mut FrogletWorld, name: &str) -> i64 {
    i64::from_le_bytes(send(w, METHOD, 0, 0, 0, name.as_bytes(), None).unwrap().try_into().unwrap())
}

fn call_with(w: &mut FrogletWorld, context: u32, name: &str, args: Words, array: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let method = number_of(w, name);
    assert!(method >= 0, "{name} is a method");
    let mut call = [context.to_le_bytes(), (method as u32).to_le_bytes()].concat();
    call.extend(args.0);
    send(w, CALL, 0, 0, 0, &call, array)
}

fn call(w: &mut FrogletWorld, context: u32, name: &str, args: Words) -> Result<Vec<u8>, String> {
    call_with(w, context, name, args, None)
}

/// A context's number in an answer.
fn context_of(answer: &[u8]) -> u32 {
    assert_eq!(answer[..2], [5, 20], "a context: {answer:?}");
    u32::from_le_bytes(answer[2..6].try_into().unwrap())
}

fn opened(w: &mut FrogletWorld, element: i32) -> u32 {
    let answer = call(w, 0, "webgl2", words().node(handle(element))).unwrap();
    context_of(&answer)
}

fn error_of(w: &mut FrogletWorld, context: u32) -> f64 {
    let answer = call(w, context, "getError", words()).unwrap();
    f64::from_le_bytes(answer[1..9].try_into().unwrap())
}

const NOTHING: &[u8] = &[0];
const NULL: &[u8] = &[1];

#[test]
fn a_call_cut_anywhere_is_refused_and_does_nothing() {
    let mut w = page();
    let gl = opened(&mut w, 3);
    let method = number_of(&mut w, "bufferData") as u32;
    let data = [7u8; 16];
    let mut whole = [gl.to_le_bytes(), method.to_le_bytes()].concat();
    whole.extend(words().int(0x8892).array(7, 16).int(0x88E4).0);
    for n in 0..whole.len() {
        // (Cut right after an argument, it is a whole call with too few of them: refused as well.)
        assert!(send(&mut w, CALL, 0, 0, 0, &whole[..n], Some(&data)).is_err(), "cut at {n}");
    }
    for more in 1..9 {
        let mut long = whole.clone();
        long.extend(std::iter::repeat_n(0xFF, more));
        assert!(send(&mut w, CALL, 0, 0, 0, &long, Some(&data)).is_err(), "{more} bytes past the end");
    }
    assert_eq!(logged("buffer_data"), 0, "nothing reached the graphics library");
}

#[test]
fn lengths_and_counts_are_not_believed() {
    let mut w = page();
    let gl = opened(&mut w, 3);
    let data = [0u8; 16];
    let refused = |w: &mut FrogletWorld, name: &str, args: Words, array: Option<&[u8]>| call_with(w, gl, name, args, array).unwrap_err();
    // An array that says another length than its bytes', or that comes without any, or twice.
    for says in [0, 15, 17, u32::MAX] {
        refused(&mut w, "bufferData", words().int(0x8892).array(7, says).int(0x88E4), Some(&data));
    }
    refused(&mut w, "bufferData", words().int(0x8892).array(7, 16).int(0x88E4), None);
    refused(&mut w, "bufferData", words().int(0x8892).array(7, 16).array(7, 16), Some(&data));
    refused(&mut w, "bufferData", words().int(0x8892).array(200, 16).int(0x88E4), Some(&data));
    // A list of more values than the call holds, one in another, and one past the bound.
    refused(&mut w, "drawBuffers", words().list(u32::MAX), None);
    refused(&mut w, "drawBuffers", words().list(1).list(0), None);
    let many = (0..(1 << 20) + 1).fold(words().list((1 << 20) + 1), |l, _| l.null());
    assert!(refused(&mut w, "drawBuffers", many, None).contains("values at most"));
    // A text longer than the call, and one that is not UTF-8.
    let mut long = words().int(1);
    long.0.extend([4, 0xFF, 0xFF, 0xFF, 0x7F, b'a']);
    refused(&mut w, "bindAttribLocation", long, None);
    let mut broken = words();
    broken.0.extend([4, 2, 0, 0, 0, 0xC3, 0x28]);
    assert!(refused(&mut w, "getExtension", broken, None).contains("UTF-8"));
    // Too many arguments; a value of no known kind.
    refused(&mut w, "flush", (0..25).fold(words(), |a, i| a.int(i)), None);
    refused(&mut w, "flush", Words(vec![9]), None);
}

#[test]
fn a_method_or_a_context_that_is_not_the_pages_is_refused() {
    let mut w = page();
    let gl = opened(&mut w, 3);
    for method in [100_000u32, u32::MAX] {
        let bytes = [gl.to_le_bytes(), method.to_le_bytes()].concat();
        assert!(send(&mut w, CALL, 0, 0, 0, &bytes, None).unwrap_err().contains("no such method"));
    }
    for context in [0, gl + 1, u32::MAX] {
        assert!(call(&mut w, context, "flush", words()).unwrap_err().contains("not one of the page's"), "context {context}");
    }
    assert_eq!(number_of(&mut w, "constructor"), -1);
    assert_eq!(number_of(&mut w, ""), -1);
    // An operation of no kind, and what is watched of no kind or of nothing.
    assert!(send(&mut w, WATCH, handle(4), 9, 3, &[], None).is_err());
    assert!(send(&mut w, WATCH, handle(99), 9, 0, &[], None).is_err());
    assert!(send(&mut w, WATCH, 0, 9, 0, &[], None).is_err());
}

#[test]
fn an_object_of_another_context_or_kind_names_nothing_here() {
    let mut w = page();
    let (one, two) = (opened(&mut w, 3), opened(&mut w, 5));
    assert_ne!(one, two);
    let buffer = call(&mut w, one, "createBuffer", words()).unwrap();
    // Another context's, by its own numbers and with this context's written over them.
    assert_eq!(call(&mut w, two, "bindBuffer", words().int(0x8892).thing(&buffer)).unwrap(), NOTHING);
    assert_eq!(error_of(&mut w, two), 1282.0, "INVALID_OPERATION");
    let mut forged = buffer.clone();
    forged[2..6].copy_from_slice(&two.to_le_bytes());
    forged[10..14].copy_from_slice(&77u32.to_le_bytes());
    call(&mut w, two, "bindBuffer", words().int(0x8892).thing(&forged)).unwrap();
    assert_eq!(error_of(&mut w, two), 1282.0, "an id nothing has");
    assert_eq!(call(&mut w, two, "isBuffer", words().thing(&buffer)).unwrap(), [2, 0]);
    assert_eq!(call(&mut w, one, "isBuffer", words().thing(&buffer)).unwrap(), [2, 0], "never bound: not one yet");
    // Another kind: refused by its class, as a browser's TypeError.
    assert!(call(&mut w, one, "bindTexture", words().int(0x0DE1).thing(&buffer)).unwrap_err().contains("WebGLTexture"));
    assert!(call(&mut w, one, "attachShader", words().null().null()).unwrap_err().contains("WebGLProgram"));
    // A buffer's id said to be a program's.
    let mut program = buffer.clone();
    program[1] = 5;
    call(&mut w, one, "useProgram", words().thing(&program)).unwrap();
    assert_ne!(error_of(&mut w, one), 0.0);
}

#[test]
fn an_object_of_before_a_loss_names_nothing_after() {
    let mut w = page();
    let gl = opened(&mut w, 3);
    let buffer = call(&mut w, gl, "createBuffer", words()).unwrap();
    common::DEVICE_GONE.with(|d| d.set(true));
    call(&mut w, gl, "clear", words().int(0x4000)).unwrap();
    w.call("__lily_pump", "16").unwrap();
    common::DEVICE_GONE.with(|d| d.set(false));
    let state = w.dom().web.card_state(gl);
    assert_eq!(state, (true, 0), "lost, and not restored: no listener kept it");
    assert_eq!(call(&mut w, gl, "isContextLost", words()).unwrap(), [2, 1]);
    assert_eq!(error_of(&mut w, gl), 37442.0, "CONTEXT_LOST_WEBGL, once");
    assert_eq!(error_of(&mut w, gl), 0.0);
    assert_eq!(call(&mut w, gl, "createBuffer", words()).unwrap(), NULL);
    w.dom().web.restorable(gl);
    w.call("__lily_pump", "32").unwrap();
    assert_eq!(w.dom().web.card_state(gl), (false, 1));
    call(&mut w, gl, "bindBuffer", words().int(0x8892).thing(&buffer)).unwrap();
    assert_eq!(error_of(&mut w, gl), 1282.0);
    let again = call(&mut w, gl, "createBuffer", words()).unwrap();
    call(&mut w, gl, "bindBuffer", words().int(0x8892).thing(&again)).unwrap();
    assert_eq!(error_of(&mut w, gl), 0.0);
}

#[test]
fn reading_never_writes_past_what_the_page_gave() {
    let mut w = page();
    let gl = opened(&mut w, 3);
    let read = |w: &mut FrogletWorld, side: i64, bytes: usize, from: i64| {
        let given = vec![9u8; bytes];
        let args = words().int(0).int(0).int(side).int(side).int(0x1908).int(0x1401).array(1, bytes as u32).int(from);
        call_with(w, gl, "readPixels", args, Some(&given)).unwrap()
    };
    let answer = read(&mut w, 2, 16, 0);
    assert_eq!((answer[0], answer.len()), (10, 5 + 16));
    assert_eq!(error_of(&mut w, gl), 0.0);
    for (side, bytes, from) in [(2, 15, 0), (2, 16, 1), (4096, 16, 0), (2, 16, i64::MAX), (2, 16, -1)] {
        let answer = read(&mut w, side, bytes, from);
        assert_eq!(answer[5..], vec![9u8; bytes][..], "{side} {bytes} {from}: nothing was written");
        assert_ne!(error_of(&mut w, gl), 0.0, "{side} {bytes} {from}");
    }
    // A texture whose bytes are too few, or whose start is past them.
    for (bytes, from) in [(15usize, 0), (16, 1), (16, u32::MAX as i64), (16, 1 << 32), (16, -(1 << 32))] {
        let args = words().int(0x0DE1).int(0).int(0x8058).int(2).int(2).int(0).int(0x1908).int(0x1401).array(1, bytes as u32).int(from);
        let texture = call(&mut w, gl, "createTexture", words()).unwrap();
        call(&mut w, gl, "bindTexture", words().int(0x0DE1).thing(&texture)).unwrap();
        call_with(&mut w, gl, "texImage2D", args, Some(&vec![1; bytes])).unwrap();
        assert_ne!(error_of(&mut w, gl), 0.0, "{bytes} {from}");
    }
    // A vertex attribute's four numbers out of three; numbers no integer holds.
    call_with(&mut w, gl, "vertexAttrib4fv", words().int(0).array(7, 12), Some(&[0; 12])).unwrap();
    assert_eq!(error_of(&mut w, gl), 1281.0);
    for v in [f64::NAN, f64::INFINITY, -1e300, 1e300] {
        call(&mut w, gl, "viewport", words().float(v).float(v).float(v).float(v)).unwrap();
    }
}

#[test]
fn a_canvas_has_one_context_and_nothing_else_has_any() {
    let mut w = page();
    let gl = opened(&mut w, 3);
    assert_eq!(opened(&mut w, 3), gl);
    assert_eq!(call(&mut w, 0, "webgl2", words().node(handle(4))).unwrap(), NULL, "a div");
    assert!(call(&mut w, 0, "webgl2", words().node(handle(99))).is_err(), "no element");
    assert!(call(&mut w, 0, "webgl2", words().int(3)).is_err());
    assert_eq!(call(&mut w, gl, "canvas", words()).unwrap(), words().node(handle(3)).0);
    let size = |w: &mut FrogletWorld| (call(w, gl, "drawingBufferWidth", words()).unwrap(), call(w, gl, "drawingBufferHeight", words()).unwrap());
    assert_eq!(size(&mut w), (words().float(40.0).0, words().float(20.0).0));
    assert_eq!(ask(&mut w, 48, handle(3), 0, 0, t("width"), t("64")).0, 0);
    assert_eq!(size(&mut w), (words().float(64.0).0, words().float(20.0).0));
    common::NO_EXECUTOR.with(|n| n.set(true));
    assert_eq!(call(&mut w, 0, "webgl2", words().node(handle(5))).unwrap(), NULL, "no graphics library");
    common::NO_EXECUTOR.with(|n| n.set(false));
}

#[test]
fn arguments_reach_the_graphics_library_as_a_browser_converts_them() {
    let mut w = page();
    let gl = opened(&mut w, 3);
    let buffer = call(&mut w, gl, "createBuffer", words()).unwrap();
    call(&mut w, gl, "bindBuffer", words().int(0x8892).thing(&buffer)).unwrap();
    assert_eq!(call(&mut w, gl, "isBuffer", words().thing(&buffer)).unwrap(), [2, 1]);
    call_with(&mut w, gl, "bufferData", words().int(0x8892).array(7, 16).int(0x88E4), Some(&[1; 16])).unwrap();
    assert_eq!(logged("buffer_data"), 1, "{:?}", last("buffer"));
    call(&mut w, gl, "bufferData", words().int(0x8892).int(64).int(0x88E4)).unwrap();
    assert_eq!(logged("buffer_data"), 2);
    assert_eq!(error_of(&mut w, gl), 0.0);
    for (name, args) in [
        ("clearColor", words().float(0.5).int(1).float(0.0).float(1.0)),
        ("blendFunc", words().int(770).int(771)),
        ("texStorage2D", words().int(1).int(1).int(1).int(1).int(1)),
        ("drawArrays", words().int(4).int(0).int(3)),
        ("invalidateFramebuffer", words().int(0x8D40).list(1).int(0x1800)),
        ("clearBufferfv", words().int(0x1800).int(0).list(4).float(0.0).int(0).float(0.0).int(1)),
    ] {
        assert_eq!(call(&mut w, gl, name, args).unwrap(), NOTHING, "{name}");
    }
    assert!(call(&mut w, gl, "viewport", words().int(0).int(0)).unwrap_err().contains("4 arguments are needed, 2 were given"));
    assert!(call(&mut w, gl, "viewport", words().text("0").int(0).int(1).int(1)).unwrap_err().contains("number"));
}

/// The members of WebGL 2's rendering context a page may name (Froglet's surface: every one has its number here).
#[test]
fn every_member_of_the_surface_is_here() {
    let mut w = page();
    for name in include_str!("webgl_members.txt").split_ascii_whitespace() {
        assert!(number_of(&mut w, name) >= 0, "{name}");
    }
}

#[test]
fn files_are_the_pages_own() {
    let dir = std::env::temp_dir().join(format!("lfh-webgl-files-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (site, outside) = (dir.join("site"), dir.join("outside"));
    std::fs::create_dir_all(site.join("models")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(site.join("models/a b.glb"), [1, 2, 3]).unwrap();
    std::fs::write(outside.join("secret"), [4]).unwrap();
    let root = site.to_string_lossy().into_owned();
    let found = |address: &str| super::super::webgl::page_file(&root, &root, address).is_some();
    assert!(found("models/a b.glb") && found("/models/a%20b.glb") && found("./models/a b.glb?v=2"));
    let whole = outside.join("secret").to_string_lossy().into_owned();
    for bad in [
        "", "models", "../outside/secret", "models/../../outside/secret", "%2e%2e/outside/secret", "..%2foutside%2fsecret", "..\\outside\\secret",
        "//outside/secret", "file:///etc/passwd", "http://example.org/a", "https:a", "data:,x", "C:/x", &whole, &format!("/..{whole}"), "missing",
    ] {
        assert!(!found(bad), "{bad}");
    }
    // A page in a folder of its site.
    let models = site.join("models").to_string_lossy().into_owned();
    let beside = |address: &str| super::super::webgl::page_file(&root, &models, address).is_some();
    assert!(beside("a b.glb") && beside("../models/a b.glb") && beside("/models/a b.glb"));
    assert!(!beside("models/a b.glb") && !beside("../../outside/secret"));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, site.join("link")).unwrap();
        assert!(!found("link/secret"), "a link that leaves the folder");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_waits_is_bounded_and_told_once() {
    let mut w = page();
    for i in 0..256 {
        send(&mut w, LOAD, 0, 1000 + i, 10, b"../../etc/passwd", None).unwrap();
    }
    assert!(send(&mut w, LOAD, 0, 9, 10, b"a", None).unwrap_err().contains("256 files"));
    assert!(send(&mut w, IMAGE, 0, 9, 0, b"image/png", Some(&[0; 8])).unwrap_err().contains("256 files"));
    assert_eq!(w.call("__lily_next", "").unwrap(), "0.000", "the page is pumped at once");
    w.call("__lily_pump", "1").unwrap();
    assert_eq!(w.call("__lily_next", "").unwrap(), "", "nothing waits any more");
    assert_eq!(send(&mut w, NEWS, 0, 0, 0, &[], None).unwrap(), NULL, "no news out of a listener");
    for i in 0..MAX_DOM_TIMERS as i64 {
        send(&mut w, FRAME, 0, 1 + i, 0, &[], None).unwrap();
    }
    assert!(send(&mut w, FRAME, 0, 5000, 0, &[], None).unwrap_err().contains("timers"));
}

#[test]
fn a_canvas_never_in_the_page_keeps_its_context_while_other_nodes_are_let_go() {
    let mut w = page();
    let many = |w: &mut FrogletWorld| {
        let gone = ask(w, 13, DOCUMENT, -1, -1, t("i"), None).1;
        for _ in 0..2 * DETACHED_KEEP {
            ask(w, 13, DOCUMENT, -1, -1, t("i"), None);
        }
        w.collect();
        assert!(!w.nodes.contains_key(&node_of(gone).unwrap()), "the oldest let go");
    };
    let canvas = ask(&mut w, 13, DOCUMENT, -1, -1, t("canvas"), None).1;
    let gl = context_of(&call(&mut w, 0, "webgl2", words().node(canvas)).unwrap());
    many(&mut w);
    assert!(call(&mut w, gl, "flush", words()).is_ok());
    // Sixteen more: the page's oldest is lost, and goes with its canvas.
    for _ in 0..16 {
        let other = ask(&mut w, 13, DOCUMENT, -1, -1, t("canvas"), None).1;
        call(&mut w, 0, "webgl2", words().node(other)).unwrap();
    }
    many(&mut w);
    assert!(call(&mut w, gl, "flush", words()).is_err());
    assert_eq!(w.web_canvases().len(), 16);
}

#[test]
fn a_canvas_let_go_takes_its_context_with_it() {
    let mut w = page();
    let gl = opened(&mut w, 3);
    let held = w.dom().web.pages.as_ref().unwrap().memory();
    assert!(held > 0);
    w.web_forgets(3);
    assert_eq!(w.dom().web.pages.as_ref().unwrap().memory(), 0);
    assert!(call(&mut w, gl, "flush", words()).is_err());
}
