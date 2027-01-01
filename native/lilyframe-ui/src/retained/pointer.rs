//! Hit-testing and batched pointer events over the committed scene.
//!
//! A box contains a point when `x <= px < x + width` and `y <= py < y + height` (half-open, so two
//! boxes that share an edge never both contain it), outside its rounded corners. The topmost node at a
//! point is the last one in painter order whose box contains it, as the display list draws them
//! (CSS 2 Appendix E, see `paint.rs`): `display: none` subtrees are never hit, and a node whose
//! overflow is not `visible` clips its descendants to its padding box (with the inner radii). The
//! search runs the painter's walks backwards: a stacking context's positive layers from the highest,
//! its positioned boxes, its in-flow boxes, its negative layers, then its own box. Children may
//! overflow their parent under flexbox, so each walk is pruned by a node's subtree bounds (the union
//! of every box below it), not by the parent's own box. The target and all its ancestors are
//! *hovered*, as in the DOM.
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

use super::paint::runs::Passing;
use super::paint::{Extents, Layer, PaintRect, Phase, clamped, inner};
use super::parts::Part;
use super::space::{Around, Point, Space};
use super::{NodeId, Radii, Rect, UiDocument, committed_node};
#[cfg(test)]
use crate::flex::Overflow;
use crate::flex::{Display, Position};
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

