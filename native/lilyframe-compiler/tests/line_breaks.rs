//! A `<br>` is a line break on the line of the box it is in, whatever its display, position, float, line height or content
//! (Chromium 152; WPT css-inline `br-line-height`).

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiDisplay, UiFloat, UiLength, UiLineHeightUnit, UiPosition};

fn page(doctype: &str, style: &str) -> CompiledPage {
    let html = format!("{doctype}<html><head><style>div {{ font-size: 20px; line-height: 1 }} br {{ {style} }}</style></head><body><div>a<br>b</div></body></html>");
    compile(&html, CompileOptions { best_effort: true, ..Default::default() })
}

fn of<T>(page: &CompiledPage, get: impl Fn(&Node) -> T) -> T {
    get(page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some("br")).expect("the br"))
}

#[test]
fn a_br_breaks_its_line_whatever_its_style() {
    for style in ["display: block", "float: left", "position: absolute", "vertical-align: 50px; margin: 10px; border: solid", "content: ''; display: block; margin: 10px"] {
        let page = page("<!DOCTYPE html>", style);
        let seen = of(&page, |n| (n.line_break, n.style.display, n.style.float, n.style.position, n.style.margin.left, n.style.border.left));
        assert_eq!(seen, (true, UiDisplay::Inline, UiFloat::None, UiPosition::Static, UiLength::Zero, 0.0), "{style}");
    }
    assert_eq!(of(&page("<!DOCTYPE html>", "display: none"), |n| n.style.display), UiDisplay::None);
}

#[test]
fn a_br_takes_the_line_of_the_box_it_is_in() {
    let line = |doctype: &str| of(&page(doctype, "font-size: 40px; line-height: 5"), |n| n.strut.as_ref().map(|s| (s.font_size, s.line_height)));
    assert_eq!(line("<!DOCTYPE html>"), Some((20.0, 1.0)));
    assert_eq!(line(""), Some((40.0, 5.0)));
    // A line height of 0 is not normal.
    let html = "<!DOCTYPE html><html><body><p style='line-height: 0'>a<br style='line-height: normal'>b</p></body></html>";
    let unit = of(&compile(html, CompileOptions::default()), |n| n.style.line_height_unit);
    assert_eq!(unit, UiLineHeightUnit::Number);
}

/// The boxes a page does not name have the lines of the box they are in, with a line height of 0 too: an icon's button is as
/// high as its icon.
#[test]
fn anonymous_boxes_keep_a_line_height_of_0() {
    let html = "<!DOCTYPE html><html><head><style>* { line-height: 0 }</style></head><body><button><svg width=16 height=16></svg></button>\
        <fieldset><legend>a</legend>b</fieldset><p style='display: flex'>a<br>b</p><table>c</table><p><i style='display: table-cell'>d</i></p>\
        <input type=date></body></html>";
    let page = compile(html, CompileOptions { best_effort: true, ..Default::default() });
    let boxes: Vec<&Node> = page.tree.nodes.iter().filter(|n| n.strut.is_some() && n.tag.is_none()).collect();
    let names: Vec<&str> = boxes.iter().map(|n| n.name.as_deref().unwrap_or("")).collect();
    assert!(names.contains(&"#button-content") && names.contains(&"#fieldset-content"), "{names:?}");
    for (node, name) in boxes.iter().zip(&names) {
        assert_eq!((node.strut.as_ref().unwrap().line_height, node.style.line_height_unit), (0.0, UiLineHeightUnit::Number), "{name}");
    }
}

