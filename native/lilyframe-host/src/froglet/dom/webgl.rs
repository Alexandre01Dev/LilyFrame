//! std.webgl for a page script (Froglet's Docs/froglet/web.md): the calls of a page's logic on WebGL 2, the frames it
//! asks for, what it watches on the page, the files it loads. The contexts are lilyframe-webgl's `Pages`, the ones a
//! JavaScript page has (its validation, its memory bound, its context loss), one `Pages` a world; this file does for a
//! page script what lilyframe-jsbridge's webgl.js does for JavaScript: it converts the arguments, names the objects, gives
//! a canvas its pixels at the end of a call and tells the page of a lost context.
//!
//! Nothing of a call is trusted (its lengths, its numbers, its objects): `read` takes it apart within its bounds, an object
//! of another context, of another world or of before a loss names nothing, and a call that cannot be read is refused with
//! a message (FLET3305). A page that came from the network has this and no native code: `loadBytes` and an image read
//! files of the page's site only (`page_file`).
//!
//! A call: the context (u32, 0 for none), the method (u32, `METHOD`'s answer), then its arguments, each a tag and what
//! it holds, little-endian: 0 null, 1 a Bool (u8), 2 an Int (i64), 3 a Float (f64), 4 a String (u32, UTF-8), 5 an object
//! (`Thing`: its kind u8, then u32s), 6 a list (u32, its values), 7 an array (its kind u8, its bytes u32: they are the
//! call's second text), 8 a node (i64). An answer: 0 nothing, 1 null, 2 to 6 as an argument (a number is 3), 7 an array
//! (kind u8, u32, bytes), 8 a node as an argument, 9 an info (u8: 1 an active one, 2 a precision, then a list), 10 the bytes written in the
//! call's array (u32, bytes).

use super::{Answer, DomCall, Ev, Fail, FrogletWorld, IdMap, MAX_DOM_TIMERS, Timer, bound, handle, refuse};
use lilyframe_webgl::front::{Op, PAGE_MEMORY};
use lilyframe_webgl::{Arg, Pages, Ret};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;

/// The operations (`DomCall::op`): a method called; a method's number by its name; a frame asked for; an element
/// watched; a file and an image loaded; what a listener is told; the page's clock.
const CALL: u32 = 220;
const METHOD: u32 = 221;
const FRAME: u32 = 222;
const WATCH: u32 = 223;
const LOAD: u32 = 224;
const IMAGE: u32 = 225;
const NEWS: u32 = 226;
const CLOCK: u32 = 227;
pub(super) const OPERATIONS: std::ops::RangeInclusive<u32> = CALL..=CLOCK;

/// The longest call (a shader's text, a list of numbers), the most values one holds, the most elements watched, the most
/// loads waiting and what the images a page loaded may hold together (the oldest are let go).
const MAX_CALL: usize = 32 << 20;
const MAX_VALUES: usize = 1 << 20;
const MAX_WATCHES: usize = 4096;
const MAX_LOADS: usize = 256;
const MAX_FILE: i64 = 256 << 20;
const MAX_PICTURES: usize = 256 << 20;

/// An object of another context (webgl.js's): INVALID_OPERATION in the crate.
const FOREIGN: u32 = u32::MAX;
const INVALID_VALUE: u32 = 0x501;
const INVALID_OPERATION: u32 = 0x502;
const CONTEXT_LOST: u32 = 0x9242;
const COMPLETION_STATUS: u32 = 0x91B1;

/// The kinds of `Thing`: the crate's own (front.rs, kind_of), then what only a page has.
const VERTEX_SHADER: u8 = 6;
const FRAGMENT_SHADER: u8 = 7;
const SYNC: u8 = 12;
const CONTEXT: u8 = 20;
const LOCATION: u8 = 21;
const EXTENSION: u8 = 22;
const PICTURE: u8 = 23;
const ATTRIBUTES: u8 = 24;

/// An array's kind (formats::view_fits).
const UINT8: u8 = 1;
const INT32: u8 = 5;
const UINT32: u8 = 6;
const FLOAT32: u8 = 7;

/// An object as a page holds it: `context` 0 for a picture; `era` the context's count of losses when it was made;
/// `more` and `link` a uniform location's place and its program's link.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Thing {
    kind: u8,
    context: u32,
    era: u32,
    id: u32,
    more: u32,
    link: u32,
}

#[derive(Debug, PartialEq)]
enum Value<'a> {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(&'a str),
    Thing(Thing),
    List(Vec<Value<'a>>),
    Array(u8, &'a [u8]),
    Node(i64),
}

/// What a call answers, or a listener is told.
#[derive(Debug, PartialEq)]
enum Given {
    Nothing,
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Given>),
    Thing(Thing),
    Array(u8, Vec<u8>),
    Info(u8, Vec<Given>),
    Written(Vec<u8>),
    Node(i64),
}

/// A context: its canvas, its drawing buffer's size and pixels, whether it was drawn into since they were shown.
#[derive(Default)]
struct Card {
    canvas: i32,
    era: u32,
    lost: bool,
    lost_told: bool,
    /// Lost for good: the page opened more than it may hold (WEBGL_lose_context has no member a page script can call).
    for_good: bool,
    may_restore: bool,
    /// Errors found here (a short array, a wrong value): given by getError first, once a kind.
    errors: Vec<u32>,
    size: (u32, u32),
    pixels: Vec<u8>,
    extensions: Vec<String>,
    /// The shaders by id: which of the two kinds each is.
    shaders: BTreeMap<u32, u8>,
    drawn: bool,
    shown: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Watched {
    Screen(Option<bool>),
    Pixels(u32, u32),
    Content(bool),
}

struct Watch {
    node: i32,
    listener: i64,
    what: Watched,
}

enum Load {
    File(Option<PathBuf>, u64),
    Image(Vec<u8>),
}

struct Picture {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

enum Change {
    Lost,
    Restore,
}

/// What a page script keeps of std.webgl.
#[derive(Default)]
pub(super) struct Web {
    pub(super) pages: Option<Box<Pages>>,
    cards: BTreeMap<u32, Card>,
    by_canvas: IdMap<i32, u32>,
    changes: Vec<(u32, Change)>,
    watches: Vec<Watch>,
    look: bool,
    loads: Vec<(i64, Load)>,
    pictures: BTreeMap<u32, Picture>,
    next_picture: u32,
    news: Option<Given>,
    ratio: Option<f64>,
    /// The time between two frames of the screen (ms, 0 unsaid), and when the last frame asked for is due.
    step: f64,
    frame: f64,
    pub(super) answer: Vec<u8>,
}

impl Web {
    fn pages(&mut self) -> &mut Pages {
        self.pages.get_or_insert_with(Default::default)
    }

    /// Whether a context is lost, and how many times it was restored.
    #[cfg(test)]
    pub(super) fn card_state(&self, context: u32) -> (bool, u32) {
        (self.cards[&context].lost, self.cards[&context].era)
    }
    /// As if the page's listener had kept the loss from being the last word (preventDefault).
    #[cfg(test)]
    pub(super) fn restorable(&mut self, context: u32) {
        self.cards.get_mut(&context).expect("a context").may_restore = true;
        self.changes.push((context, Change::Restore));
    }
}

// ---- A call read. ----

struct Reader<'a> {
    rest: &'a [u8],
    values: usize,
    array: Option<&'a [u8]>,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Fail> {
        if n > self.rest.len() {
            return refuse("A WebGL call ends before its arguments do.");
        }
        let (taken, rest) = self.rest.split_at(n);
        self.rest = rest;
        Ok(taken)
    }
    fn u8(&mut self) -> Result<u8, Fail> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, Fail> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("four bytes")))
    }
    fn eight(&mut self) -> Result<[u8; 8], Fail> {
        Ok(self.take(8)?.try_into().expect("eight bytes"))
    }
    fn value(&mut self, nested: bool) -> Result<Value<'a>, Fail> {
        self.values += 1;
        if self.values > MAX_VALUES {
            return bound(format!("A WebGL call takes {MAX_VALUES} values at most."));
        }
        Ok(match self.u8()? {
            0 => Value::Null,
            1 => Value::Bool(self.u8()? != 0),
            2 => Value::Int(i64::from_le_bytes(self.eight()?)),
            3 => Value::Float(f64::from_le_bytes(self.eight()?)),
            4 => {
                let n = self.u32()? as usize;
                let Ok(text) = std::str::from_utf8(self.take(n)?) else { return refuse("A WebGL call's text is not UTF-8.") };
                Value::Text(text)
            }
            5 => Value::Thing(Thing { kind: self.u8()?, context: self.u32()?, era: self.u32()?, id: self.u32()?, more: self.u32()?, link: self.u32()? }),
            6 if !nested => {
                let n = self.u32()? as usize;
                // (Each value is a byte at least: a count past what is left is refused before anything is kept for it.)
                if n > self.rest.len() {
                    return refuse("A WebGL call ends before its arguments do.");
                }
                let mut list = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    list.push(self.value(true)?);
                }
                Value::List(list)
            }
            7 if !nested => {
                let (kind, n) = (self.u8()?, self.u32()? as usize);
                let Some(array) = self.array.take() else { return refuse("A WebGL call takes one array at most.") };
                if n != array.len() || kind > 12 {
                    return refuse("A WebGL call's array is not what it says.");
                }
                Value::Array(kind, array)
            }
            8 => Value::Node(i64::from_le_bytes(self.eight()?)),
            _ => return refuse("A WebGL call holds a value of no known kind."),
        })
    }
}

/// A call's context, method and arguments.
fn read<'a>(call: &'a [u8], array: &'a [u8]) -> Result<(u32, u32, Vec<Value<'a>>), Fail> {
    let mut r = Reader { rest: call, values: 0, array: Some(array) };
    let (context, method) = (r.u32()?, r.u32()?);
    let mut values = Vec::new();
    while !r.rest.is_empty() {
        if values.len() >= 24 {
            return refuse("A WebGL call takes 24 arguments at most.");
        }
        values.push(r.value(false)?);
    }
    Ok((context, method, values))
}

fn put_thing(t: &Thing, out: &mut Vec<u8>) {
    out.push(5);
    out.push(t.kind);
    for v in [t.context, t.era, t.id, t.more, t.link] {
        out.extend(v.to_le_bytes());
    }
}

fn write(g: &Given, out: &mut Vec<u8>) {
    let bytes = |out: &mut Vec<u8>, b: &[u8]| {
        out.extend((b.len() as u32).to_le_bytes());
        out.extend(b);
    };
    let list = |out: &mut Vec<u8>, l: &[Given]| {
        out.push(6);
        out.extend((l.len() as u32).to_le_bytes());
        for g in l {
            write(g, out);
        }
    };
    match g {
        Given::Nothing => out.push(0),
        Given::Null => out.push(1),
        Given::Bool(b) => out.extend([2, *b as u8]),
        Given::Number(v) => {
            out.push(3);
            out.extend(v.to_le_bytes());
        }
        Given::Text(t) => {
            out.push(4);
            bytes(out, t.as_bytes());
        }
        Given::Thing(t) => put_thing(t, out),
        Given::List(l) => list(out, l),
        Given::Array(kind, b) => {
            out.extend([7, *kind]);
            bytes(out, b);
        }
        Given::Info(kind, l) => {
            out.extend([9, *kind]);
            list(out, l);
        }
        Given::Written(b) => {
            out.push(10);
            bytes(out, b);
        }
        Given::Node(n) => {
            out.push(8);
            out.extend(n.to_le_bytes());
        }
    }
}

