//! C ABI for hit-testing and batched pointer events on a retained document.

use std::mem::{forget, size_of};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use super::{
    BUFFER_TOO_SMALL, DOCUMENT_POISONED, DocumentState, INVALID_ARGUMENT, INVALID_COUNT,
    NO_OPERATION, OK, PANIC, REENTRANT_CALL, RawNodeId, UiDocumentHandle, checked_range, disjoint,
    enter, optional_range, overlaps, raw_id,
};
use crate::retained::{
    MAX_POINTER_INPUTS, NodeId, PointerAction, PointerError, PointerEvent, PointerEventKind,
    PointerInput, ScrollState,
};

const ALLOCATION_FAILED: u32 = 9;
const MALFORMED_INPUT: u32 = 26;
const POINTER_LIMIT: u32 = 27;
const POINTER_SEQUENCE: u32 = 28;

const POINTER_MOVE: u32 = 1;
const POINTER_DOWN: u32 = 2;
const POINTER_UP: u32 = 3;
const POINTER_LEAVE: u32 = 4;

const EVENT_ENTER: u32 = 1;
const EVENT_LEAVE: u32 = 2;
const EVENT_DOWN: u32 = 3;
const EVENT_UP: u32 = 4;
const EVENT_MOVE: u32 = 5;
const EVENT_PRESS: u32 = 6;
const EVENT_RELEASE: u32 = 7;
const EVENT_CLICK: u32 = 8;
const EVENT_FOCUS_OUT: u32 = 9;
const EVENT_FOCUS_IN: u32 = 10;

/// `LF_UI_STATE_*`: a node's interaction state bits.
const STATE_HOVERED: u32 = 1;
const STATE_PRESSED: u32 = 2;
const STATE_FOCUSED: u32 = 4;
const STATE_FOCUS_VISIBLE: u32 = 8;
const STATE_FOCUS_WITHIN: u32 = 16;

const EVENT_TARGET_REMOVED: u32 = 1;

/// `lf_ui_pointer_input`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RawPointerInput {
    pub kind: u32,
    pub pointer: u32,
    pub button: u32,
    pub reserved: u32,
    pub x: f64,
    pub y: f64,
}

/// `lf_ui_pointer_event`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawPointerEvent {
    pub kind: u32,
    pub pointer: u32,
    pub button: u32,
    pub input: u32,
    pub target: RawNodeId,
    pub x: f64,
    pub y: f64,
    pub local_x: f64,
    pub local_y: f64,
    pub flags: u32,
    pub buttons: u32,
    pub path_start: u32,
    pub path_length: u32,
}

/// `lf_ui_point`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RawPoint {
    pub x: f64,
    pub y: f64,
}

/// `lf_ui_pointer_result`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawPointerResult {
    pub scene_revision: u64,
    pub count: u32,
    pub error_input: u32,
    /// `lf_ui_document_pointer_events`: path entries written, or required on BUFFER_TOO_SMALL.
    pub path_count: u32,
    pub reserved: u32,
}

const _: () = {
    assert!(size_of::<RawPointerInput>() == 32);
    assert!(size_of::<RawPointerEvent>() == 80);
    assert!(std::mem::offset_of!(RawPointerEvent, path_start) == 72);
    assert!(size_of::<RawPoint>() == 16);
    assert!(size_of::<RawPointerResult>() == 24);
};

/// Apply a batch of pointer inputs and write the resulting events.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_pointer_events(
    document: *mut UiDocumentHandle,
    inputs: *const RawPointerInput,
    input_count: u32,
    events: *mut RawPointerEvent,
    event_capacity: u32,
    paths: *mut RawNodeId,
    path_capacity: u32,
    out_result: *mut RawPointerResult,
) -> u32 {
    let count = input_count as usize;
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
                optional_range(inputs, used_input),
                optional_range(events.cast_const(), event_capacity as usize),
                optional_range(paths.cast_const(), path_capacity as usize),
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
    } else {
        let input: &[RawPointerInput] = if count == 0 {
            &[]
        } else {
            // SAFETY: checked shape; the caller guarantees initialized, unmutated input.
            unsafe { slice::from_raw_parts(inputs, count) }
        };
        let output = Output {
            events,
            event_capacity: event_capacity as usize,
            paths,
            path_capacity: path_capacity as usize,
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            dispatch(handle, input, output, &mut report)
        }));
        match outcome {
            Ok(status) => status,
            Err(payload) => {
                forget(payload);
                handle.poisoned = true;
                handle.document.discard_pointer();
                report.count = 0;
                report.path_count = 0;
                report.error_input = NO_OPERATION;
                PANIC
            }
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(report) };
    status
}

