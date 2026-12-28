//! The bridge's side for an engine reached through a plain embedding API (features `jsc` and `hermes`): the same
//! `lilyjs_*` functions as lilyjs.c (QuickJS) and v8world.rs (V8), written once over a small engine interface that each
//! engine's module implements (jscworld.rs: JavaScriptCore's C API; hermesworld.rs: Hermes's C ABI).
//!
//! What is here, the same for both engines: the world's state and its host calls (`__lily_host`), the native DOM's glue
//! (`__dom`: dombind.c's and v8world.rs's functions over src/dom's `lfdom_*`), the bytes helpers, ES modules (src/esm.rs
//! and src/esm.js: neither API loads modules), and the entries from the host.
//!
//! What these worlds do not have yet, where V8's has it: iframes' realms (`__lily_new_realm` throws: a frame's page gets
//! no realm of its own), WebAssembly through the bridge, bytecode and code caches, a memory limit (`lilyjs_memory_used`
//! says what the engine reports, nothing is refused), and with Hermes a time budget (nothing stops a script that loops).

use std::ffi::{CStr, c_char, c_int, c_void};

use crate::dom::ffi::{self as dom, DomWorld};
use crate::{LFJS_BAD_BYTECODE, LFJS_EXCEPTION, LFJS_INTERRUPTED, LFJS_NO_FUNCTION, LFJS_OK, Lfjs, LfjsHost, too_little_stack};

#[cfg(feature = "hermes")]
use crate::hermesworld as engine;
#[cfg(feature = "jsc")]
use crate::jscworld as engine;

/// A value a native function gives back, made into the engine's by its module.
pub(crate) enum Ret {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    /// UTF-8 text.
    Str(Vec<u8>),
    /// A binary string: one character per byte.
    Latin1(Vec<u8>),
    /// An array of numbers (node ids).
    Ids(Vec<u32>),
    /// A new ArrayBuffer with these bytes.
    Buffer(Vec<u8>),
    /// An array of these values.
    List(Vec<Ret>),
    /// Throws an Error (or a TypeError) with this message.
    Throw(String),
    TypeError(String),
}

/// What a typed array is, for the natives that write into one.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ViewKind {
    Uint8,
    Uint8Clamped,
    /// Another integer array (Int8 … BigUint64).
    Integer,
    Other,
}

/// A native function's arguments, read through the engine.
pub(crate) trait Args {
    fn len(&self) -> usize;
    fn u32(&mut self, i: usize) -> u32;
    fn f64(&mut self, i: usize) -> f64;
    fn bool(&mut self, i: usize) -> bool;
    fn is_string(&mut self, i: usize) -> bool;
    /// A string argument as UTF-8: None when absent, null or undefined; Err when its conversion threw (pending).
    fn string(&mut self, i: usize) -> Result<Option<String>, ()>;
    /// A string argument's characters as bytes, when each is below 256 (a binary string); Err(()) when one is not.
    fn latin1(&mut self, i: usize) -> Result<Vec<u8>, ()>;
    /// An ArrayBuffer's or a typed array's (or DataView's) bytes, copied; None for anything else.
    fn bytes(&mut self, i: usize) -> Option<Vec<u8>>;
    /// A typed array's own memory, to read and write in place (nothing of the page runs meanwhile); None when the
    /// argument is no typed array, or its buffer is detached.
    fn view_mut(&mut self, i: usize) -> Option<(*mut u8, usize, ViewKind)>;
}

type Native = fn(&mut World, &mut dyn Args) -> Ret;

/// Where a native function goes: a global of the realm (the DOM takes and deletes them), or `__dom`'s.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Place {
    Global,
    Dom,
}

