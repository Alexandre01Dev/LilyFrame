use std::ptr::{null, null_mut};

use super::super::pointer::{RawPointerEvent, RawPointerInput, lf_ui_document_pointer_events};
use super::super::{
    DOCUMENT_ABI_VERSION, OP_INSERT, REF_INSERTED, RawBatchResult, RawNodeRef, RawOperation,
    RawSceneCommand, fixed_raw, lf_ui_document_apply, lf_ui_document_create,
    lf_ui_document_destroy, lf_ui_document_node_states,
};
use super::*;
use crate::retained::{fields, semantic_fields};
use crate::test_alloc::allocations;

/// An insert of a fixed box; `focus` makes it focusable with that index.
fn insert(parent: Option<u32>, width: f64, focus: Option<i32>) -> RawOperation {
    let mut style = fixed_raw(width, 20.0, 0.0, 0.0, false, 0);
    if let Some(index) = focus {
        style.focus = 1;
        style.tab_index = index;
    }
    RawOperation {
        kind: OP_INSERT,
        fields: fields::ALL,
        semantics: semantic_fields::ALL,
        parent: parent.map_or(RawNodeRef::default(), |operation| RawNodeRef {
            kind: REF_INSERTED,
            operation,
            id: RawNodeId::default(),
        }),
        style,
        ..RawOperation::default()
    }
}

/// Root (200 wide) holding A (focusable, 0) holding A1, then B (focusable, 1).
struct Doc {
    handle: *mut UiDocumentHandle,
    ids: [RawNodeId; 4],
    events: Vec<RawKeyEvent>,
    paths: Vec<RawNodeId>,
}

impl Doc {
    fn new() -> Doc {
        let mut handle = null_mut();
        // SAFETY: live writable slot.
        assert_eq!(
            unsafe { lf_ui_document_create(DOCUMENT_ABI_VERSION, 8, &mut handle) },
            OK
        );
        let operations = [
            insert(None, 200.0, None),
            insert(Some(0), 100.0, Some(0)),
            insert(Some(1), 50.0, None),
            insert(Some(0), 100.0, Some(1)),
        ];
        let mut ids = [RawNodeId::default(); 4];
        let mut commands = [RawSceneCommand::default(); 16];
        let mut result = RawBatchResult::default();
        // SAFETY: distinct live buffers used only by this call.
        let status = unsafe {
            lf_ui_document_apply(
                handle,
                0,
                operations.as_ptr(),
                4,
                null(),
                0,
                ids.as_mut_ptr(),
                4,
                commands.as_mut_ptr(),
                16,
                None,
                null_mut(),
                &mut result,
            )
        };
        assert_eq!(status, OK, "{result:?}");
        Doc {
            handle,
            ids,
            events: vec![RawKeyEvent::default(); 64],
            paths: vec![RawNodeId::default(); 256],
        }
    }

    fn keys(&mut self, inputs: &[RawKeyInput]) -> (u32, RawPointerResult) {
        let mut result = RawPointerResult::default();
        // SAFETY: distinct live buffers used only by this call.
        let status = unsafe {
            lf_ui_document_key_events(
                self.handle,
                inputs.as_ptr(),
                inputs.len() as u32,
                self.events.as_mut_ptr(),
                self.events.len() as u32,
                self.paths.as_mut_ptr(),
                self.paths.len() as u32,
                &mut result,
            )
        };
        (status, result)
    }

    fn focused(&self) -> (u32, RawNodeId, u32) {
        let mut node = RawNodeId::default();
        let mut visible = 9;
        // SAFETY: live distinct slots.
        let status = unsafe { lf_ui_document_focused(self.handle, &mut node, &mut visible) };
        (status, node, visible)
    }

    fn states(&self, nodes: &[RawNodeId]) -> Vec<u32> {
        let mut states = vec![0u32; nodes.len()];
        let mut result = RawPointerResult::default();
        // SAFETY: distinct live buffers.
        let status = unsafe {
            lf_ui_document_node_states(
                self.handle,
                nodes.as_ptr(),
                nodes.len() as u32,
                states.as_mut_ptr(),
                states.len() as u32,
                &mut result,
            )
        };
        assert_eq!(status, OK);
        states
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        // SAFETY: created by this test and destroyed exactly once.
        unsafe { lf_ui_document_destroy(self.handle) };
    }
}

