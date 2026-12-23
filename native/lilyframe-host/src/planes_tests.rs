//! Boxes seen in depth (CSS Transforms 2) as a page draws them: where the core says they are, the nearest last, and found
//! there by the pointer.

use crate::draw::{DrawList, Rect};
use crate::test_host::FakeHost;
use crate::view::{View, ViewOptions};

const W: f32 = 400.0;
const H: f32 = 300.0;

fn open(tag: &str, css: &str, body: &str) -> View {
    let dir = std::env::temp_dir().join(format!("lf-planes-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>")).unwrap();
    let opened = crate::open_site(&dir.to_string_lossy(), "index.html", f64::from(W), f64::from(H), Some(ViewOptions::default())).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    opened.view
}

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, W, H), 1.0).expect("a frame");
    list
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// The boxes drawn, by the first letter of their colours, in order.
fn order(list: &DrawList) -> String {
    let name = |rgba: u32| match rgba {
        0xFF00_00FF => Some('r'),
        0x0080_00FF => Some('g'),
        0x0000_FFFF => Some('b'),
        0xFFFF_00FF => Some('y'),
        _ => None,
    };
    list.items.iter().filter(|i| !i.kind.is_layer_mark()).filter_map(|i| name(i.rgba)).collect()
}

/// Where the list draws the one box of a colour, and where the core says the box `id` is drawn.
fn places(view: &View, list: &DrawList, rgba: u32, id: &str) -> [[f64; 4]; 2] {
    let item = list.items.iter().find(|i| i.rgba == rgba).unwrap_or_else(|| panic!("no {rgba:08x}"));
    let r = list.drawn_bounds(item.matrix, item.rect);
    let (b, _) = view.doc.read_box(node(view, id)).unwrap();
    [[r.x, r.y, r.w, r.h].map(f64::from), [b.drawn_x, b.drawn_y, b.drawn_width, b.drawn_height]]
}

#[track_caller]
fn agree([drawn, said]: [[f64; 4]; 2]) {
    assert!(drawn.iter().zip(said).all(|(a, b)| (a - b).abs() < 0.01), "drawn at {drawn:?}, said to be at {said:?}");
}

const CARD: &str = "#scene { perspective: 300px; width: 200px; height: 100px; margin: 50px } \
    #card { position: relative; width: 200px; height: 100px; transform-style: preserve-3d } \
    #card > div { position: absolute; inset: 0; backface-visibility: hidden } \
    #front { background: red; z-index: 2 } #back { background: blue; transform: rotateY(180deg) }";
const SIDES: &str = "<div id=scene><div id=card><div id=front></div><div id=back></div></div></div>";

#[test]
fn a_card_shows_the_side_turned_to_the_eye() {
    for (tag, degrees, drawn) in [("flat", 0, "r"), ("tilted", 40, "r"), ("turning", 130, "b"), ("turned", 180, "b"), ("round", 320, "r")] {
        let mut view = open(tag, &format!("{CARD} #card {{ transform: rotateY({degrees}deg) }}"), SIDES);
        let list = draw(&mut view);
        assert_eq!(order(&list), drawn, "at {degrees} degrees");
        let (rgba, id) = if drawn == "r" { (0xFF00_00FF, "front") } else { (0x0000_FFFF, "back") };
        agree(places(&view, &list, rgba, id));
        // (The front has the greater z-index, and is laid out where the back is.)
        assert_eq!(view.node_at(150.0, 100.0), Some(node(&view, id)), "at {degrees} degrees");
        assert_eq!(view.deepest_at(150.0, 100.0), Some(node(&view, id)), "at {degrees} degrees");
    }
}

#[test]
fn a_tilted_box_keeps_its_slant_and_what_it_holds() {
    let css = "#scene { perspective: 200px; width: 200px; height: 200px; margin: 50px } #a { width: 200px; height: 200px; background: red; transform: rotateY(45deg) } \
        #in { width: 50px; height: 50px; margin-left: 150px; background: blue; transform: rotate(10deg) } #far { background: green; height: 20px }";
    let mut view = open("slant", css, "<div id=scene><div id=a><div id=in><div id=far></div></div></div></div>");
    let list = draw(&mut view);
    assert_eq!(order(&list), "rbg");
    for (rgba, id) in [(0xFF00_00FF, "a"), (0x0000_FFFF, "in"), (0x0080_00FF, "far")] {
        agree(places(&view, &list, rgba, id));
    }
    // Its right side goes away from the eye: less tall than its left one.
    let item = list.items.iter().find(|i| i.rgba == 0xFF00_00FF).unwrap();
    let side = |x: f32| list.drawn_bounds(item.matrix, Rect::new(x, item.rect.y, 0.0, item.rect.h)).h;
    let (left, right) = (side(item.rect.x), side(item.rect.right()));
    // (cos 45° · 100 = 70.7 px nearer and farther, of 200.)
    assert!((left - 200.0 / (1.0 - 0.353_55)).abs() < 0.05 && (right - 200.0 / 1.353_55).abs() < 0.05, "{left} {right}");
}

