use std::ptr::{null, null_mut};

use super::super::{
    DOCUMENT_ABI_VERSION, OP_INSERT, REF_INSERTED, RawBatchResult, RawNodeRef, RawOperation,
    RawSceneCommand, fixed_raw, lf_ui_document_apply, lf_ui_document_create,
    lf_ui_document_destroy,
};
use super::*;
use crate::retained::{fields, semantic_fields};
use crate::test_alloc::allocations;

fn insert(parent: Option<u32>, width: f64, height: f64, padding: f64) -> RawOperation {
    RawOperation {
        kind: OP_INSERT,
        fields: fields::ALL,
        semantics: semantic_fields::ALL,
        parent: parent.map_or(RawNodeRef::default(), |operation| RawNodeRef {
            kind: REF_INSERTED,
            operation,
            id: RawNodeId::default(),
        }),
        style: fixed_raw(width, height, padding, 0.0, false, 0),
        ..RawOperation::default()
    }
}

/// Root 100×100 with padding 10; A and B (30×30) side by side; A1 (10×10) inside A.
struct Scene {
    handle: *mut UiDocumentHandle,
    ids: [RawNodeId; 4],
    /// Propagation paths of the last dispatch.
    paths: std::cell::RefCell<Vec<RawNodeId>>,
}

impl Scene {
    fn new() -> Self {
        let mut handle = null_mut();
        // SAFETY: live writable slot.
        assert_eq!(
            unsafe { lf_ui_document_create(DOCUMENT_ABI_VERSION, 8, &mut handle) },
            OK
        );
        let operations = [
            insert(None, 100.0, 100.0, 10.0),
            insert(Some(0), 30.0, 30.0, 0.0),
            insert(Some(0), 30.0, 30.0, 0.0),
            insert(Some(1), 10.0, 10.0, 0.0),
        ];
        let mut ids = [RawNodeId::default(); 4];
        let mut commands = [RawSceneCommand::default(); 8];
        let mut result = RawBatchResult::default();
        // SAFETY: distinct live buffers used only by this call.
        let status = unsafe {
            lf_ui_document_apply(
                handle,
                0,
                operations.as_ptr(),
                4,
                std::ptr::null(),
                0,
                ids.as_mut_ptr(),
                4,
                commands.as_mut_ptr(),
                8,
                None,
                null_mut(),
                &mut result,
            )
        };
        assert_eq!(status, OK);
        Self {
            handle,
            ids,
            paths: std::cell::RefCell::new(vec![RawNodeId::default(); 4096]),
        }
    }

    fn dispatch(
        &self,
        inputs: &[RawPointerInput],
        events: &mut [RawPointerEvent],
    ) -> (u32, RawPointerResult) {
        let mut result = RawPointerResult::default();
        let mut paths = self.paths.borrow_mut();
        // SAFETY: distinct live buffers used only by this call.
        let status = unsafe {
            lf_ui_document_pointer_events(
                self.handle,
                inputs.as_ptr(),
                inputs.len() as u32,
                events.as_mut_ptr(),
                events.len() as u32,
                paths.as_mut_ptr(),
                paths.len() as u32,
                &mut result,
            )
        };
        (status, result)
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        // SAFETY: created by this test and destroyed exactly once.
        unsafe { lf_ui_document_destroy(self.handle) };
    }
}

fn input(kind: u32, pointer: u32, button: u32, x: f64, y: f64) -> RawPointerInput {
    RawPointerInput {
        kind,
        pointer,
        button,
        reserved: 0,
        x,
        y,
    }
}

