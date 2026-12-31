use crate::text::{LineBreak, TabSize};
use std::ptr::{null, null_mut};

use super::*;
use crate::layout::{MAX_COORDINATE, MAX_NODES};
use crate::test_alloc::allocations;

const ROOT_STYLE: (f64, f64) = (2000.0, 200.0);
/// The fixed-box directions of document ABI 1, still used to describe test boxes (`fixed_raw`).
const ROW: u32 = 0;
const COLUMN: u32 = 1;
const FIELD_ALL: u32 = fields::ALL;
const FIELD_RGBA: u32 = fields::RGBA;
const FIELD_WIDTH: u32 = fields::WIDTH;

fn existing(id: RawNodeId) -> RawNodeRef {
    RawNodeRef {
        kind: REF_EXISTING,
        operation: 0,
        id,
    }
}

fn inserted_ref(operation: u32) -> RawNodeRef {
    RawNodeRef {
        kind: REF_INSERTED,
        operation,
        id: RawNodeId::default(),
    }
}

fn insert_op(
    parent: RawNodeRef,
    width: f64,
    height: f64,
    direction: u32,
    rgba: u32,
) -> RawOperation {
    RawOperation {
        kind: OP_INSERT,
        fields: FIELD_ALL,
        semantics: semantic_fields::ALL,
        parent,
        style: fixed_raw(width, height, 0.0, 0.0, direction == COLUMN, rgba),
        ..RawOperation::default()
    }
}

fn color_op(target: RawNodeRef, rgba: u32) -> RawOperation {
    RawOperation {
        kind: OP_PATCH,
        fields: FIELD_RGBA,
        target,
        style: RawStyle {
            rgba,
            ..RawStyle::default()
        },
        ..RawOperation::default()
    }
}

fn width_op(target: RawNodeRef, width: f64) -> RawOperation {
    RawOperation {
        kind: OP_PATCH,
        fields: FIELD_WIDTH,
        target,
        style: RawStyle {
            width: RawLength {
                unit: LENGTH_POINTS,
                reserved: 0,
                value: width,
            },
            ..RawStyle::default()
        },
        ..RawOperation::default()
    }
}

fn move_op(target: RawNodeRef, parent: RawNodeRef, before: RawNodeRef) -> RawOperation {
    RawOperation {
        kind: OP_MOVE,
        target,
        parent,
        before,
        ..RawOperation::default()
    }
}

fn remove_op(target: RawNodeRef) -> RawOperation {
    RawOperation {
        kind: OP_REMOVE_SUBTREE,
        target,
        ..RawOperation::default()
    }
}

/// A renderer-side display list that only replays commands; it knows no UI rule.
#[derive(Default)]
struct Mirror {
    items: Vec<(RawNodeId, Option<RawSceneItem>)>,
}

impl Mirror {
    fn position(&self, id: RawNodeId) -> usize {
        self.items
            .iter()
            .position(|(item, _)| *item == id)
            .expect("command names a node the display list holds")
    }

    fn after(&self, after: RawNodeId) -> usize {
        if after == RawNodeId::default() {
            0
        } else {
            self.position(after) + 1
        }
    }

    fn replay(&mut self, commands: &[RawSceneCommand]) {
        for command in commands {
            match command.kind {
                SCENE_INSERT => {
                    let index = self.after(command.after);
                    self.items.insert(index, (command.node, None));
                }
                SCENE_REMOVE => {
                    let first = self.position(command.node);
                    let last = self.position(command.last);
                    assert!(first <= last);
                    self.items.drain(first..=last);
                }
                SCENE_MOVE => {
                    let first = self.position(command.node);
                    let last = self.position(command.last);
                    assert!(first <= last);
                    let run: Vec<_> = self.items.drain(first..=last).collect();
                    let index = self.after(command.after);
                    self.items.splice(index..index, run);
                }
                SCENE_UPDATE => {
                    let index = self.position(command.node);
                    self.items[index].1 = Some(RawSceneItem {
                        id: command.node,
                        x: command.x,
                        y: command.y,
                        width: command.width,
                        height: command.height,
                        rgba: command.rgba,
                        flags: 0,
                    });
                }
                kind => panic!("unknown scene command {kind}"),
            }
        }
    }

    fn assert_matches(&self, scene: &[RawSceneItem]) {
        let replayed: Vec<RawSceneItem> = self
            .items
            .iter()
            .map(|(_, item)| item.expect("every live node received its box"))
            .collect();
        assert_eq!(replayed.len(), scene.len());
        for (left, right) in replayed.iter().zip(scene) {
            assert_eq!(left.id, right.id);
            assert_eq!(left.x.to_bits(), right.x.to_bits());
            assert_eq!(left.y.to_bits(), right.y.to_bits());
            assert_eq!(left.width.to_bits(), right.width.to_bits());
            assert_eq!(left.height.to_bits(), right.height.to_bits());
            assert_eq!(left.rgba, right.rgba);
        }
    }
}

struct Doc {
    handle: *mut UiDocumentHandle,
    inserted: Vec<RawNodeId>,
    commands: Vec<RawSceneCommand>,
    items: Vec<RawSceneItem>,
    mirror: Mirror,
}

impl Doc {
    fn new(reserve: u32) -> Self {
        let mut handle = null_mut();
        // SAFETY: live writable slot.
        assert_eq!(
            unsafe { lf_ui_document_create(DOCUMENT_ABI_VERSION, reserve, &mut handle) },
            OK
        );
        assert!(!handle.is_null());
        Self {
            handle,
            inserted: vec![RawNodeId::default(); MAX_OPERATIONS],
            commands: vec![RawSceneCommand::default(); MAX_OPERATIONS + MAX_NODES],
            items: vec![RawSceneItem::default(); MAX_NODES],
            mirror: Mirror::default(),
        }
    }

    fn apply_at(&mut self, revision: u64, operations: &[RawOperation]) -> (u32, RawBatchResult) {
        let mut result = RawBatchResult::default();
        // SAFETY: all buffers are live, distinct allocations, used only by this call.
        let status = unsafe {
            lf_ui_document_apply(
                self.handle,
                revision,
                operations.as_ptr(),
                operations.len() as u32,
                std::ptr::null(),
                0,
                self.inserted.as_mut_ptr(),
                self.inserted.len() as u32,
                self.commands.as_mut_ptr(),
                self.commands.len() as u32,
                None,
                null_mut(),
                &mut result,
            )
        };
        if status == OK {
            let commands = &self.commands[..result.command_count as usize];
            self.mirror.replay(commands);
        }
        (status, result)
    }

    fn apply(&mut self, operations: &[RawOperation]) -> (u32, RawBatchResult) {
        let revision = self.info().document_revision;
        self.apply_at(revision, operations)
    }

    fn apply_ok(&mut self, operations: &[RawOperation]) -> RawBatchResult {
        let (status, result) = self.apply(operations);
        assert_eq!(status, OK, "{result:?}");
        result
    }

    fn info(&mut self) -> RawSceneInfo {
        self.read_scene_into().1
    }

    fn read_scene_into(&mut self) -> (u32, RawSceneInfo) {
        let mut info = RawSceneInfo::default();
        // SAFETY: live, distinct buffers used only by this call.
        let status = unsafe {
            lf_ui_document_read_scene(
                self.handle,
                self.items.as_mut_ptr(),
                self.items.len() as u32,
                &mut info,
            )
        };
        (status, info)
    }

    fn scene(&mut self) -> Vec<RawSceneItem> {
        let (status, info) = self.read_scene_into();
        assert_eq!(status, OK);
        self.items[..info.item_count as usize].to_vec()
    }

    fn assert_mirror(&mut self) {
        let scene = self.scene();
        self.mirror.assert_matches(&scene);
    }
}

impl Drop for Doc {
    fn drop(&mut self) {
        // SAFETY: created by this test and destroyed exactly once.
        unsafe { lf_ui_document_destroy(self.handle) };
    }
}

/// Root row with `panels` columns of `leaves` leaves each; returns (root, panels, leaves by panel).
fn build_panels(
    doc: &mut Doc,
    panels: usize,
    leaves: usize,
) -> (RawNodeId, Vec<RawNodeId>, Vec<Vec<RawNodeId>>) {
    let mut operations = vec![insert_op(
        RawNodeRef::default(),
        ROOT_STYLE.0,
        ROOT_STYLE.1,
        ROW,
        0x0000_00ff,
    )];
    for panel in 0..panels {
        let panel_op = operations.len() as u32;
        operations.push(insert_op(
            inserted_ref(0),
            100.0,
            150.0,
            COLUMN,
            0x1000_0000 + panel as u32,
        ));
        for leaf in 0..leaves {
            operations.push(insert_op(
                inserted_ref(panel_op),
                10.0,
                1.0,
                ROW,
                leaf as u32,
            ));
        }
    }
    let result = doc.apply_ok(&operations);
    assert_eq!(result.inserted_count as usize, operations.len());
    let ids = doc.inserted[..operations.len()].to_vec();
    let root = ids[0];
    let mut panel_ids = Vec::new();
    let mut leaf_ids = Vec::new();
    let mut index = 1;
    for _ in 0..panels {
        panel_ids.push(ids[index]);
        leaf_ids.push(ids[index + 1..index + 1 + leaves].to_vec());
        index += 1 + leaves;
    }
    (root, panel_ids, leaf_ids)
}

#[test]
fn create_checks_the_abi_version_and_arguments_without_writing_on_error() {
    let mut handle = 0x10usize as *mut UiDocumentHandle;
    // SAFETY: live writable slot; errors must not write it.
    unsafe {
        assert_eq!(
            lf_ui_document_create(DOCUMENT_ABI_VERSION + 1, 0, &mut handle),
            ABI_MISMATCH
        );
        assert_eq!(lf_ui_document_create(0, 0, &mut handle), ABI_MISMATCH);
        assert_eq!(
            lf_ui_document_create(
                DOCUMENT_ABI_VERSION,
                MAX_DOCUMENT_NODES as u32 + 1,
                &mut handle
            ),
            INVALID_COUNT
        );
        assert_eq!(
            lf_ui_document_create(DOCUMENT_ABI_VERSION, 0, null_mut()),
            INVALID_ARGUMENT
        );
    }
    assert_eq!(handle.addr(), 0x10);
    assert_eq!(lf_ui_document_abi_version(), 52);
    // The earlier document ABIs (1: fixed boxes; 2: flexbox without measured leaves; 3: no paint or text, records
    // 80 bytes shorter; 4: pointer events without paths; 5: no semantic block, records 32 bytes shorter) are refused
    // explicitly, never misread as version 9; 6 had the label range reserved, 7 every box a containing block, 8
    // styles 8 bytes shorter, 9 reserved words where the justification is, 10 styles 16 bytes shorter and a line
    // height of 0 for normal, 11 styles 8 bytes shorter and tree-order painting, 12 no line boxes (a container's text
    // fields had to be zero), 13 styles 8 bytes shorter, 14 styles 40 bytes shorter, 15 styles 112 bytes shorter, 16 styles 16 bytes shorter, 17 no scrolling, 18 no
    // fixed position, 19 and 20 styles 8 and 16 bytes shorter, 21 no `display: contents`, 22 no size keywords, 23 no `align: normal`, 24 no
    // `writing-mode` (its word reserved), 25 no layout reads, 26 no
    // `direction` (its word reserved), 27 no `last baseline`, 28 styles 40 bytes shorter, 29 no `position:
    // sticky`, 30 no subgrids, 31 no line clamp, 32 no balanced flex lines, 33 no font removal, 34 no
    // replaced elements, 35 no justified baselines, 36 styles 80 bytes shorter (no transforms), 37 styles 24 bytes
    // shorter, 38 styles 8 bytes shorter, 39 no font size of 0, 40 no `calc()` lengths, 41 no MathML (operations 64 bytes shorter), 42 the identity
    // transformation none and no outlines, 43 operations 32 bytes shorter (no columns), 44 styles 8 bytes shorter (no
    // `orphans`, `widows` or baseline flags), 45 boxes 32 bytes shorter (no drawn box), 46 the core's lot of 45 before its audit's
    // follow-ups, 47 no text-align-last, overflow-y or the lot of fields of 48, 48 no compressible form controls, 49 columns records 8 bytes
    // shorter (lot 49: column-height, scrollbar-gutter, overflow-clip-margin, text ABI 3), 50 no `min()`, `max()` nor
    // `clamp()` lengths.
    for refused in [
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
        26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49,
        50,
    ] {
        // SAFETY: live writable slot; the error must not write it.
        assert_eq!(
            unsafe { lf_ui_document_create(refused, 0, &mut handle) },
            ABI_MISMATCH
        );
    }
    assert_eq!(handle.addr(), 0x10);
    // SAFETY: null destroy is documented as harmless.
    unsafe { lf_ui_document_destroy(null_mut()) };
}

#[test]
fn idle_trim_releases_operation_storage_and_preserves_the_next_edit() {
    let mut doc = Doc::new(0);
    let mut ops = vec![insert_op(RawNodeRef::default(), 2000.0, 40.0, ROW, 0)];
    for _ in 0..192 {
        ops.push(insert_op(inserted_ref(0), 4.0, 6.0, ROW, 1));
    }
    let initial = doc.apply_ok(&ops);
    let child = doc.inserted[1];
    // SAFETY: this test owns the handle and no call or callback is in progress.
    let handle = unsafe { &mut *doc.handle };
    assert!(handle.state_mut().operations.capacity() >= ops.len());
    handle.trim_idle();
    assert!(handle.state_mut().operations.capacity() <= 64);
    assert_eq!(doc.info().scene_revision, initial.scene_revision);
    let updated = doc.apply_ok(&[color_op(existing(child), 0x1122_3344)]);
    assert_eq!(updated.document_revision, initial.document_revision + 1);
}

#[test]
fn builds_a_tree_and_emits_ordered_structural_commands_then_updates() {
    let mut doc = Doc::new(0);
    let result = doc.apply_ok(&[
        insert_op(RawNodeRef::default(), 40.0, 30.0, ROW, 0x1122_3344),
        insert_op(inserted_ref(0), 8.0, 10.0, COLUMN, 0x5566_7788),
        insert_op(inserted_ref(0), 4.0, 6.0, ROW, 0x99aa_bbcc),
    ]);
    assert_eq!(result.document_revision, 1);
    assert_eq!(result.scene_revision, 1);
    assert_eq!(result.inserted_count, 3);
    assert_eq!(result.command_count, 6);
    assert_eq!(result.error_operation, NO_OPERATION);
    assert_eq!(result.placed_count, 3);
    let [root, first, second] = [doc.inserted[0], doc.inserted[1], doc.inserted[2]];
    assert_ne!(root.document, 0);
    let kinds: Vec<u32> = doc.commands[..6].iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        [
            SCENE_INSERT,
            SCENE_INSERT,
            SCENE_INSERT,
            SCENE_UPDATE,
            SCENE_UPDATE,
            SCENE_UPDATE
        ]
    );
    assert_eq!(doc.commands[0].after, RawNodeId::default());
    assert_eq!(doc.commands[1].after, root);
    assert_eq!(doc.commands[2].after, first);
    assert_eq!(doc.commands[5].node, second);
    assert_eq!((doc.commands[5].x, doc.commands[5].y), (8.0, 0.0));
    doc.assert_mirror();

    // A color patch re-emits exactly one node; the scene revision advances, nothing is placed anew.
    let result = doc.apply_ok(&[color_op(existing(first), 0xffff_ffff)]);
    assert_eq!(result.command_count, 1);
    assert_eq!(doc.commands[0].kind, SCENE_UPDATE);
    assert_eq!(doc.commands[0].node, first);
    assert_eq!(doc.commands[0].rgba, 0xffff_ffff);
    assert_eq!(result.scene_revision, 2);
    doc.assert_mirror();

    // Swapping siblings is a run move; both boxes change.
    let result = doc.apply_ok(&[move_op(existing(second), existing(root), existing(first))]);
    assert_eq!(doc.commands[0].kind, SCENE_MOVE);
    assert_eq!(doc.commands[0].node, second);
    assert_eq!(doc.commands[0].last, second);
    assert_eq!(doc.commands[0].after, root);
    assert_eq!(result.command_count, 3);
    doc.assert_mirror();

    // A no-op patch writes nothing and advances nothing.
    let before = doc.info();
    let result = doc.apply_ok(&[color_op(existing(first), 0xffff_ffff)]);
    assert_eq!(result.command_count, 0);
    assert_eq!(result.document_revision, before.document_revision);
    assert_eq!(result.scene_revision, before.scene_revision);

    // Removing the root removes its whole run.
    let result = doc.apply_ok(&[remove_op(existing(root))]);
    assert_eq!(result.command_count, 1);
    assert_eq!(doc.commands[0].kind, SCENE_REMOVE);
    assert_eq!(doc.commands[0].node, root);
    assert_eq!(doc.commands[0].last, first);
    doc.assert_mirror();
    assert!(doc.scene().is_empty());
}

