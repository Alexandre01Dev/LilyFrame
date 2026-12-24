//! A page written from right to left starts at its window's right, and so do the boxes that are fixed in the window or
//! placed against it: what gives way when `left`, `right` and `width` are all given is `left`, and a box with neither
//! stands at the right. The window has the writing mode and the direction of its page (the body's, or the html element's
//! where the body gives nothing to the window), and its own vertical bar stays on the right. Before, a box fixed in such a
//! page stood at the left, and a page narrower or wider than its window at the wrong end of it.
//! The boxes are Chromium 152's (chrome-headless-shell 152.0.7977.30, a window of 800 x 600, no bars).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scroll::ScrollBehavior;
use lilyframe_host::scrollbar::ScrollbarStyle;
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

fn opened(name: &str, page: &str) -> lilyframe_host::Opened {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-right-to-left-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let options = ViewOptions { behavior: ScrollBehavior::instant(), scrollbar: ScrollbarStyle::windows11(), ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, Some(options)).unwrap();
    opened.view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    let _ = std::fs::remove_dir_all(&dir);
    opened
}

fn place(view: &mut View, id: &str) -> (f64, f64) {
    let node = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    let b = view.box_shown(node).unwrap();
    (b[0], b[1])
}

/// A block in the page, a box fixed and one placed with left, right and width all given, a fixed one with neither left nor
/// right, one placed by a share of the window; `height` makes the page longer than its window.
fn page(html: &str, body: &str, height: u32) -> String {
    format!(
        "<!doctype html><html {html}><head><style>body {{ margin: 0 }} div {{ height: 20px; width: 100px }}</style></head><body {body}>\
         <div id=flow></div><div id=fixed style=\"position: fixed; left: 10px; right: 20px; top: 0\"></div>\
         <div id=placed style=\"position: absolute; left: 10px; right: 20px; top: 20px\"></div>\
         <div id=alone style=\"position: fixed; top: 40px\"></div>\
         <div id=share style=\"position: absolute; left: 50%; width: 20px; top: 60px\"></div>\
         <section style=\"height: {height}px\"></section></body></html>"
    )
}

#[test]
fn boxes_start_at_the_side_their_page_starts_at() {
    // Each page's html and body, and where `flow`, `fixed`, `placed`, `alone` and `share` are.
    let right = [(700.0, 0.0), (680.0, 0.0), (680.0, 20.0), (700.0, 40.0), (400.0, 60.0)];
    let left = [(0.0, 0.0), (10.0, 0.0), (10.0, 20.0), (0.0, 40.0), (400.0, 60.0)];
    for (n, (html, body, want)) in [
        ("dir=rtl", "", right),
        ("", "dir=rtl", right),
        ("dir=rtl", "dir=ltr", left),
        // (An html element with containment keeps its body's to itself.)
        ("dir=rtl style=\"contain: layout\"", "dir=ltr", [left[0], right[1], right[2], left[3], left[4]]),
        ("dir=rtl style=\"width: 500px\"", "", right),
        ("dir=rtl style=\"width: 1500px\"", "", right),
        ("dir=rtl style=\"width: 500px; margin: 10px 30px 0 20px\"", "", [(670.0, 10.0), right[1], right[2], (670.0, 40.0), right[4]]),
        ("style=\"writing-mode: vertical-rl\"", "", [right[0], right[1], right[2], (600.0, 40.0), right[4]]),
        ("style=\"writing-mode: vertical-lr; direction: rtl\"", "", [(0.0, 580.0), left[1], left[2], (100.0, 40.0), left[4]]),
        ("", "", left),
    ]
    .into_iter()
    .enumerate()
    {
        let mut opened = opened(&format!("boxes-{n}"), &page(html, body, 0));
        let got = ["flow", "fixed", "placed", "alone", "share"].map(|id| place(&mut opened.view, id));
        assert_eq!(got, want, "<html {html}> <body {body}>");
    }
}

#[test]
fn the_windows_own_bar_stays_on_its_right() {
    // 800 wide, its bar 15: a page of either way has the 785 beside it (Edge 159's, window_scrolls_back.rs).
    for (n, (html, want)) in [("dir=rtl", [685.0, 665.0, 665.0, 685.0]), ("", [0.0, 10.0, 10.0, 0.0])].into_iter().enumerate() {
        let mut opened = opened(&format!("bar-{n}"), &page(html, "", 1500));
        let view = &mut opened.view;
        assert_eq!(["flow", "fixed", "placed", "alone"].map(|id| place(view, id).0), want, "<html {html}>");
        assert_eq!((view.min_scroll_x(), view.max_scroll_y()), (0.0, 920.0), "<html {html}>");
    }
}
