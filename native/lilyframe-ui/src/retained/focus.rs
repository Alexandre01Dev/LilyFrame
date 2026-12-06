//! Focus and keyboard: which node takes keys, the sequential (Tab) order, and batched key inputs.
//!
//! A node takes focus when its style is focusable ([`Style::focus`]), it is not disabled
//! ([`super::access::DISABLED`]) and neither it nor an ancestor has `display: none`. The document focuses at most
//! one node. Focus moves by a key batch (`FocusNext`, `FocusPrevious`, `Focus`, `Blur`) or by a pointer: a pointer's
//! first button down focuses the deepest node of its hover chain that takes focus, or blurs when none does, as a
//! click does in a browser. `FocusOut` (the old node) then `FocusIn` (the new one) report every change; they do not
//! bubble. A focus moved by the keyboard is *visible* (CSS `:focus-visible`), one moved by a pointer is not.
//!
//! The sequential order is HTML's: nodes with a positive index first, by index then in tree order, then nodes with
//! index 0 in tree order; negative indices are skipped. `FocusNext` goes to the node after the focused one in that
//! order, wrapping around; from a node outside the order (a negative index), it continues after that node's tree
//! position. The core does not take Tab itself: a host sends `FocusNext` for a Tab its handlers left alone.
//!
//! `KeyDown`, `KeyUp` and `Text` go to the focused node, or to the root when none is focused (as keys go to the
//! body), and bubble: each carries its propagation path, the target first, then each ancestor to the root. Key
//! codes and modifiers are the host's and pass through untouched. When the focused node was removed or can no
//! longer take focus, the next batch first reports `FocusOut` for it (`target_removed` if it is gone) and focuses
//! nothing. A batch is staged and committed like a pointer batch: on error, or when an output buffer is too small,
//! nothing changes.
#![forbid(unsafe_code)]

use std::cmp::Ordering;

use super::{NodeId, UiDocument, committed_node};
use crate::flex::Display;
use crate::layout::MAX_DEPTH;

/// Inputs in one key batch.
pub const MAX_KEY_INPUTS: usize = 10_000;

/// What a key input does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// A key was pressed (or repeats, with `repeat`).
    Down,
    Up,
    /// Text was entered: `codepoint`.
    Text,
    /// Move focus forward in the sequential order (an unhandled Tab).
    FocusNext,
    /// Move focus backward (an unhandled Shift+Tab).
    FocusPrevious,
    /// Focus this node, which must take focus; `visible` says whether the focus is shown as by the keyboard.
    Focus {
        node: NodeId,
        visible: bool,
    },
    /// Focus nothing.
    Blur,
}

/// One host key input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub action: KeyAction,
    /// The host's key code (`Down`, `Up`); passed through.
    pub key: u32,
    /// The host's modifier bits; passed through.
    pub modifiers: u32,
    /// `Text`: a Unicode scalar value.
    pub codepoint: u32,
    /// `Down`: the key is repeating.
    pub repeat: bool,
}

/// What happened, at which node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEventKind {
    FocusOut,
    FocusIn,
    KeyDown,
    KeyUp,
    Text,
}

/// One key or focus event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub kind: KeyEventKind,
    /// Index of the input that produced it.
    pub input: u32,
    pub key: u32,
    pub modifiers: u32,
    pub codepoint: u32,
    pub repeat: bool,
    /// `FocusIn`: the focus is shown as by the keyboard; `KeyDown`, `KeyUp`, `Text`: the target's focus is.
    pub focus_visible: bool,
    /// `FocusOut` for a node that no longer exists.
    pub target_removed: bool,
    pub target: NodeId,
    /// `KeyDown`, `KeyUp`, `Text`: the propagation path in [`UiDocument::last_key_paths`].
    pub path_start: u32,
    pub path_length: u32,
}

/// Why a key batch was rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    InvalidCount,
    /// A `Text` codepoint that is not a Unicode scalar value.
    MalformedInput,
    /// `Focus` of a node that does not take focus (or is not a live node of this document).
    NotFocusable,
    AllocationFailed,
}

/// A rejected key batch and the input responsible, when there is one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyFailure {
    pub error: KeyError,
    pub input: Option<usize>,
}

