//! `lfnet.h` (native/lilyframe-cronet/lfnet/lfnet.h), LilyFrame's C ABI over Chromium's `//net`: its types and the
//! functions the binding calls, resolved from the library at run time. Nothing links against it at build time.
//!
//! The list is also the contract of `testing`: the macro builds the table from the library's symbols, or from the
//! testing module's functions of the same names, so the stand-in cannot miss one. tests/abi.rs checks these types
//! against the header, compiled by the system's C compiler.
//!
//! There is no user agent anywhere in the ABI: each request carries the caller's own `User-Agent` header, or none.

#![allow(non_camel_case_types)]

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;

pub type P = *mut c_void;
pub type Str = *const c_char;

pub const LFNET_ABI_VERSION: u32 = 1;

pub const LFNET_OK: c_int = 0;
pub const LFNET_PENDING: c_int = 1;
pub const LFNET_CONNECTED: c_int = 2;
pub const LFNET_UPLOAD_PROGRESS: c_int = 3;
pub const LFNET_BUSY: c_int = 4;

pub const LFNET_WAIT_FOREVER: u32 = 0xFFFF_FFFF;

pub const LFNET_ENGINE_NO_HTTP2: u32 = 0x1;
pub const LFNET_ENGINE_NO_QUIC: u32 = 0x2;
pub const LFNET_ENGINE_NO_BROTLI: u32 = 0x4;
pub const LFNET_ENGINE_NO_ZSTD: u32 = 0x8;

pub const LFNET_PROXY_SYSTEM: u32 = 0;
pub const LFNET_PROXY_DIRECT: u32 = 1;
pub const LFNET_PROXY_FIXED: u32 = 2;
pub const LFNET_PROXY_PAC: u32 = 3;

pub const LFNET_CACHE_NONE: u32 = 0;
pub const LFNET_CACHE_MEMORY: u32 = 1;
pub const LFNET_CACHE_DISK: u32 = 2;

pub const LFNET_VIA_DIRECT: u8 = 0;
pub const LFNET_VIA_PROXY: u8 = 1;
pub const LFNET_VIA_CACHE: u8 = 2;
pub const LFNET_VIA_CACHE_FROM_PROXY: u8 = 3;

pub const LFNET_REQUEST_PAUSE_ON_CONNECT: u32 = 0x1;
pub const LFNET_REQUEST_BYPASS_CACHE: u32 = 0x2;

/// Opaque.
#[repr(C)]
pub struct lfnet_engine {
    _private: [u8; 0],
}

