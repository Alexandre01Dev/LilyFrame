//! `text-fit` (CSS Text 5): a container's lines are broken at the text's own size, then the text grows or shrinks until
//! they fill their room.

use super::*;
use crate::retained::Strut;
use crate::text::{FitLines, FitScale, TextFit, WhiteSpace};

const GROW: TextFit = TextFit { scale: FitScale::Grow, ..TextFit::NONE };

/// A block `width` wide that fits `text` (the test font: letters 8, the space 4, ascent 12 and descent 4 in a line 18 high,
/// its baseline 13 down, at 16 px) as `fit` says, its text set as `set` changes it; its lines are pieces of `boxes` inline
/// boxes, one in another.
fn fitted(width: f64, text: &str, fit: TextFit, boxes: usize, set: impl Fn(&mut TextStyle)) -> UiDocument {
    let (mut document, font) = document();
    let mut bytes = String::new();
    let mut root = sized(400.0, 400.0);
    root.layout.display = Display::Block;
    root.layout.padding = padding(Length::Points(0.0));
    let mut style = SET;
    set(&mut style);
    let mut block = sized(width, 0.0);
    block.layout.display = Display::Block;
    block.layout.height = Length::Auto;
    block.strut = Some(Strut { font, style: TextStyle { fit, ..style } });
    let mut operations = vec![insert(None, root), insert(Some(0), block)];
    for at in 0..boxes {
        let mut boxed = inline_level(Style::default());
        boxed.layout.display = Display::Block;
        boxed.strut = Some(Strut { font, style });
        operations.push(insert(Some(at + 1), boxed));
    }
    let mut leaf = inline_level(text_leaf(Style::default(), font, &mut bytes, text));
    leaf.text.as_mut().unwrap().style = style;
    operations.push(insert(Some(boxes + 1), leaf));
    apply(&mut document, &operations, &bytes);
    document
}

/// The lines drawn: font size, left, top, width and height.
fn lines(document: &UiDocument) -> Vec<[f64; 5]> {
    let list = document.display_list();
    let texts = list.commands.iter().filter_map(|command| match *command {
        PaintCommand::Text { line, font_size, .. } => Some([font_size, line.x, line.y, line.width, line.height]),
        _ => None,
    });
    texts.collect()
}

fn xs(document: &UiDocument) -> Vec<f64> {
    document.display_list().glyphs.iter().map(|glyph| glyph.x).collect()
}

fn pre(style: &mut TextStyle) {
    style.white_space = WhiteSpace::Pre;
}

fn placed(document: &UiDocument, slot: u32) -> crate::retained::Rect {
    document.slots[slot as usize].node.unwrap().rect.unwrap()
}

fn height(document: &UiDocument) -> f64 {
    placed(document, 1).height
}

#[test]
fn a_line_grows_to_its_room_and_its_block_with_it() {
    let document = fitted(112.0, "ab cd ef", GROW, 0, |_| {});
    assert_eq!(lines(&document), [[32.0, 0.0, 0.0, 112.0, 36.0]]);
    assert_eq!(xs(&document), [0.0, 16.0, 40.0, 56.0, 80.0, 96.0]);
    assert_eq!(height(&document), 36.0);
    // The text's box is as wide and as high as its letters.
    let text = placed(&document, 2);
    assert_eq!((text.x, text.width, text.height), (0.0, 112.0, 32.0));
    // One that is wide enough, or that may only shrink, stays.
    for (width, fit) in [(56.0, GROW), (40.0, TextFit { limit: 1.5, ..GROW }), (112.0, TextFit { scale: FitScale::Shrink, ..GROW })] {
        let document = fitted(width, "ab cd ef", fit, 0, |style| style.white_space = WhiteSpace::NoWrap);
        assert_eq!(lines(&document), [[16.0, 0.0, 0.0, 56.0, 18.0]], "{width}");
    }
}

