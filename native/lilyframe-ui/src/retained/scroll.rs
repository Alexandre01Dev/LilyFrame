//! Scroll offsets (document ABI 18): how far the host scrolled a scroll container, clamped to its scrollable
//! overflow as Chromium clamps it, and what follows from it. A scroll container (`overflow` hidden, scroll or auto;
//! `clip` is not one) draws its descendants moved up and left by its offset, inside its clip; its own box stays.
//! Hit-testing, cursors, pointer events, the display list and the accessibility tree see the boxes where they are
//! drawn; the layout and the scene keep them where they are laid out.

use super::{NodeId, Slot, UiDocument, committed_node};
use crate::flex::{Display, Overflow, Position, Style};
use crate::layout::MAX_DEPTH;

/// A scroll container's scroll position and how far it scrolls (0 for a box that does not).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollState {
    pub x: f64,
    pub y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// Why scroll offsets were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollError {
    /// An offset that is not finite.
    Malformed,
    AllocationFailed,
}

/// A node scrolled from its origin.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScrollOffset {
    slot: u32,
    generation: u32,
    x: f64,
    y: f64,
}

/// An absolute box (a `display: contents` node has none).
fn absolute(layout: &Style) -> bool {
    layout.position == Position::Absolute && layout.display != Display::Contents
}

/// Overflow values that make a scroll container (CSS Overflow 3 §3).
pub(super) fn scrolls(overflow: Overflow) -> bool {
    matches!(
        overflow,
        Overflow::Hidden | Overflow::Scroll | Overflow::Auto
    )
}

/// Scrollable overflow this close to the scrollport is none (the layout's rounding).
const ROOM_EPSILON: f64 = 1e-7;

impl UiDocument {
    /// A live node's scroll state, `None` for an identifier that names no live node of this document.
    pub fn scroll(&self, node: NodeId) -> Option<ScrollState> {
        committed_node(&self.slots, self.epoch, node)?;
        let (x, y) = self.scroll_of(node.slot);
        let (max_x, max_y) = self.scroll_room(node.slot);
        Some(ScrollState { x, y, max_x, max_y })
    }

    /// `scroll_max` of the committed document, walked once for each scene and document revision (scrolling changes
    /// neither).
    fn scroll_room(&self, slot: u32) -> (f64, f64) {
        /// Past this many boxes asked about at once, the list is walked for longer than it saves.
        const KEPT: usize = 256;
        let mut rooms = self.scroll_rooms.borrow_mut();
        if rooms.0 != self.scene_revision || rooms.1 != self.document_revision {
            (rooms.0, rooms.1) = (self.scene_revision, self.document_revision);
            rooms.2.clear();
        }
        if let Some(&(_, room)) = rooms.2.iter().find(|(s, _)| *s == slot) {
            return room;
        }
        let room = self.scroll_max(slot);
        if rooms.2.len() < KEPT {
            rooms.2.push((slot, room));
        }
        room
    }

    /// Room for `count` more scrolled nodes, so that as many [`Self::set_scroll`] calls allocate nothing.
    pub fn reserve_scrolls(&mut self, count: usize) -> Result<(), ScrollError> {
        self.scrolls
            .try_reserve(count)
            .map_err(|_| ScrollError::AllocationFailed)
    }