/// Opaque.
#[repr(C)]
pub struct lfnet_request {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct lfnet_engine_options {
    pub size: u32,
    pub flags: u32,
    pub proxy_mode: u32,
    pub cache_mode: u32,
    pub proxy_rules: Str,
    pub proxy_bypass: Str,
    pub pac_url: Str,
    pub storage_path: Str,
    pub cache_max_bytes: u64,
}

impl Default for lfnet_engine_options {
    /// Every default: Chromium's protocols and encodings, the system's proxy, no cache, no storage.
    fn default() -> Self {
        let null = std::ptr::null();
        lfnet_engine_options {
            size: size_of::<lfnet_engine_options>() as u32,
            flags: 0,
            proxy_mode: LFNET_PROXY_SYSTEM,
            cache_mode: LFNET_CACHE_NONE,
            proxy_rules: null,
            proxy_bypass: null,
            pac_url: null,
            storage_path: null,
            cache_max_bytes: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct lfnet_header {
    pub name: *const c_char,
    pub name_len: usize,
    pub value: *const c_char,
    pub value_len: usize,
}

pub type NotifyFn = unsafe extern "C" fn(P);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct lfnet_request_options {
    pub size: u32,
    pub flags: u32,
    pub url: Str,
    pub method: Str,
    pub headers: *const lfnet_header,
    pub header_count: usize,
    pub body: *const c_void,
    pub body_len: usize,
    pub notify: Option<NotifyFn>,
    pub notify_context: P,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct lfnet_endpoint {
    pub family: u8,
    pub via: u8,
    pub port: u16,
    pub address: [u8; 16],
}

impl lfnet_endpoint {
    pub fn socket_addr(&self) -> Option<std::net::SocketAddr> {
        let ip: std::net::IpAddr = match self.family {
            4 => std::net::Ipv4Addr::new(self.address[0], self.address[1], self.address[2], self.address[3]).into(),
            6 => std::net::Ipv6Addr::from(self.address).into(),
            _ => return None,
        };
        Some(std::net::SocketAddr::new(ip, self.port))
    }

    /// A direct connection to `addr` (LFNET_VIA_DIRECT).
    pub fn of(addr: std::net::SocketAddr) -> lfnet_endpoint {
        let mut e = lfnet_endpoint { port: addr.port(), ..Default::default() };
        match addr.ip() {
            std::net::IpAddr::V4(v4) => {
                e.family = 4;
                e.address[..4].copy_from_slice(&v4.octets());
            }
            std::net::IpAddr::V6(v6) => {
                e.family = 6;
                e.address = v6.octets();
            }
        }
        e
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct lfnet_bytes {
    pub data: *const c_char,
    pub len: usize,
}

impl lfnet_bytes {
    /// The bytes, or None for a null `data`.
    ///
    /// # Safety
    /// `data` is null or points to `len` bytes that stay valid while the result is used.
    pub unsafe fn get<'a>(&self) -> Option<&'a [u8]> {
        if self.data.is_null() {
            None
        } else {
            Some(unsafe { std::slice::from_raw_parts(self.data as *const u8, self.len) })
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct lfnet_head {
    pub status: i32,
    pub was_cached: i32,
    pub status_text: lfnet_bytes,
    pub url: lfnet_bytes,
    pub protocol: lfnet_bytes,
    pub location: lfnet_bytes,
    pub headers: *const lfnet_header,
    pub header_count: usize,
    pub remote: lfnet_endpoint,
}

macro_rules! lfnet_api {
    ($( fn $name:ident ( $($ty:ty),* ) $(-> $ret:ty)? ; )*) => {
        /// The functions, resolved once and kept for the life of the process.
        pub struct Api {
            $( pub $name: unsafe extern "C" fn($($ty),*) $(-> $ret)?, )*
        }

        /// The names the library must export.
        pub const NAMES: &[&str] = &[$(stringify!($name)),*];

        impl Api {
            fn resolve(lib: &Library) -> Result<Api, String> {
                Ok(Api {
                    $( $name: {
                        let f = lib.symbol(stringify!($name))?;
                        // SAFETY: the symbol is the function of that name in lfnet.h, with this signature.
                        unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($ty),*) $(-> $ret)?>(f) }
                    }, )*
                })
            }

            /// The same table over `testing`'s stand-in.
            pub(crate) fn testing_table() -> Api {
                Api { $( $name: crate::testing::$name, )* }
            }
        }
    };
}

lfnet_api! {
    fn lfnet_abi_version() -> u32;
    fn lfnet_chromium_version() -> Str;
    fn lfnet_error_name(c_int) -> Str;

    fn lfnet_engine_create(*const lfnet_engine_options, *mut *mut lfnet_engine, *mut c_char, usize) -> c_int;
    fn lfnet_engine_destroy(*mut lfnet_engine) -> c_int;

    fn lfnet_request_start(*mut lfnet_engine, *const lfnet_request_options, *mut *mut lfnet_request, *mut c_char, usize) -> c_int;
    fn lfnet_request_wait_head(*mut lfnet_request, u32) -> c_int;
    fn lfnet_request_endpoint(*mut lfnet_request, *mut lfnet_endpoint) -> c_int;
    fn lfnet_request_resume(*mut lfnet_request, c_int) -> c_int;
    fn lfnet_request_upload_progress(*mut lfnet_request, *mut u64, *mut u64) -> c_int;
    fn lfnet_request_head(*mut lfnet_request) -> *const lfnet_head;
    fn lfnet_request_read(*mut lfnet_request, *mut c_void, usize, *mut usize, u32) -> c_int;
    fn lfnet_request_buffered(*mut lfnet_request) -> usize;
    fn lfnet_request_cancel(*mut lfnet_request);
    fn lfnet_request_destroy(*mut lfnet_request);
}

/// Loads Chromium's library and resolves every function. The library is never unloaded (`Library` closes nothing
/// when dropped): the engine and its threads live as long as the process.
pub fn load(path: &Path) -> Result<&'static Api, String> {
    let lib = Library::open(path)?;
    let api = Api::resolve(&lib).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Box::leak(Box::new(api)))
}

/// A string the library returned: lossless for UTF-8, each byte as one character otherwise (Latin-1, as HTTP's
/// bytes).
///
/// # Safety
/// `s` is null or a NUL-terminated string that stays valid during the call.
pub unsafe fn string(s: Str) -> String {
    if s.is_null() {
        return String::new();
    }
    let bytes = unsafe { CStr::from_ptr(s) }.to_bytes();
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => latin1(bytes),
    }
}

/// UTF-8 when it is, each byte as one character otherwise.
pub fn text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => latin1(bytes),
    }
}

/// HTTP's bytes as characters U+0000 to U+00FF (fetch's byte strings).
pub fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

/// A header value as bytes: a byte string (every character up to U+00FF) gives its bytes, anything else its UTF-8.
pub fn byte_string(s: &str) -> Vec<u8> {
    if s.chars().all(|c| (c as u32) < 0x100) {
        s.chars().map(|c| c as u8).collect()
    } else {
        s.as_bytes().to_vec()
    }
}

/// A NUL-terminated copy, refusing an inner NUL (C strings cannot carry it).
pub fn c_string(bytes: Vec<u8>, what: &str) -> Result<CString, String> {
    CString::new(bytes).map_err(|_| format!("{what} contains a NUL character"))
}

/// What a library wrote into an error buffer, up to its NUL.
pub fn written(buffer: &[u8]) -> String {
    let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    text(&buffer[..end])
}

/// Chromium's shared library, opened once.
pub struct Library(P);

#[cfg(unix)]
mod dl {
    use std::ffi::{c_char, c_int, c_void};

    #[cfg_attr(target_os = "linux", link(name = "dl"))]
    unsafe extern "C" {
        pub fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        pub fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        pub fn dlerror() -> *mut c_char;
    }

    pub const RTLD_NOW: c_int = 2;
    #[cfg(target_vendor = "apple")]
    pub const RTLD_LOCAL: c_int = 4;
    #[cfg(not(target_vendor = "apple"))]
    pub const RTLD_LOCAL: c_int = 0;
}

#[cfg(windows)]
mod dl {
    use std::ffi::{c_char, c_void};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        pub fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
        pub fn GetLastError() -> u32;
    }

    /// The library's own folder is searched for its dependencies.
    pub const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x8;
}

impl Library {
    #[cfg(unix)]
    pub fn open(path: &Path) -> Result<Library, String> {
        use std::os::unix::ffi::OsStrExt;
        let name = c_string(path.as_os_str().as_bytes().to_vec(), "the library's path")?;
        let handle = unsafe { dl::dlopen(name.as_ptr(), dl::RTLD_NOW | dl::RTLD_LOCAL) };
        if handle.is_null() {
            let why = unsafe { dl::dlerror() };
            let why = if why.is_null() { "unknown error".to_string() } else { unsafe { string(why) } };
            return Err(format!("{}: cannot be loaded: {why}", path.display()));
        }
        Ok(Library(handle))
    }

    #[cfg(windows)]
    pub fn open(path: &Path) -> Result<Library, String> {
        use std::os::windows::ffi::OsStrExt;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = unsafe { dl::LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), dl::LOAD_WITH_ALTERED_SEARCH_PATH) };
        if handle.is_null() {
            return Err(format!("{}: cannot be loaded (Windows error {})", path.display(), unsafe { dl::GetLastError() }));
        }
        Ok(Library(handle))
    }

    fn symbol(&self, name: &str) -> Result<P, String> {
        let c = c_string(name.as_bytes().to_vec(), "a function's name")?;
        #[cfg(unix)]
        let f = unsafe { dl::dlsym(self.0, c.as_ptr()) };
        #[cfg(windows)]
        let f = unsafe { dl::GetProcAddress(self.0, c.as_ptr()) };
        if f.is_null() {
            return Err(format!("not LilyFrame's network library (lfnet.h): it has no function {name}"));
        }
        Ok(f)
    }
}
