//! Where a line breaks after a hyphen or a dash that is alone in its text: as in one text, the letter before it is what it is after.
use lilyframe_host::view::View;

/// The heights, in lines of 20, of these texts in boxes of no width.
fn lines(name: &str, texts: &[&str]) -> Vec<f64> {
    let dir = std::env::temp_dir().join(format!("lf-breaks-between-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let boxes: String = texts.iter().enumerate().map(|(at, text)| format!("<div id=t{at}>{text}</div>")).collect();
    let page = format!("<!doctype html><meta charset=utf-8><style>div{{width:1px;font:16px/20px Arial}}b{{font-weight:400}}</style>{boxes}");
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    view.resize_viewport(800.0, 600.0);
    view.reflow();
    let mut height = |at: usize| view.box_shown(view.page.nodes.iter().position(|node| node.name.as_deref() == Some(&format!("t{at}"))).unwrap()).unwrap()[3];
    (0..texts.len()).map(|at| height(at) / 20.0).collect()
}

/// Edge 159's (not compared with Chromium 152): a hyphen between two letters or two numbers ends its line; so does a hyphen-minus
/// that starts a word, but not U+2010.
#[test]
fn a_hyphen_alone_in_its_text_is_after_the_letter_before_it() {
    let whole = lines("whole", &["12-34", "ab-12", "aa–a", "aa-a", "-a", "aa -a"]);
    assert_eq!(whole, [2.0, 2.0, 2.0, 2.0, 2.0, 3.0]);
    assert_eq!(lines("parts", &["12<b>-</b>34", "ab<b>-</b>12", "aa<b>–</b>a", "aa<b>-</b>a", "<b>-</b>a", "aa <b>-</b>a"]), whole);
    // U+2010, that Arial leaves to another font.
    assert_eq!(lines("hyphen", &["aa‐a", "aa<b>‐</b>a", "‐a", "aa ‐a"]), [2.0, 2.0, 1.0, 2.0]);
}
