//! The `flex` shorthand's rarer forms, the units a font gives, and the margins a quirks-mode document drops. The expected
//! values are Chromium 152's.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::*;
use std::rc::Rc;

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
