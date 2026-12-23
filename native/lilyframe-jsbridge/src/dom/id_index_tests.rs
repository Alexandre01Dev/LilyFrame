//! getElementById's index (`Dom::indexed_by_id`): the elements of each document's tree by their ID, kept through every
//! change of the tree and of the `id` attribute, and answering as a walk of the tree does (the first in tree order).

use super::treebuilder::parse_fragment;
use super::selectors::Selector;
use super::*;

/// The main document with an html element and a body: the body.
fn page(dom: &mut Dom) -> Id {
    let main = dom.main;
    let html = dom.create_element(main, NS_HTML, "", "html");
    dom.insert(main, html, NONE);
    let body = dom.create_element(main, NS_HTML, "", "body");
    dom.insert(html, body, NONE);
    body
}

fn element(dom: &mut Dom, parent: Id, local: &str, id: Option<&str>) -> Id {
    let e = dom.create_element(dom.main, NS_HTML, "", local);
    if let Some(id) = id {
        dom.set_attr(e, "id", id);
    }
    dom.insert(parent, e, NONE);
    e
}

fn by_id(dom: &Dom, id: &str) -> Id {
    dom.element_by_id(dom.main, id)
}

/// As getElementById was before the index (origin/main's `lfdom_elements`, how 3): a walk of the document's tree.
fn walked(dom: &Dom, root: Id, id: &str) -> Id {
    let mut steps = 0;
    for e in dom.descendants(root) {
        if out_of_budget(&mut steps) {
            break;
        }
        if dom.kind(e) == ELEMENT && dom.get_attr_ns(e, NS_NONE, "id") == Some(id) {
            return e;
        }
    }
    NONE
}

#[test]
fn duplicates_answer_the_first_in_tree_order_then_the_next_once_it_is_removed() {
    let mut dom = Dom::new();
    let body = page(&mut dom);
    let a = element(&mut dom, body, "div", Some("x"));
    let b = element(&mut dom, body, "div", Some("x"));
    assert_eq!(by_id(&dom, "x"), a);
    // A third one put before both: the first now, wherever it was put in the index.
    let c = dom.create_element(dom.main, NS_HTML, "", "p");
    dom.set_attr(c, "id", "x");
    dom.insert(body, c, a);
    assert_eq!(by_id(&dom, "x"), c);
    dom.remove(c);
    assert_eq!(by_id(&dom, "x"), a);
    dom.remove(a);
    assert_eq!(by_id(&dom, "x"), b);
    dom.remove(b);
    assert_eq!(by_id(&dom, "x"), NONE);
    // The first of two nested: the ancestor (it comes first in tree order).
    let outer = element(&mut dom, body, "div", Some("n"));
    let _inner = element(&mut dom, outer, "span", Some("n"));
    assert_eq!(by_id(&dom, "n"), outer);
}

#[test]
fn a_removed_subtree_takes_its_ids_and_brings_them_back_when_put_back() {
    let mut dom = Dom::new();
    let body = page(&mut dom);
    let box_ = element(&mut dom, body, "div", Some("box"));
    let p = element(&mut dom, box_, "p", Some("p1"));
    let s = element(&mut dom, p, "span", Some("s1"));
    dom.remove(box_);
    for id in ["box", "p1", "s1"] {
        assert_eq!(by_id(&dom, id), NONE, "{id} still found out of the document");
    }
    // Changed while out of the document: what it has when put back is what counts.
    dom.set_attr(s, "id", "s2");
    dom.insert(body, box_, NONE);
    assert_eq!((by_id(&dom, "box"), by_id(&dom, "p1"), by_id(&dom, "s1"), by_id(&dom, "s2")), (box_, p, NONE, s));
}

