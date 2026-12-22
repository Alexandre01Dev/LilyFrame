//! C ABI for what an emulated DOM reads of the committed layout (document ABI 26): a node's boxes as the CSSOM View
//! reads them, and its style as the host sent it.

use std::slice;

use super::pointer::{RawPointerResult, checked_call};
use super::{
    BUFFER_TOO_SMALL, DOCUMENT_POISONED, INVALID_COUNT, NO_OPERATION, OK, RawEdges, RawNodeId,
    RawStyle, UiDocumentHandle, optional_range, raw_id, raw_style,
};
use crate::flex::Edges;
use crate::retained::{MAX_POINTER_INPUTS, NodeBoxes, NodeId, NodePlace, WaysUp};

/// `lf_ui_box`: a node's boxes for the CSSOM View, in scene coordinates.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawBox {
    pub node: RawNodeId,
    pub flags: u32,
    pub reserved: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub margin: RawEdges,
    pub border: RawEdges,
    pub padding: RawEdges,
    pub client_width: f64,
    pub client_height: f64,
    pub scroll_width: f64,
    pub scroll_height: f64,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub offset_parent: RawNodeId,
    pub offset_x: f64,
    pub offset_y: f64,
    /// Document ABI 46: the border box where it is drawn (`NodeBoxes::drawn_box`).
    pub drawn_x: f64,
    pub drawn_y: f64,
    pub drawn_width: f64,
    pub drawn_height: f64,
}

const _: () = {
    assert!(size_of::<RawBox>() == 264);
    assert!(std::mem::offset_of!(RawBox, drawn_x) == 232);
    assert!(std::mem::offset_of!(RawBox, drawn_height) == 256);
    assert!(std::mem::offset_of!(RawBox, x) == 24);
    assert!(std::mem::offset_of!(RawBox, margin) == 56);
    assert!(std::mem::offset_of!(RawBox, client_width) == 152);
    assert!(std::mem::offset_of!(RawBox, offset_parent) == 200);
    assert!(std::mem::offset_of!(RawBox, offset_y) == 224);
};

fn raw_edges(edges: Edges) -> RawEdges {
    RawEdges {
        left: edges.left,
        top: edges.top,
        right: edges.right,
        bottom: edges.bottom,
    }
}

fn raw_box(node: NodeId, boxes: Option<NodeBoxes>) -> RawBox {
    let Some(boxes) = boxes else {
        return RawBox::default();
    };
    RawBox {
        node: raw_id(Some(node)),
        flags: boxes.flags,
        reserved: 0,
        x: boxes.border_box.x,
        y: boxes.border_box.y,
        width: boxes.border_box.width,
        height: boxes.border_box.height,
        margin: raw_edges(boxes.margin),
        border: raw_edges(boxes.border),
        padding: raw_edges(boxes.padding),
        client_width: boxes.client.0,
        client_height: boxes.client.1,
        scroll_width: boxes.scroll_size.0,
        scroll_height: boxes.scroll_size.1,
        scroll_x: boxes.scroll.0,
        scroll_y: boxes.scroll.1,
        offset_parent: raw_id(boxes.offset_parent),
        offset_x: boxes.offset.0,
        offset_y: boxes.offset.1,
        drawn_x: boxes.drawn_box.x,
        drawn_y: boxes.drawn_box.y,
        drawn_width: boxes.drawn_box.width,
        drawn_height: boxes.drawn_box.height,
    }
}

/// The place alone (`lf_ui_document_read_places`): what is not one is left zero.
fn raw_place(node: NodeId, place: Option<NodePlace>) -> RawBox {
    let Some(place) = place else {
        return RawBox::default();
    };
    RawBox {
        node: raw_id(Some(node)),
        flags: place.flags,
        x: place.border_box.x,
        y: place.border_box.y,
        width: place.border_box.width,
        height: place.border_box.height,
        border: raw_edges(place.border),
        client_width: place.client.0,
        client_height: place.client.1,
        drawn_x: place.drawn_box.x,
        drawn_y: place.drawn_box.y,
        drawn_width: place.drawn_box.width,
        drawn_height: place.drawn_box.height,
        ..RawBox::default()
    }
}