#[test]
fn the_boxes_of_a_context_are_drawn_from_the_farthest_to_the_nearest() {
    let css = "#scene { perspective: 500px } #all { transform-style: preserve-3d; width: 200px; height: 200px; background: yellow } \
        #all > div { position: absolute; left: 0; top: 0; width: 100px; height: 100px } \
        #r { background: red; transform: translateZ(50px); z-index: -1 } #g { background: green; transform: translateZ(-50px); z-index: 5 } #b { background: blue }";
    let body = "<div id=scene><div id=all><div id=r></div><div id=g></div><div id=b></div></div></div>";
    let mut view = open("order", css, body);
    assert_eq!(order(&draw(&mut view)), "gybr");
    assert_eq!(view.node_at(50.0, 50.0), Some(node(&view, "r")));
    // Flat, each in its z-index's place (its own box no stacking context: the one under it goes under its background).
    let mut view = open("order-flat", &format!("{css} #all {{ transform-style: flat }}"), body);
    assert_eq!(order(&draw(&mut view)), "rybg");
    // Its boxes one picture (an opacity): flat too.
    let mut view = open("order-faded", &format!("{css} #all {{ opacity: 0.5 }}"), body);
    assert_eq!(order(&draw(&mut view)), "yrbg");
}

#[test]
fn a_side_without_a_transformation_of_its_own_is_a_plane_with_what_it_holds() {
    // The front hides its back and is not transformed nor positioned; a positioned box in it goes with it.
    let css = "#scene { perspective: 300px } #card { transform-style: preserve-3d; width: 200px; height: 100px; transform: rotateX(180deg) } \
        #front { height: 100px; background: red; backface-visibility: hidden } #on { position: relative; width: 50px; height: 50px; background: green }";
    let body = "<div id=scene><div id=card><div id=front><div id=on></div></div></div></div>";
    let mut view = open("side-away", css, body);
    assert_eq!(order(&draw(&mut view)), "");
    let mut view = open("side-near", &format!("{css} #card {{ transform: rotateX(30deg) }}"), body);
    let list = draw(&mut view);
    assert_eq!(order(&list), "rg");
    agree(places(&view, &list, 0x0080_00FF, "on"));
}

/// An animation at a quarter of its way at every frame of the test (a day long, begun six hours ago).
#[test]
fn an_animation_out_of_the_page_keeps_its_depth() {
    let css = |a: &str| format!("#scene {{ perspective: 200px; width: 200px; height: 200px; margin: 50px }} #a {{ height: 200px; background: red; {a} }} \
        @keyframes turn {{ from {{ transform: rotateY(0deg) }} to {{ transform: rotateY(160deg) }} }} \
        @keyframes come {{ from {{ transform: none }} to {{ transform: translateZ(100px) }} }}");
    for (tag, animated, still) in [("turn", "turn 86400s -21600s linear", "rotateY(40deg)"), ("come", "come 86400s -21600s linear", "translateZ(25px)")] {
        let place = |tag: &str, a: &str| {
            let mut view = open(tag, &css(a), "<div id=scene><div id=a></div></div>");
            // (The first frame starts it.)
            draw(&mut view);
            let list = draw(&mut view);
            let places = places(&view, &list, 0xFF00_00FF, "a");
            agree(places);
            places[0]
        };
        let (moving, at_rest) = (place(&format!("{tag}-moving"), &format!("animation: {animated}")), place(&format!("{tag}-still"), &format!("transform: {still}")));
        assert!(moving.iter().zip(at_rest).all(|(a, b)| (a - b).abs() < 0.05), "{tag}: {moving:?} {at_rest:?}");
    }
}

#[test]
fn planes_move_with_the_page() {
    let css = "body { width: 900px; height: 900px } #scene { perspective: 300px; width: 200px; height: 200px; margin: 100px 0 0 150px } #a { height: 200px; background: red; transform: rotateX(30deg) }";
    let mut view = open("scrolled", css, "<div id=scene><div id=a></div></div>");
    let place = |view: &mut View| {
        let list = draw(view);
        places(view, &list, 0xFF00_00FF, "a")[0]
    };
    let before = place(&mut view);
    view.set_scroll_x(60.0);
    view.set_scroll_y(40.0);
    let after = place(&mut view);
    let expected = [before[0] - 60.0, before[1] - 40.0, before[2], before[3]];
    assert!(after.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.01), "{after:?} {expected:?}");
    assert_eq!(view.node_at(190.0, 160.0), Some(node(&view, "a")));
}

#[test]
fn a_page_that_stays_in_its_plane_has_no_plane() {
    let css = "div { width: 100px; height: 20px; background: red } .a { transform: translateZ(0) } .b { transform: translate3d(10px, 5px, 0) } \
        .c { will-change: transform; backface-visibility: hidden } .d { perspective: 1000px; transform-style: preserve-3d }";
    let mut view = open("none", css, "<div class=a></div><div class=b></div><div class=c></div><div class=d><div class=a></div></div>");
    let list = draw(&mut view);
    assert_eq!(order(&list), "rrrrr");
    assert!(list.tilts.is_empty() && list.items.iter().all(|i| i.matrix == 0) && !view.doc.is_deep());
}
