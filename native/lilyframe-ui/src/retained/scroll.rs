//! Scroll offsets (document ABI 18): how far the host scrolled a scroll container, clamped to its scrollable
//! overflow as Chromium clamps it, and what follows from it. A scroll container (`overflow` hidden, scroll or auto;
//! `clip` is not one) draws its descendants moved up and left by its offset, inside its clip; its own box stays.
//! Hit-testing, cursors, pointer events, the display list and the accessibility tree see the boxes where they are
//! drawn; the layout and the scene keep them where they are laid out.

use super::{NodeId, Slot, UiDocument, committed_node};
use crate::flex::{Display, Overflow, Position, Style};
use crate::layout::MAX_DEPTH;

/// A scroll container's scroll position and how far it scrolls (0 for a box that does not): from `min_x` to `max_x`, 0
/// or less and 0 or more, one of them 0 (`flex::pass::scrolls_back`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollState {
    pub x: f64,
    pub y: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub min_x: f64,
    pub min_y: f64,
}

/// How far a box scrolls, along x then y: the least and the most offset.
pub(super) type Range = [(f64, f64); 2];

/// Nothing: what a union starts from.
const NOTHING: [f64; 4] = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];

/// The left, top, right and bottom edges around two boxes.
fn around(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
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
    pub(super) slot: u32,
    pub(super) generation: u32,
    pub(super) x: f64,
    pub(super) y: f64,
}

