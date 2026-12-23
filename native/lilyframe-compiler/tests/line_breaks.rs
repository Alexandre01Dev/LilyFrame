//! A `<br>` is a line break on the line of the box it is in, whatever its display, position, float, line height or content
//! (Chromium 152; WPT css-inline `br-line-height`).

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiDisplay, UiFloat, UiLength, UiPosition};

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
}

