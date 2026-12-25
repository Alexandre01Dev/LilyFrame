//! Tab stops (`tab-size`, CSS Text 3 §4.2) are counted in the space of the block whose lines they are on, whatever the text the
//! tab is in has, as Chromium 152 counts them; a stop may be a fraction of a pixel or hundreds of pixels wide.

use super::*;
use crate::retained::Strut;
use crate::text::{TabSize, WhiteSpace};

const PRE: TextStyle = TextStyle { white_space: WhiteSpace::Pre, ..SET };

/// "a", a tab and "b" in an inline box, all set as `inner`, on a line of a block set as `block`: where "b" starts, as it is laid
/// out (the box's right edge less its last letter) and as it is painted.
fn after_tab(block: TextStyle, inner: TextStyle) -> (f64, f64) {
    let (mut document, font) = document();
    let mut root = sized(2000.0, 0.0);
    root.layout.display = Display::Block;
    root.layout.height = Length::Auto;
    root.strut = Some(Strut { font, style: block });
    let mut boxed = inline_level(Style::default());
    boxed.strut = Some(Strut { font, style: inner });
    let mut text = String::new();
    let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, "a\tb"));
    leaf.text.as_mut().unwrap().style = inner;
    let ids = apply(&mut document, &[insert(None, root), insert(Some(0), boxed), insert(Some(1), leaf)], &text);
    let rects = rects_of(&document, &ids);
    let letter = inner.font_size / 2.0 + inner.letter_spacing;
    let list = document.display_list();
    let last = list.glyphs.last().unwrap();
    (rects[1].0 + rects[1].2 - letter, last.x)
}

fn tabs(tab: TabSize) -> TextStyle {
    TextStyle { wrap: crate::text::TextWrap { tab, ..crate::text::TextWrap::NORMAL }, ..PRE }
}

/// The test's font has spaces of a quarter of its size and letters of half of it.
#[test]
fn a_tab_stops_where_its_blocks_font_says() {
    let larger = TextStyle { font_size: 32.0, ..PRE };
    let smaller = TextStyle { font_size: 8.0, ..PRE };
    let spaced = |letter_spacing, word_spacing| TextStyle { letter_spacing, word_spacing, ..PRE };
    for (block, inner, stop) in [
        (PRE, PRE, 32.0),
        // Not 64, nor 16.
        (PRE, larger, 32.0),
        (PRE, smaller, 32.0),
        (larger, PRE, 64.0),
        // The block's spacing counts in each of its spaces, the inline box's does not.
        (spaced(1.0, 2.0), PRE, 56.0),
        (PRE, spaced(1.0, 2.0), 32.0),
        // The number of spaces is the text's own.
        (PRE, tabs(TabSize::Spaces(4.0)), 16.0),
        (tabs(TabSize::Spaces(4.0)), PRE, 32.0),
        (PRE, tabs(TabSize::Spaces(2.5)), 10.0),
        (PRE, tabs(TabSize::Spaces(200.0)), 800.0),
        (PRE, tabs(TabSize::Pixels(33.5)), 33.5),
        (PRE, tabs(TabSize::Pixels(333.25)), 333.25),
        // No stops: a tab is as wide as its block's letter spacing.
        (spaced(3.0, 0.0), tabs(TabSize::Spaces(0.0)), 11.0),
        (PRE, TextStyle { letter_spacing: 3.0, ..tabs(TabSize::Spaces(0.0)) }, 11.0),
    ] {
        assert_eq!(after_tab(block, inner), (stop, stop), "{block:?} {inner:?}");
    }
}

/// A justified line widens its spaces and its tabs alike, wherever they are on it: a tab is at its stop first (Chromium 152,
/// probed on 21 lines).
#[test]
fn a_justified_line_widens_its_tabs_as_its_spaces() {
    let letters = |string: &str| {
        let (mut document, font) = document();
        let mut root = sized(64.0, 0.0);
        root.layout.display = Display::Block;
        root.layout.height = Length::Auto;
        let set = TextStyle { white_space: WhiteSpace::PreWrap, align: crate::text::TextAlign::Justify, ..SET };
        root.strut = Some(Strut { font, style: set });
        let mut text = String::new();
        let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, string));
        leaf.text.as_mut().unwrap().style = set;
        apply(&mut document, &[insert(None, root), insert(Some(0), leaf)], &text);
        // (The first line's: the next one starts over.)
        let xs: Vec<f64> = document.display_list().glyphs.iter().map(|glyph| glyph.x).collect();
        let end = xs.windows(2).position(|pair| pair[1] < pair[0]).map_or(xs.len(), |last| last + 1);
        xs[..end].to_vec()
    };
    // The stops are every 32: 52 wide, 12 of room for three.
    assert_eq!(letters("a b\tc d eeeeeeee"), [0.0, 16.0, 40.0, 56.0]);
    // The one a line starts with too: 52 wide, 12 of room for two.
    assert_eq!(letters("\ta b eeeeeeee"), [38.0, 56.0]);
}
