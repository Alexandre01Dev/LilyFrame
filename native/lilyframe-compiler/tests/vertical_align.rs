//! `vertical-align` of a calculation (WPT css-values `calc-vertical-align-1`): its percentage is of the line height.
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::ui::UiVerticalAlign;

fn shift(style: &str) -> (UiVerticalAlign, f64) {
    let html = format!("<!DOCTYPE html><style>span {{ font-size: 20px; {style} }}</style><p>a<span>b</span></p>");
    let page = compile(&html, CompileOptions { best_effort: true, ..Default::default() });
    let span = page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some("span")).unwrap();
    (span.style.vertical_align, span.style.vertical_align_value)
}

#[test]
fn a_calculation_s_percentage_is_of_the_element_s_line_height() {
    let length = |value| (UiVerticalAlign::Length, value);
    for (style, value) in [
        ("vertical-align: calc(25px + 50%); line-height: 100px", length(75.0)),
        ("line-height: 2; vertical-align: calc(150% / 2 - 30px)", length(0.0)),
        ("line-height: 150%; vertical-align: calc(1em - 10%)", length(17.0)),
        ("line-height: 100px; vertical-align: calc(20px + 30px)", length(50.0)),
        ("line-height: 100px; vertical-align: 50%", (UiVerticalAlign::Percent, 50.0)),
        ("vertical-align: 3px; vertical-align: calc(3 + 10%)", length(3.0)),
    ] {
        assert_eq!(shift(style), value, "{style}");
    }
    // Of a normal line, which is as high as its font has it.
    let (align, value) = shift("vertical-align: calc(100% + 1px)");
    assert!(align == UiVerticalAlign::Length && value > 20.0 && value < 30.0, "{value}");
}
