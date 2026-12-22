//! Text in a vertical writing mode (CSS Writing Modes 3 §7.1): its run is set in the container's own frame, lines as
//! long as the content box is high, then each line is turned onto the page, its glyphs sideways with their tops to the
//! line's over side.

use super::*;
use crate::flex::WritingMode;
use crate::retained::Strut;

/// A `mode` block `height` high and 100 wide at (10, 20), holding "ab cd ef" (the test font: letters 8, the space 4,
/// ascent 12 and descent 4 in a line 18 high, its baseline 13 down).
fn vertical(mode: WritingMode, height: f64) -> UiDocument {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(400.0, 400.0);
    root.layout.padding = padding(Length::Points(0.0));
    let mut block = sized(100.0, height);
    block.layout.display = Display::Block;
    block.layout.margin = EdgeLengths {
        left: Length::Points(10.0),
        top: Length::Points(20.0),
        right: Length::Points(0.0),
        bottom: Length::Points(0.0),
    };
    block.layout.writing_mode = mode;
    block.strut = Some(Strut { font, style: SET });
    let leaf = inline_level(text_leaf(Style::default(), font, &mut text, "ab cd ef"));
    apply(&mut document, &[insert(None, root), insert(Some(0), block), insert(Some(1), leaf)], &text);
    document
}

/// Each line of text the list draws, with the matrix it is drawn through: (matrix, line, baseline).
fn turned_lines(list: &DisplayList) -> Vec<([f64; 6], PaintRect, f64)> {
    let mut lines = Vec::new();
    let mut matrix = None;
    for command in &list.commands {
        match *command {
            PaintCommand::PushTransform { matrix: pushed, .. } => matrix = Some(pushed),
            PaintCommand::PopTransform { .. } => matrix = None,
            PaintCommand::Text { line, baseline, .. } => {
                lines.push((matrix.expect("a turned line is drawn through its matrix"), line, baseline))
            }
            _ => {}
        }
    }
    lines
}

fn glyph_xs(list: &DisplayList) -> Vec<f64> {
    list.glyphs.iter().map(|glyph| glyph.x).collect()
}

/// `vertical-rl`: the line runs down from the content box's top right, its glyphs' tops to the right. Its baseline
/// is 13 from the run's top, so 110 - 13 = 97 on the page, and the glyphs reach from 93 to 109: the leaf's box.
#[test]
fn a_vertical_rl_line_is_turned_clockwise_from_the_top_right() {
    for mode in [WritingMode::VerticalRl, WritingMode::SidewaysRl] {
        let document = vertical(mode, 200.0);
        let list = document.display_list();
        assert_eq!(
            turned_lines(&list),
            vec![([0.0, 1.0, -1.0, 0.0, 110.0, 20.0], rect(0.0, 0.0, 56.0, 18.0), 13.0)],
            "{mode:?}"
        );
        assert_eq!(glyph_xs(&list), vec![0.0, 8.0, 20.0, 28.0, 40.0, 48.0], "{mode:?}");
    }
}

/// `vertical-lr`: the first line on the left, its glyphs' tops still to the right: turned in its own place, its
/// baseline at 10 + 18 - 13 = 15 and the glyphs from 11 to 27.
#[test]
fn a_vertical_lr_line_is_turned_in_its_own_place() {
    let document = vertical(WritingMode::VerticalLr, 200.0);
    let list = document.display_list();
    assert_eq!(
        turned_lines(&list),
        vec![([0.0, 1.0, -1.0, 0.0, 28.0, 20.0], rect(0.0, 0.0, 56.0, 18.0), 13.0)]
    );
}

/// `sideways-lr`: the line runs up from the content box's bottom left, its glyphs' tops to the left: its baseline at
/// 10 + 13 = 23, the glyphs from 11 to 27.
#[test]
fn a_sideways_lr_line_is_turned_anticlockwise_from_the_bottom_left() {
    let document = vertical(WritingMode::SidewaysLr, 200.0);
    let list = document.display_list();
    assert_eq!(
        turned_lines(&list),
        vec![([0.0, -1.0, 1.0, 0.0, 10.0, 220.0], rect(0.0, 0.0, 56.0, 18.0), 13.0)]
    );
}

