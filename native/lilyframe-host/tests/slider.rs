//! A slider moved by the user in a page without scripts, its values those Chromium 152 gives for the same presses, moves
//! and keys (a slider of its own size: 129 x 16 px, its thumb's middle going 113 px).
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::View;
use lilyframe_host::keys::{DOWN, END, HOME, LEFT, PAGE_DOWN, PAGE_UP, PRESS, RIGHT, UP};
use lilyframe_host::{Pointer, PointerKind};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

struct Page {
    view: View,
    dir: std::path::PathBuf,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Page {
    fn new(name: &str, body: &str) -> Page {
        let dir = std::env::temp_dir().join(format!("lf-slider-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = format!("<!doctype html><html><head><style>body {{ margin: 0 }} input {{ position: absolute; left: 50px; top: 50px; margin: 0 }}</style></head><body>{body}</body></html>");
        std::fs::write(dir.join("index.html"), page).unwrap();
        let view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
        let mut page = Page { view, dir };
        page.draw();
        page
    }

    fn draw(&mut self) {
        self.view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).unwrap();
    }

    fn node(&self, id: &str) -> usize {
        self.view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no {id}"))
    }

    fn value(&self, id: &str) -> f64 {
        self.view.page.nodes[self.node(id)].gauge.as_ref().unwrap().value
    }

    fn point(&mut self, kind: PointerKind, x: f32, y: f32) {
        self.view.pointer(&mut FakeHost, Pointer { kind, x, y, button: 0, notches: 0.0, shift: false });
    }

    /// A press and a release at a place of the window; the value then.
    fn click(&mut self, id: &str, x: f32, y: f32) -> f64 {
        self.point(PointerKind::Down, x, y);
        self.point(PointerKind::Up, x, y);
        self.value(id)
    }

    fn key(&mut self, key: i32) {
        self.view.key(&mut FakeHost, key, PRESS, 0);
    }

    /// What a page's logic is told since the last time: the `input` events' values, then the `change` events'.
    fn told(&mut self) -> (Vec<String>, Vec<String>) {
        let values = |all: Vec<(usize, String)>| all.into_iter().map(|(_, v)| v).collect();
        (values(self.view.take_field_inputs()), values(self.view.take_form_inputs()))
    }
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|w| w.to_string()).collect()
}

#[test]
fn a_press_brings_the_thumb_and_a_drag_takes_it_along() {
    let mut p = Page::new("drag", "<input type=range id=s>");
    p.point(PointerKind::Down, 150.0, 58.0);
    assert_eq!(p.value("s"), 81.0);
    assert_eq!(p.view.doc.focused().0, Some(p.node("s")), "a press gives it the focus");
    assert_eq!(p.told(), (words(&["81"]), vec![]));
    // Followed wherever the pointer goes, off its box too; `change` once, at the release.
    p.point(PointerKind::Move, 70.0, 300.0);
    p.point(PointerKind::Move, 0.0, 0.0);
    p.point(PointerKind::Move, 80.0, 58.0);
    p.point(PointerKind::Up, 80.0, 58.0);
    assert_eq!(p.told(), (words(&["11", "0", "19"]), words(&["19"])));
    p.point(PointerKind::Move, 150.0, 58.0);
    assert_eq!(p.value("s"), 19.0, "let go");
    // On the thumb, a press moves nothing until the pointer does; back where it was, nothing changed.
    assert_eq!(p.click("s", 82.0, 58.0), 19.0);
    p.point(PointerKind::Down, 82.0, 58.0);
    p.point(PointerKind::Move, 120.0, 58.0);
    p.point(PointerKind::Move, 79.5, 58.0);
    p.point(PointerKind::Up, 79.5, 58.0);
    assert_eq!(p.told(), (words(&["55", "19"]), vec![]));
}

/// A state's rule, or a width's, styles it again where the user moved it.
#[test]
fn a_slider_styled_again_stays_where_it_was_moved() {
    let mut p = Page::new("styled", "<style>input:hover { outline: 1px solid red } input:focus { background: red } @media (max-width: 500px) { input { top: 60px } }</style><input type=range id=s value=30>");
    p.point(PointerKind::Move, 150.0, 58.0);
    assert_eq!(p.click("s", 150.0, 58.0), 81.0);
    p.draw();
    for (x, y) in [(400.0, 400.0), (100.0, 58.0), (400.0, 400.0)] {
        p.point(PointerKind::Move, x, y);
        p.draw();
        assert_eq!(p.value("s"), 81.0);
    }
    p.view.doc.focus(&p.view.page, None, false);
    p.draw();
    p.view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 600.0), 1.0).unwrap();
    assert_eq!(p.value("s"), 81.0);
    assert_eq!(p.click("s", 58.0, 68.0), 0.0);
}