    /// Scroll a live node to (`x`, `y`), each clamped between 0 and how far it scrolls (a box that is not a scroll
    /// container stays at 0), and return its state; `None` for an identifier that names no live node (nothing
    /// changes). The offset holds until the host sets another, or a batch leaves it too far (it is clamped again),
    /// or the node is removed. The host draws the display list again.
    pub fn set_scroll(
        &mut self,
        node: NodeId,
        x: f64,
        y: f64,
    ) -> Result<Option<ScrollState>, ScrollError> {
        if !(x.is_finite() && y.is_finite()) {
            return Err(ScrollError::Malformed);
        }
        if committed_node(&self.slots, self.epoch, node).is_none() {
            return Ok(None);
        }
        let (max_x, max_y) = self.scroll_max(node.slot);
        let (x, y) = (x.clamp(0.0, max_x), y.clamp(0.0, max_y));
        let index = self
            .scrolls
            .iter()
            .position(|entry| entry.slot == node.slot);
        match (index, x == 0.0 && y == 0.0) {
            (Some(index), true) => {
                self.scrolls.swap_remove(index);
            }
            (Some(index), false) => {
                self.scrolls[index] = ScrollOffset {
                    slot: node.slot,
                    generation: node.generation,
                    x,
                    y,
                };
            }
            (None, true) => {}
            (None, false) => {
                self.reserve_scrolls(1)?;
                self.scrolls.push(ScrollOffset {
                    slot: node.slot,
                    generation: node.generation,
                    x,
                    y,
                });
            }
        }
        Ok(Some(ScrollState { x, y, max_x, max_y }))
    }

    /// A committed slot's own scroll offset.
    pub(super) fn scroll_of(&self, slot: u32) -> (f64, f64) {
        if self.scrolls.is_empty() {
            return (0.0, 0.0);
        }
        self.scrolls
            .iter()
            .find(|entry| entry.slot == slot)
            .map_or((0.0, 0.0), |entry| (entry.x, entry.y))
    }

    /// How far a committed slot is drawn up and left of where it is laid out: its ancestors' offsets, up to the
    /// nearest fixed box it is or is in (which no offset moves), but for those between an absolute box it is or is in and
    /// that one's containing block, which do not move it.
    pub(super) fn scrolled_by(&self, slot: u32) -> (f64, f64) {
        let (mut x, mut y) = (0.0, 0.0);
        if self.scrolls.is_empty() {
            return (x, y);
        }
        let mut current = slot;
        let mut out = false;
        for _ in 0..MAX_DEPTH {
            if self.styles[current as usize].layout.position == Position::Fixed {
                // (Placed by the transformed box it is in, and moved by what moves that one.)
                let Some(holder) = self.fixed_in(current) else { break };
                let (dx, dy) = self.scroll_of(holder);
                (x, y) = (x + dx, y + dy);
                (current, out) = (holder, false);
                continue;
            }
            let Some(parent) = self.parent_slot(current) else {
                break;
            };
            out = self.passes_by(current, parent, out);
            if !out {
                let (dx, dy) = self.scroll_of(parent);
                x += dx;
                y += dy;
            }
            current = parent;
        }
        (x, y)
    }

    /// On the way up from a box to its containing blocks, at `current`'s parent: whether an absolute box on the way
    /// (`current`, or one below it when `out`) is out of `parent`, which is no containing block of it.
    pub(super) fn passes_by(&self, current: u32, parent: u32, out: bool) -> bool {
        (out || absolute(&self.styles[current as usize].layout)) && !self.contains_absolute(parent)
    }

    fn parent_slot(&self, slot: u32) -> Option<u32> {
        self.slots
            .get(slot as usize)
            .and_then(|entry: &Slot| entry.node.as_ref())
            .and_then(|node| node.parent)
    }

