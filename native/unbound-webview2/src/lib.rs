//! Probe: the WebView2 loader's entry points, logged.
#![allow(non_snake_case)]
use std::ffi::c_void;
use std::io::Write;

type Hresult = i32;
const E_NOTIMPL: Hresult = 0x8000_4001u32 as i32;

fn log(line: &str) {
    let path = std::env::var("UNBOUND_WEBVIEW2_LOG").unwrap_or_else(|_| {
        std::env::temp_dir().join("unbound-webview2.log").to_string_lossy().into_owned()
    });
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {}", std::process::id(), line);
    }
}

unsafe fn wide(p: *const u16) -> String {
    if p.is_null() {
        return "<null>".into();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

#[repr(C)]
struct HandlerVtbl {
    query_interface: usize,
    add_ref: usize,
    release: usize,
    invoke: unsafe extern "system" fn(*mut c_void, Hresult, *mut c_void) -> Hresult,
}

unsafe fn fail(handler: *mut c_void) -> Hresult {
    if !handler.is_null() {
        let vtbl = *(handler as *const *const HandlerVtbl);
        ((*vtbl).invoke)(handler, E_NOTIMPL, std::ptr::null_mut());
    }
    E_NOTIMPL
}

#[no_mangle]
pub unsafe extern "system" fn CreateWebViewEnvironmentWithOptionsInternal(
    check_running: i32,
    runtime_type: i32,
    user_data: *const u16,
    options: *mut c_void,
    handler: *mut c_void,
) -> Hresult {
    log(&format!(
        "CreateWebViewEnvironmentWithOptionsInternal check={check_running} type={runtime_type} data={} options={options:?}",
        wide(user_data)
    ));
    fail(handler)
}

#[no_mangle]
pub unsafe extern "system" fn CreateSharedWebViewEnvironmentInternal(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
) -> Hresult {
    log(&format!("CreateSharedWebViewEnvironmentInternal {a:x} {b:x} {c:x} {d:x} {e:x}"));
    E_NOTIMPL
}

#[no_mangle]
pub unsafe extern "system" fn DllCanUnloadNow() -> Hresult {
    1
}
