//! The document's transaction, identity, revision, display-list and layout tests. Most of them were
//! written for the fixed-box document; they use the `test_styles` adapter, which writes those boxes
//! as flexbox styles that lay out exactly as before whenever children fit.

use super::test_styles::{Direction, Fixed, Patch, style};
use super::*;
use crate::UiRect;
use crate::layout::{COLUMN, MAX_COORDINATE, MAX_DEPTH, MAX_NODES, ROOT, ROW, UiNode, layout};

fn insert(parent: Option<NodeRef>, before: Option<NodeRef>, style: impl Into<Style>) -> Mutation {
    Mutation::Insert {
        parent,
        before,
        style: style.into(),
    }
}

fn apply(document: &mut UiDocument, operations: &[Mutation]) -> BatchResult {
    document
        .apply_batch(document.document_revision(), operations)
        .unwrap()
}

fn only_id(result: &BatchResult) -> NodeId {
    result.inserted_ids[0].expect("inserted node should remain committed")
}

fn assert_rect_matches(actual: &RetainedRect, expected: &UiRect) {
    assert_eq!(actual.x.to_bits(), expected.x.to_bits());
    assert_eq!(actual.y.to_bits(), expected.y.to_bits());
    assert_eq!(actual.width.to_bits(), expected.width.to_bits());
    assert_eq!(actual.height.to_bits(), expected.height.to_bits());
    assert_eq!(actual.rgba, expected.rgba);
}

#[test]
fn builds_root_and_multiple_descendants_with_temporary_references() {
    let mut document = UiDocument::new().unwrap();
    let result = apply(
        &mut document,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(20.0, 30.0)),
            insert(Some(NodeRef::Inserted(1)), None, style(5.0, 6.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 20.0)),
        ],
    );
    assert_eq!(result.inserted_ids.len(), 4);
    let snapshot = document.snapshot();
    assert_eq!(snapshot.rects.len(), 4);
    assert_eq!(snapshot.rects[0].id, result.inserted_ids[0].unwrap());
    assert_eq!(snapshot.rects[1].id, result.inserted_ids[1].unwrap());
    assert_eq!(snapshot.rects[2].id, result.inserted_ids[2].unwrap());
    assert_eq!(snapshot.rects[3].id, result.inserted_ids[3].unwrap());
    assert_eq!(snapshot.rects[3].x, 20.0);
    assert_eq!(snapshot.document_revision, 1);
    assert_eq!(snapshot.scene_revision, 1);
}

#[test]
fn inserts_before_anchor_and_preserves_preorder_painter_order() {
    let mut document = UiDocument::new().unwrap();
    let result = apply(
        &mut document,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(20.0, 10.0)),
            insert(
                Some(NodeRef::Inserted(0)),
                Some(NodeRef::Inserted(1)),
                style(30.0, 10.0),
            ),
        ],
    );
    let snapshot = document.snapshot();
    assert_eq!(
        snapshot
            .rects
            .iter()
            .map(|rect| rect.id)
            .collect::<Vec<_>>(),
        [
            result.inserted_ids[0].unwrap(),
            result.inserted_ids[3].unwrap(),
            result.inserted_ids[1].unwrap(),
            result.inserted_ids[2].unwrap(),
        ]
    );
    assert_eq!(
        snapshot.rects.iter().map(|rect| rect.x).collect::<Vec<_>>(),
        [0.0, 0.0, 30.0, 40.0]
    );
}

#[test]
fn removed_insertions_return_none_and_later_temporary_use_is_rejected_atomically() {
    let mut document = UiDocument::new().unwrap();
    let revision = document.document_revision();
    let error = document.apply_batch(
        revision,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
            Mutation::RemoveSubtree {
                target: NodeRef::Inserted(1),
            },
            Mutation::Patch {
                target: NodeRef::Inserted(1),
                fields: Patch {
                    rgba: Some(5),
                    ..Patch::default()
                }
                .into(),
            },
        ],
    );
    assert_eq!(error, Err(RetainedError::StaleId));
    assert_eq!(document.snapshot().rects.len(), 0);
    assert_eq!(document.document_revision(), 0);
    assert_eq!(document.scene_revision(), 0);

    let result = apply(
        &mut document,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
            Mutation::RemoveSubtree {
                target: NodeRef::Inserted(1),
            },
        ],
    );
    assert!(result.inserted_ids[0].is_some());
    assert_eq!(result.inserted_ids[1], None);
    assert_eq!(document.snapshot().rects.len(), 1);
}

#[test]
fn document_epochs_and_slot_generations_reject_foreign_and_stale_ids() {
    let mut first = UiDocument::new().unwrap();
    let mut second = UiDocument::new().unwrap();
    let root = only_id(&apply(&mut first, &[insert(None, None, style(20.0, 20.0))]));

    assert_eq!(
        second.apply_batch(
            second.document_revision(),
            &[Mutation::Patch {
                target: NodeRef::Existing(root),
                fields: StylePatch::default(),
            }]
        ),
        Err(RetainedError::WrongDocument)
    );

    apply(
        &mut first,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(root),
        }],
    );
    let new_root = only_id(&apply(&mut first, &[insert(None, None, style(20.0, 20.0))]));
    assert_eq!(new_root.slot(), root.slot());
    assert_eq!(new_root.generation(), root.generation() + 1);
    assert_eq!(
        first.apply_batch(
            first.document_revision(),
            &[Mutation::Patch {
                target: NodeRef::Existing(root),
                fields: StylePatch::default(),
            }]
        ),
        Err(RetainedError::StaleId)
    );
}

#[test]
fn late_invalid_reference_rolls_back_model_ids_revisions_and_cached_scene() {
    let mut document = UiDocument::new().unwrap();
    let result = apply(
        &mut document,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
        ],
    );
    let root = result.inserted_ids[0].unwrap();
    let before_rects = document.snapshot().rects.to_vec();
    let before_document_revision = document.document_revision();
    let before_scene_revision = document.scene_revision();
    let invalid = NodeId {
        epoch: root.epoch,
        slot: MAX_NODES as u32 + 1,
        generation: 1,
    };
    assert_eq!(
        document.apply_batch(
            before_document_revision,
            &[
                Mutation::Patch {
                    target: NodeRef::Existing(root),
                    fields: Patch {
                        rgba: Some(0xffff_ffff),
                        ..Patch::default()
                    }
                    .into(),
                },
                Mutation::RemoveSubtree {
                    target: NodeRef::Existing(invalid),
                },
            ]
        ),
        Err(RetainedError::StaleId)
    );
    assert_eq!(document.snapshot().rects, before_rects);
    assert_eq!(document.document_revision(), before_document_revision);
    assert_eq!(document.scene_revision(), before_scene_revision);
}

#[test]
fn injected_staging_failure_leaves_committed_arena_and_cached_scene_unchanged() {
    let mut document = UiDocument::new().unwrap();
    let root = only_id(&apply(
        &mut document,
        &[insert(None, None, style(100.0, 100.0))],
    ));
    let before_rects = document.snapshot().rects.to_vec();
    let before_revision = document.document_revision();
    let before_scene_revision = document.scene_revision();
    let before_slots = document.slots.len();
    let before_free = document.free.clone();

    document.fail_after_mutations = true;
    assert_eq!(
        document.apply_batch(
            before_revision,
            &[
                insert(Some(NodeRef::Existing(root)), None, style(10.0, 10.0),),
                Mutation::Patch {
                    target: NodeRef::Existing(root),
                    fields: Patch {
                        rgba: Some(0xffff_ffff),
                        ..Patch::default()
                    }
                    .into(),
                },
            ]
        ),
        Err(RetainedError::AllocationFailed)
    );
    assert_eq!(document.snapshot().rects, before_rects);
    assert_eq!(document.document_revision(), before_revision);
    assert_eq!(document.scene_revision(), before_scene_revision);
    assert_eq!(document.slots.len(), before_slots);
    assert_eq!(document.free, before_free);

    let child = only_id(&apply(
        &mut document,
        &[insert(
            Some(NodeRef::Existing(root)),
            None,
            style(10.0, 10.0),
        )],
    ));
    assert_eq!(child.slot(), 1);
    assert_eq!(child.generation(), 1);
}

