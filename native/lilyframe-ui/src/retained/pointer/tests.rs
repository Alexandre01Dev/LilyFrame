use super::super::test_styles::{Direction, Fixed, Patch};
use super::super::{Mutation, NodeRef, Style};
use super::*;

fn style(width: f64, height: f64) -> Fixed {
    Fixed {
        rgba: 0,
        ..super::super::test_styles::style(width, height)
    }
}

fn insert(parent: Option<NodeRef>, style: impl Into<Style>) -> Mutation {
    Mutation::Insert {
        parent,
        before: None,
        style: style.into(),
    }
}

/// Root 100×100 with padding 10; children A and B (30×30) share the edge x = 40; A has A1 (10×10).
fn scene() -> (UiDocument, [NodeId; 4]) {
    let mut document = UiDocument::new().unwrap();
    let result = document
        .apply_batch(
            0,
            &[
                insert(
                    None,
                    Fixed {
                        padding: 10.0,
                        ..style(100.0, 100.0)
                    },
                ),
                insert(Some(NodeRef::Inserted(0)), style(30.0, 30.0)),
                insert(Some(NodeRef::Inserted(0)), style(30.0, 30.0)),
                insert(Some(NodeRef::Inserted(1)), style(10.0, 10.0)),
            ],
        )
        .unwrap();
    let ids: Vec<NodeId> = result
        .inserted_ids
        .into_iter()
        .map(Option::unwrap)
        .collect();
    (document, [ids[0], ids[1], ids[2], ids[3]])
}

fn moved(pointer: u32, x: f64, y: f64) -> PointerInput {
    PointerInput {
        action: PointerAction::Move,
        pointer,
        button: 0,
        x,
        y,
    }
}

fn pressed(action: PointerAction, pointer: u32, button: u32, x: f64, y: f64) -> PointerInput {
    PointerInput {
        action,
        pointer,
        button,
        x,
        y,
    }
}

fn left(pointer: u32) -> PointerInput {
    PointerInput {
        action: PointerAction::Leave,
        pointer,
        button: 0,
        x: 0.0,
        y: 0.0,
    }
}

fn summary(events: &[PointerEvent]) -> Vec<(PointerEventKind, NodeId)> {
    events
        .iter()
        .map(|event| (event.kind, event.target))
        .collect()
}

#[test]
fn hit_testing_finds_the_topmost_box_with_half_open_edges() {
    let (mut document, [root, a, b, a1]) = scene();
    assert_eq!(document.hit_test(5.0, 5.0), Some(root)); // padding belongs to the root
    assert_eq!(document.hit_test(10.0, 10.0), Some(a1)); // inclusive left/top edge
    assert_eq!(document.hit_test(20.0, 15.0), Some(a)); // exclusive right edge of A1
    assert_eq!(document.hit_test(39.999, 20.0), Some(a));
    assert_eq!(document.hit_test(40.0, 20.0), Some(b)); // the shared edge belongs to B only
    assert_eq!(document.hit_test(99.999, 99.999), Some(root));
    for (x, y) in [
        (100.0, 50.0),
        (50.0, 100.0),
        (-0.001, 0.0),
        (f64::NAN, 1.0),
        (1.0, f64::INFINITY),
    ] {
        assert_eq!(document.hit_test(x, y), None, "({x}, {y})");
    }
    // Hit-testing follows committed edits.
    document
        .apply_batch(
            document.document_revision(),
            &[Mutation::Move {
                target: NodeRef::Existing(b),
                parent: NodeRef::Existing(root),
                before: Some(NodeRef::Existing(a)),
            }],
        )
        .unwrap();
    assert_eq!(document.hit_test(15.0, 15.0), Some(b));
    assert_eq!(document.hit_test(45.0, 15.0), Some(a1));
    assert_eq!(UiDocument::new().unwrap().hit_test(0.0, 0.0), None);
}

