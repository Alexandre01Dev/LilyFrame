//! Boxes that each cross the direction of the one they are in (CSS Writing Modes 3), one in the other.

use super::*;
use crate::flex::{Display, WritingMode};

/// With a padding in percent, they are laid out a number of times with their number: what is found of each is kept. (The layout of such
/// a box was of no key, its percentages being of a size that none held, and each level laid out again all that it holds.)
#[test]
fn a_nest_of_crossing_boxes_is_laid_out_in_time_with_its_depth() {
    for display in [Display::Grid, Display::Flex, Display::Block] {
        let found = |depth: usize| {
            let (mut document, font) = document();
            let mut text = String::new();
            let mut page = sized(240.0, 300.0);
            page.layout.display = Display::Block;
            let mut operations = vec![insert(None, page)];
            for at in 0..depth {
                let mut style = Style::default();
                style.layout.display = display;
                style.layout.writing_mode = [WritingMode::VerticalRl, WritingMode::HorizontalTb][at % 2];
                (style.layout.padding.left, style.layout.padding.top) = (Length::Percent(3.0), Length::Percent(2.0));
                operations.push(insert(Some(at), style));
            }
            operations.push(insert(Some(depth), text_leaf(Style::default(), font, &mut text, "ab cd ef")));
            let before = crate::flex::pass::FOUND.get();
            apply(&mut document, &operations, &text);
            crate::flex::pass::FOUND.get() - before
        };
        // (As their square, about: eight times is a cube. Twice and more a level would be sixteen.)
        let (four, eight) = (found(4), found(8));
        assert!(eight < four * 8, "{display:?}: {four} layouts for 4 boxes, {eight} for 8");
    }
}