#[test]
fn validates_geometry_only_after_all_patches_in_the_batch() {
    let mut document = UiDocument::new().unwrap();
    let initial = apply(
        &mut document,
        &[
            insert(None, None, style(10.0, 20.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(8.0, 10.0)),
        ],
    );
    let root = initial.inserted_ids[0].unwrap();
    let child = initial.inserted_ids[1].unwrap();
    let result = document.apply_batch(
        document.document_revision(),
        &[
            Mutation::Patch {
                target: NodeRef::Existing(child),
                fields: Patch {
                    width: Some(15.0),
                    ..Patch::default()
                }
                .into(),
            },
            Mutation::Patch {
                target: NodeRef::Existing(root),
                fields: Patch {
                    width: Some(20.0),
                    ..Patch::default()
                }
                .into(),
            },
        ],
    );
    assert!(result.is_ok());
    assert_eq!(document.snapshot().rects[1].width, 15.0);
}

#[test]
fn invalid_final_geometry_rolls_back_even_after_valid_staged_edits() {
    let mut document = UiDocument::new().unwrap();
    let result = apply(
        &mut document,
        &[
            insert(None, None, style(10.0, 20.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(8.0, 10.0)),
        ],
    );
    let root = result.inserted_ids[0].unwrap();
    let child = result.inserted_ids[1].unwrap();
    let before = document.snapshot().rects.to_vec();
    let old_revision = document.document_revision();
    // A child wider than its parent is laid out under flexbox (it overflows); a box beyond the
    // coordinate range is the final-geometry error that remains.
    assert_eq!(
        document.apply_batch(
            old_revision,
            &[
                Mutation::Patch {
                    target: NodeRef::Existing(root),
                    fields: Patch {
                        rgba: Some(7),
                        ..Patch::default()
                    }
                    .into(),
                },
                Mutation::Patch {
                    target: NodeRef::Existing(child),
                    fields: Patch {
                        width: Some(MAX_COORDINATE * 2.0),
                        ..Patch::default()
                    }
                    .into(),
                },
            ]
        ),
        Err(RetainedError::GeometryLimit)
    );
    assert_eq!(document.snapshot().rects, before);
    assert_eq!(document.document_revision(), old_revision);
}

#[test]
fn move_reorders_and_reparents_subtrees_and_rejects_cycles_bad_anchors_and_root_moves() {
    let mut document = UiDocument::new().unwrap();
    let inserted = apply(
        &mut document,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(40.0, 40.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(40.0, 40.0)),
            insert(Some(NodeRef::Inserted(1)), None, style(10.0, 10.0)),
        ],
    );
    let root = inserted.inserted_ids[0].unwrap();
    let first = inserted.inserted_ids[1].unwrap();
    let second = inserted.inserted_ids[2].unwrap();
    let grandchild = inserted.inserted_ids[3].unwrap();

    apply(
        &mut document,
        &[Mutation::Move {
            target: NodeRef::Existing(second),
            parent: NodeRef::Existing(root),
            before: Some(NodeRef::Existing(first)),
        }],
    );
    assert_eq!(document.snapshot().rects[1].id, second);
    assert_eq!(document.snapshot().rects[2].id, first);

    apply(
        &mut document,
        &[Mutation::Move {
            target: NodeRef::Existing(first),
            parent: NodeRef::Existing(second),
            before: None,
        }],
    );
    assert_eq!(document.snapshot().rects[1].id, second);
    assert_eq!(document.snapshot().rects[2].id, first);
    assert_eq!(document.snapshot().rects[3].id, grandchild);

    let revision = document.document_revision();
    assert_eq!(
        document.apply_batch(
            revision,
            &[Mutation::Move {
                target: NodeRef::Existing(second),
                parent: NodeRef::Existing(grandchild),
                before: None,
            }]
        ),
        Err(RetainedError::Cycle)
    );
    assert_eq!(
        document.apply_batch(
            revision,
            &[Mutation::Move {
                target: NodeRef::Existing(second),
                parent: NodeRef::Existing(root),
                before: Some(NodeRef::Existing(grandchild)),
            }]
        ),
        Err(RetainedError::InvalidAnchor)
    );
    assert_eq!(
        document.apply_batch(
            revision,
            &[Mutation::Move {
                target: NodeRef::Existing(root),
                parent: NodeRef::Existing(second),
                before: None,
            }]
        ),
        Err(RetainedError::RootOperation)
    );
    assert_eq!(document.document_revision(), revision);
}

#[test]
fn deleting_root_commits_an_empty_snapshot() {
    let mut document = UiDocument::new().unwrap();
    let root = only_id(&apply(
        &mut document,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
        ],
    ));
    let old_scene_revision = document.scene_revision();
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(root),
        }],
    );
    assert_eq!(document.snapshot().rects.len(), 0);
    assert!(document.scene_revision() > old_scene_revision);
}

#[test]
fn model_and_scene_revisions_distinguish_noops_nonvisual_changes_and_colors() {
    let mut document = UiDocument::new().unwrap();
    let root = only_id(&apply(
        &mut document,
        &[insert(None, None, style(20.0, 20.0))],
    ));
    let invocation_count = document.layout_invocations;
    let initial_document_revision = document.document_revision();
    let initial_scene_revision = document.scene_revision();

    apply(
        &mut document,
        &[Mutation::Patch {
            target: NodeRef::Existing(root),
            fields: Patch {
                padding: Some(-0.0),
                ..Patch::default()
            }
            .into(),
        }],
    );
    assert_eq!(document.document_revision(), initial_document_revision);
    assert_eq!(document.scene_revision(), initial_scene_revision);
    assert_eq!(document.layout_invocations, invocation_count);

    apply(
        &mut document,
        &[Mutation::Patch {
            target: NodeRef::Existing(root),
            fields: Patch {
                padding: Some(2.0),
                ..Patch::default()
            }
            .into(),
        }],
    );
    assert_eq!(document.document_revision(), initial_document_revision + 1);
    assert_eq!(document.scene_revision(), initial_scene_revision);
    assert_eq!(document.layout_invocations, invocation_count + 1);

    apply(
        &mut document,
        &[Mutation::Patch {
            target: NodeRef::Existing(root),
            fields: Patch {
                rgba: Some(0x0000_0000),
                ..Patch::default()
            }
            .into(),
        }],
    );
    assert_eq!(document.document_revision(), initial_document_revision + 2);
    assert_eq!(document.scene_revision(), initial_scene_revision + 1);
    assert_eq!(document.snapshot().rects.len(), 1);
    assert_eq!(document.snapshot().rects[0].rgba, 0);
}

#[test]
fn stale_expected_revision_and_empty_reads_do_not_mutate_revisions() {
    let mut document = UiDocument::new().unwrap();
    apply(&mut document, &[insert(None, None, style(10.0, 10.0))]);
    let snapshot = document.snapshot().rects.to_vec();
    let revision = document.document_revision();
    let scene_revision = document.scene_revision();
    assert_eq!(
        document.apply_batch(revision - 1, &[]),
        Err(RetainedError::StaleRevision {
            expected: revision - 1,
            actual: revision,
        })
    );
    let result = document.apply_batch(revision, &[]).unwrap();
    assert!(result.inserted_ids.is_empty());
    assert_eq!(result.document_revision, revision);
    assert_eq!(result.scene_revision, scene_revision);
    assert_eq!(document.snapshot().rects, snapshot);
}

#[test]
fn generation_maximum_retires_slot_without_wrapping() {
    let mut document = UiDocument::new().unwrap();
    let root = only_id(&apply(
        &mut document,
        &[insert(None, None, style(10.0, 10.0))],
    ));
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(root),
        }],
    );
    document.slots[root.slot as usize].generation = u32::MAX - 1;
    document.shadow.0[root.slot as usize].generation = u32::MAX - 1;
    let max_generation = only_id(&apply(
        &mut document,
        &[insert(None, None, style(10.0, 10.0))],
    ));
    assert_eq!(max_generation.slot(), root.slot());
    assert_eq!(max_generation.generation(), u32::MAX);
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(max_generation),
        }],
    );
    let next = only_id(&apply(
        &mut document,
        &[insert(None, None, style(10.0, 10.0))],
    ));
    assert_ne!(next.slot(), max_generation.slot());
}

#[test]
fn generation_exhaustion_error_is_transactional_for_a_corrupt_free_entry_guard() {
    let mut document = UiDocument::new().unwrap();
    let root = only_id(&apply(
        &mut document,
        &[insert(None, None, style(10.0, 10.0))],
    ));
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(root),
        }],
    );
    document.slots[root.slot as usize].generation = u32::MAX;
    document.shadow.0[root.slot as usize].generation = u32::MAX;
    let revision = document.document_revision();
    assert_eq!(
        document.apply_batch(revision, &[insert(None, None, style(10.0, 10.0))]),
        Err(RetainedError::GenerationExhausted)
    );
    assert_eq!(document.document_revision(), revision);
    assert!(document.snapshot().rects.is_empty());
}

/// Runs a test that lays out a tree of `MAX_DEPTH` levels on a thread of its own. The pass recurses once per
/// level: measured on Windows x64 (2026-11-24), such a tree needs about 2.1 MB of stack in a debug build, past
/// the 2 MiB of a test thread, and 0.85 MB in release. Release keeps the 1 MiB of a Windows main thread.
fn on_deep_stack(test: fn()) {
    let size = if cfg!(debug_assertions) { 4 << 20 } else { 1 << 20 };
    let worker = std::thread::Builder::new()
        .stack_size(size)
        .spawn(test)
        .unwrap();
    if let Err(panic) = worker.join() {
        std::panic::resume_unwind(panic);
    }
}

#[test]
fn depth_limit_is_iterative_and_checked_at_the_existing_boundary() {
    on_deep_stack(depth_limit_at_the_existing_boundary);
}

fn depth_limit_at_the_existing_boundary() {
    let mut accepted = UiDocument::new().unwrap();
    let mut valid = Vec::new();
    valid.push(insert(None, None, style(1.0, 1.0)));
    for index in 1..MAX_DEPTH as usize {
        valid.push(insert(
            Some(NodeRef::Inserted(index - 1)),
            None,
            style(1.0, 1.0),
        ));
    }
    apply(&mut accepted, &valid);
    assert_eq!(accepted.snapshot().rects.len(), MAX_DEPTH as usize);

    let mut rejected = UiDocument::new().unwrap();
    valid.push(insert(
        Some(NodeRef::Inserted(MAX_DEPTH as usize - 1)),
        None,
        style(1.0, 1.0),
    ));
    assert_eq!(
        rejected.apply_batch(0, &valid),
        Err(RetainedError::DepthLimit)
    );
    assert!(rejected.snapshot().rects.is_empty());
}

#[test]
fn cumulative_move_ancestry_work_is_bounded_and_transactional() {
    // Its moves make chains of up to MAX_DEPTH levels.
    on_deep_stack(move_ancestry_work_is_bounded);
}

fn move_ancestry_work_is_bounded() {
    let mut document = UiDocument::new().unwrap();
    let mut initial = Vec::new();
    initial.push(insert(
        None,
        None,
        Fixed {
            direction: Direction::Column,
            width: MAX_COORDINATE,
            height: MAX_COORDINATE,
            ..style(MAX_COORDINATE, MAX_COORDINATE)
        },
    ));
    for index in 1..MAX_DEPTH as usize {
        initial.push(insert(
            Some(NodeRef::Inserted(index - 1)),
            None,
            style(1.0, 1.0),
        ));
    }
    let deepest_parent_op = initial.len() - 1;
    initial.push(insert(Some(NodeRef::Inserted(0)), None, style(1.0, 1.0)));
    initial.push(insert(Some(NodeRef::Inserted(0)), None, style(1.0, 1.0)));
    let initial_result = apply(&mut document, &initial);
    let deepest_parent = initial_result.inserted_ids[deepest_parent_op].unwrap();
    let first = initial_result.inserted_ids[initial.len() - 2].unwrap();
    let second = initial_result.inserted_ids[initial.len() - 1].unwrap();
    let before = document.snapshot().rects.to_vec();
    let revision = document.document_revision();

    let mut operations = Vec::new();
    operations.push(insert(
        Some(NodeRef::Existing(deepest_parent)),
        None,
        style(1.0, 1.0),
    ));
    for index in 0..MAX_OPERATIONS - 1 {
        operations.push(Mutation::Move {
            target: NodeRef::Existing(if index % 2 == 0 { first } else { second }),
            parent: NodeRef::Inserted(0),
            before: None,
        });
    }
    assert_eq!(operations.len(), MAX_OPERATIONS);
    assert_eq!(
        document.apply_batch(revision, &operations),
        Err(RetainedError::WorkLimit)
    );
    assert_eq!(document.snapshot().rects, before);
    assert_eq!(document.document_revision(), revision);
}

