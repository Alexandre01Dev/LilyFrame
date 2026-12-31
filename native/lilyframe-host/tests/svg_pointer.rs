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
@keyframes away { from, to { transform: translate(40px, 0) } } .away { animation: away 1s linear infinite }
.wires { pointer-events: none } .wires path { pointer-events: stroke; cursor: pointer }
g:hover .c { cursor: help }
</style></head><body>
<svg style="left: 0; top: 0" width=100 height=100 viewBox="0 0 50 50"><circle class=c cx=25 cy=25 r=10 /><rect class=c x=40 y=0 width=10 height=10 fill=none /></svg>
<div class=under></div><svg class=wires style="left: 200px; top: 0" width=100 height=100><path d="M0 50H100" fill=none stroke=red stroke-width=10 /></svg>
<svg style="left: 400px; top: 50px; overflow: visible" width=1 height=1><path class=c d="M10 0H60V40H10z" /></svg>
<div style="position: absolute; left: 500px; top: 0; transform: scale(2); transform-origin: 0 0"><svg width=50 height=50><rect class=c x=20 y=20 width=10 height=10 /></svg></div>
<div inert><svg style="left: 0; top: 200px" width=100 height=100><rect class=c width=100 height=100 pointer-events=all /></svg></div>
<svg style="left: 200px; top: 200px" width=100 height=100><g><rect class=c width=50 height=100 /></g></svg>
<svg style="left: 300px; top: 110px; overflow: visible" width=10 height=10><path class="c away" d="M0 0H20V20H0z" /></svg>
<div class=under style="left: 0; top: 110px; width: 200px; height: 80px"></div><div style="pointer-events: none"><svg style="left: 0; top: 110px; overflow: visible" width=10 height=10><path class=c d="M20 0H60V40H20z" /></svg>
<svg style="left: 100px; top: 110px; overflow: visible" width=10 height=10><path class=c d="M20 0H60V40H20z" /><path class=c pointer-events=auto d="M20 50H60V70H20z" /></svg></div>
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
    assert_eq!([at(40.0, 130.0), at(140.0, 130.0), at(140.0, 170.0)], [HELP, HELP, POINTER], "past the box of an svg the pointer goes through, but on what takes it there");
    assert_eq!([at(350.0, 120.0), at(305.0, 115.0), at(390.0, 120.0)], [POINTER, ARROW, ARROW], "where its animation has it, out of its svg's box, and not where it was laid out");
    destroy(view);
}

/// A drawing a script moves out of its svg's box is found where it went, and no more where it was.
#[test]
fn a_drawing_a_script_moves_is_found_where_it_went() {
    let page = r#"<!doctype html><html><head><title>start</title><style>body { margin: 0 } svg { position: absolute; overflow: visible } .c { cursor: pointer }</style></head><body>
<svg style="left: 100px; top: 100px" width=10 height=10><path class=c id=p d="M0 0H30V30H0z" /></svg><script>
document.addEventListener('keydown', () => { document.getElementById('p').setAttribute('d', 'M100 0H130V30H100z'); document.title = 'moved'; });
document.title = 'ready';
</script></body></html>"#;
    let Some(bridge) = bridge() else {
        eprintln!("LFH_JSBRIDGE not set: skipped");
        return;
    };
    let dir = site("svg-pointer-moved", &[("index.html", page)]);
    let host = LfhHost::new();
    let view = open(&dir, "index.html", Some(&bridge), "");
    assert_eq!(until_title(view, &host, "ready", 50), "ready");
    assert_eq!([cursor_at(view, &host, 120.0, 120.0), cursor_at(view, &host, 215.0, 115.0)], [POINTER, ARROW]);
    // SAFETY: a live view and table.
    unsafe {
        assert_eq!(lfh_view_key(view, &host, 65, 1, 0, 'a' as u32, std::ptr::null_mut()), LFH_OK);
        assert_eq!(lfh_view_key(view, &host, 65, 0, 0, 0, std::ptr::null_mut()), LFH_OK);
    }
    assert_eq!(until_title(view, &host, "moved", 100), "moved");
    frames(view, &host, 2);
    assert_eq!([cursor_at(view, &host, 120.0, 120.0), cursor_at(view, &host, 215.0, 115.0)], [ARROW, POINTER]);
    destroy(view);
}
