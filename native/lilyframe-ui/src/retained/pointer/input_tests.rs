//! Input (document ABI 5): hit-testing as the display list draws, press, click and release, bubbling paths.

use super::super::{Corners, Mutation, NodeRef, Style, StylePatch, fields};
use super::*;
use crate::flex::tests::Seeded;
use crate::flex::{self, Align, BoxSizing, Edges, FlexDirection, Length};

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

fn corners(radius: f64) -> Corners {
    Corners {
        top_left: radius,
        top_right: radius,
        bottom_right: radius,
        bottom_left: radius,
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

fn input(action: PointerAction, button: u32, x: f64, y: f64) -> PointerInput {
    PointerInput {
        action,
        pointer: 1,
        button,
        x,
        y,
    }
}

fn summary(events: &[PointerEvent]) -> Vec<(PointerEventKind, NodeId)> {
    events
        .iter()
        .map(|event| (event.kind, event.target))
        .collect()
}

/// A path as the event records it: target first.
fn path_of(document: &UiDocument, event: &PointerEvent) -> Vec<NodeId> {
    let start = event.path_start as usize;
    document.last_pointer_paths()[start..start + event.path_length as usize].to_vec()
}

#[test]
fn clips_rounded_corners_and_hidden_nodes_are_not_hit() {
    // A 100x100 panel, border 2, radius 20, clipping; its child overflows to the right; a hidden sibling.
    let mut panel = sized(100.0, 100.0);
    panel.layout.border = Edges {
        left: 2.0,
        top: 2.0,
        right: 2.0,
        bottom: 2.0,
    };
    panel.radii = corners(20.0);
    panel.layout.overflow = Overflow::Hidden;
    let mut hidden = sized(30.0, 30.0);
    hidden.layout.display = Display::None;
    let (document, ids) = build(&[
        insert(None, sized(300.0, 300.0)),
        insert(Some(0), panel),
        insert(Some(1), sized(150.0, 50.0)),
        insert(Some(0), hidden),
    ]);
    let [root, panel, child, _] = [ids[0], ids[1], ids[2], ids[3]];
    // Inside the clip: the child.
    assert_eq!(document.hit_test(50.0, 20.0), Some(child));
    // The child's box goes on to x = 152, but the panel clips it at its padding box (x < 98): the root.
    assert_eq!(document.hit_test(120.0, 20.0), Some(root));
    // On the panel's border, inside its box but outside the clip: the panel, not the child.
    assert_eq!(document.hit_test(99.0, 30.0), Some(panel));
    // The panel's rounded corner (radius 20 about (20, 20)): (1, 1) and (4, 4) are outside it.
    assert_eq!(document.hit_test(1.0, 1.0), Some(root));
    assert_eq!(document.hit_test(4.0, 4.0), Some(root));
    // The clip's inner radius is 18 about the same center: (6, 6), 19.8 away, is the panel's corner band; (8, 8),
    // 17 away, is inside the clip, on the child.
    assert_eq!(document.hit_test(6.0, 6.0), Some(panel));
    assert_eq!(document.hit_test(8.0, 8.0), Some(child));
    // The hidden sibling is never hit (it was placed at the root's origin with an empty box).
    assert_eq!(document.hit_test(150.0, 150.0), Some(root));
}

/// An independent hit test: every node in painter order (the reference painter's, CSS 2 Appendix E), the last
/// that contains the point and is not clipped away or hidden by an ancestor, each box where it is drawn (moved by the
/// scroll offsets of the boxes it is inside, summed along its ancestors).
fn brute_force(document: &UiDocument, x: f64, y: f64) -> Option<NodeId> {
    let mut found = None;
    for slot in crate::retained::paint::tests::reference_order(document) {
        let id = document.id_of(slot);
        let mut visible = true;
        let mut current = Some(slot);
        let mut is_self = true;
        // Past a fixed box (the node or one between it and the ancestor): no clip but the root's applies.
        let mut escaped = false;
        while let Some(index) = current {
            let style = &document.styles[index as usize];
            let node = document.slots[index as usize].node.unwrap();
            let laid = node.rect.unwrap();
            // Moved by the offsets above it, up to the nearest fixed box it is or is in.
            let mut shift = (0.0, 0.0);
            let mut below = index;
            while document.styles[below as usize].layout.position != flex::Position::Fixed
                && let Some(ancestor) = document.slots[below as usize].node.unwrap().parent
            {
                let state = document.scroll(document.id_of(ancestor)).unwrap();
                shift = (shift.0 + state.x, shift.1 + state.y);
                below = ancestor;
            }
            let area = Rect {
                x: laid.x - shift.0,
                y: laid.y - shift.1,
                ..laid
            };
            if style.layout.display == Display::None {
                visible = false;
            }
            let radii = clamped_radii(document, index, area);
            if is_self {
                visible &= contains_rounded(area, radii, x, y);
            } else if style.layout.overflow != Overflow::Visible
                && (!escaped || node.parent.is_none())
            {
                let border = style.layout.border;
                let padding_box = Rect {
                    x: area.x + border.left,
                    y: area.y + border.top,
                    width: (area.width - border.horizontal()).max(0.0),
                    height: (area.height - border.vertical()).max(0.0),
                };
                visible &= contains_rounded(padding_box, inner(radii, border), x, y);
            }
            escaped |= style.layout.position == flex::Position::Fixed;
            is_self = false;
            current = node.parent;
        }
        if visible {
            found = Some(id);
        }
    }
    found
}

#[test]
fn seeded_hit_tests_match_an_independent_scan_with_clips_and_corners() {
    seeded_hit_tests(0x00c1_1c4e, false);
}

/// The same, with every scroll container (`overflow: hidden` here) scrolled by a random offset, which the document
/// clamps to how far it scrolls (document ABI 18).
#[test]
fn seeded_hit_tests_match_an_independent_scan_while_scrolled() {
    seeded_hit_tests(0x5c20_11ed, true);
}

fn seeded_hit_tests(seed: u64, scrolled: bool) {
    let mut random = Seeded(seed);
    let mut hits = 0;
    let mut moved = 0;
    let mut fixed = 0;
    for _document in 0..20 {
        let count = random.next(2, 40) as usize;
        let mut operations = vec![insert(None, sized(400.0, 400.0))];
        for index in 1..count {
            let mut style = sized(random.next(5, 200) as f64, random.next(5, 200) as f64);
            // Painted, so that the display list shows every box.
            style.rgba = 0x0000_00ff;
            style.layout.direction =
                [FlexDirection::Row, FlexDirection::Column][random.next(0, 2) as usize];
            let edge = random.next(0, 4) as f64;
            style.layout.border = Edges {
                left: edge,
                top: edge,
                right: 0.0,
                bottom: edge,
            };
            style.radii = Corners {
                top_left: random.next(0, 40) as f64,
                top_right: random.next(0, 3) as f64 * 10.0,
                bottom_right: 0.0,
                bottom_left: random.next(0, 25) as f64,
            };
            style.layout.overflow =
                [Overflow::Visible, Overflow::Hidden, Overflow::Clip][random.next(0, 3) as usize];
            if random.next(0, 10) == 0 {
                style.layout.display = Display::None;
            }
            if random.next(0, 12) == 0 {
                fixed += 1;
                style.layout.position = flex::Position::Fixed;
                style.layout.inset.left = Length::Points(random.next(0, 300) as f64 - 50.0);
                style.layout.inset.top = Length::Points(random.next(0, 300) as f64 - 50.0);
            } else if random.next(0, 6) == 0 {
                style.layout.position = flex::Position::Absolute;
                style.layout.inset.left = Length::Points(random.next(0, 300) as f64 - 50.0);
                style.layout.inset.top = Length::Points(random.next(0, 300) as f64 - 50.0);
            } else if random.next(0, 4) == 0 {
                style.layout.position = flex::Position::Static;
            }
            if random.next(0, 4) == 0 {
                style.z_index = Some(random.next(0, 5) as i32 - 2);
            }
            operations.push(insert(Some(random.next(0, index as u64) as usize), style));
        }
        let (mut document, ids) = build(&operations);
        if scrolled {
            for &id in &ids {
                let (x, y) = (random.next(0, 120) as f64, random.next(0, 120) as f64);
                let state = document.set_scroll(id, x, y).unwrap().unwrap();
                moved += usize::from(state.x > 0.0 || state.y > 0.0);
            }
        }
        // The display list draws each box under the clips that apply to it (its clipping ancestors but those above
        // a fixed box, the root's aside), and draws it and pushes each clip where hit-testing finds it.
        let mut open: Vec<NodeId> = Vec::new();
        for command in document.display_list().commands {
            match command {
                crate::retained::PaintCommand::Fill { node, .. } => {
                    let mut expected = Vec::new();
                    let mut escaped = document.styles[node.slot as usize].layout.position
                        == flex::Position::Fixed;
                    let mut above = document.slots[node.slot as usize].node.unwrap().parent;
                    while let Some(ancestor) = above {
                        let entry = document.slots[ancestor as usize].node.unwrap();
                        let style = &document.styles[ancestor as usize].layout;
                        if style.overflow != Overflow::Visible
                            && (!escaped || entry.parent.is_none())
                        {
                            expected.push(document.id_of(ancestor));
                        }
                        escaped |= style.position == flex::Position::Fixed;
                        above = entry.parent;
                    }
                    expected.reverse();
                    assert_eq!(open, expected, "{command:?}");
                }
                crate::retained::PaintCommand::PushClip { node, .. } => open.push(node),
                crate::retained::PaintCommand::PopClip { node } => {
                    assert_eq!(open.pop(), Some(node));
                }
                _ => {}
            }
        }
        assert!(open.is_empty());
        for command in document.display_list().commands {
            let (node, rect, clip) = match command {
                crate::retained::PaintCommand::Fill { node, rect, .. } => (node, rect, false),
                crate::retained::PaintCommand::PushClip { node, rect, .. } => (node, rect, true),
                _ => continue,
            };
            let laid = document.slots[node.slot as usize]
                .node
                .unwrap()
                .rect
                .unwrap();
            let border = document.styles[node.slot as usize].layout.border;
            let (inset_x, inset_y) = if clip {
                (border.left, border.top)
            } else {
                (0.0, 0.0)
            };
            let (shift_x, shift_y) = document.scrolled_by(node.slot);
            assert_eq!(
                (rect.x, rect.y),
                (laid.x + inset_x - shift_x, laid.y + inset_y - shift_y),
                "{command:?}"
            );
        }
        for _ in 0..400 {
            let (x, y) = (
                random.next(0, 4400) as f64 / 10.0 - 20.0,
                random.next(0, 4400) as f64 / 10.0 - 20.0,
            );
            let expected = brute_force(&document, x, y);
            assert_eq!(document.hit_test(x, y), expected, "({x}, {y})");
            hits += usize::from(expected.is_some());
        }
    }
    assert!(hits > 4000, "{hits}");
    assert!(!scrolled || moved > 20, "{moved}");
    assert!(fixed > 10, "{fixed}");
}

/// Root 200x100; panel A (100x100) holds A1 (40x40); B (100x100) beside A.
fn scene() -> (UiDocument, [NodeId; 4]) {
    let (document, ids) = build(&[
        insert(None, sized(200.0, 100.0)),
        insert(Some(0), sized(100.0, 100.0)),
        insert(Some(1), sized(40.0, 40.0)),
        insert(Some(0), sized(100.0, 100.0)),
    ]);
    (document, [ids[0], ids[1], ids[2], ids[3]])
}

#[test]
fn a_press_stays_with_its_chain_and_clicks_the_common_ancestor() {
    let (mut document, [root, a, a1, b]) = scene();
    let events = document
        .dispatch_pointer(&[input(PointerAction::Down, 0, 10.0, 10.0)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (PointerEventKind::Enter, root),
            (PointerEventKind::Enter, a),
            (PointerEventKind::Enter, a1),
            (PointerEventKind::Press, root),
            (PointerEventKind::Press, a),
            (PointerEventKind::Press, a1),
            (PointerEventKind::Down, a1),
        ]
    );
    // Down bubbles from A1 to the root; the others carry no path.
    assert_eq!(path_of(&document, &events[6]), [a1, a, root]);
    assert!(events[..6].iter().all(|event| event.path_length == 0));
    let state = |document: &UiDocument, node| {
        let state = document.interaction_state(node);
        (state.hovered, state.pressed)
    };
    assert_eq!(state(&document, a1), (true, true));
    assert_eq!(state(&document, b), (false, false));

    // Dragged onto B: hover follows the pointer, the press stays on A1's chain.
    let events = document
        .dispatch_pointer(&[input(PointerAction::Move, 0, 150.0, 50.0)])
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
    assert_eq!(path_of(&document, &events[3]), [b, root]);
    assert_eq!(state(&document, a1), (false, true));
    assert_eq!(state(&document, b), (true, false));

    // Released over B: Up on B, a click on the deepest node both chains share (the root), then the release.
    let events = document
        .dispatch_pointer(&[input(PointerAction::Up, 0, 150.0, 50.0)])
        .unwrap()
        .to_vec();
    assert_eq!(
        summary(&events),
        [
            (PointerEventKind::Up, b),
            (PointerEventKind::Click, root),
            (PointerEventKind::Release, a1),
            (PointerEventKind::Release, a),
            (PointerEventKind::Release, root),
        ]
    );
    assert_eq!(path_of(&document, &events[1]), [root]);
    assert_eq!((events[1].button, events[1].buttons), (0, 0));
    assert_eq!(state(&document, a1), (false, false));
    assert_eq!(state(&document, root), (true, false));

    // Pressed and released over A1: the click goes to A1 itself and bubbles.
    let events = document
        .dispatch_pointer(&[
            input(PointerAction::Down, 2, 20.0, 20.0),
            input(PointerAction::Up, 2, 21.0, 20.0),
        ])
        .unwrap()
        .to_vec();
    let click = events
        .iter()
        .find(|event| event.kind == PointerEventKind::Click)
        .unwrap();
    assert_eq!((click.target, click.button, click.input), (a1, 2, 1));
    assert_eq!(path_of(&document, click), [a1, a, root]);

    // Released outside every box: no click.
    let events = document
        .dispatch_pointer(&[
            input(PointerAction::Down, 0, 20.0, 20.0),
            input(PointerAction::Up, 0, 500.0, 500.0),
        ])
        .unwrap()
        .to_vec();
    assert!(
        events
            .iter()
            .all(|event| event.kind != PointerEventKind::Click)
    );
    assert_eq!(document.tracked_pointers(), 0);
}

#[test]
fn a_pressed_node_removed_is_released_with_the_removed_flag() {
    let (mut document, [_, a, a1, _]) = scene();
    document
        .dispatch_pointer(&[input(PointerAction::Down, 0, 10.0, 10.0)])
        .unwrap();
    let revision = document.document_revision();
    document
        .apply_batch(
            revision,
            &[Mutation::RemoveSubtree {
                target: NodeRef::Existing(a),
            }],
        )
        .unwrap();
    let events = document
        .dispatch_pointer(&[input(PointerAction::Up, 0, 10.0, 10.0)])
        .unwrap()
        .to_vec();
    // The pointer is now over the root: A1 and A are left (removed), the root's Up, no common pressed node
    // but the root, then the releases.
    let releases: Vec<(NodeId, bool)> = events
        .iter()
        .filter(|event| event.kind == PointerEventKind::Release)
        .map(|event| (event.target, event.target_removed))
        .collect();
    assert_eq!(releases[..2], [(a1, true), (a, true)]);
    assert!(!releases[2].1);
    assert!(!document.interaction_state(a1).pressed);
}

#[test]
fn hit_testing_follows_paint_changes() {
    let (mut document, [root, a, a1, _]) = scene();
    assert_eq!(document.hit_test(30.0, 30.0), Some(a1));
    // Rounding A's corners (radius 50) takes its corner, and A1 with it once A clips.
    let round = Style {
        radii: corners(50.0),
        layout: flex::Style {
            overflow: Overflow::Hidden,
            ..flex::Style::DEFAULT
        },
        ..Style::default()
    };
    let revision = document.document_revision();
    document
        .apply_batch(
            revision,
            &[Mutation::Patch {
                target: NodeRef::Existing(a),
                fields: StylePatch {
                    fields: fields::RADII | fields::OVERFLOW,
                    semantics: 0,
                    extras: 0,
                    style: round,
                },
            }],
        )
        .unwrap();
    assert_eq!(document.hit_test(5.0, 5.0), Some(root));
    assert_eq!(document.hit_test(30.0, 30.0), Some(a1));
}

/// The Agency page's navbar: a fixed bar (here absolute) with `z-index: 1030`, the body's first child, over the
/// static sections that follow it in the tree: it is hit where it is painted, on top; a section's positioned badge
/// is above the sections, below the bar; a negative layer is under the sections but over the body.
#[test]
fn hit_testing_follows_the_stacking_order() {
    let block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = flex::Display::Block;
        style.layout.position = flex::Position::Static;
        style
    };
    let mut bar = sized(400.0, 50.0);
    bar.layout.position = flex::Position::Absolute;
    bar.z_index = Some(1030);
    let mut badge = sized(30.0, 30.0);
    badge.layout.position = flex::Position::Relative;
    badge.layout.inset.left = Length::Points(10.0);
    badge.layout.inset.top = Length::Points(10.0);
    let mut under = sized(400.0, 300.0);
    under.layout.position = flex::Position::Absolute;
    under.layout.inset.top = Length::Points(0.0);
    under.z_index = Some(-1);
    let (document, ids) = build(&[
        insert(None, block(400.0, 400.0)),
        insert(Some(0), bar),
        insert(Some(0), block(400.0, 100.0)),
        insert(Some(0), block(400.0, 100.0)),
        insert(Some(3), badge),
        insert(Some(0), under),
    ]);
    let (body, bar, first, second, badge, under) = (ids[0], ids[1], ids[2], ids[3], ids[4], ids[5]);
    // The first section is at the top, under the bar; tree order would give the section.
    assert_eq!(document.hit_test(20.0, 20.0), Some(bar));
    assert_eq!(document.hit_test(20.0, 70.0), Some(first));
    // The badge (in the second section, at y 100) is over the sections.
    assert_eq!(document.hit_test(15.0, 115.0), Some(badge));
    assert_eq!(document.hit_test(50.0, 150.0), Some(second));
    // Below the sections, the negative layer is over the body; past it, the body.
    assert_eq!(document.hit_test(50.0, 250.0), Some(under));
    assert_eq!(document.hit_test(50.0, 350.0), Some(body));
}

/// The audit of document ABI 45, H1, for hit tests: a hit test's layer walks visit each stacking context a bounded
/// number of times, whatever the number of layers. n boxes of n different z-indices (half negative) over one another,
/// absolute at the root's corner, their corners rounded: a point in the corner is in the bounds of each and in none
/// (a miss: the root is hit), at most 4 visits a box at 10 000 and at 40 000 (the walks of the context for each layer
/// visited each n times, at every move of the pointer); a point in their middle hits the box of the highest z-index;
/// and a second hit test allocates nothing. The same with boxes the pointer passes through (`pointer-events: none`,
/// the audit's H2 on main: 10 000 of them took 5 s a hit test, 20 000 20.7 s): every point misses them, within the
/// same visits.
#[test]
fn a_hit_test_visits_each_stacking_context_a_bounded_number_of_times() {
    for (count, through) in [(10_000usize, false), (40_000, false), (10_000, true), (40_000, true)] {
        let mut root = sized(400.0, 400.0);
        root.layout.display = flex::Display::Block;
        let (mut document, ids) = build(&[insert(None, root)]);
        let mut top = None;
        for batch in 0..count / 5_000 {
            let operations: Vec<Mutation> = (batch * 5_000..(batch + 1) * 5_000)
                .map(|index| {
                    let mut boxed = sized(40.0, 40.0);
                    boxed.layout.position = flex::Position::Absolute;
                    boxed.layout.inset.left = Length::Points(0.0);
                    boxed.layout.inset.top = Length::Points(0.0);
                    boxed.rgba = 0x2222_22ff;
                    boxed.radii = corners(20.0);
                    if through {
                        boxed.pointer = crate::retained::pointer_flags::NONE;
                    }
                    boxed.z_index = Some(((index * 7_919) % count) as i32 - (count / 2) as i32);
                    Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: boxed }
                })
                .collect();
            let revision = document.document_revision();
            let inserted = document.apply_batch(revision, &operations).unwrap().inserted_ids;
            for (offset, id) in inserted.into_iter().enumerate() {
                if ((batch * 5_000 + offset) * 7_919) % count == count - 1 {
                    top = id;
                }
            }
        }
        HIT_LAYER_VISITS.with(|visits| visits.set(0));
        assert_eq!(document.hit_test(1.0, 1.0), Some(ids[0]), "{count}: the corner");
        let visits = HIT_LAYER_VISITS.with(|visits| visits.get());
        assert!(visits > 0 && visits <= 4 * count, "{count} contexts: {visits} visits");
        HIT_LAYER_VISITS.with(|visits| visits.set(0));
        assert_eq!(document.hit_test(20.0, 20.0), if through { Some(ids[0]) } else { top }, "{count}: the middle");
        let visits = HIT_LAYER_VISITS.with(|visits| visits.get());
        assert!(visits > 0 && visits <= 4 * count, "{count} contexts, {through}, the middle: {visits} visits");
        let before = crate::test_alloc::allocations();
        assert_eq!(document.hit_test(1.0, 1.0), Some(ids[0]));
        assert_eq!(crate::test_alloc::allocations(), before, "{count}");
    }
}

