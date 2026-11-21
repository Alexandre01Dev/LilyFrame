//! Hit-testing and batched pointer events over the committed scene.
//!
//! A box contains a point when `x <= px < x + width` and `y <= py < y + height` (half-open, so two
//! boxes that share an edge never both contain it). The topmost node at a point is the last one in
//! painter order whose box contains it. Children may overflow their parent under flexbox, so the
//! search is pruned by each node's subtree bounds (the union of every box below it), not by the
//! parent's own box: children are searched from the last, and a node is the answer only when none of
//! its children's subtrees has one. The target and all its ancestors are *hovered*, as in the DOM.
//!
//! Each pointer keeps its hover chain (root to target). An input moves the pointer and diffs the
//! chains by tree position: `Leave` for the old chain's tail, deepest first, then `Enter` for the
//! new tail, outermost first, then the input's own `Move`/`Down`/`Up` on the new target. A batch
//! of inputs is staged and committed like a mutation batch: on error, or when the caller's event
//! buffer is too small, no pointer state changes.

use super::{NodeId, UiDocument, committed_node};
use crate::layout::MAX_DEPTH;

/// Pointers tracked at once (mouse, pens and touch contacts together).
pub const MAX_POINTERS: usize = 16;
/// Inputs (or hit-test points) in one batch.
pub const MAX_POINTER_INPUTS: usize = 10_000;
/// Buttons are numbered 0..32 and tracked as a mask.
pub const MAX_BUTTONS: u32 = 32;

const DEPTH: usize = MAX_DEPTH as usize;
const NO_NODE: NodeId = NodeId {
    epoch: 0,
    slot: 0,
    generation: 0,
};

/// What happened to a pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerAction {
    /// The pointer is now at (x, y).
    Move,
    /// `button` was pressed at (x, y).
    Down,
    /// `button` was released at (x, y).
    Up,
    /// The pointer left the surface or was cancelled: everything it hovered is left and its
    /// buttons are released. A pointer the document does not know is ignored.
    Leave,
}

/// One host input, in scene coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerInput {
    pub action: PointerAction,
    /// Host pointer identifier; any value, stable while the pointer exists.
    pub pointer: u32,
    /// `Down`/`Up`: 0..32; otherwise 0.
    pub button: u32,
    pub x: f64,
    pub y: f64,
}

/// Event kinds delivered to nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerEventKind {
    Enter,
    Leave,
    Down,
    Up,
    Move,
}

/// One event, targeted at one node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub kind: PointerEventKind,
    pub pointer: u32,
    /// `Down`/`Up`: the button; otherwise 0.
    pub button: u32,
    /// Index of the input that produced this event.
    pub input: u32,
    pub target: NodeId,
    /// Scene coordinates of the input (zero for a `Leave` input).
    pub x: f64,
    pub y: f64,
    /// Coordinates relative to the target's box origin; zero when the target was removed.
    pub local_x: f64,
    pub local_y: f64,
    /// The target no longer exists (it was removed while hovered); only `Leave` can carry this.
    pub target_removed: bool,
    /// Pressed-button mask of the pointer after the input.
    pub buttons: u32,
}

/// Why a pointer batch was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerError {
    /// More than `MAX_POINTER_INPUTS` inputs.
    InvalidCount,
    /// A non-finite coordinate, a button out of range, or a button on a `Move`/`Leave`.
    MalformedInput,
    /// A new pointer while `MAX_POINTERS` are tracked.
    PointerLimit,
    /// `Down` of a pressed button or `Up` of a released one.
    PointerSequence,
    AllocationFailed,
}

/// A rejected pointer batch and the input responsible, when there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerFailure {
    pub error: PointerError,
    pub input: Option<usize>,
}

/// One tracked pointer: its pressed buttons and hover chain (root first).
#[derive(Clone, Copy)]
pub(super) struct PointerState {
    id: u32,
    buttons: u32,
    len: usize,
    chain: [NodeId; DEPTH],
}

impl UiDocument {
    /// The topmost committed node whose box contains the point, or `None` (also for non-finite
    /// coordinates, which no box contains).
    pub fn hit_test(&self, x: f64, y: f64) -> Option<NodeId> {
        let mut path = [NO_NODE; DEPTH];
        let len = self.hit_path(x, y, &mut path);
        len.checked_sub(1).map(|last| path[last])
    }