    /// How far a committed slot scrolls (CSS Overflow 3 §2.2, as Chromium): what its scrollable overflow reaches past
    /// its scrollport (its padding box less its scrollbars), right and down. Its scrollable overflow is its children's
    /// border boxes, the in-flow ones with its end padding after them, and what their descendants reach while no box
    /// clips them; what overflows above or to the left cannot be scrolled to, and fixed boxes do not scroll, nor do the
    /// absolute ones whose containing block is above it.
    pub(super) fn scroll_max(&self, slot: u32) -> (f64, f64) {
        let style = &self.styles[slot as usize].layout;
        let Some(node) = self.slots[slot as usize].node.as_ref() else {
            return (0.0, 0.0);
        };
        let Some(rect) = node.rect else {
            return (0.0, 0.0);
        };
        let (scrolls_x, scrolls_y) = (scrolls(style.overflow), scrolls(style.overflow_y()));
        if !(scrolls_x || scrolls_y) || style.display == Display::None {
            return (0.0, 0.0);
        }
        let [end_x, end_y, bar_x, bar_y] = node.scroller.map(f64::from);
        let port_right = rect.x + rect.width - style.border.right - bar_x;
        let port_bottom = rect.y + rect.height - style.border.bottom - bar_y;
        let (right, bottom) = self.children_overflow(slot, (port_right, port_bottom), (end_x, end_y));
        let room = |reach: f64, edge: f64| {
            let room = reach - edge;
            if room > ROOM_EPSILON { room } else { 0.0 }
        };
        // An axis that does not scroll (`clip` beside a scrolling axis) has no room (Blink:
        // `PaintLayerScrollableArea::ScrollableAxes`, paint/paint_layer_scrollable_area.cc).
        (
            if scrolls_x { room(right, port_right) } else { 0.0 },
            if scrolls_y { room(bottom, port_bottom) } else { 0.0 },
        )
    }

    /// How far what a box that is no scroll container holds goes past its client area, right and down (its `scrollWidth`
    /// and `scrollHeight` count it, though nothing scrolls it there; without the end padding a scroll container adds:
    /// Blink's `LayoutBox::ScrollWidth`, core/layout/layout_box.cc).
    pub(super) fn overflow_past(&self, slot: u32, client: (f64, f64)) -> (f64, f64) {
        let Some(rect) = self.slots[slot as usize].node.as_ref().and_then(|node| node.rect) else {
            return (0.0, 0.0);
        };
        let border = &self.styles[slot as usize].layout.border;
        let port = (rect.x + border.left + client.0, rect.y + border.top + client.1);
        let (right, bottom) = self.children_overflow(slot, port, (0.0, 0.0));
        let past = |reach: f64, edge: f64| if reach - edge > ROOM_EPSILON { reach - edge } else { 0.0 };
        (past(right, port.0), past(bottom, port.1))
    }

    /// The right and bottom edges, from `(right, bottom)` on, of the scrollable overflow of `slot`: its children, the
    /// in-flow ones with its end padding (`end`) after them, and what their descendants reach while no box clips them;
    /// fixed boxes do not scroll, nor do the absolute ones whose containing block is above it.
    fn children_overflow(&self, slot: u32, (mut right, mut bottom): (f64, f64), (end_x, end_y): (f64, f64)) -> (f64, f64) {
        let absolutes = self.contains_absolute(slot);
        let mut child = self.slots[slot as usize].node.as_ref().and_then(|node| node.first_child);
        let mut steps = self.live_count;
        while let Some(current) = child {
            let child_style = &self.styles[current as usize].layout;
            if child_style.display != Display::None
                && child_style.position != Position::Fixed
                && (absolutes || !absolute(child_style))
                && let Some(child_rect) = self.slots[current as usize].node.as_ref().and_then(|node| node.rect)
            {
                let (pad_x, pad_y) = if !child_style.position.out_of_flow() { (end_x, end_y) } else { (0.0, 0.0) };
                right = right.max(child_rect.x + child_rect.width + pad_x);
                bottom = bottom.max(child_rect.y + child_rect.height + pad_y);
                let (reach_x, reach_y) = self.reach(current, 0, absolutes);
                right = right.max(reach_x);
                bottom = bottom.max(reach_y);
            }
            let Some(left) = steps.checked_sub(1) else {
                break;
            };
            steps = left;
            child = self.slots[current as usize].node.as_ref().and_then(|node| node.next_sibling);
        }
        (right, bottom)
    }

