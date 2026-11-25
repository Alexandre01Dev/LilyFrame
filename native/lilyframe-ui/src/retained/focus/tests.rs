use super::*;
use crate::flex::tests::Seeded;
use crate::flex::{self, Align, BoxSizing, Length};
use crate::retained::{
    Mutation, NodeRef, PointerAction, PointerEventKind, PointerInput, Style, StylePatch, access,
    semantic_fields,
};
use crate::test_alloc::allocations;

fn sized(width: f64, height: f64) -> Style {
    Style {
        layout: flex::Style {
            width: Length::Points(width),
            height: Length::Points(height),
            shrink: 0.0,
            box_sizing: BoxSizing::BorderBox,
            align_items: Align::FlexStart,
            ..flex::Style::DEFAULT
        },
        ..Style::default()
    }
}

fn focusable(index: i32) -> Style {
    Style {
        focus: Some(index),
        ..sized(10.0, 10.0)
    }
}

fn insert(parent: Option<usize>, style: Style) -> Mutation {
    Mutation::Insert {
        parent: parent.map(NodeRef::Inserted),
        before: None,
        style,
    }
}

fn build(operations: &[Mutation]) -> (UiDocument, Vec<NodeId>) {
    let mut document = UiDocument::new().unwrap();
    let ids = document
        .apply_batch(0, operations)
        .unwrap()
        .inserted_ids
        .into_iter()
        .map(Option::unwrap)
        .collect();
    (document, ids)
}

fn key(action: KeyAction) -> KeyInput {
    KeyInput {
        action,
        key: 0,
        modifiers: 0,
        codepoint: 0,
        repeat: false,
    }
}

fn summary(events: &[KeyEvent]) -> Vec<(KeyEventKind, NodeId)> {
    events
        .iter()
        .map(|event| (event.kind, event.target))
        .collect()
}

/// Root; 1: tab 2; 2: tab 1; 3: tab 0; 4: tab -1; 5: tab 0 disabled; 6: hidden, holding 7: tab 0; 8: a plain
/// container holding 9: tab 0; 10: tab 1.
fn ordered() -> (UiDocument, Vec<NodeId>) {
    let mut hidden = sized(10.0, 10.0);
    hidden.layout.display = flex::Display::None;
    let mut disabled = focusable(0);
    disabled.access = access::DISABLED;
    build(&[
        insert(None, sized(400.0, 100.0)),
        insert(Some(0), focusable(2)),
        insert(Some(0), focusable(1)),
        insert(Some(0), focusable(0)),
        insert(Some(0), focusable(-1)),
        insert(Some(0), disabled),
        insert(Some(0), hidden),
        insert(Some(6), focusable(0)),
        insert(Some(0), sized(50.0, 50.0)),
        insert(Some(8), focusable(0)),
        insert(Some(0), focusable(1)),
    ])
}

#[test]
fn tab_order_is_htmls_and_wraps_around() {
    let (mut document, ids) = ordered();
    // Positive indices first by index then tree order (2, 10, 1), then index 0 in tree order (3, 9).
    let order = [ids[2], ids[10], ids[1], ids[3], ids[9]];
    let mut seen = Vec::new();
    for _ in 0..7 {
        let events = document
            .dispatch_keys(&[key(KeyAction::FocusNext)])
            .unwrap()
            .to_vec();
        let focus_in = events.last().unwrap();
        assert_eq!(focus_in.kind, KeyEventKind::FocusIn);
        assert!(focus_in.focus_visible);
        seen.push(focus_in.target);
    }
    assert_eq!(seen, [&order[..], &order[..2]].concat());
    assert!(document.focus_visible());
    // Backwards from ids[10] (focused now): ids[2], then wrap to the last, ids[9], then ids[3].
    let mut back = Vec::new();
    for _ in 0..3 {
        let events = document
            .dispatch_keys(&[key(KeyAction::FocusPrevious)])
            .unwrap()
            .to_vec();
        back.push(events.last().unwrap().target);
    }
    assert_eq!(back, [ids[2], ids[9], ids[3]]);
    // From a node outside the order (tab -1), Tab continues after its tree position.
    document
        .dispatch_keys(&[key(KeyAction::Focus {
            node: ids[4],
            visible: false,
        })])
        .unwrap();
    assert!(!document.focus_visible());
    let events = document
        .dispatch_keys(&[key(KeyAction::FocusNext)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (KeyEventKind::FocusOut, ids[4]),
            (KeyEventKind::FocusIn, ids[9])
        ]
    );
    // Disabled, hidden and plain nodes do not take focus.
    for node in [ids[5], ids[7], ids[8], ids[0]] {
        assert!(!document.takes_focus(node));
        let failure = document
            .dispatch_keys(&[
                key(KeyAction::Blur),
                key(KeyAction::Focus {
                    node,
                    visible: true,
                }),
            ])
            .unwrap_err();
        assert_eq!(
            failure,
            KeyFailure {
                error: KeyError::NotFocusable,
                input: Some(1)
            }
        );
        // The blur before it was not applied either.
        assert_eq!(document.focused(), Some(ids[9]));
    }
}

