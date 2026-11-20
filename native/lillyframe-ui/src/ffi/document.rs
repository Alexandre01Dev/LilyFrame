//! Experimental C ABI for the retained document: one call per batch into caller-owned buffers.
//!
//! The library never retains a caller pointer. Every used range is checked for null, alignment,
//! size overflow and numeric overlap before it is touched; those checks cannot prove that memory is
//! live or accessible, which remains the caller's contract (see `include/lillyframe_ui.h`).

use std::mem::{forget, size_of};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use super::{BUFFER_TOO_SMALL, INVALID_ARGUMENT, OK, PANIC, checked_range, overlaps};
use crate::layout::{COLUMN, MAX_NODES, ROW};
use crate::retained::{
    Direction, Failure, MAX_OPERATIONS, Mutation, NodeId, NodeRef, PointerInput, RetainedError,
    SceneCommand, Style, StylePatch, UiDocument,
};

mod pointer;
pub use pointer::{lf_ui_document_hit_test, lf_ui_document_pointer_events};

/// Version of the retained-document structures and exports, checked by `lf_ui_document_create`.
pub(crate) const DOCUMENT_ABI_VERSION: u32 = 1;

const INVALID_COUNT: u32 = 2;
const INVALID_TREE: u32 = 3;
const INVALID_STYLE: u32 = 4;
const DEPTH_LIMIT: u32 = 5;
const GEOMETRY_LIMIT: u32 = 6;
const ALLOCATION_FAILED: u32 = 9;
const ABI_MISMATCH: u32 = 10;
const MALFORMED_OPERATION: u32 = 11;
const STALE_REVISION: u32 = 12;
const REVISION_EXHAUSTED: u32 = 13;
const DOCUMENT_EPOCH_EXHAUSTED: u32 = 14;
const NODE_LIMIT: u32 = 15;
const WORK_LIMIT: u32 = 16;
const INVALID_REFERENCE: u32 = 17;
const WRONG_DOCUMENT: u32 = 18;
const STALE_ID: u32 = 19;
const INVALID_PARENT: u32 = 20;
const INVALID_ANCHOR: u32 = 21;
const ROOT_OPERATION: u32 = 22;
const CYCLE: u32 = 23;
const GENERATION_EXHAUSTED: u32 = 24;
const DOCUMENT_POISONED: u32 = 25;

const OP_INSERT: u32 = 1;
const OP_PATCH: u32 = 2;
const OP_MOVE: u32 = 3;
const OP_REMOVE_SUBTREE: u32 = 4;

const REF_NONE: u32 = 0;
const REF_EXISTING: u32 = 1;
const REF_INSERTED: u32 = 2;

const FIELD_WIDTH: u32 = 1;
const FIELD_HEIGHT: u32 = 2;
const FIELD_PADDING: u32 = 4;
const FIELD_GAP: u32 = 8;
const FIELD_DIRECTION: u32 = 16;
const FIELD_RGBA: u32 = 32;
const FIELD_ALL: u32 = 63;

const SCENE_INSERT: u32 = 1;
const SCENE_REMOVE: u32 = 2;
const SCENE_MOVE: u32 = 3;
const SCENE_UPDATE: u32 = 4;

const NO_OPERATION: u32 = u32::MAX;

/// `lf_ui_node_id`: all-zero means "no node".
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawNodeId {
    pub document: u64,
    pub slot: u32,
    pub generation: u32,
}

/// `lf_ui_node_ref`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RawNodeRef {
    pub kind: u32,
    pub operation: u32,
    pub id: RawNodeId,
}

/// `lf_ui_op`: one mutation; every field an operation does not use must be zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RawOperation {
    pub kind: u32,
    pub fields: u32,
    pub direction: u32,
    pub rgba: u32,
    pub target: RawNodeRef,
    pub parent: RawNodeRef,
    pub before: RawNodeRef,
    pub width: f64,
    pub height: f64,
    pub padding: f64,
    pub gap: f64,
}

/// `lf_ui_scene_command`: one display-list edit; unused fields are zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSceneCommand {
    pub kind: u32,
    pub rgba: u32,
    pub node: RawNodeId,
    pub last: RawNodeId,
    pub after: RawNodeId,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// `lf_ui_scene_item`: one committed box in painter order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSceneItem {
    pub id: RawNodeId,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rgba: u32,
    pub reserved: u32,
}

