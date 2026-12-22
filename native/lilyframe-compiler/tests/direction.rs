//! dir gives direction as HTML's sheet does, and text-align: -webkit-match-parent. The C# host's
//! HtmlCssBestEffortTests cases of 3b967bbd.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiJustify, UiTextAlign, UiTextDirection};

fn page(body: &str) -> CompiledPage {
    compile(&format!("<!DOCTYPE html><html><body>{body}</body></html>"), CompileOptions { best_effort: true, ..CompileOptions::default() })
}

fn named<'a>(page: &'a CompiledPage, name: &str) -> (usize, &'a Node) {
    page.tree.nodes.iter().enumerate().find(|(_, n)| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no #{name}"))
}

/// The element's first text leaf.
fn text<'a>(page: &'a CompiledPage, name: &str) -> &'a Node {
    let (at, _) = named(page, name);
    page.tree.nodes.iter().find(|n| n.parent == Some(at) && n.text.is_some()).expect("its text")
}

#[test]
fn webkit_match_parent_takes_the_parents_alignment_its_start_in_the_parents_direction() {
    // Bootstrap's th { text-align: -webkit-match-parent }: no longer an approximation.
    let p = page(
        "<div style=\"text-align: center\"><p id=\"centred\" style=\"text-align: -webkit-match-parent\">A</p></div>\
         <div dir=\"rtl\" style=\"text-align: start\"><p id=\"right\" dir=\"ltr\" style=\"text-align: -webkit-match-parent\">B</p></div>\
         <p id=\"decorated\" style=\"-webkit-text-decoration-color: unset\">C</p>",
    );
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
    assert!(p.elements.iter().all(|e| e.unsupported.is_empty()), "{:?}", p.elements.iter().flat_map(|e| e.unsupported.clone()).collect::<Vec<_>>());
    assert_eq!(text(&p, "centred").style.text_align, UiTextAlign::Center);
    // The parent's start in its rtl is its right: the right of the ltr child, its end.
    assert_eq!(text(&p, "right").style.text_align, UiTextAlign::End);
}

#[test]
fn the_dir_attribute_gives_the_direction_as_the_html_standards_sheet_does() {
    // [dir]:dir(rtl) { direction: rtl } (HTML §15.3.5): the page's own dir, inherited, and dir="ltr" inside it.
    let p = page("<div id=\"rtl\" dir=\"rtl\"><p id=\"inside\">A</p><p id=\"ltr\" dir=\"ltr\">B</p></div><p id=\"plain\">C</p>");
    assert_eq!(named(&p, "rtl").1.style.text_direction, UiTextDirection::Rtl);
    assert_eq!(named(&p, "inside").1.style.text_direction, UiTextDirection::Rtl);
    assert_eq!(named(&p, "ltr").1.style.text_direction, UiTextDirection::Ltr);
    assert_eq!(named(&p, "plain").1.style.text_direction, UiTextDirection::Ltr);
}

/// `justify-self: self-start` is the box's own start side, `left` a side of the line; `start` the container's.
#[test]
fn self_start_is_the_boxs_own_side() {
    let p = page(
        "<div dir=\"rtl\" style=\"display: grid\"><p id=\"own\" dir=\"ltr\" style=\"justify-self: self-start\">A</p>\
         <p id=\"same\" style=\"justify-self: self-start\">B</p><p id=\"start\" dir=\"ltr\" style=\"justify-self: start\">C</p>\
         <p id=\"left\" style=\"justify-self: left\">D</p></div>",
    );
    let justified = |name: &str| named(&p, name).1.style.justify_self;
    assert_eq!(["own", "same", "start", "left"].map(justified), [UiJustify::End, UiJustify::Start, UiJustify::Start, UiJustify::End]);
}

/// A table's row groups, rows and columns are laid out in the table's direction and writing mode, whatever theirs;
/// their cells keep the direction they inherit (Chromium; WPT CSS2 `direction-applies-to-001`).
#[test]
fn table_parts_are_laid_out_in_their_tables_direction() {
    let p = page(
        "<table id=\"table\"><colgroup id=\"columns\" dir=\"rtl\"></colgroup>\
         <tbody id=\"group\" dir=\"rtl\" style=\"writing-mode: vertical-rl\"><tr id=\"row\"><td id=\"cell\">A</td></tr></tbody></table>\
         <div dir=\"rtl\"><div id=\"lone\" style=\"display: table-row\" dir=\"ltr\"><div id=\"inner\" style=\"display: table-cell\">B</div></div></div>",
    );
    let direction = |name: &str| named(&p, name).1.style.text_direction;
    assert_eq!(["table", "columns", "group", "row"].map(direction), [UiTextDirection::Ltr; 4]);
    assert_eq!(direction("cell"), UiTextDirection::Rtl);
    // Its writing mode is its parent's (Blink's StyleAdjuster), and its cells inherit that.
    assert_eq!(named(&p, "group").1.style.writing_mode, named(&p, "table").1.style.writing_mode);
    assert_eq!(named(&p, "cell").1.style.writing_mode, named(&p, "table").1.style.writing_mode);
    // A row out of a table: its anonymous table's direction, its parent's.
    assert_eq!(direction("lone"), UiTextDirection::Rtl);
    assert_eq!(direction("inner"), UiTextDirection::Ltr);
}
