//! Inline boxes that go over several lines: where each line has them, for a press and for their background.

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

/// `ab cd <box>ef gh ij</box> kl` in 64: `ab cd ef` (the box from 40 to 56), then `gh ij kl` (the box from 0 to 36). The
/// rectangle of the box, from 0 to 56 on both lines, holds `ab cd` and what is after it: a press there is not on the box,
/// nor between its lines (Chromium 152 hit-tests an inline box's fragments, one a line).
#[test]
fn a_press_beside_a_wrapped_inline_box_is_not_on_it() {
    let (mut document, font) = document();
    let mut text = String::new();
    let leaf = |text: &mut String, string: &str| inline_level(text_leaf(Style::default(), font, text, string));
    let ids = apply(
        &mut document,
        &[
            insert(None, block(64.0, font)),
            insert(Some(0), leaf(&mut text, "ab cd ")),
            insert(Some(0), inline_box(font)),
            insert(Some(2), leaf(&mut text, "ef gh ij")),
            insert(Some(0), leaf(&mut text, " kl")),
        ],
        &text,
    );
    let [block, before, _, linked, after] = ids[..] else { panic!("{ids:?}") };
    let found = [(4.0, 9.0), (44.0, 9.0), (60.0, 9.0), (4.0, 18.0), (4.0, 27.0), (30.0, 27.0), (48.0, 27.0)].map(|(x, y)| document.hit_test(x, y));
    assert_eq!(found, [before, linked, block, block, linked, linked, after].map(Some));
}

/// Its lines are set once for all the points asked about, and again only once the scene changed: a pointer that moves over a
/// paragraph of a thousand wrapped boxes looks for each point in what it knows.
#[test]
fn the_lines_of_a_paragraph_are_set_once_for_many_points() {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut operations = vec![insert(None, block(40.0, font))];
    for at in 0..1000 {
        operations.push(insert(Some(0), inline_box(font)));
        operations.push(insert(Some(1 + 2 * at), inline_level(text_leaf(Style::default(), font, &mut text, "ef gh ij "))));
    }
    let ids = apply(&mut document, &operations, &text);
    let set = |document: &UiDocument| {
        LINES_TOLD.with(|told| told.set(0));
        for at in 0..200 {
            assert!(document.hit_test(4.0, 9.0 + 18.0 * f64::from(at)).is_some());
        }
        LINES_TOLD.with(std::cell::Cell::get)
    };
    assert_eq!(set(&document), 1);
    assert_eq!(set(&document), 0);
    apply(&mut document, &[patch(ids[0], fields::WIDTH, sized(80.0, 0.0))], "");
    assert_eq!(set(&document), 1, "another layout");
}

/// Paragraphs over one another, each with a box and its text on two lines, and a press between those lines: it is on none of
/// them, and what is under them has it. A search leaves 256 such boxes so (two a paragraph), and asks for the lines of no more
/// paragraphs: the next one whose rectangle holds the point has the press.
#[test]
fn a_press_asks_for_the_lines_of_so_many_paragraphs() {
    let press = |paragraphs: usize| {
        let (mut document, font) = document();
        let mut text = String::new();
        let mut flat = block(64.0, font);
        flat.layout.height = Length::Points(0.0);
        let mut under = block(64.0, font);
        under.layout.height = Length::Points(100.0);
        let mut operations = vec![insert(None, under)];
        for at in 0..paragraphs {
            operations.push(insert(Some(0), flat.clone()));
            operations.push(insert(Some(1 + 3 * at), inline_box(font)));
            operations.push(insert(Some(2 + 3 * at), inline_level(text_leaf(Style::default(), font, &mut text, "ab cd ef gh ij"))));
        }
        let ids = apply(&mut document, &operations, &text);
        LINES_TOLD.with(|told| told.set(0));
        let hit = document.hit_test(4.0, 18.0).and_then(|hit| ids.iter().position(|&id| id == hit));
        (hit, LINES_TOLD.with(std::cell::Cell::get))
    };
    assert_eq!(press(128), (Some(0), 128));
    // The text in the 129th paragraph from the last.
    assert_eq!(press(1000), (Some(1 + 3 * 871 + 2), 128));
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

/// A text and an inline box the columns took to a later one are said there: their place, the client rects, the tree of the
/// screen reader and what a window of the page draws, all where they are drawn, not under the first column where they were
/// laid out. Two lines a column in columns 92 wide, 12 apart: the box, faded, is on the second line of the third.
#[test]
fn what_the_columns_moved_is_said_where_it_is() {
    use crate::flex::Multicol;
    let (mut document, font) = document();
    let mut text = String::new();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(300.0, 40.0);
    container.layout.column_gap = Length::Points(12.0);
    container.multicol = Some(Multicol { count: 3, ..Multicol::default() });
    let (block, mut words) = column_paragraph(font, &mut text, 5);
    text.push(' ');
    words.text.as_mut().unwrap().length += 1;
    let mut faded = inline_box(font);
    faded.stacking_context = true;
    let (_, own) = column_paragraph(font, &mut text, 1);
    let ids = apply(
        &mut document,
        &[insert(None, root), insert(Some(0), container), insert(Some(1), block), insert(Some(2), words), insert(Some(2), faded), insert(Some(4), own)],
        &text,
    );
    assert_eq!(drawn_lines(&document, ids[5]), [(208.0, 20.0)]);
    for id in [ids[4], ids[5]] {
        let place = document.node_boxes(id).unwrap().border_box;
        assert_eq!((place.x, place.width), (208.0, 80.0));
        assert!(place.y >= 20.0 && place.y + place.height <= 40.0, "{place:?}");
        assert_eq!(document.client_rects(id), [place]);
        let read = document.accessibility_tree();
        if let Some(node) = read.nodes.iter().find(|node| node.node == id) {
            assert_eq!((node.bounds.x, node.bounds.y), (place.x, place.y));
        }
    }
    assert!(document.accessibility_tree().nodes.iter().any(|node| node.node == ids[5]));
    assert_eq!([(210.0, 30.0), (4.0, 110.0)].map(|(x, y)| document.hit_test(x, y)), [Some(ids[5]), Some(ids[0])]);
    document.set_paint_window(Some((0.0, 30.0)));
    assert_eq!(drawn_lines(&document, ids[5]), [(208.0, 20.0)]);
}
