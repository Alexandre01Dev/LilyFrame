//! A page deeper than the core takes (`LF_UI_MAX_DEPTH`, 128 levels) and a box past its geometry (3e9 px), opened from
//! their folder and through the C ABI: a status, never a panic (the deep page refused on main, flattened to the core's
//! depth by lily/depth-bounds; the wide box refused); one within the limits opens and draws.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

fn nested(levels: usize) -> String {
    format!("<!doctype html><html><body>{}deep{}</body></html>", "<div>".repeat(levels), "</div>".repeat(levels))
}

#[test]
fn a_page_deeper_than_the_core_takes_or_a_box_it_refuses_panics_nothing() {
    // On a stack as large as FrogLight's main thread has (64 MB, its build.rs) and as a host of the C ABI gives its
    // thread: the compiler on main still recurses a frame or more an element (it overflows 1 MB from some 80 levels;
    // lily/depth-bounds bounds it).
    std::thread::Builder::new().stack_size(64 << 20).spawn(deep_page).unwrap().join().unwrap();
}

fn deep_page() {
    if !fonts() {
        return;
    }
    let wide = "<!doctype html><html><body><div style='width: 3000000000px'>wide</div></body></html>";
    let dir = site("depth", &[("deep.html", &nested(200)), ("shallow.html", &nested(100)), ("wide.html", wide)]);
    let folder = plain(&dir);
    let host = LfhHost::new();
    // Within the limit: it opens and draws.
    let view = open(&dir, "shallow.html", None, "");
    frames(view, &host, 2);
    destroy(view);
    // Past the core's depth (refused on main, flattened to it by lily/depth-bounds) and a box past the core's geometry
    // (3e9 px wide: its GeometryLimit), through the ABI: a status, never a panic; the view, when it opened, still answers.
    let mut refused = 0;
    for page in ["deep.html", "wide.html"] {
        let o = Options::new(&folder, page, None, "");
        let (status, view) = o.open();
        if status != LFH_OK {
            assert_eq!((status, view.is_null()), (LFH_OPEN_FAILED, true), "{page}");
            refused += 1;
            continue;
        }
        let (mut items, mut clips) = (0u32, 0u32);
        // SAFETY: a live view and table, writable counts.
        let frame = unsafe { lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips) };
        assert!(frame == LFH_OK || frame == LFH_CORE_FAILED, "{page}: {frame}");
        refused += (frame == LFH_CORE_FAILED) as u32;
        assert_eq!(info(view).flags & LFH_VIEW_SITE, LFH_VIEW_SITE, "{page}: not poisoned");
        destroy(view);
    }
    assert!(refused >= 1, "the box past the core's geometry is refused");
    // From its folder, as FrogLight opens it: an error, not a panic.
    let opened = std::panic::catch_unwind(|| lilyframe_host::open_site(&folder, "deep.html", 400.0, 300.0, None).map(|_| ()));
    assert!(opened.is_ok(), "open_site panicked");
    let _ = std::fs::remove_dir_all(&dir);
}
