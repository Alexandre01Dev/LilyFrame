//! Grid track sizing against Edge 158 (WPT css-grid, the track sizing and miscellaneous pages).

use super::*;
use crate::flex::GridLine;
use crate::retained::grid_part;

const AUTO: (GridLine, GridLine) = (GridLine::Auto, GridLine::Auto);

/// A stretched grid item of automatic sizes.
fn stretched() -> Style {
    let mut item = grid_item(0.0, AUTO, AUTO);
    item.layout.height = Length::Auto;
    item.layout.display = Display::Block;
    item
}

/// Rows that depend on the available size are sized in the height the grid ends up with, its maximum height
/// included (CSS Grid 2 §12.7.1; Chromium's `GridLayoutAlgorithm::ComputeGridGeometry` runs the track sizing again
/// when `NeedsAdditionalLayoutPass`): `minmax(10px, 1fr) minmax(10px, 4fr)` with a gap of 33 under
/// `max-height: 70px` are 10 and 27 (WPT `layout-algorithm/flex-sizing-rows-min-max-height-001`), not the 10 and 40
/// of their max-content pass; four `minmax(0, 1fr)` rows around an item 100 high under `max-height: 200px` are 50
/// each (`grid-definition/grid-percentage-max-size-flex-rows-001`).
#[test]
fn flexible_rows_are_sized_again_in_a_maximum_height() {
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        50.0,
        (0.0, 33.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "50px"),
            (grid_part::TEMPLATE_ROWS, "minmax(10px, 1fr) minmax(10px, 4fr)"),
        ],
    );
    grid.layout.max_height = Length::Points(70.0);
    let ids = apply(
        &mut document,
        &[insert(None, grid), insert(Some(0), stretched()), insert(Some(0), stretched())],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [(0.0, 0.0, 50.0, 70.0), (0.0, 0.0, 50.0, 10.0), (0.0, 43.0, 50.0, 27.0)]
    );

    let (mut document, _) = super::document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        100.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "100px"),
            (grid_part::TEMPLATE_ROWS, "repeat(4, minmax(0, 1fr))"),
        ],
    );
    grid.layout.max_height = Length::Points(200.0);
    let last = (GridLine::Line { number: -2, named: false }, GridLine::Auto);
    let mut item = grid_item(100.0, AUTO, last);
    item.layout.align_self = Align::FlexStart;
    let ids = apply(&mut document, &[insert(None, grid), insert(Some(0), item)], &text);
    assert_eq!(
        rects_of(&document, &ids),
        [(0.0, 0.0, 100.0, 200.0), (0.0, 150.0, 100.0, 100.0)]
    );
}