#[test]
fn malformed_operations_are_rejected_with_their_index_and_change_nothing() {
    let mut doc = Doc::new(0);
    let root = {
        doc.apply_ok(&[insert_op(RawNodeRef::default(), 40.0, 30.0, ROW, 1)]);
        doc.inserted[0]
    };
    let valid = color_op(existing(root), 2);
    let child = insert_op(existing(root), 1.0, 1.0, ROW, 0);
    let length = |unit: u32, reserved: u32, value: f64| RawLength {
        unit,
        reserved,
        value,
    };
    // A full style whose every field is valid except the one a case breaks.
    let with_style = |style: RawStyle| RawOperation { style, ..child };
    // A text leaf (its font and string are checked after decoding).
    let text_leaf = RawStyle {
        content_kind: CONTENT_TEXT,
        font: 1,
        font_size: 16.0,
        ..child.style
    };
    let cases = vec![
        // Operation kinds, masks and references.
        RawOperation { kind: 0, ..valid },
        RawOperation { kind: 9, ..valid },
        RawOperation {
            fields: FIELD_ALL - 1,
            ..child
        },
        RawOperation {
            target: existing(root),
            ..child
        },
        RawOperation {
            fields: 1 << 28,
            ..valid
        },
        RawOperation {
            parent: existing(root),
            ..valid
        },
        RawOperation {
            target: RawNodeRef::default(),
            ..valid
        },
        RawOperation {
            target: RawNodeRef {
                kind: 3,
                ..existing(root)
            },
            ..valid
        },
        RawOperation {
            target: RawNodeRef {
                operation: 1,
                ..existing(root)
            },
            ..valid
        },
        RawOperation {
            target: existing(RawNodeId {
                generation: 0,
                ..root
            }),
            ..valid
        },
        RawOperation {
            target: existing(RawNodeId {
                document: 0,
                ..root
            }),
            ..valid
        },
        RawOperation {
            target: RawNodeRef {
                id: root,
                ..inserted_ref(0)
            },
            ..valid
        },
        RawOperation {
            parent: RawNodeRef {
                operation: 1,
                ..RawNodeRef::default()
            },
            ..child
        },
        RawOperation {
            parent: existing(root),
            ..remove_op(existing(root))
        },
        RawOperation {
            fields: FIELD_RGBA,
            ..move_op(existing(root), existing(root), RawNodeRef::default())
        },
        move_op(existing(root), RawNodeRef::default(), RawNodeRef::default()),
        // A MOVE or REMOVE carries no style: any nonzero style field is malformed.
        RawOperation {
            style: RawStyle {
                rgba: 1,
                ..RawStyle::default()
            },
            ..remove_op(existing(root))
        },
        RawOperation {
            style: RawStyle {
                grow: -0.0,
                ..RawStyle::default()
            },
            ..move_op(existing(root), existing(root), RawNodeRef::default())
        },
        // A PATCH: fields outside its mask must be zero (-0.0 is not zero).
        RawOperation {
            style: RawStyle {
                width: length(LENGTH_POINTS, 0, 1.0),
                ..valid.style
            },
            ..valid
        },
        RawOperation {
            style: RawStyle {
                shrink: -0.0,
                ..valid.style
            },
            ..valid
        },
        RawOperation {
            style: RawStyle {
                aspect_ratio: 2.0,
                ..valid.style
            },
            ..valid
        },
        RawOperation {
            style: RawStyle {
                direction: 1,
                ..valid.style
            },
            ..valid
        },
        RawOperation {
            style: RawStyle {
                margin: RawEdgeLengths {
                    top: length(LENGTH_AUTO, 0, 0.0),
                    bottom: length(0, 1, 0.0),
                    ..RawEdgeLengths::default()
                },
                ..valid.style
            },
            ..valid
        },
        // Unknown enumeration tags, one per enumeration.
        with_style(RawStyle {
            display: 22,
            ..child.style
        }),
        with_style(RawStyle {
            direction: 4,
            ..child.style
        }),
        with_style(RawStyle {
            wrap: 5,
            ..child.style
        }),
        with_style(RawStyle {
            justify_content: 9,
            ..child.style
        }),
        with_style(RawStyle {
            align_items: 8,
            ..child.style
        }),
        with_style(RawStyle {
            align_self: u32::MAX,
            ..child.style
        }),
        with_style(RawStyle {
            align_content: 9,
            ..child.style
        }),
        with_style(RawStyle {
            position: 5,
            ..child.style
        }),
        with_style(RawStyle {
            overflow: 5,
            ..child.style
        }),
        with_style(RawStyle {
            box_sizing: 2,
            ..child.style
        }),
        // An unknown z-index kind, an auto z-index with a value.
        with_style(RawStyle {
            z_index_kind: 2,
            ..child.style
        }),
        with_style(RawStyle {
            z_index: 3,
            ..child.style
        }),
        // A text range on a box that is not a text leaf; a container's (its strut's) unknown white space, alignment
        // or line height unit; and the reserved word.
        with_style(RawStyle {
            text_length: 1,
            ..child.style
        }),
        with_style(RawStyle {
            white_space: 6,
            ..child.style
        }),
        with_style(RawStyle {
            text_align: 4,
            ..child.style
        }),
        with_style(RawStyle {
            line_height_unit: 3,
            ..child.style
        }),
        // An unknown vertical alignment, and a keyword with a value.
        with_style(RawStyle {
            vertical_align: 10,
            ..child.style
        }),
        with_style(RawStyle {
            vertical_align: 5,
            vertical_align_value: 1.0,
            ..child.style
        }),
        // A text leaf's unknown white space, alignment or line height unit, and a normal line height with a value.
        with_style(RawStyle {
            white_space: 6,
            ..text_leaf
        }),
        with_style(RawStyle {
            text_align: 4,
            ..text_leaf
        }),
        with_style(RawStyle {
            line_height_unit: 3,
            ..text_leaf
        }),
        with_style(RawStyle {
            line_height_unit: 0,
            line_height: 1.0,
            ..text_leaf
        }),
        with_style(RawStyle {
            vertical_align: 0,
            vertical_align_value: -0.0,
            ..text_leaf
        }),
        // Lengths: an unknown unit, a nonzero reserved field, an auto length with a value.
        with_style(RawStyle {
            width: length(3, 0, 1.0),
            ..child.style
        }),
        with_style(RawStyle {
            basis: length(LENGTH_PERCENT, 7, 10.0),
            ..child.style
        }),
        with_style(RawStyle {
            min_height: length(LENGTH_AUTO, 0, 1.0),
            ..child.style
        }),
        with_style(RawStyle {
            padding: RawEdgeLengths {
                right: length(LENGTH_AUTO, 0, -0.0),
                ..child.style.padding
            },
            ..child.style
        }),
        with_style(RawStyle {
            inset: RawEdgeLengths {
                left: length(LENGTH_POINTS, 1, 0.0),
                ..child.style.inset
            },
            ..child.style
        }),
    ];

    let before = doc.scene();
    let info = doc.info();
    for (index, malformed) in cases.into_iter().enumerate() {
        let (status, result) = doc.apply(&[valid, valid, malformed]);
        assert_eq!(status, MALFORMED_OPERATION, "case {index}");
        assert_eq!(result.error_operation, 2, "case {index}");
        assert_eq!(result.document_revision, info.document_revision);
        assert_eq!(result.inserted_count, 0);
        assert_eq!(result.command_count, 0);
    }
    assert_eq!(doc.scene(), before);
    assert_eq!(doc.info(), info);
}

#[test]
fn well_formed_values_l5_refuses_are_invalid_styles_that_name_the_node() {
    let mut doc = Doc::new(0);
    let (_, _, leaves) = build_panels(&mut doc, 1, 2);
    let leaf = leaves[0][1];
    let info = doc.info();
    let before = doc.scene();
    let full = |style: RawStyle| RawOperation {
        kind: OP_PATCH,
        fields: FIELD_ALL,
        semantics: semantic_fields::ALL,
        target: existing(leaf),
        style,
        ..RawOperation::default()
    };
    let base = fixed_raw(10.0, 1.0, 0.0, 0.0, false, 3);
    let points = |value: f64| RawLength {
        unit: LENGTH_POINTS,
        reserved: 0,
        value,
    };
    let cases = [
        RawStyle {
            width: points(-1.0),
            ..base
        },
        RawStyle {
            height: points(f64::INFINITY),
            ..base
        },
        RawStyle {
            max_width: RawLength {
                unit: LENGTH_PERCENT,
                reserved: 0,
                value: -5.0,
            },
            ..base
        },
        RawStyle {
            grow: f64::NAN,
            ..base
        },
        RawStyle {
            shrink: -1.0,
            ..base
        },
        RawStyle {
            aspect_ratio: -0.0,
            ..base
        },
        RawStyle {
            aspect_ratio: f64::INFINITY,
            ..base
        },
        RawStyle {
            border: RawEdges {
                top: -1.0,
                ..base.border
            },
            ..base
        },
        RawStyle {
            margin: RawEdgeLengths {
                left: points(f64::NAN),
                ..base.margin
            },
            ..base
        },
        // `align-items: auto` is a known tag but not a valid value, as in L5.
        RawStyle {
            align_items: 0,
            ..base
        },
    ];
    for (index, style) in cases.into_iter().enumerate() {
        let (status, result) = doc.apply(&[color_op(existing(leaf), 7), full(style)]);
        assert_eq!(status, INVALID_STYLE, "case {index}");
        assert_eq!(result.error_node, leaf, "case {index}");
        assert_eq!(result.error_operation, NO_OPERATION, "case {index}");
    }
    // Negative margins and insets, zero sizes and percentages are valid CSS.
    let accepted = RawStyle {
        width: points(0.0),
        margin: RawEdgeLengths {
            left: points(-3.0),
            ..base.margin
        },
        inset: RawEdgeLengths {
            top: points(-2.0),
            ..base.inset
        },
        min_width: RawLength {
            unit: LENGTH_PERCENT,
            reserved: 0,
            value: 50.0,
        },
        ..base
    };
    assert_eq!(doc.apply(&[full(accepted)]).0, OK);
    assert_ne!(doc.scene(), before);
    let _ = info;
}

