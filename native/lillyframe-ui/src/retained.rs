//! Pure-Rust retained fixed-box model, transactional mutation core and selective layout.
//!
//! This module has no FFI (see `ffi/document.rs`), renderer, DOM, CSS, focus or input surface.
//! Boxes are placed with the same rule as the stateless layout (`layout::place_child`), but only
//! where a batch can have changed them; see `UiDocument`.
#![forbid(unsafe_code)]

use std::cell::OnceCell;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::layout::{COLUMN, MAX_DEPTH, MAX_NODES, ROW, check_box, place_child, validate_node};
use crate::{LayoutError, UiNode, UiRect};
// Only the test-only consistency check (and the tests, through `super::*`) flatten trees.
#[cfg(test)]
use crate::layout::ROOT;

pub(crate) const MAX_OPERATIONS: usize = 10_000;
/// Bound cumulative removed-node visits and move ancestry checks in one transaction.
const MAX_TRANSACTION_WORK: usize = MAX_NODES * MAX_DEPTH as usize;

static NEXT_DOCUMENT_EPOCH: AtomicU64 = AtomicU64::new(1);

/// Stable only within one loaded module process and one document epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId {
    epoch: u64,
    slot: u32,
    generation: u32,
}

impl NodeId {
    /// The arena slot, useful for diagnostics but not as a standalone identity.
    pub const fn slot(self) -> u32 {
        self.slot
    }

    /// The slot generation, useful for diagnostics but not as a standalone identity.
    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// The process-unique document epoch this identifier belongs to (never zero).
    pub const fn document(self) -> u64 {
        self.epoch
    }

    /// Rebuild an identifier from its ABI parts. Validity is checked when the identifier is used.
    pub(crate) const fn from_parts(epoch: u64, slot: u32, generation: u32) -> Self {
        Self {
            epoch,
            slot,
            generation,
        }
    }
}

/// Fixed-box direction, matching the existing layout algorithm's row/column subset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Row,
    Column,
}

/// Explicit style supported by this retained fixed-box model.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub width: f64,
    pub height: f64,
    pub padding: f64,
    pub gap: f64,
    pub direction: Direction,
    /// Packed RGBA exactly as consumed by the existing stateless layout API.
    pub rgba: u32,
}

impl Style {
    fn canonicalized(mut self) -> Self {
        // Padding and gap permit signed zero numerically; store only positive zero.
        if self.padding == 0.0 {
            self.padding = 0.0;
        }
        if self.gap == 0.0 {
            self.gap = 0.0;
        }
        self
    }

    fn as_node(self, parent_index: u32) -> UiNode {
        UiNode {
            parent_index,
            direction: match self.direction {
                Direction::Row => ROW,
                Direction::Column => COLUMN,
            },
            width: self.width,
            height: self.height,
            padding: self.padding,
            gap: self.gap,
            rgba: self.rgba,
            reserved: 0,
        }
    }
}

/// A field-wise patch. `None` means leave that field unchanged; an empty patch is a no-op.
#[derive(Clone, Copy, Debug, Default)]
pub struct StylePatch {
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub padding: Option<f64>,
    pub gap: Option<f64>,
    pub direction: Option<Direction>,
    pub rgba: Option<u32>,
}

impl StylePatch {
    fn apply(self, style: &mut Style) {
        if let Some(value) = self.width {
            style.width = value;
        }
        if let Some(value) = self.height {
            style.height = value;
        }
        if let Some(value) = self.padding {
            style.padding = if value == 0.0 { 0.0 } else { value };
        }
        if let Some(value) = self.gap {
            style.gap = if value == 0.0 { 0.0 } else { value };
        }
        if let Some(value) = self.direction {
            style.direction = value;
        }
        if let Some(value) = self.rgba {
            style.rgba = value;
        }
    }
}

/// A stable document ID or the operation index of an earlier `Insert` in this batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeRef {
    Existing(NodeId),
    /// Index into the `Mutation` slice; it must name a preceding `Insert` operation.
    Inserted(usize),
}

/// Exactly the four mutation kinds supported by this safe Rust prototype.
#[derive(Clone, Copy, Debug)]
pub enum Mutation {
    Insert {
        parent: Option<NodeRef>,
        /// Insert immediately before this direct child, or append when absent.
        before: Option<NodeRef>,
        style: Style,
    },
    Patch {
        target: NodeRef,
        fields: StylePatch,
    },
    Move {
        target: NodeRef,
        parent: NodeRef,
        /// Insert immediately before this direct child, or append when absent.
        before: Option<NodeRef>,
    },
    RemoveSubtree {
        target: NodeRef,
    },
}

/// Errors are returned before any committed model, IDs, revisions, or output are changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetainedError {
    AllocationFailed,
    StaleRevision { expected: u64, actual: u64 },
    RevisionExhausted,
    DocumentEpochExhausted,
    InvalidOperationCount,
    NodeLimit,
    DepthLimit,
    WorkLimit,
    InvalidReference,
    WrongDocument,
    StaleId,
    InvalidParent,
    InvalidAnchor,
    RootOperation,
    Cycle,
    GenerationExhausted,
    InvalidTree,
    InvalidStyle,
    GeometryLimit,
}

/// IDs returned by `Insert`, in insert-operation order. `None` means the inserted node was
/// removed later in that same batch and therefore was never published as a committed node.
#[derive(Debug, PartialEq, Eq)]
pub struct BatchResult {
    pub inserted_ids: Vec<Option<NodeId>>,
    pub document_revision: u64,
    pub scene_revision: u64,
}

/// One ordered absolute rectangle in a committed snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RetainedRect {
    pub id: NodeId,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rgba: u32,
}

/// Borrowed safe Rust snapshot; no native pointer or cross-thread ownership is exposed.
#[derive(Clone, Copy, Debug)]
pub struct Snapshot<'a> {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub rects: &'a [RetainedRect],
}

/// One renderer-facing display-list edit produced by a committed batch.
///
/// Replaying a batch's commands in order onto the previous painter-ordered display list yields the
/// new one. Structural commands come first, in operation order, and describe each intermediate step
/// (so runs and anchors refer to the list as it is when the command is applied). `Update` commands
/// follow them; each names a node that is live after the batch and carries its complete new box.
/// A run is a node and all its descendants, which are contiguous in painter (pre)order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SceneCommand {
    /// A new node placed immediately after `after` in painter order, or first when `after` is `None`.
    /// Its box arrives in a later `Update` of the same batch unless a later command removes it.
    Insert { node: NodeId, after: Option<NodeId> },
    /// Remove the painter-order run `first..=last` (a whole subtree).
    Remove { first: NodeId, last: NodeId },
    /// Move the painter-order run `first..=last` to immediately after `after` (never inside the run).
    Move {
        first: NodeId,
        last: NodeId,
        after: Option<NodeId>,
    },
    /// The node's absolute border box and color after the batch.
    Update {
        node: NodeId,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        rgba: u32,
    },
}

/// A failed transaction: the error and, when known, the operation and node that caused it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub error: RetainedError,
    /// Index of the operation being applied, or `None` for whole-batch and final validation errors.
    pub operation: Option<usize>,
    /// The node whose final style or geometry failed validation, when one is responsible.
    pub node: Option<NodeId>,
}

