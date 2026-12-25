//! C ABI for what an emulated DOM reads of the committed layout (document ABI 26): a node's boxes as the CSSOM View
//! reads them, and its style as the host sent it.

use std::slice;

use super::pointer::{RawPointerResult, checked_call};
use super::{
    BUFFER_TOO_SMALL, DOCUMENT_POISONED, INVALID_ARGUMENT, INVALID_COUNT, INVALID_REFERENCE, NO_OPERATION, OK,
    REENTRANT_CALL, RawEdges, RawNodeId, RawStyle, STALE_ID, STALE_REVISION, UiDocumentHandle, WRONG_DOCUMENT,
    checked_range, enter, optional_range, overlaps, raw_id, raw_style,
};
use crate::flex::Edges;
use crate::retained::{MAX_POINTER_INPUTS, NodeBoxes, NodeId, NodePlace, UiDocument, WaysUp};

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

/// Whether a node's box is at a point, both as laid out (`lf_ui_scene_item`'s coordinates): `out` is 1 when its rectangle
/// holds the point and, for an inline box or a text that goes over several lines, one of them does, else 0. What a host that
/// looks for a point in the scene asks of the rectangles that hold it: that of a wrapped link holds the text beside it too.
/// Additive to document ABI 52.
///
/// `LF_UI_WRONG_DOCUMENT` or `LF_UI_STALE_ID` for an identifier naming no live node of the document, `LF_UI_STALE_REVISION`
/// while changes wait for their layout (`lf_ui_document_hold_layout`): `out` is written for `LF_UI_OK` alone.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`, `out` a writable `u32` apart from it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_is_at(
    document: *mut UiDocumentHandle,
    node: RawNodeId,
    x: f64,
    y: f64,
    out: *mut u32,
) -> u32 {
    let (Some(document_range), Some(range)) = (checked_range(document, 1), checked_range(out.cast_const(), 1)) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &range) || !x.is_finite() || !y.is_finite() {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    if handle.poisoned {
        return DOCUMENT_POISONED;
    }
    let document = &handle.document;
    let id = NodeId::from_parts(node.document, node.slot, node.generation);
    if id.document() != document.epoch() {
        return WRONG_DOCUMENT;
    }
    if !document.is_live(id) {
        return STALE_ID;
    }
    if document.owes_layout() {
        return STALE_REVISION;
    }
    // SAFETY: shape-checked writable slot, disjoint from the document.
    unsafe { out.write(u32::from(document.is_at(id, x, y))) };
    OK
}

/// A node's boxes where they are drawn, as `getClientRects` gives them (CSSOM View 1 §6): one for each line an inline box or a
/// text is on, from the first, else its box (`lf_ui_box`'s drawn one); none for a node without a box. `rects` takes x, y,
/// width and height for each, `rect_capacity` of them at most; `out_count` is how many there are, written for `LF_UI_OK` and
/// for `LF_UI_BUFFER_TOO_SMALL`, which writes no box. Additive to document ABI 52.
///
/// `LF_UI_WRONG_DOCUMENT` or `LF_UI_STALE_ID` for an identifier naming no live node of the document, `LF_UI_STALE_REVISION`
/// while changes wait for their layout (`lf_ui_document_hold_layout`).
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`; `rects` (which may be null for a capacity of 0) is writable for
/// four doubles a box and `out_count` a writable `u32`, apart from each other and from the document.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_client_rects(
    document: *mut UiDocumentHandle,
    node: RawNodeId,
    rects: *mut f64,
    rect_capacity: u32,
    out_count: *mut u32,
) -> u32 {
    let boxes = |document: &UiDocument, id| {
        document.client_rects(id).iter().map(|rect| [rect.x, rect.y, rect.width, rect.height]).collect()
    };
    // SAFETY: as this function's own.
    unsafe { read_all(document, node, rects.cast::<[f64; 4]>(), rect_capacity, out_count, boxes) }
}

/// The parts a transformed box the columns broke is drawn in: each of its fragments through the transformation about that one,
/// with what is in it. `parts` takes four values for each, `part_capacity` of them at most: the fragment as laid out (x, y,
/// width, height). `out_count` is how many there are, 64 at most and 0 for a box drawn at once, written for `LF_UI_OK` and for
/// `LF_UI_BUFFER_TOO_SMALL`, which writes no part. Additive to document ABI 52.
///
/// Its errors are those of `lf_ui_document_read_client_rects`.
///
/// # Safety
/// As for `lf_ui_document_read_client_rects`, `parts` writable for four doubles a part.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_parts(
    document: *mut UiDocumentHandle,
    node: RawNodeId,
    parts: *mut f64,
    part_capacity: u32,
    out_count: *mut u32,
) -> u32 {
    // SAFETY: as this function's own.
    unsafe { read_all(document, node, parts.cast::<[f64; 4]>(), part_capacity, out_count, |document, id| document.parts(id)) }
}

/// All `read` says of a node into `values`, or their count alone when there is no room for them.
///
/// # Safety
/// As for `lf_ui_document_read_client_rects`, `values` writable for `capacity` of them.
unsafe fn read_all<const N: usize>(
    document: *mut UiDocumentHandle,
    node: RawNodeId,
    values: *mut [f64; N],
    capacity: u32,
    out_count: *mut u32,
    read: impl Fn(&UiDocument, NodeId) -> Vec<[f64; N]>,
) -> u32 {
    let (Some(document_range), Some(range)) = (checked_range(document, 1), checked_range(out_count.cast_const(), 1)) else {
        return INVALID_ARGUMENT;
    };
    let Some(value_range) = optional_range(values.cast_const(), capacity as usize) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &range)
        || value_range.is_some_and(|values| overlaps(&document_range, &values) || overlaps(&range, &values))
    {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    if handle.poisoned {
        return DOCUMENT_POISONED;
    }
    let document = &handle.document;
    let id = NodeId::from_parts(node.document, node.slot, node.generation);
    if id.document() != document.epoch() {
        return WRONG_DOCUMENT;
    }
    if !document.is_live(id) {
        return STALE_ID;
    }
    if document.owes_layout() {
        return STALE_REVISION;
    }
    let found = read(document, id);
    let count = u32::try_from(found.len()).unwrap_or(u32::MAX);
    // SAFETY: shape-checked writable slot, disjoint from the document and the values.
    unsafe { out_count.write(count) };
    if count > capacity {
        return BUFFER_TOO_SMALL;
    }
    for (index, value) in found.into_iter().enumerate() {
        // SAFETY: `index` is below `capacity`, whose range was checked.
        unsafe { values.add(index).write(value) };
    }
    OK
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

/// The containing block an inline box is for the absolute boxes in it (CSS 2.1 §10.1): from its first fragment's start
/// padding edge to its last one's end one, a negative size taken as zero, where `lf_ui_document_read_boxes` has its
/// border box; `out` is its x, y, width and height. Additive to document ABI 52.
///
/// `LF_UI_INVALID_REFERENCE` for a node that is no such block (not an inline box, one neither positioned nor made to hold
/// absolute boxes, one on no line, one without such a box in it), `LF_UI_WRONG_DOCUMENT` or `LF_UI_STALE_ID` for an identifier
/// naming no live node of the document, `LF_UI_STALE_REVISION` while changes wait for their layout
/// (`lf_ui_document_hold_layout`): `out` is written for `LF_UI_OK` alone.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`, `out` four writable doubles apart from it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_inline_containing_block(
    document: *mut UiDocumentHandle,
    node: RawNodeId,
    out: *mut f64,
) -> u32 {
    let (Some(document_range), Some(range)) = (checked_range(document, 1), checked_range(out.cast_const(), 4)) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &range) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    if handle.poisoned {
        return DOCUMENT_POISONED;
    }
    let document = &handle.document;
    let id = NodeId::from_parts(node.document, node.slot, node.generation);
    if id.document() != document.epoch() {
        return WRONG_DOCUMENT;
    }
    if !document.is_live(id) {
        return STALE_ID;
    }
    if document.owes_layout() {
        return STALE_REVISION;
    }
    let Some(block) = document.inline_containing_block(id) else {
        return INVALID_REFERENCE;
    };
    // SAFETY: shape-checked writable range, disjoint from the document.
    unsafe { out.cast::<[f64; 4]>().write(block) };
    OK
}

