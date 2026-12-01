//! The device a host tells through the C ABI (`lfh_set_device`, `lfh_set_safe_area`; docs/mobile.md): the pages it
//! compiles afterwards see it in their root's `data-platform` and `data-form-factor`, in `pointer` and `hover`, and in
//! `env(safe-area-inset-*)`. Its own test binary: the device is the process's, and other tests' pages must not see it.

#[path = "support/lfh.rs"]
mod lfh;

use std::ffi::CString;

use lfh::*;
use lilyframe_host::ffi::*;

const PAGE: &str = r#"<!doctype html><html><head><title>start</title>
<style>#s { position: absolute; padding-top: env(safe-area-inset-top, 3px); padding-left: env(safe-area-inset-left, 3px) }</style>
</head><body style="margin:0"><div id=s></div><script>
const r = document.documentElement, s = getComputedStyle(document.getElementById('s'));
document.title = [r.getAttribute('data-platform'), r.getAttribute('data-form-factor'),
  matchMedia('(pointer: coarse)').matches, matchMedia('(hover: none)').matches, s.paddingTop, s.paddingLeft].join(' ');
</script></body></html>"#;

#[test]
fn a_device_told_through_the_abi_reaches_the_pages_compiled_after() {
    // Names: case ignored, an unknown one refused with nothing changed.
    let bad = CString::new("amiga").unwrap();
    // SAFETY: C strings or NULL.
    assert_eq!(unsafe { lfh_set_device(bad.as_ptr(), std::ptr::null(), 1, 1) }, LFH_INVALID_ARGUMENT);
    assert!(!lilyframe_host::device::get().marks_root, "refused: nothing changed");
    let (Some(bridge), true) = (bridge(), fonts()) else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let (platform, form) = (CString::new("Android").unwrap(), CString::new("mobile").unwrap());
    // SAFETY: C strings.
    assert_eq!(unsafe { lfh_set_device(platform.as_ptr(), form.as_ptr(), 1, 1) }, LFH_OK);
    assert_eq!(lfh_set_safe_area(24.0, f64::NAN, 0.0, -5.0), LFH_OK);
    let dir = site("device", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "android mobile true true 24px 0px";
    assert_eq!(until_title(view, &host, want, 50), want);
    destroy(view);

    // A desktop with a mouse, its root unmarked: no attributes, a fine pointer, no insets.
    let desktop = CString::new("desktop").unwrap();
    // SAFETY: NULL keeps the platform; a C string.
    assert_eq!(unsafe { lfh_set_device(std::ptr::null(), desktop.as_ptr(), 0, 0) }, LFH_OK);
    assert_eq!(lfh_set_safe_area(0.0, 0.0, 0.0, 0.0), LFH_OK);
    let view = open(&dir, "index.html", Some(&bridge), "");
    let want = "false false 0px 0px"; // (document.title trims the empty attributes' spaces)
    assert_eq!(until_title(view, &host, want, 50), want);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