/// Every native function of the neutral side, by its index (what an engine's function is made with).
pub(crate) static NATIVES: &[(&str, Place, Native)] = &[
    ("__lily_host", Place::Global, host_call),
    ("__lily_bytes", Place::Global, bytes_call),
    ("__lily_binary", Place::Global, binary_call),
    ("__lily_base64", Place::Global, base64_call),
    ("__lily_esm_transform", Place::Global, esm_transform),
    ("query", Place::Dom, query),
    ("matches", Place::Dom, matches),
    ("closest", Place::Dom, closest),
    ("setState", Place::Dom, set_state),
    ("setHtmlDocument", Place::Dom, set_html_document),
    ("setShadow", Place::Dom, set_shadow),
    ("adoptSheets", Place::Dom, adopt_sheets),
    ("resend", Place::Dom, |w, a| {
        unsafe { dom::lfdom_resend(w.dom, a.u32(0)) };
        Ret::Undefined
    }),
    ("sheetText", Place::Dom, sheet_text),
    ("parent", Place::Dom, |w, a| link(w, a, dom::lfdom_parent)),
    ("first", Place::Dom, |w, a| link(w, a, dom::lfdom_first)),
    ("last", Place::Dom, |w, a| link(w, a, dom::lfdom_last)),
    ("prev", Place::Dom, |w, a| link(w, a, dom::lfdom_prev)),
    ("next", Place::Dom, |w, a| link(w, a, dom::lfdom_next)),
    ("owner", Place::Dom, |w, a| link(w, a, dom::lfdom_owner)),
    ("kind", Place::Dom, |w, a| link(w, a, dom::lfdom_kind)),
    ("ns", Place::Dom, |w, a| link(w, a, dom::lfdom_ns)),
    ("root", Place::Dom, |w, a| link(w, a, dom::lfdom_root)),
    ("index", Place::Dom, |w, a| link(w, a, dom::lfdom_index)),
    ("childCount", Place::Dom, |w, a| link(w, a, dom::lfdom_child_count)),
    ("templateContent", Place::Dom, |w, a| link(w, a, dom::lfdom_template_content)),
    ("quirks", Place::Dom, |w, a| link(w, a, dom::lfdom_quirks)),
    ("inert", Place::Dom, |w, a| link(w, a, dom::lfdom_inert)),
    ("inertOf", Place::Dom, |w, a| link(w, a, dom::lfdom_inert_of)),
    ("brings", Place::Dom, |w, a| link(w, a, dom::lfdom_brings)),
    ("nameKey", Place::Dom, |w, a| link(w, a, dom::lfdom_name_key)),
    ("main", Place::Dom, |w, _| Ret::Num(unsafe { dom::lfdom_main(w.dom) } as f64)),
    ("contains", Place::Dom, contains),
    ("compare", Place::Dom, compare),
    ("childAt", Place::Dom, child_at),
    ("string", Place::Dom, string),
    ("setData", Place::Dom, set_data),
    ("setTextContent", Place::Dom, set_text_content),
    ("attrCount", Place::Dom, attr_count),
    ("attrAt", Place::Dom, attr_at),
    ("getAttr", Place::Dom, get_attr),
    ("getAttrNS", Place::Dom, get_attr_ns),
    ("setAttr", Place::Dom, set_attr),
    ("setAttrNS", Place::Dom, set_attr_ns),
    ("removeAttr", Place::Dom, remove_attr),
    ("removeAttrNS", Place::Dom, remove_attr_ns),
    ("createElement", Place::Dom, create_element),
    ("createText", Place::Dom, create_text),
    ("createFragment", Place::Dom, |w, a| Ret::Num(unsafe { dom::lfdom_create_fragment(w.dom, a.u32(0)) } as f64)),
    ("createDocument", Place::Dom, |w, _| Ret::Num(unsafe { dom::lfdom_create_document(w.dom) } as f64)),
    ("createDoctype", Place::Dom, create_doctype),
    ("insert", Place::Dom, |w, a| {
        let (p, n, before) = (a.u32(0), a.u32(1), a.u32(2));
        unsafe { dom::lfdom_insert(w.dom, p, n, before) };
        Ret::Undefined
    }),
    ("remove", Place::Dom, |w, a| {
        unsafe { dom::lfdom_remove(w.dom, a.u32(0)) };
        Ret::Undefined
    }),
    ("clone", Place::Dom, |w, a| {
        let (id, deep, owner) = (a.u32(0), a.u32(1), a.u32(2));
        let copy = unsafe { dom::lfdom_clone(w.dom, id, deep, owner) };
        checked(Ret::Num(copy as f64))
    }),
    ("adopt", Place::Dom, |w, a| {
        let (id, doc) = (a.u32(0), a.u32(1));
        Ret::Num(unsafe { dom::lfdom_adopt(w.dom, id, doc) } as f64)
    }),
    ("parseFragment", Place::Dom, parse_fragment),
    ("streamOpen", Place::Dom, |w, a| {
        let v: Vec<u32> = (0..6).map(|i| a.u32(i)).collect();
        Ret::Num(unsafe { dom::lfdom_stream_open(w.dom, v[0], v[1], v[2], v[3], v[4], v[5]) } as f64)
    }),
    ("streamWrite", Place::Dom, stream_write),
    ("streamFree", Place::Dom, |w, a| {
        unsafe { dom::lfdom_stream_free(w.dom, a.u32(0)) };
        Ret::Undefined
    }),
    ("streamNoShadowHosts", Place::Dom, stream_no_shadow_hosts),
    ("templateHost", Place::Dom, |w, a| Ret::Num(unsafe { dom::lfdom_template_host(w.dom, a.u32(0)) } as f64)),
    ("parseDocument", Place::Dom, parse_document),
    ("setQuirks", Place::Dom, |w, a| {
        let (doc, mode) = (a.u32(0), a.u32(1));
        unsafe { dom::lfdom_set_quirks(w.dom, doc, mode) };
        Ret::Undefined
    }),
    ("setHostId", Place::Dom, |w, a| {
        let (id, host) = (a.u32(0), a.f64(1));
        unsafe { dom::lfdom_set_host_id(w.dom, 0, id, host) };
        Ret::Undefined
    }),
    ("hostId", Place::Dom, |w, a| Ret::Num(unsafe { dom::lfdom_host_id(w.dom, 0, a.u32(0)) })),
    ("byHostId", Place::Dom, |w, a| Ret::Num(unsafe { dom::lfdom_by_host_id(w.dom, 0, a.f64(0)) } as f64)),
    ("setRecording", Place::Dom, |w, a| {
        let on = a.bool(0);
        unsafe { dom::lfdom_set_recording(w.dom, on as u32) };
        Ret::Undefined
    }),
    ("takeRecords", Place::Dom, |w, _| {
        let mut n = 0usize;
        let p = unsafe { dom::lfdom_take_records(w.dom, 0, &mut n) };
        Ret::Str(bytes_of(p, n))
    }),
    ("waiting", Place::Dom, |w, _| Ret::Bool(unsafe { dom::lfdom_waiting(w.dom, 0) } != 0)),
    ("version", Place::Dom, |w, _| Ret::Num(unsafe { dom::lfdom_version(w.dom) })),
    ("moved", Place::Dom, |w, a| Ret::Num(unsafe { dom::lfdom_moved(w.dom, a.u32(0)) })),
    ("fieldName", Place::Dom, field_name),
    ("judge", Place::Dom, judge),
    ("userAgent", Place::Dom, |w, _| {
        let mut n = 0usize;
        let p = unsafe { dom::lfdom_user_agent(w.dom, &mut n) };
        if p.is_null() { Ret::Undefined } else { Ret::Str(bytes_of(p, n)) }
    }),
    ("hold", Place::Dom, |w, a| Ret::Num(unsafe { dom::lfdom_hold(w.dom, a.u32(0)) } as f64)),
    ("unhold", Place::Dom, |w, a| {
        unsafe { dom::lfdom_unhold(w.dom, a.u32(0)) };
        Ret::Undefined
    }),
    ("promote", Place::Dom, |w, a| Ret::Num(unsafe { dom::lfdom_promote(w.dom, a.u32(0)) } as f64)),
    ("promoted", Place::Dom, |w, _| {
        let mut n = 0usize;
        let ids = unsafe { dom::lfdom_promoted(w.dom, &mut n) };
        Ret::Ids(ids_of(ids, n))
    }),
    ("held", Place::Dom, |w, _| {
        let mut n = 0usize;
        let ids = unsafe { dom::lfdom_held(w.dom, &mut n) };
        Ret::Ids(ids_of(ids, n))
    }),
    ("weakWrappers", Place::Dom, |w, a| {
        unsafe { dom::lfdom_weak_wrappers(w.dom, a.u32(0)) };
        Ret::Undefined
    }),
    ("collect", Place::Dom, |w, _| {
        if unsafe { dom::lfdom_collect_advised(w.dom) } == 0 {
            return Ret::Num(0.0);
        }
        w.collect_asked = true;
        Ret::Num(1.0)
    }),
    ("keep", Place::Dom, |w, a| {
        unsafe { dom::lfdom_keep(w.dom, a.u32(0)) };
        Ret::Undefined
    }),
    ("reclaim", Place::Dom, |w, _| {
        let mut n = 0usize;
        let ids = unsafe { dom::lfdom_reclaim(w.dom, &mut n) };
        Ret::Ids(ids_of(ids, n))
    }),
    ("elements", Place::Dom, elements),
    ("idb", Place::Dom, idb),
    ("crypto", Place::Dom, crypto_call),
    ("image", Place::Dom, image_call),
    ("imageInfo", Place::Dom, image_info_call),
    ("imageDecode", Place::Dom, image_decode_call),
    ("svgInfo", Place::Dom, svg_info_call),
    ("svgDraw", Place::Dom, svg_draw_call),
];