#[test]
fn enforces_node_and_operation_capacity_boundaries() {
    let mut document = UiDocument::new().unwrap();
    // The mechanism, at the flat layout's limit: a document at MAX_DOCUMENT_NODES would take gigabytes.
    document.limit_nodes(MAX_NODES);
    let mut operations = Vec::new();
    operations.push(insert(
        None,
        None,
        Fixed {
            width: MAX_COORDINATE,
            height: MAX_COORDINATE,
            ..style(MAX_COORDINATE, MAX_COORDINATE)
        },
    ));
    for _ in 1..MAX_NODES {
        operations.push(insert(Some(NodeRef::Inserted(0)), None, style(1.0, 1.0)));
    }
    assert_eq!(operations.len(), MAX_OPERATIONS);
    apply(&mut document, &operations);
    assert_eq!(document.snapshot().rects.len(), MAX_NODES);
    assert_eq!(
        document.apply_batch(
            document.document_revision(),
            &[insert(
                Some(NodeRef::Existing(document.snapshot().rects[0].id)),
                None,
                style(1.0, 1.0),
            )]
        ),
        Err(RetainedError::NodeLimit)
    );

    let too_many_noops = vec![
        Mutation::Patch {
            target: NodeRef::Existing(document.snapshot().rects[0].id),
            fields: StylePatch::default(),
        };
        MAX_OPERATIONS + 1
    ];
    assert_eq!(
        document.apply_batch(document.document_revision(), &too_many_noops),
        Err(RetainedError::InvalidOperationCount)
    );
}

#[test]
fn invalid_numeric_patch_and_coordinate_overflow_are_rejected_without_commit() {
    let mut document = UiDocument::new().unwrap();
    let root = only_id(&apply(
        &mut document,
        &[insert(None, None, style(10.0, 10.0))],
    ));
    let revision = document.document_revision();
    assert_eq!(
        document.apply_batch(
            revision,
            &[Mutation::Patch {
                target: NodeRef::Existing(root),
                fields: Patch {
                    width: Some(f64::NAN),
                    ..Patch::default()
                }
                .into(),
            }]
        ),
        Err(RetainedError::InvalidStyle)
    );
    assert_eq!(document.document_revision(), revision);
    assert_eq!(document.snapshot().rects[0].width, 10.0);
    // Negative and infinite sizes are invalid styles, as in L5.
    for invalid_width in [-1.0, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            document.apply_batch(
                revision,
                &[Mutation::Patch {
                    target: NodeRef::Existing(root),
                    fields: Patch {
                        width: Some(invalid_width),
                        ..Patch::default()
                    }
                    .into(),
                }]
            ),
            Err(RetainedError::InvalidStyle)
        );
    }
    // A finite size whose box leaves the coordinate range is a geometry error.
    assert_eq!(
        document.apply_batch(
            revision,
            &[Mutation::Patch {
                target: NodeRef::Existing(root),
                fields: Patch {
                    width: Some(MAX_COORDINATE + 1.0),
                    ..Patch::default()
                }
                .into(),
            }]
        ),
        Err(RetainedError::GeometryLimit)
    );
    assert_eq!(document.document_revision(), revision);
    // A zero width is valid under flexbox (an empty box); the fixed-box document refused it.
    apply(
        &mut document,
        &[Mutation::Patch {
            target: NodeRef::Existing(root),
            fields: Patch {
                width: Some(0.0),
                ..Patch::default()
            }
            .into(),
        }],
    );
    assert_eq!(document.snapshot().rects[0].width, 0.0);

    let mut overflowing = UiDocument::new().unwrap();
    assert_eq!(
        overflowing.apply_batch(
            0,
            &[
                insert(
                    None,
                    None,
                    Fixed {
                        width: MAX_COORDINATE,
                        height: 10.0,
                        ..style(MAX_COORDINATE, 10.0)
                    },
                ),
                insert(
                    Some(NodeRef::Inserted(0)),
                    None,
                    style(MAX_COORDINATE * 0.6, 1.0),
                ),
                insert(
                    Some(NodeRef::Inserted(0)),
                    None,
                    style(MAX_COORDINATE * 0.6, 1.0),
                ),
            ]
        ),
        Err(RetainedError::GeometryLimit)
    );
    assert!(overflowing.snapshot().rects.is_empty());
}

#[test]
fn retained_rectangles_match_the_existing_stateless_layout_preorder() {
    let nodes = [
        UiNode {
            parent_index: ROOT,
            direction: ROW,
            width: 100.0,
            height: 100.0,
            padding: 2.0,
            gap: 3.0,
            rgba: 1,
            reserved: 0,
        },
        UiNode {
            parent_index: 0,
            direction: COLUMN,
            width: 30.0,
            height: 40.0,
            padding: 1.0,
            gap: 2.0,
            rgba: 2,
            reserved: 0,
        },
        UiNode {
            parent_index: 1,
            direction: ROW,
            width: 10.0,
            height: 11.0,
            padding: 0.0,
            gap: 0.0,
            rgba: 3,
            reserved: 0,
        },
        UiNode {
            parent_index: 0,
            direction: ROW,
            width: 20.0,
            height: 20.0,
            padding: 0.0,
            gap: 0.0,
            rgba: 4,
            reserved: 0,
        },
        UiNode {
            parent_index: 3,
            direction: COLUMN,
            width: 5.0,
            height: 6.0,
            padding: 0.0,
            gap: 0.0,
            rgba: 5,
            reserved: 0,
        },
    ];
    let expected = layout(&nodes).unwrap();
    let mut document = UiDocument::new().unwrap();
    let result = apply(
        &mut document,
        &[
            insert(None, None, style_from_node(nodes[0])),
            insert(Some(NodeRef::Inserted(0)), None, style_from_node(nodes[1])),
            insert(Some(NodeRef::Inserted(1)), None, style_from_node(nodes[2])),
            insert(Some(NodeRef::Inserted(0)), None, style_from_node(nodes[3])),
            insert(Some(NodeRef::Inserted(3)), None, style_from_node(nodes[4])),
        ],
    );
    let actual = document.snapshot();
    assert_eq!(actual.rects.len(), nodes.len());
    for (index, rect) in actual.rects.iter().enumerate() {
        assert_eq!(rect.id, result.inserted_ids[index].unwrap());
        assert_rect_matches(rect, expected.rects().nth(index).unwrap());
    }
}

fn style_from_node(node: UiNode) -> Fixed {
    Fixed {
        width: node.width,
        height: node.height,
        padding: node.padding,
        gap: node.gap,
        direction: if node.direction == ROW {
            Direction::Row
        } else {
            Direction::Column
        },
        rgba: node.rgba,
    }
}

#[test]
fn deterministic_patch_sequences_match_a_simple_reference_model_and_stateless_layout() {
    let mut document = UiDocument::new().unwrap();
    let mut operations = Vec::new();
    let root_style = Fixed {
        width: 10_000.0,
        height: 100.0,
        gap: 1.0,
        ..style(10_000.0, 100.0)
    };
    operations.push(insert(None, None, root_style));
    for _ in 0..12 {
        operations.push(insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)));
    }
    let inserted = apply(&mut document, &operations);
    let ids = inserted
        .inserted_ids
        .iter()
        .map(|id| id.unwrap())
        .collect::<Vec<_>>();
    let mut reference = Vec::with_capacity(ids.len());
    reference.push(UiNode {
        parent_index: ROOT,
        ..root_style.as_node(ROOT)
    });
    for _ in 0..12 {
        reference.push(UiNode {
            parent_index: 0,
            ..style(10.0, 10.0).as_node(0)
        });
    }

    let mut random = 0x6a09_e667_f3bc_c909u64;
    for step in 0..80 {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let child_index = 1 + (random as usize % 12);
        let color = (random >> 32) as u32;
        let width = 1.0 + ((random >> 16) % 10) as f64;
        apply(
            &mut document,
            &[Mutation::Patch {
                target: NodeRef::Existing(ids[child_index]),
                fields: Patch {
                    width: Some(width),
                    rgba: Some(color),
                    ..Patch::default()
                }
                .into(),
            }],
        );
        reference[child_index].width = width;
        reference[child_index].rgba = color;
        let expected = layout(&reference).unwrap();
        assert_eq!(
            document.snapshot().rects.len(),
            reference.len(),
            "step {step}"
        );
        for (index, rect) in document.snapshot().rects.iter().enumerate() {
            assert_eq!(rect.id, ids[index], "step {step}, node {index}");
            assert_rect_matches(rect, expected.rects().nth(index).unwrap());
        }
    }
}

#[test]
fn repeated_identifiers_in_one_batch_are_ordered_and_never_alias_a_live_node() {
    let mut document = UiDocument::new().unwrap();
    let inserted = apply(
        &mut document,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
        ],
    );
    let ids = inserted
        .inserted_ids
        .iter()
        .map(|id| id.unwrap())
        .collect::<Vec<_>>();
    let mut unique = ids.clone();
    unique.sort_by_key(|id| (id.epoch, id.slot, id.generation));
    unique.dedup();
    assert_eq!(unique.len(), ids.len());

    // Repeating the same live target is ordered, not duplicated: the last patch wins.
    apply(
        &mut document,
        &[
            Mutation::Patch {
                target: NodeRef::Existing(ids[1]),
                fields: Patch {
                    rgba: Some(0x1111_1111),
                    ..Patch::default()
                }
                .into(),
            },
            Mutation::Patch {
                target: NodeRef::Existing(ids[1]),
                fields: Patch {
                    rgba: Some(0x2222_2222),
                    ..Patch::default()
                }
                .into(),
            },
        ],
    );
    assert_eq!(document.snapshot().rects[1].rgba, 0x2222_2222);
    assert_eq!(document.snapshot().rects.len(), 3);

    // The same identifier removed twice in one batch is stale on the second use.
    let revision = document.document_revision();
    let before = document.snapshot().rects.to_vec();
    assert_eq!(
        document.apply_batch(
            revision,
            &[
                Mutation::RemoveSubtree {
                    target: NodeRef::Existing(ids[1]),
                },
                Mutation::RemoveSubtree {
                    target: NodeRef::Existing(ids[1]),
                },
            ]
        ),
        Err(RetainedError::StaleId)
    );
    assert_eq!(document.snapshot().rects, before);
    assert_eq!(document.document_revision(), revision);

    // A reused slot keeps the same slot number but never repeats a published identifier.
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(ids[1]),
        }],
    );
    let reused = only_id(&apply(
        &mut document,
        &[insert(
            Some(NodeRef::Existing(ids[0])),
            None,
            style(10.0, 10.0),
        )],
    ));
    assert_eq!(reused.slot(), ids[1].slot());
    assert_ne!(reused, ids[1]);
    let live: Vec<NodeId> = document.snapshot().rects.iter().map(|r| r.id).collect();
    let mut sorted = live.clone();
    sorted.sort_by_key(|id| (id.epoch, id.slot, id.generation));
    sorted.dedup();
    assert_eq!(sorted.len(), live.len());
}