/// `layers_of` (the contexts gathered once and sorted) finds what the walks of the context for each layer found
/// (`layers_by_walks`): seeded trees of clipping, scrolled-through and plain wrappers, positioned or not, holding
/// contexts of z-indices from -3 to 3 with rounded corners and boxes the pointer passes through, hit at every point of
/// a grid.
#[test]
fn gathered_layers_are_hit_as_a_walk_for_each_layer() {
    let mut random = Seeded(0x417_1a7e);
    let (mut hits, mut differing_layers) = (0, 0);
    for _ in 0..200 {
        let mut root = sized(200.0, 200.0);
        root.layout.display = flex::Display::Block;
        let mut operations = vec![insert(None, root)];
        let mut parents = vec![(0usize, 0u32)];
        for _ in 0..random.next(4, 40) {
            let (parent, depth) = parents[random.next(0, parents.len() as u64) as usize];
            let mut boxed = sized(random.next(10, 120) as f64, random.next(10, 120) as f64);
            boxed.rgba = 0x1000_00ff;
            boxed.layout.position = match random.next(0, 6) {
                0 => flex::Position::Relative,
                1 | 2 => flex::Position::Absolute,
                3 => flex::Position::Fixed,
                _ => flex::Position::Static,
            };
            if boxed.layout.position.out_of_flow() {
                boxed.layout.inset.left = Length::Points(random.next(0, 100) as f64);
                boxed.layout.inset.top = Length::Points(random.next(0, 100) as f64);
            }
            if random.next(0, 3) == 0 {
                boxed.layout.overflow = flex::Overflow::Hidden;
            }
            if random.next(0, 4) == 0 {
                boxed.radii = corners(random.next(1, 30) as f64);
            }
            if random.next(0, 8) == 0 {
                boxed.pointer = crate::retained::pointer_flags::NONE;
            }
            if random.next(0, 2) == 0 {
                boxed.z_index = Some(random.next(0, 7) as i32 - 3);
                differing_layers += 1;
            }
            operations.push(insert(Some(parent), boxed));
            if depth < 4 {
                parents.push((operations.len() - 1, depth + 1));
            }
        }
        let (document, _) = build(&operations);
        for step in 0..400 {
            let (x, y) = (f64::from(step % 20) * 10.0 + 3.5, f64::from(step / 20) * 10.0 + 3.5);
            let gathered = document.hit_test(x, y);
            HIT_LAYERS_BY_WALKS.with(|walks| walks.set(true));
            let walked = document.hit_test(x, y);
            HIT_LAYERS_BY_WALKS.with(|walks| walks.set(false));
            assert_eq!(gathered, walked, "({x}, {y})");
            hits += usize::from(gathered.is_some());
        }
    }
    assert!(hits > 10_000 && differing_layers > 1_000, "{hits} hits, {differing_layers} contexts");
}