/// Hit-test a batch of points: one identifier per point (all-zero where nothing is hit).
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_hit_test(
    document: *mut UiDocumentHandle,
    points: *const RawPoint,
    point_count: u32,
    hits: *mut RawNodeId,
    hit_capacity: u32,
    out_result: *mut RawPointerResult,
) -> u32 {
    let count = point_count as usize;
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
                optional_range(points, used_input),
                optional_range(hits.cast_const(), hit_capacity as usize),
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
    } else {
        let input: &[RawPoint] = if count == 0 {
            &[]
        } else {
            // SAFETY: checked shape; the caller guarantees initialized, unmutated input.
            unsafe { slice::from_raw_parts(points, count) }
        };
        if let Some(index) = input
            .iter()
            .position(|point| !(point.x.is_finite() && point.y.is_finite()))
        {
            report.error_input = index as u32;
            MALFORMED_INPUT
        } else if (hit_capacity as usize) < count {
            report.count = point_count;
            BUFFER_TOO_SMALL
        } else {
            for (index, point) in input.iter().enumerate() {
                let hit = raw_id(handle.document.hit_test(point.x, point.y));
                // SAFETY: index < count <= capacity; checked disjoint writable range.
                unsafe { hits.add(index).write(hit) };
            }
            report.count = point_count;
            OK
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(report) };
    status
}

/// `lf_ui_cursor`: the node a point hits (all zero for none), its cursor keyword (`auto` resolved) and image.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawCursor {
    pub node: RawNodeId,
    pub cursor: u32,
    pub image: u32,
}

const _: () = assert!(size_of::<RawCursor>() == 24);

/// The cursor at each point (document ABI 17): the node `lf_ui_document_hit_test` finds there and its computed
/// cursor, `auto` resolved (`UiDocument::cursor_at`).
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_cursor_at(
    document: *mut UiDocumentHandle,
    points: *const RawPoint,
    point_count: u32,
    cursors: *mut RawCursor,
    cursor_capacity: u32,
    out_result: *mut RawPointerResult,
) -> u32 {
    let count = point_count as usize;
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
                optional_range(points, used_input),
                optional_range(cursors.cast_const(), cursor_capacity as usize),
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
    } else {
        let input: &[RawPoint] = if count == 0 {
            &[]
        } else {
            // SAFETY: checked shape; the caller guarantees initialized, unmutated input.
            unsafe { slice::from_raw_parts(points, count) }
        };
        if let Some(index) = input
            .iter()
            .position(|point| !(point.x.is_finite() && point.y.is_finite()))
        {
            report.error_input = index as u32;
            MALFORMED_INPUT
        } else if (cursor_capacity as usize) < count {
            report.count = point_count;
            BUFFER_TOO_SMALL
        } else {
            for (index, point) in input.iter().enumerate() {
                let found = handle.document.cursor_at(point.x, point.y);
                let cursor = RawCursor {
                    node: raw_id(found.node),
                    cursor: u32::from(found.keyword),
                    image: found.image,
                };
                // SAFETY: index < count <= capacity; checked disjoint writable range.
                unsafe { cursors.add(index).write(cursor) };
            }
            report.count = point_count;
            OK
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(report) };
    status
}

/// `lf_ui_scroll`: a node and its scroll position: where to scroll it (`max_x`, `max_y` ignored), or where it is and
/// how far it scrolls.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawScroll {
    pub node: RawNodeId,
    pub x: f64,
    pub y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

const _: () = assert!(size_of::<RawScroll>() == 48);

fn raw_scroll(node: NodeId, state: Option<ScrollState>) -> RawScroll {
    match state {
        Some(state) => RawScroll {
            node: raw_id(Some(node)),
            x: state.x,
            y: state.y,
            max_x: state.max_x,
            max_y: state.max_y,
        },
        None => RawScroll::default(),
    }
}

