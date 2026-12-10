//! Boxes of the page that scroll (overflow: auto; the C# host's 90a02fdd, BoxScrollTests): `Document::scroll` moves their
//! content in the display list (the core's offsets, document ABI 18), clamped to how far they scroll; the wheel over one
//! moves it until its end, then the page (scroll chaining); its bars are drawn in its scrollport, their thumb dragged and
//! their track pressed. Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::{keys, Pointer, PointerKind};
use lilyframe_host::scroll::ScrollBehavior;
use lilyframe_host::view::{FramePlace, View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

const PAGE: &str = r#"<!doctype html><html><head></head><body style="margin: 0">
<div id="box" style="width: 200px; height: 100px; overflow: auto"><div id="tall" style="height: 400px; background: red"></div></div>
<div id="flat" style="width: 200px; height: 100px; overflow: auto"><div style="height: 50px"></div></div>
<div style="height: 2000px"></div>
</body></html>"#;

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list
}

/// The red fill's top as drawn.
fn red_y(list: &DrawList) -> f32 {
    list.items.iter().find(|i| i.rgba == 0xFF0000FF).expect("the red fill").rect.y
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn at(kind: PointerKind, x: f32, y: f32, notches: f32) -> Pointer {
    Pointer { kind, x, y, button: 0, notches, shift: false }
}

#[test]
fn boxes_scroll_with_the_wheel_their_bars_and_the_page_after_them() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-box-scroll-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    // A notch is 3 lines of 33.3 px, at once.
    let options = ViewOptions { behavior: ScrollBehavior { lines_per_notch: Some(3), ..ScrollBehavior::instant() }, ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(options)).unwrap();
    let view = &mut opened.view;
    let before = red_y(&draw(view));
    let (b, tall, flat) = (node(view, "box"), node(view, "tall"), node(view, "flat"));
    let state = view.doc.scroll_state(b).expect("the box's state");
    assert!((state.max_y - 300.0).abs() < 1e-3, "{state:?}");

    // Document::scroll: the content moved in the display list read again, clamped; a box that does not scroll stays at 0.
    assert!((view.doc.scroll(b, 0.0, 50.0).unwrap().y - 50.0).abs() < 1e-3);
    assert!((red_y(&draw(view)) - (before - 50.0)).abs() < 1e-3);
    assert!((view.doc.scroll(b, 0.0, 1000.0).unwrap().y - 300.0).abs() < 1e-3);
    assert!((red_y(&draw(view)) - (before - 300.0)).abs() < 1e-3);
    assert_eq!(view.doc.scroll(tall, 0.0, 20.0).unwrap().y, 0.0);
    view.doc.scroll(b, 0.0, 0.0);
    draw(view);

    // Its bar in its scrollport, the box that does not overflow none.
    let &(_, upright, sideways, port) = view.box_geometry.iter().find(|g| g.0 == b).expect("the box's bars");
    assert!(upright.shown && !sideways.shown);
    assert!((upright.bar.x + upright.bar.w - (port.x + port.w)).abs() < 1e-3, "{upright:?} in {port:?}");
    assert!(!view.box_geometry.iter().any(|g| g.0 == flat));

    // The wheel over the box: a notch (100 px) each, the page staying; at its end, the page.
    assert!(view.pointer(&mut FakeHost, at(PointerKind::Scroll, 100.0, 50.0, 1.0)));
    assert!((view.doc.scroll_state(b).unwrap().y - 100.0).abs() < 1e-3);
    assert_eq!(view.scroll_y(), 0.0);
    view.pointer(&mut FakeHost, at(PointerKind::Scroll, 100.0, 50.0, 2.0));
    assert!((view.doc.scroll_state(b).unwrap().y - 300.0).abs() < 1e-3);
    view.pointer(&mut FakeHost, at(PointerKind::Scroll, 100.0, 50.0, 1.0));
    assert!((view.doc.scroll_state(b).unwrap().y - 300.0).abs() < 1e-3);
    assert!(view.scroll_y() > 0.0, "the page scrolled once the box was at its end");
    // Both back at the top.
    view.doc.scroll(b, 0.0, 0.0);
    view.set_scroll_y(0.0);
    draw(view);

    // Its thumb dragged: the box follows, as far as the track allows.
    let g = view.box_geometry.iter().find(|g| g.0 == b).unwrap().1;
    let (tx, ty) = (g.thumb.x + g.thumb.w / 2.0, g.thumb.y + g.thumb.h / 2.0);
    let room = g.bar.h - g.up.h - g.down.h - g.thumb.h;
    assert!(view.pointer(&mut FakeHost, at(PointerKind::Down, tx, ty, 0.0)));
    view.pointer(&mut FakeHost, at(PointerKind::Move, tx, ty + room / 2.0, 0.0));
    view.pointer(&mut FakeHost, at(PointerKind::Up, tx, ty + room / 2.0, 0.0));
    assert!((view.doc.scroll_state(b).unwrap().y - 150.0).abs() < 0.5, "{:?}", view.doc.scroll_state(b));
    draw(view);
    // The track under the thumb: a page of the box (87.5 % of its scrollport) further.
    let g = view.box_geometry.iter().find(|g| g.0 == b).unwrap().1;
    let below = (g.thumb.y + g.thumb.h + g.down.y) / 2.0;
    view.pointer(&mut FakeHost, at(PointerKind::Down, tx, below, 0.0));
    view.pointer(&mut FakeHost, at(PointerKind::Up, tx, below, 0.0));
    assert!((view.doc.scroll_state(b).unwrap().y - (150.0 + 87.5)).abs() < 0.5, "{:?}", view.doc.scroll_state(b));

    // The keys scroll the box last pressed (the C# host's b81b94c1): an arrow a step, Home and End its ends; at its end,
    // the page; after Tab, the page (nothing focused in a box).
    view.doc.scroll(b, 0.0, 0.0);
    draw(view);
    view.pointer(&mut FakeHost, at(PointerKind::Down, 100.0, 50.0, 0.0));
    view.pointer(&mut FakeHost, at(PointerKind::Up, 100.0, 50.0, 0.0));
    view.key(&mut FakeHost, keys::DOWN, keys::PRESS, 0);
    assert!((view.doc.scroll_state(b).unwrap().y - 40.0).abs() < 1e-3, "{:?}", view.doc.scroll_state(b));
    view.key(&mut FakeHost, keys::END, keys::PRESS, 0);
    assert!((view.doc.scroll_state(b).unwrap().y - 300.0).abs() < 1e-3);
    assert_eq!(view.scroll_y(), 0.0);
    view.key(&mut FakeHost, keys::DOWN, keys::PRESS, 0);
    assert!(view.scroll_y() > 0.0, "the page scrolled once the box was at its end");
    view.key(&mut FakeHost, keys::HOME, keys::PRESS, 0);
    assert_eq!(view.doc.scroll_state(b).unwrap().y, 0.0);
    view.key(&mut FakeHost, keys::TAB, keys::PRESS, 0);
    view.set_scroll_y(0.0);
    view.key(&mut FakeHost, keys::DOWN, keys::PRESS, 0);
    assert_eq!(view.doc.scroll_state(b).unwrap().y, 0.0);
    assert!(view.scroll_y() > 0.0);
    std::fs::remove_dir_all(&dir).ok();
}