/// A world (returned to the host as its `Lfjs`).
pub struct World {
    host: LfjsHost,
    user: *mut c_void,
    pub(crate) engine: Option<engine::Engine>,
    main_kind: i32,
    in_host: u32,
    pub(crate) depth: u32,
    result: Option<String>,
    /// Its result as bytes (lilyjs_result_bytes), an ArrayBuffer to the script.
    result_bytes: Option<crate::ResultBytes>,
    text: Vec<u8>,
    error: Vec<u8>,
    pub(crate) dom: *mut DomWorld,
    budget: u32,
    /// The DOM asked for a collection (`__dom.collect`): done at the end of the entry.
    collect_asked: bool,
}

/// How an evaluation or a call ended, as an engine tells it.
pub(crate) enum Outcome {
    /// Its value as text (None: undefined).
    Value(Option<String>),
    /// What it threw: its message, then its stack.
    Threw(String),
    /// No such function (a call).
    NoFunction,
}

pub(crate) fn bytes_of(p: *const c_char, n: usize) -> Vec<u8> {
    if p.is_null() || n == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(p.cast::<u8>(), n) }.to_vec() }
}

fn ids_of(p: *const u32, n: usize) -> Vec<u32> {
    if p.is_null() || n == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(p, n) }.to_vec() }
}

fn pn(s: &Option<String>) -> (*const c_char, usize) {
    match s {
        Some(s) => (s.as_ptr().cast(), s.len()),
        None => (std::ptr::null(), 0),
    }
}

/// After a long native operation: past the scripts' budget, the script is stopped with it (v8world.rs's).
fn checked(r: Ret) -> Ret {
    if crate::dom::past_budget() { Ret::Throw("interrupted: the script ran past its time budget".into()) } else { r }
}

/// Calls the native function `index` of NATIVES for the engine (its module's callback); a panic in it, or in a function
/// of the native DOM under it, is thrown (panics.rs).
pub(crate) fn call(world: *mut World, index: usize, args: &mut dyn Args) -> Ret {
    // SAFETY: the engine's functions are made with their world's pointer, which outlives its engine.
    let w = unsafe { &mut *world };
    match NATIVES.get(index) {
        Some((name, _, f)) => crate::panics::caught(name, || f(w, args)).unwrap_or_else(|| Ret::Throw(crate::panics::MESSAGE.into())),
        None => Ret::Throw("no such native function".into()),
    }
}

// ---- The world's globals. ----

fn host_call(w: &mut World, a: &mut dyn Args) -> Ret {
    if a.len() < 1 {
        return Ret::Throw("__lily_host(op, arg): no operation".into());
    }
    let Ok(Some(op)) = a.string(0) else { return Ret::Throw("__lily_host(op, arg): no operation".into()) };
    let mut arg = match a.string(1) {
        Ok(s) => s.unwrap_or_default().into_bytes(),
        Err(()) => return Ret::Throw("__lily_host: the argument is not text".into()),
    };
    // `__lily_host(op, head, bytes)`: a typed array's bytes after the text, as they are.
    if a.len() > 2
        && let Some(bytes) = a.bytes(2)
    {
        arg.extend_from_slice(&bytes);
    }
    let saved = w.result.take();
    w.in_host += 1;
    let me = w as *mut World as *mut Lfjs;
    let status = match w.host {
        // SAFETY: the host's callback, with its user pointer and this world, the strings valid for the call.
        Some(host) => unsafe { host(w.user, me, op.as_ptr().cast(), op.len(), arg.as_ptr().cast(), arg.len()) },
        None => 1,
    };
    w.in_host -= 1;
    let result = std::mem::replace(&mut w.result, saved);
    let bytes = w.result_bytes.take();
    if status != 0 {
        return Ret::Throw(result.unwrap_or_else(|| "the host refused the operation".into()));
    }
    match result {
        _ if bytes.is_some() => Ret::Buffer(bytes.map(crate::ResultBytes::into_vec).unwrap_or_default()),
        Some(text) => Ret::Str(text.into_bytes()),
        None => Ret::Undefined,
    }
}

fn bytes_call(_: &mut World, a: &mut dyn Args) -> Ret {
    match a.latin1(0) {
        Ok(bytes) => Ret::Buffer(bytes),
        Err(()) => Ret::TypeError("__lily_bytes: not a binary string (a character above 255)".into()),
    }
}

fn binary_call(_: &mut World, a: &mut dyn Args) -> Ret {
    match a.bytes(0) {
        Some(bytes) => Ret::Latin1(bytes),
        None => Ret::TypeError("__lily_binary: not a typed array".into()),
    }
}