#[test]
fn every_decoded_style_round_trips_through_the_raw_record() {
    let mut random = Random(0x0dd_ba11);
    for _ in 0..500 {
        let mut style = Style::default();
        let layout = &mut style.layout;
        let length = |random: &mut Random| match random.below(3) {
            0 => Length::Auto,
            1 => Length::Points(random.below(500) as f64 - 100.0),
            _ => Length::Percent(random.below(200) as f64 / 2.0),
        };
        let edges = |random: &mut Random| EdgeLengths {
            left: length(random),
            top: length(random),
            right: length(random),
            bottom: length(random),
        };
        layout.display = [Display::Flex, Display::Block, Display::None][random.below(3)];
        layout.direction = [
            FlexDirection::Row,
            FlexDirection::RowReverse,
            FlexDirection::Column,
            FlexDirection::ColumnReverse,
        ][random.below(4)];
        layout.wrap = [FlexWrap::NoWrap, FlexWrap::Wrap, FlexWrap::WrapReverse][random.below(3)];
        layout.align_self = [Align::Auto, Align::Center, Align::Baseline][random.below(3)];
        layout.align_content = [AlignContent::SpaceEvenly, AlignContent::Stretch][random.below(2)];
        layout.overflow = [
            Overflow::Clip,
            Overflow::Auto,
            Overflow::Visible,
            Overflow::Scroll,
        ][random.below(4)];
        layout.scrollbar_width = [0.0, 15.0, 8.5][random.below(3)];
        layout.justify_self = JustifyAlign {
            value: [Justify::Auto, Justify::Center, Justify::End][random.below(3)],
            safe: random.below(2) == 0,
        };
        layout.justify_items = JustifyAlign {
            value: [Justify::Auto, Justify::Start, Justify::Stretch][random.below(3)],
            safe: false,
        };
        layout.position =
            [Position::Relative, Position::Absolute, Position::Static][random.below(3)];
        layout.order = random.below(7) as i32 - 3;
        layout.grow = random.below(4) as f64 / 2.0;
        layout.aspect_ratio = (random.below(2) == 0).then(|| 0.5 + random.below(4) as f64);
        layout.basis = length(&mut random);
        layout.width = length(&mut random);
        layout.max_height = length(&mut random);
        layout.column_gap = length(&mut random);
        layout.padding = edges(&mut random);
        layout.margin = edges(&mut random);
        layout.inset = edges(&mut random);
        layout.border = Edges::all(random.below(4) as f64);
        style.rgba = random.next() as u32;
        style.content = (random.below(2) == 0).then(|| random.next());
        style.focus = match random.below(3) {
            0 => None,
            _ => Some(random.next() as i32),
        };
        style.role = crate::retained::Role::from_raw(random.below(22) as u32).unwrap();
        style.access = random.next() as u32 & crate::retained::access::ALL;
        let decoded = decode_style(&raw_style(&style), FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!(decoded, style);
    }
}

#[test]
fn semantic_errors_report_the_operation_or_node_and_roll_back() {
    let mut doc = Doc::new(0);
    let (root, panels, leaves) = build_panels(&mut doc, 2, 3);
    let info = doc.info();
    let before = doc.scene();

    let (status, result) = doc.apply_at(info.document_revision + 7, &[color_op(existing(root), 9)]);
    assert_eq!(status, STALE_REVISION);
    assert_eq!(result.document_revision, info.document_revision);
    assert_eq!(result.error_operation, NO_OPERATION);

    let (status, result) = doc.apply(&[
        color_op(existing(root), 9),
        move_op(
            existing(panels[0]),
            existing(leaves[0][1]),
            RawNodeRef::default(),
        ),
    ]);
    assert_eq!(status, CYCLE);
    assert_eq!(result.error_operation, 1);

    let (status, result) = doc.apply(&[move_op(
        existing(root),
        existing(panels[0]),
        RawNodeRef::default(),
    )]);
    assert_eq!(status, ROOT_OPERATION);
    assert_eq!(result.error_operation, 0);

    let (status, result) = doc.apply(&[insert_op(inserted_ref(0), 1.0, 1.0, ROW, 0)]);
    assert_eq!(status, INVALID_REFERENCE);
    assert_eq!(result.error_operation, 0);

    // Geometry is only validated on the final tree, and the failing node is named.
    let (status, result) = doc.apply(&[
        color_op(existing(root), 9),
        width_op(existing(leaves[1][2]), MAX_COORDINATE * 2.0),
    ]);
    assert_eq!(status, GEOMETRY_LIMIT);
    assert_eq!(result.error_operation, NO_OPERATION);
    assert_eq!(result.error_node, leaves[1][2]);

    let (status, result) = doc.apply(&[width_op(existing(leaves[0][0]), f64::NAN)]);
    assert_eq!(status, INVALID_STYLE);
    assert_eq!(result.error_node, leaves[0][0]);

    assert_eq!(doc.scene(), before);
    assert_eq!(doc.info(), info);
}

#[test]
fn too_small_outputs_report_both_requirements_and_never_commit() {
    let mut doc = Doc::new(0);
    let (_, panels, _) = build_panels(&mut doc, 2, 2);
    let info = doc.info();
    let operations = [
        insert_op(existing(panels[0]), 10.0, 1.0, ROW, 5),
        insert_op(existing(panels[1]), 10.0, 1.0, ROW, 6),
        width_op(existing(panels[0]), 90.0),
    ];
    for (inserted_capacity, command_capacity) in [(1, 64), (2, 7), (0, 0)] {
        let mut result = RawBatchResult::default();
        let mut inserted = vec![
            RawNodeId {
                slot: 77,
                ..RawNodeId::default()
            };
            2
        ];
        let mut commands = vec![
            RawSceneCommand {
                kind: 77,
                ..RawSceneCommand::default()
            };
            64
        ];
        // SAFETY: distinct live buffers; capacities never exceed their lengths.
        let status = unsafe {
            lf_ui_document_apply(
                doc.handle,
                info.document_revision,
                operations.as_ptr(),
                3,
                std::ptr::null(),
                0,
                if inserted_capacity == 0 {
                    null_mut()
                } else {
                    inserted.as_mut_ptr()
                },
                inserted_capacity,
                if command_capacity == 0 {
                    null_mut()
                } else {
                    commands.as_mut_ptr()
                },
                command_capacity,
                None,
                null_mut(),
                &mut result,
            )
        };
        assert_eq!(status, BUFFER_TOO_SMALL);
        assert_eq!(result.inserted_count, 2);
        // Two inserts, then updates for both new leaves, the narrower panel 0, and the shifted
        // panel 1 with its two leaves; panel 0's existing leaves keep their boxes.
        assert_eq!(result.command_count, 8);
        assert_eq!(result.document_revision, info.document_revision);
        assert!(inserted.iter().all(|id| id.slot == 77));
        assert!(commands.iter().all(|command| command.kind == 77));
        assert_eq!(doc.info(), info);
    }
    let result = doc.apply_ok(&operations);
    assert_eq!((result.inserted_count, result.command_count), (2, 8));
    assert_eq!(result.document_revision, info.document_revision + 1);
    doc.assert_mirror();
}

/// A document asked for no scene commands takes no buffer for them and is what it is with them: its boxes, its
/// revisions, what it placed (once, where a buffer too small had the batch made and laid out again).
#[test]
fn without_its_scene_commands_a_batch_is_the_same_and_asks_for_no_buffer() {
    let run = |wanted: bool| {
        let mut doc = Doc::new(0);
        if !wanted {
            // SAFETY: the test owns the handle.
            assert_eq!(unsafe { lf_ui_document_want_scene(doc.handle, 0) }, OK);
            doc.commands = Vec::new();
        }
        let (_, panels, _) = build_panels(&mut doc, 2, 2);
        let mut result = doc.apply_ok(&[
            insert_op(existing(panels[0]), 10.0, 1.0, ROW, 5),
            insert_op(existing(panels[1]), 10.0, 1.0, ROW, 6),
            width_op(existing(panels[0]), 90.0),
        ]);
        // (Every document numbers its nodes with its own number.)
        let boxes: Vec<_> = doc.scene().iter().map(|i| (i.id.slot, i.id.generation, i.x, i.y, i.width, i.height, i.rgba)).collect();
        assert_eq!(std::mem::take(&mut result.command_count), if wanted { 8 } else { 0 });
        (result, boxes, doc.info())
    };
    assert_eq!(run(false), run(true));

    // Wanted again, a batch says what it changes.
    let mut doc = Doc::new(0);
    for wanted in [0, 1] {
        // SAFETY: as above.
        assert_eq!(unsafe { lf_ui_document_want_scene(doc.handle, wanted) }, OK);
    }
    build_panels(&mut doc, 2, 2);
    doc.assert_mirror();
}

/// Asked to, a document stops a box at the end of the coordinates and keeps the batch; at first it refuses it.
#[test]
fn a_box_past_the_coordinates_stops_at_their_bound_when_asked_to() {
    let mut doc = Doc::new(0);
    let (root, panels, _) = build_panels(&mut doc, 3, 1);
    let wide = |id| width_op(existing(id), MAX_COORDINATE * 0.7);
    assert_eq!(doc.apply(&[wide(root), wide(panels[0]), wide(panels[1])]).0, GEOMETRY_LIMIT);
    // SAFETY: the test owns the handle.
    assert_eq!(unsafe { lf_ui_document_bound_boxes(doc.handle, 1) }, OK);
    doc.apply_ok(&[wide(root), wide(panels[0]), wide(panels[1])]);
    let boxes = doc.scene();
    assert!(boxes.iter().all(|i| i.x.abs() <= MAX_COORDINATE && i.x + i.width <= MAX_COORDINATE && i.y + i.height <= MAX_COORDINATE));
    assert!(boxes.iter().any(|i| i.x + i.width == MAX_COORDINATE), "none reaches the bound");
    // Back within them, each has the size it was given.
    let near = |id| width_op(existing(id), 20.0);
    doc.apply_ok(&[near(root), near(panels[0]), near(panels[1])]);
    assert!(doc.scene().iter().all(|i| i.x + i.width <= 200.0));
}

#[test]
fn invalid_arguments_are_rejected_before_any_write() {
    let mut doc = Doc::new(0);
    doc.apply_ok(&[insert_op(RawNodeRef::default(), 10.0, 10.0, ROW, 1)]);
    let root = doc.inserted[0];
    let info = doc.info();
    let sentinel = RawBatchResult {
        placed_count: 99,
        ..RawBatchResult::default()
    };
    let mut result = sentinel;
    let mut shared = vec![RawSceneCommand::default(); 4];
    let operation = color_op(existing(root), 3);
    let mut bytes = vec![0u64; size_of::<RawOperation>().div_ceil(8)];
    let operations_in_shared = bytes.as_mut_ptr().cast::<RawOperation>();
    // SAFETY: the u64 buffer is large and aligned enough for one operation.
    unsafe { operations_in_shared.write(operation) };
    // SAFETY: every call below is rejected by numeric checks before dereferencing anything.
    unsafe {
        // Null or misaligned result, null document.
        assert_eq!(
            lf_ui_document_apply(
                doc.handle,
                1,
                &operation,
                1,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                null_mut(),
                0,
                None,
                null_mut(),
                null_mut()
            ),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_apply(
                null_mut(),
                1,
                &operation,
                1,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                null_mut(),
                0,
                None,
                null_mut(),
                &mut result
            ),
            INVALID_ARGUMENT
        );
        let misaligned = bytes
            .as_mut_ptr()
            .cast::<u8>()
            .add(4)
            .cast::<RawBatchResult>();
        assert_eq!(
            lf_ui_document_apply(
                doc.handle,
                1,
                &operation,
                1,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                null_mut(),
                0,
                None,
                null_mut(),
                misaligned
            ),
            INVALID_ARGUMENT
        );
        // Null input for a nonempty batch; null output with nonzero capacity.
        assert_eq!(
            lf_ui_document_apply(
                doc.handle,
                1,
                null(),
                1,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                null_mut(),
                0,
                None,
                null_mut(),
                &mut result
            ),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_apply(
                doc.handle,
                1,
                &operation,
                1,
                std::ptr::null(),
                0,
                null_mut(),
                1,
                null_mut(),
                0,
                None,
                null_mut(),
                &mut result
            ),
            INVALID_ARGUMENT
        );
        // Input overlapping the command output, and the result inside the command output.
        assert_eq!(
            lf_ui_document_apply(
                doc.handle,
                1,
                operations_in_shared,
                1,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                bytes.as_mut_ptr().add(8).cast(),
                2,
                None,
                null_mut(),
                &mut result
            ),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_apply(
                doc.handle,
                1,
                &operation,
                1,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                shared.as_mut_ptr(),
                4,
                None,
                null_mut(),
                shared.as_mut_ptr().cast::<u8>().add(88).cast()
            ),
            INVALID_ARGUMENT
        );
        // Result overlapping the document object itself.
        assert_eq!(
            lf_ui_document_apply(
                doc.handle,
                1,
                &operation,
                1,
                std::ptr::null(),
                0,
                null_mut(),
                0,
                null_mut(),
                0,
                None,
                null_mut(),
                doc.handle.cast()
            ),
            INVALID_ARGUMENT
        );
    }
    assert_eq!(result, sentinel);
    // An over-long batch is a count error, reported without reading its (null) input.
    // SAFETY: the input is never read for an invalid count.
    let status = unsafe {
        lf_ui_document_apply(
            doc.handle,
            1,
            null(),
            MAX_OPERATIONS as u32 + 1,
            std::ptr::null(),
            0,
            null_mut(),
            0,
            null_mut(),
            0,
            None,
            null_mut(),
            &mut result,
        )
    };
    assert_eq!(status, INVALID_COUNT);
    assert_eq!(result.document_revision, info.document_revision);
    // An empty batch may pass null buffers and is a successful no-op.
    // SAFETY: zero-length buffers are never dereferenced.
    let status = unsafe {
        lf_ui_document_apply(
            doc.handle,
            1,
            null(),
            0,
            std::ptr::null(),
            0,
            null_mut(),
            0,
            null_mut(),
            0,
            None,
            null_mut(),
            &mut result,
        )
    };
    assert_eq!(status, OK);
    assert_eq!(result.command_count, 0);
    assert_eq!(doc.info(), info);

    let mut scene_info = RawSceneInfo::default();
    // SAFETY: rejected before writing; then a zero-capacity read reports the required size.
    unsafe {
        assert_eq!(
            lf_ui_document_read_scene(doc.handle, null_mut(), 1, &mut scene_info),
            INVALID_ARGUMENT
        );
        assert_eq!(
            lf_ui_document_read_scene(doc.handle, null_mut(), 0, null_mut()),
            INVALID_ARGUMENT
        );
        assert_eq!(scene_info, RawSceneInfo::default());
        assert_eq!(
            lf_ui_document_read_scene(doc.handle, null_mut(), 0, &mut scene_info),
            BUFFER_TOO_SMALL
        );
    }
    assert_eq!(scene_info.item_count, 1);
}

#[test]
fn an_unexpected_panic_poisons_the_document_and_keeps_the_committed_state() {
    let mut doc = Doc::new(0);
    doc.apply_ok(&[insert_op(RawNodeRef::default(), 10.0, 10.0, ROW, 1)]);
    let root = doc.inserted[0];
    let info = doc.info();
    // SAFETY: the test owns the handle exclusively.
    unsafe { (*doc.handle).state_mut().panic_while_staging = true };
    let (status, result) = doc.apply(&[color_op(existing(root), 2)]);
    assert_eq!(status, PANIC);
    assert_eq!(result.document_revision, info.document_revision);
    assert_eq!(result.scene_revision, info.scene_revision);
    let (status, result) = doc.apply(&[color_op(existing(root), 2)]);
    assert_eq!(status, DOCUMENT_POISONED);
    assert_eq!(result.document_revision, info.document_revision);
    let (status, poisoned_info) = doc.read_scene_into();
    assert_eq!(status, DOCUMENT_POISONED);
    assert_eq!(poisoned_info.item_count, 0);
}

/// Deterministic xorshift generator; no clock and no external randomness.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

#[test]
fn replaying_commands_reproduces_the_scene_across_random_batches() {
    let mut doc = Doc::new(0);
    let mut random = Random(0x5eed_1234_abcd_0001);
    build_panels(&mut doc, 3, 4);
    let mut accepted = 0;
    for step in 0..400 {
        let live: Vec<RawNodeId> = doc.scene().iter().map(|item| item.id).collect();
        let root = live[0];
        let pick = |random: &mut Random| live[random.below(live.len())];
        let operation_count = 1 + random.below(4);
        let mut operations = Vec::new();
        for _ in 0..operation_count {
            let operation = match random.below(6) {
                0 | 1 => insert_op(
                    existing(pick(&mut random)),
                    1.0 + random.below(3) as f64,
                    1.0 + random.below(3) as f64,
                    random.below(2) as u32,
                    random.next() as u32,
                ),
                2 => color_op(existing(pick(&mut random)), random.next() as u32),
                3 => width_op(existing(pick(&mut random)), 1.0 + random.below(40) as f64),
                4 => {
                    let target = pick(&mut random);
                    if target == root {
                        continue;
                    }
                    move_op(
                        existing(target),
                        existing(pick(&mut random)),
                        RawNodeRef::default(),
                    )
                }
                _ => {
                    let target = pick(&mut random);
                    if target == root {
                        continue;
                    }
                    remove_op(existing(target))
                }
            };
            operations.push(operation);
        }
        let before = doc.scene();
        let info = doc.info();
        let (status, result) = doc.apply(&operations);
        if status == OK {
            accepted += 1;
            assert_eq!(
                result.scene_revision != info.scene_revision,
                result.command_count != 0
            );
        } else {
            assert_eq!(doc.scene(), before, "step {step}");
            assert_eq!(doc.info(), info, "step {step}");
        }
        doc.assert_mirror();
    }
    assert!(accepted > 100, "only {accepted} batches were accepted");
}

#[test]
fn steady_state_batches_and_reads_allocate_nothing_natively() {
    crate::retained::as_shipped();
    let mut doc = Doc::new(1000);
    // The test-only commit verifier allocates (it rebuilds the stateless layout); turn it off.
    // SAFETY: the test owns the handle exclusively.
    unsafe { (*doc.handle).state_mut().document.verify_commits = false };
    let (root, panels, leaves) = build_panels(&mut doc, 10, 99);
    let leaf = leaves[3][50];
    let batches: Vec<Vec<RawOperation>> = vec![
        vec![],
        vec![color_op(existing(leaf), 0xdead_beef)],
        vec![color_op(existing(leaf), 0x0bad_f00d)],
        vec![width_op(existing(panels[0]), 90.0)],
        vec![width_op(existing(panels[0]), 100.0)],
        vec![move_op(
            existing(leaf),
            existing(panels[4]),
            RawNodeRef::default(),
        )],
        vec![move_op(
            existing(leaf),
            existing(panels[3]),
            existing(leaves[3][51]),
        )],
        vec![insert_op(existing(panels[9]), 10.0, 1.0, ROW, 7)],
    ];
    let run = |doc: &mut Doc| {
        for batch in &batches {
            doc.apply_ok(batch);
        }
        let inserted = doc.inserted[0];
        doc.apply_ok(&[remove_op(existing(inserted))]);
        // Error paths must not allocate either.
        assert_eq!(
            doc.apply_at(0, &[color_op(existing(root), 1)]).0,
            STALE_REVISION
        );
        assert_eq!(doc.apply(&[RawOperation::default()]).0, MALFORMED_OPERATION);
        assert_eq!(
            doc.apply(&[width_op(existing(leaf), MAX_COORDINATE * 2.0)])
                .0,
            GEOMETRY_LIMIT
        );
        doc.read_scene_into();
    };
    // Warm up until every reusable buffer reached its working size, then measure.
    // (Those of a compaction too, `Workspace::compact`.)
    for _ in 0..16 {
        run(&mut doc);
    }
    // The mirror replay in `Doc::apply_at` allocates on the test side; disable it while measuring.
    let mirror = std::mem::take(&mut doc.mirror);
    let commands_before = doc.commands.len();
    let turns = |doc: &mut Doc| {
        for _ in 0..50 {
            let mut result = RawBatchResult::default();
            for batch in &batches {
                // SAFETY: distinct live buffers used only by this call.
                let status = unsafe {
                    lf_ui_document_apply(
                        doc.handle,
                        doc_revision(doc),
                        batch.as_ptr(),
                        batch.len() as u32,
                        std::ptr::null(),
                        0,
                        doc.inserted.as_mut_ptr(),
                        doc.inserted.len() as u32,
                        doc.commands.as_mut_ptr(),
                        commands_before as u32,
                        None,
                        null_mut(),
                        &mut result,
                    )
                };
                assert_eq!(status, OK);
            }
            let inserted = doc.inserted[0];
            let remove = [remove_op(existing(inserted))];
            // SAFETY: as above.
            let status = unsafe {
                lf_ui_document_apply(
                    doc.handle,
                    doc_revision(doc),
                    remove.as_ptr(),
                    1,
                    std::ptr::null(),
                    0,
                    doc.inserted.as_mut_ptr(),
                    doc.inserted.len() as u32,
                    doc.commands.as_mut_ptr(),
                    commands_before as u32,
                    None,
                    null_mut(),
                    &mut result,
                )
            };
            assert_eq!(status, OK);
            let stale = [color_op(existing(root), 1)];
            // SAFETY: as above.
            let status = unsafe {
                lf_ui_document_apply(
                    doc.handle,
                    0,
                    stale.as_ptr(),
                    1,
                    std::ptr::null(),
                    0,
                    doc.inserted.as_mut_ptr(),
                    doc.inserted.len() as u32,
                    doc.commands.as_mut_ptr(),
                    commands_before as u32,
                    None,
                    null_mut(),
                    &mut result,
                )
            };
            assert_eq!(status, STALE_REVISION);
        }
    };
    // (Those too, which no refused batch comes between: the pools are compacted at other moments of a turn.)
    turns(&mut doc);
    let before = allocations();
    turns(&mut doc);
    let allocated = allocations() - before;
    doc.mirror = mirror;
    assert_eq!(
        allocated, 0,
        "steady-state native calls allocated {allocated} times"
    );
}

fn doc_revision(doc: &mut Doc) -> u64 {
    let mut info = RawSceneInfo::default();
    // SAFETY: zero capacity never touches items; the info slot is live.
    let status = unsafe { lf_ui_document_read_scene(doc.handle, null_mut(), 0, &mut info) };
    assert!(status == OK || status == BUFFER_TOO_SMALL);
    info.document_revision
}

#[test]
fn every_shared_fixture_lays_out_through_the_abi() {
    for case in crate::flex::tests::fixture_cases() {
        let (expected, tolerance) = case.absolute_expected();
        let mut doc = Doc::new(0);
        let operations: Vec<RawOperation> = case
            .nodes
            .iter()
            .enumerate()
            .map(|(index, (parent, _, layout))| RawOperation {
                kind: OP_INSERT,
                fields: FIELD_ALL,
                semantics: semantic_fields::ALL,
                parent: parent.map_or(RawNodeRef::default(), |parent| inserted_ref(parent as u32)),
                style: raw_style(&Style {
                    layout: *layout,
                    rgba: index as u32,
                    content: None,
                    ..Style::default()
                }),
                ..RawOperation::default()
            })
            .collect();
        let result = doc.apply_ok(&operations);
        // Every node is laid out except those in a `display: none` subtree, which get empty boxes.
        let mut shown = vec![false; case.nodes.len()];
        for (index, (parent, _, layout)) in case.nodes.iter().enumerate() {
            shown[index] =
                layout.display != Display::None && parent.is_none_or(|parent| shown[parent]);
        }
        let laid_out = shown.iter().filter(|&&shown| shown).count();
        assert_eq!(result.placed_count as usize, laid_out, "{}", case.name);
        let scene = doc.scene();
        assert_eq!(scene.len(), expected.len(), "{}", case.name);
        for (index, item) in scene.iter().enumerate() {
            assert_eq!(item.rgba, index as u32, "{}: painter order", case.name);
            let actual = [item.x, item.y, item.width, item.height];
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
        doc.assert_mirror();
    }
}

/// Every `LF_UI_VERTICAL_ALIGN_*` decodes under the align-self mask and encodes back to its tag and value; outside
/// the mask they must be zero.
#[test]
fn vertical_align_round_trips_through_the_abi() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    for (tag, value) in [
        (0, 0.0),
        (1, 0.0),
        (2, 0.0),
        (3, 0.0),
        (4, 0.0),
        (5, 0.0),
        (6, 0.0),
        (7, 0.0),
        (8, -3.5),
        (9, 50.0),
    ] {
        let raw = RawStyle {
            vertical_align: tag,
            vertical_align_value: value,
            ..base
        };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        let back = raw_style(&style);
        assert_eq!(
            (back.vertical_align, back.vertical_align_value),
            (tag, value),
            "tag {tag}"
        );
        // Not under the mask: refused unless zero.
        let unmasked = FIELD_ALL & !fields::ALIGN_SELF;
        assert_eq!(
            decode_style(&raw, unmasked, semantic_fields::ALL).is_some(),
            tag == 0 && value == 0.0
        );
    }
    // A finite value only: the style's validation refuses the rest.
    let infinite = RawStyle {
        vertical_align: 8,
        vertical_align_value: f64::INFINITY,
        ..base
    };
    let style = decode_style(&infinite, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert!(!crate::flex::valid_style(&style.layout));
}

/// A block container's `text-indent` (points or a percentage, any sign) and its `word-spacing` decode into its strut
/// under the content mask and encode back (document ABI 38); outside the mask they must be zero.
#[test]
fn a_calc_text_indent_and_text_fit_are_read_and_written_back() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw = RawStyle {
        font_size: 16.0,
        text_indent: RawLength { unit: LENGTH_CALC, reserved: 10.0f32.to_bits(), value: 20.0 },
        text_flags: 2 << TEXT_FIT_SHIFT | 1 << TEXT_FIT_LINES_SHIFT | TEXT_FLAGS_LETTER_PERCENT,
        text_align: 750 << TEXT_FIT_LIMIT_SHIFT | TEXT_ALIGN_END,
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    let set = style.strut.unwrap().style;
    assert_eq!(set.indent, TextIndent { px: 20.0, percent: 10.0, ..TextIndent::NONE });
    assert_eq!(set.indent.resolve(200.0), 40.0);
    assert_eq!(set.indent.resolve(f64::INFINITY), 20.0);
    assert_eq!(set.fit, TextFit { scale: FitScale::Shrink, lines: FitLines::PerLine, limit: 0.75, letters: true, words: false });
    assert_eq!(set.align, TextAlign::End);
    let back = raw_style(&style);
    assert_eq!((back.text_indent.unit, back.text_indent.reserved, back.text_indent.value), (LENGTH_CALC, 10.0f32.to_bits(), 20.0));
    assert_eq!((back.text_flags, back.text_align), (raw.text_flags, raw.text_align));
    // Both bits of a pair say nothing.
    for flags in [3 << TEXT_FIT_SHIFT, 3 << TEXT_FIT_LINES_SHIFT, 1 << 15] {
        assert!(decode_style(&RawStyle { text_flags: flags, ..raw }, FIELD_ALL, semantic_fields::ALL).is_none());
    }
}

#[test]
fn text_indent_and_word_spacing_round_trip_through_the_abi() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    for (unit, value, spacing) in [
        (LENGTH_POINTS, 12.0, 0.0),
        (LENGTH_PERCENT, -5.0, 3.5),
        (0, 0.0, -2.0),
    ] {
        let raw = RawStyle {
            font_size: 16.0,
            text_indent: RawLength {
                unit,
                reserved: 0,
                value,
            },
            word_spacing: spacing,
            ..base
        };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        let strut = style
            .strut
            .expect("a container's text fields are its strut");
        assert_eq!(
            (
                strut.style.indent.px,
                strut.style.indent.percent,
                strut.style.word_spacing
            ),
            if unit == LENGTH_PERCENT { (0.0, value, spacing) } else { (value, 0.0, spacing) }
        );
        let back = raw_style(&style);
        assert_eq!(
            (
                back.text_indent.unit,
                back.text_indent.value,
                back.word_spacing
            ),
            (unit, value, spacing)
        );
        assert!(decode_style(&raw, FIELD_ALL & !fields::CONTENT, semantic_fields::ALL).is_none());
    }
}

/// A text's `overflow-wrap` and `word-break` decode from `text_flags` under the content mask and encode back (document
/// ABI 41); an `overflow-wrap` past `anywhere` or a flag past `word-break` is malformed (that test is with
/// `font-kerning`'s).
#[test]
fn text_flags_round_trip_through_the_abi() {
    use crate::text::{OverflowWrap, TextWrap, WordBreak};
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    for (flags, wrap) in [
        (0, TextWrap::NORMAL),
        (1, TextWrap { overflow: OverflowWrap::BreakWord, word_break: WordBreak::Normal, ..TextWrap::NORMAL }),
        (2, TextWrap { overflow: OverflowWrap::Anywhere, word_break: WordBreak::Normal, ..TextWrap::NORMAL }),
        (4, TextWrap { overflow: OverflowWrap::Normal, word_break: WordBreak::BreakAll, ..TextWrap::NORMAL }),
        (8, TextWrap { overflow: OverflowWrap::Normal, word_break: WordBreak::KeepAll, ..TextWrap::NORMAL }),
        (13, TextWrap { overflow: OverflowWrap::BreakWord, word_break: WordBreak::BreakWord, ..TextWrap::NORMAL }),
    ] {
        let raw = RawStyle {
            font_size: 16.0,
            text_flags: flags,
            ..base
        };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!(style.strut.expect("a container's text fields are its strut").style.wrap, wrap);
        assert_eq!(raw_style(&style).text_flags, flags);
        if flags != 0 {
            assert!(decode_style(&raw, FIELD_ALL & !fields::CONTENT, semantic_fields::ALL).is_none());
        }
    }
}

/// A text leaf's `content` says what its lines broken at a soft hyphen end with (`lf_ui_hyphen`, additive to document ABI
/// 52), 0 for `-`; a number the process never gave is malformed.
#[test]
fn a_texts_hyphen_round_trips_through_the_abi() {
    let hyphen = "~>";
    // SAFETY: the string's own bytes.
    let number = unsafe { lf_ui_hyphen(hyphen.as_ptr(), hyphen.len() as u32) };
    assert_ne!(number, 0);
    let leaf = |content| RawStyle { content_kind: CONTENT_TEXT, font: 1, font_size: 16.0, content, ..fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0) };
    for (content, shown) in [(0, "-"), (u64::from(number), hyphen)] {
        let style = decode_style(&leaf(content), FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!(style.text.unwrap().style.hyphen.text(), shown);
        assert_eq!(raw_style(&style).content, content);
    }
    for content in [u64::from(u16::MAX), 1 << 16, 1 << 32 | u64::from(number)] {
        assert!(decode_style(&leaf(content), FIELD_ALL, semantic_fields::ALL).is_none(), "{content:#x}");
    }
    // What is no text, or names no bytes, is `-`.
    // SAFETY: readable bytes, then none.
    assert_eq!(unsafe { [lf_ui_hyphen([0xFF_u8].as_ptr(), 1), lf_ui_hyphen("-".as_ptr(), 1), lf_ui_hyphen(std::ptr::null(), 5)] }, [0; 3]);
}

/// Elliptical corners' vertical radii (document ABI 45, `radii_y` at 944) decode under the radii's mask beside the
/// horizontal ones and encode back; set without that mask, the style is malformed.
#[test]
fn elliptical_radii_round_trip_through_the_abi() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw_corners = |values: [f64; 4]| RawCorners {
        top_left: values[0],
        top_right: values[1],
        bottom_right: values[2],
        bottom_left: values[3],
    };
    let raw = RawStyle { radii: raw_corners([10.0, 20.0, 30.0, 0.0]), radii_y: raw_corners([5.0, 0.0, 15.0, 0.0]), ..base };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert_eq!(
        style.border_radii(),
        crate::retained::Radii {
            x: Corners { top_left: 10.0, top_right: 20.0, bottom_right: 30.0, bottom_left: 0.0 },
            // A vertical 0 takes the horizontal radius.
            y: Corners { top_left: 5.0, top_right: 20.0, bottom_right: 15.0, bottom_left: 0.0 },
        }
    );
    let back = raw_style(&style);
    assert_eq!((back.radii, back.radii_y), (raw.radii, raw.radii_y));
    let alone = RawStyle { radii_y: raw_corners([0.0, 0.0, 1.0, 0.0]), ..RawStyle::default() };
    assert!(decode_style(&alone, fields::RADII, 0).is_some());
    assert!(decode_style(&alone, FIELD_ALL & !fields::RADII, semantic_fields::ALL).is_none());
}

