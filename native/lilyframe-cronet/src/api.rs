//! Cronet's C API (`cronet.idl_c.h`, the same from Chromium 119 to 145): the functions the binding calls, resolved
//! from Chromium's library at run time. Nothing links against it at build time.
//!
//! The list is also the contract of `testing`: the macro builds the table from the library's symbols, or from the
//! testing module's functions of the same names, so the stand-in cannot miss one.
//!
//! Absent on purpose: `Cronet_EngineParams_user_agent_set`. The engine never chooses a user agent; each request
//! carries the caller's own `User-Agent` header, or none.

#![allow(non_snake_case)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;

/// Every Cronet object is an opaque pointer.
pub type P = *mut c_void;
/// Cronet's strings: UTF-8 (or bytes), NUL-terminated, owned by the object that returned them.
pub type Str = *const c_char;

pub type ExecuteFn = unsafe extern "C" fn(P, P);
pub type OnRedirectFn = unsafe extern "C" fn(P, P, P, Str);
pub type OnStartedFn = unsafe extern "C" fn(P, P, P);
pub type OnReadFn = unsafe extern "C" fn(P, P, P, P, u64);
pub type OnSucceededFn = unsafe extern "C" fn(P, P, P);
pub type OnFailedFn = unsafe extern "C" fn(P, P, P, P);
pub type OnCanceledFn = unsafe extern "C" fn(P, P, P);
pub type GetLengthFn = unsafe extern "C" fn(P) -> i64;
pub type UploadReadFn = unsafe extern "C" fn(P, P, P);
pub type RewindFn = unsafe extern "C" fn(P, P);
pub type CloseFn = unsafe extern "C" fn(P);

macro_rules! cronet_api {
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
                        // SAFETY: the symbol is the function of that name in Cronet's C API, with this signature.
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

cronet_api! {
    fn Cronet_Buffer_Create() -> P;
    fn Cronet_Buffer_Destroy(P);
    fn Cronet_Buffer_InitWithAlloc(P, u64);
    fn Cronet_Buffer_GetSize(P) -> u64;
    fn Cronet_Buffer_GetData(P) -> P;

    fn Cronet_Runnable_Run(P);
    fn Cronet_Runnable_Destroy(P);

    fn Cronet_Executor_CreateWith(ExecuteFn) -> P;
    fn Cronet_Executor_Destroy(P);
    fn Cronet_Executor_SetClientContext(P, P);
    fn Cronet_Executor_GetClientContext(P) -> P;

    fn Cronet_Engine_Create() -> P;
    fn Cronet_Engine_Destroy(P);
    fn Cronet_Engine_StartWithParams(P, P) -> i32;
    fn Cronet_Engine_GetVersionString(P) -> Str;

    fn Cronet_EngineParams_Create() -> P;
    fn Cronet_EngineParams_Destroy(P);
    fn Cronet_EngineParams_enable_check_result_set(P, bool);
    fn Cronet_EngineParams_enable_quic_set(P, bool);
    fn Cronet_EngineParams_enable_http2_set(P, bool);
    fn Cronet_EngineParams_enable_brotli_set(P, bool);
    fn Cronet_EngineParams_http_cache_mode_set(P, i32);

    fn Cronet_UrlRequest_Create() -> P;
    fn Cronet_UrlRequest_Destroy(P);
    fn Cronet_UrlRequest_InitWithParams(P, P, Str, P, P, P) -> i32;
    fn Cronet_UrlRequest_Start(P) -> i32;
    fn Cronet_UrlRequest_Read(P, P) -> i32;
    fn Cronet_UrlRequest_Cancel(P);

    fn Cronet_UrlRequestParams_Create() -> P;
    fn Cronet_UrlRequestParams_Destroy(P);
    fn Cronet_UrlRequestParams_http_method_set(P, Str);
    fn Cronet_UrlRequestParams_request_headers_add(P, P);
    fn Cronet_UrlRequestParams_disable_cache_set(P, bool);
    fn Cronet_UrlRequestParams_upload_data_provider_set(P, P);
    fn Cronet_UrlRequestParams_upload_data_provider_executor_set(P, P);

    fn Cronet_HttpHeader_Create() -> P;
    fn Cronet_HttpHeader_Destroy(P);
    fn Cronet_HttpHeader_name_set(P, Str);
    fn Cronet_HttpHeader_value_set(P, Str);
    fn Cronet_HttpHeader_name_get(P) -> Str;
    fn Cronet_HttpHeader_value_get(P) -> Str;

    fn Cronet_UrlRequestCallback_CreateWith(OnRedirectFn, OnStartedFn, OnReadFn, OnSucceededFn, OnFailedFn, OnCanceledFn) -> P;
    fn Cronet_UrlRequestCallback_Destroy(P);
    fn Cronet_UrlRequestCallback_SetClientContext(P, P);
    fn Cronet_UrlRequestCallback_GetClientContext(P) -> P;

    fn Cronet_UrlResponseInfo_url_get(P) -> Str;
    fn Cronet_UrlResponseInfo_http_status_code_get(P) -> i32;
    fn Cronet_UrlResponseInfo_http_status_text_get(P) -> Str;
    fn Cronet_UrlResponseInfo_all_headers_list_size(P) -> u32;
    fn Cronet_UrlResponseInfo_all_headers_list_at(P, u32) -> P;
    fn Cronet_UrlResponseInfo_was_cached_get(P) -> bool;
    fn Cronet_UrlResponseInfo_negotiated_protocol_get(P) -> Str;

    fn Cronet_Error_error_code_get(P) -> i32;
    fn Cronet_Error_message_get(P) -> Str;
    fn Cronet_Error_internal_error_code_get(P) -> i32;

    fn Cronet_UploadDataProvider_CreateWith(GetLengthFn, UploadReadFn, RewindFn, CloseFn) -> P;
    fn Cronet_UploadDataProvider_Destroy(P);
    fn Cronet_UploadDataProvider_SetClientContext(P, P);
    fn Cronet_UploadDataProvider_GetClientContext(P) -> P;

    fn Cronet_UploadDataSink_OnReadSucceeded(P, u64, bool);
    fn Cronet_UploadDataSink_OnReadError(P, Str);
    fn Cronet_UploadDataSink_OnRewindSucceeded(P);
    fn Cronet_UploadDataSink_OnRewindError(P, Str);
}

/// Loads Chromium's library and resolves every function. The library is never unloaded: the engine and its threads
/// live as long as the process.
pub fn load(path: &Path) -> Result<&'static Api, String> {
    let lib = Library::open(path)?;
    let api = Api::resolve(&lib).map_err(|e| format!("{}: {e}", path.display()))?;
    std::mem::forget(lib);
    Ok(Box::leak(Box::new(api)))
}

/// A string Cronet returned: lossless for UTF-8, each byte as one character otherwise (Latin-1, as HTTP's bytes).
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
            return Err(format!("not Cronet's C API: the library has no function {name}"));
        }
        Ok(f)
    }
}