#[test]
fn insert_enforces_single_root_and_direct_child_anchors() {
    let mut document = UiDocument::new().unwrap();
    let inserted = apply(
        &mut document,
        &[
            insert(None, None, style(100.0, 100.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
            insert(Some(NodeRef::Inserted(1)), None, style(5.0, 5.0)),
        ],
    );
    let root = inserted.inserted_ids[0].unwrap();
    let child = inserted.inserted_ids[1].unwrap();
    let grandchild = inserted.inserted_ids[2].unwrap();
    let revision = document.document_revision();
    let before = document.snapshot().rects.to_vec();

    // A second root in a non-empty document is rejected.
    assert_eq!(
        document.apply_batch(revision, &[insert(None, None, style(10.0, 10.0))]),
        Err(RetainedError::RootOperation)
    );
    // The anchor must be a direct child of the named parent, not a descendant.
    assert_eq!(
        document.apply_batch(
            revision,
            &[insert(
                Some(NodeRef::Existing(root)),
                Some(NodeRef::Existing(grandchild)),
                style(10.0, 10.0),
            )]
        ),
        Err(RetainedError::InvalidAnchor)
    );
    // Nor a node in an unrelated branch.
    assert_eq!(
        document.apply_batch(
            revision,
            &[insert(
                Some(NodeRef::Existing(child)),
                Some(NodeRef::Existing(child)),
                style(1.0, 1.0),
            )]
        ),
        Err(RetainedError::InvalidAnchor)
    );
    assert_eq!(document.snapshot().rects, before);
    assert_eq!(document.document_revision(), revision);

    // An empty document rejects a parented insert; only a root may open it.
    let mut empty = UiDocument::new().unwrap();
    assert_eq!(
        empty.apply_batch(
            0,
            &[insert(
                Some(NodeRef::Existing(root)),
                None,
                style(10.0, 10.0),
            )]
        ),
        Err(RetainedError::WrongDocument)
    );
    assert!(empty.snapshot().rects.is_empty());
}

#[test]
fn temporary_references_reject_forward_self_and_non_insert_operations() {
    let mut document = UiDocument::new().unwrap();
    let root = only_id(&apply(
        &mut document,
        &[insert(None, None, style(100.0, 100.0))],
    ));
    let revision = document.document_revision();

    // Forward reference to a later operation.
    assert_eq!(
        document.apply_batch(
            revision,
            &[
                insert(Some(NodeRef::Inserted(1)), None, style(10.0, 10.0)),
                insert(Some(NodeRef::Existing(root)), None, style(10.0, 10.0)),
            ]
        ),
        Err(RetainedError::InvalidReference)
    );
    // Self reference.
    assert_eq!(
        document.apply_batch(
            revision,
            &[insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0))]
        ),
        Err(RetainedError::InvalidReference)
    );
    // Reference to an operation index that is not an Insert.
    assert_eq!(
        document.apply_batch(
            revision,
            &[
                Mutation::Patch {
                    target: NodeRef::Existing(root),
                    fields: StylePatch::default(),
                },
                insert(Some(NodeRef::Inserted(0)), None, style(10.0, 10.0)),
            ]
        ),
        Err(RetainedError::InvalidReference)
    );
    // Reference beyond the batch.
    assert_eq!(
        document.apply_batch(
            revision,
            &[insert(Some(NodeRef::Inserted(99)), None, style(10.0, 10.0))]
        ),
        Err(RetainedError::InvalidReference)
    );
    assert_eq!(document.document_revision(), revision);
    assert_eq!(document.snapshot().rects.len(), 1);
}

#[derive(Clone, Debug)]
struct ReferenceNode {
    id: NodeId,
    style: Fixed,
    parent: Option<usize>,
    children: Vec<usize>,
}

/// A deliberately naive reference tree: plain child vectors, no arena, no revisions.
#[derive(Default)]
struct ReferenceTree {
    nodes: Vec<Option<ReferenceNode>>,
    root: Option<usize>,
}

impl ReferenceTree {
    fn live(&self) -> Vec<usize> {
        (0..self.nodes.len())
            .filter(|&index| self.nodes[index].is_some())
            .collect()
    }

    fn node(&self, index: usize) -> &ReferenceNode {
        self.nodes[index].as_ref().expect("live reference node")
    }

    fn insert(&mut self, parent: Option<usize>, position: Option<usize>, id: NodeId, style: Fixed) {
        let index = self.nodes.len();
        self.nodes.push(Some(ReferenceNode {
            id,
            style,
            parent,
            children: Vec::new(),
        }));
        match parent {
            None => self.root = Some(index),
            Some(parent_index) => {
                let children = &mut self.nodes[parent_index].as_mut().unwrap().children;
                let at = position.unwrap_or(children.len());
                children.insert(at, index);
            }
        }
    }

    fn detach(&mut self, index: usize) {
        if let Some(parent) = self.node(index).parent {
            let children = &mut self.nodes[parent].as_mut().unwrap().children;
            children.retain(|&child| child != index);
        }
    }

    fn remove_subtree(&mut self, index: usize) {
        self.detach(index);
        if self.root == Some(index) {
            self.root = None;
        }
        let mut stack = vec![index];
        while let Some(current) = stack.pop() {
            let node = self.nodes[current].take().expect("live reference node");
            stack.extend(node.children);
        }
    }

    fn is_descendant_or_self(&self, candidate: usize, ancestor: usize) -> bool {
        let mut cursor = Some(candidate);
        while let Some(index) = cursor {
            if index == ancestor {
                return true;
            }
            cursor = self.node(index).parent;
        }
        false
    }

    /// Flatten in painter preorder, exactly as the committed model is expected to be ordered.
    fn flatten(&self) -> (Vec<NodeId>, Vec<UiNode>) {
        let mut ids = Vec::new();
        let mut nodes = Vec::new();
        let Some(root) = self.root else {
            return (ids, nodes);
        };
        let mut stack = vec![(root, ROOT)];
        while let Some((index, parent_index)) = stack.pop() {
            let node = self.node(index);
            let own_index = nodes.len() as u32;
            ids.push(node.id);
            nodes.push(node.style.as_node(parent_index));
            for &child in node.children.iter().rev() {
                stack.push((child, own_index));
            }
        }
        (ids, nodes)
    }
}

#[test]
fn deterministic_random_mutations_match_a_reference_tree_and_roll_back_on_rejection() {
    let mut document = UiDocument::new().unwrap();
    let mut reference = ReferenceTree::default();
    let root_style = Fixed {
        width: 1_000_000.0,
        height: 1_000_000.0,
        ..style(1_000_000.0, 1_000_000.0)
    };
    let mut random = 0xbb67_ae85_84ca_a73bu64;
    let next = move |state: &mut u64| {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    };
    let mut applied = 0usize;
    let mut rejected = 0usize;
    let mut fixed_agreements = 0usize;

    for step in 0..600 {
        let before_rects = document.snapshot().rects.to_vec();
        let before_document_revision = document.document_revision();
        let before_scene_revision = document.scene_revision();
        let live = reference.live();

        if live.is_empty() {
            let result = document
                .apply_batch(before_document_revision, &[insert(None, None, root_style)])
                .expect("opening an empty document with a root must succeed");
            reference.insert(None, None, result.inserted_ids[0].unwrap(), root_style);
            applied += 1;
            continue;
        }

        let draw = next(&mut random);
        let parent_slot = live[(draw as usize) % live.len()];
        // Bias toward the large root so geometry succeeds often enough to be meaningful.
        let parent_slot = if (draw >> 8) % 4 == 0 {
            parent_slot
        } else {
            reference.root.expect("non-empty reference has a root")
        };
        let child_count = reference.node(parent_slot).children.len();
        let anchor_position = if child_count == 0 || (draw >> 16) % 2 == 0 {
            None
        } else {
            Some(((draw >> 24) as usize) % child_count)
        };
        let anchor_ref = anchor_position
            .map(|position| reference.node(parent_slot).children[position])
            .map(|child| NodeRef::Existing(reference.node(child).id));
        let target_slot = live[((draw >> 32) as usize) % live.len()];
        let child_style = Fixed {
            rgba: (draw >> 3) as u32,
            ..style(10.0, 10.0)
        };

        let operation = match (draw >> 48) % 4 {
            0 | 1 => insert(
                Some(NodeRef::Existing(reference.node(parent_slot).id)),
                anchor_ref,
                child_style,
            ),
            2 => Mutation::Move {
                target: NodeRef::Existing(reference.node(target_slot).id),
                parent: NodeRef::Existing(reference.node(parent_slot).id),
                before: anchor_ref,
            },
            _ => Mutation::RemoveSubtree {
                target: NodeRef::Existing(reference.node(target_slot).id),
            },
        };

        match document.apply_batch(before_document_revision, &[operation]) {
            Ok(result) => {
                applied += 1;
                match operation {
                    Mutation::Insert { .. } => reference.insert(
                        Some(parent_slot),
                        anchor_position,
                        result.inserted_ids[0].expect("inserted node survives the batch"),
                        child_style,
                    ),
                    Mutation::Move { .. } => {
                        assert!(!reference.is_descendant_or_self(parent_slot, target_slot));
                        assert_ne!(Some(target_slot), reference.root);
                        // A rejected-free move may be an accepted no-op; recompute the anchor
                        // position after detaching so the reference matches committed order.
                        let anchor_child = anchor_position
                            .map(|position| reference.node(parent_slot).children[position]);
                        // Moving a node before itself is an accepted no-op, not a reorder.
                        if anchor_child != Some(target_slot) {
                            reference.detach(target_slot);
                            let position = anchor_child.map(|child| {
                                reference
                                    .node(parent_slot)
                                    .children
                                    .iter()
                                    .position(|&candidate| candidate == child)
                                    .expect("anchor remains a direct child")
                            });
                            reference.nodes[target_slot].as_mut().unwrap().parent =
                                Some(parent_slot);
                            let children =
                                &mut reference.nodes[parent_slot].as_mut().unwrap().children;
                            let at = position.unwrap_or(children.len());
                            children.insert(at, target_slot);
                        }
                    }
                    Mutation::RemoveSubtree { .. } => reference.remove_subtree(target_slot),
                    Mutation::Patch { .. } => unreachable!(),
                }
            }
            Err(_) => {
                rejected += 1;
                assert_eq!(document.snapshot().rects, before_rects, "step {step}");
                assert_eq!(
                    document.document_revision(),
                    before_document_revision,
                    "step {step}"
                );
                assert_eq!(
                    document.scene_revision(),
                    before_scene_revision,
                    "step {step}"
                );
                continue;
            }
        }

        let (expected_ids, expected_nodes) = reference.flatten();
        let snapshot = document.snapshot();
        assert_eq!(
            snapshot
                .rects
                .iter()
                .map(|rect| rect.id)
                .collect::<Vec<_>>(),
            expected_ids,
            "step {step}"
        );
        let mut unique = expected_ids.clone();
        unique.sort_by_key(|id| (id.epoch, id.slot, id.generation));
        unique.dedup();
        assert_eq!(unique.len(), expected_ids.len(), "step {step}");
        if expected_nodes.is_empty() {
            assert!(snapshot.rects.is_empty(), "step {step}");
            continue;
        }
        // The oracle is the stateless flexbox layout of the reference tree.
        let expected = flex_oracle(&expected_nodes);
        for (index, rect) in snapshot.rects.iter().enumerate() {
            let (x, y, width, height) = expected[index];
            assert_eq!(
                [rect.x, rect.y, rect.width, rect.height].map(f64::to_bits),
                [x, y, width, height].map(f64::to_bits),
                "step {step}, node {index}"
            );
            assert_eq!(rect.rgba, expected_nodes[index].rgba);
        }
        // Where the former fixed-box layout accepts the tree (every child fits), it agrees too.
        if let Ok(fixed) = layout(&expected_nodes) {
            fixed_agreements += 1;
            for (index, rect) in snapshot.rects.iter().enumerate() {
                assert_rect_matches(rect, fixed.rects().nth(index).unwrap());
            }
        }
    }

    assert!(applied >= 100, "fuzz applied too few mutations: {applied}");
    // Rejections now come from structure only (cycles, the root, stale anchors): overflow is legal.
    assert!(
        rejected >= 10,
        "fuzz exercised too few rejections: {rejected}"
    );
    assert!(
        fixed_agreements >= 50,
        "only {fixed_agreements} steps compared with the fixed-box layout"
    );
}

