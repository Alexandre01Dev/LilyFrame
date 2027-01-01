//! A library loaded by its absolute path, and its entry points by name.

use std::ffi::c_void;
use std::path::Path;

pub struct Lib(*mut c_void);

#[cfg(unix)]
impl Lib {
    pub fn open(path: &Path) -> Option<Lib> {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: a NUL-terminated absolute path (the caller checked it is absolute: no search by the loader).
        let h = unsafe { libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if h.is_null() { None } else { Some(Lib(h)) }
    }
    /// `name` ends with a NUL.
    pub fn sym(&self, name: &[u8]) -> *mut c_void {
        // SAFETY: a live handle and a NUL-terminated name.
        unsafe { libc::dlsym(self.0, name.as_ptr().cast()) }
    }
}

#[cfg(windows)]
impl Lib {
    pub fn open(path: &Path) -> Option<Lib> {
        use std::os::windows::ffi::OsStrExt;
        unsafe extern "system" {
            fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        }
        let w: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32: its own dependencies beside it or in
        // System32, never in the current folder.
        // SAFETY: a NUL-terminated absolute path.
        let h = unsafe { LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), 0x100 | 0x800) };
        if h.is_null() { None } else { Some(Lib(h)) }
    }
    /// The module, loaded for as long as this is.
    pub fn handle(&self) -> *mut c_void {
        self.0
    }
    pub fn sym(&self, name: &[u8]) -> *mut c_void {
        unsafe extern "system" {
            fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        }
        // SAFETY: a live module and a NUL-terminated name.
        unsafe { GetProcAddress(self.0, name.as_ptr()) }
    }
}

#[cfg(not(any(unix, windows)))]
impl Lib {
    pub fn open(_path: &Path) -> Option<Lib> {
        None
    }
    pub fn sym(&self, _name: &[u8]) -> *mut c_void {
        std::ptr::null_mut()
    }
}

/// An entry point table: every one found (WebKit's prefix first, then the usual one), or the first missing.
macro_rules! table {
    ($t:ident, $prefix:literal, $usual:literal, $($name:ident : fn($($a:ty),*) $(-> $r:ty)?;)*) => {
        pub struct $t { $(pub $name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl $t {
            pub(crate) fn load(lib: &super::dl::Lib) -> Result<$t, &'static str> {
                Ok($t { $($name: {
                    let mut p = lib.sym(concat!($prefix, stringify!($name), "\0").as_bytes());
                    if p.is_null() {
                        p = lib.sym(concat!($usual, stringify!($name), "\0").as_bytes());
                    }
                    if p.is_null() {
                        return Err(concat!($prefix, stringify!($name)));
                    }
                    // SAFETY: the library's entry point of this name, whose C signature this table states.
                    unsafe { std::mem::transmute::<*mut std::ffi::c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(p) }
                },)* })
            }
        }
    };
}
pub(crate) use table;
