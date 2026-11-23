//! Attributes a script changes, restyled in place (`CompiledPage::restyle_attributes`, what FrogLight does with a batch
//! of the JS bridge's changes that only touches attributes), against the same DOM compiled again: every node's record
//! must be the same; and what cannot be done in place (a box added or removed) is refused.

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage};
use lilyframe_compiler::html::{self, DOCUMENT};
use lilyframe_compiler::record::record;
use std::collections::HashMap;

const CSS: &str = "<style>
p:hover { color: red }
.x { color: blue }
.wide { width: 300px }
.big { font-size: 30px }
.open .child { background: yellow; padding: 3px }
.a + .b { margin-left: 10px }
.a ~ .c { border: 2px solid green }
.hide { display: none }
[data-on] > i { font-weight: bold }
</style>";

/// As FrogLight compiles a page (best effort: what the compiler cannot do yet is approximated, the page still shown).
fn options() -> CompileOptions {
    CompileOptions { color_scheme_dark: Some(false), ..lilyframe_compiler::site::desktop_options(800.0, 600.0) }
}

fn records(page: &CompiledPage) -> Vec<Vec<u8>> {
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    order.iter().map(|&n| record(&page.tree, n, &index)).collect()
}

/// The page `body` compiled, the attribute `changes` (element id, name, value or None) restyled in place; then the
/// same DOM changed and compiled again. None when the page refused to restyle in place.
fn in_place_and_fresh(body: &str, changes: &[(&str, &str, Option<&str>)]) -> Option<(Vec<Vec<u8>>, Vec<Vec<u8>>)> {
    let text = format!("<!doctype html><html><head>{CSS}<meta id=m name=x content=y></head><body>{body}</body></html>");
    let mut page = compile_dom(html::parse_with(&text, false, true), options());
    assert!(page.has_states(), "the page keeps its compilation (a :hover rule)");
    let changes: Vec<(usize, String, Option<String>)> = changes
        .iter()
        .map(|(id, name, value)| (page.dom.find_by_id(DOCUMENT, id).expect(id), name.to_string(), value.map(str::to_string)))
        .collect();
    page.restyle_attributes(&changes)?;
    let in_place = records(&page);
    let mut dom = html::parse_with(&text, false, true);
    for (e, name, value) in &changes {
        match value {
            Some(v) => dom[*e].set_attr(name, v.clone()),
            None => {
                dom[*e].remove_attr(name);
            }
        }
    }
    Some((in_place, records(&compile_dom(dom, options()))))
}

fn same(body: &str, changes: &[(&str, &str, Option<&str>)]) {
    let (in_place, fresh) = in_place_and_fresh(body, changes).unwrap_or_else(|| panic!("not restyled in place: {body} {changes:?}"));
    assert_eq!(in_place.len(), fresh.len(), "{body}");
    for (i, (a, b)) in in_place.iter().zip(&fresh).enumerate() {
        assert!(a == b, "node {i} differs once restyled in place: {body} {changes:?}");
    }
}

#[test]
fn a_class_restyles_what_is_under_it_and_its_next_siblings() {
    same("<div id=d><span class=child>one</span><p>two</p></div>", &[("d", "class", Some("open"))]);
    same("<div id=a>a</div><div class=b>b</div><div class=c>c</div>", &[("a", "class", Some("a"))]);
    same("<div id=d class=wide><b>w</b></div>", &[("d", "class", None)]);
    same("<div id=d>x<i>y</i></div>", &[("d", "data-on", Some(""))]);
}

#[test]
fn an_inline_style_and_what_inherits_it() {
    same("<div id=d style='width:100px'>x</div>", &[("d", "style", Some("width:200px; color: green; margin: 4px"))]);
    same("<section id=s><p>inherits <b>the size</b></p></section>", &[("s", "class", Some("big x"))]);
    // Several changes in one batch, the last one of an attribute winning.
    same(
        "<div id=d>d</div><div id=e class=b>e</div>",
        &[("d", "style", Some("color: red")), ("e", "class", Some("wide")), ("d", "style", Some("color: navy"))],
    );
}

#[test]
fn a_box_added_or_removed_is_compiled_again() {
    // A class that brings a ::before (a generated box more): refused, or right.
    let body = "<p id=d>text</p>";
    let styled = format!("<style>.pre::before {{ content: '> ' }}</style>{body}");
    assert!(!same_or_refused(&styled, &[("d", "class", Some("pre"))]), "a generated box added is not patched in place");
    // An element under one shown as none: refused, or right.
    same_or_refused("<div class=hide><p id=d>x</p></div>", &[("d", "class", Some("x"))]);
}

#[test]
fn what_is_not_drawn_changes_nothing() {
    same("<p>p</p>", &[("m", "content", Some("z"))]);
}

/// Restyled in place and the same as compiled again, or refused.
fn same_or_refused(body: &str, changes: &[(&str, &str, Option<&str>)]) -> bool {
    match in_place_and_fresh(body, changes) {
        None => false,
        Some((in_place, fresh)) => {
            assert_eq!(in_place.len(), fresh.len(), "{body}");
            for (i, (a, b)) in in_place.iter().zip(&fresh).enumerate() {
                assert!(a == b, "node {i} differs once restyled in place: {body} {changes:?}");
            }
            true
        }
    }
}

#[test]
fn a_display_or_a_position_that_changes_is_right_or_compiled_again() {
    let cases: &[(&str, &str)] = &[
        ("<div id=d>x</div><p>p</p>", "display: none"),
        ("<div id=d class=hide>x<b>y</b></div><p>p</p>", ""),
        ("<span id=d>x</span> y", "display: block"),
        ("<p>a <span id=d>b <i>c</i></span> d</p>", "display: block"),
        ("<div><div id=d>a</div><div>b</div></div>", "display: inline"),
        ("<div id=d><i>a</i> b<p>c</p></div>", "display: flex"),
        ("<div id=d><i>a</i> b<p>c</p></div>", "display: grid; grid-template-columns: 1fr 1fr"),
        ("<div id=d><div>x</div><div>y</div></div>", "display: table"),
        ("<ul><li id=d>x</li><li>y</li></ul>", "display: block"),
        ("<div><p id=d>x<b>y</b></p></div>", "display: contents"),
        ("<div>a<span id=d>x<b>y</b></span>b</div>", "position: absolute; top: 5px"),
        ("<div>a<span id=d>x<b>y</b></span>b</div>", "float: left; width: 40px"),
        ("<div id=d><p>x</p></div>", "display: inline-block; width: 50px"),
        ("<div id=d><p>x</p><p>y</p></div>", "columns: 2"),
    ];
    let mut in_place = 0;
    for (body, style) in cases {
        let changes = [("d", "style", if style.is_empty() { None } else { Some(*style) })];
        let done = same_or_refused(body, &changes);
        in_place += done as usize;
        eprintln!("{}: {body} + {style}", if done { "in place, identical" } else { "compiled again" });
    }
    // An element shown as none keeps its node: every one of these is done in place.
    assert_eq!(in_place, cases.len());
}