/// `lf_ui_batch_result`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawBatchResult {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub error_node: RawNodeId,
    pub inserted_count: u32,
    pub command_count: u32,
    pub error_operation: u32,
    pub placed_count: u32,
}

/// `lf_ui_scene_info`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawSceneInfo {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub item_count: u32,
    pub reserved: u32,
}

const _: () = {
    assert!(size_of::<RawNodeId>() == 16);
    assert!(size_of::<RawNodeRef>() == 24);
    assert!(size_of::<RawOperation>() == 120);
    assert!(size_of::<RawSceneCommand>() == 88);
    assert!(size_of::<RawSceneItem>() == 56);
    assert!(size_of::<RawBatchResult>() == 48);
    assert!(size_of::<RawSceneInfo>() == 24);
};

/// Opaque `lf_ui_document`. C callers must serialize all use and destruction of one document.
pub struct UiDocumentHandle {
    document: UiDocument,
    /// Decoded operations, reused across batches.
    operations: Vec<Mutation>,
    /// Decoded pointer inputs, reused across batches.
    pointer_inputs: Vec<PointerInput>,
    /// Set after an unexpected panic; the document then refuses every call but destroy.
    poisoned: bool,
    #[cfg(test)]
    pub(crate) panic_while_staging: bool,
}

/// Retained-document ABI version. This export cannot panic.
#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_document_abi_version() -> u32 {
    DOCUMENT_ABI_VERSION
}

/// # Safety
/// `out_document` must be a live writable pointer slot, aligned and in one allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_create(
    abi_version: u32,
    reserve: u32,
    out_document: *mut *mut UiDocumentHandle,
) -> u32 {
    if checked_range(out_document, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    if abi_version != DOCUMENT_ABI_VERSION {
        return ABI_MISMATCH;
    }
    if reserve as usize > MAX_NODES {
        return INVALID_COUNT;
    }
    let result = catch_unwind(|| {
        let mut document = UiDocument::new()?;
        document.reserve(reserve as usize)?;
        Ok::<_, RetainedError>(Box::into_raw(Box::new(UiDocumentHandle {
            document,
            operations: Vec::new(),
            pointer_inputs: Vec::new(),
            poisoned: false,
            #[cfg(test)]
            panic_while_staging: false,
        })))
    });
    match result {
        Ok(Ok(document)) => {
            // SAFETY: caller provides a live writable pointer slot.
            unsafe { out_document.write(document) };
            OK
        }
        Ok(Err(error)) => status_of(error),
        Err(payload) => {
            forget(payload);
            PANIC
        }
    }
}

/// # Safety
/// Null is permitted. Otherwise pass exactly once the live pointer returned by create, with no
/// concurrent or future use. Must complete before unloading the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_destroy(document: *mut UiDocumentHandle) {
    if !document.is_null() {
        // SAFETY: caller guarantees unique ownership and no racing use.
        drop(unsafe { Box::from_raw(document) });
    }
}

/// Apply one transaction and write its inserted identifiers and display-list edits.
///
/// # Safety
/// `document` must come from create and be exclusively owned for the call. Every non-empty range
/// must be live, initialized where read, writable where written, contained in one allocation,
/// disjoint from every other range and from document-owned storage, and not accessed concurrently.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_apply(
    document: *mut UiDocumentHandle,
    expected_revision: u64,
    operations: *const RawOperation,
    operation_count: u32,
    inserted: *mut RawNodeId,
    inserted_capacity: u32,
    commands: *mut RawSceneCommand,
    command_capacity: u32,
    out_result: *mut RawBatchResult,
) -> u32 {
    let Some(document_range) = checked_range(document, 1) else {
        return INVALID_ARGUMENT;
    };
    let Some(result_range) = checked_range(out_result, 1) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &result_range) {
        return INVALID_ARGUMENT;
    }
    let count = operation_count as usize;
    // An over-long batch is reported as INVALID_COUNT without inspecting its input pointer.
    let used_input = if count <= MAX_OPERATIONS { count } else { 0 };
    let (Some(input_range), Some(inserted_range), Some(command_range)) = (
        optional_range(operations, used_input),
        optional_range(inserted.cast_const(), inserted_capacity as usize),
        optional_range(commands.cast_const(), command_capacity as usize),
    ) else {
        return INVALID_ARGUMENT;
    };
    if !disjoint(&[
        Some(document_range),
        Some(result_range),
        input_range,
        inserted_range,
        command_range,
    ]) {
        return INVALID_ARGUMENT;
    }

    // SAFETY: shape-checked, disjoint from all caller buffers; the caller guarantees exclusive use.
    let handle = unsafe { &mut *document };
    let mut report = Report::default();
    let status = if handle.poisoned {
        DOCUMENT_POISONED
    } else if count > MAX_OPERATIONS {
        INVALID_COUNT
    } else {
        let input: &[RawOperation] = if count == 0 {
            &[]
        } else {
            // SAFETY: checked shape; caller guarantees initialized, unmutated input for the call.
            unsafe { slice::from_raw_parts(operations, count) }
        };
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            apply_checked(
                handle,
                expected_revision,
                input,
                Output {
                    inserted,
                    inserted_capacity: inserted_capacity as usize,
                    commands,
                    command_capacity: command_capacity as usize,
                },
                &mut report,
            )
        }));
        match outcome {
            Ok(status) => status,
            Err(payload) => {
                forget(payload);
                handle.poisoned = true;
                handle.document.discard_staged();
                report = Report::default();
                PANIC
            }
        }
    };
    let result = RawBatchResult {
        document_revision: handle.document.document_revision(),
        scene_revision: handle.document.scene_revision(),
        error_node: report.error_node,
        inserted_count: report.inserted,
        command_count: report.commands,
        error_operation: report.error_operation,
        placed_count: report.placed,
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(result) };
    status
}

