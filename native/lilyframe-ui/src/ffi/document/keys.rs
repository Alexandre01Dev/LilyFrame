//! C ABI for focus and batched key inputs on a retained document.

use std::mem::{forget, size_of};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use super::pointer::{RawPointerResult, checked_call};
use super::{
    BUFFER_TOO_SMALL, DOCUMENT_POISONED, DocumentState, INVALID_ARGUMENT, INVALID_COUNT,
    NO_OPERATION, OK, PANIC, REENTRANT_CALL, RawNodeId, UiDocumentHandle, checked_range, enter,
    optional_range, overlaps, raw_id,
};
use crate::retained::{
    KeyAction, KeyError, KeyEvent, KeyEventKind, KeyInput, MAX_KEY_INPUTS, NodeId,
};

const ALLOCATION_FAILED: u32 = 9;
const MALFORMED_INPUT: u32 = 26;
/// `LF_UI_NOT_FOCUSABLE`: a FOCUS_NODE input naming a node that does not take focus.
const NOT_FOCUSABLE: u32 = 36;

const KEY_DOWN: u32 = 1;
const KEY_UP: u32 = 2;
const KEY_TEXT: u32 = 3;
const KEY_FOCUS_NEXT: u32 = 4;
const KEY_FOCUS_PREVIOUS: u32 = 5;
const KEY_FOCUS_NODE: u32 = 6;
const KEY_BLUR: u32 = 7;

/// `LF_UI_KEY_INPUT_*` flags.
const INPUT_REPEAT: u32 = 1;
const INPUT_FOCUS_VISIBLE: u32 = 2;

const EVENT_FOCUS_OUT: u32 = 1;
const EVENT_FOCUS_IN: u32 = 2;
const EVENT_KEY_DOWN: u32 = 3;
const EVENT_KEY_UP: u32 = 4;
const EVENT_TEXT: u32 = 5;

/// `LF_UI_KEY_EVENT_*` flags.
const EVENT_REPEAT: u32 = 1;
const EVENT_FOCUS_VISIBLE: u32 = 2;
const EVENT_TARGET_REMOVED: u32 = 4;

/// `lf_ui_key_input`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RawKeyInput {
    pub kind: u32,
    pub key: u32,
    pub modifiers: u32,
    pub flags: u32,
    pub codepoint: u32,
    pub reserved: u32,
    pub node: RawNodeId,
}

/// `lf_ui_key_event`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawKeyEvent {
    pub kind: u32,
    pub input: u32,
    pub key: u32,
    pub modifiers: u32,
    pub codepoint: u32,
    pub flags: u32,
    pub target: RawNodeId,
    pub path_start: u32,
    pub path_length: u32,
}

const _: () = {
    assert!(size_of::<RawKeyInput>() == 40);
    assert!(std::mem::offset_of!(RawKeyInput, node) == 24);
    assert!(size_of::<RawKeyEvent>() == 48);
    assert!(std::mem::offset_of!(RawKeyEvent, target) == 24);
};

/// Apply a batch of key and focus inputs and write the resulting events and key propagation paths.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document and live, disjoint ranges.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn lf_ui_document_key_events(
    document: *mut UiDocumentHandle,
    inputs: *const RawKeyInput,
    input_count: u32,
    events: *mut RawKeyEvent,
    event_capacity: u32,
    paths: *mut RawNodeId,
    path_capacity: u32,
    out_result: *mut RawPointerResult,
) -> u32 {
    let count = input_count as usize;
    let used_input = if count <= MAX_KEY_INPUTS { count } else { 0 };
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
    } else if count > MAX_KEY_INPUTS {
        INVALID_COUNT
    } else {
        let input: &[RawKeyInput] = if count == 0 {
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
        match catch_unwind(AssertUnwindSafe(|| {
            dispatch(handle, input, output, &mut report)
        })) {
            Ok(status) => status,
            Err(payload) => {
                forget(payload);
                handle.poisoned = true;
                handle.document.discard_keys();
                report = RawPointerResult {
                    error_input: NO_OPERATION,
                    ..RawPointerResult::default()
                };
                PANIC
            }
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(report) };
    status
}

/// Write the focused node (all zero when none) and whether its focus is visible (1) or not (0).
///
/// # Safety
/// An exclusively owned document; `out_node` and `out_visible` writable and disjoint.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_focused(
    document: *mut UiDocumentHandle,
    out_node: *mut RawNodeId,
    out_visible: *mut u32,
) -> u32 {
    let (Some(document_range), Some(node_range), Some(visible_range)) = (
        checked_range(document, 1),
        checked_range(out_node, 1),
        checked_range(out_visible, 1),
    ) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &node_range)
        || overlaps(&document_range, &visible_range)
        || overlaps(&node_range, &visible_range)
    {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked, exclusively owned for the call.
    let (node, visible, status) = match unsafe { enter(document) } {
        None => (RawNodeId::default(), 0, REENTRANT_CALL),
        Some(handle) if handle.poisoned => (RawNodeId::default(), 0, DOCUMENT_POISONED),
        Some(handle) => (
            raw_id(handle.document.focused()),
            u32::from(handle.document.focus_visible()),
            OK,
        ),
    };
    // SAFETY: shape-checked writable slots, disjoint from each other and from the document.
    unsafe {
        out_node.write(node);
        out_visible.write(visible);
    }
    status
}

