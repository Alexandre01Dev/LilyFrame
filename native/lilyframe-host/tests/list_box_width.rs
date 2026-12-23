//! A list box (`<select multiple>`, `size=3`) is as wide as its widest option and its scrollbar's room, counted once: the
//! compiler gave the core that room in the list's own width, and the core adds it to what scrolls (Edge 159, probed: 50.7
//! wide around options of 33.7, with 2 of borders and 15 of bar; 65.7 before. WPT css-contain
//! `contain-size-select-elem-004`). Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::ScrollbarStyle;
use lilyframe_host::view::ViewOptions;

#[path = "support/glyphless_host.rs"]
mod glyphless_host;
use glyphless_host::FakeHost;

/// The width and height of the red box that fits a list box, in a window with `bar`.
fn list_size(folder: &str, bar: ScrollbarStyle) -> (f32, f32) {
    let options = ViewOptions { scrollbar: bar, ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(folder, "index.html", 800.0, 600.0, Some(options)).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    let red = list.items.iter().find(|i| i.rgba == 0xFF0000FF).expect("the red box").rect;
    (red.w, red.h)
}

#[test]
fn a_list_box_counts_its_scrollbar_once() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-list-box-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    for (attributes, vertical) in [
        ("multiple", false),
        ("size=3", false),
        ("multiple style=\"contain: size\"", false),
        ("multiple style=\"writing-mode: vertical-rl\"", true),
    ] {
        let page = format!(
            "<!doctype html><html><body style=\"margin: 0\"><div style=\"float: left; background: red\"><select {attributes} ><option>aaaa</option><option>b</option></select></div></body></html>"
        );
        std::fs::write(dir.join("index.html"), page).unwrap();
        let (with, without) = (list_size(&folder, ScrollbarStyle::windows11()), list_size(&folder, ScrollbarStyle::macos()));
        let bar = (with.0 - without.0, with.1 - without.1);
        // (Its bar is under the lines of a vertical one.)
        let expected = if vertical { (0.0, 15.0) } else { (15.0, 0.0) };
        assert!((bar.0 - expected.0).abs() <= 1.0 && (bar.1 - expected.1).abs() <= 1.0, "{attributes}: {with:?} with a bar, {without:?} without");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
