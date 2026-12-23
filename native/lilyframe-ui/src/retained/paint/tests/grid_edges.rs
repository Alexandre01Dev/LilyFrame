//! What an item's edges give its tracks, and where a grid without a baseline has one, against Chromium 152 (WPT css-grid).

use super::*;
use crate::flex::{GridLine, Overflow, Position, WritingMode};
use crate::retained::{Strut, grid_part};

const AUTO: (GridLine, GridLine) = (GridLine::Auto, GridLine::Auto);

/// The widths of the two items of a 30 wide grid: one across its columns, `edges` wide in padding, and one in the first.
fn columns(tracks: &str, edges: f64, scroller: bool) -> (f64, f64) {
    let (mut document, _) = document();
    let mut text = String::new();
    let grid = grid_container(&mut text, 30.0, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, tracks)]);
    let end = GridLine::Span { count: if scroller { 1 } else { 2 }, named: false };
    let mut across = grid_item(10.0, (GridLine::Auto, end), AUTO);
    across.layout.padding.left = Length::Points(edges);
    if scroller {
        across.layout.overflow = Overflow::Scroll;
    }
    let below = (GridLine::Line { number: 2, named: false }, GridLine::Auto);
    let first = grid_item(10.0, (GridLine::Line { number: 1, named: false }, GridLine::Auto), below);
    let ids = apply(&mut document, &[insert(None, grid), insert(Some(0), across), insert(Some(0), first)], &text);
    let rects = rects_of(&document, &ids);
    (rects[1].2, rects[2].2)
}

/// An automatic minimum contribution of nothing (an item across flexible tracks, a scroll container) still holds the
/// item's padding (CSS Grid 1 §6.6; WPT css-grid `grid-items/grid-item-spanning-flexible-tracks-padding-001`).
#[test]
fn an_item_across_flexible_tracks_brings_its_padding() {
    assert_eq!(columns("1fr 1fr", 80.0, false), (80.0, 40.0));
    assert_eq!(columns("1fr 1fr", 20.0, false), (30.0, 15.0));
    assert_eq!(columns("auto auto", 80.0, true), (80.0, 80.0));
}

/// The baseline of a grid whose item has none is that item's middle on vertical lines, whose own is the central one: a
/// 10 wide item at the start of a 40 wide grid is centered beside a 50 wide box (WPT css-grid
/// `alignment/grid-container-baseline-001`).
#[test]
fn a_vertical_grid_s_baseline_is_its_item_s_middle() {
    let vertical = |mut style: Style, inline: bool| {
        style.layout.writing_mode = WritingMode::VerticalLr;
        style.layout.position = Position::Static;
        style.layout.inline = inline;
        style
    };
    let (mut document, _) = document();
    let mut text = String::new();
    let mut root = vertical(sized(200.0, 300.0), false);
    root.layout.display = Display::Block;
    root.strut = Some(Strut { font: 0, style: SET });
    let mut beside = vertical(sized(50.0, 10.0), true);
    beside.layout.display = Display::FlowRoot;
    let mut grid = grid_container(&mut text, 40.0, (0.0, 0.0), &[(grid_part::TEMPLATE_ROWS, "40px")]);
    grid.layout.height = Length::Points(30.0);
    let mut item = grid_item(10.0, AUTO, AUTO);
    item.layout.width = Length::Points(10.0);
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), beside), insert(Some(0), vertical(grid, true)), insert(Some(2), vertical(item, false))],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!((rects[1], rects[2], rects[3]), ((0.0, 0.0, 50.0, 10.0), (20.0, 10.0, 40.0, 30.0), (20.0, 10.0, 10.0, 10.0)));
}
