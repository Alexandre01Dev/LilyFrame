//! LilyFrame's own bar on Windows: Windows 11's thin overlay one (`ScrollbarStyle::fluent`), no more Windows' classic
//! bar with its arrows in a LilyFrame page. The window's bar and a box's take no room, are a 3 px pill along the edge,
//! no arrows; a page's `scrollbar-width`, `scrollbar-color` and `::-webkit-scrollbar` style them. Laid out by the real
//! core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Item, ItemKind, Rect};
use lilyframe_host::scrollbar::{ScrollbarKind, ScrollbarStyle};
use lilyframe_host::{Pointer, PointerKind};

#[path = "support/arial.rs"]
mod arial;
#[path = "support/glyphless_host.rs"]
mod glyphless_host;
use glyphless_host::FakeHost;

/// The page's items in an 800 by 600 window, with the host's own options (its platform's bar): as it opens, then after
/// the wheel turned a little at each of `wheels` (in turn, a frame after each).
fn items(name: &str, html: &str, wheels: &[(f32, f32)]) -> Vec<Vec<Item>> {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-thin-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), html).unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let bounds = Rect::new(0.0, 0.0, 800.0, 600.0);
    let mut frames = Vec::new();
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, bounds, 1.0).expect("a frame");
    frames.push(list.items.clone());
    for &(x, y) in wheels {
        opened.view.pointer(&mut FakeHost, Pointer { kind: PointerKind::Scroll, x, y, button: 0, notches: 0.2, shift: false });
        let mut list = DrawList::new();
        opened.view.frame(&mut FakeHost, &mut list, bounds, 1.0).expect("a frame");
        frames.push(list.items.clone());
    }
    std::fs::remove_dir_all(&dir).ok();
    frames
}

/// The rectangles drawn in the strip `x0..x1` across the window's height that are not the page's own colours (`page`).
fn bars(items: &[Item], x0: f32, x1: f32, page: &[u32]) -> Vec<Item> {
    items
        .iter()
        .filter(|i| i.kind == ItemKind::Rect && i.rect.x >= x0 && i.rect.x + i.rect.w <= x1 + 0.01 && !page.contains(&i.rgba))
        .cloned()
        .collect()
}

#[test]
fn windows_bar_is_the_thin_overlay_one() {
    let bar = ScrollbarStyle::platform();
    if cfg!(windows) {
        assert_eq!(bar.kind, ScrollbarKind::Fluent);
    }
    let fluent = ScrollbarStyle::fluent();
    // No room, no arrows, a 3 px pill (8 px under the pointer), gone a second after the last move.
    assert_eq!((fluent.gutter, fluent.thin_gutter(), fluent.arrow_length, fluent.arrow_shape.is_none()), (0.0, 0.0, 0.0, true));
    assert_eq!((fluent.thumb_width, fluent.thumb_hover_width, fluent.thumb_radius, fluent.hide_after), (3.0, 8.0, -1.0, 1.0));
    // Light on a dark page, as the macOS overlay bar.
    assert!(fluent.follows_background() && fluent.on_dark().thumb != fluent.thumb);
    assert_eq!(ScrollbarStyle::parse("thin"), Some(fluent.clone()));
    // A page's thin bar stays as thin; its colour is the page's.
    let spec = lilyframe_compiler::computed::CompiledScrollbar { thin: true, thumb: Some(0x4CC2FFFF), ..Default::default() };
    let styled = fluent.styled(&spec, 0.0);
    assert_eq!((styled.thumb_width, styled.thumb_hover_width, styled.thumb), (3.0, 8.0, 0x4CC2FFFF));
    assert!(!styled.follows_background());
}

