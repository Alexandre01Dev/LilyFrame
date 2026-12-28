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

/// What a sticky box may move by (`UiDocument::sticky_room`), across then down, in the document's coordinates at a scroll
/// of 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StickyRoom {
    /// Its border box's corner where the flow puts it, before it sticks: what its sticky ancestors move it by is in it.
    pub origin: [f64; 2],
    /// How far its margin box is from its containing block's edge before it, and from the one after it: below zero where
    /// it is past that edge.
    pub before: [f64; 2],
    pub after: [f64; 2],
    /// Its left, top, right and bottom insets, a percentage taken of the root's box; NaN for `auto`.
    pub inset: [f64; 4],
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

/// What of a node's boxes says where it is (`UiDocument::node_place`): `NodeBoxes` without what costs a walk of its
/// children (`scroll_size`) or a search for its offset parent.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NodePlace {
    pub flags: u32,
    pub border_box: crate::flex::Rect,
    pub drawn_box: crate::flex::Rect,
    pub border: Edges,
    pub client: (f64, f64),
}

/// What the way up from a node says of where it is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct WayUp {
    /// It or an ancestor is `display: none`.
    none: bool,
    /// It is a fixed box, or in one.
    fixed: bool,
    /// Something on the way transforms it (itself, a scroll container of it).
    transformed: bool,
    /// How far the scroll offsets move it (`UiDocument::scrolled_by`).
    scrolled: (f64, f64),
}

/// The ways up already walked, for nodes read one after the other in a document that does not change meanwhile: thousands
/// of them share most of their ancestors, and each walk goes to the root.
#[derive(Debug, Default)]
pub struct WaysUp {
    known: std::collections::HashMap<u32, WayUp, std::hash::BuildHasherDefault<SlotHasher>>,
    walked: Vec<u32>,
}

/// A slot's number spread by one multiplication: slots are the document's own numbers.
#[derive(Default)]
struct SlotHasher(u64);

impl std::hash::Hasher for SlotHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u32(u32::from(byte));
        }
    }
    fn write_u32(&mut self, slot: u32) {
        self.0 = (self.0 ^ u64::from(slot)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(32);
    }
}

/// The bounds of four corners.
fn around(corners: [(f64, f64); 4]) -> crate::flex::Rect {
    let (mut left, mut top) = corners[0];
    let (mut right, mut bottom) = corners[0];
    for &(x, y) in &corners[1..] {
        (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x), bottom.max(y));
    }
    crate::flex::Rect { x: left, y: top, width: right - left, height: bottom - top }
}

impl UiDocument {
    /// Asks a node its tracks (`flex::pass::told`), or no more, from the next batch's layout on: `told_tracks` then answers.
    /// Whether that batch is to lay it out again for it.
    pub fn tell_tracks(&mut self, node: NodeId, asked: bool) -> bool {
        self.discard_staged();
        if node.epoch != self.epoch || committed_node(&self.slots, self.epoch, node).is_none() || self.anchor_dirty.try_reserve(1).is_err() {
            return false;
        }
        let new = self.engine.tell(node.slot, node.generation, asked);
        if new && asked {
            self.anchor_dirty.push(node.slot);
        }
        new && asked
    }

    /// The tracks of a node asked for them (`tell_tracks`), as its box is laid out.
    pub fn told_tracks(&self, node: NodeId) -> Option<&crate::flex::Told> {
        let rect = committed_node(&self.slots, self.epoch, node)?.rect?;
        self.engine.told(node.slot, node.generation, rect.width, rect.height)
    }
}

impl UiDocument {
    /// Where a live node's box is, as `node_boxes` gives it; `None` for an identifier naming no live node of this
    /// document. `ways`: what the nodes read before it, the document unchanged since, walked.
    pub fn node_place(&self, node: NodeId, ways: &mut WaysUp) -> Option<NodePlace> {
        let entry = committed_node(&self.slots, self.epoch, node)?;
        let slot = node.slot;
        let (Some(rect), false) = (entry.rect, self.styles[slot as usize].layout.display == Display::Contents) else {
            return Some(NodePlace::default());
        };
        let way = self.way_up(slot, ways);
        Some(if way.none { NodePlace::default() } else { self.placed(slot, rect, entry.scroller, way) })
    }

