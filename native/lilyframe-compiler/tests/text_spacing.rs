//! text-indent, word-spacing, font-kerning and font-size 0 (document ABIs 38 to 40), compiled as the C# host's
//! 5c5d5bcb compiles them.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiFontKerning, UiLength};

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, ..CompileOptions::default() })
}

fn tagged<'a>(page: &'a CompiledPage, tag: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.tag.as_deref() == Some(tag)).unwrap_or_else(|| panic!("no <{tag}>"))
}

fn text<'a>(page: &'a CompiledPage, text: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.text.as_deref() == Some(text)).unwrap_or_else(|| panic!("no text {text:?}"))
}

#[test]
fn text_indent_goes_on_boxes_inherited_as_its_computed_length() {
    let p = page("p { text-indent: 40px }", "<p>Indented</p>");
    assert_eq!(tagged(&p, "p").style.text_indent, UiLength::Points(40.0));
    // A text leaf carries none; the body none either (the initial 0 is not recorded).
    assert_eq!(text(&p, "Indented").style.text_indent, UiLength::Auto);
    assert_eq!(tagged(&p, "body").style.text_indent, UiLength::Auto);
    // 2em at the div's 20px: the paragraph inside, at 10px, gets 40px too.
    let p = page("div { font-size: 20px; text-indent: 2em } p { font-size: 10px }", "<div><p>Inherited</p></div>");
    assert_eq!(tagged(&p, "p").style.text_indent, UiLength::Points(40.0));
    let p = page("p { text-indent: -10% }", "<p>Back</p>");
    assert_eq!(tagged(&p, "p").style.text_indent, UiLength::Percent(-10.0));
    // A calc() of both stays refused, and is said so.
    let p = page("p { text-indent: calc(10px + 5%) }", "<p>Refused</p>");
    assert_eq!(tagged(&p, "p").style.text_indent, UiLength::Auto);
    assert!(p.unsupported.iter().any(|u| u.starts_with("text-indent: calc(")), "{:?}", p.unsupported);
}

#[test]
fn word_spacing_and_kerning_go_on_text_leaves() {
    let p = page("p { word-spacing: 0.5em } span { font-kerning: none } em { font: italic 16px Arial }", "<p>Two words <span>AV <em>WA</em></span></p>");
    assert_eq!(text(&p, "Two words ").style.word_spacing, 8.0);
    assert_eq!(text(&p, "Two words ").style.font_kerning, UiFontKerning::Auto);
    assert_eq!(text(&p, "AV ").style.font_kerning, UiFontKerning::None);
    // The font shorthand resets font-kerning to auto.
    assert_eq!(text(&p, "WA").style.font_kerning, UiFontKerning::Auto);
    // A percentage word spacing is refused (Edge 158 has none): 0, and said so.
    let p = page("p { word-spacing: 50% }", "<p>Refused spacing</p>");
    assert_eq!(text(&p, "Refused spacing").style.word_spacing, 0.0);
    assert!(p.unsupported.iter().any(|u| u == "word-spacing: 50% on text"), "{:?}", p.unsupported);
    // font-kerning: none is valid CSS, not dropped.
    assert!(!p.warnings.iter().any(|w| w.contains("font-kerning")));
}

#[test]
fn a_font_size_of_zero_is_sent_as_it_is() {
    let p = page("div { font-size: 0 } span { font-size: 14px }", "<div>gone <span>kept</span></div>");
    assert_eq!(text(&p, "gone ").text_style.font_size, 0.0);
    assert_eq!(text(&p, "kept").text_style.font_size, 14.0);
    assert_eq!(tagged(&p, "div").strut.as_ref().map(|s| s.font_size), Some(0.0));
}