fn base64_call(_: &mut World, a: &mut dyn Args) -> Ret {
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let Some(bytes) = a.bytes(0) else { return Ret::TypeError("__lily_base64: not a typed array".into()) };
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let v = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(B64[(v >> 18 & 63) as usize]);
        out.push(B64[(v >> 12 & 63) as usize]);
        out.push(if chunk.len() > 1 { B64[(v >> 6 & 63) as usize] } else { b'=' });
        out.push(if chunk.len() > 2 { B64[(v & 63) as usize] } else { b'=' });
    }
    Ret::Latin1(out)
}

/// `__lily_esm_transform(code, name)`: a module's source as the script that defines it (src/esm.rs).
fn esm_transform(_: &mut World, a: &mut dyn Args) -> Ret {
    let Ok(Some(code)) = a.string(0) else { return Ret::TypeError("__lily_esm_transform(code, name)".into()) };
    let name = a.string(1).ok().flatten().unwrap_or_default();
    Ret::Str(crate::esm::rewrite(&code, &name).script.into_bytes())
}

// ---- The native DOM's glue (v8world.rs's, dombind.c's). ----

fn link(w: &mut World, a: &mut dyn Args, f: unsafe extern "C" fn(*mut DomWorld, u32) -> u32) -> Ret {
    let id = a.u32(0);
    Ret::Num(unsafe { f(w.dom, id) } as f64)
}

fn contains(w: &mut World, a: &mut dyn Args) -> Ret {
    let (x, y) = (a.u32(0), a.u32(1));
    Ret::Bool(unsafe { dom::lfdom_contains(w.dom, x, y) } != 0)
}

fn compare(w: &mut World, a: &mut dyn Args) -> Ret {
    let (x, y) = (a.u32(0), a.u32(1));
    Ret::Num(unsafe { dom::lfdom_compare(w.dom, x, y) } as f64)
}

fn child_at(w: &mut World, a: &mut dyn Args) -> Ret {
    let (x, y) = (a.u32(0), a.u32(1));
    Ret::Num(unsafe { dom::lfdom_child_at(w.dom, x, y) } as f64)
}

fn string(w: &mut World, a: &mut dyn Args) -> Ret {
    let (id, which) = (a.u32(0), a.u32(1));
    let mut n = 0usize;
    let p = unsafe { dom::lfdom_string(w.dom, id, which, &mut n) };
    let r = Ret::Str(bytes_of(p, n));
    if (4..=6).contains(&which) { checked(r) } else { r }
}

macro_rules! arg_string {
    ($a:expr, $i:expr) => {
        match $a.string($i) {
            Ok(s) => s,
            Err(()) => return Ret::Undefined,
        }
    };
}

fn set_data(w: &mut World, a: &mut dyn Args) -> Ret {
    let t = arg_string!(a, 1);
    let id = a.u32(0);
    let (p, n) = pn(&t);
    unsafe { dom::lfdom_set_data(w.dom, id, p, n) };
    Ret::Undefined
}

fn set_text_content(w: &mut World, a: &mut dyn Args) -> Ret {
    let t = arg_string!(a, 1);
    let id = a.u32(0);
    let (p, n) = pn(&t);
    Ret::Num(unsafe { dom::lfdom_set_text_content(w.dom, id, p, n) } as f64)
}

fn attr_count(w: &mut World, a: &mut dyn Args) -> Ret {
    Ret::Num(unsafe { dom::lfdom_attr_count(w.dom, a.u32(0)) } as f64)
}

fn attr_at(w: &mut World, a: &mut dyn Args) -> Ret {
    let (id, i, which) = (a.u32(0), a.u32(1), a.u32(2));
    let mut n = 0usize;
    let p = unsafe { dom::lfdom_attr_at(w.dom, id, i, which, &mut n) };
    Ret::Str(bytes_of(p, n))
}

fn get_attr(w: &mut World, a: &mut dyn Args) -> Ret {
    let name = arg_string!(a, 1);
    let id = a.u32(0);
    let (np, nn) = pn(&name);
    let (mut found, mut n) = (0u32, 0usize);
    let p = unsafe { dom::lfdom_get_attr(w.dom, id, np, nn, &mut found, &mut n) };
    if found != 0 { Ret::Str(bytes_of(p, n)) } else { Ret::Null }
}

fn get_attr_ns(w: &mut World, a: &mut dyn Args) -> Ret {
    let ns = arg_string!(a, 1);
    let local = arg_string!(a, 2);
    let id = a.u32(0);
    let ((x, xn), (l, ln)) = (pn(&ns), pn(&local));
    let (mut found, mut n) = (0u32, 0usize);
    let p = unsafe { dom::lfdom_get_attr_ns(w.dom, id, x, xn, l, ln, &mut found, &mut n) };
    if found != 0 { Ret::Str(bytes_of(p, n)) } else { Ret::Null }
}

fn set_attr(w: &mut World, a: &mut dyn Args) -> Ret {
    let name = arg_string!(a, 1);
    let value = arg_string!(a, 2);
    let id = a.u32(0);
    let ((x, xn), (v, vn)) = (pn(&name), pn(&value));
    unsafe { dom::lfdom_set_attr(w.dom, id, x, xn, v, vn) };
    Ret::Undefined
}

fn set_attr_ns(w: &mut World, a: &mut dyn Args) -> Ret {
    let ns = arg_string!(a, 1);
    let q = arg_string!(a, 2);
    let value = arg_string!(a, 3);
    let id = a.u32(0);
    let ((x, xn), (qp, qn), (v, vn)) = (pn(&ns), pn(&q), pn(&value));
    unsafe { dom::lfdom_set_attr_ns(w.dom, id, x, xn, qp, qn, v, vn) };
    Ret::Undefined
}

fn remove_attr(w: &mut World, a: &mut dyn Args) -> Ret {
    let name = arg_string!(a, 1);
    let id = a.u32(0);
    let (x, xn) = pn(&name);
    Ret::Bool(unsafe { dom::lfdom_remove_attr(w.dom, id, x, xn) } != 0)
}