/// Whether `(x, y)` is in `rect` (half-open) and outside its rounded corners, elliptical ones (document ABI 45) too.
fn contains_rounded(rect: Rect, radii: Radii, x: f64, y: f64) -> bool {
    if !rect.contains(x, y) {
        return false;
    }
    if radii.is_square() {
        return true;
    }
    // Outside a corner's ellipse, centred `(rx, ry)` in from the corner, within its quarter of the box.
    let outside = |rx: f64, ry: f64, center_x: f64, center_y: f64, inside_x: bool, inside_y: bool| {
        rx > 0.0
            && ry > 0.0
            && !inside_x
            && !inside_y
            && ((x - center_x) / rx).powi(2) + ((y - center_y) / ry).powi(2) > 1.0
    };
    let (left, top) = (rect.x, rect.y);
    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
    let (rx, ry) = (radii.x, radii.y);
    !(outside(
        rx.top_left,
        ry.top_left,
        left + rx.top_left,
        top + ry.top_left,
        x >= left + rx.top_left,
        y >= top + ry.top_left,
    ) || outside(
        rx.top_right,
        ry.top_right,
        right - rx.top_right,
        top + ry.top_right,
        x < right - rx.top_right,
        y >= top + ry.top_right,
    ) || outside(
        rx.bottom_right,
        ry.bottom_right,
        right - rx.bottom_right,
        bottom - ry.bottom_right,
        x < right - rx.bottom_right,
        y < bottom - ry.bottom_right,
    ) || outside(
        rx.bottom_left,
        ry.bottom_left,
        left + rx.bottom_left,
        bottom - ry.bottom_left,
        x >= left + rx.bottom_left,
        y < bottom - ry.bottom_left,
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

    /// The cursor at a point (document ABI 17): the node `hit_test` finds there and its computed `cursor` (its own,
    /// else its nearest ancestor's, else `auto`) with its image; `auto` resolved as Chromium's
    /// `EventHandler::SelectCursor`: `text` over editable content or a text whose used `user-select` is not
    /// `none`, else `default`. Over nothing, `default`.
    pub fn cursor_at(&self, x: f64, y: f64) -> super::CursorAt {
        use super::cursor;
        let Some(node) = self.hit_test(x, y) else {
            return super::CursorAt {
                node: None,
                keyword: cursor::DEFAULT,
                image: 0,
            };
        };
        let slot = node.slot;
        let (mut keyword, mut image) = (cursor::AUTO, 0);
        let mut current = Some(slot);
        for _ in 0..DEPTH {
            let Some(at) = current else {
                break;
            };
            let style = &self.styles[at as usize];
            if style.cursor != cursor::INHERIT {
                (keyword, image) = (style.cursor, style.cursor_image);
                break;
            }
            current = self.parent_of(at);
        }
        if keyword == cursor::AUTO {
            let text = self.styles[slot as usize].text.is_some();
            keyword = if self.editable(slot)
                || (text && self.used_user_select(slot) != super::user_select::NONE)
            {
                cursor::TEXT
            } else {
                cursor::DEFAULT
            };
        }
        super::CursorAt {
            node: Some(node),
            keyword,
            image,
        }
    }

    fn parent_of(&self, slot: u32) -> Option<u32> {
        self.slots
            .get(slot as usize)
            .and_then(|entry| entry.node.as_ref())
            .and_then(|node| node.parent)
    }

    /// Editable content: the node or an ancestor is.
    fn editable(&self, slot: u32) -> bool {
        let mut current = Some(slot);
        for _ in 0..DEPTH {
            let Some(at) = current else {
                return false;
            };
            if self.styles[at as usize].pointer & super::pointer_flags::EDITABLE != 0 {
                return true;
            }
            current = self.parent_of(at);
        }
        false
    }

    /// The used `user-select` (CSS UI 4 §6.1): its own value; `auto` is `contain` on editable content, else its
    /// parent's used `none` or `all`, else `text`.
    fn used_user_select(&self, slot: u32) -> u8 {
        use super::user_select;
        let own = self.styles[slot as usize].user_select;
        if own != user_select::AUTO {
            return own;
        }
        if self.editable(slot) {
            return user_select::CONTAIN;
        }
        // The nearest ancestor whose value is not auto decides, unless editable content comes first.
        let mut current = self.parent_of(slot);
        for _ in 0..DEPTH {
            let Some(at) = current else {
                break;
            };
            match self.styles[at as usize].user_select {
                user_select::NONE => return user_select::NONE,
                user_select::ALL => return user_select::ALL,
                user_select::AUTO
                    if self.styles[at as usize].pointer & super::pointer_flags::EDITABLE == 0 => {}
                _ => return user_select::TEXT,
            }
            current = self.parent_of(at);
        }
        user_select::TEXT
    }

    /// Root-to-target path of the topmost committed node containing the point; returns its length
    /// (zero when no box contains it).
    fn hit_path(&self, x: f64, y: f64, path: &mut [NodeId; DEPTH]) -> usize {
        let node = |slot: u32| {
            self.slots
                .get(slot as usize)
                .and_then(|entry| entry.node.as_ref())
        };
        let mut hit = Hit {
            document: self,
            space: self.space(),
            around: Around::default(),
            layers: self.z_indexed > 0,
            settling: self.settling > 0,
            columns: self.multicols > 0,
            extents: self.extents(),
            origin: (x, y),
            root_clipped: false,
            beside: std::cell::Cell::new(0),
            parts: std::cell::RefCell::default(),
        };
        let target = self.root.and_then(|root| {
            let start = Spot::at((x, y), false);
            hit.root_clipped = !hit.inside(root, start);
            hit.visit(root, start)
                .and_then(|spot| hit.context(root, 0, spot))
        });
        #[cfg(test)]
        if super::paint::runs::RUNS.replace(false) {
            let (visits, told) = (HIT_LAYER_VISITS.get(), super::paint::LINES_TOLD.get());
            hit.beside.set(0);
            let again = self.root.and_then(|root| {
                let start = Spot::at((x, y), false);
                hit.visit(root, start).and_then(|spot| hit.context(root, 0, spot))
            });
            assert_eq!(target, again, "at {x}, {y}: found by runs of children, and child by child");
            (HIT_LAYER_VISITS.set(visits), super::paint::LINES_TOLD.set(told));
            super::paint::runs::RUNS.set(true);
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
        // From the target's box where it is drawn (its scrolling ancestors move it).
        let (local_x, local_y) = rect.map_or((0.0, 0.0), |rect| {
            let (scrolled_x, scrolled_y) = self.scrolled_by(target.slot);
            (x - rect.x + scrolled_x, y - rect.y + scrolled_y)
        });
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

/// The painter's walks, backwards, for one point: each returns the topmost node it paints at the point. The point
/// is in layout coordinates of the boxes a walk looks at: past a scroll container, moved by its scroll offset. A fixed
/// box takes the point as it came (no offset moves it), and no clip but the root's cuts it off; an absolute box takes it
/// as it is in its containing block (`Spot::held`).
struct Hit<'d> {
    document: &'d UiDocument,
    /// Its boxes on planes of their own, when it has any.
    space: Option<&'d Space>,
    around: Around,
    /// The document holds a `z-index`: layers other than 0 can exist.
    layers: bool,
    /// It holds boxes painted from a whole device pixel.
    settling: bool,
    /// It holds columns: only there is a box drawn in parts.
    columns: bool,
    /// What each box holds, floats among it.
    extents: std::cell::Ref<'d, Extents>,
    /// The point, and whether the root's clip cuts it off (for fixed boxes).
    origin: Point,
    root_clipped: bool,
    /// The boxes whose rectangle held the point and whose lines did not, so far.
    beside: std::cell::Cell<u32>,
    /// The parts of boxes drawn in parts the walk is in (`Spot::part`).
    parts: std::cell::RefCell<Vec<Part>>,
}

/// `Spot::part` in no part of a box: all of it is there.
const WHOLE: u32 = u32::MAX;

/// The most boxes on several lines a search finds the point beside: past them, one is where its rectangle is. (Each may ask for
/// the lines of another container; a page can have any number of paragraphs over one another.)
const MOST_BESIDE: u32 = 256;

/// Where a walk stands: the point in the coordinates of the boxes it looks at, and whether a clip on the way cuts them
/// off (then only the boxes below that are out of it can be hit).
#[derive(Clone, Copy)]
struct Spot {
    at: Point,
    /// How much further than where they are laid out those boxes are painted (`UiDocument::settled`): `at` has it.
    settled: Point,
    clipped: bool,
    /// In a clip with no room: only the boxes in it that are out of it can be hit.
    hidden: bool,
    /// The same for the absolute boxes below, whose containing block is the nearest box on the way that is one: where the
    /// walk stood among its children, the clips and the scroll offsets since not theirs (CSS 2 §11.1.1).
    held: Held,
    /// The same for the fixed boxes below, when a transformed box on the way is theirs; else they start over.
    pinned: Option<Held>,
    /// Of what those boxes hold, what is in this part (`Hit::parts`) of a box around them that is drawn in parts, when they go
    /// on in another too; else [`WHOLE`].
    part: u32,
}

/// `Spot::held`: the point, whether it is clipped and hidden, and in which part.
#[derive(Clone, Copy)]
struct Held {
    at: Point,
    settled: Point,
    clipped: bool,
    hidden: bool,
    part: u32,
}

impl Spot {
    /// At a containing block: what is in it, absolute or not, takes the point alike.
    fn at(at: Point, clipped: bool) -> Spot {
        let settled = (0.0, 0.0);
        let held = Held { at, settled, clipped, hidden: false, part: WHOLE };
        Spot { at, settled, clipped, hidden: false, held, pinned: None, part: WHOLE }
    }
}

/// A stacking context gathered for its layer: its `z-index`, its place among those gathered with it (from the last in
/// tree order, the first a hit test looks at), its slot, the depth of the box it is a child of, and where the walk
/// stands at it.
#[derive(Clone, Copy)]
pub(crate) struct GatheredHit {
    z: i32,
    order: u32,
    slot: u32,
    depth: u32,
    at: Spot,
}

#[cfg(test)]
thread_local! {
    /// The nodes the last hit test's layer walks visited: held to a count, as the painter's (`paint::LAYER_VISITS`).
    pub(crate) static HIT_LAYER_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Hit tests take `layers_by_walks`, the walks of a context for each of its layers: what `layers_of` is checked
    /// against.
    pub(crate) static HIT_LAYERS_BY_WALKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The steps of `Hit::content`, from the top.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Above,
    Positioned,
    Flow,
    Below,
    Own,
}

impl Stage {
    const ALL: [Stage; 5] = [Stage::Above, Stage::Positioned, Stage::Flow, Stage::Below, Stage::Own];
}

/// `at`, a point where a box laid out at `rect` is drawn through `transform`, where that box is laid out; None when it is
/// flattened to a line or a point: nothing of it can be hit.
fn back(transform: super::Transform, rect: Rect, at: Point) -> Option<Point> {
    let [a, b, c, d, e, f] = transform.absolute(rect.x, rect.y, rect.width, rect.height);
    let det = a * d - b * c;
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let (x, y) = (at.0 - e, at.1 - f);
    Some(((d * x - c * y) / det, (a * y - b * x) / det))
}

/// Which stacking contexts a layer walk looks for.
#[derive(Clone, Copy)]
enum Sign {
    Negative,
    Positive,
}

impl Sign {
    /// Whether the z-index `z` has this sign.
    fn holds(self, z: i32) -> bool {
        match self {
            Sign::Negative => z < 0,
            Sign::Positive => z > 0,
        }
    }
}

impl Hit<'_> {
    fn node(&self, slot: u32) -> Option<&super::Node> {
        self.document
            .slots
            .get(slot as usize)
            .and_then(|entry| entry.node.as_ref())
    }

    /// Where the walk stands at `slot` (a fixed box starts over from the point, an absolute one from its containing
    /// block), when it is shown and its subtree's bounds hold the point (or it has a fixed box below, which has its own).
    fn visit(&self, slot: u32, spot: Spot) -> Option<Spot> {
        let style = self.document.styles.get(slot as usize)?;
        if style.layout.display == Display::None || self.document.unseen(slot) {
            return None;
        }
        let node = self.node(slot)?;
        let spot = match style.layout.position {
            Position::Fixed if Some(slot) != self.document.root => match spot.pinned {
                Some(held) => {
                    let Held { at, settled, clipped, hidden, part } = held;
                    Spot { at, settled, clipped, hidden, held, pinned: spot.pinned, part }
                }
                None => Spot::at(self.origin, self.root_clipped),
            },
            Position::Absolute if style.layout.display != Display::Contents => {
                let Held { at, settled, clipped, hidden, part } = spot.held;
                Spot { at, settled, clipped, hidden, part, ..spot }
            }
            _ => spot,
        };
        let spot = if spot.part == WHOLE { spot } else { self.in_its_part(slot, spot)? };
        // On a plane of its own, the point goes back to it. One of a 3D rendering context is looked at with the others of
        // its context, by the box the context starts with (`planes`), which keeps the point as it is.
        let plane = self.space.and_then(|space| Some((space, space.plane(slot)?)));
        if let Some((space, seen)) = plane {
            if seen.inside() {
                return None;
            }
            if seen.starts() {
                return Some(spot);
            }
            let spot = self.on_plane(space, slot, spot)?.0;
            return (node.fixed_inside
                || (!spot.clipped && self.bounds_hold(node, spot.at))
                || self.holds_out(slot, spot))
            .then_some(spot);
        }
        // A box painted from a whole device pixel is hit where it is painted, as what is in it.
        let spot = if self.settling {
            let settled = self.document.settled(slot, spot.settled);
            let at = (spot.at.0 - (settled.0 - spot.settled.0), spot.at.1 - (settled.1 - spot.settled.1));
            Spot { at, settled, ..spot }
        } else {
            spot
        };
        // (Drawn in parts: the point goes back through each of them, `in_parts`.)
        if self.columns && self.document.apart(slot).is_some() {
            return (node.fixed_inside || !spot.clipped && !self.reached(slot, spot).is_empty()).then_some(spot);
        }
        // A transformed box (document ABI 37) is drawn through its transformation: the point goes back through it, into
        // the box's space as laid out, for the box and everything inside it (as the display list draws them).
        let spot = match (style.transform, node.rect) {
            (Some(transform), Some(rect)) => {
                Spot { at: back(transform, rect, spot.at)?, ..spot }
            }
            _ => spot,
        };
        if node.fixed_inside {
            return Some(spot);
        }
        // (What the columns moved with its line is not in the bounds its layout gave it.)
        ((!spot.clipped && (self.bounds_hold(node, spot.at) || self.document.moved_on_lines(slot))) || self.holds_out(slot, spot)).then_some(spot)
    }

    /// Where the walk stands at `slot` in a part of a box around it: nowhere when it is whole and in another one, and all of it
    /// there when it is in this one.
    fn in_its_part(&self, slot: u32, spot: Spot) -> Option<Spot> {
        let Some(part) = self.part(spot.part) else { return Some(spot) };
        if self.document.goes_on(slot) {
            return Some(spot);
        }
        let rect = self.node(slot).and_then(|node| node.rect);
        rect.is_none_or(|rect| part.holds(rect)).then_some(Spot { part: WHOLE, ..spot })
    }

    #[inline]
    fn part(&self, part: u32) -> Option<Part> {
        if part == WHOLE {
            return None;
        }
        self.parts.borrow().get(part as usize).copied()
    }

    /// The parts of `slot`, a box drawn in parts, the point can be on something of, the last drawn first, and where it is in
    /// each: those in whose strip of the columns it is, and those it is in beside every fragment, for what goes over an edge.
    fn reached(&self, slot: u32, spot: Spot) -> Vec<(Part, Point)> {
        let (Some(transform), Some(node)) = (self.document.styles[slot as usize].transform, self.node(slot)) else { return Vec::new() };
        let (parts, around) = (self.document.parts_of(slot), self.part(spot.part));
        let own = parts.iter().rev().filter(|own| around.is_none_or(|around| around.holds(own.rect)));
        own.filter_map(|own| Some((*own, back(transform, own.rect, spot.at)?)))
            .filter(|&(own, at)| own.has(at.0, at.1) || !parts.iter().any(|other| other.rect.contains(at.0, at.1)))
            .filter(|&(_, at)| node.fixed_inside || self.bounds_hold(node, at))
            .collect()
    }

    /// `content` of a box drawn in parts, where they are drawn (`spot` where it is): one after the other through a map that turns
    /// them, and through one along the axes its layers over all of them.
    #[inline(never)]
    fn in_parts(&self, slot: u32, depth: usize, spot: Spot) -> Option<u32> {
        let along = self.document.styles[slot as usize].transform.is_some_and(|transform| self.document.is_mapped(slot, transform));
        let before = self.parts.borrow().len();
        let spots: Vec<Spot> = (before as u32..)
            .zip(self.reached(slot, spot))
            .map(|(index, (part, at))| {
                self.parts.borrow_mut().push(part);
                Spot { at, part: index, ..spot }
            })
            .collect();
        let found = if along {
            Stage::ALL.iter().find_map(|&stage| spots.iter().find_map(|&spot| self.stage(slot, depth, spot, stage)))
        } else {
            spots.iter().find_map(|&spot| Stage::ALL.iter().find_map(|&stage| self.stage(slot, depth, spot, stage)))
        };
        self.parts.borrow_mut().truncate(before);
        found
    }

    /// Whether a point can be on something in `node`, by its subtree's bounds, as laid out: what is in it can be painted a
    /// little out of them where a box settles on a device pixel (`UiDocument::settled`).
    fn bounds_hold(&self, node: &super::Node, at: Point) -> bool {
        const PAST: f64 = 2.0;
        let bounds = node.bounds;
        bounds.contains(at.0, at.1)
            || self.settling
                && at.0 >= bounds.x - PAST
                && at.1 >= bounds.y - PAST
                && at.0 < bounds.x + bounds.width + PAST
                && at.1 < bounds.y + bounds.height + PAST
    }

    /// Where the walk stands on the plane `slot`, and how near it is there: `spot` among the boxes its context starts among.
    /// None when it is seen from its edge or, its back hidden, from behind.
    fn on_plane(&self, space: &Space, slot: u32, spot: Spot) -> Option<(Spot, f64)> {
        let rect = self.node(slot)?.rect?;
        let map = self.document.plane_map(space, slot, rect, &self.around);
        if self.document.turned_away(space, slot, rect, &map) {
            return None;
        }
        let (at, near) = map.drawn_at(spot.at)?;
        // (It contains what is placed in it, or lies on the plane of the box that does, and as that one.)
        let settled = (0.0, 0.0);
        let held = Held { at, settled, clipped: spot.clipped, hidden: spot.hidden, part: WHOLE };
        Some((Spot { at, settled, clipped: spot.clipped, hidden: spot.hidden, held, pinned: Some(held), part: WHOLE }, near))
    }

    /// The planes of the 3D rendering context `first` starts, the nearest at the point first and, on one plane, the last
    /// painted: each a stacking context without the others.
    fn planes(&self, space: &Space, first: u32, depth: usize, spot: Spot) -> Option<u32> {
        let mut planes: Vec<(i64, usize, Spot, u32)> = Vec::new();
        for (order, &slot) in space.context(first).iter().enumerate() {
            if let Some((at, near)) = self.on_plane(space, slot, spot)
                && let Some(node) = self.node(slot)
                && (node.fixed_inside || self.bounds_hold(node, at.at))
                && planes.try_reserve(1).is_ok()
            {
                // (To a thousandth: two boxes on one plane come out of their maps apart by a rounding.)
                planes.push(((near * 1000.0).round() as i64, order, at, slot));
            }
        }
        planes.sort_unstable_by_key(|&(near, order, ..)| std::cmp::Reverse((near, order)));
        planes.iter().find_map(|&(_, _, at, slot)| self.content(slot, depth, at))
    }

    /// Whether an absolute box below `slot`, out of its clip and its scroll, can hold the point.
    fn holds_out(&self, slot: u32, spot: Spot) -> bool {
        self.document.lets_absolute_out(slot)
            && !spot.held.clipped
            && self.node(slot).is_some_and(|node| self.bounds_hold(node, spot.held.at))
    }

    /// Where the walk stands among `slot`'s children: the point moved by its scroll offset, cut off when its clip does
    /// not hold it; `None` when nothing there can be hit.
    fn within(&self, slot: u32, spot: Spot) -> Option<Spot> {
        // A clip with no room holds nothing but the boxes that are out of it (as the display list paints them).
        let hidden = spot.hidden || self.clips_away(slot);
        if hidden && !self.document.lets_out(slot) {
            return None;
        }
        let clipped = hidden || spot.clipped || !self.inside(slot, spot);
        if clipped && !self.node(slot).is_some_and(|node| node.fixed_inside) && !self.holds_out(slot, spot) {
            return None;
        }
        let (x, y) = self.document.scroll_of(slot);
        let at = (spot.at.0 + x, spot.at.1 + y);
        let (settled, part) = (spot.settled, spot.part);
        let held = if self.document.contains_absolute(slot) { Held { at, settled, clipped, hidden, part } } else { spot.held };
        let pinned = if Some(slot) != self.document.root && self.document.contains_fixed(slot) {
            Some(Held { at, settled, clipped, hidden, part })
        } else {
            spot.pinned
        };
        Some(Spot { at, settled, clipped, hidden, held, pinned, part })
    }

    /// Its own box holds the point, outside its rounded corners, no clip cuts it off, and it takes pointers
    /// (`pointer-events` not `none`).
    fn hits(&self, slot: u32, spot: Spot) -> bool {
        let takes = self
            .document
            .styles
            .get(slot as usize)
            .is_some_and(|style| style.pointer & super::pointer_flags::NONE == 0);
        takes
            && !spot.clipped
            && self.part(spot.part).is_none_or(|part| if part.slot == slot { part.rect.contains(spot.at.0, spot.at.1) } else { part.has(spot.at.0, spot.at.1) })
            && self
                .node(slot)
                .and_then(|node| node.rect)
                .map(|rect| self.document.set_at(slot, rect))
                .is_some_and(|rect| {
                    contains_rounded(
                        rect,
                        clamped_radii(self.document, slot, rect),
                        spot.at.0,
                        spot.at.1,
                    ) && self.on_its_lines(slot, rect, spot.at)
                })
    }

    /// `UiDocument::on_its_lines`, up to [`MOST_BESIDE`].
    fn on_its_lines(&self, slot: u32, rect: Rect, at: Point) -> bool {
        if self.beside.get() >= MOST_BESIDE || self.document.on_its_lines(slot, rect, at) {
            return true;
        }
        self.beside.set(self.beside.get() + 1);
        false
    }

    /// It clips what is inside it and has no room inside.
    fn clips_away(&self, slot: u32) -> bool {
        let (Some(style), Some(node)) = (self.document.styles.get(slot as usize), self.node(slot))
        else {
            return false;
        };
        let Some(rect) = node.rect else {
            return false;
        };
        let border = style.layout.border;
        // On the axes it clips (one alone for `overflow-x: clip` beside `overflow-y: visible`).
        let (clips_x, clips_y) = style.layout.clip_axes();
        (clips_x || clips_y)
            && style.layout.display != Display::Contents
            && (node.first_child.is_some() || style.text.is_some() || style.content.is_some())
            && !((!clips_x || rect.width - border.horizontal() > 0.0)
                && (!clips_y || rect.height - border.vertical() > 0.0))
    }

    /// What is inside it can hold the point: it does not clip, or its clip holds the point.
    fn inside(&self, slot: u32, spot: Spot) -> bool {
        let at = spot.at;
        let Some(style) = self.document.styles.get(slot as usize) else {
            return false;
        };
        // A `display: contents` node has no box to clip with.
        let (clips_x, clips_y) = style.layout.clip_axes();
        if !(clips_x || clips_y) || style.layout.display == Display::Contents {
            return true;
        }
        let Some(rect) = self.node(slot).and_then(|node| node.rect) else {
            return false;
        };
        // (Each part of a box drawn in parts clips to its own fragment.)
        if let Some(part) = self.part(spot.part).filter(|part| part.slot == slot) {
            let (PaintRect { x, y, width, height }, radii) = self.document.clip_in(&part);
            return contains_rounded(Rect { x, y, width, height }, radii, at.0, at.1);
        }
        let border = style.layout.border;
        if !(clips_x && clips_y) {
            // One axis alone: a band of the padding box's extent on that axis, endless on the other and without
            // rounded corners (Blink: `LayoutBox::OverflowClipRect`, `ApplyVisibleOverflowToClipRect`; a rounded clip
            // needs both axes, paint/paint_property_tree_builder.cc `NeedsInnerBorderRadiusClip`).
            return if clips_x {
                at.0 >= rect.x + border.left && at.0 < rect.x + rect.width - border.right
            } else {
                at.1 >= rect.y + border.top && at.1 < rect.y + rect.height - border.bottom
            };
        }
        let padding_box = Rect {
            x: rect.x + border.left,
            y: rect.y + border.top,
            width: (rect.width - border.horizontal()).max(0.0),
            height: (rect.height - border.vertical()).max(0.0),
        };
        let radii = inner(clamped_radii(self.document, slot, rect), border);
        contains_rounded(padding_box, radii, at.0, at.1)
    }

    /// Children from the last, the walk's `depth` permitting (the tree is at most `MAX_DEPTH` deep).
    fn last_child(&self, slot: u32, depth: usize) -> Option<u32> {
        (depth + 1 < DEPTH)
            .then(|| self.node(slot).and_then(|node| node.last_child))
            .flatten()
    }

    fn previous(&self, slot: u32, steps: &mut usize) -> Option<u32> {
        *steps = steps.checked_sub(1)?;
        self.node(slot).and_then(|node| node.previous_sibling)
    }

    /// A stacking context (`spot` where the walk stands at it).
    fn context(&self, slot: u32, depth: usize, spot: Spot) -> Option<u32> {
        match self.space {
            Some(space) if space.plane(slot).is_some_and(|seen| seen.starts()) => self.planes(space, slot, depth, spot),
            _ if self.columns && self.document.apart(slot).is_some() => self.in_parts(slot, depth, spot),
            _ => self.content(slot, depth, spot),
        }
    }

    /// The first child of the run a walk is at, when none of it can be hit from `spot`: `visit` stops at each.
    #[inline(never)]
    fn past(&self, runs: &mut Passing, spot: Spot) -> Option<u32> {
        let run = runs.take(&self.extents)?;
        // (Twice what `bounds_hold` adds: they settle a little apart from what is around them.)
        let past = if self.settling { 4.0 } else { 0.0 };
        (self.space.is_none() && !self.columns && spot.part == WHOLE && run.misses(spot.at, past, spot.clipped)).then_some(run.first)
    }

    /// Its layers from the top, then its own box.
    fn content(&self, slot: u32, depth: usize, spot: Spot) -> Option<u32> {
        if let Some(within) = self.within(slot, spot) {
            if self.layers
                && let Some(found) = self.layers_of(slot, depth, Sign::Positive, within)
            {
                return Some(found);
            }
            if let Some(found) = self.positioned(slot, depth, within) {
                return Some(found);
            }
            if let Some(found) = self.flow_from(slot, depth, within) {
                return Some(found);
            }
            if self.layers
                && let Some(found) = self.layers_of(slot, depth, Sign::Negative, within)
            {
                return Some(found);
            }
        }
        self.hits(slot, spot).then_some(slot)
    }

    /// One step of `content`.
    fn stage(&self, slot: u32, depth: usize, spot: Spot, stage: Stage) -> Option<u32> {
        if stage == Stage::Own {
            return self.hits(slot, spot).then_some(slot);
        }
        let within = self.within(slot, spot)?;
        match stage {
            Stage::Above => self.layers.then(|| self.layers_of(slot, depth, Sign::Positive, within)).flatten(),
            Stage::Positioned => self.positioned(slot, depth, within),
            Stage::Flow => self.flow_from(slot, depth, within),
            _ => self.layers.then(|| self.layers_of(slot, depth, Sign::Negative, within)).flatten(),
        }
    }

    /// The boxes painted from `slot`, those in its flow, from the last (`spot` among its children): in one walk, or with a float
    /// among them what is in lines, then the floats, then the blocks (`Painter::flow_from`).
    fn flow_from(&self, slot: u32, depth: usize, spot: Spot) -> Option<u32> {
        if !self.extents.holds_floats(slot) {
            return self.flow(slot, depth, spot, Phase::All);
        }
        [Phase::Lines, Phase::Floats, Phase::Blocks].into_iter().find_map(|phase| self.flow(slot, depth, spot, phase))
    }

    /// The in-flow boxes inside `slot` that are not positioned, from the last (`spot` among its children): what is painted of them
    /// in `phase`.
    fn flow(&self, slot: u32, depth: usize, spot: Spot, phase: Phase) -> Option<u32> {
        let mut steps = self.document.live_count;
        let mut child = self.last_child(slot, depth);
        let mut runs = Passing::among(&self.extents, slot, true);
        while let Some(current) = child {
            if runs.meets(current)
                && let Some(first) = self.past(&mut runs, spot)
            {
                child = self.previous(first, &mut steps);
                continue;
            }
            if self.document.layer(current) == Layer::Flow
                && let Some(at) = self.visit(current, spot)
                && let Some(found) = self.flow_box(current, depth, at, phase)
            {
                return Some(found);
            }
            child = self.previous(current, &mut steps);
        }
        None
    }

    /// `flow`'s step for an in-flow box (`current`, a child of the box at `depth`) the point reaches at `at`.
    fn flow_box(&self, current: u32, depth: usize, at: Spot, phase: Phase) -> Option<u32> {
        let inside = |phase: Option<Phase>| {
            let within = self.within(current, at)?;
            match phase {
                Some(phase) => self.flow(current, depth + 1, within, phase),
                None => self.flow_from(current, depth + 1, within),
            }
        };
        let own = |painted: bool| (painted && self.hits(current, at)).then_some(current);
        let floats = self.extents.holds_floats(current);
        if phase == Phase::All {
            // (Floats of its own: it is painted whole.)
            return inside((!floats).then_some(phase)).or_else(|| own(true));
        }
        let style = &self.document.styles[current as usize];
        if style.layout.display != Display::Contents && self.document.is_atomic(current) {
            let turn = if style.layout.float == crate::flex::Float::None { Phase::Lines } else { Phase::Floats };
            return if phase == turn { inside(None).or_else(|| own(true)) } else { None };
        }
        if phase == Phase::Floats && !floats {
            return None;
        }
        let lined = self.document.lined(current);
        let painted = match phase {
            Phase::Blocks => !lined,
            Phase::Lines => lined || style.text.is_some() || style.content.is_some(),
            _ => false,
        };
        inside(Some(phase)).or_else(|| own(painted))
    }

    /// The positioned boxes inside `slot` (z-index auto) and its contexts at 0, from the last.
    fn positioned(&self, slot: u32, depth: usize, spot: Spot) -> Option<u32> {
        let mut steps = self.document.live_count;
        let mut child = self.last_child(slot, depth);
        let mut runs = Passing::among(&self.extents, slot, true);
        while let Some(current) = child {
            if runs.meets(current)
                && let Some(first) = self.past(&mut runs, spot)
            {
                child = self.previous(first, &mut steps);
                continue;
            }
            if let Some(at) = self.visit(current, spot) {
                let found = match self.document.layer(current) {
                    Layer::Context(0) => self.context(current, depth + 1, at),
                    Layer::Context(_) => None,
                    Layer::Positioned => self.positioned_box(current, depth, at),
                    Layer::Flow => self
                        .within(current, at)
                        .and_then(|within| self.positioned(current, depth + 1, within)),
                };
                if found.is_some() {
                    return found;
                }
            }
            child = self.previous(current, &mut steps);
        }
        None
    }

    /// `positioned`'s step for a positioned box with `z-index` auto (`current`, a child of the box at `depth`) the
    /// point reaches at `at`: its positioned boxes from the last, then its in-flow boxes, then the box itself.
    fn positioned_box(&self, current: u32, depth: usize, at: Spot) -> Option<u32> {
        if let Some(within) = self.within(current, at) {
            if let Some(found) = self.positioned(current, depth + 1, within) {
                return Some(found);
            }
            if let Some(found) = self.flow_from(current, depth + 1, within) {
                return Some(found);
            }
        }
        self.hits(current, at).then_some(current)
    }

    /// The layers of one sign of `slot`'s stacking context, from the highest, each from its last context in tree
    /// order. The contexts the point can reach are gathered in one walk, with where the walk stands at each, and
    /// sorted: what the walks of the context for each layer found (`layers_by_walks`, the fallback of a list that
    /// cannot grow), which cost the contexts times the layers when no layer holds the point's target (the audit of
    /// document ABI 45, H1, for hit tests: one runs at every move of the pointer).
    fn layers_of(&self, slot: u32, depth: usize, sign: Sign, spot: Spot) -> Option<u32> {
        #[cfg(test)]
        if HIT_LAYERS_BY_WALKS.with(|walks| walks.get()) {
            return self.layers_by_walks(slot, depth, sign, spot);
        }
        // A hit test inside a hit test finds the list borrowed: the walks.
        let Ok(base) = self.document.hit_layers.try_borrow().map(|list| list.len()) else {
            return self.layers_by_walks(slot, depth, sign, spot);
        };
        if !self.gather(slot, depth, sign, spot, base) {
            if let Ok(mut list) = self.document.hit_layers.try_borrow_mut() {
                list.truncate(base);
            }
            return self.layers_by_walks(slot, depth, sign, spot);
        }
        let end = {
            // The list held elsewhere (it is not, between a hit test's own borrows): the walks, as above.
            let Ok(mut list) = self.document.hit_layers.try_borrow_mut() else {
                return self.layers_by_walks(slot, depth, sign, spot);
            };
            // From the highest layer, then from the last in tree order (the order they were gathered in).
            list[base..].sort_unstable_by_key(|entry| (std::cmp::Reverse(entry.z), entry.order));
            list.len()
        };
        let mut found = None;
        for index in base..end {
            // Copied out: the context's own layers use the list past `end`, and take them off.
            let Some(entry) = self.document.hit_layers.try_borrow().ok().and_then(|list| list.get(index).copied()) else {
                return self.layers_by_walks(slot, depth, sign, spot);
            };
            found = self.context(entry.slot, entry.depth as usize + 1, entry.at);
            if found.is_some() {
                break;
            }
        }
        if let Ok(mut list) = self.document.hit_layers.try_borrow_mut() {
            list.truncate(base);
        }
        found
    }

    /// Adds to the document's list the contexts of `sign` inside `slot` that are its stacking context's own and that
    /// the point can reach, from the last in tree order (numbered from `base`); false when the list cannot grow.
    fn gather(&self, slot: u32, depth: usize, sign: Sign, spot: Spot, base: usize) -> bool {
        let mut steps = self.document.live_count;
        let mut child = self.last_child(slot, depth);
        let mut runs = Passing::among(&self.extents, slot, true);
        while let Some(current) = child {
            if runs.meets(current)
                && let Some(first) = self.past(&mut runs, spot)
            {
                child = self.previous(first, &mut steps);
                continue;
            }
            #[cfg(test)]
            HIT_LAYER_VISITS.with(|visits| visits.set(visits.get() + 1));
            if let Some(at) = self.visit(current, spot) {
                match self.document.layer(current) {
                    Layer::Context(z) => {
                        if sign.holds(z) && !self.push_hit(z, current, depth, at, base) {
                            return false;
                        }
                    }
                    _ => {
                        if let Some(within) = self.within(current, at)
                            && !self.gather(current, depth + 1, sign, within, base)
                        {
                            return false;
                        }
                    }
                }
            }
            child = self.previous(current, &mut steps);
        }
        true
    }

    /// Adds the context `slot` at `z` (`depth`, the point at `at` in it) to the document's list, numbered from `base`;
    /// false when the list cannot grow.
    fn push_hit(&self, z: i32, slot: u32, depth: usize, at: Spot, base: usize) -> bool {
        let Ok(mut list) = self.document.hit_layers.try_borrow_mut() else { return false };
        if list.try_reserve(1).is_err() {
            return false;
        }
        let order = (list.len() - base) as u32;
        list.push(GatheredHit { z, order, slot, depth: depth as u32, at });
        true
    }

    /// `layers_of` by walks of the context for each layer: what it falls back to.
    fn layers_by_walks(&self, slot: u32, depth: usize, sign: Sign, spot: Spot) -> Option<u32> {
        let mut below = None;
        while let Some(z) = self.next_layer(slot, depth, sign, below, spot) {
            if let Some(found) = self.layer(slot, depth, z, spot) {
                return Some(found);
            }
            below = Some(z);
        }
        None
    }

    /// The highest z-index of `sign` below `below` among the contexts inside `slot` the point can reach.
    fn next_layer(
        &self,
        slot: u32,
        depth: usize,
        sign: Sign,
        below: Option<i32>,
        spot: Spot,
    ) -> Option<i32> {
        let mut highest: Option<i32> = None;
        let mut steps = self.document.live_count;
        let mut child = self.last_child(slot, depth);
        while let Some(current) = child {
            #[cfg(test)]
            HIT_LAYER_VISITS.with(|visits| visits.set(visits.get() + 1));
            if let Some(at) = self.visit(current, spot) {
                let found = match self.document.layer(current) {
                    Layer::Context(z) => {
                        (sign.holds(z) && below.is_none_or(|below| z < below)).then_some(z)
                    }
                    _ => self.within(current, at).and_then(|within| {
                        self.next_layer(current, depth + 1, sign, below, within)
                    }),
                };
                if let Some(z) = found {
                    highest = Some(highest.map_or(z, |highest| highest.max(z)));
                }
            }
            child = self.previous(current, &mut steps);
        }
        highest
    }

    /// The contexts at `z` inside `slot` that are its stacking context's own, from the last.
    fn layer(&self, slot: u32, depth: usize, z: i32, spot: Spot) -> Option<u32> {
        let mut steps = self.document.live_count;
        let mut child = self.last_child(slot, depth);
        while let Some(current) = child {
            if let Some(at) = self.visit(current, spot) {
                match self.document.layer(current) {
                    Layer::Context(layer) => {
                        if layer == z
                            && let Some(found) = self.context(current, depth + 1, at)
                        {
                            return Some(found);
                        }
                    }
                    _ => {
                        if let Some(within) = self.within(current, at)
                            && let Some(found) = self.layer(current, depth + 1, z, within)
                        {
                            return Some(found);
                        }
                    }
                }
            }
            child = self.previous(current, &mut steps);
        }
        None
    }
}

/// A node's border-box radii, scaled to its box as the display list draws them.
fn clamped_radii(document: &UiDocument, slot: u32, rect: Rect) -> Radii {
    document
        .styles
        .get(slot as usize)
        .map_or(Radii::default(), |style| {
            let area = PaintRect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            };
            clamped(style.border_radii(), area)
        })
}

#[cfg(test)]
mod input_tests;
#[cfg(test)]
mod tests;
