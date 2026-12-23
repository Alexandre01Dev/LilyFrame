//! The boxes CSS makes around a scroll container (CSS Overflow 5 §2 and §3): `::scroll-button()`,
//! `::scroll-marker-group` and the `::scroll-marker`s in it, beside its own in its parent's box.
use lilyframe_compiler::compiler::{CompiledPage, DomChanges, compile_dom};
use lilyframe_compiler::html;
use lilyframe_compiler::node::NodeId;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{element, id, options, records};

fn page(css: &str, body: &str) -> CompiledPage {
    let source = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
    compile_dom(html::parse_with(&source, false, true), options())
}

fn node(page: &CompiledPage, name: &str) -> NodeId {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

/// The names of the boxes in the one named `of`.
fn boxes(page: &CompiledPage, of: &str) -> Vec<String> {
    page.tree[node(page, of)].children.iter().map(|&n| page.tree[n].name.as_deref().unwrap_or("").to_string()).collect()
}

/// The text of each marker of the page's group.
fn markers(page: &CompiledPage) -> Vec<String> {
    let text = |n: NodeId| page.tree.descendants_and_self(n).iter().filter_map(|&n| page.tree[n].text.clone()).collect();
    page.tree[node(page, "::scroll-marker-group")].children.iter().map(|&n| text(n)).collect()
}

const SCROLLER: &str = "#s { overflow: auto; scroll-marker-group: after } p::scroll-marker { content: attr(id) }";

#[test]
fn a_group_is_beside_its_scroller_with_the_markers_of_what_it_holds() {
    let body = "<div id=\"o\"><div id=\"s\"><p id=\"a\"></p><div><p id=\"b\"></p></div></div></div><p id=\"c\"></p>";
    let p = page(SCROLLER, body);
    assert_eq!(boxes(&p, "o"), ["s", "::scroll-marker-group"]);
    assert_eq!(markers(&p), ["a", "b"]);
    let p = page(&format!("{SCROLLER} #s {{ scroll-marker-group: before links }}"), body);
    assert_eq!(boxes(&p, "o"), ["::scroll-marker-group", "s"]);
    // Neither a group that is none, nor one of a box that does not scroll.
    for css in ["#s { scroll-marker-group: none }", "#s { overflow: visible }", "#s::scroll-marker-group { display: none }"] {
        assert_eq!(boxes(&page(&format!("{SCROLLER} {css}"), body), "o"), ["s"], "{css}");
    }
}

#[test]
fn a_marker_is_in_the_group_of_what_scrolls_its_element() {
    // An absolute box is not scrolled by a box that does not contain it.
    let body = "<div id=\"o\"><div id=\"s\"><p id=\"a\" style=\"position: absolute\"></p><p id=\"b\"></p></div></div>";
    assert_eq!(markers(&page(SCROLLER, body)), ["b"]);
    assert_eq!(markers(&page(&format!("{SCROLLER} #s {{ position: relative }}"), body)), ["a", "b"]);
}

#[test]
fn the_first_marker_is_the_current_one() {
    let css = format!("{SCROLLER} p::scroll-marker {{ width: 10px; display: block }} p::scroll-marker:target-current {{ width: 30px }}");
    let p = page(&css, "<div id=\"s\"><p id=\"a\"></p><p id=\"b\"></p></div>");
    let widths: Vec<_> = p.tree[node(&p, "::scroll-marker-group")].children.iter().map(|&n| p.tree[n].style.width).collect();
    assert_eq!(widths, [30.0, 10.0].map(lilyframe_compiler::ui::UiLength::Points));
}

#[test]
fn buttons_follow_their_element_in_the_order_of_their_sides() {
    let css = "#s { overflow: auto } #s::scroll-button(*) { content: 'x'; width: 10px } #s::scroll-button(up) { width: 20px } \
        #s::scroll-button(inline-end):enabled { width: 30px } #s::scroll-button(down):disabled { width: 40px }";
    let p = page(css, "<div id=\"o\"><div id=\"s\"></div></div>");
    let widths: Vec<_> = p.tree[node(&p, "o")].children[1..].iter().map(|&n| p.tree[n].style.width).collect();
    assert_eq!(widths, [20.0, 10.0, 30.0, 10.0].map(lilyframe_compiler::ui::UiLength::Points));
    // Without a content there is none, and a way that is none makes the rule invalid.
    for css in ["#s::scroll-button(*) { width: 10px }", "#s::scroll-button(*) { content: none }", "#s::scroll-button(top) { content: 'x' }", "#s::scroll-button { content: 'x' }"] {
        assert_eq!(boxes(&page(css, "<div id=\"o\"><div id=\"s\"></div></div>"), "o"), ["s"], "{css}");
    }
}

#[test]
fn a_change_makes_the_boxes_beside_an_element_again() {
    let css = format!("{SCROLLER} #s::scroll-button(down) {{ content: 'v' }} .none {{ scroll-marker-group: none !important }} .in {{ display: none }}");
    let mut page = page(&css, "<div id=\"o\"><div id=\"s\"><p id=\"a\"></p><p id=\"b\"></p></div><i id=\"i\"></i></div>");
    let changed = |page: &mut CompiledPage, change: DomChanges| {
        if page.restructure(&change).is_err() {
            *page = compile_dom(page.dom.clone(), options());
        }
        assert_eq!(records(page), records(&compile_dom(page.dom.clone(), options())));
    };
    let (s, a) = (id(&page.dom, "s"), id(&page.dom, "a"));
    let set = |page: &mut CompiledPage, e, class: &str| {
        page.dom[e].set_attr("class", class.into());
        changed(page, DomChanges { attributes: [e].into_iter().collect(), ..Default::default() });
    };
    set(&mut page, a, "in");
    assert_eq!(markers(&page), ["b"]);
    set(&mut page, a, "");
    assert_eq!(markers(&page), ["a", "b"]);
    set(&mut page, s, "none");
    assert_eq!(boxes(&page, "o"), ["s", "::scroll-button", "i"]);
    set(&mut page, s, "");
    assert_eq!(boxes(&page, "o"), ["s", "::scroll-button", "::scroll-marker-group", "i"]);
    let c = element(&mut page.dom, "p", &[("id", "c")], Some("c"));
    page.dom.add(s, c);
    changed(&mut page, DomChanges { parents: [s].into_iter().collect(), ..Default::default() });
    assert_eq!(markers(&page), ["a", "b", "c"]);
}

/// The root element's group and the body's (Chromium 152, probed, the markers' places read from its pixels): the root
/// always has one, the body when its own overflow scrolls; the markers are in the root's when the viewport takes the
/// body's overflow, in the body's otherwise.
#[test]
fn a_body_whose_overflow_the_viewport_takes_keeps_its_group_without_markers() {
    let markers_in = |css: &str| {
        let css = format!("html, body {{ scroll-marker-group: before }} p::scroll-marker {{ content: attr(id) }} {css}");
        let p = page(&css, "<p id=\"a\"></p>");
        let root = p.tree.nodes.iter().position(|n| n.parent.is_none()).unwrap();
        let groups = p.tree.descendants_and_self(root).into_iter().filter(|&n| p.tree[n].name.as_deref() == Some("::scroll-marker-group"));
        groups.map(|n| p.tree[n].children.len()).collect::<Vec<_>>()
    };
    assert_eq!(markers_in("body { overflow: hidden }"), [1, 0]);
    assert_eq!(markers_in("body { overflow: hidden; contain: paint }"), [0, 1]);
    for root in ["overflow: hidden", "overflow: clip", "contain: paint"] {
        assert_eq!(markers_in(&format!("html {{ {root} }} body {{ overflow: hidden }}")), [0, 1], "{root}");
        assert_eq!(markers_in(&format!("html {{ {root} }}")), [1], "{root}");
    }
}
