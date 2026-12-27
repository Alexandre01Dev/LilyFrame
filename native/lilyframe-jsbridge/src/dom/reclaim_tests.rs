//! Freeing the nodes nothing reaches any more (`Dom::reclaim`): what is freed, what is kept, when an id is given again.

use super::treebuilder::parse_fragment;
use super::*;
use std::time::{Duration, Instant};

/// The main document with an html element, a body and a container in the body: (body, container).
fn page(dom: &mut Dom) -> (Id, Id) {
    let main = dom.main;
    let html = dom.create_element(main, NS_HTML, "", "html");
    dom.insert(main, html, NONE);
    let body = dom.create_element(main, NS_HTML, "", "body");
    dom.insert(html, body, NONE);
    let list = dom.create_element(main, NS_HTML, "", "ul");
    dom.insert(body, list, NONE);
    (body, list)
}

/// `list`'s children replaced by these rows, as `innerHTML =` does it (the parser's fragment put in their place).
fn rewrite(dom: &mut Dom, list: Id, round: usize) {
    let html: String = (0..5).map(|i| format!("<li class=\"row r{i}\" data-n=\"{round}\">row {round}.{i} <b>bold</b></li>")).collect();
    let fragment = parse_fragment(dom, list, dom.main, &html, false);
    while dom.node(list).first != NONE {
        let first = dom.node(list).first;
        dom.remove(first);
    }
    dom.insert(list, fragment, NONE);
}

fn ids_under(dom: &Dom, root: Id) -> Vec<Id> {
    std::iter::once(root).chain(dom.descendants(root)).collect()
}

#[test]
fn rows_written_again_and_again_are_freed_and_their_places_given_to_the_new_ones() {
    let mut dom = Dom::new();
    let (_, list) = page(&mut dom);
    let t0 = Instant::now();
    let mut sizes = Vec::new();
    for round in 0..40 {
        let old = ids_under(&dom, list)[1..].to_vec();
        rewrite(&mut dom, list, round);
        // A round each 6 s: the ids freed the round before are out of quarantine.
        let freed = dom.reclaim(t0 + Duration::from_secs(6 * round as u64), &[]);
        // The old rows freed, each once, with the parser's scratch document, its root and its emptied fragment.
        for id in &old {
            assert!(freed.contains(id), "round {round}: {id} not freed");
            assert_eq!(dom.node(*id).flags, FREE);
        }
        let mut unique = freed.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), freed.len(), "round {round}: a node freed twice");
        if round > 0 {
            assert_eq!(freed.len(), old.len() + 3, "round {round}");
        }
        sizes.push((dom.nodes.len(), dom.texts.len(), dom.attrs.len()));
        // What the page shows is the new rows.
        assert_eq!(dom.text_content(list), (0..5).map(|i| format!("row {round}.{i} bold")).collect::<String>());
    }
    // The arena stops growing once the first rounds' ids come out of quarantine.
    assert_eq!(sizes[5], sizes[39], "{sizes:?}");
    assert!(dom.live_nodes() < 40, "{} in use", dom.live_nodes());
    // Attributes of a reused element are its own, never the freed one's.
    let first = dom.node(list).first;
    assert_eq!(dom.get_attr(first, "data-n"), Some("39"));
    assert_eq!(dom.attrs(first).len(), 2);
}

#[test]
fn a_freed_id_waits_out_its_quarantine_before_it_is_given_again() {
    let mut dom = Dom::new();
    let (body, _) = page(&mut dom);
    let t0 = Instant::now();
    let gone = dom.create_element(dom.main, NS_HTML, "", "p");
    dom.insert(body, gone, NONE);
    dom.remove(gone);
    assert_eq!(dom.reclaim(t0, &[]), [gone]);
    // Within the quarantine: a new node gets a new id, the freed one stays free (a task's raw id finds it so).
    let early = dom.create_element(dom.main, NS_HTML, "", "p");
    assert_ne!(early, gone);
    assert_eq!(dom.reclaim(t0 + QUARANTINE - Duration::from_millis(1), &[]), []);
    assert_ne!(dom.create_text_like(dom.main, TEXT, "x"), gone);
    assert_eq!(dom.node(gone).flags, FREE);
    // Once it passed, the id is given again.
    assert_eq!(dom.reclaim(t0 + QUARANTINE, &[]), []);
    assert_eq!(dom.create_element(dom.main, NS_HTML, "", "div"), gone);
    assert_eq!(dom.node(gone).flags & FREE, 0);
    assert_eq!(dom.local_name(gone), "div");
}

