//! What a hostile or careless host gives `lfh_set_device` and `lfh_set_safe_area` (ABI 3, docs/mobile.md): unknown
//! names, bytes that are not UTF-8, a megabyte of text, odd flags, insets that are negative, not finite or past any
//! screen. Each is refused with nothing changed, or brought to a value a page can lay out; nothing panics. Its own test
//! binary, one test: the device is the process's.

use std::ffi::CString;

use lilyframe_host::device::{self, MAX_INSET};
use lilyframe_host::ffi::*;

fn set_device(platform: Option<&[u8]>, form: Option<&[u8]>, touch: u32, marks_root: u32) -> u32 {
    let platform = platform.map(|b| CString::new(b).unwrap());
    let form = form.map(|b| CString::new(b).unwrap());
    let ptr = |c: &Option<CString>| c.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
    // SAFETY: C strings or NULL, alive for the call.
    unsafe { lfh_set_device(ptr(&platform), ptr(&form), touch, marks_root) }
}

#[test]
fn hostile_devices_and_insets_are_refused_or_brought_in() {
    // A known start.
    assert_eq!(set_device(Some(b"windows"), Some(b"desktop"), 0, 0), LFH_OK);
    let start = device::get();
    assert_eq!((start.platform, start.form_factor, start.touch, start.marks_root), ("windows", "desktop", false, false));

    // Unknown platform: refused, nothing changed (not even the flags).
    assert_eq!(set_device(Some(b"amiga"), Some(b"mobile"), 1, 1), LFH_INVALID_ARGUMENT);
    assert_eq!(device::get(), start);
    // A known platform with an unknown form factor: refused as a whole, the platform not half taken.
    assert_eq!(set_device(Some(b"android"), Some(b"watch"), 1, 1), LFH_INVALID_ARGUMENT);
    assert_eq!(device::get(), start);
    // Bytes that are not UTF-8, an empty name, a megabyte of a known name repeated: refused.
    assert_eq!(set_device(Some(&[0xff, 0xfe, b'a']), None, 1, 1), LFH_INVALID_ARGUMENT);
    assert_eq!(set_device(Some(b""), None, 1, 1), LFH_INVALID_ARGUMENT);
    let big = b"android".repeat(150_000);
    assert_eq!(set_device(Some(&big), None, 1, 1), LFH_INVALID_ARGUMENT);
    assert_eq!(set_device(None, Some(&big), 1, 1), LFH_INVALID_ARGUMENT);
    assert_eq!(device::get(), start);

    // Spaces and case are ignored, `phone` is `mobile`; any nonzero flag is true.
    assert_eq!(set_device(Some(b" Android "), Some(b"PHONE"), 2, u32::MAX), LFH_OK);
    let d = device::get();
    assert_eq!((d.platform, d.form_factor, d.touch, d.marks_root), ("android", "mobile", true, true));
    // NULL keeps a name; the flags are always the call's.
    assert_eq!(set_device(None, None, 0, 0), LFH_OK);
    let d = device::get();
    assert_eq!((d.platform, d.form_factor, d.touch, d.marks_root), ("android", "mobile", false, false));

    // Insets: negative and non-finite are 0; the budget itself is taken.
    assert_eq!(lfh_set_safe_area(-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY), LFH_OK);
    assert_eq!(device::get().safe_area, [0.0; 4]);
    assert_eq!(lfh_set_safe_area(24.0, 0.0, MAX_INSET, 48.0), LFH_OK);
    assert_eq!(device::get().safe_area, [24.0, 0.0, MAX_INSET, 48.0]);
    // Past the budget: refused, nothing changed, whichever side it is on.
    for bad in [MAX_INSET + 0.5, 1e308, f64::MAX] {
        assert_eq!(lfh_set_safe_area(bad, 0.0, 0.0, 0.0), LFH_INVALID_ARGUMENT, "{bad}");
        assert_eq!(lfh_set_safe_area(1.0, 1.0, 1.0, bad), LFH_INVALID_ARGUMENT, "{bad}");
        assert_eq!(device::get().safe_area, [24.0, 0.0, MAX_INSET, 48.0], "{bad}");
    }
    // The device the safe area belongs to is untouched by it.
    let d = device::get();
    assert_eq!((d.platform, d.form_factor), ("android", "mobile"));

    // Inside the crate, set_safe_area brings a large inset down rather than refusing it.
    assert!(device::set_safe_area([1e9, -3.0, f64::NAN, 5.0]));
    assert_eq!(device::get().safe_area, [MAX_INSET, 0.0, 0.0, 5.0]);
    assert!(!device::set_safe_area([1e9, -3.0, f64::NAN, 5.0]), "the same insets again: no change");
}