impl Failure {
    const fn of(error: RetainedError) -> Self {
        Self {
            error,
            operation: None,
            node: None,
        }
    }
}

/// Output sizes of a staged, not yet committed, batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Staged {
    pub inserted: usize,
    pub commands: usize,
}

/// Revisions after a commit and the layout work done by the committed batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BatchSummary {
    pub document_revision: u64,
    pub scene_revision: u64,
    /// Number of nodes whose box was computed by this batch's layout pass.
    pub placed: usize,
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    arena_changed: bool,
    scene_changed: bool,
    document_revision: u64,
    scene_revision: u64,
}

/// An absolute border box, compared bit for bit.
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Rect {
    fn same_bits(self, other: Self) -> bool {
        self.x.to_bits() == other.x.to_bits()
            && self.y.to_bits() == other.y.to_bits()
            && self.width.to_bits() == other.width.to_bits()
            && self.height.to_bits() == other.height.to_bits()
    }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    style: Style,
    parent: Option<u32>,
    first_child: Option<u32>,
    last_child: Option<u32>,
    previous_sibling: Option<u32>,
    next_sibling: Option<u32>,
    /// Absolute box; `None` only for a node inserted by the batch being staged, until it is placed.
    rect: Option<Rect>,
    /// Depth including the root (1), valid whenever `rect` is.
    depth: u32,
}

impl Node {
    fn same_links(&self, other: &Self) -> bool {
        self.parent == other.parent
            && self.first_child == other.first_child
            && self.last_child == other.last_child
            && self.previous_sibling == other.previous_sibling
            && self.next_sibling == other.next_sibling
    }
}

fn same_style(left: &Style, right: &Style) -> bool {
    left.width.to_bits() == right.width.to_bits()
        && left.height.to_bits() == right.height.to_bits()
        && left.padding.to_bits() == right.padding.to_bits()
        && left.gap.to_bits() == right.gap.to_bits()
        && left.direction == right.direction
        && left.rgba == right.rgba
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    generation: u32,
    retired: bool,
    node: Option<Node>,
}

/// Per-slot batch stamps. A stamp equal to the current batch number means "already done".
#[derive(Clone, Copy, Debug, Default)]
struct Marks {
    touched: u64,
    dirty: u64,
    placed: u64,
}

/// Bounded retained document.
///
/// The committed arena (`slots`, `free`, `root`, `live_count`) and the staged arena are equal
/// between batches. A batch edits only the staged arena and records every slot it touches, so
/// committing copies, and rolling back restores, just those slots: the cost of a batch is
/// proportional to what it changes, not to the size of the document.
///
/// Layout is selective. Mutations mark *dirty parents*, whose direct children must be placed
/// again (a child was inserted, removed or moved, a child or the parent itself was resized, or the
/// parent's padding, gap or direction changed). The pass visits dirty parents top-down and places
/// their children with the same rule as the stateless layout; it descends into a child's subtree
/// only when that child's box or depth actually changed. Subtrees whose boxes cannot change are
/// neither visited nor emitted.
pub struct UiDocument {
    epoch: u64,
    document_revision: u64,
    scene_revision: u64,
    root: Option<u32>,
    live_count: usize,
    slots: Vec<Slot>,
    free: Vec<u32>,

    staged_root: Option<u32>,
    staged_live_count: usize,
    staged_slots: Vec<Slot>,
    staged_free: Vec<u32>,

    // Per-batch journal. `marks.len() >= staged_slots.len()` always holds.
    batch: u64,
    marks: Vec<Marks>,
    touched: Vec<u32>,
    /// Committed and staged free lists agree on `..free_low_water` during a batch.
    free_low_water: usize,
    staging: bool,

    // Selective layout scratch.
    dirty: Vec<u32>,
    root_dirty: bool,
    order: Vec<(u32, u32)>,
    stack: Vec<u32>,
    walk: Vec<usize>,

    /// Lazily materialized committed scene for the borrowed Rust `snapshot()` API only. The C ABI
    /// reads the committed arena directly and never builds it.
    snapshot_cache: OnceCell<Vec<RetainedRect>>,

    // Reusable per-batch outputs: steady-state batches allocate nothing.
    inserted_by_op: Vec<Option<NodeId>>,
    inserted: Vec<Option<NodeId>>,
    commands: Vec<SceneCommand>,
    placed: usize,
    pending: Option<Pending>,

    // Pointer state: committed and staged hover chains, and the last batch's events.
    pointers: Vec<pointer::PointerState>,
    staged_pointers: Vec<pointer::PointerState>,
    events: Vec<PointerEvent>,

    #[cfg(test)]
    layout_invocations: u64,
    #[cfg(test)]
    fail_after_mutations: bool,
    /// Nodes whose box the last staged batch computed, in placement order.
    #[cfg(test)]
    placed_log: Vec<NodeId>,
    /// Check every commit and rollback against a full traversal and the stateless layout oracle.
    #[cfg(test)]
    pub(crate) verify_commits: bool,
}

