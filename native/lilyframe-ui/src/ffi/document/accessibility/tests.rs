use std::ptr::null_mut;

use super::super::keys::{RawKeyEvent, RawKeyInput, lf_ui_document_key_events};
use super::super::pointer::RawPointerResult;
use super::super::{
    DOCUMENT_ABI_VERSION, MALFORMED_OPERATION, OP_INSERT, OP_PATCH, REF_EXISTING, REF_INSERTED,
    RawBatchResult, RawNodeRef, RawOperation, RawSceneCommand, RawStyle, fixed_raw,
    lf_ui_document_apply, lf_ui_document_create, lf_ui_document_destroy,
};
use super::*;
use crate::retained::{Role, access, access_states, fields, semantic_fields};
use crate::test_alloc::allocations;

/// An insert of a fixed box with a role and a label range.
fn insert(parent: Option<u32>, role: Role, label: (u32, u32), focusable: bool) -> RawOperation {
    let mut style = fixed_raw(80.0, 20.0, 0.0, 0.0, false, 0);
    style.role = role as u32;
    style.label_offset = label.0;
    style.label_length = label.1;
    if focusable {
        style.focus = 1;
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

struct Doc {
    handle: *mut UiDocumentHandle,
    ids: Vec<RawNodeId>,
    nodes: Vec<RawAccessNode>,
    names: Vec<u8>,
}

impl Doc {
    fn new(operations: &[RawOperation], text: &str) -> Doc {
        let mut handle = null_mut();
        // SAFETY: live writable slot.
        assert_eq!(
            unsafe { lf_ui_document_create(DOCUMENT_ABI_VERSION, 0, &mut handle) },
            OK
        );
        let mut doc = Doc {
            handle,
            ids: vec![RawNodeId::default(); operations.len()],
            nodes: vec![RawAccessNode::default(); 64],
            names: vec![0; 1024],
        };
        let (status, result) = doc.apply(0, operations, text);
        assert_eq!(status, OK, "{result:?}");
        doc
    }

    fn apply(
        &mut self,
        revision: u64,
        operations: &[RawOperation],
        text: &str,
    ) -> (u32, RawBatchResult) {
        let mut commands = vec![RawSceneCommand::default(); 64];
        let mut result = RawBatchResult::default();
        // SAFETY: distinct live buffers used only by this call.
        let status = unsafe {
            lf_ui_document_apply(
                self.handle,
                revision,
                operations.as_ptr(),
                operations.len() as u32,
                text.as_ptr(),
                text.len() as u32,
                self.ids.as_mut_ptr(),
                self.ids.len() as u32,
                commands.as_mut_ptr(),
                64,
                None,
                null_mut(),
                &mut result,
            )
        };
        (status, result)
    }

    fn read(&mut self, nodes: u32, names: u32) -> (u32, RawAccessInfo) {
        let mut info = RawAccessInfo::default();
        // SAFETY: distinct live buffers; capacities within them.
        let status = unsafe {
            lf_ui_document_read_accessibility(
                self.handle,
                self.nodes.as_mut_ptr(),
                nodes.min(self.nodes.len() as u32),
                self.names.as_mut_ptr(),
                names.min(self.names.len() as u32),
                &mut info,
            )
        };
        (status, info)
    }

    fn name(&self, node: &RawAccessNode) -> &str {
        std::str::from_utf8(&self.names[node.name_start as usize..][..node.name_length as usize])
            .unwrap()
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        // SAFETY: created by this test, destroyed once.
        unsafe { lf_ui_document_destroy(self.handle) };
    }
}

#[test]
fn the_tree_crosses_the_abi_with_names_states_and_bounds() {
    let text = "Preferences  Apply now";
    let mut button = insert(Some(0), Role::Button, (13, 9), true);
    button.style.access = access::EXPANDABLE;
    let operations = [
        insert(None, Role::Dialog, (0, 11), false),
        button,
        insert(Some(0), Role::None, (0, 0), false),
        insert(Some(2), Role::Switch, (0, 0), true),
    ];
    let mut doc = Doc::new(&operations, text);
    // Focus the switch through a key batch.
    let focus = [RawKeyInput {
        kind: 6,
        node: doc.ids[3],
        ..RawKeyInput::default()
    }];
    let mut events = [RawKeyEvent::default(); 4];
    let mut paths = [RawNodeId::default(); 4];
    let mut result = RawPointerResult::default();
    // SAFETY: distinct live buffers.
    let status = unsafe {
        lf_ui_document_key_events(
            doc.handle,
            focus.as_ptr(),
            1,
            events.as_mut_ptr(),
            4,
            paths.as_mut_ptr(),
            4,
            &mut result,
        )
    };
    assert_eq!(status, OK);

    let (status, info) = doc.read(0, 0);
    assert_eq!(
        (status, info.node_count, info.name_bytes, info.focused),
        (BUFFER_TOO_SMALL, 3, 20, 2)
    );
    let (status, info) = doc.read(u32::MAX, u32::MAX);
    assert_eq!(status, OK);
    assert_eq!(info.document_revision, 1);
    let entries: Vec<(RawNodeId, u32, u32, u32, &str)> = doc.nodes[..3]
        .iter()
        .map(|node| {
            (
                node.node,
                node.parent,
                node.depth,
                node.role,
                doc.name(node),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            (doc.ids[0], u32::MAX, 0, Role::Dialog as u32, "Preferences"),
            (doc.ids[1], 0, 1, Role::Button as u32, "Apply now"),
            (doc.ids[3], 0, 1, Role::Switch as u32, ""),
        ]
    );
    assert_eq!(
        doc.nodes[1].states,
        access::EXPANDABLE | access_states::FOCUSABLE
    );
    assert_eq!(
        doc.nodes[2].states,
        access_states::FOCUSABLE | access_states::FOCUSED
    );
    assert_eq!(
        (
            doc.nodes[1].bounds.x,
            doc.nodes[1].bounds.width,
            doc.nodes[1].bounds.height
        ),
        (0.0, 80.0, 20.0)
    );
    // The same as the Rust tree.
    // SAFETY: live handle, not inside a call.
    let tree = unsafe { &mut *doc.handle }
        .state_mut()
        .document
        .accessibility_tree();
    assert_eq!(tree.nodes.len(), 3);
    assert_eq!(tree.names.as_bytes(), &doc.names[..20]);
}

#[test]
fn labels_are_decoded_strictly() {
    let text = "Go";
    let mut doc = Doc::new(&[insert(None, Role::Group, (0, 0), false)], text);
    let root = doc.ids[0];
    let patch = |offset: u32, length: u32, semantics: u32| RawOperation {
        kind: OP_PATCH,
        semantics,
        target: RawNodeRef {
            kind: REF_EXISTING,
            operation: 0,
            id: root,
        },
        style: RawStyle {
            label_offset: offset,
            label_length: length,
            ..RawStyle::default()
        },
        ..RawOperation::default()
    };
    // An offset without a length, or a label outside the LABEL mask: malformed.
    for (operation, expected) in [
        (patch(1, 0, semantic_fields::LABEL), MALFORMED_OPERATION),
        (patch(0, 2, 0), MALFORMED_OPERATION),
        (patch(1, 9, semantic_fields::LABEL), 33),
    ] {
        let (status, result) = doc.apply(1, &[operation], text);
        assert_eq!((status, result.error_operation), (expected, 0));
    }
    let (status, _) = doc.apply(1, &[patch(0, 2, semantic_fields::LABEL)], text);
    assert_eq!(status, OK);
    let (status, info) = doc.read(u32::MAX, u32::MAX);
    assert_eq!((status, info.name_bytes), (OK, 2));
    assert_eq!(&doc.names[..2], b"Go");
    // Bad buffers.
    let mut info = RawAccessInfo::default();
    // SAFETY: rejected by the numeric checks before anything is written but the info.
    unsafe {
        assert_eq!(
            lf_ui_document_read_accessibility(doc.handle, null_mut(), 1, null_mut(), 0, &mut info),
            INVALID_ARGUMENT
        );
        let shared = doc.nodes.as_mut_ptr();
        assert_eq!(
            lf_ui_document_read_accessibility(doc.handle, shared, 1, shared.cast(), 8, &mut info),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_read_accessibility(doc.handle, null_mut(), 0, null_mut(), 0, null_mut()),
            INVALID_ARGUMENT
        );
    }
}

#[test]
fn reading_the_tree_allocates_nothing() {
    let mut text = String::new();
    let mut operations = vec![insert(None, Role::List, (0, 0), false)];
    for index in 0..30 {
        let start = text.len() as u32;
        text.push_str(&format!("entry {index} "));
        operations.push(insert(
            Some(0),
            Role::ListItem,
            (start, text.len() as u32 - start),
            index % 2 == 0,
        ));
    }
    let mut doc = Doc::new(&operations, &text);
    let (status, info) = doc.read(u32::MAX, u32::MAX);
    assert_eq!((status, info.node_count), (OK, 31));
    let before = allocations();
    for _ in 0..50 {
        assert_eq!(doc.read(u32::MAX, u32::MAX), (OK, info));
    }
    assert_eq!(allocations(), before);
}
