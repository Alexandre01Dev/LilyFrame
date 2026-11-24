//! text-decoration's underline, overline and line-through on the text they reach, in the decorating box's colour (the C#
//! host's TextDecorationTests, e44dbf9b), and Arabic text shaped in text leaves (ArabicShapingTests, 365e63fc).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::TextStyle;

fn page(html: &str) -> CompiledPage {
    compile(html, CompileOptions { best_effort: true, ..CompileOptions::default() })
}

/// The first text leaf of the element with this id.
fn text<'a>(page: &'a CompiledPage, id: &str) -> &'a lilyframe_compiler::node::Node {
    let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    page.tree[n].children.iter().map(|&c| &page.tree[c]).find(|c| c.text.is_some()).expect("a text leaf")
}

fn style<'a>(page: &'a CompiledPage, id: &str) -> &'a TextStyle {
    &text(page, id).text_style
}

#[test]
fn lines_reach_the_text_inside_in_the_colour_of_the_box_that_decorates() {
    let p = page(
        "<!DOCTYPE html><html><head><style>\
         #price { text-decoration: line-through; color: #888; }\
         #both { text-decoration: underline overline red; }\
         #line { text-decoration-line: underline; text-decoration-color: #00f; }\
         #outer { text-decoration: underline; color: green; } #inner { color: black; }\
         </style></head><body>\
         <p id=\"price\">19,99 €</p><p id=\"both\">both</p><p id=\"line\">line</p>\
         <p id=\"outer\">x <span id=\"inner\">inside</span></p>\
         </body></html>",
    );
    let price = style(&p, "price");
    assert!(price.line_through && !price.underline);
    // In its text's colour: no colour of its own.
    assert_eq!(price.decoration_rgba, 0);
    let both = style(&p, "both");
    assert!(both.underline && both.overline);
    assert_eq!(both.decoration_rgba, 0xFF0000FF);
    assert_eq!(style(&p, "line").decoration_rgba, 0x0000FFFF);
    // A span inside an underlined paragraph: underlined in the paragraph's green, its text black.
    let inner = style(&p, "inner");
    assert!(inner.underline);
    assert_eq!(inner.decoration_rgba, 0x008000FF);
    assert!(!p.elements.iter().any(|e| e.not_drawn.iter().any(|r| r.starts_with("text-decoration: "))));
}

#[test]
fn a_compiled_arabic_text_is_shaped() {
    let p = page("<!DOCTYPE html><html dir=\"rtl\"><body><p id=\"p\">مرحبا بالعالم</p></body></html>");
    let shown = text(&p, "p").text.as_deref().unwrap();
    assert_eq!(shown, lilyframe_compiler::arabic::shape("مرحبا بالعالم"));
    assert!(!shown.chars().any(|c| ('ء'..='ي').contains(&c)));
}

#[test]
fn the_lines_style_comes_from_the_box_that_decorates() {
    let p = page(
        "<!DOCTYPE html><html><head><style>\
         #short { text-decoration: underline dotted #36c; }\
         #long { text-decoration-line: underline; text-decoration-style: wavy; }\
         #outer { text-decoration: overline double; } #inner { text-decoration-style: dashed; }\
         #plain { text-decoration: underline; }\
         </style></head><body>\
         <p id=\"short\">a</p><p id=\"long\">b</p><p id=\"outer\">c <span id=\"inner\">d</span></p><p id=\"plain\">e</p>\
         </body></html>",
    );
    // 0 solid, 1 double, 2 dotted, 3 dashed, 4 wavy (the bundle's DECORATION_STYLE).
    assert_eq!(style(&p, "short").decoration_style, 2);
    assert_eq!(style(&p, "long").decoration_style, 4);
    // The span draws no lines of its own: its text gets its parent's, in its parent's style.
    assert_eq!(style(&p, "outer").decoration_style, 1);
    assert_eq!(style(&p, "inner").decoration_style, 1);
    assert_eq!(style(&p, "plain").decoration_style, 0);
}