/// The stacking context's marker is a paint flag (document ABI 45, bit 1 of `paint_flags`) under the background's mask,
/// beside the outline: each decodes and encodes back alone and with the other; set without that mask, malformed.
#[test]
fn a_stacking_context_marker_round_trips_through_the_abi() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    for (flags, marked, outline) in [
        (0, false, false),
        (PAINT_FLAG_STACKING_CONTEXT, true, false),
        (PAINT_FLAG_STACKING_CONTEXT | PAINT_FLAG_OUTLINE, true, true),
    ] {
        let raw = RawStyle { paint_flags: flags, ..base };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!((style.stacking_context, style.outline), (marked, outline), "{flags}");
        assert_eq!(raw_style(&style).paint_flags, flags);
    }
    let alone = RawStyle { paint_flags: PAINT_FLAG_STACKING_CONTEXT, ..RawStyle::default() };
    assert!(decode_style(&alone, FIELD_RGBA, 0).is_some());
    assert!(decode_style(&alone, FIELD_ALL & !FIELD_RGBA, semantic_fields::ALL).is_none());
}

/// A box's outline is a paint flag (document ABI 43, `paint_flags` at 684) under the background's mask: it decodes and
/// encodes back; set without that mask, or with an unknown bit, the style is malformed.
#[test]
fn an_outline_round_trips_through_the_abi() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    assert!(!decode_style(&base, FIELD_ALL, semantic_fields::ALL).unwrap().outline);
    let outlined = RawStyle {
        paint_flags: PAINT_FLAG_OUTLINE,
        ..base
    };
    let style = decode_style(&outlined, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert!(style.outline);
    assert_eq!(raw_style(&style).paint_flags, PAINT_FLAG_OUTLINE);
    assert!(decode_style(&outlined, FIELD_ALL & !FIELD_RGBA, semantic_fields::ALL).is_none());
    for unknown in [4, 1 << 31] {
        let raw = RawStyle {
            paint_flags: unknown,
            ..base
        };
        assert!(decode_style(&raw, FIELD_ALL, semantic_fields::ALL).is_none());
    }
}

/// A block container's `orphans` and `widows` and an inline-level box's `baseline_flags` (document ABI 45, at 936, 938
/// and 940) decode under the display's mask and encode back: 0 is the initial 2 (and 2 encodes as 0), any other value
/// is kept; an unknown flag or both edges at once is malformed, and so is any of them set outside that mask.
#[test]
fn orphans_widows_and_baselines_round_trip_through_the_abi() {
    use crate::flex::{BaselineEdge, BaselineSource, InlineBaseline};
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    for (orphans, widows, used) in [(0u16, 0u16, (2u16, 2u16)), (1, 3, (1, 3)), (2, 2, (2, 2)), (u16::MAX, 7, (u16::MAX, 7))] {
        let raw = RawStyle { orphans, widows, ..base };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!((style.layout.orphans, style.layout.widows), used);
        let encoded = |value: u16| if value == 2 { 0 } else { value };
        let back = raw_style(&style);
        assert_eq!((back.orphans, back.widows), (encoded(used.0), encoded(used.1)));
    }
    for (flags, baseline) in [
        (0, InlineBaseline::default()),
        (BASELINE_IGNORES_OVERFLOW, InlineBaseline { ignores_overflow: true, edge: BaselineEdge::Margin, ..InlineBaseline::default() }),
        (BASELINE_EDGE_BORDER, InlineBaseline { ignores_overflow: false, edge: BaselineEdge::Border, ..InlineBaseline::default() }),
        (BASELINE_EDGE_CONTENT, InlineBaseline { ignores_overflow: false, edge: BaselineEdge::Content, ..InlineBaseline::default() }),
        (
            BASELINE_IGNORES_OVERFLOW | BASELINE_EDGE_CONTENT,
            InlineBaseline { ignores_overflow: true, edge: BaselineEdge::Content, ..InlineBaseline::default() },
        ),
        (
            BASELINE_IGNORES_OVERFLOW | BASELINE_EDGE_BORDER,
            InlineBaseline { ignores_overflow: true, edge: BaselineEdge::Border, ..InlineBaseline::default() },
        ),
        (BASELINE_SOURCE_FIRST, InlineBaseline { source: BaselineSource::First, ..InlineBaseline::default() }),
        (
            BASELINE_SOURCE_LAST | BASELINE_EDGE_CONTENT,
            InlineBaseline { ignores_overflow: false, edge: BaselineEdge::Content, source: BaselineSource::Last },
        ),
    ] {
        let raw = RawStyle { baseline_flags: flags, ..base };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!(style.layout.inline_baseline, baseline, "{flags}");
        assert_eq!(raw_style(&style).baseline_flags, flags);
    }
    for flags in [6, 7, 24, 32, 1 << 31, u32::MAX] {
        let raw = RawStyle { baseline_flags: flags, ..base };
        assert!(decode_style(&raw, FIELD_ALL, semantic_fields::ALL).is_none(), "{flags}");
    }
    // Outside the display's mask: each alone makes an otherwise empty style malformed.
    assert!(decode_style(&RawStyle::default(), 0, 0).is_some());
    for raw in [
        RawStyle { orphans: 3, ..RawStyle::default() },
        RawStyle { widows: 1, ..RawStyle::default() },
        RawStyle { baseline_flags: BASELINE_IGNORES_OVERFLOW, ..RawStyle::default() },
    ] {
        assert!(decode_style(&raw, 0, 0).is_none(), "{raw:?}");
        assert!(decode_style(&raw, FIELD_ALL & !fields::DISPLAY, semantic_fields::ALL).is_none(), "{raw:?}");
    }
}