impl UiDocument {
    /// Create an empty document with a process-unique epoch. Epochs do not survive module reloads.
    pub fn new() -> Result<Self, RetainedError> {
        let epoch = NEXT_DOCUMENT_EPOCH
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                current.checked_add(1)
            })
            .map_err(|_| RetainedError::DocumentEpochExhausted)?;
        Ok(Self {
            epoch,
            document_revision: 0,
            scene_revision: 0,
            root: None,
            live_count: 0,
            slots: Vec::new(),
            free: Vec::new(),
            staged_root: None,
            staged_live_count: 0,
            staged_slots: Vec::new(),
            staged_free: Vec::new(),
            batch: 0,
            marks: Vec::new(),
            touched: Vec::new(),
            free_low_water: 0,
            staging: false,
            dirty: Vec::new(),
            root_dirty: false,
            order: Vec::new(),
            stack: Vec::new(),
            walk: Vec::new(),
            snapshot_cache: OnceCell::new(),
            inserted_by_op: Vec::new(),
            inserted: Vec::new(),
            commands: Vec::new(),
            placed: 0,
            pending: None,
            pointers: Vec::new(),
            staged_pointers: Vec::new(),
            events: Vec::new(),
            #[cfg(test)]
            layout_invocations: 0,
            #[cfg(test)]
            fail_after_mutations: false,
            #[cfg(test)]
            placed_log: Vec::new(),
            #[cfg(test)]
            verify_commits: true,
        })
    }

    /// Reserve capacity for `nodes` live nodes in every node-scaled buffer, so that batches up to
    /// that size do not grow storage. Reservation never changes the committed document.
    pub fn reserve(&mut self, nodes: usize) -> Result<(), RetainedError> {
        if nodes > MAX_NODES {
            return Err(RetainedError::NodeLimit);
        }
        let failed = |_| RetainedError::AllocationFailed;
        self.slots.try_reserve(nodes).map_err(failed)?;
        self.staged_slots.try_reserve(nodes).map_err(failed)?;
        self.free.try_reserve(nodes).map_err(failed)?;
        self.staged_free.try_reserve(nodes).map_err(failed)?;
        self.marks.try_reserve(nodes).map_err(failed)?;
        self.touched.try_reserve(nodes).map_err(failed)?;
        self.dirty.try_reserve(nodes).map_err(failed)?;
        self.order.try_reserve(nodes).map_err(failed)?;
        self.stack.try_reserve(nodes).map_err(failed)?;
        self.walk.try_reserve(nodes).map_err(failed)?;
        self.commands.try_reserve(nodes).map_err(failed)
    }

    /// Current document revision. A model no-op does not advance it.
    pub const fn document_revision(&self) -> u64 {
        self.document_revision
    }

    /// Current ordered-rectangle/color revision. It advances only when snapshot contents change.
    pub const fn scene_revision(&self) -> u64 {
        self.scene_revision
    }

    /// Borrow the currently committed ordered rectangles and their revision metadata.
    ///
    /// The ordered vector is built on the first call after a scene change (one allocation); batch
    /// application never builds it.
    pub fn snapshot(&self) -> Snapshot<'_> {
        let rects = self
            .snapshot_cache
            .get_or_init(|| self.committed_scene().collect());
        Snapshot {
            document_revision: self.document_revision,
            scene_revision: self.scene_revision,
            rects,
        }
    }

    /// The committed scene in painter (pre)order, read directly from the committed arena.
    pub(crate) fn committed_scene(&self) -> CommittedScene<'_> {
        CommittedScene {
            slots: &self.slots,
            epoch: self.epoch,
            root: self.root,
            current: self.root,
            remaining: self.live_count,
        }
    }

    /// Apply one ordered transaction against an expected base revision.
    pub fn apply_batch(
        &mut self,
        expected_revision: u64,
        operations: &[Mutation],
    ) -> Result<BatchResult, RetainedError> {
        // The result vector is the only allocation of this convenience API; reserve it before any
        // state changes so a failed reservation cannot follow a commit.
        let insert_count = operations
            .iter()
            .filter(|operation| matches!(operation, Mutation::Insert { .. }))
            .count();
        let mut inserted_ids = Vec::new();
        if operations.len() <= MAX_OPERATIONS {
            inserted_ids
                .try_reserve_exact(insert_count)
                .map_err(|_| RetainedError::AllocationFailed)?;
        }
        self.stage_batch(expected_revision, operations)
            .map_err(|failure| failure.error)?;
        let summary = self.commit_staged();
        inserted_ids.extend_from_slice(&self.inserted);
        Ok(BatchResult {
            inserted_ids,
            document_revision: summary.document_revision,
            scene_revision: summary.scene_revision,
        })
    }

    /// Display-list edits of the last committed batch, empty when its scene did not change.
    pub fn last_scene_commands(&self) -> &[SceneCommand] {
        &self.commands
    }

    /// Identifiers inserted by the last committed batch, in insert-operation order.
    pub(crate) fn last_inserted(&self) -> &[Option<NodeId>] {
        &self.inserted
    }

    /// Number of live nodes in the committed document.
    pub fn live_count(&self) -> usize {
        self.live_count
    }

    /// Validate and stage a whole batch without committing it. The staged outputs can be inspected
    /// with `last_inserted` and `last_scene_commands`; then call `commit_staged` or `discard_staged`.
    /// Steady-state staging reuses document-owned scratch and allocates nothing.
    pub(crate) fn stage_batch(
        &mut self,
        expected_revision: u64,
        operations: &[Mutation],
    ) -> Result<Staged, Failure> {
        self.discard_staged();
        if expected_revision != self.document_revision {
            return Err(Failure::of(RetainedError::StaleRevision {
                expected: expected_revision,
                actual: self.document_revision,
            }));
        }
        if operations.len() > MAX_OPERATIONS {
            return Err(Failure::of(RetainedError::InvalidOperationCount));
        }
        if operations.is_empty() {
            self.pending = Some(Pending {
                arena_changed: false,
                scene_changed: false,
                document_revision: self.document_revision,
                scene_revision: self.scene_revision,
            });
            return Ok(Staged {
                inserted: 0,
                commands: 0,
            });
        }
        let result = self.stage_operations(operations);
        if result.is_err() {
            self.discard_staged();
        }
        result
    }

    fn stage_operations(&mut self, operations: &[Mutation]) -> Result<Staged, Failure> {
        let insert_count = operations
            .iter()
            .filter(|operation| matches!(operation, Mutation::Insert { .. }))
            .count();
        // Clear first: resize keeps the previous batch's entries, which must never resolve.
        self.inserted_by_op.clear();
        self.inserted_by_op
            .try_reserve(operations.len())
            .map_err(|_| Failure::of(RetainedError::AllocationFailed))?;
        self.inserted_by_op.resize(operations.len(), None);
        self.inserted
            .try_reserve(insert_count)
            .map_err(|_| Failure::of(RetainedError::AllocationFailed))?;

        self.begin_staging().map_err(Failure::of)?;
        let mut work = 0usize;
        for (operation_index, operation) in operations.iter().enumerate() {
            self.stage_operation(operation_index, *operation, &mut work)
                .map_err(|error| Failure {
                    error,
                    operation: Some(operation_index),
                    node: None,
                })?;
        }

        #[cfg(test)]
        if self.fail_after_mutations {
            self.fail_after_mutations = false;
            return Err(Failure::of(RetainedError::AllocationFailed));
        }

        self.validate_touched()?;
        let (model_changed, structure_changed) = self.classify_touched();
        let mut scene_changed = false;
        let mut next_document_revision = self.document_revision;
        let mut next_scene_revision = self.scene_revision;
        if model_changed {
            next_document_revision = self
                .document_revision
                .checked_add(1)
                .ok_or(Failure::of(RetainedError::RevisionExhausted))?;
            self.layout_dirty()?;
            let updates = self.emit_updates()?;
            scene_changed = structure_changed || updates;
            if scene_changed {
                next_scene_revision = self
                    .scene_revision
                    .checked_add(1)
                    .ok_or(Failure::of(RetainedError::RevisionExhausted))?;
            }
        }

        for id in &mut self.inserted {
            if let Some(candidate_id) = *id
                && !staged_id_is_live(&self.staged_slots, self.epoch, candidate_id)
            {
                *id = None;
            }
        }
        if !scene_changed {
            // Edits that cancel out (or change only non-visual style) leave the display list as is.
            self.commands.clear();
        }
        // Make the commit infallible: reserve the committed arena's growth now.
        let failed = |_| Failure::of(RetainedError::AllocationFailed);
        self.slots
            .try_reserve(self.staged_slots.len() - self.slots.len())
            .map_err(failed)?;
        self.free
            .try_reserve(self.staged_free.len().saturating_sub(self.free.len()))
            .map_err(failed)?;
        self.pending = Some(Pending {
            arena_changed: true,
            scene_changed,
            document_revision: next_document_revision,
            scene_revision: next_scene_revision,
        });
        Ok(Staged {
            inserted: self.inserted.len(),
            commands: self.commands.len(),
        })
    }

    fn begin_staging(&mut self) -> Result<(), RetainedError> {
        self.batch = self
            .batch
            .checked_add(1)
            .ok_or(RetainedError::RevisionExhausted)?;
        self.staging = true;
        self.touched.clear();
        self.dirty.clear();
        self.root_dirty = false;
        self.free_low_water = self.free.len();
        #[cfg(test)]
        self.placed_log.clear();
        Ok(())
    }

    fn stage_operation(
        &mut self,
        operation_index: usize,
        operation: Mutation,
        work: &mut usize,
    ) -> Result<(), RetainedError> {
        match operation {
            Mutation::Insert {
                parent,
                before,
                style,
            } => {
                let style = style.canonicalized();
                let parent_slot = match parent {
                    Some(parent_ref) => Some(self.resolve_staged(parent_ref, operation_index)?),
                    None => None,
                };
                let before_slot = match before {
                    Some(before_ref) => Some(self.resolve_staged(before_ref, operation_index)?),
                    None => None,
                };
                let slot = self.insert_staged(parent_slot, before_slot, style, work)?;
                match parent_slot {
                    Some(parent) => self.mark_dirty(parent)?,
                    None => self.root_dirty = true,
                }
                let id = self.id_for_staged(slot);
                self.inserted_by_op[operation_index] = Some(id);
                self.inserted.push(Some(id));
            }
            Mutation::Patch { target, fields } => {
                let slot = self.resolve_staged(target, operation_index)?;
                let node = self.staged_slots[slot as usize]
                    .node
                    .ok_or(RetainedError::StaleId)?;
                let mut style = node.style;
                fields.apply(&mut style);
                if !same_style(&node.style, &style) {
                    self.node_mut(slot)?.style = style;
                    let resized = node.style.width.to_bits() != style.width.to_bits()
                        || node.style.height.to_bits() != style.height.to_bits();
                    let children_moved = node.style.padding.to_bits() != style.padding.to_bits()
                        || node.style.gap.to_bits() != style.gap.to_bits()
                        || node.style.direction != style.direction;
                    if resized {
                        // Later siblings may shift, and the node must still fit its parent.
                        match node.parent {
                            Some(parent) => self.mark_dirty(parent)?,
                            None => self.root_dirty = true,
                        }
                    }
                    if resized || children_moved {
                        // Children must be re-placed, or at least re-checked against the new box.
                        self.mark_dirty(slot)?;
                    }
                }
            }
            Mutation::Move {
                target,
                parent,
                before,
            } => {
                let target_slot = self.resolve_staged(target, operation_index)?;
                let parent_slot = self.resolve_staged(parent, operation_index)?;
                let before_slot = match before {
                    Some(before_ref) => Some(self.resolve_staged(before_ref, operation_index)?),
                    None => None,
                };
                self.move_staged(target_slot, parent_slot, before_slot, work)?;
            }
            Mutation::RemoveSubtree { target } => {
                let target_slot = self.resolve_staged(target, operation_index)?;
                self.remove_subtree_staged(target_slot, work)?;
            }
        }
        Ok(())
    }

    /// Record that a staged slot differs, or may differ, from its committed copy.
    fn touch(&mut self, slot: u32) -> Result<(), RetainedError> {
        let index = slot as usize;
        if self.marks.len() <= index {
            self.marks
                .try_reserve(index + 1 - self.marks.len())
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.marks.resize(index + 1, Marks::default());
        }
        if self.marks[index].touched != self.batch {
            self.touched
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.marks[index].touched = self.batch;
            self.touched.push(slot);
        }
        Ok(())
    }

    /// Mutable staged node, journaled first.
    fn node_mut(&mut self, slot: u32) -> Result<&mut Node, RetainedError> {
        self.touch(slot)?;
        self.staged_slots[slot as usize]
            .node
            .as_mut()
            .ok_or(RetainedError::InvalidTree)
    }

    fn mark_dirty(&mut self, slot: u32) -> Result<(), RetainedError> {
        self.touch(slot)?;
        let mark = &mut self.marks[slot as usize];
        if mark.dirty != self.batch {
            mark.dirty = self.batch;
            self.dirty
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.dirty.push(slot);
        }
        Ok(())
    }

    /// Structure and style validation of the final staged tree, limited to touched nodes: an
    /// untouched node's links, style and neighbors are those already validated at its commit.
    fn validate_touched(&self) -> Result<(), Failure> {
        match self.staged_root {
            Some(root) => {
                if self.staged_slots[root as usize]
                    .node
                    .is_none_or(|node| node.parent.is_some())
                {
                    return Err(Failure::of(RetainedError::InvalidTree));
                }
            }
            None if self.staged_live_count != 0 => {
                return Err(Failure::of(RetainedError::InvalidTree));
            }
            None => {}
        }
        let Some(root) = self.staged_root else {
            return Ok(());
        };
        for &slot in &self.touched {
            let Some(node) = self.staged_slots[slot as usize].node else {
                continue;
            };
            validate_tree_links(&self.staged_slots, root, slot, node).map_err(Failure::of)?;
            validate_node(&node.style.as_node(0)).map_err(|error| Failure {
                error: map_layout_error(error),
                operation: None,
                node: Some(self.id_for_staged(slot)),
            })?;
        }
        Ok(())
    }

    /// (model changed, structure changed), comparing touched staged slots with committed ones.
    fn classify_touched(&self) -> (bool, bool) {
        let mut model = false;
        for &slot in &self.touched {
            let staged = &self.staged_slots[slot as usize];
            let committed = self.slots.get(slot as usize);
            match (committed.and_then(|slot| slot.node), staged.node) {
                (None, None) => {}
                (Some(old), Some(new))
                    if committed
                        .is_some_and(|old_slot| old_slot.generation == staged.generation)
                        && old.same_links(&new) =>
                {
                    model |= !same_style(&old.style, &new.style);
                }
                _ => return (true, true),
            }
        }
        (model, false)
    }

    /// Place what the batch made dirty, top-down. Nodes whose box this computes are counted in
    /// `placed`; a child's subtree is entered only when the child's box or depth changed.
    fn layout_dirty(&mut self) -> Result<(), Failure> {
        #[cfg(test)]
        {
            self.layout_invocations = self.layout_invocations.saturating_add(1);
        }
        let Some(root) = self.staged_root else {
            return Ok(());
        };
        if self.root_dirty {
            let node = self.staged_node(root)?;
            let rect = Rect {
                x: 0.0,
                y: 0.0,
                width: node.style.width,
                height: node.style.height,
            };
            check_box(rect.x, rect.y, rect.width, rect.height)
                .map_err(|error| self.failure_at(root, error))?;
            self.count_placed(root);
            self.set_placement(root, node, rect, 1)?;
        }

        // Exact current depth of every live dirty parent; process shallow ones first so that a
        // parent's own box is final before its children are placed.
        self.order.clear();
        self.order
            .try_reserve(self.dirty.len())
            .map_err(|_| Failure::of(RetainedError::AllocationFailed))?;
        for index in 0..self.dirty.len() {
            let slot = self.dirty[index];
            if self.staged_slots[slot as usize].node.is_some() {
                let depth = self.staged_depth(slot)?;
                self.order.push((depth, slot));
            }
        }
        self.order.sort_unstable();
        for index in 0..self.order.len() {
            let (_, slot) = self.order[index];
            if self.marks[slot as usize].placed != self.batch {
                self.place_below(slot)?;
            }
        }
        Ok(())
    }

    fn place_below(&mut self, start: u32) -> Result<(), Failure> {
        let failed = |_| Failure::of(RetainedError::AllocationFailed);
        self.stack.clear();
        self.stack.try_reserve(1).map_err(failed)?;
        self.stack.push(start);
        while let Some(parent) = self.stack.pop() {
            self.marks[parent as usize].placed = self.batch;
            let node = self.staged_node(parent)?;
            let Some(mut child) = node.first_child else {
                continue;
            };
            let parent_rect = node.rect.ok_or(Failure::of(RetainedError::InvalidTree))?;
            let parent_box = UiRect {
                x: parent_rect.x,
                y: parent_rect.y,
                width: parent_rect.width,
                height: parent_rect.height,
                rgba: 0,
                node_index: 0,
            };
            let parent_style = node.style.as_node(0);
            let depth = node.depth + 1;
            let mut end = None;
            loop {
                if depth > MAX_DEPTH {
                    return Err(self.failure_at(child, LayoutError::DepthLimit));
                }
                let child_node = self.staged_node(child)?;
                let (width, height) = (child_node.style.width, child_node.style.height);
                let (x, y, child_end) = place_child(&parent_box, &parent_style, end, width, height)
                    .map_err(|error| self.failure_at(child, error))?;
                check_box(x, y, width, height).map_err(|error| self.failure_at(child, error))?;
                end = Some(child_end);
                self.count_placed(child);
                let rect = Rect {
                    x,
                    y,
                    width,
                    height,
                };
                let changed = child_node.depth != depth
                    || child_node.rect.is_none_or(|old| !old.same_bits(rect));
                if changed {
                    self.set_placement(child, child_node, rect, depth)?;
                    if child_node.first_child.is_some() {
                        self.stack.try_reserve(1).map_err(failed)?;
                        self.stack.push(child);
                    }
                }
                match child_node.next_sibling {
                    Some(next) => child = next,
                    None => break,
                }
            }
        }
        Ok(())
    }

    fn count_placed(&mut self, slot: u32) {
        self.placed += 1;
        #[cfg(test)]
        {
            let id = self.id_for_staged(slot);
            self.placed_log.push(id);
        }
        #[cfg(not(test))]
        let _ = slot;
    }

    fn set_placement(
        &mut self,
        slot: u32,
        node: Node,
        rect: Rect,
        depth: u32,
    ) -> Result<(), Failure> {
        if node.depth == depth && node.rect.is_some_and(|old| old.same_bits(rect)) {
            return Ok(());
        }
        let staged = self.node_mut(slot).map_err(Failure::of)?;
        staged.rect = Some(rect);
        staged.depth = depth;
        Ok(())
    }

    /// One `Update` per live touched node whose box or color differs from its committed copy, or
    /// that is new. Returns whether any was emitted.
    fn emit_updates(&mut self) -> Result<bool, Failure> {
        let mut emitted = false;
        for index in 0..self.touched.len() {
            let slot = self.touched[index];
            let Some(node) = self.staged_slots[slot as usize].node else {
                continue;
            };
            let id = self.id_for_staged(slot);
            let rect = node.rect.ok_or(Failure::of(RetainedError::InvalidTree))?;
            let unchanged = committed_node(&self.slots, self.epoch, id).is_some_and(|old| {
                old.style.rgba == node.style.rgba && old.rect.is_some_and(|old| old.same_bits(rect))
            });
            if !unchanged {
                self.push_command(SceneCommand::Update {
                    node: id,
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                    rgba: node.style.rgba,
                })
                .map_err(Failure::of)?;
                emitted = true;
            }
        }
        Ok(emitted)
    }

    fn staged_node(&self, slot: u32) -> Result<Node, Failure> {
        self.staged_slots[slot as usize]
            .node
            .ok_or(Failure::of(RetainedError::InvalidTree))
    }

    /// Depth of a live staged node in the final tree, by walking to the root.
    fn staged_depth(&self, slot: u32) -> Result<u32, Failure> {
        let mut depth = 1u32;
        let mut current = self.staged_node(slot)?;
        while let Some(parent) = current.parent {
            depth += 1;
            if depth > MAX_DEPTH {
                return Err(self.failure_at(slot, LayoutError::DepthLimit));
            }
            current = self.staged_node(parent)?;
        }
        Ok(depth)
    }

    fn failure_at(&self, slot: u32, error: LayoutError) -> Failure {
        Failure {
            error: map_layout_error(error),
            operation: None,
            node: Some(self.id_for_staged(slot)),
        }
    }

    /// Publish a staged batch. Infallible: everything that can fail happened while staging.
    pub(crate) fn commit_staged(&mut self) -> BatchSummary {
        if let Some(pending) = self.pending.take() {
            if pending.arena_changed {
                let committed_len = self.slots.len();
                // Capacity was reserved while staging.
                self.slots
                    .extend_from_slice(&self.staged_slots[committed_len..]);
                for &slot in &self.touched {
                    if (slot as usize) < committed_len {
                        self.slots[slot as usize] = self.staged_slots[slot as usize];
                    }
                }
                self.free.truncate(self.free_low_water);
                self.free
                    .extend_from_slice(&self.staged_free[self.free_low_water..]);
                self.root = self.staged_root;
                self.live_count = self.staged_live_count;
            }
            if pending.scene_changed {
                self.snapshot_cache = OnceCell::new();
            }
            self.document_revision = pending.document_revision;
            self.scene_revision = pending.scene_revision;
            self.staging = false;
            self.touched.clear();
            #[cfg(test)]
            if self.verify_commits {
                self.verify_consistency();
            }
        }
        BatchSummary {
            document_revision: self.document_revision,
            scene_revision: self.scene_revision,
            placed: self.placed,
        }
    }

    /// Drop a staged batch: restore the touched staged slots from the committed arena. The
    /// committed document is unchanged and outputs are cleared.
    pub(crate) fn discard_staged(&mut self) {
        if self.staging {
            let committed_len = self.slots.len();
            for &slot in &self.touched {
                if (slot as usize) < committed_len {
                    self.staged_slots[slot as usize] = self.slots[slot as usize];
                }
            }
            self.staged_slots.truncate(committed_len);
            self.staged_free.truncate(self.free_low_water);
            // The staged list held the committed one at batch start, so its capacity suffices.
            self.staged_free
                .extend_from_slice(&self.free[self.free_low_water..]);
            self.staged_root = self.root;
            self.staged_live_count = self.live_count;
            self.touched.clear();
            self.staging = false;
            #[cfg(test)]
            if self.verify_commits {
                self.verify_consistency();
            }
        }
        self.pending = None;
        self.inserted.clear();
        self.commands.clear();
        self.placed = 0;
        #[cfg(test)]
        self.placed_log.clear();
    }

    fn resolve_staged(
        &self,
        reference: NodeRef,
        operation_index: usize,
    ) -> Result<u32, RetainedError> {
        let id = match reference {
            NodeRef::Existing(id) => id,
            NodeRef::Inserted(insert_index) => {
                if insert_index >= operation_index {
                    return Err(RetainedError::InvalidReference);
                }
                let Some(Some(id)) = self.inserted_by_op.get(insert_index) else {
                    return Err(RetainedError::InvalidReference);
                };
                *id
            }
        };
        if id.epoch != self.epoch {
            return Err(RetainedError::WrongDocument);
        }
        let Some(slot) = self.staged_slots.get(id.slot as usize) else {
            return Err(RetainedError::StaleId);
        };
        if slot.generation != id.generation || slot.node.is_none() {
            return Err(RetainedError::StaleId);
        }
        Ok(id.slot)
    }

    fn id_for_staged(&self, slot_index: u32) -> NodeId {
        let slot = self.staged_slots[slot_index as usize];
        NodeId {
            epoch: self.epoch,
            slot: slot_index,
            generation: slot.generation,
        }
    }

    /// Painter-order predecessor of a staged node: the last descendant of its previous sibling, else
    /// its parent. Steps are charged to the transaction work budget.
    fn staged_predecessor(
        &self,
        slot: u32,
        work: &mut usize,
    ) -> Result<Option<NodeId>, RetainedError> {
        let node = self.staged_slots[slot as usize]
            .node
            .ok_or(RetainedError::InvalidTree)?;
        let predecessor = match node.previous_sibling {
            Some(previous) => Some(self.staged_last_descendant(previous, work)?),
            None => node.parent,
        };
        Ok(predecessor.map(|index| self.id_for_staged(index)))
    }

    /// Last node of a staged subtree in painter order, following last children.
    fn staged_last_descendant(&self, slot: u32, work: &mut usize) -> Result<u32, RetainedError> {
        let mut current = slot;
        loop {
            let node = self.staged_slots[current as usize]
                .node
                .ok_or(RetainedError::InvalidTree)?;
            let Some(last) = node.last_child else {
                return Ok(current);
            };
            charge_work(work, 1)?;
            current = last;
        }
    }

    fn push_command(&mut self, command: SceneCommand) -> Result<(), RetainedError> {
        self.commands
            .try_reserve(1)
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.commands.push(command);
        Ok(())
    }

    fn insert_staged(
        &mut self,
        parent: Option<u32>,
        before: Option<u32>,
        style: Style,
        work: &mut usize,
    ) -> Result<u32, RetainedError> {
        match (self.staged_root, parent) {
            (None, None) if before.is_none() => {}
            (Some(_), None) | (None, Some(_)) => return Err(RetainedError::RootOperation),
            (None, None) => return Err(RetainedError::InvalidAnchor),
            (Some(_), Some(_)) => {}
        }
        if self.staged_live_count >= MAX_NODES {
            return Err(RetainedError::NodeLimit);
        }
        if let Some(parent_index) = parent {
            self.require_live_staged(parent_index)?;
        }
        if let Some(anchor) = before {
            self.require_live_staged(anchor)?;
            if self.staged_slots[anchor as usize]
                .node
                .is_some_and(|node| node.parent != parent)
            {
                return Err(RetainedError::InvalidAnchor);
            }
        }

        let new_slot = if let Some(free_slot) = self.staged_free.last().copied() {
            let slot = self.staged_slots[free_slot as usize];
            if slot.retired || slot.generation == u32::MAX {
                return Err(RetainedError::GenerationExhausted);
            }
            free_slot
        } else {
            if self.staged_slots.len() >= MAX_NODES {
                return Err(RetainedError::NodeLimit);
            }
            self.staged_slots
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.staged_slots.len() as u32
        };

        let node = Node {
            style,
            parent,
            first_child: None,
            last_child: None,
            previous_sibling: None,
            next_sibling: None,
            rect: None,
            depth: 0,
        };
        if self.staged_free.last().is_some() {
            self.free_low_water = self.free_low_water.min(self.staged_free.len() - 1);
            let free_slot = self.staged_free.pop();
            debug_assert_eq!(free_slot, Some(new_slot));
            self.touch(new_slot)?;
            let slot = &mut self.staged_slots[new_slot as usize];
            slot.generation += 1;
            slot.retired = false;
            slot.node = Some(node);
        } else {
            self.staged_slots.push(Slot {
                generation: 1,
                retired: false,
                node: Some(node),
            });
            self.touch(new_slot)?;
        }
        if let Some(parent_index) = parent {
            self.insert_child_link(new_slot, parent_index, before)?;
        } else {
            self.staged_root = Some(new_slot);
        }
        self.staged_live_count += 1;
        let after = self.staged_predecessor(new_slot, work)?;
        let node = self.id_for_staged(new_slot);
        self.push_command(SceneCommand::Insert { node, after })?;
        Ok(new_slot)
    }

    fn insert_child_link(
        &mut self,
        child: u32,
        parent: u32,
        before: Option<u32>,
    ) -> Result<(), RetainedError> {
        if let Some(anchor) = before {
            let anchor_node = self.staged_slots[anchor as usize]
                .node
                .ok_or(RetainedError::InvalidAnchor)?;
            if anchor_node.parent != Some(parent) {
                return Err(RetainedError::InvalidAnchor);
            }
            let previous = anchor_node.previous_sibling;
            if let Some(previous_slot) = previous {
                self.node_mut(previous_slot)?.next_sibling = Some(child);
            } else {
                self.node_mut(parent)?.first_child = Some(child);
            }
            self.node_mut(anchor)?.previous_sibling = Some(child);
            let inserted_node = self.node_mut(child)?;
            inserted_node.parent = Some(parent);
            inserted_node.previous_sibling = previous;
            inserted_node.next_sibling = Some(anchor);
            Ok(())
        } else {
            let parent_node = self.staged_slots[parent as usize]
                .node
                .ok_or(RetainedError::InvalidParent)?;
            if let Some(last) = parent_node.last_child {
                self.node_mut(last)?.next_sibling = Some(child);
                let child_node = self.node_mut(child)?;
                child_node.parent = Some(parent);
                child_node.previous_sibling = Some(last);
            } else {
                self.node_mut(parent)?.first_child = Some(child);
                self.node_mut(child)?.parent = Some(parent);
            }
            self.node_mut(parent)?.last_child = Some(child);
            Ok(())
        }
    }

    fn move_staged(
        &mut self,
        target: u32,
        parent: u32,
        before: Option<u32>,
        work: &mut usize,
    ) -> Result<(), RetainedError> {
        self.require_live_staged(target)?;
        self.require_live_staged(parent)?;
        if self.staged_root == Some(target) {
            return Err(RetainedError::RootOperation);
        }
        if let Some(anchor) = before {
            self.require_live_staged(anchor)?;
            if self.staged_slots[anchor as usize]
                .node
                .is_none_or(|node| node.parent != Some(parent))
            {
                return Err(RetainedError::InvalidAnchor);
            }
        }

        let target_node = self.staged_slots[target as usize]
            .node
            .ok_or(RetainedError::StaleId)?;
        if before == Some(target)
            || (target_node.parent == Some(parent)
                && (before == target_node.next_sibling
                    || (before.is_none()
                        && self.staged_slots[parent as usize]
                            .node
                            .is_some_and(|node| node.last_child == Some(target)))))
        {
            return Ok(());
        }

        let mut ancestor = Some(parent);
        while let Some(index) = ancestor {
            charge_work(work, 1)?;
            if index == target {
                return Err(RetainedError::Cycle);
            }
            ancestor = self.staged_slots[index as usize]
                .node
                .ok_or(RetainedError::InvalidTree)?
                .parent;
        }

        let last = self.staged_last_descendant(target, work)?;
        let old_parent = target_node.parent.ok_or(RetainedError::RootOperation)?;
        self.mark_dirty(old_parent)?;
        self.mark_dirty(parent)?;
        self.detach_staged(target)?;
        self.insert_child_link(target, parent, before)?;
        let after = self.staged_predecessor(target, work)?;
        let first = self.id_for_staged(target);
        let last = self.id_for_staged(last);
        self.push_command(SceneCommand::Move { first, last, after })
    }

    fn detach_staged(&mut self, target: u32) -> Result<(), RetainedError> {
        let node = self.staged_slots[target as usize]
            .node
            .ok_or(RetainedError::StaleId)?;
        let parent = node.parent.ok_or(RetainedError::RootOperation)?;
        if let Some(previous) = node.previous_sibling {
            self.node_mut(previous)?.next_sibling = node.next_sibling;
        } else {
            self.node_mut(parent)?.first_child = node.next_sibling;
        }
        if let Some(next) = node.next_sibling {
            self.node_mut(next)?.previous_sibling = node.previous_sibling;
        } else {
            self.node_mut(parent)?.last_child = node.previous_sibling;
        }
        let target_node = self.node_mut(target)?;
        target_node.parent = None;
        target_node.previous_sibling = None;
        target_node.next_sibling = None;
        Ok(())
    }

    fn remove_subtree_staged(
        &mut self,
        target: u32,
        work: &mut usize,
    ) -> Result<(), RetainedError> {
        self.require_live_staged(target)?;
        self.walk.clear();
        let mut current = Some(target);
        while let Some(index) = current {
            charge_work(work, 1)?;
            if self.walk.len() >= self.staged_live_count {
                return Err(RetainedError::InvalidTree);
            }
            self.walk
                .try_reserve(1)
                .map_err(|_| RetainedError::AllocationFailed)?;
            self.walk.push(index as usize);
            current = next_in_subtree(&self.staged_slots, target, index)?;
        }

        let reusable = self
            .walk
            .iter()
            .filter(|&&index| self.staged_slots[index].generation < u32::MAX)
            .count();
        self.staged_free
            .try_reserve(reusable)
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.touched
            .try_reserve(self.walk.len())
            .map_err(|_| RetainedError::AllocationFailed)?;
        // The preorder walk ends at the subtree's last node in painter order.
        let last = *self.walk.last().ok_or(RetainedError::InvalidTree)? as u32;
        let first = self.id_for_staged(target);
        let last = self.id_for_staged(last);
        self.push_command(SceneCommand::Remove { first, last })?;

        if self.staged_root == Some(target) {
            self.staged_root = None;
        } else {
            let parent = self.staged_slots[target as usize]
                .node
                .and_then(|node| node.parent)
                .ok_or(RetainedError::InvalidTree)?;
            self.mark_dirty(parent)?;
            self.detach_staged(target)?;
        }
        for index in 0..self.walk.len() {
            let slot_index = self.walk[index];
            self.touch(slot_index as u32)?;
            let slot = &mut self.staged_slots[slot_index];
            slot.node = None;
            if slot.generation == u32::MAX {
                slot.retired = true;
            } else {
                self.staged_free.push(slot_index as u32);
            }
        }
        self.staged_live_count -= self.walk.len();
        Ok(())
    }

    fn require_live_staged(&self, slot: u32) -> Result<(), RetainedError> {
        self.staged_slots
            .get(slot as usize)
            .filter(|slot| slot.node.is_some())
            .map(|_| ())
            .ok_or(RetainedError::StaleId)
    }

    /// Test-only: staged equals committed, every live node is reachable once with valid links,
    /// depths and boxes, and the committed boxes equal the stateless layout of the same tree.
    #[cfg(test)]
    fn verify_consistency(&self) {
        assert_eq!(self.slots.len(), self.staged_slots.len());
        for (committed, staged) in self.slots.iter().zip(&self.staged_slots) {
            assert_eq!(committed.generation, staged.generation);
            assert_eq!(committed.retired, staged.retired);
            match (committed.node, staged.node) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    assert!(a.same_links(&b) && same_style(&a.style, &b.style));
                    assert_eq!(a.depth, b.depth);
                    assert!(a.rect.zip(b.rect).is_some_and(|(a, b)| a.same_bits(b)));
                }
                _ => panic!("staged and committed liveness differ"),
            }
        }
        assert_eq!(self.free, self.staged_free);
        assert_eq!(self.root, self.staged_root);
        assert_eq!(self.live_count, self.staged_live_count);

        let mut nodes = Vec::new();
        let mut preorder = vec![usize::MAX; self.slots.len()];
        let mut current = self.root;
        while let Some(slot) = current {
            let node = self.slots[slot as usize]
                .node
                .expect("reachable node is live");
            validate_tree_links(&self.slots, self.root.unwrap(), slot, node).unwrap();
            let parent_index = node.parent.map_or(ROOT, |parent| {
                let index = preorder[parent as usize];
                assert_ne!(index, usize::MAX, "parent precedes child");
                index as u32
            });
            let expected_depth = node.parent.map_or(1, |parent| {
                self.slots[parent as usize].node.unwrap().depth + 1
            });
            assert_eq!(node.depth, expected_depth);
            preorder[slot as usize] = nodes.len();
            nodes.push(node.style.as_node(parent_index));
            current = next_in_tree(&self.slots, self.root.unwrap(), slot).unwrap();
        }
        assert_eq!(nodes.len(), self.live_count);
        if nodes.is_empty() {
            return;
        }
        let scene = crate::layout::layout(&nodes).expect("committed tree is valid");
        for (rect, item) in scene.rects().zip(self.committed_scene()) {
            assert_eq!(rect.x.to_bits(), item.x.to_bits());
            assert_eq!(rect.y.to_bits(), item.y.to_bits());
            assert_eq!(rect.width.to_bits(), item.width.to_bits());
            assert_eq!(rect.height.to_bits(), item.height.to_bits());
            assert_eq!(rect.rgba, item.rgba);
        }
    }
}