/// Absolute boxes of fixed-box nodes (preorder, parents first) laid out by `flex::compute_layout`.
fn flex_oracle(nodes: &[UiNode]) -> Vec<(f64, f64, f64, f64)> {
    let mut tree: Option<flex::FlexTree> = None;
    for node in nodes {
        let style = Style::from(style_from_node(*node)).layout;
        match tree.as_mut() {
            None => tree = Some(flex::FlexTree::new(style)),
            Some(tree) => {
                tree.add(flex::NodeId(node.parent_index), style).unwrap();
            }
        }
    }
    let tree = tree.unwrap();
    let layout = flex::compute_layout(&tree, Constraints::default(), None).unwrap();
    let mut absolute: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        let bounds = layout.node(flex::NodeId(index as u32)).bounds;
        let (origin_x, origin_y) = if node.parent_index == ROOT {
            (0.0, 0.0)
        } else {
            let parent = absolute[node.parent_index as usize];
            (parent.0, parent.1)
        };
        absolute.push((
            origin_x + bounds.x,
            origin_y + bounds.y,
            bounds.width,
            bounds.height,
        ));
    }
    absolute
}

// ---- Selective invalidation -------------------------------------------------------------------

/// Root row of `panels` column panels with `leaves` 10×1 leaves each. Returns (root, panels, leaves).
fn panel_document(
    panels: usize,
    leaves: usize,
) -> (UiDocument, NodeId, Vec<NodeId>, Vec<Vec<NodeId>>) {
    let mut document = UiDocument::new().unwrap();
    let mut operations = vec![insert(
        None,
        None,
        style(100.0 * panels as f64 + 100.0, 200.0),
    )];
    for _ in 0..panels {
        let panel = operations.len();
        operations.push(insert(
            Some(NodeRef::Inserted(0)),
            None,
            Fixed {
                direction: Direction::Column,
                ..style(100.0, 150.0)
            },
        ));
        for _ in 0..leaves {
            operations.push(insert(
                Some(NodeRef::Inserted(panel)),
                None,
                style(10.0, 1.0),
            ));
        }
    }
    let result = apply(&mut document, &operations);
    let ids: Vec<NodeId> = result.inserted_ids.iter().map(|id| id.unwrap()).collect();
    let mut panel_ids = Vec::new();
    let mut leaf_ids = Vec::new();
    for panel in 0..panels {
        let start = 1 + panel * (leaves + 1);
        panel_ids.push(ids[start]);
        leaf_ids.push(ids[start + 1..start + 1 + leaves].to_vec());
    }
    (document, ids[0], panel_ids, leaf_ids)
}

fn updated_ids(document: &UiDocument) -> Vec<NodeId> {
    document
        .last_scene_commands()
        .iter()
        .filter_map(|command| match *command {
            SceneCommand::Update { node, .. } => Some(node),
            _ => None,
        })
        .collect()
}

fn sorted(mut ids: Vec<NodeId>) -> Vec<NodeId> {
    ids.sort_by_key(|id| (id.epoch, id.slot, id.generation));
    ids
}

fn patch(target: NodeId, fields: StylePatch) -> Mutation {
    Mutation::Patch {
        target: NodeRef::Existing(target),
        fields,
    }
}

/// The nodes whose layout the last staged batch computed, sorted.
fn computed(document: &UiDocument) -> Vec<NodeId> {
    sorted(document.placed_log.clone())
}

#[test]
fn untouched_subtrees_are_neither_computed_nor_emitted() {
    let (mut document, root, panels, leaves) = panel_document(3, 40);
    let invocations = document.layout_invocations;

    // A color change runs no layout at all and emits exactly that node.
    apply(
        &mut document,
        &[patch(
            leaves[1][5],
            Patch {
                rgba: Some(0xff00_00ff),
                ..Patch::default()
            }
            .into(),
        )],
    );
    assert!(document.placed_log.is_empty());
    assert_eq!(document.placed, 0);
    assert_eq!(updated_ids(&document), [leaves[1][5]]);
    assert_eq!(document.last_scene_commands().len(), 1);
    assert_eq!(document.layout_invocations, invocations);

    // Growing one leaf computes it and its ancestry only: the other leaves and panels are laid out
    // under unchanged constraints and come from the cache. Only it and the leaves after it move.
    apply(
        &mut document,
        &[patch(
            leaves[1][10],
            Patch {
                height: Some(2.0),
                ..Patch::default()
            }
            .into(),
        )],
    );
    assert_eq!(document.layout_invocations, invocations + 1);
    assert_eq!(
        computed(&document),
        sorted(vec![root, panels[1], leaves[1][10]])
    );
    assert_eq!(
        sorted(updated_ids(&document)),
        sorted(leaves[1][10..].to_vec())
    );

    // Padding on a panel changes its children's containing block: they are computed again and
    // move; the panel's own box (border-box) is unchanged and not emitted.
    apply(
        &mut document,
        &[patch(
            panels[2],
            Patch {
                padding: Some(1.0),
                ..Patch::default()
            }
            .into(),
        )],
    );
    let mut expected = vec![root, panels[2]];
    expected.extend(&leaves[2]);
    assert_eq!(computed(&document), sorted(expected));
    assert_eq!(sorted(updated_ids(&document)), sorted(leaves[2].clone()));

    // Appending a leaf computes it and its ancestry; only the new node is emitted.
    let result = apply(
        &mut document,
        &[insert(
            Some(NodeRef::Existing(panels[0])),
            None,
            style(10.0, 1.0),
        )],
    );
    let added = result.inserted_ids[0].unwrap();
    assert_eq!(computed(&document), sorted(vec![root, panels[0], added]));
    assert_eq!(updated_ids(&document), [added]);
    assert!(matches!(
        document.last_scene_commands()[0],
        SceneCommand::Insert { node, after: Some(after) } if node == added && after == leaves[0][39]
    ));

    // Moving it to the end of panel 2 (whose padding gives it a new containing block) computes both
    // parents and the moved node; panel 1 is untouched, and only the moved node is emitted.
    apply(
        &mut document,
        &[Mutation::Move {
            target: NodeRef::Existing(added),
            parent: NodeRef::Existing(panels[2]),
            before: None,
        }],
    );
    assert_eq!(
        computed(&document),
        sorted(vec![root, panels[0], panels[2], added])
    );
    assert_eq!(updated_ids(&document), [added]);
    assert!(!document.placed_log.iter().any(|id| leaves[1].contains(id)));

    // Removing a leaf at the front of panel 1 shifts only its later siblings.
    apply(
        &mut document,
        &[Mutation::RemoveSubtree {
            target: NodeRef::Existing(leaves[1][0]),
        }],
    );
    assert_eq!(computed(&document), sorted(vec![root, panels[1]]));
    assert_eq!(
        sorted(updated_ids(&document)),
        sorted(leaves[1][1..].to_vec())
    );
    assert!(matches!(
        document.last_scene_commands()[0],
        SceneCommand::Remove { first, last } if first == leaves[1][0] && last == leaves[1][0]
    ));

    // Narrowing panel 0 shifts panels 1 and 2 with their whole subtrees. They are moved, not
    // computed: their layouts come from the cache and only their position changes. Panel 0's
    // leaves get a narrower containing block, so they are computed, but their boxes are unchanged.
    apply(
        &mut document,
        &[patch(
            panels[0],
            Patch {
                width: Some(90.0),
                ..Patch::default()
            }
            .into(),
        )],
    );
    let mut moved = vec![panels[0], panels[1], panels[2], added];
    moved.extend(&leaves[1][1..]);
    moved.extend(&leaves[2]);
    assert_eq!(sorted(updated_ids(&document)), sorted(moved));
    assert!(
        !updated_ids(&document)
            .iter()
            .any(|id| leaves[0].contains(id))
    );
    let mut expected = vec![root, panels[0]];
    expected.extend(&leaves[0]);
    assert_eq!(computed(&document), sorted(expected));
    assert_eq!(document.placed, 2 + leaves[0].len());
}

