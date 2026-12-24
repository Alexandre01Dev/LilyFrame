//! Two letters that kern across an inline box's edge, in a font whose `kern` table halves the pair between them (HarfBuzz's
//! `hb_kern_machine_t`: Times, Helvetica of macOS): the box has its letter's half, as Chromium 152 measures it.

use super::*;
use crate::flex::Direction;
use crate::text::{FontTraits, WhiteSpace};

/// Letters 8 wide and spaces 4; `PA` 1.5 closer, `AP` 2, a space before `A` 0.5.
fn kerning_font(split_kerning: bool) -> Arc<Font> {
    let metrics = FontMetrics { x_height: 0.0, cap_height: 0.0, pixel_size: 16.0, ascent: 12.0, descent: -4.0, line_gap: 2.0, missing_advance: 0.0 };
    let glyphs = [(' ' as u32, 4.0), ('A' as u32, 8.0), ('P' as u32, 8.0)];
    let pairs = [(' ' as u32, 'A' as u32, -0.5), ('A' as u32, 'P' as u32, -2.0), ('P' as u32, 'A' as u32, -1.5)];
    let font = Font::kerned(metrics, &glyphs, &pairs).unwrap();
    Arc::new(font.with(FontTraits { over: 0.0, under: 0.0, em_ascent: 0.0, split_kerning, upright: 0.0 }).unwrap())
}

/// Where the box of `before<box>held</box>` is in a block `width` wide (its left edge and its width), and the first line's.
fn boxed(split: bool, (before, held): (&str, &str), width: f64, set: impl Fn(&mut Style)) -> ((f64, f64), (f64, f64)) {
    let mut document = UiDocument::new().unwrap();
    let font = document.add_font(kerning_font(split)).unwrap();
    let mut text = String::new();
    let mut block = sized(width, 0.0);
    (block.layout.display, block.layout.height) = (Display::Block, Length::Auto);
    block.strut = Some(crate::retained::Strut { font, style: SET });
    let mut around = inline_level(Style::default());
    around.strut = block.strut;
    let mut leaves = [before, held].map(|string| inline_level(text_leaf(Style::default(), font, &mut text, string)));
    set(&mut block);
    for leaf in &mut leaves {
        leaf.layout.text_direction = block.layout.text_direction;
        let set = block.strut.unwrap().style;
        let style = &mut leaf.text.as_mut().unwrap().style;
        (style.white_space, style.bidi) = (set.white_space, set.bidi);
    }
    let [first, second] = leaves;
    let ids = apply(&mut document, &[insert(None, block), insert(Some(0), first), insert(Some(0), around), insert(Some(2), second)], &text);
    let rects = rects_of(&document, &ids);
    let (text, own) = (rects[1], rects[2]);
    ((own.0, own.2), (text.0, text.2))
}

#[test]
fn a_pair_s_kerning_is_halved_between_two_boxes_letters() {
    // The pair's 1.5: 0.75 off the first letter's advance, 0.75 off the second's, which its box is measured with.
    assert_eq!(boxed(true, ("P", "A"), 100.0, |_| ()), ((7.25, 7.25), (0.0, 7.25)));
    // A font whose kerning is all in the first advance (GPOS).
    assert_eq!(boxed(false, ("P", "A"), 100.0, |_| ()), ((6.5, 8.0), (0.0, 6.5)));
    // Letters that do not kern.
    assert_eq!(boxed(true, ("P", "P"), 100.0, |_| ()).0, (8.0, 8.0));
}

#[test]
fn a_space_that_ends_a_text_shares_it_too() {
    assert_eq!(boxed(true, ("P ", "A"), 100.0, |_| ()).0, (11.75, 7.75));
    let kept = |block: &mut Style| block.strut.as_mut().unwrap().style.white_space = WhiteSpace::Pre;
    assert_eq!(boxed(true, ("P ", "A"), 100.0, kept).0, (11.75, 7.75));
    // On two lines they are not beside one another.
    assert_eq!(boxed(true, ("P ", "A"), 10.0, |_| ()).0, (0.0, 8.0));
}

#[test]
fn a_line_put_in_another_order_shares_it_where_its_letters_meet() {
    // Latin letters in a right-to-left block: at its right, in their own order.
    let turned = |block: &mut Style| block.layout.text_direction = Direction::Rtl;
    assert_eq!(boxed(true, ("P", "A"), 100.0, turned), ((92.75, 7.25), (85.5, 7.25)));
}

/// A box that is not on the line, an absolute one or a float, parts the texts beside it, which do not kern with one another; an
/// empty inline box does not, nor one that is not displayed (Edge 159, probed; WPT css-text `text-transform-capitalize-034`).
#[test]
fn letters_do_not_kern_across_an_absolute_box_or_a_float() {
    let place = |set: &dyn Fn(&mut Style), before: &str| {
        let mut document = UiDocument::new().unwrap();
        let font = document.add_font(kerning_font(false)).unwrap();
        let mut text = String::new();
        let mut block = sized(100.0, 0.0);
        (block.layout.display, block.layout.height) = (Display::Block, Length::Auto);
        block.strut = Some(crate::retained::Strut { font, style: SET });
        let mut between = inline_level(Style::default());
        between.strut = block.strut;
        set(&mut between);
        let [first, second] = [before, "A"].map(|string| inline_level(text_leaf(Style::default(), font, &mut text, string)));
        let ids = apply(&mut document, &[insert(None, block), insert(Some(0), first), insert(Some(0), between), insert(Some(0), second)], &text);
        rects_of(&document, &ids)[3].0
    };
    let absolute = |own: &mut Style| own.layout.position = crate::flex::Position::Absolute;
    let floating = |own: &mut Style| (own.layout.inline, own.layout.float) = (false, crate::flex::Float::Right);
    for (before, apart) in [("P", 8.0), ("P ", 12.0)] {
        assert_eq!((place(&absolute, before), place(&floating, before)), (apart, apart), "{before:?}");
        let kerned = place(&|_| (), before);
        assert!(kerned < apart, "{before:?}: {kerned}");
        assert_eq!(place(&|own| own.layout.display = Display::None, before), kerned, "{before:?}");
    }
}
