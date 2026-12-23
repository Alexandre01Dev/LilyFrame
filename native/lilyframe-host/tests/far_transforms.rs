//! A transformation whose numbers have no end: its page is laid out all the same.

use lilyframe_host::view::ViewOptions;

#[test]
fn a_transformation_without_end_loses_no_page() {
    let mut lost = Vec::new();
    for (index, far) in ["scale(1e200) scale(1e200)", "translate(1e200px) scale(1e200) scale(1e200)"].into_iter().enumerate() {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-far-{index}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let css = format!("body {{ margin: 0 }} div {{ width: 100px; height: 20px }} #a {{ transform: {far} }}");
        std::fs::write(dir.join("index.html"), format!("<!doctype html><style>{css}</style><div id=a></div><div id=b></div>")).unwrap();
        match lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 800.0, 600.0, Some(ViewOptions::default())) {
            Ok(mut opened) => {
                let view = &mut opened.view;
                view.doc.layout(&view.page, 800.0, 600.0).unwrap();
                let b = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("b")).unwrap();
                let b = view.doc.read_box(b).unwrap().0;
                assert_eq!([b.drawn_x, b.drawn_y, b.drawn_width, b.drawn_height], [0.0, 20.0, 100.0, 20.0], "{far}");
            }
            Err(error) => lost.push(format!("{far}: {error:?}")),
        }
        std::fs::remove_dir_all(&dir).ok();
    }
    assert!(lost.is_empty(), "{lost:?}");
}
