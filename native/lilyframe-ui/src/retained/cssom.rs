//! What the CSSOM View reads of a node's boxes (document ABI 26), for a DOM the host emulates: the border box where it
//! is drawn (`getBoundingClientRect`), the client box (`clientLeft`, `clientWidth`...), the scrolling box
//! (`scrollWidth`, `scrollLeft`...), the offset parent and offsets (`offsetParent`, `offsetLeft`...), and the used
//! margins, border and padding (`getComputedStyle`'s resolved values).

use super::{Boxes, NodeId, Rect, UiDocument, committed_node};
use crate::flex::pass::frame;
use crate::flex::{Display, Edges, Position};
use crate::layout::MAX_DEPTH;

#[cfg(test)]
thread_local! {
    /// The siblings `used_edges` counted to find a record whose kept index was not its node's (none after a placement).
    static SIBLINGS_COUNTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// [`NodeBoxes::flags`] bits.
pub mod box_flags {
    /// The node has a box: it is laid out, neither `display: none` (nor inside one) nor `display: contents`.
    pub const LAID_OUT: u32 = 1 << 0;
    /// A scroll container (`overflow` hidden, scroll or auto).
    pub const SCROLLS: u32 = 1 << 1;
    /// A fixed box, or inside one: no scroll offset moves it.
    pub const FIXED: u32 = 1 << 2;
    /// An inline box (its client sizes are zero).
    pub const INLINE: u32 = 1 << 3;
}

/// The furthest a drawn box's edges go ([`NodeBoxes::drawn_box`]), as the display list's: far past the core's
/// coordinate limit, well within a float. Its size is then at most twice this (from one limit to the other).
pub const DRAWN_LIMIT: f64 = 1e18;

/// A drawn coordinate within ±[`DRAWN_LIMIT`], NaN as 0.
fn drawn(value: f64) -> f64 {
    if value.is_nan() { 0.0 } else { value.clamp(-DRAWN_LIMIT, DRAWN_LIMIT) }
}

/// A node's boxes as the CSSOM View reads them; all zero for a node without a box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeBoxes {
    /// [`box_flags`].
    pub flags: u32,
    /// Its border box as laid out, moved up and left by its scroll containers' offsets (up to the fixed box it is in): its
    /// size is the laid-out one (`offsetWidth`, `ResizeObserver`), whatever transformation draws it.
    pub border_box: crate::flex::Rect,
    /// Its border box where it is drawn (document ABI 46; `getBoundingClientRect`, `IntersectionObserver`): through its
    /// own transformation, then moved by each scroll container's offset and through each transformed ancestor's, up to
    /// the fixed box it is in; the bounds of its four corners when one of them turns or skews it. The border box when
    /// nothing transforms it. Its edges are within ±[`DRAWN_LIMIT`] (`x`, `y`, `x + width`, `y + height`), so its width
    /// and height are at most twice that (audit of 2026-11-25, F4).
    pub drawn_box: crate::flex::Rect,
    /// Used margins, border widths and padding, physical.
    pub margin: Edges,
    pub border: Edges,
    pub padding: Edges,
    /// Its padding box less its scrollbars (`clientWidth`, `clientHeight`); zero for an inline box.
    pub client: (f64, f64),
    /// Its client size and how far it scrolls, or what it holds goes past it when it is no scroll container
    /// (`scrollWidth`, `scrollHeight`).
    pub scroll_size: (f64, f64),
    /// Where it is scrolled (`scrollLeft`, `scrollTop`).
    pub scroll: (f64, f64),
    /// Its offset parent: its nearest positioned ancestor, else (for a box that is not positioned) its nearest table
    /// cell or table, else the root; none for the root and a fixed box.
    pub offset_parent: Option<NodeId>,
    /// Its border box from its offset parent's padding edge as laid out (no scroll offset counts), or from the
    /// document's origin without one (`offsetLeft`, `offsetTop`).
    pub offset: (f64, f64),
}

