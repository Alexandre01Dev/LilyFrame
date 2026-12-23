//! The `flex` shorthand's rarer forms, the units a font gives, and the margins a quirks-mode document drops. The expected
//! values are Chromium 152's.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::*;
use std::rc::Rc;

#[path = "support/in_place.rs"]
mod in_place;

fn page(html: &str) -> CompiledPage {
    compile(
        html,
        CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, font_metrics: Some(Rc::new(|_, size| Some((size / 2.0, size * 1.25)))), ..CompileOptions::default() },
    )
}

fn node<'a>(p: &'a CompiledPage, id: &str) -> &'a Node {
    p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// `#a`, a flex item of this style.
fn flex(style: &str) -> (f64, f64, UiLength) {
    let p = page(&format!("<!DOCTYPE html><div style='display: flex'><div id=a style='{style}'>x</div></div>"));
    let style = &node(&p, "a").style;
    (style.grow, style.shrink, style.basis)
}

#[test]
fn the_flex_shorthand_takes_its_basis_first_or_last() {
    let points = UiLength::Points;
    for (value, expected) in [
        ("1 2 30px", (1.0, 2.0, points(30.0))),
        ("30px 1 2", (1.0, 2.0, points(30.0))),
        ("30px 1", (1.0, 1.0, points(30.0))),
        ("auto 3", (3.0, 1.0, UiLength::Auto)),
        ("2", (2.0, 1.0, UiLength::Percent(0.0))),
        ("none", (0.0, 0.0, UiLength::Auto)),
        // Refused: a factor on each side of the basis, a negative one.
        ("1 30px 2", (0.0, 1.0, UiLength::Auto)),
        ("-1 1 30px", (0.0, 1.0, UiLength::Auto)),
    ] {
        assert_eq!(flex(&format!("flex: {value}")), expected, "{value}");
    }
}

#[test]
fn a_flex_factor_past_the_numbers_is_the_largest_or_none() {
    let grow = |value: &str| flex(&format!("flex-grow: {value}")).0;
    assert!(grow("calc(infinity)") > 1e30);
    assert_eq!((grow("calc(-infinity)"), grow("calc(nan)"), grow("calc(1 + 2)")), (0.0, 0.0, 3.0));
}

/// `all: inherit` takes the properties that are not inherited too (WPT css-cascade `all-prop-inherit-color`); what comes
/// after it stands.
#[test]
fn all_inherit_takes_the_parent_s_box() {
    let box_of = "display: flex; flex-direction: column; gap: 3px; width: 300px; padding: 1px 2px; margin: 4px; border: 5px solid red; background: blue; opacity: 0.5; border-radius: 6px";
    let p = page(&format!("<!DOCTYPE html><div id=a style='{box_of}'><span id=b style='all: inherit; width: 7px'>x</span><span id=c style='all: unset'>x</span></div>"));
    let (a, b, c) = (node(&p, "a"), node(&p, "b"), node(&p, "c"));
    let same = |n: &Node| (n.style.display, n.style.direction, n.style.row_gap, n.style.padding, n.style.margin, n.style.border, n.background.clone());
    assert_eq!((same(a), b.style.width), (same(b), UiLength::Points(7.0)));
    assert_eq!((c.style.padding.left, c.style.border.left), (UiLength::Points(0.0), 0.0));
    assert!(p.unsupported.is_empty(), "{:?}", p.unsupported);
}

/// A line height's units: the element's own, the root's, and its parent's in `line-height` itself (CSS Values 4 §6.1).
#[test]
fn the_root_s_units_are_the_root_s_whatever_the_element_s_font() {
    let width = |root: &str, own: &str| {
        let p = page(&format!("<!DOCTYPE html><html style='font: {root} Ahem'><body><div id=a style='font-size: 10px; {own}'>x</div></body></html>"));
        node(&p, "a").style.width
    };
    let points = UiLength::Points;
    assert_eq!(width("20px/30px", "width: 2rlh"), points(60.0));
    assert_eq!(width("20px/2", "width: 2rlh"), points(80.0));
    assert_eq!(width("20px", "width: 2rlh"), points(50.0));
    // Ahem: capitals and small letters of 0.8 em, every glyph an em wide.
    assert_eq!((width("20px", "width: 2rex"), width("20px", "width: 2rcap"), width("20px", "width: 2rch")), (points(32.0), points(32.0), points(40.0)));
    assert_eq!((width("20px", "font-family: Ahem; width: 2cap"), width("20px", "font-family: Ahem; width: 2ch")), (points(16.0), points(20.0)));
}