#[test]
fn a_disabled_slider_stays_where_it_is() {
    let mut p = Page::new("disabled", "<input type=range id=s disabled><fieldset disabled><input type=range id=t style='top: 100px'></fieldset>");
    assert_eq!((p.click("s", 150.0, 58.0), p.click("t", 150.0, 108.0)), (50.0, 50.0));
    p.key(RIGHT);
    assert_eq!((p.value("s"), p.told()), (50.0, (vec![], vec![])));
}

#[test]
fn a_slider_moves_along_its_lines_and_through_its_transformations() {
    // 30 px from the left or the top of its box.
    let mut wrong = Vec::new();
    for (css, x, y, value) in [
        ("", 80.0, 58.0, 39.0),
        ("direction: rtl", 80.0, 58.0, 161.0),
        ("writing-mode: vertical-lr", 58.0, 80.0, 39.0),
        ("writing-mode: vertical-rl", 58.0, 80.0, 39.0),
        ("writing-mode: vertical-lr; direction: rtl", 58.0, 80.0, 161.0),
        ("writing-mode: sideways-lr", 58.0, 80.0, 161.0),
        ("writing-mode: sideways-lr; direction: rtl", 58.0, 80.0, 39.0),
        ("transform: translate(100px, 20px)", 180.0, 78.0, 39.0),
        ("transform: scale(2); transform-origin: 0 0", 110.0, 66.0, 39.0),
        // Turned upwards about its middle (114.5, 58): 30 px from its start is 34.5 px under it.
        ("transform: rotate(-90deg)", 114.5, 92.5, 39.0),
        ("padding: 0 10px; border: 5px solid", 95.0, 63.0, 39.0),
    ] {
        let mut p = Page::new("ways", &format!("<div style='transform: translate(0, 0)'><input type=range id=s max=200 style='{css}'></div>"));
        let got = p.click("s", x, y);
        if got != value {
            wrong.push(format!("{css:?}: {got}, not {value}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn keys_move_the_focused_slider() {
    let mut p = Page::new("keys", "<input type=range id=s min=0 max=1 step=0.1 value=0.2><p style='height: 4000px'>");
    let node = p.node("s");
    p.view.doc.focus(&p.view.page, Some(node), false);
    for (key, value) in [(RIGHT, 0.3), (UP, 0.4), (LEFT, 0.3), (DOWN, 0.2), (PAGE_UP, 0.3), (PAGE_DOWN, 0.2), (END, 1.0), (HOME, 0.0)] {
        p.key(key);
        let text = value.to_string();
        assert_eq!((p.value("s"), p.told()), (value, (vec![text.clone()], vec![text])), "{key}");
    }
    // At its least, a key that would take it lower tells nothing, and scrolls the page no more than the others.
    for key in [DOWN, HOME, PAGE_DOWN] {
        p.key(key);
    }
    p.draw();
    assert_eq!((p.value("s"), p.told(), p.view.scroll_y()), (0.0, (vec![], vec![]), 0.0));
    // The keys that raise it, by where its lines go and start: of right, left, up and down.
    let mut wrong = Vec::new();
    for (css, more) in [
        ("", [true, false, true, false]),
        ("direction: rtl", [false, true, true, false]),
        ("writing-mode: vertical-lr", [true, false, false, true]),
        ("writing-mode: vertical-rl", [true, false, false, true]),
        ("writing-mode: vertical-lr; direction: rtl", [true, false, true, false]),
        ("writing-mode: vertical-rl; direction: rtl", [true, false, true, false]),
        ("writing-mode: sideways-lr", [false, true, true, false]),
        ("writing-mode: sideways-lr; direction: rtl", [false, true, false, true]),
        ("writing-mode: sideways-rl", [true, false, false, true]),
    ] {
        for (key, more) in [RIGHT, LEFT, UP, DOWN].into_iter().zip(more) {
            let mut p = Page::new("ways-of-keys", &format!("<input type=range id=s style='{css}'>"));
            let node = p.node("s");
            p.view.doc.focus(&p.view.page, Some(node), false);
            p.key(key);
            if p.value("s") != if more { 51.0 } else { 49.0 } {
                wrong.push(format!("{css:?}, {key}: {}", p.value("s")));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