/// Iterator over the committed scene in painter (pre)order, without allocation.
pub(crate) struct CommittedScene<'a> {
    slots: &'a [Slot],
    epoch: u64,
    root: Option<u32>,
    current: Option<u32>,
    remaining: usize,
}

impl CommittedScene<'_> {
    /// Number of items the iterator still yields (the committed live count when fresh).
    pub(crate) fn remaining(&self) -> usize {
        self.remaining
    }
}

impl Iterator for CommittedScene<'_> {
    type Item = RetainedRect;

    /// Lean preorder step. The committed tree was validated when it was committed (every touched
    /// node's links, and a full check in tests), so this does not re-validate neighbors; it stays
    /// bounded even on a corrupted arena: at most `remaining` items, and climbs of at most the
    /// arena size.
    fn next(&mut self) -> Option<RetainedRect> {
        if self.remaining == 0 {
            return None;
        }
        let slot = self.current?;
        let entry = self.slots.get(slot as usize)?;
        let node = entry.node?;
        self.remaining -= 1;
        self.current = match node.first_child {
            Some(child) => Some(child),
            None => {
                let mut cursor = Some(slot);
                let mut next = None;
                for _ in 0..self.slots.len() {
                    let Some(index) = cursor.filter(|&index| Some(index) != self.root) else {
                        break;
                    };
                    let cursor_node = self.slots.get(index as usize).and_then(|slot| slot.node);
                    if let Some(sibling) = cursor_node.and_then(|node| node.next_sibling) {
                        next = Some(sibling);
                        break;
                    }
                    cursor = cursor_node.and_then(|node| node.parent);
                }
                next
            }
        };
        let rect = node.rect?;
        Some(RetainedRect {
            id: NodeId {
                epoch: self.epoch,
                slot,
                generation: entry.generation,
            },
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            rgba: node.style.rgba,
        })
    }
}

