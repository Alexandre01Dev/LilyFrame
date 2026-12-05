//! Stacking contexts in the view's paint order (CSS 2 Appendix E, `paint_order.rs`): a positioned box with z-index
//! auto is painted as if it were a context, but the contexts inside it belong to the context it is in. Laid out by
//! the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// A page's scroll limit is its content's height snapped to whole pixels, as Edge 158's (Blink snaps a scroller's
/// contents): 1241.984375 px of content in a view 1000 high scroll to 242, 1241.25 to 241, 1241.5 to 242; content that
/// fits does not scroll.
#[test]
fn a_page_scrolls_to_its_content_s_height_snapped_to_pixels() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    for (height, limit) in [("1241.984375px", 242.0), ("1241.25px", 241.0), ("1241.5px", 242.0), ("1242px", 242.0), ("999.6px", 0.0)] {
        let page = format!(
            r#"<!doctype html><html><body style="margin: 0"><div style="height: {height}; background: #eee"></div></body></html>"#
        );
        let dir = std::env::temp_dir().join(format!("lilyframe-host-scroll-max-{}-{}", height.replace('.', "_"), std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap().view;
        let mut list = DrawList::new();
        view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 1000.0, 1000.0), 1.0).expect("a frame");
        assert_eq!(view.max_scroll_y(), limit, "{height}");
    }
}