#[test]
fn events_round_trip_and_a_too_small_buffer_commits_no_hover_state() {
    let scene = Scene::new();
    let [root, a, b, a1] = scene.ids;
    let mut events = [RawPointerEvent::default(); 8];
    let (status, result) = scene.dispatch(&[input(POINTER_MOVE, 4, 0, 15.0, 15.0)], &mut events);
    assert_eq!(
        (status, result.count, result.error_input),
        (OK, 4, NO_OPERATION)
    );
    assert_eq!(result.scene_revision, 1);
    let kinds: Vec<(u32, RawNodeId)> = events[..4].iter().map(|e| (e.kind, e.target)).collect();
    assert_eq!(
        kinds,
        [
            (EVENT_ENTER, root),
            (EVENT_ENTER, a),
            (EVENT_ENTER, a1),
            (EVENT_MOVE, a1)
        ]
    );
    assert_eq!(
        (events[3].local_x, events[3].local_y, events[3].pointer),
        (5.0, 5.0, 4)
    );

    let to_b = [input(POINTER_MOVE, 4, 0, 45.0, 15.0)];
    let mut small = [RawPointerEvent {
        kind: 77,
        ..RawPointerEvent::default()
    }; 3];
    let (status, result) = scene.dispatch(&to_b, &mut small);
    assert_eq!((status, result.count), (BUFFER_TOO_SMALL, 4));
    assert!(small.iter().all(|event| event.kind == 77));
    // Nothing was committed: the retry sees the same transition.
    let (status, result) = scene.dispatch(&to_b, &mut events);
    assert_eq!((status, result.count), (OK, 4));
    let kinds: Vec<(u32, RawNodeId)> = events[..4].iter().map(|e| (e.kind, e.target)).collect();
    assert_eq!(
        kinds,
        [
            (EVENT_LEAVE, a1),
            (EVENT_LEAVE, a),
            (EVENT_ENTER, b),
            (EVENT_MOVE, b)
        ]
    );

    let (status, result) = scene.dispatch(
        &[
            input(POINTER_DOWN, 4, 1, 45.0, 15.0),
            input(POINTER_UP, 4, 1, 46.0, 15.0),
        ],
        &mut events,
    );
    assert_eq!((status, result.count, result.path_count), (OK, 7, 6));
    let kinds: Vec<(u32, RawNodeId)> = events[..7].iter().map(|e| (e.kind, e.target)).collect();
    assert_eq!(
        kinds,
        [
            (EVENT_PRESS, root),
            (EVENT_PRESS, b),
            (EVENT_DOWN, b),
            (EVENT_UP, b),
            (EVENT_CLICK, b),
            (EVENT_RELEASE, b),
            (EVENT_RELEASE, root),
        ]
    );
    assert_eq!(
        (events[2].kind, events[2].button, events[2].buttons),
        (EVENT_DOWN, 1, 2)
    );
    assert_eq!(
        (events[3].kind, events[3].input, events[3].buttons),
        (EVENT_UP, 1, 0)
    );
    assert_eq!((events[4].button, events[4].input), (1, 1));
    // Down, Up and Click bubble from b to the root; Press and Release carry no path.
    let paths = scene.paths.borrow();
    for (index, start) in [(2, 0), (3, 2), (4, 4)] {
        assert_eq!(
            (events[index].path_start, events[index].path_length),
            (start, 2)
        );
        assert_eq!(&paths[start as usize..start as usize + 2], &[b, root]);
    }
    assert_eq!((events[0].path_start, events[0].path_length), (0, 0));
    drop(paths);
    let (status, result) = scene.dispatch(&[input(POINTER_LEAVE, 4, 0, 0.0, 0.0)], &mut events);
    assert_eq!((status, result.count), (OK, 2));
    assert_eq!((events[0].kind, events[0].target), (EVENT_LEAVE, b));
    assert_eq!((events[1].kind, events[1].target), (EVENT_LEAVE, root));
    assert_eq!(events[1].flags, 0);
}

