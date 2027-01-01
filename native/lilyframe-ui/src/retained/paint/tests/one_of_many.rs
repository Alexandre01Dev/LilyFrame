//! One child of many that changes inside (`flex::pass::patched`): what is laid out again, and that the rest is as it would be
//! made anew. (Each commit is compared with a layout made anew,
//! `verify_consistency`; each paint with one that kept nothing.)

use super::*;

/// A page: a list of `rows` rows of three cells `wide`, a word each, between two blocks, in a body that may be as wide as what
/// it holds. The nodes: 0 the page, 1 the body, 2 a block, 3 the list, then a row, its cells and their words, seven each.
fn page(rows: usize, of_content: bool) -> (UiDocument, Vec<NodeId>, u32) {
    page_of(rows, of_content, false)
}

/// The same page, its list a flex column when `column` says so.
fn page_of(rows: usize, of_content: bool, column: bool) -> (UiDocument, Vec<NodeId>, u32) {
    let (mut document, font) = document();
    let mut text = String::new();
    let block = |width: Length| {
        let mut style = Style::default();
        style.layout.display = Display::Block;
        style.layout.width = width;
        style
    };
    let mut body = block(if of_content { Length::MaxContent } else { Length::Auto });
    body.layout.position = crate::flex::Position::Relative;
    let mut operations = vec![insert(None, block(Length::Points(400.0))), insert(Some(0), body), insert(Some(1), sized(50.0, 10.0))];
    let mut list = block(Length::Auto);
    if column {
        list.layout.display = Display::Flex;
        list.layout.direction = crate::flex::FlexDirection::Column;
        list.layout.row_gap = Length::Points(3.0);
    }
    operations.push(insert(Some(1), list));
    for row in 0..rows {
        let mut line = Style::default();
        line.rgba = 0x1000_00ff;
        operations.push(insert(Some(3), line));
        let own = operations.len() - 1;
        for cell in 0..3 {
            let mut style = Style::default();
            style.layout.width = Length::Points(60.0);
            style.layout.shrink = 0.0;
            operations.push(insert(Some(own), style));
            let own = operations.len() - 1;
            operations.push(insert(Some(own), text_leaf(Style::default(), font, &mut text, &format!("{}", row * 3 + cell))));
        }
    }
    operations.push(insert(Some(1), sized(50.0, 10.0)));
    let ids = apply(&mut document, &operations, &text);
    (document, ids, font)
}

fn word_of(row: usize, cell: usize) -> usize {
    4 + row * 7 + 2 + cell * 2
}

fn said(document: &mut UiDocument, node: NodeId, font: u32, words: &str) {
    let mut text = String::new();
    let style = text_leaf(Style::default(), font, &mut text, words);
    apply(document, &[patch(node, fields::CONTENT, style)], &text);
}

/// The nodes the last batch laid out, and whether the list's layout was the one before but for a row.
fn laid_out(document: &UiDocument, list: NodeId) -> (usize, Option<usize>) {
    (document.engine.computed().len(), document.engine.opened(list.slot()).map(|changed| changed.len()))
}

#[test]
fn a_row_that_changes_inside_is_laid_out_alone() {
    let (mut document, ids, font) = page(200, false);
    let list = ids[3];
    document.display_list();
    said(&mut document, ids[word_of(120, 1)], font, "ab");
    let (count, opened) = laid_out(&document, list);
    assert_eq!(opened, Some(1), "the list is as it was but for one row");
    // (The word, its cell, its row, the list, the body, the page.)
    assert!(count <= 6, "{count} laid out");
    document.display_list();
    // Two rows, in one batch.
    let mut text = String::new();
    let (one, two) = (text_leaf(Style::default(), font, &mut text, "x"), text_leaf(Style::default(), font, &mut text, "yz"));
    apply(&mut document, &[patch(ids[word_of(3, 0)], fields::CONTENT, one), patch(ids[word_of(199, 2)], fields::CONTENT, two)], &text);
    assert_eq!(laid_out(&document, list).1, Some(2));
    document.display_list();
    // Words that go on a second line: the row is higher, those under it lower, and the list is laid out whole.
    let below = |document: &UiDocument| document.snapshot().rects.last().unwrap().y;
    let before = below(&document);
    said(&mut document, ids[word_of(120, 1)], font, "ab cd ef gh ij kl mn");
    assert_eq!(laid_out(&document, list).1, None);
    assert!(below(&document) > before);
    document.display_list();
    // A row's own style changed: whole too.
    let mut lower = Style::default();
    lower.layout.margin.top = Length::Points(3.0);
    apply(&mut document, &[patch(ids[4 + 7 * 50], fields::MARGIN, lower)], "");
    assert_eq!(laid_out(&document, list).1, None);
    // One row less, and a change in another.
    let mut text = String::new();
    let one = text_leaf(Style::default(), font, &mut text, "q");
    apply(&mut document, &[Mutation::RemoveSubtree { target: NodeRef::Existing(ids[4 + 7 * 10]) }, patch(ids[word_of(11, 0)], fields::CONTENT, one)], &text);
    assert_eq!(laid_out(&document, list).1, None);
    document.display_list();
}

