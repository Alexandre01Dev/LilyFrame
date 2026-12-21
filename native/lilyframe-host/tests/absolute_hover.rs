//! What the pointer is over, in the boxes an absolute box leaves: one between it and its containing block neither clips
//! nor scrolls it (CSS 2 §11.1.1), as the core paints it and hit-tests its clicks. krunker.io's game is such a box: its
//! body, `overflow: hidden` and static, has no height.

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

const ARROW: u32 = 0;
const POINTER: u32 = 6;

/// The cursor at a point, the page's hover rules applied.
fn cursor_at(view: *mut LfhView, host: &LfhHost, x: f32, y: f32) -> u32 {
    for nudge in [0.0, 1.0] {
        // SAFETY: a live view and table.
        assert_eq!(unsafe { lfh_view_pointer(view, host, 1, x + nudge, y, 0, 0.0, 0) }, LFH_OK);
        frames(view, host, 2);
    }
    // SAFETY: a live view.
    unsafe { lfh_view_cursor(view) }
}

const PAGE: &str = r#"<!doctype html><html><head><style>
body { margin: 0 } .clip { overflow: hidden; height: 0 } .box { overflow: hidden; width: 100px; height: 40px }
.out { position: absolute; width: 60px; height: 40px; cursor: pointer; background: red }
</style></head><body>
<div class=clip><div class=out style="left: 10px; top: 100px"></div></div>
<div class=box style="position: relative"><div class=out style="left: 150px; top: 0"></div></div>
<div class=box><div style="position: relative"><div class=out style="left: 220px; top: 0"></div></div></div>
<div class=box><div class=box><div class=out style="left: 100px; top: 100px"></div></div></div>
</body></html>"#;

#[test]
fn a_box_out_of_a_clip_is_found_under_the_pointer_and_one_in_it_is_not() {
    let dir = site("absolute-hover", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    frames(view, &host, 2);
    assert_eq!(cursor_at(view, &host, 30.0, 120.0), POINTER, "out of a static box with no height");
    assert_eq!(cursor_at(view, &host, 130.0, 120.0), POINTER, "out of two static boxes");
    assert_eq!(cursor_at(view, &host, 170.0, 20.0), ARROW, "clipped by its containing block");
    assert_eq!(cursor_at(view, &host, 250.0, 60.0), ARROW, "clipped by a box around its containing block");
    destroy(view);
}
