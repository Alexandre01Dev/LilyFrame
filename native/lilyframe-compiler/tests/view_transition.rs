//! What a page's rules say of a view transition (CSS View Transitions 1): the names of its elements, and the selectors of its
//! boxes, those Edge 159 takes. (The boxes themselves, and what they draw: lilyframe-host's view_transition_tests.rs.)

use lilyframe_compiler::cascade::supports;
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::html::DOCUMENT;

fn page(css: &str, body: &str) -> CompiledPage {
    let options = CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, keep_compilation: true, ..Default::default() };
    compile(&format!("<!doctype html><style>{css}</style><body>{body}"), options)
}

fn value(page: &mut CompiledPage, id: &str, property: &str) -> String {
    let element = page.dom.find_by_id(DOCUMENT, id).expect(id);
    let told = page.resolved_style(element, None, None, Some(property)).expect("its style");
    told.into_iter().find(|(name, _)| *name == property).map(|(_, value)| value).unwrap_or_default()
}

#[test]
fn the_selectors_of_its_boxes_are_edges() {
    for (selector, taken) in [
        ("::view-transition", true),
        ("html.dark::view-transition-old(root)", true),
        ("::view-transition-old(*):only-child", true),
        ("::view-transition-old(a.b)", true),
        ("::view-transition-group(.b)", true),
        ("::view-transition-group-children(a)", true),
        (":root:active-view-transition", true),
        (":active-view-transition-type(a, b)::view-transition-new(root)", true),
        ("::view-transition-old(*):hover", false),
        ("::view-transition-old()", false),
        ("::view-transition-old", false),
        ("::view-transition(a)", false),
        ("::view-transition::before", false),
        ("::view-transition-other(a)", false),
        (":active-view-transition-type()", false),
    ] {
        assert_eq!(supports(&format!("selector({selector})")), taken, "{selector}");
    }
}

#[test]
fn its_elements_are_those_with_a_name() {
    let css = "#a { view-transition-name: Hero; view-transition-class: one two } #b { view-transition-name: none } #c { view-transition-name: match-element } \
        #d { view-transition-name: gone; display: none }";
    let mut p = page(css, "<div id=a></div><div id=b></div><div id=c></div><div id=d></div>");
    let elements: Vec<usize> = p.view_transitions().into_iter().map(|(e, _)| e).collect();
    let named: Vec<_> = elements.iter().filter_map(|&e| p.view_transition_of(e)).map(|n| (n.name, n.classes)).collect();
    assert_eq!(named[..2], [("root".to_string(), String::new()), ("Hero".into(), "one two".into())]);
    assert!(named.len() == 3 && named[2].0.starts_with("-ua-match-element-"), "{named:?}");
    // The root element's own, unless the page takes it.
    let mut p = page(":root { view-transition-name: none }", "");
    let root = p.view_transitions()[0].0;
    assert_eq!(p.view_transition_of(root), None);
}

/// A part of an element's animations inherited, or as it is without a rule, leaves it the others: `animation-duration:
/// inherit` took its parent's names with their times, and `animation-delay: initial` all of them away.
#[test]
fn a_part_of_the_animations_goes_alone() {
    let css = "@keyframes x { to { opacity: 0 } } @keyframes y { to { top: 0 } } #a { animation: x 3s 2s } #b { animation-duration: inherit } \
        #c { animation: y 1s 1s; animation-duration: inherit } #d { animation: y 1s 1s; animation-delay: initial }";
    let mut p = page(css, "<div id=a><div id=b></div><div id=c></div></div><div id=d></div>");
    let all = |p: &mut CompiledPage, id: &str| ["animation-name", "animation-duration", "animation-delay"].map(|name| value(p, id, name)).join(" ");
    assert_eq!([all(&mut p, "b"), all(&mut p, "c"), all(&mut p, "d")], ["none 3s 0s", "y 3s 1s", "y 1s 0s"]);
}
