//! Pure-Rust retained fixed-box model and transactional mutation core.
//!
//! This module deliberately has no FFI, renderer, DOM, CSS, focus, event, or input surface.
//! It reuses the stateless fixed-box layout `Workspace`; changed models are laid out in full.
#![forbid(unsafe_code)]

use std::sync::atomic::{AtomicU64, Ordering};

use crate::layout::{COLUMN, MAX_DEPTH, MAX_NODES, ROOT, ROW, Workspace};
use crate::{LayoutError, UiNode};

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
    model_changed: bool,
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
    /// Committed absolute box; `None` until the node's first committed layout.
    rect: Option<Rect>,
}

#[derive(Clone, Copy, Debug)]
struct Slot {
    generation: u32,
    retired: bool,
    node: Option<Node>,
}

/// Bounded retained document. All tree edits happen in a private staging arena and are committed
/// only after final validation and, when needed, one complete fixed-box layout pass.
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

    // Canonical preorder model and its candidate staging counterpart.
    model_nodes: Vec<UiNode>,
    model_ids: Vec<NodeId>,
    candidate_nodes: Vec<UiNode>,
    candidate_ids: Vec<NodeId>,
    slot_to_preorder: Vec<usize>,

    // The existing Workspace is the sole layout implementation used by this retained model.
    workspace: Workspace,
    committed_rects: Vec<RetainedRect>,
    staged_rects: Vec<RetainedRect>,
    walk: Vec<usize>,

    // Reusable per-batch scratch and outputs: steady-state batches allocate nothing.
    inserted_by_op: Vec<Option<NodeId>>,
    inserted: Vec<Option<NodeId>>,
    commands: Vec<SceneCommand>,
    placed: usize,
    pending: Option<Pending>,

    #[cfg(test)]
    layout_invocations: u64,
    #[cfg(test)]
    fail_after_mutations: bool,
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
            model_nodes: Vec::new(),
            model_ids: Vec::new(),
            candidate_nodes: Vec::new(),
            candidate_ids: Vec::new(),
            slot_to_preorder: Vec::new(),
            workspace: Workspace::default(),
            committed_rects: Vec::new(),
            staged_rects: Vec::new(),
            walk: Vec::new(),
            inserted_by_op: Vec::new(),
            inserted: Vec::new(),
            commands: Vec::new(),
            placed: 0,
            pending: None,
            #[cfg(test)]
            layout_invocations: 0,
            #[cfg(test)]
            fail_after_mutations: false,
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
        self.model_nodes.try_reserve(nodes).map_err(failed)?;
        self.model_ids.try_reserve(nodes).map_err(failed)?;
        self.candidate_nodes.try_reserve(nodes).map_err(failed)?;
        self.candidate_ids.try_reserve(nodes).map_err(failed)?;
        self.slot_to_preorder.try_reserve(nodes).map_err(failed)?;
        self.committed_rects.try_reserve(nodes).map_err(failed)?;
        self.staged_rects.try_reserve(nodes).map_err(failed)?;
        self.walk.try_reserve(nodes).map_err(failed)?;
        self.workspace
            .reserve(nodes)
            .map_err(|_| RetainedError::AllocationFailed)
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
    pub fn snapshot(&self) -> Snapshot<'_> {
        Snapshot {
            document_revision: self.document_revision,
            scene_revision: self.scene_revision,
            rects: &self.committed_rects,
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
                model_changed: false,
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

        self.copy_committed_to_staging().map_err(Failure::of)?;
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

        self.build_candidate().map_err(Failure::of)?;
        let model_changed = !same_model(
            &self.model_nodes,
            &self.model_ids,
            &self.candidate_nodes,
            &self.candidate_ids,
        );

        let mut scene_changed = false;
        let mut next_document_revision = self.document_revision;
        let mut next_scene_revision = self.scene_revision;
        if model_changed {
            next_document_revision = self
                .document_revision
                .checked_add(1)
                .ok_or(Failure::of(RetainedError::RevisionExhausted))?;
            self.layout_candidate()?;
            scene_changed = !same_scene(&self.committed_rects, &self.staged_rects);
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
        self.pending = Some(Pending {
            arena_changed: true,
            model_changed,
            scene_changed,
            document_revision: next_document_revision,
            scene_revision: next_scene_revision,
        });
        Ok(Staged {
            inserted: self.inserted.len(),
            commands: self.commands.len(),
        })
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
                let id = self.id_for_staged(slot);
                self.inserted_by_op[operation_index] = Some(id);
                self.inserted.push(Some(id));
            }
            Mutation::Patch { target, fields } => {
                let slot = self.resolve_staged(target, operation_index)?;
                let node = self.staged_slots[slot as usize]
                    .node
                    .as_mut()
                    .ok_or(RetainedError::StaleId)?;
                fields.apply(&mut node.style);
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

    /// Full fixed-box layout of the candidate, then one `Update` per node whose committed box or
    /// color differs (or that is new). The staged arena records each node's new box.
    fn layout_candidate(&mut self) -> Result<(), Failure> {
        self.staged_rects.clear();
        if self.candidate_nodes.is_empty() {
            return Ok(());
        }
        #[cfg(test)]
        {
            self.layout_invocations = self.layout_invocations.saturating_add(1);
        }
        if let Err(error) = self.workspace.layout(&self.candidate_nodes) {
            // The workspace stops at the first invalid node, in candidate preorder.
            let node = self
                .candidate_ids
                .get(self.workspace.placed_count())
                .copied();
            return Err(Failure {
                error: map_layout_error(error),
                operation: None,
                node,
            });
        }
        self.placed = self.candidate_nodes.len();
        self.staged_rects
            .try_reserve(self.candidate_nodes.len())
            .map_err(|_| Failure::of(RetainedError::AllocationFailed))?;
        for rect in self.workspace.rects() {
            let id = *self
                .candidate_ids
                .get(rect.node_index as usize)
                .ok_or(Failure::of(RetainedError::InvalidTree))?;
            self.staged_rects.push(RetainedRect {
                id,
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
                rgba: rect.rgba,
            });
            let new_box = Rect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            };
            let unchanged = committed_node(&self.slots, self.epoch, id).is_some_and(|old| {
                old.style.rgba == rect.rgba && old.rect.is_some_and(|old| old.same_bits(new_box))
            });
            if !unchanged {
                self.commands
                    .try_reserve(1)
                    .map_err(|_| Failure::of(RetainedError::AllocationFailed))?;
                self.commands.push(SceneCommand::Update {
                    node: id,
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                    rgba: rect.rgba,
                });
            }
            self.staged_slots[id.slot as usize]
                .node
                .as_mut()
                .ok_or(Failure::of(RetainedError::InvalidTree))?
                .rect = Some(new_box);
        }
        Ok(())
    }

    /// Publish a staged batch. Infallible: everything that can fail happened while staging.
    pub(crate) fn commit_staged(&mut self) -> BatchSummary {
        if let Some(pending) = self.pending.take() {
            if pending.arena_changed {
                std::mem::swap(&mut self.slots, &mut self.staged_slots);
                std::mem::swap(&mut self.free, &mut self.staged_free);
                self.root = self.staged_root;
                self.live_count = self.staged_live_count;
            }
            if pending.model_changed {
                std::mem::swap(&mut self.model_nodes, &mut self.candidate_nodes);
                std::mem::swap(&mut self.model_ids, &mut self.candidate_ids);
            }
            if pending.scene_changed {
                std::mem::swap(&mut self.committed_rects, &mut self.staged_rects);
            }
            self.document_revision = pending.document_revision;
            self.scene_revision = pending.scene_revision;
        }
        BatchSummary {
            document_revision: self.document_revision,
            scene_revision: self.scene_revision,
            placed: self.placed,
        }
    }

    /// Drop a staged batch; the committed document is unchanged and outputs are cleared.
    pub(crate) fn discard_staged(&mut self) {
        // Staging is rebuilt from committed state at the start of every batch.
        self.pending = None;
        self.inserted.clear();
        self.commands.clear();
        self.placed = 0;
    }

    fn copy_committed_to_staging(&mut self) -> Result<(), RetainedError> {
        self.staged_slots.clear();
        self.staged_slots
            .try_reserve(self.slots.len())
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.staged_slots.extend_from_slice(&self.slots);

        self.staged_free.clear();
        self.staged_free
            .try_reserve(self.free.len())
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.staged_free.extend_from_slice(&self.free);

        self.staged_root = self.root;
        self.staged_live_count = self.live_count;
        Ok(())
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
        };
        if let Some(free_slot) = self.staged_free.pop() {
            debug_assert_eq!(free_slot, new_slot);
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
                self.staged_slots[previous_slot as usize]
                    .node
                    .as_mut()
                    .ok_or(RetainedError::InvalidTree)?
                    .next_sibling = Some(child);
            } else {
                self.staged_slots[parent as usize]
                    .node
                    .as_mut()
                    .ok_or(RetainedError::InvalidTree)?
                    .first_child = Some(child);
            }
            self.staged_slots[anchor as usize]
                .node
                .as_mut()
                .ok_or(RetainedError::InvalidTree)?
                .previous_sibling = Some(child);
            let inserted_node = self.staged_slots[child as usize]
                .node
                .as_mut()
                .ok_or(RetainedError::InvalidTree)?;
            inserted_node.parent = Some(parent);
            inserted_node.previous_sibling = previous;
            inserted_node.next_sibling = Some(anchor);
            Ok(())
        } else {
            let parent_node = self.staged_slots[parent as usize]
                .node
                .ok_or(RetainedError::InvalidParent)?;
            if let Some(last) = parent_node.last_child {
                self.staged_slots[last as usize]
                    .node
                    .as_mut()
                    .ok_or(RetainedError::InvalidTree)?
                    .next_sibling = Some(child);
                let child_node = self.staged_slots[child as usize]
                    .node
                    .as_mut()
                    .ok_or(RetainedError::InvalidTree)?;
                child_node.parent = Some(parent);
                child_node.previous_sibling = Some(last);
            } else {
                self.staged_slots[parent as usize]
                    .node
                    .as_mut()
                    .ok_or(RetainedError::InvalidTree)?
                    .first_child = Some(child);
                let child_node = self.staged_slots[child as usize]
                    .node
                    .as_mut()
                    .ok_or(RetainedError::InvalidTree)?;
                child_node.parent = Some(parent);
            }
            self.staged_slots[parent as usize]
                .node
                .as_mut()
                .ok_or(RetainedError::InvalidTree)?
                .last_child = Some(child);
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
            self.staged_slots[previous as usize]
                .node
                .as_mut()
                .ok_or(RetainedError::InvalidTree)?
                .next_sibling = node.next_sibling;
        } else {
            self.staged_slots[parent as usize]
                .node
                .as_mut()
                .ok_or(RetainedError::InvalidTree)?
                .first_child = node.next_sibling;
        }
        if let Some(next) = node.next_sibling {
            self.staged_slots[next as usize]
                .node
                .as_mut()
                .ok_or(RetainedError::InvalidTree)?
                .previous_sibling = node.previous_sibling;
        } else {
            self.staged_slots[parent as usize]
                .node
                .as_mut()
                .ok_or(RetainedError::InvalidTree)?
                .last_child = node.previous_sibling;
        }
        let target_node = self.staged_slots[target as usize]
            .node
            .as_mut()
            .ok_or(RetainedError::InvalidTree)?;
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
        // The preorder walk ends at the subtree's last node in painter order.
        let last = *self.walk.last().ok_or(RetainedError::InvalidTree)? as u32;
        let first = self.id_for_staged(target);
        let last = self.id_for_staged(last);
        self.push_command(SceneCommand::Remove { first, last })?;

        if self.staged_root == Some(target) {
            self.staged_root = None;
        } else {
            self.detach_staged(target)?;
        }
        for &index in &self.walk {
            let slot = &mut self.staged_slots[index];
            slot.node = None;
            if slot.generation == u32::MAX {
                slot.retired = true;
            } else {
                self.staged_free.push(index as u32);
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

    fn build_candidate(&mut self) -> Result<(), RetainedError> {
        self.candidate_nodes.clear();
        self.candidate_ids.clear();
        self.candidate_nodes
            .try_reserve(self.staged_live_count)
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.candidate_ids
            .try_reserve(self.staged_live_count)
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.slot_to_preorder.clear();
        self.slot_to_preorder
            .try_reserve(self.staged_slots.len())
            .map_err(|_| RetainedError::AllocationFailed)?;
        self.slot_to_preorder
            .resize(self.staged_slots.len(), usize::MAX);

        let Some(root) = self.staged_root else {
            if self.staged_live_count == 0 {
                return Ok(());
            }
            return Err(RetainedError::InvalidTree);
        };
        if self.staged_slots[root as usize]
            .node
            .is_none_or(|node| node.parent.is_some())
        {
            return Err(RetainedError::InvalidTree);
        }

        let mut current = Some(root);
        while let Some(index) = current {
            if self.candidate_nodes.len() >= self.staged_live_count {
                return Err(RetainedError::InvalidTree);
            }
            let node = self.staged_slots[index as usize]
                .node
                .ok_or(RetainedError::InvalidTree)?;
            validate_tree_links(&self.staged_slots, root, index, node)?;
            let parent_index = if let Some(parent_slot) = node.parent {
                let preorder = *self
                    .slot_to_preorder
                    .get(parent_slot as usize)
                    .ok_or(RetainedError::InvalidTree)?;
                if preorder == usize::MAX || preorder >= self.candidate_nodes.len() {
                    return Err(RetainedError::InvalidTree);
                }
                preorder as u32
            } else {
                if index != root {
                    return Err(RetainedError::InvalidTree);
                }
                ROOT
            };
            let preorder_index = self.candidate_nodes.len();
            self.candidate_nodes.push(node.style.as_node(parent_index));
            self.candidate_ids.push(NodeId {
                epoch: self.epoch,
                slot: index,
                generation: self.staged_slots[index as usize].generation,
            });
            self.slot_to_preorder[index as usize] = preorder_index;
            current = next_in_tree(&self.staged_slots, root, index)?;
        }
        if self.candidate_nodes.len() != self.staged_live_count {
            return Err(RetainedError::InvalidTree);
        }
        Ok(())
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

fn same_model(
    old_nodes: &[UiNode],
    old_ids: &[NodeId],
    new_nodes: &[UiNode],
    new_ids: &[NodeId],
) -> bool {
    old_ids == new_ids
        && old_nodes.len() == new_nodes.len()
        && old_nodes
            .iter()
            .zip(new_nodes)
            .all(|(old, new)| same_node(old, new))
}

fn same_node(left: &UiNode, right: &UiNode) -> bool {
    left.parent_index == right.parent_index
        && left.direction == right.direction
        && left.width.to_bits() == right.width.to_bits()
        && left.height.to_bits() == right.height.to_bits()
        && left.padding.to_bits() == right.padding.to_bits()
        && left.gap.to_bits() == right.gap.to_bits()
        && left.rgba == right.rgba
        && left.reserved == right.reserved
}

fn same_scene(left: &[RetainedRect], right: &[RetainedRect]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|(old, new)| {
            old.id == new.id
                && old.x.to_bits() == new.x.to_bits()
                && old.y.to_bits() == new.y.to_bits()
                && old.width.to_bits() == new.width.to_bits()
                && old.height.to_bits() == new.height.to_bits()
                && old.rgba == new.rgba
        })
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

#[cfg(test)]
mod tests;
