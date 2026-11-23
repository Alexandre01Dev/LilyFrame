//! `dlopen` and `dlsym`, declared by hand, for the macOS and Linux backends (libSystem on macOS, libdl on Linux).

#![cfg_attr(not(any(target_os = "linux", target_os = "macos")), allow(dead_code))]

use std::ffi::{CString, c_char, c_void};

#[cfg_attr(target_os = "linux", link(name = "dl"))]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

const RTLD_NOW: i32 = 2;

/// The first of `names` that loads.
pub fn open(names: &[&str]) -> Result<*mut c_void, String> {
    for name in names {
        let c = CString::new(*name).unwrap();
        let handle = unsafe { dlopen(c.as_ptr(), RTLD_NOW) };
        if !handle.is_null() {
            return Ok(handle);
        }
    }
    Err(format!("{} is not installed", names[0]))
}

/// A symbol of `library`, or why not.
pub fn symbol(library: *mut c_void, name: &str) -> Result<*mut c_void, String> {
    let c = CString::new(name).unwrap();
    let f = unsafe { dlsym(library, c.as_ptr()) };
    if f.is_null() { Err(format!("{name} is missing")) } else { Ok(f) }
}