/// Copy the committed painter-ordered scene into a caller buffer.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document, live disjoint writable ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_scene(
    document: *mut UiDocumentHandle,
    items: *mut RawSceneItem,
    item_capacity: u32,
    out_info: *mut RawSceneInfo,
) -> u32 {
    let Some(document_range) = checked_range(document, 1) else {
        return INVALID_ARGUMENT;
    };
    let Some(info_range) = checked_range(out_info, 1) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &info_range) {
        return INVALID_ARGUMENT;
    }
    let Some(items_range) = optional_range(items.cast_const(), item_capacity as usize) else {
        return INVALID_ARGUMENT;
    };
    if !disjoint(&[Some(document_range), Some(info_range), items_range]) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked, disjoint; the caller guarantees exclusive use for the call.
    let handle = unsafe { &*document };
    let mut info = RawSceneInfo {
        document_revision: handle.document.document_revision(),
        scene_revision: handle.document.scene_revision(),
        item_count: 0,
        reserved: 0,
    };
    let status = if handle.poisoned {
        DOCUMENT_POISONED
    } else {
        // Read the committed arena directly: no snapshot vector is built, nothing is allocated.
        let scene = handle.document.committed_scene();
        let count = scene.remaining();
        // Live count is bounded by MAX_NODES, which fits in u32.
        info.item_count = count as u32;
        if (item_capacity as usize) < count {
            BUFFER_TOO_SMALL
        } else {
            for (index, rect) in scene.enumerate().take(count) {
                let item = RawSceneItem {
                    id: raw_id(Some(rect.id)),
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                    rgba: rect.rgba,
                    reserved: 0,
                };
                // SAFETY: index < len <= capacity; checked disjoint writable range.
                unsafe { items.add(index).write(item) };
            }
            OK
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_info.write(info) };
    status
}

struct Output {
    inserted: *mut RawNodeId,
    inserted_capacity: usize,
    commands: *mut RawSceneCommand,
    command_capacity: usize,
}

struct Report {
    inserted: u32,
    commands: u32,
    error_operation: u32,
    error_node: RawNodeId,
    placed: u32,
}

impl Default for Report {
    fn default() -> Self {
        Self {
            inserted: 0,
            commands: 0,
            error_operation: NO_OPERATION,
            error_node: RawNodeId::default(),
            placed: 0,
        }
    }
}