#[test]
fn a_subtree_with_a_held_node_is_kept_whole() {
    let mut dom = Dom::new();
    let (_, list) = page(&mut dom);
    rewrite(&mut dom, list, 0);
    let row = dom.node(list).first;
    let bold = dom.descendants(row).find(|&d| dom.local_name(d) == "b").unwrap();
    // Script reached the bold text (a wrapper for it): from it, it may walk to every other node of the row.
    dom.hold(bold);
    let kept = ids_under(&dom, row);
    dom.remove(row);
    let freed = dom.reclaim(Instant::now(), &[]);
    assert!(kept.iter().all(|id| !freed.contains(id)), "{freed:?}");
    assert!(kept.iter().all(|&id| dom.node(id).flags & FREE == 0));
    assert_eq!(dom.text_content(row), "row 0.0 bold");
    // And it can be put back, whole.
    dom.insert(list, row, NONE);
    assert!(dom.text_content(list).ends_with("row 0.0 bold"));
}

#[test]
fn a_node_put_back_before_the_reclaim_is_kept_and_one_taken_out_twice_is_freed_once() {
    let mut dom = Dom::new();
    let (body, list) = page(&mut dom);
    rewrite(&mut dom, list, 0);
    let (a, b) = (dom.node(list).first, dom.node(list).last);
    dom.remove(a);
    dom.insert(body, a, NONE);
    dom.remove(b);
    dom.insert(list, b, NONE);
    dom.remove(b);
    let freed = dom.reclaim(Instant::now(), &[]);
    assert!(!freed.contains(&a) && dom.node(a).parent == body);
    assert_eq!(freed.iter().filter(|&&id| id == b).count(), 1);
}

#[test]
fn a_template_s_contents_go_with_it_and_a_shadow_host_s_subtree_stays() {
    let mut dom = Dom::new();
    let (body, _) = page(&mut dom);
    let main = dom.main;
    let fragment = parse_fragment(&mut dom, body, main, "<template><i>inside</i></template><div id=host><span>light</span></div>", false);
    dom.insert(body, fragment, NONE);
    let template = dom.node(body).first;
    let template = dom.node(template).next;
    assert!(dom.is_html(template, "template"));
    let contents = dom.templates[&template];
    let inside = ids_under(&dom, contents);
    let host = dom.node(template).next;
    let shadow = dom.create_fragment(dom.main);
    dom.shadows.insert(host, shadow);
    let light = ids_under(&dom, host);
    dom.remove(template);
    dom.remove(host);
    let freed = dom.reclaim(Instant::now(), &[]);
    assert!(freed.contains(&template) && inside.iter().all(|id| freed.contains(id)), "{freed:?}");
    assert!(!dom.templates.contains_key(&template));
    assert!(light.iter().all(|id| !freed.contains(id)));
    assert_eq!(dom.shadows.get(&host), Some(&shadow));
}

#[test]
fn a_template_s_contents_emptied_into_the_page_stay_its_contents() {
    let mut dom = Dom::new();
    let (body, _) = page(&mut dom);
    let template = dom.create_element(dom.main, NS_HTML, "", "template");
    dom.insert(body, template, NONE);
    let contents = dom.templates[&template];
    let item = dom.create_element(dom.main, NS_HTML, "", "i");
    dom.insert(contents, item, NONE);
    // `body.append(template.content)`: the fragment's children move, the fragment stays the template's.
    dom.insert(body, contents, NONE);
    assert!(dom.reclaim(Instant::now(), &[]).is_empty());
    assert_eq!(dom.templates[&template], contents);
    assert_eq!(dom.node(contents).flags & FREE, 0);
}

