//! A page deeper than the core takes (`LF_UI_MAX_DEPTH`, 128 levels) and a box 3e9 px wide, opened from their folder and
//! through the C ABI: both open and draw, as one within the limits does (the deep page flattened to the core's depth, the
//! box as wide as Blink's longest length: past the core's geometry it was refused).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

fn nested(levels: usize) -> String {
    format!("<!doctype html><html><body>{}deep{}</body></html>", "<div>".repeat(levels), "</div>".repeat(levels))
}

#[test]
fn a_page_deeper_than_the_core_takes_and_a_box_past_the_longest_length_open_and_draw() {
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
    // Past the core's depth, and a box longer than lengths go, through the ABI: they open and draw, and the view answers.
    for page in ["deep.html", "wide.html"] {
        let (status, view) = Options::new(&folder, page, None, "").open();
        assert_eq!((status, view.is_null()), (LFH_OK, false), "{page}");
        let (mut items, mut clips) = (0u32, 0u32);
        // SAFETY: a live view and table, writable counts.
        let frame = unsafe { lfh_view_frame(view, &host, 0.0, 0.0, 400.0, 300.0, 1.0, &mut items, &mut clips) };
        assert_eq!(frame, LFH_OK, "{page}");
        assert_eq!(info(view).flags & LFH_VIEW_SITE, LFH_VIEW_SITE, "{page}: not poisoned");
        destroy(view);
    }
    // From its folder, as FrogLight opens it: an error, not a panic.
    let opened = std::panic::catch_unwind(|| lilyframe_host::open_site(&folder, "deep.html", 400.0, 300.0, None).map(|_| ()));
    assert!(opened.is_ok(), "open_site panicked");
    let _ = std::fs::remove_dir_all(&dir);
}