#[test]
fn hit_testing_matches_a_brute_force_scan_of_the_painter_order() {
    let mut document = UiDocument::new().unwrap();
    let mut operations = vec![insert(
        None,
        Fixed {
            padding: 3.0,
            gap: 2.0,
            ..style(400.0, 300.0)
        },
    )];
    for panel in 0..6 {
        let index = operations.len();
        operations.push(insert(
            Some(NodeRef::Inserted(0)),
            Fixed {
                direction: Direction::Column,
                padding: (panel % 3) as f64,
                gap: 1.0,
                ..style(50.0, 200.0)
            },
        ));
        for leaf in 0..8 {
            operations.push(insert(
                Some(NodeRef::Inserted(index)),
                style(10.0 + leaf as f64, 7.0 + (leaf % 3) as f64),
            ));
        }
    }
    document.apply_batch(0, &operations).unwrap();
    let rects = document.snapshot().rects.to_vec();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    for _ in 0..5000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        // Quarter-unit grid, so edges are hit exactly as well as interiors.
        let x = (state % 1700) as f64 / 4.0 - 5.0;
        let y = ((state >> 20) % 1300) as f64 / 4.0 - 5.0;
        let expected = rects
            .iter()
            .rev()
            .find(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
            .map(|r| r.id);
        assert_eq!(document.hit_test(x, y), expected, "({x}, {y})");
    }
}

#[test]
fn moves_enter_outermost_first_and_leave_deepest_first() {
    let (mut document, [root, a, b, a1]) = scene();
    let events = document
        .dispatch_pointer(&[moved(7, 15.0, 15.0)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (PointerEventKind::Enter, root),
            (PointerEventKind::Enter, a),
            (PointerEventKind::Enter, a1),
            (PointerEventKind::Move, a1),
        ]
    );
    assert_eq!((events[3].local_x, events[3].local_y), (5.0, 5.0));
    assert_eq!((events[0].local_x, events[1].local_x), (15.0, 5.0));
    assert!(
        events
            .iter()
            .all(|event| event.pointer == 7 && event.input == 0)
    );

    // Within A1: only a move. Then to B: leave A1 and A, enter B. Then off the root: leave all.
    let events = document
        .dispatch_pointer(&[
            moved(7, 16.0, 16.0),
            moved(7, 45.0, 15.0),
            moved(7, 200.0, 5.0),
        ])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (PointerEventKind::Move, a1),
            (PointerEventKind::Leave, a1),
            (PointerEventKind::Leave, a),
            (PointerEventKind::Enter, b),
            (PointerEventKind::Move, b),
            (PointerEventKind::Leave, b),
            (PointerEventKind::Leave, root),
        ]
    );
    assert_eq!(
        events.iter().map(|event| event.input).collect::<Vec<_>>(),
        [0, 1, 1, 1, 1, 2, 2]
    );
    // Off the surface with no button pressed, nothing is left to remember.
    assert_eq!(document.tracked_pointers(), 0);
}