/// The top margin of a paragraph, a heading or a list first in the body or in a cell, and the bottom one of the last in a cell,
/// are dropped in quirks mode when they are the browser's own.
#[test]
fn a_quirks_mode_page_drops_the_browser_s_margins_at_the_edges_of_the_body_and_of_cells() {
    let margins = |doctype: &str, body: &str| {
        let p = page(&format!("{doctype}<html><body>{body}</body></html>"));
        let margin = node(&p, "a").style.margin;
        (margin.top != UiLength::Points(0.0), margin.bottom != UiLength::Points(0.0))
    };
    for (body, quirks) in [
        ("<p id=a>x</p>y", (false, true)),
        ("<script></script> <h1 id=a>x</h1>", (false, true)),
        ("y<p id=a>x</p>", (true, true)),
        ("<p id=a style='margin: 16px 0'>x</p>", (true, true)),
        ("<table><tr><td><p id=a>x</p></table>", (false, false)),
        ("<table><tr><td>y<p id=a>x</p></table>", (true, false)),
        ("<table><tr><td><p id=a style='margin-bottom: 1em'>x</p></table>", (false, true)),
        ("<div><p id=a>x</p></div>", (true, true)),
    ] {
        assert_eq!(margins("", body), quirks, "{body}");
        assert_eq!(margins("<!DOCTYPE html>", body), (true, true), "{body}");
    }
}

/// A border takes one width, one style and one colour at most, in any order (CSS Backgrounds 3 §3.4).
#[test]
fn a_border_that_tells_a_part_twice_is_dropped() {
    let top = |value: &str| {
        let p = page(&format!("<!DOCTYPE html><div id=a style='border: 1px solid blue; border: {value}'></div>"));
        let style = &node(&p, "a").style;
        (style.border.top, style.border_rgba)
    };
    let (blue, red) = (0x0000FFFF, 0xFF0000FF);
    for kept in ["red solid 16px", "16px red solid", "solid calc(8px * 2) rgb(255 0 0)", "solid red calc(1em)"] {
        assert_eq!(top(kept), (16.0, red), "{kept}");
    }
    assert_eq!((top("solid red").0, top("red").0, top("0").0, top("0.0 solid").0), (3.0, 0.0, 0.0, 0.0));
    for dropped in ["red solid 16px red", "red 16px solid red", "solid solid", "1px 2px solid", "left red solid", "10% solid", "-1px solid", "2 solid"] {
        assert_eq!(top(dropped), (1.0, blue), "{dropped}");
    }
}

/// `unsafe`, written, is told to the core for an absolute box alone: for any other it is the default.
#[test]
fn unsafe_alignment_is_told_for_absolute_boxes() {
    let of = |css: &str| {
        let p = page(&format!("<!DOCTYPE html><html><body><div id=a style='{css}'></div></body></html>"));
        let style = &node(&p, "a").style;
        (style.align_self.0 & UiAlign::Unsafe.0 != 0, style.justify_self.0 & UiJustify::Unsafe.0 != 0)
    };
    assert_eq!(of("position: absolute; align-self: unsafe center"), (true, false));
    assert_eq!(of("position: fixed; place-self: unsafe end"), (true, true));
    assert_eq!(of("position: absolute; place-self: safe end"), (false, false));
    assert_eq!(of("position: absolute; place-self: center"), (false, false));
    assert_eq!(of("place-self: unsafe end"), (false, false));
}

/// An `<img>` with no address and no text keeps its size, none, in a grid that says nothing of it (Chromium 152); one with an
/// empty address fills its cell.
#[test]
fn an_image_of_nothing_is_not_stretched_by_a_grid() {
    let of = |img: &str, css: &str| {
        let p = page(&format!("<!DOCTYPE html><html><body><div style='display: grid; {css}'>{img}</div></body></html>"));
        let style = &node(&p, "a").style;
        (style.align_self, style.justify_self)
    };
    assert_eq!(of("<img id=a>", ""), (UiAlign::FlexStart, UiJustify::Start));
    assert_ne!(of("<img id=a src=''>", ""), (UiAlign::FlexStart, UiJustify::Start));
    assert_ne!(of("<img id=a>", "align-items: stretch").0, UiAlign::FlexStart);
    assert_eq!(of("<img id=a style='align-self: stretch'>", "").0, UiAlign::Stretch);
}

/// A shorthand's `inherit`, `initial` and `unset` are its longhands'.
#[test]
fn the_alignment_and_grid_shorthands_take_the_css_wide_keywords() {
    let of = |parent: &str, own: &str| {
        let p = page(&format!("<!DOCTYPE html><html><body><div style='{parent}'><div id=a style='{own}'></div></div></body></html>"));
        node(&p, "a").clone()
    };
    let items = |own: &str| {
        let s = of("place-items: end center; place-content: center end; gap: 3px 5px", own).style;
        (s.align_items, s.justify_items, s.align_content, s.justify_content, s.row_gap, s.column_gap)
    };
    let points = UiLength::Points;
    let parents = (UiAlign::FlexEnd, UiJustify::Center, UiAlignContent::Center, UiJustifyContent::FlexEnd, points(3.0), points(5.0));
    assert_eq!(items("place-items: inherit; place-content: inherit; gap: inherit"), parents);
    assert_eq!(items("place-items: start; place-items: inherit; place-content: inherit; grid-gap: inherit"), parents);
    assert_eq!(items("place-items: inherit; place-items: unset; place-content: initial; gap: unset"), items(""));
    let lines = |own: &str| format!("{:?}", of("display: grid", own).grid_placement.clone().unwrap_or_default());
    assert_ne!(lines("grid-area: 2 / 3 / 4 / 5"), lines(""));
    assert_eq!(lines("grid-area: 2 / 3 / 4 / 5; grid-row: initial; grid-column: unset"), lines(""));
    assert_eq!(lines("grid-area: 2 / 3 / 4 / 5; grid-area: initial"), lines(""));
}

