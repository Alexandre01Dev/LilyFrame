//! Hit-testing and batched pointer events over the committed scene.
//!
//! A box contains a point when `x <= px < x + width` and `y <= py < y + height` (half-open, so two
//! boxes that share an edge never both contain it), outside its rounded corners. The topmost node at a
//! point is the last one in painter order whose box contains it, as the display list draws them:
//! `display: none` subtrees are never hit, and a node whose overflow is not `visible` clips its
//! descendants to its padding box (with the inner radii). Children may overflow their parent under
//! flexbox, so the search is pruned by each node's subtree bounds (the union of every box below it),
//! not by the parent's own box: children are searched from the last, and a node is the answer only
//! when none of its children's subtrees has one. The target and all its ancestors are *hovered*, as
//! in the DOM.
//!
//! Each pointer keeps its hover chain (root to target). An input moves the pointer and diffs the
//! chains by tree position: `Leave` for the old chain's tail, deepest first, then `Enter` for the
//! new tail, outermost first, then the input's own `Move`/`Down`/`Up` on the new target.
//!
//! A pointer's first pressed button *presses* its hover chain: `Press` for each node, outermost
//! first, before the `Down`; the chain stays pressed (CSS `:active`) wherever the pointer goes until
//! its last button is released, when `Release` follows, deepest first. Releasing a button over a
//! node fires `Click` on the deepest node both the pressed chain and the new hover chain hold (the
//! DOM's rule: the nearest common ancestor of the down and up targets), after the `Up` and before
//! the `Release`s. `Down`, `Up`, `Move` and `Click` bubble: each carries its propagation path,
//! target first, then each ancestor to the root; `Enter`, `Leave`, `Press` and `Release` go to their
//! node only.
//!
//! A batch of inputs is staged and committed like a mutation batch: on error, or when the caller's
//! event or path buffer is too small, no pointer state changes.

use super::paint::{clamped, inner};
use super::{Corners, NodeId, Rect, UiDocument, committed_node};
use crate::flex::{Display, Overflow};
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
    /// The node becomes pressed (CSS `:active`) by this pointer.
    Press,
    /// The node is no longer pressed by this pointer.
    Release,
    /// A button was pressed and released over this node (or over nodes it holds).
    Click,
    /// The node lost the focus: a first button went down elsewhere, or it no longer takes focus.
    FocusOut,
    /// The node took the focus: the deepest node of the chain a first button pressed that takes focus.
    FocusIn,
}

impl PointerEventKind {
    /// Whether the event bubbles: it then carries its propagation path.
    pub const fn bubbles(self) -> bool {
        matches!(self, Self::Down | Self::Up | Self::Move | Self::Click)
    }
}

/// A node's interaction state, from every pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InteractionState {
    /// A pointer is over the node or over one of its descendants.
    pub hovered: bool,
    /// A pointer pressed the node, or one of its descendants, and holds a button.
    pub pressed: bool,
    /// The node is focused.
    pub focused: bool,
    /// The node is focused and the focus is shown (CSS `:focus-visible`).
    pub focus_visible: bool,
    /// The node is focused or holds the focused node (CSS `:focus-within`).
    pub focus_within: bool,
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
    /// The propagation path of a bubbling event: `path_length` identities from `path_start` in
    /// [`UiDocument::last_pointer_paths`], the target first, then each ancestor to the root. Empty for
    /// the others.
    pub path_start: u32,
    pub path_length: u32,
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

/// One tracked pointer: its pressed buttons, hover chain and pressed chain (both root first).
#[derive(Clone, Copy)]
pub(super) struct PointerState {
    id: u32,
    buttons: u32,
    len: usize,
    chain: [NodeId; DEPTH],
    /// The hover chain when the first button went down; empty while no button is held.
    pressed_len: usize,
    pressed: [NodeId; DEPTH],
}

