//! The pointer on what an inline svg draws: its shapes are elements of the page with no box of their own (SVG 2 §13.5; Edge 159).

#[path = "support/lfh.rs"]
mod lfh;

use lfh::*;
use lilyframe_host::ffi::*;

const ARROW: u32 = 0;
const POINTER: u32 = 6;
const HELP: u32 = 5;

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
body { margin: 0 } svg { position: absolute } .c { cursor: pointer } .under { position: absolute; left: 200px; top: 0; width: 100px; height: 100px; cursor: help }
.wires { pointer-events: none } .wires path { pointer-events: stroke; cursor: pointer }
g:hover .c { cursor: help }
</style></head><body>
<svg style="left: 0; top: 0" width=100 height=100 viewBox="0 0 50 50"><circle class=c cx=25 cy=25 r=10 /><rect class=c x=40 y=0 width=10 height=10 fill=none /></svg>
<div class=under></div><svg class=wires style="left: 200px; top: 0" width=100 height=100><path d="M0 50H100" fill=none stroke=red stroke-width=10 /></svg>
<svg style="left: 400px; top: 50px; overflow: visible" width=1 height=1><path class=c d="M10 0H60V40H10z" /></svg>
<div style="position: absolute; left: 500px; top: 0; transform: scale(2); transform-origin: 0 0"><svg width=50 height=50><rect class=c x=20 y=20 width=10 height=10 /></svg></div>
<div inert><svg style="left: 0; top: 200px" width=100 height=100><rect class=c width=100 height=100 pointer-events=all /></svg></div>
<svg style="left: 200px; top: 200px" width=100 height=100><g><rect class=c width=50 height=100 /></g></svg>
</body></html>"#;

#[test]
fn the_cursor_is_the_shape_s_the_pointer_is_on() {
    let dir = site("svg-pointer", &[("index.html", PAGE)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", None, "");
    frames(view, &host, 2);
    let at = |x: f32, y: f32| cursor_at(view, &host, x, y);
    assert_eq!([at(50.0, 50.0), at(10.0, 10.0), at(88.0, 10.0)], [POINTER, ARROW, ARROW], "a circle, beside it, a rect that is not filled");
    assert_eq!([at(250.0, 50.0), at(250.0, 20.0)], [POINTER, HELP], "a wire of an svg the pointer goes through, and what is under it");
    assert_eq!([at(430.0, 70.0), at(430.0, 95.0)], [POINTER, ARROW], "out of its svg's box, and past it");
    assert_eq!([at(550.0, 50.0), at(520.0, 20.0)], [POINTER, ARROW], "in a box twice as large");
    assert_eq!(at(50.0, 250.0), ARROW, "in an inert box");
    assert_eq!(at(220.0, 250.0), HELP, "by a rule of the group the pointer is in");
    destroy(view);
}