#[test]
fn buttons_are_tracked_and_out_of_sequence_presses_are_rejected_atomically() {
    let (mut document, [root, a, _, a1]) = scene();
    let events = document
        .dispatch_pointer(&[
            pressed(PointerAction::Down, 1, 0, 15.0, 15.0),
            pressed(PointerAction::Down, 1, 2, 15.0, 15.0),
        ])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (PointerEventKind::Enter, root),
            (PointerEventKind::Enter, a),
            (PointerEventKind::Enter, a1),
            // The first button presses the hover chain, outermost first; the second presses nothing new.
            (PointerEventKind::Press, root),
            (PointerEventKind::Press, a),
            (PointerEventKind::Press, a1),
            (PointerEventKind::Down, a1),
            (PointerEventKind::Down, a1),
        ]
    );
    assert_eq!((events[6].button, events[6].buttons), (0, 1));
    assert_eq!((events[7].button, events[7].buttons), (2, 0b101));
    assert!(document.interaction_state(a).pressed && document.interaction_state(a).hovered);
    assert_eq!(events[0].buttons, 1); // mask after the input that produced the event

    // A pressed button cannot be pressed again; the valid move before it is not applied either.
    let failure = document
        .dispatch_pointer(&[
            moved(1, 25.0, 25.0),
            pressed(PointerAction::Down, 1, 0, 25.0, 25.0),
        ])
        .unwrap_err();
    assert_eq!(
        failure,
        PointerFailure {
            error: PointerError::PointerSequence,
            input: Some(1),
        }
    );
    let events = document
        .dispatch_pointer(&[pressed(PointerAction::Up, 1, 0, 15.0, 15.0)])
        .unwrap()
        .to_vec();
    // A click on release; button 2 still holds the press.
    assert_eq!(
        summary(&events),
        [(PointerEventKind::Up, a1), (PointerEventKind::Click, a1)]
    );
    assert_eq!(events[0].buttons, 0b100);
    assert_eq!(events[1].button, 0);
    assert!(document.interaction_state(a1).pressed);
    assert_eq!(
        document
            .dispatch_pointer(&[pressed(PointerAction::Up, 1, 0, 15.0, 15.0)])
            .unwrap_err()
            .error,
        PointerError::PointerSequence
    );

    for malformed in [
        pressed(PointerAction::Down, 1, MAX_BUTTONS, 15.0, 15.0),
        pressed(PointerAction::Move, 1, 1, 15.0, 15.0),
        pressed(PointerAction::Leave, 1, 1, 0.0, 0.0),
        moved(1, f64::NAN, 0.0),
        moved(1, 0.0, f64::NEG_INFINITY),
    ] {
        let failure = document
            .dispatch_pointer(&[moved(1, 15.0, 15.0), malformed])
            .unwrap_err();
        assert_eq!(failure.error, PointerError::MalformedInput);
        assert_eq!(failure.input, Some(1));
    }
    // A pointer keeps its state while a button is pressed, even off the root.
    document
        .dispatch_pointer(&[moved(1, 500.0, 500.0)])
        .unwrap();
    assert_eq!(document.tracked_pointers(), 1);
}

#[test]
fn leave_releases_everything_and_unknown_pointers_are_ignored() {
    let (mut document, [root, a, _, a1]) = scene();
    document
        .dispatch_pointer(&[pressed(PointerAction::Down, 3, 1, 12.0, 12.0)])
        .unwrap();
    let events = document.dispatch_pointer(&[left(3)]).unwrap().to_vec();
    assert_eq!(
        summary(&events),
        [
            (PointerEventKind::Release, a1),
            (PointerEventKind::Release, a),
            (PointerEventKind::Release, root),
            (PointerEventKind::Leave, a1),
            (PointerEventKind::Leave, a),
            (PointerEventKind::Leave, root),
        ]
    );
    assert!(
        events
            .iter()
            .all(|event| event.buttons == 0 && event.x == 0.0)
    );
    assert_eq!(document.tracked_pointers(), 0);
    assert!(document.dispatch_pointer(&[left(99)]).unwrap().is_empty());
    // After a leave the same identifier starts fresh, buttons released.
    document
        .dispatch_pointer(&[pressed(PointerAction::Down, 3, 1, 12.0, 12.0)])
        .unwrap();
}

#[test]
fn nodes_removed_while_hovered_are_left_with_a_removed_flag() {
    let (mut document, [root, a, b, a1]) = scene();
    document.dispatch_pointer(&[moved(1, 15.0, 15.0)]).unwrap();
    document
        .apply_batch(
            document.document_revision(),
            &[Mutation::RemoveSubtree {
                target: NodeRef::Existing(a),
            }],
        )
        .unwrap();
    // B shifted left into the pointer's position.
    let events = document
        .dispatch_pointer(&[moved(1, 15.0, 15.0)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (PointerEventKind::Leave, a1),
            (PointerEventKind::Leave, a),
            (PointerEventKind::Enter, b),
            (PointerEventKind::Move, b),
        ]
    );
    assert!(events[0].target_removed && events[1].target_removed);
    assert_eq!((events[0].local_x, events[0].local_y), (0.0, 0.0));
    assert!(!events[2].target_removed);
    assert_eq!(events[2].local_x, 5.0);
    assert_ne!(events[2].target, root);
}

