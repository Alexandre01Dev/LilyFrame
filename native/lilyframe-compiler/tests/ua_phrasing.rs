//! The browser's defaults for phrasing elements (the HTML Standard §15.3.4 as Chromium's html.css sets them, Edge 158
//! measured): small and sub/sup a size smaller (13.333px in 16px), big a size larger (19.2px), sub and sup lowered and
//! raised, i, em, cite, var, dfn and address in italics, u and ins underlined, s, strike and del struck through, abbr with
//! a title dotted. The C# host's UserAgentPhrasingTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::{Node, TextStyle};
use lilyframe_compiler::ui::UiVerticalAlign;

fn page() -> CompiledPage {
    compile(
        "<!DOCTYPE html><html><head><style>body { font: 16px Arial }</style></head><body>\
         <p>x <small id=\"small\">s</small> <big id=\"big\">b</big> H<sub id=\"sub\">2</sub>O mc<sup id=\"sup\">2</sup>\
         <small id=\"ss\"><small id=\"sss\">t</small></small></p>\
         <p><i id=\"i\">i</i> <em id=\"em\">e</em> <cite id=\"cite\">c</cite> <var id=\"var\">v</var> <dfn id=\"dfn\">d</dfn></p>\
         <address id=\"address\">a</address>\
         <p><u id=\"u\">u</u> <ins id=\"ins\">i</ins> <s id=\"s\">s</s> <strike id=\"strike\">k</strike> <del id=\"del\">d</del>\
         <abbr id=\"abbr\" title=\"t\">a</abbr> <abbr id=\"plain\">p</abbr></p></body></html>",
        CompileOptions {
            best_effort: true,
            viewport_width: 1000.0,
            font_faces: Some(["arial", "arial italic"].iter().map(|f| f.to_string()).collect()),
            ..CompileOptions::default()
        },
    )
}

fn node<'a>(p: &'a CompiledPage, id: &str) -> &'a Node {
    p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn text<'a>(p: &'a CompiledPage, id: &str) -> &'a TextStyle {
    let n = node(p, id);
    &n.children.iter().map(|&c| &p.tree[c]).find(|c| c.text.is_some()).expect("a text leaf").text_style
}

#[test]
fn small_big_sub_and_sup_change_size_and_place_as_in_edge() {
    let p = page();
    let close = |a: f64, b: f64| (a - b).abs() < 1e-3;
    for id in ["small", "sub", "sup"] {
        assert!(close(text(&p, id).font_size, 16.0 / 1.2), "{id}: {}", text(&p, id).font_size);
    }
    assert!(close(text(&p, "big").font_size, 19.2));
    // Smaller twice: 11.111px (Edge).
    assert!(close(text(&p, "sss").font_size, 16.0 / 1.44));
    assert_eq!(node(&p, "sub").style.vertical_align, UiVerticalAlign::Sub);
    assert_eq!(node(&p, "sup").style.vertical_align, UiVerticalAlign::Super);
    assert_eq!(node(&p, "small").style.vertical_align, UiVerticalAlign::Baseline);
}

#[test]
fn italics_and_lines_come_from_the_elements() {
    let p = page();
    for id in ["i", "em", "cite", "var", "dfn", "address"] {
        assert_eq!(text(&p, id).face.as_deref(), Some("arial italic"), "{id}");
    }
    assert_eq!(text(&p, "u").face.as_deref(), Some("arial"));
    for id in ["u", "ins"] {
        assert!(text(&p, id).underline && !text(&p, id).line_through, "{id}");
    }
    for id in ["s", "strike", "del"] {
        assert!(text(&p, id).line_through && !text(&p, id).underline, "{id}");
    }
    // An abbreviation with a title: a dotted underline; without one, nothing.
    assert!(text(&p, "abbr").underline);
    assert_eq!(text(&p, "abbr").decoration_style, 2);
    assert!(!text(&p, "plain").underline);
}