#[test]
fn an_id_set_renamed_or_removed_is_followed() {
    let mut dom = Dom::new();
    let body = page(&mut dom);
    let e = element(&mut dom, body, "div", None);
    assert_eq!(by_id(&dom, "a"), NONE);
    dom.set_attr(e, "id", "a");
    assert_eq!(by_id(&dom, "a"), e);
    dom.set_attr(e, "ID", "b"); // an HTML element's names in lower case
    assert_eq!((by_id(&dom, "a"), by_id(&dom, "b")), (NONE, e));
    assert!(dom.remove_attr(e, "id"));
    assert_eq!(by_id(&dom, "b"), NONE);
    // setAttributeNS(null, 'id') and removeAttributeNS(null, 'id').
    dom.set_attr_ns(e, NS_NONE, "", "id", "c");
    assert_eq!(by_id(&dom, "c"), e);
    assert!(dom.remove_attr_ns(e, NS_NONE, "id"));
    assert_eq!(by_id(&dom, "c"), NONE);
    // An `id` in another namespace is not the element's ID.
    dom.set_attr_ns(e, NS_XML, "xml", "id", "d");
    assert_eq!(by_id(&dom, "d"), NONE);
    // The empty ID is not indexed (getElementById('') is null before it asks).
    dom.set_attr(e, "id", "");
    assert_eq!(dom.indexed_by_id(dom.main, "", true), None);
    assert!(dom.ids.get(&dom.main).is_none_or(|m| !m.contains_key("")));
    // A second <body> tag's attributes on the body in the tree (the parser's push_attr).
    let local = dom.atoms.intern("id");
    dom.push_attr(body, Attr { ns: NS_NONE, uri: 0, prefix: 0, local, value: "the-body".into() });
    assert_eq!(by_id(&dom, "the-body"), body);
}

#[test]
fn a_subtree_moved_in_the_document_is_found_at_its_new_place() {
    let mut dom = Dom::new();
    let body = page(&mut dom);
    let left = element(&mut dom, body, "div", Some("left"));
    let right = element(&mut dom, body, "div", Some("right"));
    let a = element(&mut dom, left, "p", Some("dup"));
    let moved = element(&mut dom, right, "section", Some("moved"));
    let b = element(&mut dom, moved, "p", Some("dup"));
    assert_eq!(by_id(&dom, "dup"), a);
    // The section with its `dup` put before the left box: its `dup` first now.
    dom.insert(body, moved, left);
    assert_eq!((by_id(&dom, "moved"), by_id(&dom, "dup")), (moved, b));
    assert_eq!(dom.node(moved).parent, body);
    // And into the left box, after `a`.
    dom.insert(left, moved, NONE);
    assert_eq!(by_id(&dom, "dup"), a);
    // replaceChild: the left box replaced by the right one.
    dom.insert(body, right, left);
    dom.remove(left);
    assert_eq!((by_id(&dom, "left"), by_id(&dom, "dup"), by_id(&dom, "moved"), by_id(&dom, "right")), (NONE, NONE, NONE, right));
}

#[test]
fn inner_html_replacing_children_replaces_their_ids() {
    let mut dom = Dom::new();
    let body = page(&mut dom);
    let list = element(&mut dom, body, "ul", Some("list"));
    for round in 0..3 {
        let html: String = (0..4).map(|i| format!("<li id=\"r{round}-{i}\"><b id=\"b{round}-{i}\">x</b></li>")).collect();
        let main = dom.main;
        let fragment = parse_fragment(&mut dom, list, main, &html, false);
        // Parsed into a fragment: nothing of it in the document yet.
        assert_eq!(by_id(&dom, &format!("r{round}-0")), NONE);
        while dom.node(list).first != NONE {
            let first = dom.node(list).first;
            dom.remove(first);
        }
        dom.insert(list, fragment, NONE);
        for i in 0..4 {
            let li = by_id(&dom, &format!("r{round}-{i}"));
            assert_eq!(dom.node(li).parent, list);
            assert_eq!(dom.node(by_id(&dom, &format!("b{round}-{i}"))).parent, li);
        }
        if round > 0 {
            assert_eq!(by_id(&dom, &format!("r{}-0", round - 1)), NONE);
        }
    }
    // textContent = '' takes them all.
    dom.set_text_content(list, "");
    assert_eq!(by_id(&dom, "r2-0"), NONE);
    assert_eq!(by_id(&dom, "list"), list);
}

