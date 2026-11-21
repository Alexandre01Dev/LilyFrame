//! Experimental C ABI for the retained document: one call per batch into caller-owned buffers.
//!
//! The library never retains a caller pointer. Every used range is checked for null, alignment,
//! size overflow and numeric overlap before it is touched; those checks cannot prove that memory is
//! live or accessible, which remains the caller's contract (see `include/lillyframe_ui.h`).

use std::cell::{Cell, UnsafeCell};
use std::ffi::c_void;
use std::mem::{forget, size_of};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use super::{BUFFER_TOO_SMALL, INVALID_ARGUMENT, OK, PANIC, checked_range, overlaps};
use crate::flex::{
    Align, AlignContent, BoxSizing, Display, EdgeLengths, Edges, FlexDirection, FlexWrap,
    JustifyContent, Length, MeasureAxis, MeasureMode, MeasureRequest, Overflow, Position, Size,
};
use crate::layout::MAX_NODES;
use crate::retained::{
    Failure, MAX_OPERATIONS, Measurer, Mutation, NodeId, NodeRef, PointerInput, RetainedError,
    SceneCommand, Style, StylePatch, UiDocument, fields,
};

mod pointer;
pub use pointer::{lf_ui_document_hit_test, lf_ui_document_pointer_events};

/// Version of the retained-document structures and exports, checked by `lf_ui_document_create`.
/// Version 2: nodes carry a flexbox style (`lf_ui_style`) and are laid out by the flex engine.
/// Version 3: a style can make its node a measured leaf, sized by the host's measure callback.
pub(crate) const DOCUMENT_ABI_VERSION: u32 = 3;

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
// 26..=28 are the pointer statuses (`pointer.rs`).
const MEASUREMENT_FAILED: u32 = 29;
const INVALID_MEASUREMENT: u32 = 30;
const REENTRANT_CALL: u32 = 31;

/// `LF_UI_CONTENT_*`: whether a node is laid out by its style or measured by the host.
const CONTENT_NONE: u32 = 0;
const CONTENT_MEASURED: u32 = 1;

/// `LF_UI_MEASURE_*`, in `LillyFrame.Layout`'s `MeasureMode` order.
const MEASURE_UNDEFINED: u32 = 0;
const MEASURE_EXACTLY: u32 = 1;
const MEASURE_AT_MOST: u32 = 2;
const MEASURE_MIN_CONTENT: u32 = 3;

const OP_INSERT: u32 = 1;
const OP_PATCH: u32 = 2;
const OP_MOVE: u32 = 3;
const OP_REMOVE_SUBTREE: u32 = 4;

const REF_NONE: u32 = 0;
const REF_EXISTING: u32 = 1;
const REF_INSERTED: u32 = 2;

/// `LF_UI_LENGTH_*`: the unit of an `lf_ui_length`.
const LENGTH_AUTO: u32 = 0;
const LENGTH_POINTS: u32 = 1;
const LENGTH_PERCENT: u32 = 2;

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

/// `lf_ui_length`: `LF_UI_LENGTH_AUTO` (value and reserved zero), `_POINTS` or `_PERCENT` (0–100).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawLength {
    pub unit: u32,
    pub reserved: u32,
    pub value: f64,
}

/// `lf_ui_edge_lengths`: padding, margin or inset.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawEdgeLengths {
    pub left: RawLength,
    pub top: RawLength,
    pub right: RawLength,
    pub bottom: RawLength,
}