fn apply_checked(
    handle: &mut UiDocumentHandle,
    expected_revision: u64,
    input: &[RawOperation],
    output: Output,
    report: &mut Report,
) -> u32 {
    handle.operations.clear();
    if handle.operations.try_reserve(input.len()).is_err() {
        return ALLOCATION_FAILED;
    }
    for (index, raw) in input.iter().enumerate() {
        let Some(operation) = decode_operation(raw) else {
            // Index fits: input.len() <= MAX_OPERATIONS.
            report.error_operation = index as u32;
            return MALFORMED_OPERATION;
        };
        handle.operations.push(operation);
    }

    let document = &mut handle.document;
    let staged = match document.stage_batch(expected_revision, &handle.operations) {
        Ok(staged) => staged,
        Err(failure) => {
            record_failure(report, failure);
            return status_of(failure.error);
        }
    };
    #[cfg(test)]
    if handle.panic_while_staging {
        handle.panic_while_staging = false;
        panic!("injected panic after staging");
    }
    if staged.inserted > output.inserted_capacity || staged.commands > output.command_capacity {
        // Both counts are bounded by MAX_OPERATIONS + MAX_NODES, which fits in u32.
        report.inserted = staged.inserted as u32;
        report.commands = staged.commands as u32;
        document.discard_staged();
        return BUFFER_TOO_SMALL;
    }
    let summary = document.commit_staged();
    for (index, id) in document.last_inserted().iter().enumerate() {
        // SAFETY: index < staged.inserted <= capacity; checked disjoint writable range.
        unsafe { output.inserted.add(index).write(raw_id(*id)) };
    }
    for (index, command) in document.last_scene_commands().iter().enumerate() {
        // SAFETY: index < staged.commands <= capacity; checked disjoint writable range.
        unsafe { output.commands.add(index).write(raw_command(*command)) };
    }
    report.inserted = staged.inserted as u32;
    report.commands = staged.commands as u32;
    report.placed = summary.placed as u32;
    OK
}

fn record_failure(report: &mut Report, failure: Failure) {
    if let Some(operation) = failure.operation {
        report.error_operation = operation as u32;
    }
    report.error_node = raw_id(failure.node);
}

/// Strict decoding: unknown tags, missing or extra references, and nonzero unused fields are
/// malformed. Numeric style validity is checked later, against the final staged tree.
fn decode_operation(raw: &RawOperation) -> Option<Mutation> {
    match raw.kind {
        OP_INSERT => {
            if raw.fields != FIELD_ALL || raw.target.kind != REF_NONE || !none_ref(&raw.target) {
                return None;
            }
            Some(Mutation::Insert {
                parent: optional_ref(&raw.parent)?,
                before: optional_ref(&raw.before)?,
                style: Style {
                    width: raw.width,
                    height: raw.height,
                    padding: raw.padding,
                    gap: raw.gap,
                    direction: direction(raw.direction)?,
                    rgba: raw.rgba,
                },
            })
        }
        OP_PATCH => {
            if raw.fields & !FIELD_ALL != 0 || !none_ref(&raw.parent) || !none_ref(&raw.before) {
                return None;
            }
            let has = |bit| raw.fields & bit != 0;
            let number = |bit, value: f64| {
                if has(bit) {
                    Some(Some(value))
                } else if value.to_bits() == 0 {
                    Some(None)
                } else {
                    None
                }
            };
            let fields = StylePatch {
                width: number(FIELD_WIDTH, raw.width)?,
                height: number(FIELD_HEIGHT, raw.height)?,
                padding: number(FIELD_PADDING, raw.padding)?,
                gap: number(FIELD_GAP, raw.gap)?,
                direction: if has(FIELD_DIRECTION) {
                    Some(direction(raw.direction)?)
                } else if raw.direction == 0 {
                    None
                } else {
                    return None;
                },
                rgba: if has(FIELD_RGBA) {
                    Some(raw.rgba)
                } else if raw.rgba == 0 {
                    None
                } else {
                    return None;
                },
            };
            Some(Mutation::Patch {
                target: required_ref(&raw.target)?,
                fields,
            })
        }
        OP_MOVE => {
            if !no_style(raw) {
                return None;
            }
            Some(Mutation::Move {
                target: required_ref(&raw.target)?,
                parent: required_ref(&raw.parent)?,
                before: optional_ref(&raw.before)?,
            })
        }
        OP_REMOVE_SUBTREE => {
            if !no_style(raw) || !none_ref(&raw.parent) || !none_ref(&raw.before) {
                return None;
            }
            Some(Mutation::RemoveSubtree {
                target: required_ref(&raw.target)?,
            })
        }
        _ => None,
    }
}

fn no_style(raw: &RawOperation) -> bool {
    raw.fields == 0
        && raw.direction == 0
        && raw.rgba == 0
        && raw.width.to_bits() == 0
        && raw.height.to_bits() == 0
        && raw.padding.to_bits() == 0
        && raw.gap.to_bits() == 0
}

fn direction(value: u32) -> Option<Direction> {
    match value {
        ROW => Some(Direction::Row),
        COLUMN => Some(Direction::Column),
        _ => None,
    }
}

