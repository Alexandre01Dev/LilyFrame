//! A page without scripts: Tab brings in view what it reaches, and typing the caret (src/in_view.rs), as Blink does. The
//! distances are Chromium's (152), read from the steps of unbound-electron/test/fixtures/focus-scroll; with scripts, that
//! test and the bridge's (lilyframe-jsbridge/src/tests_focus_shown.rs).

use std::path::PathBuf;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::keys;
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// Fields at 10, 1000 (out of a window of 300) and, in a box of 100 at 1500, at 600 of it; one in a bar fixed out of view.
const PAGE: &str = r#"<!doctype html><html><head><style>
body { margin: 0; height: 4000px; } input { box-sizing: border-box; height: 20px; width: 100px; left: 10px; position: absolute; }
#box { position: absolute; top: 1500px; left: 0; width: 200px; height: 100px; overflow: auto; } #tall { height: 2000px; }
#bar { position: fixed; top: 900px; left: 0; width: 200px; height: 40px; }
</style></head><body><input style="top: 10px"><input style="top: 1000px"><div id="box"><div id="tall"></div><input style="top: 600px"></div><div id="bar"><input style="top: 0"></div></body></html>"#;

struct Site(PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
}

fn opened(name: &str) -> (Site, lilyframe_host::Opened) {
    let base = std::env::temp_dir().join(format!("lilyframe-host-focus-shown-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), PAGE).unwrap();
    let mut opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    draw(&mut opened.view);
    (Site(base), opened)
}

fn press(view: &mut View, key: i32, mods: i32) {
    view.key(&mut FakeHost, key, keys::PRESS, mods);
    view.key(&mut FakeHost, key, keys::RELEASE, mods);
    draw(view);
}

#[test]
fn tab_brings_in_view_what_it_reaches() {
    let (_site, mut opened) = opened("tab");
    let view = &mut opened.view;
    press(view, keys::TAB, 0);
    assert_eq!(view.scroll_y(), 0.0, "in view already");
    press(view, keys::TAB, 0);
    assert_eq!(view.scroll_y(), 860.0, "in the middle");
    // Its box first (600 to the middle of its 100: 560), then the page, for where it shows then (1540 to 1560).
    press(view, keys::TAB, 0);
    assert_eq!(view.scroll_y(), 1400.0, "the box shows it, the page the box");
    press(view, keys::TAB, 0);
    assert_eq!(view.scroll_y(), 1400.0, "a fixed bar goes nowhere with the page");
    press(view, keys::TAB, keys::MOD_SHIFT);
    press(view, keys::TAB, keys::MOD_SHIFT);
    assert_eq!(view.scroll_y(), 860.0, "and back");
}

#[test]
fn what_is_typed_shows_and_what_goes_nowhere_moves_nothing() {
    let (_site, mut opened) = opened("typed");
    let view = &mut opened.view;
    view.text(&mut FakeHost, 'a' as u32);
    draw(view);
    assert_eq!(view.scroll_y(), 0.0, "nothing has the focus");
    press(view, keys::TAB, 0);
    press(view, keys::TAB, 0);
    // The page scrolled away: the letter brings the caret back, just to the edge.
    for (from, least, most) in [(0.0, 700.0, 720.0), (3000.0, 1000.0, 1010.0)] {
        view.set_scroll_y(from);
        draw(view);
        assert_eq!(view.scroll_y(), from, "it may be scrolled away");
        view.text(&mut FakeHost, 'a' as u32);
        draw(view);
        assert!((least..=most).contains(&view.scroll_y()), "from {from}: {}", view.scroll_y());
    }
    // A key that moves the caret: to the middle, as the focus.
    view.set_scroll_y(0.0);
    draw(view);
    press(view, keys::LEFT, 0);
    assert_eq!(view.scroll_y(), 860.0);
}
