//! A box that scrolls and whose lines go right to left has its vertical bar on its left, as Edge's on Windows (Edge 159,
//! measured: a box of 100 x 60 with 3 of padding and 2 of border, its content 200 x 200: `clientLeft` 17, `scrollLeft` from
//! -115 to 0); a vertical writing mode's is on the right whatever its direction. It was drawn on the right, over the start
//! of its lines, and its content stopped 15 px short. Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scroll::ScrollBehavior;
use lilyframe_host::scrollbar::ScrollbarStyle;
use lilyframe_host::view::{View, ViewOptions};
use lilyframe_host::{Pointer, PointerKind};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list
}

#[test]
fn a_right_to_left_box_has_its_vertical_bar_on_its_left() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-rtl-bars-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (style, left, (least_x, most_x), (least_y, most_y)) in [
        ("", false, (0.0, 115.0), (0.0, 155.0)),
        ("direction: rtl", true, (-115.0, 0.0), (0.0, 155.0)),
        ("direction: rtl; display: flex", true, (-115.0, 0.0), (0.0, 155.0)),
        ("direction: rtl; display: flex; flex-direction: row-reverse", true, (0.0, 115.0), (0.0, 155.0)),
        ("writing-mode: vertical-rl", false, (-115.0, 0.0), (0.0, 155.0)),
        ("writing-mode: vertical-rl; direction: rtl", false, (-115.0, 0.0), (-155.0, 0.0)),
    ] {
        let page = format!(
            "<!doctype html><html><body style=\"margin: 0\"><div id=box style=\"margin: 100px; width: 100px; height: 60px; padding: 3px; border: 2px solid; overflow: scroll; {style}\">\
             <div style=\"width: 200px; height: 200px; flex: none\"></div></div></body></html>"
        );
        std::fs::write(dir.join("index.html"), page).unwrap();
        let options = ViewOptions { behavior: ScrollBehavior::instant(), scrollbar: ScrollbarStyle::windows11(), ..ViewOptions::default() };
        let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, Some(options)).unwrap();
        let view = &mut opened.view;
        let list = draw(view);
        let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("box")).unwrap();
        let state = view.doc.scroll_state(n).unwrap();
        assert_eq!(((state.min_x, state.max_x), (state.min_y, state.max_y)), ((least_x, most_x), (least_y, most_y)), "{style}");
        let (b, _) = view.doc.read_box(n).unwrap();
        assert_eq!(b.client_width, 91.0, "{style}");
        // Its bars: the vertical one 15 wide inside its border, the sideways one beside it.
        let (upright, sideways) = view.box_geometry.iter().find(|g| g.0 == n).map(|g| (g.1.bar, g.2.bar)).expect("its bars");
        let x = if left { 102.0 } else { 193.0 };
        assert_eq!((upright.x, upright.w), (x, 15.0), "{style}");
        assert_eq!((sideways.x, sideways.w), (if left { 117.0 } else { 102.0 }, 91.0), "{style}");
        let end = list.items.iter().map(|i| i.rect).filter(|r| (r.x, r.y, r.w, r.h) == (x, 153.0, 15.0, 15.0)).count();
        assert_eq!(end, 1, "{style}: the corner between them");
        // Pressed there, under its thumb, it scrolls; not where the other side's would be.
        let press = |view: &mut View, x: f32| {
            view.doc.scroll(n, 0.0, least_y);
            draw(view);
            for kind in [PointerKind::Down, PointerKind::Up] {
                view.pointer(&mut FakeHost, Pointer { kind, x, y: 140.0, button: 0, notches: 0.0, shift: false });
            }
            draw(view);
            view.doc.scroll_state(n).unwrap().y != least_y
        };
        assert!(press(view, x + 7.0), "{style}: its track is pressed");
        assert!(!press(view, if left { 200.0 } else { 109.0 }), "{style}: nothing on the other side");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