/// A JS world that keeps what the host reports of the scrolling (`__lily_scrolled`) and, called `scroll.test`, asks the
/// host to scroll as a script's scrollTo does (the `scroll` operation), keeping its answers.
#[derive(Default)]
struct ScrollWorld {
    scrolled: Vec<String>,
    answers: Vec<String>,
    /// How many times the host said it laid the page out again (`__lily_relaid`).
    relaid: u32,
}

impl lilyframe_host::scripts::JsWorld for ScrollWorld {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        match name {
            "__lily_scrolled" => self.scrolled.push(arg.to_owned()),
            "__lily_relaid" => self.relaid += 1,
            "scroll.test" => self.answers.push(lilyframe_host::scripts::host_op("scroll", arg).unwrap_or_default()),
            // Any host operation, as the bridge asks it (`host.box`: getBoundingClientRect's question).
            op if op.starts_with("host.") => self.answers.push(lilyframe_host::scripts::host_op(&op[5..], arg).unwrap_or_default()),
            _ => {}
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

#[test]
fn the_users_scrolling_reaches_the_scripts_once_a_frame_and_theirs_goes_as_far_as_the_page() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-script-scroll-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions { behavior: ScrollBehavior { lines_per_notch: Some(3), ..ScrollBehavior::instant() }, ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(options.clone())).unwrap();
    let view = &mut opened.view;
    draw(view);
    // The box is the DOM's element 5 (its host id).
    let b = node(view, "box");
    let mut world = ScrollWorld::default();
    let mut scripts = lilyframe_host::scripts::Scripts::start(&mut world, view, &dom_of(b), &[], (800.0, 600.0));
    scripts.frame(&mut world, view);
    assert!(world.scrolled.is_empty(), "nothing scrolled, nothing said: {:?}", world.scrolled);

