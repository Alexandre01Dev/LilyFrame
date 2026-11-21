use std::mem::{align_of, offset_of, size_of};
use std::ptr::{null, null_mut};

use super::*;
use crate::{ROOT, ROW};

const ROOT_NODE: UiNode = UiNode {
    parent_index: ROOT,
    direction: ROW,
    width: 10.0,
    height: 12.0,
    padding: 1.0,
    gap: 2.0,
    rgba: 0x1122_3344,
    reserved: 0,
};
const CHILD: UiNode = UiNode {
    parent_index: 0,
    width: 3.0,
    height: 4.0,
    padding: 0.0,
    rgba: 0x5566_7788,
    ..ROOT_NODE
};
const SENTINEL: UiRect = UiRect {
    x: -1.0,
    y: -2.0,
    width: -3.0,
    height: -4.0,
    rgba: 0xaa00_bbff,
    node_index: u32::MAX,
};

fn batch(nodes: &[UiNode], rects: &mut [UiRect], count: &mut u32) -> u32 {
    // SAFETY: disjoint, live Rust borrows cover all advertised elements; no concurrent access.
    unsafe {
        lf_ui_layout_batch(
            nodes.as_ptr(),
            nodes.len() as u32,
            rects.as_mut_ptr(),
            rects.len() as u32,
            count,
        )
    }
}

#[test]
fn abi_sizes_alignments_offsets_and_codes() {
    assert_eq!((size_of::<UiNode>(), align_of::<UiNode>()), (48, 8));
    assert_eq!(
        [
            offset_of!(UiNode, parent_index),
            offset_of!(UiNode, direction),
            offset_of!(UiNode, width),
            offset_of!(UiNode, height),
            offset_of!(UiNode, padding),
            offset_of!(UiNode, gap),
            offset_of!(UiNode, rgba),
            offset_of!(UiNode, reserved)
        ],
        [0, 4, 8, 16, 24, 32, 40, 44]
    );
    assert_eq!((size_of::<UiRect>(), align_of::<UiRect>()), (40, 8));
    assert_eq!(
        [
            offset_of!(UiRect, x),
            offset_of!(UiRect, y),
            offset_of!(UiRect, width),
            offset_of!(UiRect, height),
            offset_of!(UiRect, rgba),
            offset_of!(UiRect, node_index)
        ],
        [0, 8, 16, 24, 32, 36]
    );
    assert_eq!(lf_ui_abi_version(), 1);
    assert_eq!(
        [
            OK,
            INVALID_ARGUMENT,
            LayoutError::InvalidCount as u32,
            LayoutError::InvalidTree as u32,
            LayoutError::InvalidNode as u32,
            LayoutError::DepthLimit as u32,
            LayoutError::GeometryLimit as u32,
            BUFFER_TOO_SMALL,
            PANIC
        ],
        [0, 1, 2, 3, 4, 5, 6, 7, 8]
    );
}

#[test]
fn writes_only_the_required_elements_on_success() {
    let mut rects = [SENTINEL; 3];
    let mut count = 50;
    assert_eq!(batch(&[ROOT_NODE, CHILD], &mut rects, &mut count), OK);
    assert_eq!(count, 2);
    assert_eq!(
        rects[1],
        UiRect {
            x: 1.0,
            y: 1.0,
            width: 3.0,
            height: 4.0,
            rgba: CHILD.rgba,
            node_index: 1
        }
    );
    assert_eq!(rects[2], SENTINEL);
}

#[test]
fn no_partial_rect_writes_on_insufficient_capacity_or_late_error() {
    let mut rects = [SENTINEL; 3];
    let mut count = 50;
    assert_eq!(
        batch(&[ROOT_NODE, CHILD], &mut rects[..1], &mut count),
        BUFFER_TOO_SMALL
    );
    assert_eq!(count, 2);
    assert_eq!(rects, [SENTINEL; 3]);
    let invalid = UiNode {
        width: f64::NAN,
        ..CHILD
    };
    for cap in [1, 3] {
        assert_eq!(
            batch(&[ROOT_NODE, CHILD, invalid], &mut rects[..cap], &mut count),
            LayoutError::InvalidNode as u32
        );
        assert_eq!(count, 0);
        assert_eq!(rects, [SENTINEL; 3]);
    }
}