fn input(kind: u32) -> RawKeyInput {
    RawKeyInput {
        kind,
        ..RawKeyInput::default()
    }
}

#[test]
fn tab_keys_and_text_cross_the_abi_with_paths_and_states() {
    let mut doc = Doc::new();
    let [root, a, a1, b] = doc.ids;
    assert_eq!(doc.focused(), (OK, RawNodeId::default(), 0));
    // Tab goes to B first (index 1), then A (index 0); the key goes to A and bubbles to the root.
    let down = RawKeyInput {
        key: 13,
        modifiers: 4,
        flags: INPUT_REPEAT,
        ..input(KEY_DOWN)
    };
    let text = RawKeyInput {
        codepoint: 'x' as u32,
        modifiers: 4,
        ..input(KEY_TEXT)
    };
    let (status, result) = doc.keys(&[input(KEY_FOCUS_NEXT), input(KEY_FOCUS_NEXT), down, text]);
    assert_eq!((status, result.count, result.path_count), (OK, 5, 4));
    let kinds: Vec<(u32, RawNodeId)> = doc.events[..5]
        .iter()
        .map(|event| (event.kind, event.target))
        .collect();
    assert_eq!(
        kinds,
        [
            (EVENT_FOCUS_IN, b),
            (EVENT_FOCUS_OUT, b),
            (EVENT_FOCUS_IN, a),
            (EVENT_KEY_DOWN, a),
            (EVENT_TEXT, a),
        ]
    );
    let key = doc.events[3];
    assert_eq!(
        (key.key, key.modifiers, key.flags, key.input),
        (13, 4, EVENT_REPEAT | EVENT_FOCUS_VISIBLE, 2)
    );
    assert_eq!(&doc.paths[key.path_start as usize..][..2], &[a, root]);
    assert_eq!(doc.events[4].codepoint, 'x' as u32);
    assert_eq!(doc.events[2].flags, EVENT_FOCUS_VISIBLE);
    assert_eq!(doc.focused(), (OK, a, 1));
    // States: A focused and visibly so; the root holds the focus; A1 and B do not.
    let focused = 4;
    let visible = 8;
    let within = 16;
    assert_eq!(
        doc.states(&[root, a, a1, b]),
        [within, focused | visible | within, 0, 0]
    );

    // A pointer press on B moves the focus there, not visibly, as FOCUS_OUT and FOCUS_IN pointer events.
    let press = [RawPointerInput {
        kind: 2,
        pointer: 1,
        x: 150.0,
        y: 5.0,
        ..RawPointerInput::default()
    }];
    let mut events = [RawPointerEvent::default(); 16];
    let mut paths = [RawNodeId::default(); 16];
    let mut result = RawPointerResult::default();
    // SAFETY: distinct live buffers.
    let status = unsafe {
        lf_ui_document_pointer_events(
            doc.handle,
            press.as_ptr(),
            1,
            events.as_mut_ptr(),
            16,
            paths.as_mut_ptr(),
            16,
            &mut result,
        )
    };
    assert_eq!(status, OK);
    let focus: Vec<(u32, RawNodeId)> = events[..result.count as usize]
        .iter()
        .filter(|event| event.kind >= 9)
        .map(|event| (event.kind, event.target))
        .collect();
    assert_eq!(focus, [(9, a), (10, b)]);
    assert_eq!(doc.focused(), (OK, b, 0));
}

