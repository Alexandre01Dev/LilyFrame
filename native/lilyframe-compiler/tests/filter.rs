//! CSS filter (Filter Effects 1): its functions in order on the element's layer (colour matrices, blur(), drop-shadow()),
//! its opacity() its group opacity. The C# host's FilterTests (5e096178, d44241af, e7a4bfaa).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::filter::{FilterOp, NodeFilter};
use lilyframe_compiler::node::Node;

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn is_layer(n: &Node) -> bool {
    n.group_opacity.is_some() || n.filter.is_some()
}

fn page(css: &str, body: &str) -> CompiledPage {
    compile(
        &format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>"),
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    )
}

#[test]
fn a_filtered_element_is_a_layer_with_its_matrix_and_its_opacity() {
    let page = page(
        ":root { --white: invert(1) grayscale(100%) brightness(200%); }\
         #a { filter: var(--white); }\
         #b { filter: opacity(0.5) invert(1); opacity: 0.5; }\
         #c { filter: none; }\
         #d { filter: blur(3px); }\
         #e { filter: invert(1); }\
         #e:hover { filter: none; }\
         #f { color: rgb(255, 0, 0); font-size: 20px; filter: drop-shadow(0.1em 2px 0.25em) blur(calc(1px + 1px)); }",
        "<div id=\"a\">A</div><div id=\"b\">B</div><div id=\"c\">C</div><div id=\"d\">D</div><div id=\"e\">E</div><div id=\"f\">F</div>",
    );
    let (a, b, c, d, f) = (node(&page, "a"), node(&page, "b"), node(&page, "c"), node(&page, "d"), node(&page, "f"));
    assert!(is_layer(a));
    assert_eq!(a.group_opacity, None);
    assert_eq!(a.filter.as_ref().unwrap().color_matrix().unwrap().apply(0x212529FF), 0xFFFFFFFF);
    // Its opacity and its filter's opacity() multiplied: one group opacity.
    assert!((b.group_opacity.unwrap() - 0.25).abs() < 1e-6);
    assert!(b.filter.is_some());
    assert!(!is_layer(c));
    // blur() alone: a layer blurred, nothing reported.
    assert!(is_layer(d));
    assert_eq!(d.filter, Some(NodeFilter::new([FilterOp::blur(3.0)])));
    assert!(!page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "filter: blur()")));
    // Lengths in the element's units, its colour for a shadow without one, the steps in order.
    assert_eq!(f.filter, Some(NodeFilter::new([FilterOp::drop_shadow(2.0, 2.0, 5.0, 0xFF0000FF), FilterOp::blur(2.0)])));
}

#[test]
fn a_filter_that_changes_no_colour_still_makes_a_filtered_layer() {
    // Edge draws the text of any filtered layer in grayscale: brightness(1) and opacity() alone make one, with an empty
    // filter; url() alone is not drawn and makes none.
    let page = page(
        "#a { filter: brightness(1); } #b { filter: opacity(0.5); } #c { filter: url(#nothing); }",
        "<div id=\"a\">A</div><div id=\"b\">B</div><div id=\"c\">C</div>",
    );
    assert!(node(&page, "a").filter.as_ref().is_some_and(NodeFilter::is_empty));
    assert!(node(&page, "b").filter.as_ref().is_some_and(NodeFilter::is_empty));
    assert!((node(&page, "b").group_opacity.unwrap() - 0.5).abs() < 1e-6);
    assert!(node(&page, "c").filter.is_none());
    assert!(!is_layer(node(&page, "c")));
}
