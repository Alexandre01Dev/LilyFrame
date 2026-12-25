//! What an inline box holds by the thousand is laid out in time with its count: the containing block a split inline box
//! makes is looked for once, not for each absolute box in it, and each float is found where the last one was.

use super::*;
use crate::flex::pass::inline_run::LOOKS;
use crate::flex::{Float, Position};

/// A block 100 wide around a relative inline box of `inside`: where these are, and how many blocks and floats were looked
/// at to say it.
fn laid(inside: &[Style]) -> (Vec<(f64, f64, f64, f64)>, usize) {
    let (mut document, font) = document();
    let mut root = sized(100.0, 0.0);
    root.layout.display = Display::Block;
    root.layout.height = Length::Auto;
    let mut around = inline_level(Style::default());
    around.layout.position = Position::Relative;
    let mut text = String::new();
    let word = inline_level(text_leaf(Style::default(), font, &mut text, "xx"));
    let mut operations = vec![insert(None, root), insert(Some(0), around), insert(Some(1), word)];
    operations.extend(inside.iter().map(|style| insert(Some(1), style.clone())));
    LOOKS.with(|looks| looks.set(0));
    let ids = apply(&mut document, &operations, &text);
    let looks = LOOKS.with(|looks| looks.get());
    let rects = document.snapshot().rects.to_vec();
    let places: std::collections::HashMap<_, _> = rects.iter().map(|rect| (rect.id, (rect.x, rect.y, rect.width, rect.height))).collect();
    (ids[3..].iter().map(|id| places[id]).collect(), looks)
}

/// An absolute box as large as its containing block.
fn filling() -> Style {
    let mut style = static_block(0.0, 0.0);
    style.layout.position = Position::Absolute;
    (style.layout.width, style.layout.height) = (Length::Percent(100.0), Length::Percent(100.0));
    (style.layout.inset.left, style.layout.inset.top) = (Length::Points(0.0), Length::Points(0.0));
    style
}

const MANY: usize = 4_000;

#[test]
fn a_split_boxs_absolute_boxes_look_for_their_containing_block_once() {
    // The block last, first, then in the middle of them, a relative box of its own among them.
    let block = static_block(50.0, 20.0);
    for before in [MANY, 0, MANY / 2] {
        let page = |count: usize, before: usize| {
            let mut inside = vec![filling(); count + 1];
            inside[before] = block.clone();
            laid(&inside)
        };
        let (few, _) = page(1, usize::from(before > 0));
        let (many, looks) = page(MANY, before);
        let one = few[usize::from(before == 0)];
        assert!(many.iter().enumerate().all(|(at, &rect)| at == before || rect == one), "{before}: {one:?}, {:?}", many[MANY]);
        assert!(looks <= 64, "{before}: {looks} looks for {MANY} boxes");
    }
}

/// In columns, an inline box cut between two of them breaks each of its absolute boxes on its own from where its
/// containing block put it (`multicol::Pass::run_absolutes`), not looking for that block again for each (Chromium 152,
/// probed 2026-12-24: in two columns 50 wide and 100 high, no gap, filled in turn, after a block 80 high, a relative
/// span of two inline-blocks 50 by 20 at the top of their lines and absolute boxes 25 by 60 at `top: -20`: each in both
/// columns, 75 wide).
#[test]
fn an_inline_boxs_absolute_boxes_in_columns_look_for_their_containing_block_once() {
    use crate::flex::{Multicol, VerticalAlign, multicol_flags};
    let page = |count: usize| {
        let (mut document, _) = document();
        let mut root = sized(1000.0, 600.0);
        root.layout.display = Display::Block;
        let mut columns = static_block(100.0, 100.0);
        columns.layout.column_gap = Length::Points(0.0);
        columns.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
        let mut span = inline_level(Style::default());
        (span.layout.display, span.layout.position) = (Display::Block, Position::Relative);
        let mut inline_block = static_block(50.0, 20.0);
        (inline_block.layout.display, inline_block.layout.inline) = (Display::FlowRoot, true);
        inline_block.layout.vertical_align = VerticalAlign::Top;
        let mut absolute = static_block(25.0, 60.0);
        absolute.layout.position = Position::Absolute;
        absolute.layout.inset.top = Length::Points(-20.0);
        let mut operations = vec![insert(None, root), insert(Some(0), columns), insert(Some(1), static_block(50.0, 80.0)), insert(Some(1), span)];
        operations.extend([insert(Some(3), inline_block.clone()), insert(Some(3), inline_block)]);
        operations.extend((0..count).map(|_| insert(Some(3), absolute.clone())));
        LOOKS.with(|looks| looks.set(0));
        let ids = apply(&mut document, &operations, "");
        let looks = LOOKS.with(|looks| looks.get());
        (rects_of(&document, &ids)[6..].to_vec(), looks)
    };
    let (one, _) = page(1);
    assert_eq!(one, [(0.0, 0.0, 75.0, 100.0)]);
    let (many, looks) = page(MANY);
    assert!(many.iter().all(|&rect| rect == one[0]), "{:?}", many.iter().find(|&&rect| rect != one[0]));
    assert!(looks <= 64, "{looks} looks for {MANY} boxes");
}

/// Blocks without height leave the box where it was before them: its end is looked for past all of them, once each.
#[test]
fn a_box_split_by_empty_blocks_goes_over_each_once() {
    let mut inside = vec![static_block(50.0, 0.0); MANY];
    inside.push(filling());
    let (places, looks) = laid(&inside);
    assert_eq!(places[MANY], laid(&[static_block(50.0, 0.0), filling()]).0[1]);
    // (Four looks a block, each time the page is laid out.)
    assert!(looks <= 8 * MANY, "{looks} looks for {MANY} blocks");
}

#[test]
fn an_inline_boxs_floats_are_each_found_at_once() {
    let mut float = static_block(1.0, 1.0);
    float.layout.float = Float::Left;
    let (places, looks) = laid(&vec![float; MANY]);
    assert!(places.iter().all(|place| (place.2, place.3) == (1.0, 1.0)), "{:?}", places[0]);
    assert!(looks <= 4 * MANY, "{looks} looks for {MANY} floats");
}
