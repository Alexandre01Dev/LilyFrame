//! An iframe that is not drawn (of no size, without a box, scrolled away) runs its scripts and wants no frame: what its
//! view waits to draw is cleared by its own frame alone, so its page was woken again and again, at once (YouTube, whose
//! hidden iframe draws in a canvas: about four thousand empty turns a second).

use std::time::{Duration, Instant};

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::ViewOptions;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

fn opened(name: &str, style: &str) -> (std::path::PathBuf, lilyframe_host::Opened) {
    let dir = std::env::temp_dir().join(format!("lilyframe-hidden-frame-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!("<!doctype html><html><body><p>p</p><iframe srcdoc=\"<p>f</p>\" style=\"{style}\"></iframe><div style=\"height:4000px\"></div></body></html>");
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let root = dir.to_string_lossy().into_owned();
    opened.view.frame_site = Some(lilyframe_host::frames::FrameSite { root: root.clone(), directory: root });
    (dir, opened)
}

fn draw(view: &mut lilyframe_host::view::View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost::default(), &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
}

/// The page drawn until it is quiet, then its iframe's view asking for a frame, then two frames more: whether the page
/// is still due.
fn stays_due(name: &str, style: &str, scroll: f32) -> bool {
    let (dir, mut opened) = opened(name, style);
    for _ in 0..3 {
        draw(&mut opened.view);
    }
    if scroll > 0.0 {
        opened.view.set_scroll_y(scroll);
        draw(&mut opened.view);
    }
    let nodes = opened.view.page.nodes.len();
    let n = (0..nodes).find(|&n| opened.view.iframe_view(n).is_some()).expect("the iframe's page is up");
    opened.view.iframe_view_mut(n).unwrap().wake_now();
    for _ in 0..2 {
        draw(&mut opened.view);
    }
    let _ = std::fs::remove_dir_all(&dir);
    opened.view.wake_at().is_some_and(|t| t <= Instant::now() + Duration::from_millis(1))
}

#[test]
fn an_iframe_that_is_not_drawn_does_not_keep_its_page_awake() {
    assert!(!stays_due("none", "display:none", 0.0), "without a box");
    assert!(!stays_due("empty", "width:0;height:0;border:0", 0.0), "of no size");
    assert!(!stays_due("near", "width:200px;height:60px", 200.0), "just above the view");
    assert!(!stays_due("far", "width:200px;height:60px", 3000.0), "far above the view");
}

#[test]
fn an_iframe_on_screen_still_wakes_its_page() {
    let (dir, mut opened) = opened("shown", "width:200px;height:60px");
    for _ in 0..3 {
        draw(&mut opened.view);
    }
    let n = (0..opened.view.page.nodes.len()).find(|&n| opened.view.iframe_view(n).is_some()).unwrap();
    opened.view.iframe_view_mut(n).unwrap().wake_now();
    assert!(opened.view.wake_at().is_some_and(|t| t <= Instant::now()), "due at once");
    draw(&mut opened.view);
    assert!(opened.view.wake_at().is_none_or(|t| t > Instant::now()), "and served by its page's frame");
    let _ = std::fs::remove_dir_all(&dir);
}
