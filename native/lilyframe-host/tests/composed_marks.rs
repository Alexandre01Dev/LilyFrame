//! A text whose letters and marks are apart (a file's name from macOS) is as wide as one whose are together, when its face has the
//! composed characters.
use lilyframe_host::view::View;

#[test]
fn a_decomposed_text_is_as_wide_as_the_composed_one() {
    let dir = std::env::temp_dir().join(format!("lf-composed-marks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = "<!doctype html><meta charset=utf-8><style>span{font:40px 'MS Gothic','Hiragino Sans'}</style>\
        <span id=a>か\u{3099}き\u{3099}は\u{309A}</span><br><span id=b>がぎぱ</span><br><span id=c>かきは</span>";
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 1000.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    view.resize_viewport(1000.0, 1000.0);
    view.reflow();
    let width = |id: &str| view.box_shown(view.page.nodes.iter().position(|node| node.name.as_deref() == Some(id)).unwrap()).unwrap()[2];
    let [apart, together, bare] = ["a", "b", "c"].map(width);
    assert_eq!((apart, together), (bare, bare));
}

#[path = "support/glyphless_host.rs"]
mod glyphless_host;

/// What is selected and copied is the text as it was written, its marks apart, the last one too: never the composed character, nor
/// the U+034F that takes the mark's place.
#[test]
fn a_decomposed_text_is_copied_as_it_was_written() {
    use lilyframe_host::draw::{DrawList, Rect};
    let dir = std::env::temp_dir().join(format!("lf-copied-marks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in [
        ("accents", "e\u{301}te\u{301} cafe\u{301}"),
        ("kana", "か\u{3099}き\u{3099}"),
        ("jamo", "\u{1112}\u{1161}\u{11AB}\u{1100}\u{1173}\u{11AF}"),
        ("two marks", "vie\u{323}\u{302}t e\u{302}\u{301}"),
        ("none composed", "x\u{301}y"),
    ] {
        let page = format!("<!doctype html><meta charset=utf-8><style>body{{margin:0}}p{{margin:0;font:20px Arial,'MS Gothic','Hiragino Sans'}}</style><p id=a>{text}</p>");
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 600.0, 200.0, None).unwrap().view;
        view.resize_viewport(600.0, 200.0);
        view.reflow();
        let mut list = DrawList::new();
        view.frame(&mut glyphless_host::FakeHost, &mut list, Rect::new(0.0, 0.0, 600.0, 200.0), 1.0).unwrap();
        view.select_all();
        assert_eq!(view.selected_text(), text, "{name}");
        view.select_from_to(0.0, 10.0, 590.0, 10.0);
        assert_eq!(view.selected_text(), text, "{name}, dragged over");
    }
    std::fs::remove_dir_all(&dir).ok();
}
