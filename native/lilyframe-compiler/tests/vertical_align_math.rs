//! `vertical-align` calculated with a percentage, which is of the box's own line height (CSS 2.1 §10.8.1; Edge 159, WPT
//! css-values `calc-vertical-align-1`).
use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::ui::UiVerticalAlign;

fn shift(css: &str) -> (UiVerticalAlign, f64) {
    let html = format!("<!DOCTYPE html><style>#a {{ font-size: 10px; {css} }}</style><p>x<span id=a>y</span></p>");
    let p = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let s = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap().style.clone();
    (s.vertical_align, s.vertical_align_value)
}

#[test]
fn a_calculated_percentage_is_of_the_line_height() {
    for (value, expected) in [
        ("calc(25px + 50%)", 45.0),
        ("calc(150% / 2 - 3px)", 27.0),
        ("calc(4px - 10%)", 0.0),
        ("min(5px, 50%)", 5.0),
        ("max(5px, 50%)", 20.0),
        ("calc(1em + 10%)", 14.0),
    ] {
        // Whichever is written first, and by a number as by a length.
        for css in [format!("line-height: 40px; vertical-align: {value}"), format!("vertical-align: {value}; line-height: 4")] {
            assert_eq!(shift(&css), (UiVerticalAlign::Length, expected), "{css}");
        }
    }
}