#[test]
fn freed_nodes_lose_their_host_ids_and_the_records_of_what_follows_stay_right() {
    let mut dom = Dom::new();
    let (body, list) = page(&mut dom);
    dom.take_records(NONE);
    rewrite(&mut dom, list, 0);
    let records = dom.take_records(NONE);
    assert!(records.contains("row 0.0"), "{records}");
    let row = dom.node(list).first;
    let h = dom.host_id_of(NONE, row).expect("a row the host was given has its host id");
    rewrite(&mut dom, list, 1);
    let removal = dom.take_records(NONE);
    assert!(removal.contains(&format!("{{\"o\":\"remove\",\"p\":{},\"i\":{h}}}", dom.host_id_of(NONE, list).unwrap())), "{removal}");
    let freed = dom.reclaim(Instant::now(), &[]);
    assert!(freed.contains(&row));
    assert_eq!(dom.node_of_host_id(NONE, h), NONE);
    assert_eq!(dom.host_id_of(NONE, row), None);
    // New nodes get host ids the host never had (the freed ones are not given again).
    let p = dom.create_element(dom.main, NS_HTML, "", "p");
    dom.insert(body, p, NONE);
    let inserted = dom.take_records(NONE);
    let new_h = dom.host_id_of(NONE, p).unwrap();
    assert!(new_h < h, "{new_h} {h}");
    assert!(inserted.contains(&format!("\"i\":{new_h}")), "{inserted}");
}

#[test]
fn the_list_of_detached_roots_stays_bounded_when_nobody_reclaims() {
    let mut dom = Dom::new();
    let (body, list) = page(&mut dom);
    // Nodes moved back and forth (each move takes them out first): none stays detached.
    let a = dom.create_element(dom.main, NS_HTML, "", "p");
    for _ in 0..100_000 {
        dom.insert(list, a, NONE);
        dom.insert(body, a, NONE);
    }
    assert!(dom.detached.len() <= DETACHED_CAP + 1, "{}", dom.detached.len());
}

#[test]
fn a_subtree_kept_for_one_pass_is_freed_by_the_next_once_nobody_keeps_it() {
    let mut dom = Dom::new();
    let (_, list) = page(&mut dom);
    rewrite(&mut dom, list, 0);
    let row = dom.node(list).first;
    let bold = dom.descendants(row).find(|&d| dom.local_name(d) == "b").unwrap();
    let nodes = ids_under(&dom, row);
    dom.remove(row);
    // A range's boundary in it, kept by raw id: the row stays, whole, this time.
    let t0 = Instant::now();
    let freed = dom.reclaim(t0, &[bold]);
    assert!(nodes.iter().all(|id| !freed.contains(id)), "{freed:?}");
    assert!(nodes.iter().all(|&id| dom.node(id).flags & FREE == 0));
    assert_eq!(dom.text_content(row), "row 0.0 bold");
    // Not held for good: the next pass, nobody keeping it, frees it.
    let freed = dom.reclaim(t0 + Duration::from_secs(1), &[]);
    assert!(nodes.iter().all(|id| freed.contains(id)), "{freed:?}");
    assert!(nodes.iter().all(|&id| dom.node(id).flags == FREE));
}

#[test]
fn a_kept_subtree_put_back_in_the_page_is_not_freed_later() {
    let mut dom = Dom::new();
    let (body, list) = page(&mut dom);
    rewrite(&mut dom, list, 0);
    let row = dom.node(list).first;
    let nodes = ids_under(&dom, row);
    dom.remove(row);
    let t0 = Instant::now();
    let freed = dom.reclaim(t0, &[row]);
    assert!(nodes.iter().all(|id| !freed.contains(id)), "{freed:?}");
    dom.insert(body, row, NONE);
    assert!(dom.reclaim(t0 + Duration::from_secs(1), &[]).is_empty());
    assert_eq!(dom.node(row).parent, body);
    assert!(dom.text_content(body).ends_with("row 0.0 bold"));
}

// ---- Wrappers held weakly (`weak_wrappers`): a subtree kept only by its held nodes is reported, made WEAK, and freed
// once the script side unholds them. ----

/// A paragraph with a bold child, out of every document, script holding the bold one: (paragraph, bold, its text).
fn held_paragraph(dom: &mut Dom) -> (Id, Id, Id) {
    let main = dom.main;
    let p = dom.create_element(main, NS_HTML, "", "p");
    let b = dom.create_element(main, NS_HTML, "", "b");
    let t = dom.create_text_like(main, TEXT, "bold");
    dom.insert(b, t, NONE);
    dom.insert(p, b, NONE);
    dom.hold(b);
    (p, b, t)
}

fn weak_dom() -> Dom {
    let mut dom = Dom::new();
    dom.weak_wrappers = true;
    dom
}

