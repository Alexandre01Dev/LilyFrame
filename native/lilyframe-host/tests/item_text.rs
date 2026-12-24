//! The texts that are items of a flex or a grid box (CSS Flexbox 1 §4), where Chromium draws them.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
#[path = "support/text_lines.rs"]
mod text_lines;
use text_lines::lines;

/// The text of a flex or a grid box is an item of its own, whose first line is indented as any block's.
#[test]
fn an_item_of_text_is_indented_as_chromium_indents_it() {
    // (Chromium 152: each box's width and height, then the left and the width of each line of its texts.)
    let rows: [(&str, &str, &[f64]); 17] = [
        ("display:flex", "abc", &[200.0, 20.0, 20.0, 25.8]),
        ("display:grid", "abc", &[200.0, 20.0, 20.0, 25.8]),
        ("display:inline-flex;width:auto", "abc", &[45.8, 20.0, 20.0, 25.8]),
        ("display:inline-grid;width:auto", "abc", &[45.8, 20.0, 20.0, 25.8]),
        ("display:flex;text-indent:-9999px;overflow:hidden", "abc", &[200.0, 20.0, -9999.0, 25.8]),
        ("display:inline-flex;width:auto;text-indent:-9999px", "abc", &[0.0, 20.0, -9999.0, 25.8]),
        ("display:flex;width:60px", "abc def ghi", &[60.0, 40.0, 20.0, 25.8, 0.0, 48.05]),
        ("display:flex", "abc<i>x</i>def", &[200.0, 20.0, 20.0, 25.8, 45.8, 8.0, 73.8, 22.25]),
        ("display:flex;justify-content:center", "abc", &[200.0, 20.0, 97.09, 25.8]),
        ("display:flex;justify-content:space-between", "abc<i>x</i>def", &[200.0, 20.0, 20.0, 25.8, 97.78, 8.0, 177.75, 22.25]),
        ("display:flex;direction:rtl", "abc", &[200.0, 20.0, 154.2, 25.8]),
        ("display:flex;flex-direction:column;align-items:center", "abc<i>x</i>def", &[200.0, 60.0, 97.09, 25.8, 96.0, 8.0, 98.88, 22.25]),
        ("display:flex;flex-direction:column;text-align:right", "abc", &[200.0, 20.0, 174.2, 25.8]),
        ("display:grid;grid-template-columns:1fr 1fr", "abc<i>x</i>def", &[200.0, 40.0, 20.0, 25.8, 100.0, 8.0, 20.0, 22.25]),
        ("display:flex", "<span style='display:contents'>abc</span>", &[200.0, 20.0, 20.0, 25.8]),
        ("display:flex", "abc<br>def", &[200.0, 40.0, 20.0, 25.8, 0.0, 22.25]),
        ("display:flex;text-indent:0", "abc", &[200.0, 20.0, 0.0, 25.8]),
    ];
    let mut page = String::from("<!doctype html><style>body{margin:0;font:16px/20px Arial}div{width:200px;text-indent:20px}i{font-style:normal;text-indent:0}</style>");
    for (style, held, _) in rows {
        page += &format!("<div style='{style}'>{}</div><br>", held.replace('\'', "\""));
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-item-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 500.0, 3000.0, Some(ViewOptions::default())).unwrap().view;
    let _ = std::fs::remove_dir_all(&dir);
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 500.0, 3000.0), 1.0).expect("a frame");
    let boxes: Vec<usize> = (0..view.page.nodes.len()).filter(|&n| view.page.nodes[n].tag.as_deref() == Some("div")).collect();
    assert_eq!(boxes.len(), rows.len());
    let mut wrong = Vec::new();
    for (n, (style, held, told)) in boxes.into_iter().zip(rows) {
        let b = view.doc.box_of(n).expect("a box");
        let mut found = vec![b.width, b.height];
        let mut inside = vec![n];
        while let Some(at) = inside.pop() {
            inside.extend(view.page.nodes[at].children.iter().rev());
            if view.page.nodes[at].text.as_ref().is_some_and(|t| !t.trim().is_empty()) {
                found.extend(lines(&mut view, at).iter().flat_map(|[left, right]| [left - b.x, right - left]));
            }
        }
        if found.len() != told.len() || found.iter().zip(told).any(|(a, b)| (a - b).abs() > 0.6) {
            wrong.push(format!("{style} | {held}: {found:.2?}, Chromium {told:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
}
