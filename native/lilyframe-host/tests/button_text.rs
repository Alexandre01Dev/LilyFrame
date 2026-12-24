//! Where the text of buttons and drop-down lists goes by its `text-align` and its `text-indent`, beside Chromium 152
//! (button_text/page.html: each control's size, then its first line's edges from its border box, read by its text's quads,
//! in the control's own shadow tree for an input's). `text-indent: -9999px`, which hides a button's words under its picture,
//! left them there; an input's button centred its words whatever its `text-align`; a list did neither.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json::{self, Json};
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
#[path = "support/text_lines.rs"]
mod text_lines;
use text_lines::lines;

#[test]
fn a_controls_words_are_where_chromium_draws_them() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-button-text-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), include_str!("button_text/page.html")).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 500.0, 3000.0, Some(ViewOptions::default())).unwrap().view;
    let _ = std::fs::remove_dir_all(&dir);
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 500.0, 3000.0), 1.0).expect("a frame");

    let Some(Json::Array(rows)) = json::parse(include_str!("button_text/chromium.json")) else { panic!("a table") };
    let number = |j: &Json| if let Json::Number(n) = j { *n } else { panic!("a number") };
    let controls: Vec<usize> =
        (0..view.page.nodes.len()).filter(|&n| matches!(view.page.nodes[n].tag.as_deref(), Some("input" | "button" | "select"))).collect();
    assert_eq!(controls.len(), rows.len());
    let mut wrong = Vec::new();
    for (n, row) in controls.into_iter().zip(&rows) {
        let Json::Array(row) = row else { panic!("a row") };
        let Json::String(name) = &row[0] else { panic!("a name") };
        let b = view.doc.box_of(n).expect("a box");
        let mut found = vec![b.width, b.height];
        let mut inside = vec![n];
        while let Some(at) = inside.pop() {
            inside.extend(&view.page.nodes[at].children);
            if view.page.nodes[at].text.as_ref().is_none_or(|t| t.trim_matches(['\u{200B}', ' ']).is_empty()) {
                continue;
            }
            let [left, right] = lines(&mut view, at)[0];
            found.extend([left - b.x, right - b.x]);
        }
        let mut told: Vec<f64> = row[1..].iter().map(number).collect();
        // (Measured on macOS, whose Helvetica has lines a pixel higher than Arial's, which Windows has in its place: a list is
        // as high as its line, and a pixel lower in Edge there.)
        if cfg!(windows) && view.page.nodes[n].tag.as_deref() == Some("select") {
            told[1] -= 1.0;
        }
        // (Half a pixel: the engine sets its glyphs on their own advances.)
        if found.len() != told.len() || found.iter().zip(&told).any(|(a, b)| (a - b).abs() > 0.6) {
            wrong.push(format!("{name}: {found:.2?}, Chromium {told:?}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
}
