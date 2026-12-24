//! What a line broken at a soft hyphen ends with (`hyphenate-character`, CSS Text 4 §6.3.1): as wide as its letters with no
//! letter spacing, counted where the line breaks and in the least width, as Chromium 152 has it (20 cases probed).

use super::*;
use crate::text::Hyphen;

/// The lines (x, width) and the letters drawn of `words` in a block `width` wide, set with `hyphen` and `letter_spacing`.
fn drawn(words: &str, hyphen: &str, letter_spacing: f64, width: Length, rtl: bool) -> (Vec<(f64, f64)>, String) {
    let glyphs: Vec<(u32, f64)> = "-/=".chars().chain('a'..='z').chain('א'..='ת').map(|character| (character as u32, 8.0)).collect();
    let mut document = UiDocument::new().unwrap();
    let font = document.add_font(font_of(&glyphs)).unwrap();
    let mut text = String::new();
    let mut root = sized(200.0, 0.0);
    root.layout.display = Display::Block;
    root.layout.height = Length::Auto;
    let mut block = sized(0.0, 0.0);
    block.layout.display = Display::Block;
    (block.layout.width, block.layout.height) = (width, Length::Auto);
    let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, words));
    let style = &mut leaf.text.as_mut().unwrap().style;
    (style.hyphen, style.letter_spacing) = (Hyphen::of(hyphen), letter_spacing);
    if rtl {
        (block.layout.text_direction, leaf.layout.text_direction) = (crate::flex::Direction::Rtl, crate::flex::Direction::Rtl);
    }
    apply(&mut document, &[insert(None, root), insert(Some(0), block), insert(Some(1), leaf)], &text);
    let list = document.display_list();
    let lines = list.commands.iter().filter_map(|command| match *command { PaintCommand::Text { line, .. } => Some((line.x, line.width)), _ => None }).collect();
    (lines, list.glyphs.iter().map(|glyph| glyph.character).filter(|&character| character != '\u{ad}').collect())
}

#[test]
fn a_line_broken_at_a_soft_hyphen_ends_with_its_string() {
    let ltr = |words, hyphen, spacing, width| drawn(words, hyphen, spacing, Length::Points(width), false);
    // "ab" (16) and its string on the first line when they fit, "cd" on the next.
    assert_eq!(ltr("ab\u{ad}cd", "-", 0.0, 30.0), (vec![(0.0, 24.0), (0.0, 16.0)], "ab-cd".into()));
    assert_eq!(ltr("ab\u{ad}cd", "/-", 0.0, 32.0 - 0.5), (vec![(0.0, 32.0), (0.0, 16.0)], "ab/-cd".into()));
    assert_eq!(ltr("ab\u{ad}cd", "", 0.0, 30.0), (vec![(0.0, 16.0), (0.0, 16.0)], "abcd".into()));
    // Its width decides which soft hyphen a line breaks at: "abcd" and two letters are 48, and one 40.
    assert_eq!(ltr("ab\u{ad}cd\u{ad}ef", "=", 0.0, 44.0).1, "abcd=ef");
    assert_eq!(ltr("ab\u{ad}cd\u{ad}ef", "==", 0.0, 44.0).1, "ab==cdef");
    // A string wider than the line goes past its end.
    assert_eq!(ltr("ab\u{ad}cd", "====", 0.0, 30.0), (vec![(0.0, 48.0), (0.0, 16.0)], "ab====cd".into()));
    // Letters' spacing (4 after each of "ab") is not the string's.
    assert_eq!(ltr("ab\u{ad}cd", "/-", 4.0, 45.0).0[0], (0.0, 40.0));
}

#[test]
fn a_string_on_a_right_to_left_line_is_on_its_left() {
    let (lines, letters) = drawn("אב\u{ad}גד", "/-", 0.0, Length::Points(31.5), true);
    assert_eq!((lines[0], lines[1]), ((31.5 - 32.0, 32.0), (31.5 - 16.0, 16.0)));
    // (Set in the line's direction, as the text's own characters are.)
    assert_eq!(letters, "-/באדג");
}

/// The least width of a text is its widest part with its string (`abc` and `/-/` in 20 px Arial: 50.047 in Chromium 152).
#[test]
fn the_least_width_counts_the_string() {
    for (hyphen, width) in [("", 32.0), ("-", 40.0), ("/-/", 56.0)] {
        let (lines, _) = drawn("abcd\u{ad}efgh", hyphen, 0.0, Length::MinContent, false);
        assert_eq!(lines[0].1, width, "{hyphen}");
        assert_eq!(lines.len(), 2);
    }
}