/// `lf_ui_edges`: border widths in points.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawEdges {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// `lf_ui_style`: a node's flexbox style and color. Enumerations use the `LF_UI_*` tags of the
/// header, numbered as `LillyFrame.Layout` declares them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawStyle {
    pub display: u32,
    pub direction: u32,
    pub wrap: u32,
    pub justify_content: u32,
    pub align_items: u32,
    pub align_self: u32,
    pub align_content: u32,
    pub position: u32,
    pub overflow: u32,
    pub box_sizing: u32,
    pub order: i32,
    pub rgba: u32,
    pub grow: f64,
    pub shrink: f64,
    /// Width / height; the all-zero bit pattern means none.
    pub aspect_ratio: f64,
    pub basis: RawLength,
    pub width: RawLength,
    pub height: RawLength,
    pub min_width: RawLength,
    pub min_height: RawLength,
    pub max_width: RawLength,
    pub max_height: RawLength,
    pub row_gap: RawLength,
    pub column_gap: RawLength,
    pub padding: RawEdgeLengths,
    pub margin: RawEdgeLengths,
    pub inset: RawEdgeLengths,
    pub border: RawEdges,
    /// `LF_UI_CONTENT_*`: `NONE` (laid out by its style) or `MEASURED` (a leaf the host sizes).
    pub content_kind: u32,
    pub content_reserved: u32,
    /// For a measured leaf, the host's key for its content; zero otherwise.
    pub content: u64,
}

/// `lf_ui_measure_axis`: `LF_UI_MEASURE_*` and, for `EXACTLY` and `AT_MOST`, a size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawMeasureAxis {
    pub mode: u32,
    pub reserved: u32,
    pub size: f64,
}

/// `lf_ui_measure_request`: one measurement the document asks of its host.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawMeasureRequest {
    pub node: RawNodeId,
    pub content: u64,
    pub width: RawMeasureAxis,
    pub height: RawMeasureAxis,
}

/// `lf_ui_size`: the host's answer, the content box (no padding, border or margin).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSize {
    pub width: f64,
    pub height: f64,
}

/// `lf_ui_measure_fn`: answers `count` requests into `sizes` and returns how many it answered.
pub type MeasureFn = unsafe extern "C" fn(
    context: *mut c_void,
    requests: *const RawMeasureRequest,
    count: u32,
    sizes: *mut RawSize,
) -> u32;

/// The host's measure callback as the document's [`Measurer`]: one request per call (see the header).
struct HostMeasurer {
    measure: MeasureFn,
    context: *mut c_void,
}

impl Measurer for HostMeasurer {
    fn measure(&mut self, node: NodeId, content: u64, request: MeasureRequest) -> Option<Size> {
        let axis = |axis: MeasureAxis| RawMeasureAxis {
            mode: match axis.mode {
                MeasureMode::Undefined => MEASURE_UNDEFINED,
                MeasureMode::Exactly => MEASURE_EXACTLY,
                MeasureMode::AtMost => MEASURE_AT_MOST,
                MeasureMode::MinContent => MEASURE_MIN_CONTENT,
            },
            reserved: 0,
            size: if axis.size == 0.0 { 0.0 } else { axis.size },
        };
        let raw = RawMeasureRequest {
            node: raw_id(Some(node)),
            content,
            width: axis(request.width),
            height: axis(request.height),
        };
        let mut size = RawSize::default();
        // SAFETY: the caller of `lf_ui_document_apply` passed a callable function for the call; the
        // request and the answer are live locals, valid for this one synchronous call.
        let answered = unsafe { (self.measure)(self.context, &raw, 1, &mut size) };
        (answered == 1).then_some(Size {
            width: size.width,
            height: size.height,
        })
    }
}

/// `lf_ui_op`: one mutation; every field an operation does not use must be zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RawOperation {
    pub kind: u32,
    /// `LF_UI_FIELD_*`: the style fields an INSERT (all) or a PATCH (any subset) sets.
    pub fields: u32,
    pub target: RawNodeRef,
    pub parent: RawNodeRef,
    pub before: RawNodeRef,
    pub style: RawStyle,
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
    assert!(size_of::<RawLength>() == 16);
    assert!(size_of::<RawEdgeLengths>() == 64);
    assert!(size_of::<RawEdges>() == 32);
    assert!(size_of::<RawStyle>() == 456);
    assert!(std::mem::offset_of!(RawStyle, grow) == 48);
    assert!(std::mem::offset_of!(RawStyle, basis) == 72);
    assert!(std::mem::offset_of!(RawStyle, padding) == 216);
    assert!(std::mem::offset_of!(RawStyle, border) == 408);
    assert!(std::mem::offset_of!(RawStyle, content_kind) == 440);
    assert!(std::mem::offset_of!(RawStyle, content) == 448);
    assert!(size_of::<RawMeasureAxis>() == 16);
    assert!(size_of::<RawMeasureRequest>() == 56);
    assert!(std::mem::offset_of!(RawMeasureRequest, width) == 24);
    assert!(size_of::<RawSize>() == 16);
    assert!(size_of::<RawOperation>() == 536);
    assert!(std::mem::offset_of!(RawOperation, target) == 8);
    assert!(std::mem::offset_of!(RawOperation, style) == 80);
    assert!(size_of::<RawSceneCommand>() == 88);
    assert!(size_of::<RawSceneItem>() == 56);
    assert!(size_of::<RawBatchResult>() == 48);
    assert!(size_of::<RawSceneInfo>() == 24);
};

