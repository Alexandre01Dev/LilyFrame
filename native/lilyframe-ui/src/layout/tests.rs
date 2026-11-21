use super::*;

#[test]
fn workspace_reuses_allocation_after_growth_and_errors() {
    let mut workspace = Workspace::default();
    let root = node(ROOT, ROW, 1000.0, 1.0);
    workspace.layout(&[root]).unwrap();
    let mut nodes = vec![node(0, ROW, 1.0, 1.0); 1000];
    nodes[0] = root;
    workspace.layout(&nodes).unwrap();
    let ptr = workspace.placed.as_ptr();
    let cap = workspace.placed.capacity();
    assert!(cap >= 1000);
    for _ in 0..50 {
        workspace.layout(&nodes).unwrap();
        nodes[999].width = f64::NAN;
        assert_eq!(workspace.layout(&nodes), Err(LayoutError::InvalidNode));
        nodes[999].width = 1.0;
        workspace.layout(&nodes[..1]).unwrap();
        assert_eq!(workspace.placed.as_ptr(), ptr);
        assert_eq!(workspace.placed.capacity(), cap);
    }
}

fn node(parent_index: u32, direction: u32, width: f64, height: f64) -> UiNode {
    UiNode {
        parent_index,
        direction,
        width,
        height,
        padding: 0.0,
        gap: 0.0,
        rgba: 0x1234_5678,
        reserved: 0,
    }
}

#[test]
fn nested_offsets_keep_input_order_even_when_subtrees_are_interleaved() {
    let nodes = [
        UiNode {
            padding: 10.25,
            gap: 5.5,
            ..node(ROOT, ROW, 120.0, 100.0)
        },
        UiNode {
            padding: 4.5,
            gap: 3.25,
            rgba: 0xfedc_ba98,
            ..node(0, COLUMN, 50.0, 60.0)
        },
        node(1, ROW, 12.0, 10.0),
        node(0, ROW, 20.0, 12.0),
        node(1, ROW, 17.0, 15.0),
    ];
    let scene = layout(&nodes).unwrap();
    let expected = [
        (0.0, 0.0),
        (10.25, 10.25),
        (14.75, 14.75),
        (65.75, 10.25),
        (14.75, 28.0),
    ];
    assert_eq!(scene.rects().len(), nodes.len());
    for (i, rect) in scene.rects().enumerate() {
        assert_eq!((rect.x, rect.y), expected[i]);
        assert_eq!((rect.width, rect.height), (nodes[i].width, nodes[i].height));
        assert_eq!(rect.rgba, nodes[i].rgba);
        assert_eq!(rect.node_index, i as u32);
    }
}

#[test]
fn rejects_missing_extra_and_out_of_order_parents() {
    let root = node(ROOT, ROW, 20.0, 20.0);
    assert_eq!(
        layout(&[node(0, ROW, 10.0, 10.0)]).unwrap_err(),
        LayoutError::InvalidTree
    );
    for parent in [1, 2, u32::MAX - 1, ROOT] {
        assert_eq!(
            layout(&[root, node(parent, ROW, 10.0, 10.0), node(1, ROW, 5.0, 5.0)]).unwrap_err(),
            LayoutError::InvalidTree
        );
    }
}

#[test]
fn enforces_node_count_at_boundary() {
    let root = node(ROOT, ROW, MAX_NODES as f64, 1.0);
    let mut nodes = vec![node(0, ROW, 1.0, 1.0); MAX_NODES];
    nodes[0] = root;
    assert_eq!(layout(&nodes).unwrap().rects().len(), MAX_NODES);
    nodes.push(nodes[1]);
    assert_eq!(layout(&nodes).unwrap_err(), LayoutError::InvalidCount);
    assert_eq!(layout(&[]).unwrap_err(), LayoutError::InvalidCount);
}

#[test]
fn enforces_depth_at_boundary() {
    let nodes: Vec<_> = (0..=MAX_DEPTH)
        .map(|index| node(index.wrapping_sub(1), COLUMN, 1.0, 1.0))
        .collect();
    assert_eq!(
        layout(&nodes[..MAX_DEPTH as usize]).unwrap().rects().len(),
        MAX_DEPTH as usize
    );
    assert_eq!(layout(&nodes).unwrap_err(), LayoutError::DepthLimit);
}

#[test]
fn rejects_non_finite_out_of_range_and_unsupported_fields() {
    let root = node(ROOT, ROW, 10.0, 10.0);
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -1.0,
        MAX_COORDINATE + 1.0,
    ] {
        for invalid in [
            UiNode { width: bad, ..root },
            UiNode {
                height: bad,
                ..root
            },
            UiNode {
                padding: bad,
                ..root
            },
            UiNode { gap: bad, ..root },
        ] {
            assert_eq!(layout(&[invalid]).unwrap_err(), LayoutError::InvalidNode);
        }
    }
    for invalid in [
        UiNode {
            height: 0.0,
            ..root
        },
        UiNode {
            width: -0.0,
            ..root
        },
        UiNode {
            direction: 2,
            ..root
        },
        UiNode {
            reserved: 1,
            ..root
        },
    ] {
        assert_eq!(layout(&[invalid]).unwrap_err(), LayoutError::InvalidNode);
    }
}

#[test]
fn rejects_impossible_padding_child_overflow_and_collapsed_extents() {
    let root = node(ROOT, ROW, MAX_COORDINATE, 10.0);
    assert!(layout(&[root]).is_ok());
    assert_eq!(
        layout(&[UiNode {
            padding: 6.0,
            ..root
        }])
        .unwrap_err(),
        LayoutError::GeometryLimit
    );
    let padded = UiNode {
        padding: 2.0,
        ..root
    };
    assert_eq!(
        layout(&[padded, node(0, ROW, 1.0, 7.0)]).unwrap_err(),
        LayoutError::GeometryLimit
    );
    assert_eq!(
        layout(&[padded, node(0, ROW, f64::MIN_POSITIVE, 1.0)]).unwrap_err(),
        LayoutError::GeometryLimit
    );
    let gap_root = UiNode {
        gap: MAX_COORDINATE,
        ..root
    };
    let child = node(0, ROW, 4.0, 4.0);
    assert!(layout(&[gap_root, child]).is_ok()); // no fictitious trailing gap
    assert_eq!(
        layout(&[gap_root, child, child]).unwrap_err(),
        LayoutError::GeometryLimit
    );
    assert_eq!(
        layout(&[root, node(0, ROW, MAX_COORDINATE, 10.0), child]).unwrap_err(),
        LayoutError::GeometryLimit
    );
}