#[test]
fn a_held_subtree_out_of_every_document_is_reported_made_weak_and_freed_once_unheld() {
    let mut dom = weak_dom();
    page(&mut dom);
    let (p, b, t) = held_paragraph(&mut dom);
    let t0 = Instant::now();
    // Never put in a document: noted when held, reported by the next pass with its held node.
    assert!(dom.reclaim(t0, &[]).is_empty());
    assert_eq!(dom.held_report, [p, HOLD_WEAKLY, 1, b]);
    assert!([p, b, t].iter().all(|&id| dom.node(id).flags & WEAK != 0));
    // A wrapper made for another of its nodes now: held weakly with the others (the subtree's root given).
    assert_eq!(dom.hold(t), p);
    // Nothing changed and nothing unheld: not looked at again.
    assert!(dom.reclaim(t0, &[]).is_empty());
    assert!(dom.held_report.is_empty());
    // One wrapper collected: the subtree reported again, with the node still held.
    dom.unhold(b);
    assert!(dom.reclaim(t0, &[]).is_empty());
    assert_eq!(dom.held_report, [p, HOLD_WEAKLY, 1, t]);
    // The last collected: the subtree freed whole.
    dom.unhold(t);
    let mut freed = dom.reclaim(t0, &[]);
    freed.sort_unstable();
    assert_eq!(freed, [p, b, t]);
    assert!(dom.held_report.is_empty());
    assert!([p, b, t].iter().all(|&id| dom.node(id).flags == FREE));
}

#[test]
fn without_weak_wrappers_a_held_subtree_is_kept_and_never_reported() {
    let mut dom = Dom::new();
    let (body, _) = page(&mut dom);
    let (p, b, _) = held_paragraph(&mut dom);
    dom.insert(body, p, NONE);
    dom.remove(p);
    assert!(dom.reclaim(Instant::now(), &[]).is_empty());
    assert!(dom.held_report.is_empty());
    assert_eq!(dom.node(b).flags & WEAK, 0);
}

#[test]
fn a_change_to_a_weak_subtree_makes_it_strong_and_names_its_root_until_the_next_pass() {
    let mut dom = weak_dom();
    page(&mut dom);
    let (p, b, t) = held_paragraph(&mut dom);
    let t0 = Instant::now();
    dom.reclaim(t0, &[]);
    assert!(dom.take_promoted().is_empty());
    // An insertion into it: strong again, its root for the script side to hold its wrappers strongly.
    let i = dom.create_element(dom.main, NS_HTML, "", "i");
    dom.insert(b, i, NONE);
    assert_eq!(dom.take_promoted(), [p]);
    assert!(dom.take_promoted().is_empty());
    assert!([p, b, t, i].iter().all(|&id| dom.node(id).flags & WEAK == 0));
    // Still out of every document: the next pass weakens it again, the new node with it.
    dom.reclaim(t0, &[]);
    assert_eq!(dom.held_report, [p, HOLD_WEAKLY, 1, b]);
    assert!([p, b, t, i].iter().all(|&id| dom.node(id).flags & WEAK != 0));
    // A removal from it: strong again, and the two subtrees looked at apart (the bold one keeps its held node).
    dom.remove(b);
    assert_eq!(dom.take_promoted(), [p]);
    let mut freed = dom.reclaim(t0, &[]);
    freed.sort_unstable();
    assert_eq!(freed, [p]);
    assert_eq!(dom.held_report, [b, HOLD_WEAKLY, 1, b]);
    // `promote` (what the script side asks before it keeps a raw id, a range's boundary): the same.
    assert_eq!(dom.promote(i), b);
    assert_eq!(dom.promote(i), NONE);
    assert_eq!(dom.take_promoted(), [b]);
}

#[test]
fn a_weak_subtree_put_in_the_page_is_strong_and_never_reported() {
    let mut dom = weak_dom();
    let (body, _) = page(&mut dom);
    let (p, b, _) = held_paragraph(&mut dom);
    let t0 = Instant::now();
    dom.reclaim(t0, &[]);
    dom.insert(body, p, NONE);
    assert_eq!(dom.take_promoted(), [p]);
    assert!(dom.reclaim(t0, &[]).is_empty());
    assert!(dom.held_report.is_empty());
    assert_eq!(dom.node(b).flags & WEAK, 0);
    // Taken out again: weak again.
    dom.remove(p);
    dom.reclaim(t0, &[]);
    assert_eq!(dom.held_report, [p, HOLD_WEAKLY, 1, b]);
}

