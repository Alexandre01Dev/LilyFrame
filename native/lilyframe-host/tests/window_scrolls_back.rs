//! A window whose page goes on to the left of where it starts, or above it (an `html` or a `body` of `direction: rtl`, of a
//! vertical writing mode): it scrolls there, from a negative offset to 0, as Edge 159's (measured, in a window of 800 x 600
//! with classic bars). It could not be scrolled at all: what is there was out of reach. An ordinary page scrolls as before.
//! Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scroll::ScrollBehavior;
use lilyframe_host::scrollbar::ScrollbarStyle;
use lilyframe_host::view::{View, ViewOptions};
use lilyframe_host::{keys, Pointer, PointerKind};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

const RED: u32 = 0xFF0000FF;

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list
}

fn opened(name: &str, page: &str) -> Option<lilyframe_host::Opened> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-scrolls-back-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let behavior = ScrollBehavior { lines_per_notch: Some(3), ..ScrollBehavior::instant() };
    let options = ViewOptions { behavior, scrollbar: ScrollbarStyle::windows11(), ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, Some(options)).unwrap();
    // (Where its iframes' pages are looked for: before its first frame, which starts them.)
    opened.view.frame_site = Some(lilyframe_host::frames::FrameSite { root: ".".into(), directory: ".".into() });
    draw(&mut opened.view);
    let _ = std::fs::remove_dir_all(&dir);
    Some(opened)
}