/// `self-start` and `self-end` said by a container of its items are each item's own sides (CSS Box Alignment 3 §4.1),
/// along a column's lines too, and keep the container's `safe`; so when the container changes in place.
#[test]
fn a_container_s_self_sides_are_each_item_s_own() {
    let style = |container: &str, item: &str| {
        let p = page(&format!("<!DOCTYPE html><html><body><div style='{container}'><div id=a style='{item}'></div></div></body></html>"));
        let style = &node(&p, "a").style;
        (style.align_self, style.justify_self)
    };
    let rtl = "direction: rtl";
    let grid = "display: grid; justify-items: ";
    assert_eq!(style(&format!("{grid}self-start"), rtl).1, UiJustify::End);
    assert_eq!(style(&format!("{grid}self-end"), rtl).1, UiJustify::Start);
    assert_eq!(style(&format!("{grid}self-start"), "").1, UiJustify::Auto);
    assert_eq!(style(&format!("{grid}start"), rtl).1, UiJustify::Auto);
    assert_eq!(style(&format!("{grid}self-start"), "direction: rtl; justify-self: center").1, UiJustify::Center);
    // Across a row an item of another direction has the same sides; across a column it has not.
    let flex = "display: flex; align-items: self-start; flex-direction: ";
    assert_eq!(style(&format!("{flex}row"), rtl).0, UiAlign::Auto);
    assert_eq!(style(&format!("{flex}column"), rtl).0, UiAlign::FlexEnd);
    assert_eq!(style(&format!("{flex}column; align-items: safe self-end"), rtl).0, UiAlign(UiAlign::FlexStart.0 | UiAlign::Safe.0));
    assert_eq!(style(&format!("{flex}column; flex-wrap: wrap-reverse"), rtl).0, UiAlign::FlexStart);
    assert_eq!(style("display: flex; flex-direction: column", "direction: rtl; align-self: self-start").0, UiAlign::FlexEnd);

    use lilyframe_compiler::compiler::{compile_dom, DomChanges};
    use lilyframe_compiler::html;
    for (from, to) in [
        ("display: grid; justify-items: start", "display: grid; justify-items: self-start"),
        ("display: grid; justify-items: self-start", "display: grid; justify-items: self-end"),
        ("display: flex; flex-direction: row", "display: flex; flex-direction: column"),
    ] {
        let source = format!("<!DOCTYPE html><html><head><style>i:hover {{ color: red }}</style></head><body><div id=b style='{from}'><div style='direction: rtl; align-self: self-end'>x</div><div style='{rtl}'>y</div></div></body></html>");
        let mut changed = compile_dom(html::parse_with(&source, false, true), in_place::options());
        let container = in_place::id(&changed.dom, "b");
        let mut changes = DomChanges::default();
        changes.note_previous(container, "style", changed.dom[container].attr("style"));
        changes.attributes.insert(container);
        changed.dom[container].set_attr("style", to.into());
        if let Err(why) = changed.restructure(&changes) {
            panic!("{from} to {to}: {why}");
        }
        let whole = compile_dom(changed.dom.clone(), in_place::options());
        assert!(in_place::records(&changed) == in_place::records(&whole), "{from} to {to}");
    }
}

/// The anonymous boxes that hold a control's or a fieldset's content take its line height as it was written: 0 is no
/// `normal`.
#[test]
fn the_boxes_made_around_a_content_keep_a_line_height_of_zero() {
    for (html, name) in [("<fieldset style='line-height: 0'><legend>l</legend>x</fieldset>", "#fieldset-content"), ("<button style='line-height: 0; display: block'>x<b>y</b></button>", "#button-content")] {
        let p = page(&format!("<!DOCTYPE html><html><body>{html}</body></html>"));
        let made: Vec<_> = p.tree.nodes.iter().filter(|n| n.name.as_deref() == Some(name)).collect();
        assert!(!made.is_empty(), "{name}");
        for node in made {
            assert_eq!((node.style.line_height, node.style.line_height_unit), (0.0, UiLineHeightUnit::Number), "{name}");
        }
    }
}