#[test]
fn a_final_geometry_error_found_by_the_layout_rolls_back_and_names_the_node() {
    // It grows a chain under a leaf to MAX_DEPTH levels.
    on_deep_stack(final_geometry_errors_roll_back);
}

fn final_geometry_errors_roll_back() {
    let (mut document, root, panels, leaves) = panel_document(2, 3);
    let before = document.snapshot().rects.to_vec();
    let revision = document.document_revision();
    // Overflow is legal under flexbox; a box beyond the coordinate range is not. A leaf pushed
    // past it is named.
    let failure = document
        .stage_batch(
            revision,
            &[patch(
                leaves[1][0],
                Patch {
                    height: Some(MAX_COORDINATE * 2.0),
                    ..Patch::default()
                }
                .into(),
            )],
            None,
        )
        .unwrap_err();
    assert_eq!(failure.error, RetainedError::GeometryLimit);
    assert_eq!(failure.node, Some(leaves[1][0]));
    // So is a panel grown past it.
    let failure = document
        .stage_batch(
            revision,
            &[patch(
                panels[1],
                Patch {
                    width: Some(MAX_COORDINATE),
                    ..Patch::default()
                }
                .into(),
            )],
            None,
        )
        .unwrap_err();
    assert_eq!(failure.error, RetainedError::GeometryLimit);
    assert_eq!(failure.node, Some(panels[1]));
    // A panel narrower than its leaves is laid out: they overflow it, as in a browser.
    apply(
        &mut document,
        &[patch(
            panels[1],
            Patch {
                width: Some(5.0),
                ..Patch::default()
            }
            .into(),
        )],
    );
    let leaf = document
        .snapshot()
        .rects
        .iter()
        .find(|rect| rect.id == leaves[1][0])
        .copied()
        .unwrap();
    assert_eq!(leaf.width, 10.0);
    // A too-deep move is caught while placing the moved subtree.
    let mut chain = vec![insert(
        Some(NodeRef::Existing(leaves[0][0])),
        None,
        style(1.0, 1.0),
    )];
    for index in 1..(MAX_DEPTH as usize - 3) {
        chain.push(insert(
            Some(NodeRef::Inserted(index - 1)),
            None,
            style(1.0, 1.0),
        ));
    }
    let chain_result = apply(&mut document, &chain);
    let deepest = chain_result.inserted_ids.last().unwrap().unwrap();
    let failure = document
        .stage_batch(
            document.document_revision(),
            &[Mutation::Move {
                target: NodeRef::Existing(panels[1]),
                parent: NodeRef::Existing(deepest),
                before: None,
            }],
            None,
        )
        .unwrap_err();
    assert_eq!(failure.error, RetainedError::DepthLimit);
    document.discard_staged();
    assert_eq!(document.snapshot().rects.len(), before.len() + chain.len());
    assert_eq!(document.snapshot().rects[0].id, root);
    let _ = before;
}

/// Deterministic xorshift generator; no clock and no external randomness.
fn next_random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn random_batches_compute_only_invalidated_nodes_or_children_of_computed_ones_and_emit_exact_diffs()
{
    let mut document = UiDocument::new().unwrap();
    let mut state = 0x243f_6a88_85a3_08d3u64;
    let root = only_id(&apply(
        &mut document,
        &[insert(None, None, style(4000.0, 4000.0))],
    ));
    let mut accepted = 0;
    let mut selective = 0;
    for step in 0..500 {
        let before: Vec<RetainedRect> = document.snapshot().rects.to_vec();
        let live: Vec<NodeId> = before.iter().map(|rect| rect.id).collect();
        let pick = |state: &mut u64| live[next_random(state) as usize % live.len()];
        let mut operations = Vec::new();
        for _ in 0..1 + next_random(&mut state) % 3 {
            let target = pick(&mut state);
            let operation = match next_random(&mut state) % 8 {
                0..=2 => insert(
                    Some(NodeRef::Existing(target)),
                    None,
                    Fixed {
                        direction: if next_random(&mut state).is_multiple_of(2) {
                            Direction::Row
                        } else {
                            Direction::Column
                        },
                        padding: (next_random(&mut state) % 2) as f64,
                        gap: (next_random(&mut state) % 3) as f64,
                        ..style(
                            2.0 + (next_random(&mut state) % 60) as f64,
                            2.0 + (next_random(&mut state) % 60) as f64,
                        )
                    },
                ),
                3 => patch(
                    target,
                    Patch {
                        rgba: Some(next_random(&mut state) as u32),
                        ..Patch::default()
                    }
                    .into(),
                ),
                4 => patch(
                    target,
                    Patch {
                        width: Some(2.0 + (next_random(&mut state) % 80) as f64),
                        gap: Some((next_random(&mut state) % 3) as f64),
                        ..Patch::default()
                    }
                    .into(),
                ),
                5 => patch(
                    target,
                    Patch {
                        padding: Some((next_random(&mut state) % 2) as f64),
                        direction: Some(Direction::Column),
                        ..Patch::default()
                    }
                    .into(),
                ),
                6 if target != root => Mutation::Move {
                    target: NodeRef::Existing(target),
                    parent: NodeRef::Existing(pick(&mut state)),
                    before: None,
                },
                _ if target != root => Mutation::RemoveSubtree {
                    target: NodeRef::Existing(target),
                },
                _ => continue,
            };
            operations.push(operation);
        }
        let Ok(result) = document.apply_batch(document.document_revision(), &operations) else {
            assert_eq!(document.snapshot().rects, before.as_slice(), "step {step}");
            continue;
        };
        accepted += 1;
        let after = document.snapshot().rects.to_vec();

        // Emitted updates are exactly the live nodes that are new or whose box or color changed.
        let mut changed = Vec::new();
        for rect in &after {
            let old = before.iter().find(|old| old.id == rect.id);
            if old.is_none_or(|old| old != rect) {
                changed.push(rect.id);
            }
        }
        assert_eq!(
            sorted(updated_ids(&document)),
            sorted(changed.clone()),
            "step {step}"
        );
        assert_eq!(
            result.scene_revision != 0 && document.last_scene_commands().is_empty(),
            before == after,
            "step {step}"
        );

        // A node's layout is computed only when the batch invalidated it, or when its parent was
        // computed (and laid it out under new constraints). Nothing else can miss the cache.
        let invalidated = |slot: u32| document.marks[slot as usize].invalidated == document.batch;
        let computed_slots: Vec<u32> = document.placed_log.iter().map(|id| id.slot).collect();
        for id in &document.placed_log {
            let parent = document.slots[id.slot as usize].node.unwrap().parent;
            assert!(
                invalidated(id.slot)
                    || parent.is_some_and(|parent| computed_slots.contains(&parent)),
                "step {step}: {id:?} was computed though neither it nor its parent was"
            );
        }
        if document.placed < after.len() / 2 {
            selective += 1;
        }
    }
    assert!(accepted > 150, "only {accepted} batches were accepted");
    assert!(
        selective > 100,
        "only {selective} batches computed less than half the tree"
    );
}

#[test]
#[should_panic(expected = "stateless layout")]
fn the_commit_verifier_detects_a_box_that_differs_from_the_stateless_layout() {
    let (mut document, _, _, leaves) = panel_document(1, 2);
    let slot = leaves[0][1].slot() as usize;
    for arena in [&mut document.slots, &mut document.shadow.0] {
        let node = arena[slot].node.as_mut().unwrap();
        node.rect = node.rect.map(|rect| Rect {
            x: rect.x + 0.5,
            ..rect
        });
    }
    document.verify_consistency();
}

// ---- Flexbox parity ----------------------------------------------------------------------------

/// The committed boxes in painter order, computed independently: the committed tree is rebuilt
/// as a stateless flex tree and laid out by `flex::compute_layout`, then made absolute.
fn stateless_boxes(document: &UiDocument) -> Vec<(NodeId, [u64; 4])> {
    let Some(root) = document.root else {
        return Vec::new();
    };
    let mut order = Vec::new();
    let mut tree_ids = vec![u32::MAX; document.slots.len()];
    let mut tree: Option<flex::FlexTree> = None;
    let mut current = Some(root);
    while let Some(slot) = current {
        let node = document.slots[slot as usize].node.unwrap();
        let id = match node.parent {
            None => {
                tree = Some(flex::FlexTree::new(document.styles[slot as usize].layout));
                flex::NodeId::ROOT
            }
            Some(parent) => tree
                .as_mut()
                .unwrap()
                .add(
                    flex::NodeId(tree_ids[parent as usize]),
                    document.styles[slot as usize].layout,
                )
                .unwrap(),
        };
        if super::replaced(&document.styles[slot as usize], &node) {
            tree.as_mut().unwrap().set_replaced(id).unwrap();
        }
        tree_ids[slot as usize] = id.0;
        order.push(slot);
        current = next_in_tree(&document.slots, root, slot).unwrap();
    }
    let layout =
        flex::compute_layout(&tree.unwrap(), Constraints::default(), None).expect("lays out");
    let mut absolute = vec![(0.0, 0.0); document.slots.len()];
    order
        .iter()
        .map(|&slot| {
            let node = document.slots[slot as usize].node.unwrap();
            let mut bounds = layout.node(flex::NodeId(tree_ids[slot as usize])).bounds;
            let boxes = document.boxes();
            let origin = boxes
                .parent(slot)
                .map_or((0.0, 0.0), |parent| absolute[parent as usize]);
            let (x, y) = if boxes.contents(slot) && node.parent.is_some() {
                bounds = flex::Rect::default();
                (0.0, 0.0)
            } else {
                (origin.0 + bounds.x, origin.1 + bounds.y)
            };
            absolute[slot as usize] = (x, y);
            let id = NodeId {
                epoch: document.epoch,
                slot,
                generation: document.slots[slot as usize].generation,
            };
            (id, [x, y, bounds.width, bounds.height].map(f64::to_bits))
        })
        .collect()
}

fn snapshot_boxes(document: &UiDocument) -> Vec<(NodeId, [u64; 4])> {
    document
        .snapshot()
        .rects
        .iter()
        .map(|rect| {
            (
                rect.id,
                [rect.x, rect.y, rect.width, rect.height].map(f64::to_bits),
            )
        })
        .collect()
}