#[test]
fn a_clone_is_not_found_until_it_is_inserted() {
    let mut dom = Dom::new();
    let body = page(&mut dom);
    let card = element(&mut dom, body, "div", Some("card"));
    let title = element(&mut dom, card, "h2", Some("title"));
    let copy = dom.clone_node(card, true, dom.main);
    assert_eq!((by_id(&dom, "card"), by_id(&dom, "title")), (card, title));
    // Its id changed out of the document: nothing to follow until it is in.
    dom.set_attr(copy, "id", "card2");
    assert_eq!(by_id(&dom, "card2"), NONE);
    dom.insert(body, copy, card);
    assert_eq!(by_id(&dom, "card2"), copy);
    // The copy's title comes first now.
    let copied_title = dom.node(copy).first;
    assert_eq!(by_id(&dom, "title"), copied_title);
}

#[test]
fn template_contents_shadow_trees_and_other_documents_are_apart() {
    let mut dom = Dom::new();
    let body = page(&mut dom);
    let other = dom.create_document();
    let html = dom.create_element(other, NS_HTML, "", "html");
    dom.set_attr(html, "id", "x");
    dom.insert(other, html, NONE);
    assert_eq!((by_id(&dom, "x"), dom.element_by_id(other, "x")), (NONE, html));
    let mine = element(&mut dom, body, "div", Some("x"));
    assert_eq!((by_id(&dom, "x"), dom.element_by_id(other, "x")), (mine, html));
    // In a fragment (a shadow root, a template's contents): a walk answers, the index does not.
    let fragment = dom.create_fragment(dom.main);
    let inside = dom.create_element(dom.main, NS_HTML, "", "i");
    dom.set_attr(inside, "id", "f");
    dom.insert(fragment, inside, NONE);
    assert_eq!(dom.indexed_by_id(fragment, "f", true), None);
    assert_eq!(dom.element_by_id(fragment, "f"), inside);
    assert_eq!(by_id(&dom, "f"), NONE);
}

#[test]
fn query_selector_of_an_id_answers_from_the_index_in_its_scope() {
    let mut dom = Dom::new();
    let body = page(&mut dom);
    let a = element(&mut dom, body, "div", Some("a"));
    let b = element(&mut dom, body, "div", Some("b"));
    let in_a = element(&mut dom, a, "p", Some("t"));
    let in_b = element(&mut dom, b, "p", Some("t"));
    // Exactly `#id`: the index's way.
    let s = Selector::parse("#t").unwrap();
    assert_eq!(s.single_id(), Some("t"));
    for other in ["div#t", "#t.c", "#t #t", "#t, #u", "p#t", "#t:hover", "#t[x]"] {
        assert_eq!(Selector::parse(other).unwrap().single_id(), None, "{other}");
    }
    assert_eq!(dom.query(dom.main, "#t", false), Some(vec![in_a]));
    assert_eq!(dom.query(dom.main, "#t", true), Some(vec![in_a, in_b]));
    // element.querySelector('#t'): its descendants only.
    assert_eq!(dom.query(b, "#t", false), Some(vec![in_b]));
    assert_eq!(dom.query(b, "#t", true), Some(vec![in_b]));
    // Never the scope element itself.
    assert_eq!(dom.query(a, "#a", false), Some(vec![]));
    assert_eq!(dom.query(in_a, "#t", true), Some(vec![]));
    // And getElementsBy... `lfdom_elements` how 3 on an element: the same scope.
    assert_eq!(dom.indexed_by_id(b, "t", true), Some(vec![in_b]));
    assert_eq!(dom.indexed_by_id(body, "t", true), Some(vec![in_a]));
    // A quirks-mode document matches `#T` ignoring case: walked, not indexed.
    dom.quirks.insert(dom.main, super::treebuilder::QUIRKS);
    assert_eq!(dom.query(dom.main, "#T", false), Some(vec![in_a]));
}

