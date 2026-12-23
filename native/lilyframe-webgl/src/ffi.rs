//! A C ABI over `Pages` (the Cargo feature `ffi`, off by default) for a program that is not a page: Froglet's
//! `extern` (packages/lilyframe.webgl), a test in C. Built as a shared library by `cargo rustc --lib --crate-type cdylib
//! --features ffi` (packages/lilyframe.webgl/build-native.sh).
//!
//! One call per op, as a page's: a request of words, `<context> <op> <argument>...`, the context 0 to create one, the
//! op by its name (front.rs's `ops!`; the bridge's src/webgl.js shows what each takes), then each argument:
//!
//! - a number (`3`, `-1`, `0.5`, `0x8B31`),
//! - a string in JSON's quotes (`"attribute vec2 p; ..."`),
//! - `_` for none (a page's null),
//! - `@<type>`: the call's numbers (`data`) as a typed array (`i8 u8 u8c i16 u16 i32 u32 f32 f64`), what a page passes
//!   as a view (bufferData, texImage, uniform...),
//! - `#<type>:<count>`: a typed array of `count` zeros the op writes into (readPixels, getBufferSubData), whose numbers
//!   come back in the answer.
//!
//! The answer is JSON, owned by the caller (`lfw_string_free`): `{"ret":<value>}` (null for a page's null and for
//! undefined, with `"void":true` for undefined), `"out":[...]` added for a `#` array, `{"error":"..."}` for a request
//! that cannot be read. Every check of a page's call applies (front.rs): the request carries no pointer, no GL name and
//! no size that is not checked, and its contexts' memory counts against the set's budget.

use crate::{Arg, Pages, Ret, front};
use std::ffi::{CString, c_char, c_void};
use std::fmt::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// A request's bound (shader sources included).
const MAX_REQUEST: usize = 4 << 20;
/// A typed array's bound in bytes (`@` or `#`).
const MAX_ARRAY: usize = 256 << 20;

fn owned(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', " ")).map(CString::into_raw).unwrap_or(std::ptr::null_mut())
}

/// The ANGLE of another library of this process is the one used here too (`owner`: packages/graphic.angle's `ga_owner`),
/// asked before the first context: 1, or 0 when it cannot be (NULL, another version, contexts made already).
///
/// # Safety
/// `owner` is NULL or what `ga_owner` gave.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfw_use_angle(owner: *const c_void) -> i32 {
    // SAFETY: as the caller says (a library loaded by the program is never unloaded).
    unsafe { crate::graphic::adopt(owner) as i32 }
}

/// A new set of contexts (a page's), freed with `lfw_pages_free`; NULL only for a panic.
#[unsafe(no_mangle)]
pub extern "C" fn lfw_pages_new() -> *mut Pages {
    catch_unwind(|| Box::into_raw(Box::new(Pages::default()))).unwrap_or(std::ptr::null_mut())
}

/// Frees a set and every context in it (NULL is ignored).
///
/// # Safety
/// `p` is NULL or a set of `lfw_pages_new`'s, not freed yet, used by no other call at the same time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfw_pages_free(p: *mut Pages) {
    if !p.is_null() {
        // SAFETY: as the caller says (made by Box::into_raw).
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(p) })));
    }
}

/// One call (the module's doc says what `request` holds): `length` UTF-8 bytes at `request`, `count` numbers at `data`
/// for an `@` argument. NULL only for a NULL set.
///
/// # Safety
/// `p` is a live set used by no other call at the same time; `request` points to `length` bytes and `data` to `count`
/// numbers (either may be NULL with a length or count of 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfw_call(p: *mut Pages, request: *const u8, length: usize, data: *const f64, count: usize) -> *mut c_char {
    if p.is_null() {
        return std::ptr::null_mut();
    }
    if length > MAX_REQUEST || count > MAX_ARRAY / 8 {
        return owned(r#"{"error":"the request is too large"}"#);
    }
    // SAFETY: as the caller says.
    let (pages, text, numbers) = unsafe {
        (
            &mut *p,
            if request.is_null() || length == 0 { &[][..] } else { std::slice::from_raw_parts(request, length) },
            if data.is_null() || count == 0 { &[][..] } else { std::slice::from_raw_parts(data, count) },
        )
    };
    let answer = catch_unwind(AssertUnwindSafe(|| match std::str::from_utf8(text) {
        Ok(t) => call(pages, t, numbers),
        Err(_) => Err("the request is not UTF-8".to_string()),
    }));
    owned(&match answer {
        Ok(Ok(json)) => json,
        Ok(Err(why)) => format!("{{\"error\":{}}}", quoted(&why)),
        Err(_) => r#"{"error":"the call panicked"}"#.to_string(),
    })
}

