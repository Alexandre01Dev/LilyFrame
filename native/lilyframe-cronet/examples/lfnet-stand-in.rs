//! `liblfnet_stand_in`: `testing`'s stand-in as a shared library exporting `lfnet.h`'s functions, plain HTTP/1.1, no
//! Chromium. For consumers' tests in C (tests/abi.rs) and other languages (FrogEngine's P/Invoke), and for
//! `Engine::open`'s path through `dlopen`. Never shipped: the package carries Chromium's library.

use std::ffi::{c_char, c_int, c_void};

use lilyframe_cronet::api::{lfnet_endpoint, lfnet_engine, lfnet_engine_options, lfnet_head, lfnet_request, lfnet_request_options};
use lilyframe_cronet::testing as t;

macro_rules! export {
    ($( fn $name:ident ( $($arg:ident : $ty:ty),* ) $(-> $ret:ty)? ; )*) => {
        $(
            /// # Safety
            /// As `lfnet.h` states for this function.
            #[unsafe(no_mangle)]
            pub unsafe extern "C" fn $name($($arg: $ty),*) $(-> $ret)? {
                unsafe { t::$name($($arg),*) }
            }
        )*
    };
}

export! {
    fn lfnet_abi_version() -> u32;
    fn lfnet_chromium_version() -> *const c_char;
    fn lfnet_error_name(net: c_int) -> *const c_char;
    fn lfnet_engine_create(options: *const lfnet_engine_options, engine: *mut *mut lfnet_engine, error: *mut c_char, capacity: usize) -> c_int;
    fn lfnet_engine_destroy(engine: *mut lfnet_engine) -> c_int;
    fn lfnet_request_start(engine: *mut lfnet_engine, options: *const lfnet_request_options, request: *mut *mut lfnet_request, error: *mut c_char, capacity: usize) -> c_int;
    fn lfnet_request_wait_head(request: *mut lfnet_request, timeout_ms: u32) -> c_int;
    fn lfnet_request_endpoint(request: *mut lfnet_request, endpoint: *mut lfnet_endpoint) -> c_int;
    fn lfnet_request_resume(request: *mut lfnet_request, result: c_int) -> c_int;
    fn lfnet_request_upload_progress(request: *mut lfnet_request, sent: *mut u64, total: *mut u64) -> c_int;
    fn lfnet_request_head(request: *mut lfnet_request) -> *const lfnet_head;
    fn lfnet_request_read(request: *mut lfnet_request, buffer: *mut c_void, capacity: usize, got: *mut usize, timeout_ms: u32) -> c_int;
    fn lfnet_request_buffered(request: *mut lfnet_request) -> usize;
    fn lfnet_request_cancel(request: *mut lfnet_request);
    fn lfnet_request_destroy(request: *mut lfnet_request);
}
