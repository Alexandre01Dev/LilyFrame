//! `text-wrap-style` beside floats (CSS Text 4 §6.2.1): the lines are chosen together, each with the room of its own
//! place. The rules are Chromium 152's: every row of this test was laid out by it, in a font of the same widths.

use super::*;
use crate::flex::Float;
use crate::retained::Strut;
use crate::text::WrapStyle;

/// A float before the text: its side, width, height, and whether it clears those before it.
type Before = (Float, f64, f64, bool);

const LEFT: Float = Float::Left;
const RIGHT: Float = Float::Right;

/// A block `width` wide of floats, then of words of so many letters (8 wide, the space 4, the lines 18 high), `among` a
/// place in them for a float: its elements, and how many words each line holds. The words are drawn where they are laid
/// out: the painter chooses the lines again, from the rooms the layout had.
fn broken(width: f64, floats: &[Before], words: &[usize], among: Option<usize>, wrap_style: WrapStyle) -> Vec<usize> {
    let (mut document, font) = document();
    let mut bytes = String::new();
    let mut style = SET;
    style.wrap.style = wrap_style;
    let mut root = sized(width, 0.0);
    root.layout.display = Display::Block;
    root.layout.height = Length::Auto;
    root.strut = Some(Strut { font, style });
    let mut operations = vec![insert(None, root)];
    let float = |(side, width, height, below): Before| {
        let mut float = sized(width, height);
        float.layout.display = Display::Block;
        float.layout.float = side;
        if below {
            float.layout.clear = crate::flex::Clear::Both;
        }
        insert(Some(0), float)
    };
    operations.extend(floats.iter().map(|&before| float(before)));
    let mut placed = Vec::new();
    for (at, &letters) in words.iter().enumerate() {
        if among == Some(at) {
            operations.push(float((LEFT, 40.0, 18.0, false)));
        }
        let mut leaf = inline_level(text_leaf(Style::default(), font, &mut bytes, &format!("{} ", "a".repeat(letters))));
        leaf.text.as_mut().unwrap().style = style;
        placed.push(operations.len());
        operations.push(insert(Some(0), leaf));
    }
    let ids = apply(&mut document, &operations, &bytes);
    let rects = rects_of(&document, &ids);
    let mut lines: Vec<(f64, usize)> = Vec::new();
    for &word in &placed {
        match lines.last_mut() {
            Some((top, count)) if *top == rects[word].1 => *count += 1,
            _ => lines.push((rects[word].1, 1)),
        }
    }
    let drawn = document.display_list().glyphs.iter().map(|glyph| glyph.x).collect::<Vec<_>>();
    let mut at = 0;
    for (&word, &letters) in placed.iter().zip(words) {
        assert_eq!(drawn[at], rects[word].0, "a word of {letters} letters");
        at += letters;
    }
    lines.into_iter().map(|line| line.1).collect()
}

/// The lines of the three styles: auto, balance and pretty.
fn styles(width: f64, floats: &[Before], words: &[usize], among: Option<usize>) -> [Vec<usize>; 3] {
    [WrapStyle::Auto, WrapStyle::Balance, WrapStyle::Pretty].map(|style| broken(width, floats, words, among, style))
}

fn check(name: &str, width: f64, floats: &[Before], words: &[usize], lines: [&[usize]; 3]) {
    assert_eq!(styles(width, floats, words, None), lines, "{name}");
}

#[test]
fn a_float_beside_no_line_leaves_them_chosen_as_without_it() {
    check("no float", 176.0, &[], &[4; 7], [&[5, 2], &[4, 3], &[5, 2]]);
    check("a float of no height", 176.0, &[(LEFT, 40.0, 0.0, false)], &[4; 7], [&[5, 2], &[4, 3], &[5, 2]]);
}

#[test]
fn lines_are_chosen_with_the_room_of_their_own_place() {
    // One line beside a float 72 wide: 104 for it, 176 for the others.
    for side in [LEFT, RIGHT] {
        check("a line", 176.0, &[(side, 72.0, 18.0, false)], &[4; 9], [&[3, 5, 1], &[2, 4, 3], &[3, 4, 2]]);
    }
    // Two of them: it ends within the second.
    let float = [(LEFT, 72.0, 20.0, false)];
    check("two lines, full ones", 176.0, &float, &[4; 11], [&[3, 3, 5], &[3, 3, 5], &[3, 3, 5]]);
    check("two lines", 176.0, &float, &[4; 12], [&[3, 3, 5, 1], &[2, 2, 4, 4], &[3, 3, 4, 2]]);
    // More than six lines are not balanced.
    let float = [(LEFT, 144.0, 90.0, false)];
    check("seven lines", 176.0, &float, &[4; 11], [&[1, 1, 1, 1, 1, 5, 1], &[1, 1, 1, 1, 1, 5, 1], &[1, 1, 1, 1, 1, 4, 2]]);
}