#[test]
fn a_weak_subtree_kept_by_raw_id_is_strong_while_kept_and_weak_once_not() {
    let mut dom = weak_dom();
    page(&mut dom);
    let (p, b, t) = held_paragraph(&mut dom);
    let t0 = Instant::now();
    dom.reclaim(t0, &[]);
    assert_eq!(dom.hold(t), p);
    // One wrapper collected, and the subtree kept by raw id this pass (the hovered element in it): its wrappers strong
    // again, the subtree looked at by the next pass.
    dom.unhold(b);
    assert!(dom.reclaim(t0, &[t]).is_empty());
    assert_eq!(dom.held_report, [p, HOLD_STRONGLY, 0]);
    assert!([p, b, t].iter().all(|&id| dom.node(id).flags & WEAK == 0));
    assert!(dom.reclaim(t0, &[t]).is_empty());
    assert!(dom.held_report.is_empty(), "already strong: {:?}", dom.held_report);
    // Nobody keeps it any more: weak again, kept by its held node.
    assert!(dom.reclaim(t0, &[]).is_empty());
    assert_eq!(dom.held_report, [p, HOLD_WEAKLY, 1, t]);
}

#[test]
fn a_template_s_contents_and_a_shadow_tree_are_in_their_element_s_subtree() {
    let mut dom = weak_dom();
    let (body, _) = page(&mut dom);
    let main = dom.main;
    let div = dom.create_element(main, NS_HTML, "", "div");
    let template = dom.create_element(main, NS_HTML, "", "template");
    dom.insert(div, template, NONE);
    let inside = dom.create_element(main, NS_HTML, "", "i");
    let contents = dom.templates[&template];
    dom.insert(contents, inside, NONE);
    assert_eq!(dom.outer_root(inside), div);
    // Script holds a node in the contents only: the div's whole subtree is reported, the contents with it.
    dom.hold(inside);
    let t0 = Instant::now();
    assert!(dom.reclaim(t0, &[]).is_empty());
    assert_eq!(dom.held_report, [div, HOLD_WEAKLY, 1, inside]);
    assert!([div, template, contents, inside].iter().all(|&id| dom.node(id).flags & WEAK != 0));
    // A change in the contents makes the whole subtree strong.
    let more = dom.create_element(main, NS_HTML, "", "u");
    dom.insert(contents, more, NONE);
    assert_eq!(dom.take_promoted(), [div]);
    assert_eq!(dom.node(template).flags & WEAK, 0);
    dom.unhold(inside);
    let freed = dom.reclaim(t0, &[]);
    assert!([div, template, contents, inside, more].iter().all(|id| freed.contains(id)), "{freed:?}");
    // A shadow host's subtree: its shadow tree is in it, and it is never freed (nor made weak).
    let host = dom.create_element(main, NS_HTML, "", "div");
    dom.insert(body, host, NONE);
    let root = dom.create_fragment(main);
    dom.attach_shadow(host, root);
    let deep = dom.create_element(main, NS_HTML, "", "span");
    dom.insert(root, deep, NONE);
    assert_eq!(dom.outer_root(deep), main);
    dom.remove(host);
    assert_eq!(dom.outer_root(deep), host);
    dom.hold(deep);
    assert!(dom.reclaim(t0, &[]).is_empty());
    assert!(dom.held_report.is_empty(), "{:?}", dom.held_report);
    assert_eq!(dom.node(deep).flags & WEAK, 0);
}

#[test]
fn the_script_side_is_told_to_collect_once_enough_nodes_wait_for_it() {
    let mut dom = weak_dom();
    page(&mut dom);
    let main = dom.main;
    let t0 = Instant::now();
    assert!(!dom.take_collect_advice());
    // Subtrees of 100 nodes, each held by its root, made weak pass after pass: one collection asked for once 2048 of
    // them wait (the 21st subtree), and the count starts again.
    let mut advised = Vec::new();
    for round in 1..=30 {
        let root = dom.create_element(main, NS_HTML, "", "div");
        for _ in 0..99 {
            let child = dom.create_element(main, NS_HTML, "", "span");
            dom.insert(root, child, NONE);
        }
        dom.hold(root);
        dom.reclaim(t0, &[]);
        assert_eq!(dom.held_report[..3], [root, HOLD_WEAKLY, 1]);
        if dom.take_collect_advice() {
            advised.push(round);
        }
    }
    assert_eq!(advised, [21]);
    // Without weak wrappers, nothing is made weak: never asked.
    let mut strong = Dom::new();
    page(&mut strong);
    let root = strong.create_element(strong.main, NS_HTML, "", "div");
    strong.hold(root);
    strong.reclaim(t0, &[]);
    assert!(!strong.take_collect_advice());
}
