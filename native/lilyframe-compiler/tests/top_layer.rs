//! Modal dialogs and popovers: Chromium's own styles of them, their `::backdrop`, `:modal`, and the top layer
//! (`Tree::placed`): their boxes last under the page's top, in the order they were opened, whatever holds them.

use lilyframe_compiler::compiler::{compile_dom, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiDisplay, UiEdgeLengths, UiLength, UiOverflow, UiPosition};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options};

/// The page of `body`, each element of `open` opened in turn: `d` a modal dialog, `p` a popover (its id's first letter).
fn page(body: &str, open: &[&str]) -> CompiledPage {
    let mut dom = html::parse_with(&format!("<!doctype html><html><head></head><body>{body}</body></html>"), false, true);
    for (i, name) in open.iter().enumerate() {
        set_open(&mut dom, name, i as u32 + 1);
    }
    compile_dom(dom, options())
}

fn set_open(dom: &mut Dom, name: &str, order: u32) {
    let e = id(dom, name);
    if name.starts_with('d') {
        dom[e].modal = order != 0;
        if order != 0 {
            dom[e].set_attr("open", String::new());
        } else {
            dom[e].remove_attr("open");
        }
    } else {
        dom[e].popover_open = order != 0;
    }
    dom[e].top_layer = order;
}

fn node<'a>(p: &'a CompiledPage, name: &str) -> &'a Node {
    let nodes = p.tree.placed(p.root.unwrap());
    &p.tree[*nodes.iter().find(|&&n| p.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))]
}

/// The names of the boxes put last under the page's top.
fn layers(p: &CompiledPage) -> Vec<String> {
    let root = p.root.unwrap();
    let nodes = p.tree.placed(root);
    assert_eq!(nodes.len(), p.tree.descendants_and_self(root).len(), "each node once");
    nodes.iter().filter(|&&n| p.tree.in_top_layer(n)).map(|&n| p.tree[n].name.as_deref().unwrap_or("").to_string()).collect()
}

const HELD: &str = "<div style='overflow:hidden; transform:translateX(9px); opacity:.5; width:10px'><dialog id=d1>one</dialog></div>";

#[test]
fn a_modal_dialog_and_its_backdrop_have_chromiums_styles() {
    let p = page(HELD, &["d1"]);
    let d = node(&p, "d1");
    assert_eq!((d.style.position, d.style.inset), (UiPosition::Fixed, UiEdgeLengths::Zero));
    assert_eq!((d.style.width, d.style.height), (UiLength::FitContent, UiLength::FitContent));
    assert_eq!(d.style.margin, UiEdgeLengths::Auto);
    assert_eq!((d.style.border.left, d.style.padding.left), (3.0, UiLength::Points(16.0)));
    assert_eq!((d.style.rgba, d.style.overflow), (0xFFFF_FFFF, UiOverflow::Auto));
    assert!(d.fixed && d.group_opacity.is_none());
    let b = node(&p, "::backdrop");
    assert_eq!((b.style.position, b.style.inset, b.style.display), (UiPosition::Fixed, UiEdgeLengths::Zero, UiDisplay::Block));
    assert_eq!(b.style.rgba, 0x0000_001A);
    assert!(!b.no_pointer);
}

#[test]
fn an_open_dialog_that_is_not_modal_stays_where_it_is() {
    let p = page("<div><dialog id=d1 open>one</dialog></div>", &[]);
    let d = node(&p, "d1");
    assert_eq!((d.style.position, d.style.inset.top, d.style.inset.left), (UiPosition::Absolute, UiLength::Auto, UiLength::Zero));
    assert_eq!((d.style.border.left, d.style.overflow), (3.0, UiOverflow::Visible));
    assert!(layers(&p).is_empty());
}

#[test]
fn a_popover_has_chromiums_styles_and_a_clear_backdrop_the_pointer_goes_through() {
    let p = page("<div popover id=p1>one</div>", &["p1"]);
    let o = node(&p, "p1");
    assert_eq!((o.style.position, o.style.border.left, o.style.padding.top), (UiPosition::Fixed, 3.0, UiLength::Points(4.0)));
    let b = node(&p, "::backdrop");
    assert_eq!((b.style.rgba & 0xFF, b.no_pointer), (0, true));
    // Closed, it has no box.
    assert_eq!(node(&page("<div popover id=p1>one</div>", &[]), "p1").style.display, UiDisplay::None);
}