/// An item of a flex column too, when it is as high as before.
#[test]
fn an_item_of_a_column_that_changes_inside_is_laid_out_alone() {
    let (mut document, ids, font) = page_of(200, false, true);
    let list = ids[3];
    document.display_list();
    said(&mut document, ids[word_of(120, 1)], font, "ab");
    let (count, opened) = laid_out(&document, list);
    assert_eq!(opened, Some(1), "the list is as it was but for one row");
    assert!(count <= 12, "{count} laid out");
    document.display_list();
    let below = |document: &UiDocument| document.snapshot().rects.last().unwrap().y;
    let before = below(&document);
    said(&mut document, ids[word_of(120, 1)], font, "ab cd ef gh ij kl mn");
    assert_eq!(laid_out(&document, list).1, None);
    assert!(below(&document) > before);
    said(&mut document, ids[word_of(120, 1)], font, "ab");
    assert_eq!((laid_out(&document, list).1, below(&document)), (None, before));
    // An item that says how high it is, or is not stretched, has the column laid out whole.
    for (field, change) in [
        (fields::MIN_HEIGHT, (|style| style.layout.min_height = Length::Points(1.0)) as fn(&mut Style)),
        (fields::ALIGN_SELF, |style| style.layout.align_self = crate::flex::Align::FlexStart),
    ] {
        let mut style = Style::default();
        change(&mut style);
        apply(&mut document, &[patch(ids[4 + 7 * 60], field, style)], "");
        said(&mut document, ids[word_of(60, 1)], font, "xy");
        assert_eq!(laid_out(&document, list).1, None);
        document.display_list();
    }
}

/// In a box as wide as what it holds, words may widen it though their row's box is as it was.
#[test]
fn a_list_as_wide_as_its_rows_follows_them() {
    let (mut document, ids, font) = page(40, true);
    let wide = |document: &UiDocument| document.snapshot().rects.iter().find(|item| item.id == ids[1]).unwrap().width;
    let before = wide(&document);
    let mut free = Style::default();
    free.layout.width = Length::Auto;
    apply(&mut document, &[patch(ids[word_of(7, 1) - 1], fields::WIDTH, free)], "");
    said(&mut document, ids[word_of(7, 1)], font, "a long word and others after it");
    assert!(wide(&document) > before);
}

/// A batch refused after it was laid out leaves the lists of children as they were.
#[test]
fn a_refused_batch_gives_the_rows_back() {
    let (mut document, ids, font) = page(60, false);
    let before = document.snapshot().rects.to_vec();
    let painted = document.display_list();
    for (row, words) in [(5, "ab"), (5, "cd ef gh ij kl mn op"), (31, "z")] {
        let mut text = String::new();
        let style = text_leaf(Style::default(), font, &mut text, words);
        let revision = document.document_revision();
        document.stage_batch_text(revision, &[patch(ids[word_of(row, 1)], fields::CONTENT, style)], &text, &[], Some(&mut Host)).unwrap();
        document.discard_staged();
        assert_eq!(document.snapshot().rects, before.as_slice(), "{words}");
        let again = document.display_list();
        assert_eq!((again.commands, again.glyphs), (painted.commands.clone(), painted.glyphs.clone()), "{words}");
    }
    // (What was cached of the row and of the list was the refused batch's: gone, and there again after the next one.)
    for (words, opened) in [("ab", None), ("abc", Some(1))] {
        said(&mut document, ids[word_of(5, 1)], font, words);
        assert_eq!(laid_out(&document, ids[3]).1, opened, "{words}");
        document.display_list();
    }
}