/// Frees an answer (NULL is ignored).
///
/// # Safety
/// `s` is NULL or an answer of this library's, not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfw_string_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: as the caller says (made by CString::into_raw).
        drop(unsafe { CString::from_raw(s) });
    }
}

/// A typed array's kind (the bridge's view kinds: formats::view_fits) and element size.
fn array_type(name: &str) -> Option<(u8, usize)> {
    Some(match name {
        "i8" => (0, 1),
        "u8" => (1, 1),
        "u8c" => (2, 1),
        "i16" => (3, 2),
        "u16" => (4, 2),
        "i32" => (5, 4),
        "u32" => (6, 4),
        "f32" => (7, 4),
        "f64" => (8, 8),
        _ => return None,
    })
}

/// A number written as a typed array's element (Web IDL's conversions: integers wrapped, u8c clamped and rounded).
fn put(out: &mut Vec<u8>, kind: u8, v: f64) {
    let wrapped = if v.is_finite() { v.trunc().rem_euclid(4294967296.0) as u32 } else { 0 };
    match kind {
        0 | 1 => out.push(wrapped as u8),
        2 => out.push(if v.is_nan() { 0 } else { v.clamp(0.0, 255.0).round_ties_even() as u8 }),
        3 | 4 => out.extend_from_slice(&(wrapped as u16).to_le_bytes()),
        5 | 6 => out.extend_from_slice(&wrapped.to_le_bytes()),
        7 => out.extend_from_slice(&(v as f32).to_le_bytes()),
        _ => out.extend_from_slice(&v.to_le_bytes()),
    }
}

/// A typed array's element `i` read back as a number.
fn get(bytes: &[u8], kind: u8, i: usize) -> f64 {
    let at = |n: usize| -> [u8; 8] {
        let mut b = [0u8; 8];
        b[..n].copy_from_slice(&bytes[i * n..i * n + n]);
        b
    };
    match kind {
        0 => bytes[i] as i8 as f64,
        1 | 2 => bytes[i] as f64,
        3 => i16::from_le_bytes([at(2)[0], at(2)[1]]) as f64,
        4 => u16::from_le_bytes([at(2)[0], at(2)[1]]) as f64,
        5 => i32::from_le_bytes(at(4)[..4].try_into().unwrap_or([0; 4])) as f64,
        6 => u32::from_le_bytes(at(4)[..4].try_into().unwrap_or([0; 4])) as f64,
        7 => f32::from_le_bytes(at(4)[..4].try_into().unwrap_or([0; 4])) as f64,
        _ => f64::from_le_bytes(at(8)),
    }
}

enum Word {
    Arg(Arg),
    /// The call's numbers as this kind (`@`).
    Data(u8),
    /// An array of this kind and count the op writes into (`#`).
    Out(u8, usize),
}

/// The first word of `text` and what follows it.
fn split_word(text: &str) -> (&str, &str) {
    let t = text.trim_start();
    let end = t.find(char::is_whitespace).unwrap_or(t.len());
    (&t[..end], &t[end..])
}

/// A JSON string at the start of `text` (its opening quote first): the string and what follows its closing quote.
fn json_string(text: &str) -> Result<(String, &str), String> {
    let bytes = text.as_bytes();
    let mut i = 1;
    let mut s = String::new();
    loop {
        let Some(&c) = bytes.get(i) else { return Err("a string is not closed".into()) };
        match c {
            b'"' => return Ok((s, &text[i + 1..])),
            b'\\' => {
                let e = *bytes.get(i + 1).ok_or("a string ends in an escape")?;
                i += 2;
                match e {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'n' => s.push('\n'),
                    b't' => s.push('\t'),
                    b'r' => s.push('\r'),
                    b'b' => s.push('\u{8}'),
                    b'f' => s.push('\u{c}'),
                    b'u' => {
                        let hex = text.get(i..i + 4).ok_or("a \\u escape is cut")?;
                        let v = u32::from_str_radix(hex, 16).map_err(|_| "a \\u escape is not hexadecimal")?;
                        s.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
                        i += 4;
                    }
                    _ => return Err("an unknown escape in a string".into()),
                }
            }
            _ => {
                // A run of plain characters, UTF-8 kept whole (a quote and a backslash are ASCII).
                let start = i;
                while i < bytes.len() && bytes[i] != b'"' && bytes[i] != b'\\' {
                    i += 1;
                }
                s.push_str(&text[start..i]);
            }
        }
    }
}

