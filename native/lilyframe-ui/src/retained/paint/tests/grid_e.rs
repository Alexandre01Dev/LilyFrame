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

fn line(number: i32) -> GridLine {
    GridLine::Line { number, named: false }
}

fn span(count: u32) -> GridLine {
    GridLine::Span { count, named: false }
}

/// A minimum size above the maximum one wins when automatic repeats are counted (CSS 2.1 §10.7; Chromium's
/// `CalculateAutomaticRepetitions` gets a maximum already floored by the minimum): `repeat(auto-fill, 30px)` rows
/// with gaps of 20 under `max-height: 90px; min-height: 130px` repeat three times, so a third item is 30 high in an
/// explicit row and not 157 in an implicit one (WPT `grid-definition/grid-auto-fill-rows-001`).
#[test]
fn automatic_repeats_count_in_a_minimum_above_the_maximum() {
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        25.0,
        (0.0, 20.0),
        &[
            (grid_part::TEMPLATE_ROWS, "repeat(auto-fill, 30px)"),
            (grid_part::AUTO_ROWS, "157px"),
        ],
    );
    grid.layout.max_height = Length::Points(90.0);
    grid.layout.min_height = Length::Points(130.0);
    let ids = apply(
        &mut document,
        &[
            insert(None, grid),
            insert(Some(0), stretched()),
            insert(Some(0), stretched()),
            insert(Some(0), stretched()),
        ],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [
            (0.0, 0.0, 25.0, 130.0),
            (0.0, 0.0, 25.0, 30.0),
            (0.0, 50.0, 25.0, 30.0),
            (0.0, 100.0, 25.0, 30.0)
        ]
    );
}

/// A grid's content width counts its rows' automatic repeats in its definite height, as its layout does (Chromium
/// resolves the block size before `ComputeAutomaticRepetitions` when it computes the minimum and maximum sizes
/// too): 200 high, 100 px `auto-fill` rows are two, so four items flowing in 50 px columns make it 100 wide, not
/// 200 (WPT `grid-definition/grid-auto-repeat-rows-dynamic-height-001`).
#[test]
fn a_grid_s_content_width_counts_row_repeats_in_its_height() {
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[
            (grid_part::TEMPLATE_ROWS, "repeat(auto-fill, 100px)"),
            (grid_part::AUTO_COLUMNS, "50px"),
        ],
    );
    grid.layout.width = Length::MaxContent;
    grid.layout.height = Length::Points(200.0);
    grid.layout.grid.flow_column = true;
    let item = || grid_item(100.0, AUTO, AUTO);
    let ids = apply(
        &mut document,
        &[
            insert(None, sized(500.0, 300.0)),
            insert(Some(0), grid),
            insert(Some(1), item()),
            insert(Some(1), item()),
            insert(Some(1), item()),
            insert(Some(1), item()),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 100.0, 200.0));
    assert_eq!(rects[5], (50.0, 100.0, 50.0, 100.0));
}

/// A grid item's minimum contribution with a minimum width that is not automatic (Chromium's
/// `CalculateIntrinsicMinimumContribution` resolves the minimum length: a content keyword with the item's content
/// sizes, a percentage against nothing): `min-width: min-content` around 75 of content makes a `minmax(auto, 0px)`
/// column 75 wide; `min-width: 50%` with 41 of padding and 24 of margins makes it 65, the item then 50% of that and
/// its padding, 73.5 (WPT `grid-items/grid-item-min-width-margin-box-001`).
#[test]
fn a_grid_item_s_minimum_width_keyword_or_percentage_sizes_its_column() {
    let cases = [
        (Length::MinContent, 0.0, 75.0, 75.0),
        (Length::Percent(50.0), 41.0, 65.0, 73.5),
    ];
    for (minimum, padding, column, width) in cases {
        let (mut document, _) = document();
        let mut text = String::new();
        let grid = grid_container(
            &mut text,
            150.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_COLUMNS, "minmax(auto, 0px)")],
        );
        let mut item = stretched();
        item.layout.box_sizing = BoxSizing::ContentBox;
        item.layout.min_width = minimum;
        item.layout.padding.left = Length::Points(padding);
        if padding > 0.0 {
            item.layout.margin.left = Length::Points(14.0);
            item.layout.margin.right = Length::Points(10.0);
        }
        let mut below = grid_item(15.0, AUTO, (line(2), GridLine::Auto));
        below.layout.display = Display::Block;
        let ids = apply(
            &mut document,
            &[
                insert(None, grid),
                insert(Some(0), item),
                insert(Some(1), sized(75.0, 50.0)),
                insert(Some(0), below),
            ],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!((rects[3].2, rects[1].2), (column, width), "{minimum:?}");
    }
}