/// The `contain` word's `LF_UI_CONTAIN_COMPRESSIBLE` (document ABI 49, bit 8) decodes under the display's mask into
/// `compressible`, beside the size containment bits it leaves as they are, and encodes back; the bits between them and
/// past it stay malformed, and so does the flag outside that mask.
#[test]
fn the_compressible_flag_round_trips_through_the_abi() {
    use crate::flex::contain;
    assert_eq!(CONTAIN_COMPRESSIBLE, 0x100);
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    for (word, bits, compressible) in [
        (0, 0, false),
        (CONTAIN_COMPRESSIBLE, 0, true),
        (CONTAIN_COMPRESSIBLE | 1, contain::INLINE_SIZE, true),
        (CONTAIN_COMPRESSIBLE | 3, contain::SIZE, true),
        (2, contain::BLOCK_SIZE, false),
        // Document ABI 52: the containing blocks a style makes, and layout containment's lack of a baseline.
        (4, contain::HOLDS_ABSOLUTES, false),
        (0x1C, contain::HOLDS_ABSOLUTES | contain::HOLDS_FIXED | contain::NO_BASELINE, false),
        (0x20, contain::RUBY_COLUMN, false),
        // And a node of a first line only.
        (0x40, contain::FIRST_LINE, false),
        // And a list item's marker.
        (0x80, contain::SPACED, false),
    ] {
        let raw = RawStyle { contain: word, ..base };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!((style.layout.contain, style.layout.compressible), (bits, compressible), "{word:#x}");
        assert_eq!(raw_style(&style).contain, word);
    }
    for word in [0x800, CONTAIN_COMPRESSIBLE | 0x800, 1 << 31, u32::MAX] {
        let raw = RawStyle { contain: word, ..base };
        assert!(decode_style(&raw, FIELD_ALL, semantic_fields::ALL).is_none(), "{word:#x}");
    }
    let raw = RawStyle { contain: CONTAIN_COMPRESSIBLE, ..RawStyle::default() };
    assert!(decode_style(&raw, 0, 0).is_none());
    assert!(decode_style(&raw, FIELD_ALL & !fields::DISPLAY, semantic_fields::ALL).is_none());
}

/// Its `LF_UI_CONTAIN_ANONYMOUS` (bit 9) decodes into `anonymous`, beside the others, and encodes back.
#[test]
fn the_anonymous_flag_round_trips_through_the_abi() {
    assert_eq!(CONTAIN_ANONYMOUS, 0x200);
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    for (word, anonymous, compressible) in [
        (0, false, false),
        (CONTAIN_ANONYMOUS, true, false),
        (CONTAIN_ANONYMOUS | CONTAIN_COMPRESSIBLE | 1, true, true),
        // And a box painted from a whole device pixel.
        (CONTAIN_SETTLES, false, false),
        (CONTAIN_SETTLES | CONTAIN_ANONYMOUS | 0xFF, true, false),
    ] {
        let raw = RawStyle { contain: word, ..base };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!((style.layout.anonymous, style.layout.compressible), (anonymous, compressible), "{word:#x}");
        assert_eq!(style.layout.settles, word & 0x400 != 0, "{word:#x}");
        assert_eq!(raw_style(&style).contain, word);
    }
}

/// A text's `font-kerning` decodes under the content mask and encodes back (document ABI 39); an unknown value or a
/// nonzero reserved word is malformed.
#[test]
fn font_kerning_round_trips_through_the_abi() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    for (raw_value, kerning) in [
        (0, FontKerning::Auto),
        (1, FontKerning::Normal),
        (2, FontKerning::None),
    ] {
        let raw = RawStyle {
            font_size: 16.0,
            font_kerning: raw_value,
            ..base
        };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        let strut = style
            .strut
            .expect("a container's text fields are its strut");
        assert_eq!(strut.style.kerning, kerning);
        assert_eq!(raw_style(&style).font_kerning, raw_value);
        if raw_value != 0 {
            assert!(
                decode_style(&raw, FIELD_ALL & !fields::CONTENT, semantic_fields::ALL).is_none()
            );
        }
    }
    for raw in [
        RawStyle {
            font_size: 16.0,
            font_kerning: 3,
            ..base
        },
        // The one text flag nothing uses, a `text-fit` past the last scale and one past the last lines, a `unicode-bidi`
        // past the last one, and an `overflow-wrap` past `anywhere`.
        RawStyle {
            font_size: 16.0,
            text_flags: 1 << 15,
            ..base
        },
        RawStyle {
            font_size: 16.0,
            text_flags: 3 << 9,
            ..base
        },
        RawStyle {
            font_size: 16.0,
            text_flags: 1 << 9 | 3 << 11,
            ..base
        },
        RawStyle {
            font_size: 16.0,
            text_flags: 7 << 4,
            ..base
        },
        RawStyle {
            font_size: 16.0,
            text_flags: 3,
            ..base
        },
    ] {
        assert!(decode_style(&raw, FIELD_ALL, semantic_fields::ALL).is_none());
    }
}

/// A break may carry text fields (a host compiling every element's font and alignment the same way): they are its
/// font, and encode back; a text range on it is still malformed.
#[test]
fn a_break_takes_text_fields_as_its_font() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw = RawStyle {
        content_kind: 3,
        font: 1,
        font_size: 16.0,
        text_align: 2,
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert!(style.line_break);
    assert_eq!(style.strut.map(|strut| strut.font), Some(1));
    let back = raw_style(&style);
    assert_eq!(
        (
            back.content_kind,
            back.font,
            back.font_size,
            back.text_align
        ),
        (3, 1, 16.0, 2)
    );
    let ranged = RawStyle {
        text_length: 1,
        ..raw
    };
    assert!(decode_style(&ranged, FIELD_ALL, semantic_fields::ALL).is_none());
}

/// The table fields (document ABI 15) decode under the display mask and encode back; unknown tags, spans past HTML's
/// limits and the reserved word are malformed, and outside the mask they must be zero.
#[test]
fn table_fields_round_trip_through_the_abi() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw = RawStyle {
        display: 7,
        table_layout: 1,
        border_collapse: 1,
        border_spacing_x: 2.0,
        border_spacing_y: 3.0,
        caption_side: 1,
        column_span: 3,
        row_span: 2,
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert_eq!(style.layout.display, Display::Table);
    let table = style.layout.table;
    assert!(table.fixed && table.collapse && table.caption_bottom);
    assert_eq!(
        (
            table.spacing_x,
            table.spacing_y,
            table.column_span,
            table.row_span
        ),
        (2.0, 3.0, 3, 2)
    );
    let back = raw_style(&style);
    assert_eq!(
        (
            back.display,
            back.table_layout,
            back.border_collapse,
            back.border_spacing_x,
            back.border_spacing_y
        ),
        (7, 1, 1, 2.0, 3.0)
    );
    assert_eq!(
        (back.caption_side, back.column_span, back.row_span),
        (1, 3, 2)
    );
    // An inline table.
    let inline = decode_style(
        &RawStyle { display: 8, ..base },
        FIELD_ALL,
        semantic_fields::ALL,
    )
    .unwrap();
    assert!(inline.layout.inline && inline.layout.display == Display::Table);
    for malformed in [
        RawStyle {
            table_layout: 2,
            ..raw
        },
        RawStyle {
            border_collapse: 2,
            ..raw
        },
        RawStyle {
            caption_side: 2,
            ..raw
        },
        RawStyle {
            column_span: 1001,
            ..raw
        },
        RawStyle {
            row_span: 65535,
            ..raw
        },
        RawStyle {
            text_direction: 2,
            ..raw
        },
    ] {
        assert!(decode_style(&malformed, FIELD_ALL, semantic_fields::ALL).is_none());
    }
    assert!(decode_style(&raw, FIELD_ALL & !fields::DISPLAY, semantic_fields::ALL).is_none());
}

