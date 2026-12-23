//! Pages whose boxes leave their plane (CSS Transforms 2), laid out by the real core: where their boxes are drawn and which
//! one a point meets, against Chromium 152; and pages that only name 3D functions, of which the core is told nothing.

use lilyframe_host::view::{View, ViewOptions};

fn open(name: &str, css: &str, body: &str) -> View {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-depth-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>")).unwrap();
    lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, Some(ViewOptions::default())).unwrap().view
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn drawn(view: &mut View, id: &str) -> [f64; 4] {
    view.doc.layout(&view.page, 800.0, 600.0).unwrap();
    let b = view.doc.read_box(node(view, id)).unwrap().0;
    [b.drawn_x, b.drawn_y, b.drawn_width, b.drawn_height].map(|v| (v * 100.0).round() / 100.0)
}

#[test]
fn a_page_whose_boxes_stay_in_their_plane_says_nothing_of_depth() {
    // The habits of sites: a layer asked for, a card that hides its back, a scene with nothing turned in it.
    let css = "div { width: 100px; height: 20px } .a { transform: translateZ(0) } .b { transform: translate3d(10px, 5px, 0) } \
        .c { will-change: transform } .d { backface-visibility: hidden } .e { transform: scale3d(1.1, 1.1, 1) rotate3d(0, 0, 1, 10deg) } \
        .f { perspective: 1000px; transform-style: preserve-3d }";
    let body = "<div class=a id=a></div><div class=b id=b></div><div class='c d'></div><div class=e></div><div class=f><div class='a d' id=g></div></div>";
    let mut view = open("flat", css, body);
    assert_eq!(drawn(&mut view, "b"), [10.0, 25.0, 100.0, 20.0]);
    assert_eq!(drawn(&mut view, "g"), [0.0, 80.0, 100.0, 20.0]);
    assert!(!view.doc.is_deep());
    assert!(view.page.nodes.iter().all(|n| n.factors.is_none()));
}

#[test]
fn boxes_seen_by_an_eye_are_where_chromium_draws_them() {
    let css = "#scene { perspective: 400px; width: 200px; height: 200px; margin: 100px } #scene > div { width: 200px; height: 200px } \
        #near { transform: translateZ(200px) }";
    let mut view = open("eye", css, "<div id=scene><div id=near></div></div>");
    // Half way to the eye: twice the size, about the middle of the scene.
    assert_eq!(drawn(&mut view, "near"), [0.0, 0.0, 400.0, 400.0]);
    assert!(view.doc.is_deep());
    // perspective() of its own, and matrix3d().
    let mut view = open("own", "#a { width: 200px; height: 200px; margin: 100px; transform: perspective(400px) translateZ(200px) }", "<div id=a></div>");
    assert_eq!(drawn(&mut view, "a"), [0.0, 0.0, 400.0, 400.0]);
    let mut view = open("matrix", "#a { width: 200px; height: 200px; margin: 100px; transform: matrix3d(1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,0.5) }", "<div id=a></div>");
    assert_eq!(drawn(&mut view, "a"), [0.0, 0.0, 400.0, 400.0]);
}

/// A transformation past what the core is told (an infinity, too many maps) is drawn in its plane: the core would refuse
/// the whole page for it.
#[test]
fn a_transformation_the_core_would_refuse_loses_no_page() {
    let many = "translateX(1%) perspective(9px) ".repeat(129);
    for far in ["scaleZ(1e200) scaleZ(1e200)", &many, "scale(1e200) scale(1e200)", "rotateX(10deg) scale3d(1e200, 1e200, 1e200) scale3d(1e200, 1e200, 1e200)"] {
        let css = format!("div {{ width: 100px; height: 20px }} #scene {{ perspective: 400px }} #a {{ transform: {far} }}");
        let mut view = open("refused", &css, "<div id=scene><div id=a></div></div><div id=b></div>");
        assert_eq!(drawn(&mut view, "b"), [0.0, 20.0, 100.0, 20.0], "{far}");
        assert!(!view.doc.is_deep(), "{far}");
    }
}

const CARD: &str = "#scene { perspective: 800px; width: 200px; height: 100px; margin: 100px } \
    #card { position: relative; width: 200px; height: 100px; transform-style: preserve-3d } \
    #card > div { position: absolute; inset: 0; backface-visibility: hidden } #back { transform: rotateY(180deg) }";

#[test]
fn a_point_meets_the_side_of_a_card_that_is_seen() {
    let body = "<div id=scene><div id=card><div id=front></div><div id=back></div></div></div>";
    let mut view = open("front", CARD, body);
    drawn(&mut view, "front");
    assert_eq!(view.node_at(150.0, 150.0), Some(node(&view, "front")));
    let mut view = open("back", &format!("{CARD} #card {{ transform: rotateY(180deg) }}"), body);
    assert_eq!(drawn(&mut view, "back"), [100.0, 100.0, 200.0, 100.0]);
    assert_eq!(view.node_at(150.0, 150.0), Some(node(&view, "back")));
}