fn validate_tree_links(
    slots: &[Slot],
    root: u32,
    index: u32,
    node: Node,
) -> Result<(), RetainedError> {
    match (node.first_child, node.last_child) {
        (None, None) => {}
        (Some(first), Some(last)) => {
            let first_node = slots
                .get(first as usize)
                .and_then(|slot| slot.node)
                .ok_or(RetainedError::InvalidTree)?;
            let last_node = slots
                .get(last as usize)
                .and_then(|slot| slot.node)
                .ok_or(RetainedError::InvalidTree)?;
            if first_node.parent != Some(index)
                || first_node.previous_sibling.is_some()
                || last_node.parent != Some(index)
                || last_node.next_sibling.is_some()
            {
                return Err(RetainedError::InvalidTree);
            }
        }
        _ => return Err(RetainedError::InvalidTree),
    }

    if let Some(parent) = node.parent {
        let parent_node = slots
            .get(parent as usize)
            .and_then(|slot| slot.node)
            .ok_or(RetainedError::InvalidTree)?;
        if let Some(previous) = node.previous_sibling {
            let previous_node = slots
                .get(previous as usize)
                .and_then(|slot| slot.node)
                .ok_or(RetainedError::InvalidTree)?;
            if previous_node.parent != Some(parent) || previous_node.next_sibling != Some(index) {
                return Err(RetainedError::InvalidTree);
            }
        } else if parent_node.first_child != Some(index) {
            return Err(RetainedError::InvalidTree);
        }
        if let Some(next) = node.next_sibling {
            let next_node = slots
                .get(next as usize)
                .and_then(|slot| slot.node)
                .ok_or(RetainedError::InvalidTree)?;
            if next_node.parent != Some(parent) || next_node.previous_sibling != Some(index) {
                return Err(RetainedError::InvalidTree);
            }
        } else if parent_node.last_child != Some(index) {
            return Err(RetainedError::InvalidTree);
        }
    } else if index != root || node.previous_sibling.is_some() || node.next_sibling.is_some() {
        return Err(RetainedError::InvalidTree);
    }
    Ok(())
}

