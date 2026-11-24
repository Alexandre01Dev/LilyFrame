//! CSS filter (Filter Effects 1): its colour functions one matrix the element's layer goes through, its opacity() its
//! group opacity. The C# host's FilterTests.AFilteredElementIsALayerWithItsMatrixAndItsOpacity (5e096178).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn is_layer(n: &Node) -> bool {
    n.group_opacity.is_some() || n.filter.is_some()
}

#[test]
fn a_filtered_element_is_a_layer_with_its_matrix_and_its_opacity() {
    let page = compile(
        "<!DOCTYPE html><html><head><style>\
         :root { --white: invert(1) grayscale(100%) brightness(200%); }\
         #a { filter: var(--white); }\
         #b { filter: opacity(0.5) invert(1); opacity: 0.5; }\
         #c { filter: none; }\
         #d { filter: blur(3px); }\
         #e { filter: invert(1); }\
         #e:hover { filter: none; }\
         </style></head><body>\
         <div id=\"a\">A</div><div id=\"b\">B</div><div id=\"c\">C</div><div id=\"d\">D</div><div id=\"e\">E</div>\
         </body></html>",
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    );
    let (a, b, c, d) = (node(&page, "a"), node(&page, "b"), node(&page, "c"), node(&page, "d"));
    assert!(is_layer(a));
    assert_eq!(a.group_opacity, None);
    assert_eq!(a.filter.unwrap().apply(0x212529FF), 0xFFFFFFFF);
    // Its opacity and its filter's opacity() multiplied: one group opacity.
    assert!((b.group_opacity.unwrap() - 0.25).abs() < 1e-6);
    assert!(b.filter.is_some());
    assert!(!is_layer(c));
    // blur() alone: not drawn (reported), no layer.
    assert!(!is_layer(d));
    assert!(page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "filter: blur()")));
    assert!(!page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "filter")));
}