fn remove_attr_ns(w: &mut World, a: &mut dyn Args) -> Ret {
    let ns = arg_string!(a, 1);
    let local = arg_string!(a, 2);
    let id = a.u32(0);
    let ((x, xn), (l, ln)) = (pn(&ns), pn(&local));
    Ret::Bool(unsafe { dom::lfdom_remove_attr_ns(w.dom, id, x, xn, l, ln) } != 0)
}

fn create_element(w: &mut World, a: &mut dyn Args) -> Ret {
    let ns = arg_string!(a, 1);
    let q = arg_string!(a, 2);
    let doc = a.u32(0);
    let local = a.bool(3);
    let ((x, xn), (qp, qn)) = (pn(&ns), pn(&q));
    let id = unsafe { if local { dom::lfdom_create_element_local(w.dom, doc, x, xn, qp, qn) } else { dom::lfdom_create_element(w.dom, doc, x, xn, qp, qn) } };
    Ret::Num(id as f64)
}

fn create_text(w: &mut World, a: &mut dyn Args) -> Ret {
    let text = arg_string!(a, 2);
    let target = arg_string!(a, 3);
    let (doc, kind) = (a.u32(0), a.u32(1));
    let ((t, tn), (g, gn)) = (pn(&text), pn(&target));
    Ret::Num(unsafe { dom::lfdom_create_text(w.dom, doc, kind, t, tn, g, gn) } as f64)
}

fn create_doctype(w: &mut World, a: &mut dyn Args) -> Ret {
    let name = arg_string!(a, 1);
    let public = arg_string!(a, 2);
    let system = arg_string!(a, 3);
    let doc = a.u32(0);
    let ((x, xn), (p, pnn), (y, yn)) = (pn(&name), pn(&public), pn(&system));
    Ret::Num(unsafe { dom::lfdom_create_doctype(w.dom, doc, x, xn, p, pnn, y, yn) } as f64)
}

fn parse_fragment(w: &mut World, a: &mut dyn Args) -> Ret {
    let html = arg_string!(a, 2);
    let (context, owner, no_scripting) = (a.u32(0), a.u32(1), a.u32(3));
    let (h, hn) = pn(&html);
    let id = unsafe { dom::lfdom_parse_fragment(w.dom, context, owner, h, hn, no_scripting) };
    checked(Ret::Num(id as f64))
}

fn stream_write(w: &mut World, a: &mut dyn Args) -> Ret {
    let chunk = arg_string!(a, 1);
    let (handle, last) = (a.u32(0), a.u32(2));
    let (c, cn) = pn(&chunk);
    let mut n = 0usize;
    let out = unsafe { dom::lfdom_stream_write(w.dom, handle, c, cn, last, &mut n) };
    checked(Ret::Ids(ids_of(out, n)))
}

fn stream_no_shadow_hosts(w: &mut World, a: &mut dyn Args) -> Ret {
    let names = arg_string!(a, 1);
    let handle = a.u32(0);
    let (p, n) = pn(&names);
    unsafe { dom::lfdom_stream_no_shadow_hosts(w.dom, handle, p, n) };
    Ret::Undefined
}

fn parse_document(w: &mut World, a: &mut dyn Args) -> Ret {
    let html = arg_string!(a, 1);
    let (doc, no_scripting) = (a.u32(0), a.u32(2));
    let (h, hn) = pn(&html);
    let id = unsafe { dom::lfdom_parse_document(w.dom, doc, h, hn, no_scripting) };
    checked(Ret::Num(id as f64))
}

fn elements(w: &mut World, a: &mut dyn Args) -> Ret {
    let arg = arg_string!(a, 2);
    let (root, how) = (a.u32(0), a.u32(1));
    let (x, xn) = pn(&arg);
    let mut n = 0usize;
    let ids = unsafe { dom::lfdom_elements(w.dom, root, how, x, xn, &mut n) };
    checked(Ret::Ids(ids_of(ids, n)))
}

fn query(w: &mut World, a: &mut dyn Args) -> Ret {
    let sel = arg_string!(a, 1);
    let (root, all) = (a.u32(0), a.bool(2));
    let (p, n0) = pn(&sel);
    let (mut error, mut n) = (0u32, 0usize);
    let ids = unsafe { dom::lfdom_query(w.dom, root, p, n0, all as u32, &mut error, &mut n) };
    checked(if error != 0 { Ret::Null } else { Ret::Ids(ids_of(ids, n)) })
}

fn matches(w: &mut World, a: &mut dyn Args) -> Ret {
    let sel = arg_string!(a, 1);
    let id = a.u32(0);
    let (p, n) = pn(&sel);
    let r = unsafe { dom::lfdom_matches(w.dom, id, p, n) };
    checked(if r == 2 { Ret::Null } else { Ret::Bool(r != 0) })
}

fn judge(_: &mut World, a: &mut dyn Args) -> Ret {
    Ret::Str(crate::fields::judge(&arg_string!(a, 0).unwrap_or_default()).into_bytes())
}

fn field_name(w: &mut World, a: &mut dyn Args) -> Ret {
    let name = arg_string!(a, 0);
    let (p, n) = pn(&name);
    Ret::Bool(unsafe { dom::lfdom_field_name(w.dom, p, n) } != 0)
}

fn closest(w: &mut World, a: &mut dyn Args) -> Ret {
    let sel = arg_string!(a, 1);
    let id = a.u32(0);
    let (p, n) = pn(&sel);
    let mut error = 0u32;
    let r = unsafe { dom::lfdom_closest(w.dom, id, p, n, &mut error) };
    checked(if error != 0 { Ret::Null } else { Ret::Num(r as f64) })
}

fn set_state(w: &mut World, a: &mut dyn Args) -> Ret {
    let (id, bits, on) = (a.u32(0), a.u32(1), a.bool(2));
    unsafe { dom::lfdom_set_state(w.dom, id, bits, on as u32) };
    Ret::Undefined
}