#[test]
fn keys_go_to_the_focus_and_bubble_or_to_the_root() {
    let (mut document, ids) = build(&[
        insert(None, sized(100.0, 100.0)),
        insert(Some(0), sized(50.0, 50.0)),
        insert(Some(1), focusable(0)),
    ]);
    let pressed = KeyInput {
        key: 65,
        modifiers: 2,
        repeat: true,
        ..key(KeyAction::Down)
    };
    // Nothing focused: the root takes the key, with a path of itself.
    let events = document.dispatch_keys(&[pressed]).unwrap().to_vec();
    assert_eq!(summary(&events), [(KeyEventKind::KeyDown, ids[0])]);
    assert_eq!(
        (events[0].key, events[0].modifiers, events[0].repeat),
        (65, 2, true)
    );
    assert_eq!(document.last_key_paths(), [ids[0]]);

    let typed = KeyInput {
        codepoint: 'é' as u32,
        ..key(KeyAction::Text)
    };
    let released = KeyInput {
        key: 65,
        ..key(KeyAction::Up)
    };
    let events = document
        .dispatch_keys(&[key(KeyAction::FocusNext), typed, released])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (KeyEventKind::FocusIn, ids[2]),
            (KeyEventKind::Text, ids[2]),
            (KeyEventKind::KeyUp, ids[2]),
        ]
    );
    assert_eq!((events[1].codepoint, events[1].input), ('é' as u32, 1));
    assert!(events[1].focus_visible);
    let path = |event: &KeyEvent| {
        let start = event.path_start as usize;
        document.last_key_paths()[start..start + event.path_length as usize].to_vec()
    };
    assert_eq!(path(&events[1]), [ids[2], ids[1], ids[0]]);
    assert_eq!(path(&events[2]), [ids[2], ids[1], ids[0]]);
    assert_eq!(events[0].path_length, 0);

    // A codepoint that is no character fails the batch, which changes nothing.
    let bad = KeyInput {
        codepoint: 0xd800,
        ..key(KeyAction::Text)
    };
    let failure = document
        .dispatch_keys(&[key(KeyAction::Blur), bad])
        .unwrap_err();
    assert_eq!(failure.error, KeyError::MalformedInput);
    assert_eq!(document.focused(), Some(ids[2]));
}

#[test]
fn a_press_focuses_the_deepest_node_that_takes_focus_or_blurs() {
    // A button (focusable) holding a label (not), and a plain panel.
    let (mut document, ids) = build(&[
        insert(None, sized(200.0, 100.0)),
        insert(
            Some(0),
            Style {
                focus: Some(0),
                ..sized(100.0, 100.0)
            },
        ),
        insert(Some(1), sized(40.0, 40.0)),
        insert(Some(0), sized(100.0, 100.0)),
    ]);
    let down = |x: f64| PointerInput {
        action: PointerAction::Down,
        pointer: 1,
        button: 0,
        x,
        y: 10.0,
    };
    let up = |x: f64| PointerInput {
        action: PointerAction::Up,
        ..down(x)
    };
    // On the label: the button takes the focus, after the Down, not visibly.
    let events = document
        .dispatch_pointer(&[down(10.0), up(10.0)])
        .unwrap()
        .to_vec();
    let focus: Vec<(PointerEventKind, NodeId)> = events
        .iter()
        .filter(|event| {
            matches!(
                event.kind,
                PointerEventKind::FocusIn | PointerEventKind::FocusOut
            )
        })
        .map(|event| (event.kind, event.target))
        .collect();
    assert_eq!(focus, [(PointerEventKind::FocusIn, ids[1])]);
    let down_at = events
        .iter()
        .position(|event| event.kind == PointerEventKind::Down);
    let focus_at = events
        .iter()
        .position(|event| event.kind == PointerEventKind::FocusIn);
    assert!(down_at < focus_at);
    assert_eq!(document.focused(), Some(ids[1]));
    assert!(!document.focus_visible());
    let state = document.interaction_state(ids[1]);
    assert!(state.focused && state.focus_within && !state.focus_visible);
    assert!(document.interaction_state(ids[0]).focus_within);
    assert!(!document.interaction_state(ids[2]).focus_within);

    // On the plain panel: blur.
    let events = document
        .dispatch_pointer(&[down(150.0), up(150.0)])
        .unwrap()
        .to_vec();
    assert!(
        events
            .iter()
            .any(|event| event.kind == PointerEventKind::FocusOut && event.target == ids[1])
    );
    assert_eq!(document.focused(), None);
}

