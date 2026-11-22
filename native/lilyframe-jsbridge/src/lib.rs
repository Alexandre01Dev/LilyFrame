//! LilyFrame's JS bridge: QuickJS (quickjs-ng 0.18.0, compiled in by build.rs) and an emulated DOM (`dom.js`, embedded),
//! behind the C ABI of `include/lilyframe_jsbridge.h`. The engine's side is C (`lilyjs.c`); this crate exports it under
//! the `lfjs_` names and installs the DOM, so any host (FrogEngine's C# host, FrogLight without .NET, a C program) loads
//! one library. See `include/lilyframe_jsbridge.h` for the protocol.

use std::ffi::{c_char, c_int, c_void};

/// One isolated world (lilyjs.c's `lilyjs`).
#[repr(C)]
pub struct Lfjs {
    _private: [u8; 0],
}

/// The host's side of `__lily_host(op, arg)`.
pub type LfjsHost =
    Option<unsafe extern "C" fn(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int>;

pub const LFJS_ABI_VERSION: u32 = 1;
pub const LFJS_OK: c_int = 0;
pub const LFJS_EXCEPTION: c_int = 1;
pub const LFJS_INTERRUPTED: c_int = 2;
pub const LFJS_NO_FUNCTION: c_int = 3;
pub const LFJS_DOM: u32 = 1;

/// The emulated DOM, run first in a world created with `LFJS_DOM`.
pub static DOM_SOURCE: &str = concat!(include_str!("dom.js"), "\0");

unsafe extern "C" {
    fn lilyjs_engine_version() -> *const c_char;
    fn lilyjs_new(host: LfjsHost, user: *mut c_void, memory_limit: usize, stack_size: usize) -> *mut Lfjs;
    fn lilyjs_free(js: *mut Lfjs);
    fn lilyjs_set_budget(js: *mut Lfjs, milliseconds: u32);
    fn lilyjs_eval(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int;
    fn lilyjs_call(js: *mut Lfjs, name: *const c_char, arg: *const c_char, length: usize) -> c_int;
    fn lilyjs_run_jobs(js: *mut Lfjs) -> c_int;
    fn lilyjs_text(js: *mut Lfjs, length: *mut usize) -> *const c_char;
    fn lilyjs_error(js: *mut Lfjs, length: *mut usize) -> *const c_char;
    fn lilyjs_result(js: *mut Lfjs, text: *const c_char, length: usize);
    fn lilyjs_memory_used(js: *mut Lfjs) -> usize;
}

#[unsafe(no_mangle)]
pub extern "C" fn lfjs_abi_version() -> u32 {
    LFJS_ABI_VERSION
}

#[unsafe(no_mangle)]
pub extern "C" fn lfjs_engine_version() -> *const c_char {
    unsafe { lilyjs_engine_version() }
}

/// A new world; with `LFJS_DOM` the emulated DOM is installed first (null when either fails).
///
/// # Safety
/// `host` must stay callable, with `user`, for the world's life.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_new(host: LfjsHost, user: *mut c_void, memory_limit: usize, stack_size: usize, flags: u32) -> *mut Lfjs {
    unsafe {
        let js = lilyjs_new(host, user, memory_limit, stack_size);
        if js.is_null() || flags & LFJS_DOM == 0 {
            return js;
        }
        let name = c"lily-dom.js";
        let status = lilyjs_eval(js, DOM_SOURCE.as_ptr().cast(), DOM_SOURCE.len() - 1, name.as_ptr(), 0);
        if status != LFJS_OK {
            lilyjs_free(js);
            return std::ptr::null_mut();
        }
        js
    }
}

/// # Safety
/// `js` comes from `lfjs_new` and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_free(js: *mut Lfjs) {
    unsafe { lilyjs_free(js) }
}

/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_set_budget(js: *mut Lfjs, milliseconds: u32) {
    unsafe { lilyjs_set_budget(js, milliseconds) }
}

/// # Safety
/// `js` is a live world; `code` has `length` bytes; `filename` is null or NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_eval(js: *mut Lfjs, code: *const c_char, length: usize, filename: *const c_char, module: c_int) -> c_int {
    unsafe { lilyjs_eval(js, code, length, filename, module) }
}

/// # Safety
/// `js` is a live world; `name` is NUL-terminated; `arg` has `length` bytes (or is null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_call(js: *mut Lfjs, name: *const c_char, arg: *const c_char, length: usize) -> c_int {
    unsafe { lilyjs_call(js, name, arg, length) }
}

/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_run_jobs(js: *mut Lfjs) -> c_int {
    unsafe { lilyjs_run_jobs(js) }
}

/// # Safety
/// `js` is a live world; `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_text(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    unsafe { lilyjs_text(js, length) }
}

/// # Safety
/// `js` is a live world; `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_error(js: *mut Lfjs, length: *mut usize) -> *const c_char {
    unsafe { lilyjs_error(js, length) }
}

/// # Safety
/// `js` is a live world inside a host call; `text` has `length` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_result(js: *mut Lfjs, text: *const c_char, length: usize) {
    unsafe { lilyjs_result(js, text, length) }
}

/// # Safety
/// `js` is a live world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_memory_used(js: *mut Lfjs) -> usize {
    unsafe { lilyjs_memory_used(js) }
}

/// # Safety
/// `length` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfjs_dom_source(length: *mut usize) -> *const c_char {
    if !length.is_null() {
        unsafe { *length = DOM_SOURCE.len() - 1 };
    }
    DOM_SOURCE.as_ptr().cast()
}

#[cfg(test)]
mod tests;
