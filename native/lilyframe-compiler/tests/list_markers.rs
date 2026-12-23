//! List markers (CSS Lists 3, as Chromium lays out ::marker): a disc, a circle or a square drawn as a shape, a number in
//! its counter style; outside, of no advance before the item's first line. The C# host's ListMarkerTests (cb1285f7),
//! their compiled boxes (Times New Roman 16px: ascent 14, the disc 5 by 5 at 16 px before the content edge).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::{UiContain, UiDisplay, UiEdges, UiLength, UiPosition, UiTextFlags, UiWhiteSpace};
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
        <ol><li id="j">one<ol><li id="k">nested one</li></ol></li><li id="l">two</li></ol>
        <ol><li id="m" value="9" style="counter-set: list-item 7">set</li><li id="n">next</li></ol>
        <ol reversed><li>a</li><li id="o" style="counter-set: list-item 9">set</li><li id="q">next</li></ol>"#,
    );
    let texts = |ids: &[&str]| ids.iter().map(|id| marker_text(&p, id)).collect::<Vec<_>>();
    assert_eq!(texts(&["a", "b", "c", "d"]), ["4. ", "5. ", "9. ", "10. "]);
    assert_eq!(texts(&["e", "f"]), ["2. ", "1. "]);
    assert_eq!(texts(&["g"]), ["a. "]);
    assert_eq!(texts(&["j", "k", "l"]), ["1. ", "1. ", "2. "]);
    // A counter-set comes after the item's step, and over its value attribute (Chromium 152).
    assert_eq!(texts(&["m", "n", "o", "q"]), ["7. ", "8. ", "9. ", "8. "]);
    // A nested ul's items: circles (a ring of 1 px).
    let circle = markers(&p, node(&p, "i"))[0];
    assert_eq!(p.tree[circle].style.border, UiEdges::new(1.0, 1.0, 1.0, 1.0));
    // A number outside ends at the content edge: as wide as its text, that much before it.
    let four = markers(&p, node(&p, "a"))[0];
    assert_eq!(p.tree[four].style.width, UiLength::Points(24.0));
    assert_eq!(p.tree[four].style.margin.left, UiLength::Points(-24.0));
}

