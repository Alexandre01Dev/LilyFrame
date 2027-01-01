//! A box of many children, painted, hit and measured by runs of them (`paint::runs`). Each paint and each hit test here is made
//! without them too, and compared (`paint`, `hit_path`): what is left to see is the pages, and what they cost.

use super::*;
use crate::flex::{Display, Float, Position};
use crate::retained::Transform;

fn hits(document: &UiDocument, random: &mut Seeded, wide: u64, high: u64, count: usize) {
    for _ in 0..count {
        document.hit_test(random.next(0, wide) as f64, random.next(0, high) as f64);
    }
}

#[test]
fn random_lists_are_painted_and_hit_as_child_by_child() {
    for seed in 1..=120u64 {
        let mut random = Seeded(seed * 104_729);
        let (mut document, font) = document();
        let mut text = String::new();
        let mut page = sized(300.0, 400.0);
        page.layout.display = Display::Block;
        if random.next(0, 3) == 0 {
            page.layout.overflow = crate::flex::Overflow::Hidden;
        }
        let (mut operations, mut styles) = (vec![insert(None, page)], vec![page]);
        let mut lists = vec![0usize];
        for _ in 0..random.next(20, 90) {
            let parent = lists[random.next(0, lists.len() as u64) as usize];
            let mut style = Style { rgba: random.next(1, 1 << 24) as u32 | 0xff, ..Style::default() };
            (style.layout.display, style.layout.position) = (Display::Block, Position::Static);
            style.layout.height = Length::Points(random.next(0, 24) as f64);
            match random.next(0, 24) {
                0 => style.layout.position = Position::Relative,
                1 => style.layout.position = Position::Absolute,
                2 => style.layout.position = Position::Fixed,
                3 => style.layout.position = Position::Sticky,
                4 => style.layout.display = Display::None,
                5 => style.layout.display = Display::Contents,
                6 => style.transform = Some(Transform { e: 30.0, f: random.next(0, 200) as f64, ..Transform::IDENTITY }),
                7 => (style.layout.float, style.layout.width) = (Float::Left, Length::Points(40.0)),
                8 => (style.z_index, style.layout.position) = (Some(random.next(0, 3) as i32 - 1), Position::Relative),
                9 => style.outline = true,
                10 => style.layout.margin.top = Length::Points(-30.0),
                11 => style.layout.overflow = crate::flex::Overflow::Hidden,
                _ => {}
            }
            if matches!(style.layout.position, Position::Absolute | Position::Fixed) {
                (style.layout.inset.top, style.layout.width) = (Length::Points(random.next(0, 300) as f64), Length::Points(50.0));
            }
            operations.push(insert(Some(parent), style));
            styles.push(style);
            let own = styles.len() - 1;
            if random.next(0, 5) == 0 {
                lists.push(own);
            }
            if random.next(0, 4) == 0 {
                let leaf = text_leaf(Style::default(), font, &mut text, "ab cd");
                operations.push(insert(Some(own), leaf));
                styles.push(leaf);
            }
        }
        let mut ids: Vec<Option<NodeId>> = apply(&mut document, &operations, &text).into_iter().map(Some).collect();
        for _ in 0..10 {
            let top = random.next(0, 300) as f64;
            document.set_paint_window((random.next(0, 4) > 0).then_some((top, top + 80.0)));
            document.display_list();
            hits(&document, &mut random, 300, 400, 12);
            let at = random.next(1, ids.len() as u64) as usize;
            let Some(id) = ids[at].filter(|&id| document.is_live(id)) else { continue };
            if random.next(0, 5) == 0 {
                apply(&mut document, &[Mutation::RemoveSubtree { target: NodeRef::Existing(id) }], "");
                ids[at] = None;
            } else if styles[at].text.is_none() {
                styles[at].layout.height = Length::Points(random.next(0, 40) as f64);
                styles[at].rgba = random.next(1, 1 << 24) as u32 | 0xff;
                apply(&mut document, &[patch(id, fields::HEIGHT | fields::RGBA, styles[at])], "");
            }
        }
    }
}

/// A list of four thousand rows, ten high, a word in each.
fn rows() -> (UiDocument, Vec<NodeId>, u32) {
    let (mut document, font) = document();
    let mut text = String::new();
    let mut page = Style::default();
    (page.layout.display, page.layout.width) = (Display::Block, Length::Points(300.0));
    let mut operations = vec![insert(None, page)];
    for row in 0..4000 {
        let mut style = sized(300.0, 10.0);
        (style.rgba, style.layout.display, style.layout.position) = (INK, Display::Block, Position::Static);
        operations.push(insert(Some(0), style));
        let own = operations.len() - 1;
        operations.push(insert(Some(own), text_leaf(Style::default(), font, &mut text, if row % 2 == 0 { "ab" } else { "cd" })));
    }
    let ids = apply(&mut document, &operations, &text);
    (document, ids, font)
}

#[test]
fn a_row_of_many_that_changes_has_its_run_found_again_and_no_other() {
    let (mut document, ids, font) = rows();
    document.set_paint_window(Some((20_000.0, 20_400.0)));
    let before = document.display_list();
    assert!((40..120).contains(&before.commands.len()), "{} commands", before.commands.len());
    // (The word of the row under the point, as wide as it.)
    assert_eq!(document.hit_test(150.0, 31_234.5), Some(ids[2 + 3123 * 2]));
    let mut text = String::new();
    let word = text_leaf(Style::default(), font, &mut text, "x");
    apply(&mut document, &[patch(ids[2 + 2010 * 2], fields::CONTENT, word)], &text);
    let after = document.display_list();
    assert_eq!(after.commands.len(), before.commands.len());
    assert_ne!(after.glyphs, before.glyphs);
}
