//! Transformed boxes the columns break, drawn part after part (`retained::parts`): how often the document is gone through.
use super::*;
use crate::flex::{Multicol, multicol_flags};
use crate::retained::Transform;

const TURN: Transform = Transform { a: 0.8, b: 0.6, c: -0.6, d: 0.8, ..Transform::IDENTITY };

/// Columns 10 wide and 10 high that hold what `inside` adds under them.
fn in_columns(inside: impl FnOnce(&mut Vec<Mutation>)) -> (UiDocument, Vec<NodeId>) {
    let (mut document, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut columns = static_block(100.0, 10.0);
    columns.layout.column_gap = Length::Points(0.0);
    columns.multicol = Some(Multicol { width: 10.0, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    let mut operations = vec![insert(None, root), insert(Some(0), columns)];
    inside(&mut operations);
    let ids = apply(&mut document, &operations, "");
    (document, ids)
}

fn turned(height: f64) -> Style {
    Style { transform: Some(TURN), rgba: 0x3366_99ff, ..static_block(10.0, height) }
}

/// How many times `node` is filled and its transformation pushed.
fn drawn(document: &UiDocument, node: NodeId) -> (usize, usize) {
    let list = document.display_list();
    let count = |found: &dyn Fn(&PaintCommand) -> bool| list.commands.iter().filter(|command| found(command)).count();
    (
        count(&|command| matches!(command, PaintCommand::Fill { node: of, .. } if *of == node)),
        count(&|command| matches!(command, PaintCommand::PushTransform { node: of, .. } if *of == node)),
    )
}

/// Eight turned boxes in one another, in 30 columns: each is drawn once a column, in the part of the box around it that has it
/// there, not once for each part of every box around it.
#[test]
fn a_box_in_another_is_drawn_once_in_each_part() {
    let (document, ids) = in_columns(|operations| {
        for depth in 0..8 {
            operations.push(insert(Some(depth + 1), turned(300.0)));
        }
    });
    for id in &ids[2..] {
        assert_eq!(drawn(&document, *id), (30, 30));
    }
}

/// Past the times a paint may go through its document again, or past 64 parts, a box is drawn once, all its fragments through
/// the transformation about the whole of it.
#[test]
fn a_box_of_too_many_parts_is_drawn_once() {
    let two = || {
        in_columns(|operations| {
            for _ in 0..2 {
                operations.push(insert(Some(1), turned(30.0)));
            }
        })
    };
    let (document, ids) = two();
    assert_eq!([drawn(&document, ids[2]), drawn(&document, ids[3])], [(3, 3), (3, 3)]);
    super::super::PARTS_PASSES.set(Some(3));
    let left = [drawn(&document, ids[2]), drawn(&document, ids[3])];
    super::super::PARTS_PASSES.set(None);
    assert_eq!(left, [(3, 3), (3, 1)], "two more for the first, one left for the second");
    for (parts, pushed) in [(64, 64), (65, 1)] {
        let (document, ids) = in_columns(|operations| operations.push(insert(Some(1), turned(10.0 * parts as f64))));
        assert_eq!(drawn(&document, ids[2]), (parts, pushed));
    }
}
