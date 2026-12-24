//! A page that holds itself in an iframe is shown once in itself, and no iframe is opened there: as Chromium 152 has it, asked
//! of a page in itself, of one in another, and of two that hold each other. Without that they went on for ever, each in the
//! last. No JS world: pages without scripts.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::frames::FrameSite;
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// How many pages deep the first iframes go, and what the last says of its own.
fn deep(view: &View) -> (usize, Option<String>) {
    let first = (0..1000).find(|&n| view.iframe_view(n).is_some() || view.iframe_error(n).is_some());
    match first.map(|n| (view.iframe_view(n), view.iframe_error(n))) {
        Some((Some(inner), _)) => {
            let (more, error) = deep(inner);
            (more + 1, error)
        }
        Some((None, error)) => (0, error.map(str::to_owned)),
        None => (0, None),
    }
}

#[test]
fn a_page_is_shown_once_in_itself() {
    let base = std::env::temp_dir().join(format!("lilyframe-host-frame-within-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let page = |src: &str| format!("<!doctype html><html><body>page<iframe src=\"{src}\" style=\"width: 200px; height: 200px\"></iframe></body></html>");
    for (name, src) in [("self", "self.html"), ("hash", "hash.html#more"), ("in", "self.html"), ("one", "two.html"), ("two", "one.html"), ("query", "query.html?a")] {
        std::fs::write(base.join(format!("{name}.html")), page(src)).unwrap();
    }
    let root = base.to_string_lossy().into_owned();
    for (name, pages) in [("self", 1), ("hash", 1), ("in", 2), ("one", 3), ("query", 2)] {
        let mut opened = lilyframe_host::open_site(&root, &format!("{name}.html"), 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        opened.view.frame_site = Some(FrameSite { root: root.clone(), directory: root.clone() });
        for _ in 0..8 {
            opened.view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        }
        assert_eq!(deep(&opened.view), (pages, Some("its page is in itself twice already".into())), "{name}");
    }
    let _ = std::fs::remove_dir_all(&base);
}