    /// The way up from `slot`. A box in the flow is where its parent is, moved by the parent's scroll as well; an absolute
    /// or fixed one has a way of its own (`way_walked`).
    fn way_up(&self, slot: u32, ways: &mut WaysUp) -> WayUp {
        let WaysUp { known, walked } = ways;
        walked.clear();
        let mut at = slot;
        let mut way = loop {
            if let Some(&way) = known.get(&at) {
                break way;
            }
            let position = self.styles[at as usize].layout.position;
            let parent = self.slots[at as usize].node.as_ref().and_then(|node| node.parent);
            match parent {
                Some(parent) if !matches!(position, Position::Fixed | Position::Absolute) && walked.len() < MAX_DEPTH as usize => {
                    walked.push(at);
                    at = parent;
                }
                _ => {
                    let way = self.way_walked(at);
                    known.insert(at, way);
                    break way;
                }
            }
        };
        // Back down, each from its parent (`at`).
        while let Some(child) = walked.pop() {
            let (dx, dy) = self.scroll_of(at);
            let style = &self.styles[child as usize];
            way = WayUp {
                none: way.none || style.layout.display == Display::None,
                fixed: way.fixed,
                transformed: way.transformed || self.is_moved(child),
                scrolled: (way.scrolled.0 + dx, way.scrolled.1 + dy),
            };
            known.insert(child, way);
            at = child;
        }
        way
    }

    /// The way up from `slot`, walked for it alone.
    fn way_walked(&self, slot: u32) -> WayUp {
        let mut transformed = self.is_moved(slot);
        let (mut current, mut out) = (slot, false);
        for _ in 0..MAX_DEPTH {
            // (As `drawn_box` goes.)
            let fixed = self.styles[current as usize].layout.position == Position::Fixed;
            let parent = if fixed {
                self.fixed_in(current)
            } else {
                self.slots[current as usize].node.as_ref().and_then(|node| node.parent)
            };
            let Some(parent) = parent.filter(|_| !transformed) else {
                break;
            };
            out = !fixed && self.passes_by(current, parent, out);
            transformed = !out && self.is_moved(parent);
            current = parent;
        }
        WayUp {
            none: self.hidden(slot),
            fixed: self.in_fixed(slot),
            transformed,
            scrolled: self.scrolled_by(slot),
        }
    }

    /// It is drawn through a transformation, or on a plane of its own.
    fn is_moved(&self, slot: u32) -> bool {
        self.styles[slot as usize].transform.is_some() || self.space().is_some_and(|space| space.plane(slot).is_some())
    }

    /// The place of the box of `slot`, laid out at `rect` with the scrollbars of `scroller`.
    fn placed(&self, slot: u32, rect: Rect, scroller: [f32; 4], way: WayUp) -> NodePlace {
        let rect = self.set_at(slot, rect);
        let style = &self.styles[slot as usize].layout;
        let mut flags = box_flags::LAID_OUT;
        if style.scroll_container() {
            flags |= box_flags::SCROLLS;
        }
        if way.fixed {
            flags |= box_flags::FIXED;
        }
        let inline = style.inline && style.display == Display::Block;
        if inline {
            flags |= box_flags::INLINE;
        }
        let (dx, dy) = way.scrolled;
        let border = style.border;
        let [_, _, bar_x, bar_y] = scroller.map(f64::from);
        let client = if inline {
            (0.0, 0.0)
        } else {
            (
                (rect.width - border.left - border.right - bar_x).max(0.0),
                (rect.height - border.top - border.bottom - bar_y).max(0.0),
            )
        };
        let border_box = crate::flex::Rect {
            x: rect.x - dx,
            y: rect.y - dy,
            width: rect.width,
            height: rect.height,
        };
        NodePlace {
            flags,
            border_box,
            drawn_box: if way.transformed { self.drawn_box(slot, rect, border_box) } else { border_box },
            border,
            client,
        }
    }

    /// The containing block a live inline box is for the absolute boxes in it, where `node_boxes` has its border box
    /// (`Pass::inline_box_bounds`: from its first fragment's start to its last one's end): x, y, width and height. None
    /// for a box that is no such block, or that holds no such box.
    pub fn inline_containing_block(&self, node: NodeId) -> Option<[f64; 4]> {
        let entry = committed_node(&self.slots, self.epoch, node)?;
        let (rect, identity) = (entry.rect?, entry.layout?);
        // (The first layout, which does not know yet what is in a box, keeps the block of one without absolute boxes too.)
        let holds = entry.absolute_inside || self.styles[node.slot as usize].layout.contain & crate::flex::contain::HOLDS_FIXED != 0;
        if !holds || self.boxless(node.slot) {
            return None;
        }
        let [x, y, width, height] = self.engine.inline_block(identity.era, identity.children, identity.child_count)?;
        let NodePlace { border_box, .. } = self.placed(node.slot, rect, entry.scroller, self.way_walked(node.slot));
        Some([border_box.x + x, border_box.y + y, width, height])
    }

