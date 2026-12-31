//! WebGL's binding (the feature `webgl`, on by default): a world's contexts (lilyframe-webgl's `Pages`, freed with the
//! world) and the bridges' one call to them, `__dom.webgl(context, op, ...args)`, whose answer is a value; the Web IDL
//! surface (webgl.js) compiled the first time a page asks for it (`__dom.webglSetup()`, 0864-canvas.js). V8 converts
//! values itself (v8world.rs); QuickJS passes `CArg`s and reads the answer encoded (dombind.c). Without the feature,
//! every call answers null and there is no script: getContext('webgl') gives null.

use crate::dom::ffi::DomWorld;

/// A world's WebGL, made on its first call.
#[cfg(feature = "webgl")]
#[derive(Default)]
pub struct World {
    pub pages: lilyframe_webgl::Pages,
    /// A call's arguments (kept to be reused: no allocation a call).
    pub args: Vec<lilyframe_webgl::Arg>,
    /// QuickJS's last answer, valid until the next call.
    out: Vec<u8>,
}

/// What a `DomWorld` holds of WebGL.
#[cfg(feature = "webgl")]
pub type Slot = Option<Box<World>>;
#[cfg(not(feature = "webgl"))]
pub type Slot = ();

#[cfg(feature = "webgl")]
pub fn world(w: &mut DomWorld) -> &mut World {
    w.webgl.get_or_insert_with(Default::default)
}

/// The page is at rest: what the graphics driver keeps for its scenes given back (`Pages::rest`).
#[cfg(feature = "webgl")]
pub fn rest(w: &mut DomWorld) {
    if let Some(world) = w.webgl.as_mut() {
        world.pages.rest();
    }
}

/// webgl.js, NUL-terminated (QuickJS's JS_Eval reads one past its length).
#[cfg(feature = "webgl")]
const SOURCE: &str = concat!(include_str!(concat!(env!("OUT_DIR"), "/webgl.js")), "\0");

/// The Web IDL surface's script (without its NUL), or nothing without the feature.
pub fn source() -> &'static str {
    #[cfg(feature = "webgl")]
    return &SOURCE[..SOURCE.len() - 1];
    #[cfg(not(feature = "webgl"))]
    return "";
}

/// QuickJS's argument (dombind.c's `lfwebgl_arg`): `tag` 0 none, 1 the number `num`, 2 the bytes `ptr`/`len` of a view
/// of kind `kind` (formats::view_fits), 3 a string's UTF-8 at `ptr`/`len`.
#[repr(C)]
pub struct CArg {
    pub tag: i32,
    pub kind: i32,
    pub num: f64,
    pub ptr: *mut u8,
    pub len: usize,
}

/// QuickJS's call: the answer encoded (`encode`), valid until the next call of the world.
///
/// # Safety
/// `w` is a live world; `args` points to `n` arguments whose bytes are alive and unmoved until this returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwebgl_call(w: *mut DomWorld, args: *const CArg, n: usize, length: *mut usize) -> *const u8 {
    #[cfg(feature = "webgl")]
    {
        use lilyframe_webgl::Arg;
        // SAFETY: as the caller says.
        let (world, given) = unsafe { (world(&mut *w), if n == 0 { &[][..] } else { std::slice::from_raw_parts(args, n) }) };
        let mut list = std::mem::take(&mut world.args);
        for a in given {
            list.push(match a.tag {
                1 => Arg::Num(a.num),
                2 => Arg::Bytes { ptr: a.ptr, len: if a.ptr.is_null() { 0 } else { a.len }, kind: a.kind.clamp(0, 255) as u8 },
                3 => Arg::Str(if a.ptr.is_null() || a.len == 0 {
                    String::new()
                } else {
                    // SAFETY: the string's UTF-8 (lilyjs_to_utf8), alive during the call.
                    String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(a.ptr, a.len) }).into_owned()
                }),
                _ => Arg::None,
            });
        }
        let mut r = lilyframe_webgl::Ret::Undefined;
        crate::panics::kept("lfwebgl_call", || r = world.pages.call(&list), || {});
        list.clear();
        world.args = list;
        world.out.clear();
        encode(&r, &mut world.out);
        // SAFETY: the caller's out-parameter.
        unsafe { *length = world.out.len() };
        world.out.as_ptr()
    }
    #[cfg(not(feature = "webgl"))]
    {
        let _ = (w, args, n);
        static NULL: [u8; 1] = [1];
        // SAFETY: the caller's out-parameter.
        unsafe { *length = 1 };
        NULL.as_ptr()
    }
}

