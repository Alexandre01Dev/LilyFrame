//! Inline boxes that go over several lines: their background on each.

use super::*;
use crate::flex::VerticalAlign;
use crate::retained::Strut;

/// A block `width` wide whose lines are in `font`.
fn block(width: f64, font: u32) -> Style {
    let mut block = sized(width, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: SET });
    block
}

fn inline_box(font: u32) -> Style {
    let mut boxed = inline_level(Style::default());
    boxed.strut = Some(Strut { font, style: SET });
    boxed
}

/// A box raised by its `vertical-align` is raised on each of its lines: its background is around its own text on all of
/// them, not around the line's baseline on those it goes on from (Chromium 152: `<sup>` over two lines, both 5.4 px up).
#[test]
fn a_raised_inline_box_has_its_background_around_its_text_on_each_line() {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut raised = inline_box(font);
    raised.rgba = 0xff00_00ff;
    raised.layout.vertical_align = VerticalAlign::Super;
    let leaf = |text: &mut String, string: &str| inline_level(text_leaf(Style::default(), font, text, string));
    let ids = apply(
        &mut document,
        &[
            insert(None, block(64.0, font)),
            insert(Some(0), leaf(&mut text, "ab cd ")),
            insert(Some(0), raised),
            insert(Some(2), leaf(&mut text, "ef gh ij kl mn")),
        ],
        &text,
    );
    let list = document.display_list();
    let fills: Vec<(f64, f64)> = list.commands.iter().filter_map(|command| match *command {
        PaintCommand::Fill { node, rect, .. } if node == ids[2] => Some((rect.y, rect.height)),
        _ => None,
    }).collect();
    let texts: Vec<(f64, f64)> = list.commands.iter().filter_map(|command| match *command {
        PaintCommand::Text { node, baseline, .. } if node == ids[3] => Some((baseline - 12.0, 16.0)),
        _ => None,
    }).collect();
    assert_eq!(texts.len(), 3, "{texts:?}");
    assert_eq!(fills, texts);
}