    /// The document's epoch, which its identifiers bear (`NodeId::document`).
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Whether an identifier names a live node of this document.
    pub(crate) fn is_live(&self, node: NodeId) -> bool {
        committed_node(&self.slots, self.epoch, node).is_some()
    }

    /// Whether committed changes wait for their layout (`hold_layout`): the boxes are those before them.
    pub fn owes_layout(&self) -> bool {
        self.layout_owed
    }

    /// A live node's boxes; `None` for an identifier naming no live node of this document.
    pub fn node_boxes(&self, node: NodeId) -> Option<NodeBoxes> {
        let entry = committed_node(&self.slots, self.epoch, node)?;
        let slot = node.slot;
        let Some(rect) = entry.rect else {
            return Some(NodeBoxes::default());
        };
        if self.boxless(slot) {
            return Some(NodeBoxes::default());
        }
        let NodePlace { flags, border_box, drawn_box, border, client } = self.placed(slot, rect, entry.scroller, self.way_walked(slot));
        let rect = self.set_at(slot, rect);
        let (margin, padding) = self.used_edges(slot, rect.width);
        let [across, down] = if flags & (box_flags::INLINE | box_flags::SCROLLS) != 0 {
            self.scroll_range(slot)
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
        Some(NodeBoxes {
            flags,
            border_box,
            drawn_box,
            margin,
            border,
            padding,
            client,
            scroll_size: (client.0 + across.1 - across.0, client.1 + down.1 - down.0),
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
        // (In several columns, through the transformation of a box drawn in parts: around where its pieces are drawn.)
        if self.multicols > 0 && self.in_parts(slot) {
            let (dx, dy) = (rect.x - scrolled.x, rect.y - scrolled.y);
            // (An empty piece counts only when all are, the last of them then: Chromium 152, WPT css-break `transform-020`, a box
            // that starts right at a column's end.)
            let mut pieces = self.pieces_of(slot, rect);
            let empty = |piece: &Rect| piece.width <= 0.0 || piece.height <= 0.0;
            if pieces.iter().all(empty) {
                pieces.drain(..pieces.len().saturating_sub(1));
            } else {
                pieces.retain(|piece| !empty(piece));
            }
            let drawn = pieces.into_iter().map(|part| {
                let scrolled = crate::flex::Rect { x: part.x - dx, y: part.y - dy, width: part.width, height: part.height };
                self.drawn_piece(slot, part, scrolled)
            });
            let ends = |rect: crate::flex::Rect| [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height];
            let both = |a: [f64; 4], b: [f64; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
            if let Some([left, top, right, bottom]) = drawn.map(ends).reduce(both) {
                return crate::flex::Rect { x: left, y: top, width: right - left, height: bottom - top };
            }
        }
        self.drawn_piece(slot, rect, scrolled)
    }

    /// `drawn_box` of a piece of the box: it is in one part at most of each box around it that is drawn in parts.
    fn drawn_piece(&self, slot: u32, rect: Rect, scrolled: crate::flex::Rect) -> crate::flex::Rect {
        if let Some(corners) = self.drawn_in_depth(slot, rect) {
            return around(corners.map(|(x, y)| (drawn(x), drawn(y))));
        }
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
        let own = self.slots[slot as usize].node.as_ref().and_then(|node| node.rect).unwrap_or(rect);
        through(&mut corners, slot, self.drawn_about(slot, own, rect));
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
                through(&mut corners, parent, self.drawn_about(parent, laid, rect));
            }
            current = parent;
        }
        if !transformed {
            return scrolled;
        }
        around(corners)
    }

    /// Where `part` of the box of `slot`, laid out at `rect` and at `place`, is drawn.
    pub(super) fn part_drawn(&self, slot: u32, rect: Rect, part: Rect, place: &NodePlace) -> crate::flex::Rect {
        let (dx, dy) = (rect.x - place.border_box.x, rect.y - place.border_box.y);
        self.drawn_piece(slot, part, crate::flex::Rect { x: part.x - dx, y: part.y - dy, width: part.width, height: part.height })
    }

    /// A placed box's content box, its padding as its layout resolved it; None for one that is not shown.
    pub(super) fn content_box_of(&self, slot: u32) -> Option<super::paint::PaintRect> {
        let rect = self.slots.get(slot as usize)?.node.as_ref()?.rect?;
        let (_, padding) = self.used_edges(slot, rect.width);
        self.content_box_within(slot, padding)
    }

    fn committed_boxes(&self) -> Boxes<'_> {
        Boxes {
            slots: &self.slots,
            styles: &self.styles,
        }
    }

    /// `display: contents`, or `display: none` on it or an ancestor.
    fn boxless(&self, slot: u32) -> bool {
        self.styles[slot as usize].layout.display == Display::Contents || self.hidden(slot)
    }

    /// `display: none` on it or an ancestor.
    fn hidden(&self, slot: u32) -> bool {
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
        let Some((record, parent)) = self.laid_record(slot) else {
            return resolved;
        };
        let parent_mode = frame::Frame::of(&self.styles[parent as usize].layout);
        (
            frame::physical_edges(record.margins, parent_mode),
            frame::physical_edges(record.padding, parent_mode),
        )
    }

    /// The record a node's parent laid it out with, and that parent (past any `display: contents`): None once the
    /// parent's layout is not of this era.
    fn laid_record(&self, slot: u32) -> Option<(crate::flex::pass::BoxRecord, u32)> {
        let boxes = self.committed_boxes();
        let parent = boxes.parent(slot)?;
        let identity = self.slots[parent as usize].node.as_ref().and_then(|node| node.layout)?;
        if identity.era != self.engine.era() {
            return None;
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
            Some(record) => *record,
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
                    return None;
                }
                *self.engine.child_record(identity.children, index)?
            }
        };
        Some((record, parent))
    }

    /// What a live sticky box that has a box may move by as the page scrolls: `sticky_shift`'s own terms, for a host that
    /// scrolls the window itself. None for any other node.
    pub fn sticky_room(&self, node: NodeId) -> Option<StickyRoom> {
        let entry = committed_node(&self.slots, self.epoch, node)?;
        let (slot, placed) = (node.slot, entry.rect?);
        let style = &self.styles[slot as usize].layout;
        if style.position != Position::Sticky || self.boxless(slot) {
            return None;
        }
        let rect_of = |slot: u32| self.slots[slot as usize].node.as_ref().and_then(|node| node.rect);
        let (record, parent) = self.laid_record(slot)?;
        let around = rect_of(parent)?;
        let (x, y, ..) = frame::physical_rect(
            (record.x, record.y, record.width, record.height),
            frame::Frame::of(&self.styles[parent as usize].layout),
            (around.width, around.height),
        );
        let rect = Rect { x: around.x + x, y: around.y + y, ..placed };
        let boxes = self.committed_boxes();
        let block = super::sticky_block(
            std::iter::successors(Some(parent), |&above| boxes.parent(above)).map(|above| (above, &self.styles[above as usize].layout)),
        )?;
        let origin = rect_of(block)?;
        let block_style = &self.styles[block as usize].layout;
        let laid = self.slots[block as usize].node.as_ref().and_then(|node| node.layout);
        let children = laid.into_iter().flat_map(|laid| (0..laid.child_count).filter_map(move |index| self.engine.child_record(laid.children, index)));
        let children = children.map(|child| {
            let mode = frame::Frame::of(block_style);
            let (x, y, width, height) = frame::physical_rect((child.x, child.y, child.width, child.height), mode, (origin.width, origin.height));
            (Rect { x: origin.x + x, y: origin.y + y, width, height }, child.margins)
        });
        let block = super::sticky_container(block_style, self.content_box(block, origin), children);
        let margins = super::sticky_margins(style, record.margins);
        let mut root = parent;
        while let Some(above) = boxes.parent(root) {
            root = above;
        }
        let window = rect_of(root)?;
        let inset = |length: crate::flex::Length, of: f64| length.resolve(Some(of)).unwrap_or(f64::NAN);
        Some(StickyRoom {
            origin: [rect.x, rect.y],
            before: [rect.x - margins.left - block.x, rect.y - margins.top - block.y],
            after: [
                block.x + block.width - (rect.x + rect.width + margins.right),
                block.y + block.height - (rect.y + rect.height + margins.bottom),
            ],
            inset: [
                inset(style.inset.left, window.width),
                inset(style.inset.top, window.height),
                inset(style.inset.right, window.width),
                inset(style.inset.bottom, window.height),
            ],
        })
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