    /// The right and bottom edges of a box and of what its descendants reach while it does not clip them; `absolutes`:
    /// the absolute boxes whose containing block is above it count.
    fn reach(&self, slot: u32, depth: usize, absolutes: bool) -> (f64, f64) {
        let Some(node) = self.slots[slot as usize].node.as_ref() else {
            return (f64::NEG_INFINITY, f64::NEG_INFINITY);
        };
        let Some(rect) = node.rect else {
            return (f64::NEG_INFINITY, f64::NEG_INFINITY);
        };
        let (mut right, mut bottom) = (rect.x + rect.width, rect.y + rect.height);
        // An axis it clips keeps its descendants within its own box on that axis only (`overflow-x: clip` beside
        // `overflow-y: visible`; Blink: `ScrollableOverflowCalculator::ScrollableOverflowForPropagation`,
        // core/layout/scrollable_overflow_calculator.cc).
        let (clips_x, clips_y) = self.styles[slot as usize].layout.clip_axes();
        let own = (right, bottom);
        let escaped = if absolutes && (clips_x || clips_y) {
            self.escaped(slot, depth)
        } else {
            (f64::NEG_INFINITY, f64::NEG_INFINITY)
        };
        if depth < MAX_DEPTH as usize && !(clips_x && clips_y) {
            let absolutes = absolutes || self.contains_absolute(slot);
            let mut child = node.first_child;
            let mut steps = self.live_count;
            while let Some(current) = child {
                let layout = &self.styles[current as usize].layout;
                if layout.display != Display::None
                    && layout.position != Position::Fixed
                    && (absolutes || !absolute(layout))
                {
                    let (reach_x, reach_y) = self.reach(current, depth + 1, absolutes);
                    right = right.max(reach_x);
                    bottom = bottom.max(reach_y);
                }
                let Some(left) = steps.checked_sub(1) else {
                    break;
                };
                steps = left;
                child = self.slots[current as usize]
                    .node
                    .as_ref()
                    .and_then(|node| node.next_sibling);
            }
        }
        if clips_x {
            right = own.0;
        }
        if clips_y {
            bottom = own.1;
        }
        (right.max(escaped.0), bottom.max(escaped.1))
    }

    /// The right and bottom edges of what the absolute boxes below a box reach that are out of its clip: it is no
    /// containing block of theirs (`UiDocument::lets_absolute_out`).
    #[inline(never)]
    fn escaped(&self, slot: u32, depth: usize) -> (f64, f64) {
        let (mut right, mut bottom) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        if depth >= MAX_DEPTH as usize || !self.lets_absolute_out(slot) {
            return (right, bottom);
        }
        let mut child = self.slots[slot as usize].node.as_ref().and_then(|node| node.first_child);
        let mut steps = self.live_count;
        while let Some(current) = child {
            let layout = &self.styles[current as usize].layout;
            if layout.display != Display::None {
                let (reach_x, reach_y) = if absolute(layout) {
                    self.reach(current, depth + 1, true)
                } else {
                    self.escaped(current, depth + 1)
                };
                right = right.max(reach_x);
                bottom = bottom.max(reach_y);
            }
            let Some(left) = steps.checked_sub(1) else {
                break;
            };
            steps = left;
            child = self.slots[current as usize].node.as_ref().and_then(|node| node.next_sibling);
        }
        (right, bottom)
    }

    /// After a batch: forget the offsets of removed nodes, and clamp the others to how far their nodes scroll now.
    pub(super) fn clamp_scrolls(&mut self) {
        let mut index = 0;
        while index < self.scrolls.len() {
            let entry = self.scrolls[index];
            let live = self
                .slots
                .get(entry.slot as usize)
                .is_some_and(|slot| slot.generation == entry.generation && slot.node.is_some());
            // (Held batches: the boxes it scrolls are not placed yet, and it is clamped once they are.)
            let (max_x, max_y) = if live && self.layout_owed {
                (f64::INFINITY, f64::INFINITY)
            } else if live {
                self.scroll_max(entry.slot)
            } else {
                (0.0, 0.0)
            };
            let (x, y) = (entry.x.min(max_x), entry.y.min(max_y));
            if x == 0.0 && y == 0.0 {
                self.scrolls.swap_remove(index);
            } else {
                self.scrolls[index].x = x;
                self.scrolls[index].y = y;
                index += 1;
            }
        }
    }
}
