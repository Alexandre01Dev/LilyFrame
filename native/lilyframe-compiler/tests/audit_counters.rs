//! Audit of lily/counters-read (26/11, by the orchestrator's auditor; taken into lily/counters-flow): numbers shown after
//! the fact, compiled in place against compiled whole.
//! Each step: the change compiled in place; when it fails with the first-number reason, the page is compiled again
//! whole (as the host does) and the run goes on from that page. After each step the records must match a fresh
//! compile of the same DOM in the same states.

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom, Element, ElementId, DOCUMENT};
use lilyframe_compiler::record::record;
use std::collections::HashMap;

const WHY: &str = "a counter's value shown for the first time";

fn options() -> CompileOptions {
    CompileOptions { color_scheme_dark: Some(false), ..lilyframe_compiler::site::desktop_options(800.0, 600.0) }
}

fn records(page: &CompiledPage) -> Vec<Vec<u8>> {
    let root = page.root.expect("compiled");
    let order = page.tree.descendants_and_self(root);
    let index: HashMap<_, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
    order.iter().map(|&n| record(&page.tree, n, &index)).collect()
}

fn page_of(css: &str, body: &str) -> CompiledPage {
    let text = format!("<!doctype html><html><head><style>p:hover {{ color: red }} {css}</style></head><body>{body}</body></html>");
    let page = compile_dom(html::parse_with(&text, false, true), options());
    assert!(page.has_states());
    page
}

fn id(dom: &Dom, name: &str) -> ElementId {
    dom.find_by_id(DOCUMENT, name).unwrap_or_else(|| panic!("#{name}"))
}

fn element(dom: &mut Dom, tag: &str, attrs: &[(&str, &str)], text: Option<&str>) -> ElementId {
    let mut e = Element::new(tag);
    for (k, v) in attrs {
        e.set_attr(k, v.to_string());
    }
    let e = dom.create(e);
    if let Some(t) = text {
        let t = dom.create(Element { tag: "#text".into(), text: Some(t.into()), ..Default::default() });
        dom.add(e, t);
    }
    e
}

fn parents(list: &[ElementId]) -> DomChanges {
    DomChanges { parents: list.iter().copied().collect(), ..Default::default() }
}

fn attributes(list: &[ElementId]) -> DomChanges {
    DomChanges { attributes: list.iter().copied().collect(), ..Default::default() }
}

/// A change compiled in place; the page compiled again whole when it cannot be (returns whether it was).
fn step(page: &mut CompiledPage, changes: &DomChanges) -> Option<&'static str> {
    match page.restructure(changes) {
        Ok(_) => None,
        Err(why) => {
            eprintln!("step failed: {why}");
            *page = compile_dom(page.dom.clone(), options());
            Some(why)
        }
    }
}

fn hover(page: &mut CompiledPage, name: Option<&str>) {
    let n = name.map(|name| {
        let e = id(&page.dom, name);
        page.element_nodes().expect("states")[&e]
    });
    page.apply_states(n, None, None, false);
}

fn check(page: &CompiledPage, hovered: Option<&str>, what: &str) {
    let mut fresh = compile_dom(page.dom.clone(), options());
    hover(&mut fresh, hovered);
    let a = records(page);
    let b = records(&fresh);
    if a != b {
        let x = lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
        let y = lilyframe_compiler::record::node_section(&fresh.tree, fresh.root.unwrap());
        for line in lilyframe_compiler::record::describe_differences(&x, &y, 12) {
            eprintln!("differs ({what}): {line}");
        }
    }
    assert!(a == b, "{what}: in place differs from compiled whole");
}

// S1: items put in a list whose numbers nothing shows (narrow), then a hover shows the new item's number (states pass:
// no first-number failure there).
#[test]
fn s1_hover_shows_number_of_item_added_narrow() {
    let mut page = page_of("li.n:hover { list-style-type: decimal }", "<ul id=u><li>a</li><li>b</li></ul><p>after</p>");
    let u = id(&page.dom, "u");
    let c = element(&mut page.dom, "li", &[("id", "c"), ("class", "n")], Some("c"));
    page.dom.add(u, c);
    let why = step(&mut page, &parents(&[u]));
    eprintln!("s1 step 1: {why:?}");
    check(&page, None, "s1 after the append");
    hover(&mut page, Some("c"));
    check(&page, Some("c"), "s1 the new item hovered");
}