/// Where a slot's offset is in the list, or would be: in the slots' order, once each.
pub(super) fn entry_of(scrolls: &[ScrollOffset], slot: u32) -> Result<usize, usize> {
    scrolls.binary_search_by_key(&slot, |entry| entry.slot)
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
        let [(min_x, max_x), (min_y, max_y)] = self.scroll_room(node.slot);
        Some(ScrollState { x, y, max_x, max_y, min_x, min_y })
    }

    /// `scroll_range` of the committed document, walked once for each scene and document revision (scrolling changes
    /// neither).
    fn scroll_room(&self, slot: u32) -> Range {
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
        let room = self.scroll_range(slot);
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

    /// Scroll a live node to (`x`, `y`), each clamped to how far it scrolls (a box that is not a scroll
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
        let [(min_x, max_x), (min_y, max_y)] = self.scroll_range(node.slot);
        let (x, y) = (x.clamp(min_x, max_x), y.clamp(min_y, max_y));
        let index = entry_of(&self.scrolls, node.slot);
        // The boxes anchored to one it scrolls follow, at the next batch (`stage_anchors`).
        if self.scroll_of(node.slot) != (x, y) && self.holds_anchor(node.slot) && !self.anchor_dirty.contains(&node.slot) {
            self.anchor_dirty.try_reserve(1).map_err(|_| ScrollError::AllocationFailed)?;
            self.anchor_dirty.push(node.slot);
        }
        if self.scroll_of(node.slot) != (x, y) {
            self.note_scrolled(node.slot);
        }
        match (index, x == 0.0 && y == 0.0) {
            (Ok(index), true) => {
                self.scrolls.remove(index);
            }
            (Ok(index), false) => {
                self.scrolls[index] = ScrollOffset {
                    slot: node.slot,
                    generation: node.generation,
                    x,
                    y,
                };
            }
            (Err(_), true) => {}
            (Err(index), false) => {
                self.reserve_scrolls(1)?;
                self.scrolls.insert(index, ScrollOffset {
                    slot: node.slot,
                    generation: node.generation,
                    x,
                    y,
                });
            }
        }
        Ok(Some(ScrollState { x, y, max_x, max_y, min_x, min_y }))
    }

    /// A committed slot's own scroll offset.
    pub(super) fn scroll_of(&self, slot: u32) -> (f64, f64) {
        entry_of(&self.scrolls, slot).map_or((0.0, 0.0), |index| (self.scrolls[index].x, self.scrolls[index].y))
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
    /// its scrollport (its padding box less its scrollbars), right and down, or left and up on an axis whose content goes
    /// that way (`flex::pass::scrolls_back`: 0 at most then). Its scrollable overflow is its children's
    /// border boxes, the in-flow ones with its end padding after them, and what their descendants reach while no box
    /// clips them; what overflows the other side cannot be scrolled to, and fixed boxes do not scroll, nor do the
    /// absolute ones whose containing block is above it.
    pub(super) fn scroll_range(&self, slot: u32) -> Range {
        const NONE: Range = [(0.0, 0.0); 2];
        let style = &self.styles[slot as usize].layout;
        let Some(node) = self.slots[slot as usize].node.as_ref() else {
            return NONE;
        };
        let Some(rect) = node.rect else {
            return NONE;
        };
        let (scrolls_x, scrolls_y) = (scrolls(style.overflow), scrolls(style.overflow_y()));
        if !(scrolls_x || scrolls_y) || style.display == Display::None {
            return NONE;
        }
        let [end_x, end_y, bar_x, bar_y] = node.scroller.map(f64::from);
        let (bar_left, bar_right) = if style.bar_on_left() { (bar_x, 0.0) } else { (0.0, bar_x) };
        let port = [
            rect.x + style.border.left + bar_left,
            rect.y + style.border.top,
            rect.x + rect.width - style.border.right - bar_right,
            rect.y + rect.height - style.border.bottom - bar_y,
        ];
        let [x, y] = self.past(slot, port, (end_x, end_y));
        // An axis that does not scroll (`clip` beside a scrolling axis) has no room (Blink:
        // `PaintLayerScrollableArea::ScrollableAxes`, paint/paint_layer_scrollable_area.cc).
        [if scrolls_x { x } else { NONE[0] }, if scrolls_y { y } else { NONE[1] }]
    }

    /// How far what a box that is no scroll container holds goes past its client area, across and down (its `scrollWidth`
    /// and `scrollHeight` count it, though nothing scrolls it there; without the end padding a scroll container adds:
    /// Blink's `LayoutBox::ScrollWidth`, core/layout/layout_box.cc).
    pub(super) fn overflow_past(&self, slot: u32, client: (f64, f64)) -> Range {
        let Some(rect) = self.slots[slot as usize].node.as_ref().and_then(|node| node.rect) else {
            return [(0.0, 0.0); 2];
        };
        let border = &self.styles[slot as usize].layout.border;
        let (left, top) = (rect.x + border.left, rect.y + border.top);
        self.past(slot, [left, top, left + client.0, top + client.1], (0.0, 0.0))
    }

    /// How far a box's scrollable overflow goes past `port` on the side its content goes, on each axis.
    fn past(&self, slot: u32, port: [f64; 4], end: (f64, f64)) -> Range {
        let (left, up) = crate::flex::pass::scrolls_back(&self.styles[slot as usize].layout);
        // (The end padding is on that side.)
        let pad = |back: bool, end: f64| if back { (end, 0.0) } else { (0.0, end) };
        let (x, y) = (pad(left, end.0), pad(up, end.1));
        let reach = self.children_overflow(slot, port, [x.0, y.0, x.1, y.1]);
        let room = |room: f64| if room > ROOM_EPSILON { room } else { 0.0 };
        [(left, 0), (up, 1)].map(|(back, axis)| if back { (-room(port[axis] - reach[axis]), 0.0) } else { (0.0, room(reach[axis + 2] - port[axis + 2])) })
    }

    /// The edges, from `reach` on, of the scrollable overflow of `slot`: its children, the
    /// in-flow ones with its end padding (`end`, on each side) around them, and what their descendants reach while no box
    /// clips them; fixed boxes do not scroll, nor do the absolute ones whose containing block is above it.
    fn children_overflow(&self, slot: u32, mut reach: [f64; 4], end: [f64; 4]) -> [f64; 4] {
        let absolutes = self.contains_absolute(slot);
        let mut child = self.slots[slot as usize].node.as_ref().and_then(|node| node.first_child);
        let mut steps = self.live_count;
        while let Some(current) = child {
            let child_style = &self.styles[current as usize].layout;
            if child_style.display != Display::None
                && child_style.position != Position::Fixed
                && (absolutes || !absolute(child_style))
                && let Some(rect) = self.slots[current as usize].node.as_ref().and_then(|node| node.rect)
            {
                let rect = self.set_at(current, rect);
                let [left, top, right, bottom] = if !child_style.position.out_of_flow() { end } else { [0.0; 4] };
                reach = around(reach, [rect.x - left, rect.y - top, rect.x + rect.width + right, rect.y + rect.height + bottom]);
                reach = around(reach, self.reach(current, 0, absolutes));
            }
            let Some(left) = steps.checked_sub(1) else {
                break;
            };
            steps = left;
            child = self.slots[current as usize].node.as_ref().and_then(|node| node.next_sibling);
        }
        reach
    }

    /// The edges of a box and of what its descendants reach while it does not clip them; `absolutes`:
    /// the absolute boxes whose containing block is above it count.
    fn reach(&self, slot: u32, depth: usize, absolutes: bool) -> [f64; 4] {
        let Some(node) = self.slots[slot as usize].node.as_ref() else {
            return NOTHING;
        };
        let Some(rect) = node.rect else {
            return NOTHING;
        };
        let rect = self.set_at(slot, rect);
        let own = [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height];
        let mut reach = own;
        // An axis it clips keeps its descendants within its own box on that axis only (`overflow-x: clip` beside
        // `overflow-y: visible`; Blink: `ScrollableOverflowCalculator::ScrollableOverflowForPropagation`,
        // core/layout/scrollable_overflow_calculator.cc).
        let (clips_x, clips_y) = self.styles[slot as usize].layout.clip_axes();
        let escaped = if absolutes && (clips_x || clips_y) { self.escaped(slot, depth) } else { NOTHING };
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
                    reach = around(reach, self.reach(current, depth + 1, absolutes));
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
            (reach[0], reach[2]) = (own[0], own[2]);
        }
        if clips_y {
            (reach[1], reach[3]) = (own[1], own[3]);
        }
        around(reach, escaped)
    }

    /// The edges of what the absolute boxes below a box reach that are out of its clip: it is no
    /// containing block of theirs (`UiDocument::lets_absolute_out`).
    #[inline(never)]
    fn escaped(&self, slot: u32, depth: usize) -> [f64; 4] {
        let mut reach = NOTHING;
        if depth >= MAX_DEPTH as usize || !self.lets_absolute_out(slot) {
            return reach;
        }
        let mut child = self.slots[slot as usize].node.as_ref().and_then(|node| node.first_child);
        let mut steps = self.live_count;
        while let Some(current) = child {
            let layout = &self.styles[current as usize].layout;
            if layout.display != Display::None {
                reach = around(reach, if absolute(layout) { self.reach(current, depth + 1, true) } else { self.escaped(current, depth + 1) });
            }
            let Some(left) = steps.checked_sub(1) else {
                break;
            };
            steps = left;
            child = self.slots[current as usize].node.as_ref().and_then(|node| node.next_sibling);
        }
        reach
    }

    /// After a batch: forget the offsets of removed nodes, and clamp the others to how far their nodes scroll now.
    pub(super) fn clamp_scrolls(&mut self) {
        let mut scrolls = std::mem::take(&mut self.scrolls);
        let mut moved = Vec::new();
        scrolls.retain_mut(|entry| {
            let was = (entry.x, entry.y);
            let live = self
                .slots
                .get(entry.slot as usize)
                .is_some_and(|slot| slot.generation == entry.generation && slot.node.is_some());
            // (Held batches: the boxes it scrolls are not placed yet, and it is clamped once they are.)
            let [across, down] = if live && self.layout_owed {
                [(f64::NEG_INFINITY, f64::INFINITY); 2]
            } else if live {
                self.scroll_range(entry.slot)
            } else {
                [(0.0, 0.0); 2]
            };
            (entry.x, entry.y) = (entry.x.clamp(across.0, across.1), entry.y.clamp(down.0, down.1));
            if was != (entry.x, entry.y) && live {
                moved.push(entry.slot);
            }
            entry.x != 0.0 || entry.y != 0.0
        });
        self.scrolls = scrolls;
        moved.into_iter().for_each(|slot| self.note_scrolled(slot));
    }
}
