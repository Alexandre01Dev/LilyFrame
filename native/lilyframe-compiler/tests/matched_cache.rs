//! The cache of computed values (`compute::MatchedCache`, Chromium's MatchedPropertiesCache): an element matched as one
//! before it, under a parent of the same values, takes what that one computed. A page compiled with it, and restyled in
//! place with it, must be the page compiled without it, node for node; and what it keys on (the parent's values, a
//! style attribute's text, HTML's presentational hints, `lang`) must keep apart what it should.

use lilyframe_compiler::compiler::{compile_dom, matched_hits, set_matched_cache, CompiledPage};
use lilyframe_compiler::html::{self, DOCUMENT};
use lilyframe_compiler::record::{describe_differences, node_section};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{options, records};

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
fn positioned_rows_keep_each_offset_and_explicit_inheritance() {
    let rows = (0..24).map(|i| format!("<div style='position:absolute;top:{}px'><span>word</span><em style='top:inherit'>x</em></div>", i * 19 - 8)).collect::<String>();
    let input = text(&rows);
    let before = matched_hits();
    let with = compiled(&input, true);
    assert!(matched_hits() >= before + 23);
    assert_same(&with, &compiled(&input, false), "row offsets");
    same_with_and_without("<div style='top:2em'>a</div><div style='top:30%'>b</div><div style='top:1px;inset:0'>c</div>");
}

#[test]
fn literal_boxes_reuse_declarations_but_inherit_each_parents_metrics() {
    // Every parent has a distinct size, so there is no exact parent hit.
    // The span inherits both metrics, including the kind of its line height.
    let rows = (10..34).map(|size| {
        let height = if size % 2 == 0 { format!("{}px", size + 8) } else { "1.5".to_string() };
        format!("<div style='font-size:{size}px;line-height:{height}'><span style='display:inline;font-size:inherit;color:#123;padding:0 2px'>x</span></div>")
    }).collect::<String>();
    let input = text(&rows);
    let before = matched_hits();
    let with = compiled(&input, true);
    assert!(matched_hits() - before >= 23, "literal spans should reuse the first match");
    assert_same(&with, &compiled(&input, false), "different inherited text sizes and line heights");

    // A superficially identical property list can depend on either metric,
    // override one of them, or depend on a different inherited colour.
    for declarations in ["padding:1em", "width:3ch", "height:2lh", "font-size:12px", "line-height:125%", "padding:var(--pad, 1em)", "color:inherit"] {
        let rows = [("12", "red"), ("20", "red"), ("24", "blue"), ("16", "red")].map(|(size, color)| {
            format!("<div style='font-size:{size}px;color:{color}'><span style='{declarations}'>x</span></div>")
        }).join("");
        let input = text(&rows);
        assert_same(&compiled(&input, true), &compiled(&input, false), declarations);
    }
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
    // (What a rule rolls back leaves no declaration of its own.)
    same_with_and_without("<style>.r { width: revert }</style><table width=90><td>a</table><table width=90 class=r><td>a</table><table width=90 style='width: revert'><td>a</table><table width=90><td>a</table>");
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

/// A seeded generator (xorshift64*): the same pages on every run.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[(self.next() % of.len() as u64) as usize]
    }
}

/// A random tree of elements alike and not: classes that inherit, ask `inherit`, read variables, set the font size in
/// em, the language, style attributes, presentational hints.
fn random_body(r: &mut Seeded, depth: usize) -> String {
    let mut out = String::new();
    for _ in 0..(1 + r.next() % 4) {
        let tag = r.pick(&["div", "p", "span", "b", "td", "img", "li"]);
        let class = r.pick(&["", "s", "i", "v", "row", "cell", "l", "f", "g"]);
        let style = r.pick(&["", "", "", " style='color: green'", " style='--c: red'", " style='font-size: 2em'", " style='border-top: 4px solid'", " style='margin-left: 3px'"]);
        let other = r.pick(&["", "", "", " lang=fr", " lang=en", " width=12", " hidden", " dir=rtl"]);
        let inner = if depth > 0 && r.next() % 3 != 0 { random_body(r, depth - 1) } else { r.pick(&["a", "b", "", "texte"]).to_string() };
        if tag == "img" {
            out += &format!("<img class='{class}'{style}{other}>");
        } else if tag == "td" {
            out += &format!("<table><tr><td class='{class}'{style}{other}>{inner}</td><td class='{class}'>{inner}</td></tr></table>");
        } else if tag == "li" {
            out += &format!("<ul><li class='{class}'{style}{other}>{inner}</li><li class='{class}'>{inner}</li></ul>");
        } else {
            out += &format!("<{tag} class='{class}'{style}{other}>{inner}</{tag}>");
        }
    }
    out
}

#[test]
fn random_pages_compile_and_restyle_as_without_the_cache() {
    // (The fuzz this change asks, seeded: CONSIGNES Â§5 B.)
    let extra = "<style>.f { font-size: 1.5em; line-height: 1.2 } .g { color: currentcolor; border: 1px solid; margin: var(--m, 1em) } \
                 body.moving .cell, body.moving .s { padding: 3px } [lang=fr] .g { font-style: italic }</style>";
    let mut r = Seeded(0x9e37_79b9_7f4a_7c15);
    for page in 0..120 {
        let body = random_body(&mut r, 4);
        let text = text(&format!("{extra}{body}"));
        assert_same(&compiled(&text, true), &compiled(&text, false), &format!("page {page}: {body}"));
        // Restyled in place with the cache, as the page compiled again without it.
        set_matched_cache(Some(true));
        let mut restyled = compile_dom(html::parse_with(&text, false, true), options());
        let b = restyled.dom.find_by_id(DOCUMENT, "b").unwrap();
        let class = if r.next() % 2 == 0 { "moving" } else { "s" };
        let done = restyled.restyle_attributes(&[(b, "class".to_string(), Some(class.to_string()))]);
        set_matched_cache(Some(false));
        if done.is_some() {
            let fresh = compile_dom(restyled.dom.clone(), options());
            assert_same(&restyled, &fresh, &format!("page {page} restyled: {body}"));
        }
        set_matched_cache(None);
    }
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