/// A sequential-order position: (group, index, tree order); positive indices are group 0, index 0 is group 1.
type Place = (u8, u32, usize);

/// A focusable node's place in the sequential order from its `tabindex` and its tree order: positive indices first,
/// in their order, then the others in tree order.
fn focus_place(index: i32, order: usize) -> Place {
    if index > 0 {
        (0, index as u32, order)
    } else {
        (1, 0, order)
    }
}

/// Keeps `candidate` in `best` when there is none yet or when it compares to it as `wanted`.
fn keep_if(best: &mut Option<(Place, u32)>, candidate: (Place, u32), wanted: Ordering) {
    if best.is_none_or(|(place, _)| candidate.0.cmp(&place) == wanted) {
        *best = Some(candidate);
    }
}

impl UiDocument {
    /// The focused node, if it still takes focus.
    pub fn focused(&self) -> Option<NodeId> {
        self.focused.filter(|&node| self.takes_focus(node))
    }

    /// Whether the focus is shown as by the keyboard (CSS `:focus-visible`).
    pub fn focus_visible(&self) -> bool {
        self.focused().is_some() && self.focus_visible
    }

    /// Whether `node` is a live committed node that takes focus: focusable, not disabled, not hidden.
    pub fn takes_focus(&self, node: NodeId) -> bool {
        if committed_node(&self.slots, self.epoch, node).is_none()
            || !self.styles[node.slot as usize].takes_focus()
        {
            return false;
        }
        let mut current = Some(node.slot);
        let mut budget = MAX_DEPTH as usize + 1;
        while let Some(slot) = current {
            if budget == 0 || self.styles[slot as usize].layout.display == Display::None {
                return false;
            }
            budget -= 1;
            current = self.slots[slot as usize].node.and_then(|node| node.parent);
        }
        true
    }

    /// Whether `node` is focused or holds the focused node (CSS `:focus-within`).
    pub(super) fn focus_within(&self, node: NodeId) -> bool {
        let Some(focused) = self.focused() else {
            return false;
        };
        let mut current = Some(focused.slot);
        while let Some(slot) = current {
            if slot == node.slot && self.slots[slot as usize].generation == node.generation {
                return node.epoch == self.epoch;
            }
            current = self.slots[slot as usize].node.and_then(|node| node.parent);
        }
        false
    }

    /// The node after (or before) `from` in the sequential order, wrapping around; `None` when no node is in it.
    pub fn sequential_focus(&self, from: Option<NodeId>, backwards: bool) -> Option<NodeId> {
        let from = from.filter(|&node| committed_node(&self.slots, self.epoch, node).is_some());
        let mut current: Option<Place> = None;
        let mut first: Option<(Place, u32)> = None;
        let mut last: Option<(Place, u32)> = None;
        let mut after: Option<(Place, u32)> = None;
        let mut before: Option<(Place, u32)> = None;
        // Pass 1: the focused node's place (its tree order is needed before comparing).
        if let Some(node) = from {
            self.walk_shown(|slot, order| {
                if slot == node.slot {
                    current = Some(focus_place(self.styles[slot as usize].focus.unwrap_or(0), order));
                }
            });
        }
        self.walk_shown(|slot, order| {
            let style = &self.styles[slot as usize];
            let Some(index) = style.focus.filter(|&index| index >= 0) else {
                return;
            };
            if !style.takes_focus() {
                return;
            }
            let place = focus_place(index, order);
            keep_if(&mut first, (place, slot), Ordering::Less);
            keep_if(&mut last, (place, slot), Ordering::Greater);
            if let Some(current) = current {
                if place > current {
                    keep_if(&mut after, (place, slot), Ordering::Less);
                }
                if place < current {
                    keep_if(&mut before, (place, slot), Ordering::Greater);
                }
            }
        });
        let chosen = if backwards {
            before.or(last)
        } else {
            after.or(first)
        };
        chosen.map(|(_, slot)| self.id_of_slot(slot))
    }

    fn id_of_slot(&self, slot: u32) -> NodeId {
        NodeId {
            epoch: self.epoch,
            slot,
            generation: self.slots[slot as usize].generation,
        }
    }