    // The box scrolled twice by the wheel and the page once before a frame: one report of where each got.
    view.pointer(&mut FakeHost, at(PointerKind::Scroll, 50.0, 50.0, 1.0));
    view.pointer(&mut FakeHost, at(PointerKind::Scroll, 50.0, 50.0, 1.0));
    view.pointer(&mut FakeHost, at(PointerKind::Scroll, 50.0, 400.0, 1.0));
    let (page, inner) = (view.scroll_y() as f64, view.doc.scroll_state(b).unwrap().y);
    assert!(page > 0.0 && inner > page, "{page} {inner}");
    scripts.frame(&mut world, view);
    assert_eq!(world.scrolled, [format!("[[null,0,{page}],[5,0,{inner}]]")]);
    scripts.frame(&mut world, view);
    assert_eq!(world.scrolled.len(), 1, "nothing new: {:?}", world.scrolled);

    // A script's scrollTo past the ends of the window and of the box: each as far as it goes, the answer where it got
    // (not reported again at the next frame); an element that does not scroll, or has no box, stays at 0.
    scripts.call_function(&mut world, view, "scroll.test", "[null,0,100000]");
    scripts.call_function(&mut world, view, "scroll.test", "[5,0,100000]");
    scripts.call_function(&mut world, view, "scroll.test", "[77,0,50]");
    assert_eq!(view.scroll_y(), view.max_scroll_y());
    let end = view.doc.scroll_state(b).unwrap();
    assert!((end.y - 300.0).abs() < 1e-3, "{end:?}");
    assert_eq!(world.answers, [format!("[0,{}]", view.max_scroll_y() as f64), format!("[0,{}]", end.y), "[0,0]".to_string()]);
    scripts.frame(&mut world, view);
    assert_eq!(world.scrolled.len(), 1, "{:?}", world.scrolled);