/// Validating preorder step, used by the test-only full consistency check.
#[cfg(test)]
fn next_in_tree(slots: &[Slot], root: u32, current: u32) -> Result<Option<u32>, RetainedError> {
    let node = slots
        .get(current as usize)
        .and_then(|slot| slot.node)
        .ok_or(RetainedError::InvalidTree)?;
    if let Some(child) = node.first_child {
        let child_node = slots
            .get(child as usize)
            .and_then(|slot| slot.node)
            .ok_or(RetainedError::InvalidTree)?;
        if child_node.parent != Some(current) {
            return Err(RetainedError::InvalidTree);
        }
        return Ok(Some(child));
    }
    let mut cursor = current;
    for _ in 0..slots.len() {
        if cursor == root {
            return Ok(None);
        }
        let cursor_node = slots
            .get(cursor as usize)
            .and_then(|slot| slot.node)
            .ok_or(RetainedError::InvalidTree)?;
        if let Some(sibling) = cursor_node.next_sibling {
            let sibling_node = slots
                .get(sibling as usize)
                .and_then(|slot| slot.node)
                .ok_or(RetainedError::InvalidTree)?;
            if sibling_node.parent != cursor_node.parent
                || sibling_node.previous_sibling != Some(cursor)
            {
                return Err(RetainedError::InvalidTree);
            }
            return Ok(Some(sibling));
        }
        cursor = cursor_node.parent.ok_or(RetainedError::InvalidTree)?;
    }
    Err(RetainedError::InvalidTree)
}

