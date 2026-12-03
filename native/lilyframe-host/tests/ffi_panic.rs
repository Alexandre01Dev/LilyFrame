//! No panic crosses the C ABI (H1 of the security audit of 2026-11-25), shown by a panic that really happens: a test
//! arms `ffi::fault`, the next export reaches it where it does its work (a view's contents, or the start of the work
//! of an export that has no view) and panics there. Each export must give back its empty value (LFH_PANIC for a
//! status; 0, NULL, a wake of -1 for the others), the process must go on, and the view takes no more calls but its
//! destroy (LFH_POISONED). `ffi_guard.rs` reads the source for `guard(`; an export that guards part of its work and
//! leaves the rest outside passes it (the audit's mutant MH3b, the wake of `lfh_view_animating` computed outside):
//! here that export would unwind out of an `extern "C"` function and abort the test.

#[path = "support/lfh.rs"]
mod lfh;

use std::ffi::{CString, c_char};

use lfh::*;
use lilyframe_host::ffi::*;

const PAGE: &str = r#"<!doctype html><html><head><title>a page</title></head><body style="margin:0"><p>some text</p></body></html>"#;

/// A view of the page with a frame drawn (its lists made).
fn drawn(dir: &std::path::Path, host: &LfhHost) -> *mut LfhView {
    let view = open(dir, "index.html", None, "");
    frames(view, host, 1);
    view
}

/// After a panic in a call on it: the view answers LFH_POISONED, and is destroyed as any other.
fn poisoned_then_destroyed(view: *mut LfhView, name: &str) {
    let mut out = LfhViewInfo::default();
    // SAFETY: a live view, a writable output.
    assert_eq!(unsafe { lfh_view_info(view, &mut out) }, LFH_POISONED, "{name}: the view after the panic");
    destroy(view);
}