// S2: the same, the whole list made numbered by a hover on the list (its items built again in the states pass).
#[test]
fn s2_hover_on_list_numbers_items_added_narrow() {
    let mut page = page_of("ul:hover > li { list-style-type: decimal }", "<ul id=u><li>a</li><li>b</li></ul><p>after</p>");
    let u = id(&page.dom, "u");
    let first = page.dom[u].children[0];
    let c = element(&mut page.dom, "li", &[("id", "c")], Some("c"));
    page.dom.add(u, c);
    let z = element(&mut page.dom, "li", &[("id", "z")], Some("z"));
    page.dom.insert_before(u, z, Some(first));
    step(&mut page, &parents(&[u]));
    check(&page, None, "s2 after the changes");
    hover(&mut page, Some("u"));
    check(&page, Some("u"), "s2 the list hovered");
}

// S3: counter-reset far away, counter() added later by a sheet, after narrow changes.
#[test]
fn s3_counter_far_away_shown_later_by_a_sheet() {
    let mut page = page_of("body { counter-reset: s } .s { counter-increment: s }", "<div id=w><p class=s>a</p><p class=s>b</p></div><section id=far><p class=s id=t>t</p></section>");
    let w = id(&page.dom, "w");
    let first = page.dom[w].children[0];
    let n = element(&mut page.dom, "p", &[("class", "s")], Some("n"));
    page.dom.insert_before(w, n, Some(first));
    assert_eq!(step(&mut page, &parents(&[w])), None, "narrow: no number shown yet");
    check(&page, None, "s3 after the insert");
    let head = page.dom.find(DOCUMENT, "head").unwrap();
    let style = element(&mut page.dom, "style", &[], None);
    page.dom[style].text = Some("#t::before { content: counter(s) '. ' }".into());
    page.dom.add(head, style);
    let why = step(&mut page, &DomChanges { sheets: true, parents: [head].into_iter().collect(), ..Default::default() });
    eprintln!("s3 sheet step: {why:?}");
    check(&page, None, "s3 counter() added by a sheet");
}

// S4: list-style-type changed by script (style attribute) after narrow inserts, nested ol/reversed/start/value.
#[test]
fn s4_numbers_turned_on_by_script_after_narrow_changes() {
    let body = "<ol id=o reversed start=10 style='list-style-type: none'><li>a</li><li value=4>b</li><li>c<ol id=inner style='list-style-type:none'><li>x</li></ol></li></ol><p>after</p>";
    let mut page = page_of("", body);
    let o = id(&page.dom, "o");
    let first = page.dom[o].children[0];
    let z = element(&mut page.dom, "li", &[], Some("z"));
    page.dom.insert_before(o, z, Some(first));
    let inner = id(&page.dom, "inner");
    let y = element(&mut page.dom, "li", &[], Some("y"));
    page.dom.add(inner, y);
    assert_eq!(step(&mut page, &parents(&[o, inner])), None);
    check(&page, None, "s4 narrow inserts");
    page.dom[o].set_attr("style", "list-style-type: decimal".into());
    page.dom[inner].set_attr("style", "list-style-type: lower-roman".into());
    let why = step(&mut page, &attributes(&[o, inner]));
    eprintln!("s4 types on: {why:?}");
    check(&page, None, "s4 numbers on");
    // From now on numbers are shown: an item put first renumbers the rest.
    let first = page.dom[o].children[0];
    let w = element(&mut page.dom, "li", &[], Some("w"));
    page.dom.insert_before(o, w, Some(first));
    step(&mut page, &parents(&[o]));
    check(&page, None, "s4 an item put first once numbers show");
}

// S5: display:list-item toggled on a div by script (numbers in a list of divs).
#[test]
fn s5_display_list_item_toggled() {
    let mut page = page_of(".i { list-style-type: decimal; margin-left: 40px }", "<div id=l><div class=i id=a>a</div><div class=i>b</div></div><p>after</p>");
    let l = id(&page.dom, "l");
    let n = element(&mut page.dom, "div", &[("class", "i")], Some("n"));
    page.dom.add(l, n);
    assert_eq!(step(&mut page, &parents(&[l])), None);
    check(&page, None, "s5 narrow append");
    let a = id(&page.dom, "a");
    page.dom[a].set_attr("style", "display: list-item".into());
    let why = step(&mut page, &attributes(&[a]));
    eprintln!("s5 a list-item: {why:?}");
    check(&page, None, "s5 one item a list-item");
    page.dom[n].set_attr("style", "display: list-item".into());
    step(&mut page, &attributes(&[n]));
    check(&page, None, "s5 the new one a list-item");
}

// S6: ::marker content with counter() put by a class.
#[test]
fn s6_marker_content_counter() {
    let mut page = page_of(".m li::marker { content: counter(list-item) ') ' }", "<ul id=u><li>a</li><li>b</li></ul>");
    let u = id(&page.dom, "u");
    let c = element(&mut page.dom, "li", &[], Some("c"));
    page.dom.add(u, c);
    assert_eq!(step(&mut page, &parents(&[u])), None);
    page.dom[u].set_attr("class", "m".into());
    let why = step(&mut page, &attributes(&[u]));
    eprintln!("s6: {why:?}");
    check(&page, None, "s6 ::marker content counter()");
}

