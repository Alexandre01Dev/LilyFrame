use std::mem::{forget, size_of};
use std::ops::Range;
use std::panic::catch_unwind;
use std::slice;

use crate::{LayoutError, MAX_NODES, UiNode, UiRect, layout};

mod document;
mod reuse;
mod svg;
mod text;
pub use document::{
    UiDocumentHandle, lf_ui_document_abi_version, lf_ui_document_add_font, lf_ui_document_apply,
    lf_ui_document_create, lf_ui_document_cursor_at, lf_ui_document_destroy,
    lf_ui_document_focused, lf_ui_document_hit_test, lf_ui_document_key_events,
    lf_ui_document_inline_containing_block, lf_ui_document_sticky_room, lf_ui_hyphen, lf_ui_document_node_states, lf_ui_document_pointer_events,
    lf_ui_document_read_accessibility,
    lf_ui_document_is_at, lf_ui_document_read_client_rects, lf_ui_document_read_parts,
    lf_ui_document_read_boxes, lf_ui_document_read_paint, lf_ui_document_read_places, lf_ui_document_read_scene,
    lf_ui_document_read_styles, lf_ui_document_read_tree, lf_ui_document_remove_font, lf_ui_document_replace_font,
    lf_ui_document_scroll_states, lf_ui_document_set_anchors, lf_ui_document_set_paint_scale, lf_ui_document_set_paint_window,
    lf_ui_document_set_scroll,
};
pub use reuse::{
    UiContext, lf_ui_context_create, lf_ui_context_destroy, lf_ui_context_layout_batch,
};
pub use svg::{lf_svg_abi_version, lf_svg_natural_size, lf_svg_render};
pub use text::{
    UiTextFont, lf_ui_text_abi_version, lf_ui_text_font_create, lf_ui_text_font_destroy,
    lf_ui_text_measure,
};

const ABI_VERSION: u32 = 1;
const OK: u32 = 0;
const INVALID_ARGUMENT: u32 = 1;
const BUFFER_TOO_SMALL: u32 = 7;
const PANIC: u32 = 8;

/// Experimental version, not a long-term ABI guarantee. This export cannot panic.
#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_abi_version() -> u32 {
    ABI_VERSION
}

/// Validate a tree and produce one rect per node in a caller-owned buffer.
///
/// # Safety
/// If the count and numeric range checks pass, input must be initialized and readable; output and
/// count memory must be writable. Each used range must be in a single allocation and live throughout
/// the call. Input must not be mutated, and output/count must not be accessed concurrently.
/// See `include/lilyframe_ui.h` for how null, misaligned and overlapping addresses are rejected.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_layout_batch(
    nodes: *const UiNode,
    node_count: u32,
    rects: *mut UiRect,
    rect_capacity: u32,
    out_count: *mut u32,
) -> u32 {
    let Some(count_range) = checked_range(out_count, 1) else {
        return INVALID_ARGUMENT;
    };
    let count = node_count as usize;
    let capacity = rect_capacity as usize;
    if !(1..=MAX_NODES).contains(&count) {
        return LayoutError::InvalidCount as u32;
    }
    let Some(input) = checked_range(nodes, count) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&input, &count_range) {
        return INVALID_ARGUMENT;
    }
    if capacity != 0 {
        let Some(output) = checked_range(rects, capacity) else {
            return INVALID_ARGUMENT;
        };
        if overlaps(&input, &output) || overlaps(&count_range, &output) {
            return INVALID_ARGUMENT;
        }
    }
    // SAFETY: range shape/disjointness checked, live writable extent guaranteed by the caller.
    unsafe { out_count.write(0) };

    // Only the computation can panic. Never touch the rect buffer until it completes successfully.
    let scene = match catch_unwind(|| {
        // SAFETY: range shape checked above; the caller guarantees readable initialized input,
        // valid extent/provenance, no alias with writable ranges and no concurrent mutation.
        layout(unsafe { slice::from_raw_parts(nodes, count) })
    }) {
        Ok(Ok(scene)) => scene,
        Ok(Err(error)) => return error as u32,
        Err(payload) => {
            // A custom panic payload's destructor could itself panic. Do not run it across C.
            forget(payload);
            return PANIC;
        }
    };

    if capacity < count {
        // SAFETY: same exclusive slot as above. Nothing has written to the rect buffer.
        unsafe { out_count.write(node_count) };
        return BUFFER_TOO_SMALL;
    }
    // Iteration of an already validated scene is infallible. Use writes, not references into
    // caller output, which need not have been initialized. The scene always has exactly count rects.
    for (index, rect) in scene.rects().enumerate() {
        // SAFETY: 0 <= index < count <= capacity, and the caller guarantees disjoint writable extent.
        unsafe { rects.add(index).write(*rect) };
    }
    // SAFETY: same exclusive slot as above.
    unsafe { out_count.write(node_count) };
    OK
}

// Shape/address checks only; these cannot establish provenance, accessibility, extent or lifetime.
fn checked_range<T>(ptr: *const T, count: usize) -> Option<Range<usize>> {
    if ptr.is_null() || !ptr.is_aligned() {
        return None;
    }
    checked_extent(ptr.addr(), count, size_of::<T>())
}

fn checked_extent(start: usize, count: usize, element_size: usize) -> Option<Range<usize>> {
    let bytes = element_size.checked_mul(count)?;
    if bytes > isize::MAX as usize {
        return None;
    }
    let end = start.checked_add(bytes)?;
    Some(start..end)
}

fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

#[cfg(test)]
mod tests;