#[test]
fn a_panic_in_any_exports_work_stays_inside_it() {
    if !fonts() {
        return;
    }
    let dir = site("ffi-panic", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let buffer = |f: unsafe extern "C" fn(*mut LfhView, *mut c_char, u32, *mut u32) -> u32, view: *mut LfhView| {
        let (mut bytes, mut length) = (vec![0u8; 64], 7u32);
        // SAFETY: a live view, a buffer of its capacity.
        unsafe { f(view, bytes.as_mut_ptr().cast(), 64, &mut length) }
    };
    unsafe extern "C" fn title_of(view: *mut LfhView, buffer: *mut c_char, capacity: u32, length: *mut u32) -> u32 {
        // SAFETY: the caller's.
        unsafe { lfh_view_title(view, buffer, capacity, length) }
    }
    let (folder, page) = (CString::new(plain(&dir)).unwrap(), CString::new("index.html").unwrap());
    // Every export on a view: a status is LFH_PANIC.
    type Status = Box<dyn Fn(*mut LfhView, &LfhHost) -> u32>;
    let statuses: Vec<(&str, Status)> = vec![
        // (H4.4's: the frame in one call, the batch of input, and what a host sets on its view.)
        ("lfh_view_render", Box::new(|v, h| unsafe { lfh_view_render(v, h, 0.0, 0.0, 400.0, 300.0, 1.0, &mut LfhFrame::default()) })),
        ("lfh_view_events", Box::new(|v, h| unsafe { lfh_view_events(v, h, std::ptr::null(), 0, std::ptr::null_mut()) })),
        ("lfh_view_forget_glyphs", Box::new(|v, _| unsafe { lfh_view_forget_glyphs(v) })),
        // (H4.5's: how much a pinch magnifies the view.)
        ("lfh_view_pinch", Box::new(|v, _| unsafe { lfh_view_pinch(v, [0f32; 3].as_mut_ptr()) })),
        ("lfh_view_set_virtual_clock", Box::new(|v, _| unsafe { lfh_view_set_virtual_clock(v, 1) })),
        ("lfh_view_set_site", Box::new(move |v, _| unsafe { lfh_view_set_site(v, folder.as_ptr(), page.as_ptr()) })),
        ("lfh_view_info", Box::new(|v, _| unsafe { lfh_view_info(v, &mut LfhViewInfo::default()) })),
        ("lfh_view_frame", Box::new(|v, h| unsafe { lfh_view_frame(v, h, 0.0, 0.0, 400.0, 300.0, 1.0, &mut 0, &mut 0) })),
        ("lfh_view_frame_info", Box::new(|v, _| unsafe { lfh_view_frame_info(v, &mut LfhFrameInfo::default()) })),
        ("lfh_view_pointer", Box::new(|v, h| unsafe { lfh_view_pointer(v, h, 1, 10.0, 10.0, 0, 0.0, 0) })),
        ("lfh_view_key", Box::new(|v, h| unsafe { lfh_view_key(v, h, 65, 1, 0, 'a' as u32, &mut 0) })),
        ("lfh_view_text", Box::new(|v, h| unsafe { lfh_view_text(v, h, 'a' as u32) })),
        ("lfh_view_set_color_scheme", Box::new(|v, h| unsafe { lfh_view_set_color_scheme(v, h, 1) })),
        ("lfh_view_take_navigation", Box::new(move |v, _| buffer(lfh_view_take_navigation, v))),
        ("lfh_view_take_opened", Box::new(move |v, _| buffer(lfh_view_take_opened, v))),
        ("lfh_view_title", Box::new(move |v, _| buffer(title_of, v))),
        ("lfh_view_app", Box::new(|v, _| unsafe { lfh_view_app(v, &mut LfhAppInfo::default()) })),
        ("lfh_view_title_regions", Box::new(|v, _| unsafe { lfh_view_title_regions(v, [LfhTitleRegion::default(); 4].as_mut_ptr(), 4, &mut 0) })),
        (
            "lfh_view_set_window",
            Box::new(|v, h| unsafe {
                let state = LfhWindowState { size: size_of::<LfhWindowState>() as u32, ..LfhWindowState::default() };
                lfh_view_set_window(v, h, &state)
            }),
        ),
    ];
    for (name, call) in &statuses {
        let view = drawn(&dir, &host);
        fault::arm();
        let status = call(view, &host);
        assert!(!fault::armed(), "{name} reached no fault point: its work is not where the test can panic");
        assert_eq!(status, LFH_PANIC, "{name}");
        poisoned_then_destroyed(view, name);
    }
    // Those that give a pointer: NULL.
    type Pointer = Box<dyn Fn(*const LfhView) -> bool>;
    let pointers: Vec<(&str, Pointer)> = vec![
        ("lfh_view_matrices", Box::new(|v| unsafe { lfh_view_matrices(v) }.is_null())),
        ("lfh_view_filters", Box::new(|v| unsafe { lfh_view_filters(v) }.is_null())),
        ("lfh_view_filter_ops", Box::new(|v| unsafe { lfh_view_filter_ops(v) }.is_null())),
        ("lfh_view_items", Box::new(|v| unsafe { lfh_view_items(v) }.is_null())),
        ("lfh_view_clips", Box::new(|v| unsafe { lfh_view_clips(v) }.is_null())),
    ];
    for (name, call) in &pointers {
        let view = drawn(&dir, &host);
        // (Not NULL before: the page draws items in a clip.)
        if matches!(*name, "lfh_view_items" | "lfh_view_clips") {
            assert!(!call(view), "{name} before the panic");
        }
        fault::arm();
        let null = call(view);
        assert!(!fault::armed(), "{name} reached no fault point");
        assert!(null, "{name}");
        poisoned_then_destroyed(view, name);
    }
    // The cursor, the scroll offset (and its setter, which gives nothing): 0.
    let view = drawn(&dir, &host);
    fault::arm();
    // SAFETY: a live view.
    assert_eq!(unsafe { lfh_view_cursor(view) }, 0);
    assert!(!fault::armed());
    poisoned_then_destroyed(view, "lfh_view_cursor");
    let view = drawn(&dir, &host);
    fault::arm();
    // SAFETY: a live view.
    assert_eq!(unsafe { lfh_view_scroll_y(view) }, 0.0);
    assert!(!fault::armed());
    poisoned_then_destroyed(view, "lfh_view_scroll_y");
    let view = drawn(&dir, &host);
    fault::arm();
    // SAFETY: a live view.
    unsafe { lfh_view_set_scroll_y(view, 10.0) };
    assert!(!fault::armed());
    poisoned_then_destroyed(view, "lfh_view_set_scroll_y");
    // lfh_view_animating, where the audit's H1 aborted the host: not animating, and a wake of never, written.
    let view = drawn(&dir, &host);
    let mut wake = 5.0f64;
    fault::arm();
    // SAFETY: a live view, a writable wake.
    assert_eq!(unsafe { lfh_view_animating(view, &mut wake) }, 0);
    assert!(!fault::armed());
    assert_eq!(wake, -1.0);
    poisoned_then_destroyed(view, "lfh_view_animating");
    // The exports that have no view yet, or free one: LFH_PANIC, nothing opened, nothing installed, nothing freed.
    let options = Options::new(&plain(&dir), "index.html", None, "");
    fault::arm();
    let (status, opened) = options.open();
    assert!(!fault::armed());
    assert_eq!((status, opened.is_null()), (LFH_PANIC, true), "lfh_view_open_site");
    let path = CString::new(plain(&dir.join("missing.lfb"))).unwrap();
    let mut out = std::ptr::null_mut();
    fault::arm();
    // SAFETY: a C string, a writable output.
    assert_eq!(unsafe { lfh_view_open(HOST_ABI_VERSION, path.as_ptr(), &mut out) }, LFH_PANIC);
    assert!(!fault::armed() && out.is_null());
    fault::arm();
    // SAFETY: the table is not read: the panic comes first.
    assert_eq!(unsafe { lfh_install_engine(HOST_ABI_VERSION, std::ptr::null()) }, LFH_PANIC);
    assert!(!fault::armed());
    fault::arm();
    assert_eq!(lfh_set_color_scheme(0), LFH_PANIC);
    assert!(!fault::armed());
    fault::arm();
    // SAFETY: NULL names keep the current ones.
    assert_eq!(unsafe { lfh_set_device(std::ptr::null(), std::ptr::null(), 0, 0) }, LFH_PANIC);
    assert!(!fault::armed());
    fault::arm();
    assert_eq!(lfh_set_safe_area(0.0, 0.0, 0.0, 0.0), LFH_PANIC);
    assert!(!fault::armed());
    fault::arm();
    assert_eq!(lfh_set_memory_budget(0), LFH_PANIC);
    assert!(!fault::armed());
    fault::arm();
    assert_eq!(lfh_memory_govern(), LFH_PANIC);
    assert!(!fault::armed());
    fault::arm();
    // SAFETY: the panic comes first: nothing is read.
    assert_eq!(unsafe { lfh_memory_stats(std::ptr::null_mut()) }, LFH_PANIC);
    assert!(!fault::armed());
    let view = drawn(&dir, &host);
    fault::arm();
    // SAFETY: a live view.
    assert_eq!(unsafe { lfh_view_destroy(view) }, LFH_PANIC);
    assert!(!fault::armed());
    // (Not freed by the call that panicked: it still answers, and is destroyed now.)
    assert_eq!(info(view).flags & LFH_VIEW_SITE, LFH_VIEW_SITE);
    destroy(view);
    // The process goes on: a view opens, draws and answers as before.
    let view = drawn(&dir, &host);
    let i = info(view);
    assert!(i.node_count > 3 && i.frames >= 1, "{i:?}");
    let mut wake = 5.0f64;
    // SAFETY: a live view, a writable wake.
    assert_eq!(unsafe { lfh_view_animating(view, &mut wake) }, 0);
    assert!(wake < 0.0);
    // And a view that is none: 0, a wake of never.
    let mut wake = 5.0f64;
    // SAFETY: NULL is refused.
    assert_eq!(unsafe { lfh_view_animating(std::ptr::null(), &mut wake) }, 0);
    assert_eq!(wake, -1.0);
    destroy(view);
    let _ = std::fs::remove_dir_all(&dir);
}