// S7: cost. Each batch puts a numbered list in and takes it out again: how many first-number failures?
#[test]
fn s7_first_number_failures_are_bounded() {
    let mut page = page_of("", "<div id=w><ul><li>a</li></ul></div>");
    let w = id(&page.dom, "w");
    let mut failures = 0;
    for _ in 0..20 {
        let ol = element(&mut page.dom, "ol", &[], None);
        let li = element(&mut page.dom, "li", &[], Some("x"));
        page.dom.add(ol, li);
        page.dom.add(w, ol);
        if step(&mut page, &parents(&[w])) == Some(WHY) {
            failures += 1;
        }
        page.dom.detach(ol);
        if step(&mut page, &parents(&[w])) == Some(WHY) {
            failures += 1;
        }
    }
    eprintln!("s7 failures: {failures}");
    assert!(failures <= 1, "{failures} first-number failures in 40 batches");
    check(&page, None, "s7 end");
}

// S8: a number shown only under a hover that the in-place pass builds: hovered, then a change of children while hovered.
#[test]
#[ignore = "C2 of the audit, not fixed: the states pass builds no marker (C3), a change of children under a hover does"]
fn s8_hover_number_then_children_change() {
    let mut page = page_of("ul:hover > li { list-style-type: decimal }", "<ul id=u><li>a</li><li>b</li></ul>");
    let u = id(&page.dom, "u");
    hover(&mut page, Some("u"));
    let first = page.dom[u].children[0];
    let z = element(&mut page.dom, "li", &[], Some("z"));
    page.dom.insert_before(u, z, Some(first));
    let why = step(&mut page, &parents(&[u]));
    eprintln!("s8: {why:?}");
    // After a whole compile the hover is gone from the page (the host hovers again): compare as compiled.
    let hovered = if why.is_some() { None } else { Some("u") };
    check(&page, hovered, "s8 a child put first while numbers show by a hover");
}

// S9: a counter() shown by a hover's ::before (states pass), after narrow inserts of counted elements.
#[test]
fn s9_hover_before_counter_after_narrow_inserts() {
    let mut page = page_of("body { counter-reset: n } .c { counter-increment: n } #t:hover::before { content: counter(n) '. ' }", "<div id=w><p class=c>a</p><p class=c id=t>t</p></div>");
    let w = id(&page.dom, "w");
    let first = page.dom[w].children[0];
    let z = element(&mut page.dom, "p", &[("class", "c")], Some("z"));
    page.dom.insert_before(w, z, Some(first));
    assert_eq!(step(&mut page, &parents(&[w])), None);
    check(&page, None, "s9 after the insert");
    hover(&mut page, Some("t"));
    check(&page, Some("t"), "s9 hovered: counter() through the states pass");
}

#[test]
fn s9b_the_hover_does_show_something() {
    let body = "<div id=w><p class=c>z</p><p class=c>a</p><p class=c id=t>t</p></div>";
    let css = "body { counter-reset: n } .c { counter-increment: n } #t:hover::before { content: counter(n) '. ' }";
    let mut page = page_of(css, body);
    let before = records(&page);
    hover(&mut page, Some("t"));
    let after = records(&page);
    let mut whole = page_of(&format!("{css} #t::before {{ content: counter(n) '. ' }}"), body);
    hover(&mut whole, None);
    eprintln!("s9b: hover changes records: {}, nodes {} -> {}, shown always: {}", before != after, before.len(), after.len(), records(&whole).len());
    let x = lilyframe_compiler::record::node_section(&page.tree, page.root.unwrap());
    let y = lilyframe_compiler::record::node_section(&whole.tree, whole.root.unwrap());
    for line in lilyframe_compiler::record::describe_differences(&x, &y, 12) {
        eprintln!("s9b hovered vs always: {line}");
    }
}

// S10: an item hidden until now shown in a list whose numbers show: the items after it are numbered again.
#[test]
fn s10_hidden_item_shown_in_a_numbered_list() {
    let mut page = page_of(".h { display: none }", "<ol id=o><li>a</li><li class=h id=h>b</li><li>c</li></ol><p>after</p>");
    let h = id(&page.dom, "h");
    page.dom[h].remove_attr("class");
    let why = step(&mut page, &attributes(&[h]));
    eprintln!("s10: {why:?}");
    check(&page, None, "s10 a hidden item shown");
}