#[test]
fn malformed_inputs_and_arguments_are_rejected_without_writes() {
    let scene = Scene::new();
    let mut events = [RawPointerEvent::default(); 8];
    let valid = input(POINTER_MOVE, 1, 0, 15.0, 15.0);
    let cases = [
        (input(0, 1, 0, 1.0, 1.0), MALFORMED_INPUT),
        (input(5, 1, 0, 1.0, 1.0), MALFORMED_INPUT),
        (
            RawPointerInput {
                reserved: 1,
                ..valid
            },
            MALFORMED_INPUT,
        ),
        (input(POINTER_LEAVE, 1, 0, 1.0, 0.0), MALFORMED_INPUT),
        (input(POINTER_LEAVE, 1, 0, -0.0, 0.0), MALFORMED_INPUT),
        (input(POINTER_MOVE, 1, 1, 1.0, 1.0), MALFORMED_INPUT),
        (input(POINTER_DOWN, 1, 32, 1.0, 1.0), MALFORMED_INPUT),
        (input(POINTER_MOVE, 1, 0, f64::NAN, 1.0), MALFORMED_INPUT),
        (input(POINTER_UP, 1, 0, 1.0, 1.0), POINTER_SEQUENCE),
    ];
    for (index, (malformed, expected)) in cases.into_iter().enumerate() {
        let mut sentinel = [RawPointerEvent {
            kind: 55,
            ..RawPointerEvent::default()
        }; 8];
        let (status, result) = scene.dispatch(&[valid, malformed], &mut sentinel);
        assert_eq!((status, result.error_input), (expected, 1), "case {index}");
        assert_eq!(result.count, 0);
        assert!(sentinel.iter().all(|event| event.kind == 55));
    }
    // The valid move was never committed by any rejected batch.
    let (_, result) = scene.dispatch(&[valid], &mut events);
    assert_eq!(result.count, 4);

    let mut result = RawPointerResult {
        count: 9,
        ..RawPointerResult::default()
    };
    let shared = [0u64; 32];
    // SAFETY: rejected by numeric checks before anything is dereferenced.
    unsafe {
        assert_eq!(
            lf_ui_document_pointer_events(
                scene.handle,
                null(),
                1,
                null_mut(),
                0,
                null_mut(),
                0,
                &mut result
            ),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_pointer_events(
                scene.handle,
                shared.as_ptr().cast(),
                1,
                shared.as_ptr().add(2).cast_mut().cast(),
                1,
                null_mut(),
                0,
                &mut result
            ),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_pointer_events(
                scene.handle,
                null(),
                0,
                null_mut(),
                0,
                null_mut(),
                0,
                null_mut()
            ),
            INVALID_ARGUMENT
        );
    }
    assert_eq!(result.count, 9);
    // SAFETY: an over-long batch is reported without reading its (null) input.
    let status = unsafe {
        lf_ui_document_pointer_events(
            scene.handle,
            null(),
            MAX_POINTER_INPUTS as u32 + 1,
            null_mut(),
            0,
            null_mut(),
            0,
            &mut result,
        )
    };
    assert_eq!((status, result.count), (INVALID_COUNT, 0));
}

#[test]
fn hit_test_batches_report_one_identity_per_point() {
    let scene = Scene::new();
    let [root, a, b, a1] = scene.ids;
    let points = [
        RawPoint { x: 5.0, y: 5.0 },
        RawPoint { x: 10.0, y: 10.0 },
        RawPoint { x: 20.0, y: 15.0 },
        RawPoint { x: 40.0, y: 20.0 },
        RawPoint { x: 100.0, y: 0.0 },
    ];
    let mut hits = [RawNodeId {
        slot: 99,
        ..RawNodeId::default()
    }; 5];
    let mut result = RawPointerResult::default();
    // SAFETY: distinct live buffers; capacity 4 is below the point count.
    let status = unsafe {
        lf_ui_document_hit_test(
            scene.handle,
            points.as_ptr(),
            5,
            hits.as_mut_ptr(),
            4,
            &mut result,
        )
    };
    assert_eq!((status, result.count), (BUFFER_TOO_SMALL, 5));
    assert!(hits.iter().all(|hit| hit.slot == 99));
    // SAFETY: as above, with enough capacity.
    let status = unsafe {
        lf_ui_document_hit_test(
            scene.handle,
            points.as_ptr(),
            5,
            hits.as_mut_ptr(),
            5,
            &mut result,
        )
    };
    assert_eq!((status, result.count), (OK, 5));
    assert_eq!(hits, [root, a1, a, b, RawNodeId::default()]);
    let bad = [
        RawPoint { x: 1.0, y: 1.0 },
        RawPoint {
            x: f64::INFINITY,
            y: 1.0,
        },
    ];
    // SAFETY: as above.
    let status = unsafe {
        lf_ui_document_hit_test(
            scene.handle,
            bad.as_ptr(),
            2,
            hits.as_mut_ptr(),
            5,
            &mut result,
        )
    };
    assert_eq!((status, result.error_input), (MALFORMED_INPUT, 1));
}

#[test]
fn steady_state_pointer_batches_and_hit_tests_allocate_nothing_natively() {
    let scene = Scene::new();
    let mut events = [RawPointerEvent::default(); 64];
    let inputs = [
        input(POINTER_MOVE, 1, 0, 15.0, 15.0),
        input(POINTER_MOVE, 2, 0, 45.0, 15.0),
        input(POINTER_DOWN, 1, 0, 15.0, 15.0),
        input(POINTER_MOVE, 1, 0, 45.0, 25.0),
        input(POINTER_UP, 1, 0, 45.0, 25.0),
        input(POINTER_MOVE, 1, 0, 200.0, 200.0),
        input(POINTER_LEAVE, 2, 0, 0.0, 0.0),
    ];
    let points = [RawPoint { x: 15.0, y: 15.0 }, RawPoint { x: 45.0, y: 15.0 }];
    let mut hits = [RawNodeId::default(); 2];
    let mut run = || {
        let (status, result) = scene.dispatch(&inputs, &mut events);
        assert_eq!(status, OK);
        assert!(result.count > 10);
        let (status, _) = scene.dispatch(&inputs[..1], &mut events[..1]);
        assert_eq!(status, BUFFER_TOO_SMALL);
        scene.dispatch(&[input(POINTER_LEAVE, 1, 0, 0.0, 0.0)], &mut events);
        let mut result = RawPointerResult::default();
        // SAFETY: distinct live buffers.
        let status = unsafe {
            lf_ui_document_hit_test(
                scene.handle,
                points.as_ptr(),
                2,
                hits.as_mut_ptr(),
                2,
                &mut result,
            )
        };
        assert_eq!(status, OK);
    };
    for _ in 0..4 {
        run();
    }
    let before = allocations();
    for _ in 0..100 {
        run();
    }
    assert_eq!(allocations() - before, 0);
}