/// Opaque `lf_ui_document`. C callers must serialize all use and destruction of one document.
///
/// The state sits in an `UnsafeCell` beside a `busy` flag so that a call arriving while `apply`
/// runs the host's measure callback (on the same thread, through the same pointer) can read the
/// flag and be refused without ever forming a second reference to the state.
pub struct UiDocumentHandle {
    busy: Cell<bool>,
    state: UnsafeCell<DocumentState>,
}

pub(crate) struct DocumentState {
    pub(crate) document: UiDocument,
    /// Decoded operations, reused across batches.
    operations: Vec<Mutation>,
    /// Decoded pointer inputs, reused across batches.
    pointer_inputs: Vec<PointerInput>,
    /// Set after an unexpected panic; the document then refuses every call but destroy.
    poisoned: bool,
    #[cfg(test)]
    pub(crate) panic_while_staging: bool,
}

impl UiDocumentHandle {
    #[cfg(test)]
    pub(crate) fn state_mut(&mut self) -> &mut DocumentState {
        self.state.get_mut()
    }
}

/// The state of a document for one call, or `None` while `apply` is running its measure callback.
///
/// # Safety
/// `document` is a shape-checked pointer to a live handle, and the caller of the export
/// guarantees that no other thread uses it during the call.
unsafe fn enter<'a>(document: *mut UiDocumentHandle) -> Option<&'a mut DocumentState> {
    // SAFETY: a shared reference to the handle is sound even while `apply` holds the state:
    // the state is only ever reached through the `UnsafeCell`.
    let handle = unsafe { &*document };
    if handle.busy.get() {
        return None;
    }
    // SAFETY: not busy, so no other reference to the state exists (calls are serialized).
    Some(unsafe { &mut *handle.state.get() })
}

