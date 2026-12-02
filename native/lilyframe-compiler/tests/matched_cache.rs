//! The cache of computed values (`compute::MatchedCache`, Chromium's MatchedPropertiesCache): an element matched as one
//! before it, under a parent of the same values, takes what that one computed. A page compiled with it, and restyled in
//! place with it, must be the page compiled without it, node for node; and what it keys on (the parent's values, a
//! style attribute's text, HTML's presentational hints, `lang`) must keep apart what it should.

use lilyframe_compiler::compiler::{compile_dom, matched_hits, set_matched_cache, CompileOptions, CompiledPage};
use lilyframe_compiler::html::{self, DOCUMENT};
use lilyframe_compiler::record::{describe_differences, node_section, record};
use std::collections::HashMap;

const CSS: &str = "<style>
p:hover { color: red }
.s { padding: 1px }
.i { border: 0 solid; border-top-width: inherit }
.v { color: var(--c); margin-left: var(--m, 2px) }
.row { display: flex; gap: 2px }
.row > .cell { padding: 2px 4px; color: #333 }
body.moving, body.moving * { cursor: grabbing; user-select: none }
:lang(fr) > .l { margin-top: 5px }
</style>";

fn options() -> CompileOptions {
    CompileOptions { color_scheme_dark: Some(false), ..lilyframe_compiler::site::desktop_options(800.0, 600.0) }
}

fn records(page: &CompiledPage) -> Vec<Vec<u8>> {
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    order.iter().map(|&n| record(&page.tree, n, &index)).collect()
}

fn text(body: &str) -> String {
    format!("<!doctype html><html><head>{CSS}</head><body id=b>{body}</body></html>")
}

fn compiled(text: &str, cache: bool) -> CompiledPage {
    set_matched_cache(Some(cache));
    let page = compile_dom(html::parse_with(text, false, true), options());
    set_matched_cache(None);
    page
}

fn assert_same(a: &CompiledPage, b: &CompiledPage, what: &str) {
    let (x, y) = (records(a), records(b));
    if x != y {
        for line in describe_differences(&node_section(&a.tree, a.root.unwrap()), &node_section(&b.tree, b.root.unwrap()), 12) {
            eprintln!("differs: {line}");
        }
    }
    assert_eq!(x.len(), y.len(), "as many nodes: {what}");
    for (i, (p, q)) in x.iter().zip(&y).enumerate() {
        assert!(p == q, "node {i} differs with the cache: {what}");
    }
}

/// The page compiled with the cache and without it: the same records; and the cache gave some element its values.
fn same_with_and_without(body: &str) {
    // (Two paragraphs alike after it: the cache has at least one element to give its values.)
    let text = text(&format!("{body}<p class=s>q</p><p class=s>q</p>"));
    let before = matched_hits();
    let with = compiled(&text, true);
    assert!(matched_hits() > before, "the cache gave no element its values: {body}");
    let without = compiled(&text, false);
    assert_same(&with, &without, body);
}

#[test]
fn elements_matched_alike_under_parents_of_other_values_compute_their_own() {
    // An inherited colour, a custom property, a non-inherited value asked with `inherit`.
    same_with_and_without("<div style='color: red'><span class=s>a</span></div><div style='color: blue'><span class=s>a</span></div>");
    same_with_and_without("<div style='--c: red'><b class=v>a</b></div><div style='--c: blue; --m: 9px'><b class=v>a</b></div><div><b class=v>a</b></div>");
    same_with_and_without("<div style='border-top: 3px solid'><p class=i>a</p></div><div style='border-top: 8px solid'><p class=i>a</p></div>");
    // Font sizes in em, under parents of other sizes.
    same_with_and_without("<div style='font-size: 10px'><i style='margin: 1em'>a</i><i style='margin: 1em'>b</i></div><div style='font-size: 20px'><i style='margin: 1em'>a</i></div>");
}

#[test]
fn style_attributes_and_presentational_hints_are_keys_by_what_they_say() {
    same_with_and_without("<p class=s style='margin-left: 3px'>a</p><p class=s style='margin-left: 9px'>b</p><p class=s style='margin-left: 3px'>c</p>");
    same_with_and_without("<img width=10 height=10><img width=40 height=40><img width=10 height=10>");
    same_with_and_without("<table><tr><td width=10>a</td><td width=40>b</td><td width=10>c</td></tr></table>");
    same_with_and_without("<p>a<br clear=left>b<br clear=right>c<br clear=left></p>");
}

#[test]
fn an_elements_language_keeps_it_apart() {
    same_with_and_without("<div lang=fr><p class=l>a</p></div><div lang=en><p class=l>a</p></div><p lang=de class=s>x</p><p lang=ja class=s>y</p>");
}

#[test]
fn the_substitution_budget_runs_out_where_it_would_without_the_cache() {
    // Twelve elements alike, each substituting 1 MiB (MAX_SUBSTITUTED_BYTES is 8): without the cache the ninth's var()
    // is invalid, and every one after it, #last's too. Elements the cache gave their values spend what their
    // computation substituted; else #last had its 10 px (untrusted_depth's a_documents_var_substitutions_stop_at_their_budget).
    let big = format!("'{}'", "a".repeat((1 << 20) - 2));
    let css = format!("<style>body {{ --big: {big}; --w: 10px }} #last {{ width: var(--w) }} .d {{ margin-left: var(--big) }}</style>");
    let text = format!("<!doctype html><html><head>{css}</head><body>{}<div id=last>x</div><p class=s>q</p><p class=s>q</p></body></html>", "<div class=d></div>".repeat(12));
    let before = matched_hits();
    let with = compiled(&text, true);
    assert!(matched_hits() > before);
    let without = compiled(&text, false);
    assert_same(&with, &without, "past the substitution budget");
    let width = |p: &CompiledPage| p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("last")).expect("#last").style.width;
    assert_ne!(width(&with), lilyframe_compiler::ui::UiLength::Points(10.0));
}

#[test]
fn rows_of_a_list_take_their_values_from_the_cache() {
    let rows: String = (0..40).map(|i| format!("<div class=row><span class=cell>{i}</span><span class=cell>name</span><span class=cell>{i} MB</span></div>")).collect();
    let text = text(&rows);
    let before = matched_hits();
    let with = compiled(&text, true);
    // Three cells and a row each, the first row's alone computed.
    assert!(matched_hits() - before >= 39 * 4, "rows from the cache: {}", matched_hits() - before);
    assert_same(&with, &compiled(&text, false), "40 rows");
}

#[test]
fn a_class_on_the_body_restyles_every_row_as_the_page_compiled_again() {
    let rows: String = (0..30).map(|i| format!("<div class=row><span class=cell>{i}</span><span class=cell style='width: {}px'>n</span></div>", 20 + i % 3)).collect();
    let text = text(&rows);
    for class in [Some("moving"), None] {
        set_matched_cache(Some(true));
        let mut page = compile_dom(html::parse_with(&text, false, true), options());
        let body = page.dom.find_by_id(DOCUMENT, "b").unwrap();
        if class.is_none() {
            page.restyle_attributes(&[(body, "class".to_string(), Some("moving".to_string()))]).expect("in place");
        }
        let before = matched_hits();
        page.restyle_attributes(&[(body, "class".to_string(), class.map(str::to_string))]).expect("in place");
        assert!(matched_hits() - before >= 29 * 2, "the restyle's rows from the cache: {}", matched_hits() - before);
        set_matched_cache(None);
        set_matched_cache(Some(false));
        let fresh = compile_dom(page.dom.clone(), options());
        set_matched_cache(None);
        assert_same(&page, &fresh, &format!("body class {class:?}"));
    }
}