#[test]
#[cfg_attr(not(windows), ignore = "Windows' own scroll bars")]
fn a_page_and_its_box_have_thin_bars_and_no_classic_one() {
    if !arial::there() {
        return;
    }
    let page = r#"<!doctype html><html><body style="margin: 0; background: rgb(255, 255, 255)">
        <div style="width: 780px; margin: 0 auto; height: 2000px; background: rgb(255, 0, 0)">
        <div style="position: absolute; left: 100px; top: 100px; width: 200px; height: 100px; overflow: auto; background: rgb(0, 255, 0)">
        <div style="height: 500px"></div></div>
        <div style="position: absolute; left: 400px; top: 100px; width: 200px; height: 100px; overflow: auto; background: rgb(0, 255, 0);
                    scrollbar-color: rgb(76, 194, 255) transparent"><div style="height: 500px"></div></div>
        <div style="position: absolute; left: 100px; top: 300px; width: 200px; height: 100px; overflow: auto; background: rgb(0, 255, 0);
                    scrollbar-width: none"><div style="height: 500px"></div></div>
        </div></body></html>"#;
    // The wheel over each box (a little: the boxes keep their place), then over the page.
    let frames = items("page", page, &[(150.0, 150.0), (450.0, 150.0), (150.0, 350.0), (700.0, 500.0)]);
    let colours = [0xFFFFFFFF, 0xFF0000FF, 0x00FF00FF];
    // The page centred in the whole window: its bar takes no room.
    let red = frames[0].iter().find(|i| i.rgba == 0xFF0000FF).expect("the red column");
    assert_eq!(red.rect.x, 10.0);
    // As it opens, no bar at all (as Edge's overlay bars), the window's or a box's.
    for (x0, x1) in [(780.0, 800.0), (280.0, 300.0), (580.0, 600.0)] {
        assert!(bars(&frames[0], x0, x1, &colours).is_empty(), "{:?}", bars(&frames[0], x0, x1, &colours));
    }
    // The first box's bar once it moved: a pill 3 px wide inside its right edge, over its content (its width kept), no
    // track, no arrows.
    let first = bars(&frames[1], 280.0, 300.0, &colours);
    assert_eq!(first.len(), 1, "the thumb alone: {first:?}");
    assert_eq!((first[0].rect.x, first[0].rect.w, first[0].radius), (295.0, 3.0, 1.5));
    // The second's in the page's colour.
    let second = bars(&frames[2], 580.0, 600.0, &colours);
    assert_eq!(second.len(), 1, "{second:?}");
    assert_eq!(second[0].rgba, 0x4CC2FFFF);
    // The third's none at all, moved or not.
    assert!(frames[3].iter().all(|i| !(i.rect.y >= 300.0 && i.rect.y < 400.0 && i.rect.x >= 280.0 && i.rect.x < 300.0 && !colours.contains(&i.rgba))));
    // The window's once the page moved: the same pill, 2 px from the window's edge.
    let window = bars(&frames[4], 780.0, 800.0, &colours);
    assert_eq!(window.len(), 1, "the thumb alone: {window:?}");
    assert_eq!((window[0].rect.x, window[0].rect.w, window[0].radius), (795.0, 3.0, 1.5));
}

#[test]
#[cfg_attr(not(windows), ignore = "Windows' own scroll bars")]
fn a_page_s_own_webkit_bar_is_drawn_as_it_asks() {
    if !arial::there() {
        return;
    }
    let page = r#"<!doctype html><html><head><style>
        #b::-webkit-scrollbar { width: 6px } #b::-webkit-scrollbar-thumb { background: rgb(0, 0, 255); border-radius: 3px }
        </style></head><body style="margin: 0; background: rgb(255, 255, 255)">
        <div id="b" style="position: absolute; left: 100px; top: 100px; width: 200px; height: 100px; overflow: auto; background: rgb(0, 255, 0)">
        <div style="height: 500px"></div></div></body></html>"#;
    let frames = items("webkit", page, &[]);
    // Its own room (6 px) and thumb, shown as it opens (a bar of the page's own is never an overlay one).
    let thumb = frames[0].iter().find(|i| i.rgba == 0x0000FFFF).expect("its thumb");
    assert_eq!((thumb.rect.x, thumb.rect.w), (294.0, 6.0));
}