    /// Calls `visit(slot, tree order)` for every committed node outside a `display: none` subtree, in tree order.
    fn walk_shown(&self, mut visit: impl FnMut(u32, usize)) {
        let Some(root) = self.root else {
            return;
        };
        let mut current = Some(root);
        let mut order = 0usize;
        // Bounded even on a corrupted arena: at most the live nodes, and climbs of at most the arena.
        let mut budget = self.live_count;
        while let Some(slot) = current {
            if budget == 0 {
                return;
            }
            budget -= 1;
            let Some(node) = self.slots.get(slot as usize).and_then(|entry| entry.node) else {
                return;
            };
            let shown = self.styles[slot as usize].layout.display != Display::None;
            if shown {
                visit(slot, order);
                order += 1;
            }
            current = match node.first_child.filter(|_| shown) {
                Some(child) => Some(child),
                None => self.shown_after(slot),
            };
        }
    }

    /// The node after `slot`'s subtree in `walk_shown`: the next sibling of it or of its nearest ancestor below the
    /// root; climbs of at most the arena.
    fn shown_after(&self, slot: u32) -> Option<u32> {
        let mut cursor = Some(slot);
        for _ in 0..self.slots.len() {
            let index = cursor.filter(|&index| Some(index) != self.root)?;
            let cursor_node = self.slots[index as usize].node;
            if let Some(sibling) = cursor_node.and_then(|node| node.next_sibling) {
                return Some(sibling);
            }
            cursor = cursor_node.and_then(|node| node.parent);
        }
        None
    }

    /// Start staging focus from the committed state; a focus that no longer holds is dropped, and returned with
    /// whether its node is gone, for the batch to report.
    pub(super) fn stage_focus(&mut self) -> Option<(NodeId, bool)> {
        self.staged_focused = self.focused;
        self.staged_focus_visible = self.focus_visible;
        let focused = self.staged_focused?;
        if self.takes_focus(focused) {
            return None;
        }
        self.staged_focused = None;
        self.staged_focus_visible = false;
        let removed = committed_node(&self.slots, self.epoch, focused).is_none();
        Some((focused, removed))
    }

    /// Move the staged focus; returns the (old, new) nodes when the focused node changed.
    pub(super) fn move_focus(
        &mut self,
        target: Option<NodeId>,
        visible: bool,
    ) -> Option<(Option<NodeId>, Option<NodeId>)> {
        let old = self.staged_focused;
        self.staged_focus_visible = target.is_some() && visible;
        if old == target {
            return None;
        }
        self.staged_focused = target;
        Some((old, target))
    }

    pub(super) fn commit_focus(&mut self) {
        self.focused = self.staged_focused;
        self.focus_visible = self.staged_focus_visible;
    }

    /// Apply key inputs in order and return their events.
    pub fn dispatch_keys(&mut self, inputs: &[KeyInput]) -> Result<&[KeyEvent], KeyFailure> {
        self.stage_keys(inputs)?;
        self.commit_keys();
        Ok(&self.key_events)
    }

    /// Events of the last key batch.
    pub fn last_key_events(&self) -> &[KeyEvent] {
        &self.key_events
    }

    /// Propagation paths of the last key batch's key events.
    pub fn last_key_paths(&self) -> &[NodeId] {
        &self.key_paths
    }

    /// Stage a key batch without changing the committed focus; returns the event count.
    pub(crate) fn stage_keys(&mut self, inputs: &[KeyInput]) -> Result<usize, KeyFailure> {
        self.key_events.clear();
        self.key_paths.clear();
        if inputs.len() > MAX_KEY_INPUTS {
            return Err(KeyFailure {
                error: KeyError::InvalidCount,
                input: None,
            });
        }
        if let Some((gone, removed)) = self.stage_focus()
            && !inputs.is_empty()
        {
            self.push_key(KeyEventKind::FocusOut, 0, &inputs[0], gone, removed, false)
                .map_err(|error| KeyFailure {
                    error,
                    input: Some(0),
                })?;
        }
        for (index, input) in inputs.iter().enumerate() {
            if let Err(error) = self.stage_key(index, input) {
                self.key_events.clear();
                self.key_paths.clear();
                return Err(KeyFailure {
                    error,
                    input: Some(index),
                });
            }
        }
        Ok(self.key_events.len())
    }