impl UiDocument {
    /// A live node's boxes; `None` for an identifier naming no live node of this document.
    pub fn node_boxes(&self, node: NodeId) -> Option<NodeBoxes> {
        let entry = committed_node(&self.slots, self.epoch, node)?;
        let slot = node.slot;
        let style = &self.styles[slot as usize].layout;
        let Some(rect) = entry.rect else {
            return Some(NodeBoxes::default());
        };
        if self.boxless(slot) {
            return Some(NodeBoxes::default());
        }
        let mut flags = box_flags::LAID_OUT;
        if style.scroll_container() {
            flags |= box_flags::SCROLLS;
        }
        if self.in_fixed(slot) {
            flags |= box_flags::FIXED;
        }
        let inline = style.inline && style.display == Display::Block;
        if inline {
            flags |= box_flags::INLINE;
        }
        let (dx, dy) = self.scrolled_by(slot);
        let border = style.border;
        let (margin, padding) = self.used_edges(slot, rect.width);
        let [_, _, bar_x, bar_y] = entry.scroller.map(f64::from);
        let client = if inline {
            (0.0, 0.0)
        } else {
            (
                (rect.width - border.left - border.right - bar_x).max(0.0),
                (rect.height - border.top - border.bottom - bar_y).max(0.0),
            )
        };
        let (max_x, max_y) = if inline || flags & box_flags::SCROLLS != 0 {
            self.scroll_max(slot)
        } else {
            self.overflow_past(slot, client)
        };
        let scroll = self.scroll_of(slot);
        let offset_parent = self.offset_parent(slot);
        let offset = match offset_parent {
            Some(parent) => {
                let parent_rect = self.slots[parent as usize]
                    .node
                    .as_ref()
                    .and_then(|node| node.rect)
                    .unwrap_or(Rect::EMPTY);
                let parent_border = self.styles[parent as usize].layout.border;
                (
                    rect.x - parent_rect.x - parent_border.left,
                    rect.y - parent_rect.y - parent_border.top,
                )
            }
            None => (rect.x, rect.y),
        };
        let border_box = crate::flex::Rect {
            x: rect.x - dx,
            y: rect.y - dy,
            width: rect.width,
            height: rect.height,
        };
        Some(NodeBoxes {
            flags,
            border_box,
            drawn_box: self.drawn_box(slot, rect, border_box),
            margin,
            border,
            padding,
            client,
            scroll_size: (client.0 + max_x, client.1 + max_y),
            scroll,
            offset_parent: offset_parent.map(|parent| NodeId {
                epoch: self.epoch,
                slot: parent,
                generation: self.slots[parent as usize].generation,
            }),
            offset,
        })
    }

    /// Where a committed slot's border box `rect` (as laid out) is drawn: the way back of the hit test (pointer.rs), its
    /// four corners through its own transformation, then for each ancestor up to the fixed box it is in (which no
    /// offset moves), but those an absolute box on the way is out of (`UiDocument::passes_by`), less that ancestor's scroll offset and through its transformation, about its own box as laid out
    /// (CSS Transforms 1 §3; CSSOM View `getBoundingClientRect`, as Chromium: the bounds of the corners). `scrolled` (its
    /// border box less the offsets alone) when nothing on the way transforms it. Each step is kept within
    /// ±[`DRAWN_LIMIT`], NaN as 0: finite transformations still compose to infinities (audit of 2026-11-25, F5).
    fn drawn_box(&self, slot: u32, rect: Rect, scrolled: crate::flex::Rect) -> crate::flex::Rect {
        let mut corners = [
            (rect.x, rect.y),
            (rect.x + rect.width, rect.y),
            (rect.x, rect.y + rect.height),
            (rect.x + rect.width, rect.y + rect.height),
        ];
        let mut transformed = false;
        let mut through = |corners: &mut [(f64, f64); 4], at: u32, laid: Rect| {
            if let Some(transform) = self.styles[at as usize].transform {
                transformed = true;
                let [a, b, c, d, e, f] = transform.absolute(laid.x, laid.y, laid.width, laid.height);
                for (x, y) in corners.iter_mut() {
                    (*x, *y) = (drawn(a * *x + c * *y + e), drawn(b * *x + d * *y + f));
                }
            }
        };
        through(&mut corners, slot, rect);
        let mut current = slot;
        let mut out = false;
        for _ in 0..MAX_DEPTH {
            // (A fixed box is placed by the transformed box it is in, else by the root.)
            let fixed = self.styles[current as usize].layout.position == Position::Fixed;
            let parent = if fixed {
                self.fixed_in(current)
            } else {
                self.slots[current as usize].node.as_ref().and_then(|node| node.parent)
            };
            let Some(parent) = parent else {
                break;
            };
            out = !fixed && self.passes_by(current, parent, out);
            if out {
                current = parent;
                continue;
            }
            let (dx, dy) = self.scroll_of(parent);
            for (x, y) in corners.iter_mut() {
                (*x, *y) = (drawn(*x - dx), drawn(*y - dy));
            }
            if let Some(laid) = self.slots[parent as usize].node.as_ref().and_then(|node| node.rect) {
                through(&mut corners, parent, laid);
            }
            current = parent;
        }
        if !transformed {
            return scrolled;
        }
        let (mut left, mut top) = corners[0];
        let (mut right, mut bottom) = corners[0];
        for &(x, y) in &corners[1..] {
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
        }
        crate::flex::Rect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }

