//! A text area in a line of text (measured in Chromium 158 on macOS on 2026-12-21).

use lilyframe_host::view::View;

fn height(view: &View, name: &str) -> f64 {
    let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("#{name}"));
    view.doc.box_of(n).unwrap_or_else(|| panic!("#{name}'s box")).height
}

/// It sits on its bottom margin edge, with or without text (Blink's `LayoutTextControlMultiLine`): its line has the
/// room below the baseline its font asks for, 5 px of a 24 px line of 20 px Arial.
#[test]
fn a_text_area_sits_on_its_bottom_edge() {
    let dir = std::env::temp_dir().join(format!("lf-text-area-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><style>body { margin: 0; font: 20px/24px Arial } textarea { height: 40px; box-sizing: border-box }</style>\
         <div id=\"full\"><textarea>Two lines\nof text</textarea></div><div id=\"empty\"><textarea></textarea></div>\
         <div id=\"block\"><textarea style=\"display: block\">Text</textarea></div>",
    )
    .unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    opened.view.resize_viewport(400.0, 300.0);
    opened.view.reflow();
    assert_eq!(["full", "empty", "block"].map(|name| height(&opened.view, name)), [45.0, 45.0, 40.0]);
}