/// Contexts of the same z-index are hit from the last in tree order, however many they are: 5 000 boxes over one
/// another in one layer, where a sort that forgot the order they were gathered in would shuffle them (a short list
/// is sorted by insertion, which keeps it: the audit of the hit test's layers, a mutant no test saw).
#[test]
fn a_large_layer_of_one_z_index_is_hit_from_its_last_context() {
    let mut root = sized(200.0, 200.0);
    root.layout.display = flex::Display::Block;
    let mut operations = vec![insert(None, root)];
    for index in 0..5_000u32 {
        let mut boxed = sized(100.0, 100.0);
        boxed.rgba = 0x1000_00ff;
        boxed.layout.position = flex::Position::Absolute;
        // The last hundred leave the corner at (150, 150) to the ones before them.
        let reach = if index >= 4_900 { 0.0 } else { 60.0 };
        boxed.layout.inset.left = Length::Points(reach);
        boxed.layout.inset.top = Length::Points(reach);
        boxed.z_index = Some(if index % 2 == 0 { 2 } else { 1 });
        operations.push(insert(Some(0), boxed));
    }
    let (document, ids) = build(&operations);
    // z-index 2 is on even indices: the last of them at each point.
    assert_eq!(document.hit_test(50.0, 50.0), Some(ids[4_999]));
    assert_eq!(document.hit_test(150.0, 150.0), Some(ids[4_899]));
    HIT_LAYERS_BY_WALKS.with(|walks| walks.set(true));
    let walked = (document.hit_test(50.0, 50.0), document.hit_test(150.0, 150.0));
    HIT_LAYERS_BY_WALKS.with(|walks| walks.set(false));
    assert_eq!(walked, (Some(ids[4_999]), Some(ids[4_899])));
}