#[test]
fn lines_are_scaled_alike_or_each_by_itself() {
    let of = |lines: FitLines| TextFit { lines, ..GROW };
    // As the longest allows.
    let document = fitted(112.0, "abcd\nab", GROW, 0, pre);
    assert_eq!(lines(&document), [[56.0, 0.0, 0.0, 112.0, 63.0], [56.0, 0.0, 63.0, 56.0, 63.0]]);
    assert_eq!(height(&document), 126.0);
    let document = fitted(112.0, "abcd\nab", of(FitLines::PerLineAll), 0, pre);
    assert_eq!(lines(&document), [[56.0, 0.0, 0.0, 112.0, 63.0], [112.0, 0.0, 63.0, 112.0, 126.0]]);
    // Neither one a forced break ends nor the last.
    let document = fitted(112.0, "abcd\nab", of(FitLines::PerLine), 0, pre);
    assert_eq!(lines(&document), [[16.0, 0.0, 0.0, 32.0, 18.0], [16.0, 0.0, 18.0, 16.0, 18.0]]);
    // Broken at its own size: "ab cd" is 36 of 72, "ef" the last.
    let document = fitted(45.0, "ab cd ef", of(FitLines::PerLine), 0, |_| {});
    assert_eq!(lines(&document), [[20.0, 0.0, 0.0, 45.0, 22.5], [16.0, 0.0, 22.5, 16.0, 18.0]]);
    // A blank line says nothing of the scale, and has it.
    let document = fitted(112.0, "abcd\n\nab", GROW, 0, pre);
    assert_eq!(lines(&document).iter().map(|line| (line[0], line[3])).collect::<Vec<_>>(), [(56.0, 112.0), (56.0, 0.0), (56.0, 56.0)]);
    assert_eq!(height(&document), 189.0);
}

#[test]
fn it_goes_no_further_than_its_limit() {
    let shrink = TextFit { scale: FitScale::Shrink, lines: FitLines::PerLineAll, ..TextFit::NONE };
    let nowrap = |style: &mut TextStyle| style.white_space = WhiteSpace::NoWrap;
    assert_eq!(lines(&fitted(28.0, "ab cd ef", shrink, 0, nowrap)), [[8.0, 0.0, 0.0, 28.0, 9.0]]);
    assert_eq!(lines(&fitted(28.0, "ab cd ef", TextFit { limit: 0.75, ..shrink }, 0, nowrap)), [[12.0, 0.0, 0.0, 42.0, 13.5]]);
    assert_eq!(lines(&fitted(224.0, "ab cd ef", TextFit { limit: 1.5, ..GROW }, 0, nowrap)), [[24.0, 0.0, 0.0, 84.0, 27.0]]);
}

#[test]
fn a_spacing_that_is_a_length_is_not_scaled() {
    // 16 of letters and 8 of spacing in 40: twice as large.
    let document = fitted(40.0, "ab", GROW, 0, |style| style.letter_spacing = 4.0);
    assert_eq!((lines(&document)[0][0], xs(&document)), (32.0, vec![0.0, 20.0]));
    // A percentage is: 24 in 48.
    let document = fitted(48.0, "ab", GROW, 0, |style| {
        style.letter_spacing = 4.0;
        style.fit.letters = true;
    });
    assert_eq!((lines(&document)[0][0], xs(&document)), (32.0, vec![0.0, 24.0]));
    let document = fitted(50.0, "a b", GROW, 0, |style| style.word_spacing = 10.0);
    assert_eq!((lines(&document)[0][0], xs(&document)), (32.0, vec![0.0, 34.0]));
}

#[test]
fn a_line_height_that_is_a_length_stays() {
    use crate::text::LineHeight;
    let fixed = fitted(112.0, "ab cd ef", GROW, 0, |style| style.line_height = LineHeight::Length(20.0));
    assert_eq!(height(&fixed), 20.0);
    let number = fitted(112.0, "ab cd ef", GROW, 0, |style| style.line_height = LineHeight::Number(1.5));
    assert_eq!(height(&number), 48.0);
}

#[test]
fn inline_boxes_are_as_high_as_their_text() {
    for boxes in 1..4 {
        let document = fitted(112.0, "ab cd ef", GROW, boxes, |_| {});
        assert_eq!(lines(&document), [[32.0, 0.0, 0.0, 112.0, 36.0]], "{boxes}");
        for at in 0..boxes {
            let rect = placed(&document, at as u32 + 2);
            assert_eq!((rect.width, rect.height), (112.0, 32.0), "{at} of {boxes}");
        }
    }
}

#[test]
fn the_width_of_the_content_is_its_own_size_s() {
    // (Shrunk to fit, a block has the room its text takes: nothing to grow into.)
    let (mut document, font) = document();
    let mut bytes = String::new();
    let mut root = sized(400.0, 400.0);
    root.layout.display = Display::Block;
    let mut block = Style::default();
    block.layout.display = Display::Block;
    block.layout.float = crate::flex::Float::Left;
    block.strut = Some(Strut { font, style: TextStyle { fit: GROW, ..SET } });
    let leaf = inline_level(text_leaf(Style::default(), font, &mut bytes, "ab cd ef"));
    apply(&mut document, &[insert(None, root), insert(Some(0), block), insert(Some(1), leaf)], &bytes);
    assert_eq!(placed(&document, 1).width, 56.0);
    assert_eq!(lines(&document)[0][0], 16.0);
}
