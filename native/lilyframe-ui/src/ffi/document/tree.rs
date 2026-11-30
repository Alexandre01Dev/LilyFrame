//! C ABI for the whole tree of a retained document (what an inspector shows).

use std::mem::{forget, size_of};
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::{
    BUFFER_TOO_SMALL, DOCUMENT_POISONED, INVALID_ARGUMENT, INVALID_COUNT, OK, PANIC,
    REENTRANT_CALL, RawNodeId, UiDocumentHandle, checked_range, disjoint, enter, optional_range,
    raw_id,
};
use crate::retained::{TreeNode, TreeSink};

/// `lf_ui_tree_node`: one node of the tree.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawTreeNode {
    pub node: RawNodeId,
    /// The parent's entry, or `u32::MAX` for the root.
    pub parent: u32,
    pub depth: u32,
    pub role: u32,
    /// `LF_UI_TREE_TEXT`, `LF_UI_TREE_LABEL`.
    pub flags: u32,
    pub text_start: u32,
    pub text_length: u32,
    pub label_start: u32,
    pub label_length: u32,
}

/// `lf_ui_tree_info`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawTreeInfo {
    pub document_revision: u64,
    pub node_count: u32,
    pub text_bytes: u32,
}

const _: () = {
    assert!(size_of::<RawTreeNode>() == 48);
    assert!(std::mem::offset_of!(RawTreeNode, label_length) == 44);
    assert!(size_of::<RawTreeInfo>() == 16);
};

const NONE: u32 = u32::MAX;

/// Writes entries and string bytes into caller buffers while they have room, and counts them all.
struct Writer {
    nodes: *mut RawTreeNode,
    node_capacity: usize,
    text: *mut u8,
    text_capacity: usize,
    node_count: usize,
    text_count: usize,
}

impl TreeSink for Writer {
    fn text(&mut self, piece: &str) {
        let bytes = piece.as_bytes();
        let room = self.text_capacity.saturating_sub(self.text_count);
        let copied = bytes.len().min(room);
        if copied > 0 {
            // SAFETY: text_count + copied <= capacity of a shape-checked, disjoint, writable caller range; the piece is
            // the document's own storage, which cannot overlap the caller's buffer.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    bytes.as_ptr(),
                    self.text.add(self.text_count),
                    copied,
                )
            };
        }
        self.text_count += bytes.len();
    }

    fn node(&mut self, node: TreeNode) {
        if self.node_count < self.node_capacity {
            let raw = RawTreeNode {
                node: raw_id(Some(node.node)),
                parent: node.parent.unwrap_or(NONE),
                depth: node.depth,
                role: node.role,
                flags: node.flags,
                text_start: node.text_start,
                text_length: node.text_length,
                label_start: node.label_start,
                label_length: node.label_length,
            };
            // SAFETY: index < capacity of a shape-checked, disjoint, writable caller range.
            unsafe { self.nodes.add(self.node_count).write(raw) };
        }
        self.node_count += 1;
    }
}

/// Write the committed document's whole tree into caller buffers, allocating nothing.
///
/// On `LF_UI_BUFFER_TOO_SMALL` the info holds the counts the buffers need and their contents are unspecified.
///
/// # Safety
/// As for `lf_ui_document_read_accessibility`: an exclusively owned document, live disjoint writable ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_tree(
    document: *mut UiDocumentHandle,
    nodes: *mut RawTreeNode,
    node_capacity: u32,
    text: *mut u8,
    text_capacity: u32,
    out_info: *mut RawTreeInfo,
) -> u32 {
    let (Some(document_range), Some(info_range)) =
        (checked_range(document, 1), checked_range(out_info, 1))
    else {
        return INVALID_ARGUMENT;
    };
    let (Some(node_range), Some(text_range)) = (
        optional_range(nodes.cast_const(), node_capacity as usize),
        optional_range(text.cast_const(), text_capacity as usize),
    ) else {
        return INVALID_ARGUMENT;
    };
    if !disjoint(&[
        Some(document_range),
        Some(info_range),
        node_range,
        text_range,
    ]) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked, disjoint; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        // SAFETY: shape-checked writable slot, disjoint from every other range.
        unsafe { out_info.write(RawTreeInfo::default()) };
        return REENTRANT_CALL;
    };
    let mut info = RawTreeInfo {
        document_revision: handle.document.document_revision(),
        ..RawTreeInfo::default()
    };
    let status = if handle.poisoned {
        DOCUMENT_POISONED
    } else {
        let mut writer = Writer {
            nodes,
            node_capacity: node_capacity as usize,
            text,
            text_capacity: text_capacity as usize,
            node_count: 0,
            text_count: 0,
        };
        let document = &handle.document;
        match catch_unwind(AssertUnwindSafe(|| document.tree(&mut writer))) {
            Ok(counts) => match (
                u32::try_from(counts.nodes),
                u32::try_from(counts.text_bytes),
            ) {
                (Ok(node_count), Ok(text_bytes)) => {
                    info.node_count = node_count;
                    info.text_bytes = text_bytes;
                    if counts.nodes > writer.node_capacity
                        || counts.text_bytes > writer.text_capacity
                    {
                        BUFFER_TOO_SMALL
                    } else {
                        OK
                    }
                }
                _ => INVALID_COUNT,
            },
            Err(payload) => {
                forget(payload);
                handle.poisoned = true;
                PANIC
            }
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_info.write(info) };
    status
}

#[cfg(test)]
mod tests;