/// A hit test whose list of layers is held elsewhere still finds its target, by the walks: with contexts to gather
/// and with none.
#[test]
fn a_hit_test_whose_list_is_held_falls_back_to_the_walks() {
    for contexts in [false, true] {
        let mut root = sized(200.0, 200.0);
        root.layout.display = flex::Display::Block;
        let mut plain = sized(100.0, 100.0);
        plain.rgba = 0x1000_00ff;
        let mut raised = sized(50.0, 50.0);
        raised.rgba = 0x1000_00ff;
        raised.layout.position = flex::Position::Absolute;
        raised.layout.inset.left = Length::Points(0.0);
        raised.layout.inset.top = Length::Points(0.0);
        raised.z_index = contexts.then_some(1);
        let (document, ids) = build(&[insert(None, root), insert(Some(0), plain), insert(Some(0), raised)]);
        let free = (document.hit_test(10.0, 10.0), document.hit_test(80.0, 80.0), document.hit_test(150.0, 150.0));
        assert_eq!(free, (Some(ids[2]), Some(ids[1]), Some(ids[0])));
        let held = document.hit_layers.borrow();
        let while_held =
            (document.hit_test(10.0, 10.0), document.hit_test(80.0, 80.0), document.hit_test(150.0, 150.0));
        drop(held);
        assert_eq!(while_held, free, "contexts: {contexts}");
        let held = document.hit_layers.borrow_mut();
        let while_held =
            (document.hit_test(10.0, 10.0), document.hit_test(80.0, 80.0), document.hit_test(150.0, 150.0));
        drop(held);
        assert_eq!(while_held, free, "contexts: {contexts}, held for writing");
    }
}

#[test]
fn hit_testing_weighs_the_z_indices_of_positioned_siblings() {
    let block = |width: f64, height: f64| {
        let mut style = sized(width, height);
        style.layout.display = flex::Display::Block;
        style
    };
    let layer = |left: f64, width: f64, height: f64, z: i32| {
        let mut style = sized(width, height);
        style.layout.position = flex::Position::Absolute;
        style.layout.inset.left = Length::Points(left);
        style.layout.inset.top = Length::Points(0.0);
        style.z_index = Some(z);
        style
    };
    let (document, ids) = build(&[
        insert(None, block(400.0, 400.0)),
        insert(Some(0), layer(0.0, 200.0, 200.0, 3)),
        insert(Some(0), layer(0.0, 300.0, 300.0, 1)),
        insert(Some(0), layer(150.0, 100.0, 100.0, 3)),
    ]);
    let (high, low, same) = (ids[1], ids[2], ids[3]);
    assert_eq!(document.hit_test(50.0, 50.0), Some(high));
    assert_eq!(document.hit_test(160.0, 50.0), Some(same));
    assert_eq!(document.hit_test(250.0, 250.0), Some(low));
}
