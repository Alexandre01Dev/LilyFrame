//! `text-align` in one-line fields, beside Chromium 152 (field_align/page.html: each field's text, its first and last
//! edges from the field's border box, read by its text's quads in the control's own shadow tree). Every one began at its
//! line's start: an amount or a code aligned right or centred was drawn at the left.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json::{self, Json};
use lilyframe_host::view::{View, ViewOptions};
use lilyframe_host::{Pointer, PointerKind, keys};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 500.0, 3000.0), 1.0).expect("a frame");
}

/// The page, its fields in order, and Chromium's row for each: its name, then its text's edges when it has one.
fn opened(name: &str) -> (lilyframe_host::Opened, Vec<(usize, String, Option<(f64, f64)>)>) {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-field-align-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), include_str!("field_align/page.html")).unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 500.0, 3000.0, Some(ViewOptions::default())).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    draw(&mut opened.view);
    let Some(Json::Array(rows)) = json::parse(include_str!("field_align/chromium.json")) else { panic!("a table") };
    let mut fields: Vec<usize> = opened.view.fields.keys().copied().collect();
    fields.sort_unstable();
    assert_eq!(fields.len(), rows.len());
    let number = |j: &Json| if let Json::Number(n) = j { *n } else { panic!("a number") };
    let rows = fields.into_iter().zip(&rows).map(|(n, row)| {
        let Json::Array(row) = row else { panic!("a row") };
        let Json::String(name) = &row[0] else { panic!("a name") };
        (n, name.clone(), (row.len() == 3).then(|| (number(&row[1]), number(&row[2]))))
    });
    let rows = rows.collect();
    (opened, rows)
}

/// Where a field's text is, from its border box.
fn text_of(view: &mut View, field: usize) -> (f64, f64) {
    let leaf = view.fields[&field].spec.leaf.expect("a text");
    let left = view.doc.box_of(field).expect("a box").x;
    view.selection.measure_leaf(&view.page, &mut view.doc, (0.0, 0.0), leaf, 0.0);
    let lines = view.selection.lines_of(leaf);
    let start = lines.iter().flat_map(|l| l.starts.iter().copied()).fold(f32::MAX, f32::min);
    let end = lines.iter().map(|l| l.end).fold(f32::MIN, f32::max);
    (start as f64 - left, end as f64 - left)
}

#[test]
fn a_fields_text_is_where_chromium_draws_it() {
    let (mut opened, rows) = opened("text");
    let mut wrong = Vec::new();
    for (n, name, place) in &rows {
        let Some((cs, ce)) = *place else { continue };
        // (`text-align` on `::placeholder` itself: not followed yet, the field's is.)
        if name.starts_with("placeholder of its own") {
            continue;
        }
        let (start, end) = text_of(&mut opened.view, *n);
        // (Half a pixel: the engine sets its glyphs on their own advances.)
        if (start - cs).abs() > 0.6 || (end - ce).abs() > 0.6 {
            wrong.push(format!("{name}: {start:.2} to {end:.2}, Chromium {cs} to {ce}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), rows.len(), wrong.join("\n"));
}

#[test]
fn what_is_typed_stays_aligned_and_its_caret_in_the_field() {
    let (mut opened, rows) = opened("typed");
    let view = &mut opened.view;
    let mut said = Vec::new();
    for wanted in ["empty right", "empty center", "ltr right", "wide rtl right"] {
        let (n, ..) = rows.iter().find(|r| r.1 == wanted).expect("a field");
        let b = view.doc.box_of(*n).unwrap();
        for kind in [PointerKind::Down, PointerKind::Up] {
            view.pointer(&mut FakeHost, Pointer { kind, x: (b.x + b.width / 2.0) as f32, y: (b.y + b.height / 2.0) as f32, button: 0, notches: 0.0, shift: false });
        }
        view.key(&mut FakeHost, keys::END, keys::PRESS, 0);
        draw(view);
        let at = |view: &mut View| (view.text_caret().expect("a caret").place.x as f64 - b.x).round();
        let before = at(view);
        view.text(&mut FakeHost, 'm' as u32);
        draw(view);
        let (start, end) = text_of(view, *n);
        said.push(format!("{wanted}: {before}, then {start:.0} to {end:.0}, {}", at(view)));
    }
    // (The caret at the field's right edge, 1 px inside it; an m of 16 px Helvetica is 13.3 wide.)
    assert_eq!(said, ["empty right: 188, then 176 to 189, 188", "empty center: 100, then 93 to 107, 107", "ltr right: 188, then 150 to 189, 188",
        "wide rtl right: 188, then -187 to 189, 188"]);
}