// ---- Arguments converted, as Web IDL converts them. ----

fn number(v: &Value) -> Result<f64, Fail> {
    match v {
        Value::Int(i) => Ok(*i as f64),
        Value::Float(f) => Ok(*f),
        Value::Bool(b) => Ok(*b as i32 as f64),
        _ => refuse("A number was expected."),
    }
}

fn unsigned(v: f64) -> f64 {
    if v.is_finite() { v.trunc().rem_euclid(4_294_967_296.0) } else { 0.0 }
}

fn signed(v: f64) -> f64 {
    let v = unsigned(v);
    if v >= 2_147_483_648.0 { v - 4_294_967_296.0 } else { v }
}

fn long(v: f64) -> f64 {
    if v.is_finite() { v.trunc() } else { 0.0 }
}

/// A start or a length in an array: one that no array reaches stays out of reach, where `unsigned` would bring it back
/// to the array's first numbers.
fn within(v: f64) -> f64 {
    if !v.is_finite() || (0.0..4_294_967_295.0).contains(&v.trunc()) { unsigned(v) } else { 4_294_967_295.0 }
}

/// The bytes of an array of `kind` (Float32, Int32 or Uint32) holding `v`: itself, or a copy of a list's or another
/// array's numbers.
fn numbers<'v>(v: &'v Value, kind: u8) -> Result<Cow<'v, [u8]>, Fail> {
    let put = |out: &mut Vec<u8>, v: f64| match kind {
        FLOAT32 => out.extend((v as f32).to_ne_bytes()),
        INT32 => out.extend((signed(v) as i32).to_ne_bytes()),
        _ => out.extend((unsigned(v) as u32).to_ne_bytes()),
    };
    let mut out = Vec::new();
    match v {
        Value::Array(k, b) if *k == kind => return Ok(Cow::Borrowed(b)),
        Value::Array(k, b) => {
            let four = |c: &[u8]| [c[0], c[1], c[2], c[3]];
            match *k {
                UINT8 => b.iter().for_each(|&x| put(&mut out, x as f64)),
                4 => b.chunks_exact(2).for_each(|c| put(&mut out, u16::from_ne_bytes([c[0], c[1]]) as f64)),
                INT32 => b.chunks_exact(4).for_each(|c| put(&mut out, i32::from_ne_bytes(four(c)) as f64)),
                UINT32 => b.chunks_exact(4).for_each(|c| put(&mut out, u32::from_ne_bytes(four(c)) as f64)),
                FLOAT32 => b.chunks_exact(4).for_each(|c| put(&mut out, f32::from_ne_bytes(four(c)) as f64)),
                _ => return refuse("A list of numbers was expected."),
            }
        }
        Value::List(l) => {
            for x in l {
                put(&mut out, number(x)?);
            }
        }
        _ => return refuse("A list of numbers was expected."),
    }
    Ok(Cow::Owned(out))
}

/// The view of `bytes` for one call: they outlive it, and only `readPixels` and `getBufferSubData`, given a copy of
/// their own, have it written.
fn view(bytes: &[u8], kind: u8) -> Arg {
    Arg::Bytes { ptr: bytes.as_ptr().cast_mut(), len: bytes.len(), kind }
}

fn element_size(kind: u8) -> f64 {
    match kind {
        0..=2 | 9 => 1.0,
        3 | 4 | 12 => 2.0,
        5..=7 => 4.0,
        _ => 8.0,
    }
}

/// The class of an argument's letter: its kinds, and its name in a message.
fn class(letter: u8) -> (&'static [u8], &'static str) {
    match letter {
        b'B' => (&[1], "WebGLBuffer"),
        b'T' => (&[2], "WebGLTexture"),
        b'R' => (&[3], "WebGLRenderbuffer"),
        b'F' => (&[4], "WebGLFramebuffer"),
        b'P' => (&[5], "WebGLProgram"),
        b'S' => (&[VERTEX_SHADER, FRAGMENT_SHADER], "WebGLShader"),
        b'V' => (&[8], "WebGLVertexArrayObject"),
        b'M' => (&[9], "WebGLSampler"),
        b'Q' => (&[10], "WebGLQuery"),
        b'X' => (&[11], "WebGLTransformFeedback"),
        _ => (&[SYNC], "WebGLSync"),
    }
}

// ---- The methods. ----

/// What a method answers: `Number` what it gives of a lost context, then when there is none; `Made` and `Bound` an object
/// of that kind; `Array` an array of that kind.
#[derive(Clone, Copy)]
enum Gives {
    Nothing,
    Drawing,
    Number(f64, f64),
    Any,
    Bool,
    Text,
    Made(u8),
    Bound(u8),
    Active,
    Precision,
    Location,
    Array(u8),
}
use Gives::*;