/// Whether `(x, y)` is in `rect` (half-open) and outside its rounded corners.
fn contains_rounded(rect: Rect, radii: Corners, x: f64, y: f64) -> bool {
    if !rect.contains(x, y) {
        return false;
    }
    if radii.is_zero() {
        return true;
    }
    let outside = |radius: f64, center_x: f64, center_y: f64, inside_x: bool, inside_y: bool| {
        radius > 0.0
            && !inside_x
            && !inside_y
            && (x - center_x).powi(2) + (y - center_y).powi(2) > radius * radius
    };
    let (left, top) = (rect.x, rect.y);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    !(outside(
        radii.top_left,
        left + radii.top_left,
        top + radii.top_left,
        x >= left + radii.top_left,
        y >= top + radii.top_left,
    ) || outside(
        radii.top_right,
        right - radii.top_right,
        top + radii.top_right,
        x < right - radii.top_right,
        y >= top + radii.top_right,
    ) || outside(
        radii.bottom_right,
        right - radii.bottom_right,
        bottom - radii.bottom_right,
        x < right - radii.bottom_right,
        y < bottom - radii.bottom_right,
    ) || outside(
        radii.bottom_left,
        left + radii.bottom_left,
        bottom - radii.bottom_left,
        x >= left + radii.bottom_left,
        y < bottom - radii.bottom_left,
    ))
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
        let shown = |slot: u32| {
            self.styles
                .get(slot as usize)
                .is_some_and(|style| style.layout.display != Display::None)
        };
        let in_box = |slot: u32| {
            node(slot)
                .and_then(|node| node.rect)
                .is_some_and(|rect| contains_rounded(rect, clamped_radii(self, slot, rect), x, y))
        };
        let in_subtree =
            |slot: u32| shown(slot) && node(slot).is_some_and(|node| node.bounds.contains(x, y));
        // The children to search: none when the node clips them and the point is outside its clip.
        let children = |slot: u32| {
            let last = node(slot).and_then(|node| node.last_child)?;
            let style = self.styles.get(slot as usize)?;
            if style.layout.overflow == Overflow::Visible {
                return Some(last);
            }
            let rect = node(slot)?.rect?;
            let border = style.layout.border;
            let padding_box = Rect {
                x: rect.x + border.left,
                y: rect.y + border.top,
                width: (rect.width - border.horizontal()).max(0.0),
                height: (rect.height - border.vertical()).max(0.0),
            };
            let radii = inner(clamped_radii(self, slot, rect), border);
            contains_rounded(padding_box, radii, x, y).then_some(last)
        };
        let Some(root) = self.root.filter(|&root| in_subtree(root)) else {
            return 0;
        };
        // Depth-first from the last child: (node, next child to try). A node is the answer once
        // every child subtree failed and its own box contains the point.
        let mut stack = [(0u32, None::<u32>); DEPTH];
        stack[0] = (root, children(root));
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
                        stack[len] = (child, children(child));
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

    /// The propagation paths of the last batch's bubbling events (see [`PointerEvent::path_start`]).
    pub fn last_pointer_paths(&self) -> &[NodeId] {
        &self.event_paths
    }

    /// Whether a pointer hovers or presses `node`, from the committed pointer state.
    pub fn interaction_state(&self, node: NodeId) -> InteractionState {
        let mut state = InteractionState::default();
        for pointer in &self.pointers {
            state.hovered |= pointer.chain[..pointer.len].contains(&node);
            state.pressed |= pointer.pressed[..pointer.pressed_len].contains(&node);
        }
        state.focused = self.focused() == Some(node);
        state.focus_visible = state.focused && self.focus_visible();
        state.focus_within = self.focus_within(node);
        state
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
        // A focused node that no longer takes focus loses it, reported with the first input.
        if let Some((gone, _)) = self.stage_focus()
            && let Some(&first) = inputs.first()
            && let Err(error) = self.push_focus_event(PointerEventKind::FocusOut, first, 0, gone)
        {
            self.discard_pointer();
            return Err(PointerFailure {
                error,
                input: Some(0),
            });
        }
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

    /// Publish the staged pointer state and focus. Infallible.
    pub(crate) fn commit_pointer(&mut self) {
        std::mem::swap(&mut self.pointers, &mut self.staged_pointers);
        self.commit_focus();
    }

    /// A focus event from a pointer input: it goes to its node only.
    fn push_focus_event(
        &mut self,
        kind: PointerEventKind,
        input: PointerInput,
        index: usize,
        node: NodeId,
    ) -> Result<(), PointerError> {
        let state = PointerState {
            id: input.pointer,
            buttons: 0,
            len: 0,
            chain: [NO_NODE; DEPTH],
            pressed_len: 0,
            pressed: [NO_NODE; DEPTH],
        };
        let (x, y) = if input.action == PointerAction::Leave {
            (0.0, 0.0)
        } else {
            (input.x, input.y)
        };
        self.push_event(kind, &state, input, index, &[node], x, y)
    }

    /// Forget a staged pointer batch; committed pointer state is unchanged.
    pub(crate) fn discard_pointer(&mut self) {
        // The staged states are rebuilt from the committed ones at the start of every batch.
        self.events.clear();
        self.event_paths.clear();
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
                    pressed_len: 0,
                    pressed: [NO_NODE; DEPTH],
                });
                self.staged_pointers.len() - 1
            }
        };

        let mut state = self.staged_pointers[state_index];
        let held = state.buttons;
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
        // A cancelled pointer releases what it pressed before it leaves.
        if input.action == PointerAction::Leave {
            self.release(&mut state, input, index, x, y)?;
        }
        for depth in (common..state.len).rev() {
            self.push_event(
                PointerEventKind::Leave,
                &state,
                input,
                index,
                &state.chain[depth..=depth],
                x,
                y,
            )?;
        }
        for depth in common..len {
            let target = &path[depth..=depth];
            self.push_event(PointerEventKind::Enter, &state, input, index, target, x, y)?;
        }
        // The first button down presses the hover chain, before the Down itself.
        if input.action == PointerAction::Down && held == 0 {
            state.pressed = path;
            state.pressed_len = len;
            for depth in 0..len {
                let target = &path[depth..=depth];
                self.push_event(PointerEventKind::Press, &state, input, index, target, x, y)?;
            }
        }
        let kind = match input.action {
            PointerAction::Move => Some(PointerEventKind::Move),
            PointerAction::Down => Some(PointerEventKind::Down),
            PointerAction::Up => Some(PointerEventKind::Up),
            PointerAction::Leave => None,
        };
        if let Some(kind) = kind
            && len > 0
        {
            self.push_event(kind, &state, input, index, &path[..len], x, y)?;
        }
        // The first button down focuses the deepest node of the chain that takes focus, or blurs.
        if input.action == PointerAction::Down && held == 0 {
            let target = path[..len]
                .iter()
                .rev()
                .copied()
                .find(|&node| self.takes_focus(node));
            if let Some((old, new)) = self.move_focus(target, false) {
                if let Some(old) = old {
                    self.push_focus_event(PointerEventKind::FocusOut, input, index, old)?;
                }
                if let Some(new) = new {
                    self.push_focus_event(PointerEventKind::FocusIn, input, index, new)?;
                }
            }
        }
        if input.action == PointerAction::Up {
            // Click on the deepest node the pressed and the hover chains share.
            let shared = state.pressed[..state.pressed_len]
                .iter()
                .zip(&path[..len])
                .take_while(|(pressed, hovered)| pressed == hovered)
                .count();
            if shared > 0 {
                self.push_event(
                    PointerEventKind::Click,
                    &state,
                    input,
                    index,
                    &path[..shared],
                    x,
                    y,
                )?;
            }
            if state.buttons == 0 {
                self.release(&mut state, input, index, x, y)?;
            }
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

    /// `Release` for the pressed chain, deepest first, and forget it.
    fn release(
        &mut self,
        state: &mut PointerState,
        input: PointerInput,
        index: usize,
        x: f64,
        y: f64,
    ) -> Result<(), PointerError> {
        let pressed = state.pressed;
        for depth in (0..state.pressed_len).rev() {
            let target = &pressed[depth..=depth];
            self.push_event(PointerEventKind::Release, state, input, index, target, x, y)?;
        }
        state.pressed_len = 0;
        Ok(())
    }

    /// One event for the last node of `chain` (root first); a bubbling event also records the
    /// chain, deepest first, as its propagation path.
    #[allow(clippy::too_many_arguments)]
    fn push_event(
        &mut self,
        kind: PointerEventKind,
        state: &PointerState,
        input: PointerInput,
        index: usize,
        chain: &[NodeId],
        x: f64,
        y: f64,
    ) -> Result<(), PointerError> {
        let Some(&target) = chain.last() else {
            return Ok(());
        };
        let rect = committed_node(&self.slots, self.epoch, target).and_then(|node| node.rect);
        let (local_x, local_y) = rect.map_or((0.0, 0.0), |rect| (x - rect.x, y - rect.y));
        let failed = |_| PointerError::AllocationFailed;
        self.events.try_reserve(1).map_err(failed)?;
        // Bounded: MAX_POINTER_INPUTS inputs of at most three bubbling events of MAX_DEPTH nodes.
        let path_start = self.event_paths.len() as u32;
        let path_length = if kind.bubbles() {
            self.event_paths.try_reserve(chain.len()).map_err(failed)?;
            self.event_paths.extend(chain.iter().rev());
            chain.len() as u32
        } else {
            0
        };
        self.events.push(PointerEvent {
            kind,
            pointer: input.pointer,
            button: if matches!(
                kind,
                PointerEventKind::Down | PointerEventKind::Up | PointerEventKind::Click
            ) {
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
            path_start: if path_length == 0 { 0 } else { path_start },
            path_length,
        });
        Ok(())
    }
}

/// A node's border-box radii, scaled to its box as the display list draws them.
fn clamped_radii(document: &UiDocument, slot: u32, rect: Rect) -> Corners {
    document
        .styles
        .get(slot as usize)
        .map_or(Corners::default(), |style| {
            let area = super::paint::PaintRect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            };
            clamped(style.radii, area)
        })
}

#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod tests;
