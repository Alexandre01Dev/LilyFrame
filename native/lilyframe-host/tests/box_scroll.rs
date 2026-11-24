//! Boxes of the page that scroll (overflow: auto; the C# host's 90a02fdd, BoxScrollTests): `Document::scroll` moves their
//! content in the display list (the core's offsets, document ABI 18), clamped to how far they scroll; the wheel over one
//! moves it until its end, then the page (scroll chaining); its bars are drawn in its scrollport, their thumb dragged and
//! their track pressed. Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::{keys, Pointer, PointerKind};
use lilyframe_host::scroll::ScrollBehavior;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View, ViewOptions};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn image_size(&self, _: &str) -> Option<(u32, u32)> {
        None
    }
    fn has_image(&self, _: &str) -> bool {
        false
    }
    fn is_svg(&self, _: &str) -> bool {
        false
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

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