/// The arguments' words, in order.
fn words(text: &str) -> Result<Vec<Word>, String> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        if rest.starts_with('"') {
            let (s, after) = json_string(rest)?;
            out.push(Word::Arg(Arg::Str(s)));
            rest = after.trim_start();
            continue;
        }
        let (w, after) = split_word(rest);
        rest = after.trim_start();
        out.push(if w == "_" {
            Word::Arg(Arg::None)
        } else if let Some(t) = w.strip_prefix('@') {
            Word::Data(array_type(t).ok_or_else(|| format!("no typed array {t}"))?.0)
        } else if let Some(t) = w.strip_prefix('#') {
            let (t, n) = t.split_once(':').ok_or("a # array needs its count (#u8:16)")?;
            let (kind, size) = array_type(t).ok_or_else(|| format!("no typed array {t}"))?;
            let n: usize = n.parse().map_err(|_| "a # array's count is not a whole number")?;
            if n.checked_mul(size).is_none_or(|b| b > MAX_ARRAY) {
                return Err("a # array is too large".into());
            }
            Word::Out(kind, n)
        } else if let Some(h) = w.strip_prefix("0x").or_else(|| w.strip_prefix("0X")) {
            Word::Arg(Arg::Num(u64::from_str_radix(h, 16).map_err(|_| format!("not a number: {w}"))? as f64))
        } else {
            Word::Arg(Arg::Num(w.parse::<f64>().map_err(|_| format!("not a number: {w}"))?))
        });
    }
    Ok(out)
}

fn call(pages: &mut Pages, text: &str, numbers: &[f64]) -> Result<String, String> {
    let (context, rest) = split_word(text);
    let (name, rest) = split_word(rest);
    let context: f64 = context.parse().map_err(|_| "a request starts with its context (0 to create one)")?;
    let op = front::OP_NAMES.iter().position(|n| *n == name).ok_or_else(|| format!("no op {name}"))?;
    // The arrays live until the call returns: `Arg::Bytes` points into them.
    let mut data: Option<Vec<u8>> = None;
    let mut out: Option<(Vec<u8>, u8)> = None;
    let list = words(rest)?;
    for w in &list {
        match *w {
            Word::Data(kind) => {
                if data.is_some() {
                    return Err("one @ array per call".into());
                }
                let mut bytes = Vec::with_capacity(numbers.len() * 8);
                for &v in numbers {
                    put(&mut bytes, kind, v);
                }
                data = Some(bytes);
            }
            Word::Out(kind, n) => {
                if out.is_some() {
                    return Err("one # array per call".into());
                }
                let size = array_type_size(kind);
                out = Some((vec![0u8; n * size], kind));
            }
            Word::Arg(_) => {}
        }
    }
    let mut args = Vec::with_capacity(list.len() + 2);
    args.push(Arg::Num(context));
    args.push(Arg::Num(op as f64));
    for w in list {
        args.push(match w {
            Word::Arg(a) => a,
            Word::Data(kind) => {
                let b = data.as_mut().expect("made above");
                Arg::Bytes { ptr: b.as_mut_ptr(), len: b.len(), kind }
            }
            Word::Out(kind, _) => {
                let b = &mut out.as_mut().expect("made above").0;
                Arg::Bytes { ptr: b.as_mut_ptr(), len: b.len(), kind }
            }
        });
    }
    let r = pages.call(&args);
    drop(args);
    let mut json_out = String::from("{\"ret\":");
    json(&mut json_out, &r);
    if r == Ret::Undefined {
        json_out.push_str(",\"void\":true");
    }
    if let Some((bytes, kind)) = out {
        json_out.push_str(",\"out\":[");
        let n = bytes.len() / array_type_size(kind);
        for i in 0..n {
            if i > 0 {
                json_out.push(',');
            }
            number(&mut json_out, get(&bytes, kind, i));
        }
        json_out.push(']');
    }
    json_out.push('}');
    Ok(json_out)
}