fn next_in_subtree(
    slots: &[Slot],
    subtree_root: u32,
    current: u32,
) -> Result<Option<u32>, RetainedError> {
    let node = slots
        .get(current as usize)
        .and_then(|slot| slot.node)
        .ok_or(RetainedError::InvalidTree)?;
    if let Some(child) = node.first_child {
        if slots
            .get(child as usize)
            .and_then(|slot| slot.node)
            .is_none_or(|child_node| child_node.parent != Some(current))
        {
            return Err(RetainedError::InvalidTree);
        }
        return Ok(Some(child));
    }
    let mut cursor = current;
    for _ in 0..slots.len() {
        if cursor == subtree_root {
            return Ok(None);
        }
        let cursor_node = slots
            .get(cursor as usize)
            .and_then(|slot| slot.node)
            .ok_or(RetainedError::InvalidTree)?;
        if let Some(sibling) = cursor_node.next_sibling {
            if slots
                .get(sibling as usize)
                .and_then(|slot| slot.node)
                .is_none_or(|sibling_node| {
                    sibling_node.parent != cursor_node.parent
                        || sibling_node.previous_sibling != Some(cursor)
                })
            {
                return Err(RetainedError::InvalidTree);
            }
            return Ok(Some(sibling));
        }
        cursor = cursor_node.parent.ok_or(RetainedError::InvalidTree)?;
    }
    Err(RetainedError::InvalidTree)
}