fn set_html_document(w: &mut World, a: &mut dyn Args) -> Ret {
    let (doc, html) = (a.u32(0), a.bool(1));
    unsafe { dom::lfdom_set_html_document(w.dom, doc, html as u32) };
    Ret::Undefined
}

fn set_shadow(w: &mut World, a: &mut dyn Args) -> Ret {
    let (host, root) = (a.u32(0), a.u32(1));
    unsafe { dom::lfdom_set_shadow(w.dom, host, root) };
    Ret::Undefined
}

/// adoptSheets(root, ...numbers).
fn adopt_sheets(w: &mut World, a: &mut dyn Args) -> Ret {
    let root = a.u32(0);
    let sheets: Vec<u32> = (1..a.len()).map(|i| a.u32(i)).collect();
    unsafe { dom::lfdom_adopt_sheets(w.dom, root, sheets.as_ptr(), sheets.len()) };
    Ret::Undefined
}

fn sheet_text(w: &mut World, a: &mut dyn Args) -> Ret {
    let t = arg_string!(a, 1);
    let sheet = a.u32(0);
    let (p, n) = pn(&t);
    unsafe { dom::lfdom_set_sheet_text(w.dom, sheet, p, n) };
    Ret::Undefined
}

fn idb(w: &mut World, a: &mut dyn Args) -> Ret {
    let op = a.u32(0);
    let Some(request) = a.bytes(1) else { return Ret::Throw("idb(op, ArrayBuffer): not an ArrayBuffer".into()) };
    let kind = w.main_kind;
    // SAFETY: the world's live DOM.
    Ret::Buffer(unsafe { (*w.dom).idb.call_out(kind, op, &request) }.to_vec())
}

/// __dom.crypto(op, ...args) (v8world.rs's): Web Crypto's native side for this world.
fn crypto_call(w: &mut World, a: &mut dyn Args) -> Ret {
    let op = if a.len() > 0 && a.is_string(0) { a.string(0).ok().flatten().unwrap_or_default() } else { String::new() };
    if op == "fill" {
        return crypto_fill(a);
    }
    let mut owned: Vec<crate::crypto::Secret> = Vec::new();
    for i in 0..a.len().min(8) {
        if let Some(bytes) = a.bytes(i) {
            owned.push(crate::crypto::Secret::new(bytes));
            continue;
        }
        match a.string(i) {
            Ok(Some(text)) => owned.push(crate::crypto::Secret::new(text.into_bytes())),
            Ok(None) => owned.push(crate::crypto::Secret::default()),
            Err(()) => return Ret::Undefined,
        }
    }
    let list: Vec<&[u8]> = owned.iter().map(|b| &b[..]).collect();
    let owner = w as *mut World as usize;
    let (status, out) = crate::crypto::run_in(crate::crypto::world_id(owner), crate::crypto::transit_id(owner), &list);
    if status != 0 {
        return Ret::Str(out[0].0.to_vec());
    }
    Ret::List(out.iter().map(|(o, text)| if *text { Ret::Str(o.to_vec()) } else { Ret::Buffer(o.to_vec()) }).collect())
}

fn crypto_fill(a: &mut dyn Args) -> Ret {
    let Some((p, n, kind)) = a.view_mut(1) else { return Ret::Str(b"TypeError:The argument is not an ArrayBufferView.".to_vec()) };
    if kind == ViewKind::Other {
        return Ret::Str(b"TypeMismatchError:The array is not an integer typed array.".to_vec());
    }
    // SAFETY: the view's own bytes, alive through the call; nothing runs meanwhile.
    let out: &mut [u8] = if n == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(p, n) } };
    match crate::crypto::fill(out) {
        Ok(()) => Ret::Undefined,
        Err((name, message)) => Ret::Str(format!("{name}:{message}").into_bytes()),
    }
}

fn image_call(_: &mut World, a: &mut dyn Args) -> Ret {
    let kind = a.u32(0);
    let (width, height) = (a.u32(2), a.u32(3));
    let quality = a.f64(4);
    let in_base64 = a.bool(5);
    let Some(pixels) = a.bytes(1) else { return Ret::Str(b"TypeError:The pixels are not a typed array.".to_vec()) };
    match crate::image::run(kind, &pixels, width, height, quality, in_base64) {
        Ok(out) => Ret::List(vec![if in_base64 { Ret::Str(out) } else { Ret::Buffer(out) }]),
        Err(e) => Ret::Str(e.into_bytes()),
    }
}

fn image_source(a: &mut dyn Args, i: usize) -> Option<(Vec<u8>, bool)> {
    if a.is_string(i) {
        return a.string(i).ok().flatten().map(|s| (s.into_bytes(), true));
    }
    a.bytes(i).map(|b| (b, false))
}

fn image_info_call(_: &mut World, a: &mut dyn Args) -> Ret {
    let Some((bytes, in_base64)) = image_source(a, 0) else { return Ret::Null };
    match crate::image::info(&bytes, in_base64) {
        Some(found) => Ret::List(found.iter().map(|&x| Ret::Num(f64::from(x))).collect()),
        None => Ret::Null,
    }
}

fn image_decode_call(_: &mut World, a: &mut dyn Args) -> Ret {
    let Some((bytes, in_base64)) = image_source(a, 0) else { return Ret::Bool(false) };
    let Some((p, n, kind)) = a.view_mut(1) else { return Ret::Bool(false) };
    if !matches!(kind, ViewKind::Uint8 | ViewKind::Uint8Clamped) {
        return Ret::Bool(false);
    }
    // SAFETY: the view's own bytes (the source was copied before); nothing runs meanwhile.
    let out: &mut [u8] = if n == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(p, n) } };
    Ret::Bool(crate::image::decode_into(&bytes, in_base64, out))
}

fn svg_info_call(_: &mut World, a: &mut dyn Args) -> Ret {
    let Some((bytes, in_base64)) = image_source(a, 0) else { return Ret::Null };
    match crate::image::svg::info(&bytes, in_base64) {
        Some(found) => Ret::List(found.iter().map(|&x| Ret::Num(x)).collect()),
        None => Ret::Null,
    }
}