/// `takes`: a letter for each argument: u an unsigned integer, i an integer, l a long one, f a float, b a Bool, s a
/// text, U and N a list of unsigned integers and of texts, a capital an object (`class`) and its `!` one that may not be
/// null, _ any value left out. `sends`: the crate's arguments in order, by their place or as `=` a number; empty: as
/// they came.
struct Method(&'static str, &'static str, &'static str, Op, Gives);

const NONE: Gives = Number(-1.0, -1.0);
const NO_INDEX: Gives = Number(4_294_967_295.0, 4_294_967_295.0);

#[rustfmt::skip]
const METHODS: &[Method] = &[
    Method("activeTexture", "u", "", Op::activeTexture, Nothing),
    Method("attachShader", "P! S!", "", Op::attachShader, Nothing),
    Method("beginQuery", "u Q!", "", Op::beginQuery, Nothing),
    Method("beginTransformFeedback", "u", "=1 0", Op::transformFeedback, Nothing),
    Method("bindAttribLocation", "P! u s", "", Op::bindAttribLocation, Nothing),
    Method("bindBuffer", "u B", "", Op::bindBuffer, Nothing),
    Method("bindBufferBase", "u u B", "", Op::bindBufferBase, Nothing),
    Method("bindBufferRange", "u u B l l", "", Op::bindBufferRange, Nothing),
    Method("bindFramebuffer", "u F", "", Op::bindFramebuffer, Nothing),
    Method("bindRenderbuffer", "u R", "", Op::bindRenderbuffer, Nothing),
    Method("bindSampler", "u M", "", Op::bindSampler, Nothing),
    Method("bindTexture", "u T", "", Op::bindTexture, Nothing),
    Method("bindTransformFeedback", "u X", "", Op::bindTransformFeedback, Nothing),
    Method("bindVertexArray", "V", "", Op::bindVertexArray, Nothing),
    Method("blendColor", "f f f f", "", Op::blendColor, Nothing),
    Method("blendEquation", "u", "0 0", Op::blendEquationSeparate, Nothing),
    Method("blendEquationSeparate", "u u", "", Op::blendEquationSeparate, Nothing),
    Method("blendFunc", "u u", "0 1 0 1", Op::blendFuncSeparate, Nothing),
    Method("blendFuncSeparate", "u u u u", "", Op::blendFuncSeparate, Nothing),
    Method("blitFramebuffer", "i i i i i i i i u u", "", Op::blitFramebuffer, Drawing),
    Method("checkFramebufferStatus", "u", "", Op::checkFramebufferStatus, Number(36_061.0, 0.0)),
    Method("clear", "u", "", Op::clear, Drawing),
    Method("clearColor", "f f f f", "", Op::clearColor, Nothing),
    Method("clearDepth", "f", "", Op::clearDepth, Nothing),
    Method("clearStencil", "i", "", Op::clearStencil, Nothing),
    Method("clientWaitSync", "Y! u l", "", Op::clientWaitSync, Number(37_149.0, 37_149.0)),
    Method("colorMask", "b b b b", "", Op::colorMask, Nothing),
    Method("compileShader", "S!", "", Op::compileShader, Nothing),
    Method("compressedTexImage2D", "u i u i i i _ _ _", "0 1 2 3 4 5", Op::compressedTexImage, Nothing),
    Method("compressedTexImage3D", "u i u i i i i _ _ _", "0 1 2 3 4 6", Op::compressedTexImage, Nothing),
    Method("compressedTexSubImage2D", "u i i i i i u _ _ _", "0 1 6 4 5 =0", Op::compressedTexImage, Nothing),
    Method("compressedTexSubImage3D", "u i i i i i i i u _ _ _", "0 1 8 5 6 =0", Op::compressedTexImage, Nothing),
    Method("copyBufferSubData", "u u l l l", "", Op::copyBufferSubData, Nothing),
    Method("copyTexImage2D", "u i u i i i i i", "", Op::copyTexImage2D, Nothing),
    Method("copyTexSubImage2D", "u i i i i i i i", "0 1 2 3 =0 4 5 6 7 =2", Op::copyTexSubImage, Nothing),
    Method("copyTexSubImage3D", "u i i i i i i i i", "0 1 2 3 4 5 6 7 8 =3", Op::copyTexSubImage, Nothing),
    Method("createBuffer", "", "=1", Op::createObject, Made(1)),
    Method("createFramebuffer", "", "=4", Op::createObject, Made(4)),
    Method("createProgram", "", "=5", Op::createObject, Made(5)),
    Method("createQuery", "", "=10", Op::createObject, Made(10)),
    Method("createRenderbuffer", "", "=3", Op::createObject, Made(3)),
    Method("createSampler", "", "=9", Op::createObject, Made(9)),
    Method("createTexture", "", "=2", Op::createObject, Made(2)),
    Method("createTransformFeedback", "", "=11", Op::createObject, Made(11)),
    Method("createVertexArray", "", "=8", Op::createObject, Made(8)),
    Method("cullFace", "u", "", Op::cullFace, Nothing),
    Method("depthFunc", "u", "", Op::depthFunc, Nothing),
    Method("depthMask", "b", "", Op::depthMask, Nothing),
    Method("depthRange", "f f", "", Op::depthRange, Nothing),
    Method("detachShader", "P! S!", "", Op::detachShader, Nothing),
    Method("disable", "u", "", Op::disable, Nothing),
    Method("disableVertexAttribArray", "u", "0 =0", Op::attribArray, Nothing),
    Method("drawArrays", "u i i", "0 1 2 =-1", Op::drawArrays, Drawing),
    Method("drawArraysInstanced", "u i i i", "", Op::drawArrays, Drawing),
    Method("drawBuffers", "U", "", Op::drawBuffers, Nothing),
    Method("drawElements", "u i u l", "0 1 2 3 =-1", Op::drawElements, Drawing),
    Method("drawElementsInstanced", "u i u l i", "", Op::drawElements, Drawing),
    Method("drawRangeElements", "u u u i u l", "0 3 4 5 =-1 1 2", Op::drawElements, Drawing),
    Method("enable", "u", "", Op::enable, Nothing),
    Method("enableVertexAttribArray", "u", "0 =1", Op::attribArray, Nothing),
    Method("endQuery", "u", "", Op::endQuery, Nothing),
    Method("endTransformFeedback", "", "=2 =0", Op::transformFeedback, Nothing),
    Method("fenceSync", "u u", "", Op::fenceSync, Made(SYNC)),
    Method("finish", "", "", Op::finish, Nothing),
    Method("flush", "", "", Op::flush, Nothing),
    Method("framebufferRenderbuffer", "u u u R", "", Op::framebufferRenderbuffer, Nothing),
    Method("framebufferTexture2D", "u u u T i", "", Op::framebufferTexture2D, Nothing),
    Method("framebufferTextureLayer", "u u T i i", "", Op::framebufferTextureLayer, Nothing),
    Method("frontFace", "u", "", Op::frontFace, Nothing),
    Method("generateMipmap", "u", "", Op::generateMipmap, Nothing),
    Method("getActiveAttrib", "P! u", "", Op::getActiveAttrib, Active),
    Method("getActiveUniform", "P! u", "", Op::getActiveUniform, Active),
    Method("getActiveUniformBlockName", "P! u", "", Op::getActiveUniformBlockName, Text),
    Method("getAttribLocation", "P! s", "", Op::getAttribLocation, NONE),
    Method("getBufferParameter", "u u", "", Op::getBufferParameter, Any),
    Method("getFragDataLocation", "P! s", "", Op::getFragDataLocation, NONE),
    Method("getInternalformatParameter", "u u u", "", Op::getInternalformatParameter, Array(INT32)),
    Method("getProgramInfoLog", "P!", "", Op::getProgramInfoLog, Text),
    Method("getQuery", "u u", "", Op::getQuery, Bound(10)),
    Method("getRenderbufferParameter", "u u", "", Op::getRenderbufferParameter, Any),
    Method("getSamplerParameter", "M! u", "", Op::getSamplerParameter, Any),
    Method("getShaderInfoLog", "S!", "", Op::getShaderInfoLog, Text),
    Method("getShaderPrecisionFormat", "u u", "", Op::getShaderPrecisionFormat, Precision),
    Method("getShaderSource", "S!", "", Op::getShaderSource, Text),
    Method("getSyncParameter", "Y! u", "", Op::getSyncParameter, Any),
    Method("getTexParameter", "u u", "", Op::getTexParameter, Any),
    Method("getTransformFeedbackVarying", "P! u", "", Op::getTransformFeedbackVarying, Active),
    Method("getUniformBlockIndex", "P! s", "", Op::getUniformBlockIndex, NO_INDEX),
    Method("getUniformIndices", "P! N", "", Op::getUniformIndices, Any),
    Method("getUniformLocation", "P! s", "", Op::getUniformLocation, Location),
    Method("getVertexAttribOffset", "u u", "", Op::getVertexAttribOffset, Number(0.0, 0.0)),
    Method("hint", "u u", "", Op::hint, Nothing),
    Method("invalidateFramebuffer", "u U", "0 =0 =0 =0 =0 =0 1", Op::invalidateFramebuffer, Nothing),
    Method("invalidateSubFramebuffer", "u U i i i i", "0 =1 2 3 4 5 1", Op::invalidateFramebuffer, Nothing),
    Method("isEnabled", "u", "", Op::isEnabled, Bool),
    Method("lineWidth", "f", "", Op::lineWidth, Nothing),
    Method("linkProgram", "P!", "", Op::linkProgram, Nothing),
    Method("pauseTransformFeedback", "", "=3 =0", Op::transformFeedback, Nothing),
    Method("pixelStorei", "u i", "", Op::pixelStorei, Nothing),
    Method("polygonOffset", "f f", "", Op::polygonOffset, Nothing),
    Method("readBuffer", "u", "", Op::readBuffer, Nothing),
    Method("renderbufferStorage", "u u i i", "0 =-1 1 2 3", Op::renderbufferStorage, Nothing),
    Method("renderbufferStorageMultisample", "u i u i i", "", Op::renderbufferStorage, Nothing),
    Method("resumeTransformFeedback", "", "=4 =0", Op::transformFeedback, Nothing),
    Method("sampleCoverage", "f b", "", Op::sampleCoverage, Nothing),
    Method("samplerParameterf", "M! u f", "", Op::samplerParameter, Nothing),
    Method("samplerParameteri", "M! u i", "", Op::samplerParameter, Nothing),
    Method("scissor", "i i i i", "", Op::scissor, Nothing),
    Method("shaderSource", "S! s", "", Op::shaderSource, Nothing),
    Method("stencilFunc", "u i u", "=1032 0 1 2", Op::stencilFuncSeparate, Nothing),
    Method("stencilFuncSeparate", "u u i u", "", Op::stencilFuncSeparate, Nothing),
    Method("stencilMask", "u", "=1032 0", Op::stencilMaskSeparate, Nothing),
    Method("stencilMaskSeparate", "u u", "", Op::stencilMaskSeparate, Nothing),
    Method("stencilOp", "u u u", "=1032 0 1 2", Op::stencilOpSeparate, Nothing),
    Method("stencilOpSeparate", "u u u u", "", Op::stencilOpSeparate, Nothing),
    Method("texParameterf", "u u f", "", Op::texParameter, Nothing),
    Method("texParameteri", "u u i", "", Op::texParameter, Nothing),
    Method("texStorage2D", "u i u i i", "0 1 2 3 4 =1", Op::texStorage, Nothing),
    Method("texStorage3D", "u i u i i i", "", Op::texStorage, Nothing),
    Method("transformFeedbackVaryings", "P! N u", "0 2 1", Op::transformFeedbackVaryings, Nothing),
    Method("uniformBlockBinding", "P! u u", "", Op::uniformBlockBinding, Nothing),
    Method("useProgram", "P", "", Op::useProgram, Nothing),
    Method("validateProgram", "P!", "", Op::validateProgram, Nothing),
    Method("vertexAttrib1f", "u f", "0 =0 1 =0 =0 =1", Op::vertexAttrib, Nothing),
    Method("vertexAttrib2f", "u f f", "0 =0 1 2 =0 =1", Op::vertexAttrib, Nothing),
    Method("vertexAttrib3f", "u f f f", "0 =0 1 2 3 =1", Op::vertexAttrib, Nothing),
    Method("vertexAttrib4f", "u f f f f", "0 =0 1 2 3 4", Op::vertexAttrib, Nothing),
    Method("vertexAttribDivisor", "u u", "", Op::vertexAttribDivisor, Nothing),
    Method("vertexAttribI4i", "u i i i i", "0 =1 1 2 3 4", Op::vertexAttrib, Nothing),
    Method("vertexAttribI4ui", "u u u u u", "0 =2 1 2 3 4", Op::vertexAttrib, Nothing),
    Method("vertexAttribIPointer", "u i u i l", "0 1 2 =0 3 4 =1", Op::vertexAttribPointer, Nothing),
    Method("vertexAttribPointer", "u i u b i l", "0 1 2 3 4 5 =0", Op::vertexAttribPointer, Nothing),
    Method("viewport", "i i i i", "", Op::viewport, Nothing),
    Method("waitSync", "Y! u l", "", Op::waitSync, Nothing),
];

/// uniform1f and the others: the setter's type, its numbers' kind, how many it takes (0: an array of any), whether it is a
/// matrix (its transpose is given before its numbers).
#[rustfmt::skip]
const UNIFORMS: &[(&str, u32, u8, usize, bool)] = &[
    ("uniform1f", 0x1406, FLOAT32, 1, false), ("uniform2f", 0x8B50, FLOAT32, 2, false),
    ("uniform3f", 0x8B51, FLOAT32, 3, false), ("uniform4f", 0x8B52, FLOAT32, 4, false),
    ("uniform1i", 0x1404, INT32, 1, false), ("uniform2i", 0x8B53, INT32, 2, false),
    ("uniform3i", 0x8B54, INT32, 3, false), ("uniform4i", 0x8B55, INT32, 4, false),
    ("uniform1ui", 0x1405, UINT32, 1, false), ("uniform2ui", 0x8DC6, UINT32, 2, false),
    ("uniform3ui", 0x8DC7, UINT32, 3, false), ("uniform4ui", 0x8DC8, UINT32, 4, false),
    ("uniform1fv", 0x1406, FLOAT32, 0, false), ("uniform2fv", 0x8B50, FLOAT32, 0, false),
    ("uniform3fv", 0x8B51, FLOAT32, 0, false), ("uniform4fv", 0x8B52, FLOAT32, 0, false),
    ("uniform1iv", 0x1404, INT32, 0, false), ("uniform2iv", 0x8B53, INT32, 0, false),
    ("uniform3iv", 0x8B54, INT32, 0, false), ("uniform4iv", 0x8B55, INT32, 0, false),
    ("uniform1uiv", 0x1405, UINT32, 0, false), ("uniform2uiv", 0x8DC6, UINT32, 0, false),
    ("uniform3uiv", 0x8DC7, UINT32, 0, false), ("uniform4uiv", 0x8DC8, UINT32, 0, false),
    ("uniformMatrix2fv", 0x8B5A, FLOAT32, 0, true), ("uniformMatrix3fv", 0x8B5B, FLOAT32, 0, true),
    ("uniformMatrix4fv", 0x8B5C, FLOAT32, 0, true), ("uniformMatrix2x3fv", 0x8B65, FLOAT32, 0, true),
    ("uniformMatrix2x4fv", 0x8B66, FLOAT32, 0, true), ("uniformMatrix3x2fv", 0x8B67, FLOAT32, 0, true),
    ("uniformMatrix3x4fv", 0x8B68, FLOAT32, 0, true), ("uniformMatrix4x2fv", 0x8B69, FLOAT32, 0, true),
    ("uniformMatrix4x3fv", 0x8B6A, FLOAT32, 0, true),
];

/// The methods a table row is not enough for (`FrogletWorld::own_method`).
const OWN: &[&str] = &[
    "webgl2", "copyPicture", "drawingBufferWidth", "drawingBufferHeight", "isContextLost", "getExtension", "getSupportedExtensions",
    "getContextAttributes", "canvas", "getError", "createShader", "deleteBuffer", "deleteFramebuffer",
    "deleteProgram", "deleteQuery", "deleteRenderbuffer", "deleteSampler", "deleteShader", "deleteSync", "deleteTexture",
    "deleteTransformFeedback", "deleteVertexArray", "isBuffer", "isFramebuffer", "isProgram", "isQuery", "isRenderbuffer",
    "isSampler", "isShader", "isSync", "isTexture", "isTransformFeedback", "isVertexArray", "getParameter", "getIndexedParameter",
    "getProgramParameter", "getShaderParameter", "getQueryParameter", "getAttachedShaders", "getFramebufferAttachmentParameter",
    "getUniform", "getVertexAttrib", "getActiveUniforms", "getActiveUniformBlockParameter", "bufferData", "bufferSubData",
    "getBufferSubData", "readPixels", "texImage2D", "texSubImage2D", "texImage3D", "texSubImage3D", "clearBufferfv",
    "clearBufferiv", "clearBufferuiv", "clearBufferfi", "vertexAttrib1fv", "vertexAttrib2fv", "vertexAttrib3fv", "vertexAttrib4fv",
    "vertexAttribI4iv", "vertexAttribI4uiv",
];

/// A method's number: its place in the three tables one after the other.
fn method_number(name: &str) -> i64 {
    let own = METHODS.len() + UNIFORMS.len();
    let found = METHODS.iter().position(|m| m.0 == name);
    let found = found.or_else(|| UNIFORMS.iter().position(|u| u.0 == name).map(|i| METHODS.len() + i));
    found.or_else(|| OWN.iter().position(|o| *o == name).map(|i| own + i)).map_or(-1, |i| i as i64)
}

fn arity<T>(name: &str, values: &[T], least: usize) -> Result<(), Fail> {
    if values.len() < least {
        return refuse(format!("{name}: {least} arguments are needed, {} were given.", values.len()));
    }
    Ok(())
}

// ---- The crate's answers. ----

fn plain(r: Ret) -> Given {
    match r {
        Ret::Undefined | Ret::Null => Given::Null,
        Ret::Bool(b) => Given::Bool(b),
        Ret::Num(v) => Given::Number(v),
        Ret::Str(s) => Given::Text(s),
        Ret::Nums(v) => Given::List(v.into_iter().map(Given::Number).collect()),
        Ret::List(l) => Given::List(l.into_iter().map(plain).collect()),
    }
}

/// A single value: the first of several numbers.
fn single(r: Ret) -> Given {
    match r {
        Ret::Nums(v) => v.first().map_or(Given::Null, |&v| Given::Number(v)),
        other => plain(other),
    }
}

fn first(r: &Ret) -> Option<f64> {
    match r {
        Ret::Num(v) => Some(*v),
        Ret::Bool(b) => Some(*b as i32 as f64),
        Ret::Nums(v) => v.first().copied(),
        _ => None,
    }
}

fn array_of(kind: u8, v: &[f64]) -> Given {
    let list = Value::List(v.iter().map(|&x| Value::Float(x)).collect());
    numbers(&list, kind).map_or(Given::Null, |b| Given::Array(kind, b.into_owned()))
}

fn array_answer(kind: u8, r: &Ret) -> Given {
    if let Ret::Nums(v) = r { array_of(kind, v) } else { Given::Null }
}

fn list_of(r: Ret) -> Option<Vec<Ret>> {
    match r {
        Ret::List(l) => Some(l),
        Ret::Nums(v) => Some(v.into_iter().map(Ret::Num).collect()),
        _ => None,
    }
}

/// getParameter's objects, by name: their kind.
fn bound_kind(name: u32) -> Option<u8> {
    Some(match name {
        0x8894 | 0x8895 | 0x8C8F | 0x8A28 | 0x8F36 | 0x8F37 | 0x88ED | 0x88EF => 1,
        0x8069 | 0x8514 | 0x806A | 0x8C1D => 2,
        0x8CA7 => 3,
        0x8CA6 | 0x8CAA => 4,
        0x8B8D => 5,
        0x85B5 => 8,
        0x8919 => 9,
        0x8E25 => 11,
        _ => return None,
    })
}

/// getUniform's answer by the uniform's type.
fn uniform_answer(r: Ret) -> Given {
    let Some(l) = list_of(r) else { return Given::Null };
    let (Some(kind), Some(Ret::Nums(v))) = (l.first().and_then(first), l.get(1)) else { return Given::Null };
    let one = v.first().copied().unwrap_or(0.0);
    match kind as u32 {
        0x1406 | 0x1404 | 0x1405 => Given::Number(one),
        0x8B50..=0x8B52 | 0x8B5A..=0x8B5C | 0x8B65..=0x8B6A => array_of(FLOAT32, v),
        0x8B53..=0x8B55 => array_of(INT32, v),
        0x8DC6..=0x8DC8 => array_of(UINT32, v),
        0x8B56 => Given::Bool(one != 0.0),
        0x8B57..=0x8B59 => Given::List(v.iter().map(|&x| Given::Bool(x != 0.0)).collect()),
        _ => Given::Number(one),
    }
}

/// A file of the page's site by its address as the page writes it (relative to the page's folder, or from the site's
/// root): None for another place, a scheme, or a link that leaves the site.
pub(crate) fn page_file(root: &str, directory: &str, address: &str) -> Option<PathBuf> {
    let address = address.trim();
    if address.is_empty() || address.len() > 4096 || address.contains(':') || address.contains('\\') || address.starts_with("//") {
        return None;
    }
    let found = lilyframe_compiler::site::resolve(root, directory, address)?;
    let path = PathBuf::from(&*lilyframe_compiler::site::os_path(&found));
    path.is_file().then_some(path)
}

/// A file's bytes, None past `most` (nothing of it kept) or when it cannot be read.
fn file_bytes(path: &std::path::Path, most: u64) -> Option<Vec<u8>> {
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > most {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(most + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= most).then_some(bytes)
}

/// Two boxes' edges [left, top, right, bottom] brought together: None when they do not meet (edges that touch do).
fn meet(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (r[0] <= r[2] && r[1] <= r[3]).then_some(r)
}

impl FrogletWorld {
    fn web(&mut self) -> &mut Web {
        &mut self.dom().web
    }

    /// A call of the logic (`OPERATIONS`): its texts are bytes.
    pub(super) fn web_call(&mut self, c: &DomCall) -> Result<Answer, Fail> {
        fn given<'a>(_: &'a DomCall, at: *const u8, n: usize, most: usize) -> Result<&'a [u8], Fail> {
            if n > most {
                return bound(format!("A WebGL call's data is {most} bytes at most."));
            }
            // SAFETY: `n` bytes the library gave at `at`, alive and unchanged for the call.
            Ok(if at.is_null() || n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(at, n) } })
        }
        let call = given(c, c.text, c.text_length, MAX_CALL)?;
        let array = given(c, c.text2, c.text2_length, PAGE_MEMORY as usize)?;
        self.spend(1 + (call.len() as u64 + array.len() as u64) / 256)?;
        let text = || std::str::from_utf8(call).map_err(|_| (1, "A page call's text is not UTF-8.".to_string()));
        let answer = match c.op {
            CALL => {
                let (context, method, values) = read(call, array)?;
                self.web_method(context, method as usize, &values)?
            }
            METHOD => return Ok(Answer::Int(method_number(text()?))),
            FRAME => return self.web_frame(c.other),
            WATCH => {
                let node = self.element_handle(c.node)?;
                if self.web().watches.len() >= MAX_WATCHES {
                    return bound(format!("A page watches {MAX_WATCHES} elements at most."));
                }
                let what = match c.number {
                    0 => Watched::Screen(None),
                    1 => Watched::Pixels(0, 0),
                    2 => Watched::Content(false),
                    _ => return refuse("There is nothing of that kind to watch."),
                };
                self.dom().name(c.other);
                self.web().watches.push(Watch { node, listener: c.other, what });
                self.web().look = true;
                Given::Nothing
            }
            LOAD | IMAGE => {
                if self.web().loads.len() >= MAX_LOADS {
                    return bound(format!("A page waits for {MAX_LOADS} files at most."));
                }
                let load = if c.op == IMAGE {
                    if array.len() as i64 > MAX_FILE {
                        return bound(format!("An image is {MAX_FILE} bytes at most."));
                    }
                    Load::Image(array.to_vec())
                } else {
                    Load::File(self.web_file(text()?), c.number.clamp(0, MAX_FILE) as u64)
                };
                self.dom().name(c.other);
                self.web().loads.push((c.other, load));
                Given::Nothing
            }
            NEWS => self.web().news.take().unwrap_or(Given::Null),
            _ => Given::Number(self.now()),
        };
        // (The last answer's bytes used again: the library read them before this call.)
        let mut out = std::mem::take(&mut self.web().answer);
        if out.capacity() > 1 << 16 {
            out = Vec::new();
        }
        out.clear();
        write(&answer, &mut out);
        Ok(Answer::Bytes(out))
    }

    fn web_file(&self, address: &str) -> Option<PathBuf> {
        crate::scripts::host_op("site.file", address).filter(|p| !p.is_empty()).map(PathBuf::from)
    }

    // ---- Methods. ----

    fn gpu(&mut self, context: u32, op: Op, args: &mut Vec<Arg>) -> Ret {
        let mut all = vec![Arg::Num(context as f64), Arg::Num(op as u32 as f64)];
        all.append(args);
        self.web().pages().call(&all)
    }

    fn numbers_to_gpu(&mut self, context: u32, op: Op, args: &[f64]) -> Ret {
        self.gpu(context, op, &mut args.iter().map(|&v| Arg::Num(v)).collect())
    }

    fn card(&mut self, context: u32) -> Result<&mut Card, Fail> {
        self.web().cards.get_mut(&context).map_or_else(|| refuse("This WebGL context is not one of the page's."), Ok)
    }

    /// An object's id for the crate: 0 for null; an object of another context, or of before this one was lost, none of its.
    fn thing_id(&mut self, context: u32, v: &Value, letter: u8, needed: bool) -> Result<u32, Fail> {
        let (kinds, name) = class(letter);
        match v {
            Value::Null if !needed => Ok(0),
            Value::Thing(t) if kinds.contains(&t.kind) => {
                let era = self.card(context)?.era;
                Ok(if t.context == context && t.era == era { t.id } else { FOREIGN })
            }
            _ => refuse(format!("A {name} was expected.")),
        }
    }

    fn web_method(&mut self, context: u32, method: usize, values: &[Value]) -> Result<Given, Fail> {
        if let Some(m) = METHODS.get(method) {
            return self.table_method(context, m, values);
        }
        let method = method - METHODS.len();
        if let Some(&(name, kind, numbers, count, matrix)) = UNIFORMS.get(method) {
            return self.uniform(context, name, kind, numbers, count, matrix, values);
        }
        match OWN.get(method - UNIFORMS.len()) {
            Some(name) => self.own_method(context, name, values),
            None => refuse("WebGL has no such method."),
        }
    }

    fn table_method(&mut self, context: u32, m: &Method, values: &[Value]) -> Result<Given, Fail> {
        let &Method(name, takes, sends, op, gives) = m;
        let lost = self.card(context)?.lost;
        let least = takes.split_ascii_whitespace().filter(|t| *t != "_").count();
        arity(name, values, least)?;
        // Each argument as the crate takes it: one value, or a list's.
        let mut converted: Vec<Vec<Arg>> = Vec::with_capacity(least);
        for (token, v) in takes.split_ascii_whitespace().zip(values) {
            let letter = token.as_bytes()[0];
            let one = match letter {
                b'u' => Arg::Num(unsigned(number(v)?)),
                b'i' => Arg::Num(signed(number(v)?)),
                b'l' => Arg::Num(long(number(v)?)),
                b'f' => Arg::Num(number(v)?),
                b'b' => Arg::Num((number(v)? != 0.0) as i32 as f64),
                b's' => match v {
                    Value::Text(t) => Arg::Str((*t).to_string()),
                    _ => return refuse(format!("{name}: a String was expected.")),
                },
                b'_' => continue,
                b'U' | b'N' => {
                    let mut list = Vec::new();
                    match v {
                        Value::List(l) => {
                            for x in l {
                                list.push(match x {
                                    Value::Text(t) if letter == b'N' => Arg::Str((*t).to_string()),
                                    _ if letter == b'N' => return refuse(format!("{name}: a list of Strings was expected.")),
                                    _ => Arg::Num(unsigned(number(x)?)),
                                });
                            }
                        }
                        Value::Array(..) if letter == b'U' => {
                            let words = numbers(v, UINT32)?;
                            list.extend(words.chunks_exact(4).map(|c| Arg::Num(u32::from_ne_bytes([c[0], c[1], c[2], c[3]]) as f64)));
                        }
                        _ => return refuse(format!("{name}: a list was expected.")),
                    }
                    converted.push(list);
                    continue;
                }
                _ => Arg::Num(self.thing_id(context, v, letter, token.ends_with('!'))? as f64),
            };
            converted.push(vec![one]);
        }
        if lost {
            return Ok(match gives {
                Nothing | Drawing => Given::Nothing,
                Number(of_lost, _) => Given::Number(of_lost),
                Bool => Given::Bool(false),
                _ => Given::Null,
            });
        }
        let mut args = Vec::new();
        if sends.is_empty() {
            converted.into_iter().for_each(|l| args.extend(l));
        } else {
            for token in sends.split_ascii_whitespace() {
                match token.strip_prefix('=') {
                    Some(n) => args.push(Arg::Num(n.parse().expect("a number in the table"))),
                    None => {
                        let at: usize = token.parse().expect("a place in the table");
                        for a in &converted[at] {
                            args.push(match a {
                                Arg::Num(v) => Arg::Num(*v),
                                Arg::Str(s) => Arg::Str(s.clone()),
                                _ => Arg::None,
                            });
                        }
                    }
                }
            }
        }
        let r = self.gpu(context, op, &mut args);
        let card = self.card(context)?;
        let thing = |kind: u8, id: f64| Thing { kind, context, era: card.era, id: id as u32, ..Thing::default() };
        Ok(match gives {
            Nothing => Given::Nothing,
            Drawing => {
                card.drawn = true;
                Given::Nothing
            }
            Number(_, none) => Given::Number(first(&r).unwrap_or(none)),
            Any => match r {
                Ret::Nums(v) if op != Op::getUniformIndices => v.first().map_or(Given::Null, |&v| Given::Number(v)),
                other => plain(other),
            },
            Bool => Given::Bool(first(&r).is_some_and(|v| v != 0.0)),
            Text => if let Ret::Str(s) = r { Given::Text(s) } else { Given::Null },
            Made(kind) | Bound(kind) => first(&r).filter(|&id| id != 0.0).map_or(Given::Null, |id| Given::Thing(thing(kind, id))),
            Active | Precision => match list_of(r) {
                Some(l) if l.len() >= 3 => Given::Info(if matches!(gives, Active) { 1 } else { 2 }, l.into_iter().take(3).map(plain).collect()),
                _ => Given::Null,
            },
            Location => match r {
                Ret::Nums(v) if v.len() >= 2 => {
                    let program = values.first().map(|p| if let Value::Thing(p) = p { p.id } else { 0 }).unwrap_or(0);
                    Given::Thing(Thing { more: v[0] as u32, link: v[1] as u32, ..thing(LOCATION, program as f64) })
                }
                _ => Given::Null,
            },
            Array(kind) => array_answer(kind, &r),
        })
    }

    /// A uniform location of this context: its program (FOREIGN for another context's), its place, its program's link.
    fn location(&mut self, context: u32, v: &Value) -> Result<Option<[f64; 3]>, Fail> {
        match v {
            Value::Null => Ok(None),
            Value::Thing(t) if t.kind == LOCATION => {
                let era = self.card(context)?.era;
                let program = if t.context == context && t.era == era { t.id } else { FOREIGN };
                Ok(Some([program as f64, t.more as f64, t.link as f64]))
            }
            _ => refuse("A WebGLUniformLocation was expected."),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn uniform(&mut self, context: u32, name: &str, kind: u32, of: u8, count: usize, matrix: bool, values: &[Value]) -> Result<Given, Fail> {
        arity(name, values, if matrix { 3 } else { 1 + count.max(1) })?;
        let place = self.location(context, &values[0])?;
        let transpose = matrix && number(&values[1])? != 0.0;
        let at = 1 + matrix as usize;
        let mut wanted = Vec::with_capacity(count);
        for v in values.iter().skip(1).take(count) {
            wanted.push(Value::Float(number(v)?));
        }
        let scalars = Value::List(wanted);
        let data = numbers(if count > 0 { &scalars } else { &values[at] }, of)?;
        let part = |i: usize| values.get(at + i).filter(|_| count == 0).map_or(Ok(0.0), |v| number(v).map(within));
        let (from, length) = (part(1)?, part(2)?);
        let lost = self.card(context)?.lost;
        let Some([program, place, link]) = place.filter(|_| !lost) else { return Ok(Given::Nothing) };
        let mut args: Vec<Arg> = [program, place, link, kind as f64, transpose as i32 as f64].map(Arg::Num).into();
        args.extend([view(&data, of), Arg::Num(from), Arg::Num(length)]);
        self.gpu(context, Op::uniform, &mut args);
        Ok(Given::Nothing)
    }

    fn found_here(&mut self, context: u32, error: u32) -> Result<Given, Fail> {
        let errors = &mut self.card(context)?.errors;
        if !errors.contains(&error) {
            errors.push(error);
        }
        Ok(Given::Nothing)
    }

    fn own_method(&mut self, context: u32, name: &str, values: &[Value]) -> Result<Given, Fail> {
        match name {
            "webgl2" => return self.web_context(values),
            "copyPicture" => return self.copy_picture(values),
            _ => {}
        }
        let card = self.card(context)?;
        let (lost, era) = (card.lost, card.era);
        let whole = |i: usize| values.get(i).map_or(Ok(0.0), |v| number(v).map(unsigned));
        let within = |i: usize| values.get(i).map_or(Ok(0.0), |v| number(v).map(within));
        let thing = |kind: u8, id: f64| if id == 0.0 { Given::Null } else { Given::Thing(Thing { kind, context, era, id: id as u32, ..Thing::default() }) };
        if let Some(letter) = name.strip_prefix("delete").or_else(|| name.strip_prefix("is")).and_then(|class| match class {
            "Buffer" => Some(b'B'),
            "Texture" => Some(b'T'),
            "Renderbuffer" => Some(b'R'),
            "Framebuffer" => Some(b'F'),
            "Program" => Some(b'P'),
            "Shader" => Some(b'S'),
            "VertexArray" => Some(b'V'),
            "Sampler" => Some(b'M'),
            "Query" => Some(b'Q'),
            "TransformFeedback" => Some(b'X'),
            "Sync" => Some(b'Y'),
            _ => None,
        }) {
            arity(name, values, 1)?;
            let id = self.thing_id(context, &values[0], letter, false)?;
            let deletes = name.starts_with("delete");
            let (Value::Thing(t), false) = (&values[0], lost) else { return Ok(if deletes { Given::Nothing } else { Given::Bool(false) }) };
            let r = self.numbers_to_gpu(context, if deletes { Op::deleteObject } else { Op::isObject }, &[t.kind as f64, id as f64]);
            return Ok(if deletes { Given::Nothing } else { Given::Bool(id != FOREIGN && r == Ret::Bool(true)) });
        }
        if let Some(count) = name.strip_prefix("vertexAttrib") {
            let (kind, base, count) = match count {
                "I4iv" => (INT32, 1.0, 4),
                "I4uiv" => (UINT32, 2.0, 4),
                n => (FLOAT32, 0.0, n.as_bytes()[0] as usize - b'0' as usize),
            };
            arity(name, values, 2)?;
            let data = numbers(&values[1], kind)?;
            if lost {
                return Ok(Given::Nothing);
            }
            if data.len() < 4 * count {
                return self.found_here(context, INVALID_VALUE);
            }
            let mut args = vec![whole(0)?, base, 0.0, 0.0, 0.0, 1.0];
            for (i, c) in data.chunks_exact(4).take(count).enumerate() {
                let c = [c[0], c[1], c[2], c[3]];
                args[2 + i] = match kind {
                    FLOAT32 => f32::from_ne_bytes(c) as f64,
                    INT32 => i32::from_ne_bytes(c) as f64,
                    _ => u32::from_ne_bytes(c) as f64,
                };
            }
            self.numbers_to_gpu(context, Op::vertexAttrib, &args);
            return Ok(Given::Nothing);
        }
        if name.starts_with("clearBuffer") {
            let (kind, of) = match name {
                "clearBufferfv" => (0.0, FLOAT32),
                "clearBufferiv" => (1.0, INT32),
                "clearBufferuiv" => (2.0, UINT32),
                _ => (3.0, 0),
            };
            arity(name, values, if of == 0 { 4 } else { 3 })?;
            let mut args = vec![Arg::Num(kind), Arg::Num(whole(0)?), Arg::Num(signed(number(&values[1])?))];
            let data;
            if of == 0 {
                args.extend([Arg::None, Arg::Num(0.0), Arg::Num(number(&values[2])?), Arg::Num(signed(number(&values[3])?))]);
            } else {
                data = numbers(&values[2], of)?;
                args.extend([view(&data, of), Arg::Num(within(3)?), Arg::Num(0.0), Arg::Num(0.0)]);
            }
            if !lost {
                self.gpu(context, Op::clearBuffer, &mut args);
                self.card(context)?.drawn = true;
            }
            return Ok(Given::Nothing);
        }
        Ok(match name {
            "drawingBufferWidth" => Given::Number(if lost { 0.0 } else { self.card(context)?.size.0 as f64 }),
            "drawingBufferHeight" => Given::Number(if lost { 0.0 } else { self.card(context)?.size.1 as f64 }),
            "isContextLost" => Given::Bool(lost),
            "getSupportedExtensions" if lost => Given::Null,
            "getSupportedExtensions" => plain(self.numbers_to_gpu(context, Op::extensions, &[])),
            "getContextAttributes" if lost => Given::Null,
            // (Nothing of it can be read on the web either: an object of no class a page knows.)
            "getContextAttributes" => Given::Thing(Thing { kind: ATTRIBUTES, context, ..Thing::default() }),
            "getExtension" => {
                arity(name, values, 1)?;
                let Value::Text(asked) = values[0] else { return refuse("getExtension: a String was expected.") };
                if lost {
                    return Ok(Given::Null);
                }
                let Ret::Str(given) = self.gpu(context, Op::enableExtension, &mut vec![Arg::Str(asked.to_string())]) else { return Ok(Given::Null) };
                let had = &mut self.card(context)?.extensions;
                let at = had.iter().position(|e| *e == given).unwrap_or_else(|| {
                    had.push(given);
                    had.len() - 1
                });
                Given::Thing(Thing { kind: EXTENSION, context, era: 0, id: at as u32 + 1, ..Thing::default() })
            }
            "canvas" => Given::Node(handle(self.card(context)?.canvas)),
            "getError" => {
                let card = self.card(context)?;
                if lost {
                    let told = std::mem::replace(&mut card.lost_told, true);
                    return Ok(Given::Number(if told { 0.0 } else { CONTEXT_LOST as f64 }));
                }
                if !card.errors.is_empty() {
                    return Ok(Given::Number(card.errors.remove(0) as f64));
                }
                Given::Number(first(&self.numbers_to_gpu(context, Op::getError, &[])).unwrap_or(0.0))
            }
            "createShader" => {
                arity(name, values, 1)?;
                let kind = match whole(0)? as u32 {
                    0x8B31 => VERTEX_SHADER,
                    0x8B30 => FRAGMENT_SHADER,
                    _ => 0,
                };
                if lost {
                    return Ok(Given::Null);
                }
                let id = first(&self.numbers_to_gpu(context, Op::createObject, &[kind as f64])).unwrap_or(0.0);
                if id != 0.0 {
                    self.card(context)?.shaders.insert(id as u32, kind);
                }
                thing(kind, id)
            }
            "getParameter" | "getIndexedParameter" => {
                let indexed = name == "getIndexedParameter";
                arity(name, values, 1 + indexed as usize)?;
                if lost {
                    return Ok(Given::Null);
                }
                let pname = whole(0)? as u32;
                if indexed {
                    let r = self.numbers_to_gpu(context, Op::getIndexedParameter, &[pname as f64, whole(1)?]);
                    return Ok(if matches!(pname, 0x8C8F | 0x8A28) { thing(1, first(&r).unwrap_or(0.0)) } else { single(r) });
                }
                let r = self.numbers_to_gpu(context, Op::getParameter, &[pname as f64]);
                if let Some(kind) = bound_kind(pname) {
                    return Ok(thing(kind, first(&r).unwrap_or(0.0)));
                }
                match (pname, &r) {
                    (_, Ret::Null | Ret::Undefined) => Given::Null,
                    (0x0BA2 | 0x0C10 | 0x0D3A, _) => array_answer(INT32, &r),
                    (0x846E | 0x846D | 0x0B70 | 0x0C22 | 0x8005, _) => array_answer(FLOAT32, &r),
                    (0x86A3, _) => array_answer(UINT32, &r),
                    (0x0C23, Ret::Nums(v)) => Given::List(v.iter().map(|&x| Given::Bool(x != 0.0)).collect()),
                    (0x0BE2 | 0x0B44 | 0x0B71 | 0x0B72 | 0x0BD0 | 0x8037 | 0x809E | 0x80A0 | 0x80AB | 0x0C11 | 0x0B90 | 0x9240 | 0x9241
                        | 0x8C89 | 0x8E24 | 0x8E23, _) => Given::Bool(first(&r).is_some_and(|v| v != 0.0)),
                    _ => single(r),
                }
            }
            "getProgramParameter" | "getShaderParameter" => {
                arity(name, values, 2)?;
                let program = name == "getProgramParameter";
                let id = self.thing_id(context, &values[0], if program { b'P' } else { b'S' }, true)?;
                let pname = whole(1)?;
                if lost {
                    let aside = pname == COMPLETION_STATUS as f64 && self.card(context)?.extensions.iter().any(|e| e == "KHR_parallel_shader_compile");
                    return Ok(if aside { Given::Bool(true) } else { Given::Null });
                }
                single(self.numbers_to_gpu(context, if program { Op::getProgramParameter } else { Op::getShaderParameter }, &[id as f64, pname]))
            }
            "getQueryParameter" => {
                arity(name, values, 2)?;
                let id = self.thing_id(context, &values[0], b'Q', true)?;
                if lost {
                    return Ok(Given::Null);
                }
                let pname = whole(1)?;
                let r = self.numbers_to_gpu(context, Op::getQueryParameter, &[id as f64, pname]);
                if pname == 0x8867 as f64 { first(&r).map_or(Given::Null, |v| Given::Bool(v != 0.0)) } else { single(r) }
            }
            "getAttachedShaders" => {
                arity(name, values, 1)?;
                let id = self.thing_id(context, &values[0], b'P', true)?;
                if lost {
                    return Ok(Given::Null);
                }
                let Ret::Nums(ids) = self.numbers_to_gpu(context, Op::getAttachedShaders, &[id as f64]) else { return Ok(Given::Null) };
                let shaders = &self.card(context)?.shaders;
                Given::List(ids.iter().filter_map(|&id| shaders.get(&(id as u32)).map(|&kind| thing(kind, id))).collect())
            }
            "getFramebufferAttachmentParameter" => {
                arity(name, values, 3)?;
                if lost {
                    return Ok(Given::Null);
                }
                match self.numbers_to_gpu(context, Op::getFramebufferAttachmentParameter, &[whole(0)?, whole(1)?, whole(2)?]) {
                    // (The object attached: its kind, a texture's or a renderbuffer's, then its id.)
                    Ret::List(l) if l.len() == 2 => thing(first(&l[0]).unwrap_or(0.0) as u8, first(&l[1]).unwrap_or(0.0)),
                    r => single(r),
                }
            }
            "getUniform" => {
                arity(name, values, 2)?;
                let id = self.thing_id(context, &values[0], b'P', true)?;
                let Some([program, place, link]) = self.location(context, &values[1])? else { return refuse("getUniform: a WebGLUniformLocation was expected.") };
                if lost {
                    return Ok(Given::Null);
                }
                let id = if program == id as f64 { id } else { FOREIGN };
                uniform_answer(self.numbers_to_gpu(context, Op::getUniform, &[id as f64, place, link]))
            }
            "getVertexAttrib" => {
                arity(name, values, 2)?;
                if lost {
                    return Ok(Given::Null);
                }
                let pname = whole(1)? as u32;
                let r = self.numbers_to_gpu(context, Op::getVertexAttrib, &[whole(0)?, pname as f64]);
                match pname {
                    0x889F => thing(1, first(&r).unwrap_or(0.0)),
                    0x8626 => match list_of(r) {
                        Some(l) if l.len() >= 2 => {
                            let kind = match first(&l[0]) {
                                Some(1.0) => INT32,
                                Some(2.0) => UINT32,
                                _ => FLOAT32,
                            };
                            array_answer(kind, &l[1])
                        }
                        _ => Given::Null,
                    },
                    _ => single(r),
                }
            }
            "getActiveUniforms" => {
                arity(name, values, 3)?;
                let id = self.thing_id(context, &values[0], b'P', true)?;
                let words = numbers(&values[1], UINT32)?;
                if lost {
                    return Ok(Given::Null);
                }
                let pname = whole(2)?;
                let mut args = vec![id as f64, pname];
                args.extend(words.chunks_exact(4).map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]]) as f64));
                match self.numbers_to_gpu(context, Op::getActiveUniforms, &args) {
                    Ret::Nums(v) if pname == 0x8A3E as f64 => Given::List(v.iter().map(|&x| Given::Bool(x != 0.0)).collect()),
                    r => plain(r),
                }
            }
            "getActiveUniformBlockParameter" => {
                arity(name, values, 3)?;
                let id = self.thing_id(context, &values[0], b'P', true)?;
                if lost {
                    return Ok(Given::Null);
                }
                let r = self.numbers_to_gpu(context, Op::getActiveUniformBlockParameter, &[id as f64, whole(1)?, whole(2)?]);
                if whole(2)? == 0x8A43 as f64 { array_answer(UINT32, &r) } else { single(r) }
            }
            "bufferData" | "bufferSubData" => {
                arity(name, values, 3)?;
                let sub = name == "bufferSubData";
                let (data, second) = if sub { (&values[2], long(number(&values[1])?)) } else { (&values[1], 0.0) };
                let mut args = vec![Arg::Num(whole(0)?)];
                match data {
                    Value::Array(kind, bytes) => {
                        args.push(Arg::Num(second));
                        if !sub {
                            args.push(Arg::Num(whole(2)?));
                        }
                        args.push(view(bytes, *kind));
                        if values.len() > 3 {
                            args.extend([Arg::Num(element_size(*kind)), Arg::Num(within(3)?), Arg::Num(within(4)?)]);
                        } else {
                            args.extend([1.0, 0.0, 0.0].map(Arg::Num));
                        }
                    }
                    Value::Null | Value::Int(_) | Value::Float(_) if !sub => {
                        let size = if *data == Value::Null { -1.0 } else { long(number(data)?) };
                        args.extend([Arg::Num(size), Arg::Num(whole(2)?), Arg::None, Arg::Num(1.0), Arg::Num(0.0), Arg::Num(0.0)]);
                    }
                    _ => return refuse(format!("{name}: an array was expected.")),
                }
                if !lost {
                    self.gpu(context, if sub { Op::bufferSubData } else { Op::bufferData }, &mut args);
                }
                Given::Nothing
            }
            "getBufferSubData" => {
                arity(name, values, 3)?;
                let Value::Array(kind, bytes) = &values[2] else { return refuse("getBufferSubData: an array was expected.") };
                if lost {
                    return Ok(Given::Nothing);
                }
                let mut written = bytes.to_vec();
                let into = Arg::Bytes { ptr: written.as_mut_ptr(), len: written.len(), kind: *kind };
                let mut args = vec![Arg::Num(whole(0)?), Arg::Num(long(number(&values[1])?)), into, Arg::Num(element_size(*kind)), Arg::Num(within(3)?), Arg::Num(within(4)?)];
                self.gpu(context, Op::getBufferSubData, &mut args);
                Given::Written(written)
            }
            "readPixels" => {
                arity(name, values, 7)?;
                let mut args = Vec::new();
                for (i, v) in values.iter().take(6).enumerate() {
                    args.push(Arg::Num(if i < 4 { signed(number(v)?) } else { unsigned(number(v)?) }));
                }
                if lost {
                    return Ok(Given::Nothing);
                }
                match &values[6] {
                    Value::Null => return self.found_here(context, INVALID_VALUE),
                    Value::Array(kind, bytes) => {
                        let mut written = bytes.to_vec();
                        args.extend([Arg::Bytes { ptr: written.as_mut_ptr(), len: written.len(), kind: *kind }, Arg::Num(within(7)?)]);
                        self.gpu(context, Op::readPixels, &mut args);
                        Given::Written(written)
                    }
                    offset => {
                        args.extend([Arg::None, Arg::Num(long(number(offset)?))]);
                        self.gpu(context, Op::readPixels, &mut args);
                        Given::Nothing
                    }
                }
            }
            "texImage2D" | "texSubImage2D" | "texImage3D" | "texSubImage3D" => return self.texture(context, name, lost, values),
            _ => return refuse("WebGL has no such method."),
        })
    }

    /// texImage2D and the three others: a picture (an element, an image) when it is what the last arguments hold.
    fn texture(&mut self, context: u32, name: &str, lost: bool, values: &[Value]) -> Result<Given, Fail> {
        let (sub, deep) = (name.starts_with("texSub"), name.ends_with("3D"));
        let pictured = |i: usize| values.get(i).filter(|v| matches!(v, Value::Node(_) | Value::Thing(Thing { kind: PICTURE, .. })));
        let axes = if deep { 3 } else { 2 };
        // The arguments before the source: where, the size, (the border,) the format and the type.
        let fixed = 3 + if sub { axes - 1 } else { 0 } + axes + !sub as usize + 2;
        let short = 3 + if sub { 1 } else { 0 } + 2;
        let (source, sized) = match pictured(short) {
            Some(v) if !deep && values.len() == short + 1 => (v, false),
            _ => {
                arity(name, values, fixed + 1)?;
                (&values[fixed], true)
            }
        };
        let n = |i: usize| number(&values[i]);
        let mut at = 2;
        let mut internal = 0.0;
        if !sub {
            internal = unsigned(n(at)?);
            at += 1;
        }
        let mut place = [0.0; 3];
        if sub {
            for p in place.iter_mut().take(axes) {
                *p = signed(n(at)?);
                at += 1;
            }
        }
        let (mut size, mut border) = ([0.0, 0.0, 1.0], 0.0);
        if sized {
            for s in size.iter_mut().take(axes) {
                *s = signed(n(at)?);
                at += 1;
            }
            if !sub {
                border = signed(n(at)?);
                at += 1;
            }
        }
        let (format, kind) = (unsigned(n(at)?), unsigned(n(at + 1)?));
        let from = values.get(at + 3).map_or(Ok(0.0), |v| number(v).map(within))?;
        let (target, level) = (unsigned(n(0)?), signed(n(1)?));
        if lost {
            return Ok(Given::Nothing);
        }
        let picture;
        let (how, data, offset) = match source {
            Value::Null => (0.0, Arg::None, 0.0),
            Value::Array(k, bytes) => (1.0, view(bytes, *k), from),
            Value::Int(_) | Value::Float(_) => (2.0, Arg::None, long(number(source)?)),
            Value::Node(_) | Value::Thing(_) => {
                let Some((w, h, pixels, how)) = self.picture_of(source)? else { return self.found_here(context, INVALID_VALUE) };
                if !deep {
                    size = [w as f64, h as f64, 1.0];
                }
                picture = pixels;
                (how, view(&picture, UINT8), 0.0)
            }
            _ => return refuse(format!("{name}: an array, a picture or null was expected.")),
        };
        let mut args: Vec<Arg> = [sub as i32 as f64, target, level, internal, place[0], place[1], place[2], size[0], size[1], size[2], border, format, kind, how]
            .map(Arg::Num)
            .into();
        args.extend([data, Arg::Num(offset), Arg::Num(axes as f64)]);
        self.gpu(context, Op::texImage, &mut args);
        Ok(Given::Nothing)
    }

    /// A picture's size, its straight RGBA and how the crate takes it (3, or 4 for one loaded by `imageOf`, which the unpack
    /// flags leave alone). An img's is its file in the page's folder, a canvas's what it shows; None: nothing to draw yet.
    fn picture_of(&mut self, source: &Value) -> Result<Option<(u32, u32, Vec<u8>, f64)>, Fail> {
        match source {
            Value::Thing(t) => match self.web().pictures.get(&t.id) {
                Some(p) => Ok(Some((p.width, p.height, p.pixels.clone(), 4.0))),
                None => refuse("This image was let go: a page keeps 256 MB of them."),
            },
            Value::Node(node) => {
                let e = self.element_handle(*node)?;
                let tag = self.tag_of(e).unwrap_or("").to_ascii_lowercase();
                match tag.as_str() {
                    "canvas" => {
                        let Some(&card) = self.web().by_canvas.get(&e) else { return Ok(None) };
                        Ok(self.snapshot(card).map(|(w, h, pixels)| (w, h, pixels, 3.0)))
                    }
                    "img" => {
                        let Some(src) = self.attr(e, "src").map(str::to_string) else { return Ok(None) };
                        let bytes = self.web_file(&src).and_then(|f| file_bytes(&f, MAX_FILE as u64));
                        Ok(bytes.and_then(|b| crate::decode::decode(&b)).map(|(w, h, pixels)| (w, h, pixels, 3.0)))
                    }
                    _ => refuse(format!("A {tag} is no picture: an img, a canvas or an image was expected.")),
                }
            }
            _ => refuse("A picture was expected."),
        }
    }

    // ---- Contexts and their canvases. ----

    /// A canvas's size as its attributes say it (HTML: 300 by 150 unless they are whole numbers).
    fn canvas_size(&self, e: i32) -> (u32, u32) {
        let read = |name: &str, unsaid: u32| {
            let text = self.attr(e, name).unwrap_or("").trim_start_matches(|c: char| c.is_ascii_whitespace());
            let text = text.strip_prefix('+').unwrap_or(text);
            let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            text[..digits].parse::<u32>().ok().filter(|v| *v <= i32::MAX as u32).unwrap_or(unsaid)
        };
        (read("width", 300), read("height", 150))
    }

    /// webgl2(canvas, options): the canvas's context, made the first time; null when none can be made (not a canvas, no
    /// graphics library here, no memory left).
    fn web_context(&mut self, values: &[Value]) -> Result<Given, Fail> {
        let Some(Value::Node(node)) = values.first() else { return refuse("webgl2: an Element was expected.") };
        let e = self.element_handle(*node)?;
        let context = |id: u32| Given::Thing(Thing { kind: CONTEXT, context: id, id, ..Thing::default() });
        if let Some(&id) = self.web().by_canvas.get(&e) {
            return Ok(context(id));
        }
        if !self.tag_of(e).is_some_and(|t| t.eq_ignore_ascii_case("canvas")) {
            return Ok(Given::Null);
        }
        // alpha, depth, stencil, antialias, premultipliedAlpha, preserveDrawingBuffer, as WebGL has them unless told.
        let mut flags = [("alpha", true), ("depth", true), ("stencil", false), ("antialias", true), ("premultipliedAlpha", true), ("preserveDrawingBuffer", false)];
        if let Some(Value::List(options)) = values.get(1) {
            for pair in options.chunks_exact(2) {
                if let (Value::Text(name), Value::Bool(on)) = (&pair[0], &pair[1])
                    && let Some(flag) = flags.iter_mut().find(|f| f.0 == *name)
                {
                    flag.1 = *on;
                }
            }
        }
        let (w, h) = self.canvas_size(e);
        let mut args = vec![w as f64, h as f64, 2.0];
        args.extend(flags.map(|f| f.1 as i32 as f64));
        let Ret::Nums(made) = self.numbers_to_gpu(0, Op::create, &args) else { return Ok(Given::Null) };
        let (Some(&id), oldest) = (made.first(), made.get(1).copied().unwrap_or(0.0)) else { return Ok(Given::Null) };
        // (Past the page's sixteen the oldest is lost, as in a browser: its canvas is told.)
        if oldest != 0.0 {
            self.web_lost(oldest as u32, true);
        }
        let id = id as u32;
        let size = self.drawing_size(id);
        self.web().cards.insert(id, Card { canvas: e, size, ..Card::default() });
        self.web().by_canvas.insert(e, id);
        Ok(context(id))
    }

    fn drawing_size(&mut self, context: u32) -> (u32, u32) {
        match self.numbers_to_gpu(context, Op::drawingSize, &[]) {
            Ret::Nums(v) if v.len() >= 2 => (v[0] as u32, v[1] as u32),
            _ => (0, 0),
        }
    }

    /// An attribute of `e` was written: a canvas's size makes its drawing buffer again, cleared, as it does in a browser.
    pub(super) fn web_sized(&mut self, e: i32, name: &str) {
        if !matches!(name, "width" | "height") {
            return;
        }
        let Some(&id) = self.web().by_canvas.get(&e) else { return };
        let (w, h) = self.canvas_size(e);
        let r = self.numbers_to_gpu(id, Op::resize, &[w as f64, h as f64]);
        let Some(card) = self.web().cards.get_mut(&id) else { return };
        match r {
            Ret::Nums(v) if v.len() >= 2 => {
                card.size = (v[0] as u32, v[1] as u32);
                card.drawn = true;
            }
            _ if !card.lost => {
                self.numbers_to_gpu(id, Op::lose, &[]);
                self.web_lost(id, false);
            }
            _ => {}
        }
    }

    /// The drawing buffer's pixels put after `head` in the card's own bytes: whether they were read (None: it was lost).
    /// `end`: the crate's present, 0 a copy, 1 shown, 2 shown at a frame's end (cleared after, unless it is preserved).
    fn present(&mut self, context: u32, head: &[u8], end: f64) -> Option<bool> {
        let (w, h) = self.web().cards.get(&context)?.size;
        let whole = w as usize * h as usize * 4;
        // (Shown: the texture that stands for the pixels first, whose mark needs no room for them.)
        let mut r = Ret::Num(1.0);
        if end > 0.0 && whole != lilyframe_webgl::shared::ROOM {
            r = self.present_into(context, head, lilyframe_webgl::shared::ROOM, vec![Arg::Num(end), Arg::Num(1.0)])?;
        }
        if matches!(r, Ret::Num(_)) {
            r = self.present_into(context, head, whole, vec![Arg::Num(end)])?;
        }
        match r {
            Ret::Null => {
                self.web_lost(context, false);
                None
            }
            r => Some(r == Ret::Bool(true)),
        }
    }

    /// The crate's answer to a present of `asked` into `room` bytes after `head`.
    fn present_into(&mut self, context: u32, head: &[u8], room: usize, asked: Vec<Arg>) -> Option<Ret> {
        let mut pixels = std::mem::take(&mut self.web().cards.get_mut(&context)?.pixels);
        pixels.resize(head.len() + room, 0);
        pixels[..head.len()].copy_from_slice(head);
        let into = &mut pixels[head.len()..];
        let mut args = vec![Arg::Bytes { ptr: into.as_mut_ptr(), len: into.len(), kind: 2 }];
        args.extend(asked);
        let r = self.gpu(context, Op::present, &mut args);
        self.web().cards.get_mut(&context)?.pixels = pixels;
        Some(r)
    }

    fn snapshot(&mut self, context: u32) -> Option<(u32, u32, Vec<u8>)> {
        let card = self.web().cards.get(&context).filter(|c| !c.lost)?;
        let (w, h) = card.size;
        self.present(context, &[], 0.0)?.then(|| (w, h, self.web().cards[&context].pixels.clone()))
    }

    /// At the end of a call of the host's: each canvas drawn into shows its pixels; at a frame's end, those shown since the
    /// last one are cleared after.
    pub(in crate::froglet) fn web_shows(&mut self, frame_ended: bool) {
        let Some(dom) = self.dom.as_ref() else { return };
        let wanted: Vec<u32> = dom.web.cards.iter().filter(|(_, c)| !c.lost && (c.drawn || frame_ended && c.shown)).map(|(&id, _)| id).collect();
        for id in wanted {
            let Some(card) = self.web().cards.get_mut(&id) else { continue };
            let drawn = std::mem::replace(&mut card.drawn, false);
            card.shown = drawn && !frame_ended;
            let ((w, h), canvas) = (card.size, card.canvas);
            if w == 0 || h == 0 {
                continue;
            }
            let head = format!("{} {w} {h}\n", self.host_id(canvas));
            let read = self.present(id, head.as_bytes(), if frame_ended { 2.0 } else { 1.0 });
            if drawn && read == Some(true) {
                let pixels = std::mem::take(&mut self.web().cards.get_mut(&id).expect("just read").pixels);
                crate::scripts::host_op_bytes("canvas.rgba", &pixels);
                self.web().cards.get_mut(&id).expect("just read").pixels = pixels;
            }
        }
    }

    /// copyPicture(from, to, width, height): the bottom left corner of a canvas drawn with WebGL shown in another one.
    fn copy_picture(&mut self, values: &[Value]) -> Result<Given, Fail> {
        arity("copyPicture", values, 4)?;
        let (Value::Node(from), Value::Node(to)) = (&values[0], &values[1]) else { return refuse("copyPicture: two canvases were expected.") };
        let (from, to) = (self.element_handle(*from)?, self.element_handle(*to)?);
        let (w, h) = (number(&values[2])?, number(&values[3])?);
        let limit = lilyframe_webgl::front::MAX_SIDE as f64;
        if !(0.0..=limit).contains(&w) || !(0.0..=limit).contains(&h) || w * h > lilyframe_webgl::front::MAX_PIXELS as f64 {
            return refuse("copyPicture: a picture of that size cannot be made.");
        }
        let (w, h) = (w as usize, h as usize);
        if !self.tag_of(to).is_some_and(|t| t.eq_ignore_ascii_case("canvas")) || self.web().by_canvas.contains_key(&to) {
            return refuse("copyPicture: the second canvas is one without a context.");
        }
        let Some(&card) = self.web().by_canvas.get(&from) else { return refuse("copyPicture: the first canvas has no context.") };
        for (name, v) in [("width", w), ("height", h)] {
            let v = v.to_string();
            if self.attr(to, name) != Some(v.as_str()) {
                self.set_attr(to, name, Some(&v))?;
            }
        }
        self.spend((w * h) as u64 / 64)?;
        let Some((sw, sh, pixels)) = self.snapshot(card) else { return Ok(Given::Nothing) };
        let mut given = format!("{} {w} {h}\n", self.host_id(to)).into_bytes();
        let head = given.len();
        given.resize(head + w * h * 4, 0);
        let (sw, sh) = (sw as usize, sh as usize);
        for y in 0..h.min(sh) {
            // (Rows from the bottom: the corner WebGL draws from.)
            let n = w.min(sw) * 4;
            let (s, d) = ((sh - 1 - y) * sw * 4, head + (h - 1 - y) * w * 4);
            given[d..d + n].copy_from_slice(&pixels[s..s + n]);
        }
        crate::scripts::host_op_bytes("canvas.rgba", &given);
        Ok(Given::Nothing)
    }

    /// A context was lost (WebGL 1.0, 5.15.2): at once here, its canvas told at the next pump.
    fn web_lost(&mut self, context: u32, for_good: bool) {
        let web = self.web();
        let Some(card) = web.cards.get_mut(&context).filter(|c| !c.lost) else { return };
        card.lost = true;
        card.lost_told = false;
        card.for_good = for_good;
        card.may_restore = false;
        card.errors.clear();
        card.shaders.clear();
        card.drawn = false;
        card.shown = false;
        card.pixels = Vec::new();
        web.changes.push((context, Change::Lost));
    }

    fn web_restored(&mut self, context: u32) {
        if self.web().cards.get(&context).is_none_or(|c| !c.lost || !c.may_restore) || self.numbers_to_gpu(context, Op::restore, &[]) != Ret::Bool(true) {
            return;
        }
        let Some(card) = self.web().cards.get_mut(&context) else { return };
        card.lost = false;
        card.lost_told = false;
        card.may_restore = false;
        card.era += 1;
        card.errors.clear();
        card.drawn = true;
        let (canvas, extensions) = (card.canvas, card.extensions.clone());
        for e in extensions {
            self.gpu(context, Op::enableExtension, &mut vec![Arg::Str(e)]);
        }
        let (w, h) = self.canvas_size(canvas);
        if let Ret::Nums(v) = self.numbers_to_gpu(context, Op::resize, &[w as f64, h as f64])
            && v.len() >= 2
            && let Some(card) = self.web().cards.get_mut(&context)
        {
            card.size = (v[0] as u32, v[1] as u32);
        }
        self.fire(Some(canvas), Ev { kind: "webglcontextrestored".into(), ..Ev::default() }, false);
    }

    // ---- Frames, what is watched, what was loaded. ----

    /// A frame asked for: a timer due at the screen's next beat, one with the others asked for before it.
    fn web_frame(&mut self, listener: i64) -> Result<Answer, Fail> {
        if self.dom().timer_listeners.len() >= MAX_DOM_TIMERS {
            return bound(format!("More than {MAX_DOM_TIMERS} timers at once."));
        }
        let now = self.now();
        let web = self.web();
        if web.frame <= now {
            web.frame = if web.step == 0.0 { now + 16.0 } else { next_beat(now, web.step, web.frame) };
        }
        let due = web.frame;
        let dom = self.dom();
        dom.next_timer += 1;
        let id = dom.next_timer;
        dom.timer_listeners.insert(id, listener);
        dom.name(listener);
        self.timers.push(Timer { id, due, every: None });
        Ok(Answer::Int(id))
    }

    /// What the host told the page (`__lily_relaid`, `__lily_frame_step`, `__lily_viewport`...), as it bears on this.
    pub(in crate::froglet) fn web_told(&mut self, what: &str, arg: &str) {
        let web = self.web();
        match what {
            "__lily_frame_step" => {
                if let Some(ms) = arg.trim().parse::<f64>().ok().filter(|ms| (1.0..=100.0).contains(ms)) {
                    web.step = ms;
                }
            }
            "__lily_viewport" => {
                web.ratio = crate::json::parse(arg).and_then(|v| v.array().get(2).and_then(crate::json::Json::num)).filter(|r| r.is_finite() && *r > 0.0);
                web.look = !web.watches.is_empty();
            }
            "__lily_relaid" | "__lily_scrolled" => web.look = !web.watches.is_empty(),
            _ => {}
        }
    }

    /// Elements came into `parent` or left it: noted for what watches it, or something above it.
    pub(in crate::froglet) fn web_content(&mut self, parent: i32) {
        let Some(dom) = self.dom.as_ref() else { return };
        let told: Vec<usize> = (0..dom.web.watches.len())
            .filter(|&i| matches!(dom.web.watches[i].what, Watched::Content(false)) && self.is_self_or_above(dom.web.watches[i].node, parent))
            .collect();
        for i in told {
            self.web().watches[i].what = Watched::Content(true);
            self.web().look = true;
        }
    }

    /// Whether the page must be pumped now.
    pub(in crate::froglet) fn web_waits(&self) -> bool {
        self.dom.as_ref().is_some_and(|d| d.web.look || !d.web.changes.is_empty() || !d.web.loads.is_empty())
    }

    /// A pump's turn, after its timers.
    pub(in crate::froglet) fn web_pump(&mut self) {
        if !self.web_waits() {
            return;
        }
        for (context, change) in std::mem::take(&mut self.web().changes) {
            match change {
                Change::Lost => {
                    let Some(card) = self.web().cards.get(&context) else { continue };
                    let (canvas, for_good) = (card.canvas, card.for_good);
                    let before = self.prevented;
                    let keeps = self.fire(Some(canvas), Ev { kind: "webglcontextlost".into(), ..Ev::default() }, false);
                    self.prevented = before;
                    if let Some(card) = self.web().cards.get_mut(&context).filter(|_| keeps) {
                        card.may_restore = true;
                        if !for_good {
                            self.web().changes.push((context, Change::Restore));
                        }
                    }
                }
                Change::Restore => self.web_restored(context),
            }
        }
        for (listener, load) in std::mem::take(&mut self.web().loads) {
            let news = match load {
                Load::File(path, most) => path.and_then(|p| file_bytes(&p, most)).map(|b| Given::Array(UINT8, b)),
                Load::Image(bytes) => crate::decode::decode(&bytes).map(|(width, height, pixels)| self.keep_picture(Picture { width, height, pixels })),
            };
            self.web_tells(listener, news.unwrap_or(Given::Null));
            self.dom().unname(listener);
        }
        if std::mem::take(&mut self.web().look) {
            self.web_looks();
        }
    }

    fn keep_picture(&mut self, picture: Picture) -> Given {
        let web = self.web();
        web.next_picture += 1;
        let id = web.next_picture;
        web.pictures.insert(id, picture);
        while web.pictures.len() > 1 && web.pictures.values().map(|p| p.pixels.len()).sum::<usize>() > MAX_PICTURES {
            web.pictures.pop_first();
        }
        Given::Thing(Thing { kind: PICTURE, id, ..Thing::default() })
    }

    fn web_tells(&mut self, listener: i64, news: Given) {
        self.web().news = Some(news);
        self.call_listener(listener, 0);
        self.web().news = None;
    }

    /// What is watched, looked at again once the page was laid out: a listener is told of what changed since (whether an
    /// element is on the screen the first time in any case, its size unless it has none, as a browser's observers do).
    fn web_looks(&mut self) {
        let seen: Vec<(i64, i32, Watched)> = self.web().watches.iter().map(|w| (w.listener, w.node, w.what)).collect();
        for (listener, node, before) in seen {
            let now = match before {
                Watched::Screen(_) => Watched::Screen(Some(self.on_screen(node))),
                Watched::Pixels(..) => {
                    let (w, h) = self.pixels_of(node);
                    Watched::Pixels(w, h)
                }
                Watched::Content(_) => Watched::Content(false),
            };
            if now == before {
                continue;
            }
            let Some(watch) = self.web().watches.iter_mut().find(|w| w.listener == listener && w.node == node) else { continue };
            watch.what = now;
            self.web_tells(listener, match now {
                Watched::Screen(on) => Given::Bool(on == Some(true)),
                Watched::Pixels(w, h) => Given::List(vec![Given::Number(w as f64), Given::Number(h as f64)]),
                Watched::Content(_) => Given::Nothing,
            });
        }
    }

    /// Whether some of an element's box is in the window, and in each box around it that scrolls.
    fn on_screen(&mut self, e: i32) -> bool {
        let edges = |l: &[f64]| l.get(26..30).map(|b| [b[0], b[1], b[0] + b[2], b[1] + b[3]]);
        let Some(mut seen) = edges(&self.layout_of(e)) else { return false };
        let (w, h) = self.viewport.unwrap_or((0.0, 0.0));
        let root = self.root;
        for a in self.ancestors(e).into_iter().skip(1).filter(|&a| Some(a) != root) {
            let around = self.layout_of(a);
            if around.get(4).is_some_and(|f| *f as u32 & 1 != 0)
                && let Some(b) = edges(&around)
            {
                let Some(rest) = meet(seen, b) else { return false };
                seen = rest;
            }
        }
        meet(seen, [0.0, 0.0, w, h]).is_some()
    }

    /// An element's content box in pixels of the screen.
    fn pixels_of(&mut self, e: i32) -> (u32, u32) {
        let l = self.layout_of(e);
        let ratio = self.web().ratio.unwrap_or(1.0);
        let Some(&[w, h]) = l.get(2..4) else { return (0, 0) };
        // (The border at 9 to 12, the padding at 13 to 16: left, top, right, bottom each.)
        let inner = |size: f64, a: usize, b: usize| {
            let v = size - l[a] - l[b] - l[a + 4] - l[b + 4];
            (v.max(0.0) * ratio).round().min(65_536.0) as u32
        };
        (inner(w, 9, 11), inner(h, 10, 12))
    }

    /// The canvases whose context the page may still draw with: sixteen at most (`web_context`).
    pub(super) fn web_canvases(&self) -> Vec<i32> {
        let Some(web) = self.dom.as_ref().map(|d| &d.web) else { return Vec::new() };
        web.cards.values().filter(|c| !c.for_good).map(|c| c.canvas).collect()
    }

    /// A node the world let go of: its context, and what watched it, go with it.
    pub(super) fn web_forgets(&mut self, node: i32) {
        if let Some(id) = self.web().by_canvas.remove(&node) {
            self.web().cards.remove(&id);
            self.numbers_to_gpu(id, Op::destroy, &[]);
        }
        let dom = self.dom();
        let (gone, kept): (Vec<Watch>, Vec<Watch>) = std::mem::take(&mut dom.web.watches).into_iter().partition(|w| w.node == node);
        dom.web.watches = kept;
        for w in gone {
            dom.unname(w.listener);
        }
    }
}

