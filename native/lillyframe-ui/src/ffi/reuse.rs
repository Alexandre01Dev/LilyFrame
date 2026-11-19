use std::mem::forget;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use super::{BUFFER_TOO_SMALL, INVALID_ARGUMENT, OK, PANIC, checked_range, overlaps};
use crate::layout::Workspace;
use crate::{LayoutError, MAX_NODES, UiNode, UiRect};

/// Opaque caller-owned context. C callers must serialize all use and destruction.
#[repr(C)]
pub struct UiContext {
    workspace: Workspace,
}

/// # Safety
/// `out_context` must be a live writable pointer slot, aligned and in one allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_context_create(
    reserve: u32,
    out_context: *mut *mut UiContext,
) -> u32 {
    if checked_range(out_context, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    if reserve as usize > MAX_NODES {
        return LayoutError::InvalidCount as u32;
    }
    let result = catch_unwind(|| {
        let mut workspace = Workspace::default();
        workspace.reserve(reserve as usize)?;
        Ok::<_, LayoutError>(Box::into_raw(Box::new(UiContext { workspace })))
    });
    match result {
        Ok(Ok(context)) => {
            // SAFETY: caller provides a live writable pointer slot.
            unsafe { out_context.write(context) };
            OK
        }
        Ok(Err(error)) => error as u32,
        Err(payload) => {
            forget(payload);
            PANIC
        }
    }
}

/// # Safety
/// The context must come from create and remain exclusively owned for the call. Buffers must
/// satisfy the stateless batch contract and be disjoint from all context-owned storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_context_layout_batch(
    context: *mut UiContext,
    nodes: *const UiNode,
    node_count: u32,
    rects: *mut UiRect,
    rect_capacity: u32,
    out_count: *mut u32,
) -> u32 {
    let Some(ctx_range) = checked_range(context, 1) else {
        return INVALID_ARGUMENT;
    };
    let Some(count_range) = checked_range(out_count, 1) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&ctx_range, &count_range) {
        return INVALID_ARGUMENT;
    }
    let count = node_count as usize;
    let capacity = rect_capacity as usize;
    if !(1..=MAX_NODES).contains(&count) {
        return LayoutError::InvalidCount as u32;
    }
    let Some(input) = checked_range(nodes, count) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&input, &count_range) || overlaps(&input, &ctx_range) {
        return INVALID_ARGUMENT;
    }
    if capacity != 0 {
        let Some(output) = checked_range(rects, capacity) else {
            return INVALID_ARGUMENT;
        };
        if overlaps(&input, &output)
            || overlaps(&count_range, &output)
            || overlaps(&ctx_range, &output)
        {
            return INVALID_ARGUMENT;
        }
    }
    // SAFETY: all numeric ranges are disjoint; caller guarantees valid extents and exclusive access.
    unsafe { out_count.write(0) };
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: caller guarantees context lifetime/exclusivity and initialized readable nodes.
        let workspace = unsafe { &mut (*context).workspace };
        let nodes = unsafe { slice::from_raw_parts(nodes, count) };
        workspace.layout(nodes)
    }));
    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => return error as u32,
        Err(payload) => {
            forget(payload);
            return PANIC;
        }
    }
    if capacity < count {
        // SAFETY: writable count slot, disjoint from all other used ranges.
        unsafe { out_count.write(node_count) };
        return BUFFER_TOO_SMALL;
    }
    // The complete computation and capacity check succeeded. Copying verified rects is infallible.
    // SAFETY: caller guarantees the context remains exclusively owned, and output is disjoint.
    let workspace = unsafe { &(*context).workspace };
    for (index, rect) in workspace.rects().enumerate() {
        // SAFETY: caller guarantees writable, disjoint extent; index < count <= capacity.
        unsafe { rects.add(index).write(*rect) };
    }
    // SAFETY: writable count slot, disjoint from all other used ranges.
    unsafe { out_count.write(node_count) };
    OK
}

/// # Safety
/// Null is permitted. Otherwise pass exactly once the live pointer returned by create, with no
/// concurrent or future use. Must complete before unloading the module.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_context_destroy(context: *mut UiContext) {
    if !context.is_null() {
        // SAFETY: caller guarantees unique ownership and no racing use.
        drop(unsafe { Box::from_raw(context) });
    }
}

#[cfg(test)]
mod tests;