    /// Root-to-target path of the topmost committed node containing the point; returns its length
    /// (zero when no box contains it).
    fn hit_path(&self, x: f64, y: f64, path: &mut [NodeId; DEPTH]) -> usize {
        let node = |slot: u32| {
            self.slots
                .get(slot as usize)
                .and_then(|entry| entry.node.as_ref())
        };
        let in_box = |slot: u32| {
            node(slot)
                .and_then(|node| node.rect)
                .is_some_and(|rect| rect.contains(x, y))
        };
        let in_subtree = |slot: u32| node(slot).is_some_and(|node| node.bounds.contains(x, y));
        let Some(root) = self.root.filter(|&root| in_subtree(root)) else {
            return 0;
        };
        // Depth-first from the last child: (node, next child to try). A node is the answer once
        // every child subtree failed and its own box contains the point.
        let mut stack = [(0u32, None::<u32>); DEPTH];
        stack[0] = (root, node(root).and_then(|node| node.last_child));
        let mut len = 1;
        let mut target = None;
        // Bounded even on a corrupted arena: each slot is entered and left at most once per walk.
        let mut budget = 2 * self.slots.len() + 2;
        while len > 0 && budget > 0 {
            budget -= 1;
            let (slot, next) = stack[len - 1];
            match next {
                Some(child) => {
                    stack[len - 1].1 = node(child).and_then(|node| node.previous_sibling);
                    if in_subtree(child) && len < DEPTH {
                        stack[len] = (child, node(child).and_then(|node| node.last_child));
                        len += 1;
                    }
                }
                None => {
                    if in_box(slot) {
                        target = Some(slot);
                        break;
                    }
                    len -= 1;
                }
            }
        }
        let Some(target) = target else {
            return 0;
        };
        // The chain is the target's ancestry, root first.
        let mut depth = 0;
        let mut current = Some(target);
        while let Some(slot) = current {
            if depth == DEPTH {
                break;
            }
            depth += 1;
            current = node(slot).and_then(|node| node.parent);
        }
        let mut current = Some(target);
        for position in (0..depth).rev() {
            let Some(slot) = current else {
                break;
            };
            path[position] = NodeId {
                epoch: self.epoch,
                slot,
                generation: self.slots[slot as usize].generation,
            };
            current = node(slot).and_then(|node| node.parent);
        }
        depth
    }

    /// Apply pointer inputs in order against the committed scene and return their events.
    pub fn dispatch_pointer(
        &mut self,
        inputs: &[PointerInput],
    ) -> Result<&[PointerEvent], PointerFailure> {
        self.stage_pointer(inputs)?;
        self.commit_pointer();
        Ok(&self.events)
    }

    /// Events of the last committed (or staged) pointer batch.
    pub fn last_pointer_events(&self) -> &[PointerEvent] {
        &self.events
    }

    /// Number of pointers currently tracked.
    pub fn tracked_pointers(&self) -> usize {
        self.pointers.len()
    }

    /// Stage a pointer batch without changing committed pointer state; returns the event count.
    pub(crate) fn stage_pointer(
        &mut self,
        inputs: &[PointerInput],
    ) -> Result<usize, PointerFailure> {
        self.discard_pointer();
        if inputs.len() > MAX_POINTER_INPUTS {
            return Err(PointerFailure {
                error: PointerError::InvalidCount,
                input: None,
            });
        }
        let failed = PointerFailure {
            error: PointerError::AllocationFailed,
            input: None,
        };
        for states in [&mut self.pointers, &mut self.staged_pointers] {
            states.try_reserve(MAX_POINTERS).map_err(|_| failed)?;
        }
        self.staged_pointers.clear();
        self.staged_pointers.extend_from_slice(&self.pointers);
        for (index, input) in inputs.iter().enumerate() {
            if let Err(error) = self.stage_input(index, *input) {
                self.discard_pointer();
                return Err(PointerFailure {
                    error,
                    input: Some(index),
                });
            }
        }
        Ok(self.events.len())
    }

    /// Publish the staged pointer state. Infallible.
    pub(crate) fn commit_pointer(&mut self) {
        std::mem::swap(&mut self.pointers, &mut self.staged_pointers);
    }