/// webgl.js for QuickJS (NUL-terminated past `length`), or a length of 0 without the feature.
///
/// # Safety
/// `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfwebgl_source(length: *mut usize) -> *const u8 {
    let s = source();
    // SAFETY: the caller's out-parameter.
    unsafe { *length = s.len() };
    #[cfg(feature = "webgl")]
    return SOURCE.as_ptr();
    #[cfg(not(feature = "webgl"))]
    return b"\0".as_ptr();
}

/// An answer for QuickJS: 0 undefined, 1 null, 2 a boolean (a byte), 3 a number (f64), 4 a string (u32 length, UTF-8),
/// 5 numbers (u32 count, f64s), 6 a list (u32 count, answers); little-endian.
#[cfg(feature = "webgl")]
fn encode(r: &lilyframe_webgl::Ret, out: &mut Vec<u8>) {
    use lilyframe_webgl::Ret;
    match r {
        Ret::Undefined => out.push(0),
        Ret::Null => out.push(1),
        Ret::Bool(b) => out.extend([2, *b as u8]),
        Ret::Num(v) => {
            out.push(3);
            out.extend(v.to_le_bytes());
        }
        Ret::Str(s) => {
            out.push(4);
            out.extend((s.len() as u32).to_le_bytes());
            out.extend(s.as_bytes());
        }
        Ret::Nums(v) => {
            out.push(5);
            out.extend((v.len() as u32).to_le_bytes());
            for x in v {
                out.extend(x.to_le_bytes());
            }
        }
        Ret::List(v) => {
            out.push(6);
            out.extend((v.len() as u32).to_le_bytes());
            for x in v {
                encode(x, out);
            }
        }
    }
}

#[cfg(all(test, feature = "webgl"))]
mod tests {
    use super::*;
    use lilyframe_webgl::Ret;

    #[test]
    fn answers_are_encoded_as_dombind_c_reads_them() {
        let mut out = Vec::new();
        encode(&Ret::List(vec![Ret::Undefined, Ret::Null, Ret::Bool(true), Ret::Num(1.5), Ret::Str("é".into()), Ret::Nums(vec![2.0])]), &mut out);
        let mut want = vec![6, 6, 0, 0, 0, 0, 1, 2, 1, 3];
        want.extend(1.5f64.to_le_bytes());
        want.extend([4, 2, 0, 0, 0, 0xC3, 0xA9, 5, 1, 0, 0, 0]);
        want.extend(2.0f64.to_le_bytes());
        assert_eq!(out, want);
    }

    #[test]
    fn the_ops_names_come_first() {
        let w = crate::dom::ffi::lfdom_new();
        let mut n = 0;
        // SAFETY: a live world, no argument (op 0: the ops' names).
        let p = unsafe { lfwebgl_call(w, std::ptr::null(), 0, &mut n) };
        assert!(n > 100);
        // SAFETY: the answer, valid until the next call.
        assert_eq!(unsafe { *p }, 6);
        assert!(source().contains("webglSetup"));
        assert_eq!(SOURCE.as_bytes()[SOURCE.len() - 1], 0);
        // SAFETY: the world made above, freed once.
        unsafe { crate::dom::ffi::lfdom_free(w) };
    }
}
