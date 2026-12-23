//! Small capitals made from a font's capitals (`font-variant-caps`), at seven tenths of the size.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};

fn page(html: &str) -> CompiledPage {
    compile(html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() })
}

fn styled(css: &str, body: &str) -> CompiledPage {
    page(&format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>"))
}

/// Each text drawn, with its size.
fn texts(page: &CompiledPage) -> Vec<(String, f64)> {
    let drawn = page.tree.nodes.iter().filter_map(|n| n.text.as_ref().map(|t| (t.clone(), n.text_style.font_size)));
    drawn.filter(|(t, _)| !t.trim().is_empty()).collect()
}

fn text(text: &str, size: f64) -> (String, f64) {
    (text.to_string(), size)
}

#[test]
fn small_capitals_are_smaller_capitals() {
    let small = vec![text("S", 20.0), text("MALL", 14.0), text(" C", 20.0), text("APS", 14.0)];
    for css in ["font: small-caps 20px Arial", "font: 20px Arial; font-variant: small-caps", "font: 20px Arial; font-variant-caps: small-caps"] {
        assert_eq!(texts(&styled(&format!("p {{ {css} }}"), "<p>Small Caps</p>")), small, "{css}");
    }
    assert_eq!(texts(&styled("p { font: 20px Arial; font-variant-caps: all-small-caps }", "<p>Small Caps</p>")), [text("SMALL CAPS", 14.0)]);
    // None is made where the page says so.
    for (css, size) in [("font-synthesis-small-caps: none", 20.0), ("font-synthesis: weight style", 20.0), ("font-synthesis: small-caps", 14.0)] {
        let shown = texts(&styled(&format!("p {{ font: 20px Arial; font-variant-caps: small-caps; {css} }}"), "<p>small</p>"));
        assert_eq!(shown, [text(if size == 20.0 { "small" } else { "SMALL" }, size)], "{css}");
    }
}

#[test]
fn a_later_font_or_variant_puts_the_letters_back() {
    for css in ["font: 20px Arial", "font-variant: normal", "font-variant-caps: normal"] {
        let css = format!("p {{ font: small-caps 20px Arial }} span {{ {css} }}");
        assert_eq!(texts(&styled(&css, "<p><span>Ab</span></p>")), [text("Ab", 20.0)], "{css}");
    }
}

/// The letters a text-transform makes are those cut, and a line under the text is as far and as thick under each part.
#[test]
fn small_capitals_keep_the_lines_under_the_text() {
    let page = styled("p { font: small-caps 20px Arial; text-transform: capitalize; text-decoration: underline }", "<p>ab</p>");
    assert_eq!(texts(&page), [text("A", 20.0), text("B", 14.0)]);
    let small = &page.tree.nodes.iter().find(|n| n.text.as_deref() == Some("B")).unwrap().text_style;
    assert!(small.underline && small.decoration_thickness == Some(2.0), "{:?}", small.decoration_thickness);
}