#[test]
fn malformed_and_refused_key_batches_change_nothing() {
    let mut doc = Doc::new();
    let [_, a, a1, _] = doc.ids;
    let (status, _) = doc.keys(&[RawKeyInput {
        node: a,
        ..input(KEY_FOCUS_NODE)
    }]);
    assert_eq!(status, OK);
    let malformed = [
        input(0),
        input(8),
        RawKeyInput {
            reserved: 1,
            ..input(KEY_DOWN)
        },
        RawKeyInput {
            flags: 4,
            ..input(KEY_DOWN)
        },
        RawKeyInput {
            key: 1,
            ..input(KEY_TEXT)
        },
        RawKeyInput {
            codepoint: 1,
            ..input(KEY_DOWN)
        },
        RawKeyInput {
            node: a,
            ..input(KEY_BLUR)
        },
        RawKeyInput {
            flags: INPUT_REPEAT,
            ..input(KEY_UP)
        },
        RawKeyInput {
            flags: INPUT_FOCUS_VISIBLE,
            ..input(KEY_FOCUS_NEXT)
        },
        RawKeyInput {
            modifiers: 1,
            ..input(KEY_FOCUS_NEXT)
        },
        input(KEY_FOCUS_NODE),
        RawKeyInput {
            codepoint: 0xd800,
            ..input(KEY_TEXT)
        },
    ];
    for (index, case) in malformed.into_iter().enumerate() {
        let (status, result) = doc.keys(&[input(KEY_BLUR), case]);
        assert_eq!(
            (status, result.error_input),
            (MALFORMED_INPUT, 1),
            "case {index}"
        );
        assert_eq!(doc.focused().1, a, "case {index}");
    }
    // A node that does not take focus: NOT_FOCUSABLE, nothing changes.
    let (status, result) = doc.keys(&[
        input(KEY_BLUR),
        RawKeyInput {
            node: a1,
            ..input(KEY_FOCUS_NODE)
        },
    ]);
    assert_eq!((status, result.error_input), (NOT_FOCUSABLE, 1));
    assert_eq!(doc.focused().1, a);
    // Too small: both counts, no change; argument errors write nothing.
    let mut small = [RawKeyEvent::default(); 1];
    let mut result = RawPointerResult::default();
    let batch = [input(KEY_BLUR), input(KEY_FOCUS_PREVIOUS)];
    // SAFETY: distinct live buffers.
    let status = unsafe {
        lf_ui_document_key_events(
            doc.handle,
            batch.as_ptr(),
            2,
            small.as_mut_ptr(),
            1,
            doc.paths.as_mut_ptr(),
            doc.paths.len() as u32,
            &mut result,
        )
    };
    assert_eq!(
        (status, result.count, result.path_count),
        (BUFFER_TOO_SMALL, 2, 0)
    );
    assert_eq!(doc.focused().1, a);
    // SAFETY: rejected by the numeric checks before anything is read.
    unsafe {
        assert_eq!(
            lf_ui_document_key_events(
                doc.handle,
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
            lf_ui_document_focused(doc.handle, null_mut(), &mut 0),
            INVALID_ARGUMENT
        );
        let mut node = RawNodeId::default();
        assert_eq!(
            lf_ui_document_focused(doc.handle, &mut node, (&raw mut node).cast()),
            INVALID_ARGUMENT
        );
    }
    let over = MAX_KEY_INPUTS as u32 + 1;
    // SAFETY: an over-long batch is reported without reading its input.
    let status = unsafe {
        lf_ui_document_key_events(
            doc.handle,
            null(),
            over,
            null_mut(),
            0,
            null_mut(),
            0,
            &mut result,
        )
    };
    assert_eq!(status, INVALID_COUNT);
}

#[test]
fn steady_key_batches_allocate_nothing_natively() {
    let mut doc = Doc::new();
    let batch = [
        input(KEY_FOCUS_NEXT),
        RawKeyInput {
            key: 9,
            ..input(KEY_DOWN)
        },
        RawKeyInput {
            codepoint: 'k' as u32,
            ..input(KEY_TEXT)
        },
        RawKeyInput {
            key: 9,
            ..input(KEY_UP)
        },
    ];
    for _ in 0..4 {
        assert_eq!(doc.keys(&batch).0, OK);
    }
    let before = allocations();
    for _ in 0..100 {
        assert_eq!(doc.keys(&batch).0, OK);
        doc.focused();
    }
    assert_eq!(allocations(), before);
}
