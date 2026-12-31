//! A page that has columns, and boxes outside them that change: what was found and painted of the others stands until a layout.
use super::*;
use crate::flex::{Multicol, multicol_flags};
use crate::retained::Transform;

fn turned(by: f64) -> Style {
    let (sine, cosine) = by.sin_cos();
    Style { transform: Some(Transform { a: cosine, b: sine, c: -sine, d: cosine, ..Transform::IDENTITY }), rgba: 0x3366_99ff, ..static_block(20.0, 10.0) }
}

struct Article {
    document: UiDocument,
    ids: Vec<NodeId>,
    font: u32,
    rows: usize,
}

/// An article of `rows` paragraphs of a few words, a mark after them, and as many references in columns. The nodes: 0 the page,
/// 1 the article, the paragraphs and their words, two each, the mark, the columns, the references and their words, two each.
fn article(rows: usize) -> Article {
    let (mut document, font) = document();
    let mut text = String::new();
    let block = || {
        let mut style = Style::default();
        style.layout.display = Display::Block;
        style
    };
    let mut page = block();
    page.layout.width = Length::Points(400.0);
    let mut operations = vec![insert(None, page), insert(Some(0), block())];
    let mut paragraphs = |operations: &mut Vec<Mutation>, parent: usize| {
        for row in 0..rows {
            operations.push(insert(Some(parent), block()));
            let own = operations.len() - 1;
            operations.push(insert(Some(own), words(font, &mut text, &format!("{row} ab cd ef gh ij kl mn op"))));
        }
    };
    paragraphs(&mut operations, 1);
    operations.push(insert(Some(0), turned(0.1)));
    let mut columns = block();
    columns.multicol = Some(Multicol { width: 60.0, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    columns.layout.height = Length::Points(90.0);
    operations.push(insert(Some(0), columns));
    let parent = operations.len() - 1;
    paragraphs(&mut operations, parent);
    let ids = apply(&mut document, &operations, &text);
    Article { document, ids, font, rows }
}

/// Words set in the lines of their paragraph.
fn words(font: u32, text: &mut String, said: &str) -> Style {
    let mut style = text_leaf(Style::default(), font, text, said);
    style.layout.inline = true;
    (style.layout.display, style.layout.position) = (Display::Block, crate::flex::Position::Static);
    style
}

impl Article {
    fn mark(&self) -> NodeId {
        self.ids[2 + 2 * self.rows]
    }

    fn reference(&self, row: usize) -> NodeId {
        self.ids[4 + 2 * self.rows + 2 * row]
    }

    fn change(&mut self, node: NodeId, fields: u32, style: Style, text: &str) {
        apply(&mut self.document, &[patch(node, fields, style)], text);
    }
}

#[test]
fn a_box_that_turns_beside_columns_is_found_and_painted_alone() {
    let _once = crate::retained::AsInAProgram::begin();
    let mut article = article(300);
    let first = article.document.display_list();
    assert!(EXTENTS_FOUND.get() > 1200, "all of them the first time");
    for step in 0..4 {
        article.change(article.mark(), fields::POSITION, turned(0.2 + f64::from(step)), "");
        EXTENTS_FOUND.set(0);
        let list = article.document.display_list();
        assert!(EXTENTS_FOUND.get() <= 3, "{} found again", EXTENTS_FOUND.get());
        assert_eq!((list.commands.len(), &list.glyphs), (first.commands.len(), &first.glyphs));
    }
    // A layout, though none of the other references changes of itself: the columns may have taken them elsewhere.
    let mut text = String::new();
    let more = words(article.font, &mut text, "0 ab cd ef gh ij kl mn op qr st uv wx yz ab cd ef gh ij kl");
    article.change(article.ids[5 + 2 * 300], fields::CONTENT, more, &text);
    EXTENTS_FOUND.set(0);
    article.document.display_list();
    assert!(EXTENTS_FOUND.get() > 1200, "{} found again", EXTENTS_FOUND.get());
}

/// A turned box in the columns is drawn in parts, out of what the whole list may take: it is never given again as it was, or it
/// would no longer count (`turned_parts::a_box_of_too_many_parts_is_drawn_once` found it).
#[test]
fn what_is_in_the_columns_is_painted_again() {
    let mut article = article(12);
    for row in 0..12 {
        article.change(article.reference(row), fields::POSITION, Style { transform: turned(0.3).transform, ..Style::default() }, "");
    }
    for passes in [None, Some(0), Some(3), None] {
        PARTS_PASSES.set(passes);
        for step in 0..3 {
            article.change(article.mark(), fields::POSITION, turned(f64::from(step)), "");
            article.document.display_list();
        }
    }
    PARTS_PASSES.set(None);
}

/// (Each paint of a test is made again whole, and so are the extents: `stretches::VERIFY`.)
#[test]
fn seeded_changes_beside_columns_are_painted_as_anew() {
    for seed in 1..=8 {
        let mut random = Seeded(seed * 7919);
        let mut article = article(12);
        for _ in 0..80 {
            let row = random.next(0, 12) as usize;
            let mut style = Style::default();
            match random.next(0, 14) {
                0..=3 => article.change(article.mark(), fields::POSITION, turned(random.next(0, 60) as f64 / 10.0), ""),
                4 => {
                    style.rgba = random.next(0, 1 << 32) as u32 | 0xff;
                    article.change(article.reference(row), fields::RGBA, style, "");
                }
                5 => {
                    let mut text = String::new();
                    let said = words(article.font, &mut text, "ab cd ef gh ij kl mn op qr st"[..random.next(1, 29) as usize].trim());
                    let at = if random.next(0, 2) == 0 { 3 + 2 * row } else { 5 + 2 * article.rows + 2 * row };
                    article.change(article.ids[at], fields::CONTENT, said, &text);
                }
                6 => {
                    style.layout.height = Length::Points(random.next(30, 160) as f64);
                    article.change(article.ids[3 + 2 * article.rows], fields::HEIGHT, style, "");
                }
                7 => {
                    let turn = Style { transform: turned(random.next(0, 60) as f64 / 10.0).transform, ..Style::default() };
                    article.change(article.reference(row), fields::POSITION, turn, "");
                }
                8 => article.change(article.reference(row), fields::POSITION, style, ""),
                // The columns wider or narrower: more or fewer of them.
                9 => {
                    style.layout.width = Length::Points(random.next(40, 420) as f64);
                    article.change(article.ids[3 + 2 * article.rows], fields::WIDTH, style, "");
                }
                // The first reference is a float the others go round, higher or lower, or taken out of their way.
                10 | 11 => {
                    style.layout.height = Length::Points(random.next(5, 70) as f64);
                    article.change(article.reference(0), fields::HEIGHT, style, "");
                }
                12 => {
                    style.layout.float = [crate::flex::Float::None, crate::flex::Float::Left, crate::flex::Float::Right][random.next(0, 3) as usize];
                    article.change(article.reference(0), fields::POSITION, style, "");
                }
                _ => {
                    style.layout.margin.top = Length::Points(random.next(0, 9) as f64);
                    article.change(article.ids[2 + 2 * row], fields::MARGIN, style, "");
                }
            }
            article.document.display_list();
        }
    }
}