/// What a sticky box may move by as the window scrolls, for a host that scrolls it itself: `out` is, across then down,
/// where the flow puts its border box (2), how far its margin box is from its containing block's edge before it (2) and
/// after it (2), then its left, top, right and bottom insets in pixels, a percentage taken of the root's box, NaN for
/// `auto` (4); in `lf_ui_document_read_boxes`' coordinates at a scroll of 0. Additive to document ABI 52.
///
/// `LF_UI_INVALID_REFERENCE` for a node that is no sticky box or has no box; the other errors are
/// `lf_ui_document_inline_containing_block`'s: `out` is written for `LF_UI_OK` alone.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`, `out` ten writable doubles apart from it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_sticky_room(
    document: *mut UiDocumentHandle,
    node: RawNodeId,
    out: *mut f64,
) -> u32 {
    let (Some(document_range), Some(range)) = (checked_range(document, 1), checked_range(out.cast_const(), 10)) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &range) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    if handle.poisoned {
        return DOCUMENT_POISONED;
    }
    let document = &handle.document;
    let id = NodeId::from_parts(node.document, node.slot, node.generation);
    if id.document() != document.epoch() {
        return WRONG_DOCUMENT;
    }
    if !document.is_live(id) {
        return STALE_ID;
    }
    if document.owes_layout() {
        return STALE_REVISION;
    }
    let Some(room) = document.sticky_room(id) else {
        return INVALID_REFERENCE;
    };
    let ([x, y], [left, top], [right, bottom], [a, b, c, d]) = (room.origin, room.before, room.after, room.inset);
    // SAFETY: shape-checked writable range, disjoint from the document.
    unsafe { out.cast::<[f64; 10]>().write([x, y, left, top, right, bottom, a, b, c, d]) };
    OK
}

/// The number of the string `text` (UTF-8, `length` bytes) as a text leaf's `content` says it: what its lines that break at a
/// soft hyphen end with (CSS `hyphenate-character`), 0 for `-`. The process keeps 1,024 strings of 64 bytes: a longer one is
/// cut, and one more is `-`. Additive to document ABI 52.
///
/// # Safety
/// `text` is `length` readable bytes, or null with a length of 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_hyphen(text: *const u8, length: u32) -> u32 {
    let bytes = if length == 0 {
        &[][..]
    } else {
        let Some(range) = checked_range(text, length as usize) else { return 0 };
        // SAFETY: shape-checked; the caller guarantees the bytes are readable.
        unsafe { std::slice::from_raw_parts(text, range.len()) }
    };
    std::str::from_utf8(bytes).map_or(0, |text| u32::from(crate::text::Hyphen::of(text).number()))
}
