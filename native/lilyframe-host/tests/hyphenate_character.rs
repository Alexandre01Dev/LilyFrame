//! What a line broken at a soft hyphen ends with (`hyphenate-character`, CSS Text 4 §6.3.1): its width, in the least width of
//! the text, and its computed value.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// "abcde", a soft hyphen and "fg" in the least width: "abcde" (54.5 in Arial's metrics) and the string, set without letter
/// spacing. Every row is Chromium 152's: the block's width and height ("abcdefg" is 71.17 wide: whole on one line with a
/// string of 16.67 or more), and `getComputedStyle`'s answer.
#[test]
fn a_string_is_as_wide_as_its_letters() {
    let rows: [(&str, f64, f64); 12] = [
        ("", 61.172, 48.0),
        ("hyphenate-character:'/-/'", 72.281, 24.0),
        ("hyphenate-character:''", 54.5, 48.0),
        ("hyphenate-character:'===='", 101.219, 24.0),
        ("hyphenate-character:'/-/';letter-spacing:4px", 92.281, 48.0),
        ("letter-spacing:4px", 81.172, 48.0),
        ("-webkit-hyphenate-character:'='", 66.188, 48.0),
        ("hyphenate-character:'/ /'", 71.172, 24.0),
        ("hyphenate-character:'AVA'", 91.563, 24.0),
        ("hyphenate-character:'/-/';hyphenate-character:none", 72.281, 24.0),
        ("hyphenate-character:'/-/';hyphenate-character:auto", 61.172, 48.0),
        ("hyphenate-character:'/-/';font-size:40px;line-height:48px", 144.531, 48.0),
    ];
    let mut page = String::from("<!doctype html><meta charset=utf-8><style>body{margin:0;font:20px/24px Arial}div{width:min-content}</style>");
    for (style, ..) in rows {
        page += &format!("<div style=\"{style}\">abcde&shy;fg</div>");
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-hyphenate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 500.0, 3000.0, Some(ViewOptions::default())).unwrap().view;
    let _ = std::fs::remove_dir_all(&dir);
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 500.0, 3000.0), 1.0).expect("a frame");
    let boxes: Vec<usize> = (0..view.page.nodes.len()).filter(|&n| view.page.nodes[n].tag.as_deref() == Some("div")).collect();
    assert_eq!(boxes.len(), rows.len());
    let mut wrong = Vec::new();
    for (n, (style, width, height)) in boxes.into_iter().zip(rows) {
        let b = view.doc.box_of(n).expect("a box");
        if (b.width - width).abs() > 0.02 || b.height != height {
            wrong.push(format!("{style}: {:.3} x {}, Chromium {width} x {height}", b.width, b.height));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
}
