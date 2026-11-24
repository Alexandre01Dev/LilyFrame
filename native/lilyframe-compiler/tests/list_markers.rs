//! List markers (CSS Lists 3, as Chromium lays out ::marker): a disc, a circle or a square drawn as a shape, a number in
//! its counter style; outside, of no advance before the item's first line. The C# host's ListMarkerTests (cb1285f7),
//! their compiled boxes (Times New Roman 16px: ascent 14, the disc 5 by 5 at 16 px before the content edge).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::{UiEdges, UiLength};
use std::rc::Rc;

fn page(body: &str) -> CompiledPage {
    compile(
        &format!("<!doctype html><html><head></head><body style=\"margin: 0\">{body}</body></html>"),
        CompileOptions {
            viewport_width: 800.0,
            viewport_height: 600.0,
            font_ascent: Some(Rc::new(|_: &str, size: f64| Some((size * 0.89).round()))),
            text_width: Some(Rc::new(|_: &str, _: f64, text: &str| Some(text.encode_utf16().count() as f64 * 8.0))),
            ..CompileOptions::default()
        },
    )
}

fn node(page: &CompiledPage, id: &str) -> NodeId {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn markers(page: &CompiledPage, item: NodeId) -> Vec<NodeId> {
    page.tree.descendants_and_self(item).into_iter().filter(|&n| page.tree[n].name.as_deref() == Some("::marker")).collect()
}

fn marker_text(page: &CompiledPage, id: &str) -> String {
    let marker = markers(page, node(page, id))[0];
    let children = &page.tree[marker].children;
    assert_eq!(children.len(), 1);
    page.tree[children[0]].text.clone().unwrap()
}

fn not_drawn_markers(page: &CompiledPage, item: NodeId) -> bool {
    page.elements.iter().any(|e| e.node == item && e.not_drawn.iter().any(|r| r.starts_with("list-item markers")))
}

#[test]
fn a_disc_is_a_shape_of_no_advance_before_the_first_line() {
    let p = page(r#"<ul><li id="a">Disc</li><li id="b">  Spaced</li></ul>"#);
    let a = node(&p, "a");
    let found = markers(&p, a);
    assert_eq!(found.len(), 1);
    let marker = found[0];
    assert_eq!(p.tree[marker].parent, Some(a));
    assert_eq!(p.tree[a].children[0], marker);
    assert!(!p.tree[marker].selectable);
    // Ascent 14: two thirds 9, the disc (9 + 1) / 2 = 5 wide, round, 16 px before the content edge.
    let s = &p.tree[marker].style;
    assert_eq!(s.width, UiLength::Points(5.0));
    assert_eq!(s.radii.top_left, 2.5);
    assert_eq!(s.margin.left, UiLength::Points(-16.0));
    // The spaces after it are left out of the text.
    let b = node(&p, "b");
    let spaced: Vec<String> = p.tree[b].children.iter().filter_map(|&n| p.tree[n].text.clone()).collect();
    assert_eq!(spaced, ["Spaced"]);
}

#[test]
fn numbers_count_the_items_of_each_list_from_its_start() {
    let p = page(
        r#"<ol start="4"><li id="a">Four</li><li id="b">Five</li><li id="c" value="9">Nine</li><li id="d">Ten</li></ol>
        <ol reversed><li id="e">Two</li><li id="f">One</li></ol>
        <ol type="a"><li id="g">a</li></ol>
        <ul><li id="h">x<ul><li id="i">circle</li></ul></li></ul>
        <ol><li id="j">one<ol><li id="k">nested one</li></ol></li><li id="l">two</li></ol>"#,
    );
    let texts = |ids: &[&str]| ids.iter().map(|id| marker_text(&p, id)).collect::<Vec<_>>();
    assert_eq!(texts(&["a", "b", "c", "d"]), ["4. ", "5. ", "9. ", "10. "]);
    assert_eq!(texts(&["e", "f"]), ["2. ", "1. "]);
    assert_eq!(texts(&["g"]), ["a. "]);
    assert_eq!(texts(&["j", "k", "l"]), ["1. ", "1. ", "2. "]);
    // A nested ul's items: circles (a ring of 1 px).
    let circle = markers(&p, node(&p, "i"))[0];
    assert_eq!(p.tree[circle].style.border, UiEdges::new(1.0, 1.0, 1.0, 1.0));
    // A number outside ends at the content edge: as wide as its text, that much before it.
    let four = markers(&p, node(&p, "a"))[0];
    assert_eq!(p.tree[four].style.width, UiLength::Points(24.0));
    assert_eq!(p.tree[four].style.margin.left, UiLength::Points(-24.0));
}

#[test]
fn the_marker_goes_in_the_first_line_even_in_a_block_and_not_over_a_flex_box() {
    let p = page(
        r#"<ul><li id="p"><p id="para">In a paragraph</p></li><li id="e"></li>
        <li id="f"><div style="display: flex">flex</div></li>
        <li id="n" style="list-style: none">none</li><li id="in" style="list-style-position: inside">inside</li></ul>"#,
    );
    let in_paragraph = markers(&p, node(&p, "p"));
    assert_eq!(in_paragraph.len(), 1);
    assert_eq!(p.tree[in_paragraph[0]].parent, Some(node(&p, "para")));
    // An empty item: its marker alone, which makes its line.
    assert_eq!(markers(&p, node(&p, "e")).len(), 1);
    let f = node(&p, "f");
    assert!(markers(&p, f).is_empty());
    assert!(not_drawn_markers(&p, f));
    assert!(markers(&p, node(&p, "n")).is_empty());
    // Inside: the first box of the line, taking two thirds of the ascent and 13 px.
    let inside = markers(&p, node(&p, "in"));
    assert_eq!(inside.len(), 1);
    assert_eq!(p.tree[inside[0]].style.margin.left, UiLength::Points(0.0));
    assert_eq!(p.tree[inside[0]].style.margin.right, UiLength::Points((9 + 13 - 5) as f64));
    assert!(!p.elements.iter().any(|e| e.node != f && e.not_drawn.iter().any(|r| r.starts_with("list-item markers"))));
}

#[test]
fn a_marker_takes_its_items_colour_or_its_marker_rule() {
    let p = page(
        r#"<style>.red::marker { color: red; } .tick::marker { content: "✓ "; }</style>
        <ul style="color: #123456"><li id="a">a</li><li id="b" class="red">b</li><li id="c" class="tick">c</li></ul>"#,
    );
    assert_eq!(p.tree[markers(&p, node(&p, "a"))[0]].style.rgba, 0x123456FF);
    assert_eq!(p.tree[markers(&p, node(&p, "b"))[0]].style.rgba, 0xFF0000FF);
    assert_eq!(marker_text(&p, "c"), "✓ ");
}