fn none_ref(reference: &RawNodeRef) -> bool {
    reference.kind == REF_NONE && reference.operation == 0 && reference.id == RawNodeId::default()
}

/// `Some(None)` for an absent reference, `Some(Some(..))` for a present one, `None` if malformed.
fn optional_ref(reference: &RawNodeRef) -> Option<Option<NodeRef>> {
    if reference.kind == REF_NONE {
        return none_ref(reference).then_some(None);
    }
    required_ref(reference).map(Some)
}

fn required_ref(reference: &RawNodeRef) -> Option<NodeRef> {
    match reference.kind {
        REF_EXISTING => {
            let id = reference.id;
            // Epochs and generations start at one, so zero can never name a node.
            (reference.operation == 0 && id.document != 0 && id.generation != 0).then_some(
                NodeRef::Existing(NodeId::from_parts(id.document, id.slot, id.generation)),
            )
        }
        REF_INSERTED => (reference.id == RawNodeId::default())
            .then_some(NodeRef::Inserted(reference.operation as usize)),
        _ => None,
    }
}

fn raw_id(id: Option<NodeId>) -> RawNodeId {
    id.map_or(RawNodeId::default(), |id| RawNodeId {
        document: id.document(),
        slot: id.slot(),
        generation: id.generation(),
    })
}

fn raw_command(command: SceneCommand) -> RawSceneCommand {
    match command {
        SceneCommand::Insert { node, after } => RawSceneCommand {
            kind: SCENE_INSERT,
            node: raw_id(Some(node)),
            after: raw_id(after),
            ..RawSceneCommand::default()
        },
        SceneCommand::Remove { first, last } => RawSceneCommand {
            kind: SCENE_REMOVE,
            node: raw_id(Some(first)),
            last: raw_id(Some(last)),
            ..RawSceneCommand::default()
        },
        SceneCommand::Move { first, last, after } => RawSceneCommand {
            kind: SCENE_MOVE,
            node: raw_id(Some(first)),
            last: raw_id(Some(last)),
            after: raw_id(after),
            ..RawSceneCommand::default()
        },
        SceneCommand::Update {
            node,
            x,
            y,
            width,
            height,
            rgba,
        } => RawSceneCommand {
            kind: SCENE_UPDATE,
            rgba,
            node: raw_id(Some(node)),
            x,
            y,
            width,
            height,
            ..RawSceneCommand::default()
        },
    }
}

pub(crate) fn status_of(error: RetainedError) -> u32 {
    match error {
        RetainedError::AllocationFailed => ALLOCATION_FAILED,
        RetainedError::StaleRevision { .. } => STALE_REVISION,
        RetainedError::RevisionExhausted => REVISION_EXHAUSTED,
        RetainedError::DocumentEpochExhausted => DOCUMENT_EPOCH_EXHAUSTED,
        RetainedError::InvalidOperationCount => INVALID_COUNT,
        RetainedError::NodeLimit => NODE_LIMIT,
        RetainedError::DepthLimit => DEPTH_LIMIT,
        RetainedError::WorkLimit => WORK_LIMIT,
        RetainedError::InvalidReference => INVALID_REFERENCE,
        RetainedError::WrongDocument => WRONG_DOCUMENT,
        RetainedError::StaleId => STALE_ID,
        RetainedError::InvalidParent => INVALID_PARENT,
        RetainedError::InvalidAnchor => INVALID_ANCHOR,
        RetainedError::RootOperation => ROOT_OPERATION,
        RetainedError::Cycle => CYCLE,
        RetainedError::GenerationExhausted => GENERATION_EXHAUSTED,
        RetainedError::InvalidTree => INVALID_TREE,
        RetainedError::InvalidStyle => INVALID_STYLE,
        RetainedError::GeometryLimit => GEOMETRY_LIMIT,
    }
}

/// `Some(None)` for an unused (zero-length) buffer, which may be null; `None` if malformed.
pub(crate) fn optional_range<T>(pointer: *const T, count: usize) -> Option<Option<Range<usize>>> {
    if count == 0 {
        Some(None)
    } else {
        checked_range(pointer, count).map(Some)
    }
}

/// Every used range must be pairwise disjoint from every other.
pub(crate) fn disjoint(ranges: &[Option<Range<usize>>]) -> bool {
    for (index, first) in ranges.iter().enumerate() {
        for second in &ranges[index + 1..] {
            if let (Some(a), Some(b)) = (first, second)
                && overlaps(a, b)
            {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests;