#[test]
fn pointers_are_independent_and_bounded() {
    let (mut document, [root, a, b, _]) = scene();
    let inputs: Vec<PointerInput> = (0..MAX_POINTERS as u32)
        .map(|pointer| moved(pointer, 45.0, 5.0 + pointer as f64))
        .collect();
    let events = document.dispatch_pointer(&inputs).unwrap().to_vec();
    assert_eq!(document.tracked_pointers(), MAX_POINTERS);
    // Pointers 0..5 hover the root's padding; 5.. hover B.
    assert_eq!(
        summary(&events[..2]),
        [
            (PointerEventKind::Enter, root),
            (PointerEventKind::Move, root)
        ]
    );
    let failure = document
        .dispatch_pointer(&[moved(0, 15.0, 15.0), moved(1000, 15.0, 15.0)])
        .unwrap_err();
    assert_eq!(
        failure,
        PointerFailure {
            error: PointerError::PointerLimit,
            input: Some(1),
        }
    );
    // Pointer 0 did not move: its next move enters A from the root.
    let events = document
        .dispatch_pointer(&[moved(0, 15.0, 25.0)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [(PointerEventKind::Enter, a), (PointerEventKind::Move, a)]
    );
    // A tracked pointer leaving frees room for a new one.
    document.dispatch_pointer(&[left(15)]).unwrap();
    let events = document
        .dispatch_pointer(&[moved(1000, 45.0, 15.0)])
        .unwrap()
        .to_vec();
    assert_eq!(summary(&events)[2], (PointerEventKind::Move, b));

    let too_many = vec![left(1); MAX_POINTER_INPUTS + 1];
    assert_eq!(
        document.dispatch_pointer(&too_many).unwrap_err(),
        PointerFailure {
            error: PointerError::InvalidCount,
            input: None,
        }
    );
}

#[test]
fn a_discarded_pointer_batch_leaves_committed_state_unchanged() {
    let (mut document, [root, a, _, a1]) = scene();
    assert_eq!(document.stage_pointer(&[moved(1, 15.0, 15.0)]).unwrap(), 4);
    document.discard_pointer();
    assert_eq!(document.tracked_pointers(), 0);
    let events = document
        .dispatch_pointer(&[moved(1, 15.0, 15.0)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events)[..3],
        [
            (PointerEventKind::Enter, root),
            (PointerEventKind::Enter, a),
            (PointerEventKind::Enter, a1),
        ]
    );
    // Patching a style does not move the pointer state; hover updates on the next input only.
    document
        .apply_batch(
            document.document_revision(),
            &[Mutation::Patch {
                target: NodeRef::Existing(a1),
                fields: Patch {
                    width: Some(4.0),
                    ..Patch::default()
                }
                .into(),
            }],
        )
        .unwrap();
    let events = document
        .dispatch_pointer(&[moved(1, 15.0, 15.0)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [(PointerEventKind::Leave, a1), (PointerEventKind::Move, a)]
    );
}

#[test]
fn a_box_transformed_after_its_layout_is_found_where_it_is_drawn() {
    use super::super::{StylePatch, Transform, fields};
    let (mut document, [root, a, _, a1]) = scene();
    document.verify_commits = true;
    assert_eq!(document.hit_test(15.0, 15.0), Some(a1));
    // Out of the box it is in, by a patch of its transformation alone.
    let moved = Style { transform: Some(Transform { e: 50.0, f: 60.0, ..Transform::IDENTITY }), ..document.style_of(a1).copied().unwrap() };
    let patch = Mutation::Patch { target: NodeRef::Existing(a1), fields: StylePatch { fields: fields::POSITION, style: moved, ..StylePatch::default() } };
    document.apply_batch(document.document_revision(), &[patch]).unwrap();
    assert_eq!(document.hit_test(65.0, 75.0), Some(a1));
    assert_eq!(document.hit_test(15.0, 15.0), Some(a));
    assert_eq!(document.hit_test(90.0, 90.0), Some(root));
}