#[test]
fn a_freed_document_drops_its_index() {
    let mut dom = Dom::new();
    let doc = dom.create_document();
    let e = dom.create_element(doc, NS_HTML, "", "html");
    dom.set_attr(e, "id", "gone");
    dom.insert(doc, e, NONE);
    assert_eq!(dom.element_by_id(doc, "gone"), e);
    assert!(dom.ids.contains_key(&doc));
    dom.note_detached(doc);
    let freed = dom.reclaim(std::time::Instant::now(), &[]);
    assert!(freed.contains(&doc) && freed.contains(&e));
    assert!(!dom.ids.contains_key(&doc));
}

/// 10,000 elements, the last ones holding the ids looked for: the walk (origin/main's getElementById) against the
/// index. Printed with `--nocapture`.
#[test]
fn ten_thousand_elements_looked_up_by_id_walk_against_index() {
    CHECK_ID_INDEX.with(|c| c.set(false));
    let mut dom = Dom::new();
    let body = page(&mut dom);
    // 100 sections of 99 items: 10,000 elements with the sections and the body's own.
    let mut last = Vec::new();
    for s in 0..100 {
        let section = element(&mut dom, body, "section", Some(&format!("s{s}")));
        for i in 0..99 {
            let id = format!("s{s}-i{i}");
            last.push((element(&mut dom, section, "div", Some(&id)), id));
        }
    }
    assert!(dom.live_nodes() >= 10_000, "{}", dom.live_nodes());
    // The lookups: ids spread over the page (one in 100, from the start to the end), 1,000 each.
    let wanted: Vec<&(Id, String)> = last.iter().step_by(99).collect();
    const ROUNDS: usize = 10;
    let lookups = wanted.len() * ROUNDS;
    let t = std::time::Instant::now();
    for _ in 0..ROUNDS {
        for (e, id) in &wanted {
            assert_eq!(walked(&dom, dom.main, id), *e);
        }
    }
    let walk = t.elapsed();
    let t = std::time::Instant::now();
    const MORE: usize = 100;
    for _ in 0..ROUNDS * MORE {
        for (e, id) in &wanted {
            assert_eq!(dom.element_by_id(dom.main, id), *e);
        }
    }
    let index = t.elapsed() / MORE as u32;
    CHECK_ID_INDEX.with(|c| c.set(true));
    let per = |d: std::time::Duration| d.as_nanos() as f64 / lookups as f64;
    println!(
        "getElementById on {} nodes, {lookups} lookups: walk {:?} ({:.0} ns each), index {:?} ({:.0} ns each), {:.0}x",
        dom.live_nodes(),
        walk,
        per(walk),
        index,
        per(index),
        per(walk) / per(index).max(1e-9)
    );
    assert!(index < walk, "the index ({index:?}) is not faster than the walk ({walk:?})");
}

/// Templates nested as deep as a page likes, given from a document to another: each one's contents to the document that the
/// contents of the new one's belong to, without recursion.
#[test]
fn nested_templates_are_adopted_whole_and_without_recursion() {
    let mut dom = Dom::new();
    let (first, second) = (dom.create_document(), dom.create_document());
    let bottom = dom.create_element(first, NS_HTML, "", "template");
    let mut top = bottom;
    for _ in 0..100_000 {
        let outer = dom.create_element(first, NS_HTML, "", "template");
        let contents = dom.templates[&outer];
        dom.insert(contents, top, NONE);
        top = outer;
    }
    let owners = |dom: &Dom| [top, dom.templates[&top], bottom, dom.templates[&bottom]].map(|id| dom.node(id).owner);
    let theirs = |dom: &mut Dom, document: Id| {
        let one = dom.create_element(document, NS_HTML, "", "template");
        let inert = dom.node(dom.templates[&one]).owner;
        [document, inert, inert, inert]
    };
    let (of_first, of_second) = (theirs(&mut dom, first), theirs(&mut dom, second));
    assert!(of_first[1] != first && of_second[1] != second && of_first[1] != of_second[1]);
    assert_eq!(owners(&dom), of_first);
    dom.adopt(top, second);
    assert_eq!(owners(&dom), of_second);
    // (An inert document's own templates are of it.)
    assert_eq!(theirs(&mut dom, of_second[1]), [of_second[1]; 4]);
}