/// The grid fields (document ABI 16) decode under the display mask and encode back: the strings' ranges, the flow
/// and the four lines; unknown tags, integers out of range, a range with an offset but no length, a line 0 or a span
/// of 0 without a name and the reserved word are malformed, and outside the mask they must be zero.
#[test]
fn grid_fields_round_trip_through_the_abi() {
    use crate::flex::GridLine;
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let line = |kind: u32, integer: i32, name_offset: u32, name_length: u32| RawGridLine {
        kind,
        integer,
        name_offset,
        name_length,
    };
    let raw = RawStyle {
        display: 17,
        justify_content: 6,
        grid_template_columns_offset: 0,
        grid_template_columns_length: 11,
        grid_template_rows_offset: 11,
        grid_template_rows_length: 4,
        grid_template_areas_offset: 15,
        grid_template_areas_length: 9,
        grid_auto_columns_offset: 24,
        grid_auto_columns_length: 5,
        grid_auto_flow: 3,
        grid_row_start: line(1, -1, 0, 0),
        grid_row_end: line(2, 2, 0, 0),
        grid_column_start: line(1, 2, 29, 4),
        grid_column_end: line(2, 0, 33, 4),
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert_eq!(
        (style.layout.display, style.layout.inline),
        (Display::Grid, false)
    );
    assert_eq!(style.layout.justify_content, JustifyContent::Stretch);
    let grid = style.layout.grid;
    assert!(grid.flow_column && grid.dense);
    assert_eq!(
        grid.row_start,
        GridLine::Line {
            number: -1,
            named: false
        }
    );
    assert_eq!(
        grid.row_end,
        GridLine::Span {
            count: 2,
            named: false
        }
    );
    assert_eq!(
        grid.column_start,
        GridLine::Line {
            number: 2,
            named: true
        }
    );
    assert_eq!(
        grid.column_end,
        GridLine::Span {
            count: 0,
            named: true
        }
    );
    let parts = style
        .grid
        .unwrap()
        .parts
        .map(|part| (part.start, part.length));
    assert_eq!(
        parts,
        [
            (0, 11),
            (11, 4),
            (15, 9),
            (24, 5),
            (0, 0),
            (0, 0),
            (0, 0),
            (29, 4),
            (33, 4),
            (0, 0)
        ]
    );
    assert_eq!(raw_style(&style), raw);
    // An inline grid; a grid item without strings has none.
    let inline = decode_style(
        &RawStyle {
            display: 18,
            ..base
        },
        FIELD_ALL,
        semantic_fields::ALL,
    )
    .unwrap();
    assert!(
        inline.layout.inline && inline.layout.display == Display::Grid && inline.grid.is_none()
    );
    let item = decode_style(
        &RawStyle {
            grid_row_start: line(1, 3, 0, 0),
            ..base
        },
        FIELD_ALL,
        semantic_fields::ALL,
    )
    .unwrap();
    assert_eq!(
        item.layout.grid.row_start,
        GridLine::Line {
            number: 3,
            named: false
        }
    );
    assert!(item.grid.is_none());
    // Any line number or span: the layout clamps what they resolve to.
    for (kind, integer) in [(1, i32::MAX), (1, i32::MIN), (2, i32::MAX), (1, 10_001)] {
        let far = decode_style(
            &RawStyle {
                grid_row_start: line(kind, integer, 0, 0),
                ..base
            },
            FIELD_ALL,
            semantic_fields::ALL,
        )
        .unwrap();
        assert_eq!(raw_style(&far).grid_row_start, line(kind, integer, 0, 0));
    }
    for malformed in [
        RawStyle {
            grid_auto_flow: 4,
            ..raw
        },
        RawStyle {
            grid_row_start: line(3, 1, 0, 0),
            ..raw
        },
        RawStyle {
            grid_row_start: line(0, 1, 0, 0),
            ..raw
        },
        RawStyle {
            grid_row_start: line(0, 0, 0, 4),
            ..raw
        },
        RawStyle {
            grid_row_start: line(1, 0, 0, 0),
            ..raw
        },
        RawStyle {
            grid_row_start: line(2, -1, 0, 0),
            ..raw
        },
        RawStyle {
            grid_row_end: line(2, 0, 0, 0),
            ..raw
        },
        RawStyle {
            grid_row_end: line(2, -1, 0, 0),
            ..raw
        },
        RawStyle {
            grid_column_start: line(1, 2, 29, 0),
            ..raw
        },
        RawStyle {
            grid_template_rows_offset: 3,
            grid_template_rows_length: 0,
            ..raw
        },
    ] {
        assert!(
            decode_style(&malformed, FIELD_ALL, semantic_fields::ALL).is_none(),
            "{malformed:?}"
        );
    }
    assert!(decode_style(&raw, FIELD_ALL & !fields::DISPLAY, semantic_fields::ALL).is_none());
    // Outside the mask, a zero grid is fine.
    assert!(decode_style(&base, FIELD_ALL & !fields::DISPLAY, semantic_fields::ALL).is_some());
}

/// The pointer fields (document ABI 17) decode under `LF_UI_SEMANTIC_POINTER` and encode back; a keyword past the
/// last, an image without a keyword, an unknown user-select or pointer bit are malformed, and outside the mask they
/// must be zero.
#[test]
fn pointer_fields_round_trip_through_the_abi() {
    use crate::retained::{cursor, pointer_flags, user_select};
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw = RawStyle {
        cursor: u32::from(cursor::POINTER),
        cursor_image: 7,
        user_select: u32::from(user_select::NONE),
        pointer: pointer_flags::EDITABLE | pointer_flags::NONE,
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert_eq!(
        (
            style.cursor,
            style.cursor_image,
            style.user_select,
            style.pointer
        ),
        (cursor::POINTER, 7, user_select::NONE, 3)
    );
    assert_eq!(raw_style(&style), raw);
    for malformed in [
        RawStyle { cursor: 37, ..raw },
        RawStyle { cursor: 0, ..raw },
        RawStyle {
            user_select: 5,
            ..raw
        },
        RawStyle { pointer: 4, ..raw },
    ] {
        assert!(decode_style(&malformed, FIELD_ALL, semantic_fields::ALL).is_none());
    }
    assert!(
        decode_style(
            &raw,
            FIELD_ALL,
            semantic_fields::ALL & !semantic_fields::POINTER
        )
        .is_none()
    );
    assert!(
        decode_style(
            &base,
            FIELD_ALL,
            semantic_fields::ALL & !semantic_fields::POINTER
        )
        .is_some()
    );
}

/// `margin_trim` (document ABI 20; the fill, ABI 51) decodes with the margins and encodes back; an unknown bit or a
/// nonzero reserved word is malformed, and outside `LF_UI_FIELD_MARGIN` it must be zero.
#[test]
fn margin_trim_round_trips_through_the_abi() {
    use crate::flex::margin_trim;
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw = RawStyle {
        margin_trim: u32::from(margin_trim::BLOCK_START | margin_trim::INLINE_START),
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert_eq!(style.layout.margin_trim, 9);
    assert_eq!(raw_style(&style), raw);
    // The quirks-mode fill beside them (`LF_UI_MARGIN_FILLS`, ABI 51).
    let fills = RawStyle {
        margin_trim: u32::from(!(margin_trim::BLOCK_END | margin_trim::INLINE_START | margin_trim::INLINE_END)),
        ..raw
    };
    let style = decode_style(&fills, FIELD_ALL, semantic_fields::ALL).unwrap();
    let quirks = margin_trim::FILLS | margin_trim::PASSES | margin_trim::WHOLE_HEIGHT;
    assert_eq!(style.layout.margin_trim, margin_trim::BLOCK_START | quirks | margin_trim::LINE_IF_EMPTY);
    assert_eq!(raw_style(&style), fills);
    for malformed in [
        RawStyle {
            margin_trim: 1 << 16,
            ..raw
        },
        RawStyle {
            writing_mode: 5,
            ..raw
        },
    ] {
        assert!(decode_style(&malformed, FIELD_ALL, semantic_fields::ALL).is_none());
    }
    let outside = RawStyle {
        margin: RawEdgeLengths::default(),
        ..raw
    };
    assert!(decode_style(&outside, FIELD_ALL & !fields::MARGIN, semantic_fields::ALL).is_none());
    let outside = RawStyle {
        margin_trim: 0,
        ..outside
    };
    assert!(decode_style(&outside, FIELD_ALL & !fields::MARGIN, semantic_fields::ALL).is_some());
}

/// `float_side` and `clear` (document ABI 21) decode with the position and encode back; a value past the last is
/// malformed, and outside `LF_UI_FIELD_POSITION` they must be zero.
#[test]
fn floats_round_trip_through_the_abi() {
    use crate::flex::{Clear, Float};
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw = RawStyle {
        float_side: 2,
        clear: 3,
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert_eq!(
        (style.layout.float, style.layout.clear),
        (Float::Right, Clear::Both)
    );
    assert_eq!(raw_style(&style), raw);
    for malformed in [
        RawStyle {
            float_side: 3,
            ..raw
        },
        RawStyle { clear: 4, ..raw },
    ] {
        assert!(decode_style(&malformed, FIELD_ALL, semantic_fields::ALL).is_none());
    }
    let outside = RawStyle {
        position: 0,
        z_index_kind: 0,
        z_index: 0,
        ..raw
    };
    assert!(
        decode_style(
            &outside,
            FIELD_ALL & !fields::POSITION,
            semantic_fields::ALL
        )
        .is_none()
    );
    let outside = RawStyle {
        float_side: 0,
        clear: 0,
        ..outside
    };
    assert!(
        decode_style(
            &outside,
            FIELD_ALL & !fields::POSITION,
            semantic_fields::ALL
        )
        .is_some()
    );
}

/// The size keywords (document ABI 23) decode in sizes, their limits and the flex basis, value zero, and encode back;
/// in a margin, a padding, an inset or a gap, or with a value, they are malformed.
/// A `calc()` length (document ABI 41) decodes wherever a length is taken, the px part from `value` and the
/// percentage from the float bits in `reserved`, and encodes back; a size, a gap and padding are never below 0, a
/// margin is; a part that is not finite is malformed.
#[test]
fn calc_lengths_round_trip_through_the_abi() {
    use crate::flex::Length;
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let calc = |px: f64, percent: f32| RawLength {
        unit: 7,
        reserved: percent.to_bits(),
        value: px,
    };
    let raw = RawStyle {
        width: calc(-20.0, 50.0),
        row_gap: calc(4.0, 1.5),
        padding: RawEdgeLengths {
            left: calc(-100.0, 10.0),
            ..base.padding
        },
        margin: RawEdgeLengths {
            left: calc(-100.0, 10.0),
            ..base.margin
        },
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    let layout = &style.layout;
    assert_eq!(layout.width, Length::Calc { px: -20.0, percent: 50.0, nonnegative: true });
    assert_eq!(layout.row_gap, Length::Calc { px: 4.0, percent: 1.5, nonnegative: true });
    assert_eq!(layout.padding.left, Length::Calc { px: -100.0, percent: 10.0, nonnegative: true });
    assert_eq!(layout.margin.left, Length::Calc { px: -100.0, percent: 10.0, nonnegative: false });
    // In 300: 50% - 20 is 130; 10% - 100 is 0 as padding, -70 as a margin.
    assert_eq!(layout.width.resolve(Some(300.0)), Some(130.0));
    assert_eq!(layout.padding.left.resolve(Some(300.0)), Some(0.0));
    assert_eq!(layout.margin.left.resolve(Some(300.0)), Some(-70.0));
    // Indefinite without its reference, as a percentage; definite without a percentage.
    assert_eq!(layout.width.resolve(None), None);
    assert_eq!(Length::Calc { px: 12.5, percent: 0.0, nonnegative: false }.resolve(None), Some(12.5));
    assert_eq!(raw_style(&style), raw);
    for malformed in [
        RawStyle { width: calc(f64::INFINITY, 1.0), ..raw },
        RawStyle { width: calc(1.0, f32::NAN), ..raw },
        RawStyle { width: calc(1e300, 1.0), ..raw },
    ] {
        assert!(decode_style(&malformed, FIELD_ALL, semantic_fields::ALL).is_none());
    }
}

/// `calc-size()` of a size keyword (document ABI 52) decodes for a size and its limits alone, its keyword and its bound
/// from the unit, and encodes back; an unknown one of either, a bit past them or a number that is not finite is malformed.
#[test]
fn calc_sizes_round_trip_through_the_abi() {
    use crate::flex::{Length, SizeBasis, SizeBound};
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw = |unit: u32, times: f32, px: f32, percent: f32| RawLength {
        unit,
        reserved: percent.to_bits(),
        value: f64::from_bits(u64::from(px.to_bits()) << 32 | u64::from(times.to_bits())),
    };
    for (unit, basis, bound) in [
        (11, SizeBasis::Auto, SizeBound::None),
        (11 | 1 << 8, SizeBasis::MinContent, SizeBound::None),
        (11 | 2 << 8, SizeBasis::MaxContent, SizeBound::Min),
        (11 | 3 << 8, SizeBasis::FitContent, SizeBound::Max),
        (11 | 4 << 8, SizeBasis::Stretch, SizeBound::None),
    ] {
        let unit = unit | (bound as u32) << 12;
        let raw = RawStyle { width: raw(unit, 2.0, -5.0, 7.5), ..base };
        let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!(style.layout.width, Length::CalcSize { basis, bound, times: 2.0, px: -5.0, percent: 7.5 });
        assert_eq!(raw_style(&style).width, raw.width);
    }
    for unit in [11 | 5 << 8, 11 | 3 << 12, 11 | 1 << 16, 12] {
        assert!(decode_style(&RawStyle { width: raw(unit, 1.0, 0.0, 0.0), ..base }, FIELD_ALL, semantic_fields::ALL).is_none(), "{unit}");
    }
    let sized = raw(11, 1.0, 0.0, 0.0);
    assert!(decode_style(&RawStyle { width: raw(11, f32::NAN, 0.0, 0.0), ..base }, FIELD_ALL, semantic_fields::ALL).is_none());
    assert!(decode_style(&RawStyle { row_gap: sized, ..base }, FIELD_ALL, semantic_fields::ALL).is_none());
    assert!(decode_style(&RawStyle { margin: RawEdgeLengths { left: sized, ..base.margin }, ..base }, FIELD_ALL, semantic_fields::ALL).is_none());
}

/// `min()`, `max()` and `clamp()` of a percentage and lengths (document ABI 51) decode wherever a `calc()` does, the
/// percentage from the float bits in `reserved` and the two lengths from `value`'s, and encode back; evaluated in
/// floats, truncated to 1/64 px as Chromium's `LayoutUnit`, never below 0 but in a margin or an inset.
#[test]
fn bounded_lengths_round_trip_through_the_abi() {
    use crate::flex::{Bound, Length};
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let bounded = |unit: u32, px: f32, percent: f32, limit: f32| RawLength {
        unit,
        reserved: percent.to_bits(),
        value: f64::from_bits(u64::from(limit.to_bits()) << 32 | u64::from(px.to_bits())),
    };
    let raw = RawStyle {
        width: bounded(8, -32.0, 100.0, 1200.0),
        row_gap: bounded(10, 16.0, 5.0, 40.0),
        padding: RawEdgeLengths {
            left: bounded(9, -600.0, 50.0, 24.0),
            ..base.padding
        },
        margin: RawEdgeLengths {
            left: bounded(8, 0.0, 10.0, -40.0),
            ..base.margin
        },
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    let layout = &style.layout;
    let expected = |bound, px, percent, limit, nonnegative| Length::Bounded { bound, px, percent, limit, nonnegative };
    assert_eq!(layout.width, expected(Bound::Min, -32.0, 100.0, 1200.0, true));
    assert_eq!(layout.row_gap, expected(Bound::Clamp, 16.0, 5.0, 40.0, true));
    assert_eq!(layout.padding.left, expected(Bound::Max, -600.0, 50.0, 24.0, true));
    assert_eq!(layout.margin.left, expected(Bound::Min, 0.0, 10.0, -40.0, false));
    // (length, reference, its size)
    for (length, reference, size) in [
        (layout.width, 1400.0, 1200.0),
        (layout.width, 1000.0, 968.0),
        (layout.width, 20.0, 0.0),
        (layout.row_gap, 100.0, 16.0),
        (layout.row_gap, 500.0, 25.0),
        (layout.row_gap, 1000.0, 40.0),
        (layout.padding.left, 1400.0, 100.0),
        (layout.padding.left, 1000.0, 24.0),
        (layout.margin.left, 100.0, -40.0),
        // The least wins over the most.
        (expected(Bound::Clamp, 50.0, 10.0, 20.0, true), 300.0, 50.0),
        // 33.3 % of 100 in floats, truncated to 1/64 px; a bound that is not on 1/64 px too.
        (expected(Bound::Min, 0.0, 33.3, 90.0, true), 100.0, 33.296875),
        (expected(Bound::Min, 0.0, 90.0, 33.3, true), 100.0, 33.296875),
    ] {
        assert_eq!(length.resolve(Some(reference)), Some(size), "{length:?} of {reference}");
    }
    // Indefinite without its reference, as a percentage; definite without a percentage.
    assert_eq!(layout.width.resolve(None), None);
    assert!(layout.width.has_percent());
    assert_eq!(expected(Bound::Min, 12.5, 0.0, 9.0, false).resolve(None), Some(9.0));
    assert_eq!(raw_style(&style), raw);
    for malformed in [
        RawStyle { width: bounded(8, f32::INFINITY, 1.0, 1.0), ..raw },
        RawStyle { width: bounded(9, 1.0, f32::NAN, 1.0), ..raw },
        RawStyle { width: bounded(10, 1.0, 1.0, f32::NEG_INFINITY), ..raw },
        RawStyle { width: bounded(12, 1.0, 1.0, 1.0), ..raw },
        // Not taken where a `calc()` is not.
        RawStyle { text_indent: bounded(8, 1.0, 1.0, 1.0), ..raw },
    ] {
        assert!(decode_style(&malformed, FIELD_ALL, semantic_fields::ALL).is_none());
    }
}

#[test]
fn size_keywords_round_trip_through_the_abi() {
    use crate::flex::Length;
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let keyword = |unit: u32| RawLength {
        unit,
        reserved: 0,
        value: 0.0,
    };
    let raw = RawStyle {
        width: keyword(3),
        min_width: keyword(4),
        max_width: keyword(5),
        basis: keyword(6),
        ..base
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert_eq!(
        (
            style.layout.width,
            style.layout.min_width,
            style.layout.max_width,
            style.layout.basis
        ),
        (
            Length::MinContent,
            Length::MaxContent,
            Length::FitContent,
            Length::Stretch
        )
    );
    assert_eq!(raw_style(&style), raw);
    let valued = RawLength {
        value: 1.0,
        ..keyword(3)
    };
    for malformed in [
        RawStyle {
            width: valued,
            ..raw
        },
        RawStyle {
            // Past the last unit (11, `calc-size()`, document ABI 52).
            width: keyword(12),
            ..raw
        },
        RawStyle {
            row_gap: keyword(3),
            ..raw
        },
        RawStyle {
            margin: RawEdgeLengths {
                left: keyword(4),
                ..raw.margin
            },
            ..raw
        },
    ] {
        assert!(decode_style(&malformed, FIELD_ALL, semantic_fields::ALL).is_none());
    }
}

/// Only all zero is none: the identity is a transformation (document ABI 43, `transform: scale(1)`), and it encodes
/// back as itself.
#[test]
fn a_transformation_is_none_only_when_zero_and_refused_when_not_finite() {
    assert_eq!(transform(&[0.0; 10]), Some(None));
    let identity = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(transform(&identity), Some(Some(crate::retained::Transform::IDENTITY)));
    let raw = RawStyle {
        transform: identity,
        ..fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0)
    };
    let style = decode_style(&raw, FIELD_ALL, semantic_fields::ALL).unwrap();
    assert_eq!(style.transform, Some(crate::retained::Transform::IDENTITY));
    assert_eq!(raw_style(&style).transform, identity);
    let scaled = transform(&[2.0, 0.0, 0.0, 2.0, 0.0, 0.0, -0.5, 0.0, 0.0, -0.5]);
    assert_eq!(
        scaled.flatten().map(|t| (t.a, t.ew, t.fh)),
        Some((2.0, -0.5, -0.5))
    );
    assert_eq!(
        transform(&[f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        None
    );
    assert_eq!(
        transform(&[1.0, 0.0, 0.0, f64::INFINITY, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        None
    );
}

/// An outline crosses the ABI as `LF_UI_PAINT_OUTLINE` (9, document ABI 43): its node and its border box, nothing
/// else.
#[test]
fn an_outline_command_crosses_the_abi() {
    let node = NodeId::from_parts(7, 3, 2);
    let raw = raw_paint(PaintCommand::Outline {
        node,
        rect: crate::retained::PaintRect {
            x: 10.0,
            y: 20.0,
            width: 30.0,
            height: 40.0,
        },
    });
    assert_eq!(raw.kind, 9);
    assert_eq!(raw.node, raw_id(Some(node)));
    assert_eq!(raw.rect, paint_rect(10.0, 20.0, 30.0, 40.0));
    assert_eq!(
        RawPaintCommand {
            kind: 0,
            node: RawNodeId::default(),
            rect: RawPaintRect::default(),
            ..raw
        },
        RawPaintCommand::default()
    );
}

/// `text_align` carries `text-align-last` in its bits 8 to 11 (`LF_UI_TEXT_ALIGN_LAST_*`): both decode and encode
/// back; a value past `justify` or an unknown `text-align` beside one is malformed. (Its high half is `text-fit`'s limit.)
#[test]
fn text_align_carries_text_align_last_above_its_low_byte() {
    use crate::text::{TextAlignLast, TextJustify};
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let raw = |text_align: u32| RawStyle {
        content_kind: 3,
        font: 1,
        font_size: 16.0,
        text_align,
        ..base
    };
    let lasts = [
        TextAlignLast::Auto,
        TextAlignLast::Start,
        TextAlignLast::End,
        TextAlignLast::Center,
        TextAlignLast::Justify,
    ];
    for (last, expected) in lasts.into_iter().enumerate() {
        let word = 3 | (last as u32) << 8;
        let style = decode_style(&raw(word), FIELD_ALL, semantic_fields::ALL).unwrap();
        let set = style.strut.unwrap().style;
        assert_eq!((set.align, set.align_last), (TextAlign::Justify, expected));
        assert_eq!(raw_style(&style).text_align, word);
    }
    for (word, expected) in [
        (3 | 1 << 12, TextJustify::None),
        (3 | 2 << 12, TextJustify::InterWord),
        (3 | 4 << 8 | 3 << 12, TextJustify::InterCharacter),
        (2 | 4 << 12, TextJustify::RubyBetween),
        (2 | 5 << 12, TextJustify::RubyAround),
    ] {
        let style = decode_style(&raw(word), FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!(style.strut.unwrap().style.justify, expected);
        assert_eq!(raw_style(&style).text_align, word);
    }
    for malformed in [5 << 8, 6 << 12, 4 | 1 << 8, 1 << 16 | 5 << 8, 0xff] {
        assert!(
            decode_style(&raw(malformed), FIELD_ALL, semantic_fields::ALL).is_none(),
            "{malformed:#x}"
        );
    }
}

/// Lot 48: `overflow` carries `overflow-y` plus one in its bits 8 to 11 (0: as `overflow-x`), the computed pair
/// only; `table_layout`'s bit 8 marks a collapsed track, on rows, row groups, columns and column groups only. Both
/// decode and encode back.
#[test]
fn overflow_takes_a_second_axis_and_table_tracks_a_collapsed_flag() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let axes = [Overflow::Visible, Overflow::Hidden, Overflow::Scroll, Overflow::Auto, Overflow::Clip];
    let mut accepted_pairs = 0;
    for x in 0..5u32 {
        let same = decode_style(&RawStyle { overflow: x, ..base }, FIELD_ALL, semantic_fields::ALL).unwrap();
        assert_eq!((same.layout.overflow, same.layout.overflow_y), (axes[x as usize], None));
        assert_eq!(same.layout.overflow_y(), axes[x as usize]);
        for y in 0..5u32 {
            let word = x | (y + 1) << 8;
            let decoded = decode_style(&RawStyle { overflow: word, ..base }, FIELD_ALL, semantic_fields::ALL);
            // `visible` (0) never goes beside `hidden`, `scroll` or `auto` (1 to 3): it computes to `auto` there.
            // `clip` (4) does (a container scrolling along one axis, Blink 158's `SingleAxisScrollContainers`).
            let scrolls = |axis: u32| matches!(axis, 1..=3);
            let refused = (x == 0 && scrolls(y)) || (y == 0 && scrolls(x));
            let Some(style) = decoded else {
                assert!(refused, "{word:#x}");
                continue;
            };
            assert!(!refused, "{word:#x}");
            accepted_pairs += 1;
            assert_eq!(style.layout.overflow, axes[x as usize]);
            assert_eq!(style.layout.overflow_y(), axes[y as usize]);
            assert_eq!(style.layout.overflow_y.is_none(), x == y);
            // The same value on both axes encodes as it always did.
            assert_eq!(raw_style(&style).overflow, if x == y { x } else { word });
        }
    }
    // 25 pairs less visible beside the three scrolling values, either way round.
    assert_eq!(accepted_pairs, 19);
    for malformed in [6 << 8, 1 | 7 << 8, 1 << 13, 5, 1 | 7 << 14] {
        assert!(
            decode_style(&RawStyle { overflow: malformed, ..base }, FIELD_ALL, semantic_fields::ALL).is_none(),
            "{malformed:#x}"
        );
    }
    // Displays: 7 is a table (`table_fields_round_trip_through_the_abi`); the tracks follow it.
    let mut tracks = 0;
    for display in 0..32u32 {
        let raw = RawStyle { display, table_layout: 1 << 8, ..base };
        let Some(plain) = decode_style(&RawStyle { table_layout: 0, ..raw }, FIELD_ALL, semantic_fields::ALL) else {
            continue;
        };
        let is_track = matches!(
            plain.layout.display,
            Display::TableRow
                | Display::TableRowGroup
                | Display::TableHeaderGroup
                | Display::TableFooterGroup
                | Display::TableColumn
                | Display::TableColumnGroup
        );
        match decode_style(&raw, FIELD_ALL, semantic_fields::ALL) {
            Some(style) => {
                assert!(is_track && style.layout.table.track_collapsed && !style.layout.table.fixed, "{display}");
                assert_eq!(raw_style(&style).table_layout, 1 << 8);
                tracks += 1;
            }
            None => assert!(!is_track, "{display}"),
        }
        assert!(!plain.layout.table.track_collapsed);
    }
    assert_eq!(tracks, 6);
    let unknown = RawStyle { display: 7, table_layout: 1 << 9, ..base };
    assert!(decode_style(&unknown, FIELD_ALL, semantic_fields::ALL).is_none());
}

/// Lot 48: `LF_UI_ALIGN_SAFE` (0x100) on `align_items`, `align_self`, `align_content` and `justify_content`;
/// `baseline` and `last baseline` (7 and 8) on the last two; `flex-line-count` in `wrap`'s high half. Each decodes
/// and encodes back; a value past the list, another bit, or bits 8 to 15 of `wrap` are malformed.
#[test]
fn alignments_take_safe_content_baselines_and_wrap_a_line_count() {
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let decode = |raw: &RawStyle| decode_style(raw, FIELD_ALL, semantic_fields::ALL);
    for safe in [0u32, 0x100] {
        for value in 0..8u32 {
            let raw = RawStyle { align_items: value | safe, align_self: value | safe, ..base };
            let style = decode(&raw).unwrap();
            assert_eq!((style.layout.align_items_safe, style.layout.align_self_safe), (safe != 0, safe != 0));
            let back = raw_style(&style);
            assert_eq!((back.align_items, back.align_self), (value | safe, value | safe));
        }
        for value in 0..9u32 {
            let raw = RawStyle { align_content: value | safe, justify_content: value | safe, ..base };
            let style = decode(&raw).unwrap();
            assert_eq!((style.layout.align_content_safe, style.layout.justify_content_safe), (safe != 0, safe != 0));
            let back = raw_style(&style);
            assert_eq!((back.align_content, back.justify_content), (value | safe, value | safe));
        }
    }
    // `LF_UI_ALIGN_UNSAFE` on `align_content` (document ABI 52); `justify_content` has none.
    let spills = decode(&RawStyle { align_content: 0x202, ..base }).unwrap();
    assert!(spills.layout.align_content_unsafe && !spills.layout.align_content_safe);
    assert_eq!(raw_style(&spills).align_content, 0x202);
    assert!(decode(&RawStyle { justify_content: 0x202, ..base }).is_none());
    let baselines = decode(&RawStyle { align_content: 7, justify_content: 8, ..base }).unwrap();
    assert_eq!(
        (baselines.layout.align_content, baselines.layout.justify_content),
        (AlignContent::Baseline, JustifyContent::LastBaseline)
    );
    for malformed in [8u32, 0x400, 0x108, 0x208, 1 << 31] {
        assert!(decode(&RawStyle { align_items: malformed, ..base }).is_none(), "align_items {malformed:#x}");
        assert!(decode(&RawStyle { align_self: malformed, ..base }).is_none(), "align_self {malformed:#x}");
    }
    for malformed in [9u32, 0x400, 0x109, 0x209, 1 << 31] {
        assert!(decode(&RawStyle { align_content: malformed, ..base }).is_none(), "align_content {malformed:#x}");
    }
    for malformed in [9u32, 0x200, 0x109, 1 << 31] {
        assert!(decode(&RawStyle { justify_content: malformed, ..base }).is_none(), "justify_content {malformed:#x}");
    }
    // `LF_UI_ALIGN_UNSAFE` on `align_content`, not on `justify_content`.
    let over = decode(&RawStyle { align_content: 0x202, ..base }).unwrap();
    assert!(over.layout.align_content_unsafe && !over.layout.align_content_safe);
    assert_eq!((over.layout.align_content, raw_style(&over).align_content), (AlignContent::Center, 0x202));
    assert!(decode(&RawStyle { justify_content: 0x202, ..base }).is_none());
    // `wrap`: 3 is `balance`, 4 `wrap-reverse balance`.
    for (word, count) in [(3u32, 0u16), (4, 0), (4 | 2 << 16, 2), (3 | 1 << 16, 1), (3 | 7 << 16, 7), (0xffff << 16, 0xffff), (1 | 2 << 16, 2)] {
        let style = decode(&RawStyle { wrap: word, ..base }).unwrap();
        assert_eq!(style.layout.flex_line_count, count);
        assert_eq!(raw_style(&style).wrap, word);
    }
    for malformed in [5u32, 0x100, 0x8003, 5 | 1 << 16] {
        assert!(decode(&RawStyle { wrap: malformed, ..base }).is_none(), "wrap {malformed:#x}");
    }
}

/// Lot 48: `float_side` carries `initial-letter` above its low byte, the size in 64ths of a line in bits 8 to 23
/// (from 64) and the sink in bits 24 to 31 (from 1). It decodes and encodes back, beside a float too (document ABI
/// 52); a size under a line, a size without a sink or a sink without a size is malformed.
#[test]
fn float_side_carries_initial_letter() {
    use crate::flex::InitialLetter;
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let decode = |float_side: u32| decode_style(&RawStyle { float_side, ..base }, FIELD_ALL, semantic_fields::ALL);
    assert_eq!(decode(0).unwrap().layout.initial_letter, None);
    assert_eq!(decode(1).unwrap().layout.initial_letter, None);
    // `initial-letter: 3` (sink 3), `2 1`, `2.5 2`, the largest.
    for (size_64ths, sink) in [(192u16, 3u8), (128, 1), (160, 2), (64, 1), (u16::MAX, u8::MAX), (64, 7)] {
        let word = u32::from(size_64ths) << 8 | u32::from(sink) << 24;
        let style = decode(word).unwrap();
        assert_eq!(style.layout.initial_letter, Some(InitialLetter { size_64ths, sink }));
        assert_eq!(style.layout.float, Float::None);
        assert_eq!(raw_style(&style).float_side, word);
        let floating = decode(word | 1).unwrap();
        assert_eq!((floating.layout.initial_letter, floating.layout.float), (style.layout.initial_letter, Float::Left));
        assert_eq!(raw_style(&floating).float_side, word | 1);
    }
    for malformed in [63u32 << 8 | 1 << 24, 192 << 8, 3 << 24, 1 | 192 << 8, 3] {
        assert!(decode(malformed).is_none(), "{malformed:#x}");
    }
}

/// Lot 48, the last fields. `overflow`'s bits 12 to 31: `scrollbar-gutter` and `overflow-clip-margin`;
/// `table_layout`'s bits 12 to 15: `border-style: hidden` sides; `text_flags`' bits 16 to 18: `text-orientation` and
/// `text-combine-upright`; `lf_ui_multicol`'s `column_height` and `column-wrap` flags. Each decodes and encodes back,
/// and its malformed values are refused.
#[test]
fn lot_48_last_fields_round_trip_and_refuse_their_malformed_values() {
    use crate::flex::{ClipMarginEdge, ColumnWrap, OverflowClipMargin, ScrollbarGutter, multicol_flags};
    use crate::text::TextOrientation;
    let base = fixed_raw(10.0, 10.0, 0.0, 0.0, false, 0);
    let decode = |raw: &RawStyle| decode_style(raw, FIELD_ALL, semantic_fields::ALL);
    // scrollbar-gutter: stable (bit 12), both-edges (bit 13, with stable only).
    let stable = decode(&RawStyle { overflow: 2 | 1 << 12, ..base }).unwrap();
    assert_eq!(stable.layout.scrollbar_gutter, ScrollbarGutter { stable: true, both_edges: false, on_right: false });
    let both = decode(&RawStyle { overflow: 3 << 12, ..base }).unwrap();
    assert_eq!(both.layout.scrollbar_gutter, ScrollbarGutter { stable: true, both_edges: true, on_right: false });
    assert_eq!(raw_style(&both).overflow, 3 << 12);
    // A window's bar, on its right (3 in bits 14 and 15), beside a kept gutter or not; with a length, malformed.
    for word in [3 | 3 << 14, 3 | 1 << 12 | 3 << 14] {
        let window = decode(&RawStyle { overflow: word, ..base }).unwrap();
        assert!(window.layout.scrollbar_gutter.on_right && raw_style(&window).overflow == word);
    }
    assert!(decode(&RawStyle { overflow: 3 | 3 << 14 | 1 << 16, ..base }).is_none());
    // overflow-clip-margin: content-box 20px (1 280 64ths); border-box, the longest length.
    let word = 4 | 1 << 14 | 1_280 << 16;
    let clip = decode(&RawStyle { overflow: word, ..base }).unwrap();
    assert_eq!(
        clip.layout.overflow_clip_margin,
        OverflowClipMargin { edge: ClipMarginEdge::ContentBox, length_64ths: 1_280 }
    );
    assert_eq!(raw_style(&clip).overflow, word);
    let longest = 4 | 2 << 14 | 0xffff << 16;
    assert_eq!(raw_style(&decode(&RawStyle { overflow: longest, ..base }).unwrap()).overflow, longest);
    // border-style: hidden, side by side, on any box.
    for sides in 0..16u32 {
        let style = decode(&RawStyle { table_layout: sides << 12, ..base }).unwrap();
        assert_eq!(style.layout.table.hidden_borders, sides as u8);
        assert_eq!(raw_style(&style).table_layout, sides << 12);
    }
    let fixed = decode(&RawStyle { table_layout: 1 | 0b1010 << 12, ..base }).unwrap();
    assert!(fixed.layout.table.fixed && fixed.layout.table.hidden_borders == 0b1010);
    assert!(decode(&RawStyle { table_layout: 1 << 16, ..base }).is_none());
    assert!(decode(&RawStyle { table_layout: 1 << 10, ..base }).is_none());
    // text-orientation and text-combine-upright, on a text leaf.
    let text = RawStyle { content_kind: 3, font: 1, font_size: 16.0, ..base };
    for (flags, orientation, combine) in [
        (0u32, TextOrientation::Mixed, false),
        (1 << 16, TextOrientation::Upright, false),
        (2 << 16 | 1 << 18, TextOrientation::Sideways, true),
        (3 << 16, TextOrientation::MixedUpright, false),
        (1 << 18 | 1, TextOrientation::Mixed, true),
    ] {
        let style = decode(&RawStyle { text_flags: flags, ..text }).unwrap();
        let set = style.strut.unwrap().style;
        assert_eq!((set.orientation, set.combine_upright), (orientation, combine), "{flags:#x}");
        assert_eq!(raw_style(&style).text_flags, flags);
    }
    // line-break (bits 21 to 23) and tab-size (24 to 31: spaces and one, or pixels and 128).
    for (flags, line_break, tab) in [
        (1u32 << 21, LineBreak::Loose, TabSize::Spaces(8.0)),
        (4 << 21 | 5 << 24, LineBreak::Anywhere, TabSize::Spaces(4.0)),
        (3 << 21 | 1 << 24, LineBreak::Strict, TabSize::Spaces(0.0)),
        (1 << 31 | 40 << 24, LineBreak::Auto, TabSize::Pixels(40.0)),
    ] {
        let style = decode(&RawStyle { text_flags: flags, ..text }).unwrap();
        let wrap = style.strut.unwrap().style.wrap;
        assert_eq!((wrap.line_break, wrap.tab), (line_break, tab), "{flags:#x}");
        assert_eq!(raw_style(&style).text_flags, flags);
    }
    // What the flags cannot say of a text's tab size (all their bits) is in its `text_indent`: pixels, or a percentage of a
    // space. A box's own keeps its meaning.
    let leaf = RawStyle { content_kind: CONTENT_TEXT, text_flags: 0xFF << 24, ..text };
    let length = |unit, value| RawLength { unit, reserved: 0, value };
    for (indent, tab) in [
        (length(LENGTH_POINTS, 33.5), TabSize::Pixels(33.5)),
        (length(LENGTH_POINTS, 400.0), TabSize::Pixels(400.0)),
        (length(LENGTH_PERCENT, 250.0), TabSize::Spaces(2.5)),
        (length(LENGTH_PERCENT, 20000.0), TabSize::Spaces(200.0)),
    ] {
        let style = decode(&RawStyle { text_indent: indent, ..leaf }).unwrap();
        let set = style.text.as_ref().unwrap().style;
        assert_eq!((set.wrap.tab, set.indent), (tab, crate::text::TextIndent::NONE));
        let again = raw_style(&style);
        assert_eq!((again.text_flags, again.text_indent.unit, again.text_indent.value), (0xFF << 24, indent.unit, indent.value));
    }
    assert!(decode(&RawStyle { text_indent: length(LENGTH_POINTS, -1.0), ..leaf }).is_none());
    assert_eq!(decode(&leaf).unwrap().text.unwrap().style.wrap.tab, TabSize::Pixels(127.0));
    let block = decode(&RawStyle { text_flags: 0xFF << 24, text_indent: length(LENGTH_POINTS, 33.5), ..text }).unwrap().strut.unwrap().style;
    assert_eq!((block.wrap.tab, block.indent.px), (TabSize::Pixels(127.0), 33.5));
    for malformed in [3u32 << 19, 7 << 21] {
        assert!(decode(&RawStyle { text_flags: malformed, ..text }).is_none(), "{malformed:#x}");
    }
    // column-height and column-wrap.
    let columns = |height: f64, flags: u32| {
        decode_multicol(&RawMulticol { column_count: 2, column_height: height, flags, ..RawMulticol::default() })
    };
    let wrapped = columns(240.5, multicol_flags::WRAP_WRAP).unwrap();
    assert_eq!((wrapped.height, wrapped.wrap()), (240.5, ColumnWrap::Wrap));
    assert_eq!(columns(0.0, multicol_flags::WRAP_NOWRAP).unwrap().wrap(), ColumnWrap::NoWrap);
    assert_eq!(columns(-0.0, 0).unwrap().wrap(), ColumnWrap::Auto);
    for height in [-1.0, f64::NAN, f64::INFINITY, 1e300] {
        assert!(columns(height, 0).is_none(), "{height}");
    }
    assert!(columns(10.0, multicol_flags::WRAP).is_none());
    let avoid = columns(0.0, multicol_flags::AVOID_BREAK_BEFORE | multicol_flags::AVOID_BREAK_AFTER).unwrap();
    assert_eq!(avoid.flags, 0b1_1000_0000);
    // `box-decoration-break: clone` is bit 9; the bits past it are unknown.
    assert_eq!(columns(0.0, multicol_flags::DECORATION_CLONE).unwrap().flags, multicol_flags::DECORATION_CLONE);
    assert!(columns(0.0, 1 << 10).is_none());
}

/// `lf_ui_document_sticky_room`: where the flow puts a sticky box, its room and its insets, and each error, which leaves
/// `out` as it was.
#[test]
fn a_sticky_boxs_room_is_read_or_its_error_said() {
    let mut doc = Doc::new(0);
    let block = |mut operation: RawOperation| {
        operation.style.display = DISPLAYS.iter().position(|&entry| entry == (Display::Block, false)).unwrap() as u32;
        operation
    };
    let mut sticky = block(insert_op(inserted_ref(1), 40.0, 20.0, ROW, 4));
    sticky.style.position = 4;
    sticky.style.inset.top = RawLength { unit: sticky.style.width.unit, reserved: 0, value: 5.0 };
    doc.apply_ok(&[
        block(insert_op(RawNodeRef::default(), 100.0, 300.0, ROW, 1)),
        block(insert_op(inserted_ref(0), 100.0, 200.0, ROW, 2)),
        block(insert_op(inserted_ref(1), 100.0, 30.0, ROW, 3)),
        sticky,
    ]);
    let ids = doc.inserted[..4].to_vec();
    let untouched = [-7.0f64; 10];
    let read = |doc: &Doc, node: RawNodeId| {
        let mut out = untouched;
        // SAFETY: a live document and a writable array apart from it.
        let status = unsafe { lf_ui_document_sticky_room(doc.handle, node, out.as_mut_ptr()) };
        (status, out)
    };
    // 30 down in a box 100 by 200: 60 to its right and 150 below it.
    let (status, room) = read(&doc, ids[3]);
    assert_eq!((status, &room[..6]), (OK, &[0.0, 30.0, 0.0, 30.0, 60.0, 150.0][..]));
    assert_eq!(room[7], 5.0);
    assert!([room[6], room[8], room[9]].iter().all(|inset| inset.is_nan()), "{room:?}");
    let failed = |status: u32| (status, untouched);
    // SAFETY: null pointers and an overlap are refused before any read or write.
    unsafe {
        assert_eq!(lf_ui_document_sticky_room(doc.handle, ids[3], null_mut()), INVALID_ARGUMENT);
        let mut out = untouched;
        assert_eq!(lf_ui_document_sticky_room(null_mut(), ids[3], out.as_mut_ptr()), INVALID_ARGUMENT);
        assert_eq!(out, untouched);
        assert_eq!(lf_ui_document_sticky_room(doc.handle, ids[3], doc.handle.cast::<f64>()), INVALID_ARGUMENT);
    }
    assert_eq!(read(&doc, ids[2]), failed(INVALID_REFERENCE), "not sticky");
    assert_eq!(read(&Doc::new(0), ids[3]), failed(WRONG_DOCUMENT));
}

/// An inline box over two lines in a block 100 wide: three boxes 40 by 10 in it, two on its first line.
fn box_over_two_lines() -> (Doc, Vec<RawNodeId>) {
    let mut doc = Doc::new(0);
    let display = |mut operation: RawOperation, display: Display, inline: bool| {
        operation.style.display = DISPLAYS.iter().position(|&entry| entry == (display, inline)).unwrap() as u32;
        operation
    };
    let mut boxed = display(insert_op(inserted_ref(0), 0.0, 0.0, ROW, 2), Display::Block, true);
    boxed.style.width = RawLength::default();
    boxed.style.height = RawLength::default();
    let atom = display(insert_op(inserted_ref(1), 40.0, 10.0, ROW, 3), Display::FlowRoot, true);
    doc.apply_ok(&[display(insert_op(RawNodeRef::default(), 100.0, 100.0, ROW, 1), Display::Block, false), boxed, atom, atom, atom]);
    let ids = doc.inserted[..5].to_vec();
    (doc, ids)
}

/// `lf_ui_document_is_at`: a point in the rectangle of a box over two lines and on neither is not on it; and each error, which
/// leaves `out` as it was.
#[test]
fn a_box_is_said_at_a_point_or_its_error() {
    let (mut doc, ids) = box_over_two_lines();
    let ask = |doc: &Doc, node: RawNodeId, (x, y): (f64, f64)| {
        let mut out = 7;
        // SAFETY: a live document and a writable slot apart from it.
        let status = unsafe { lf_ui_document_is_at(doc.handle, node, x, y, &mut out) };
        (status, out)
    };
    // (Without a font it is of no height on its lines, at 10 and at 20.)
    assert_eq!(ask(&doc, ids[1], (20.0, 15.0)), (OK, 0), "between its lines");
    assert_eq!(ask(&doc, ids[2], (20.0, 5.0)), (OK, 1));
    assert_eq!(ask(&doc, ids[2], (60.0, 5.0)), (OK, 0));
    assert_eq!(ask(&doc, ids[0], (99.0, 99.0)), (OK, 1));
    let failed = |status: u32| (status, 7);
    assert_eq!(ask(&doc, ids[0], (f64::NAN, 5.0)), failed(INVALID_ARGUMENT));
    assert_eq!(ask(&doc, RawNodeId::default(), (5.0, 5.0)), failed(WRONG_DOCUMENT));
    // SAFETY: refused before any read or write.
    unsafe {
        assert_eq!(lf_ui_document_is_at(doc.handle, ids[0], 5.0, 5.0, null_mut()), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_is_at(null_mut(), ids[0], 5.0, 5.0, &mut 0), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_is_at(doc.handle, ids[0], 5.0, 5.0, doc.handle.cast()), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_hold_layout(doc.handle, 1), OK);
    }
    doc.apply_ok(&[remove_op(existing(ids[4]))]);
    assert_eq!(ask(&doc, ids[4], (5.0, 5.0)), failed(STALE_ID));
    assert_eq!(ask(&doc, ids[0], (5.0, 5.0)), failed(STALE_REVISION));
}

/// `lf_ui_document_read_client_rects`: a box for each line, their count alone when there is no room for them; and each error.
#[test]
fn client_rects_are_read_or_their_error_said() {
    let (mut doc, ids) = box_over_two_lines();
    let ask = |doc: &Doc, node: RawNodeId, room: usize| {
        let (mut rects, mut count) = ([[-7.0f64; 4]; 4], 7);
        // SAFETY: a live document, and writable ranges apart from it.
        let status = unsafe { lf_ui_document_read_client_rects(doc.handle, node, rects.as_mut_ptr().cast(), room as u32, &mut count) };
        (status, count, rects[..room].to_vec())
    };
    let untouched = [-7.0f64; 4];
    assert_eq!(ask(&doc, ids[1], 2), (OK, 2, vec![[0.0, 10.0, 80.0, 0.0], [0.0, 20.0, 40.0, 0.0]]));
    assert_eq!(ask(&doc, ids[1], 1), (BUFFER_TOO_SMALL, 2, vec![untouched]));
    assert_eq!(ask(&doc, ids[1], 0), (BUFFER_TOO_SMALL, 2, Vec::new()));
    assert_eq!(ask(&doc, ids[4], 2), (OK, 1, vec![[0.0, 10.0, 40.0, 10.0], untouched]));
    assert_eq!(ask(&doc, RawNodeId::default(), 1), (WRONG_DOCUMENT, 7, vec![untouched]));
    let (mut rects, mut count) = ([0.0f64; 8], 7);
    let within = (&raw mut rects[1]).cast::<u32>();
    // SAFETY: refused before any read or write, but the third, which asks for the count alone.
    unsafe {
        assert_eq!(lf_ui_document_read_client_rects(null_mut(), ids[1], rects.as_mut_ptr(), 2, &mut count), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_read_client_rects(doc.handle, ids[1], null_mut(), 2, &mut count), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_read_client_rects(doc.handle, ids[1], null_mut(), 0, &mut count), BUFFER_TOO_SMALL);
        assert_eq!(lf_ui_document_read_client_rects(doc.handle, ids[1], rects.as_mut_ptr(), 2, null_mut()), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_read_client_rects(doc.handle, ids[1], rects.as_mut_ptr(), 2, within), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_read_client_rects(doc.handle, ids[1], doc.handle.cast(), 2, &mut count), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_hold_layout(doc.handle, 1), OK);
    }
    assert_eq!(count, 2);
    doc.apply_ok(&[remove_op(existing(ids[4]))]);
    assert_eq!(ask(&doc, ids[4], 1), (STALE_ID, 7, vec![untouched]));
    assert_eq!(ask(&doc, ids[1], 1), (STALE_REVISION, 7, vec![untouched]));
}

/// `lf_ui_document_read_parts`: the fragments of a scaled box over two columns, none for a box drawn at once, their count alone
/// when there is no room for them; and each error.
#[test]
fn parts_are_read_or_their_error_said() {
    let mut doc = Doc::new(0);
    let block = |mut operation: RawOperation| {
        operation.style.display = DISPLAYS.iter().position(|&entry| entry == (Display::Block, false)).unwrap() as u32;
        // (`stretch`: with another a block is a context of its own, which the columns keep whole.)
        operation.style.align_content = 3;
        operation
    };
    let mut columns = block(insert_op(RawNodeRef::default(), 100.0, 50.0, ROW, 1));
    columns.extras = extras::MULTICOL;
    columns.multicol = RawMulticol { column_count: 2, flags: crate::flex::multicol_flags::FILL_AUTO, ..RawMulticol::default() };
    let mut scaled = block(insert_op(inserted_ref(0), 30.0, 80.0, ROW, 2));
    scaled.style.transform = [2.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    doc.apply_ok(&[columns, scaled, block(insert_op(inserted_ref(1), 10.0, 70.0, ROW, 3))]);
    let ids = doc.inserted[..3].to_vec();
    let ask = |doc: &Doc, node: RawNodeId, room: usize| {
        let (mut parts, mut count) = ([[-7.0f64; 4]; 4], 7);
        // SAFETY: a live document, and writable ranges apart from it.
        let status = unsafe { lf_ui_document_read_parts(doc.handle, node, parts.as_mut_ptr().cast(), room as u32, &mut count) };
        (status, count, parts[..room].to_vec())
    };
    let untouched = [-7.0f64; 4];
    assert_eq!(ask(&doc, ids[1], 2), (OK, 2, vec![[0.0, 0.0, 30.0, 50.0], [50.0, 0.0, 30.0, 30.0]]));
    assert_eq!(ask(&doc, ids[1], 1), (BUFFER_TOO_SMALL, 2, vec![untouched]));
    assert_eq!(ask(&doc, ids[1], 0), (BUFFER_TOO_SMALL, 2, Vec::new()));
    assert_eq!(ask(&doc, ids[2], 1), (OK, 0, vec![untouched]), "broken, and not transformed itself");
    assert_eq!(ask(&doc, RawNodeId::default(), 1), (WRONG_DOCUMENT, 7, vec![untouched]));
    let (mut parts, mut count) = ([0.0f64; 8], 7);
    let within = (&raw mut parts[1]).cast::<u32>();
    // SAFETY: refused before any read or write, but the third, which asks for the count alone.
    unsafe {
        assert_eq!(lf_ui_document_read_parts(null_mut(), ids[1], parts.as_mut_ptr(), 2, &mut count), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_read_parts(doc.handle, ids[1], null_mut(), 2, &mut count), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_read_parts(doc.handle, ids[1], null_mut(), 0, &mut count), BUFFER_TOO_SMALL);
        assert_eq!(lf_ui_document_read_parts(doc.handle, ids[1], parts.as_mut_ptr(), 2, null_mut()), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_read_parts(doc.handle, ids[1], parts.as_mut_ptr(), 2, within), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_read_parts(doc.handle, ids[1], doc.handle.cast(), 2, &mut count), INVALID_ARGUMENT);
        assert_eq!(lf_ui_document_hold_layout(doc.handle, 1), OK);
    }
    assert_eq!(count, 2);
    doc.apply_ok(&[remove_op(existing(ids[2]))]);
    assert_eq!(ask(&doc, ids[2], 1), (STALE_ID, 7, vec![untouched]));
    assert_eq!(ask(&doc, ids[1], 1), (STALE_REVISION, 7, vec![untouched]));
}

/// `lf_ui_document_inline_containing_block`: the block of an inline box over two lines, and each error, which leaves `out`
/// as it was.
#[test]
fn an_inline_containing_block_is_read_or_its_error_said() {
    let mut doc = Doc::new(0);
    let display = |mut operation: RawOperation, display: Display, inline: bool| {
        operation.style.display = DISPLAYS.iter().position(|&entry| entry == (display, inline)).unwrap() as u32;
        operation
    };
    let mut boxed = display(insert_op(inserted_ref(0), 0.0, 0.0, ROW, 2), Display::Block, true);
    boxed.style.width = RawLength::default();
    boxed.style.height = RawLength::default();
    let atom = |parent: u32| display(insert_op(inserted_ref(parent), 40.0, 10.0, ROW, 3), Display::FlowRoot, true);
    let absolute = |parent: u32| {
        let mut operation = insert_op(inserted_ref(parent), 1.0, 1.0, ROW, 4);
        operation.style.position = 1;
        operation
    };
    let mut gone = boxed;
    gone.style.display = 2; // display: none
    doc.apply_ok(&[
        display(insert_op(RawNodeRef::default(), 100.0, 100.0, ROW, 1), Display::Block, false),
        boxed,
        atom(1),
        atom(1),
        atom(1),
        boxed,
        gone,
        atom(6),
        boxed,
        atom(8),
        absolute(1),
    ]);
    let ids = doc.inserted[..11].to_vec();
    let untouched = [-7.0f64; 4];
    let read = |doc: &Doc, node: RawNodeId| {
        let mut out = untouched;
        // SAFETY: a live document and a writable array apart from it.
        let status = unsafe { lf_ui_document_inline_containing_block(doc.handle, node, out.as_mut_ptr()) };
        (status, out)
    };
    // (Three boxes 40 wide in 100: from the first line's start to the second one's 40.)
    let (status, block) = read(&doc, ids[1]);
    assert_eq!((status, block), (OK, [0.0, 10.0, 40.0, 10.0]));
    let failed = |status: u32| (status, untouched);
    // SAFETY: null pointers are refused before any read or write.
    unsafe {
        assert_eq!(lf_ui_document_inline_containing_block(doc.handle, ids[1], null_mut()), INVALID_ARGUMENT);
        let mut out = untouched;
        assert_eq!(lf_ui_document_inline_containing_block(null_mut(), ids[1], out.as_mut_ptr()), INVALID_ARGUMENT);
        assert_eq!(out, untouched);
        let within = doc.handle.cast::<f64>();
        assert_eq!(lf_ui_document_inline_containing_block(doc.handle, ids[1], within), INVALID_ARGUMENT);
    }
    assert_eq!(read(&doc, ids[0]), failed(INVALID_REFERENCE), "a block");
    assert_eq!(read(&doc, ids[2]), failed(INVALID_REFERENCE), "an inline-block");
    assert_eq!(read(&doc, ids[5]), failed(INVALID_REFERENCE), "an empty inline box");
    assert_eq!(read(&doc, ids[8]), failed(INVALID_REFERENCE), "one without an absolute box");
    assert_eq!(read(&doc, ids[6]), failed(INVALID_REFERENCE), "one not displayed");
    let mut other = Doc::new(0);
    assert_eq!(read(&other, ids[1]), failed(WRONG_DOCUMENT));
    other.apply_ok(&[insert_op(RawNodeRef::default(), 1.0, 1.0, ROW, 1)]);
    assert_eq!(read(&other, RawNodeId::default()), failed(WRONG_DOCUMENT));
    // A change waiting for its layout, then laid out.
    // SAFETY: the test owns the handle exclusively.
    assert_eq!(unsafe { lf_ui_document_hold_layout(doc.handle, 1) }, OK);
    doc.apply_ok(&[width_op(existing(ids[0]), 200.0)]);
    assert_eq!(read(&doc, ids[1]), failed(STALE_REVISION));
    // SAFETY: as above.
    assert_eq!(unsafe { lf_ui_document_hold_layout(doc.handle, 0) }, OK);
    doc.apply_ok(&[]);
    let (status, block) = read(&doc, ids[1]);
    assert_eq!((status, block[2]), (OK, 120.0), "one line of the three");
    // After a panic.
    // SAFETY: the test owns the handle exclusively.
    unsafe { (*doc.handle).state_mut().panic_while_staging = true };
    assert_eq!(doc.apply(&[color_op(existing(ids[0]), 2)]).0, PANIC);
    assert_eq!(read(&doc, ids[1]), failed(DOCUMENT_POISONED));
    let mut doc = Doc::new(0);
    doc.apply_ok(&[insert_op(RawNodeRef::default(), 10.0, 10.0, ROW, 1), insert_op(inserted_ref(0), 1.0, 1.0, ROW, 1)]);
    let removed = doc.inserted[1];
    doc.apply_ok(&[remove_op(existing(removed))]);
    assert_eq!(read(&doc, removed), failed(STALE_ID));
}
