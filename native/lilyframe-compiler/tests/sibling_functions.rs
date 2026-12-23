//! `sibling-index()` and `sibling-count()` (CSS Values 5 §9; Chromium 138): numbers wherever a value takes one.
use lilyframe_compiler::cascade::{supports, supports_declaration};
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::node::Node;

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!DOCTYPE html><style>{css}</style>{body}");
    compile(&html, CompileOptions::default())
}

fn node<'p>(p: &'p CompiledPage, id: &str) -> &'p Node {
    p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// Texts and comments do not count, elements that are not drawn do.
#[test]
fn a_value_is_made_of_an_element_s_place_among_its_siblings() {
    let p = page(
        "div > * { width: calc(120px / sibling-count()); margin-left: calc(1px * SIBLING-INDEX( )); z-index: sibling-index(); position: relative }",
        "<div>text<p id=a></p><!-- c --><p style='display: none'></p>text<p id=b><i>x</i></p><p id=c></p></div>",
    );
    for (id, index) in [("a", 1.0), ("b", 3.0), ("c", 4.0)] {
        let node = node(&p, id);
        assert_eq!((node.style.width.value, node.style.margin.left.value, node.z_index), (30.0, index, Some(index as i32)), "{id}");
    }
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
}

/// A custom property holds the function, not its number: it is of the element that uses it; one registered as a number is
/// of the element that declares it.
#[test]
fn a_custom_property_gives_the_place_of_the_element_that_uses_it() {
    let body = "<div></div><div><p></p><p></p><p id=a></p></div>";
    let used = page("div { --i: sibling-index() } p { margin-left: calc(var(--i) * 1px) }", body);
    assert_eq!(node(&used, "a").style.margin.left.value, 3.0);
    let registered = page("@property --i { syntax: '<integer>'; inherits: true; initial-value: 0 } div { --i: sibling-index() } p { margin-left: calc(var(--i) * 1px) }", body);
    assert_eq!(node(&registered, "a").style.margin.left.value, 2.0);
}

/// Where a number is no value, the declaration is dropped for the one before it.
#[test]
fn a_place_is_valid_where_a_number_is() {
    let p = page("p { width: 7px; width: sibling-index(); height: 5px; height: calc(1px * sibling-index(2)) }", "<p id=a></p>");
    let style = &node(&p, "a").style;
    assert_eq!((style.width.value, style.height.value), (7.0, 5.0));
    assert!(supports_declaration("z-index", "sibling-index()"));
    assert!(supports("(width: calc(1px * sibling-count()))"));
    assert!(!supports_declaration("width", "sibling-count()"));
    assert!(!supports_declaration("z-index", "sibling-index(1)"));
}

/// The cascade drops a value with a place in it where `@supports` says no, and there only: of a property that only paints too.
#[test]
fn a_place_is_kept_where_supports_says_so() {
    for (property, value, kept) in [
        ("animation-delay", "calc(sibling-index() * 50ms)", true),
        ("transition-delay", "calc(sibling-index() * 50ms)", true),
        ("transition", "opacity 1s calc(sibling-index() * 50ms)", true),
        ("filter", "hue-rotate(calc(sibling-index() * 30deg))", true),
        ("border-radius", "calc(sibling-index() * 2px)", true),
        ("background-position", "calc(sibling-index() * 10px) 0px", true),
        ("background-image", "linear-gradient(calc(sibling-index() * 10deg), red, blue)", true),
        ("clip-path", "inset(calc(sibling-index() * 1px))", true),
        ("text-shadow", "calc(sibling-index() * 1px) 1px red", true),
        ("outline-offset", "calc(sibling-index() * 1px)", true),
        ("padding-inline-start", "calc(sibling-index() * 1px)", true),
        ("width", "calc(sibling-index() * 1px)", true),
        ("filter", "sibling-index()", false),
        ("border-radius", "sibling-count()", false),
        ("padding-inline-start", "sibling-index()", false),
        ("width", "sibling-index()", false),
    ] {
        let p = page(&format!("p {{ {property}: {value} }}"), "<p>a</p>");
        assert_eq!(supports_declaration(property, value), kept, "{property}: {value}");
        assert_eq!(!p.warnings.iter().any(|w| w.contains("sibling-")), kept, "{property}: {value}: {:?}", p.warnings);
    }
}
