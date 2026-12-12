//! The rest of what OBS imports (`obs-browser.dll`, `obs-browser-page.exe`), until the slices that do it: Windows
//! loads a DLL only if every function it imports is exported, so these answer "nothing" (null, 0) and say so in the
//! log. They make no browser, parse nothing and run no script: an app sees the call fail as CEF lets a call fail.
//! Each names the slice of docs/cef-runtime.md that will do it.

use crate::process::trace;
use std::ffi::c_void;

macro_rules! pending {
    ($slice:literal: $($name:ident -> $ret:ty = $value:expr;)*) => {
        $(
            #[no_mangle]
            pub extern "C" fn $name() -> $ret {
                trace(concat!(stringify!($name), ": not done yet (slice ", $slice, "), answered nothing"));
                $value
            }
        )*
    };
}

pending! { "3":
    cef_browser_host_create_browser_sync -> *mut c_void = std::ptr::null_mut();
    cef_request_context_create_context -> *mut c_void = std::ptr::null_mut();
}

pending! { "4":
    cef_register_scheme_handler_factory -> i32 = 0;
    cef_clear_scheme_handler_factories -> i32 = 0;
    cef_stream_reader_create_for_file -> *mut c_void = std::ptr::null_mut();
    cef_get_mime_type -> *mut c_void = std::ptr::null_mut();
    cef_parse_url -> i32 = 0;
    cef_parse_json -> *mut c_void = std::ptr::null_mut();
    cef_base64encode -> *mut c_void = std::ptr::null_mut();
    cef_uriencode -> *mut c_void = std::ptr::null_mut();
    cef_uridecode -> *mut c_void = std::ptr::null_mut();
}

pending! { "5":
    cef_process_message_create -> *mut c_void = std::ptr::null_mut();
    cef_v8context_get_current_context -> *mut c_void = std::ptr::null_mut();
    cef_v8value_create_array -> *mut c_void = std::ptr::null_mut();
    cef_v8value_create_bool -> *mut c_void = std::ptr::null_mut();
    cef_v8value_create_double -> *mut c_void = std::ptr::null_mut();
    cef_v8value_create_function -> *mut c_void = std::ptr::null_mut();
    cef_v8value_create_int -> *mut c_void = std::ptr::null_mut();
    cef_v8value_create_null -> *mut c_void = std::ptr::null_mut();
    cef_v8value_create_object -> *mut c_void = std::ptr::null_mut();
    cef_v8value_create_string -> *mut c_void = std::ptr::null_mut();
}