    fn committed_boxes(&self) -> Boxes<'_> {
        Boxes {
            slots: &self.slots,
            styles: &self.styles,
        }
    }

    /// `display: contents`, or `display: none` on it or an ancestor.
    fn boxless(&self, slot: u32) -> bool {
        if self.styles[slot as usize].layout.display == Display::Contents {
            return true;
        }
        let mut current = Some(slot);
        for _ in 0..=MAX_DEPTH {
            let Some(index) = current else {
                return false;
            };
            if self.styles[index as usize].layout.display == Display::None {
                return true;
            }
            current = self.slots[index as usize]
                .node
                .as_ref()
                .and_then(|node| node.parent);
        }
        false
    }

    /// A fixed box, or inside one.
    fn in_fixed(&self, slot: u32) -> bool {
        let mut current = Some(slot);
        for _ in 0..=MAX_DEPTH {
            let Some(index) = current else {
                return false;
            };
            if self.styles[index as usize].layout.position == Position::Fixed {
                return true;
            }
            current = self.slots[index as usize]
                .node
                .as_ref()
                .and_then(|node| node.parent);
        }
        false
    }

    #[cfg(test)]
    pub(crate) fn siblings_counted() -> usize {
        SIBLINGS_COUNTED.with(|counted| counted.replace(0))
    }

    /// Used margins and padding, physical: from the box's record when the layout's are still there (its parent's
    /// layout identity is of this era), else resolved against the box's own width.
    fn used_edges(&self, slot: u32, width: f64) -> (Edges, Edges) {
        let style = &self.styles[slot as usize].layout;
        let resolved = (
            style.margin.resolve(Some(width)),
            style.padding.resolve(Some(width)),
        );
        let boxes = self.committed_boxes();
        let Some(parent) = boxes.parent(slot) else {
            return resolved;
        };
        let Some(identity) = self.slots[parent as usize]
            .node
            .as_ref()
            .and_then(|node| node.layout)
        else {
            return resolved;
        };
        if identity.era != self.engine.era() {
            return resolved;
        }
        // Its record, by the index its placement kept: counting the siblings before it at each read cost the siblings
        // squared for a read of each (the audit of scroll-geometry, H1: 40 000 siblings 7.2 s a pass, 100 000 55 s).
        // The record names its node: an index that is another node's (none is, after a placement) is counted again.
        let kept = self.slots[slot as usize].node.as_ref().map_or(u32::MAX, |node| node.record_index);
        let of_slot = |index: u32| {
            (index < identity.child_count)
                .then(|| self.engine.child_record(identity.children, index))
                .flatten()
                .filter(|record| self.engine.source_of(record.node) == slot)
        };
        let record = match of_slot(kept) {
            Some(record) => record,
            None => {
                let mut index = 0u32;
                let mut child = boxes.first_child(parent);
                while let Some(current) = child {
                    #[cfg(test)]
                    SIBLINGS_COUNTED.with(|counted| counted.set(counted.get() + 1));
                    if current == slot {
                        break;
                    }
                    index += 1;
                    child = boxes.next_sibling(current);
                }
                if child.is_none() || index >= identity.child_count {
                    return resolved;
                }
                let Some(record) = self.engine.child_record(identity.children, index) else {
                    return resolved;
                };
                record
            }
        };
        let parent_mode = frame::Frame::of(&self.styles[parent as usize].layout);
        (
            frame::physical_edges(record.margins, parent_mode),
            frame::physical_edges(record.padding, parent_mode),
        )
    }

    /// The nearest positioned ancestor with a box; for a box that is not positioned, the nearest table cell or table
    /// on the way; else the root. None for the root and a fixed box.
    fn offset_parent(&self, slot: u32) -> Option<u32> {
        let own = &self.styles[slot as usize].layout;
        if own.position == Position::Fixed {
            return None;
        }
        let positioned = own.position != Position::Static;
        let boxes = self.committed_boxes();
        let mut current = boxes.parent(slot)?;
        for _ in 0..=MAX_DEPTH {
            let style = &self.styles[current as usize].layout;
            if style.position != Position::Static
                || (!positioned && matches!(style.display, Display::TableCell | Display::Table))
            {
                return Some(current);
            }
            match boxes.parent(current) {
                Some(parent) => current = parent,
                None => return Some(current),
            }
        }
        Some(current)
    }
}