/// Scroll nodes (document ABI 18): each entry's node to its `x` and `y`, clamped to how far it scrolls, in order;
/// one state per entry (the node, all zero for an identifier naming no live node, which changes nothing). A
/// non-finite offset is `LF_UI_MALFORMED_INPUT` at its entry and changes nothing.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_set_scroll(
    document: *mut UiDocumentHandle,
    scrolls: *const RawScroll,
    scroll_count: u32,
    states: *mut RawScroll,
    state_capacity: u32,
    out_result: *mut RawPointerResult,
) -> u32 {
    let count = scroll_count as usize;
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
                optional_range(scrolls, used_input),
                optional_range(states.cast_const(), state_capacity as usize),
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
    } else {
        let input: &[RawScroll] = if count == 0 {
            &[]
        } else {
            // SAFETY: checked shape; the caller guarantees initialized, unmutated input.
            unsafe { slice::from_raw_parts(scrolls, count) }
        };
        if let Some(index) = input
            .iter()
            .position(|scroll| !(scroll.x.is_finite() && scroll.y.is_finite()))
        {
            report.error_input = index as u32;
            MALFORMED_INPUT
        } else if (state_capacity as usize) < count {
            report.count = scroll_count;
            BUFFER_TOO_SMALL
        } else if handle.document.reserve_scrolls(count).is_err() {
            ALLOCATION_FAILED
        } else {
            for (index, scroll) in input.iter().enumerate() {
                let node = NodeId::from_parts(
                    scroll.node.document,
                    scroll.node.slot,
                    scroll.node.generation,
                );
                // Finite, and room reserved: it cannot fail.
                let state = handle
                    .document
                    .set_scroll(node, scroll.x, scroll.y)
                    .ok()
                    .flatten();
                // SAFETY: index < count <= capacity; checked disjoint writable range.
                unsafe { states.add(index).write(raw_scroll(node, state)) };
            }
            report.count = scroll_count;
            OK
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(report) };
    status
}

/// Each node's scroll state (document ABI 18): where it is scrolled and how far it scrolls, all zero for an
/// identifier naming no live node.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_scroll_states(
    document: *mut UiDocumentHandle,
    nodes: *const RawNodeId,
    node_count: u32,
    states: *mut RawScroll,
    state_capacity: u32,
    out_result: *mut RawPointerResult,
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
                optional_range(states.cast_const(), state_capacity as usize),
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
    } else if (state_capacity as usize) < count {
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
            let state = handle.document.scroll(node);
            // SAFETY: index < count <= capacity; checked disjoint writable range.
            unsafe { states.add(index).write(raw_scroll(node, state)) };
        }
        report.count = node_count;
        OK
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(report) };
    status
}

/// Shape-check the document, result and the optional buffers, require them disjoint, and borrow
/// the document.
///
/// # Safety
/// The caller's contract for the exported function: when the checks pass, `document` is a live,
/// exclusively owned document.
pub(super) unsafe fn checked_call<'a>(
    document: *mut UiDocumentHandle,
    out_result: *mut RawPointerResult,
    buffers: &[Option<Option<std::ops::Range<usize>>>],
) -> Result<&'a mut DocumentState, u32> {
    let (Some(document_range), Some(result_range)) =
        (checked_range(document, 1), checked_range(out_result, 1))
    else {
        return Err(INVALID_ARGUMENT);
    };
    if overlaps(&document_range, &result_range) {
        return Err(INVALID_ARGUMENT);
    }
    let mut ranges = [None, None, None, None, None];
    ranges[0] = Some(document_range);
    ranges[1] = Some(result_range);
    for (index, buffer) in buffers.iter().enumerate() {
        let Some(range) = buffer else {
            return Err(INVALID_ARGUMENT);
        };
        ranges[2 + index] = range.clone();
    }
    if !disjoint(&ranges) {
        return Err(INVALID_ARGUMENT);
    }
    // SAFETY: shape-checked and disjoint from all caller buffers; the caller guarantees the rest.
    match unsafe { enter(document) } {
        Some(state) => Ok(state),
        None => {
            let refused = RawPointerResult {
                error_input: NO_OPERATION,
                ..RawPointerResult::default()
            };
            // SAFETY: shape-checked writable slot, disjoint from every other range.
            unsafe { out_result.write(refused) };
            Err(REENTRANT_CALL)
        }
    }
}

struct Output {
    events: *mut RawPointerEvent,
    event_capacity: usize,
    paths: *mut RawNodeId,
    path_capacity: usize,
}