fn staged_id_is_live(slots: &[Slot], epoch: u64, id: NodeId) -> bool {
    id.epoch == epoch
        && slots
            .get(id.slot as usize)
            .is_some_and(|slot| slot.generation == id.generation && slot.node.is_some())
}

/// The committed node named by `id`, if it is live in `slots`.
fn committed_node(slots: &[Slot], epoch: u64, id: NodeId) -> Option<Node> {
    if id.epoch != epoch {
        return None;
    }
    slots
        .get(id.slot as usize)
        .filter(|slot| slot.generation == id.generation)
        .and_then(|slot| slot.node)
}

fn charge_work(work: &mut usize, amount: usize) -> Result<(), RetainedError> {
    *work = work.checked_add(amount).ok_or(RetainedError::WorkLimit)?;
    if *work > MAX_TRANSACTION_WORK {
        return Err(RetainedError::WorkLimit);
    }
    Ok(())
}

fn map_layout_error(error: LayoutError) -> RetainedError {
    match error {
        LayoutError::InvalidCount => RetainedError::NodeLimit,
        LayoutError::InvalidTree => RetainedError::InvalidTree,
        LayoutError::InvalidNode => RetainedError::InvalidStyle,
        LayoutError::DepthLimit => RetainedError::DepthLimit,
        LayoutError::GeometryLimit => RetainedError::GeometryLimit,
        LayoutError::AllocationFailed => RetainedError::AllocationFailed,
    }
}

mod pointer;
pub use pointer::{
    MAX_BUTTONS, MAX_POINTER_INPUTS, MAX_POINTERS, PointerAction, PointerError, PointerEvent,
    PointerEventKind, PointerFailure, PointerInput,
};

#[cfg(test)]
mod tests;