/// Read one record per node into `out`, all zero for an identifier naming no live node; the shared shape and status
/// rules of the pointer calls.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
unsafe fn read_each<T: Copy>(
    document: *mut UiDocumentHandle,
    nodes: *const RawNodeId,
    node_count: u32,
    out: *mut T,
    capacity: u32,
    out_result: *mut RawPointerResult,
    read: impl Fn(&crate::retained::UiDocument, NodeId) -> T,
) -> u32 {
    let count = node_count as usize;
    let used_input = if count <= MAX_POINTER_INPUTS {
        count
    } else {
        0
    };
    // SAFETY: forwarded caller contract; ranges are checked before use.
    let handle = match unsafe {
        checked_call(
            document,
            out_result,
            &[
                optional_range(nodes, used_input),
                optional_range(out.cast_const(), capacity as usize),
            ],
        )
    } {
        Ok(handle) => handle,
        Err(status) => return status,
    };
    let mut report = RawPointerResult {
        scene_revision: handle.document.scene_revision(),
        error_input: NO_OPERATION,
        ..RawPointerResult::default()
    };
    let status = if handle.poisoned {
        DOCUMENT_POISONED
    } else if count > MAX_POINTER_INPUTS {
        INVALID_COUNT
    } else if (capacity as usize) < count {
        report.count = node_count;
        BUFFER_TOO_SMALL
    } else {
        let input: &[RawNodeId] = if count == 0 {
            &[]
        } else {
            // SAFETY: checked shape; the caller guarantees initialized, unmutated input.
            unsafe { slice::from_raw_parts(nodes, count) }
        };
        for (index, raw) in input.iter().enumerate() {
            let node = NodeId::from_parts(raw.document, raw.slot, raw.generation);
            // SAFETY: index < count <= capacity; checked disjoint writable range.
            unsafe { out.add(index).write(read(&handle.document, node)) };
        }
        report.count = node_count;
        OK
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(report) };
    status
}

/// Each node's boxes as the CSSOM View reads them (document ABI 26), all zero for an identifier naming no live node.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_boxes(
    document: *mut UiDocumentHandle,
    nodes: *const RawNodeId,
    node_count: u32,
    boxes: *mut RawBox,
    box_capacity: u32,
    out_result: *mut RawPointerResult,
) -> u32 {
    // SAFETY: forwarded caller contract.
    unsafe {
        read_each(
            document,
            nodes,
            node_count,
            boxes,
            box_capacity,
            out_result,
            |document, node| raw_box(node, document.node_boxes(node)),
        )
    }
}

/// Where each node's box is, as `lf_ui_document_read_boxes` gives it, without the rest of the record: its flags, its
/// border box as laid out and as drawn, its border widths and its client size; the other members zero. A page asks this
/// of thousands of boxes a frame, and the rest costs a walk of each one's children. Additive to document ABI 51.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_places(
    document: *mut UiDocumentHandle,
    nodes: *const RawNodeId,
    node_count: u32,
    boxes: *mut RawBox,
    box_capacity: u32,
    out_result: *mut RawPointerResult,
) -> u32 {
    let ways = std::cell::RefCell::new(WaysUp::default());
    // SAFETY: forwarded caller contract.
    unsafe {
        read_each(
            document,
            nodes,
            node_count,
            boxes,
            box_capacity,
            out_result,
            |document, node| raw_place(node, document.node_place(node, &mut ways.borrow_mut())),
        )
    }
}

/// Each node's committed style as the host sent it (document ABI 26), its text, label and grid ranges zero; all zero
/// for an identifier naming no live node.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_styles(
    document: *mut UiDocumentHandle,
    nodes: *const RawNodeId,
    node_count: u32,
    styles: *mut RawStyle,
    style_capacity: u32,
    out_result: *mut RawPointerResult,
) -> u32 {
    // SAFETY: forwarded caller contract.
    unsafe {
        read_each(
            document,
            nodes,
            node_count,
            styles,
            style_capacity,
            out_result,
            |document, node| match document.style_of(node) {
                Some(style) => sent_style(style),
                None => RawStyle::default(),
            },
        )
    }
}

/// A committed style as the host sent it, its string ranges zero (they named the batch's text).
fn sent_style(style: &crate::retained::Style) -> RawStyle {
    let mut raw = raw_style(style);
    raw.text_offset = 0;
    raw.label_offset = 0;
    raw.grid_template_columns_offset = 0;
    raw.grid_template_rows_offset = 0;
    raw.grid_template_areas_offset = 0;
    raw.grid_auto_columns_offset = 0;
    raw.grid_auto_rows_offset = 0;
    for line in [
        &mut raw.grid_row_start,
        &mut raw.grid_row_end,
        &mut raw.grid_column_start,
        &mut raw.grid_column_end,
    ] {
        line.name_offset = 0;
    }
    raw
}
