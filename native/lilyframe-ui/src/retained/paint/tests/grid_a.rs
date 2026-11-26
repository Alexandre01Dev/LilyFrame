//! Positioned boxes in grids against Edge 158 (WPT css-grid, the abspos and positioned-items pages).

use super::*;
use crate::flex::{GridLine, Justify, JustifyAlign, Position, WritingMode};
use crate::retained::grid_part;

/// A `vertical-rl` grid that is not positioned keeps its absolute children in its own frame, but is not their
/// containing block: at its static position, such a child is aligned in the grid's content box, whatever its lines
/// (CSS Grid 1 §9.2; Chromium's `GridLayoutAlgorithm::PlaceOutOfFlowItems` takes the area only when the grid is the
/// absolute container). Boxes from Edge 158, WPT `abspos/grid-abspos-staticpos-align-self-vertWM-last-baseline-003`
/// and `grid-abspos-staticpos-justify-self-vertWM-003`: a 30 by 22 grid, padding 2 and 1, border 1, rows 2, 20 and 2
/// from the right, columns 3, 14 and 3 down, a 6 by 8 child at lines 2 / 3 both ways. `align-self: last baseline` is
/// at the content box's left (the block end), `justify-self: end` at its bottom; a positioned grid keeps the area.
#[test]
fn a_static_vertical_grid_aligns_its_absolute_child_in_its_content_box() {
    let lay = |position: Position, align: Align, justify: Justify| {
        let (mut document, _) = document();
        let mut text = String::new();
        let mut root = sized(300.0, 300.0);
        root.layout.display = Display::Block;
        let mut grid = grid_container(
            &mut text,
            30.0,
            (0.0, 0.0),
            &[(grid_part::TEMPLATE_ROWS, "2px 20px 2px"), (grid_part::TEMPLATE_COLUMNS, "3px 14px 3px")],
        );
        grid.layout.position = position;
        grid.layout.writing_mode = WritingMode::VerticalRl;
        grid.layout.box_sizing = BoxSizing::ContentBox;
        grid.layout.height = Length::Points(22.0);
        grid.layout.align_items = Align::Normal;
        grid.layout.padding = EdgeLengths {
            left: Length::Points(1.0),
            top: Length::Points(2.0),
            right: Length::Points(1.0),
            bottom: Length::Points(2.0),
        };
        grid.layout.border = edges(1.0);
        let line = |number| GridLine::Line { number, named: false };
        let mut child = sized(6.0, 8.0);
        child.layout.display = Display::Block;
        child.layout.position = Position::Absolute;
        child.layout.writing_mode = WritingMode::VerticalRl;
        child.layout.align_self = align;
        child.layout.justify_self = JustifyAlign { value: justify, safe: false };
        (child.layout.grid.column_start, child.layout.grid.column_end) = (line(2), line(3));
        (child.layout.grid.row_start, child.layout.grid.row_end) = (line(2), line(3));
        let ids = apply(
            &mut document,
            &[insert(None, root), insert(Some(0), grid), insert(Some(1), child)],
            &text,
        );
        let rects = rects_of(&document, &ids);
        assert_eq!(rects[1], (0.0, 0.0, 34.0, 28.0));
        rects[2]
    };
    assert_eq!(lay(Position::Static, Align::LastBaseline, Justify::Auto), (2.0, 3.0, 6.0, 8.0));
    assert_eq!(lay(Position::Static, Align::Auto, Justify::Auto), (26.0, 3.0, 6.0, 8.0));
    assert_eq!(lay(Position::Static, Align::Auto, Justify::End), (26.0, 17.0, 6.0, 8.0));
    assert_eq!(lay(Position::Static, Align::Center, Justify::Center), (14.0, 10.0, 6.0, 8.0));
    // Positioned, the grid is the containing block: the area its lines name, 20 by 14 at 10, 6.
    assert_eq!(lay(Position::Relative, Align::LastBaseline, Justify::Auto), (10.0, 6.0, 6.0, 8.0));
    assert_eq!(lay(Position::Relative, Align::Auto, Justify::End), (24.0, 12.0, 6.0, 8.0));
}
