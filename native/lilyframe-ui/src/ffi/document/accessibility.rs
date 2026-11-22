//! C ABI for the accessibility tree of a retained document.

use std::mem::{forget, size_of};
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::{
    BUFFER_TOO_SMALL, DOCUMENT_POISONED, INVALID_ARGUMENT, INVALID_COUNT, OK, PANIC,
    REENTRANT_CALL, RawNodeId, RawPaintRect, UiDocumentHandle, checked_range, disjoint, enter,
    optional_range, raw_id,
};
use crate::retained::{AccessNode, AccessSink};

/// `lf_ui_access_node`: one node of the accessibility tree.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawAccessNode {
    pub node: RawNodeId,
    /// The parent's entry, or `u32::MAX` for the root.
    pub parent: u32,
    pub depth: u32,
    pub role: u32,
    pub states: u32,
    pub name_start: u32,
    pub name_length: u32,
    pub bounds: RawPaintRect,
}

/// `lf_ui_access_info`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawAccessInfo {
    pub document_revision: u64,
    pub node_count: u32,
    pub name_bytes: u32,
    /// The focused node's entry, or `u32::MAX`.
    pub focused: u32,
    pub reserved: u32,
}

const _: () = {
    assert!(size_of::<RawAccessNode>() == 56);
    assert!(std::mem::offset_of!(RawAccessNode, bounds) == 40);
    assert!(size_of::<RawAccessInfo>() == 24);
};

const NONE: u32 = u32::MAX;

/// Writes entries and name bytes into caller buffers while they have room, and counts them all.
struct Writer {
    nodes: *mut RawAccessNode,
    node_capacity: usize,
    names: *mut u8,
    name_capacity: usize,
    node_count: usize,
    name_count: usize,
}

impl AccessSink for Writer {
    fn name(&mut self, piece: &str) {
        let bytes = piece.as_bytes();
        let room = self.name_capacity.saturating_sub(self.name_count);
        let copied = bytes.len().min(room);
        if copied > 0 {
            // SAFETY: name_count + copied <= capacity of a shape-checked, disjoint, writable caller range; the
            // piece is a live string that cannot overlap the caller's buffer (it is the document's own storage).
            unsafe {
                std::ptr::copy_nonoverlapping(
                    bytes.as_ptr(),
                    self.names.add(self.name_count),
                    copied,
                )
            };
        }
        self.name_count += bytes.len();
    }

    fn node(&mut self, node: AccessNode) {
        if self.node_count < self.node_capacity {
            let raw = RawAccessNode {
                node: raw_id(Some(node.node)),
                parent: node.parent.unwrap_or(NONE),
                depth: node.depth,
                role: node.role as u32,
                states: node.states,
                name_start: node.name_start,
                name_length: node.name_length,
                bounds: RawPaintRect {
                    x: node.bounds.x as f32,
                    y: node.bounds.y as f32,
                    width: node.bounds.width as f32,
                    height: node.bounds.height as f32,
                },
            };
            // SAFETY: index < capacity of a shape-checked, disjoint, writable caller range.
            unsafe { self.nodes.add(self.node_count).write(raw) };
        }
        self.node_count += 1;
    }
}

/// Write the committed document's accessibility tree into caller buffers, allocating nothing.
///
/// On `LF_UI_BUFFER_TOO_SMALL` the info holds the counts the buffers need and their contents are unspecified.
///
/// # Safety
/// As for `lf_ui_document_read_paint`: an exclusively owned document, live disjoint writable ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_accessibility(
    document: *mut UiDocumentHandle,
    nodes: *mut RawAccessNode,
    node_capacity: u32,
    names: *mut u8,
    name_capacity: u32,
    out_info: *mut RawAccessInfo,
) -> u32 {
    let (Some(document_range), Some(info_range)) =
        (checked_range(document, 1), checked_range(out_info, 1))
    else {
        return INVALID_ARGUMENT;
    };
    let (Some(node_range), Some(name_range)) = (
        optional_range(nodes.cast_const(), node_capacity as usize),
        optional_range(names.cast_const(), name_capacity as usize),
    ) else {
        return INVALID_ARGUMENT;
    };
    if !disjoint(&[
        Some(document_range),
        Some(info_range),
        node_range,
        name_range,
    ]) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked, disjoint; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        // SAFETY: shape-checked writable slot, disjoint from every other range.
        unsafe { out_info.write(RawAccessInfo::default()) };
        return REENTRANT_CALL;
    };
    let mut info = RawAccessInfo {
        document_revision: handle.document.document_revision(),
        focused: NONE,
        ..RawAccessInfo::default()
    };
    let status = if handle.poisoned {
        DOCUMENT_POISONED
    } else {
        let mut writer = Writer {
            nodes,
            node_capacity: node_capacity as usize,
            names,
            name_capacity: name_capacity as usize,
            node_count: 0,
            name_count: 0,
        };
        let document = &handle.document;
        match catch_unwind(AssertUnwindSafe(|| document.accessibility(&mut writer))) {
            Ok(counts) => match (
                u32::try_from(counts.nodes),
                u32::try_from(counts.name_bytes),
            ) {
                (Ok(node_count), Ok(name_bytes)) => {
                    info.node_count = node_count;
                    info.name_bytes = name_bytes;
                    // Bounded by the node count.
                    info.focused = counts.focused.map_or(NONE, |entry| entry as u32);
                    if counts.nodes > writer.node_capacity
                        || counts.name_bytes > writer.name_capacity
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
