//! A window resized past a media query that changes the root element's or the body's overflow or gutter: the viewport's
//! are those of a page opened at that size. Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::ScrollbarStyle;
use lilyframe_host::view::ViewOptions;

#[path = "support/glyphless_host.rs"]
mod glyphless_host;
use glyphless_host::FakeHost;

/// Where the red box of the page ends, as wide as its window, at each of these widths in turn, and the viewport's
/// overflow word there.
fn walked(folder: &str, widths: &[f64]) -> Vec<(f32, u32, u32)> {
    let options = ViewOptions { scrollbar: ScrollbarStyle::windows11(), ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(folder, "index.html", widths[0], 600.0, Some(options)).unwrap();
    let mut seen = Vec::new();
    for &width in widths {
        // (Twice: what a resize puts off is there at the next frame.)
        let mut list = DrawList::new();
        for _ in 0..2 {
            list = DrawList::new();
            opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, width as f32, 600.0), 1.0).expect("a frame");
        }
        let red = list.items.iter().find(|i| i.rgba == 0xFF0000FF).expect("the red box").rect;
        let page = &opened.view.page;
        let root = &page.nodes[page.root()].style;
        seen.push((red.x + red.w, root.overflow_y(), root.kept_gutters()));
    }
    seen
}

#[test]
fn a_resize_that_changes_the_roots_overflow_changes_the_viewports() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-viewport-resize-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    for (rule, height) in [
        ("html { overflow: hidden }", 2000),
        ("body { overflow: hidden }", 2000),
        ("html { overflow-y: scroll }", 100),
        ("html { scrollbar-gutter: stable }", 100),
    ] {
        let page = format!(
            "<!doctype html><html><head><style>body {{ margin: 0 }} #r {{ height: {height}px; background: red }} @media (max-width: 599px) {{ {rule} }}</style></head><body><div id=r></div></body></html>"
        );
        std::fs::write(dir.join("index.html"), page).unwrap();
        let widths = [800.0, 500.0, 700.0, 400.0];
        let opened_there: Vec<_> = widths.iter().map(|&w| walked(&folder, &[w])[0]).collect();
        assert_eq!(walked(&folder, &widths), opened_there, "{rule}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
