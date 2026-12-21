//! A `::before` whose `content` reads a custom property its own rule declares (Tailwind's `before:` utilities:
//! `--tw-content: ""; content: var(--tw-content)`).
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() })
}

/// The names of the page's generated boxes.
fn generated(css: &str, body: &str) -> Vec<String> {
    page(css, body).tree.nodes.iter().filter_map(|n| n.name.as_deref().map(str::to_string)).filter(|n| n.starts_with("::")).collect()
}

#[test]
fn a_pseudo_elements_content_reads_its_own_custom_property() {
    assert_eq!(generated("p::before { --c: ''; content: var(--c); display: inline-block }", "<p>x</p>"), ["::before"]);
    // Its element's still, inherited; its own over it.
    assert_eq!(generated("p { --c: 'a' } p::after { content: var(--c); display: block }", "<p>x</p>"), ["::after"]);
    assert_eq!(generated("p { --c: none } p::after { --c: 'a'; content: var(--c); display: block }", "<p>x</p>"), ["::after"]);
}

#[test]
fn a_pseudo_element_whose_property_says_none_or_nothing_has_no_box() {
    assert!(generated("p::before { --c: none; content: var(--c); display: block }", "<p>x</p>").is_empty());
    assert!(generated("p { --c: 'a' } p::before { --c: none; content: var(--c); display: block }", "<p>x</p>").is_empty());
    assert!(generated("p::before { content: var(--no-such); display: block }", "<p>x</p>").is_empty());
    assert!(generated("p::before { content: none; display: block }", "<p>x</p>").is_empty());
}