fn svg_draw_call(_: &mut World, a: &mut dyn Args) -> Ret {
    let Some((bytes, in_base64)) = image_source(a, 0) else { return Ret::Bool(false) };
    let Some(spec) = a.bytes(1) else { return Ret::Bool(false) };
    let spec: Vec<f64> = spec.chunks_exact(8).map(|b| f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])).collect();
    let Some((p, n, kind)) = a.view_mut(2) else { return Ret::Bool(false) };
    if !matches!(kind, ViewKind::Uint8 | ViewKind::Uint8Clamped) {
        return Ret::Bool(false);
    }
    // SAFETY: the view's own bytes (the source and the numbers were copied before); nothing runs meanwhile.
    let out: &mut [u8] = if n == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(p, n) } };
    Ret::Bool(crate::image::svg::draw_into(&bytes, in_base64, &spec, out))
}

// ---- Entries from the host. ----

fn set_text(buffer: &mut Vec<u8>, text: &[u8]) {
    buffer.clear();
    buffer.extend_from_slice(text);
    buffer.push(0);
}

/// Runs `f` with the world's engine as an entry from the host: its budget set at the outermost, and the collection
/// the DOM asked for done when it ends.
fn entry(js: *mut Lfjs, f: impl FnOnce(&mut engine::Engine) -> Outcome) -> (c_int, Option<String>) {
    let w = unsafe { &mut *(js as *mut World) };
    if w.depth == 0 && too_little_stack() {
        set_text(&mut w.error, b"too little stack left on this thread to run scripts");
        return (LFJS_EXCEPTION, None);
    }
    let outer = crate::dom::native_deadline();
    if w.depth == 0 {
        crate::dom::set_native_budget(w.budget as u64);
    }
    w.depth += 1;
    let engine = w.engine.as_mut().expect("a world's engine") as *mut engine::Engine;
    // SAFETY: the engine lives as long as the world; natives reach the world through its pointer, not this borrow.
    let outcome = crate::panics::caught("entry", || f(unsafe { &mut *engine })).unwrap_or_else(|| Outcome::Threw(crate::panics::MESSAGE.into()));
    let w = unsafe { &mut *(js as *mut World) };
    w.depth -= 1;
    if w.depth == 0 {
        crate::dom::set_native_deadline(outer);
        if std::mem::take(&mut w.collect_asked) {
            unsafe { &mut *engine }.collect(false);
        }
    }
    match outcome {
        Outcome::Value(v) => {
            set_text(&mut w.text, v.as_deref().unwrap_or("").as_bytes());
            (LFJS_OK, v)
        }
        Outcome::Threw(e) => {
            let interrupted = e.starts_with("interrupted:");
            set_text(&mut w.error, e.as_bytes());
            (if interrupted { LFJS_INTERRUPTED } else { LFJS_EXCEPTION }, None)
        }
        Outcome::NoFunction => {
            set_text(&mut w.text, b"");
            (LFJS_NO_FUNCTION, None)
        }
    }
}

/// The module runtime's source (src/esm.js), run in each realm before the DOM's.
pub(crate) static ESM_RUNTIME: &str = include_str!("esm.js");

pub unsafe fn lilyjs_engine_version() -> *const c_char {
    static VERSION: std::sync::OnceLock<std::ffi::CString> = std::sync::OnceLock::new();
    VERSION.get_or_init(|| std::ffi::CString::new(engine::Engine::version()).unwrap()).as_ptr()
}

pub unsafe fn lilyjs_new(host: LfjsHost, user: *mut c_void, _memory_limit: usize, stack_size: usize, _family: *const c_void) -> *mut Lfjs {
    if host.is_none() {
        return std::ptr::null_mut();
    }
    let w = Box::into_raw(Box::new(World {
        host,
        user,
        engine: None,
        main_kind: 0,
        in_host: 0,
        depth: 0,
        result: None,
        result_bytes: None,
        text: vec![0],
        error: vec![0],
        dom: std::ptr::null_mut(),
        budget: 0,
        collect_asked: false,
    }));
    let Some(e) = engine::Engine::new(w, stack_size) else {
        drop(unsafe { Box::from_raw(w) });
        return std::ptr::null_mut();
    };
    // (In its world first: its natives find it there, where it stays.)
    let e = unsafe { (*w).engine.insert(e) };
    e.install(Place::Global);
    // The module runtime keeps the natives it needs before the DOM's script deletes their globals.
    if let Outcome::Threw(t) = e.eval(ESM_RUNTIME.as_bytes(), "lily-esm.js") {
        eprintln!("lilyframe_jsbridge: the module runtime did not start: {t}");
    }
    w as *mut Lfjs
}

pub unsafe fn lilyjs_free(js: *mut Lfjs) {
    if js.is_null() {
        return;
    }
    let mut w = unsafe { Box::from_raw(js as *mut World) };
    let dom = w.dom;
    drop(w.engine.take());
    drop(w);
    if !dom.is_null() {
        unsafe { dom::lfdom_free(dom) };
    }
}

pub unsafe fn lilyjs_set_memory_limit(_js: *mut Lfjs, _memory_limit: usize) {}

pub unsafe fn lilyjs_set_budget(js: *mut Lfjs, milliseconds: u32) {
    let w = unsafe { &mut *(js as *mut World) };
    w.budget = milliseconds;
    if let Some(e) = w.engine.as_mut() {
        e.set_budget(milliseconds);
    }
}

pub unsafe fn lilyjs_trim(js: *mut Lfjs) {
    let w = unsafe { &mut *(js as *mut World) };
    if w.depth == 0
        && let Some(e) = w.engine.as_mut()
    {
        let t = std::time::Instant::now();
        e.collect(true);
        trace("trim", "", t);
    }
}

pub unsafe fn lilyjs_eval(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int {
    let code = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let name = if filename.is_null() { "<script>".to_string() } else { unsafe { CStr::from_ptr(filename) }.to_string_lossy().into_owned() };
    let t = std::time::Instant::now();
    let r = entry(js, |e| if module != 0 { e.eval_module(code, &name) } else { e.eval(code, &name) }).0;
    trace("eval", &name, t);
    r
}

fn tracing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LFJS_TRACE_ENTRIES").is_some())
}