#[test]
fn a_focus_lost_by_removal_or_style_is_reported_by_the_next_batch() {
    let (mut document, ids) = build(&[
        insert(None, sized(100.0, 100.0)),
        insert(Some(0), focusable(0)),
        insert(Some(0), focusable(0)),
    ]);
    document
        .dispatch_keys(&[key(KeyAction::FocusNext)])
        .unwrap();
    assert_eq!(document.focused(), Some(ids[1]));
    // Disabled: no longer focused at once; the next batch reports it, not removed.
    let disabled = Style {
        access: access::DISABLED,
        ..Style::default()
    };
    let revision = document.document_revision();
    document
        .apply_batch(
            revision,
            &[Mutation::Patch {
                target: NodeRef::Existing(ids[1]),
                fields: StylePatch {
                    fields: 0,
                    semantics: semantic_fields::ROLE,
                    extras: 0,
                    style: disabled,
                },
            }],
        )
        .unwrap();
    assert_eq!(document.focused(), None);
    let events = document
        .dispatch_keys(&[key(KeyAction::FocusNext)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (KeyEventKind::FocusOut, ids[1]),
            (KeyEventKind::FocusIn, ids[2])
        ]
    );
    assert!(!events[0].target_removed);
    // Removed: reported with the flag.
    let revision = document.document_revision();
    document
        .apply_batch(
            revision,
            &[Mutation::RemoveSubtree {
                target: NodeRef::Existing(ids[2]),
            }],
        )
        .unwrap();
    let events = document
        .dispatch_keys(&[key(KeyAction::Down)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (KeyEventKind::FocusOut, ids[2]),
            (KeyEventKind::KeyDown, ids[0])
        ]
    );
    assert!(events[0].target_removed);
    assert!(document.dispatch_keys(&[]).unwrap().is_empty());
}

#[test]
fn seeded_documents_tab_through_an_independently_sorted_order() {
    fn visit(
        node: usize,
        parents: &[Option<usize>],
        operations: &[Mutation],
        order: &mut Vec<usize>,
    ) {
        let Mutation::Insert { style, .. } = operations[node] else {
            unreachable!()
        };
        if style.layout.display == flex::Display::None {
            return;
        }
        order.push(node);
        for child in 0..parents.len() {
            if parents[child] == Some(node) {
                visit(child, parents, operations, order);
            }
        }
    }
    let mut random = Seeded(0x7ab0_4de5);
    let mut tabbed = 0;
    for _document in 0..30 {
        let count = random.next(2, 60) as usize;
        let mut operations = vec![insert(None, sized(500.0, 500.0))];
        let mut parents = vec![None];
        for index in 1..count {
            let parent = random.next(0, index as u64) as usize;
            parents.push(Some(parent));
            let mut style = sized(10.0, 10.0);
            style.focus = match random.next(0, 5) {
                0 => None,
                1 => Some(-1),
                2 => Some(random.next(1, 4) as i32),
                _ => Some(0),
            };
            if random.next(0, 8) == 0 {
                style.access = access::DISABLED;
            }
            if random.next(0, 10) == 0 {
                style.layout.display = flex::Display::None;
            }
            operations.push(insert(Some(parent), style));
        }
        let (mut document, ids) = build(&operations);
        // Independently: tree order by recursion over the operations, hidden subtrees skipped, then a sort.
        let mut tree = Vec::new();
        visit(0, &parents, &operations, &mut tree);
        let mut expected: Vec<(u8, i32, usize)> = tree
            .iter()
            .enumerate()
            .filter_map(|(position, &node)| {
                let Mutation::Insert { style, .. } = operations[node] else {
                    unreachable!()
                };
                let index = style.focus.filter(|&index| index >= 0)?;
                (style.access & access::DISABLED == 0).then_some((
                    u8::from(index == 0),
                    index,
                    position,
                ))
            })
            .collect();
        expected.sort();
        let expected: Vec<NodeId> = expected
            .iter()
            .map(|&(_, _, position)| ids[tree[position]])
            .collect();
        let mut forward = Vec::new();
        for _ in 0..expected.len() + 1 {
            document
                .dispatch_keys(&[key(KeyAction::FocusNext)])
                .unwrap();
            forward.extend(document.focused());
        }
        if expected.is_empty() {
            assert!(forward.is_empty());
            continue;
        }
        tabbed += expected.len();
        assert_eq!(forward[..expected.len()], expected[..]);
        assert_eq!(forward[expected.len()], expected[0]);
        let mut backward = Vec::new();
        for _ in 0..expected.len() {
            document
                .dispatch_keys(&[key(KeyAction::FocusPrevious)])
                .unwrap();
            backward.extend(document.focused());
        }
        // From expected[0]: the last, then backwards to expected[0].
        let mut reversed = expected.clone();
        reversed.reverse();
        assert_eq!(backward, reversed);
    }
    assert!(tabbed > 200, "{tabbed}");
}

#[test]
fn steady_key_batches_allocate_nothing() {
    let (mut document, _) = ordered();
    let typed = KeyInput {
        codepoint: 'a' as u32,
        ..key(KeyAction::Text)
    };
    let batch = [
        key(KeyAction::FocusNext),
        key(KeyAction::Down),
        typed,
        key(KeyAction::Up),
        key(KeyAction::FocusPrevious),
    ];
    for _ in 0..4 {
        document.dispatch_keys(&batch).unwrap();
    }
    let before = allocations();
    for _ in 0..100 {
        document.dispatch_keys(&batch).unwrap();
    }
    assert_eq!(allocations(), before);
}
