//! unbound-webview2: a WebView2 runtime whose web views are FrogLight windows.
//!
//! The WebView2 loader an app links (WebView2Loader, statically in wry and most apps) looks for a runtime, and takes
//! the folder WEBVIEW2_BROWSER_EXECUTABLE_FOLDER names first (backslashes only): it reads the ProductVersion of
//! `<folder>\EBWebView\x64\EmbeddedBrowserWebView.dll` (build.rs gives this DLL one), loads it and calls
//! `CreateWebViewEnvironmentWithOptionsInternal`. This DLL answers with its own environment (`com`), whose web views
//! are FrogLight processes set inside the app's window (`host`). The app is not rebuilt nor changed.
//!
//! What is answered and what is not: docs/webview2-runtime.md.
#![allow(non_snake_case)]

#[cfg(windows)]
mod com;
mod cookies;
mod disk;
#[cfg(windows)]
mod host;
mod link;
pub mod net;
mod scheme;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
mod exports {
    use std::ffi::c_void;

    use webview2_com_sys::Microsoft::Web::WebView2::Win32::{ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler, ICoreWebView2Environment};
    use windows::core::{Interface, HRESULT, PCWSTR};
    use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL, S_OK};

    /// What the loader calls: the environment, given to the app's handler. (`check_running`: whether a running browser
    /// of the same user data folder is to be joined; `runtime_type`: installed, fixed version or the folder's.)
    #[no_mangle]
    pub unsafe extern "system" fn CreateWebViewEnvironmentWithOptionsInternal(
        _check_running: u8,
        _runtime_type: i32,
        user_data: PCWSTR,
        _options: *mut c_void,
        handler: *mut c_void,
    ) -> HRESULT {
        crate::com::trace(|| format!("CreateWebViewEnvironmentWithOptionsInternal handler={handler:?}"));
        pin();
        let Some(handler) = ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler::from_raw_borrowed(&handler) else {
            return E_INVALIDARG;
        };
        let user_data = if user_data.is_null() { String::new() } else { user_data.to_string().unwrap_or_default() };
        let environment: ICoreWebView2Environment = crate::com::environment(user_data);
        crate::com::trace(|| "environment made, handler invoked".into());
        let result = handler.Invoke(S_OK, &environment);
        crate::com::trace(|| format!("handler answered {result:?}"));
        match result {
            Ok(()) => S_OK,
            Err(e) => e.code(),
        }
    }

    /// The loader's shared environment (a browser process shared between apps): not offered.
    #[no_mangle]
    pub unsafe extern "system" fn CreateSharedWebViewEnvironmentInternal(_a: usize, _b: usize, _c: usize, _d: usize, _e: usize) -> HRESULT {
        E_NOTIMPL
    }

    /// The loader frees the runtime's DLL as soon as `DllCanUnloadNow` succeeds, and S_FALSE succeeds: the app's
    /// objects (vtables, threads) would be unmapped under it. This DLL stays loaded until the process ends.
    #[no_mangle]
    pub unsafe extern "system" fn DllCanUnloadNow() -> HRESULT {
        pin();
        HRESULT(1)
    }

    fn pin() {
        use windows::Win32::System::LibraryLoader::{GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN};
        static PINNED: std::sync::Once = std::sync::Once::new();
        PINNED.call_once(|| unsafe {
            let mut module = Default::default();
            let here = pin as *const () as *const u16;
            if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, windows::core::PCWSTR(here), &mut module).is_err() {
                eprintln!("unbound-webview2: the runtime's DLL could not be kept loaded");
            }
        });
    }

    #[allow(dead_code)]
    fn _interface_is_used(e: &ICoreWebView2Environment) -> *mut c_void {
        e.as_raw()
    }
}
