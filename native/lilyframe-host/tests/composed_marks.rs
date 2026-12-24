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