fn dispatch(
    handle: &mut DocumentState,
    input: &[RawPointerInput],
    output: Output,
    report: &mut RawPointerResult,
) -> u32 {
    handle.pointer_inputs.clear();
    if handle.pointer_inputs.try_reserve(input.len()).is_err() {
        return ALLOCATION_FAILED;
    }
    for (index, raw) in input.iter().enumerate() {
        let Some(decoded) = decode_input(raw) else {
            report.error_input = index as u32;
            return MALFORMED_INPUT;
        };
        handle.pointer_inputs.push(decoded);
    }
    let document = &mut handle.document;
    let staged = match document.stage_pointer(&handle.pointer_inputs) {
        Ok(staged) => staged,
        Err(failure) => {
            if let Some(index) = failure.input {
                report.error_input = index as u32;
            }
            return match failure.error {
                PointerError::InvalidCount => INVALID_COUNT,
                PointerError::MalformedInput => MALFORMED_INPUT,
                PointerError::PointerLimit => POINTER_LIMIT,
                PointerError::PointerSequence => POINTER_SEQUENCE,
                PointerError::AllocationFailed => ALLOCATION_FAILED,
            };
        }
    };
    // Bounded: each input yields at most four full chains plus two events, each path a chain.
    let path_count = document.last_pointer_paths().len();
    report.count = staged as u32;
    report.path_count = path_count as u32;
    if staged > output.event_capacity || path_count > output.path_capacity {
        document.discard_pointer();
        return BUFFER_TOO_SMALL;
    }
    document.commit_pointer();
    for (index, event) in document.last_pointer_events().iter().enumerate() {
        // SAFETY: index < staged <= capacity; checked disjoint writable range.
        unsafe { output.events.add(index).write(raw_event(event)) };
    }
    for (index, &node) in document.last_pointer_paths().iter().enumerate() {
        // SAFETY: index < path_count <= capacity; checked disjoint writable range.
        unsafe { output.paths.add(index).write(raw_id(Some(node))) };
    }
    OK
}

/// The interaction state of each node: `LF_UI_STATE_*` bits, zero for an identifier that names no
/// live node of this document.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_node_states(
    document: *mut UiDocumentHandle,
    nodes: *const RawNodeId,
    node_count: u32,
    states: *mut u32,
    state_capacity: u32,
    out_result: *mut RawPointerResult,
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
                optional_range(states.cast_const(), state_capacity as usize),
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
    } else if (state_capacity as usize) < count {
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
            let state = handle.document.interaction_state(node);
            let flag = |set: bool, bit: u32| if set { bit } else { 0 };
            let bits = flag(state.hovered, STATE_HOVERED)
                | flag(state.pressed, STATE_PRESSED)
                | flag(state.focused, STATE_FOCUSED)
                | flag(state.focus_visible, STATE_FOCUS_VISIBLE)
                | flag(state.focus_within, STATE_FOCUS_WITHIN);
            // SAFETY: index < count <= capacity; checked disjoint writable range.
            unsafe { states.add(index).write(bits) };
        }
        report.count = node_count;
        OK
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(report) };
    status
}

/// Strict decoding: unknown kinds, a nonzero reserved field, a button on a move or leave, and
/// coordinates on a leave are malformed. Coordinate finiteness and button range are checked by
/// the core, which reports the same status.
fn decode_input(raw: &RawPointerInput) -> Option<PointerInput> {
    let action = match raw.kind {
        POINTER_MOVE => PointerAction::Move,
        POINTER_DOWN => PointerAction::Down,
        POINTER_UP => PointerAction::Up,
        POINTER_LEAVE => PointerAction::Leave,
        _ => return None,
    };
    if raw.reserved != 0
        || (action == PointerAction::Leave && (raw.x.to_bits() != 0 || raw.y.to_bits() != 0))
    {
        return None;
    }
    Some(PointerInput {
        action,
        pointer: raw.pointer,
        button: raw.button,
        x: raw.x,
        y: raw.y,
    })
}

fn raw_event(event: &PointerEvent) -> RawPointerEvent {
    RawPointerEvent {
        kind: match event.kind {
            PointerEventKind::Enter => EVENT_ENTER,
            PointerEventKind::Leave => EVENT_LEAVE,
            PointerEventKind::Down => EVENT_DOWN,
            PointerEventKind::Up => EVENT_UP,
            PointerEventKind::Move => EVENT_MOVE,
            PointerEventKind::Press => EVENT_PRESS,
            PointerEventKind::Release => EVENT_RELEASE,
            PointerEventKind::Click => EVENT_CLICK,
            PointerEventKind::FocusOut => EVENT_FOCUS_OUT,
            PointerEventKind::FocusIn => EVENT_FOCUS_IN,
        },
        pointer: event.pointer,
        button: event.button,
        input: event.input,
        target: raw_id(Some(event.target)),
        x: event.x,
        y: event.y,
        local_x: event.local_x,
        local_y: event.local_y,
        flags: if event.target_removed {
            EVENT_TARGET_REMOVED
        } else {
            0
        },
        buttons: event.buttons,
        path_start: event.path_start,
        path_length: event.path_length,
    }
}

#[cfg(test)]
mod tests;
