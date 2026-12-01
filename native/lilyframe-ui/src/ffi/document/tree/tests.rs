use std::ptr::null_mut;

use super::super::{
    DOCUMENT_ABI_VERSION, OP_INSERT, REF_INSERTED, RawBatchResult, RawNodeRef, RawOperation,
    RawSceneCommand, fixed_raw, lf_ui_document_apply, lf_ui_document_create,
    lf_ui_document_destroy,
};
use super::*;
use crate::flex::tests::Seeded;
use crate::retained::{Role, fields, semantic_fields, tree_flags};
use crate::test_alloc::allocations;

/// An insert of a fixed box with a role and a label range.
fn insert(parent: Option<u32>, role: Role, label: (u32, u32)) -> RawOperation {
    let mut style = fixed_raw(80.0, 20.0, 0.0, 0.0, false, 0);
    style.role = role as u32;
    style.label_offset = label.0;
    style.label_length = label.1;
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
    nodes: Vec<RawTreeNode>,
    text: Vec<u8>,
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
            nodes: vec![RawTreeNode::default(); 512],
            text: vec![0; 8192],
        };
        let mut commands = vec![RawSceneCommand::default(); 1024];
        let mut result = RawBatchResult::default();
        // SAFETY: distinct live buffers used only by this call.
        let status = unsafe {
            lf_ui_document_apply(
                doc.handle,
                0,
                operations.as_ptr(),
                operations.len() as u32,
                text.as_ptr(),
                text.len() as u32,
                doc.ids.as_mut_ptr(),
                doc.ids.len() as u32,
                commands.as_mut_ptr(),
                commands.len() as u32,
                None,
                null_mut(),
                &mut result,
            )
        };
        assert_eq!(status, OK, "{result:?}");
        doc
    }

    fn read(&mut self, nodes: u32, text: u32) -> (u32, RawTreeInfo) {
        let mut info = RawTreeInfo::default();
        // SAFETY: distinct live buffers; capacities within them.
        let status = unsafe {
            lf_ui_document_read_tree(
                self.handle,
                self.nodes.as_mut_ptr(),
                nodes.min(self.nodes.len() as u32),
                self.text.as_mut_ptr(),
                text.min(self.text.len() as u32),
                &mut info,
            )
        };
        (status, info)
    }

    fn label(&self, node: &RawTreeNode) -> &str {
        std::str::from_utf8(&self.text[node.label_start as usize..][..node.label_length as usize])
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
fn the_whole_tree_crosses_the_abi_with_labels() {
    let text = "Preferences Apply";
    let operations = [
        insert(None, Role::Dialog, (0, 11)),
        // A plain container: the accessibility tree leaves it out, this tree keeps it.
        insert(Some(0), Role::None, (0, 0)),
        insert(Some(1), Role::Button, (12, 5)),
        insert(Some(0), Role::None, (0, 0)),
    ];
    let mut doc = Doc::new(&operations, text);
    let (status, info) = doc.read(0, 0);
    assert_eq!(
        (status, info.node_count, info.text_bytes),
        (BUFFER_TOO_SMALL, 4, 16)
    );
    let (status, info) = doc.read(4, 15);
    assert_eq!(
        (status, info.node_count, info.text_bytes),
        (BUFFER_TOO_SMALL, 4, 16)
    );
    let (status, info) = doc.read(4, 16);
    assert_eq!(status, OK);
    assert_eq!(info.document_revision, 1);
    let entries: Vec<(RawNodeId, u32, u32, u32, u32, &str)> = doc.nodes[..4]
        .iter()
        .map(|node| {
            (
                node.node,
                node.parent,
                node.depth,
                node.role,
                node.flags,
                doc.label(node),
            )
        })
        .collect();
    assert_eq!(
        entries,
        [
            (
                doc.ids[0],
                u32::MAX,
                0,
                Role::Dialog as u32,
                tree_flags::LABEL,
                "Preferences"
            ),
            (doc.ids[1], 0, 1, Role::None as u32, 0, ""),
            (
                doc.ids[2],
                1,
                2,
                Role::Button as u32,
                tree_flags::LABEL,
                "Apply"
            ),
            (doc.ids[3], 0, 1, Role::None as u32, 0, ""),
        ]
    );
    // The same as the Rust tree.
    // SAFETY: live handle, not inside a call.
    let tree = unsafe { &mut *doc.handle }
        .state_mut()
        .document
        .document_tree();
    assert_eq!(tree.nodes.len(), 4);
    assert_eq!(tree.text.as_bytes(), &doc.text[..16]);
}

#[test]
fn bad_buffers_are_refused() {
    let mut doc = Doc::new(&[insert(None, Role::Group, (0, 0))], "");
    let mut info = RawTreeInfo::default();
    // SAFETY: rejected by the shape checks before anything is written but the info.
    unsafe {
        assert_eq!(
            lf_ui_document_read_tree(doc.handle, null_mut(), 1, null_mut(), 0, &mut info),
            INVALID_ARGUMENT
        );
        let shared = doc.nodes.as_mut_ptr();
        assert_eq!(
            lf_ui_document_read_tree(doc.handle, shared, 1, shared.cast(), 8, &mut info),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_read_tree(doc.handle, null_mut(), 0, null_mut(), 0, null_mut()),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_read_tree(null_mut(), null_mut(), 0, null_mut(), 0, &mut info),
            INVALID_ARGUMENT
        );
    }
    // Empty buffers are a question about the size.
    let (status, info) = doc.read(0, 0);
    assert_eq!(
        (status, info.node_count, info.text_bytes),
        (BUFFER_TOO_SMALL, 1, 0)
    );
    let (status, _) = doc.read(1, 0);
    assert_eq!(status, OK);
}

#[test]
fn seeded_random_documents_read_whole_or_report_their_size() {
    let mut random = Seeded(0x5EED_74EE);
    for _ in 0..60 {
        let count = random.next(1, 120) as u32;
        let mut text = String::new();
        let mut operations = vec![insert(None, Role::Group, (0, 0))];
        for index in 1..count {
            let parent = random.next(0, index as u64) as u32;
            let label = if random.next(0, 3) == 0 {
                let start = text.len() as u32;
                text.push_str(&format!("node {index}"));
                (start, text.len() as u32 - start)
            } else {
                (0, 0)
            };
            operations.push(insert(Some(parent), Role::None, label));
        }
        let mut doc = Doc::new(&operations, &text);
        let (status, info) = doc.read(0, 0);
        assert_eq!(status, if count > 0 { BUFFER_TOO_SMALL } else { OK });
        assert_eq!(info.node_count, count);
        // Any capacity short of the counts is refused with the same counts; the counts themselves read it whole.
        let (nodes, bytes) = (info.node_count, info.text_bytes);
        let short = (
            random.next(0, nodes as u64 + 1) as u32,
            random.next(0, bytes as u64 + 1) as u32,
        );
        let (status, again) = doc.read(short.0, short.1);
        if short.0 < nodes || short.1 < bytes {
            assert_eq!(status, BUFFER_TOO_SMALL);
        } else {
            assert_eq!(status, OK);
        }
        assert_eq!((again.node_count, again.text_bytes), (nodes, bytes));
        let (status, _) = doc.read(nodes, bytes);
        assert_eq!(status, OK);
        // Every parent comes before its child, one level up; every label is the one inserted.
        for (entry, node) in doc.nodes[..nodes as usize].iter().enumerate() {
            if entry == 0 {
                assert_eq!((node.parent, node.depth), (u32::MAX, 0));
                continue;
            }
            assert!(node.parent < entry as u32);
            assert_eq!(doc.nodes[node.parent as usize].depth + 1, node.depth);
            let index = doc.ids.iter().position(|id| *id == node.node).unwrap();
            let wanted = operations[index].style.label_length;
            assert_eq!(node.label_length, wanted);
            if wanted > 0 {
                assert_eq!(doc.label(node), format!("node {index}"));
            }
        }
    }
}

#[test]
fn reading_the_tree_allocates_nothing() {
    let mut operations = vec![insert(None, Role::List, (0, 0))];
    for _ in 0..30 {
        operations.push(insert(Some(0), Role::ListItem, (0, 0)));
    }
    let mut doc = Doc::new(&operations, "");
    let before = allocations();
    for _ in 0..10 {
        assert_eq!(doc.read(u32::MAX, u32::MAX).0, OK);
    }
    assert_eq!(allocations(), before);
}
