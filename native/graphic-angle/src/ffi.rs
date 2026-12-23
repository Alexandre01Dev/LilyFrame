//! A C ABI (the Cargo feature `ffi`, off by default) for a program that is not LilyFrame's: Froglet's `extern`
//! (packages/graphic.angle) or a test in C. Built as a shared library by `cargo rustc --lib --crate-type cdylib
//! --features ffi` (packages/graphic.angle/build-native.sh). It opens the process's display and says what it is;
//! drawing goes through lilyframe-webgl's own ABI (packages/lilyframe.webgl), never through raw GL here, so a caller
//! never hands ANGLE a pointer or a name of its own.
//!
//! Every function catches a panic (answered as a failure) and takes ANGLE's turn (`take_turn`) before a context is
//! used. Strings are returned NUL-terminated, owned by the caller, freed with `ga_string_free`.

use crate::{Context, Display, Options};
use std::ffi::{CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

fn owned(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', " ")).map(CString::into_raw).unwrap_or(std::ptr::null_mut())
}

/// The process's display, opened at the first call (the path, `length` UTF-8 bytes at `path`, an absolute file or
/// folder to look in first; empty for the usual places): 0 when there is one, 1 when no library was found, 2 when one
/// was found and refused (an entry point missing, no display, an old EGL...), 3 for a path that is not UTF-8 or a panic.
/// Later calls answer as the first did, whatever their path.
///
/// # Safety
/// `path` points to `length` readable bytes (or `length` is 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ga_open(path: *const u8, length: usize) -> i32 {
    let given = if path.is_null() || length == 0 {
        None
    } else {
        // SAFETY: as the caller says.
        match std::str::from_utf8(unsafe { std::slice::from_raw_parts(path, length) }) {
            Ok(p) => Some(p.to_string()),
            Err(_) => return 3,
        }
    };
    catch_unwind(AssertUnwindSafe(|| match Display::shared(given.as_deref().map(Path::new)) {
        Ok(_) => 0,
        Err(crate::Error::NotFound(_)) => 1,
        Err(_) => 2,
    }))
    .unwrap_or(3)
}

/// The process's ANGLE as another library is handed it (packages/lilyframe.webgl's `lfw_use_angle`): one display, one
/// turn and one idea of the current context for both.
#[unsafe(no_mangle)]
pub extern "C" fn ga_owner() -> *const c_void {
    crate::owner()
}

/// What the display is ("ANGLE <EGL version> from <library>"), or why there is none; NULL only for a panic.
#[unsafe(no_mangle)]
pub extern "C" fn ga_describe() -> *mut c_char {
    catch_unwind(|| match Display::shared(None) {
        Ok(d) => owned(&format!("ANGLE {} from {}", d.version(), d.place().gles.display())),
        Err(e) => owned(&e.to_string()),
    })
    .unwrap_or(std::ptr::null_mut())
}

/// The renderer of a context of OpenGL ES `major` (2 or 3) made, asked and let go at once (GL_RENDERER: "ANGLE (Apple,
/// ANGLE Metal Renderer: Apple M1 Pro, ...)"); an empty string when no context could be made; NULL only for a panic.
#[unsafe(no_mangle)]
pub extern "C" fn ga_renderer(major: i64) -> *mut c_char {
    catch_unwind(|| {
        let Ok(d) = Display::shared(None) else { return owned("") };
        if !crate::take_turn(std::time::Duration::from_secs(5)) {
            return owned("");
        }
        let text = match Context::new(d, Options { major: major.clamp(2, 3) as u8, strict: true, robust: true }) {
            Ok(c) => c.string(0x1F01),
            Err(_) => String::new(),
        };
        crate::release_turn();
        owned(&text)
    })
    .unwrap_or(std::ptr::null_mut())
}

/// Frees a string this library returned (NULL is ignored).
///
/// # Safety
/// `s` is NULL or a string of this library's, not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ga_string_free(s: *mut c_char) {
    if !s.is_null() {
        // SAFETY: as the caller says (made by CString::into_raw).
        drop(unsafe { CString::from_raw(s) });
    }
}