#[test]
fn checks_nulls_zero_capacity_and_invalid_counts_without_accessing_absent_buffers() {
    let mut count = 50;
    // SAFETY: only the count slot and ROOT_NODE are dereferenced; all other pointers are null.
    unsafe {
        assert_eq!(
            lf_ui_layout_batch(null(), 0, null_mut(), 0, &mut count),
            LayoutError::InvalidCount as u32
        );
        assert_eq!(
            lf_ui_layout_batch(null(), u32::MAX, null_mut(), 0, &mut count),
            LayoutError::InvalidCount as u32
        );
        assert_eq!(
            lf_ui_layout_batch(null(), 1, null_mut(), 0, &mut count),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_layout_batch(&ROOT_NODE, 1, null_mut(), 1, &mut count),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_layout_batch(&ROOT_NODE, 1, null_mut(), 0, null_mut()),
            INVALID_ARGUMENT
        );
        assert_eq!(count, 50);
        assert_eq!(
            lf_ui_layout_batch(&ROOT_NODE, 1, null_mut(), 0, &mut count),
            BUFFER_TOO_SMALL
        );
        assert_eq!(count, 1);
    }
}

#[test]
fn checked_extent_rejects_multiplication_slice_size_and_address_overflow() {
    let max = usize::MAX;
    // Integer-only tests: no pointer is constructed or passed to the FFI.
    assert_eq!(checked_extent(max - 64, 8, 8), Some((max - 64)..max));
    assert_eq!(checked_extent(max - 63, 8, 8), None);
    assert_eq!(checked_extent(8, max, 8), None);
    assert_eq!(checked_extent(8, isize::MAX as usize + 1, 1), None);
}

#[test]
fn integer_ranges_at_address_limit_distinguish_adjacency_from_overlap() {
    let max = usize::MAX;
    let tail = checked_extent(max - 8, 8, 1).unwrap();
    let adjacent = checked_extent(max - 16, 8, 1).unwrap();
    let intersecting = checked_extent(max - 16, 9, 1).unwrap();
    assert!(!overlaps(&adjacent, &tail));
    assert!(overlaps(&intersecting, &tail));
    assert!(overlaps(&tail, &intersecting));
}

#[test]
fn rejects_misaligned_range_before_forming_a_slice() {
    let bytes = [0u64; 8];
    let misaligned = bytes.as_ptr().cast::<u8>().wrapping_add(1).cast::<UiNode>();
    let mut count = 50;
    // SAFETY: this live buffer fails alignment in the guard, which does not access any memory.
    assert_eq!(
        unsafe { lf_ui_layout_batch(misaligned, 1, null_mut(), 0, &mut count) },
        INVALID_ARGUMENT
    );
    assert_eq!(count, 50);
}

#[test]
fn rejects_overlapping_live_ranges_including_the_count_slot_without_writes() {
    let mut buffer = [0x1122_3344_5566_7788u64; 16];
    let mut count = 50;
    let base = buffer.as_mut_ptr().cast::<u8>();
    // SAFETY: every address is from the live aligned buffer and every advertised extent fits it.
    // Each call is rejected by an overlap guard before any pointer is dereferenced.
    unsafe {
        let input = base.cast::<UiNode>();
        let partial = base.add(40).cast::<UiRect>(); // input ends at byte 48
        let adjacent = base.add(48).cast::<UiRect>();
        assert_eq!(
            lf_ui_layout_batch(input, 1, partial, 1, &mut count),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_layout_batch(input, 1, adjacent, 1, base.add(44).cast()),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_layout_batch(input, 1, adjacent, 1, base.add(84).cast()),
            INVALID_ARGUMENT
        );
    }
    assert_eq!(count, 50);
    assert_eq!(buffer, [0x1122_3344_5566_7788u64; 16]);
}