#[test]
fn the_page_styles_the_backdrop() {
    let p = page(
        "<style>::backdrop { background: rgb(1 2 3 / 50%); backdrop-filter: blur(4px) } #d2::backdrop { display: none }</style>
         <dialog id=d1>one</dialog><dialog id=d2>two</dialog>",
        &["d1"],
    );
    let b = node(&p, "::backdrop");
    assert_eq!(b.style.rgba, 0x0102_0380);
    assert!(b.backdrop.is_some());
    let p = page("<style>#d2::backdrop { display: none }</style><dialog id=d1>one</dialog><dialog id=d2>two</dialog>", &["d2"]);
    assert_eq!(layers(&p), ["d2"]);
}

#[test]
fn boxes_of_the_top_layer_are_last_under_the_page_in_the_order_they_were_opened() {
    let body = format!("{HELD}<div style='z-index:2147483647; position:fixed'>over</div><dialog id=d2>two<div popover id=p1>in two</div></dialog>");
    let p = page(&body, &["d2", "p1", "d1"]);
    assert_eq!(layers(&p), ["::backdrop", "d2", "::backdrop", "p1", "::backdrop", "d1"]);
    let root = p.root.unwrap();
    let nodes = p.tree.placed(root);
    let own = nodes.iter().position(|&n| p.tree.in_top_layer(n)).unwrap();
    assert!(nodes[own..].iter().all(|&n| p.tree.in_top_layer(n) || p.tree[n].text.is_some()), "nothing of the page after them");
    assert!(nodes.iter().filter(|&&n| p.tree.in_top_layer(n)).all(|&n| p.tree.placed_parent(n) == Some(root)));
    let of = |i: usize| p.tree[nodes[i]].z_index;
    assert!((own..nodes.len()).filter(|&i| p.tree.in_top_layer(nodes[i])).all(|i| of(i) == Some(i32::MAX)));
}

#[test]
fn what_a_display_none_holds_is_in_no_layer() {
    let p = page("<div style='display:none'><dialog id=d1>one</dialog></div>", &["d1"]);
    assert!(layers(&p).is_empty());
}

#[test]
fn a_static_or_relative_box_of_the_top_layer_is_absolute_at_the_pages_start() {
    let p = page("<style>dialog { position: static; inset: auto; margin: 0 }</style><p>before</p><dialog id=d1>one</dialog>", &["d1"]);
    let s = &node(&p, "d1").style;
    assert_eq!((s.position, s.inset.left, s.inset.top, s.inset.right), (UiPosition::Absolute, UiLength::Zero, UiLength::Zero, UiLength::Auto));
    let p = page("<style>dialog:modal { position: relative; top: 7px }</style><dialog id=d1>one</dialog>", &["d1"]);
    let s = &node(&p, "d1").style;
    assert_eq!((s.position, s.inset.top), (UiPosition::Absolute, UiLength::Points(7.0)));
}

#[test]
fn modal_and_open_select_a_dialog_by_how_it_is_open() {
    let style = "<style>p { width: 1px } dialog:modal + p { width: 2px } dialog:open:not(:modal) + p { width: 3px } body:has(:modal) p { height: 9px }</style>";
    let body = format!("{style}<dialog id=d1>x</dialog><p id=a></p><dialog id=d2 open>x</dialog><p id=b></p><dialog id=d3>x</dialog><p id=c></p>");
    let p = page(&body, &["d1"]);
    let of = |name| (node(&p, name).style.width, node(&p, name).style.height);
    let px = UiLength::Points;
    assert_eq!([of("a"), of("b"), of("c")], [(px(2.0), px(9.0)), (px(3.0), px(9.0)), (px(1.0), px(9.0))]);
    let p = page(&body, &[]);
    assert_eq!(node(&p, "a").style.height, UiLength::Auto);
}

