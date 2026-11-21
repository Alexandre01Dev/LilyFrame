use std::ptr::null_mut;

use super::*;
use crate::{COLUMN, ROOT, ROW, lf_ui_layout_batch};

const SENTINEL: UiRect = UiRect {
    x: -1.0,
    y: -2.0,
    width: -3.0,
    height: -4.0,
    rgba: 7,
    node_index: 9,
};

fn row(size: usize) -> Vec<UiNode> {
    let mut nodes = vec![
        UiNode {
            parent_index: 0,
            direction: COLUMN,
            width: 1.0,
            height: 1.0,
            padding: 0.0,
            gap: 0.0,
            rgba: 0xabcd_1234,
            reserved: 0
        };
        size
    ];
    nodes[0] = UiNode {
        parent_index: ROOT,
        direction: ROW,
        width: size as f64,
        ..nodes[0]
    };
    nodes
}

fn create(reserve: u32) -> *mut UiContext {
    let mut context = null_mut();
    // SAFETY: pointer slot is live and writable.
    assert_eq!(unsafe { lf_ui_context_create(reserve, &mut context) }, OK);
    context
}

fn compare(context: *mut UiContext, nodes: &[UiNode], capacity: usize) {
    let mut a = vec![SENTINEL; capacity + 1];
    let mut b = a.clone();
    let (mut ca, mut cb) = (55, 55);
    // SAFETY: all buffers and count slots are live and disjoint, context is exclusively used.
    let (sa, sb) = unsafe {
        (
            lf_ui_layout_batch(
                nodes.as_ptr(),
                nodes.len() as u32,
                a.as_mut_ptr(),
                capacity as u32,
                &mut ca,
            ),
            lf_ui_context_layout_batch(
                context,
                nodes.as_ptr(),
                nodes.len() as u32,
                b.as_mut_ptr(),
                capacity as u32,
                &mut cb,
            ),
        )
    };
    assert_eq!((sa, ca), (sb, cb));
    assert_eq!(a, b);
    assert_eq!(b[capacity], SENTINEL);
}

#[test]
fn parity_growth_errors_and_reuse() {
    let context = create(1);
    for size in [1, 100, 1000, 1, 10000, 2] {
        let mut nodes = row(size);
        compare(context, &nodes, size);
        compare(context, &nodes, size - 1);
        nodes[size - 1].width = f64::NAN;
        compare(context, &nodes, size);
        nodes[size - 1].width = 1.0;
        compare(context, &nodes, size);
    }
    let mut nested = row(5);
    nested[0].width = 10.0;
    nested[0].height = 10.0;
    nested[1].width = 4.0;
    nested[1].height = 4.0;
    nested[2].parent_index = 1;
    nested[3].parent_index = 1;
    compare(context, &nested, 5);
    nested[4].parent_index = 4;
    compare(context, &nested, 5);
    nested[4].parent_index = 0;
    nested[4].width = 10.0;
    compare(context, &nested, 5);
    let mut deep = row(129);
    for (index, node) in deep.iter_mut().enumerate().skip(1) {
        node.parent_index = (index - 1) as u32;
        node.height = 1.0;
        node.width = 1.0;
    }
    compare(context, &deep, 129);
    let mut overflow = row(2);
    overflow[0].width = 1_000_000_000.0;
    overflow[1].width = 1_000_000_001.0;
    compare(context, &overflow, 2);
    // SAFETY: context is live, exclusively owned and destroyed once.
    unsafe { lf_ui_context_destroy(context) };
}

#[test]
fn rejects_aliases_and_invalid_create_without_writes() {
    let mut context = null_mut();
    // SAFETY: slot is live; zero/null tests do not dereference invalid pointers.
    unsafe {
        assert_eq!(
            lf_ui_context_create(10001, &mut context),
            LayoutError::InvalidCount as u32
        );
        assert!(context.is_null());
        assert_eq!(lf_ui_context_create(0, null_mut()), INVALID_ARGUMENT);
        context = create(0);
        let mut storage = [0u64; 16];
        let base = storage.as_mut_ptr().cast::<u8>();
        let mut count = 42;
        let misaligned = base.add(1).cast::<UiNode>();
        assert_eq!(
            lf_ui_context_layout_batch(context, misaligned, 1, null_mut(), 0, &mut count),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_context_layout_batch(null_mut(), base.cast(), 1, null_mut(), 0, &mut count),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_context_layout_batch(context, null_mut(), 0, null_mut(), 0, &mut count),
            LayoutError::InvalidCount as u32
        );
        assert_eq!(
            lf_ui_context_layout_batch(context, base.cast(), 1, base.add(40).cast(), 1, &mut count),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_context_layout_batch(
                context,
                base.cast(),
                1,
                base.add(48).cast(),
                1,
                base.add(44).cast()
            ),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_context_layout_batch(
                context,
                base.cast(),
                1,
                base.add(48).cast(),
                1,
                base.add(84).cast()
            ),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_context_layout_batch(context, base.cast(), 1, null_mut(), 0, context.cast()),
            INVALID_ARGUMENT
        );
        assert_eq!(count, 42);
        assert_eq!(storage, [0u64; 16]);
        lf_ui_context_destroy(context);
    }
}

#[test]
fn independent_contexts_can_run_on_threads() {
    let threads: Vec<_> = (0..4)
        .map(|_| {
            std::thread::spawn(|| {
                let context = create(0);
                let nodes = row(1000);
                for _ in 0..50 {
                    compare(context, &nodes, nodes.len());
                }
                // SAFETY: this thread owns the context exclusively.
                unsafe { lf_ui_context_destroy(context) };
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
}