    // Scripts started before the page's first frame (an iframe's): what they ask is kept without an answer, scrolled
    // at the first frame (the box as far as it goes) and reported then.
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(options)).unwrap();
    let view = &mut opened.view;
    let b = node(view, "box");
    let mut world = ScrollWorld::default();
    let mut scripts = lilyframe_host::scripts::Scripts::start(&mut world, view, &dom_of(b), &[], (800.0, 600.0));
    scripts.call_function(&mut world, view, "scroll.test", "[null,0,500]");
    scripts.call_function(&mut world, view, "scroll.test", "[5,0,1000]");
    assert_eq!(world.answers, ["", ""]);
    draw(view);
    assert_eq!(view.scroll_y(), 500.0);
    let end = view.doc.scroll_state(b).unwrap().y;
    assert!((end - 300.0).abs() < 1e-3, "{end}");
    scripts.frame(&mut world, view);
    assert_eq!(world.scrolled, [format!("[[null,0,500],[5,0,{end}]]")]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_scripts_boxes_are_where_they_show_the_boxes_scroll_counted_as_the_windows() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-script-boxes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap();
    let view = &mut opened.view;
    draw(view);
    // #box is the DOM's element 5, #tall (inside it) 6, #flat (after it) 7.
    let (b, tall, flat) = (node(view, "box"), node(view, "tall"), node(view, "flat"));
    let mut dom = dom_of(b);
    dom.map.extend([(6, tall as i32), (7, flat as i32)]);
    let mut world = ScrollWorld::default();
    let mut scripts = lilyframe_host::scripts::Scripts::start(&mut world, view, &dom, &[], (800.0, 600.0));
    // Their overflow as their style computes it (the core's number: 3 auto, 0 visible), for getComputedStyle.
    for id in ["5", "6"] {
        scripts.call_function(&mut world, view, "host.overflow", id);
    }
    assert_eq!(world.answers, ["3", "0"]);
    // getBoundingClientRect's box (`box`) and the CSSOM View's (`layout`, its x and y, width and height): the tops.
    let mut tops = |world: &mut ScrollWorld, view: &mut View| -> Vec<f64> {
        world.answers.clear();
        for id in ["5", "6", "7"] {
            scripts.call_function(world, view, "host.box", id);
            scripts.call_function(world, view, "host.layout", id);
        }
        let numbers = |s: &str| s.trim_matches(['[', ']']).split(',').map(|v| v.parse::<f64>().unwrap()).collect::<Vec<_>>();
        let answers: Vec<Vec<f64>> = world.answers.iter().map(|a| numbers(a)).collect();
        for pair in answers.chunks(2) {
            assert_eq!(pair[0][..4], pair[1][..4], "box and layout agree: {:?}", world.answers);
            // Nothing transformed: the drawn box (ABI 46, the last four) is the box.
            assert_eq!(pair[1].len(), 30, "{:?}", world.answers);
            assert_eq!(pair[0][..4], pair[1][26..], "{:?}", world.answers);
        }
        answers.iter().step_by(2).map(|a| a[1]).collect()
    };
    assert_eq!(tops(&mut world, view), [0.0, 0.0, 100.0], "as laid out");
    // #box scrolled 50: what is in it shows 50 px higher, the box itself and what follows it where they were.
    view.doc.scroll(b, 0.0, 50.0).unwrap();
    assert_eq!(tops(&mut world, view), [0.0, -50.0, 100.0]);
    // The window scrolled 30 as well: everything 30 higher.
    view.set_scroll_y(30.0);
    draw(view);
    assert_eq!(tops(&mut world, view), [-30.0, -80.0, 70.0]);

    // The page laid out again (here at another width, as an image's size or a transition would): said once at the next
    // frame (`__lily_relaid`, the bridge's observers look again), not again while the geometry stands; scrolling is not
    // laying out.
    scripts.frame(&mut world, view);
    let first = world.relaid;
    assert!(first >= 1, "the page's first geometry is said");
    scripts.frame(&mut world, view);
    view.doc.scroll(b, 0.0, 20.0).unwrap();
    draw(view);
    scripts.frame(&mut world, view);
    assert_eq!(world.relaid, first, "nothing laid out again");
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 700.0, 600.0), 1.0).expect("a frame");
    scripts.frame(&mut world, view);
    scripts.frame(&mut world, view);
    assert_eq!(world.relaid, first + 1);
    // Shown elsewhere in the top page (an iframe's page whose frame moved, or was clipped otherwise): said too, once.
    view.frame_place = Some(FramePlace { origin: (10.0, 20.0), visible: None, top: Rect::new(0.0, 0.0, 800.0, 450.0) });
    scripts.frame(&mut world, view);
    scripts.frame(&mut world, view);
    assert_eq!(world.relaid, first + 2);
    std::fs::remove_dir_all(&dir).ok();
}