/// Lines 40 long break "ab cd" from "ef". `vertical-rl` stacks the second leftwards through the same matrix (its
/// baseline 31 at 110 - 31 = 79); `vertical-lr` stacks it rightwards, turned about its own middle (27 from the run's
/// top): its baseline at 10 + 2 * 27 - 31 = 33, the glyphs from 29 to 45 in the line from 28 to 46.
#[test]
fn vertical_lines_stack_across_the_block() {
    let document = vertical(WritingMode::VerticalRl, 40.0);
    assert_eq!(
        turned_lines(&document.display_list()),
        vec![
            ([0.0, 1.0, -1.0, 0.0, 110.0, 20.0], rect(0.0, 0.0, 36.0, 18.0), 13.0),
            ([0.0, 1.0, -1.0, 0.0, 110.0, 20.0], rect(0.0, 18.0, 16.0, 18.0), 31.0),
        ]
    );
    let document = vertical(WritingMode::VerticalLr, 40.0);
    assert_eq!(
        turned_lines(&document.display_list()),
        vec![
            ([0.0, 1.0, -1.0, 0.0, 28.0, 20.0], rect(0.0, 0.0, 36.0, 18.0), 13.0),
            ([0.0, 1.0, -1.0, 0.0, 64.0, 20.0], rect(0.0, 18.0, 16.0, 18.0), 31.0),
        ]
    );
}

/// A horizontal block's lines are drawn where they are laid out, through no matrix.
#[test]
fn a_horizontal_line_is_not_turned() {
    let document = vertical(WritingMode::HorizontalTb, 200.0);
    let list = document.display_list();
    assert!(!list.commands.iter().any(|command| matches!(command, PaintCommand::PushTransform { .. })));
    assert_eq!(glyph_xs(&list), vec![10.0, 18.0, 30.0, 38.0, 50.0, 58.0]);
}

/// A vertical flex or grid container aligns its items on the central baseline, `text-orientation: sideways` on the
/// alphabetic one (CSS Writing Modes 3 §4.2, Chromium 152): a line of text 18 across, its baseline 9 (13 with
/// `sideways`) from its over side, beside an empty box 30 across, whose baseline is its middle, or its line-under edge.
#[test]
fn a_vertical_line_of_boxes_is_aligned_on_the_central_baseline() {
    use crate::flex::Position;
    use crate::text::TextOrientation;
    for (mode, orientation, expected) in [
        (WritingMode::VerticalRl, TextOrientation::Mixed, [76.0, 70.0]),
        (WritingMode::VerticalRl, TextOrientation::Sideways, [65.0, 70.0]),
        (WritingMode::VerticalLr, TextOrientation::Mixed, [6.0, 0.0]),
        (WritingMode::VerticalLr, TextOrientation::Sideways, [0.0, 5.0]),
    ] {
        for display in [Display::Flex, Display::Grid] {
            let (mut document, font) = document();
            let mut text = String::new();
            let set = TextStyle { orientation, ..SET };
            let part = |display: Display, size: (f64, f64)| {
                let mut style = sized(size.0, size.1);
                (style.layout.display, style.layout.position, style.layout.writing_mode) = (display, Position::Static, mode);
                style.strut = Some(Strut { font, style: set });
                style
            };
            let mut container = part(display, (100.0, 200.0));
            container.layout.align_items = Align::Baseline;
            let mut line = part(Display::Block, (0.0, 0.0));
            (line.layout.width, line.layout.height) = (Length::Auto, Length::Points(50.0));
            let mut word = inline_level(text_leaf(Style::default(), font, &mut text, "ab"));
            if let Some(text) = &mut word.text {
                text.style = set;
            }
            let mut other = part(Display::Block, (30.0, 50.0));
            if display == Display::Grid {
                // Two columns, one under the other: one row.
                let at = |number: i32| crate::flex::GridLine::Line { number, named: false };
                (line.layout.grid.column_start, other.layout.grid.column_start) = (at(1), at(2));
                (line.layout.grid.row_start, other.layout.grid.row_start) = (at(1), at(1));
            }
            let ids = apply(&mut document, &[insert(None, container), insert(Some(0), line), insert(Some(1), word), insert(Some(0), other)], &text);
            let rects = rects_of(&document, &ids);
            assert_eq!([rects[1].0, rects[3].0], expected, "{mode:?} {orientation:?} {display:?}");
        }
    }
}
