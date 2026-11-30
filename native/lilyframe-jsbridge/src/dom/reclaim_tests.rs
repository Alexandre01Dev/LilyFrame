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
    dom.take_records();
    rewrite(&mut dom, list, 0);
    let records = dom.take_records();
    assert!(records.contains("row 0.0"), "{records}");
    let row = dom.node(list).first;
    let h = dom.host_id_of(row).expect("a row the host was given has its host id");
    rewrite(&mut dom, list, 1);
    let removal = dom.take_records();
    assert!(removal.contains(&format!("{{\"o\":\"remove\",\"p\":{},\"i\":{h}}}", dom.host_id_of(list).unwrap())), "{removal}");
    let freed = dom.reclaim(Instant::now(), &[]);
    assert!(freed.contains(&row));
    assert_eq!(dom.node_of_host_id(h), NONE);
    assert_eq!(dom.host_id_of(row), None);
    // New nodes get host ids the host never had (the freed ones are not given again).
    let p = dom.create_element(dom.main, NS_HTML, "", "p");
    dom.insert(body, p, NONE);
    let inserted = dom.take_records();
    let new_h = dom.host_id_of(p).unwrap();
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