#[test]
fn random_flexbox_batches_lay_out_bit_for_bit_like_the_stateless_engine() {
    use crate::flex::tests::{Seeded, random_style};
    let mut random = Seeded(0x5eed_f1e5);
    let mut document = UiDocument::new().unwrap();
    let root_style = Style {
        layout: flex::Style {
            width: flex::Length::Points(900.0),
            display: flex::Display::Flex,
            ..random_style(&mut random)
        },
        rgba: 1,
        content: None,
        ..Style::default()
    };
    let root = only_id(&apply(&mut document, &[insert(None, None, root_style)]));
    let (mut accepted, mut rejected, mut selective, mut eras) = (0, 0, 0, 0);
    for step in 0..400 {
        let live: Vec<NodeId> = document
            .snapshot()
            .rects
            .iter()
            .map(|rect| rect.id)
            .collect();
        let pick = |random: &mut Seeded| live[random.next(0, live.len() as u64) as usize];
        let mut operations = Vec::new();
        for _ in 0..random.next(1, 5) {
            let target = pick(&mut random);
            let operation = match random.next(0, 10) {
                0..=3 => {
                    let anchor =
                        (random.next(0, 3) == 0).then(|| NodeRef::Existing(pick(&mut random)));
                    insert(
                        Some(NodeRef::Existing(target)),
                        anchor,
                        Style {
                            layout: random_style(&mut random),
                            rgba: random.next(0, 1 << 32) as u32,
                            content: None,
                            ..Style::default()
                        },
                    )
                }
                4..=6 => Mutation::Patch {
                    target: NodeRef::Existing(target),
                    fields: StylePatch {
                        fields: random.next(0, 1 << 28) as u32 & fields::ALL,
                        semantics: 0,
                        extras: 0,
                        style: Style {
                            layout: random_style(&mut random),
                            rgba: random.next(0, 1 << 32) as u32,
                            content: None,
                            ..Style::default()
                        },
                    },
                },
                7 if target != root => Mutation::Move {
                    target: NodeRef::Existing(target),
                    parent: NodeRef::Existing(pick(&mut random)),
                    before: None,
                },
                8 if target != root => Mutation::RemoveSubtree {
                    target: NodeRef::Existing(target),
                },
                _ => Mutation::Patch {
                    target: NodeRef::Existing(root),
                    fields: StylePatch {
                        fields: fields::WIDTH,
                        semantics: 0,
                        extras: 0,
                        style: Style {
                            layout: flex::Style {
                                width: flex::Length::Points(400.0 + random.next(0, 600) as f64),
                                ..flex::Style::DEFAULT
                            },
                            rgba: 0,
                            content: None,
                            ..Style::default()
                        },
                    },
                },
            };
            operations.push(operation);
        }
        let before = snapshot_boxes(&document);
        let era = document.engine.era();
        match document.apply_batch(document.document_revision(), &operations) {
            Ok(_) => accepted += 1,
            Err(_) => {
                rejected += 1;
                assert_eq!(snapshot_boxes(&document), before, "step {step}");
                continue;
            }
        }
        assert_eq!(
            snapshot_boxes(&document),
            stateless_boxes(&document),
            "step {step}"
        );
        if document.placed < document.live_count() / 2 {
            selective += 1;
        }
        if document.engine.era() != era {
            eras += 1;
        }
    }
    assert!(accepted > 250, "only {accepted} batches were accepted");
    assert!(rejected > 10, "only {rejected} batches were rejected");
    assert!(
        selective > 100,
        "only {selective} batches computed less than half the tree"
    );
    assert!(eras > 0, "no era ended: the reset path was not exercised");
}

#[test]
fn every_shared_fixture_lays_out_in_the_document_whole_or_node_by_node() {
    for case in crate::flex::tests::fixture_cases() {
        let (expected, tolerance) = case.absolute_expected();
        let style = |index: usize| Style {
            layout: case.nodes[index].2,
            rgba: index as u32,
            content: None,
            ..Style::default()
        };
        // In one batch, with references to earlier inserts.
        let mut whole = UiDocument::new().unwrap();
        let operations: Vec<Mutation> = (0..case.nodes.len())
            .map(|index| {
                insert(
                    case.nodes[index].0.map(NodeRef::Inserted),
                    None,
                    style(index),
                )
            })
            .collect();
        apply(&mut whole, &operations);
        // One node per batch: every batch reuses what the previous ones cached.
        let mut incremental = UiDocument::new().unwrap();
        let mut ids: Vec<NodeId> = Vec::new();
        for index in 0..case.nodes.len() {
            let parent = case.nodes[index]
                .0
                .map(|parent| NodeRef::Existing(ids[parent]));
            ids.push(only_id(&apply(
                &mut incremental,
                &[insert(parent, None, style(index))],
            )));
        }
        for document in [&whole, &incremental] {
            let rects = document.snapshot().rects;
            assert_eq!(rects.len(), expected.len(), "{}", case.name);
            for (index, rect) in rects.iter().enumerate() {
                assert_eq!(rect.rgba, index as u32, "{}: painter order", case.name);
                let actual = [rect.x, rect.y, rect.width, rect.height];
                for axis in 0..4 {
                    assert!(
                        (actual[axis] - expected[index][axis]).abs() <= tolerance,
                        "{}/{}[{axis}]: expected {}, actual {}",
                        case.name,
                        case.nodes[index].1,
                        expected[index][axis],
                        actual[axis]
                    );
                }
            }
        }
    }
}

/// The layout cache's entries the shared fixtures leave, laid out whole and node by node: measured on main
/// 6ff451b. A lot that must change no layout and no cache (lot 0 of the break tokens, then any layout of a box in
/// no column) keeps them; a change of this number is a change of what the cache holds, to explain.
#[test]
fn the_shared_fixtures_leave_as_many_layout_cache_entries_as_on_main() {
    crate::retained::as_shipped();
    let mut total = 0usize;
    for case in crate::flex::tests::fixture_cases() {
        let style = |index: usize| Style {
            layout: case.nodes[index].2,
            ..Style::default()
        };
        let mut whole = UiDocument::new().unwrap();
        let operations: Vec<Mutation> = (0..case.nodes.len())
            .map(|index| insert(case.nodes[index].0.map(NodeRef::Inserted), None, style(index)))
            .collect();
        apply(&mut whole, &operations);
        let mut incremental = UiDocument::new().unwrap();
        let mut ids: Vec<NodeId> = Vec::new();
        for index in 0..case.nodes.len() {
            let parent = case.nodes[index].0.map(|parent| NodeRef::Existing(ids[parent]));
            ids.push(only_id(&apply(&mut incremental, &[insert(parent, None, style(index))])));
        }
        total += whole.engine.layout_entry_count() + incremental.engine.layout_entry_count();
    }
    println!("layout cache entries: {total}");
    assert_eq!(total, LAYOUT_ENTRIES_ON_MAIN);
}

/// `the_shared_fixtures_leave_as_many_layout_cache_entries_as_on_main`'s count on main 6ff451b (322), with the three
/// fixtures of 2026-12-12 (a column's automatic minimum height, a percentage basis in a column of automatic height, an
/// absolute box aligned on its static position): 12, 12 and 11 entries more. The 39 fixtures before them still leave 322.
/// The wrapped row in the short column adds 21 entries (whole and incremental), leaving the previous 357 unchanged.
/// 58 more since the pools of a page that changes are compacted: the entries its boxes still have were dropped with the era,
/// and are kept. 5 more since a page made box by box may hold more as it grows: its era goes on.
const LAYOUT_ENTRIES_ON_MAIN: usize = 441;

#[test]
fn a_slot_does_not_carry_its_style() {
    // Moving or re-placing a node copies its slot at commit; the style, the largest part of a node, sits
    // beside the arena and is copied only when it changes.
    let (slot, style) = (std::mem::size_of::<Slot>(), std::mem::size_of::<Style>());
    println!("slot {slot} bytes, style {style} bytes");
    assert!(
        slot < style,
        "a slot ({slot} bytes) is larger than a style ({style} bytes)"
    );
}