fn array_type_size(kind: u8) -> usize {
    match kind {
        0..=2 => 1,
        3 | 4 => 2,
        5..=7 => 4,
        _ => 8,
    }
}

/// A string in JSON's quotes.
fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn number(out: &mut String, v: f64) {
    if !v.is_finite() {
        out.push_str("null");
    } else if v == v.trunc() && v.abs() < 9.0e15 {
        let _ = write!(out, "{}", v as i64);
    } else {
        let _ = write!(out, "{v}");
    }
}

fn json(out: &mut String, r: &Ret) {
    match r {
        Ret::Undefined | Ret::Null => out.push_str("null"),
        Ret::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Ret::Num(v) => number(out, *v),
        Ret::Str(s) => out.push_str(&quoted(s)),
        Ret::Nums(v) => {
            out.push('[');
            for (i, x) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                number(out, *x);
            }
            out.push(']');
        }
        Ret::List(v) => {
            out.push('[');
            for (i, x) in v.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                json(out, x);
            }
            out.push(']');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One request through the C ABI, its answer as text.
    fn ask(p: *mut Pages, request: &str, data: &[f64]) -> String {
        // SAFETY: a live set; the request and the numbers alive during the call; the answer freed after its copy.
        unsafe {
            let a = lfw_call(p, request.as_ptr(), request.len(), data.as_ptr(), data.len());
            let text = std::ffi::CStr::from_ptr(a).to_string_lossy().into_owned();
            lfw_string_free(a);
            text
        }
    }

    /// A red triangle over a blue clear, read back: what packages/lilyframe.webgl's test does through Froglet.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_triangle_is_drawn_and_read_back_through_the_c_abi() {
        let p = lfw_pages_new();
        let created = ask(p, "0 create 4 4 1 1 0 0 0 0 0", &[]);
        if created == r#"{"ret":null}"# {
            eprintln!("no ANGLE here: nothing drawn");
            unsafe { lfw_pages_free(p) };
            return;
        }
        assert_eq!(created, r#"{"ret":[1,0]}"#);
        let steps: &[(&str, &[f64], &str)] = &[
            ("1 createObject 1", &[], r#"{"ret":1}"#),
            ("1 bindBuffer 0x8892 1", &[], r#"{"ret":null,"void":true}"#),
            ("1 bufferData 0x8892 0 0x88E4 @f32 1 0 0", &[-1.0, -1.0, 3.0, -1.0, -1.0, 3.0], r#"{"ret":null,"void":true}"#),
            ("1 createObject 6", &[], r#"{"ret":2}"#),
            ("1 shaderSource 2 \"attribute vec2 p;\\nvoid main() { gl_Position = vec4(p, 0.0, 1.0); }\"", &[], r#"{"ret":null,"void":true}"#),
            ("1 compileShader 2", &[], r#"{"ret":null,"void":true}"#),
            ("1 createObject 7", &[], r#"{"ret":3}"#),
            ("1 shaderSource 3 \"precision mediump float; void main() { gl_FragColor = vec4(1.0, 0.0, 0.0, 1.0); }\"", &[], r#"{"ret":null,"void":true}"#),
            ("1 compileShader 3", &[], r#"{"ret":null,"void":true}"#),
            ("1 createObject 5", &[], r#"{"ret":4}"#),
            ("1 attachShader 4 2", &[], r#"{"ret":null,"void":true}"#),
            ("1 attachShader 4 3", &[], r#"{"ret":null,"void":true}"#),
            ("1 linkProgram 4", &[], r#"{"ret":null,"void":true}"#),
            ("1 useProgram 4", &[], r#"{"ret":null,"void":true}"#),
            ("1 getAttribLocation 4 \"p\"", &[], r#"{"ret":0}"#),
            ("1 attribArray 0 1", &[], r#"{"ret":null,"void":true}"#),
            ("1 vertexAttribPointer 0 2 0x1406 0 0 0 0", &[], r#"{"ret":null,"void":true}"#),
            ("1 clearColor 0 0 1 1", &[], r#"{"ret":null,"void":true}"#),
            ("1 clear 0x4000", &[], r#"{"ret":null,"void":true}"#),
            ("1 readPixels 0 0 1 1 0x1908 0x1401 #u8:4 0", &[], r#"{"ret":null,"void":true,"out":[0,0,255,255]}"#),
            ("1 drawArrays 4 0 3 -1", &[], r#"{"ret":null,"void":true}"#),
            ("1 readPixels 1 1 2 1 0x1908 0x1401 #u8:8 0", &[], r#"{"ret":null,"void":true,"out":[255,0,0,255,255,0,0,255]}"#),
            ("1 getError", &[], r#"{"ret":0}"#),
            ("1 readPixels 0 0 99 99 0x1908 0x1401 #u8:4 0", &[], r#"{"ret":null,"out":[0,0,0,0]}"#),
            ("1 getError", &[], r#"{"ret":1282}"#),
            ("1 drawArrays 4 0 99 -1", &[], r#"{"ret":null}"#),
            ("1 getError", &[], r#"{"ret":1282}"#),
            ("1 nothing", &[], r#"{"error":"no op nothing"}"#),
            ("x create", &[], r#"{"error":"a request starts with its context (0 to create one)"}"#),
        ];
        let mut got = Vec::new();
        for (request, data, _) in steps {
            got.push(ask(p, request, data));
        }
        unsafe { lfw_pages_free(p) };
        for ((request, _, want), got) in steps.iter().zip(&got) {
            assert_eq!(got, want, "{request}");
        }
    }

    /// The drawing buffer presented by ReadPixels (as on every system but macOS, which has no IOSurface elsewhere)
    /// gives what the IOSurface gives: rows from the top, straight alpha, opaque when the context has no alpha.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_drawing_buffer_is_presented_alike_without_an_io_surface() {
        use std::sync::atomic::Ordering;
        let p = lfw_pages_new();
        if ask(p, "0 create 2 2 1 1 0 0 0 1 0", &[]) == r#"{"ret":null}"# {
            unsafe { lfw_pages_free(p) };
            return;
        }
        // Context 1 (alpha, premultiplied): the bottom row red, the top row half-transparent green (scissored clears).
        // Context 2 (no alpha): cleared to transparent blue, shown opaque.
        let setup = [
            "1 clearColor 0 1 0 0.5", "1 clear 0x4000", "1 enable 0x0C11", "1 scissor 0 0 2 1", "1 clearColor 1 0 0 1",
            "1 clear 0x4000", "1 disable 0x0C11", "0 create 2 2 1 0 0 0 0 1 0", "2 clearColor 0 0 1 0", "2 clear 0x4000",
        ];
        for r in setup {
            let a = ask(p, r, &[]);
            assert!(a.starts_with(r#"{"ret""#), "{r}: {a}");
        }
        let shown = |p| (ask(p, "1 present #u8:16 0", &[]), ask(p, "2 present #u8:16 0", &[]));
        let by_surface = shown(p);
        crate::graphic::PRESENT_BY_READING.store(true, Ordering::Relaxed);
        let by_reading = shown(p);
        crate::graphic::PRESENT_BY_READING.store(false, Ordering::Relaxed);
        unsafe { lfw_pages_free(p) };
        assert_eq!(by_surface.0, r#"{"ret":true,"out":[0,255,0,128,0,255,0,128,255,0,0,255,255,0,0,255]}"#);
        assert_eq!(by_surface.1, r#"{"ret":true,"out":[0,0,255,255,0,0,255,255,0,0,255,255,0,0,255,255]}"#);
        assert_eq!(by_reading, by_surface);
    }

    #[test]
    fn requests_are_read_or_refused() {
        assert!(matches!(words("1 -2 0x8B31 _ \"a \\\"b\\\" \\u00e9\" @f32 #u8:4").as_deref(), Ok([
            Word::Arg(Arg::Num(a)), Word::Arg(Arg::Num(b)), Word::Arg(Arg::Num(c)), Word::Arg(Arg::None),
            Word::Arg(Arg::Str(s)), Word::Data(7), Word::Out(1, 4)
        ]) if *a == 1.0 && *b == -2.0 && *c == 35633.0 && s == "a \"b\" é"));
        assert!(words("\"open").is_err());
        assert!(words("#u8:99999999999").is_err());
        assert!(words("@vec4").is_err());
        let mut b = Vec::new();
        for v in [300.0, -1.0, 1.5] {
            put(&mut b, 1, v);
        }
        put(&mut b, 2, 300.0);
        assert_eq!(b, [44, 255, 1, 255]);
    }
}
