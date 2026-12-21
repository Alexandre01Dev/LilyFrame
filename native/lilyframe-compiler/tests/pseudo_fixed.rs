//! A `::before` / `::after` of `position: fixed` is fixed in the window as an element is (the node's `fixed` flag the
//! host keeps it still by when the page scrolls), not only positioned as one.
use lilyframe_compiler::compiler::{compile, CompileOptions};

fn fixed_names(body_css: &str, body: &str) -> Vec<String> {
    let html = format!("<!DOCTYPE html><html><head><style>{body_css}</style></head><body>{body}</body></html>");
    let page = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    page.tree.nodes.iter().filter(|n| n.fixed).map(|n| n.name.as_deref().unwrap_or_default().to_string()).collect()
}

#[test]
fn a_fixed_pseudo_element_is_fixed() {
    assert_eq!(fixed_names("body::before { content: ''; position: fixed; top: 0; left: 0; right: 0; height: 30px }", "<p>x</p>"), ["::before"]);
    assert_eq!(fixed_names("p::after { content: 'a'; position: fixed; top: 0 }", "<p>x</p>"), ["::after"]);
    assert_eq!(fixed_names("div { position: fixed; top: 0 }", "<div>x</div>"), ["div"]);
}

#[test]
fn a_pseudo_element_not_fixed_is_not() {
    assert!(fixed_names("body::before { content: ''; position: absolute; top: 0 }", "<p>x</p>").is_empty());
    assert!(fixed_names("p::before { content: 'a'; position: sticky; top: 0 }", "<p>x</p>").is_empty());
}