/// Marks a document busy for the duration of an `apply`, panics included.
struct Busy<'a>(&'a Cell<bool>);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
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
            busy: Cell::new(false),
            state: UnsafeCell::new(DocumentState {
                document,
                operations: Vec::new(),
                pointer_inputs: Vec::new(),
                poisoned: false,
                #[cfg(test)]
                panic_while_staging: false,
            }),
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
/// concurrent or future use. Must complete before unloading the module. A destroy from inside
/// the document's own measure callback is ignored: the document is still in use.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_destroy(document: *mut UiDocumentHandle) {
    if document.is_null() {
        return;
    }
    // SAFETY: a live handle (caller contract); a shared reference only reads the flag.
    if unsafe { &*document }.busy.get() {
        return;
    }
    // SAFETY: caller guarantees unique ownership and no racing use; not inside `apply`.
    drop(unsafe { Box::from_raw(document) });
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
    measure: Option<MeasureFn>,
    measure_context: *mut c_void,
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
    let Some(handle) = (unsafe { enter(document) }) else {
        // Called from this document's own measure callback: refused, and nothing else is read.
        let refused = RawBatchResult {
            error_operation: NO_OPERATION,
            ..RawBatchResult::default()
        };
        // SAFETY: shape-checked writable slot, disjoint from every other range.
        unsafe { out_result.write(refused) };
        return REENTRANT_CALL;
    };
    // SAFETY: as for `enter`; the flag is a `Cell` outside the state.
    let _busy = Busy(&unsafe { &*document }.busy);
    _busy.0.set(true);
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
        let mut host = measure.map(|measure| HostMeasurer {
            measure,
            context: measure_context,
        });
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
                host.as_mut().map(|host| host as &mut dyn Measurer),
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
    let Some(handle) = (unsafe { enter(document) }) else {
        // SAFETY: shape-checked writable slot, disjoint from every other range.
        unsafe { out_info.write(RawSceneInfo::default()) };
        return REENTRANT_CALL;
    };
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
    handle: &mut DocumentState,
    expected_revision: u64,
    input: &[RawOperation],
    output: Output,
    measurer: Option<&mut dyn Measurer>,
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
    let staged = match document.stage_batch(expected_revision, &handle.operations, measurer) {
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

/// Strict decoding: unknown tags, missing or extra references, nonzero reserved fields and nonzero
/// unused fields are malformed. Numeric style validity (signs, finiteness, `align-items: auto`) is
/// checked later, against the final staged tree, as `flex::compute_layout` checks it.
fn decode_operation(raw: &RawOperation) -> Option<Mutation> {
    match raw.kind {
        OP_INSERT => {
            if raw.fields != fields::ALL || raw.target.kind != REF_NONE || !none_ref(&raw.target) {
                return None;
            }
            Some(Mutation::Insert {
                parent: optional_ref(&raw.parent)?,
                before: optional_ref(&raw.before)?,
                style: decode_style(&raw.style, fields::ALL)?,
            })
        }
        OP_PATCH => {
            if raw.fields & !fields::ALL != 0 || !none_ref(&raw.parent) || !none_ref(&raw.before) {
                return None;
            }
            Some(Mutation::Patch {
                target: required_ref(&raw.target)?,
                fields: StylePatch {
                    fields: raw.fields,
                    style: decode_style(&raw.style, raw.fields)?,
                },
            })
        }
        OP_MOVE => {
            if raw.fields != 0 || decode_style(&raw.style, 0).is_none() {
                return None;
            }
            Some(Mutation::Move {
                target: required_ref(&raw.target)?,
                parent: required_ref(&raw.parent)?,
                before: optional_ref(&raw.before)?,
            })
        }
        OP_REMOVE_SUBTREE => {
            if raw.fields != 0
                || decode_style(&raw.style, 0).is_none()
                || !none_ref(&raw.parent)
                || !none_ref(&raw.before)
            {
                return None;
            }
            Some(Mutation::RemoveSubtree {
                target: required_ref(&raw.target)?,
            })
        }
        _ => None,
    }
}

/// Decode the style fields named by `mask`; every other field must be zero (doubles: the +0.0 bit
/// pattern). Fields outside the mask keep their initial values and are never read.
pub(crate) fn decode_style(raw: &RawStyle, mask: u32) -> Option<Style> {
    let has = |bit: u32| mask & bit != 0;
    let mut style = Style::default();
    let layout = &mut style.layout;
    // A field inside the mask decodes strictly; a field outside it must be zero.
    macro_rules! field {
        ($bit:expr, $decoded:expr, $zero:expr) => {
            if has($bit) {
                $decoded
            } else if !$zero {
                return None;
            }
        };
    }
    field!(
        fields::DISPLAY,
        layout.display = display(raw.display)?,
        raw.display == 0
    );
    field!(
        fields::DIRECTION,
        layout.direction = direction(raw.direction)?,
        raw.direction == 0
    );
    field!(fields::WRAP, layout.wrap = wrap(raw.wrap)?, raw.wrap == 0);
    field!(
        fields::JUSTIFY_CONTENT,
        layout.justify_content = justify(raw.justify_content)?,
        raw.justify_content == 0
    );
    field!(
        fields::ALIGN_ITEMS,
        layout.align_items = align(raw.align_items)?,
        raw.align_items == 0
    );
    field!(
        fields::ALIGN_SELF,
        layout.align_self = align(raw.align_self)?,
        raw.align_self == 0
    );
    field!(
        fields::ALIGN_CONTENT,
        layout.align_content = align_content(raw.align_content)?,
        raw.align_content == 0
    );
    field!(
        fields::POSITION,
        layout.position = position(raw.position)?,
        raw.position == 0
    );
    field!(
        fields::OVERFLOW,
        layout.overflow = overflow(raw.overflow)?,
        raw.overflow == 0
    );
    field!(
        fields::BOX_SIZING,
        layout.box_sizing = box_sizing(raw.box_sizing)?,
        raw.box_sizing == 0
    );
    field!(fields::ORDER, layout.order = raw.order, raw.order == 0);
    field!(fields::RGBA, style.rgba = raw.rgba, raw.rgba == 0);
    let layout = &mut style.layout;
    field!(
        fields::GROW,
        layout.grow = raw.grow,
        raw.grow.to_bits() == 0
    );
    field!(
        fields::SHRINK,
        layout.shrink = raw.shrink,
        raw.shrink.to_bits() == 0
    );
    field!(
        fields::ASPECT_RATIO,
        layout.aspect_ratio = (raw.aspect_ratio.to_bits() != 0).then_some(raw.aspect_ratio),
        raw.aspect_ratio.to_bits() == 0
    );
    field!(
        fields::BASIS,
        layout.basis = length(&raw.basis)?,
        zero_length(&raw.basis)
    );
    field!(
        fields::WIDTH,
        layout.width = length(&raw.width)?,
        zero_length(&raw.width)
    );
    field!(
        fields::HEIGHT,
        layout.height = length(&raw.height)?,
        zero_length(&raw.height)
    );
    field!(
        fields::MIN_WIDTH,
        layout.min_width = length(&raw.min_width)?,
        zero_length(&raw.min_width)
    );
    field!(
        fields::MIN_HEIGHT,
        layout.min_height = length(&raw.min_height)?,
        zero_length(&raw.min_height)
    );
    field!(
        fields::MAX_WIDTH,
        layout.max_width = length(&raw.max_width)?,
        zero_length(&raw.max_width)
    );
    field!(
        fields::MAX_HEIGHT,
        layout.max_height = length(&raw.max_height)?,
        zero_length(&raw.max_height)
    );
    field!(
        fields::ROW_GAP,
        layout.row_gap = length(&raw.row_gap)?,
        zero_length(&raw.row_gap)
    );
    field!(
        fields::COLUMN_GAP,
        layout.column_gap = length(&raw.column_gap)?,
        zero_length(&raw.column_gap)
    );
    field!(
        fields::PADDING,
        layout.padding = edge_lengths(&raw.padding)?,
        zero_edges(&raw.padding)
    );
    field!(
        fields::MARGIN,
        layout.margin = edge_lengths(&raw.margin)?,
        zero_edges(&raw.margin)
    );
    field!(
        fields::INSET,
        layout.inset = edge_lengths(&raw.inset)?,
        zero_edges(&raw.inset)
    );
    field!(
        fields::BORDER,
        layout.border = Edges {
            left: raw.border.left,
            top: raw.border.top,
            right: raw.border.right,
            bottom: raw.border.bottom,
        },
        [
            raw.border.left,
            raw.border.top,
            raw.border.right,
            raw.border.bottom
        ]
        .iter()
        .all(|value| value.to_bits() == 0)
    );
    // The reserved word is checked whatever the mask says, as in a length.
    if raw.content_reserved != 0 {
        return None;
    }
    field!(
        fields::CONTENT,
        style.content = match raw.content_kind {
            CONTENT_NONE if raw.content == 0 => None,
            CONTENT_MEASURED => Some(raw.content),
            _ => return None,
        },
        raw.content_kind == 0 && raw.content == 0
    );
    Some(style)
}

fn length(raw: &RawLength) -> Option<Length> {
    if raw.reserved != 0 {
        return None;
    }
    match raw.unit {
        LENGTH_AUTO => (raw.value.to_bits() == 0).then_some(Length::Auto),
        LENGTH_POINTS => Some(Length::Points(raw.value)),
        LENGTH_PERCENT => Some(Length::Percent(raw.value)),
        _ => None,
    }
}

fn zero_length(raw: &RawLength) -> bool {
    raw.unit == 0 && raw.reserved == 0 && raw.value.to_bits() == 0
}

fn edge_lengths(raw: &RawEdgeLengths) -> Option<EdgeLengths> {
    Some(EdgeLengths {
        left: length(&raw.left)?,
        top: length(&raw.top)?,
        right: length(&raw.right)?,
        bottom: length(&raw.bottom)?,
    })
}

fn zero_edges(raw: &RawEdgeLengths) -> bool {
    [&raw.left, &raw.top, &raw.right, &raw.bottom]
        .into_iter()
        .all(zero_length)
}

/// A tag from a table indexed by its value.
fn tag<T: Copy>(value: u32, table: &[T]) -> Option<T> {
    table.get(value as usize).copied()
}

fn display(value: u32) -> Option<Display> {
    tag(value, &[Display::Flex, Display::Block, Display::None])
}

fn direction(value: u32) -> Option<FlexDirection> {
    tag(
        value,
        &[
            FlexDirection::Row,
            FlexDirection::RowReverse,
            FlexDirection::Column,
            FlexDirection::ColumnReverse,
        ],
    )
}

fn wrap(value: u32) -> Option<FlexWrap> {
    tag(
        value,
        &[FlexWrap::NoWrap, FlexWrap::Wrap, FlexWrap::WrapReverse],
    )
}

fn justify(value: u32) -> Option<JustifyContent> {
    tag(
        value,
        &[
            JustifyContent::FlexStart,
            JustifyContent::FlexEnd,
            JustifyContent::Center,
            JustifyContent::SpaceBetween,
            JustifyContent::SpaceAround,
            JustifyContent::SpaceEvenly,
        ],
    )
}

fn align(value: u32) -> Option<Align> {
    tag(
        value,
        &[
            Align::Auto,
            Align::FlexStart,
            Align::FlexEnd,
            Align::Center,
            Align::Stretch,
            Align::Baseline,
        ],
    )
}

fn align_content(value: u32) -> Option<AlignContent> {
    tag(
        value,
        &[
            AlignContent::FlexStart,
            AlignContent::FlexEnd,
            AlignContent::Center,
            AlignContent::Stretch,
            AlignContent::SpaceBetween,
            AlignContent::SpaceAround,
            AlignContent::SpaceEvenly,
        ],
    )
}

fn position(value: u32) -> Option<Position> {
    tag(value, &[Position::Relative, Position::Absolute])
}

fn overflow(value: u32) -> Option<Overflow> {
    tag(
        value,
        &[
            Overflow::Visible,
            Overflow::Hidden,
            Overflow::Scroll,
            Overflow::Auto,
            Overflow::Clip,
        ],
    )
}

fn box_sizing(value: u32) -> Option<BoxSizing> {
    tag(value, &[BoxSizing::ContentBox, BoxSizing::BorderBox])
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
        RetainedError::MissingMeasurer | RetainedError::MeasurementFailed => MEASUREMENT_FAILED,
        RetainedError::InvalidMeasurement => INVALID_MEASUREMENT,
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

/// Test-only: a raw `lf_ui_style` for the fixed boxes of document ABI 1 (see
/// `retained::test_styles`): exactly `width` by `height` (border box, no shrink, no stretch),
/// children from the padding edge with `gap` between them, in a row or a column.
#[cfg(test)]
pub(crate) fn fixed_raw(
    width: f64,
    height: f64,
    padding: f64,
    gap: f64,
    column: bool,
    rgba: u32,
) -> RawStyle {
    let points = |value: f64| RawLength {
        unit: LENGTH_POINTS,
        reserved: 0,
        value,
    };
    RawStyle {
        direction: if column { 2 } else { 0 },
        align_items: 1, // flex-start
        box_sizing: 1,  // border-box
        rgba,
        shrink: 0.0,
        width: points(width),
        height: points(height),
        row_gap: points(gap),
        column_gap: points(gap),
        padding: RawEdgeLengths {
            left: points(padding),
            top: points(padding),
            right: points(padding),
            bottom: points(padding),
        },
        // A zeroed length is `auto`: margins must be set to 0 explicitly, insets stay auto.
        margin: RawEdgeLengths {
            left: points(0.0),
            top: points(0.0),
            right: points(0.0),
            bottom: points(0.0),
        },
        inset: RawEdgeLengths::default(),
        ..RawStyle::default()
    }
}

/// Test-only: the raw form of a decoded style, the inverse of `decode_style` for every field.
#[cfg(test)]
pub(crate) fn raw_style(style: &Style) -> RawStyle {
    fn length(value: Length) -> RawLength {
        match value {
            Length::Auto => RawLength::default(),
            Length::Points(value) => RawLength {
                unit: LENGTH_POINTS,
                reserved: 0,
                value,
            },
            Length::Percent(value) => RawLength {
                unit: LENGTH_PERCENT,
                reserved: 0,
                value,
            },
        }
    }
    fn edges(value: EdgeLengths) -> RawEdgeLengths {
        RawEdgeLengths {
            left: length(value.left),
            top: length(value.top),
            right: length(value.right),
            bottom: length(value.bottom),
        }
    }
    fn index<T: PartialEq>(value: T, table: &[T]) -> u32 {
        table.iter().position(|entry| *entry == value).unwrap() as u32
    }
    let layout = &style.layout;
    RawStyle {
        display: index(
            layout.display,
            &[Display::Flex, Display::Block, Display::None],
        ),
        direction: index(
            layout.direction,
            &[
                FlexDirection::Row,
                FlexDirection::RowReverse,
                FlexDirection::Column,
                FlexDirection::ColumnReverse,
            ],
        ),
        wrap: index(
            layout.wrap,
            &[FlexWrap::NoWrap, FlexWrap::Wrap, FlexWrap::WrapReverse],
        ),
        justify_content: index(
            layout.justify_content,
            &[
                JustifyContent::FlexStart,
                JustifyContent::FlexEnd,
                JustifyContent::Center,
                JustifyContent::SpaceBetween,
                JustifyContent::SpaceAround,
                JustifyContent::SpaceEvenly,
            ],
        ),
        align_items: index(
            layout.align_items,
            &[
                Align::Auto,
                Align::FlexStart,
                Align::FlexEnd,
                Align::Center,
                Align::Stretch,
                Align::Baseline,
            ],
        ),
        align_self: index(
            layout.align_self,
            &[
                Align::Auto,
                Align::FlexStart,
                Align::FlexEnd,
                Align::Center,
                Align::Stretch,
                Align::Baseline,
            ],
        ),
        align_content: index(
            layout.align_content,
            &[
                AlignContent::FlexStart,
                AlignContent::FlexEnd,
                AlignContent::Center,
                AlignContent::Stretch,
                AlignContent::SpaceBetween,
                AlignContent::SpaceAround,
                AlignContent::SpaceEvenly,
            ],
        ),
        position: index(layout.position, &[Position::Relative, Position::Absolute]),
        overflow: index(
            layout.overflow,
            &[
                Overflow::Visible,
                Overflow::Hidden,
                Overflow::Scroll,
                Overflow::Auto,
                Overflow::Clip,
            ],
        ),
        box_sizing: index(
            layout.box_sizing,
            &[BoxSizing::ContentBox, BoxSizing::BorderBox],
        ),
        order: layout.order,
        rgba: style.rgba,
        grow: layout.grow,
        shrink: layout.shrink,
        aspect_ratio: layout.aspect_ratio.unwrap_or(0.0),
        basis: length(layout.basis),
        width: length(layout.width),
        height: length(layout.height),
        min_width: length(layout.min_width),
        min_height: length(layout.min_height),
        max_width: length(layout.max_width),
        max_height: length(layout.max_height),
        row_gap: length(layout.row_gap),
        column_gap: length(layout.column_gap),
        padding: edges(layout.padding),
        margin: edges(layout.margin),
        inset: edges(layout.inset),
        border: RawEdges {
            left: layout.border.left,
            top: layout.border.top,
            right: layout.border.right,
            bottom: layout.border.bottom,
        },
        content_kind: if style.content.is_some() {
            CONTENT_MEASURED
        } else {
            CONTENT_NONE
        },
        content_reserved: 0,
        content: style.content.unwrap_or(0),
    }
}

#[cfg(test)]
mod measure_tests;
#[cfg(test)]
mod tests;
