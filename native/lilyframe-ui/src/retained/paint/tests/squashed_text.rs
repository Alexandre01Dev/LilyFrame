//! A text under a scale that is not the same both ways: squashed, not made smaller (`UiDocument::is_mapped`).
use super::*;
use crate::retained::Transform;

/// A box scaled so in a page, with a word in a box of its own inside it, or none; and the ids: the box, what is in it.
fn scaled(a: f64, d: f64, word: Option<&str>) -> (UiDocument, Vec<NodeId>, u32) {
    let (mut document, font) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let own = Style { transform: Some(Transform { a, d, ..Transform::IDENTITY }), rgba: 0x3366_99ff, ..static_block(100.0, 50.0) };
    let mut text = String::new();
    let mut operations = vec![insert(None, root), insert(Some(0), own), insert(Some(1), Style { rgba: 0xff, ..static_block(80.0, 40.0) })];
    if let Some(word) = word {
        operations.push(insert(Some(2), text_leaf(Style::default(), font, &mut text, word)));
    }
    let ids = apply(&mut document, &operations, &text);
    (document, ids[1..].to_vec(), font)
}

/// The matrices pushed, the sizes the texts are set at, and the box's own rectangle.
fn drawn(document: &UiDocument, node: NodeId) -> (Vec<[f64; 6]>, Vec<f64>, Option<PaintRect>) {
    let list = document.display_list();
    let matrices = list.commands.iter().filter_map(|c| if let PaintCommand::PushTransform { matrix, .. } = c { Some(*matrix) } else { None }).collect();
    let sizes = list.commands.iter().filter_map(|c| if let PaintCommand::Text { font_size, .. } = c { Some(*font_size) } else { None }).collect();
    let own = list.commands.iter().find_map(|c| if let PaintCommand::Fill { node: of, rect, .. } = c { (*of == node).then_some(*rect) } else { None });
    (matrices, sizes, own)
}

#[test]
fn a_text_squashed_is_drawn_through_a_matrix_at_its_own_size() {
    let (document, ids, _) = scaled(1.0, 1.0, Some("Bo"));
    let own = drawn(&document, ids[0]).1;
    for (a, d) in [(1.14, 0.5), (1.0, 0.5), (0.5, 1.0)] {
        let (document, ids, _) = scaled(a, d, Some("Bo"));
        let (matrices, sizes, rect) = drawn(&document, ids[0]);
        assert_eq!(matrices.len(), 1, "{a} {d}");
        assert_eq!(matrices[0][..4], [a, 0.0, 0.0, d]);
        assert_eq!(sizes, own, "{a} {d}");
        assert_eq!(rect.map(|r| (r.width, r.height)), Some((100.0, 50.0)), "as laid out, inside the matrix");
    }
}

#[test]
fn the_same_scale_both_ways_or_one_without_a_text_stays_in_the_rectangles() {
    let (document, ids, _) = scaled(1.0, 1.0, Some("Bo"));
    let own = drawn(&document, ids[0]).1;
    let (document, ids, _) = scaled(0.5, 0.5, Some("Bo"));
    let (matrices, sizes, rect) = drawn(&document, ids[0]);
    assert!(matrices.is_empty());
    assert_eq!(sizes, vec![own[0] * 0.5]);
    assert_eq!(rect.map(|r| (r.width, r.height)), Some((50.0, 25.0)));
    // (A bar of progress: no text in it.)
    let (document, ids, _) = scaled(0.25, 1.0, None);
    let (matrices, _, rect) = drawn(&document, ids[0]);
    assert!(matrices.is_empty());
    assert_eq!(rect.map(|r| (r.width, r.height)), Some((25.0, 50.0)));
}

/// What is kept of a picture follows: a text put in a box squashed already, and taken out of it again.
#[test]
fn a_text_that_comes_and_goes_changes_how_its_box_is_drawn() {
    let (mut document, ids, font) = scaled(1.0, 0.5, None);
    assert!(drawn(&document, ids[0]).0.is_empty());
    let mut text = String::new();
    let word = text_leaf(Style::default(), font, &mut text, "Bo");
    let word = apply(&mut document, &[Mutation::Insert { parent: Some(NodeRef::Existing(ids[1])), before: None, style: word }], &text)[0];
    let (matrices, sizes, _) = drawn(&document, ids[0]);
    assert_eq!((matrices.len(), sizes.len()), (1, 1));
    apply(&mut document, &[Mutation::RemoveSubtree { target: NodeRef::Existing(word) }], "");
    assert_eq!(drawn(&document, ids[0]).0.len(), 0);
}