/// Items locked to a row go past the columns' end when their row is taken there, and the implicit grid grows with
/// them (CSS Grid 1 §8.5 step 2; Chromium's `GridPlacement::PlaceNonAutoGridItems` and
/// `PlaceGridItemsLockedToMajorAxis`): rows `1 / span 2`, `2 / span 2` and `1 / span 3` without columns are in
/// columns 1, 2 and 3 (WPT `placement/grid-auto-placement-definite-span-001`), the third not over the second.
#[test]
fn items_locked_to_rows_grow_the_columns() {
    for against_items in [false, true] {
        crate::flex::pass::PLACE_AGAINST_ITEMS.with(|force| force.set(against_items));
        let (mut document, _) = document();
        let mut text = String::new();
        let grid = grid_container(
            &mut text,
            400.0,
            (0.0, 0.0),
            &[(grid_part::AUTO_ROWS, "50px"), (grid_part::AUTO_COLUMNS, "100px")],
        );
        let rows = |start: i32, count: u32| {
            let mut item = grid_item(0.0, AUTO, (line(start), span(count)));
            item.layout.height = Length::Auto;
            item
        };
        let ids = apply(
            &mut document,
            &[
                insert(None, grid),
                insert(Some(0), rows(1, 2)),
                insert(Some(0), rows(2, 2)),
                insert(Some(0), rows(1, 3)),
                insert(Some(0), stretched()),
                insert(Some(0), stretched()),
            ],
            &text,
        );
        crate::flex::pass::PLACE_AGAINST_ITEMS.with(|force| force.set(false));
        assert_eq!(
            rects_of(&document, &ids)[1..],
            [
                (0.0, 0.0, 100.0, 100.0),
                (100.0, 50.0, 100.0, 100.0),
                (200.0, 0.0, 100.0, 150.0),
                (100.0, 0.0, 100.0, 50.0),
                (0.0, 100.0, 100.0, 50.0)
            ],
            "against items: {against_items}"
        );
    }
}

/// Under a min-content constraint an item across a flexible track and another gives the flexible track nothing
/// (CSS Grid 1 §6.6: its automatic minimum is zero; Chromium's `ContributionSizeForGridItem` keeps that minimum
/// whatever the constraint, and `ExpandFlexibleTracks` uses a fraction of zero): a `min-content` grid of `1fr 30px`
/// around an item 300 wide across both is 30 wide (WPT `grid-flex-spanning-items-001`).
#[test]
fn a_min_content_grid_ignores_items_across_flexible_tracks() {
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        0.0,
        (0.0, 0.0),
        &[(grid_part::TEMPLATE_COLUMNS, "1fr 30px")],
    );
    grid.layout.width = Length::MinContent;
    let mut item = grid_item(0.0, (line(1), span(2)), AUTO);
    item.layout.height = Length::Auto;
    item.layout.display = Display::Block;
    let ids = apply(
        &mut document,
        &[
            insert(None, sized(500.0, 300.0)),
            insert(Some(0), grid),
            insert(Some(1), item),
            insert(Some(2), sized(300.0, 50.0)),
        ],
        &text,
    );
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 30.0, 50.0));
}

/// A grid under size containment with a `contain-intrinsic-size` height sizes its rows in that height, as if it were
/// its own (CSS Contain 2 §3.1; Chromium's `GridLayoutAlgorithm` constructor and
/// `ComputeIntrinsicBlockSizeIgnoringChildren`): `1fr 2fr` rows with a gap of 5 in a height of 80 are 25 and 50, the
/// items at `height: 100%` with them (WPT css-sizing `contain-intrinsic-size/contain-intrinsic-size-023`).
#[test]
fn a_size_contained_grid_sizes_its_rows_in_its_intrinsic_height() {
    use crate::flex::contain;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut grid = grid_container(
        &mut text,
        100.0,
        (0.0, 5.0),
        &[
            (grid_part::TEMPLATE_COLUMNS, "100px"),
            (grid_part::TEMPLATE_ROWS, "1fr 2fr"),
        ],
    );
    grid.layout.contain = contain::SIZE;
    grid.layout.contain_intrinsic_height = Length::Points(80.0);
    let mut item = stretched();
    item.layout.height = Length::Percent(100.0);
    let ids = apply(
        &mut document,
        &[insert(None, grid), insert(Some(0), item), insert(Some(0), item)],
        &text,
    );
    assert_eq!(
        rects_of(&document, &ids),
        [(0.0, 0.0, 100.0, 80.0), (0.0, 0.0, 100.0, 25.0), (0.0, 30.0, 100.0, 50.0)]
    );
}