/// A page 2000 x 1500, a red box 500 left of the window's left edge, one fixed in it and one that sticks to its top.
fn page(html: &str, body: &str) -> String {
    format!(
        "<!doctype html><html {html}><head><style>body {{ margin: 0 }}</style></head><body {body}><div id=wide style=\"width: 2000px; height: 1500px\"></div>\
         <div id=red style=\"position: absolute; background: red; width: 40px; height: 30px; left: -500px; top: 100px\"></div>\
         <div id=fix style=\"position: fixed; left: 10px; top: 20px; width: 15px; height: 15px; background: blue\"></div></body></html>"
    )
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn place(view: &mut View, id: &str) -> (f64, f64) {
    let node = node(view, id);
    let b = view.box_shown(node).unwrap();
    (b[0], b[1])
}

fn scroll_to(view: &mut View, x: f32, y: f32) -> (f32, f32) {
    view.set_scroll_x(x);
    view.set_scroll_y(y);
    draw(view);
    (view.scroll_x(), view.scroll_y())
}

fn at(kind: PointerKind, x: f32, y: f32, notches: f32) -> Pointer {
    Pointer { kind, x, y, button: 0, notches, shift: false }
}

#[test]
fn the_window_scrolls_to_where_its_page_goes() {
    // Where each page's box, 2000 x 1500, is at rest, and how far the window goes from one end to the other.
    for (name, html, body, wide, least, most) in [
        ("ordinary", "", "", (0.0, 0.0), (0.0, 0.0), (1215.0, 915.0)),
        ("html rtl", "dir=rtl", "", (-1215.0, 0.0), (-1215.0, 0.0), (0.0, 915.0)),
        ("body rtl", "", "dir=rtl", (-1215.0, 0.0), (-1215.0, 0.0), (0.0, 915.0)),
        ("html vertical-rl", "style=\"writing-mode: vertical-rl\"", "", (-1215.0, 0.0), (-1215.0, 0.0), (0.0, 915.0)),
        ("html vertical-lr rtl", "style=\"writing-mode: vertical-lr; direction: rtl\"", "", (0.0, -915.0), (0.0, -915.0), (1215.0, 0.0)),
    ] {
        let Some(mut opened) = opened(&name.replace(' ', "-"), &page(html, body)) else { return };
        let view = &mut opened.view;
        assert_eq!((view.scroll_x(), view.scroll_y()), (0.0, 0.0), "{name}: at rest");
        assert_eq!(place(view, "wide"), wide, "{name}");
        assert_eq!(scroll_to(view, -9999.0, -9999.0), least, "{name}");
        assert_eq!(place(view, "wide"), (wide.0 - f64::from(least.0), wide.1 - f64::from(least.1)), "{name}: at its least");
        assert_eq!(place(view, "fix"), (10.0, 20.0), "{name}: what is fixed stays");
        assert_eq!(scroll_to(view, 9999.0, 9999.0), most, "{name}");
        assert_eq!(place(view, "fix"), (10.0, 20.0), "{name}: what is fixed stays");
    }
    // A flex container's order is not the page's way.
    let Some(mut opened) = opened("row-reverse", &page("", "style=\"display: flex; flex-direction: row-reverse\"")) else { return };
    assert_eq!(scroll_to(&mut opened.view, -300.0, -300.0), (0.0, 0.0));
}

#[test]
fn what_is_left_of_the_window_is_drawn_and_pressed_once_scrolled_to() {
    let Some(mut opened) = opened("red", &page("dir=rtl", "")) else { return };
    let view = &mut opened.view;
    assert_eq!(scroll_to(view, -600.0, 0.0), (-600.0, 0.0));
    let red = draw(view).items.iter().find(|i| i.rgba == RED).expect("the red box is drawn").rect;
    assert_eq!((red.x, red.y), (100.0, 100.0));
    assert_eq!(view.node_at(110.0, 110.0), Some(node(view, "red")));
    assert_ne!(view.node_at(200.0, 110.0), Some(node(view, "red")));
}

#[test]
fn the_wheel_the_keys_and_the_bars_go_the_way_they_do_on_any_page() {
    let Some(mut opened) = opened("keys", &page("dir=rtl", "")) else { return };
    let view = &mut opened.view;
    // The wheel sideways: left to what is there, right back to 0.
    view.wheel_sideways(-1.0);
    let left = view.scroll_x();
    assert!(left < 0.0, "{left}");
    view.wheel_sideways(5.0);
    assert_eq!(view.scroll_x(), 0.0);
    // The wheel down goes down only; End and Home move the page up and down only.
    view.pointer(&mut FakeHost, at(PointerKind::Scroll, 300.0, 300.0, 1.0));
    assert!(view.scroll_y() > 0.0 && view.scroll_x() == 0.0);
    view.set_scroll_x(-200.0);
    view.key(&mut FakeHost, keys::END, keys::PRESS, 0);
    draw(view);
    assert_eq!((view.scroll_x(), view.scroll_y()), (-200.0, 915.0));
    view.key(&mut FakeHost, keys::HOME, keys::PRESS, 0);
    draw(view);
    assert_eq!((view.scroll_x(), view.scroll_y()), (-200.0, 0.0));
    // The sideways bar's thumb: at its right end at rest, dragged to its left one.
    scroll_to(view, 0.0, 0.0);
    let grey = |view: &mut View, y: f32| -> Vec<Rect> { draw(view).items.iter().filter(|i| i.rect.y >= y && i.rect.w > 60.0 && i.rect.w < 700.0).map(|i| i.rect).collect() };
    let thumb = |view: &mut View| grey(view, 586.0).into_iter().max_by(|a, b| a.w.total_cmp(&b.w)).expect("the thumb");
    let rest = thumb(view);
    assert!(rest.x + rest.w > 740.0, "{rest:?}");
    let (x, y) = (rest.x + rest.w / 2.0, 592.0);
    view.pointer(&mut FakeHost, at(PointerKind::Down, x, y, 0.0));
    view.pointer(&mut FakeHost, at(PointerKind::Move, x - 700.0, y, 0.0));
    view.pointer(&mut FakeHost, at(PointerKind::Up, x - 700.0, y, 0.0));
    assert_eq!(view.scroll_x(), -1215.0);
    let far = thumb(view);
    assert!(far.x < 40.0 && far.w == rest.w, "{far:?}");
}

#[test]
fn a_page_that_starts_at_the_bottom_scrolls_up_from_there() {
    let Some(mut opened) = opened("up", &page("style=\"writing-mode: vertical-lr; direction: rtl\"", "")) else { return };
    let view = &mut opened.view;
    view.key(&mut FakeHost, keys::HOME, keys::PRESS, 0);
    draw(view);
    assert_eq!(view.scroll_y(), -915.0);
    view.key(&mut FakeHost, keys::END, keys::PRESS, 0);
    draw(view);
    assert_eq!(view.scroll_y(), 0.0);
    view.pointer(&mut FakeHost, at(PointerKind::Scroll, 300.0, 300.0, -1.0));
    assert!(view.scroll_y() < 0.0);
}

/// What sticks to the window's top does on a page that goes left too.
#[test]
fn what_sticks_to_the_top_stays_there() {
    let html = "<!doctype html><html dir=rtl><head><style>body { margin: 0 }</style></head><body><div id=stick style=\"position: sticky; top: 5px; width: 25px; height: 25px\"></div><div style=\"width: 2000px; height: 1500px\"></div></body></html>";
    let Some(mut opened) = opened("stick", html) else { return };
    let view = &mut opened.view;
    let (x, _) = place(view, "stick");
    scroll_to(view, -300.0, 400.0);
    assert_eq!(place(view, "stick"), (x + 300.0, 5.0));
}

/// A press on a page scrolled sideways, an ordinary one too, is on what is drawn there: it was on what is there before the
/// scroll, with or without a box fixed in the window.
#[test]
fn a_page_scrolled_sideways_is_pressed_where_it_is_drawn() {
    let boxes = "<div style=\"width: 3000px; height: 900px\"></div><a id=a style=\"position: absolute; left: 1000px; top: 100px; width: 50px; height: 50px; background: red\"></a>";
    let fixed = "<div style=\"position: fixed; right: 0; top: 0; width: 5px; height: 5px\"></div>";
    for (name, body) in [("plain", boxes.to_string()), ("fixed", format!("{boxes}{fixed}"))] {
        let html = format!("<!doctype html><html><body style=\"margin: 0\">{body}</body></html>");
        let Some(mut opened) = opened(&format!("press-{name}"), &html) else { return };
        let view = &mut opened.view;
        assert_eq!(scroll_to(view, 900.0, 60.0), (900.0, 60.0));
        assert_eq!(view.node_at(110.0, 50.0), Some(node(view, "a")), "{name}");
        assert_ne!(view.node_at(200.0, 50.0), Some(node(view, "a")), "{name}");
    }
}

/// An iframe's page is a window of its own: it scrolls to the left where it goes, under the pointer.
#[test]
fn an_iframes_page_scrolls_back_too() {
    let inner = "&lt;!doctype html&gt;&lt;html dir=rtl&gt;&lt;body style='margin: 0'&gt;&lt;div style='width: 900px; height: 50px'&gt;&lt;/div&gt;&lt;div style='position: absolute; left: -100px; top: 60px; width: 40px; height: 30px; background: red'&gt;&lt;/div&gt;";
    let html = format!("<!doctype html><html><body style=\"margin: 0\"><iframe style=\"width: 300px; height: 200px; border: 0\" srcdoc=\"{inner}\"></iframe></body></html>");
    let Some(mut opened) = opened("iframe", &html) else { return };
    let view = &mut opened.view;
    let red = |view: &mut View| draw(view).items.iter().filter(|i| i.rgba == RED && i.rect.w == 40.0).map(|i| i.rect.x).next();
    draw(view);
    assert!(red(view).is_none_or(|x| x < 0.0), "out of sight at first");
    view.pointer(&mut FakeHost, at(PointerKind::Move, 150.0, 100.0, 0.0));
    view.wheel_sideways(-2.0);
    let x = red(view).expect("scrolled to");
    assert!(x >= 0.0, "{x}");
    assert_eq!(view.scroll_x(), 0.0);
    // The other way, back to where it starts and no further.
    view.wheel_sideways(9.0);
    assert!(red(view).is_none_or(|x| x < 0.0));
}

/// A page compiled again (its window sized, a style sheet come) stays where it was scrolled, sideways too.
#[test]
fn a_page_compiled_again_stays_where_it_was() {
    for (name, html, x) in [("rtl", "dir=rtl", -400.0), ("ordinary", "", 400.0)] {
        let (Some(mut first), Some(second)) = (opened(&format!("again-{name}"), &page(html, "")), opened(&format!("again2-{name}"), &page(html, ""))) else { return };
        assert_eq!(scroll_to(&mut first.view, x, 300.0), (x, 300.0));
        first.view.replace_page(second.view.page, &[]).unwrap();
        draw(&mut first.view);
        assert_eq!((first.view.scroll_x(), first.view.scroll_y()), (x, 300.0), "{name}");
    }
}