/// LFJS_TRACE_ENTRIES: each entry of the host's (an evaluation, a call, a trim) of 10 ms or more, on stderr.
fn trace(what: &str, name: &str, since: std::time::Instant) {
    if tracing() {
        let ms = since.elapsed().as_secs_f64() * 1000.0;
        if ms >= 10.0 {
            eprintln!("lfjs: {what} {name}: {ms:.1} ms");
        }
    }
}

pub unsafe fn lilyjs_call(js: *mut Lfjs, name: *const c_char, arg: *const c_char, length: usize) -> c_int {
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
    let arg = if arg.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(arg.cast::<u8>(), length) } };
    let t = std::time::Instant::now();
    let r = entry(js, |e| e.call_entry(&name, arg)).0;
    trace("call", &name, t);
    r
}

pub unsafe fn lilyjs_run_jobs(js: *mut Lfjs) -> c_int {
    // (The text of the call before stays the world's: a host reads it after running the jobs.)
    let text = std::mem::take(unsafe { &mut (*(js as *mut World)).text });
    let status = entry(js, |e| e.run_jobs()).0;
    unsafe { (*(js as *mut World)).text = text };
    match status {
        LFJS_OK => 0,
        _ => -1,
    }
}

pub unsafe fn lilyjs_text(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    let w = unsafe { &*(js as *mut World) };
    if !length.is_null() {
        unsafe { *length = w.text.len() - 1 };
    }
    w.text.as_ptr().cast()
}

pub unsafe fn lilyjs_error(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    let w = unsafe { &*(js as *mut World) };
    if !length.is_null() {
        unsafe { *length = w.error.len() - 1 };
    }
    w.error.as_ptr().cast()
}

pub unsafe fn lilyjs_result(js: *mut Lfjs, text: *const c_char, length: usize) {
    let w = unsafe { &mut *(js as *mut World) };
    if w.in_host == 0 {
        return;
    }
    let bytes = if text.is_null() { &[][..] } else { unsafe { std::slice::from_raw_parts(text.cast::<u8>(), length) } };
    w.result = Some(String::from_utf8_lossy(bytes).into_owned());
}

/// Inside a host call: `__lily_host` returns an ArrayBuffer of these bytes, taken as they are, not copied.
pub unsafe fn lilyjs_result_bytes(js: *mut Lfjs, bytes: crate::ResultBytes) {
    let w = unsafe { &mut *(js as *mut World) };
    if w.in_host > 0 {
        w.result_bytes = Some(bytes);
    }
}

pub unsafe fn lilyjs_memory_used(js: *mut Lfjs) -> usize {
    let w = unsafe { &mut *(js as *mut World) };
    w.engine.as_mut().map_or(0, |e| e.memory_used())
}

pub unsafe fn lilyjs_source_hash(code: *const c_char, length: usize) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) } {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub unsafe fn lilyjs_compile(js: *mut Lfjs, _code: *const c_char, _length: usize, _filename: *const c_char, _flags: u32) -> c_int {
    let w = unsafe { &mut *(js as *mut World) };
    set_text(&mut w.error, b"this engine has no bytecode envelopes: give the source");
    LFJS_EXCEPTION
}

pub unsafe fn lilyjs_add_bytecode(_js: *mut Lfjs, _data: *const u8, _length: usize) -> c_int {
    LFJS_BAD_BYTECODE
}

pub unsafe fn lilyjs_run_bytecode(_js: *mut Lfjs, _data: *const u8, _length: usize) -> c_int {
    LFJS_BAD_BYTECODE
}

pub unsafe fn lilyjs_bytecode_hits(_js: *mut Lfjs) -> u32 {
    0
}

pub unsafe fn lilyjs_set_main_kind(js: *mut Lfjs, kind: i32) {
    unsafe { (*(js as *mut World)).main_kind = kind };
}

pub unsafe fn lilyjs_interrupt(js: *mut Lfjs) {
    let w = unsafe { &*(js as *const World) };
    if let Some(e) = w.engine.as_ref() {
        e.interrupt();
    }
}

/// (No breaks in these engines' scripts.)
pub unsafe fn lilyjs_ask_turn(_js: *mut Lfjs) {}

/// These engines have no realms: an iframe's page gets a world of its own (`lfjs_new_page` 0).
pub unsafe fn lilyjs_new_page(_js: *mut Lfjs, _user: *mut c_void, _realm: c_int) -> c_int {
    0
}

pub unsafe fn lilyjs_enter_page(_js: *mut Lfjs, _page: c_int) -> c_int {
    0
}

pub unsafe fn lilyjs_free_page(_js: *mut Lfjs, _page: c_int) {}

pub unsafe fn lilyjs_user(js: *mut Lfjs) -> *mut c_void {
    if js.is_null() { std::ptr::null_mut() } else { unsafe { (*(js as *mut World)).user } }
}

pub unsafe fn lilyjs_set_dom_bytecode(_js: *mut Lfjs, _data: *const u8, _length: usize) {}

pub unsafe fn lilyjs_dom(js: *mut Lfjs) -> *mut c_void {
    unsafe { (*(js as *mut World)).dom as *mut c_void }
}

pub unsafe fn lilyjs_install_dom(js: *mut Lfjs, dom_world: *mut c_void) {
    let w = unsafe { &mut *(js as *mut World) };
    w.dom = dom_world as *mut DomWorld;
    if let Some(e) = w.engine.as_mut() {
        e.install(Place::Dom);
    }
}

/// The realm whose script is in the host call in progress: these worlds have one realm, the main one.
pub unsafe fn lilyjs_calling_realm(js: *mut Lfjs, kind: *mut c_int) -> c_int {
    let w = unsafe { &*(js as *mut World) };
    if !kind.is_null() {
        unsafe { *kind = if w.in_host > 0 { w.main_kind } else { 0 } };
    }
    0
}