#[test]
fn node_states_report_hover_and_press_from_every_pointer() {
    let scene = Scene::new();
    let [root, a, b, a1] = scene.ids;
    let mut events = [RawPointerEvent::default(); 32];
    // Pointer 1 presses A1; pointer 2 hovers B.
    let (status, _) = scene.dispatch(
        &[
            input(POINTER_DOWN, 1, 0, 15.0, 15.0),
            input(POINTER_MOVE, 2, 0, 45.0, 15.0),
        ],
        &mut events,
    );
    assert_eq!(status, OK);
    let stale = RawNodeId {
        generation: 9,
        ..a1
    };
    let nodes = [root, a, a1, b, stale, RawNodeId::default()];
    let mut states = [0xdead_beef_u32; 6];
    let mut result = RawPointerResult::default();
    // SAFETY: distinct live buffers.
    let status = unsafe {
        lf_ui_document_node_states(
            scene.handle,
            nodes.as_ptr(),
            6,
            states.as_mut_ptr(),
            6,
            &mut result,
        )
    };
    assert_eq!((status, result.count), (OK, 6));
    let both = STATE_HOVERED | STATE_PRESSED;
    assert_eq!(states, [both, both, both, STATE_HOVERED, 0, 0]);

    // Too small: the count needed and nothing written; bad buffers: nothing at all.
    let mut small = [7u32; 2];
    // SAFETY: distinct live buffers, or rejected by numeric checks before use.
    unsafe {
        assert_eq!(
            lf_ui_document_node_states(
                scene.handle,
                nodes.as_ptr(),
                6,
                small.as_mut_ptr(),
                2,
                &mut result
            ),
            BUFFER_TOO_SMALL
        );
        assert_eq!(
            lf_ui_document_node_states(scene.handle, null(), 1, small.as_mut_ptr(), 2, &mut result),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_node_states(
                scene.handle,
                nodes.as_ptr(),
                1,
                nodes.as_ptr().cast_mut().cast(),
                1,
                &mut result
            ),
            INVALID_ARGUMENT
        );
    }
    assert_eq!(small, [7, 7]);

    // Released: still hovered, no longer pressed.
    let (status, _) = scene.dispatch(&[input(POINTER_UP, 1, 0, 15.0, 15.0)], &mut events);
    assert_eq!(status, OK);
    // SAFETY: distinct live buffers.
    unsafe {
        lf_ui_document_node_states(
            scene.handle,
            nodes.as_ptr(),
            6,
            states.as_mut_ptr(),
            6,
            &mut result,
        )
    };
    assert_eq!(&states[..3], &[STATE_HOVERED; 3]);

    // A path buffer too small: the counts needed, no state change.
    let paths_before = scene.paths.borrow().len();
    let mut tiny = [RawNodeId::default(); 1];
    let mut result = RawPointerResult::default();
    let press = [input(POINTER_DOWN, 1, 0, 15.0, 15.0)];
    // SAFETY: distinct live buffers.
    let status = unsafe {
        lf_ui_document_pointer_events(
            scene.handle,
            press.as_ptr(),
            1,
            events.as_mut_ptr(),
            events.len() as u32,
            tiny.as_mut_ptr(),
            1,
            &mut result,
        )
    };
    assert_eq!(
        (status, result.count, result.path_count),
        (BUFFER_TOO_SMALL, 4, 3)
    );
    assert_eq!(tiny[0], RawNodeId::default());
    assert_eq!(scene.paths.borrow().len(), paths_before);
    // SAFETY: distinct live buffers.
    unsafe {
        lf_ui_document_node_states(
            scene.handle,
            nodes.as_ptr(),
            6,
            states.as_mut_ptr(),
            6,
            &mut result,
        )
    };
    assert_eq!(states[2], STATE_HOVERED);
}