/// Transformed boxes as the scripts read them (core document ABI 46), as Edge 158 gives them: `box`
/// (getBoundingClientRect) where it is drawn, through its own and its ancestors' transformations with the scrolling
/// between them; `layout` its box as laid out (offsetWidth) and, last, the drawn one.
#[test]
fn the_scripts_read_transformed_boxes_where_they_are_drawn_and_their_size_as_laid_out() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    const TRANSFORMED: &str = r#"<!doctype html><html><head></head><body style="margin: 0">
<div id="box" style="width: 200px; height: 100px; overflow: auto; transform: scale(0.5); transform-origin: 0 0"><div style="height: 150px"></div><div id="in" style="width: 100px; height: 50px"></div><div style="height: 300px"></div></div>
<div id="moved" style="width: 100px; height: 50px; transform: translate(30px, 40px) rotate(90deg)"></div>
<div style="height: 2000px"></div>
</body></html>"#;
    let dir = std::env::temp_dir().join(format!("lilyframe-host-script-transformed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), TRANSFORMED).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap();
    let view = &mut opened.view;
    draw(view);
    let (b, inner, moved) = (node(view, "box"), node(view, "in"), node(view, "moved"));
    let mut dom = dom_of(b);
    dom.map.extend([(6, inner as i32), (7, moved as i32)]);
    let mut world = ScrollWorld::default();
    let mut scripts = lilyframe_host::scripts::Scripts::start(&mut world, view, &dom, &[], (800.0, 600.0));
    let numbers = |s: &str| s.trim_matches(['[', ']']).split(',').map(|v| (v.parse::<f64>().unwrap() * 100.0).round() / 100.0).collect::<Vec<_>>();
    // Each element's drawn box (`box`), its box as laid out and its drawn box (`layout`'s first four and last four).
    let mut read = |world: &mut ScrollWorld, view: &mut View| -> Vec<[Vec<f64>; 3]> {
        ["5", "6", "7"]
            .iter()
            .map(|id| {
                world.answers.clear();
                scripts.call_function(world, view, "host.box", id);
                scripts.call_function(world, view, "host.layout", id);
                let (drawn, layout) = (numbers(&world.answers[0]), numbers(&world.answers[1]));
                [drawn, layout[..4].to_vec(), layout[26..].to_vec()]
            })
            .collect()
    };
    let boxes = read(&mut world, view);
    // #box drawn at half its size from its corner; laid out 200 by 100.
    assert_eq!(boxes[0], [vec![0.0, 0.0, 100.0, 50.0], vec![0.0, 0.0, 200.0, 100.0], vec![0.0, 0.0, 100.0, 50.0]]);
    // #in 150 px into it, drawn 75 px into it at half its size.
    assert_eq!(boxes[1][0], [0.0, 75.0, 50.0, 25.0]);
    assert_eq!(boxes[1][1], [0.0, 150.0, 100.0, 50.0]);
    // #moved (laid out at 100) turned a quarter about its centre (50, 125), then moved 30 across and 40 down.
    assert_eq!(boxes[2][0], [55.0, 115.0, 50.0, 100.0]);
    assert_eq!(boxes[2][1], [0.0, 100.0, 100.0, 50.0]);
    assert_eq!(boxes[2][0], boxes[2][2]);
    // #box scrolled 100 (in its own units): #in drawn 50 px higher; the window scrolled 30: everything 30 higher.
    view.doc.scroll(b, 0.0, 100.0).unwrap();
    view.set_scroll_y(30.0);
    draw(view);
    let boxes = read(&mut world, view);
    assert_eq!(boxes[1][0], [0.0, -5.0, 50.0, 25.0]);
    assert_eq!(boxes[1][1], [0.0, 20.0, 100.0, 50.0]);
    assert_eq!(boxes[2][0], [55.0, 85.0, 50.0, 100.0]);
    std::fs::remove_dir_all(&dir).ok();
}

/// A box that scrolls, ten rows of 20 px in it, each green under the pointer (`:hover`).
const ROWS: &str = r#"<!doctype html><html><head><style>
body { margin: 0 }
#box { width: 200px; height: 100px; overflow: auto }
.row { height: 20px; background: #eeeeee }
.row:hover { background: #00ff00 }
</style></head><body><div id="box"><div class="row" id="r0"></div><div class="row" id="r1"></div><div class="row" id="r2"></div><div class="row" id="r3"></div><div class="row" id="r4"></div><div class="row" id="r5"></div><div class="row" id="r6"></div><div class="row" id="r7"></div><div class="row" id="r8"></div><div class="row" id="r9"></div></div>
<div id="after" style="height: 2000px"></div>
</body></html>"#;

/// Where the hovered row (green) is drawn, if one is.
/// A text area whose overflow is hidden does not take the wheel, which scrolls the box around it, as in Chromium
/// (Tadpole's code pane: a transparent text area over the code, kept at its top by the page).
#[test]
fn the_wheel_passes_a_text_area_whose_overflow_is_hidden() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let text: String = (0..40).map(|i| format!("line {i}
")).collect();
    let page = format!(
        r#"<!doctype html><html><head></head><body style="margin: 0">
<div id="box" style="width: 300px; height: 100px; overflow: auto"><textarea id="hidden" style="display: block; width: 280px; height: 200px; overflow: hidden; margin: 0">{text}</textarea><div style="height: 400px"></div></div>
<div style="height: 2000px"></div>
</body></html>"#
    );
    let dir = std::env::temp_dir().join(format!("lilyframe-host-textarea-wheel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions { behavior: ScrollBehavior { lines_per_notch: Some(1), ..ScrollBehavior::instant() }, ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(options)).unwrap();
    let view = &mut opened.view;
    draw(view);
    let b = node(view, "box");
    assert!(view.pointer(&mut FakeHost, at(PointerKind::Scroll, 100.0, 50.0, 1.0)));
    assert!(view.doc.scroll_state(b).unwrap().y > 0.0, "the box around the hidden text area scrolled");
}

/// A box that scrolls sideways only (`overflow-x: auto; overflow-y: hidden`) does not take a vertical notch, even where
/// its content overflows it downwards: the box around it scrolls, as in Chromium (Tadpole's code block in its pane).
#[test]
fn the_wheel_scrolls_a_box_only_along_an_axis_it_scrolls() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let page = r#"<!doctype html><html><head></head><body style="margin: 0">
<div id="outer" style="width: 300px; height: 100px; overflow: auto"><div id="sideways" style="height: 120px; overflow-x: auto; overflow-y: hidden"><div style="width: 600px; height: 140px"></div></div><div style="height: 400px"></div></div>
<div style="height: 2000px"></div>
</body></html>"#;
    let dir = std::env::temp_dir().join(format!("lilyframe-host-axis-wheel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions { behavior: ScrollBehavior { lines_per_notch: Some(1), ..ScrollBehavior::instant() }, ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(options)).unwrap();
    let view = &mut opened.view;
    draw(view);
    let (outer, sideways) = (node(view, "outer"), node(view, "sideways"));
    assert!(view.doc.scroll_state(sideways).unwrap().max_y > 0.0, "the inner box overflows downwards");
    assert!(view.pointer(&mut FakeHost, at(PointerKind::Scroll, 100.0, 50.0, 1.0)));
    assert_eq!(view.doc.scroll_state(sideways).unwrap().y, 0.0, "overflow-y: hidden took the notch");
    assert!(view.doc.scroll_state(outer).unwrap().y > 0.0, "the box around it scrolled");
}

fn green(list: &DrawList) -> Option<Rect> {
    list.items.iter().find(|i| i.rgba == 0x00FF00FF).map(|i| i.rect)
}

/// The rows' page: opened, drawn, its box (`#box`).
fn rows_page(name: &str) -> (std::path::PathBuf, lilyframe_host::Opened) {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-box-hover-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), ROWS).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions { behavior: ScrollBehavior { lines_per_notch: Some(3), ..ScrollBehavior::instant() }, ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(options)).unwrap();
    draw(&mut opened.view);
    (dir, opened)
}

#[test]
fn the_hover_in_a_scrolled_box_is_the_row_drawn_under_the_pointer() {
    // Scalpel v3's list of running trees, its pane (`main`, overflow: auto) scrolled two rows down: the row the pointer
    // is over took no hover, another one did (the row laid out there before the scroll), while a click, which the page's
    // scripts hear through the core's hit test, went to the right one. The core draws a scrolled box's content moved up
    // by its offset (ABI 18); the host's own hit test (`hit_test_page`, the scene's boxes as laid out) did not move it.
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let (dir, mut opened) = rows_page("scrolled");
    let view = &mut opened.view;
    let b = node(view, "box");
    // Two rows out of view at the top: #r2 is drawn from 0 to 20.
    assert!((view.doc.scroll(b, 0.0, 40.0).unwrap().y - 40.0).abs() < 1e-3);
    draw(view);
    view.pointer(&mut FakeHost, at(PointerKind::Move, 100.0, 10.0, 0.0));
    draw(view);
    let list = draw(view);
    let hovered = green(&list).expect("a row hovered");
    assert!(hovered.y <= 10.0 && hovered.y + hovered.h > 10.0, "the hovered row is drawn at {hovered:?}, not under the pointer at y 10");
    // Lower in the box: #r5 (laid out at 100, past the box's end before the scroll) is drawn from 60 to 80.
    view.pointer(&mut FakeHost, at(PointerKind::Move, 100.0, 70.0, 0.0));
    draw(view);
    let list = draw(view);
    let hovered = green(&list).expect("a row hovered");
    assert!(hovered.y <= 70.0 && hovered.y + hovered.h > 70.0, "the hovered row is drawn at {hovered:?}, not under the pointer at y 70");
    // The node found there is the one the core's hit test gives the page's scripts (`node_at`).
    let r5 = node(view, "r5");
    assert_eq!(view.node_at(100.0, 70.0), Some(r5), "the core's hit test");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_hover_follows_a_box_scrolled_under_a_pointer_that_rests() {
    // The pointer still, the box scrolled under it (the wheel, a script's scrollTop, a list kept in view): once the
    // scroll has rested (100 ms, as for the window's), the hover is the row now under the pointer, as Chromium updates
    // it after a scroll without a move.
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let (dir, mut opened) = rows_page("rests");
    let view = &mut opened.view;
    let b = node(view, "box");
    view.pointer(&mut FakeHost, at(PointerKind::Move, 100.0, 10.0, 0.0));
    draw(view);
    let list = draw(view);
    let hovered = green(&list).expect("#r0 hovered");
    assert!(hovered.y <= 10.0 && hovered.y + hovered.h > 10.0, "{hovered:?}");
    // The wheel over the box, the pointer where it was: a notch moves it 100 px (#r5 drawn from 0 to 20).
    assert!(view.pointer(&mut FakeHost, at(PointerKind::Scroll, 100.0, 10.0, 1.0)));
    assert!((view.doc.scroll_state(b).unwrap().y - 100.0).abs() < 1e-3);
    std::thread::sleep(std::time::Duration::from_millis(150));
    draw(view);
    let list = draw(view);
    let hovered = green(&list).expect("a row hovered");
    assert!(hovered.y <= 10.0 && hovered.y + hovered.h > 10.0, "the hover stayed on the row scrolled away: drawn at {hovered:?}");
    std::fs::remove_dir_all(&dir).ok();
}

/// A DOM whose element 5 is node `b`.
fn dom_of(b: usize) -> lilyframe_host::scripts::Dom {
    lilyframe_host::scripts::Dom {
        href: "file:///index.html".into(),
        document: r##"{"i":0,"t":"#document","a":{},"c":[]}"##.into(),
        map: vec![(5, b as i32)],
        sources: Default::default(),
    }
}