/// `change` made to the page's DOM and compiled in place, against the same DOM compiled again.
fn same(page: &mut CompiledPage, change: impl FnOnce(&mut Dom) -> DomChanges) {
    let changes = change(&mut page.dom);
    page.restructure(&changes).unwrap_or_else(|why| panic!("not compiled in place: {why}"));
    let fresh = compile_dom(page.dom.clone(), options());
    let section = |p: &CompiledPage| lilyframe_compiler::record::node_section(&p.tree, p.root.unwrap());
    let (a, b) = (section(page), section(&fresh));
    let differ = lilyframe_compiler::record::describe_differences(&a, &b, 12);
    assert!(a == b, "differs once compiled in place: {differ:#?}");
    assert_eq!(layers(page), layers(&fresh));
}

/// What the host notes of a dialog or a popover its script opens or closes (`LiveSite::apply`).
fn opened(dom: &mut Dom, name: &str, order: u32) -> DomChanges {
    let e = id(dom, name);
    let mut changes = DomChanges::default();
    changes.attributes.insert(e);
    changes.note_previous(e, "\0prop", None);
    changes.note_previous(e, "open", dom[e].attr("open").map(str::to_string).as_deref());
    set_open(dom, name, order);
    changes
}

fn class(dom: &mut Dom, name: &str, value: &str) -> DomChanges {
    let e = id(dom, name);
    let mut changes = DomChanges::default();
    changes.attributes.insert(e);
    changes.note_previous(e, "class", dom[e].attr("class").map(str::to_string).as_deref());
    dom[e].set_attr("class", value.to_string());
    changes
}

#[test]
fn opening_and_closing_in_place_give_the_page_compiled_again() {
    let body = format!(
        "<style>p:hover {{ color: red }} .hide {{ display: none }} .tint::backdrop {{ background: red }} body:has(:modal) #after {{ color: green }}</style>
         <div id=around>{HELD}<p id=after>after</p></div><dialog id=d2>two <b>bold</b><div popover id=p1>in <i>two</i></div></dialog><div popover=manual id=p2>pop</div>"
    );
    let mut p = page(&body, &[]);
    assert!(p.has_states());
    let steps: [(&str, u32); 8] = [("d1", 1), ("p2", 2), ("d2", 3), ("p1", 4), ("d1", 0), ("d1", 5), ("d2", 0), ("p2", 0)];
    for (name, order) in steps {
        same(&mut p, |dom| opened(dom, name, order));
    }
    assert_eq!(layers(&p), ["::backdrop", "d1"]);
    // Its backdrop restyled, what holds it hidden, then shown.
    same(&mut p, |dom| class(dom, "d1", "tint"));
    same(&mut p, |dom| class(dom, "around", "hide"));
    assert!(layers(&p).is_empty());
    same(&mut p, |dom| class(dom, "around", ""));
    assert_eq!(layers(&p), ["::backdrop", "d1"]);
    // Opened again over another at once.
    same(&mut p, |dom| opened(dom, "p2", 6));
    let again = |dom: &mut Dom| opened(dom, "d1", 7);
    let changes = again(&mut p.dom);
    // (What it holds is as it was: compiled again whole is as good.)
    if p.restructure(&changes).is_ok() {
        assert_eq!(layers(&p), ["::backdrop", "p2", "::backdrop", "d1"]);
    }
}

#[test]
fn what_an_inert_element_holds_is_out_of_the_pointers_reach_but_a_modal_dialog() {
    let body = "<div inert id=a><p style='pointer-events:auto; user-select:text' id=b tabindex=0>x</p><dialog id=d1><p id=c>y</p></dialog></div>";
    let p = page(body, &["d1"]);
    let of = |name| (node(&p, name).no_pointer, node(&p, name).tab_index.is_some());
    assert_eq!([of("a"), of("b"), of("d1"), of("c")], [(true, false), (true, false), (false, false), (false, false)]);
    let mut p = page(&format!("<style>p:hover {{ color: red }}</style>{body}"), &[]);
    same(&mut p, |dom| {
        let e = id(dom, "a");
        let mut changes = DomChanges::default();
        changes.attributes.insert(e);
        changes.note_previous(e, "inert", Some(""));
        dom[e].remove_attr("inert");
        changes
    });
    assert!(!node(&p, "b").no_pointer);
}
