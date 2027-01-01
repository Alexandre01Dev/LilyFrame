//! Blocks below the floats of their context (`flex::pass::Pass::below_floats`): laid out once, as if it had none. (Each commit is
//! compared with a layout made anew, `verify_consistency`; here each of these blocks is laid out among its floats too.)

use super::*;
use crate::flex::{Clear, Display, Float, Position};

fn block() -> Style {
    let mut style = Style::default();
    (style.layout.display, style.layout.position) = (Display::Block, Position::Static);
    style
}

fn words(font: u32, text: &mut String, of: &str) -> Style {
    let mut style = text_leaf(Style::default(), font, text, of);
    style.layout.inline = true;
    (style.layout.display, style.layout.position) = (Display::Block, Position::Static);
    style
}

fn float(side: Float, width: f64, height: f64) -> Style {
    let mut style = sized(width, height);
    (style.layout.display, style.layout.position, style.layout.float) = (Display::Block, Position::Static, side);
    style
}

fn twice() {
    crate::flex::pass::TWICE.set(true);
}

/// A float 60 high at the top of a page, and `count` paragraphs: the nodes are the page, the float, then a paragraph and its
/// words, two each.
fn article(count: usize) -> (UiDocument, Vec<NodeId>, u32) {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut page = block();
    page.layout.width = Length::Points(200.0);
    let mut operations = vec![insert(None, page), insert(Some(0), float(Float::Right, 50.0, 60.0))];
    for _ in 0..count {
        let mut paragraph = block();
        paragraph.layout.margin.top = Length::Points(4.0);
        operations.push(insert(Some(0), paragraph));
        let own = operations.len() - 1;
        operations.push(insert(Some(own), words(font, &mut text, "ab cd ef gh ij kl mn")));
    }
    let ids = apply(&mut document, &operations, &text);
    (document, ids, font)
}

#[test]
fn a_change_of_height_lays_out_no_paragraph_below_the_floats() {
    twice();
    let (mut document, ids, font) = article(300);
    crate::flex::pass::TWICE.set(false);
    // (`LILY_TEST_TWICE`: every block is laid out twice, and there is nothing to count.)
    if crate::flex::pass::test_twice() {
        return;
    }
    let last = |document: &UiDocument| document.snapshot().rects.last().unwrap().y;
    let before = last(&document);
    let mut text = String::new();
    let more = words(font, &mut text, "ab cd ef gh ij kl mn ab cd ef gh ij kl mn ab cd ef gh ij kl mn ab cd ef gh ij kl mn");
    apply(&mut document, &[patch(ids[3], fields::CONTENT, more)], &text);
    assert!(last(&document) > before, "what follows goes down");
    let count = document.engine.computed().len();
    assert!(count < 40, "{count} laid out, of 602");
    // One far below that says something else: itself, and what it is in.
    let mut text = String::new();
    let less = words(font, &mut text, "ab");
    apply(&mut document, &[patch(ids[403], fields::CONTENT, less)], &text);
    let count = document.engine.computed().len();
    assert!(count < 40, "{count} laid out, of 602");
}

/// What goes back up beside the float is laid out among its floats, and so is one that comes to hold such a box.
#[test]
fn a_margin_below_zero_takes_a_block_back_beside_the_float() {
    twice();
    let (mut document, font) = document();
    let mut text = String::new();
    let mut page = block();
    page.layout.width = Length::Points(200.0);
    let mut spacer = sized(20.0, 70.0);
    (spacer.layout.display, spacer.layout.position) = (Display::Block, Position::Static);
    let inner = block();
    let operations = [
        insert(None, page),
        insert(Some(0), float(Float::Left, 50.0, 60.0)),
        insert(Some(0), spacer),
        insert(Some(0), block()),
        insert(Some(3), sized(10.0, 5.0)),
        insert(Some(3), inner),
        insert(Some(5), words(font, &mut text, "ab cd")),
    ];
    let ids = apply(&mut document, &operations, &text);
    let first = |document: &mut UiDocument| document.display_list().glyphs.first().map(|glyph| glyph.x).unwrap();
    let clear = first(&mut document);
    for (up, beside) in [(-40.0, true), (0.0, false), (-3.0, false), (-60.0, true)] {
        let mut style = inner;
        style.layout.margin.top = Length::Points(up);
        apply(&mut document, &[patch(ids[5], fields::MARGIN, style)], "");
        let x = first(&mut document);
        assert_eq!(x, if beside { clear + 50.0 } else { clear }, "{up} higher");
    }
}

#[test]
fn random_pages_with_floats_are_as_laid_out_anew() {
    twice();
    for seed in 1..=150u64 {
        let mut random = Seeded(seed * 6151);
        let (mut document, font) = document();
        let mut text = String::new();
        let mut page = block();
        page.layout.width = Length::Points(240.0);
        let (mut operations, mut styles) = (vec![insert(None, page)], vec![page]);
        let (mut blocks, mut leaves) = (vec![0usize], Vec::new());
        let said = ["ab", "ab cd ef gh", "ab cd ef gh ij kl mn ab cd ef gh ij kl mn", "ab cd"];
        for _ in 0..random.next(12, 50) {
            let parent = blocks[random.next(0, blocks.len() as u64) as usize];
            let side = if random.next(0, 2) == 0 { Float::Left } else { Float::Right };
            let mut style = if random.next(0, 6) == 0 { float(side, random.next(10, 120) as f64, random.next(0, 70) as f64) } else { block() };
            if random.next(0, 2) == 0 {
                style.layout.margin.top = Length::Points(random.next(0, 24) as f64 - if random.next(0, 4) == 0 { 20.0 } else { 0.0 });
                style.layout.margin.bottom = Length::Points(random.next(0, 24) as f64 - if random.next(0, 6) == 0 { 20.0 } else { 0.0 });
            }
            if random.next(0, 8) == 0 {
                style.layout.clear = [Clear::Left, Clear::Right, Clear::Both][random.next(0, 3) as usize];
            }
            match random.next(0, 10) {
                0 if style.layout.float == Float::None => style.layout.display = Display::Flex,
                1 if style.layout.float == Float::None => style.layout.display = Display::FlowRoot,
                2 => style.layout.padding.top = Length::Points(5.0),
                _ => {}
            }
            operations.push(insert(Some(parent), style));
            styles.push(style);
            let own = styles.len() - 1;
            if style.layout.float == Float::None && style.layout.display == Display::Block {
                blocks.push(own);
            }
            if random.next(0, 3) > 0 {
                let leaf = words(font, &mut text, said[random.next(0, 4) as usize]);
                operations.push(insert(Some(own), leaf));
                styles.push(leaf);
                leaves.push(styles.len() - 1);
            }
        }
        let ids = apply(&mut document, &operations, &text);
        document.display_list();
        for _ in 0..14 {
            let mut text = String::new();
            if !leaves.is_empty() && random.next(0, 3) > 0 {
                let at = leaves[random.next(0, leaves.len() as u64) as usize];
                let leaf = words(font, &mut text, said[random.next(0, 4) as usize]);
                apply(&mut document, &[patch(ids[at], fields::CONTENT, leaf)], &text);
            } else {
                let at = random.next(1, styles.len() as u64) as usize;
                styles[at].layout.margin.top = Length::Points(random.next(0, 40) as f64 - 15.0);
                apply(&mut document, &[patch(ids[at], fields::MARGIN, styles[at])], "");
            }
            document.display_list();
        }
    }
}