#[test]
#[cfg(not(feature = "taffy"))]
fn a_small_document_holds_little_memory() {
    // Six boxes, with a relayout: a whole chunk of every pool of the pass, and an era slack of 1,024 entries a pool,
    // made such a document hold 3 MB (hosts that make a document a page felt it in every page).
    let mut document = UiDocument::new().unwrap();
    document.verify_commits = false;
    let before = crate::test_alloc::allocated_bytes();
    let result = apply(
        &mut document,
        &[
            insert(None, None, style(400.0, 300.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(100.0, 30.0)),
            insert(Some(NodeRef::Inserted(1)), None, style(20.0, 10.0)),
            insert(Some(NodeRef::Inserted(1)), None, style(20.0, 10.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(50.0, 20.0)),
            insert(Some(NodeRef::Inserted(4)), None, style(10.0, 10.0)),
        ],
    );
    let leaf = result.inserted_ids[5].unwrap();
    for width in [12.0, 14.0, 16.0] {
        apply(
            &mut document,
            &[Mutation::Patch {
                target: NodeRef::Existing(leaf),
                fields: StylePatch {
                    fields: fields::WIDTH,
                    semantics: 0,
                    extras: 0,
                    style: style(width, 10.0).into(),
                },
            }],
        );
    }
    let used = crate::test_alloc::allocated_bytes() - before;
    assert!(
        used < 48 * 1024,
        "a document of six boxes allocated {used} bytes"
    );
}

/// Prints the sizes of the per-node structures (a memory audit; `cargo test -- --ignored --nocapture sizes`).
#[test]
#[ignore]
fn print_per_node_sizes() {
    use std::mem::size_of;
    println!(
        "Slot {} Node {} Style {} flex::Style {}",
        size_of::<Slot>(),
        size_of::<Node>(),
        size_of::<Style>(),
        size_of::<flex::Style>()
    );
    println!(
        "Marks {} RetainedRect {} Placement {}",
        size_of::<Marks>(),
        size_of::<RetainedRect>(),
        size_of::<Placement>()
    );
    println!(
        "Text {} Strut {} Corners {} Label {} GridText {} Role {}",
        size_of::<Option<Text>>(),
        size_of::<Option<Strut>>(),
        size_of::<Corners>(),
        size_of::<Option<Label>>(),
        size_of::<Option<GridText>>(),
        size_of::<Role>()
    );
    println!(
        "Length {} EdgeLengths {} Edges {} GridStyle {} TableStyle {} VerticalAlign {} JustifyAlign {}",
        size_of::<flex::Length>(),
        size_of::<flex::EdgeLengths>(),
        size_of::<flex::Edges>(),
        size_of::<flex::GridStyle>(),
        size_of::<flex::TableStyle>(),
        size_of::<flex::VerticalAlign>(),
        size_of::<flex::JustifyAlign>()
    );
    crate::flex::pass::print_sizes();
}

/// A document holds more nodes than the flat layout's `MAX_NODES` (a page of Wikipedia has some 30,000), up to
/// `MAX_DOCUMENT_NODES`.
#[test]
fn a_document_holds_more_nodes_than_the_flat_layout() {
    let mut document = UiDocument::new().unwrap();
    assert_eq!(
        document.reserve(MAX_DOCUMENT_NODES + 1),
        Err(RetainedError::NodeLimit)
    );
    apply(&mut document, &[insert(None, None, style(100.0, 100.0))]);
    let root = document.snapshot().rects[0].id;
    for _ in 0..3 {
        let operations =
            vec![insert(Some(NodeRef::Existing(root)), None, style(1.0, 1.0)); MAX_OPERATIONS];
        apply(&mut document, &operations);
    }
    assert_eq!(document.snapshot().rects.len(), 3 * MAX_OPERATIONS + 1);
    const { assert!(3 * MAX_OPERATIONS + 1 > MAX_NODES) };
}

/// A tree most of whose nodes are taken out gives back what it held for them: their styles leave the table, which
/// compacts, and the layout's era ends at the next layout, its pools trimmed to the tree as it is (offscreen dormancy
/// left 6,800 of 57,000 nodes and every store kept its room for 57,000). The boxes left are laid out as before.
#[test]
fn a_tree_that_shrank_gives_back_its_styles_and_layout_room() {
    use super::test_documents::sized;
    let mut document = UiDocument::new().unwrap();
    // (Enough that the layout's pools, grown and trimmed by whole chunks of 4,096, hold many chunks.)
    let count = 48_000usize;
    let root = Style { layout: flex::Style { direction: flex::FlexDirection::Column, ..sized(100.0, 100.0).layout }, ..sized(100.0, 100.0) };
    let mut ids = vec![only_id(&apply(&mut document, &[insert(None, None, root)]))];
    // (In batches within the core's count of operations.)
    for start in (0..count).step_by(MAX_OPERATIONS / 2) {
        let operations: Vec<Mutation> = (start..(start + MAX_OPERATIONS / 2).min(count))
            .map(|i| insert(Some(NodeRef::Existing(ids[0])), None, Style { rgba: i as u32 + 1, ..sized(10.0, 1.0) }))
            .collect();
        ids.extend(apply(&mut document, &operations).inserted_ids.iter().map(|id| id.unwrap()));
    }
    let report = |document: &UiDocument, name: &str| document.heap_report().iter().find(|(n, _)| *n == name).map_or(0, |(_, b)| *b);
    let (styles_before, records_before) = (report(&document, "styles"), report(&document, "records"));
    assert_eq!(document.distinct_styles(), (count + 1, count + 1));
    // All but one child in sixteen taken out.
    let removals: Vec<Mutation> = (1..=count).filter(|i| i % 16 != 0).map(|i| Mutation::RemoveSubtree { target: NodeRef::Existing(ids[i]) }).collect();
    for batch in removals.chunks(MAX_OPERATIONS / 2) {
        apply(&mut document, batch);
    }
    let kept = count / 16;
    let (live, distinct) = document.distinct_styles();
    assert_eq!(live, kept + 1);
    // The kept nodes' styles, the root's, and the default the slots taken out were given.
    assert_eq!(distinct, kept + 2);
    let styles_after = report(&document, "styles");
    assert!(styles_after * 4 < styles_before, "styles: {styles_after} bytes after, {styles_before} before");
    // The next layout (a patch) opens a new era on the small tree: the records' pool trimmed.
    apply(&mut document, &[Mutation::Patch { target: NodeRef::Existing(ids[16]), fields: Patch { rgba: Some(7), ..Patch::default() }.into() }]);
    let records_after = report(&document, "records");
    assert!(records_after * 2 < records_before, "records: {records_after} bytes after, {records_before} before");
    // The kept boxes, one under the other.
    let snapshot = document.snapshot();
    assert_eq!(snapshot.rects.len(), kept + 1);
    let rects: std::collections::HashMap<_, _> = snapshot.rects.iter().map(|r| (r.id, r)).collect();
    for (k, i) in (16..=count).step_by(16).enumerate() {
        let rect = rects.get(&ids[i]).expect("a kept node is laid out");
        assert_eq!(rect.y, k as f64, "node {i}");
    }
}

/// At rest, the records of the layouts before the committed one go, and the era goes on: what is laid out next is what
/// a document that never rested lays out, the boxes a change does not reach kept as they are.
#[test]
fn a_rest_takes_out_the_records_of_earlier_layouts_and_changes_no_later_one() {
    crate::retained::as_shipped();
    use super::test_documents::sized;
    let column = |w, h| Style { layout: flex::Style { direction: flex::FlexDirection::Column, ..sized(w, h).layout }, ..sized(w, h) };
    let build = |rested: bool| {
        let mut document = UiDocument::new().unwrap();
        let mut operations = vec![insert(None, None, column(400.0, 4000.0))];
        for row in 0..300u32 {
            let at = operations.len();
            operations.push(insert(Some(NodeRef::Inserted(0)), None, column(200.0, 40.0)));
            for cell in 0..4u32 {
                operations.push(insert(Some(NodeRef::Inserted(at)), None, Style { rgba: row * 4 + cell + 1, ..sized(20.0, 9.0) }));
            }
        }
        let ids: Vec<_> = apply(&mut document, &operations).inserted_ids.iter().map(|id| id.unwrap()).collect();
        let used = |document: &UiDocument| document.heap_report().iter().find(|(n, _)| n.trim() == "records used").map_or(0, |(_, b)| *b);
        let mut summaries = Vec::new();
        for turn in 0..12usize {
            // A cell's size changes, its row's and the root's layouts with it.
            let cell = ids[1 + 5 * (turn * 23 % 300) + 1 + turn % 4];
            let batch = apply(&mut document, &[Mutation::Patch { target: NodeRef::Existing(cell), fields: Patch { height: Some(5.0 + turn as f64), ..Patch::default() }.into() }]);
            summaries.push((batch.document_revision, batch.scene_revision, document.commands.len()));
            if rested && turn % 3 == 1 {
                let before = used(&document);
                document.trim_idle();
                assert!(used(&document) < before, "turn {turn}: {} bytes of records after, {before} before", used(&document));
                let once = used(&document);
                document.trim_idle();
                assert_eq!(used(&document), once, "nothing more to take out");
            }
        }
        (summaries, document.snapshot().rects.iter().map(|r| (r.x, r.y, r.width, r.height, r.rgba)).collect::<Vec<_>>())
    };
    let (rested, plain) = (build(true), build(false));
    assert_eq!(rested.0, plain.0, "the batches change the same boxes");
    assert_eq!(rested.1, plain.1);
}

/// A change of the page as the host sends it: subtrees taken out, others put in, then what is patched. `held`: the
/// layout of the first batches left to the last one.
fn changed_in_batches(held: bool, last: bool) -> (UiDocument, Vec<usize>) {
    let mut document = UiDocument::new().unwrap();
    let mut operations = vec![insert(None, None, style(100.0, 400.0))];
    for _ in 0..4 {
        operations.push(insert(Some(NodeRef::Inserted(0)), None, style(20.0, 30.0)));
    }
    let made = apply(&mut document, &operations);
    let id = |index: usize| NodeRef::Existing(made.inserted_ids[index].unwrap());
    let mut placed = Vec::new();
    document.hold_layout(held);
    apply(&mut document, &[Mutation::RemoveSubtree { target: id(1) }, Mutation::RemoveSubtree { target: id(3) }]);
    placed.push(document.placed);
    apply(
        &mut document,
        &[
            insert(Some(id(0)), Some(id(4)), style(10.0, 50.0)),
            insert(Some(NodeRef::Inserted(0)), None, style(4.0, 7.0)),
            insert(Some(id(2)), None, style(6.0, 8.0)),
        ],
    );
    placed.push(document.placed);
    document.hold_layout(false);
    if last {
        apply(&mut document, &[Mutation::Patch { target: id(2), fields: Patch { height: Some(60.0), ..Patch::default() }.into() }]);
    } else {
        apply(&mut document, &[]);
    }
    placed.push(document.placed);
    (document, placed)
}

#[test]
fn held_batches_are_laid_out_once_by_the_next_that_is_not() {
    for last in [true, false] {
        let (each, _) = changed_in_batches(false, last);
        let (once, placed) = changed_in_batches(true, last);
        assert_eq!((placed[0], placed[1]), (0, 0), "nothing placed by the held batches");
        assert!(placed[2] > 0, "placed by the last one");
        let (each, once) = (each.snapshot().rects.to_vec(), once.snapshot().rects.to_vec());
        assert_eq!(each.len(), once.len());
        for (a, b) in each.iter().zip(&once) {
            assert_eq!((a.x, a.y, a.width, a.height), (b.x, b.y, b.width, b.height));
        }
    }
}

#[test]
fn a_batch_refused_after_held_ones_leaves_their_layout_owed() {
    let (mut document, _) = changed_in_batches(false, false);
    assert_eq!(document.snapshot().rects.len(), 6);
    let root = document.snapshot().rects[0].id;
    document.hold_layout(true);
    apply(&mut document, &[insert(Some(NodeRef::Existing(root)), None, style(5.0, 5.0))]);
    document.hold_layout(false);
    let revision = document.document_revision();
    assert!(document.apply_batch(revision, &[insert(Some(NodeRef::Inserted(7)), None, style(5.0, 5.0))]).is_err());
    assert_eq!(document.document_revision(), revision);
    apply(&mut document, &[]);
    assert_eq!(document.document_revision(), revision + 1);
    // (Its root, the two boxes kept, the three put in, and the held one.)
    assert_eq!(document.snapshot().rects.len(), 7);
    // (Nothing owed any more: an empty batch changes nothing.)
    apply(&mut document, &[]);
    assert_eq!(document.document_revision(), revision + 1);
}