    /// Forget a staged pointer batch; committed pointer state is unchanged.
    pub(crate) fn discard_pointer(&mut self) {
        // The staged states are rebuilt from the committed ones at the start of every batch.
        self.events.clear();
    }

    fn stage_input(&mut self, index: usize, input: PointerInput) -> Result<(), PointerError> {
        let positioned = !matches!(input.action, PointerAction::Leave);
        let pressing = matches!(input.action, PointerAction::Down | PointerAction::Up);
        if (positioned && !(input.x.is_finite() && input.y.is_finite()))
            || (pressing && input.button >= MAX_BUTTONS)
            || (!pressing && input.button != 0)
        {
            return Err(PointerError::MalformedInput);
        }
        let known = self
            .staged_pointers
            .iter()
            .position(|state| state.id == input.pointer);
        let state_index = match known {
            Some(state_index) => state_index,
            None if !positioned => return Ok(()),
            None => {
                if self.staged_pointers.len() >= MAX_POINTERS {
                    return Err(PointerError::PointerLimit);
                }
                // Capacity for MAX_POINTERS was reserved when staging began.
                self.staged_pointers.push(PointerState {
                    id: input.pointer,
                    buttons: 0,
                    len: 0,
                    chain: [NO_NODE; DEPTH],
                });
                self.staged_pointers.len() - 1
            }
        };

        let mut state = self.staged_pointers[state_index];
        let bit = if pressing { 1u32 << input.button } else { 0 };
        match input.action {
            PointerAction::Down if state.buttons & bit != 0 => {
                return Err(PointerError::PointerSequence);
            }
            PointerAction::Up if state.buttons & bit == 0 => {
                return Err(PointerError::PointerSequence);
            }
            PointerAction::Down => state.buttons |= bit,
            PointerAction::Up => state.buttons &= !bit,
            PointerAction::Leave => state.buttons = 0,
            PointerAction::Move => {}
        }

        let mut path = [NO_NODE; DEPTH];
        let len = if positioned {
            self.hit_path(input.x, input.y, &mut path)
        } else {
            0
        };
        let common = state.chain[..state.len]
            .iter()
            .zip(&path[..len])
            .take_while(|(old, new)| old == new)
            .count();
        let (x, y) = if positioned {
            (input.x, input.y)
        } else {
            (0.0, 0.0)
        };
        for depth in (common..state.len).rev() {
            self.push_event(
                PointerEventKind::Leave,
                &state,
                input,
                index,
                state.chain[depth],
                x,
                y,
            )?;
        }
        for &target in &path[common..len] {
            self.push_event(PointerEventKind::Enter, &state, input, index, target, x, y)?;
        }
        let kind = match input.action {
            PointerAction::Move => Some(PointerEventKind::Move),
            PointerAction::Down => Some(PointerEventKind::Down),
            PointerAction::Up => Some(PointerEventKind::Up),
            PointerAction::Leave => None,
        };
        if let (Some(kind), Some(last)) = (kind, len.checked_sub(1)) {
            self.push_event(kind, &state, input, index, path[last], x, y)?;
        }
        state.chain = path;
        state.len = len;
        if state.len == 0 && state.buttons == 0 {
            // Nothing left to remember: a new state for this pointer would be identical.
            self.staged_pointers.swap_remove(state_index);
        } else {
            self.staged_pointers[state_index] = state;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn push_event(
        &mut self,
        kind: PointerEventKind,
        state: &PointerState,
        input: PointerInput,
        index: usize,
        target: NodeId,
        x: f64,
        y: f64,
    ) -> Result<(), PointerError> {
        let rect = committed_node(&self.slots, self.epoch, target).and_then(|node| node.rect);
        let (local_x, local_y) = rect.map_or((0.0, 0.0), |rect| (x - rect.x, y - rect.y));
        self.events
            .try_reserve(1)
            .map_err(|_| PointerError::AllocationFailed)?;
        self.events.push(PointerEvent {
            kind,
            pointer: input.pointer,
            button: if matches!(kind, PointerEventKind::Down | PointerEventKind::Up) {
                input.button
            } else {
                0
            },
            // Bounded by MAX_POINTER_INPUTS.
            input: index as u32,
            target,
            x,
            y,
            local_x,
            local_y,
            target_removed: rect.is_none(),
            buttons: state.buttons,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests;