/// The screen's beat after `now`, the beats a step apart from the clock's start on: the host counts them so (scripts.rs,
/// `on_a_beat`), and takes a frame that is on none for a timer. Never the beat of `last`, the frame before, again.
fn next_beat(now: f64, step: f64, last: f64) -> f64 {
    let beat = ((now / step).floor() + 1.0) * step;
    if beat > last + step / 2.0 { beat } else { beat + step }
}

#[cfg(test)]
mod beat_tests {
    use super::next_beat;

    #[test]
    fn frames_are_on_the_beats_the_host_counts() {
        const STEP: f64 = 8.3333;
        // (The first one, asked for before the step was said: on no beat.)
        let mut last = 16.0;
        for turn in 1..=30 {
            let now = last + if turn % 3 == 0 { 21.0 } else { 0.001 };
            let next = next_beat(now, STEP, last);
            assert!((next / STEP - (next / STEP).round()).abs() * STEP < 0.01, "turn {turn}: {next} is on no beat");
            assert!(next > now && next <= now + STEP * 1.5, "turn {turn}: {next} after {now}");
            last = next;
        }
        // A frame run a hair before its beat.
        assert!((next_beat(2.0 * STEP - 0.0004, STEP, 2.0 * STEP) - 3.0 * STEP).abs() < 1e-9);
    }
}