struct Output {
    events: *mut RawKeyEvent,
    event_capacity: usize,
    paths: *mut RawNodeId,
    path_capacity: usize,
}

fn dispatch(
    handle: &mut DocumentState,
    input: &[RawKeyInput],
    output: Output,
    report: &mut RawPointerResult,
) -> u32 {
    handle.key_inputs.clear();
    if handle.key_inputs.try_reserve(input.len()).is_err() {
        return ALLOCATION_FAILED;
    }
    for (index, raw) in input.iter().enumerate() {
        let Some(decoded) = decode_input(raw) else {
            report.error_input = index as u32;
            return MALFORMED_INPUT;
        };
        handle.key_inputs.push(decoded);
    }
    let document = &mut handle.document;
    let staged = match document.stage_keys(&handle.key_inputs) {
        Ok(staged) => staged,
        Err(failure) => {
            if let Some(index) = failure.input {
                report.error_input = index as u32;
            }
            return match failure.error {
                KeyError::InvalidCount => INVALID_COUNT,
                KeyError::MalformedInput => MALFORMED_INPUT,
                KeyError::NotFocusable => NOT_FOCUSABLE,
                KeyError::AllocationFailed => ALLOCATION_FAILED,
            };
        }
    };
    let path_count = document.last_key_paths().len();
    // Bounded: at most three events per input, each path at most MAX_DEPTH long.
    report.count = staged as u32;
    report.path_count = path_count as u32;
    if staged > output.event_capacity || path_count > output.path_capacity {
        document.discard_keys();
        return BUFFER_TOO_SMALL;
    }
    document.commit_keys();
    for (index, event) in document.last_key_events().iter().enumerate() {
        // SAFETY: index < staged <= capacity; checked disjoint writable range.
        unsafe { output.events.add(index).write(raw_event(event)) };
    }
    for (index, &node) in document.last_key_paths().iter().enumerate() {
        // SAFETY: index < path_count <= capacity; checked disjoint writable range.
        unsafe { output.paths.add(index).write(raw_id(Some(node))) };
    }
    OK
}

/// Strict decoding: unknown kinds and flags, a nonzero reserved word, and fields an input does not use (a node
/// outside FOCUS_NODE, a codepoint outside TEXT, a key outside DOWN and UP) are malformed.
fn decode_input(raw: &RawKeyInput) -> Option<KeyInput> {
    if raw.reserved != 0 || raw.flags & !(INPUT_REPEAT | INPUT_FOCUS_VISIBLE) != 0 {
        return None;
    }
    let no_node = raw.node == RawNodeId::default();
    let keyed = matches!(raw.kind, KEY_DOWN | KEY_UP);
    if (!keyed && raw.key != 0)
        || (raw.kind != KEY_TEXT && raw.codepoint != 0)
        || (raw.kind != KEY_FOCUS_NODE && !no_node)
        || (raw.kind != KEY_DOWN && raw.flags & INPUT_REPEAT != 0)
        || (raw.kind != KEY_FOCUS_NODE && raw.flags & INPUT_FOCUS_VISIBLE != 0)
        || (!keyed && raw.kind != KEY_TEXT && raw.modifiers != 0)
    {
        return None;
    }
    let action = match raw.kind {
        KEY_DOWN => KeyAction::Down,
        KEY_UP => KeyAction::Up,
        KEY_TEXT => KeyAction::Text,
        KEY_FOCUS_NEXT => KeyAction::FocusNext,
        KEY_FOCUS_PREVIOUS => KeyAction::FocusPrevious,
        KEY_FOCUS_NODE => {
            let id = raw.node;
            if id.document == 0 || id.generation == 0 {
                return None;
            }
            KeyAction::Focus {
                node: NodeId::from_parts(id.document, id.slot, id.generation),
                visible: raw.flags & INPUT_FOCUS_VISIBLE != 0,
            }
        }
        KEY_BLUR => KeyAction::Blur,
        _ => return None,
    };
    Some(KeyInput {
        action,
        key: raw.key,
        modifiers: raw.modifiers,
        codepoint: raw.codepoint,
        repeat: raw.flags & INPUT_REPEAT != 0,
    })
}

fn raw_event(event: &KeyEvent) -> RawKeyEvent {
    let flag = |set: bool, bit: u32| if set { bit } else { 0 };
    RawKeyEvent {
        kind: match event.kind {
            KeyEventKind::FocusOut => EVENT_FOCUS_OUT,
            KeyEventKind::FocusIn => EVENT_FOCUS_IN,
            KeyEventKind::KeyDown => EVENT_KEY_DOWN,
            KeyEventKind::KeyUp => EVENT_KEY_UP,
            KeyEventKind::Text => EVENT_TEXT,
        },
        input: event.input,
        key: event.key,
        modifiers: event.modifiers,
        codepoint: event.codepoint,
        flags: flag(event.repeat, EVENT_REPEAT)
            | flag(event.focus_visible, EVENT_FOCUS_VISIBLE)
            | flag(event.target_removed, EVENT_TARGET_REMOVED),
        target: raw_id(Some(event.target)),
        path_start: event.path_start,
        path_length: event.path_length,
    }
}

#[cfg(test)]
mod tests;