    /// Publish the staged focus. Infallible.
    pub(crate) fn commit_keys(&mut self) {
        self.commit_focus();
    }

    /// Forget a staged key batch.
    pub(crate) fn discard_keys(&mut self) {
        self.key_events.clear();
        self.key_paths.clear();
    }

    fn stage_key(&mut self, index: usize, input: &KeyInput) -> Result<(), KeyError> {
        let target = match input.action {
            KeyAction::Down | KeyAction::Up => None,
            KeyAction::Text => {
                if char::from_u32(input.codepoint).is_none() {
                    return Err(KeyError::MalformedInput);
                }
                None
            }
            KeyAction::FocusNext | KeyAction::FocusPrevious => {
                let backwards = input.action == KeyAction::FocusPrevious;
                match self.sequential_focus(self.staged_focused, backwards) {
                    Some(next) => Some((Some(next), true)),
                    None => return Ok(()),
                }
            }
            KeyAction::Focus { node, visible } => {
                if !self.takes_focus(node) {
                    return Err(KeyError::NotFocusable);
                }
                Some((Some(node), visible))
            }
            KeyAction::Blur => Some((None, false)),
        };
        if let Some((target, visible)) = target {
            return self.stage_focus_move(index, input, target, visible);
        }
        let kind = match input.action {
            KeyAction::Down => KeyEventKind::KeyDown,
            KeyAction::Up => KeyEventKind::KeyUp,
            _ => KeyEventKind::Text,
        };
        // Keys go to the focused node, or to the root when nothing is focused.
        let Some(target) = self
            .staged_focused
            .or_else(|| self.root.map(|root| self.id_of_slot(root)))
        else {
            return Ok(());
        };
        let visible = self.staged_focused.is_some() && self.staged_focus_visible;
        self.push_key(kind, index, input, target, false, visible)
    }

    /// `stage_key`'s focus move to `target` (none: blur): the focus-out and focus-in events of the nodes that lose
    /// and gain it, when it moves.
    fn stage_focus_move(
        &mut self,
        index: usize,
        input: &KeyInput,
        target: Option<NodeId>,
        visible: bool,
    ) -> Result<(), KeyError> {
        let Some((old, new)) = self.move_focus(target, visible) else {
            return Ok(());
        };
        if let Some(old) = old {
            self.push_key(KeyEventKind::FocusOut, index, input, old, false, false)?;
        }
        if let Some(new) = new {
            self.push_key(KeyEventKind::FocusIn, index, input, new, false, visible)?;
        }
        Ok(())
    }

    fn push_key(
        &mut self,
        kind: KeyEventKind,
        index: usize,
        input: &KeyInput,
        target: NodeId,
        target_removed: bool,
        focus_visible: bool,
    ) -> Result<(), KeyError> {
        let failed = |_| KeyError::AllocationFailed;
        self.key_events.try_reserve(1).map_err(failed)?;
        let bubbles = matches!(
            kind,
            KeyEventKind::KeyDown | KeyEventKind::KeyUp | KeyEventKind::Text
        );
        let path_start = self.key_paths.len() as u32;
        let mut path_length = 0u32;
        if bubbles {
            self.key_paths
                .try_reserve(MAX_DEPTH as usize)
                .map_err(failed)?;
            let mut current = Some(target.slot);
            while let Some(slot) = current {
                if path_length as usize == MAX_DEPTH as usize {
                    break;
                }
                self.key_paths.push(self.id_of_slot(slot));
                path_length += 1;
                current = self.slots[slot as usize].node.and_then(|node| node.parent);
            }
        }
        let (key, modifiers, codepoint, repeat) = match kind {
            KeyEventKind::KeyDown | KeyEventKind::KeyUp => (
                input.key,
                input.modifiers,
                0,
                input.repeat && kind == KeyEventKind::KeyDown,
            ),
            KeyEventKind::Text => (0, input.modifiers, input.codepoint, false),
            _ => (0, 0, 0, false),
        };
        self.key_events.push(KeyEvent {
            kind,
            // Bounded by MAX_KEY_INPUTS.
            input: index as u32,
            key,
            modifiers,
            codepoint,
            repeat,
            focus_visible,
            target_removed,
            target,
            path_start: if path_length == 0 { 0 } else { path_start },
            path_length,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests;