/// Words, colours, sizes, turns, rows in and out, one or a few a batch.
#[test]
fn seeded_changes_of_a_few_rows_are_as_laid_out_anew() {
    seeded_changes(false);
}

#[test]
fn seeded_changes_of_a_few_items_of_a_column_are_as_laid_out_anew() {
    seeded_changes(true);
}

fn seeded_changes(column: bool) {
    let mut opened = 0;
    for seed in 1..=12 {
        let mut random = Seeded(seed * 977);
        let (mut document, ids, font) = page_of(30, seed % 3 == 0, column);
        let mut rows: Vec<usize> = (0..30).collect();
        for step in 0..60 {
            let mut text = String::new();
            let mut operations = Vec::new();
            for _ in 0..random.next(1, 4) {
                let row = rows[random.next(0, rows.len() as u64) as usize];
                let word = word_of(row, random.next(0, 3) as usize);
                let mut style = Style::default();
                operations.push(match random.next(0, if column { 15 } else { 12 }) {
                    0..=5 => {
                        let words = "ab cd ef gh ij kl mn"[..random.next(1, 20) as usize].trim();
                        patch(ids[word], fields::CONTENT, text_leaf(Style::default(), font, &mut text, words))
                    }
                    6 => {
                        style.rgba = random.next(0, 1 << 32) as u32 | 0xff;
                        patch(ids[word - 1], fields::RGBA, style)
                    }
                    7 => {
                        style.layout.width = Length::Points(random.next(20, 90) as f64);
                        patch(ids[word - 1], fields::WIDTH, style)
                    }
                    8 => {
                        style.layout.padding.top = Length::Points(random.next(0, 4) as f64);
                        patch(ids[word - 1], fields::PADDING, style)
                    }
                    9 => {
                        style.layout.margin.top = Length::Points(random.next(0, 9) as f64 - 4.0);
                        patch(ids[4 + row * 7], fields::MARGIN, style)
                    }
                    10 => {
                        style.layout.position = [crate::flex::Position::Static, crate::flex::Position::Relative, crate::flex::Position::Absolute][random.next(0, 3) as usize];
                        patch(ids[word - 1], fields::POSITION, style)
                    }
                    12 => {
                        style.layout.grow = random.next(0, 3) as f64;
                        patch(ids[4 + row * 7], fields::GROW, style)
                    }
                    13 => {
                        style.layout.min_height = [Length::Auto, Length::Points(random.next(0, 40) as f64)][random.next(0, 2) as usize];
                        patch(ids[4 + row * 7], fields::MIN_HEIGHT, style)
                    }
                    14 => {
                        use crate::flex::Align;
                        style.layout.align_self = [Align::Auto, Align::Stretch, Align::FlexEnd, Align::Baseline][random.next(0, 4) as usize];
                        patch(ids[4 + row * 7], fields::ALIGN_SELF, style)
                    }
                    _ => {
                        style.layout.display = [Display::Block, Display::Flex, Display::None][random.next(0, 3) as usize];
                        patch(ids[word - 1], fields::DISPLAY, style)
                    }
                });
            }
            if step % 13 == 12 && rows.len() > 5 {
                let row = rows.swap_remove(random.next(0, rows.len() as u64) as usize);
                operations = vec![Mutation::RemoveSubtree { target: NodeRef::Existing(ids[4 + row * 7]) }];
            }
            apply(&mut document, &operations, &text);
            opened += document.engine.opened(ids[3].slot()).map_or(0, |changed| changed.len());
            document.display_list();
        }
    }
    assert!(opened > if column { 60 } else { 150 }, "{opened} rows laid out alone");
}
