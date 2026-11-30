//! An overlay scroll bar shown at rest before it fades (macOS's, a second) changes nothing on screen until it fades: the
//! view says when that is (`wake_at`) instead of animating all along, and a page with nothing to scroll draws no bar at
//! all. A view counted the bar as animating, so its host asked for frames that drew the same picture, as fast as it
//! could, for the second and a quarter after a page opened or scrolled: a window's WebContentsView pages, opened while
//! the window runs, spun a core that long each (`view_pages.rs`).

use std::time::{Duration, Instant};

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::{ScrollbarStyle, Textures};
use lilyframe_host::view::{Glyph, Host, ImageTexture, View, ViewOptions};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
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

/// A page of this height opened in a 300x200 view with macOS's overlay bars, laid out once; when it was opened.
fn opened(name: &str, height: u32) -> (View, Instant) {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-overlay-bars-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        format!("<!doctype html><html><body style=\"margin:0\"><div style=\"height:{height}px;background:#08f\"></div></body></html>"),
    )
    .unwrap();
    let at = Instant::now();
    let opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 300.0, 200.0, Some(ViewOptions::default())).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let mut view = opened.view;
    view.bar_style(ScrollbarStyle::macos());
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 300.0, 200.0), 1.0).expect("a frame");
    (view, at)
}

#[test]
fn an_overlay_bar_at_rest_wakes_its_view_when_it_fades_and_does_not_animate_until_then() {
    let (mut view, at) = opened("tall", 2000);
    assert!(view.max_scroll_y() > 0.0, "the page scrolls");
    // (Within its second at rest: a machine too busy to get here in time cannot tell.)
    if at.elapsed() < Duration::from_millis(800) {
        assert!(!view.animating(), "the bar held at rest is not an animation");
        let wake = view.wake_at().expect("woken when the bar starts to fade");
        assert!(wake > Instant::now() && wake <= at + Duration::from_millis(1100), "woken at the end of its second at rest: {:?} after opening", wake - at);
        std::thread::sleep(wake.saturating_duration_since(Instant::now()) + Duration::from_millis(60));
        view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 300.0, 200.0), 1.0).expect("a frame");
        assert!(view.animating(), "fading, the bar changes on screen each frame");
    } else {
        println!("too slow to tell: {:?} to open the page", at.elapsed());
    }
}

#[test]
fn a_page_with_nothing_to_scroll_draws_no_bar_and_does_not_animate_for_it() {
    let (view, at) = opened("short", 100);
    assert_eq!(view.max_scroll_y(), 0.0, "the page fits");
    if at.elapsed() < Duration::from_millis(800) {
        assert!(!view.animating(), "no bar shown, nothing animating");
        assert!(view.wake_at().is_none(), "nothing to wake for: {:?}", view.wake_at());
    } else {
        println!("too slow to tell: {:?} to open the page", at.elapsed());
    }
}