/// Scrolling through the C ABI (document ABI 18): a 100 × 100 column with `overflow: auto` holding 60 then 240 scrolls
/// 200 down; each entry's state comes back clamped (a box that does not scroll at 0, an unknown node all zero); a
/// non-finite offset is malformed at its entry and changes nothing; hit-testing sees the content where it scrolls.
#[test]
fn scroll_offsets_round_trip_through_the_abi() {
    let mut handle = null_mut();
    // SAFETY: live writable slot.
    assert_eq!(
        unsafe { lf_ui_document_create(DOCUMENT_ABI_VERSION, 4, &mut handle) },
        OK
    );
    let mut page = insert(None, 100.0, 100.0, 0.0);
    page.style = fixed_raw(100.0, 100.0, 0.0, 0.0, true, 0);
    page.style.overflow = 3;
    let operations = [
        page,
        insert(Some(0), 100.0, 60.0, 0.0),
        insert(Some(0), 100.0, 240.0, 0.0),
    ];
    let mut ids = [RawNodeId::default(); 3];
    let mut commands = [RawSceneCommand::default(); 8];
    let mut batch = RawBatchResult::default();
    // SAFETY: distinct live buffers used only by this call.
    let status = unsafe {
        lf_ui_document_apply(
            handle,
            0,
            operations.as_ptr(),
            3,
            null(),
            0,
            ids.as_mut_ptr(),
            3,
            commands.as_mut_ptr(),
            8,
            None,
            null_mut(),
            &mut batch,
        )
    };
    assert_eq!(status, OK);
    let [page, first, second] = ids;
    let entry = |node: RawNodeId, x: f64, y: f64| RawScroll {
        node,
        x,
        y,
        ..RawScroll::default()
    };
    let unknown = RawNodeId { slot: 77, ..page };
    let scrolls = [
        entry(page, 30.0, 50.0),
        entry(first, 5.0, 5.0),
        entry(unknown, 1.0, 1.0),
    ];
    let mut states = [RawScroll::default(); 3];
    let mut result = RawPointerResult::default();
    // SAFETY: distinct live buffers; capacity 2 is below the entry count.
    let status = unsafe {
        lf_ui_document_set_scroll(
            handle,
            scrolls.as_ptr(),
            3,
            states.as_mut_ptr(),
            2,
            &mut result,
        )
    };
    assert_eq!((status, result.count), (BUFFER_TOO_SMALL, 3));
    let bad = [entry(page, 0.0, 10.0), entry(page, f64::INFINITY, 0.0)];
    // SAFETY: as above.
    let status = unsafe {
        lf_ui_document_set_scroll(handle, bad.as_ptr(), 2, states.as_mut_ptr(), 3, &mut result)
    };
    assert_eq!((status, result.error_input), (MALFORMED_INPUT, 1));
    // SAFETY: as above, with enough capacity.
    let status = unsafe {
        lf_ui_document_set_scroll(
            handle,
            scrolls.as_ptr(),
            3,
            states.as_mut_ptr(),
            3,
            &mut result,
        )
    };
    assert_eq!((status, result.count), (OK, 3));
    let scrolled = RawScroll {
        node: page,
        x: 0.0,
        y: 50.0,
        max_x: 0.0,
        max_y: 200.0,
        min_x: 0.0,
        min_y: 0.0,
    };
    let still = RawScroll {
        node: first,
        ..RawScroll::default()
    };
    assert_eq!(states, [scrolled, still, RawScroll::default()]);
    // Read back; the malformed call changed nothing before.
    let mut read = [RawScroll::default(); 3];
    // SAFETY: as above.
    let status = unsafe {
        lf_ui_document_scroll_states(
            handle,
            [page, first, unknown].as_ptr(),
            3,
            read.as_mut_ptr(),
            3,
            &mut result,
        )
    };
    assert_eq!((status, read), (OK, states));
    // The second child, drawn from 10, is under (50, 20); the first is above.
    let mut hit = [RawNodeId::default(); 1];
    // SAFETY: as above.
    let status = unsafe {
        lf_ui_document_hit_test(
            handle,
            [RawPoint { x: 50.0, y: 20.0 }].as_ptr(),
            1,
            hit.as_mut_ptr(),
            1,
            &mut result,
        )
    };
    assert_eq!((status, hit[0]), (OK, second));
    // SAFETY: the handle is live and destroyed once.
    unsafe { lf_ui_document_destroy(handle) };
}