#[test]
fn floats_that_leave_one_room_are_one() {
    let sides = [(LEFT, 36.0, 18.0, false), (RIGHT, 36.0, 18.0, false)];
    check("both sides, as high", 176.0, &sides, &[4; 9], [&[3, 5, 1], &[2, 4, 3], &[3, 4, 2]]);
    let covered = [(LEFT, 36.0, 18.0, false), (LEFT, 36.0, 36.0, false)];
    check("the furthest is the higher", 176.0, &covered, &[4; 9], [&[3, 3, 3], &[3, 2, 4], &[3, 3, 3]]);
    let stacked = [(RIGHT, 72.0, 20.0, false), (RIGHT, 72.0, 34.0, true)];
    check("as wide, one under the other", 176.0, &stacked, &[4; 16], [&[3, 3, 3, 5, 2], &[3, 3, 2, 4, 4], &[3, 3, 3, 5, 2]]);
    let low = [(LEFT, 36.0, 10.0, false), (LEFT, 72.0, 8.0, true)];
    check("the second starts in the first line", 176.0, &low, &[4; 9], [&[3, 5, 1], &[2, 4, 3], &[3, 4, 2]]);
}

#[test]
fn a_room_that_changes_twice_leaves_the_lines_full_and_pretty_waits_for_the_last_change() {
    let uneven = [(LEFT, 36.0, 18.0, false), (RIGHT, 36.0, 36.0, false)];
    check("another height", 176.0, &uneven, &[4; 10], [&[3, 4, 3], &[3, 4, 3], &[3, 4, 3]]);
    let lower = [(LEFT, 36.0, 18.0, false), (LEFT, 72.0, 18.0, true)];
    check("the second starts under the first line", 176.0, &lower, &[4; 9], [&[4, 3, 2], &[4, 3, 2], &[4, 3, 2]]);
    let words = [8, 8, 3, 1, 1, 7, 8, 6, 7, 1, 1, 4, 7, 1, 7, 8, 1, 4, 4, 2, 7, 8, 4, 3];
    let three = [(RIGHT, 24.0, 72.0, false), (LEFT, 92.0, 8.0, false)];
    let full: &[usize] = &[2, 4, 2, 4, 3, 5, 3, 1];
    check("a word alone at the end", 174.0, &three, &words, [full, full, &[2, 4, 2, 4, 3, 4, 3, 2]]);
}

#[test]
fn a_float_among_the_words_leaves_the_lines_full() {
    let [auto, balance, pretty] = styles(176.0, &[], &[4; 7], Some(2));
    assert_eq!(auto, [3, 4]);
    assert_eq!((&balance, &pretty), (&auto, &auto));
}

#[test]
fn one_way_is_kept_to_each_word_and_a_last_word_alone_costs_more() {
    // [1, 1, 3] leaves less room in all, by a dearer way to the third word.
    check("one way", 210.0, &[(LEFT, 118.0, 30.0, false)], &[7, 1, 9, 4, 9], [&[2, 1, 2], &[2, 1, 2], &[2, 1, 2]]);
    // [4, 1] leaves less room than [3, 2].
    check("alone", 280.0, &[(LEFT, 156.0, 36.0, false)], &[5, 1, 1, 4, 8], [&[4, 1], &[3, 2], &[4, 1]]);
}

#[test]
fn lines_that_start_under_the_float_are_the_narrowest_as_many() {
    // The first word does not fit beside it. [2, 5, 3, 4] would leave less room.
    check("even words", 176.0, &[(LEFT, 160.0, 18.0, false)], &[4; 7], [&[5, 2], &[4, 3], &[5, 2]]);
    let words = [9, 9, 4, 2, 7, 3, 3, 5, 8, 4, 1, 6, 8, 1];
    check("words of many widths", 198.0, &[(LEFT, 132.0, 50.0, false)], &words, [&[3, 5, 4, 2], &[2, 5, 4, 3], &[3, 5, 4, 2]]);
}