#[test]
fn the_marker_goes_in_the_first_line_even_in_a_block_and_at_the_top_over_a_flex_box() {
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
    // A flex box first: the marker at the item's top, out of the flow.
    let f = markers(&p, node(&p, "f"));
    assert_eq!(f.len(), 1);
    assert_eq!(p.tree[f[0]].parent, Some(node(&p, "f")));
    assert_eq!(p.tree[f[0]].style.position, UiPosition::Absolute);
    assert!(markers(&p, node(&p, "n")).is_empty());
    // Inside: the first box of the line, a pixel and the font size before the text.
    let inside = markers(&p, node(&p, "in"));
    assert_eq!(inside.len(), 1);
    assert_eq!(p.tree[inside[0]].style.margin.left, UiLength::Points(0.0));
    assert_eq!(p.tree[inside[0]].style.margin.right, UiLength::Points(17.0));
    let small = page(r#"<ul><li id="in" style="font-size: 12.5px; list-style-position: inside">inside</li></ul>"#);
    assert_eq!(small.tree[markers(&small, node(&small, "in"))[0]].style.margin.right, UiLength::Points(13.5));
    assert!(!p.elements.iter().any(|e| e.not_drawn.iter().any(|r| r.starts_with("list-item markers"))));
}

/// An outside marker passes over the blocks without a line (Blink's `UnpositionedListMarker`: WPT css-pseudo
/// `marker-content-010`); an item without any is as high as its marker's line at least, its border and padding
/// included when it holds a block.
#[test]
fn an_outside_marker_goes_to_the_first_block_that_has_a_line() {
    let p = page(
        r#"<ul style="font: 20px/30px serif"><li id="a"><div id="empty"> </div><div id="full">text</div></li>
        <li id="b"><div></div></li><li id="c" style="height: 5px"><div></div></li>
        <li id="d" style="box-sizing: border-box; padding: 3px 0 4px"><div></div></li>
        <li id="e" style="padding: 3px 0 4px"><div></div></li><li id="f" style="padding: 3px 0 4px"></li></ul>"#,
    );
    let a = markers(&p, node(&p, "a"));
    assert_eq!(a.len(), 1);
    assert_eq!(p.tree[a[0]].parent, Some(node(&p, "full")));
    let least = |id: &str| p.tree[node(&p, id)].style.min_height;
    assert_eq!((least("a"), least("b")), (UiLength::Auto, UiLength::Points(30.0)));
    // (Its border box: Chromium 152.)
    assert_eq!((least("c"), least("d"), least("e")), (UiLength::Points(30.0), UiLength::Points(30.0), UiLength::Points(23.0)));
    // (Nothing in it: its marker makes its line.)
    assert_eq!(least("f"), UiLength::Auto);
}

/// A text marker outside adds to its line what it has above the baseline only: it has no height of its own there.
#[test]
fn a_text_marker_makes_its_line_no_lower() {
    let p = page(r#"<ol><li id="a">one</li><li id="b"></li></ol>"#);
    let of = |id: &str| p.tree[markers(&p, node(&p, id))[0]].style.height;
    // (Alone in its item too, whose line is as high without it: Chromium 152.)
    assert_eq!((of("a"), of("b")), (UiLength::Zero, UiLength::Zero));
}

/// Inside, a text marker is an inline box with its item's white space (WPT css-pseudo `marker-word-break`), the space
/// after it collapsing with the item's.
#[test]
fn a_text_marker_inside_is_an_inline_box() {
    let p = page(r#"<ol style="list-style-position: inside"><li id="a">one</li><li id="b" style="white-space: pre-wrap">two</li></ol>"#);
    let marker = markers(&p, node(&p, "a"))[0];
    assert_eq!(p.tree[marker].style.display, UiDisplay::Inline);
    assert_eq!(p.tree[marker].style.text_flags.0 & UiTextFlags::UnicodeBidiIsolate.0, UiTextFlags::UnicodeBidiIsolate.0);
    assert_eq!(marker_text(&p, "a"), "1. ");
    let space = |id: &str| p.tree[p.tree[markers(&p, node(&p, id))[0]].children[0]].style.white_space;
    assert_eq!((space("a"), space("b")), (UiWhiteSpace::Normal, UiWhiteSpace::PreWrap));
}

/// `display: list-item` beside an outer or an inner type (CSS Display 3 §2.3): the box is that type's, a list item too;
/// an inline one's marker is in its lines.
#[test]
fn list_item_goes_with_other_display_types() {
    let p = page(
        r#"<style>div { list-style: decimal }</style><div id="a" style="display: list-item flow-root">a</div>
        <div id="b" style="display: inline list-item">b</div><div id="c" style="display: flow-root inline list-item">c</div>
        <div id="d" style="display: block flow list-item">d</div><div id="e" style="display: list-item flex">e</div>"#,
    );
    let display = |id: &str| p.tree[node(&p, id)].style.display;
    assert_eq!((display("a"), display("b")), (UiDisplay::FlowRoot, UiDisplay::Inline));
    assert_eq!((display("c"), display("d"), display("e")), (UiDisplay::InlineBlock, UiDisplay::Block, UiDisplay::Block));
    let texts: Vec<String> = ["a", "b", "c", "d"].iter().map(|id| marker_text(&p, id)).collect();
    assert_eq!(texts, ["1. ", "2. ", "3. ", "4. "]);
    let inline = |id: &str| p.tree[markers(&p, node(&p, id))[0]].style.display;
    assert_eq!((inline("a"), inline("b"), inline("c")), (UiDisplay::InlineBlock, UiDisplay::Inline, UiDisplay::InlineBlock));
    // (Not a value: the div stays a block without a marker.)
    assert!(markers(&p, node(&p, "e")).is_empty());
}

/// A generated box that is a list item has a marker, `::before::marker`'s rules on it (WPT css-pseudo
/// `attr-chained-pseudo-001`, css-lists `list-item-definition`).
#[test]
fn a_generated_list_item_has_its_marker() {
    let p = page(
        r#"<style>#a::before { content: "x"; display: list-item; list-style-type: decimal } #a::before::marker { color: red }
        #b::after { content: "y"; display: list-item; list-style: inside "- " }</style><div id="a">a</div><div id="b">b</div>"#,
    );
    let a = markers(&p, node(&p, "a"));
    assert_eq!(a.len(), 1);
    let boxed = p.tree[a[0]].parent.unwrap();
    assert_eq!(p.tree[boxed].name.as_deref(), Some("::before"));
    assert_eq!(p.tree[p.tree[a[0]].children[0]].text_style.rgba, 0xFF0000FF);
    assert_eq!(marker_text(&p, "a"), "1. ");
    assert_eq!(marker_text(&p, "b"), "- ");
}

#[test]
fn a_generated_list_item_s_marker_goes_before_its_text() {
    for position in ["inside", "outside"] {
        let p = page(&format!(
            "<style>#a::before {{ display: list-item; list-style: decimal {position}; content: 'x' }}</style><div id=\"a\"></div>"
        ));
        let generated = p.tree[node(&p, "a")].children[0];
        let children = &p.tree[generated].children;
        assert_eq!(children.len(), 2, "{position}");
        assert_eq!(p.tree[children[0]].name.as_deref(), Some("::marker"), "{position}");
        assert_eq!(p.tree[children[1]].text.as_deref(), Some("x"), "{position}");
    }
}

#[test]
fn an_inside_marker_of_a_right_to_left_item_is_a_box_of_its_width() {
    let p = page("<ol dir=\"rtl\" style=\"list-style-position: inside\"><li id=\"a\"> text</ol>");
    let children = &p.tree[node(&p, "a")].children;
    let marker = &p.tree[children[0]];
    assert_eq!(marker.style.display, UiDisplay::InlineBlock);
    assert_eq!(marker.style.margin.right, UiLength::Points(0.0));
    assert_eq!(p.tree[children[1]].text.as_deref(), Some("text"));
}

/// An outside marker goes in the first line of a block that begins an inline box at the item's start, as in a block
/// child's (Chromium 158 lays the block-in-inline out as a block: WPT css-lists `outside-marker-with-block-in-nested-inline`,
/// the marker beside the block's text, not on an empty line before it); a picture there has no line for it, as when it is
/// the item's first child.
#[test]
fn the_marker_goes_in_a_block_that_begins_an_inline_box() {
    let p = page(
        r#"<ul><li id="a"><span><span><div id="d">text</div></span></span></li>
        <li id="b"><a><img id="i" style="display: block" width="32" height="32"></a>text</li></ul>"#,
    );
    let found = markers(&p, node(&p, "a"));
    assert_eq!(found.len(), 1);
    assert_eq!(p.tree[found[0]].parent, Some(node(&p, "d")));
    // (The picture has no line: it goes in the text's.)
    let b = node(&p, "b");
    let found = markers(&p, b);
    assert_eq!(found.len(), 1);
    assert_eq!((p.tree[found[0]].parent, p.tree[b].children[1]), (Some(b), found[0]));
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

/// An item of `list-style-type: none` shows the content its `::marker` is given (WPT css-pseudo `marker-content-012`).
#[test]
fn an_item_without_a_type_shows_its_markers_content() {
    let p = page(
        r#"<style>ul { list-style: none } .tick::marker { content: "✓ "; } .red::marker { color: red; } .empty::marker { content: none; } .odd::marker { content: normal; }
        #g::before { content: "g"; display: list-item; list-style-type: none } #g::before::marker { content: "+" }</style>
        <ul><li id="a">a</li><li id="b" class="red">b</li><li id="c" class="tick">c</li><li id="d" class="empty">d</li><li id="e" class="odd">e</li></ul><p id="g"></p>"#,
    );
    let counts: Vec<usize> = ["a", "b", "c", "d", "e"].iter().map(|id| markers(&p, node(&p, id)).len()).collect();
    assert_eq!(counts, [0, 0, 1, 0, 0]);
    assert_eq!((marker_text(&p, "c"), marker_text(&p, "g")), ("✓ ".into(), "+".into()));
}

/// (Chromium 152: what an item holds counts after its marker.)
#[test]
fn a_marker_shows_the_counters_before_what_its_item_holds() {
    let p = page(
        r#"<style>li::marker { content: counters(list-item, ".") "|" } i { counter-increment: n } .n li::marker { content: counter(n) "|" }
        .v { --v: counters(list-item, "-") } .v li::marker { content: var(--v) } ol { counter-reset: n }</style>
        <ol><li id="a">x<ol><li id="b">x</li><li id="c">x<ol><li id="d">x</li></ol></li></ol></li><li id="e">x</li></ol>
        <ol style="display: inline"><li id="f">x<ol style="display: inline"><li id="g">x</li><li id="h">x</li></ol></li></ol>
        <ol class="n"><li id="i"><i>x</i><i>x</i></li><li id="j"><i>x</i></li></ol>
        <ol class="v"><li id="k">x<ol><li id="l">x</li></ol></li></ol>"#,
    );
    let texts = |ids: &[&str]| ids.iter().map(|id| marker_text(&p, id)).collect::<Vec<_>>();
    assert_eq!(texts(&["a", "b", "c", "d", "e"]), ["1|", "1.1|", "1.2|", "1.2.1|", "2|"]);
    assert_eq!(texts(&["f", "g", "h"]), ["1|", "1.1|", "1.2|"]);
    assert_eq!(texts(&["i", "j"]), ["0|", "2|"]);
    assert_eq!(texts(&["k", "l"]), ["1", "1-1"]);
}

#[test]
fn a_summary_has_its_triangle_on_the_baseline() {
    let p = page(
        r#"<style>#flex { display: flex; } #plain { list-style: none; } #red::marker { color: #ff000080; } #out { list-style-position: outside; }</style>
        <details><summary id="closed">Closed</summary></details>
        <details open><summary id="open">Open</summary><summary id="second">Second</summary></details>
        <details><summary id="flex">Flex</summary></details><details><summary id="plain">Plain</summary></details>
        <details><summary id="red">Red</summary></details><details><summary id="out">Outside</summary></details>
        <details dir="rtl"><summary id="rtl">Rtl</summary></details><summary id="alone">Alone</summary>
        <ol><li id="one">1</li><details><summary>s</summary></details><li id="two">2</li></ol>"#,
    );
    let picture = |id: &str| {
        let found = markers(&p, node(&p, id));
        assert_eq!(found.len(), 1, "{id}");
        let n = &p.tree[found[0]];
        // Its svg, percent-decoded.
        let mut pieces = n.background.as_ref().expect("a picture").address.split('%');
        let mut svg = pieces.next().unwrap().to_string();
        for piece in pieces {
            svg.push(u8::from_str_radix(&piece[..2], 16).unwrap() as char);
            svg.push_str(&piece[2..]);
        }
        (svg, n.style.width, n.style.margin.left, n.style.margin.right)
    };
    // Chromium 152 at 16 px: 0.66em wide (10.546875) and 0.4em before the text (6.390625).
    let (side, gap) = (UiLength::Points(10.546875), UiLength::Points(6.390625));
    let (closed, width, left, right) = picture("closed");
    assert!(closed.contains("M0 0 86 50 0 100Z") && closed.contains("#000000"), "{closed}");
    assert_eq!((width, left, right), (side, UiLength::Points(0.0), gap));
    assert!(picture("open").0.contains("M0 7 50 93 100 7Z"));
    let (red, ..) = picture("red");
    assert!(red.contains("#ff0000") && red.contains("0.50196"), "{red}");
    // Outside: 8 px before the content edge, of no advance. Right to left: the triangle turned, its gap on the left.
    let (_, _, left, right) = picture("out");
    assert_eq!((left, right), (UiLength::Points(-18.546875), UiLength::Points(8.0)));
    let (turned, _, left, right) = picture("rtl");
    assert!(turned.contains("M100 0 14 50 100 100Z"), "{turned}");
    assert_eq!((left, right), (gap, UiLength::Points(0.0)));
    // Not a second summary's, one out of a details, a flex box's or a page's that takes it away.
    for id in ["second", "alone", "flex", "plain"] {
        assert!(markers(&p, node(&p, id)).is_empty(), "{id}");
    }
    // It counts for no item of a list.
    assert_eq!((marker_text(&p, "one"), marker_text(&p, "two")), ("1. ".into(), "2. ".into()));
}

/// White space after an outside marker, or a symbol inside, collapses in the core as at the line's start, in the inline boxes
/// that begin the line too; an inside number ends with its own space.
#[test]
fn white_space_after_a_marker_is_told_to_the_core() {
    let told = |css: &str| {
        let html = format!("<!DOCTYPE html><style>li {{ {css} }}</style><ol><li>\n <a>\n x</a></li></ol>");
        let p = compile(&html, CompileOptions { viewport_width: 400.0, viewport_height: 300.0, best_effort: true, ..CompileOptions::default() });
        let marker = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("::marker")).expect("a marker");
        marker.style.contain.has(UiContain::Spaced)
    };
    assert!(told("") && told("list-style-type: disc") && told("list-style: square inside") && told("list-style-type: '- '"));
    assert!(!told("list-style-position: inside"));
}

/// A marker's text has a value the text is not drawn with yet, or one it is: the marker is there all the same, and its line.
#[test]
fn a_value_the_text_is_not_drawn_with_leaves_the_marker_in_its_line() {
    let html = r#"<!DOCTYPE html><style>li { list-style-position: inside }</style>
        <ol><li id="a" style="hyphens: none"></li><li id="b" style="word-break: auto-phrase"></li></ol>"#;
    let p = compile(html, CompileOptions { viewport_width: 400.0, viewport_height: 300.0, best_effort: true, ..CompileOptions::default() });
    assert_eq!((marker_text(&p, "a"), marker_text(&p, "b")), ("1. ".into(), "2. ".into()));
    assert!(!p.unsupported.iter().any(|u| u.contains("hyphens")), "{:?}", p.unsupported);
}
