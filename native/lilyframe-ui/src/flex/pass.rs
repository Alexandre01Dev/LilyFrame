//! The layout pass: a step-by-step port of `LilyFrame.Layout`'s `LayoutPass` (`LayoutEngine.cs`,
//! `IntrinsicSizing.cs`, `FlexLayout.cs`, `Positioning.cs`). Operations and sums keep the C# order so both engines
//! round the same way; any change here must keep `flex.json` and the ported L5 behaviour tests green.
//!
//! Memory. Everything a pass creates lives in a [`Workspace`] its caller keeps: boxes are records in an arena (a
//! box's children are a range of indices), the lists C# allocates per call are stacks the pass pushes and pops, and
//! the caches are linked lists in pools. A workspace reused from call to call allocates nothing once its buffers
//! have reached their working size.
//!
//! Caches outlive the call. A node's result depends only on its own subtree and on the constraints it is laid out
//! with, so a result cached by an earlier call is exactly what a new computation would return as long as that
//! subtree did not change. A caller that changes a tree calls [`Workspace::invalidate`] on every node whose subtree
//! changed (the changed node and each of its ancestors) before the next [`Workspace::layout`]. Records are never
//! freed one by one: when the pools outgrow what the full layout that opened the era needed by a fixed factor, what
//! nothing reaches any more is taken out of them all at once ([`Workspace::compact`]). When that leaves too much (a tree
//! that grew), or nobody did it, the whole workspace is cleared (a new era) and the next layout computes everything again.


use super::style::{
    Align, AlignContent, BaselineSource, BoxSizing, Clear, Display, EdgeLengths, Edges, FlexDirection, FlexWrap,
    Float, Justify, JustifyAlign, JustifyContent, Length, Overflow, Position, SizeBasis, Style, WritingMode,
    contain, margin_trim, text_box,
};
use super::{
    Constraints, ContentMeasurer, FlexError, MAX_FLEX_DEPTH, MeasureAxis, MeasureMode,
    MeasureRequest, NodeId, Size,
};

pub(crate) mod anchor;
pub(crate) mod compact;
pub(crate) mod float;
pub(crate) mod frame;
mod fragment;
mod grid;
pub(crate) mod inline_run;
mod math;
pub(crate) mod multicol;
mod patched;
mod shape;
mod table;
pub(crate) mod told;

use float::FloatSpace;

#[cfg(test)]
pub(crate) use grid::{GRID_STEPS, MOST_CELLS};

const EPSILON: f64 = 1e-8;
const INFINITY: f64 = f64::INFINITY;
/// No record, cache entry or variant.
pub(crate) const NONE: u32 = u32::MAX;
/// A base-size variant identical to its node: the node itself is used.
const SAME: u32 = u32::MAX - 1;
/// Pass nodes with this bit are base-size variants (C# `BasisNode`); the others are the source's own nodes.
const VARIANT: u32 = 1 << 31;
/// Intrinsic cache entries with this flag hold a content size (`intrinsic_content`), not a contribution.
const CONTENT: u8 = 1 << 2;
/// Content sizes with this flag were measured with the box's own inner height known (its key's second word) rather
/// than from its style: a block box sized by its parent (a stretched flex item) gives it to its children's
/// percentages.
const KNOWN_HEIGHT: u8 = 1 << 3;
/// [`MEASURED`] among an intrinsic size's flags.
const MEASURED_SIZE: u8 = 1 << 7;
/// In an intrinsic size's flags: an orthogonal box below took its inline size from the room it falls back on (`Workspace::room`),
/// which the key does not hold. Such sizes are let go of when that room changes (`Workspace::room_changed`).
const ROOMED_SIZE: u8 = 1 << 6;
/// In a key's `present`, after its sizes' bits (seven at most): what its box's percentages are of is beside the last of them (`beside`).
const BASED: u8 = 1 << 7;
/// An intrinsic size's `present` that no key has.
const NO_KEY: u8 = u8::MAX;
/// The `known_height` of a content size measured with the box's own height indefinite for its children's percentages,
/// whatever its style says (NaN: no inner height; its own key).
const OWN_HEIGHT_INDEFINITE: Option<f64> = Some(f64::NAN);
/// Layout cache keys with this bit are for a block box whose vertical margins may collapse with its children's. The
/// flags are above the byte of the key's lengths that are there (`key`, one bit a length): the seventh, the width
/// spanners take, had this flag's bit, and a width of 0 the key of no spanners (the short check of the nested
/// spanners, R1: in a container 0 wide, a block kept the layout it had with or without columns).
const COLLAPSE: u16 = 1 << 8;
/// Layout cache keys with this bit are for the layout root, the containing block of last resort.
const ROOT: u16 = 1 << 9;
/// Layout cache keys with this bit are for a box whose given height is indefinite for its children's percentages.
const INDEFINITE_HEIGHT: u16 = 1 << 10;
/// Layout cache keys with this bit are for a box laid out with the lines a clamp had left or with lines its container
/// trims, which `Workspace::held_layouts` holds.
const HELD: u16 = 1 << 11;
/// Layout cache keys with this bit are for a box that is only measured and holds blocks not laid out among their floats
/// (`Pass::measuring_blocks`).
const MEASURED: u16 = 1 << 12;
/// The flags of a layout cache key: none is a bit of its lengths' byte.
const _: () = assert!((COLLAPSE | ROOT | INDEFINITE_HEIGHT | HELD | MEASURED) & 0xff == 0);

/// Of which boxes the containing block is met between a box being measured and the scroll container whose overflow is
/// measured, that container included (`Pass::reach`): those boxes scroll with it.
#[derive(Clone, Copy)]
struct Holds {
    fixed: bool,
    absolute: bool,
}

/// The tree a pass lays out. Node identifiers are below `capacity()`.
pub(crate) trait LayoutSource {
    fn capacity(&self) -> usize;
    fn style(&self, node: u32) -> &Style;
    fn first_child(&self, node: u32) -> Option<u32>;
    fn next_sibling(&self, node: u32) -> Option<u32>;
    fn parent(&self, node: u32) -> Option<u32>;
    fn is_measured(&self, node: u32) -> bool;
    /// Where a node's box was among those of the box it is in, as last placed: looked at, not relied on.
    fn place_among(&self, _node: u32) -> Option<u32> {
        None
    }
    /// Whether a node is replaced content (an image, a canvas), not text or a container.
    fn is_replaced(&self, _node: u32) -> bool {
        false
    }
    /// Whether a node is the containing block of its absolute and fixed descendants without being positioned: a box
    /// with a transformation (CSS Transforms 1 §2).
    fn contains_positioned(&self, _node: u32) -> bool {
        false
    }
    /// Whether an absolute box may be below a node with none but static boxes between them; false only when none is.
    fn may_hold_absolutes(&self, _node: u32) -> bool {
        true
    }
    /// A node's grid strings (`crate::grid`'s syntax): a grid container's track lists, template areas and auto
    /// tracks, a grid item's line names, by part, NUL between them; `None` without any.
    fn grid_text(&self, _node: u32) -> Option<&str> {
        None
    }
    /// A MathML box's layout (document ABI 42): its kind and parameters; `None` for any other box (a `display: math`
    /// box without one is a row).
    fn math(&self, _node: u32) -> Option<&crate::flex::MathStyle> {
        None
    }
    /// A multi-column container's columns, or a box's place among them (document ABI 44); `None` for neither.
    fn multicol(&self, _node: u32) -> Option<&crate::flex::Multicol> {
        None
    }
    /// Whether a box is drawn once, on a plane seen in depth: the columns keep it whole (document ABI 44, steps 2a and 2c;
    /// `FlexTree::set_unbreakable`). Any other is drawn in each of its fragments (`Workspace::box_fragments`).
    fn unbreakable(&self, _node: u32) -> bool {
        false
    }
    /// Whether any node's writing mode is not `horizontal-tb` or its direction `ltr`: without, the pass reads every
    /// style as it is.
    fn writing_modes(&self) -> bool {
        false
    }
    /// Whether the tree has annotations somewhere (ruby, emphasis marks): the lines of all its blocks then leave their room
    /// to the ones beside them.
    fn annotated(&self) -> bool {
        false
    }
    /// Whether some node has an anchor record (`anchor.rs`): without, no absolute box reads one.
    fn has_anchors(&self) -> bool {
        false
    }
    /// A node's anchor record (CSS Anchor Positioning 1): the names it is an anchor by, and how anchors place it.
    fn anchoring(&self, _node: u32) -> Option<&crate::flex::Anchoring> {
        None
    }
    /// Where a node's transformation draws it and what is in it, its border box `width` by `height` (`anchor.rs` alone
    /// reads it: it changes no other box's place).
    fn drawing(&self, _node: u32, _width: f64, _height: f64) -> Option<anchor::Drawing> {
        None
    }
    /// How far a scroll container has scrolled what is in it, for the anchors in it alone too.
    fn scrolled(&self, _node: u32) -> (f64, f64) {
        (0.0, 0.0)
    }
    /// Whether a node's writing mode is not its parent's (the root's: not `horizontal-tb`): it is the root of a
    /// formatting context in its own (`frame.rs`).
    fn writing_root(&self, node: u32) -> bool {
        let own = self.style(node).writing_mode;
        match self.parent(node) {
            Some(parent) => self.style(parent).writing_mode != own,
            None => own != WritingMode::HorizontalTb,
        }
    }
}

/// A laid-out box (C# `LayoutBox`). Bounds are relative to the parent's border-box origin; the children are
/// [`Workspace::children_of`]. A record never changes once made: placing a box makes a copy.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BoxRecord {
    /// The pass node: a source node, or a base-size variant (see [`Workspace::source_of`]).
    pub node: u32,
    pub children: u32,
    pub child_count: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub padding: Edges,
    pub margins: Edges,
    /// The first baseline, from the top of the border box: a text leaf's first line, or a container's first item's
    /// (or first in-flow child's); NaN when the box has none (see [`BoxRecord::first_baseline`]).
    pub baseline: f64,
    /// The last baseline, from the top of the border box, as Chromium's: a text leaf's last line's, a block
    /// container's last line box's or last in-flow child's that has one, a flex container's last line's endmost
    /// item's, a table's last row's. An inline-block's is the baseline of its last line box in the normal flow
    /// (CSS 2.1 §10.8.1): its own lines', a block child's last baseline, a flex or table child's first, a scroll
    /// container child's bottom margin edge. An index into the workspace's pool of last baselines (NaN for none),
    /// or [`NONE`] when it is the first baseline: the record stays 128 bytes.
    pub last: u32,
    /// What the box's vertical margins do in a block formatting context (CSS 2.1 §8.3.1): an index into the
    /// workspace's collapse pool, or [`NONE`] for a box that brings only its own margins (it collapses through
    /// when it is [`THROUGH`]).
    pub collapse: u32,
    /// [`PENDING`], [`ESCAPING`] and [`THROUGH`].
    pub flags: u8,
    /// A multi-column container's columns as its layout filled them (each holds at least one child; overflow columns
    /// of `column-fill: auto` or of a height limit included, at most `u16::MAX`), 0 for any other box: the
    /// display list draws a rule in each gap between two of them (audit of 2026-11-25, A1). In the record's padding.
    pub columns: u16,
    /// [`DEFINITE`] and [`UNSEEN`]. In the record's padding.
    pub marks: u8,
}

impl BoxRecord {
    pub(crate) fn first_baseline(&self) -> Option<f64> {
        (!self.baseline.is_nan()).then_some(self.baseline)
    }

    /// Whether it is [`DEFINITE`].
    pub(crate) fn definite(&self) -> bool {
        self.marks & DEFINITE != 0
    }

    /// Whether it is [`UNSEEN`].
    pub(crate) fn unseen(&self) -> bool {
        self.marks & UNSEEN != 0
    }

    /// It with one of its marks set, or not.
    fn marked(self, mark: u8, set: bool) -> Self {
        Self { marks: if set { self.marks | mark } else { self.marks & !mark }, ..self }
    }
}

/// A mark ([`BoxRecord::marks`]): the content box has a height of its own, not one of what it holds: a percentage of its
/// relatively positioned inline boxes' `top` or `bottom` is of it.
pub(crate) const DEFINITE: u8 = 1;
/// A mark: its `position-visibility` hides it, with all it holds (`anchor.rs`): laid out, neither drawn nor hit.
pub(crate) const UNSEEN: u8 = 2;

/// The record stands for an absolute box whose containing block is an ancestor of its parent (a static box): the
/// containing block lays it out once its own size is known. Its `y` is the box's static block position in a block
/// parent, from the parent's border-box top.
pub(crate) const PENDING: u8 = 1;
/// Some record below this one is [`PENDING`].
pub(crate) const ESCAPING: u8 = 2;
/// A box without a collapse entry whose top and bottom margins adjoin (an empty block leaf).
pub(crate) const THROUGH: u8 = 4;
/// The box has a vertical scrollbar, or the room it keeps for one (`scroll_gutter`): the style's `scrollbar_width`, taken
/// from the box's width.
pub(crate) const VERTICAL_BAR: u8 = 8;
/// The box has a horizontal scrollbar (taken from its height).
pub(crate) const HORIZONTAL_BAR: u8 = 16;
/// The box laid floats out in its parent's block formatting context (`float.rs`): its layout is not cached, since a
/// cached one would not place them again.
pub(crate) const FLOATS: u8 = 32;
/// A [`PENDING`] record's `x` is its static inline position, from its parent's border-box left: an inline-level
/// absolute box among its parent's lines, where the content before it ends on its line.
pub(crate) const STATIC_X: u8 = 64;
/// With [`STATIC_X`]: the box's end edge is there, not its start edge (`LinePlace`).
pub(crate) const STATIC_END: u8 = 128;
/// Without [`STATIC_X`] (the bit [`STATIC_END`] takes with it: `column_x`): a [`PENDING`] record of a block-level box
/// that the columns placed in the column its static position is in (`multicol::place_pieces`): its `x` is how far
/// right of its parent's border-box left (the union of its fragments) that column puts it, which its static inline
/// position adds, and its `width` its parent's border-box width in a column, its static frame's. A grid's child: the same
/// of the area its lines name, down too (`keep_fixed_areas`); from the columns, its `height` is the grid's in the single
/// column, and its `padding` says the columns: how far apart, how high (`bottom`), and how far down the first `y` is.
pub(crate) const COLUMN_X: u8 = 128;

/// Whether a record's flags hold [`COLUMN_X`] (not [`STATIC_END`], the same bit with [`STATIC_X`]).
pub(crate) fn column_x(flags: u8) -> bool {
    flags & (STATIC_X | COLUMN_X) == COLUMN_X
}

/// A containing block's padding box, and where it starts in its border box.
#[derive(Clone, Copy, Debug)]
struct ContainingBlock {
    width: f64,
    height: f64,
    left: f64,
    top: f64,
    /// It lays out the fixed boxes too: the root, or a box with a transformation (`contains_fixed`).
    root: bool,
    /// Its node, the base of its children's results and how many, and the child being resolved, for its anchors
    /// (`anchor::AnchorSite`); [`NONE`] for an inline box, whose content is not among results.
    scope: (u32, u32, u32),
    child: u32,
    /// Its padding, and its padding box's size, for the anchored boxes in it (`anchor::AnchorSite`).
    padding: Edges,
    size: (f64, f64),
}

/// Whether a box of this style is an inline box: on its container's lines, and what it holds too.
pub(crate) fn on_lines(style: &Style) -> bool {
    style.inline && style.display == Display::Block && style.float == Float::None && !style.position.out_of_flow()
}

/// Where an inline-level absolute box is on the line that would hold it: its start edge at `x`, or its end edge where
/// the bidi algorithm has its place on the line in a run against the lines' direction (Chromium's
/// `inline/inline_layout_algorithm.cc`, `PlaceOutOfFlowObjects`: a static position's inline edge is the item's own
/// direction's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LinePlace {
    pub(super) x: f64,
    pub(super) end: bool,
    /// The height of the line it is on (of the line before a block-level box, which goes below it), 0 for a line that
    /// holds nothing else; NaN among block-level boxes, where there is no line.
    pub(super) height: f64,
}

impl LinePlace {
    /// Where an empty line would start, among block-level boxes.
    pub(super) const fn start(x: f64) -> LinePlace {
        LinePlace { x, end: false, height: f64::NAN }
    }

    /// The place `by` further along.
    fn moved(self, by: f64) -> LinePlace {
        LinePlace { x: self.x + by, ..self }
    }

    /// Where the border box of `child`, `width` wide with these margins, starts. Among lines the box's own
    /// `justify-self` puts its margin box after, before or around the place, whatever its container's `justify-items`
    /// (Chromium 152, probed: a 30 wide `end` box 20 in on its line is 10 before the line's start).
    fn border_start(self, child: &Style, width: f64, margins: Edges) -> f64 {
        let outer = width + margins.horizontal();
        let back = match child.justify_self.value {
            _ if self.height.is_nan() => 0.0,
            Justify::End | Justify::LastBaseline => outer,
            Justify::Center => unit_div(outer, 2),
            _ => 0.0,
        };
        if self.end { self.x + back - margins.right - width } else { self.x - back + margins.left }
    }

    /// A pending record's flags for it.
    pub(super) fn flags(self) -> u8 {
        if self.end { STATIC_X | STATIC_END } else { STATIC_X }
    }

    /// A pending record's place, when its lines gave it one.
    fn of(record: &BoxRecord) -> Option<LinePlace> {
        (record.flags & STATIC_X != 0).then_some(LinePlace { x: record.x, end: record.flags & STATIC_END != 0, height: record.baseline })
    }
}

/// Where an absolute box's static position is measured: its parent's content box, in the containing block's
/// padding-box coordinates; in a block parent, also where its margin box would have started in the flow.
#[derive(Clone, Copy, Debug)]
struct StaticFrame {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    block_y: Option<f64>,
    /// An inline-level box's static position on its line, in the containing block's coordinates.
    inline_x: Option<LinePlace>,
    /// The room along each axis (`static_axis_room`) of a box whose parent's frame is not its containing block's.
    rooms: Option<(f64, f64)>,
}

/// Adjoining vertical margins: they collapse into the largest positive one plus the most negative one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct MarginSet {
    positive: f64,
    negative: f64,
}

impl MarginSet {
    const ZERO: MarginSet = MarginSet {
        positive: 0.0,
        negative: 0.0,
    };

    fn of(margin: f64) -> MarginSet {
        MarginSet::ZERO.with(margin)
    }

    fn with(self, margin: f64) -> MarginSet {
        if margin >= 0.0 {
            MarginSet {
                positive: f64::max(self.positive, margin),
                ..self
            }
        } else {
            MarginSet {
                negative: f64::min(self.negative, margin),
                ..self
            }
        }
    }

    fn join(self, other: MarginSet) -> MarginSet {
        MarginSet {
            positive: f64::max(self.positive, other.positive),
            negative: f64::min(self.negative, other.negative),
        }
    }

    /// The collapsed margin.
    fn resolve(self) -> f64 {
        self.positive + self.negative
    }
}

/// What a block box's first and last lines leave to the ones beside them, in a tree with annotations (Chromium 152, probed;
/// `block_layout_algorithm.cc`, `BlockStartAnnotationSpace` and `BlockEndAnnotationSpace`).
#[derive(Clone, Copy, Debug, Default)]
struct LineRoom {
    record: u32,
    /// How far its first line went down for its annotations, or up (below zero) into the room over its content.
    moved: f64,
    /// The room under its last line's content, its padding and what its height adds with it: the next block's first line has
    /// its annotations there. None past a border.
    under: f64,
}

/// A box's margins as its block parent sees them: the set its top margin belongs to (with its first child's when
/// they adjoin), the set its bottom margin belongs to (with its last child's), and whether its own top and bottom
/// margins adjoin (an empty box: margins collapse through it). Boxes other than block containers bring only their
/// own margins, which the parent adds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Collapse {
    pub top: MarginSet,
    pub bottom: MarginSet,
    pub through: bool,
    /// The box's bottom margin adjoins its last in-flow child's (`bottom` holds both): a block-end `margin-trim`
    /// of an ancestor reaches the margins inside it (`Pass::trim_nested_end`).
    pub adjoins_end: bool,
    /// The box is an empty editing host, as high as the line its caret goes on: the margins above it stay pending below it,
    /// as through an empty box, but it takes its height (Edge 159, probed). So is a block with nothing else in it.
    pub passes: bool,
    /// A table cell's laid out in its rows' height: where what it holds ends then, its bottom padding and border with it; 0
    /// for any other box.
    pub content: f64,
}

/// A failed pass: the error and the source node being laid out, when there is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PassError {
    pub error: FlexError,
    pub node: Option<u32>,
}

/// A length in Blink's units, 64ths of a pixel.
fn in_units(length: f64) -> f64 {
    crate::flex::of_units(crate::flex::in_units(length).round())
}

fn allocation_failed() -> PassError {
    PassError {
        error: FlexError::AllocationFailed,
        node: None,
    }
}

/// Push without aborting on allocation failure.
fn push<T>(vec: &mut Vec<T>, value: T) -> Result<(), PassError> {
    if vec.len() == vec.capacity() {
        vec.try_reserve(1).map_err(|_| allocation_failed())?;
    }
    vec.push(value);
    Ok(())
}

/// Elements per chunk of a [`Pool`].
const CHUNK_SHIFT: usize = 12;
const CHUNK: usize = 1 << CHUNK_SHIFT;
/// The first chunk's room when it is made: it doubles, as a `Vec` does, up to a whole chunk.
const FIRST_CHUNK: usize = 16;

/// An array that grows by whole chunks and never moves what they hold: growing during a layout, and reserving an
/// era's worth of room after the first one, copy at most the first chunk (a `Vec` copies all of its contents each
/// time it grows). The first chunk starts small and doubles up to a whole one, so a small tree holds a small pool
/// (whole chunks of every pool made a document of six boxes take 3 MB). Cleared chunks are kept for the next era, so
/// a warm pool allocates nothing.
pub(crate) struct Pool<T> {
    chunks: Vec<Vec<T>>,
    len: usize,
    /// How many elements fit without growing: every chunk but the first is whole, and the first is whole when there
    /// are others.
    room: usize,
}

impl<T> Default for Pool<T> {
    fn default() -> Self {
        Pool {
            chunks: Vec::new(),
            len: 0,
            room: 0,
        }
    }
}

impl<T: Copy> Pool<T> {
    fn len(&self) -> usize {
        self.len
    }

    fn push(&mut self, value: T) -> Result<(), PassError> {
        if self.len == self.room {
            self.make_room()?;
        }
        self.chunks[self.len >> CHUNK_SHIFT].push(value);
        self.len += 1;
        Ok(())
    }

    /// Room for one more element: a first chunk with a little room, which doubles up to a whole chunk, then whole
    /// chunks allocated at once.
    #[cold]
    #[inline(never)]
    fn make_room(&mut self) -> Result<(), PassError> {
        match self.chunks.len() {
            0 => self.add_chunk(FIRST_CHUNK),
            1 if self.room < CHUNK => {
                let first = &mut self.chunks[0];
                let room = (2 * self.room).clamp(FIRST_CHUNK, CHUNK);
                first
                    .try_reserve_exact(room - first.len())
                    .map_err(|_| allocation_failed())?;
                self.room = first.capacity().min(CHUNK);
                Ok(())
            }
            _ => self.add_chunk(CHUNK),
        }
    }

    fn add_chunk(&mut self, room: usize) -> Result<(), PassError> {
        let mut chunk = Vec::new();
        chunk
            .try_reserve_exact(room)
            .map_err(|_| allocation_failed())?;
        self.chunks
            .try_reserve(1)
            .map_err(|_| allocation_failed())?;
        self.chunks.push(chunk);
        self.room = if self.chunks.len() == 1 {
            self.chunks[0].capacity().min(CHUNK)
        } else {
            self.chunks.len() << CHUNK_SHIFT
        };
        Ok(())
    }

    fn clear(&mut self) {
        for chunk in &mut self.chunks {
            chunk.clear();
        }
        self.len = 0;
    }

    /// The elements past `len` dropped, their chunks kept (`trim`).
    fn truncate(&mut self, len: usize) {
        if len < self.len {
            for (index, chunk) in self.chunks.iter_mut().enumerate() {
                chunk.truncate(len.saturating_sub(index << CHUNK_SHIFT));
            }
            self.len = len;
        }
    }

    /// The whole chunks past room for `total` elements (and those held) given back: an era that grew past the
    /// next one's room (a drag, a page that shrank) does not keep its chunks for good.
    fn trim(&mut self, total: usize) {
        let keep = total.max(self.len).div_ceil(CHUNK).max(1);
        if self.chunks.len() > keep {
            // (Every chunk past `keep` is empty: `len` fits in the first `keep`. With others after it, the
            // first chunk is whole, so it still is.)
            self.chunks.truncate(keep);
            self.room = if keep == 1 {
                self.chunks[0].capacity().min(CHUNK)
            } else {
                keep << CHUNK_SHIFT
            };
        }
    }
}

impl<T> std::ops::Index<usize> for Pool<T> {
    type Output = T;

    fn index(&self, index: usize) -> &T {
        &self.chunks[index >> CHUNK_SHIFT][index & (CHUNK - 1)]
    }
}

impl<T> std::ops::IndexMut<usize> for Pool<T> {
    fn index_mut(&mut self, index: usize) -> &mut T {
        &mut self.chunks[index >> CHUNK_SHIFT][index & (CHUNK - 1)]
    }
}

/// Heads of a pass node's two cache lists.
#[derive(Clone, Copy, Debug)]
struct Heads {
    layout: u32,
    intrinsic: u32,
}

impl Heads {
    const EMPTY: Heads = Heads {
        layout: NONE,
        intrinsic: NONE,
    };
}

#[derive(Clone, Copy, Debug)]
struct SourceSlots {
    heads: Heads,
    /// Base-size variants by `(row, ignore_preferred)`: `NONE` (not made yet), `SAME`, or a variant index.
    variants: [u32; 4],
    /// A table cell's variant (`table`: its collapsed borders, no height of its own), or `NONE`.
    cell: u32,
    /// The measurer's answers for this leaf, newest first, and how many there are.
    measures: u32,
    measure_count: u32,
    /// `reads_percent_height`, once known: 0 not yet, 1 no, 2 yes (it depends on the node's and its children's
    /// styles, so invalidating the node forgets it).
    percent_height: u8,
    /// `holds_floats`, once known, as above (invalidating a node invalidates what it is in); four times that, `rises`.
    floats: u8,
    /// `margins_in`, once known, as above: one more than what it says.
    margins: u8,
    /// `holds_columns`, once known, as `floats`.
    columns: u8,
}

impl SourceSlots {
    const EMPTY: SourceSlots = SourceSlots {
        heads: Heads::EMPTY,
        variants: [NONE; 4],
        cell: NONE,
        measures: NONE,
        measure_count: 0,
        percent_height: 0,
        floats: 0,
        margins: 0,
        columns: 0,
    };
}

/// A measurer's answer to one request. Requests are compared as their mode tags and the bits of their sizes.
#[derive(Clone, Copy, Debug)]
struct MeasureEntry {
    modes: u8,
    sizes: [u64; 2],
    size: Size,
    next: u32,
}

/// Answers kept per leaf; past this, the least recently used one is dropped (it becomes garbage until the next era).
const MEASURES_PER_LEAF: u32 = 8;

/// A base-size variant of a source node, with its own style ([`variant_style`]). The style is kept, not made again
/// when read: variants are read on every layout of a flex item's base size, and making it from the source's style
/// made whole relayouts of wrapping rows 17 % slower. Variants are large, so their pool's era slack is smaller.
#[derive(Clone, Debug)]
struct VariantRecord {
    source: u32,
    heads: Heads,
    style: Style,
    /// The frame its style is in (its container's).
    frame: frame::Frame,
    /// An anonymous table cell's run of its source's children: the first one and how many (`NO_RUN`: all of them).
    run: (u32, u32),
}

/// A variant that holds all of its source's children.
const NO_RUN: (u32, u32) = (NONE, 0);

/// A flex basis that is a size keyword stands for the preferred size it would be; any other, for none.
fn basis_keyword(basis: Length) -> Length {
    if basis.is_keyword() {
        basis
    } else {
        Length::Auto
    }
}

/// The style of a base-size variant (C# `BasisNode`): the item without its main-axis min/max and, with
/// `ignore_preferred`, without its preferred size.
fn variant_style(original: &Style, row: bool, ignore_preferred: bool) -> Style {
    let mut style = *original;
    if row {
        style.min_width = Length::Auto;
        style.max_width = Length::Auto;
        if ignore_preferred {
            style.width = basis_keyword(original.basis);
        }
    } else {
        // A height its ratio gives is the base size as it is: an automatic minimum here would raise it to its
        // content's, which is the flex minimum's to do, and not at all under `min-height: 0` (Chromium,
        // `ConstructAndAppendFlexItems`'s `BlockSizeFunc`, flex_layout_algorithm.cc: `BlockSizeFromAspectRatio`
        // alone; Edge 158, WPT css-flexbox `intrinsic-size/col-wrap-019`: `width: 10%` of 100, `aspect-ratio: 1/5`
        // and `min-height: 0` around 400 of content is 50 high).
        style.min_height = if original.aspect_ratio.is_some() {
            Length::ZERO
        } else {
            Length::Auto
        };
        style.max_height = Length::Auto;
        if ignore_preferred {
            style.height = basis_keyword(original.basis);
        }
    }
    style
}

#[derive(Clone, Copy, Debug)]
struct LayoutEntry {
    key: [u64; 7],
    present: u16,
    record: u32,
    next: u32,
    /// The stamp of the fallback room (`Workspace::room_stamp`) an orthogonal box below took its inline size from,
    /// which the key does not hold; 0 when none did.
    room: u32,
    /// The layout of a container nesting multi-column ones it was made in, for a box holding one (`Pass::band_stamp`);
    /// 0 for any other.
    band: u32,
}

/// What a layout with [`HELD`] in its key was given besides: the lines the clamp of its formatting context had left,
/// those its container trims (`Pass::trims`) with what the clamp's last line depends on (`Pass::clamp_end`), and the lines
/// the clamp has left after it.
#[derive(Clone, Copy, Debug)]
struct HeldLayout {
    entry: u32,
    given: (Option<u32>, u8),
    left: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
struct IntrinsicEntry {
    key: [u64; 2],
    present: u8,
    flags: u8,
    value: f64,
    next: u32,
}

/// Sizes of the pools right after the full layout that opened the current era, and its slack.
#[derive(Clone, Copy, Debug)]
struct Baseline {
    records: usize,
    record_children: usize,
    variants: usize,
    layout_entries: usize,
    intrinsic_entries: usize,
    collapses: usize,
    last_baselines: usize,
    measures: usize,
    /// The era's slack (see `ERA_SLACK_MIN`).
    slack: usize,
    /// What the era might hold when it began, in bytes and in entries (`Workspace::era_limit`; now: `most_held`).
    limit: [usize; 2],
    /// What the pools held when it began, and how many nodes the tree had.
    held: [usize; 2],
    nodes: usize,
    /// The most boxes the tree was found to have since (`Workspace::grow`).
    grown: usize,
    /// With how much a compaction is tried: two thirds of that at first.
    full: [usize; 2],
}

/// An era ends, unless what it holds for nothing is taken out before (`Workspace::compact`), when its pools together weigh
/// more than their baselines by this factor plus a slack for small trees (and for pools that were nearly empty when it
/// began): as many entries as the pool had, at least `ERA_SLACK_MIN`, at most as many as the tree
/// has nodes and `ERA_SLACK_MAX`. Each pool reserves room for its era once it begins, slack included, so the slack
/// follows the tree and the pool: a fixed slack of 1,024 made a document of six boxes hold 3 MB, and one as large as
/// the tree for every pool made a page of 2,400 nodes reserve 9 times the layout entries it used and 270 KB of flex
/// variants it had none of.
const ERA_FACTOR: usize = 3;

/// A tree that grew may hold more, for each box it has over its nodes when the era began (`Workspace::most_held`): as much as
/// one of those held, at most this, in bytes and in entries (two records and an entry of each kind: a few dear boxes
/// make no room for many cheap ones).
const MOST_A_BOX: [usize; 2] = [512, 8];

const ERA_SLACK_MIN: usize = 4;
const ERA_SLACK_MAX: usize = 1024;

/// A pool's slack: as many entries as it had, within `ERA_SLACK_MIN` and the era's slack (the tree's size).
fn pool_slack(base: usize, slack: usize) -> usize {
    base.clamp(ERA_SLACK_MIN, slack.max(ERA_SLACK_MIN))
}

/// The variants' slack: an eighth of the era's, at least 2 (a variant holds a whole style, 448 bytes; most items
/// need none, and an item at most four).
fn variant_slack(slack: usize) -> usize {
    (slack / 8).max(2)
}

/// What the painter reads of an era's layout by its records' identities (the rooms of lines beside floats, the lines,
/// the rows of columns and the fragments of boxes), kept for the era of the committed layout when it ends
/// (`Workspace::clear`): batches refused after their layout ended eras leave the committed boxes with identities of
/// that era, painted from these. The verification of 939d3e4: the rows of a container were lost, its rules drawn across
/// its spanners. Its verification after 2f9d32d, P1: kept for the era before only, the tables were lost after two
/// refused batches in a row (rules across a spanner, 3 lines of 9 in a paragraph cut into 3 columns).
#[derive(Default)]
struct CommittedEra {
    era: Option<u64>,
    float_lines: Vec<float::FloatLines>,
    float_rooms: Vec<float::Room>,
    column_lines: Vec<multicol::ColumnLines>,
    column_shifts: Vec<multicol::LineShift>,
    column_runs: Vec<multicol::ColumnRun>,
    column_rows: Vec<multicol::ColumnRows>,
    row_boxes: Vec<[f64; 3]>,
    inline_blocks: Vec<inline_run::InlineBlock>,
    box_fragments: Vec<multicol::BoxFragments>,
    fragment_runs: Vec<multicol::FragmentRun>,
}

/// Everything a layout pass creates; see the module documentation.
#[derive(Default)]
pub(crate) struct Workspace {
    records: Pool<BoxRecord>,
    record_children: Vec<u32>,
    sources: Vec<SourceSlots>,
    variants: Vec<VariantRecord>,
    layout_entries: Pool<LayoutEntry>,
    intrinsic_entries: Pool<IntrinsicEntry>,
    /// The margin sets of block boxes (`BoxRecord::collapse`).
    collapses: Pool<Collapse>,
    /// Boxes' last baselines where they are not their first (`BoxRecord::last`).
    last_baselines: Pool<f64>,
    /// What the first and last lines of block boxes leave to the ones beside them, in a tree with annotations: by record,
    /// in their order.
    line_rooms: Vec<LineRoom>,
    /// By layout entry, in their order.
    held_layouts: Vec<HeldLayout>,
    annotated: bool,
    /// The measurer's answers. They outlive eras: an era copies the live ones into `spare_measures` and swaps.
    measures: Vec<MeasureEntry>,
    spare_measures: Vec<MeasureEntry>,
    items: Vec<FlexItem>,
    lines: Vec<FlexLine>,
    line_items: Vec<u32>,
    flow: Vec<(u32, u32)>,
    children: Vec<u32>,
    results: Vec<u32>,
    /// A block container's static block positions for its absolute children, one per child.
    statics: Vec<f64>,
    unfrozen: Vec<u32>,
    era: u64,
    baseline: Option<Baseline>,
    pass: u64,
    computed_stamp: Vec<u64>,
    computed: Vec<u32>,
    /// The runs of inline-level boxes being laid out (`inline_run`), nested ones above: their nodes in tree order,
    /// where the lines put them and their boxes (by entry), and each node's entry (by source node, `NONE` when in
    /// no run).
    inline_entries: Vec<inline_run::InlineEntry>,
    inline_extents: Vec<inline_run::InlineExtent>,
    inline_rects: Vec<inline_run::Rect4>,
    inline_slot: Vec<u32>,
    /// The tables being laid out (`table`), nested ones above: their row groups, rows, cells and columns, and the
    /// rows each column is still taken for by a cell above (slots).
    table_groups: Vec<table::Group>,
    table_rows: Vec<table::Row>,
    table_cells: Vec<table::Cell>,
    table_columns: Vec<table::Column>,
    table_spans: Vec<u32>,
    /// A collapsing table's grid, each slot's cell (by index in `table_cells`), row after row.
    table_slots: Vec<u32>,
    /// The grids being laid out (`grid`), nested ones above: their template and auto tracks, the templates' runs,
    /// tracks and their ranges, items, line names, template areas, auto-placement cells and item orders; room to check
    /// template areas in.
    grid_templates: Vec<grid::GridTrack>,
    grid_repeats: Vec<grid::GridRepeat>,
    grid_tracks: Vec<grid::GridTrack>,
    grid_ranges: Vec<grid::GridRange>,
    grid_items: Vec<grid::GridItem>,
    grid_names: Vec<grid::GridName>,
    grid_areas: Vec<grid::GridArea>,
    grid_cells: Vec<u8>,
    grid_order: Vec<u32>,
    grid_area_scratch: crate::grid::AreaScratch,
    /// The subgrids being placed or laid out (CSS Grid 2 §9), nested ones above, and where their tracks start and
    /// end in their content boxes once their parents' are sized.
    grid_subgrids: Vec<grid::Subgrid>,
    grid_subgrid_lines: Vec<grid::SubgridLine>,
    /// What the grids' items carried up from their subgrids hold besides, and room to carry a subgrid's in.
    grid_carried: Vec<grid::GridCarried>,
    grid_carried_scratch: Vec<grid::GridCarried>,
    /// The floats of the block formatting contexts being laid out (`float.rs`), nested ones above, and a run's
    /// floats (by child index) with their placed records until its lines are laid out.
    exclusions: float::Exclusions,
    /// The shapes of those of them that have one (`shape-outside`).
    shapes: shape::Shapes,
    float_children: Vec<(u32, u32)>,
    /// A run's floats (by child index) and where the content before them ends: the line's top and bottom and how
    /// wide that content is there, from the run's top (`None` before any); a run's lines' tops, heights and where
    /// their content starts.
    float_anchors: Vec<(u32, Option<[f64; 3]>, Clear)>,
    /// A run's absolute children (by child index) and their static block positions from the run's top, then from
    /// the container's, until its children are laid out; an inline-level one's inline position too (from the
    /// container's content box's left, NaN for a block-level one).
    run_statics: Vec<(u32, f64, Option<LinePlace>)>,
    /// A block container's children's static inline positions beside `statics`, where lines give them.
    static_xs: Vec<Option<LinePlace>>,
    /// A multi-column container's own absolute children's static positions moved to their columns, from its
    /// `share_columns` to its `position_absolute`: the index in `statics`, and the column's left from the content box's,
    /// what the single column's static block position moves by, the column's width (`multicol::OwnStatic`).
    static_columns: Vec<(usize, [f64; 3])>,
    /// The absolute boxes in a multi-column container's runs whose containing block is an inline box, from its
    /// `place_pieces` to its `share_absolutes`: each one's placed record, sorted, where its parent's border box is from
    /// the border box of the box among the columns' that holds it, and whether that parent is an inline box (else the
    /// block of lines it is in: `multicol::Pass::detach_run_absolutes`).
    run_absolute_origins: Vec<(u32, (f64, f64), bool)>,
    /// The multi-column containers nested in another's columns that go on in them in rows, while the outer one is laid
    /// out (`multicol::Band`); their places by the nested container's node and by the outer one's, sorted, so that a
    /// lookup is no walk over all of them (`Workspace::index_bands`).
    bands: Vec<multicol::Band>,
    band_nodes: Vec<(u32, u32)>,
    band_outers: Vec<(u32, u32)>,
    /// The anchor boxes of the containing blocks laying out anchored absolute boxes (`anchor::AnchorScope`), the
    /// absolute boxes placed before theirs were found, and the walk that finds them (`anchor.rs`).
    anchor_boxes: Vec<anchor::AnchorBox>,
    anchor_scopes: Vec<anchor::AnchorScope>,
    anchor_placed: Vec<anchor::PlacedAbsolute>,
    anchor_walk: Vec<anchor::AnchorStep>,
    /// The anchored boxes placed that a scroll moved (`ScrolledAbsolute`).
    anchor_scrolled: Vec<anchor::ScrolledAbsolute>,
    /// The maps of the transformed boxes the walk is in (`Drawing::content`), by the index its boxes have.
    anchor_maps: Vec<[[f64; 4]; 4]>,
    /// How many anchored boxes are being laid out in their options, one inside another (`anchor::MAX_TRIED_NESTING`).
    anchor_trying: usize,
    /// The layouts of anchored boxes (`anchor::anchored_box`), counted for the tests of their cost.
    #[cfg(test)]
    pub(crate) anchor_layouts: usize,
    /// The anchor boxes sorted (`anchor::anchor_scope`), counted for the tests of their cost.
    #[cfg(test)]
    pub(crate) anchor_sorted: usize,
    /// The floats inside a run's inline boxes the container has placed: each one's node and record (in the
    /// container's coordinates), for the run's next layout.
    nested_floats: Vec<(u32, u32)>,
    /// The containing blocks known in the run whose records are made, by entry: of its inline boxes a block splits, around
    /// the entry it is at (`known_box_bounds`).
    split_bounds: Vec<(usize, Option<((f64, f64), (f64, f64))>)>,
    /// The blocks in a run's inline boxes its container has laid out among its floats: each one's node and the record of
    /// the anonymous block it is in, in document order, for the run's next layout (`float::RunFlow`).
    line_blocks: Vec<(u32, u32)>,
    /// Those anonymous blocks, by how many are laid out one in another: variants, each used again.
    line_wrappers: Vec<u32>,
    run_lines: Vec<[f64; 3]>,
    /// Each of those lines' baseline, from the run's top.
    run_baselines: Vec<f64>,
    /// Where a run whose lines the bidi algorithm orders has its absolute boxes, by node (`RunSink::place`).
    run_places: Vec<inline_run::PlacedOut>,
    /// How many lines the last run left of a line clamp's, and its line that ended them ([`NONE`]: none did).
    run_clamp: (u32, u32),
    /// The blocks in the inline boxes of the runs being laid out under a line clamp.
    clamped_blocks: Vec<inline_run::ClampedBlock>,
    /// What a run's last layout left at its ends of its blocks' margins (`note_block_margins`): a block's on its first
    /// line, its top margin and all that collapses with it; a block's on its last line, its bottom margin and all that
    /// collapses with it.
    run_block_margins: [Option<(f64, MarginSet)>; 2],
    /// What such a run brings to its container's margins when it is only blocks they collapse through: all of its own.
    run_through: Option<MarginSet>,
    /// The floats the block on that first line clears.
    run_block_clear: crate::flex::Clear,
    /// The blocks on its first line and on its last one.
    run_end_blocks: [Option<u32>; 2],
    /// `flex-wrap: balance`'s least costs and the breaks that give them, per line count and item (`collect_lines`).
    balance_costs: Vec<f64>,
    balance_breaks: Vec<u32>,
    /// The balanced items' sizes and gaps added up, in 64ths, when `flex-line-count` asks for more lines
    /// (`least_lines`).
    balance_sums: Vec<i64>,
    /// The rooms runs' lines got beside floats, for the painter (era-scoped, as the records they go with).
    float_lines: Vec<float::FloatLines>,
    float_rooms: Vec<float::Room>,
    /// The line boxes of blocks whose content is one run, laid out inside columns (`multicol::LineSet`, era-scoped,
    /// by the block's record's children, in their order): where the columns may break between lines.
    line_sets: Vec<multicol::LineSet>,
    /// Their lines and those of `run_extents`: top, height and baseline (NaN for none), from the block's border box's
    /// top.
    line_boxes: Vec<[f64; 3]>,
    /// The runs of blocks that also hold blocks, laid out inside columns (`multicol::RunExtent`, era-scoped, by the
    /// block's record's children and the run's first child, in that order): the anonymous block each would be in
    /// Blink, as tall as its lines (`pending_runs`: those of the blocks being laid out, which their records complete).
    run_extents: Vec<multicol::RunExtent>,
    pending_runs: Vec<multicol::RunExtent>,
    /// The rows of the grids laid out inside columns (`multicol::GridRows`, era-scoped, by the grid's record's children, in
    /// their order), and where those of each of their items start and end.
    grid_rows: Vec<multicol::GridRows>,
    row_areas: Vec<multicol::RowArea>,
    /// The areas of the absolute boxes that grids laid out inside columns contain (`multicol::ContainedArea`, era-scoped, by the
    /// grid's record's children and the box's node, in that order; `pending_areas`: those of the grids being laid out, by the
    /// box's node, which their records complete).
    contained_areas: Vec<multicol::ContainedArea>,
    pending_areas: Vec<(u32, [[f64; 2]; 2])>,
    /// The placed cells inside columns whose content is lower than their top for their alignment, in order, each with its
    /// record with that content at its top (`Pass::at_top`).
    top_cells: Vec<(u32, u32)>,
    /// The blocks the columns broke between lines (`multicol::ColumnLines`, era-scoped, by their placed record's
    /// children, in their order) and where each line went: what the painter moves their lines with.
    column_lines: Vec<multicol::ColumnLines>,
    column_shifts: Vec<multicol::LineShift>,
    /// The runs between blocks the columns broke between their lines (`multicol::ColumnRun`, era-scoped, by their
    /// block's placed record's children, in their order, then in the order of their children): where each run's
    /// lines went, in the frame of its block's `ColumnLines`.
    column_runs: Vec<multicol::ColumnRun>,
    /// The rows of columns of containers with spanners (`multicol::ColumnRows`, era-scoped, by their record's
    /// children, in their order): where the painter draws their rules.
    column_rows: Vec<multicol::ColumnRows>,
    row_boxes: Vec<[f64; 3]>,
    /// The containing blocks inline boxes are for the absolute boxes in them (`inline_run::InlineBlock`, era-scoped, by
    /// their record's children, in their order), for a host that reads them.
    inline_blocks: Vec<inline_run::InlineBlock>,
    /// The boxes the columns placed in several fragments (`multicol::BoxFragments`, era-scoped, by their placed
    /// record's children, in their order) and their fragments, a run for each row of columns (`fragment_runs`): where
    /// the painter draws each fragment's background and border (step 2c).
    box_fragments: Vec<multicol::BoxFragments>,
    fragment_runs: Vec<multicol::FragmentRun>,
    /// The containers asked for their tracks (`told`), with what they told: kept from a layout to the next.
    telling: Vec<told::Telling>,
    /// The runs of fragments this pass may still keep (`multicol::run_budget`).
    pub(crate) runs_left: usize,
    /// The painter's tables of the era of the committed layout once it ended (`CommittedEra`).
    committed: CommittedEra,
    /// The era of the last layout committed (`Workspace::note_committed`).
    committed_era: Option<u64>,
    /// The room orthogonal boxes fall back on (the initial containing block's size, as bits) and its stamp, new
    /// each time the room changes: a cached layout that read another room is not taken up (`LayoutEntry::room`).
    room: [u64; 2],
    room_stamp: u32,
    /// Whether an intrinsic size kept read it (`ROOMED_SIZE`).
    roomed_sizes: bool,
    /// The last stamp given to a layout of a container nesting multi-column ones (`Pass::band_stamp`).
    band_stamps: u32,
    /// What the last compaction moved where (`compact`), and what it worked in.
    compaction: compact::Compaction,
    /// The layouts the batch forgot, to be taken up but for what changed in them.
    patches: patched::Patches,
    /// How many nodes the tree laid out next holds alive (`set_live_nodes`; 0: not said): an era whose opening layout
    /// had many times more boxes ends, its pools trimmed to the tree as it is (`prepare`).
    live_nodes: usize,
    /// Containers whose children the last pass walked for a content size (test instrumentation).
    #[cfg(test)]
    content_walks: usize,
    /// The rows, groups and cells the last pass looked at to find those of its tables' children (`Pass::found_from`,
    /// `Pass::loose_cell`): as many as there are, about.
    table_steps: usize,
    /// How many boxes the last pass laid out, as often as it did.
    #[cfg(test)]
    laid_out: usize,
}

/// An era ends once the tree holds this many times fewer nodes than it had boxes, at its opening or since (beyond a chunk's
/// worth): a page that shrank, most of it taken out (offscreen dormancy left 6,800 of 57,000 nodes), gives back the
/// pools sized for it at the next layout, which lays out the whole tree as it is now.
const SPARSE_FACTOR: usize = 4;

impl Workspace {
    /// How many nodes the tree laid out next holds alive (`SPARSE_FACTOR`).
    pub(crate) fn set_live_nodes(&mut self, live: usize) {
        self.live_nodes = live;
    }

    /// Reserve per-node storage and scratch for trees of up to `nodes` nodes.
    pub(crate) fn reserve(&mut self, nodes: usize) -> Result<(), FlexError> {
        let failed = |_| FlexError::AllocationFailed;
        let more = |len: usize| nodes.saturating_sub(len);
        self.sources
            .try_reserve(more(self.sources.len()))
            .map_err(failed)?;
        self.computed_stamp
            .try_reserve(more(self.computed_stamp.len()))
            .map_err(failed)?;
        self.computed.try_reserve(nodes).map_err(failed)?;
        self.items.try_reserve(nodes).map_err(failed)?;
        self.lines.try_reserve(nodes).map_err(failed)?;
        self.line_items.try_reserve(nodes).map_err(failed)?;
        self.flow.try_reserve(nodes).map_err(failed)?;
        self.children.try_reserve(nodes).map_err(failed)?;
        self.results.try_reserve(nodes).map_err(failed)?;
        self.statics.try_reserve(nodes).map_err(failed)?;
        self.unfrozen.try_reserve(nodes).map_err(failed)
    }

    /// Forget what is cached for `node`: its results, its base-size variants and its measurer's answers.
    pub(crate) fn invalidate(&mut self, node: u32) {
        self.note_changed(node);
        if let Some(slots) = self.sources.get_mut(node as usize) {
            *slots = SourceSlots::EMPTY;
        }
    }

    /// End the era: drop every record and cached result. The next layout computes everything, but asks the
    /// measurer nothing it already answered: measurements depend only on a leaf's content, not on the era.
    pub(crate) fn clear(&mut self) {
        self.patches.forget();
        self.records.clear();
        self.record_children.clear();
        self.variants.clear();
        self.line_wrappers.clear();
        self.layout_entries.clear();
        self.intrinsic_entries.clear();
        self.collapses.clear();
        self.last_baselines.clear();
        self.line_rooms.clear();
        self.held_layouts.clear();
        // The painter's tables of the era of the committed layout go aside, replacing an older era's; an era no
        // committed layout is of (only refused batches laid out in it) leaves the kept ones as they are.
        if self.committed_era == Some(self.era) {
            let committed = &mut self.committed;
            committed.era = Some(self.era);
            std::mem::swap(&mut self.float_lines, &mut committed.float_lines);
            std::mem::swap(&mut self.float_rooms, &mut committed.float_rooms);
            std::mem::swap(&mut self.column_lines, &mut committed.column_lines);
            std::mem::swap(&mut self.column_shifts, &mut committed.column_shifts);
            std::mem::swap(&mut self.column_runs, &mut committed.column_runs);
            std::mem::swap(&mut self.column_rows, &mut committed.column_rows);
            std::mem::swap(&mut self.row_boxes, &mut committed.row_boxes);
            std::mem::swap(&mut self.inline_blocks, &mut committed.inline_blocks);
            std::mem::swap(&mut self.box_fragments, &mut committed.box_fragments);
            std::mem::swap(&mut self.fragment_runs, &mut committed.fragment_runs);
        }
        self.float_lines.clear();
        self.float_rooms.clear();
        self.line_sets.clear();
        self.line_boxes.clear();
        self.run_extents.clear();
        self.pending_runs.clear();
        self.grid_rows.clear();
        self.row_areas.clear();
        self.contained_areas.clear();
        self.top_cells.clear();
        self.column_lines.clear();
        self.column_shifts.clear();
        self.column_runs.clear();
        self.column_rows.clear();
        self.row_boxes.clear();
        self.inline_blocks.clear();
        self.box_fragments.clear();
        self.fragment_runs.clear();
        let kept = self.compact_measures();
        for slots in &mut self.sources {
            let (measures, measure_count) = if kept {
                (slots.measures, slots.measure_count)
            } else {
                (NONE, 0)
            };
            *slots = SourceSlots {
                measures,
                measure_count,
                ..SourceSlots::EMPTY
            };
        }
        self.era = self.era.wrapping_add(1);
        self.baseline = None;
    }

    /// Copy every live answer into the spare pool, relink the lists there, and swap the pools. Returns false, with
    /// every answer dropped (they are only a cache), when the spare pool cannot grow.
    fn compact_measures(&mut self) -> bool {
        self.spare_measures.clear();
        let live: usize = self
            .sources
            .iter()
            .map(|slots| slots.measure_count as usize)
            .sum();
        if self.spare_measures.try_reserve(live).is_err() {
            self.measures.clear();
            return false;
        }
        for slots in &mut self.sources {
            let mut entry = slots.measures;
            let mut previous = NONE;
            while entry != NONE {
                let copy = self.measures[entry as usize];
                let index = self.spare_measures.len() as u32;
                self.spare_measures
                    .push(MeasureEntry { next: NONE, ..copy });
                if previous == NONE {
                    slots.measures = index;
                } else {
                    self.spare_measures[previous as usize].next = index;
                }
                previous = index;
                entry = copy.next;
            }
        }
        std::mem::swap(&mut self.measures, &mut self.spare_measures);
        self.spare_measures.clear();
        true
    }

    /// At rest (between layouts): what only a layout under way works in is given back, with the room reserved for the
    /// era's next ones. Everything the era computed stays, so the next layout computes what it would have; it takes
    /// again the room it works in, once.
    pub(crate) fn trim_idle(&mut self) {
        fn drop_all<T>(vec: &mut Vec<T>) {
            debug_assert!(vec.is_empty(), "scratch of a layout under way");
            if vec.is_empty() {
                *vec = Vec::new();
            }
        }
        self.items = Vec::new();
        self.lines = Vec::new();
        self.line_items = Vec::new();
        self.flow = Vec::new();
        self.children = Vec::new();
        self.results = Vec::new();
        self.statics = Vec::new();
        self.static_xs = Vec::new();
        self.static_columns = Vec::new();
        self.pending_areas = Vec::new();
        self.run_absolute_origins = Vec::new();
        self.bands = Vec::new();
        self.band_nodes = Vec::new();
        self.band_outers = Vec::new();
        self.anchor_boxes = Vec::new();
        self.anchor_scopes = Vec::new();
        self.anchor_placed = Vec::new();
        self.anchor_walk = Vec::new();
        self.anchor_scrolled = Vec::new();
        self.anchor_maps = Vec::new();
        self.unfrozen = Vec::new();
        // (Made again whole by the next layout: no node is computed in its pass yet.)
        self.computed_stamp = Vec::new();
        self.computed = Vec::new();
        if self.inline_entries.is_empty() {
            self.inline_entries = Vec::new();
            self.inline_extents = Vec::new();
            self.inline_rects = Vec::new();
        }
        drop_all(&mut self.table_groups);
        drop_all(&mut self.table_rows);
        drop_all(&mut self.table_cells);
        drop_all(&mut self.table_columns);
        drop_all(&mut self.table_spans);
        drop_all(&mut self.table_slots);
        drop_all(&mut self.grid_templates);
        drop_all(&mut self.grid_repeats);
        drop_all(&mut self.grid_tracks);
        drop_all(&mut self.grid_ranges);
        drop_all(&mut self.grid_items);
        drop_all(&mut self.grid_names);
        drop_all(&mut self.grid_areas);
        drop_all(&mut self.grid_cells);
        drop_all(&mut self.grid_order);
        drop_all(&mut self.grid_subgrids);
        drop_all(&mut self.grid_subgrid_lines);
        drop_all(&mut self.grid_carried);
        drop_all(&mut self.grid_carried_scratch);
        self.spare_measures = Vec::new();
        self.records.trim(0);
        self.layout_entries.trim(0);
        self.intrinsic_entries.trim(0);
        self.collapses.trim(0);
        self.last_baselines.trim(0);
        fn fit<T>(vec: &mut Vec<T>) {
            let kept = vec.len() + vec.len() / 8 + 16;
            if vec.capacity() > kept + kept / 8 {
                vec.shrink_to(kept);
            }
        }
        fit(&mut self.record_children);
        fit(&mut self.line_rooms);
        fit(&mut self.held_layouts);
        fit(&mut self.sources);
        fit(&mut self.variants);
        fit(&mut self.measures);
        fit(&mut self.float_lines);
        fit(&mut self.float_rooms);
        fit(&mut self.line_sets);
        fit(&mut self.line_boxes);
        fit(&mut self.run_extents);
        fit(&mut self.grid_rows);
        fit(&mut self.row_areas);
        fit(&mut self.contained_areas);
        fit(&mut self.top_cells);
        fit(&mut self.column_lines);
        fit(&mut self.column_shifts);
        fit(&mut self.column_runs);
        fit(&mut self.column_rows);
        fit(&mut self.row_boxes);
        fit(&mut self.inline_blocks);
        fit(&mut self.box_fragments);
        fit(&mut self.fragment_runs);
    }

    /// Changes whenever records are dropped: a record index means something only within one era.
    /// The entries of rows left open, which no record completed (test instrumentation).
    #[cfg(test)]
    pub(crate) fn open_row_entries(&self) -> usize {
        self.column_rows.iter().filter(|rows| rows.children == NONE).count()
    }

    /// The layout of this era is committed: its painter's tables are kept when the era ends (`CommittedEra`).
    pub(crate) fn note_committed(&mut self) {
        self.committed_era = Some(self.era);
    }

    pub(crate) fn era(&self) -> u64 {
        self.era
    }

    /// The rooms the lines of a block container's run got beside floats, by the container's record's children (its
    /// layout identity) and the run's first child: what the painter breaks the same lines with. And which of them, from
    /// 1, ends with a line clamp's ellipsis (0: none).
    /// Of the layout identity's `era`: this one or the committed layout's (`CommittedEra`).
    pub(crate) fn run_lines(&self, era: u64, children: u32, first: u32) -> Option<(&[float::Room], u32)> {
        let (float_lines, float_rooms) = if era == self.era {
            (&self.float_lines, &self.float_rooms)
        } else if self.committed.era == Some(era) {
            (&self.committed.float_lines, &self.committed.float_rooms)
        } else {
            return None;
        };
        let lines = float_lines.iter().rev().find(|lines| lines.children == children && lines.first == first)?;
        Some((float_rooms.get(lines.start as usize..(lines.start + lines.count) as usize)?, lines.clamped))
    }

    /// How the columns broke a block's lines (multicol step 2b), by its placed record's children (its layout
    /// identity): its first fragment's border box from its own (the frame its lines are broken in again), and from
    /// which line on each later group of lines moved by how much.
    /// Of the layout identity's `era`: this one or the committed layout's (`CommittedEra`).
    pub(crate) fn column_lines(&self, era: u64, children: u32) -> Option<([f64; 4], &[multicol::LineShift])> {
        let (column_lines, column_shifts) = if era == self.era {
            (&self.column_lines, &self.column_shifts)
        } else if self.committed.era == Some(era) {
            (&self.committed.column_lines, &self.committed.column_shifts)
        } else {
            return None;
        };
        let at = column_lines.partition_point(|lines| lines.children < children);
        let lines = column_lines.get(at).filter(|lines| lines.children == children)?;
        let shifts = column_shifts.get(lines.start as usize..(lines.start + lines.count) as usize)?;
        Some((lines.frame, shifts))
    }

    /// The runs between blocks of a block whose placed record's children are `children` (its layout identity) that the
    /// columns broke between their lines (`multicol::ColumnRun`, in the order of their children), and the shifts
    /// their `start` and `count` index. Of the layout identity's `era`: this one or the committed one
    /// (`CommittedEra`).
    pub(crate) fn column_runs(
        &self,
        era: u64,
        children: u32,
    ) -> Option<(&[multicol::ColumnRun], &[multicol::LineShift])> {
        let (column_runs, column_shifts) = if era == self.era {
            (&self.column_runs, &self.column_shifts)
        } else if self.committed.era == Some(era) {
            (&self.committed.column_runs, &self.committed.column_shifts)
        } else {
            return None;
        };
        let start = column_runs.partition_point(|run| run.children < children);
        let end = start + column_runs[start..].partition_point(|run| run.children == children);
        (end > start).then(|| (&column_runs[start..end], &column_shifts[..]))
    }

    /// The fragments of a box the columns placed in several (multicol step 2c), a run for each row of columns it is
    /// in, by its placed record's children (its layout identity). Of the layout identity's `era`: this one or the
    /// committed one (`CommittedEra`).
    pub(crate) fn box_fragments(&self, era: u64, children: u32) -> Option<&[multicol::FragmentRun]> {
        let (box_fragments, fragment_runs) = if era == self.era {
            (&self.box_fragments, &self.fragment_runs)
        } else if self.committed.era == Some(era) {
            (&self.committed.box_fragments, &self.committed.fragment_runs)
        } else {
            return None;
        };
        let at = box_fragments.partition_point(|fragments| fragments.children < children);
        let fragments = box_fragments.get(at).filter(|fragments| fragments.children == children)?;
        fragment_runs.get(fragments.start as usize..(fragments.start as usize).saturating_add(fragments.count as usize))
    }

    /// What the painter reads by a placed record's children (its layout identity), for the copy of that record whose
    /// children start at `to` (`Pass::resolve_below`): the rooms of its lines beside floats, and how the columns
    /// broke it. `to` is past every identity given so far, so the lists sorted by it stay sorted.
    fn share_painter_tables(&mut self, from: u32, to: u32) -> Result<(), PassError> {
        self.share_inline_block(from, to)?;
        fn share<T: Copy>(list: &mut Vec<T>, of: impl Fn(&T) -> bool, renamed: impl Fn(T) -> T) -> Result<(), PassError> {
            for index in 0..list.len() {
                if of(&list[index]) {
                    push(list, renamed(list[index]))?;
                }
            }
            Ok(())
        }
        // (The fragments' list, sorted by children as it is pushed (each box in several fragments has an identity past
        // every other's, `place_pieces`): theirs found by a binary search, not a walk over every box's, which made
        // sharing grow with the square of the boxes broken between columns, on a page of thousands of them. The rows'
        // and runs' lists hold entries still open while a container shares its columns, out of that order.)
        fn share_sorted<T: Copy>(list: &mut Vec<T>, from: u32, children: impl Fn(&T) -> u32, renamed: impl Fn(T) -> T) -> Result<(), PassError> {
            #[cfg(test)]
            debug_assert!(list.is_sorted_by_key(&children), "fragments out of the order of their children");
            let start = list.partition_point(|of| children(of) < from);
            let end = start + list[start..].partition_point(|of| children(of) == from);
            for index in start..end {
                push(list, renamed(list[index]))?;
            }
            Ok(())
        }
        share(&mut self.float_lines, |of| of.children == from, |of| float::FloatLines { children: to, ..of })?;
        share(&mut self.column_lines, |of| of.children == from, |of| multicol::ColumnLines { children: to, ..of })?;
        share(&mut self.column_runs, |of| of.children == from, |of| multicol::ColumnRun { children: to, ..of })?;
        share(&mut self.column_rows, |of| of.children == from, |of| multicol::ColumnRows { children: to, ..of })?;
        share_sorted(&mut self.box_fragments, from, |of| of.children, |of| multicol::BoxFragments { children: to, ..of })
    }

    /// A record whose children the columns placed again, from `to` on: its layout identity is another. The rooms its lines had
    /// beside floats go on with it, for the painter to break the same lines (without them it broke them as wide as the column,
    /// over the float).
    pub(super) fn placed_anew(&mut self, record: u32, to: u32) -> Result<(), PassError> {
        let from = std::mem::replace(&mut self.records[record as usize].children, to);
        for index in 0..self.float_lines.len() {
            let lines = self.float_lines[index];
            if lines.children == from {
                push(&mut self.float_lines, float::FloatLines { children: to, ..lines })?;
            }
        }
        Ok(())
    }

    /// `share_painter_tables` for an inline box: the containing block it is (`inline_blocks`), found without a walk.
    pub(super) fn share_inline_block(&mut self, from: u32, to: u32) -> Result<(), PassError> {
        // (In the order of their children, so found without a walk; the copy's are after every other's.)
        let at = self.inline_blocks.partition_point(|of| of.children < from);
        if let Some(&of) = self.inline_blocks.get(at).filter(|of| of.children == from) {
            push(&mut self.inline_blocks, inline_run::InlineBlock { children: to, ..of })?;
        }
        Ok(())
    }

    /// The containing block an inline box is for the absolute boxes in it, physical, from its border box's corner
    /// (`Pass::inline_box_bounds`), by its record's children and their count (its layout identity, of `era`): None for
    /// any other box.
    pub(crate) fn inline_block(&self, era: u64, children: u32, child_count: u32) -> Option<[f64; 4]> {
        let blocks = if era == self.era {
            &self.inline_blocks
        } else if self.committed.era == Some(era) {
            &self.committed.inline_blocks
        } else {
            return None;
        };
        let at = blocks.partition_point(|of| of.children < children);
        blocks.get(at).filter(|of| child_count > 0 && of.children == children && of.child_count == child_count).map(|of| of.rect)
    }

    /// How many containing blocks of inline boxes the era keeps (test instrumentation).
    #[cfg(test)]
    pub(crate) fn inline_block_count(&self) -> usize {
        self.inline_blocks.len()
    }

    /// How many runs of fragments the era keeps (test instrumentation).
    #[cfg(test)]
    pub(crate) fn fragment_run_count(&self) -> usize {
        self.fragment_runs.len()
    }

    /// The rows of columns of a multi-column container with spanners, by its record's children and their count (its
    /// layout identity; a container with spanners has children, and two records of an era with children never start
    /// them at the same place): each row's top from the content box's top, its height and how many columns it fills.
    /// Of the layout identity's `era`: this one or the committed layout's (`CommittedEra`).
    pub(crate) fn column_rows(&self, era: u64, children: u32, child_count: u32) -> Option<&[[f64; 3]]> {
        let (column_rows, row_boxes) = if era == self.era {
            (&self.column_rows, &self.row_boxes)
        } else if self.committed.era == Some(era) {
            (&self.committed.column_rows, &self.committed.row_boxes)
        } else {
            return None;
        };
        if child_count == 0 {
            return None;
        }
        let at = column_rows.partition_point(|rows| rows.children < children);
        let rows = column_rows.get(at).filter(|rows| rows.children == children && rows.child_count == child_count)?;
        row_boxes.get(rows.start as usize..(rows.start + rows.count) as usize)
    }

    /// What a block's first and last lines leave to the ones beside them.
    fn line_room(&self, record: u32) -> LineRoom {
        self.line_rooms.binary_search_by_key(&record, |room| room.record).map_or(LineRoom::default(), |at| self.line_rooms[at])
    }

    /// A record's last baseline (see [`BoxRecord::last`]).
    pub(crate) fn last_baseline(&self, record: &BoxRecord) -> Option<f64> {
        if record.last == NONE {
            record.first_baseline()
        } else {
            let last = self.last_baselines[record.last as usize];
            (!last.is_nan()).then_some(last)
        }
    }

    pub(crate) fn record(&self, index: u32) -> &BoxRecord {
        &self.records[index as usize]
    }

    /// The record of a laid-out box's child: by the box's record's children (its layout identity) and the child's
    /// index among them.
    pub(crate) fn child_record(&self, children: u32, index: u32) -> Option<&BoxRecord> {
        let record = *self
            .record_children
            .get(children as usize + index as usize)?;
        ((record as usize) < self.records.len()).then(|| &self.records[record as usize])
    }

    pub(crate) fn children_of(&self, record: &BoxRecord) -> &[u32] {
        let start = record.children as usize;
        &self.record_children[start..start + record.child_count as usize]
    }

    /// The source node of a pass node.
    pub(crate) fn source_of(&self, node: u32) -> u32 {
        if node & VARIANT == 0 {
            node
        } else {
            self.variants[(node & !VARIANT) as usize].source
        }
    }

    /// Source nodes whose layout the last pass computed (cache misses), each once, in first-computed order.
    pub(crate) fn computed(&self) -> &[u32] {
        &self.computed
    }

    #[cfg(test)]
    pub(crate) fn table_steps(&self) -> usize {
        self.table_steps
    }

    #[cfg(test)]
    pub(crate) fn content_walks(&self) -> usize {
        self.content_walks
    }

    #[cfg(test)]
    pub(crate) fn laid_out(&self) -> usize {
        self.laid_out
    }

    /// What layout entry `entry`, with [`HELD`] in its key, holds besides.
    /// Orthogonal boxes fall back on another room from now on: the layouts that read the one before are told by their stamp, and the
    /// sizes that did are of no key any more.
    fn room_changed(&mut self, room: [u64; 2]) {
        (self.room, self.room_stamp) = (room, self.room_stamp.wrapping_add(1).max(1));
        if std::mem::take(&mut self.roomed_sizes) {
            for at in 0..self.intrinsic_entries.len() {
                let entry = &mut self.intrinsic_entries[at];
                if entry.flags & ROOMED_SIZE != 0 {
                    entry.present = NO_KEY;
                }
            }
        }
    }

    fn held_layout(&self, entry: u32) -> Option<&HeldLayout> {
        self.held_layouts.binary_search_by_key(&entry, |held| held.entry).ok().map(|at| &self.held_layouts[at])
    }

    /// Lay out the tree below `root` and return the record of its placed box.
    pub(crate) fn layout<S: LayoutSource>(
        &mut self,
        source: &S,
        root: u32,
        available: Constraints,
        measurer: Option<&mut dyn ContentMeasurer>,
    ) -> Result<u32, PassError> {
        // The first annotations of a tree change what the records of its blocks hold (`line_rooms`).
        if self.annotated != source.annotated() {
            self.clear();
            self.annotated = source.annotated();
        }
        self.prepare(source.capacity())?;
        self.begin_patches();
        let result = Pass {
            source,
            ws: &mut *self,
            measurer,
            root,
            content: (0.0, 0.0),
            floats: FloatSpace::default(),
            shared: None,
            #[cfg(test)]
            among_floats: false,
            trims: (NONE, 0),
            under_room: (NONE, 0.0),
            annotated: source.annotated(),
            line_trims: [NONE; 2],
            trims_columns: false,
            clamp_end: inline_run::ClampEnd::default(),
            ends_trimmed: NONE,
            clamp_run: 0,
            frame: frame::Frame::HORIZONTAL,
            uniform: !source.writing_modes(),
            page: None,
            viewport: (available.width, available.height),
            icb: (available.width, available.height),
            fallbacks: 0,
            sized_from: 0,
            annotated_run: false,
            cloned_run: false,
            split_run: false,
            run_flow: float::RunFlow::default(),
            wrapping: (0, false),
            measuring_blocks: (false, false),
            rooms_above: 0,
            basis: None,
            clamp: None,
            measuring: NONE,
            restricted: NONE,
            flexed: NONE,
            room: (NONE, None, None),
            cells: 0,
            columns_depth: 0,
            columns_mode: WritingMode::HorizontalTb,
            band_tentative: 0,
            band_deferred: false,
            band_stamp: 0,
            banding: None,
            span_pieces: false,
            span_width: None,
            fragmentainer: None,
            resume: None,
            break_info: fragment::BreakInfo::default(),
            // An empty vector allocates nothing: a pass with no fragmented box keeps its steady state.
            fragment_tokens: Vec::new(),
            turned: [f64::NAN; 2],
            filled: None,
        }
        .run(root, available);
        // A failed pass leaves the entries of rows it opened uncompleted: out, so that the list stays in order and
        // none is taken up (verification of 939d3e4, C2: a batch refused at `DepthLimit` left one open, and every
        // later container's rows went into it until the era ended).
        if result.is_err() {
            self.column_rows.retain(|rows| rows.children != NONE);
        }
        // Scratch is empty after a successful pass; an error leaves whatever the failed call had pushed.
        self.items.clear();
        self.lines.clear();
        self.line_items.clear();
        self.flow.clear();
        self.children.clear();
        self.results.clear();
        self.statics.clear();
        self.unfrozen.clear();
        self.exclusions.clear();
        self.shapes.clear();
        self.float_children.clear();
        self.float_anchors.clear();
        self.run_statics.clear();
        self.pending_areas.clear();
        self.static_xs.clear();
        self.static_columns.clear();
        self.run_absolute_origins.clear();
        self.bands.clear();
        self.band_nodes.clear();
        self.band_outers.clear();
        self.anchor_boxes.clear();
        self.anchor_scopes.clear();
        self.anchor_placed.clear();
        self.anchor_scrolled.clear();
        self.anchor_trying = 0;
        self.nested_floats.clear();
        self.split_bounds.clear();
        self.line_blocks.clear();
        self.run_lines.clear();
        self.run_baselines.clear();
        self.run_places.clear();
        self.clamped_blocks.clear();
        self.balance_costs.clear();
        self.balance_breaks.clear();
        self.balance_sums.clear();
        if !self.inline_entries.is_empty() {
            // A failed pass left a run open: no node is in a run any more.
            self.inline_entries.clear();
            self.inline_slot.fill(NONE);
        }
        // Nor a table.
        self.table_groups.clear();
        self.table_rows.clear();
        self.table_cells.clear();
        self.table_columns.clear();
        self.table_spans.clear();
        self.table_slots.clear();
        self.grid_templates.clear();
        self.grid_repeats.clear();
        self.grid_tracks.clear();
        self.grid_ranges.clear();
        self.grid_items.clear();
        self.grid_names.clear();
        self.grid_areas.clear();
        self.grid_cells.clear();
        self.grid_order.clear();
        self.grid_subgrids.clear();
        self.grid_subgrid_lines.clear();
        self.grid_carried.clear();
        self.grid_carried_scratch.clear();
        if result.is_ok() && self.baseline.is_none() {
            self.settle();
        }
        result
    }

    fn prepare(&mut self, capacity: usize) -> Result<(), PassError> {
        // The runs of fragments a pass may keep for the painter, which draws no more fragments than that
        // (`paint::FRAGMENTS_PER_NODE`), and the most an era holds of them, the passes laid out again in it adding
        // theirs: past it the era ends (the short check of the nested spanners, R2 and S3: 64 runs a box and a pass,
        // about five passes an era and the committed era's copy kept 4.7 GB for 158 000 nodes, 30 KB a node).
        self.runs_left = multicol::run_budget(capacity);
        if self.fragment_runs.len() > multicol::RUN_PASSES_AN_ERA * multicol::run_budget(capacity) {
            self.clear();
        }
        // (What the layouts can still take up is moved together before, `compact`: here it is too much itself.)
        let sparse = |baseline: Baseline| self.live_nodes > 0 && baseline.records.max(baseline.grown) > SPARSE_FACTOR * self.live_nodes + CHUNK;
        if self.outgrown() || self.baseline.is_some_and(sparse) {
            self.clear();
        }
        if self.sources.len() < capacity {
            self.sources
                .try_reserve(capacity - self.sources.len())
                .map_err(|_| allocation_failed())?;
            self.sources.resize(capacity, SourceSlots::EMPTY);
        }
        if self.computed_stamp.len() < capacity {
            self.computed_stamp
                .try_reserve(capacity - self.computed_stamp.len())
                .map_err(|_| allocation_failed())?;
            self.computed_stamp.resize(capacity, 0);
        }
        self.pass += 1;
        self.computed.clear();
        #[cfg(test)]
        {
            self.content_walks = 0;
            self.table_steps = 0;
            self.laid_out = 0;
        }
        Ok(())
    }

    /// After the full layout that opens an era, record its size and reserve the whole era's worth of storage, so
    /// that the incremental layouts until the next era allocate nothing.
    fn settle(&mut self) {
        let limit = self.era_limit(self.sources.len().clamp(ERA_SLACK_MIN, ERA_SLACK_MAX));
        let baseline = Baseline {
            records: self.records.len(),
            record_children: self.record_children.len(),
            variants: self.variants.len(),
            layout_entries: self.layout_entries.len(),
            intrinsic_entries: self.intrinsic_entries.len(),
            collapses: self.collapses.len(),
            last_baselines: self.last_baselines.len(),
            measures: self.measures.len(),
            slack: self.sources.len().clamp(ERA_SLACK_MIN, ERA_SLACK_MAX),
            limit,
            held: self.held(),
            nodes: self.live_nodes,
            grown: self.live_nodes,
            full: limit.map(|limit| limit / 3 * 2),
        };
        self.baseline = Some(baseline);
        let slack = baseline.slack;
        // An era holds at most its threshold plus one more full layout.
        fn ensure<T>(vec: &mut Vec<T>, base: usize, slack: usize) {
            let slack = pool_slack(base, slack);
            let needed = (ERA_FACTOR + 1) * base + 2 * slack;
            let generous = (ERA_FACTOR + 2) * base + 4 * slack;
            if vec.capacity() < needed {
                let _ = vec.try_reserve(generous.saturating_sub(vec.len()));
            } else if vec.capacity() > 2 * generous {
                // (An era that opened on a tree many times smaller than the last one's gives the room back.)
                vec.shrink_to(generous);
            }
        }
        // A pool is not given the era's worth of room at once: it grows by chunks, which move nothing, as the era's
        // layouts ask for them, and keeps them from one era to the next. Reserved at once, every pool held four
        // times the opening layout's entries for good, used or not: 87 MB of Tadpole's 124 MB of layout, its code
        // panel's 22 000 nodes laid out once.
        fn ensure_pool<T: Copy>(pool: &mut Pool<T>, base: usize, slack: usize) {
            let slack = pool_slack(base, slack);
            let needed = (ERA_FACTOR + 1) * base + 2 * slack;
            pool.trim(needed);
        }
        ensure_pool(&mut self.records, baseline.records, slack);
        ensure(&mut self.record_children, baseline.record_children, slack);
        ensure(
            &mut self.variants,
            baseline.variants,
            variant_slack(pool_slack(baseline.variants, slack)),
        );
        ensure_pool(&mut self.layout_entries, baseline.layout_entries, slack);
        ensure_pool(
            &mut self.intrinsic_entries,
            baseline.intrinsic_entries,
            slack,
        );
        ensure_pool(&mut self.collapses, baseline.collapses, slack);
        ensure_pool(&mut self.last_baselines, baseline.last_baselines, slack);
        ensure(&mut self.measures, baseline.measures, slack);
        // The next era's compaction copies at most the pool it compacts.
        let spare = self.measures.capacity();
        if self.spare_measures.capacity() > 2 * spare {
            self.spare_measures.shrink_to(spare);
        }
        let _ = self.spare_measures.try_reserve(spare);
    }
}

/// The cache key of optional lengths: equal doubles give equal keys, as C# record equality does (0 and -0 too).
fn key<const N: usize>(values: [Option<f64>; N]) -> ([u64; N], u8) {
    let mut bits = [0u64; N];
    let mut present = 0u8;
    for (index, value) in values.into_iter().enumerate() {
        if let Some(value) = value {
            present |= 1 << index;
            bits[index] = if value == 0.0 { 0 } else { value.to_bits() };
        }
    }
    (bits, present)
}

/// A size's bits in a key and, in the same, another's. (The first are mixed, so that two sizes that change places make another key; any
/// two others meet one time in 2^64.)
fn beside(bits: u64, other: Option<f64>) -> u64 {
    bits.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(32) ^ other.map_or(u64::MAX, |other| if other == 0.0 { 0 } else { other.to_bits() })
}

/// A size-contained axis's content size (CSS Contain 2 §3.2): its `contain-intrinsic-size` there, else 0; `None` for
/// an axis not contained.
fn contained(style: &Style, row: bool) -> Option<f64> {
    let bit = if row {
        contain::INLINE_SIZE
    } else {
        contain::BLOCK_SIZE
    };
    (style.contain & bit != 0).then(|| {
        match if row {
            style.contain_intrinsic_width
        } else {
            style.contain_intrinsic_height
        } {
            Length::Points(value) => crate::flex::style::layout_unit(value.max(0.0)),
            _ => 0.0,
        }
    })
}

/// A node's style as the pass reads it: the source's own, or a copy in another frame's terms (`frame.rs`) or of a
/// base-size variant's, boxed. A `Cow<Style>` held a whole `Style` in each frame of the layout's recursion
/// (`compute_core`, `block`): some 7.8 KB a level, and the 128 levels the core accepts ran a 1 MiB stack out. The
/// boxes are kept for the next copy once given back (`SPARE_STYLES`), so a warm layout still allocates nothing.
pub(crate) enum StyleView<'s> {
    Borrowed(&'s Style),
    /// Always `Some` but while it is given back.
    Owned(Option<Box<Style>>),
}

thread_local! {
    /// The boxes of the copies given back, for the next ones: as many as were alive at once, one per level at most.
    static SPARE_STYLES: std::cell::RefCell<Vec<Box<Style>>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl StyleView<'_> {
    fn owned(style: Style) -> Self {
        let spare = SPARE_STYLES.with(|spare| spare.borrow_mut().pop());
        StyleView::Owned(Some(match spare {
            Some(mut boxed) => {
                *boxed = style;
                boxed
            }
            None => Box::new(style),
        }))
    }

    /// The style made a copy of its own, to be changed (as `Cow::to_mut`).
    fn to_mut(&mut self) -> &mut Style {
        if let StyleView::Borrowed(style) = *self {
            *self = StyleView::owned(*style);
        }
        match self {
            StyleView::Owned(Some(style)) => style,
            _ => unreachable!("made a copy above"),
        }
    }

    /// The style as a value of its own (as `Cow::into_owned`).
    fn into_owned(self) -> Style {
        *self
    }
}

impl std::ops::Deref for StyleView<'_> {
    type Target = Style;

    fn deref(&self) -> &Style {
        match self {
            StyleView::Borrowed(style) => style,
            StyleView::Owned(Some(style)) => style,
            StyleView::Owned(None) => unreachable!("given back"),
        }
    }
}

impl Drop for StyleView<'_> {
    fn drop(&mut self) {
        if let StyleView::Owned(boxed) = self
            && let Some(boxed) = boxed.take()
        {
            // (A thread ending gives its spares back with it; past that, the box is freed as it would be.)
            let _ = SPARE_STYLES.try_with(|spare| spare.borrow_mut().push(boxed));
        }
    }
}

/// A source node's style in `frame`'s terms (`frame.rs`); as it is in a document of one writing mode.
fn view<'s, S: LayoutSource>(
    source: &'s S,
    node: u32,
    uniform: bool,
    frame: frame::Frame,
) -> StyleView<'s> {
    let style = source.style(node);
    if uniform {
        return StyleView::Borrowed(style);
    }
    let root = source.writing_root(node);
    if !root && frame == frame::Frame::HORIZONTAL {
        StyleView::Borrowed(style)
    } else {
        StyleView::owned(frame::logical(style, frame, root))
    }
}

/// A left-to-right sum starting at +0, as `Enumerable.Sum` does.
fn total(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(0.0, |sum, value| sum + value)
}

/// The physical axes, across and down, along which a box's content starts at the far end: a flex container scrolls
/// to what overflows the start of a reversed axis too (Chromium). Any other box: neither.
fn flex_reversed_axes(style: &Style) -> (bool, bool) {
    if style.display != Display::Flex {
        return (false, false);
    }
    let wrap_reverse = style.wrap.is_reverse();
    match style.direction {
        FlexDirection::Row => (false, wrap_reverse),
        FlexDirection::RowReverse => (true, wrap_reverse),
        FlexDirection::Column => (wrap_reverse, false),
        FlexDirection::ColumnReverse => (wrap_reverse, true),
    }
}

/// Whether the box's content goes on to the left, and up, of where it starts: the sides its overflow is scrolled to
/// (CSS Overflow 3 §2.2; Chromium 152, probed: an axis scrolls to one side only, `direction: rtl` and `row-reverse` to
/// the left, both together to the right, `vertical-rl` to the left, `column-reverse` and `wrap-reverse` up).
pub(crate) fn scrolls_back(style: &Style) -> (bool, bool) {
    let frame = frame::Frame::of(style);
    let (flex_inline, flex_block) = flex_reversed_axes(style);
    swapped_if(frame.is_vertical(), (frame.inline_reversed() != flex_inline, frame.block_reversed() != flex_block))
}

/// A width and height (or anything paired so), the other way round when `swap`.
fn swapped_if<T>(swap: bool, (first, second): (T, T)) -> (T, T) {
    if swap { (second, first) } else { (first, second) }
}

/// A record's flags with its scrollbars' axes swapped, for a frame whose block axis crosses the one it was laid out
/// in.
fn swapped_bars(flags: u8) -> u8 {
    let mut swapped = flags & !(VERTICAL_BAR | HORIZONTAL_BAR);
    if flags & VERTICAL_BAR != 0 {
        swapped |= HORIZONTAL_BAR;
    }
    if flags & HORIZONTAL_BAR != 0 {
        swapped |= VERTICAL_BAR;
    }
    swapped
}

/// Whether a margin may be below zero.
fn may_rise(margin: Length) -> bool {
    !matches!(margin, Length::Auto) && !matches!(margin, Length::Points(value) | Length::Percent(value) if value >= 0.0)
}

/// Whether the blocks below the floats of their context are laid out among them too, and compared (`assert_below_floats`): in the
/// tests that ask it, in all with `LILY_TEST_TWICE=1`.
#[cfg(test)]
pub(crate) fn test_twice() -> bool {
    static ALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    TWICE.get() || *ALL.get_or_init(|| std::env::var_os("LILY_TEST_TWICE").is_some())
}

#[cfg(test)]
thread_local! {
    pub(crate) static TWICE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many sizes of contents and layouts were found, and not taken from those kept.
    pub(crate) static FOUND: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Pass<'s, 'w, 'm, S: LayoutSource> {
    /// No block is taken for one below its floats (`assert_below_floats`).
    #[cfg(test)]
    among_floats: bool,
    source: &'s S,
    ws: &'w mut Workspace,
    measurer: Option<&'m mut dyn ContentMeasurer>,
    /// The layout root: it contains every absolute box that has no positioned ancestor.
    root: u32,
    /// The content size of the last measured leaf (an `overflow: auto` leaf compares it with its content box to
    /// know whether it needs scrollbars).
    content: (f64, f64),
    /// The block formatting context of the block container being laid out, and the one a block child in its flow is
    /// about to lay its floats out in (`float.rs`).
    floats: FloatSpace,
    shared: Option<(u32, FloatSpace, Option<float::Above>)>,
    /// The child about to be laid out whose first or last line its container's `text-box-trim` trims, and which
    /// ([`text_box::BOTH`]'s bits).
    trims: (u32, u8),
    /// The child about to be laid out, and the room under the last line of the block before it (`LineRoom::under`).
    under_room: (u32, f64),
    /// `LayoutSource::annotated`.
    annotated: bool,
    /// The same of the blocks in the inline boxes of the run being laid out: the one on its first line and the one on its
    /// last ([`NONE`]: it is not trimmed, or not a block's).
    line_trims: [u32; 2],
    /// The columns being shared out trim their lines (`Pass::trim_costs`).
    trims_columns: bool,
    /// What the line that ends the line clamp being laid out (`clamp`) depends on.
    clamp_end: inline_run::ClampEnd,
    /// The box whose run being laid out has its last line trimmed.
    ends_trimmed: u32,
    /// Where the blocks of the run being laid out start in `Workspace::clamped_blocks`.
    clamp_run: usize,
    /// The frame (writing mode and direction) of the box being laid out: styles are read in its terms (`frame.rs`).
    frame: frame::Frame,
    /// No node has a writing mode of its own: styles are read as they are.
    uniform: bool,
    /// The page's block in the root element's terms, while an anchored box of it is laid out (`anchor::PageBlock`).
    page: Option<anchor::PageBlock>,
    /// The available size the pass was given (physical): an orthogonal box's room where its containing block gives
    /// none.
    viewport: (Option<f64>, Option<f64>),
    /// The layout root's content box less its scrollbars (physical), once it is being laid out: the initial
    /// containing block, an orthogonal box's room where neither its containing block nor `viewport` gives one.
    icb: (Option<f64>, Option<f64>),
    /// How many layouts so far read the fallback room (an orthogonal box's, or a cached one's that did).
    fallbacks: u32,
    /// `fallbacks` when the intrinsic size being found was begun: another since, and it read that room.
    sized_from: u32,
    /// The run just prepared holds annotations, ruby columns' or emphasis marks (`inline_run`).
    annotated_run: bool,
    /// Whether an inline box of the run last prepared has its edges on each of its lines.
    cloned_run: bool,
    /// Whether an inline box of the run last prepared holds a block.
    split_run: bool,
    /// How the blocks in the inline boxes of the run being laid out are laid out.
    run_flow: float::RunFlow,
    /// How many of their anonymous blocks this layout is in, and whether one is being laid out again.
    wrapping: (usize, bool),
    /// Whether the box being laid out is a block in an inline box only measured, before it is laid out among the floats of its
    /// container, and whether what it holds was not laid out as it will be then: the blocks in its own inline boxes are not
    /// laid out among floats, nor those that avoid floats at all, so that a level of them costs what is in it.
    measuring_blocks: (bool, bool),
    /// How many blocks found room for their first line's annotations in the margins above them, which a layout's key
    /// does not hold: neither they nor the blocks around them are kept, up to their formatting context.
    rooms_above: u32,
    /// The orthogonal box being laid out in its own frame and the size its own percentage margins and padding resolve
    /// against: its containing block's inline size, in the containing block's writing mode (`across`).
    basis: Option<(u32, Option<f64>)>,
    /// The lines a line-clamping box (`-webkit-line-clamp`) still lets its formatting context have: 0 once the last
    /// one is laid out, none outside such a box or in a formatting context of another.
    clamp: Option<u32>,
    /// The box whose content height a keyword minimum or maximum height is measuring: its own limits wait.
    measuring: u32,
    /// The table cell laid out without a height its children's percentages could be of, whose scrolled children of a
    /// percentage height ask nothing of its row (`Pass::restricts`).
    restricted: u32,
    /// The flex item being laid out at its flexed main size: a size its ratio's transferred limits leave alone (none
    /// once a nested flex container laid its own out, by then past the check).
    flexed: u32,
    /// The box being laid out whose `stretch` sizes, minimums and maximums fill another room than its containing
    /// block's, and that room for its border box, as a width and as a height: a flex item's line, an absolute box's
    /// containing block from its static position (none once the box read it).
    room: (u32, Option<f64>, Option<f64>),
    /// How many tables are measuring their cells' min- and max-content widths: an `overflow: auto` box's scrollbar
    /// does not count in them (Edge 158, WPT css-overflow `table-max-content-with-scrollable-descendant`).
    cells: u32,
    /// How many multi-column containers are laying their children out around the box being laid out: inside one,
    /// a block whose content is one run keeps its line boxes, which the columns break between (multicol step 2b).
    columns_depth: u32,
    /// The writing mode of the innermost of them, whose block direction they break boxes in (`horizontal-tb`
    /// outside any): a box in another one stays whole (`multicol::splits_by_style`).
    columns_mode: WritingMode,
    /// How many multi-column containers around the box being laid out are in their first layout of two, which the
    /// containers nested in them do not lay out again (`multicol::Band`: each level of nesting is laid out once more
    /// than the one around it, not twice as often); and whether one of those nested ones would have.
    band_tentative: u32,
    band_deferred: bool,
    /// The stamp of the layout of the innermost container around that nests multi-column ones, new for each of its
    /// layouts (0 outside any): the boxes in it that hold one are laid out for that layout, once for each key, as its
    /// nested ones may go on in rows in it the second time and not the first (`multicol::Band`, `LayoutEntry::band`).
    band_stamp: u32,
    /// The multi-column container whose columns are collecting their pieces, and whether the containers nested in
    /// them are yet to be cut where they reach a column's end (`multicol::Band`).
    banding: Option<(u32, bool)>,
    /// Whether the spanners among the children of the multi-column container collecting its pieces are pieces too, as
    /// blocks' are: its rows go on in the columns around it (`multicol::SegmentBand`).
    span_pieces: bool,
    /// The width a spanner (`column-span: all`) among the children of the box being laid out takes: its multi-column
    /// container's content box's, while every box from there down lets spanners through
    /// (`multicol::carries_spanners`); `None` elsewhere.
    span_width: Option<f64>,
    /// The fragmentation by break tokens (`fragment.rs`, lot 0): the column the box being laid out is fragmented in,
    /// where it resumes (an index in `fragment_tokens`), and what the last fragmented box told its parent. Fields,
    /// saved and put back around a child's layout, not arguments of `compute`, whose recursion runs on a 1 MiB stack.
    /// Always `None` in this lot: every layout is the one before it.
    fragmentainer: Option<fragment::Fragmentainer>,
    resume: Option<u32>,
    break_info: fragment::BreakInfo,
    /// The break tokens of the pass, chained by index (`BreakToken::inner`); empty in this lot.
    fragment_tokens: Vec<fragment::BreakToken>,
    /// The first and last baselines, in its own writing mode (from its border box's block start; NaN for none), of
    /// the last box `across` turned into another one: a grid aligns such an item on them (`grid.rs`).
    turned: [f64; 2],
    /// The content-box height a block that fills its room (`margin_trim::FILLS`, the html element of a quirks-mode
    /// document) gives its children while they are laid out, its own height being auto: the room its body fills.
    filled: Option<f64>,
}

impl<'s, S: LayoutSource> Pass<'s, '_, '_, S> {
    fn source_of(&self, node: u32) -> u32 {
        self.ws.source_of(node)
    }

    /// The run of its source's children a pass node holds (an anonymous table cell's: its first and how many), when
    /// it does not hold them all.
    fn variant_run(&self, node: u32) -> Option<(u32, u32)> {
        if node & VARIANT == 0 {
            return None;
        }
        let run = self.ws.variants[(node & !VARIANT) as usize].run;
        (run != NO_RUN).then_some(run)
    }

    /// The style of a pass node in the frame being laid out: borrowed from the source, or a copy of a base-size
    /// variant's, or a copy in the frame's terms (`frame.rs`).
    fn style(&self, node: u32) -> StyleView<'s> {
        // (The height a box's content gives it, which its keyword limits are of, is within no maximum: a minimum wins over
        // one. Edge 159, probed: `min-height: max-content; max-height: 5px` around two lines is their height.)
        if node == self.measuring && node != NONE {
            let style = self.style_as_given(node);
            return StyleView::owned(Style { max_height: Length::Auto, ..*style });
        }
        self.style_as_given(node)
    }

    fn style_as_given(&self, node: u32) -> StyleView<'s> {
        if node & VARIANT == 0 {
            view(self.source, node, self.uniform, self.frame)
        } else {
            let variant = &self.ws.variants[(node & !VARIANT) as usize];
            StyleView::owned(frame::relogical(&variant.style, variant.frame, self.frame))
        }
    }

    /// What a node's own percentage margins and padding resolve against: its containing block's width, but for an
    /// orthogonal box laid out in its own frame (`across`).
    fn edge_basis(&self, node: u32, cb_width: Option<f64>) -> Option<f64> {
        match self.basis {
            Some((root, basis)) if root == node => basis,
            _ => cb_width,
        }
    }

    /// The frame a node lays its content out in: an inline box's is its container's, whose lines hold it.
    fn frame_of(&self, node: u32) -> frame::Frame {
        let mut node = self.source_of(node);
        while on_lines(self.source.style(node))
            && let Some(parent) = self.source.parent(node)
        {
            node = parent;
        }
        frame::Frame::of(self.source.style(node))
    }

    /// Whether a child's block size is along this frame's inline axis (`frame.rs`).
    fn orthogonal(&self, child: u32) -> bool {
        !self.uniform && self.frame_of(child).is_vertical() != self.frame.is_vertical()
    }

    /// A box whose writing mode is not the frame's (CSS Writing Modes 3 §3.1, §7.3): laid out in its own as the root
    /// of a formatting context, its sizes and constraints turned across, its record turned back into the frame's.
    #[allow(clippy::too_many_arguments)]
    fn across(
        &mut self,
        node: u32,
        depth: usize,
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        (forced_width, forced_height): (Option<f64>, Option<f64>),
        (limit_width, limit_height): (Option<f64>, Option<f64>),
        collapse: bool,
        indefinite_height: bool,
    ) -> Result<u32, PassError> {
        let outer = self.frame;
        let inner = self.frame_of(node);
        let swap = outer.is_vertical() != inner.is_vertical();
        // Another direction only: the block axis and its margins and baselines are the parent's.
        let same_block = outer.mode == inner.mode;
        let saved = self.basis;
        if swap {
            self.basis = Some((node, cb_width));
        }
        let (mut cb_width, cb_height) = swapped_if(swap, (cb_width, cb_height));
        let (forced_width, forced_height) = swapped_if(swap, (forced_width, forced_height));
        let (mut limit_width, limit_height) = swapped_if(swap, (limit_width, limit_height));
        self.frame = inner;
        // An orthogonal box's available inline size is its containing block's block size, else a fallback, the
        // initial containing block's (CSS Writing Modes 3 §7.3.1): its percentage inline sizes resolve against it
        // and its auto inline size fits its content within it less its own margins. Chromium 158:
        // `constraint_space_builder.h` (`AdjustInlineSizeIfNeeded`: the fallback is taken when the available inline
        // size is indefinite, and is the percentage resolution size too), `length_utils.cc`
        // (`ComputeInlineSizeForFragment`: fit-content within the available size less the margins).
        let mut fallback = false;
        if swap && cb_width.is_none() {
            cb_width = self.fallback_room(node, inner);
            fallback = cb_width.is_some();
        }
        if swap
            && forced_width.is_none()
            && limit_width.is_none()
            && let Some(room) = cb_width
        {
            let margin = self.style(node).margin.resolve(self.edge_basis(node, cb_width));
            limit_width = Some((room - margin.horizontal()).max(0.0));
        }
        let result = self.compute(
            node,
            depth,
            cb_width,
            cb_height,
            forced_width,
            forced_height,
            limit_width,
            limit_height,
            collapse && same_block,
            indefinite_height && !swap,
        );
        self.frame = outer;
        self.basis = saved;
        if fallback {
            self.fallbacks = self.fallbacks.wrapping_add(1);
        }
        self.turned_record(result?, inner, outer)
    }

    /// A box laid out in the terms of `inner` as a record in those of `outer`.
    fn turned_record(&mut self, laid: u32, inner: frame::Frame, outer: frame::Frame) -> Result<u32, PassError> {
        let swap = outer.is_vertical() != inner.is_vertical();
        let same_block = outer.mode == inner.mode;
        let record = self.ws.records[laid as usize];
        let (width, height) = swapped_if(swap, (record.width, record.height));
        if same_block {
            let turned = self.push_record(BoxRecord {
                x: 0.0,
                y: 0.0,
                padding: frame::reframe(record.padding, inner, outer),
                margins: frame::reframe(record.margins, inner, outer),
                ..record
            })?;
            if self.annotated {
                let room = self.ws.line_room(laid);
                if room.moved != 0.0 || room.under > 0.0 {
                    push(&mut self.ws.line_rooms, LineRoom { record: turned, ..room })?;
                }
            }
            return Ok(turned);
        }
        self.turned = [
            record.baseline,
            self.ws.last_baseline(&record).unwrap_or(f64::NAN),
        ];
        // Not `THROUGH` either: the box is the root of a formatting context.
        let flags = if swap { swapped_bars(record.flags) } else { record.flags } & !THROUGH;
        self.push_record(BoxRecord {
            x: 0.0,
            y: 0.0,
            width,
            height,
            padding: frame::reframe(record.padding, inner, outer),
            margins: frame::reframe(record.margins, inner, outer),
            // In the frame's block axis it has none of its own (the frame synthesizes one from its box).
            baseline: f64::NAN,
            last: NONE,
            collapse: NONE,
            flags,
            ..record
        })
    }

    /// The available inline size of an orthogonal box whose containing block's block size is indefinite: the initial
    /// containing block's size along that axis, within the fixed block size, maximum and minimum of the box's parent
    /// (its content box). Chromium 158: `space_utils.cc` (`SetOrthogonalFallbackInlineSize`).
    fn fallback_room(&self, node: u32, inner: frame::Frame) -> Option<f64> {
        let vertical = inner.is_vertical();
        let icb = if vertical { self.icb.1 } else { self.icb.0 }?;
        let Some(parent) = self.source.parent(self.source_of(node)) else {
            return Some(icb);
        };
        // The parent's block axis is the box's inline axis: the physical vertical one for a vertical box.
        let style = self.source.style(parent);
        let (size, maximum, minimum, border, start, end) = if vertical {
            (
                style.height,
                style.max_height,
                style.min_height,
                style.border.vertical(),
                style.padding.top,
                style.padding.bottom,
            )
        } else {
            (
                style.width,
                style.max_width,
                style.min_width,
                style.border.horizontal(),
                style.padding.left,
                style.padding.right,
            )
        };
        let mut room = INFINITY;
        if let Length::Points(size) = size {
            room = size;
        }
        if let Length::Points(maximum) = maximum {
            room = room.min(maximum);
        }
        if let Length::Points(minimum) = minimum {
            room = room.max(minimum);
        }
        if style.box_sizing == BoxSizing::BorderBox {
            // Percentage padding cannot be resolved here: the initial containing block's size alone.
            let (Length::Points(start), Length::Points(end)) = (start, end) else {
                return Some(icb);
            };
            room = (room - border - start - end).max(0.0);
        }
        Some(icb.min(room))
    }

    fn is_measured(&self, node: u32) -> bool {
        self.source.is_measured(self.source_of(node))
    }

    /// A child's own style, the source's or a variant's (an anonymous table among a block's children), for what does
    /// not depend on the frame: its display, position, float and inline level.
    pub(super) fn own_style(&self, node: u32) -> &Style {
        if node & VARIANT == 0 {
            self.source.style(node)
        } else {
            &self.ws.variants[(node & !VARIANT) as usize].style
        }
    }

    fn in_flow(&self, node: u32) -> bool {
        let style = self.own_style(node);
        !style.position.out_of_flow() && style.display != Display::None
    }

    fn fail(&self, node: u32, error: FlexError) -> PassError {
        PassError {
            error,
            node: Some(self.source_of(node)),
        }
    }

    fn heads(&self, node: u32) -> Heads {
        if node & VARIANT == 0 {
            self.ws.sources[node as usize].heads
        } else {
            self.ws.variants[(node & !VARIANT) as usize].heads
        }
    }

    fn heads_mut(&mut self, node: u32) -> &mut Heads {
        if node & VARIANT == 0 {
            &mut self.ws.sources[node as usize].heads
        } else {
            &mut self.ws.variants[(node & !VARIANT) as usize].heads
        }
    }

    /// Push `node`'s children on the children stack; returns where they start and how many there are.
    fn push_children(&mut self, node: u32) -> Result<(usize, usize), PassError> {
        let base = self.ws.children.len();
        let source = self.source;
        // An anonymous cell of a run of children: those only.
        let (mut child, mut left) = match self.variant_run(node) {
            Some((first, count)) => (Some(first), count as usize),
            None => (source.first_child(self.source_of(node)), usize::MAX),
        };
        let mut budget = source.capacity();
        while let Some(index) = child {
            if left == 0 {
                break;
            }
            left -= 1;
            if budget == 0 {
                return Err(self.fail(node, FlexError::InvalidTree));
            }
            budget -= 1;
            push(&mut self.ws.children, index)?;
            child = source.next_sibling(index);
        }
        // A block of table parts no table holds: one anonymous table holds them, its only child (CSS 2.1 §17.2.1).
        let count = self.ws.children.len() - base;
        if count > 0
            && !self.is_table_wrapper(node)
            && self.wraps_table_parts(self.source_of(node), base, count)
        {
            let wrapper = self.table_wrapper(self.source_of(node))?;
            self.ws.children.truncate(base);
            push(&mut self.ws.children, wrapper)?;
        }
        Ok((base, self.ws.children.len() - base))
    }

    /// The end of the run of inline-level children that starts at `index`: the inline-level ones after it, with
    /// the out-of-flow ones between them.
    fn run_end(&self, base: usize, index: usize, count: usize) -> usize {
        let mut end = index + 1;
        let mut last = index + 1;
        while end < count {
            let child = self.ws.children[base + end];
            if self.inline_level(child) || self.floating(child) {
                end += 1;
                last = end;
            } else if !self.in_flow(child) {
                end += 1;
                // An absolute box after the run's last content is still on its last line: an inline-level one's static
                // position is the end of that line's content, not the start of a line after it (Chromium:
                // `inline/inline_layout_algorithm.cc`, `PlaceOutOfFlowObjects`, an inline-level one stays at its
                // inline offset on the line; Edge 158, WPT css-writing-modes `abs-pos-non-replaced-vlr-003`); a
                // block-level one's is below it, aligned in as much as that line's height.
                let style = self.own_style(child);
                if style.position.out_of_flow() && style.display != Display::None || self.first_line_node(child) {
                    last = end;
                }
            } else {
                break;
            }
        }
        last
    }

    fn note_computed(&mut self, node: u32) {
        let source = self.source_of(node) as usize;
        if self.ws.computed_stamp[source] != self.ws.pass {
            self.ws.computed_stamp[source] = self.ws.pass;
            // Bookkeeping only: an entry lost to an allocation failure cannot change a layout.
            let _ = push(&mut self.ws.computed, source as u32);
        }
    }

    fn push_record(&mut self, record: BoxRecord) -> Result<u32, PassError> {
        let index = self.ws.records.len();
        if index >= NONE as usize - 1 {
            return Err(allocation_failed());
        }
        self.ws.records.push(record)?;
        Ok(index as u32)
    }

    /// A new box whose children are the records `results[base..base + count]`.
    fn new_box(
        &mut self,
        node: u32,
        size: Size,
        padding: Edges,
        margins: Edges,
        base: usize,
        count: usize,
    ) -> Result<u32, PassError> {
        self.with_children(
            BoxRecord {
                node,
                children: 0,
                child_count: 0,
                x: 0.0,
                y: 0.0,
                width: size.width,
                height: size.height,
                padding,
                margins,
                baseline: f64::NAN,
                last: NONE,
                collapse: NONE,
                flags: 0,
                columns: 0,
                marks: 0,
            },
            base,
            count,
        )
    }

    /// A new record like `template` whose children are the records `results[base..base + count]`; it is
    /// [`ESCAPING`] when one of them is pending or escaping.
    fn with_children(
        &mut self,
        template: BoxRecord,
        base: usize,
        count: usize,
    ) -> Result<u32, PassError> {
        let start = self.ws.record_children.len();
        if start + count >= NONE as usize {
            return Err(allocation_failed());
        }
        let mut escaping = false;
        for index in base..base + count {
            let child = self.ws.results[index];
            escaping |= self.ws.records[child as usize].flags & (PENDING | ESCAPING) != 0;
            push(&mut self.ws.record_children, child)?;
        }
        self.push_record(BoxRecord {
            children: start as u32,
            child_count: count as u32,
            flags: (template.flags & (THROUGH | VERTICAL_BAR | HORIZONTAL_BAR))
                | if escaping { ESCAPING } else { 0 },
            ..template
        })
    }

    /// A record's margin sets, as its block parent reads them.
    fn collapse_of(&self, record: &BoxRecord) -> Collapse {
        if record.collapse == NONE {
            Collapse {
                through: record.flags & THROUGH != 0,
                ..Collapse::default()
            }
        } else {
            self.ws.collapses[record.collapse as usize]
        }
    }

    /// A block-end `margin-trim` below the trimming container's children. `placed` is the last child of the
    /// container that does not collapse through: when its bottom margin adjoins its last child's, the boxes that
    /// collapse through after its own last one that does not had their margins trimmed too, and sit where that
    /// one ends; and so on down the last boxes. As Chromium 158 (`block_layout_algorithm.cc`: `FinishInflow` aborts
    /// with `kMarginTrimEndDidNotApply` when a child told `ShouldForceMarginTrimEnd` ends with a margin strut, and
    /// `RelayoutForMarginTrimEnd` lays it out again dropping every margin after `pending_margin_end_trim_child_`,
    /// which is told the same in `CreateConstraintSpaceForChild`); here the sizes are already those of that second
    /// layout (the margins were outside every box), so only those boxes move. One path down the tree: each level
    /// reads its children once, and a box that trims its own end has done its part.
    fn trim_nested_end(&mut self, mut placed: u32) {
        for _ in 0..MAX_FLEX_DEPTH {
            let record = self.ws.records[placed as usize];
            if !self.collapse_of(&record).adjoins_end {
                return;
            }
            let style = self.style(record.node);
            if style.margin_trim & margin_trim::BLOCK_END != 0 {
                return;
            }
            let inner_width =
                (record.width - record.padding.horizontal() - style.border.horizontal()).max(0.0);
            let shift_of = |pass: &Self, node: u32| {
                pass.style(node)
                    .relative_offset(Some(inner_width), None)
                    .1
            };
            let (start, count) = (record.children as usize, record.child_count as usize);
            let Some((at, last)) = self.last_block_with_end(start, count) else {
                return;
            };
            let last_record = self.ws.records[last as usize];
            let end = last_record.y - shift_of(self, last_record.node) + last_record.height;
            for index in at + 1..count {
                let child = self.ws.record_children[start + index];
                let node = self.ws.records[child as usize].node;
                if !self.in_flow(node) || self.floating(node) {
                    continue;
                }
                // The placed copy was made by the box's own layout, for this place in the tree.
                self.ws.records[child as usize].y = end + shift_of(self, node);
            }
            placed = last;
        }
    }

    /// The last in-flow child of a placed record that margins do not collapse through, with its index among the
    /// record's children: none when there is none, or when an inline-level child comes after it (the end is a line).
    fn last_block_with_end(&self, start: usize, count: usize) -> Option<(usize, u32)> {
        for index in (0..count).rev() {
            let child = self.ws.record_children[start + index];
            let child_record = self.ws.records[child as usize];
            if !self.in_flow(child_record.node) || self.floating(child_record.node) {
                continue;
            }
            if self.inline_level(child_record.node) {
                return None;
            }
            if !self.collapse_of(&child_record).through {
                return Some((index, child));
            }
        }
        None
    }

    /// Whether an indefinite height changes a box's layout (§9.8): its gaps, or a child's height, height limit,
    /// basis or vertical inset, is a percentage. A box that reads none lays out the same, and keeps one cache entry.
    fn reads_percent_height(&mut self, node: u32) -> bool {
        let slot = self.source_of(node) as usize;
        match self.ws.sources[slot].percent_height {
            1 => return false,
            2 => return true,
            _ => {}
        }
        let percent = |length: Length| length.has_percent();
        let source = self.source;
        let style = self.style(slot as u32);
        let mut reads = percent(style.row_gap) || percent(style.column_gap);
        // (What an anonymous block holds reads the height it is given: `Style::anonymous`.)
        let mut anonymous = None;
        let mut child = source.first_child(slot as u32);
        while let (false, Some(index)) = (reads, child) {
            let child_style = self.style(index);
            // (`stretch` fills it, as 100 % does.)
            reads = reads_room(&child_style, false)
                || percent(child_style.height)
                || percent(child_style.min_height)
                || percent(child_style.max_height)
                || percent(child_style.basis)
                || percent(child_style.inset.top)
                || percent(child_style.inset.bottom);
            // (A block of a quirks-mode document gives what it holds the height it is given too.)
            reads |= child_style.margin_trim & margin_trim::PASSES != 0;
            if child_style.anonymous {
                anonymous = Some(index);
            }
            child = source.next_sibling(index);
        }
        // (One at most in a box, its only child, and none in another: no deeper than this.)
        if let (false, Some(inner)) = (reads, anonymous) {
            reads = self.reads_percent_height(inner);
        }
        self.ws.sources[slot].percent_height = if reads { 2 } else { 1 };
        reads
    }

    /// Whether an item of `node`, a row, asks for a share of its width: a percentage basis, width, limit, margin or
    /// padding; or contributes another width to it than its hypothetical one, as `flex_contribution` tells: a basis of its
    /// own (not its width's) in an item that grows or shrinks, or a content keyword as one beside a width (Edge 159,
    /// probed: a floated row around `flex: 1 1 200px` with 100 of content is 100 wide, not 200; WPT css-flexbox
    /// `flex-basis-min-content-dynamic-001`).
    fn items_share_width(&self, node: u32) -> bool {
        let source = self.source;
        let mut child = source.first_child(self.source_of(node));
        while let Some(index) = child {
            let style = self.style(index);
            let sides = [style.margin.left, style.margin.right, style.padding.left, style.padding.right];
            let shares = [style.basis, style.width, style.min_width, style.max_width].into_iter().chain(sides).any(Length::has_percent);
            let own_basis = match style.basis {
                Length::Points(_) => style.grow != 0.0 || style.shrink != 0.0,
                basis => basis.is_keyword() && !style.width.is_auto(),
            };
            if self.in_flow(index) && (shares || own_basis) {
                return true;
            }
            child = source.next_sibling(index);
        }
        false
    }

    /// Whether the block formatting context that `node`, a block container, would be the root of holds floats: its
    /// height is then its layout's, not a sum of its children's (a float goes beside them, and can end below them).
    fn holds_floats(&mut self, node: u32, depth: usize) -> bool {
        let slot = self.source_of(node) as usize;
        match self.ws.sources[slot].floats & 3 {
            1 => return false,
            2 => return true,
            _ => {}
        }
        let source = self.source;
        let mut holds = false;
        let mut child = source.first_child(slot as u32);
        while let (false, Some(index)) = (holds, child) {
            holds = self.floating(index)
                || (depth < MAX_FLEX_DEPTH
                    && self.in_flow(index)
                    && self.own_style(index).display.is_block()
                    && (self.inline_box(index) || !(self.inline_level(index) || self.avoids_floats(index)))
                    && self.holds_floats(index, depth + 1));
            child = source.next_sibling(index);
        }
        let known = &mut self.ws.sources[slot].floats;
        *known = *known & !3 | if holds { 2 } else { 1 };
        holds
    }

    /// Whether something in `node`'s flow may be above where the box before it ends, or above its own top: a margin below zero
    /// takes it there, and a line its `text-box-trim` shortens. (Of the boxes that `holds_floats` looks at, and kept with it.)
    fn rises(&mut self, node: u32, depth: usize) -> bool {
        let slot = self.source_of(node) as usize;
        match self.ws.sources[slot].floats >> 2 {
            1 => return false,
            2 => return true,
            _ => {}
        }
        let source = self.source;
        let mut rises = self.own_style(slot as u32).text_box != 0;
        let mut child = source.first_child(slot as u32);
        while let (false, Some(index)) = (rises, child) {
            if self.in_flow(index) {
                let style = self.own_style(index);
                rises = may_rise(style.margin.top) || may_rise(style.margin.bottom) || style.text_box != 0 || style.initial_letter.is_some();
                let shares = style.display.is_block() && (self.inline_box(index) || !(self.inline_level(index) || self.avoids_floats(index)));
                rises = rises || shares && (depth >= MAX_FLEX_DEPTH || self.rises(index, depth + 1));
            }
            child = source.next_sibling(index);
        }
        let known = &mut self.ws.sources[slot].floats;
        *known = *known & 3 | if rises { 8 } else { 4 };
        rises
    }

    /// Whether a block about to be laid out in `space` is wholly below the floats of its context, and lays none out there: each
    /// has ended where it starts at the highest, and nothing in it goes back up. (One float at the top of a long page had every
    /// block after it laid out again at each change of a height, its lines broken anew.)
    #[inline(never)]
    fn below_floats(&mut self, node: u32, space: FloatSpace, above: Option<float::Above>) -> bool {
        #[cfg(test)]
        if self.among_floats {
            return false;
        }
        if self.annotated || !self.uniform || self.columns_depth > 0 || self.banding.is_some() || self.page.is_some() || self.trims.0 == node {
            return false;
        }
        let highest = match above {
            // (A float among the margins above it: what clears it is another matter, `HasClearancePastAdjoiningFloats`.)
            Some(above) if above.floats < self.ws.exclusions.len() => return false,
            Some(above) => space.y.min(above.edge + above.margins.resolve()),
            None if may_rise(self.own_style(node).margin.top) => return false,
            None => space.y,
        };
        self.ws.exclusions.from(space.base).ended(highest) && !self.holds_floats(node, 0) && !self.rises(node, 0)
    }

    /// Such a block laid out among the floats it is given is the same, box for box.
    #[cfg(test)]
    fn assert_below_floats(
        &mut self,
        (node, depth): (u32, usize),
        [cb, forced, limit]: [(Option<f64>, Option<f64>); 3],
        (collapse, indefinite): (bool, bool),
        hidden: FloatSpace,
    ) -> Result<(), PassError> {
        if self.clamp.is_some() || self.room.0 == node || self.measuring_blocks.0 || !test_twice() {
            return Ok(());
        }
        let (given, kept) = (self.shared, (self.measuring_blocks, self.fallbacks, self.rooms_above));
        let other = given.map(|(shared, _, above)| (shared, hidden, above.map(|above| float::Above { floats: hidden.base, ..above })));
        self.among_floats = true;
        let mut laid = [NONE; 2];
        for (at, shared) in [given, other].into_iter().enumerate() {
            self.shared = shared;
            laid[at] = self.compute(node, depth, cb.0, cb.1, forced.0, forced.1, limit.0, limit.1, collapse, indefinite)?;
        }
        self.among_floats = false;
        self.assert_laid_alike(laid[0], laid[1]);
        (self.measuring_blocks, self.fallbacks, self.rooms_above) = kept;
        self.shared = given;
        Ok(())
    }

    /// Two layouts of a box are the same, box for box.
    #[cfg(test)]
    fn assert_laid_alike(&self, one: u32, other: u32) {
        let (a, b) = (self.ws.records[one as usize], self.ws.records[other as usize]);
        let near = |a: f64, b: f64| a.is_nan() && b.is_nan() || (a - b).abs() < 1e-6;
        let places = |r: &BoxRecord| [r.x, r.y, r.width, r.height, r.baseline, self.ws.last_baseline(r).unwrap_or(f64::NAN)];
        let said = |r: &BoxRecord| (r.node, r.child_count, r.columns, r.marks, r.flags, r.padding, r.margins);
        assert!(std::iter::zip(places(&a), places(&b)).all(|(a, b)| near(a, b)), "laid out two ways: {a:?} {b:?}");
        assert_eq!(said(&a), said(&b), "laid out two ways");
        for index in 0..a.child_count as usize {
            let child = |r: &BoxRecord| self.ws.record_children[r.children as usize + index];
            self.assert_laid_alike(child(&a), child(&b));
        }
    }

    /// Whether `node` is a multi-column container or holds one in the flow that columns around it split, through its
    /// in-flow block-level children: one those columns may lay out again in rows that go on in them (`multicol::Band`).
    fn holds_columns(&mut self, node: u32, depth: usize) -> bool {
        self.columns_held(node, depth) > 1
    }

    /// `holds_columns` as a source keeps it: 1 for none, 2 for one through blocks alone, 3 for some through items of flex rows
    /// or grids only (`multicol::stacks_blocks`).
    fn columns_held(&mut self, node: u32, depth: usize) -> u8 {
        let slot = self.source_of(node);
        let known = self.ws.sources[slot as usize].columns;
        if known > 0 {
            return known;
        }
        let mut held = if self.multicol_of(slot).is_some() { 2 } else { 1 };
        let source = self.source;
        let mut child = source.first_child(slot).filter(|_| depth < MAX_FLEX_DEPTH);
        while let (true, Some(index)) = (held != 2, child) {
            held = match self.flowing_columns(index, depth + 1) {
                1 => held,
                own => own,
            };
            child = source.next_sibling(index);
        }
        self.ws.sources[slot as usize].columns = held;
        held
    }

    /// What a child that is a block in its parent's flow, a flex container or a grid holds of multi-column containers
    /// (`columns_held`).
    fn flowing_columns(&mut self, child: u32, depth: usize) -> u8 {
        if !self.in_flow(child) || self.floating(child) || self.inline_level(child) || !multicol::passes_columns(self.own_style(child)) {
            return 1;
        }
        let held = self.columns_held(child, depth);
        if held > 1 && self.multicol_of(child).is_none() && !multicol::stacks_blocks(self.own_style(child)) { 3 } else { held }
    }

    /// Whether an item `style` of an automatic height is given one by the flex container or grid `parent`: its base size in a
    /// column's, its line's or its row's when it is stretched in it.
    fn sized_unbroken(&self, parent: &Style, style: &Style) -> bool {
        let align = if matches!(style.align_self, Align::Auto) { parent.align_items } else { style.align_self };
        let stretched = matches!(align, Align::Stretch | Align::Normal | Align::Auto) && !style.margin.top.is_auto() && !style.margin.bottom.is_auto();
        match parent.display {
            Display::Flex => !is_row(parent) || stretched,
            Display::Grid => stretched,
            _ => false,
        }
    }

    /// Whether `node` is a multi-column container that holds another in the flow its columns split.
    /// (In items of flex rows and grids, not under `MAX_ITEM_BAND_LEVELS` others.)
    fn nests_columns(&mut self, node: u32) -> bool {
        if self.source.multicol(self.source_of(node)).is_none() || self.multicol_of(node).is_none() {
            return false;
        }
        let source = self.source;
        let mut child = source.first_child(self.source_of(node));
        while let Some(index) = child {
            let held = self.flowing_columns(index, 1);
            if held == 2 || held == 3 && self.columns_depth < multicol::MAX_ITEM_BAND_LEVELS {
                return true;
            }
            child = source.next_sibling(index);
        }
        false
    }

    /// Whether the height of `node`, a block container, is its layout's and not a sum of its children's: it holds floats,
    /// or blocks whose margins can meet (two list items `margin: 12px 0` are 12 apart, not 24), or a block whose ratio
    /// takes its height from the width it is given, or its lines are trimmed or clamped.
    fn sums_wrong(&mut self, node: u32, depth: usize) -> bool {
        let style = self.style(node);
        style.text_box & text_box::BOTH != 0
            || style.line_clamp > 0
            || self.source.first_child(self.source_of(node)).is_some_and(|child| self.marks_item(child))
            || self.holds_floats(node, depth)
            || self.margins_in(node, depth) > 1
    }

    /// Whether `child`, first in its box, is the hidden node of a list item's outside marker (`contain::SPACED`).
    fn marks_item(&self, child: u32) -> bool {
        let style = self.own_style(child);
        style.display == Display::None && style.contain & contain::SPACED != 0
    }

    /// How far the line of the outside marker of `item` reaches over its baseline, from its hidden node.
    fn marker_line(&self, item: u32, child: u32) -> Option<f64> {
        let strut = self.measurer.as_deref()?.strut(NodeId(child))?;
        Some(self.line_mode(item).metrics(strut.metrics?, strut.area).baseline)
    }

    /// How many boxes with a margin above or below there are in the block formatting context that `node`, a block
    /// container, would be the root of, at most 2: one box's meet no other's, but through itself where it is empty (2). A
    /// block as wide as it is given, with a preferred ratio, counts as 2: a sum does not know its width.
    fn margins_in(&mut self, node: u32, depth: usize) -> u8 {
        let slot = self.source_of(node) as usize;
        if self.ws.sources[slot].margins > 0 {
            return self.ws.sources[slot].margins - 1;
        }
        let source = self.source;
        let mut count = 0u8;
        let mut child = source.first_child(slot as u32);
        while let (0 | 1, Some(index)) = (count, child) {
            if self.in_flow(index) && !self.floating(index) && !self.inline_level(index) {
                let style = self.own_style(index);
                let none = |length: Length| length.is_auto() || length == Length::ZERO;
                let own = !none(style.margin.top) || !none(style.margin.bottom);
                let (block, avoids) = (style.display.is_block(), self.avoids_floats(index));
                if style.aspect_ratio.is_some()
                    && matches!(style.width, Length::Auto | Length::Stretch)
                    && !self.source.is_replaced(self.source_of(index))
                {
                    count = 2;
                    break;
                }
                if own {
                    count += if source.first_child(self.source_of(index)).is_none() && !self.is_measured(index) { 2 } else { 1 };
                }
                if block && !avoids && depth < MAX_FLEX_DEPTH {
                    count += self.margins_in(index, depth + 1);
                }
            }
            child = source.next_sibling(index);
        }
        let count = count.min(2);
        self.ws.sources[slot].margins = count + 1;
        count
    }

    /// Whether `node` is the containing block of its absolute descendants: a positioned box, the root, or a box with
    /// a transformation.
    #[inline(never)]
    pub(super) fn contains_absolutes(&self, node: u32, style: &Style) -> bool {
        style.position != Position::Static
            || style.contain & contain::HOLDS_ABSOLUTES != 0
            || node == self.root
            || self.source.contains_positioned(self.source_of(node))
    }

    /// Whether `node` is the containing block of its fixed descendants: the root, or a box with a transformation
    /// (CSS Transforms 1 §2; Edge 158 places a `position: fixed; top: 0; left: 0` child of a `transform: scale(1)`
    /// box at that box's padding box, WPT css-overflow `line-clamp/line-clamp-with-fixed-pos-005`).
    #[inline(never)]
    fn contains_fixed(&self, node: u32) -> bool {
        node == self.root
            || self.style(node).contain & contain::HOLDS_FIXED != 0
            || self.source.contains_positioned(self.source_of(node))
    }

    /// How far a measured leaf's content reaches across, from its border box's left, when it is wider than its content
    /// box (a word longer than the line): the measurer's answer for its content width.
    fn overflow_reach(&mut self, record: &BoxRecord) -> Option<f64> {
        if !self.is_measured(record.node) {
            return None;
        }
        let source = self.source_of(record.node);
        let style = self.style(source);
        let (left, right) = (
            style.border.left + record.padding.left,
            style.border.right + record.padding.right,
        );
        let content = (record.width - left - right).max(0.0);
        let measurer = self.measurer.as_mut()?;
        measurer
            .overflow_width(NodeId(source), content)
            .filter(|width| width.is_finite())
            .map(|width| left + width)
    }

    /// The measurer's baseline for a measured leaf, from its content box's top.
    fn leaf_baseline(&mut self, node: u32) -> Option<f64> {
        let source = self.source_of(node);
        let measurer = self.measurer.as_mut()?;
        measurer
            .baseline(NodeId(source))
            .filter(|baseline| baseline.is_finite())
    }

    /// A measured leaf's last baseline when its content box is `height` high; `None` for its first.
    fn leaf_last_baseline(&mut self, node: u32, height: f64) -> Option<f64> {
        let source = self.source_of(node);
        let measurer = self.measurer.as_mut()?;
        measurer
            .last_baseline(NodeId(source), height)
            .filter(|baseline| baseline.is_finite())
    }

    /// A block child's part in an inline-block's baseline (Chromium's, for CSS 2.1 §10.8.1), from the child's top:
    /// a scrolling block container's bottom margin edge (a replaced leaf's excepted, and a box whose baseline ignores its
    /// overflow, a button's: Blink's `ForceInlineBaselineSynthesis`); a block container's or a text leaf's last
    /// baseline; a flex container's or a table's first.
    fn inline_block_part(&self, child: u32, placed: &BoxRecord) -> Option<f64> {
        // A child in another writing mode has no bottom margin edge to force as the baseline: only the baseline its
        // record has in this frame, none for an orthogonal one (CSS Box Alignment 3 §9.1). Chromium 158:
        // `block_layout_algorithm.cc` (`PropagateBaselineFromBlockChild`: the forced synthesis asks for
        // `IsWritingModeEqual`).
        if !self.uniform && self.frame_of(child).mode != self.frame.mode {
            return self.ws.last_baseline(placed);
        }
        let style = self.style(child);
        let measured = self.is_measured(child);
        let text = measured
            && self.measurer.as_deref().is_some_and(|measurer| {
                measurer
                    .inline_content(NodeId(self.source_of(child)))
                    .is_some()
            });
        // The block axis's overflow counts (Blink: `PhysicalBoxFragment::ForceInlineBaselineSynthesis`,
        // `IsOverflowValueScrollableBlock`), a block container's alone: a flex or a grid container keeps its own baseline
        // (Edge 159, probed on 540 cases; WPT css-align `baseline-of-scrollable-004`). A text area or a list box is a block
        // container to it, whatever lays its text out here.
        if style.overflow_y().scrollable()
            && (style.compressible || !matches!(style.display, Display::Flex | Display::Grid))
            && !style.inline_baseline.ignores_overflow
            && (!measured || text)
        {
            return Some(placed.height + placed.margins.bottom);
        }
        if measured {
            return self.ws.last_baseline(placed);
        }
        // A table gives an inline-block no baseline (as Blink: `BlockLayoutAlgorithm::PropagateBaselineFromBlockChild`,
        // block_layout_algorithm.cc @158.0.8127.100, "table's don't contribute any baselines"; Edge 158, WPT
        // css-position `position-relative-table-tr-top`: an inline-block of a table sits on its bottom edge).
        match style.display {
            Display::Table => None,
            Display::Flex | Display::Grid => placed.first_baseline(),
            _ => self.block_flow_baseline(child, placed),
        }
    }

    /// A block container's last baseline from its top as an inline-block's block flow gives it: a table there gives
    /// none at any depth (Blink hands the inline-block's baseline algorithm down to its block children; Chromium 152,
    /// probed, and WPT css-position `position-relative-table-tbody-left`: an inline-block of a block of a table sits on
    /// its bottom edge). The in-flow box before the table gives it then; a flow with lines keeps its own baseline, as
    /// their baselines are not kept, and so does a multi-column container.
    fn block_flow_baseline(&self, node: u32, placed: &BoxRecord) -> Option<f64> {
        let own = self.ws.last_baseline(placed);
        let style = self.style(node);
        if own.is_none()
            || placed.child_count == 0
            || !matches!(style.display, Display::Block | Display::FlowRoot)
            || self.multicol_of(node).is_some()
        {
            return own;
        }
        let first = placed.children as usize;
        let children = &self.ws.record_children[first..first + placed.child_count as usize];
        let flowing = |record: &BoxRecord| {
            record.node != NONE && self.in_flow(record.node) && !self.floating(record.node)
        };
        if children.iter().any(|&child| {
            let record = &self.ws.records[child as usize];
            flowing(record) && self.inline_level(record.node)
        }) {
            return own;
        }
        let inner_width = placed.width - placed.padding.horizontal() - style.border.horizontal();
        let mut skipped = false;
        for &child in children.iter().rev() {
            let record = &self.ws.records[child as usize];
            if !flowing(record) {
                continue;
            }
            let child_style = self.style(record.node);
            if child_style.display == Display::Table {
                skipped = true;
                continue;
            }
            let normal = self.ws.last_baseline(record);
            match self.block_flow_baseline(record.node, record) {
                // As in a block's own flow: nothing above changes it.
                Some(part) if !skipped && Some(part) == normal => return own,
                // Where the child is before its relative offset, as the block's own baseline.
                Some(part) => {
                    let (_, shift) = child_style.relative_offset(Some(inner_width.max(0.0)), None);
                    return Some(record.y - shift + part);
                }
                None if normal.is_some() => skipped = true,
                None => {}
            }
        }
        if skipped { None } else { own }
    }

    /// Give `record` its last baseline: kept in the pool when it is not its first.
    fn set_last_baseline(&mut self, record: u32, last: Option<f64>) -> Result<(), PassError> {
        let last = last.unwrap_or(f64::NAN);
        let first = self.ws.records[record as usize].baseline;
        let index = if last.to_bits() == first.to_bits() || (last.is_nan() && first.is_nan()) {
            NONE
        } else {
            let index = self.ws.last_baselines.len();
            if index >= NONE as usize {
                return Err(allocation_failed());
            }
            self.ws.last_baselines.push(last)?;
            index as u32
        };
        self.ws.records[record as usize].last = index;
        Ok(())
    }

    fn run(&mut self, root: u32, available: Constraints) -> Result<u32, PassError> {
        let root_style = self.style(root);
        let margins = root_style.margin.resolve(available.width);
        let fill_width = match available.width {
            Some(width) if root_style.width.is_auto() => {
                Some((width - margins.horizontal()).max(0.0))
            }
            _ => None,
        };
        let record = self.compute(
            root,
            0,
            available.width,
            available.height,
            fill_width,
            None,
            None,
            None,
            false,
            false,
        )?;
        let placed = BoxRecord {
            x: margins.left,
            y: margins.top,
            ..self.ws.records[record as usize]
        };
        self.push_record(placed)
    }

    /// C# `Hidden`: an empty box at the origin, and the same for every descendant.
    fn hidden(&mut self, node: u32, depth: usize) -> Result<u32, PassError> {
        if depth > MAX_FLEX_DEPTH {
            return Err(self.fail(node, FlexError::DepthLimit));
        }
        let (child_base, count) = self.push_children(node)?;
        let result_base = self.ws.results.len();
        for index in 0..count {
            let child = self.ws.children[child_base + index];
            let record = self.hidden(child, depth + 1)?;
            push(&mut self.ws.results, record)?;
        }
        let record = self.new_box(
            node,
            Size::default(),
            Edges::default(),
            Edges::default(),
            result_base,
            count,
        )?;
        self.ws.results.truncate(result_base);
        self.ws.children.truncate(child_base);
        Ok(record)
    }

    /// The children boxes in document order: laid-out ones where the pass placed them, hidden ones elsewhere.
    fn finish(
        &mut self,
        depth: usize,
        child_base: usize,
        count: usize,
        result_base: usize,
    ) -> Result<(), PassError> {
        for index in 0..count {
            if self.ws.results[result_base + index] == NONE {
                let child = self.ws.children[child_base + index];
                let record = self.hidden(child, depth + 1)?;
                self.ws.results[result_base + index] = record;
            }
        }
        Ok(())
    }

    /// The entry of the layout of `node` with that key, `held` what it was given besides (`HeldLayout`).
    fn lookup_layout(&mut self, node: u32, key: [u64; 7], present: u16, held: (Option<u32>, u8), band: u32) -> Option<u32> {
        let mut entry = self.heads(node).layout;
        while entry != NONE {
            let candidate = &self.ws.layout_entries[entry as usize];
            if candidate.present == present
                && candidate.key == key
                && candidate.band == band
                && (candidate.room == 0 || candidate.room == self.ws.room_stamp)
                && (present & HELD == 0 || self.ws.held_layout(entry).is_some_and(|of| of.given == held))
            {
                if candidate.room != 0 {
                    self.fallbacks = self.fallbacks.wrapping_add(1);
                }
                return Some(entry);
            }
            entry = candidate.next;
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn compute(
        &mut self,
        node: u32,
        depth: usize,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        forced_width: Option<f64>,
        forced_height: Option<f64>,
        limit_width: Option<f64>,
        limit_height: Option<f64>,
        collapse: bool,
        indefinite_height: bool,
    ) -> Result<u32, PassError> {
        if depth > MAX_FLEX_DEPTH {
            return Err(self.fail(node, FlexError::DepthLimit));
        }
        // Lot 0 of the break tokens: no box is fragmented yet.
        debug_assert!(
            self.fragmentainer.is_none()
                && self.resume.is_none()
                && self.fragment_tokens.is_empty()
                && self.break_info == fragment::BreakInfo::default()
        );
        if !self.uniform && self.frame_of(node) != self.frame {
            // A room for `stretch` sizes (`Pass::room`) is in this frame's axes: it does not go across.
            self.room = (NONE, None, None);
            return self.across(
                node,
                depth,
                (cb_width, cb_height),
                (forced_width, forced_height),
                (limit_width, limit_height),
                collapse,
                indefinite_height,
            );
        }
        let cb_height = self.cell_height_for(node).or(cb_height);
        let forced_height = match forced_height {
            None if self.restricted != NONE => self.restricted_height(node, cb_width),
            given => given,
        };
        // A limit bounds a size the box finds for itself: with the size given, it changes nothing, and leaving it out
        // of the key lets a stretched item reuse the layout its line was sized with.
        let limit_width = limit_width.filter(|_| forced_width.is_none());
        let limit_height = limit_height.filter(|_| forced_height.is_none());
        // The containing block's size only resolves the box's own percentages (its children see the box's inner
        // size): a box without them has the same layout in every containing block, and one cache entry for all.
        let (bits, present) = self.layout_key(
            node,
            (cb_width, cb_height),
            (forced_width, forced_height),
            (limit_width, limit_height),
        );
        let mut present = u16::from(present);
        if collapse {
            present |= COLLAPSE;
        }
        if indefinite_height {
            present |= INDEFINITE_HEIGHT;
        }
        if node == self.root {
            present |= ROOT;
        }
        // A block laid out among floats of its parent's context, or one that places floats there, is laid out each
        // time (`float.rs`). (One of a run's lines was measured before in a context of its own, as high as its floats.)
        if let Some((shared, space, above)) = self.shared
            && shared == node
            && self.ws.exclusions.len() > space.base
            && self.below_floats(node, space, above)
        {
            // (Among floats that all end above it, it is the box it is without any, and is kept as such.)
            let hidden = FloatSpace { base: self.ws.exclusions.len(), ..space };
            #[cfg(test)]
            self.assert_below_floats(
                (node, depth),
                [(cb_width, cb_height), (forced_width, forced_height), (limit_width, limit_height)],
                (collapse, indefinite_height),
                hidden,
            )?;
            self.shared = Some((shared, hidden, above.map(|above| float::Above { floats: hidden.base, ..above })));
        }
        let around = match self.shared {
            Some((shared, space, _)) if shared == node => {
                self.ws.exclusions.len() > space.base || self.wrapping.0 > 0 && self.holds_floats(node, 0)
            }
            _ => false,
        };
        // A box in a line clamp's formatting context ends where its lines run out, and is one line a run high after; any
        // other is laid out without the clamp.
        let clamp = self.clamp;
        if clamp.is_some() && !self.joins_clamp(&self.style(node)) {
            self.clamp = None;
        }
        // The lines it was given, those its container trims (`Pass::trims`), and what the clamp's last line depends on: with
        // its key, beside the entry.
        let mut held = (self.clamp, if self.trims.0 == node { self.trims.1 } else { 0 });
        if self.clamp.is_some_and(|left| left > 0) {
            held.1 |= self.clamp_end.bits();
        }
        if held != (None, 0) {
            present |= HELD;
        }
        // A subgrid lays out in its parent's tracks, which the key does not hold.
        // So does a box whose content height its keyword height limit is measuring: laid out without those limits.
        // So does a box whose `stretch` sizes fill a room of its own (`Pass::room`), and the body that fills the room
        // its html element gives it (`Pass::filled`).
        // So does a cell whose scrolled children ask nothing.
        let around = around
            || self.restricted == node
            // (Margins below zero above a block move its first line into the room over its content.)
            || (self.annotated
                && matches!(self.shared, Some((shared, _, Some(above))) if shared == node && above.margins.resolve() < 0.0))
            || self.subgridded(node)
            || self.measuring == node
            || self.room.0 == node
            || (self.filled.is_some()
                && cb_height.is_none()
                && self.style(node).margin_trim & margin_trim::FILLS != 0);
        // A box that holds a multi-column container, in a container that nests them: its layouts are those of the
        // container's layout under way (`band_stamp`). Not a flex item's base-size variant: a measure of what it holds
        // as in one column, the same in each of those layouts (each laid it out again, and all it holds, at each level).
        let band = if self.band_stamp != 0 && node & VARIANT == 0 && self.holds_columns(node, 0) { self.band_stamp } else { 0 };
        if !around && let Some(cached) = self.lookup_layout(node, bits, present, held, band) {
            if present & HELD != 0 {
                self.take_held(node, cached);
            }
            if held.0.is_none() {
                self.clamp = clamp;
            }
            return Ok(self.ws.layout_entries[cached as usize].record);
        }
        if !around
            && self.measuring_blocks.0
            && let Some(cached) = self.lookup_layout(node, bits, present | MEASURED, held, band)
        {
            if present & HELD != 0 {
                self.take_held(node, cached);
            }
            if held.0.is_none() {
                self.clamp = clamp;
            }
            self.measuring_blocks.1 = true;
            return Ok(self.ws.layout_entries[cached as usize].record);
        }
        if !around && present & HELD == 0 && band == 0 && let Some(record) = self.patched(node, depth, bits, present)? {
            return Ok(record);
        }
        let measured = std::mem::replace(&mut self.measuring_blocks.1, false);
        let fallbacks = self.fallbacks;
        let rooms_above = self.rooms_above;
        let handed = matches!(self.shared, Some((shared, ..)) if shared == node);
        let record = self.compute_core(
            node,
            depth,
            cb_width,
            cb_height,
            forced_width,
            forced_height,
            limit_width,
            limit_height,
            collapse,
            indefinite_height,
        )?;
        // A block of table parts lays out its anonymous table; its parts are its children again.
        let record = self.without_wrapper(record)?;
        let result = self.ws.records[record as usize];
        if !result.width.is_finite() || !result.height.is_finite() {
            return Err(self.fail(node, FlexError::NotFinite));
        }
        let left = self.clamp;
        if held.0.is_none() {
            self.clamp = clamp;
        }
        if self.measuring_blocks.1 {
            present |= MEASURED;
        }
        self.measuring_blocks.1 |= measured;
        if around || result.flags & FLOATS != 0 {
            return Ok(record);
        }
        if self.rooms_above != rooms_above {
            if handed {
                return Ok(record);
            }
            self.rooms_above = rooms_above;
        }
        let next = self.heads(node).layout;
        let index = self.ws.layout_entries.len();
        if index >= NONE as usize {
            return Err(allocation_failed());
        }
        let room = if self.fallbacks == fallbacks {
            0
        } else {
            self.ws.room_stamp
        };
        self.ws.layout_entries.push(LayoutEntry {
            key: bits,
            present,
            record,
            next,
            room,
            band,
        })?;
        self.heads_mut(node).layout = index as u32;
        if present & HELD != 0 {
            push(&mut self.ws.held_layouts, HeldLayout { entry: index as u32, given: held, left })?;
        }
        Ok(record)
    }

    /// A layout with [`HELD`] in its key taken from the cache: the clamp has the lines left that it left, and the trims its
    /// container gave `node` are taken.
    #[inline(never)]
    fn take_held(&mut self, node: u32, entry: u32) {
        if let Some(held) = self.ws.held_layout(entry) {
            self.clamp = held.left;
        }
        if self.trims.0 == node {
            self.trims = (NONE, 0);
        }
    }

    /// A box's sizes through its ratio (CSS Sizing 4 §5): its fit-content width first when its content sizes it, then
    /// the size of an automatic axis from the other's, and whether its height is its ratio's. Out of `compute_core`'s
    /// frame, which recurses once per tree level.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn ratio_sizes(
        &mut self,
        node: u32,
        depth: usize,
        style: &Style,
        (mut width, mut height): (Option<f64>, Option<f64>),
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        (extra_width, extra_height): (f64, f64),
        limit_width: Option<f64>,
        keywords: Option<(Option<f64>, Option<f64>)>,
    ) -> Result<(Option<f64>, Option<f64>, bool), PassError> {
        // A box with a ratio that its content sizes (shrink-to-fit: a float, an absolute or inline-level box, the item
        // of a flex column or a grid that does not stretch it) has its fit-content width first, so that its automatic
        // height is its ratio's, its height's limits bounding that width through the ratio (CSS Sizing 4 §5.1; Edge
        // 158: a float with `aspect-ratio: 2` around 101 of content is 101 x 50.5, its children's percentage heights
        // resolving against that; with `max-height: 20px` 40 x 20; Taffy `aspect_ratio_flex_column_fill_max_width`).
        if width.is_none()
            && height.is_none()
            && style.aspect_ratio.is_some()
            && style.display != Display::Table
            && !(style.inline && style.display == Display::Block)
            && self.measuring != node
            && !self.is_measured(node)
        {
            width = Some(self.fit_content_width(
                node,
                depth,
                (cb_width, cb_height),
                extra_width + scroll_gutter(&style),
                limit_width,
            )?);
        }
        let mut ratio_height = false;
        if let Some(ratio) = style.aspect_ratio {
            // A size the parent gave (stretch, fill, shrink-to-fit) to an axis whose own size is auto, with the other
            // axis indefinite: the other axis's limits, through the ratio, bound it first. Not a flexed main size: the
            // flex layout bounded it already when its basis was the content (Edge 158, WPT css-flexbox
            // `image-as-flexitem-size-005`: an image with `flex: 1` and `max-height: 10px` in 40 is 40 x 10).
            match (width, height) {
                (Some(value), None)
                    if self.flexed != node && dimension(style.width, cb_width, extra_width, &style).is_none() =>
                {
                    let limits = transferred_limits(
                        &style,
                        true,
                        ratio,
                        cb_height,
                        extra_height,
                        extra_width,
                    );
                    let limited = clamp_dimension(limits.clamp(value), &style, true, cb_width, extra_width);
                    // (Its keyword limits last, before its height comes of it: a keyword minimum wins over a maximum.)
                    width = Some(keywords.map_or(limited, |keywords| within(limited, keywords)));
                }
                (None, Some(value))
                    if self.flexed != node && dimension(style.height, cb_height, extra_height, &style).is_none() =>
                {
                    let limits = transferred_limits(
                        &style,
                        false,
                        ratio,
                        cb_width,
                        extra_width,
                        extra_height,
                    );
                    height = Some(clamp_dimension(
                        limits.clamp(value),
                        &style,
                        false,
                        cb_height,
                        extra_height,
                    ));
                }
                _ => {}
            }
            match (width, height) {
                (Some(value), None) => {
                    height = Some(transfer(
                        value,
                        extra_width,
                        extra_height,
                        ratio,
                        true,
                        style.ratio_box(),
                    ));
                    // (An `auto` in a `calc-size()` is the content's height the box is measured for.)
                    let automatic = style.min_height.is_auto() || self.measuring == node && style.min_height.basis() == Some(Length::Auto);
                    // (Size containment leaves no content to give it a minimum: Edge 159, WPT css-contain `contain-size-014`.)
                    ratio_height = automatic && !scrolls_along(&style, false) && style.contain & contain::BLOCK_SIZE == 0;
                }
                (None, Some(value)) => {
                    let mut ratio_width = transfer(
                        value,
                        extra_height,
                        extra_width,
                        ratio,
                        false,
                        style.ratio_box(),
                    );
                    if self.measuring != node && !self.is_measured(node) {
                        ratio_width =
                            self.ratio_width_floor(node, depth, style, ratio_width, (cb_width, cb_height), extra_width)?;
                    }
                    width = Some(ratio_width);
                }
                _ => {}
            }
        }
        Ok((width, height, ratio_height))
    }

    /// A width that a box's ratio gives it from its height, no less than its automatic minimum when it is not replaced
    /// and does not scroll: its min-content size, capped by its maximum (CSS Sizing 4 §5.1; Edge 158, WPT css-sizing
    /// `aspect-ratio/block-aspect-ratio-015`: `height: 100px; aspect-ratio: 1/2` around a 100 wide child is 100 wide,
    /// and contributes 100 to a `fit-content` parent, `-056`).
    #[inline(never)]
    fn ratio_width_floor(
        &mut self,
        node: u32,
        depth: usize,
        style: &Style,
        width: f64,
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        extra_width: f64,
    ) -> Result<f64, PassError> {
        if !style.min_width.is_auto() || scrolls_along(style, true) || self.source.is_replaced(self.source_of(node)) {
            return Ok(width);
        }
        let minimum =
            self.intrinsic_content(node, depth, true, true, cb_width, cb_height, None)? + extra_width + scroll_gutter(style);
        let maximum = dimension(style.max_width, cb_width, extra_width, style).unwrap_or(f64::INFINITY);
        Ok(width.max(minimum.min(maximum)))
    }

    /// The border-box width `node`'s content gives it within `limit` (shrink-to-fit, CSS 2.1 §10.3.5): its max-content
    /// width, or the limit within its min-content and max-content widths. Out of `compute_core`'s frame, which recurses.
    #[inline(never)]
    fn fit_content_width(
        &mut self,
        node: u32,
        depth: usize,
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        inset: f64,
        limit: Option<f64>,
    ) -> Result<f64, PassError> {
        let max = self.intrinsic_content(node, depth, true, false, cb_width, cb_height, None)? + inset;
        Ok(match limit {
            Some(limit) if limit < max => f64::max(
                limit,
                self.intrinsic_content(node, depth, true, true, cb_width, cb_height, None)? + inset,
            ),
            _ => max,
        })
    }

    /// A layout's cache key from its box's style: the sizes that change it, and, beside the last one, what the percentages of an orthogonal
    /// root's margins and padding are of (`based`). Out of `compute`'s frame, which every
    /// tree level holds (a style is 560 bytes).
    #[inline(never)]
    fn layout_key(
        &self,
        node: u32,
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        (forced_width, forced_height): (Option<f64>, Option<f64>),
        (limit_width, limit_height): (Option<f64>, Option<f64>),
    ) -> ([u64; 7], u8) {
        let style = self.style(node);
        // The width spanners below take (`span_width`), when the box lets them through: its layout holds them (the
        // pre-audit of the nested spanners, S1: a container widened from 300 to 404 with columns still 92 wide left a
        // spanner 300 wide, its block's layout taken from the cache).
        let span_width = self.span_width.filter(|_| self.carries_spanners(node, &style));
        let (mut bits, mut present) = key([
            cb_width.filter(|_| percent_of_width(&style) || reads_room(&style, true)),
            // (The html element that fills its room fills its containing block's height.)
            cb_height.filter(|_| {
                percent_of_height(&style) || reads_room(&style, false) || style.margin_trim & margin_trim::FILLS != 0
            }),
            forced_width,
            forced_height,
            limit_width,
            limit_height,
            span_width,
        ]);
        // (Such a box was of no key, and laid out again each time it was asked for, with all it holds.)
        if let Some(basis) = self.based(node, &style) {
            bits[6] = beside(bits[6], basis);
            present |= BASED;
        }
        (bits, present)
    }

    /// The key of an intrinsic size of `node`, with what its percentages are of when that is no size of the key (`based`).
    fn with_basis(&self, node: u32, (mut bits, mut present): ([u64; 2], u8)) -> ([u64; 2], u8) {
        if let Some(basis) = self.based(node, &self.style(node)) {
            bits[1] = beside(bits[1], basis);
            present |= BASED;
        }
        (bits, present)
    }

    /// What the margins and the padding in percent of `node` are of when it is the orthogonal box being laid out or measured
    /// (`Pass::basis`), a size that is none of a key's; None for any other box, and for one without such percentages.
    fn based(&self, node: u32, style: &Style) -> Option<Option<f64>> {
        let percent = |lengths: &EdgeLengths| lengths.lengths().into_iter().any(|length| length.has_percent());
        let (_, basis) = self.basis.filter(|&(root, _)| root == node)?;
        (percent(&style.margin) || percent(&style.padding)).then_some(basis)
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_core(
        &mut self,
        node: u32,
        depth: usize,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        forced_width: Option<f64>,
        forced_height: Option<f64>,
        limit_width: Option<f64>,
        limit_height: Option<f64>,
        collapse: bool,
        indefinite_height: bool,
    ) -> Result<u32, PassError> {
        self.note_computed(node);
        #[cfg(test)]
        {
            self.ws.laid_out += 1;
            FOUND.set(FOUND.get() + 1);
        }
        let mut style = self.style(node);
        if style.display == Display::None {
            return self.hidden(node, depth);
        }
        // The block formatting context its parent hands this box (`block`), kept for its layout: what its sizes
        // measure first (a size keyword's content, an `overflow: auto` descendant laid out for its scrollbar) lays
        // other boxes out, which hand theirs over in the same place.
        let handed = self.shared.filter(|&(shared, _, _)| shared == node);
        let basis = self.edge_basis(node, cb_width);
        let padding = style.padding.resolve(basis);
        let margin = style.margin.resolve(basis);
        let extra_width = padding.horizontal() + style.border.horizontal();
        let extra_height = padding.vertical() + style.border.vertical();
        // The room the box's `stretch` sizes fill: one of its own (`Pass::room`), or its containing block's. In the
        // block axis that is a definite height less the box's margins (and an absolute box's insets, an auto one
        // counting 0), where, in a block, a margin at an edge with no border or padding collapses through it and takes
        // nothing (Chromium: `BlockLayoutAlgorithm::CreateConstraintSpaceForChild` sets `IgnoreMarginsForStretch` for
        // a `stretch` height, minimum or maximum alike). Those sizes are that length from here on, a definite one:
        // a ratio transfers it (CSS Sizing 4 §5.1; Edge 158, WPT css-sizing `stretch/aspect-ratio-1`: `height:
        // stretch; aspect-ratio: 2 / 1` in a 100 high block is 200 wide).
        let (roomed, room_width, room_height) = std::mem::replace(&mut self.room, (NONE, None, None));
        let (room_width, room_height) = if roomed == node {
            (room_width, room_height)
        } else {
            (None, None)
        };
        let room_height = room_height.or_else(|| {
            let cb = cb_height.filter(|_| reads_room(&style, false))?;
            let insets = if style.position.out_of_flow() {
                style.inset.resolve_insets(cb_height).vertical()
            } else {
                0.0
            };
            let (top, bottom) = self.stretch_margins(node, margin, false);
            Some(cb - insets - top - bottom)
        });
        if let Some(room) = room_height {
            let inner = if style.box_sizing == BoxSizing::ContentBox {
                extra_height
            } else {
                0.0
            };
            let style = style.to_mut();
            for length in [&mut style.height, &mut style.min_height, &mut style.max_height] {
                if stretches(*length) {
                    *length = Length::Points(length.calculated((room - inner).max(0.0), cb_height));
                }
            }
        }
        let mut width =
            forced_width.or_else(|| dimension(style.width, cb_width, extra_width, &style));
        // A box whose content height its keyword height limit is measuring has an automatic one.
        let own_height = if self.measuring == node {
            None
        } else {
            dimension(style.height, cb_height, extra_height, &style)
        };
        let mut height = forced_height.or(own_height);
        // Size keywords (CSS Sizing 3 §3.2): the width from the content, within the room the box has.
        // An absolute box's room is its containing block less its insets (an auto one counts 0).
        let insets = if style.position.out_of_flow() {
            let inset = style.inset.resolve_insets(cb_width);
            (
                inset.horizontal(),
                style.inset.resolve_insets(cb_height).vertical(),
            )
        } else {
            (0.0, 0.0)
        };
        let stretched = stretches(style.width) || stretches(style.min_width) || stretches(style.max_width);
        let margins = if stretched && self.basis.is_some_and(|(root, _)| root == node) {
            let (start, end) = self.stretch_margins(node, margin, true);
            start + end
        } else {
            margin.horizontal()
        };
        let room = cb_width.map(|cb| {
            let left = cb - insets.0;
            ((if style.position.out_of_flow() { left.max(0.0) } else { left }) - margins).max(0.0)
        });
        let room = room_width.or(room);
        if width.is_none() && style.width.is_keyword() {
            width = self.keyword_width(
                node,
                depth,
                style.width,
                (cb_width, cb_height),
                extra_width,
                room,
            )?;
            // A content keyword that the ratio answered from a definite height is no less than the automatic
            // minimum, as an automatic width (Chromium `ComputeInlineSizeForFragmentInternal`,
            // `layout/length_utils.cc`: `apply_automatic_min_size` when `logical_width.HasContentOrIntrinsic()`; Edge
            // 158, WPT css-sizing `aspect-ratio/intrinsic-size-010`: `height: 25px; width: min-content;
            // aspect-ratio: 1/1` around a 100 wide child is 100 wide).
            if let Some(value) = width
                && style.aspect_ratio.is_some()
                && style.width != Length::Stretch
                && own_height.is_some()
                && !self.is_measured(node)
            {
                width = Some(self.ratio_width_floor(
                    node,
                    depth,
                    &style,
                    value,
                    (cb_width, cb_height),
                    extra_width,
                )?);
            }
        }
        // A replaced box's height within its content keyword limits, before its ratio makes a width of it.
        if let (Some(value), None) = (own_height, forced_height) {
            height = Some(self.replaced_keyword_height(
                node,
                &style,
                width,
                value,
                cb_width,
                (extra_width, extra_height),
            )?);
        }
        let limits = if style.min_width.is_keyword() || style.max_width.is_keyword() {
            Some(self.keyword_limits(
                node,
                depth,
                &style,
                (cb_width, cb_height),
                extra_width,
                room,
            )?)
        } else {
            None
        };
        let sized = width.is_some();
        if let Some(value) = width {
            width = Some(clamp_dimension(value, &style, true, cb_width, extra_width));
            if let Some(limits) = limits {
                width = Some(within(width.unwrap_or(value), limits));
            }
        }
        if let Some(value) = height {
            height = Some(clamp_dimension(
                value,
                &style,
                false,
                cb_height,
                extra_height,
            ));
        }
        let ratio_height;
        (width, height, ratio_height) = self.ratio_sizes(
            node,
            depth,
            &style,
            (width, height),
            (cb_width, cb_height),
            (extra_width, extra_height),
            limit_width,
            limits,
        )?;
        if let Some(value) = width {
            width = Some(clamp_dimension(value, &style, true, cb_width, extra_width));
            // A keyword minimum wins over a maximum here too (CSS 2.1 §10.4; Chromium, `ComputeMinMaxInlineSizes`,
            // length_utils.cc; Edge 158, WPT css-flexbox `flex-item-min-width-min-content-max-width`: 100 of
            // min-content within `max-width: 50px` is 100 wide).
            if let Some(limits) = limits {
                width = Some(within(width.unwrap_or(value), limits));
            }
        }
        if let Some(value) = height {
            height = Some(clamp_dimension(
                value,
                &style,
                false,
                cb_height,
                extra_height,
            ));
        }
        // A subgrid fills its area in its subgridded axes whatever its own sizes and limits (CSS Grid 2 §9: it is
        // always stretched there; Chromium's `GridLayoutAlgorithm::CreateConstraintSpace` fixes those sizes).
        if style.display == Display::Grid && (forced_width.is_some() || forced_height.is_some()) {
            let subgridded = self.subgridded_axes(node);
            if subgridded[0] && forced_width.is_some() {
                width = forced_width;
            }
            if subgridded[1] && forced_height.is_some() {
                height = forced_height;
            }
        }
        // A `calc-size()` of the height its content gives it, or its ratio: what holds is of no definite height.
        let calculates = |length: Length| matches!(length, Length::CalcSize { .. });
        let by_content = calculates(style.height) || height.is_none() && (calculates(style.min_height) || calculates(style.max_height));
        let mut indefinite_height = indefinite_height || by_content;
        if by_content {
            height = self.calculated_height(
                node,
                depth,
                &style,
                (cb_width, cb_height),
                (width, height),
                forced_height,
                (limit_width, limit_height),
                extra_height,
                collapse,
            )?;
        }
        // A content keyword as the minimum or maximum height (`min-content`, `max-content`, `fit-content`): the block
        // size the box's content gives it, as an automatic height would (CSS Sizing 3 §3.2, as Edge 158 resolves CSS
        // WG issue 3973: `height: 0; min-height: max-content` is its content's height).
        let content_keyword = Length::of_content;
        // A table: its maximum height never shrinks it, its minimum is its content already (as Edge 158). An absolute
        // box's height between its insets is limited too (Edge 158, WPT css-position `position-absolute-fit-content`:
        // `top: 0; bottom: 0; max-height: fit-content` in a 200 high block, around a 100 high child, is 100 high).
        // A column's flexed item keeps the height its keyword minimum gave it over its maximum, which has just bounded
        // it again (Chromium, `ComputeMinMaxBlockSizes`, length_utils.cc: the minimum wins; Edge 158, WPT css-flexbox
        // `flex-item-min-block-size-intrinsic-max-block-size`: 20 of content within `max-height: 10px` is 20 high).
        if let (Some(value), Some(forced)) = (height, forced_height)
            && value < forced
            && self.flexed == node
            && content_keyword(style.min_height)
            && self
                .source
                .parent(self.source_of(node))
                .is_some_and(|parent| !is_row(&self.style(parent)))
        {
            height = Some(forced);
        }
        // An item stretched across a row, or in its grid area, is no higher either (Edge 159, probed: 16 high in a row of 100;
        // WPT css-sizing `keyword-sizes-on-flex-item-001`). (Along a column, its flexing has bounded it.)
        let stretched = forced_height.is_some()
            && (content_keyword(style.max_height) || content_keyword(style.min_height))
            && !(style.display == Display::Grid && self.subgridded_axes(node)[1])
            && self.source.parent(self.source_of(node)).is_some_and(|parent| {
                let parent = self.style(parent);
                parent.display == Display::Grid || parent.display == Display::Flex && is_row(&parent)
            });
        // An automatic height is the content's already, which its keyword minimum keeps over a maximum: found first, as a
        // height of its own, but one that its percentages are not of.
        let kept = height.is_none()
            && content_keyword(style.min_height)
            && style.min_height.basis() != Some(Length::Auto)
            && dimension(style.max_height, cb_height, extra_height, &style).is_some();
        if kept && style.display != Display::Table && self.measuring != node {
            height = Some(extra_height);
            indefinite_height = true;
        }
        if let Some(value) = height
            && (forced_height.is_none() || stretched || style.position.out_of_flow())
            && (content_keyword(style.min_height) || content_keyword(style.max_height))
            && style.display != Display::Table
            && self.measuring != node
        {
            // The box laid out at its width with an automatic height (the measuring one ignores its own).
            let outer = std::mem::replace(&mut self.measuring, node);
            let laid = self.compute_core(
                node,
                depth,
                cb_width,
                cb_height,
                width,
                None,
                limit_width,
                limit_height,
                collapse,
                indefinite_height,
            );
            self.measuring = outer;
            let content = self.ws.records[laid? as usize].height;
            let mut value = value;
            if content_keyword(style.max_height) {
                value = value.min(calculated(style.max_height, content, cb_height, extra_height, &style));
            }
            if content_keyword(style.min_height) {
                // (An `auto` one is 0, but for a box with a ratio: CSS Sizing 4 §5.1.)
                let none = style.min_height.basis() == Some(Length::Auto) && (style.aspect_ratio.is_none() || scrolls_along(&style, false));
                let content = if none { extra_height } else { content };
                value = value.max(calculated(style.min_height, content, cb_height, extra_height, &style));
            }
            height = Some(value);
        }
        // An item of a column flex container, or one stretched in a row's line or a grid's row, of an automatic height that holds a multi-column container whose rows go on in the columns around
        // (`multicol::Band`) is no less high than unbroken, however less those rows take (Edge 159, probed; Chromium measures it so).
        let mut measured = None;
        let unbroken = height.is_none()
            && self.band_stamp != 0
            && !self.ws.bands.is_empty()
            && node & VARIANT == 0
            && self.columns_depth > 0
            && self.measuring != node
            && self.in_flow(node)
            && self.source.parent(self.source_of(node)).is_some_and(|parent| self.sized_unbroken(self.own_style(parent), &style))
            && self.holds_columns(node, 0);
        if unbroken {
            let stamp = std::mem::replace(&mut self.band_stamp, 0);
            let laid = self.compute_core(node, depth, cb_width, cb_height, width, None, limit_width, limit_height, collapse, indefinite_height);
            self.band_stamp = stamp;
            measured = Some(self.ws.records[laid? as usize].height);
        }
        // Scrollbars (CSS Overflow 3 §3): `scroll` reserves both; `auto` lays the box out without them, then again
        // with a vertical bar when its content is taller than its content box, and a horizontal one when wider.
        // Each axis by its own value (Blink: `PaintLayerScrollableArea::ComputeScrollbarExistence`,
        // paint/paint_layer_scrollable_area.cc): the vertical bar, taken from the width, follows `overflow-y`, the
        // horizontal one `overflow-x`; `hidden` never has one.
        let scrollbar = style.scrollbar_width;
        let (across, along) = (style.overflow_y(), style.overflow);
        let mut gutters = (scroll_gutter(&style), scroll_gutter_block(&style));
        // (Room kept already: its vertical bar takes none of its own.)
        let kept = gutters.0;
        if handed.is_some() {
            self.shared = handed;
        }
        // A multi-column container that holds another in its flow: its first layout is tentative for those nested in
        // it (`multicol::Band`), its second, when there is one, is not. (Not under `MAX_BAND_LEVELS` others: the ones
        // there stay as in one column, laid out as many times as those levels, however deep.) Not a flex item's base-size
        // variant: Chromium 152 measures one unbroken (probed: an item of nested columns flexed to its unbroken height,
        // 190, then broken 100 and 90).
        let nests = node & VARIANT == 0 && self.columns_depth < multicol::MAX_BAND_LEVELS && self.nests_columns(node);
        let mut banded = false;
        let record = loop {
            let (gutter_width, gutter_height) = gutters;
            if node == self.root {
                let inner = (
                    width.map(|width| (width - extra_width - gutter_width).max(0.0)),
                    height.map(|height| (height - extra_height - gutter_height).max(0.0)),
                );
                let inner = if self.frame.is_vertical() {
                    (inner.1, inner.0)
                } else {
                    inner
                };
                // The size the pass was given comes first (a caller without a sized root).
                self.icb = (self.viewport.0.or(inner.0), self.viewport.1.or(inner.1));
                let bits = |size: Option<f64>| size.map_or(u64::MAX, f64::to_bits);
                let room = [bits(self.icb.0), bits(self.icb.1)];
                if self.ws.room != room || self.ws.room_stamp == 0 {
                    self.ws.room_changed(room);
                }
            }
            let tentative = nests && !banded;
            self.band_tentative += u32::from(tentative);
            // (What the containers nested in it ask for, apart from what those around it were asked.)
            let deferred = nests && std::mem::replace(&mut self.band_deferred, false);
            let stamp = self.band_stamp;
            if nests {
                self.ws.band_stamps = self.ws.band_stamps.wrapping_add(1).max(1);
                self.band_stamp = self.ws.band_stamps;
            } else if node & VARIANT != 0 {
                // (What it holds is measured so too, outside the layouts of the containers around.)
                self.band_stamp = 0;
            }
            let laid = self.lay_out_box(
                node,
                depth,
                &style,
                Sizing {
                    cb_width,
                    cb_height,
                    width,
                    height,
                    padding,
                    margin,
                    extra_width,
                    extra_height,
                    ratio_height,
                    gutter_width,
                    gutter_height,
                    indefinite_height,
                    given_height: forced_height.is_some() || unbroken && height.is_some(),
                },
                limit_width,
                limit_height,
                collapse,
            );
            self.band_stamp = stamp;
            self.band_tentative -= u32::from(tentative);
            let wanted = nests && std::mem::replace(&mut self.band_deferred, deferred);
            let record = laid?;
            // Columns that cut a multi-column container nested in them, or hold one that would have laid its own
            // content out again in this first layout, lay their content out again, once: the nested ones in rows that
            // go on in them (`multicol::Band`). Inside another container's first layout, that one does.
            if !banded && (wanted || self.ws.holds_bands(node)) {
                if self.band_tentative > 0 {
                    self.band_deferred = true;
                    self.ws.drop_bands(node).map_err(|error| self.fail(node, error))?;
                } else {
                    banded = true;
                    continue;
                }
            }
            if let Some(least) = measured.take().filter(|&least| self.ws.records[record as usize].height < least - EPSILON) {
                (height, indefinite_height) = (Some(least), true);
                continue;
            }
            // Size containment: an automatic block size is the contained content's, known before what overflows it asks for
            // scrollbars (Edge 159, probed: `overflow: auto` around 100 x 100 in a contained inline-block is 0 x 0 inside,
            // with none; WPT css-contain `contain-size-block-003`).
            let record = if style.contain & contain::BLOCK_SIZE != 0 && height.is_none() {
                self.contain_height(node, record, &style, cb_height, (extra_height, gutter_height))?
            } else {
                record
            };
            if (along != Overflow::Auto && across != Overflow::Auto) || scrollbar == 0.0 {
                break record;
            }
            let (wider, taller) = self.overflows(record, &style, padding, gutters);
            // No automatic scrollbar on a box whose content does not show: no horizontal one while its padding box
            // has no height, no vertical one while it has no width (Chromium 158 `paint_layer_scrollable_area.cc`,
            // `PaintLayerScrollableArea::ComputeScrollbarExistence`; Edge 158, WPT css-overflow `scrollbar-empty-002`:
            // an empty `overflow: auto` box around a 300 x 300 absolute box stays 0 high).
            let laid = &self.ws.records[record as usize];
            let wider = wider && laid.height - style.border.vertical() > EPSILON;
            let taller = taller && laid.width - style.border.horizontal() > EPSILON;
            let next = (
                if taller && across == Overflow::Auto { scrollbar.max(kept) } else { gutter_width },
                if wider && along == Overflow::Auto { scrollbar } else { gutter_height },
            );
            if next == gutters {
                break record;
            }
            gutters = next;
        };
        // (Its rows are its own layout's: those of the containers nested in it go with it.)
        if banded {
            self.ws.drop_bands(node).map_err(|error| self.fail(node, error))?;
        }
        // The room before its content: `both-edges`, as much as after it; and in a vertical writing mode, the bars being at
        // the box's right and bottom whatever it is, that of one at the start of its lines or of its blocks (Edge 159,
        // probed: an `overflow: scroll` `vertical-rl` box's first line is left of its bar), as a window's is.
        let at_end = self.frame.is_vertical() || style.scrollbar_gutter.on_right;
        let start = |reversed: bool, gutter: f64| at_end && reversed && gutter > 0.0;
        let across = if kept > scrollbar || start(self.frame.inline_reversed(), gutters.0) { scrollbar } else { 0.0 };
        let down = if start(self.frame.block_reversed(), gutters.1) { scrollbar } else { 0.0 };
        let record = if (across, down) == (0.0, 0.0) { record } else { self.shifted_whole(record, across, down)? };
        // A flex or grid scroll container's baselines do not leave its border box either, nor those of one that its
        // containment made shorter (Chromium 152, WPT css-contain `contain-size-scrollbars-002`).
        if style.overflow_y().scrollable() && (style.contain & contain::BLOCK_SIZE != 0 || matches!(style.display, Display::Flex | Display::Grid)) {
            self.clamp_baselines(record)?;
        }
        // Layout containment: it has no baseline, its container takes one from its edges.
        if style.contain & contain::NO_BASELINE != 0 {
            let laid = &mut self.ws.records[record as usize];
            (laid.baseline, laid.last) = (f64::NAN, NONE);
        }
        // A width the content gave, outside a keyword limit: laid out again at the limit.
        if !sized && let Some(limits) = limits {
            let laid = self.ws.records[record as usize].width;
            let limited = within(laid, limits);
            if limited != laid {
                return self.compute_core(
                    node,
                    depth,
                    cb_width,
                    cb_height,
                    Some(limited),
                    forced_height,
                    None,
                    limit_height,
                    collapse,
                    indefinite_height,
                );
            }
        }
        // A height the content gave, outside a `stretch` limit in the room found above (the box's own layout knows
        // only its containing block's, margins and all): laid out again at the limit.
        let limited = {
            let own = self.style(node);
            own.min_height == Length::Stretch || own.max_height == Length::Stretch
        };
        let limited = limited && room_height.is_some() && style.display != Display::Table;
        // The body of a quirks-mode document (`margin_trim::FILLS`) fills its room as a flex or grid container too; a
        // block does so as it is laid out (`fill_room`). Its content makes a grid or a column taller than that, not a
        // row; and a column's items stay where its content's height puts them (Edge 159, probed).
        let filled = (style.margin_trim & margin_trim::FILLS != 0
            && matches!(style.display, Display::Flex | Display::Grid)
            && style.height.is_auto()
            && !self.frame.is_vertical())
            .then_some(cb_height.or(self.filled))
            .flatten();
        if (limited || filled.is_some()) && height.is_none() && self.measuring != node {
            let laid = self.ws.records[record as usize].height;
            let column = style.display == Display::Flex && !is_row(&style);
            let least = if column || style.display == Display::Grid { laid } else { extra_height };
            let kept = filled.is_some() && column;
            let filled = filled.map_or(laid, |room| {
                least.max(room - style.margin.resolve(self.edge_basis(node, cb_width)).vertical())
            });
            let limited = clamp_dimension(filled, &style, false, cb_height, extra_height);
            if kept && limited >= laid {
                self.ws.records[record as usize].height = limited;
                return Ok(record);
            }
            if limited != laid {
                if roomed == node {
                    self.room = (node, room_width, room_height);
                }
                return self.compute_core(
                    node,
                    depth,
                    cb_width,
                    cb_height,
                    forced_width,
                    Some(limited),
                    limit_width,
                    None,
                    collapse,
                    indefinite_height,
                );
            }
        }
        Ok(record)
    }

    /// Whether a laid-out box's content goes past its scrollport, across and down: a leaf's content (as measured)
    /// past its content box; a container's children past its padding box less its scrollbars, in-flow children
    /// with the box's end padding after them (Chromium's scrollable overflow; what overflows above or to the left
    /// cannot be scrolled to, and counts for nothing).
    fn overflows(
        &mut self,
        record: u32,
        style: &Style,
        padding: Edges,
        (gutter_width, gutter_height): (f64, f64),
    ) -> (bool, bool) {
        let laid = self.ws.records[record as usize];
        let right_edge = laid.width - style.border.right - gutter_width + EPSILON;
        let bottom_edge = laid.height - style.border.bottom - gutter_height + EPSILON;
        if laid.child_count == 0 {
            return self.leaf_overflows(&laid, style, padding, (right_edge, bottom_edge));
        }
        let (mut right, mut bottom) = (0.0f64, 0.0f64);
        let (mut left, mut top) = (INFINITY, INFINITY);
        // A box that contains its fixed descendants scrolls them; the root, the window, does not. One that is no
        // containing block does not scroll the absolute boxes in it.
        let holds = Holds {
            fixed: laid.node != self.root && self.contains_fixed(laid.node),
            absolute: self.holds_absolutes(laid.node),
        };
        // A viewport whose root element stacks its blocks from the right (`block`) scrolls to what overflows its left
        // edge: its content starts at the right.
        let mut from_right = false;
        let inner_width =
            (laid.width - style.border.horizontal() - padding.horizontal() - gutter_width).max(0.0);
        let inner_height = (style.height != Length::Auto).then(|| {
            (laid.height - style.border.vertical() - padding.vertical() - gutter_height).max(0.0)
        });
        for index in 0..laid.child_count as usize {
            let child =
                self.ws.records[self.ws.record_children[laid.children as usize + index] as usize];
            let in_flow = !self
                .source
                .style(self.source_of(child.node))
                .position
                .out_of_flow();
            from_right |= in_flow
                && laid.node == self.root
                && self.orthogonal(child.node)
                && self.frame_of(child.node).block_reversed();
            if self.out_of_scroll(&child, holds) {
                continue;
            }
            let (reach_x, reach_y) = self.reach(&child, 0, holds);
            // An out-of-flow box with nothing to show in one axis (no width or no height, its descendants' too) is an
            // empty rectangle: it adds nothing (Chromium `ScrollableOverflowCalculator::AddOverflow` unites the
            // children's rectangles and an empty one is left out; Edge 158, WPT CSS2 `positioning/abspos-zero-width-
            // 001`: a `width: 0; height: 2000px` absolute box gives the page no scrollbar).
            if !in_flow && (reach_x - child.x <= EPSILON || reach_y - child.y <= EPSILON) {
                continue;
            }
            right = f64::max(right, reach_x);
            bottom = f64::max(bottom, reach_y);
            left = f64::min(left, child.x);
            top = f64::min(top, child.y);
            let child_style = self.style(child.node);
            if child_style.position.out_of_flow() {
                continue;
            }
            let (end_x, end_y) = self.in_flow_end(&child, (inner_width, inner_height), padding);
            right = f64::max(right, end_x);
            bottom = f64::max(bottom, end_y);
        }
        let (reverse_x, reverse_y) = flex_reversed_axes(style);
        (
            right > right_edge || ((reverse_x || from_right) && left < style.border.left - EPSILON),
            bottom > bottom_edge || (reverse_y && top < style.border.top - EPSILON),
        )
    }

    /// What an in-flow child gives its container's scrollable overflow by its own box, right and bottom, in the container's
    /// border box; the container's content box is `inner` wide and high (None when it is the content's).
    ///
    /// The end padding goes after the in-flow children's bounds (Chromium 158 `box_fragment_builder.cc`,
    /// `BoxFragmentBuilder::AddChild`, the inflow bounds; `scrollable_overflow_calculator.cc`, `Result`): a
    /// child's box where it is before `position: relative` moves it, with its end margins, a negative one
    /// pulling the bounds in by the box's size at most. In the block axis the margin is the one its bottom
    /// margin collapses into, its last descendants' with it (Edge 158, WPT css-overflow
    /// `overflow-negative-margin`: a 100 high child with a -10 margin and 10 of padding after it fills a 100
    /// high scroller without a scrollbar; `overflow-negative-margin-dynamic`: so does one with a margin of 10
    /// around a 100 high child with a margin of -20). In the inline axis it is the block-level child's own
    /// (`scrollable-overflow-padding`).
    fn in_flow_end(&mut self, child: &BoxRecord, inner: (f64, Option<f64>), padding: Edges) -> (f64, f64) {
        let style = self.style(child.node);
        let (moved_x, moved_y) = style.relative_offset(Some(inner.0), inner.1);
        let collapse = self.collapse_of(child);
        let end = if child.collapse == NONE || collapse.through { child.margins.bottom } else { collapse.bottom.resolve() };
        let side = if style.inline { 0.0 } else { style.margin.resolve(Some(inner.0)).right };
        (
            child.x - moved_x + child.width + f64::max(side, -child.width) + padding.right,
            child.y - moved_y + child.height + f64::max(end, -child.height) + padding.bottom,
        )
    }

    /// Whether a measured leaf's content (as measured) goes past its content box, across and down, given the right
    /// and bottom edges of its scrollport. A leaf that is not measured has nothing to overflow with.
    fn leaf_overflows(
        &mut self,
        laid: &BoxRecord,
        style: &Style,
        padding: Edges,
        (right_edge, bottom_edge): (f64, f64),
    ) -> (bool, bool) {
        if !self.is_measured(laid.node) {
            return (false, false);
        }
        let (content_width, content_height) = self.content;
        let left = style.border.left + padding.left;
        let top = style.border.top + padding.top;
        // A word longer than the content box goes past it.
        let content_width = self
            .overflow_reach(laid)
            .map_or(content_width, |reach| f64::max(content_width, reach - left));
        (
            left + content_width + padding.right > right_edge,
            top + content_height + padding.bottom > bottom_edge,
        )
    }

    /// The right and bottom edges of a placed box's scrollable overflow, in its parent's coordinates: its border
    /// box, and what its descendants reach when it does not clip them (`overflow: visible`, or an absolute box whose
    /// containing block is above it).
    fn reach(&mut self, record: &BoxRecord, depth: usize, holds: Holds) -> (f64, f64) {
        let (mut right, mut bottom) = (record.x + record.width, record.y + record.height);
        if depth >= MAX_FLEX_DEPTH {
            return (right, bottom);
        }
        // An axis the box clips keeps what is inside within its own box on that axis only (`overflow-x: clip` beside
        // `overflow-y: visible`; Blink: `ScrollableOverflowCalculator::ScrollableOverflowForPropagation`,
        // core/layout/scrollable_overflow_calculator.cc). The style is physical, the record in the frame being laid
        // out.
        let (clips_x, clips_y) = {
            let (x, y) = self.source.style(self.source_of(record.node)).clip_axes();
            if self.frame.is_vertical() { (y, x) } else { (x, y) }
        };
        let own_holds = self.holds_absolutes(record.node);
        let escaped = if (clips_x || clips_y) && holds.absolute && !own_holds {
            self.escaped(record, depth, holds)
        } else {
            (f64::NEG_INFINITY, f64::NEG_INFINITY)
        };
        if clips_x && clips_y {
            return (f64::max(right, escaped.0), f64::max(bottom, escaped.1));
        }
        let (own_right, own_bottom) = (right, bottom);
        let holds = Holds {
            fixed: holds.fixed || self.contains_fixed(record.node),
            absolute: holds.absolute || own_holds,
        };
        // A box in another frame holds its children in its own (`frame.rs`): what they reach there, turned into
        // the frame the box is placed in.
        let outer = self.frame;
        let inner = if self.uniform {
            outer
        } else {
            self.frame_of(record.node)
        };
        if inner != outer {
            let (x, y, width, height) = self.reach_across(record, depth, holds, inner);
            right = f64::max(right, record.x + x + width);
            bottom = f64::max(bottom, record.y + y + height);
        } else {
            // Text that does not fit its box overflows it.
            if record.child_count == 0
                && let Some(reach) = self.overflow_reach(record)
            {
                right = f64::max(right, record.x + reach);
            }
            let (children_right, children_bottom) =
                self.children_reach(record, depth, holds, (f64::NEG_INFINITY, f64::NEG_INFINITY));
            right = f64::max(right, record.x + children_right);
            bottom = f64::max(bottom, record.y + children_bottom);
        }
        if clips_x {
            right = own_right;
        }
        if clips_y {
            bottom = own_bottom;
        }
        (f64::max(right, escaped.0), f64::max(bottom, escaped.1))
    }

    /// The farthest right and bottom edges, in its parent's coordinates, of the absolute boxes in a placed box that
    /// clips but is not their containing block: they are out of its clip (CSS 2 §11.1.1). What a box in another frame
    /// than the one being laid out holds is left out.
    #[inline(never)]
    fn escaped(&mut self, record: &BoxRecord, depth: usize, holds: Holds) -> (f64, f64) {
        let (mut right, mut bottom) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        if depth >= MAX_FLEX_DEPTH
            || !self.source.may_hold_absolutes(self.source_of(record.node))
            || (!self.uniform && self.frame_of(record.node) != self.frame)
        {
            return (right, bottom);
        }
        for index in 0..record.child_count as usize {
            let child =
                self.ws.records[self.ws.record_children[record.children as usize + index] as usize];
            let (child_right, child_bottom) = if self.own_style(child.node).position == Position::Absolute {
                let reach = self.reach(&child, depth + 1, holds);
                // An empty box adds nothing (as in `overflows`).
                if reach.0 - child.x <= EPSILON || reach.1 - child.y <= EPSILON {
                    continue;
                }
                reach
            } else if self.holds_absolutes(child.node) {
                continue;
            } else {
                self.escaped(&child, depth + 1, holds)
            };
            right = f64::max(right, record.x + child_right);
            bottom = f64::max(bottom, record.y + child_bottom);
        }
        (right, bottom)
    }

    /// What the children of a box in another frame than the one being laid out reach in the box's own frame, turned
    /// into a rectangle in the frame it is placed in, relative to the box.
    fn reach_across(
        &mut self,
        record: &BoxRecord,
        depth: usize,
        holds: Holds,
        inner: frame::Frame,
    ) -> (f64, f64, f64, f64) {
        let outer = self.frame;
        let turned = |(width, height): (f64, f64), frame: frame::Frame| {
            if frame.is_vertical() {
                (height, width)
            } else {
                (width, height)
            }
        };
        let physical = turned((record.width, record.height), outer);
        self.frame = inner;
        let (inner_right, inner_bottom) =
            self.children_reach(record, depth, holds, turned(physical, inner));
        self.frame = outer;
        frame::logical_rect(
            frame::physical_rect((0.0, 0.0, inner_right, inner_bottom), inner, physical),
            outer,
            physical,
        )
    }

    /// The farthest right and bottom edges, from `(right, bottom)` on, that the children of a placed box reach in
    /// its coordinates, leaving out the ones fixed to the window and the absolute ones whose containing block is above
    /// the scroll container measured.
    fn children_reach(
        &mut self,
        record: &BoxRecord,
        depth: usize,
        holds: Holds,
        (mut right, mut bottom): (f64, f64),
    ) -> (f64, f64) {
        for index in 0..record.child_count as usize {
            let child =
                self.ws.records[self.ws.record_children[record.children as usize + index] as usize];
            if self.out_of_scroll(&child, holds) {
                continue;
            }
            let (child_right, child_bottom) = self.reach(&child, depth + 1, holds);
            // An empty out-of-flow box adds nothing (as in `overflows`).
            if (child_right - child.x <= EPSILON || child_bottom - child.y <= EPSILON)
                && self.source.style(self.source_of(child.node)).position.out_of_flow()
            {
                continue;
            }
            right = f64::max(right, child_right);
            bottom = f64::max(bottom, child_bottom);
        }
        (right, bottom)
    }

    /// Whether `node` is the containing block of the absolute boxes in it for what they overflow: a positioned box, the
    /// root, or a box with a transformation.
    #[inline(never)]
    fn holds_absolutes(&self, node: u32) -> bool {
        self.own_style(node).position != Position::Static
            || node == self.root
            || self.source.contains_positioned(self.source_of(node))
    }

    /// Whether the box of `record` is out of what the scroll container whose overflow is measured scrolls: an absolute
    /// box whose containing block is above that container (none that `holds` absolute boxes is met from it on), or a box
    /// fixed to the window: a `position: fixed` box with no box that contains fixed
    /// ones (a transformed one, `Holds::fixed`) between it and the scroll container. That one
    /// does not scroll with anything, so it adds nothing to a scrollable overflow, the root's included (CSS Overflow
    /// 3 §2.2 counts the boxes a scroll container is the containing block's ancestor of; Edge 158 shows no scrollbar
    /// for WPT CSS2 `positioning/position-fixed-005`, a `height: 100%; top: 5em` fixed box, nor for css-position
    /// `position-fixed-overflow-print`, one 100vw wide at `left: 50%`).
    #[inline(never)]
    fn out_of_scroll(&self, record: &BoxRecord, holds: Holds) -> bool {
        (!holds.fixed && self.source.style(self.source_of(record.node)).position == Position::Fixed)
            || (!holds.absolute && self.own_style(record.node).position == Position::Absolute)
    }

    /// A measured leaf's record: its measurer's answer within its sizes and limits, its ratio, its baselines. Out of
    /// `lay_out_box`'s frame, which every tree level holds.
    #[inline(never)]
    fn lay_out_leaf(
        &mut self,
        node: u32,
        style: &Style,
        sizes: Sizing,
        (limit_width, limit_height): (Option<f64>, Option<f64>),
    ) -> Result<u32, PassError> {
        let Sizing {
            cb_width,
            cb_height,
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
            gutter_width,
            gutter_height,
            ..
        } = sizes;
        // The content box is what padding, border and scrollbars leave.
        let (inset_width, inset_height) =
            (extra_width + gutter_width, extra_height + gutter_height);
        let request = MeasureRequest {
            width: axis(width, limit_width, inset_width),
            height: axis(height, limit_height, inset_height),
        };
        let mut content = self.measure(node, request)?;
        // The request the content was last measured with.
        let mut asked = request;
        let natural_width = content.width + inset_width;
        let mut measured_height = height.unwrap_or(content.height + inset_height);
        // (A width given is within its limits already, the keyword ones too: `compute_core`.)
        let mut measured_width =
            width.unwrap_or_else(|| clamp_dimension(natural_width, style, true, cb_width, extra_width));
        if let (Some(ratio), None, None) = (style.aspect_ratio, width, height) {
            let limits =
                transferred_limits(style, true, ratio, cb_height, extra_height, extra_width);
            measured_width = clamp_dimension(
                limits.clamp(measured_width),
                style,
                true,
                cb_width,
                extra_width,
            );
        }
        measured_height =
            clamp_dimension(measured_height, style, false, cb_height, extra_height);
        // Max-width can constrain an initially unbounded leaf. Remeasure wrapping text at that width.
        if width.is_none() && measured_width < content.width + inset_width - EPSILON {
            let exact = MeasureAxis::new(
                MeasureMode::Exactly,
                (measured_width - inset_width).max(0.0),
            );
            asked = MeasureRequest {
                width: exact,
                ..request
            };
            content = self.measure(node, asked)?;
            if height.is_none() {
                measured_height = clamp_dimension(
                    content.height + inset_height,
                    style,
                    false,
                    cb_height,
                    extra_height,
                );
            }
        }
        // A ratio gives an automatic height from the used width, its limits included, whatever the measurer
        // answered (CSS 2.1 §10.4, as Edge 158: a 200 × 200 image under max-width: 100px is 100 × 100).
        if let (Some(ratio), None) = (style.aspect_ratio, height) {
            let from = transfer(
                measured_width,
                extra_width,
                extra_height,
                ratio,
                true,
                style.ratio_box(),
            );
            measured_height = clamp_dimension(from, style, false, cb_height, extra_height);
        }
        let size = Size {
            width: measured_width,
            height: measured_height,
        };
        let base = self.ws.results.len();
        let record = self.new_box(node, size, padding, margin, base, 0)?;
        let first = self.leaf_baseline(node);
        let mut lines_height = content.height;
        // Only a leaf with a first baseline has a last one.
        let last = if first.is_none() {
            None
        } else {
            match self.leaf_last_baseline(node, content.height) {
                // A height the request gave is enforced on the content box: the lines are as high as the
                // measurer makes them without one (text: at the same width; usually cached, from the layout
                // before stretching).
                Some(_) if asked.height.mode != MeasureMode::Undefined => {
                    let lines = self.measure(
                        node,
                        MeasureRequest {
                            height: MeasureAxis::new(MeasureMode::Undefined, 0.0),
                            ..asked
                        },
                    )?;
                    lines_height = lines.height;
                    self.leaf_last_baseline(node, lines.height)
                }
                last => last,
            }
            .or(first)
        };
        let (first, last) = self.turned_baselines(node, (first, last), lines_height);
        let [baseline, last_baseline] =
            [first, last].map(|baseline| baseline.map(|baseline| baseline + style.border.top + padding.top));
        // An empty block leaf lets margins collapse through it; content (a line box) does not.
        let through = style.display.is_block()
            && !blocks_collapse_through(style, padding, height, cb_height)
            && measured_height == 0.0
            && content.height == 0.0;
        let record_mut = &mut self.ws.records[record as usize];
        record_mut.baseline = baseline.unwrap_or(f64::NAN);
        if through {
            record_mut.flags |= THROUGH;
        }
        self.set_last_baseline(record, last_baseline)?;
        self.content = (content.width, content.height);
        Ok(record)
    }

    /// `compute_core`'s box once its sizes are known: a measured leaf, a block or a flex container, with its
    /// scrollbars' room; a measured leaf leaves `self.content` at its content's size.
    #[allow(clippy::too_many_arguments)]
    fn lay_out_box(
        &mut self,
        node: u32,
        depth: usize,
        style: &Style,
        sizes: Sizing,
        limit_width: Option<f64>,
        limit_height: Option<f64>,
        collapse: bool,
    ) -> Result<u32, PassError> {
        let Sizing {
            gutter_width,
            gutter_height,
            ..
        } = sizes;
        // Spanners inside columns go through the blocks the columns may split, no further (`span_width`).
        let outer_span = self.span_width;
        if outer_span.is_some() && !self.carries_spanners(node, style) {
            self.span_width = None;
        }
        let record = if self.is_measured(node) {
            self.lay_out_leaf(node, style, sizes, (limit_width, limit_height))?
        } else if style.display == Display::Table {
            let outer = self.clamp.take();
            let record = self.table(node, depth, sizes, limit_width);
            self.clamp = outer;
            let record = record?;
            self.place_math_table_baseline(node, record);
            record
        } else if style.display == Display::Grid {
            let outer = self.clamp.take();
            let record = self.grid(node, depth, sizes, limit_width);
            self.clamp = outer;
            record?
        } else if style.display == Display::Math {
            let outer = self.clamp.take();
            let record = self.math(node, depth, sizes, limit_width);
            self.clamp = outer;
            record?
        } else if style.display.is_block()
            || style.display.is_table_part()
            // A layout source never shows a `display: contents` node, but for a root: laid out as a block.
            || style.display == Display::Contents
        {
            let outer = (self.clamp, self.clamp_end);
            let entered = self.enter_clamp(style, sizes.height.is_none());
            let record = self.block(node, depth, sizes, limit_width, collapse);
            if entered {
                (self.clamp, self.clamp_end) = outer;
            }
            record?
        } else {
            let outer = self.clamp.take();
            let record = self.flex(node, depth, sizes, limit_width);
            self.clamp = outer;
            record?
        };
        if style.margin_trim & margin_trim::LINE_IF_EMPTY != 0
            && let Some(height) = self.empty_line_height(node, style, sizes, record)
        {
            let sizes = Sizing { height: Some(height), indefinite_height: true, ..sizes };
            return self.lay_out_box(node, depth, style, sizes, limit_width, limit_height, collapse);
        }
        // (An error ends the pass: nothing reads it after.)
        self.span_width = outer_span;
        let record_mut = &mut self.ws.records[record as usize];
        if gutter_width > 0.0 {
            record_mut.flags |= VERTICAL_BAR;
        }
        if gutter_height > 0.0 {
            record_mut.flags |= HORIZONTAL_BAR;
        }
        Ok(record)
    }

    /// The height of an editing host (`margin_trim::LINE_IF_EMPTY`) of auto height that nothing in flow is in, laid out
    /// lower than one of its lines: that line's, within its own limits.
    fn empty_line_height(&self, node: u32, style: &Style, sizes: Sizing, record: u32) -> Option<f64> {
        if sizes.height.is_some() || style.display == Display::Table {
            return None;
        }
        let strut = self.measurer.as_deref()?.strut(NodeId(self.source_of(node)))?;
        let line = strut.metrics?.height + sizes.extra_height + sizes.gutter_height;
        let line = clamp_dimension(line, style, false, sizes.cb_height, sizes.extra_height);
        let laid = self.ws.records[record as usize];
        let start = laid.children as usize;
        let empty = self.ws.record_children[start..start + laid.child_count as usize].iter().all(|&child| {
            let child = self.own_style(self.ws.records[child as usize].node);
            child.position.out_of_flow() || child.float != Float::None || child.display == Display::None
        });
        (empty && laid.height < line).then_some(line)
    }

    /// An `mtable` (MathML Core §3.5.1): its middle on the math axis, its baseline the axis height below it. Any other
    /// table keeps its own.
    fn place_math_table_baseline(&mut self, node: u32, record: u32) {
        if let Some(math) = self.source.math(self.source_of(node))
            && math.kind == crate::flex::MathKind::Table
        {
            let laid = &mut self.ws.records[record as usize];
            laid.baseline = laid.height / 2.0 + f64::from(math.params[0]);
            laid.last = NONE;
        }
    }

    /// Whether a box is in the formatting context of the block around it: in its line clamp.
    fn joins_clamp(&self, style: &Style) -> bool {
        style.display == Display::Block
            && !style.inline
            && !independent_context(style)
            && style.float == Float::None
            && !style.position.out_of_flow()
    }

    /// Sets the line clamp a block box lays its content out in, and whether it changed it (the caller puts the outer
    /// one back after). A line clamp counts the lines of its own formatting context: a clamping box with an
    /// automatic height opens one (`-webkit-line-clamp`), a block in it joins it, any other box lays its content
    /// out without.
    fn enter_clamp(&mut self, style: &Style, auto_height: bool) -> bool {
        let opens = style.line_clamp > 0 && auto_height;
        let joins = self.joins_clamp(style);
        if opens {
            self.clamp = Some(style.line_clamp);
            self.clamp_end = inline_run::ClampEnd { trims: style.text_box & text_box::END != 0, ..Default::default() };
        } else if !joins {
            self.clamp = None;
        }
        opens || !joins
    }

    /// A size-contained box's record with its automatic block size from `contain-intrinsic-size` (else nothing) and its
    /// padding, border and scrollbar: its children are laid out in it all the same. Apart from `compute_core`, whose
    /// frame every tree level holds.
    #[inline(never)]
    fn contain_height(
        &mut self,
        node: u32,
        record: u32,
        style: &Style,
        cb_height: Option<f64>,
        (extra, gutter): (f64, f64),
    ) -> Result<u32, PassError> {
        // (A grid was laid out in its own already: `grid_without_items`.)
        if self.is_measured(node) || style.display == Display::Grid {
            return Ok(record);
        }
        let laid = self.ws.records[record as usize];
        let content = contained(style, false).unwrap_or(0.0) + gutter;
        let height = clamp_dimension(content + extra, style, false, cb_height, extra);
        // A minimum or maximum that changes the height parts its last child's bottom margin from its own, as without
        // containment (Edge 159, WPT css-contain `contain-size-min-height-margin-001`).
        let apart = height != content + extra && laid.collapse != NONE && self.ws.collapses[laid.collapse as usize].adjoins_end;
        if height == laid.height && !apart {
            return Ok(record);
        }
        let mut held = BoxRecord { height, ..laid };
        // A box the containment gives a height no longer has its margins collapse through it: its parent counts it
        // (Edge 158, WPT css-sizing `contain-intrinsic-size-001`: a 222 high size-contained block makes its parent
        // 222 high, not 0 as an empty block would).
        let filled = height > 0.0;
        if filled {
            held.flags &= !THROUGH;
        }
        if held.collapse != NONE && (apart || filled && self.ws.collapses[held.collapse as usize].through) {
            let mut collapse = self.ws.collapses[held.collapse as usize];
            collapse.through &= !filled;
            if apart {
                (collapse.bottom, collapse.adjoins_end) = (MarginSet::of(laid.margins.bottom), false);
            }
            let index = self.ws.collapses.len();
            if index >= NONE as usize {
                return Err(allocation_failed());
            }
            self.ws.collapses.push(collapse)?;
            held.collapse = index as u32;
        }
        self.push_record(held)
    }

    /// The border-box height a box's `height` gives it before its limits, when it is definite: a length, or `stretch`
    /// in a containing block of definite height, as `compute_core` resolves it. What its ratio transfers to its
    /// intrinsic widths (CSS Sizing 4 §5.1; Chromium `length_utils.cc`, `ComputeMinAndMaxContentContributionInternal`
    /// and `ComputeReplacedSizeInternal`; Edge 158, WPT css-sizing `stretch/aspect-ratio-2`: a 30 x 60 canvas with
    /// `height: stretch; width: 1px; min-width: fit-content` in a 20 high block is 10 wide).
    fn definite_height(
        &self,
        node: u32,
        style: &Style,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Option<f64> {
        let basis = self.edge_basis(node, cb_width);
        let extra = extra_of(style, false, basis);
        if style.height != Length::Stretch {
            return dimension(style.height, cb_height, extra, style);
        }
        let insets = if style.position.out_of_flow() {
            style.inset.resolve_insets(cb_height).vertical()
        } else {
            0.0
        };
        let (top, bottom) = self.stretch_margins(node, style.margin.resolve(basis), false);
        cb_height.map(|cb| (cb - insets - top - bottom).max(extra))
    }

    /// The margins a box's `stretch` size leaves room for in its container's block axis: along its own block axis, or along
    /// its inline axis (`inline`) when its writing mode crosses its container's. Both, but in a block one at an edge of the
    /// block with no border or padding (it collapses through that edge).
    fn stretch_margins(&self, node: u32, margin: Edges, inline: bool) -> (f64, f64) {
        let (start, end) = if inline { (margin.left, margin.right) } else { (margin.top, margin.bottom) };
        // A box laid out across its container's frame (`across`) has its container's block axis along its lines (Edge 159,
        // WPT css-sizing `stretch/block-height-007`).
        if self.basis.is_some_and(|(root, _)| root == node) != inline {
            return (start, end);
        }
        let source = self.source;
        let own = self.style(self.source_of(node));
        // A block in an inline box is in the block container the inline is in, whose borders alone part the margins (Edge
        // 159, WPT css-sizing `stretch/block-height-011`).
        let mut parent_node = source.parent(self.source_of(node));
        while let Some(inline) = parent_node.filter(|&parent| self.inline_box(parent)) {
            parent_node = source.parent(inline);
        }
        let Some(parent_node) = parent_node else {
            return (start, end);
        };
        let parent = self.style(parent_node);
        // Margins collapse through the parent only for a box in its flow, in a block of its parent's formatting
        // context: not a float or an absolute box, not in the root, a flow root, a scroll container, a float or a
        // flex or grid item (Taffy `block_height_stretch_margins_*`).
        let item = source.parent(parent_node).is_some_and(|above| {
            matches!(source.style(above).display, Display::Flex | Display::Grid)
        });
        if own.float != Float::None
            || own.position.out_of_flow()
            || parent.display != Display::Block
            || independent_context(&parent)
            || parent.float != Float::None
            || parent.position.out_of_flow()
            || source.parent(parent_node).is_none()
            || item
        {
            return (start, end);
        }
        let separated = |border: f64, padding: Length| border != 0.0 || padding.value() != 0.0;
        let (before, after) = if inline {
            (separated(parent.border.left, parent.padding.left), separated(parent.border.right, parent.padding.right))
        } else {
            (separated(parent.border.top, parent.padding.top), separated(parent.border.bottom, parent.padding.bottom))
        };
        (if before { start } else { 0.0 }, if after { end } else { 0.0 })
    }

    /// The border-box height of a box whose `height` is a `calc-size()`, from the one its ratio or its container
    /// (`height`) or else its content gives it; the content's where only a limit is one (`compute_core` limits it then).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn calculated_height(
        &mut self,
        node: u32,
        depth: usize,
        style: &Style,
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        (width, height): (Option<f64>, Option<f64>),
        forced_height: Option<f64>,
        (limit_width, limit_height): (Option<f64>, Option<f64>),
        extra: f64,
        collapse: bool,
    ) -> Result<Option<f64>, PassError> {
        if self.measuring == node || forced_height.is_some() || style.display == Display::Table {
            return Ok(height);
        }
        let given = match height {
            Some(height) => height,
            None => {
                let outer = std::mem::replace(&mut self.measuring, node);
                let laid = self.compute_core(
                    node, depth, cb_width, cb_height, width, None, limit_width, limit_height, collapse, true,
                );
                self.measuring = outer;
                self.ws.records[laid? as usize].height
            }
        };
        let own = calculated(style.height, given, cb_height, extra, style);
        Ok(Some(clamp_dimension(own, style, false, cb_height, extra)))
    }

    /// Whether an `auto` width fills the room the box has: a block-level box in a block's flow, or an absolute box
    /// between two insets.
    fn auto_fills(&self, node: u32, style: &Style) -> bool {
        let source = self.source_of(node);
        if style.position.out_of_flow() {
            return !style.inset.left.is_auto() && !style.inset.right.is_auto();
        }
        !style.inline
            && style.float == Float::None
            && style.display != Display::Table
            && !self.source.is_replaced(source)
            && self
                .source
                .parent(source)
                .is_none_or(|parent| !matches!(self.style(parent).display, Display::Flex | Display::Grid))
    }

    /// The border-box width an `auto` width takes in the room its container has (`cb_width`), for a box that fills it: in a
    /// block's flow, or an item its column stretches. None for any other, which fits its content in that room (one whose lines
    /// are across its container's too).
    fn filled_width(&self, node: u32, style: &Style, cb_width: Option<f64>) -> Option<f64> {
        let limits = [style.min_width, style.max_width];
        if !style.width.is_auto() || style.aspect_ratio.is_some() || style.position.out_of_flow() || limits.iter().any(|limit| limit.of_content()) {
            return None;
        }
        let room = cb_width?;
        let parent = self.source.parent(self.source_of(node))?;
        if !self.uniform && self.frame_of(parent).is_vertical() != self.frame_of(node).is_vertical() {
            return None;
        }
        let margins = style.margin.resolve(self.edge_basis(node, cb_width));
        let width = if self.auto_fills(node, style) {
            (room - margins.horizontal()).max(0.0)
        } else {
            let parent = self.style(parent);
            if parent.display != Display::Flex || is_row(&parent) {
                return None;
            }
            initial_cross(&parent, style, Some(room), margins, false)?
        };
        let extra = extra_of(style, true, self.edge_basis(node, cb_width));
        Some(clamp_dimension(width.max(extra), style, true, cb_width, extra))
    }

    /// The border-box width a `calc-size()` gives a box; as a limit (`limits`), an `auto` one is 0, but for a box with a
    /// ratio, its min-content width (CSS Sizing 4 §5.1).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn calculated_width(
        &mut self,
        node: u32,
        depth: usize,
        length: Length,
        limits: bool,
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        extra: f64,
        room: Option<f64>,
    ) -> Result<Option<f64>, PassError> {
        let style = self.style(node);
        let size = match length.basis() {
            Some(Length::Auto) if limits && (style.aspect_ratio.is_none() || scrolls_along(&style, true)) => Some(extra),
            Some(Length::Auto) if limits => {
                Some(self.intrinsic_content(node, depth, true, true, cb_width, cb_height, None)? + extra + scroll_gutter(&style))
            }
            Some(Length::Auto) => {
                let ratio = style.aspect_ratio.is_some() && self.definite_height(node, &style, cb_width, cb_height).is_some();
                let keyword = if room.is_some() && !ratio && self.auto_fills(node, &style) { Length::Stretch } else { Length::FitContent };
                self.keyword_width(node, depth, keyword, (cb_width, cb_height), extra, room)?
            }
            Some(keyword) => self.keyword_width(node, depth, keyword, (cb_width, cb_height), extra, room)?,
            None => None,
        };
        Ok(size.map(|size| calculated(length, size, cb_width, extra, &style)))
    }

    /// The border-box width a size keyword gives a box: its min-content or max-content width, its fit-content width
    /// within `room`, or `room` itself (`stretch`; none without a definite room).
    fn keyword_width(
        &mut self,
        node: u32,
        depth: usize,
        keyword: Length,
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        extra: f64,
        room: Option<f64>,
    ) -> Result<Option<f64>, PassError> {
        if matches!(keyword, Length::CalcSize { .. }) {
            return self.calculated_width(node, depth, keyword, false, (cb_width, cb_height), extra, room);
        }
        let style = self.style(node);
        let gutter = scroll_gutter(&style);
        // A box with a ratio and a definite height: its intrinsic widths are the width the ratio gives (CSS Sizing 4
        // §5.1), as Edge 158 sizes `flex-basis: content` and the like.
        if let Some(ratio) = style.aspect_ratio
            && matches!(
                keyword,
                Length::MinContent | Length::MaxContent | Length::FitContent
            )
        {
            let extra_height = extra_of(&style, false, cb_width);
            if let Some(height) = self.definite_height(node, &style, cb_width, cb_height) {
                // From the used height, within its minimum and maximum (Chromium `BlockNode::ComputeMinMaxSizes`,
                // `layout/block_node.cc`: the initial fragment geometry's block size; Edge 158, WPT css-sizing
                // `aspect-ratio/block-aspect-ratio-032`: `aspect-ratio: 4/1; width: min-content; height: 300px;
                // max-height: 25px` is 100 wide).
                let height = clamp_dimension(height, &style, false, cb_height, extra_height);
                let height =
                    self.replaced_keyword_height(node, &style, None, height, cb_width, (extra, extra_height))?;
                let width = transfer(height, extra_height, extra, ratio, false, style.ratio_box());
                return Ok(Some(width.max(extra)));
            }
        }
        // A ratio and an indefinite height: the content sizes are within the height's limits the ratio transfers
        // (Chromium `BlockNode::ComputeMinMaxSizes`, its end, and `ComputeReplacedSizeInternal`,
        // `layout/length_utils.cc`; Edge 158, WPT css-sizing
        // `aspect-ratio/intrinsic-contribution-transferred-min-width-001`: `aspect-ratio: 1; min-height: 200px;
        // max-width: max-content` around 50 of content is 200 wide).
        let limits = match style.aspect_ratio {
            Some(ratio) if keyword != Length::Stretch => Some(transferred_limits(
                &style,
                true,
                ratio,
                cb_height,
                extra_of(&style, false, cb_width),
                extra,
            )),
            _ => None,
        };
        let content = |this: &mut Self, minimum: bool| -> Result<f64, PassError> {
            let size = this.intrinsic_content(node, depth, true, minimum, cb_width, cb_height, None)?
                + extra
                + gutter;
            Ok(limits.map_or(size, |limits| limits.clamp(size)))
        };
        Ok(match keyword {
            Length::MinContent => Some(content(self, true)?),
            Length::MaxContent => Some(content(self, false)?),
            Length::FitContent => {
                let max = content(self, false)?;
                Some(match room {
                    Some(room) if room < max => f64::max(room, content(self, true)?),
                    _ => max,
                })
            }
            Length::Stretch => room.map(|room| room.max(extra)),
            _ => None,
        })
    }

    /// The widths a box's keyword `min-width` and `max-width` give (none for one that is not a keyword).
    fn keyword_limits(
        &mut self,
        node: u32,
        depth: usize,
        style: &Style,
        cbs: (Option<f64>, Option<f64>),
        extra: f64,
        room: Option<f64>,
    ) -> Result<(Option<f64>, Option<f64>), PassError> {
        let (min, max) = (style.min_width, style.max_width);
        let low = if matches!(min, Length::CalcSize { .. }) {
            self.calculated_width(node, depth, min, true, cbs, extra, room)?
        } else if min.is_keyword() {
            self.keyword_width(node, depth, min, cbs, extra, room)?
        } else {
            None
        };
        let high = if max.is_keyword() {
            self.keyword_width(node, depth, max, cbs, extra, room)?
        } else {
            None
        };
        Ok((low, high))
    }

    /// A replaced box's definite `height` within its `min-content`, `max-content` or `fit-content` minimum and
    /// maximum heights, before its ratio makes a width of it: the keyword is the height the box has without its
    /// block lengths, its `width` (its natural one, within its limits, for none) through its ratio (Chromium
    /// `ComputeReplacedSizeInternal`, `layout/length_utils.cc`: `BlockSizeFunc` in
    /// `ReplacedSizeMode::kIgnoreBlockLengths`, `replaced_block` clamped before it gives the inline size; Edge 158,
    /// WPT css-sizing `aspect-ratio/replaced-element-047.tentative`: a 100 x 50 canvas with `aspect-ratio: 1; width:
    /// max-content; height: 0; min-height: max-content` is 100 x 100). Any other box's height as it is.
    #[inline(never)]
    fn replaced_keyword_height(
        &mut self,
        node: u32,
        style: &Style,
        width: Option<f64>,
        height: f64,
        cb_width: Option<f64>,
        (extra_width, extra_height): (f64, f64),
    ) -> Result<f64, PassError> {
        let content_keyword = |length: Length| {
            matches!(
                length,
                Length::MinContent | Length::MaxContent | Length::FitContent
            )
        };
        let Some(ratio) = style.aspect_ratio else {
            return Ok(height);
        };
        if !(content_keyword(style.min_height) || content_keyword(style.max_height))
            || self.measuring == node
            || !self.is_measured(node)
            || !self.source.is_replaced(self.source_of(node))
        {
            return Ok(height);
        }
        let width = match width {
            Some(width) => width,
            None => {
                let free = MeasureAxis::new(MeasureMode::Undefined, 0.0);
                self.measure(node, MeasureRequest { width: free, height: free })?.width + extra_width
            }
        };
        let width = clamp_dimension(width, style, true, cb_width, extra_width);
        let content = transfer(width, extra_width, extra_height, ratio, true, style.ratio_box());
        let mut value = height;
        if content_keyword(style.max_height) {
            value = value.min(content);
        }
        if content_keyword(style.min_height) {
            value = value.max(content);
        }
        Ok(value)
    }

    /// Ask the measurer, or answer from the leaf's cache: a measurer is deterministic, so a request it answered for
    /// this content is answered again without calling it (L5 calls it whenever its own caches miss). The list is
    /// kept most recently used first, so the answers every layout asks for (max- and min-content) stay in it.
    /// The measurer's answer in the frame's axes: replaced content (an image, a canvas) has a physical natural size,
    /// asked and given across in a vertical frame; text is measured along its lines, as it is laid out.
    fn measure(&mut self, node: u32, request: MeasureRequest) -> Result<Size, PassError> {
        let style = self.style(node);
        if style.contain != 0 {
            let size = self.measure_framed(node, request)?;
            return Ok(Size {
                width: constrain(contained(&style, true).unwrap_or(size.width), request.width),
                height: constrain(
                    contained(&style, false).unwrap_or(size.height),
                    request.height,
                ),
            });
        }
        self.measure_framed(node, request)
    }

    fn measure_framed(&mut self, node: u32, request: MeasureRequest) -> Result<Size, PassError> {
        if !self.uniform
            && self.frame.is_vertical()
            && self.source.is_replaced(self.source_of(node))
        {
            let turned = MeasureRequest {
                width: request.height,
                height: request.width,
            };
            let size = self.measure_physical(node, turned)?;
            return Ok(Size {
                width: size.height,
                height: size.width,
            });
        }
        self.measure_physical(node, request)
    }

    /// The measurer's answer a leaf already has for a request of these modes and sizes, moved to the front of its
    /// answers (the most recently used).
    fn cached_measure(&mut self, source: u32, modes: u8, sizes: [u64; 2]) -> Option<Size> {
        let head = self.ws.sources[source as usize].measures;
        let (mut previous, mut entry) = (NONE, head);
        while entry != NONE {
            let candidate = self.ws.measures[entry as usize];
            if candidate.modes == modes && candidate.sizes == sizes {
                if previous != NONE {
                    self.ws.measures[previous as usize].next = candidate.next;
                    self.ws.measures[entry as usize].next = head;
                    self.ws.sources[source as usize].measures = entry;
                }
                return Some(candidate.size);
            }
            previous = entry;
            entry = candidate.next;
        }
        None
    }

    fn measure_physical(&mut self, node: u32, request: MeasureRequest) -> Result<Size, PassError> {
        let source = self.source_of(node);
        let (modes, sizes) = measure_key(request);
        if let Some(size) = self.cached_measure(source, modes, sizes) {
            return Ok(size);
        }
        let id = NodeId(source);
        let size = match self.measurer.as_mut() {
            Some(measurer) => measurer.measure(id, request),
            None => return Err(self.fail(node, FlexError::MissingMeasurer)),
        };
        if !size.width.is_finite()
            || !size.height.is_finite()
            || size.width < 0.0
            || size.height < 0.0
        {
            return Err(self.fail(node, FlexError::InvalidMeasurement(id)));
        }
        // A replaced element keeps its natural size past the room it is offered (CSS 2.1 §10.3.2, §10.3.4; Edge 158 lays
        // an `<svg height="50">` without a width out 300 wide in a 288 wide block, WPT CSS2
        // `normal-flow/block-replaced-width-002`): a limit bounds only content that fits itself to it.
        let size = if self.source.is_replaced(source) {
            let natural = |value: f64, axis: MeasureAxis| match axis.mode {
                MeasureMode::AtMost => value,
                _ => constrain(value, axis),
            };
            Size {
                width: natural(size.width, request.width),
                height: natural(size.height, request.height),
            }
        } else {
            Size {
                width: constrain(size.width, request.width),
                height: constrain(size.height, request.height),
            }
        };
        let slots = self.ws.sources[source as usize];
        let mut count = slots.measure_count;
        if count >= MEASURES_PER_LEAF {
            // Drop the least recently used answer, the last one (it becomes garbage until the next era).
            let mut entry = slots.measures;
            for _ in 2..count {
                entry = self.ws.measures[entry as usize].next;
            }
            self.ws.measures[entry as usize].next = NONE;
            count -= 1;
        }
        let next = slots.measures;
        let index = self.ws.measures.len();
        if index >= NONE as usize {
            return Err(allocation_failed());
        }
        push(
            &mut self.ws.measures,
            MeasureEntry {
                modes,
                sizes,
                size,
                next,
            },
        )?;
        let slots = &mut self.ws.sources[source as usize];
        slots.measures = index as u32;
        slots.measure_count = count + 1;
        Ok(size)
    }

    /// C# `Place`: a copy of the box at (x, y) with the used margins; relative insets shift it.
    fn place(
        &mut self,
        record: u32,
        mut x: f64,
        mut y: f64,
        margins: Edges,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<u32, PassError> {
        crate::breaks::step();
        let placed = self.ws.records[record as usize];
        if self.own_style(placed.node).position == Position::Relative {
            let style = self.style(placed.node);
            x += style
                .inset
                .left
                .resolve(cb_width)
                .unwrap_or_else(|| -style.inset.right.resolve(cb_width).unwrap_or(0.0));
            y += style
                .inset
                .top
                .resolve(cb_height)
                .unwrap_or_else(|| -style.inset.bottom.resolve(cb_height).unwrap_or(0.0));
        }
        self.push_record(BoxRecord {
            x,
            y,
            margins,
            ..placed
        })
    }

    // ───────────────────────────── intrinsic sizing (IntrinsicSizing.cs) ─────────────────────────────

    /// Intrinsic contributions are kept apart from normal layout: indefinite percentages must not become definite
    /// because a max-content measurement happened to produce a number.
    fn intrinsic(
        &mut self,
        node: u32,
        depth: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, PassError> {
        let outer = std::mem::replace(&mut self.sized_from, self.fallbacks);
        let size = self.find_intrinsic(node, depth, row, minimum, cb_width, cb_height);
        self.sized_from = outer;
        size
    }

    fn find_intrinsic(
        &mut self,
        node: u32,
        depth: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, PassError> {
        if depth > MAX_FLEX_DEPTH {
            return Err(self.fail(node, FlexError::DepthLimit));
        }
        // A box in another writing mode contributes in its own: an inline size across is a block size there.
        if !self.uniform && self.frame_of(node) != self.frame {
            let outer = self.frame;
            let inner = self.frame_of(node);
            let saved = self.basis;
            // Along this frame's lines it contributes its block size, as wide along its own as its content is within its
            // room: laid out so, where that width is its content's to say, for the percentages in it are of it (Edge 159,
            // probed: `margin-right: 50%` in a vertical box 20 high, of a min-content one, is 10; WPT css-sizing
            // `ortho-writing-mode-001`).
            if row && inner.is_vertical() != outer.is_vertical() && !self.is_measured(node) {
                let own = self.style(node);
                if own.width.is_auto() && own.height.is_auto() && !own.replaced && own.aspect_ratio.is_none() && !matches!(own.display, Display::None | Display::Table) {
                    let record = self.across(node, depth, (cb_width, cb_height), (None, None), (None, None), false, false)?;
                    return Ok(self.ws.records[record as usize].width);
                }
            }
            self.frame = inner;
            let result = if inner.is_vertical() != outer.is_vertical() {
                self.basis = Some((node, cb_width));
                // Its contribution to the frame's inline size is its block size, laid out in the available inline size
                // it is laid out with (`across`): the fallback room where its containing block gives none. Along its
                // own inline axis (a column flex item's main size, a grid item's row contribution) it is its own
                // intrinsic inline size, its percentages unresolved where the containing block's block size is
                // indefinite (Edge 158, WPT css-flexbox `flex-minimum-height-flex-items-025`: `height: 100%` inside a
                // vertical item does not resolve against its `height: 200px`; `percentage-heights-003`). Chromium 158:
                // `block_node.cc` (`BlockNode::ComputeMinMaxSizes` lays an orthogonal root out only when asked in its
                // container's writing mode), `flex_layout_algorithm.cc` (`ConstructAndAppendFlexItems` asks an item
                // whose main axis is its inline axis in its own).
                let room = if row { cb_height.or_else(|| self.fallback_room(node, inner)) } else { cb_height };
                let size = self.intrinsic(node, depth, !row, minimum, room, cb_width);
                self.fallbacks = self.fallbacks.wrapping_add(u32::from(row && cb_height.is_none()));
                size
            } else {
                self.intrinsic(node, depth, row, minimum, cb_width, cb_height)
            };
            self.frame = outer;
            self.basis = saved;
            return result;
        }
        let cb_height = self.cell_height_for(node).or(cb_height);
        let key = intrinsic_key(&self.style(node), row, true, cb_width, cb_height);
        let (bits, present) = self.with_basis(node, key);
        let flags = u8::from(row) | (u8::from(minimum) << 1);
        if let Some(value) = self.lookup_intrinsic(node, flags, bits, present) {
            return Ok(value);
        }
        let style = self.style(node);
        if style.display == Display::None {
            return Ok(0.0);
        }
        let extra = extra_of(&style, row, self.edge_basis(node, cb_width));
        // A replaced box with a percentage width or maximum width contributes as if they resolved against zero to a
        // min-content width (CSS Sizing 3 §5.2.2, compressible replaced elements; Edge 158); a compressible form
        // control with a percentage width alone (`Style::compressible`: Chromium 158 keeps the width of an
        // `<input style="max-width: 100%">`, and of a `<select>` too).
        let compressible = row
            && minimum
            && ((self.source.is_replaced(self.source_of(node))
                && (style.width.has_percent() || style.max_width.has_percent()))
                || (style.compressible && style.width.has_percent()));
        let reference = if compressible {
            Some(0.0)
        } else if row {
            cb_width
        } else {
            cb_height
        };
        let specified = dimension(
            if row { style.width } else { style.height },
            reference,
            extra,
            &style,
        );
        // A collapsing table's own width makes a border box with its collapsed border and no padding (`table.rs`).
        let specified = match specified {
            Some(size) if row && style.display == Display::Table && style.table.collapse => {
                Some(self.collapsing_table_width(node, depth, size, reference)?)
            }
            other => other,
        };
        // A definite size, or the size its ratio gives, is the contribution: the content's would be thrown away.
        let transferred = match (specified, style.aspect_ratio) {
            (None, Some(ratio)) => {
                let other_extra = extra_of(&style, !row, self.edge_basis(node, cb_width));
                let other = if row {
                    self.definite_height(node, &style, cb_width, cb_height)
                } else {
                    dimension(style.width, cb_width, other_extra, &style)
                };
                // A replaced box's height within its content keyword limits first (WPT css-sizing
                // `keyword-sizes-for-intrinsic-contributions-002`).
                let other = match other {
                    Some(other) if row => Some(self.replaced_keyword_height(
                        node,
                        &style,
                        None,
                        other,
                        cb_width,
                        (extra, other_extra),
                    )?),
                    other => other,
                };
                other.map(|other| transfer(other, other_extra, extra, ratio, !row, style.ratio_box()))
            }
            _ => None,
        };
        let asked_minimum = minimum;
        // A min-content or max-content width contributes that size to both intrinsic sizes.
        let own = if row { style.width } else { style.height };
        let minimum = match (row, own.basis().unwrap_or(own)) {
            (true, Length::MinContent) => true,
            (true, Length::MaxContent) => false,
            _ => minimum,
        };
        let mut result = match specified.or(transferred) {
            Some(size) if row && specified.is_none() && self.measuring != node && !self.is_measured(node) => {
                self.ratio_width_floor(node, depth, &style, size, (cb_width, cb_height), extra)?
            }
            Some(size) => size,
            None => {
                let size = self
                    .intrinsic_content(node, depth, row, minimum, cb_width, cb_height, None)?
                    + extra
                    + if row { scroll_gutter(&style) } else { scroll_gutter_block(&style) };
                size + self.auto_bar(node, depth, &style, row, size, cb_width, cb_height)?
            }
        };
        // A ratio transfers the other axis's limits (CSS Sizing 4 §5.2.1): a min-height makes a min-width.
        if let (Some(ratio), None) = (style.aspect_ratio, specified) {
            let other = extra_of(&style, !row, self.edge_basis(node, cb_width));
            result = transferred_limits(
                &style,
                row,
                ratio,
                if row { cb_height } else { cb_width },
                other,
                extra,
            )
            .clamp(result);
        }
        let edges = if row && extra > 0.0 && style.display == Display::Table && style.table.collapse {
            self.collapsing_table_edges(node, depth, extra)?
        } else {
            extra
        };
        if matches!(own, Length::CalcSize { .. }) {
            result = calculated(own, result, None, edges, &style);
        }
        result = clamp_dimension(result, &style, row, reference, edges);
        // A compressible replaced box's keyword minimum is its content's own width all the same (Edge 159, WPT css-sizing
        // `replaced-percent-min-width-max-content`: a canvas with `width: 50%; min-width: max-content` contributes its
        // 100; Edge 158 made it 0).
        let keywords = !compressible || self.source.is_replaced(self.source_of(node));
        if row && keywords && (style.min_width.is_keyword() || style.max_width.is_keyword()) {
            // Without a room, `fit-content` is min-content for the min-content contribution and max-content for
            // the max-content one (Chromium `ComputeMinAndMaxContentContributionInternal`,
            // `FitContentMode::kMinContribution`; Edge 158, WPT css-sizing
            // `keyword-sizes-for-intrinsic-contributions`: a float around `width: 0; min-width: fit-content` in a
            // block of no width is as wide as its longest word).
            let mut limits = (None, None);
            for (length, limit) in [(style.min_width, &mut limits.0), (style.max_width, &mut limits.1)] {
                let keyword = match length {
                    Length::FitContent if asked_minimum => Length::MinContent,
                    length => length,
                };
                if matches!(keyword, Length::CalcSize { .. }) {
                    *limit = self.calculated_width(node, depth, keyword, true, (cb_width, cb_height), extra, None)?;
                } else if keyword.is_keyword() {
                    *limit = self.keyword_width(node, depth, keyword, (cb_width, cb_height), extra, None)?;
                }
            }
            result = within(result, limits);
        }
        // A table's width or maximum width never brings its contribution under its columns' minimums.
        if row && style.display == Display::Table && (specified.is_some() || !style.max_width.is_auto()) {
            result = result.max(self.table_floor(node, depth, extra)?);
        }
        self.store_intrinsic(node, flags, bits, present, result)?;
        Ok(result)
    }

    /// The vertical scrollbar an `overflow: auto` box with a definite or limited height has when it is `width` wide,
    /// for its inline size contribution: the bar's width when its content then overflows its height, else 0. Edge
    /// 158 lays the box out again with the bar and counts it (WPT css-overflow
    /// `inline-block-with-scrollable-descendant`: a 10 wide, 80 high content in a 79 high `overflow: auto` box
    /// contributes 25).
    #[allow(clippy::too_many_arguments)]
    fn auto_bar(
        &mut self,
        node: u32,
        depth: usize,
        style: &Style,
        row: bool,
        width: f64,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, PassError> {
        if !row
            || style.overflow_y() != Overflow::Auto
            || style.scrollbar_width <= 0.0
            || style.scrollbar_gutter.stable
            || self.cells > 0
        {
            return Ok(0.0);
        }
        let extra = extra_of(style, false, self.edge_basis(node, cb_width));
        let limited = dimension(style.height, cb_height, extra, style).is_some()
            || dimension(style.max_height, cb_height, extra, style).is_some();
        if !limited {
            return Ok(0.0);
        }
        let record = self.compute(
            node,
            depth,
            cb_width,
            cb_height,
            Some(width),
            None,
            None,
            None,
            false,
            false,
        )?;
        Ok(
            if self.ws.records[record as usize].flags & VERTICAL_BAR != 0 {
                style.scrollbar_width
            } else {
                0.0
            },
        )
    }

    fn lookup_intrinsic(&mut self, node: u32, flags: u8, bits: [u64; 2], present: u8) -> Option<f64> {
        // A subgrid's sizes follow its parent's placement, which the key does not hold.
        if self.subgridded(node) {
            return None;
        }
        let mut entry = self.heads(node).intrinsic;
        while entry != NONE {
            let candidate = &self.ws.intrinsic_entries[entry as usize];
            let (measured, roomed) = (candidate.flags & MEASURED_SIZE != 0, candidate.flags & ROOMED_SIZE != 0);
            if candidate.flags & !(MEASURED_SIZE | ROOMED_SIZE) == flags
                && candidate.present == present
                && candidate.key == bits
                && (!measured || self.measuring_blocks.0)
            {
                let value = candidate.value;
                self.measuring_blocks.1 |= measured;
                self.fallbacks = self.fallbacks.wrapping_add(u32::from(roomed));
                return Some(value);
            }
            entry = candidate.next;
        }
        None
    }

    fn store_intrinsic(
        &mut self,
        node: u32,
        flags: u8,
        bits: [u64; 2],
        present: u8,
        value: f64,
    ) -> Result<(), PassError> {
        if self.subgridded(node) {
            return Ok(());
        }
        #[cfg(test)]
        FOUND.set(FOUND.get() + 1);
        self.ws.roomed_sizes |= self.fallbacks != self.sized_from;
        let next = self.heads(node).intrinsic;
        let index = self.ws.intrinsic_entries.len();
        if index >= NONE as usize {
            return Err(allocation_failed());
        }
        self.ws.intrinsic_entries.push(IntrinsicEntry {
            key: bits,
            present,
            flags: flags
                | if self.measuring_blocks.1 { MEASURED_SIZE } else { 0 }
                | if self.fallbacks != self.sized_from { ROOMED_SIZE } else { 0 },
            value,
            next,
        })?;
        self.heads_mut(node).intrinsic = index as u32;
        Ok(())
    }

    /// `known_height`, when given, is the box's inner height for its children's percentages, in place of what its
    /// style gives (a block box whose height its parent decided).
    #[allow(clippy::too_many_arguments)]
    fn intrinsic_content(
        &mut self,
        node: u32,
        depth: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        known_height: Option<f64>,
    ) -> Result<f64, PassError> {
        // A box in another writing mode is measured in its own (`intrinsic`): along its container's lines, one across them
        // has its block size (Edge 159, WPT css-flexbox `intrinsic-width-orthogonal-writing-mode`: the automatic minimum
        // of a vertical item in a row is its lines' 20, not its longest word). Not a table, whose own block size would
        // count there, and is no part of its minimum (`table_item_floor`; `table-as-item-specified-width-vertical`).
        if !self.uniform && self.frame_of(node) != self.frame && self.own_style(node).display != Display::Table {
            return self.intrinsic_content_across(node, depth, row, minimum, (cb_width, cb_height), known_height);
        }
        let outer = std::mem::replace(&mut self.sized_from, self.fallbacks);
        let content = self.intrinsic_content_of(node, depth, row, minimum, cb_width, cb_height, known_height);
        self.sized_from = outer;
        let content = content?;
        let Some(multicol) = self.multicol_of(node).filter(|_| row) else { return Ok(content) };
        let style = self.style(node);
        // (A `contain-intrinsic-width` is the columns' and their gaps', WPT css-sizing `contain-intrinsic-size-031`.)
        if style.contain & contain::INLINE_SIZE != 0 && matches!(style.contain_intrinsic_width, Length::Points(_)) {
            return Ok(content);
        }
        Ok(multicol::intrinsic_width(&multicol, &style, content, minimum))
    }

    /// [`Self::intrinsic_content`] of a box whose frame is not the pass's, in the box's.
    #[inline(never)]
    fn intrinsic_content_across(
        &mut self,
        node: u32,
        depth: usize,
        row: bool,
        minimum: bool,
        (cb_width, cb_height): (Option<f64>, Option<f64>),
        known_height: Option<f64>,
    ) -> Result<f64, PassError> {
        let (outer, saved) = (self.frame, self.basis);
        let inner = self.frame_of(node);
        let swap = inner.is_vertical() != outer.is_vertical();
        self.frame = inner;
        let result = if swap {
            self.basis = Some((node, cb_width));
            let room = if row { cb_height.or_else(|| self.fallback_room(node, inner)) } else { cb_height };
            let size = self.intrinsic_content(node, depth, !row, minimum, room, cb_width, None);
            self.fallbacks = self.fallbacks.wrapping_add(u32::from(row && cb_height.is_none()));
            size
        } else {
            self.intrinsic_content(node, depth, row, minimum, cb_width, cb_height, known_height)
        };
        self.frame = outer;
        self.basis = saved;
        result
    }

    /// [`Self::intrinsic_content`] of the box's content as one column.
    #[allow(clippy::too_many_arguments)]
    fn intrinsic_content_of(
        &mut self,
        node: u32,
        depth: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        known_height: Option<f64>,
    ) -> Result<f64, PassError> {
        let style = self.style(node);
        // A compressible form control with a percentage width has no min-content width of its own, whatever its
        // `contain-intrinsic-width` (Blink: the minimum of a text field's, a text area's or a menu list's intrinsic
        // widths is 0 then): a flex item's content size suggestion is its border and padding, and the length beside the
        // percentage (Edge 159, WPT css-flexbox `flex-item-compressible-001`: `width: calc(140px + 100%)` is at least 140).
        if row && minimum && style.compressible && style.width.has_percent() {
            let extra = extra_of(&style, true, self.edge_basis(node, cb_width));
            let length = dimension(style.width, Some(0.0), extra, &style).unwrap_or(extra);
            return Ok((length - extra).max(0.0));
        }
        // Size containment: the content is as if there were none (or as `contain-intrinsic-size` says).
        if let Some(size) = contained(&style, row) {
            if row && style.display == Display::Grid && !matches!(style.contain_intrinsic_width, Length::Points(_)) {
                return self.contained_grid_width(node, depth, minimum, (cb_width, cb_height));
            }
            return Ok(size);
        }
        if self.is_measured(node) {
            let along = MeasureAxis::new(
                if minimum {
                    MeasureMode::MinContent
                } else {
                    MeasureMode::Undefined
                },
                0.0,
            );
            let extra_other = extra_of(&style, !row, self.edge_basis(node, cb_width));
            let other_reference = if row { cb_height } else { cb_width };
            // The leaf is measured at its definite cross size, within its min and max sizes (Chromium measures
            // `width: 100%; max-width: 200px` text at 200).
            let other = dimension(
                if row { style.height } else { style.width },
                other_reference,
                extra_other,
                &style,
            )
            .map(|other| clamp_dimension(other, &style, !row, other_reference, extra_other));
            // (A replaced one's height within its content keyword limits too.)
            let other = match other {
                Some(height) if row => {
                    let extra = extra_of(&style, true, self.edge_basis(node, cb_width));
                    Some(self.replaced_keyword_height(node, &style, None, height, cb_width, (extra, extra_other))?)
                }
                other => other,
            };
            // A block size is measured within the inline space the leaf has: its containing block's width, less
            // its margins and within its own maximum, as Chromium lays text out before sizing its container.
            let limit = if row {
                None
            } else {
                cb_width.map(|width| {
                    let available =
                        width - sum(style.margin.resolve(self.edge_basis(node, cb_width)), true);
                    let maximum = dimension(style.max_width, cb_width, extra_other, &style);
                    f64::min(available, maximum.unwrap_or(INFINITY)).max(0.0)
                })
            };
            let across = axis(
                other,
                limit,
                extra_other + if row { scroll_gutter_block(&style) } else { scroll_gutter(&style) },
            );
            let request = if row {
                MeasureRequest {
                    width: along,
                    height: across,
                }
            } else {
                MeasureRequest {
                    width: across,
                    height: along,
                }
            };
            let size = self.measure(node, request)?;
            return Ok(if row { size.width } else { size.height });
        }
        // The content size of a container, cached apart from its contribution: an item's automatic minimum
        // asks for it on every layout of its parent, and recomputing it would walk all the item's children.
        // Measured leaves are not cached here, so measurer calls stay exactly those L5 makes.
        let (mut bits, mut present) = intrinsic_key(&style, row, false, cb_width, cb_height);
        let mut flags = CONTENT | u8::from(row) | (u8::from(minimum) << 1);
        if let Some(known) = known_height {
            bits[1] = if known == 0.0 { 0 } else { known.to_bits() };
            // (Its containing block's beside it, which its `stretch` and its percentages read all the same.)
            if percent_of_height(&style) || reads_room(&style, false) {
                bits[1] = beside(bits[1], cb_height);
            }
            present |= 2;
            flags |= KNOWN_HEIGHT;
        }
        let (bits, present) = self.with_basis(node, (bits, present));
        if let Some(value) = self.lookup_intrinsic(node, flags, bits, present) {
            return Ok(value);
        }
        let extra_width = extra_of(&style, true, self.edge_basis(node, cb_width));
        let extra_height = extra_of(&style, false, self.edge_basis(node, cb_width));
        // The inner width the children see: the definite width within the min and max widths; for a block size
        // with an auto width, the containing block's width the container fills (less its margins).
        // A content keyword width is the width its block size is measured at (Edge 158, WPT css-sizing
        // `keyword-sizes-on-flex-item-002`: a column's item with `width: max-content` around two words is one line
        // high, 30, whatever the column's width; Chromium lays the item out at its resolved inline size,
        // `ResolveInlineLengthInternal`, `layout/length_utils.cc`).
        let keyword_width = if !row && style.width.of_content() {
            let margins = sum(style.margin.resolve(self.edge_basis(node, cb_width)), true);
            let room = cb_width.map(|width| (width - margins).max(0.0));
            self.keyword_width(node, depth, style.width, (cb_width, cb_height), extra_width, room)?
        } else {
            None
        };
        // Its content's own width is not measured in its width, which would only find it again: its children's
        // percentages are of a width not known yet, as `auto` (CSS Sizing 3 §5.2.1; Chromium 158, react.dev's search
        // field: a `width: 100%` button in a `flex: 1 1 0%; width: 100%` item makes no minimum of the whole row).
        let inner_width = (!row)
            .then(|| dimension(style.width, cb_width, extra_width, &style))
            .flatten()
            .or(keyword_width)
            .or_else(|| {
                (!row).then_some(cb_width).flatten().map(|width| {
                    (width - sum(style.margin.resolve(self.edge_basis(node, cb_width)), true))
                        .max(extra_width)
                })
            })
            .map(|width| {
                (clamp_dimension(width, &style, true, cb_width, extra_width)
                    - extra_width
                    - scroll_gutter(&style))
                .max(0.0)
            });
        let inner_height = match known_height {
            Some(known) if known.is_nan() => None,
            Some(known) => Some(known),
            None if style.anonymous || passes_height(&style) => cb_height,
            None => dimension(style.height, cb_height, extra_height, &style)
                .map(|height| (height - extra_height - scroll_gutter_block(&style)).max(0.0)),
        };
        if style.display == Display::Table {
            let value = self.table_content(node, depth, row, minimum, cb_width, cb_height)?;
            self.store_intrinsic(node, flags, bits, present, value)?;
            return Ok(value);
        }
        if style.display == Display::Grid {
            let value = self.grid_content(node, depth, row, minimum, cb_width, cb_height)?;
            self.store_intrinsic(node, flags, bits, present, value)?;
            return Ok(value);
        }
        // A MathML box never breaks: its min- and max-content sizes are its laid-out content's.
        if style.display == Display::Math {
            let record = self.compute(
                node, depth, cb_width, cb_height, None, None, None, None, false, false,
            )?;
            let laid = self.ws.records[record as usize];
            let size = if row { laid.width } else { laid.height };
            let value = (size - extra_of(&style, row, cb_width)).max(0.0);
            self.store_intrinsic(node, flags, bits, present, value)?;
            return Ok(value);
        }
        // A row's block size at a known width includes every flex line and the gaps between them.
        // Using the tallest item alone lets a short column shrink a wrapping row below its contents.
        // Measure each item at the width it flexes to: a wrapping
        // text that shares the row with a button is as high as its lines there, not at the whole row's width
        // (Chromium lays a flex container out for its block size; Edge 158, Kassina's natif-repro 11: a card whose
        // description wraps in a column that overflows keeps its two lines, 67 high, not 52).
        if !row
            && style.display == Display::Flex
            && is_row(&style)
            && style.height.is_auto()
            && style.min_height.is_auto()
            && dimension(style.max_height, cb_height, extra_height, &style).is_none()
            && inner_width.is_some()
            && known_height.is_none_or(f64::is_nan)
        {
            let width = inner_width.unwrap_or(0.0) + extra_width + scroll_gutter(&style);
            let record =
                self.compute(node, depth, cb_width, None, Some(width), None, None, None, false, true)?;
            let laid = self.ws.records[record as usize].height;
            let value = (laid - extra_height - scroll_gutter_block(&style)).max(0.0);
            self.store_intrinsic(node, flags, bits, present, value)?;
            return Ok(value);
        }
        // A block container that holds floats is as high as its layout is: the floats go beside its blocks and lines,
        // and end below them or not (lobste.rs: a list with a float in each item, in a column). So is one whose blocks'
        // margins meet.
        if !row && style.display.is_block() && let Some(width) = inner_width && self.sums_wrong(node, depth) {
            let base = self.basis_node(self.source_of(node), false, true)?;
            let width = width + extra_width + scroll_gutter(&style);
            let record =
                self.compute(base, depth, cb_width, None, Some(width), None, None, None, false, true)?;
            let laid = self.ws.records[record as usize].height;
            let value = (laid - extra_height - scroll_gutter_block(&style)).max(0.0);
            self.store_intrinsic(node, flags, bits, present, value)?;
            return Ok(value);
        }
        // A column-wrap flex container's max-content width with a definite height (or maximum height): its items in
        // the columns that height breaks them into, each as wide as its widest item, side by side (Chromium; WPT
        // css-flexbox `intrinsic-size/col-wrap-*`).
        if style.display == Display::Flex
            && !is_row(&style)
            && style.wrap != FlexWrap::NoWrap
            && row
            && !minimum
        {
            // Its own height (not one its parent gave it), within its min and max heights; its maximum height when its
            // height is indefinite.
            let gutter = scroll_gutter_block(&style);
            let room = dimension(style.height, cb_height, extra_height, &style)
                .or_else(|| dimension(style.max_height, cb_height, extra_height, &style))
                .map(|height| {
                    (clamp_dimension(height, &style, false, cb_height, extra_height)
                        - extra_height
                        - gutter)
                        .max(0.0)
                });
            if least_line_count(&style) > 1 {
                let value = self.balanced_column_width(node, depth, &style, room, inner_width)?;
                self.store_intrinsic(node, flags, bits, present, value)?;
                return Ok(value);
            }
            if let Some(room) = room {
                let value = self.column_wrap_width(node, depth, &style, room, inner_width)?;
                self.store_intrinsic(node, flags, bits, present, value)?;
                return Ok(value);
            }
        }
        let mut sum_up = if style.display.is_block() {
            !row
        } else {
            is_row(&style) == row
        };
        // A wrapping column of indefinite height is one line, as high as its items together (Chromium,
        // `FlexLayoutAlgorithm::PlaceFlexItems`, flex_layout_algorithm.cc, breaks lines at the main size it has; Edge
        // 158, WPT css-flexbox `flex-minimum-height-flex-items-029`: two items of 50 make a minimum of 100).
        if minimum
            && style.display == Display::Flex
            && style.wrap != FlexWrap::NoWrap
            && is_row(&style) == row
            && (row || inner_height.is_some())
        {
            sum_up = false;
        }
        let (child_base, count) = self.push_children(node)?;
        let mut value = 0.0;
        #[cfg(test)]
        if count > 0 {
            self.ws.content_walks += 1;
        }
        let mut in_flow = 0usize;
        let mut run_end = 0usize;
        // A block container's floats side by side add up in its max-content width (until a `clear`), and a run of
        // lines or a box that avoids floats goes beside them; a block does not (as Edge 158). A float after any of those
        // is counted from nothing again (Chromium, `BlockLayoutAlgorithm::ComputeMinMaxSizes`: a child that is no float
        // forgets both sides).
        let beside = style.display.is_block() && row && !minimum;
        let (mut lefts, mut rights) = (0.0f64, 0.0f64);
        // A flex container's items along its main axis: white space alone makes none (as it lays them out).
        let flex_main = style.display == Display::Flex && is_row(&style) == row;
        let mut floor = 0.0f64;
        for index in 0..count {
            let child = self.ws.children[child_base + index];
            if index < run_end || !self.in_flow(child) || (flex_main && self.white_space_only(child)) {
                continue;
            }
            in_flow += 1;
            if style.display.is_block() && self.floating(child) {
                let contribution = self.float_contribution(
                    child,
                    depth,
                    (row, minimum),
                    (inner_width, inner_height),
                    beside.then_some((&mut lefts, &mut rights)),
                )?;
                value = f64::max(value, contribution);
                continue;
            }
            if style.display.is_block() && self.inline_level(child) {
                // A run of inline-level boxes: its widest unbreakable piece, its one line, or its lines' height.
                let end = self.run_end(child_base, index, count);
                run_end = end;
                // The run's own floats are beside its lines too, those inside its inline boxes as well.
                for at in index..end {
                    let member = self.ws.children[child_base + at];
                    if self.floating(member) {
                        let contribution = self.float_contribution(
                            member,
                            depth,
                            (row, minimum),
                            (inner_width, inner_height),
                            beside.then_some((&mut lefts, &mut rights)),
                        )?;
                        value = f64::max(value, contribution);
                    } else if self.inline_box(member) {
                        let contribution = self.nested_float_contribution(
                            member,
                            depth,
                            (row, minimum),
                            (inner_width, inner_height),
                            beside.then_some((&mut lefts, &mut rights)),
                        )?;
                        value = f64::max(value, contribution);
                    }
                }
                let contribution = if row {
                    self.run_inline_size(
                        node,
                        depth,
                        (child_base, index, end),
                        (inner_width, inner_height),
                        minimum,
                    )?
                } else {
                    let blocks = self.ws.clamped_blocks.len();
                    let outer_blocks = std::mem::replace(&mut self.clamp_run, blocks);
                    let lines = self.lay_out_run(
                        node,
                        depth,
                        (child_base, index, end),
                        0,
                        (inner_width, inner_height, None),
                        (0.0, 0.0),
                        false,
                    )?;
                    self.ws.clamped_blocks.truncate(blocks);
                    self.clamp_run = outer_blocks;
                    lines.height
                } + if beside { lefts + rights } else { 0.0 };
                // A line's max-content width is never below its min-content one, which a negative margin on the
                // line can leave wider (Chromium `InlineNode::ComputeMinMaxSizes`, `layout/inline/inline_node.cc`:
                // `max_size = max(min_size, max_size)`; Edge 158, WPT css-sizing
                // `min-content-le-max-content.tentative`: a 100 wide inline-block and one with `margin-right: -50px`
                // make a `max-content` block 100 wide, not 50). Only a negative margin after a box can do that: one
                // before it pulls what follows back into the line in Chromium's min-content size too, which this
                // min-content size does not follow (WPT CSS2 `linebox/inline-negative-margin-001`: `123 ` and a span
                // with `margin-left: -8ch` around `1234 ` make an inline-block 0 wide); left alone. Left to right.
                let pulled = row
                    && !minimum
                    && (index..end).any(|at| {
                        self.style(self.ws.children[child_base + at]).margin.resolve(inner_width).right < 0.0
                    });
                let contribution = if pulled {
                    let least = self.run_inline_size(
                        node,
                        depth,
                        (child_base, index, end),
                        (inner_width, inner_height),
                        true,
                    )?;
                    contribution.max(least + if beside { lefts + rights } else { 0.0 })
                } else {
                    contribution
                };
                (lefts, rights) = (0.0, 0.0);
                value = if sum_up {
                    value + contribution
                } else {
                    f64::max(value, contribution)
                };
                continue;
            }
            if beside {
                clear_sides(self.own_style(child).clear, &mut lefts, &mut rights);
            }
            let mut contribution =
                self.intrinsic(child, depth + 1, row, minimum, inner_width, inner_height)?
                    + sum(self.style(child).margin.resolve(inner_width), row)
                    + if beside && self.avoids_floats(child) {
                        lefts + rights
                    } else {
                        0.0
                    };
            (lefts, rights) = (0.0, 0.0);
            if flex_main {
                // A wrapping column of indefinite height is one line (above).
                let multi_line = style.wrap != FlexWrap::NoWrap && (row || inner_height.is_some());
                let (capped, least) = self.flex_contribution(
                    &style,
                    child,
                    depth,
                    (row, minimum, multi_line),
                    (inner_width, inner_height),
                    contribution,
                )?;
                contribution = capped;
                floor = floor.max(least);
                if !minimum && least_line_count(&style) > 1 {
                    self.balanced_item(child, contribution, 0.0)?;
                }
            }
            value = if sum_up {
                value + contribution
            } else {
                f64::max(value, contribution)
            };
        }
        self.ws.children.truncate(child_base);
        if sum_up && in_flow > 1 && style.display == Display::Flex {
            let gap = if row { style.column_gap } else { style.row_gap };
            value += (in_flow - 1) as f64 * gap.resolve_gap(if row { inner_width } else { inner_height });
        }
        if flex_main && !minimum && least_line_count(&style) > 1 {
            // `flex-wrap: balance` under `flex-line-count`: the longest of the lines the count makes, not all the items
            // in one (Chromium 158, `FlexLayoutAlgorithm::ComputeMinMaxSizeOfRowContainer`).
            value = self.balanced_content(
                &style,
                in_flow,
                if row { inner_width } else { inner_height },
                row,
            )?;
        }
        let value = value.max(floor).max(0.0);
        self.store_intrinsic(node, flags, bits, present, value)?;
        Ok(value)
    }

    /// A flex item's `contribution` to its container's main size as Edge 158 has it (not CSS Flexbox §9.9.1's flex
    /// fractions): at most its hypothetical main size (its definite flex basis within its maximum and its minimum,
    /// automatic or not) when it does not grow, at least that when it does not shrink (`flex: 0 1 10px` with 30 of
    /// content and no minimum makes a max-content row 10 wide, `flex: 0 0 50px` within `max-width: 20px` 20, WPT
    /// css-flexbox `gap-019`, Taffy `xpadding_border_overrides_size_flex_basis_0`); a multi-line container's
    /// min-content size takes the items' own contributions. With the min-content contribution of an item so capped
    /// in a multi-line container's max-content size, which that size is never below (Edge 158: 50 for items of 30, 30
    /// and 50 capped at 10).
    ///
    /// An item with a ratio and an automatic main size that its single-line container's definite cross size stretches
    /// contributes the main size its ratio gives that cross size (CSS Flexbox §9.8, Edge 158: `aspect-ratio: 2` in a
    /// row 100 high makes it 200 wide, 180 with a 10 margin across, within its own limits; not when the row wraps or
    /// the item is centered, Taffy `intrinsic_sizing_main_size_aspect_ratio_stretched_row`).
    #[inline(never)]
    fn flex_contribution(
        &mut self,
        parent: &Style,
        child: u32,
        depth: usize,
        (row, minimum, multi_line): (bool, bool, bool),
        (inner_width, inner_height): (Option<f64>, Option<f64>),
        contribution: f64,
    ) -> Result<(f64, f64), PassError> {
        let style = self.style(child);
        let extra = extra_of(&style, row, inner_width);
        let reference = main_axis(row, inner_width, inner_height);
        let margins = sum(style.margin.resolve(inner_width), row);
        let cross_reference = cross_axis(row, inner_width, inner_height);
        let cross = initial_cross(
            parent,
            &style,
            cross_reference,
            style.margin.resolve(inner_width),
            row,
        );
        let mut contribution = contribution;
        if let (Some(ratio), Some(cross)) = (style.aspect_ratio, cross)
            && main_axis(row, style.width, style.height).is_auto()
        {
            let cross_extra = extra_of(&style, !row, inner_width);
            let cross = clamp_dimension(cross, &style, !row, cross_reference, cross_extra);
            let main = transfer(cross, cross_extra, extra, ratio, !row, style.ratio_box());
            contribution = clamp_dimension(main, &style, row, reference, extra) + margins;
        }
        let (grows, shrinks) = (style.grow != 0.0, style.shrink != 0.0);
        if minimum && multi_line {
            return Ok((contribution, 0.0));
        }
        // A column's block size is its line laid out: each item at its hypothetical main size, its definite flex basis
        // within its maximum and its minimum, whether it grows or shrinks, for a minimum size as for a maximum one
        // (Chromium lays a column of indefinite height out to size it; Edge 159: a `flex: 0 2 8px` item with 6 of
        // padding and no content makes 8 of the automatic minimum height of the column it is in, not 6). A percentage
        // basis of the column's indefinite height is `content` (§7.2.3), the item's content height, its own height
        // ignored (Edge 159: a `flex-basis: 44%; height: 63px` item with 2 of padding and no content is 2 high in a
        // column of automatic height, and makes 2 of its height).
        if !row && !multi_line {
            let basis = match dimension(style.basis, None, extra, &style) {
                None if style.basis.has_percent() && reference.is_none() => Some(
                    self.intrinsic_content(
                        child,
                        depth + 1,
                        row,
                        minimum,
                        inner_width,
                        inner_height,
                        OWN_HEIGHT_INDEFINITE,
                    )? + extra
                        + scroll_gutter_block(&style),
                ),
                basis => basis,
            };
            if let Some(basis) = basis {
                let maximum = dimension(style.max_height, reference, extra, &style).unwrap_or(INFINITY);
                let least = self.minimum_main(child, depth + 1, row, inner_width, inner_height, cross)?;
                return Ok((basis.min(maximum).max(least) + margins, 0.0));
            }
        }
        // A wrapping row's max-content width is never below an item's min-content contribution, whatever the
        // margins take from the sum (Chromium `FlexLayoutAlgorithm::ComputeMinMaxSizeOfRowContainer`,
        // `layout/flex/flex_layout_algorithm.cc`: `max_size = max(max_size, min_size)`; Edge 158, WPT css-flexbox
        // `intrinsic-size/row-wrap-002.tentative`: items of `width: 100px` and `width: 0; margin-left: -10px` make
        // it 100 wide, not 90).
        let lowest = if multi_line && row {
            self.intrinsic(child, depth + 1, row, true, inner_width, inner_height)? + margins
        } else {
            0.0
        };
        if grows && shrinks {
            return Ok((contribution, lowest));
        }
        let Some(basis) = dimension(style.basis, None, extra, &style) else {
            return Ok((contribution, lowest));
        };
        let maximum = main_axis(row, style.max_width, style.max_height);
        let maximum = dimension(maximum, reference, extra, &style).unwrap_or(INFINITY);
        let least =
            self.minimum_main(child, depth + 1, row, inner_width, inner_height, cross)?;
        let hypothetical = basis.min(maximum).max(least) + margins;
        let mut value = contribution;
        if !shrinks {
            value = value.max(hypothetical);
        }
        if !grows {
            value = value.min(hypothetical);
        }
        let floor = if multi_line && !minimum && value < contribution {
            self.intrinsic(child, depth + 1, row, true, inner_width, inner_height)? + margins
        } else {
            0.0
        };
        Ok((value, floor.max(lowest)))
    }

    /// An inline-level absolute box among block-level boxes, outside any run of lines: its static position is where an
    /// empty line there would start, beside the floats at its top and by its container's text alignment, as Chromium
    /// puts it (WPT css-position `static-position/inline-level-absolute-in-block-level-context-001` to `-003`: after
    /// a 50 wide float, at 50). Pushes each child's static position, this x when it is
    /// not the content box's left edge. Out of `block`'s frame, which recurses.
    #[inline(never)]
    fn push_static(
        &mut self,
        container: u32,
        child: u32,
        outside_runs: bool,
        (top, content_left, inner_width): (f64, f64, f64),
    ) -> Result<(), PassError> {
        push(&mut self.ws.statics, top)?;
        push(&mut self.ws.static_xs, None)?;
        let at = self.ws.static_xs.len() - 1;
        let style = self.own_style(child);
        if !outside_runs
            || !style.inline
            || !style.position.out_of_flow()
            || style.display == Display::None
        {
            return Ok(());
        }
        let space = self.floats;
        let align = self
            .measurer
            .as_deref()
            .and_then(|measurer| measurer.strut(NodeId(self.source_of(container))))
            .map_or(crate::text::TextAlign::Start, |strut| strut.align_last.of_line(strut.align, true));
        let x = self.empty_line_start((space.x + content_left, space.y + top), inner_width, align);
        if x != 0.0 {
            self.ws.static_xs[at] = Some(LinePlace::start(x));
        }
        Ok(())
    }

    /// Where an empty line whose box starts at `(left, top)` in the current formatting context and is `width` wide
    /// would put an inline box of no width: beside the floats at that height, by `align`; from `left`.
    pub(super) fn empty_line_start(
        &self,
        (left, top): (f64, f64),
        width: f64,
        align: crate::text::TextAlign,
    ) -> f64 {
        let (from, to, _) = self.opening(top, 0.0, left, left + width);
        let room = (to - from).max(0.0);
        let offset = match align {
            crate::text::TextAlign::Start | crate::text::TextAlign::Justify => 0.0,
            crate::text::TextAlign::End => room,
            crate::text::TextAlign::Center => crate::text::half_unit(room),
        };
        from - left + offset
    }

    /// Whether `node` is an inline box (not an atomic inline, nor a float): what it holds is on its container's lines.
    fn inline_box(&self, node: u32) -> bool {
        on_lines(self.own_style(node))
    }

    /// The floats inside the inline box `boxed` and the inline boxes in it, as its container's own:
    /// the widest contribution; for a max-content width (`sides`), each beside the floats so far.
    fn nested_float_contribution(
        &mut self,
        boxed: u32,
        depth: usize,
        sizes: (bool, bool),
        inner: (Option<f64>, Option<f64>),
        mut sides: Option<(&mut f64, &mut f64)>,
    ) -> Result<f64, PassError> {
        if depth > MAX_FLEX_DEPTH {
            return Err(self.fail(boxed, FlexError::DepthLimit));
        }
        let (base, count) = self.push_children(boxed)?;
        let mut value = 0.0f64;
        for index in 0..count {
            let child = self.ws.children[base + index];
            let sides = sides
                .as_mut()
                .map(|(lefts, rights)| (&mut **lefts, &mut **rights));
            let contribution = if self.floating(child) {
                self.float_contribution(child, depth, sizes, inner, sides)?
            } else if self.inline_box(child) {
                self.nested_float_contribution(child, depth + 1, sizes, inner, sides)?
            } else {
                continue;
            };
            value = value.max(contribution);
        }
        self.ws.children.truncate(base);
        Ok(value)
    }

    /// A float child's intrinsic contribution; for a max-content width (`sides`), the floats so far on each side
    /// with it, and the widest of them together.
    fn float_contribution(
        &mut self,
        child: u32,
        depth: usize,
        (row, minimum): (bool, bool),
        (inner_width, inner_height): (Option<f64>, Option<f64>),
        sides: Option<(&mut f64, &mut f64)>,
    ) -> Result<f64, PassError> {
        let child_style = self.style(child);
        let contribution =
            self.intrinsic(child, depth + 1, row, minimum, inner_width, inner_height)?
                + sum(child_style.margin.resolve(inner_width), row);
        let Some((lefts, rights)) = sides else {
            return Ok(contribution);
        };
        clear_sides(child_style.clear, lefts, rights);
        if child_style.float == Float::Right {
            *rights += contribution;
        } else {
            *lefts += contribution;
        }
        Ok(*lefts + *rights)
    }

    /// A column-wrap flex container's max-content width, its items (in `order`) broken into columns of `room` (its inner height):
    /// each item as tall as its flex base size within its min and max heights, each column as wide as its widest
    /// item's max-content contribution, the columns and their gaps added up.
    fn column_wrap_width(
        &mut self,
        node: u32,
        depth: usize,
        style: &Style,
        room: f64,
        inner_width: Option<f64>,
    ) -> Result<f64, PassError> {
        let row_gap = style.row_gap.resolve_gap(Some(room));
        let column_gap = style.column_gap.resolve_gap(inner_width);
        let (child_base, count) = self.push_children(node)?;
        let flow_base = self.ws.flow.len();
        for index in 0..count {
            let child = self.ws.children[child_base + index];
            if self.in_flow(child) && !self.white_space_only(child) {
                push(&mut self.ws.flow, (child, index as u32))?;
            }
        }
        self.sort_flow(flow_base);
        let (mut total, mut columns) = (0.0f64, 0usize);
        let (mut column_main, mut column_cross, mut in_column) = (0.0f64, 0.0f64, 0usize);
        for flow in flow_base..self.ws.flow.len() {
            let (child, _) = self.ws.flow[flow];
            let child_style = self.style(child);
            let child_style = &*child_style;
            let margins = child_style.margin.resolve(inner_width);
            let extra = extra_of(child_style, false, inner_width);
            let base = match dimension(child_style.basis, Some(room), extra, child_style)
                .or_else(|| dimension(child_style.height, Some(room), extra, child_style))
            {
                Some(base) => base,
                None => self.intrinsic(child, depth + 1, false, false, inner_width, Some(room))?,
            };
            let main =
                clamp_dimension(base, child_style, false, Some(room), extra) + margins.vertical();
            let cross = self.intrinsic(child, depth + 1, true, false, inner_width, Some(room))?
                + margins.horizontal();
            if in_column > 0 && column_main + row_gap + main > room + 1e-9 {
                total += column_cross;
                columns += 1;
                (column_main, column_cross, in_column) = (0.0, 0.0, 0);
            }
            column_main += if in_column > 0 { row_gap } else { 0.0 } + main;
            column_cross = column_cross.max(cross);
            in_column += 1;
        }
        if in_column > 0 {
            total += column_cross;
            columns += 1;
        }
        self.ws.flow.truncate(flow_base);
        self.ws.children.truncate(child_base);
        Ok(total + columns.saturating_sub(1) as f64 * column_gap)
    }

    /// The min-content and max-content widths of an absolute box whose insets make it `height` high: that
    /// height is definite for its content, so a stretched item's ratio transfers it, or that of a box with a percentage height (CSS Flexbox §9.8; Chromium,
    /// `ComputeOofInlineDimensions`'s `MinMaxSizesFunc`, absolute_utils.cc, measures with the block size the insets
    /// give as a stretching one; Edge 158, WPT css-flexbox `flex-abspos-inset-cross-size-001`: `top: 0; bottom: 0`
    /// in a 200 high block, around a 1 x 1 image, is 200 wide). Out of `absolute_box`'s frame.
    #[inline(never)]
    fn inset_height_widths(
        &mut self,
        node: u32,
        depth: usize,
        (cb_width, cb_height): (f64, f64),
        height: f64,
    ) -> Result<(f64, f64), PassError> {
        let style = self.style(node);
        let extra_width = extra_of(&style, true, Some(cb_width));
        let extra_height = extra_of(&style, false, Some(cb_width));
        let gutter = scroll_gutter(&style);
        let height = clamp_dimension(height, &style, false, Some(cb_height), extra_height);
        let known = Some((height - extra_height - gutter).max(0.0));
        let mut widths = [0.0f64; 2];
        for (width, minimum) in widths.iter_mut().zip([true, false]) {
            let content = self.intrinsic_content(
                node,
                depth + 1,
                true,
                minimum,
                Some(cb_width),
                Some(cb_height),
                known,
            )?;
            *width = clamp_dimension(
                content + extra_width + gutter,
                &style,
                true,
                Some(cb_width),
                extra_width,
            );
        }
        Ok((widths[0], widths[1]))
    }

    /// The block size of a multicolumn flex item, or of one that holds floats or margins that meet, for its content-based
    /// limits (§4.5). Measuring it as one column would undo the balancing, or add the floats or the margins up. Use the same available
    /// inline size as for its flex base and leave the block size to fragmentation.
    fn multicol_flex_height(
        &mut self,
        child: u32,
        depth: usize,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        cross: Option<f64>,
    ) -> Result<f64, PassError> {
        let base = self.basis_node(child, false, true)?;
        let room = cb_width.map(|width| {
            (width - self.style(child).margin.resolve(cb_width).horizontal()).max(0.0)
        });
        let record = self.compute(
            base, depth, cb_width, cb_height, cross, None, room, None, false, false,
        )?;
        Ok(self.ws.records[record as usize].height)
    }

    /// `cross`: the cross size its single-line container's definite one stretches the item to, which its ratio
    /// takes as definite (CSS Flexbox §9.8; Edge 158: `aspect-ratio: 2`, `flex-basis: 30px`, stretched to 100, is
    /// 200 wide).
    fn minimum_main(
        &mut self,
        child: u32,
        depth: usize,
        row: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        cross: Option<f64>,
    ) -> Result<f64, PassError> {
        let style = self.style(child);
        let minimum = if row { style.min_width } else { style.min_height };
        let Some(basis) = minimum.basis() else {
            return self.minimum_main_of(child, depth, row, minimum, cb_width, cb_height, cross);
        };
        let size = self.minimum_main_of(child, depth, row, basis, cb_width, cb_height, cross)?;
        let extra = extra_of(&style, row, cb_width);
        Ok(calculated(minimum, size, if row { cb_width } else { cb_height }, extra, &style))
    }

    /// [`Self::minimum_main`] of a minimum that is no `calc-size()`.
    #[allow(clippy::too_many_arguments)]
    fn minimum_main_of(
        &mut self,
        child: u32,
        depth: usize,
        row: bool,
        minimum: Length,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        cross: Option<f64>,
    ) -> Result<f64, PassError> {
        let style = self.style(child);
        let extra = extra_of(&style, row, cb_width);
        let reference = if row { cb_width } else { cb_height };
        if let Some(explicit) = dimension(minimum, minimum.minimum_reference(reference), extra, &style) {
            return Ok(explicit.max(self.table_item_floor(child, depth, row, cb_width, cb_height, cross)?));
        }
        // A replaced item its container stretches: its content size is what its ratio gives the stretched cross size,
        // which can be less than its natural size (CSS Flexbox §9.8 and §4.5; Chromium measures the item in a space
        // that stretches it, `FlexLayoutAlgorithm::BuildSpaceForLayout`, flex_layout_algorithm.cc; Edge 158, WPT
        // css-flexbox `flex-aspect-ratio-img-row-013`: a 200 x 200 image in a row 0 wide and 100 high is 100 wide).
        let stretched = match (style.aspect_ratio, cross) {
            (Some(ratio), Some(cross)) if self.source.is_replaced(self.source_of(child)) => {
                let other_extra = extra_of(&style, !row, cb_width);
                let other_reference = if row { cb_height } else { cb_width };
                let cross = clamp_dimension(cross, &style, !row, other_reference, other_extra);
                Some(transfer(cross, other_extra, extra, ratio, !row, style.ratio_box()))
            }
            _ => None,
        };
        // A content keyword (CSS Sizing 3 §3.2): the item's min-content or max-content size in that axis, its content's
        // block size in the block axis (as Edge 158 since CSS WG issue 3973).
        if matches!(
            minimum,
            Length::MinContent | Length::MaxContent | Length::FitContent
        ) {
            if let Some(stretched) = stretched {
                return Ok(stretched);
            }
            if !row && style.aspect_ratio.is_none() && self.multicol_of(child).is_some() {
                return self.multicol_flex_height(child, depth, cb_width, cb_height, cross);
            }
            let least = minimum == Length::MinContent;
            let size = self.intrinsic_content(child, depth, row, least, cb_width, cb_height, None)? + extra;
            // `fit-content` in a row of a definite width: within the room the row leaves the item (Chromium
            // `ResolveInlineLengthInternal`, `layout/length_utils.cc`: `ShrinkToFit(available_size - margins)`; Edge
            // 158, WPT css-sizing `keyword-sizes-on-flex-item-001`: `width: 0; min-width: fit-content` with 10 of
            // margins in a 100 wide row is 90 wide, not its max-content 150).
            if let (Length::FitContent, true, Some(room)) = (minimum, row, cb_width) {
                let room = (room - sum(style.margin.resolve(cb_width), true)).max(0.0);
                if room < size {
                    let lowest =
                        self.intrinsic_content(child, depth, row, true, cb_width, cb_height, None)? + extra;
                    return Ok(room.max(lowest));
                }
            }
            return Ok(size);
        }
        // Hidden/auto/scroll are scrollable computed overflow values; visible and clip keep the content-based
        // automatic minimum. This is intentionally not the same as every overflow other than visible.
        if !minimum.is_auto() || scrolls_along(&style, row) {
            return Ok(extra.max(self.table_item_floor(child, depth, row, cb_width, cb_height, cross)?));
        }
        // In the block axis its content is measured with its own height indefinite for its children's percentages
        // (Chromium: a `height: 100%` child of an item `height: 200px; flex-basis: 100px` in a column makes no
        // minimum of 200, Taffy `blockflex_min_content_ignores_own_height_as_percentage_basis`, WPT css-flexbox
        // `flex-minimum-height-flex-items-012`).
        // In a row, the height its container stretches it to is definite for them (§9.8; Chromium,
        // `FlexLayoutAlgorithm::BuildSpaceForIntrinsicInlineSize`; Edge 158, WPT css-flexbox
        // `flex-item-percentage-height-img-001`: an item around a 400 x 400 canvas `height: 100%`, stretched to 190
        // inside, has a minimum of 190).
        let own = match cross {
            Some(cross) if row && self.reads_percent_height(child) => {
                let other_extra = extra_of(&style, false, cb_width);
                let cross = clamp_dimension(cross, &style, false, cb_height, other_extra);
                Some((cross - other_extra - scroll_gutter(&style)).max(0.0))
            }
            _ if row => None,
            _ => OWN_HEIGHT_INDEFINITE,
        };
        let mut content = match stretched {
            Some(stretched) => stretched,
            None if !row
                && style.aspect_ratio.is_none()
                && (self.multicol_of(child).is_some() || (style.display.is_block() && self.sums_wrong(child, depth))) =>
            {
                self.multicol_flex_height(child, depth, cb_width, cb_height, cross)?
            }
            // A stretched grid in a column must count automatic tracks in the same inline space
            // as its flex base. A shrink-to-fit measurement can turn one row into many (§4.5).
            None if !row && style.display == Display::Grid && cross.is_some() && style.width.is_auto() => {
                let base = self.basis_node(child, false, true)?;
                let record = self.compute(
                    base, depth, cb_width, cb_height, cross, None, cb_width, None, false, false,
                )?;
                self.ws.records[record as usize].height
            }
            None if !row && style.display == Display::Table => {
                self.table_rows_height(child, depth, cb_width, cb_height, cross)?
            }
            None => self.intrinsic_content(child, depth, row, true, cb_width, cb_height, own)? + extra,
        };
        let specified = dimension(
            if row { style.width } else { style.height },
            reference,
            extra,
            &style,
        );
        let maximum = dimension(
            if row {
                style.max_width
            } else {
                style.max_height
            },
            reference,
            extra,
            &style,
        )
        .unwrap_or(INFINITY);
        let other_extra = extra_of(&style, !row, cb_width);
        let other_reference = if row { cb_height } else { cb_width };
        let other = dimension(
            if row { style.height } else { style.width },
            other_reference,
            other_extra,
            &style,
        )
        .or(cross)
        // A `stretch` cross size in a definite container is definite before the lines are known: the container's
        // less the item's margins (Chromium `FlexLayoutAlgorithm::ConstructAndAppendFlexItems`; Edge 158, WPT
        // css-sizing `stretch/flexbox-auto-minimum-001`: a 100 x 100 canvas, `width: stretch; flex-basis: 0` in a
        // 200 wide column, is at least 200 high).
        .or_else(|| {
            let stretch = (if row { style.height } else { style.width }) == Length::Stretch;
            let margins = sum(style.margin.resolve(cb_width), !row);
            other_reference
                .filter(|_| stretch)
                .map(|room| (room - margins).max(other_extra))
        });
        if let (Some(ratio), Some(other)) = (style.aspect_ratio, other) {
            // Non-replaced flex items: the transferred size suggestion can increase the content suggestion.
            let clamped_other = clamp_dimension(other, &style, !row, other_reference, other_extra);
            // A replaced item's height within its content keyword limits first (WPT css-sizing
            // `keyword-sizes-for-intrinsic-contributions-002`: a 50 x 50 canvas with `height: 100px; max-height:
            // max-content` in a row is 50 wide).
            let clamped_other = if row {
                self.replaced_keyword_height(child, &style, None, clamped_other, cb_width, (extra, other_extra))?
            } else {
                clamped_other
            };
            content = f64::max(
                content,
                transfer(
                    clamped_other,
                    other_extra,
                    extra,
                    ratio,
                    !row,
                    style.ratio_box(),
                ),
            );
        }
        if let Some(ratio) = style.aspect_ratio {
            // Flexbox §4.5: with a preferred aspect ratio, the content size suggestion is clamped by the definite
            // minimum and maximum cross sizes converted through the ratio.
            let convert = |cross: Length| {
                dimension(cross, other_reference, other_extra, &style)
                    .map(|cross| transfer(cross, other_extra, extra, ratio, !row, style.ratio_box()))
            };
            if let Some(upper) = convert(if row {
                style.max_height
            } else {
                style.max_width
            }) {
                content = f64::min(content, upper);
            }
            if let Some(lower) = convert(if row {
                style.min_height
            } else {
                style.min_width
            }) {
                content = f64::max(content, lower);
            }
        }
        Ok(f64::max(
            extra,
            f64::min(f64::min(content, specified.unwrap_or(INFINITY)), maximum),
        )
        .max(self.table_item_floor(child, depth, row, cb_width, cb_height, cross)?))
    }

    /// A table item's min-content size, which no minimum lets it shrink below (Chromium, `ComputeMinMaxInlineSizes`
    /// and `ComputeMinMaxBlockSizes`, length_utils.cc: a table's minimum encompasses its min-intrinsic size; Edge
    /// 158, WPT css-flexbox `table-as-item-fixed-min-width-3`: `min-width: 50px` around 100 of content keeps 100 in
    /// a row of 100 shared with an item of 100); 0 for any other item. In the block axis its own height does not count
    /// (`table-as-item-min-content-height-1.tentative`: `min-height: 0` around 50 of content keeps 50; Chromium 152,
    /// `table-as-item-specified-height-003`: `height: 300px` around 10 in a column of 100 is 100 high).
    #[inline(never)]
    fn table_item_floor(
        &mut self,
        child: u32,
        depth: usize,
        row: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        cross: Option<f64>,
    ) -> Result<f64, PassError> {
        let style = self.style(child);
        if style.display != Display::Table {
            return Ok(0.0);
        }
        if !row {
            return self.table_rows_height(child, depth, cb_width, cb_height, cross);
        }
        let extra = extra_of(&style, row, cb_width);
        Ok(self.intrinsic_content(child, depth, row, true, cb_width, cb_height, None)? + extra)
    }

    /// How high a table in a column is with its own height, minimum and maximum left out: its rows and captions.
    fn table_rows_height(
        &mut self,
        child: u32,
        depth: usize,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        cross: Option<f64>,
    ) -> Result<f64, PassError> {
        let base = self.basis_node(child, false, true)?;
        let record = self.compute(base, depth, cb_width, cb_height, cross, None, cb_width, None, false, false)?;
        Ok(self.ws.records[record as usize].height)
    }

    /// The block size of a laid-out table's captions, their margins with them: what a definite flex base size, the
    /// table's grid box's, leaves out (Chromium, `ConstructAndAppendFlexItems`, flex_layout_algorithm.cc, adds
    /// `TableNode::ComputeCaptionBlockSize` to a base size that is not content-based).
    fn caption_heights(&self, record: u32) -> f64 {
        let table = self.ws.records[record as usize];
        let start = table.children as usize;
        let mut total = 0.0;
        for index in 0..table.child_count as usize {
            let Some(&child) = self.ws.record_children.get(start + index) else {
                break;
            };
            let laid = self.ws.records[child as usize];
            let style = self.own_style(laid.node);
            if style.display == Display::TableCaption {
                total += laid.height + style.margin.resolve(Some(table.width)).vertical();
            }
        }
        total
    }

    // ───────────────────────────── flex layout (FlexLayout.cs) ─────────────────────────────

    /// C# `BasisNode`: the item without its main-axis min/max (flex base size, §9.2) and, for a definite
    /// non-auto basis that did not resolve, without its preferred size. The node itself when nothing changes.
    fn basis_node(
        &mut self,
        node: u32,
        row: bool,
        ignore_preferred: bool,
    ) -> Result<u32, PassError> {
        let slot = usize::from(row) * 2 + usize::from(ignore_preferred);
        match self.ws.sources[node as usize].variants[slot] {
            SAME => return Ok(node),
            NONE => {}
            variant => return Ok(VARIANT | variant),
        }
        // A frame root's base size is its own layout's: its main axis is across its own.
        if !self.uniform && self.source.writing_root(node) {
            return Ok(node);
        }
        let original = self.style(node);
        let style = variant_style(&original, row, ignore_preferred);
        if style == *original {
            self.ws.sources[node as usize].variants[slot] = SAME;
            return Ok(node);
        }
        let index = self.ws.variants.len();
        if index >= (VARIANT - 2) as usize {
            return Err(allocation_failed());
        }
        push(
            &mut self.ws.variants,
            VariantRecord {
                source: node,
                heads: Heads::EMPTY,
                style,
                frame: self.frame,
                run: NO_RUN,
            },
        )?;
        self.ws.sources[node as usize].variants[slot] = index as u32;
        Ok(VARIANT | index as u32)
    }

    fn flex(
        &mut self,
        node: u32,
        depth: usize,
        sizes: Sizing,
        limit_width: Option<f64>,
    ) -> Result<u32, PassError> {
        let Sizing {
            cb_width,
            cb_height,
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
            ratio_height,
            gutter_width,
            gutter_height,
            indefinite_height,
            ..
        } = sizes;
        let synthesized = self.synthesized_part(node);
        // What the content box leaves of the border box: padding, border and scrollbars.
        let (inset_width, inset_height) =
            (extra_width + gutter_width, extra_height + gutter_height);
        let style = self.style(node);
        let row = is_row(&style);
        // A column container sized by its content takes the width of its items' intrinsic contributions (fit-content
        // within the room), before they are flexed: an item whose ratio widens it once flexed overflows it, as in
        // Chromium. So does a row whose items ask for a share of its width: their percentages, which count for nothing in
        // that width, are of it once it is known (CSS Sizing 3 §5.2.1; Chromium 158: a floated row around `width: 50%`
        // text of 92 is 92 wide, and the text 46).
        let width = match width {
            None if !row || self.items_share_width(node) => {
                // The children's percentage heights resolve against this box's height when it is definite.
                let known_height = match height {
                    Some(height) if !indefinite_height && self.reads_percent_height(node) => {
                        Some((height - inset_height).max(0.0))
                    }
                    _ => None,
                };
                let content = |this: &mut Self, minimum: bool| -> Result<f64, PassError> {
                    Ok(this.intrinsic_content(
                        node,
                        depth,
                        true,
                        minimum,
                        cb_width,
                        cb_height,
                        known_height,
                    )? + inset_width)
                };
                let max = content(self, false)?;
                let fit = match limit_width {
                    Some(limit) if limit < max => f64::max(limit, content(self, true)?),
                    _ => max,
                };
                Some(clamp_dimension(fit, &style, true, cb_width, extra_width))
            }
            other => other,
        };
        let reverse = is_reverse(&style);
        let cross_reverse = style.wrap.is_reverse();
        let inner_width = width.map(|width| (width - inset_width).max(0.0));
        let inner_height = height.map(|height| (height - inset_height).max(0.0));
        // The children's percentages refer to the inner height, unless it is indefinite for them (§9.8).
        let percent_height = inner_height.filter(|_| !indefinite_height);
        let definite_main = if row { inner_width } else { inner_height };
        // What the items' main-axis percentages refer to (their basis, size and maximum).
        let percent_main = if row { inner_width } else { percent_height };
        let definite_cross = if row { inner_height } else { inner_width };
        let main_gap = (if row { style.column_gap } else { style.row_gap })
            .resolve_gap(if row { inner_width } else { percent_height });
        let cross_gap = (if row { style.row_gap } else { style.column_gap })
            .resolve_gap(if row { percent_height } else { inner_width });

        let (child_base, child_count) = self.push_children(node)?;
        let flow_base = self.ws.flow.len();
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            if self.in_flow(child) && !self.white_space_only(child) {
                push(&mut self.ws.flow, (child, index as u32))?;
            }
        }
        self.sort_flow(flow_base); // Stable, as LINQ's OrderBy.
        let flow_end = self.ws.flow.len();

        let item_base = self.ws.items.len();
        for flow_index in flow_base..flow_end {
            let (child, index) = self.ws.flow[flow_index];
            let child_style = self.style(child);
            let child_margins = child_style.margin.resolve(inner_width);
            let child_extra = extra_of(&child_style, row, inner_width);
            let mut basis = dimension(child_style.basis, percent_main, child_extra, &child_style);
            if child_style.basis.is_auto() {
                let preferred = if row {
                    child_style.width
                } else {
                    child_style.height
                };
                basis = dimension(preferred, percent_main, child_extra, &child_style);
            }
            let cross_force =
                initial_cross(&style, &child_style, definite_cross, child_margins, row);
            // A definite flex basis: a definite size, or one a ratio gives from a definite cross size (§9.2.3.B).
            let definite_basis = basis.is_some()
                || (child_style.aspect_ratio.is_some()
                    && (cross_force.is_some()
                        || dimension(
                            if row {
                                child_style.height
                            } else {
                                child_style.width
                            },
                            definite_cross,
                            extra_of(&child_style, !row, inner_width),
                            &child_style,
                        )
                        .is_some()));
            // `flex-basis: content` (or a content keyword) on a replaced item its row stretches: the width its ratio
            // gives the stretched height, not its natural width (§9.2 3.B; Chromium, `ConstructAndAppendFlexItems`
            // measures in `BuildSpaceForLayout`'s stretching space; Edge 158, WPT css-flexbox
            // `flexbox-flex-basis-content-001a`: a 20 x 150 canvas stretched to 46 inside is 6.125 wide inside).
            let basis = match (basis, child_style.aspect_ratio, cross_force) {
                (None, Some(ratio), Some(cross))
                    if row
                        && matches!(
                            child_style.basis,
                            Length::MinContent | Length::MaxContent | Length::FitContent
                        )
                        && self.source.is_replaced(self.source_of(child)) =>
                {
                    let cross_extra = extra_of(&child_style, false, inner_width);
                    let cross =
                        clamp_dimension(cross, &child_style, false, percent_height, cross_extra);
                    Some(transfer(cross, cross_extra, child_extra, ratio, false, child_style.ratio_box()))
                }
                _ => basis,
            };
            // Flex base size ignores the item's main-axis min/max (§9.2). Using an already-clamped natural layout
            // here changes scaled shrink weights and produces incorrect redistribution.
            let mut fitted = None;
            let basis = match basis {
                // A table's definite base size in a column is its grid box's: its captions come on top (Edge 158, WPT
                // css-flexbox `table-as-item-stretch-cross-size-3`: `height: 90px` under a 10 high caption is 100 high).
                Some(basis) if !row && child_style.display == Display::Table => {
                    let laid = self.compute(
                        child,
                        depth + 1,
                        inner_width,
                        percent_height,
                        cross_force,
                        None,
                        definite_cross.map(|room| (room - child_margins.horizontal()).max(0.0)),
                        None,
                        false,
                        false,
                    )?;
                    basis + self.caption_heights(laid)
                }
                Some(basis) => basis,
                None => {
                    let base = self.basis_node(child, row, !child_style.basis.is_auto())?;
                    let natural = if row {
                        self.compute(
                            base,
                            depth + 1,
                            inner_width,
                            percent_height,
                            None,
                            cross_force,
                            None,
                            balanced_cross(&style, definite_cross, cross_gap),
                            false,
                            false,
                        )?
                    } else {
                        // A column item not stretched fits in the container's width less its own margins (Taffy
                        // `flex_column_align_start_shrink_to_fit_excludes_margin`: 80 wide with a 20 margin in 100).
                        self.compute(
                            base,
                            depth + 1,
                            inner_width,
                            percent_height,
                            cross_force,
                            None,
                            balanced_cross(&style, definite_cross, cross_gap)
                                .or(definite_cross)
                                .map(|room| (room - child_margins.horizontal()).max(0.0)),
                            None,
                            false,
                            false,
                        )?
                    };
                    fitted = (!row).then_some(natural);
                    main_of(&self.ws.records[natural as usize], row)
                }
            };
            let minimum =
                self.minimum_main(child, depth + 1, row, inner_width, percent_height, cross_force)?;
            // A column item its container does not stretch is fit-content wide: its content-based minimum is the
            // height of that layout, the one its base size comes from, not its content's at the container's width
            // (Chromium, `ConstructAndAppendFlexItems`'s `BlockSizeFunc`, flex_layout_algorithm.cc; Edge 158, WPT
            // css-flexbox `fit-content-item-001`: `align-self: start` around a 100 wide block and one with
            // `padding-bottom: 50%` is 100 high, not 50 more than half the container's width).
            let minimum = match fitted {
                Some(natural)
                    if cross_force.is_none()
                        && definite_cross.is_some()
                        && child_style.basis.is_auto()
                        && child_style.height.is_auto()
                        && child_style.width.is_auto()
                        && child_style.min_height.is_auto()
                        && child_style.aspect_ratio.is_none()
                        && child_style.display != Display::Table
                        && !scrolls_along(&child_style, false) =>
                {
                    let fit = self.ws.records[natural as usize].height;
                    let maximum = dimension(child_style.max_height, percent_main, child_extra, &child_style);
                    f64::max(child_extra, f64::min(fit, maximum.unwrap_or(INFINITY)))
                }
                _ => minimum,
            };
            let main_maximum = if row {
                child_style.max_width
            } else {
                child_style.max_height
            };
            // A content keyword as the maximum: the item's content size in that axis, as for the minimum.
            let maximum = if matches!(
                main_maximum,
                Length::MinContent | Length::MaxContent | Length::FitContent
            ) {
                if !row && child_style.aspect_ratio.is_none() && self.multicol_of(child).is_some() {
                    self.multicol_flex_height(child, depth + 1, inner_width, percent_height, cross_force)?
                } else {
                    let least = main_maximum == Length::MinContent;
                    self.intrinsic_content(
                        child,
                        depth + 1,
                        row,
                        least,
                        inner_width,
                        percent_height,
                        None,
                    )? + child_extra
                }
            } else {
                dimension(main_maximum, percent_main, child_extra, &child_style).unwrap_or(INFINITY)
            };
            // An item with a ratio and an indefinite cross size: its cross limits, through the ratio, bound the
            // main size before its own limits do.
            let cross_reference = if row { percent_height } else { inner_width };
            let cross_extra = extra_of(&child_style, !row, inner_width);
            // Only to a main size the ratio gives, from the content (an automatic size and basis, or `content`): a
            // definite one keeps its own limits, the cross axis's limits staying there (Edge 158, WPT css-flexbox
            // `image-as-flexitem-size-001`: a `width: 30px` image with `max-height: 10px` is 30 x 10, not 10 x 10),
            // and so does a flexed one (`-005`: with `flex: 1` in 40, that image is 40 x 10).
            let main_auto = matches!(child_style.basis, Length::Auto | Length::MaxContent)
                && if row {
                    child_style.width.is_auto()
                } else {
                    child_style.height.is_auto()
                };
            let (minimum, maximum) = match child_style.aspect_ratio {
                Some(ratio)
                    if cross_force.is_none()
                        && main_auto
                        && dimension(
                            if row {
                                child_style.height
                            } else {
                                child_style.width
                            },
                            cross_reference,
                            cross_extra,
                            &child_style,
                        )
                        .is_none() =>
                {
                    let limits = transferred_limits(
                        &child_style,
                        row,
                        ratio,
                        cross_reference,
                        cross_extra,
                        child_extra,
                    );
                    let own = |value: f64| f64::max(minimum, f64::min(value, maximum));
                    (own(limits.minimum), own(limits.maximum))
                }
                _ => (minimum, maximum),
            };
            push(
                &mut self.ws.items,
                FlexItem {
                    node: child,
                    index,
                    basis,
                    minimum,
                    maximum,
                    target: basis,
                    frozen: false,
                    violation: 0.0,
                    record: NONE,
                    margins: child_margins,
                    turned: [f64::NAN; 2],
                    definite_basis,
                },
            )?;
        }
        self.ws.flow.truncate(flow_base);
        let item_count = self.ws.items.len() - item_base;

        let main_extra = if row { extra_width } else { extra_height };
        let main_inset = if row { inset_width } else { inset_height };
        let main_reference = if row { cb_width } else { cb_height };
        let mut main_cap = definite_main;
        if main_cap.is_none() {
            let maximum = dimension(
                if row {
                    style.max_width
                } else {
                    style.max_height
                },
                main_reference,
                main_extra,
                &style,
            );
            main_cap = maximum.map(|maximum| (maximum - main_inset).max(0.0));
            if let (true, Some(limit)) = (row, limit_width) {
                main_cap = Some(f64::min(
                    main_cap.unwrap_or(INFINITY),
                    (limit - main_inset).max(0.0),
                ));
            }
        }
        // A column whose content height is measured for its keyword limits has the lines its own height breaks (Edge 159,
        // probed: `height: 0; min-height: max-content` around three items has three lines, one item high).
        let line_cap = match main_cap {
            None if !row && self.measuring == node => {
                dimension(style.height, cb_height, extra_height, &style).map(|own| (own - inset_height).max(0.0))
            }
            cap => cap,
        };
        let (line_base, line_count) = self.collect_lines(
            item_base,
            item_count,
            style.wrap,
            least_line_count(&style),
            line_cap,
            main_gap,
            row,
        )?;
        let mut natural_main: Option<f64> = None;
        for line in line_base..line_base + line_count {
            let value = self.outer_hypothetical(line, row, main_gap);
            natural_main = Some(natural_main.map_or(value, |best| f64::max(best, value)));
        }
        let natural_main = natural_main.unwrap_or(0.0);
        // A size-contained row's content width is its `contain-intrinsic-size`, whatever its items are (Chromium
        // `FlexLayoutAlgorithm::ComputeMinMaxSizes`, `layout/flex/flex_layout_algorithm.cc`:
        // `CalculateMinMaxSizesIgnoringChildren` first; Edge 158, WPT css-sizing
        // `contain-intrinsic-size/contain-intrinsic-size-015`: an inline-flex box with `contain: size;
        // contain-intrinsic-size: 111px 222px` around a word is 111 wide).
        let natural_main = match contained(&style, true) {
            Some(size) if row => size,
            _ => natural_main,
        };
        self.drop_lines(line_base);
        // A height its ratio gives has the content's as its automatic minimum, within its maximum (CSS Sizing 4
        // §5.1; Edge 158: a 100 wide `aspect-ratio: 2 / 1` column around a 100 high item is 100 high, WPT css-sizing
        // `aspect-ratio/flex-aspect-ratio-041`): a column's items before they flex, a row's lines.
        let mut main_size = match definite_main {
            Some(main) if ratio_height && !row => main.max(
                (clamp_dimension(natural_main + main_inset, &style, row, main_reference, main_extra)
                    - main_inset)
                    .max(0.0),
            ),
            Some(main) => main,
            None => (clamp_dimension(
                natural_main + main_inset,
                &style,
                row,
                main_reference,
                main_extra,
            ) - main_inset)
                .max(0.0),
        };
        if let (None, Some(cap)) = (definite_main, main_cap) {
            // Min constraints win over a max/available cap.
            main_size = (clamp_dimension(
                f64::min(main_size, cap) + main_inset,
                &style,
                row,
                main_reference,
                main_extra,
            ) - main_inset)
                .max(0.0);
        }
        // A single-line row sized by its content in less room than it wants is fit-content wide: never below its
        // min-content width (CSS Sizing 3 §5.1, as Chromium), its maximum still winning.
        if row
            && definite_main.is_none()
            && style.wrap == FlexWrap::NoWrap
            && let Some(limit) = limit_width
            && (limit - main_inset).max(0.0) < natural_main - EPSILON
        {
            let minimum = self
                .intrinsic_content(node, depth, true, true, cb_width, cb_height, None)?
                .min(natural_main);
            if main_size < minimum - EPSILON {
                main_size = (clamp_dimension(
                    minimum + main_inset,
                    &style,
                    row,
                    main_reference,
                    main_extra,
                ) - main_inset)
                    .max(0.0);
            }
        }
        if row && definite_main.is_none() && style.wrap != FlexWrap::NoWrap {
            // A wrapping row sized by its content is fit-content wide: its max-content width (every item on one line)
            // within the space it has, but never less than its min-content width, its items' widest min-content
            // contribution, their flex bases aside (Edge 158, WPT css-flexbox `intrinsic-size/row-wrap-001`: a float
            // with items `flex: 1 1 400px; width: 50px` in no room is 50 wide). Its longest line is not its width.
            let mut max_content = 0.0;
            for index in item_base..item_base + item_count {
                let item = &self.ws.items[index];
                max_content += item.hypothetical() + sum(item.margins, row);
            }
            max_content += item_count.saturating_sub(1) as f64 * main_gap;
            if least_line_count(&style) > 1 {
                // Under `flex-line-count`, the longest of its lines broken in no room at all (Chromium 158,
                // `FlexLayoutAlgorithm::ComputeMinMaxSizeOfRowContainer`; Edge 158, WPT css-flexbox
                // `balance/balance-line-count-intrinsic-001`: 100 for three 40 wide items 20 apart in two lines).
                max_content = self.balanced_main(item_base, item_count, &style, main_gap, row)?;
            }
            let fit = match main_cap {
                Some(cap) if cap < max_content => {
                    let min_content =
                        self.intrinsic_content(node, depth, true, true, cb_width, cb_height, None)?;
                    f64::max(min_content, cap)
                }
                Some(_) | None => max_content,
            };
            main_size =
                (clamp_dimension(fit + main_inset, &style, row, main_reference, main_extra)
                    - main_inset)
                    .max(0.0);
        }
        // A percentage gap along a row sized by its content: 0 for that size, then resolved against it (CSS Box
        // Alignment 3 §8.3; Chromium, `FlexLayoutAlgorithm`'s constructor, flex_layout_algorithm.cc, resolves the gap
        // against the size the layout has; Edge 158, WPT css-flexbox `flexbox-column-row-gap-004`: two items of 50
        // with `column-gap: 10%` make a wrapping row 100 long, which then breaks them onto two lines).
        let main_gap = if row && definite_main.is_none() {
            style.column_gap.resolve_gap(Some(main_size))
        } else {
            main_gap
        };
        let (line_base, line_count) = self.collect_lines(
            item_base,
            item_count,
            style.wrap,
            least_line_count(&style),
            Some(main_size),
            main_gap,
            row,
        )?;
        for line in line_base..line_base + line_count {
            self.resolve_flexible_lengths(line, main_size, main_gap, row, inner_width)?;
            let FlexLine { start, count, .. } = self.ws.lines[line];
            for position in start as usize..(start + count) as usize {
                let item_index = self.ws.line_items[position] as usize;
                let item = self.ws.items[item_index];
                let item_style = self.style(item.node);
                let cross_force =
                    initial_cross(&style, &item_style, definite_cross, item.margins, row);
                // §9.8: a flexed height in a column of indefinite height, for a box that reads it.
                let indefinite = !row
                    && definite_main.is_none()
                    && !item.definite_basis
                    && self.reads_percent_height(item.node);
                self.flexed = item.node;
                let record = if row {
                    self.compute(
                        item.node,
                        depth + 1,
                        inner_width,
                        percent_height,
                        Some(item.target),
                        cross_force,
                        None,
                        balanced_cross(&style, definite_cross, cross_gap),
                        false,
                        false,
                    )?
                } else {
                    self.compute(
                        item.node,
                        depth + 1,
                        inner_width,
                        percent_height,
                        cross_force,
                        Some(item.target),
                        balanced_cross(&style, definite_cross, cross_gap)
                            .or(definite_cross)
                            .map(|room| (room - item.margins.horizontal()).max(0.0)),
                        None,
                        false,
                        indefinite,
                    )?
                };
                self.flexed = NONE;
                let outer_cross =
                    cross_of(&self.ws.records[record as usize], row) + sum(item.margins, !row);
                let line_cross = &mut self.ws.lines[line].cross_size;
                *line_cross = f64::max(*line_cross, outer_cross);
                // Baseline alignment (CSS Flexbox §9.4 step 8): the line holds the largest distance above the shared
                // baseline plus the largest below it, for the items lined up from its start as for those lined up from
                // its end.
                let align = alignment(&style, &item_style);
                if matches!(align, Align::Baseline | Align::LastBaseline)
                    && !has_auto_margins(&item_style.margin, !row)
                {
                    let turned = self.turned;
                    self.ws.items[item_index].turned = turned;
                    let (start, own) = self.item_baseline(
                        node,
                        (item.node, record, turned),
                        item.margins,
                        (row, cross_reverse),
                        align == Align::LastBaseline,
                    );
                    let line = &mut self.ws.lines[line];
                    let group = if start { &mut line.start_group } else { &mut line.end_group };
                    group.own = f64::max(group.own, own);
                    group.other = f64::max(group.other, outer_cross - own);
                    line.cross_size = f64::max(line.cross_size, group.own + group.other);
                }
                self.ws.items[item_index].record = record;
            }
        }

        let cross_extra = if row { extra_height } else { extra_width };
        let cross_inset = if row { inset_height } else { inset_width };
        let cross_reference = if row { cb_height } else { cb_width };
        let line_gaps = line_count.saturating_sub(1) as f64 * cross_gap;
        let lines_cross = |ws: &Workspace| {
            total(
                ws.lines[line_base..line_base + line_count]
                    .iter()
                    .map(|line| line.cross_size),
            )
        };
        let natural_cross = lines_cross(self.ws) + line_gaps;
        let cross_size = match definite_cross {
            Some(cross) if ratio_height && row => cross.max(
                (clamp_dimension(natural_cross + cross_inset, &style, !row, cross_reference, cross_extra)
                    - cross_inset)
                    .max(0.0),
            ),
            Some(cross) => cross,
            None => (clamp_dimension(
                natural_cross + cross_inset,
                &style,
                !row,
                cross_reference,
                cross_extra,
            ) - cross_inset)
                .max(0.0),
        };
        if style.wrap == FlexWrap::NoWrap && line_count != 0 {
            self.ws.lines[line_base].cross_size = cross_size;
        }
        let mut cross_free = cross_size - lines_cross(self.ws) - line_gaps;
        if style.wrap != FlexWrap::NoWrap
            && style.align_content == AlignContent::Stretch
            && cross_free > 0.0
            && line_count != 0
        {
            // Shared in 64ths as Chromium's `LayoutUnitDiffuser` shares it (Edge 158: 1000 among three lines is
            // 333.328125, 333.34375 and 333.328125, WPT css-flexbox `flex-lines/multi-line-wrap-with-column-reverse`).
            let mut diffuser = Diffuser::new(cross_free, line_count);
            for line in &mut self.ws.lines[line_base..line_base + line_count] {
                line.cross_size += diffuser.next();
            }
            cross_free = 0.0;
        }
        let (line_start, mut line_between) = if style.wrap == FlexWrap::NoWrap {
            (0.0, Diffuser::default())
        } else {
            line_distribution(
                Distribute::from_lines(style.align_content).safe(
                    style.align_content_safe,
                    cross_free,
                    cross_reverse,
                ),
                cross_free,
                line_count,
                cross_reverse,
            )
        };
        let result_base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        let mut line_cursor = line_start;
        let frame = LineFrame {
            synthesized,
            row,
            reverse,
            cross_reverse,
            main_size,
            cross_size,
            gap: main_gap,
            origin_x: style.border.left + padding.left,
            origin_y: style.border.top + padding.top,
            cb_width: inner_width,
            cb_height: percent_height,
            indefinite_main: !row && definite_main.is_none(),
            depth: depth + 1,
        };
        // The container's first baseline comes from its visually first line (the top one, wrap-reverse included):
        // the line whose candidate starts highest in a row, in a column the first line, the last with wrap-reverse
        // (the one at the inline start: Chromium 152, WPT css-flexbox `alignment/flex-align-baseline-flex-001`, a
        // column of two lines 50 high with wrap-reverse has the baseline of its left line's top item).
        // Its last baseline from its visually last line (the bottom one in a row, the last in a column, the first with
        // wrap-reverse): that line's endmost item's last baseline (Chromium's; no item is last-baseline aligned).
        let mut container_baseline: Option<(f64, f64)> = None;
        let mut container_last: Option<(f64, f64)> = None;
        let areas = if row { self.open_row_areas(child_count) } else { None };
        let telling = self.ws.tells(self.source_of(node));
        let mut told: (Vec<[f64; 2]>, Vec<told::ToldItem>) = Default::default();
        for line in line_base..line_base + line_count {
            let candidate = self.place_line(line, (node, &style), &frame, line_cursor, result_base)?;
            if let Some(areas) = areas {
                self.keep_line_area(areas, line, &frame, line_cursor);
            }
            if telling {
                let FlexLine { start, count, cross_size: across, .. } = self.ws.lines[line];
                let from = if cross_reverse { cross_size - line_cursor - across } else { line_cursor };
                let at = told.0.len() as u32;
                told.0.push([from, from + across]);
                for position in start as usize..(start + count) as usize {
                    let item = self.ws.items[self.ws.line_items[position] as usize];
                    let placed = self.ws.results[result_base + item.index as usize];
                    if placed == NONE {
                        continue;
                    }
                    let placed = &self.ws.records[placed as usize];
                    let along = if row {
                        [placed.x - item.margins.left - frame.origin_x, placed.x + placed.width + item.margins.right - frame.origin_x]
                    } else {
                        [placed.y - item.margins.top - frame.origin_y, placed.y + placed.height + item.margins.bottom - frame.origin_y]
                    };
                    let margins = if row { [item.margins.left, item.margins.right] } else { [item.margins.top, item.margins.bottom] };
                    told.1.push(told::ToldItem { lines: [[0; 2], [at, at + 1]], along, margins });
                }
            }
            if let Some(candidate) = candidate {
                if container_baseline.is_none_or(|best| if row { candidate.top < best.0 } else { cross_reverse }) {
                    container_baseline = Some((candidate.top, candidate.first));
                }
                if container_last.is_none_or(|best| if row { candidate.top >= best.0 } else { !cross_reverse }) {
                    container_last = Some((candidate.top, candidate.last));
                }
            }
            line_cursor += self.ws.lines[line].cross_size + cross_gap + line_between.next();
        }
        let mut container_baseline = container_baseline.map(|(_, baseline)| baseline);
        let mut container_last = container_last.map(|(_, baseline)| baseline);
        self.drop_lines(line_base);
        self.ws.items.truncate(item_base);
        let (mut outer_main, mut outer_cross) = (main_size + main_inset, cross_size + cross_inset);
        if gutter_width > 0.0 || gutter_height > 0.0 {
            // Scrollbars wider than the room a given or bounded size leaves empty the content box; the border box
            // keeps that size.
            let (given_main, given_cross) = if row {
                (width, height)
            } else {
                (height, width)
            };
            outer_main = given_main.unwrap_or_else(|| {
                clamp_dimension(outer_main, &style, row, main_reference, main_extra)
            });
            outer_cross = given_cross.unwrap_or_else(|| {
                clamp_dimension(outer_cross, &style, !row, cross_reference, cross_extra)
            });
        }
        let final_width = if row { outer_main } else { outer_cross };
        let final_height = if row { outer_cross } else { outer_main };
        if telling {
            self.tell_flex(node, (final_width, final_height), told.0, told.1, [row, reverse, cross_reverse]);
        }
        self.position_absolute(
            node,
            depth,
            child_base,
            child_count,
            result_base,
            final_width,
            final_height,
            padding,
            None,
            (gutter_width, gutter_height),
            false,
        )?;
        self.finish(depth, child_base, child_count, result_base)?;
        if self.contains_absolutes(node, &style) {
            self.resolve_escaping(
                node,
                depth,
                result_base,
                child_count,
                (final_width, final_height),
                (gutter_width, gutter_height),
                padding,
                None,
            )?;
        }
        let rows = areas.and_then(|start| self.push_row_areas(start, child_count));
        let record = self.new_box(
            node,
            Size {
                width: final_width,
                height: final_height,
            },
            padding,
            margin,
            result_base,
            child_count,
        )?;
        if let Some(rows) = rows {
            self.ws.grid_rows[rows].children = self.ws.records[record as usize].children;
        }
        if style.overflow_y() != Overflow::Visible {
            // A scroll container's baseline does not leave its box (Chromium clamps it).
            container_baseline =
                container_baseline.map(|baseline| f64::min(baseline, final_height));
            container_last = container_last.map(|baseline| f64::min(baseline, final_height));
        }
        self.ws.records[record as usize].baseline = container_baseline.unwrap_or(f64::NAN);
        self.set_last_baseline(record, container_last)?;
        self.ws.results.truncate(result_base);
        self.ws.children.truncate(child_base);
        Ok(record)
    }

    /// Room for the lines the items of a row flex container laid out inside columns are in (`multicol::RowArea`, as a
    /// grid's rows are kept: `keep_grid_rows`), for the columns to break it by them: where it starts. None outside columns
    /// or when there is no room for them.
    fn open_row_areas(&mut self, child_count: usize) -> Option<usize> {
        if self.columns_depth == 0 || child_count == 0 || self.ws.row_areas.try_reserve(child_count).is_err() {
            return None;
        }
        let start = self.ws.row_areas.len();
        self.ws.row_areas.resize(start + child_count, multicol::RowArea::NONE);
        Some(start)
    }

    /// Keeps where line `line`, `line_offset` down the container's content, starts and ends for each of its items.
    fn keep_line_area(&mut self, areas: usize, line: usize, frame: &LineFrame, line_offset: f64) {
        let FlexLine { start, count, cross_size, .. } = self.ws.lines[line];
        let top = frame.origin_y + if frame.cross_reverse { frame.cross_size - line_offset - cross_size } else { line_offset };
        for position in start as usize..(start + count) as usize {
            let item = self.ws.line_items[position] as usize;
            let index = self.ws.items[item].index as usize;
            self.ws.row_areas[areas + index] = multicol::RowArea { top, bottom: top + cross_size, grows: true, line: true, gap: 0.0 };
        }
    }

    /// The rows kept from `start`, one for each of `child_count` children, as the next box's to be made.
    fn push_row_areas(&mut self, start: usize, child_count: usize) -> Option<usize> {
        let (Ok(start), Ok(count)) = (u32::try_from(start), u32::try_from(child_count)) else { return None };
        self.ws.grid_rows.try_reserve(1).ok()?;
        self.ws.grid_rows.push(multicol::GridRows { children: NONE, start, count, empty: 0 });
        Some(self.ws.grid_rows.len() - 1)
    }

    /// Stable sort of the flow by `order`, without allocating: most trees use no `order`, and insertion sort is
    /// stable and in place.
    fn sort_flow(&mut self, base: usize) {
        let source = self.source;
        let order = |entry: &(u32, u32)| source.style(entry.0).order;
        let flow = &mut self.ws.flow[base..];
        if flow
            .windows(2)
            .all(|pair| order(&pair[0]) <= order(&pair[1]))
        {
            return;
        }
        for index in 1..flow.len() {
            let mut position = index;
            while position > 0 && order(&flow[position - 1]) > order(&flow[position]) {
                flow.swap(position - 1, position);
                position -= 1;
            }
        }
    }

    fn collect_lines(
        &mut self,
        item_base: usize,
        item_count: usize,
        wrap: FlexWrap,
        least: usize,
        available: Option<f64>,
        gap: f64,
        row: bool,
    ) -> Result<(usize, usize), PassError> {
        let line_base = self.ws.lines.len();
        let mut occupied = 0.0;
        for item_index in item_base..item_base + item_count {
            let item = self.ws.items[item_index];
            let size = item.hypothetical() + sum(item.margins, row);
            // Balancing counts an item at nothing at least: negative margins do not let it share a line (as Edge 158).
            let size = if wrap.balances() {
                size.max(0.0)
            } else {
                size
            };
            let breaks = if self.ws.lines.len() == line_base {
                true
            } else {
                let current = self.ws.lines[self.ws.lines.len() - 1];
                wrap != FlexWrap::NoWrap
                    && current.count != 0
                    && available
                        .is_some_and(|available| occupied + gap + size > available + EPSILON)
            };
            if breaks {
                let start = self.ws.line_items.len() as u32;
                push(
                    &mut self.ws.lines,
                    FlexLine {
                        start,
                        count: 0,
                        cross_size: 0.0,
                        start_group: BaselineGroup::default(),
                        end_group: BaselineGroup::default(),
                    },
                )?;
                occupied = 0.0;
            }
            let last = self.ws.lines.len() - 1;
            if self.ws.lines[last].count != 0 {
                occupied += gap;
            }
            push(&mut self.ws.line_items, item_index as u32)?;
            self.ws.lines[last].count += 1;
            occupied += size;
        }
        let count = self.ws.lines.len() - line_base;
        if wrap.balances() && count != 0 {
            self.rebalance_lines(line_base, count, least, available, gap, row)?;
        }
        Ok((line_base, self.ws.lines.len() - line_base))
    }

    /// The `count` lines of a `flex-wrap: balance` container broken again: in a narrower room when
    /// `flex-line-count` asks for more lines than the room makes, then shared out evenly.
    fn rebalance_lines(
        &mut self,
        line_base: usize,
        count: usize,
        least: usize,
        available: Option<f64>,
        gap: f64,
        row: bool,
    ) -> Result<(), PassError> {
        match self.least_lines(line_base, least, available, gap, row)? {
            Some((count, room, gap)) if count > 1 => {
                self.balance_lines(line_base, count, room, gap, row, true)?;
            }
            Some(_) => {}
            None => {
                if count > 1
                    && let Some(available) = available
                {
                    self.balance_lines(line_base, count, available, gap, row, false)?;
                }
            }
        }
        Ok(())
    }

    /// `flex-line-count` (CSS Flexbox 2 §flex-line-count-property): a `flex-wrap: balance` container has `least`
    /// lines at least, as many as it has items at most. When the room makes fewer, the lines are broken again in the
    /// narrowest room that does not make more than `least`, found by halving (64 steps at most); when no room makes
    /// exactly `least` (four equal items in two lines of two cannot make three), the items that end a line exactly,
    /// from the last, are taken as one 64th longer until there are enough lines. As Chromium 158's `ApplyMinLineCount`
    /// and `GreedyLineCount` (layout/flex/flex_line_breaker.cc), in its layout unit; an item counts for nothing at
    /// least and 2^34 px at most. Returns the lines made, their room and the gap in whole 64ths, with the items'
    /// sizes in `balance_sums`; `None` when the lines stand (enough already, or past 4,096 items). The lengthening
    /// stops after 1,048,576 item steps.
    #[inline(never)]
    fn least_lines(
        &mut self,
        line_base: usize,
        least: usize,
        available: Option<f64>,
        gap: f64,
        row: bool,
    ) -> Result<Option<(usize, f64, f64)>, PassError> {
        let ws = &mut *self.ws;
        let first = ws.lines[line_base].start as usize;
        let items = ws.line_items.len() - first;
        let least = least.min(items);
        if items == 0 || items > 4096 || least <= ws.lines.len() - line_base {
            return Ok(None);
        }
        // NaN counts as nothing (`f64::max`), and 4,096 sizes and gaps of 2^40 64ths add up within an i64.
        let units = |value: f64| crate::flex::in_units(value.max(0.0)).round().min((1u64 << 40) as f64) as i64;
        let gap = units(gap);
        ws.balance_sums.clear();
        let mut added = 0i64;
        for at in 0..items {
            let item = ws.items[ws.line_items[first + at] as usize];
            added += units(item.hypothetical() + sum(item.margins, row)) + gap;
            push(&mut ws.balance_sums, added)?;
        }
        let sums = &mut ws.balance_sums[..];
        let mut high = (added - gap).max(0);
        if let Some(available) = available {
            high = high.min(units(available));
        }
        let room = narrowest_room(sums, gap, least, high);
        let mut count = greedy_lines(sums, gap, room);
        let (mut bound, mut steps) = (items, (1usize << 20) / items);
        while count < least && steps > 0 {
            let Some(index) = perfect_fit(&sums[..bound], gap, room) else {
                break;
            };
            for entry in &mut sums[index..] {
                *entry += 1;
            }
            bound = index;
            steps -= 1;
            count = greedy_lines(sums, gap, room);
        }
        // The lines again, each holding what fits in that room.
        ws.lines.truncate(line_base);
        push_lines_in_room(&mut ws.lines, sums, first, gap, room)?;
        Ok(Some((ws.lines.len() - line_base, crate::flex::of_units(room as f64), crate::flex::of_units(gap as f64))))
    }

    /// `flex-wrap: balance` (as Edge 158 breaks them): the `count` lines `wrap` made, their items shared again so
    /// that the squares of what each line leaves of `available` add up to the least (the last line's too), a tie to
    /// the earlier lines' holding more. Lines are left as they are past 4,096 items or 1,048,576 entries. `summed`:
    /// the items' sizes are those `least_lines` left in `balance_sums`.
    fn balance_lines(
        &mut self,
        line_base: usize,
        count: usize,
        available: f64,
        gap: f64,
        row: bool,
        summed: bool,
    ) -> Result<(), PassError> {
        let first = self.ws.lines[line_base].start as usize;
        let items = self.ws.line_items.len() - first;
        if items > 4096 || (count + 1) * (items + 1) > 1 << 20 {
            return Ok(());
        }
        let size = |pass: &Self, at: usize| {
            if summed {
                let sums = &pass.ws.balance_sums;
                let before = if at == 0 { 0 } else { sums[at - 1] };
                return crate::flex::of_units((sums[at] - before) as f64) - gap;
            }
            let item = pass.ws.items[pass.ws.line_items[first + at] as usize];
            (item.hypothetical() + sum(item.margins, row)).max(0.0)
        };
        // costs[k * (items + 1) + j]: the least cost of the first j items in k lines; breaks: where its last starts.
        let width = items + 1;
        self.ws.balance_costs.clear();
        self.ws.balance_breaks.clear();
        for _ in 0..(count + 1) * width {
            push(&mut self.ws.balance_costs, f64::INFINITY)?;
            push(&mut self.ws.balance_breaks, 0)?;
        }
        self.ws.balance_costs[0] = 0.0;
        for lines in 1..=count {
            for end in 1..=items {
                let before = (lines - 1) * width;
                let best = self.best_last_line(&size, before, end, available, gap);
                self.ws.balance_costs[lines * width + end] = best.0;
                self.ws.balance_breaks[lines * width + end] = best.1;
            }
        }
        if self.ws.balance_costs[count * width + items].is_infinite() {
            return Ok(());
        }
        // The lines again, from the last: each one's start.
        let mut end = items;
        for line in (0..count).rev() {
            let start = self.ws.balance_breaks[(line + 1) * width + end] as usize;
            let entry = &mut self.ws.lines[line_base + line];
            entry.start = (first + start) as u32;
            entry.count = (end - start) as u32;
            end = start;
        }
        Ok(())
    }

    /// `balance_lines`' step: the least cost of the items before `end` in one line more than the costs from `before`
    /// on in `balance_costs` are for, and where its last line starts. That line runs from its start to `end`, its
    /// items as long as they fit in `available` (one alone always does).
    fn best_last_line(
        &self,
        size: &impl Fn(&Self, usize) -> f64,
        before: usize,
        end: usize,
        available: f64,
        gap: f64,
    ) -> (f64, u32) {
        let mut length = 0.0;
        let mut best = (f64::INFINITY, 0u32);
        for start in (0..end).rev() {
            length += size(self, start) + if start + 1 < end { gap } else { 0.0 };
            if start + 1 < end && length > available + EPSILON {
                break;
            }
            let earlier = self.ws.balance_costs[before + start];
            if earlier.is_infinite() {
                continue;
            }
            let slack = (available - length).max(0.0);
            let cost = earlier + slack * slack;
            // A tie goes to the later start: the earlier lines hold more.
            if cost < best.0 - EPSILON || (cost <= best.0 + EPSILON && start as u32 > best.1) {
                best = (cost, start as u32);
            }
        }
        best
    }

    /// The longest of the lines a `flex-wrap: balance` container's items make in no room at all, which only
    /// `flex-line-count` then breaks: its max-content main size (Chromium 158, `FlexLayoutAlgorithm::
    /// ComputeMinMaxSizeOfRowContainer`: the line breaker runs for the intrinsic size too, at `LayoutUnit::Max()`).
    #[inline(never)]
    fn balanced_main(
        &mut self,
        item_base: usize,
        item_count: usize,
        style: &Style,
        gap: f64,
        row: bool,
    ) -> Result<f64, PassError> {
        let (line_base, line_count) = self.collect_lines(
            item_base,
            item_count,
            style.wrap,
            least_line_count(style),
            None,
            gap,
            row,
        )?;
        let mut longest: Option<f64> = None;
        for line in line_base..line_base + line_count {
            let value = self.outer_hypothetical(line, row, gap);
            longest = Some(longest.map_or(value, |best| f64::max(best, value)));
        }
        self.drop_lines(line_base);
        Ok(longest.unwrap_or(0.0))
    }

    /// [`Self::balanced_main`] of the `count` contributions `intrinsic_content_of` left on the items' stack
    /// (`balanced_item`), which it takes back; `reference` is what a gap in percent refers to.
    #[inline(never)]
    fn balanced_content(
        &mut self,
        style: &Style,
        count: usize,
        reference: Option<f64>,
        row: bool,
    ) -> Result<f64, PassError> {
        let gap = if row { style.column_gap } else { style.row_gap };
        let gap = gap.resolve_gap(reference);
        let item_base = self.ws.items.len().saturating_sub(count);
        let item_count = self.ws.items.len() - item_base;
        let longest = self.balanced_main(item_base, item_count, style, gap, row);
        self.ws.items.truncate(item_base);
        longest
    }

    /// An item of `main` along its container's main axis, margins included, and `cross` across, for the line breaker
    /// alone (`balanced_content`, `balanced_column_width`: `target` holds `cross`).
    #[inline(never)]
    fn balanced_item(&mut self, node: u32, main: f64, cross: f64) -> Result<(), PassError> {
        push(
            &mut self.ws.items,
            FlexItem {
                node,
                index: 0,
                basis: main,
                minimum: f64::NEG_INFINITY,
                maximum: INFINITY,
                target: cross,
                frozen: true,
                violation: 0.0,
                record: NONE,
                margins: Edges::default(),
                turned: [f64::NAN; 2],
                definite_basis: true,
            },
        )
    }

    /// A column `flex-wrap: balance` container's max-content width under `flex-line-count`: as
    /// [`Self::column_wrap_width`], its columns those the count makes of `room` (its inner height, if definite).
    /// Edge 158, WPT css-flexbox `balance/balance-line-count-intrinsic-005`: three 40 x 40 items 20 apart in two
    /// columns make it 100 wide.
    #[inline(never)]
    fn balanced_column_width(
        &mut self,
        node: u32,
        depth: usize,
        style: &Style,
        room: Option<f64>,
        inner_width: Option<f64>,
    ) -> Result<f64, PassError> {
        let row_gap = style.row_gap.resolve_gap(room);
        let column_gap = style.column_gap.resolve_gap(inner_width);
        let (child_base, count) = self.push_children(node)?;
        let flow_base = self.ws.flow.len();
        for index in 0..count {
            let child = self.ws.children[child_base + index];
            if self.in_flow(child) && !self.white_space_only(child) {
                push(&mut self.ws.flow, (child, index as u32))?;
            }
        }
        self.sort_flow(flow_base);
        let item_base = self.ws.items.len();
        for flow in flow_base..self.ws.flow.len() {
            let (child, _) = self.ws.flow[flow];
            let child_style = self.style(child);
            let child_style = &*child_style;
            let margins = child_style.margin.resolve(inner_width);
            let extra = extra_of(child_style, false, inner_width);
            let base = match dimension(child_style.basis, room, extra, child_style)
                .or_else(|| dimension(child_style.height, room, extra, child_style))
            {
                Some(base) => base,
                None => self.intrinsic(child, depth + 1, false, false, inner_width, room)?,
            };
            let main = clamp_dimension(base, child_style, false, room, extra) + margins.vertical();
            let cross = self.intrinsic(child, depth + 1, true, false, inner_width, room)?
                + margins.horizontal();
            self.balanced_item(child, main, cross)?;
        }
        let item_count = self.ws.items.len() - item_base;
        let (line_base, line_count) = self.collect_lines(
            item_base,
            item_count,
            style.wrap,
            least_line_count(style),
            room,
            row_gap,
            false,
        )?;
        let mut width = line_count.saturating_sub(1) as f64 * column_gap;
        for line in line_base..line_base + line_count {
            let FlexLine { start, count, .. } = self.ws.lines[line];
            let mut widest = 0.0f64;
            for position in start as usize..(start + count) as usize {
                widest = widest.max(self.ws.items[self.ws.line_items[position] as usize].target);
            }
            width += widest;
        }
        self.drop_lines(line_base);
        self.ws.items.truncate(item_base);
        self.ws.flow.truncate(flow_base);
        self.ws.children.truncate(child_base);
        Ok(width)
    }

    fn drop_lines(&mut self, line_base: usize) {
        if let Some(first) = self.ws.lines.get(line_base) {
            self.ws.line_items.truncate(first.start as usize);
        }
        self.ws.lines.truncate(line_base);
    }

    fn outer_hypothetical(&self, line: usize, row: bool, gap: f64) -> f64 {
        let FlexLine { start, count, .. } = self.ws.lines[line];
        let items = &self.ws.line_items[start as usize..(start + count) as usize];
        total(items.iter().map(|&index| {
            let item = &self.ws.items[index as usize];
            item.hypothetical() + sum(item.margins, row)
        })) + (count as usize).saturating_sub(1) as f64 * gap
    }

    /// CSS Flexbox §9.7. Base sizes are never overwritten by clamping. Each round freezes at least one item, so
    /// this terminates even with contradictory min/max constraints.
    fn resolve_flexible_lengths(
        &mut self,
        line: usize,
        available: f64,
        gap: f64,
        row: bool,
        cb_width: Option<f64>,
    ) -> Result<(), PassError> {
        let FlexLine { start, count, .. } = self.ws.lines[line];
        let positions = start as usize..(start + count) as usize;
        let grow = self.outer_hypothetical(line, row, gap) < available;
        let fixed_space = (count as usize).saturating_sub(1) as f64 * gap
            + total(
                self.ws.line_items[positions.clone()]
                    .iter()
                    .map(|&index| sum(self.ws.items[index as usize].margins, row)),
            );
        let source = self.source;
        // Flex factors are floats in Chromium: with `flex-shrink: 0.9` the free space times 0.9f is -449.99998 of
        // -500, truncated to -449.984375 (Edge 158, WPT css-flexbox `flex-shrink-008`: 100.015625 wide, not 100).
        let float = |value: f64| f64::from(value as f32);
        let factor = |item: &FlexItem| {
            let style = source.style(item.node);
            float(if grow { style.grow } else { style.shrink })
        };
        let (uniform, in_frame) = (self.uniform, self.frame);
        let weight = |item: &FlexItem| {
            let style = view(source, item.node, uniform, in_frame);
            if grow {
                float(style.grow)
            } else {
                float(style.shrink) * (item.basis - extra_of(&style, row, cb_width)).max(0.0)
            }
        };
        for position in positions.clone() {
            let index = self.ws.line_items[position] as usize;
            let item_factor = factor(&self.ws.items[index]);
            let item = &mut self.ws.items[index];
            let hypothetical = item.hypothetical();
            item.frozen = item_factor == 0.0
                || if grow {
                    item.basis > hypothetical
                } else {
                    item.basis < hypothetical
                };
            item.target = if item.frozen {
                hypothetical
            } else {
                item.basis
            };
        }
        let occupied = |ws: &Workspace| {
            total(ws.line_items[positions.clone()].iter().map(|&index| {
                let item = &ws.items[index as usize];
                if item.frozen { item.target } else { item.basis }
            }))
        };
        let initial_free = available - fixed_space - occupied(self.ws);
        for _ in 0..=count {
            self.ws.unfrozen.clear();
            for position in positions.clone() {
                let index = self.ws.line_items[position];
                if !self.ws.items[index as usize].frozen {
                    push(&mut self.ws.unfrozen, index)?;
                }
            }
            if self.ws.unfrozen.is_empty() {
                return Ok(());
            }
            let mut free = available - fixed_space - occupied(self.ws);
            let factor_sum = total(
                self.ws
                    .unfrozen
                    .iter()
                    .map(|&index| factor(&self.ws.items[index as usize])),
            );
            if factor_sum < 1.0 && (initial_free * factor_sum).abs() < free.abs() {
                // In Chromium's layout unit (`LayoutUnit(double)` truncates).
                free = crate::flex::of_units(crate::flex::in_units(initial_free * factor_sum).trunc());
            }
            let mut weight_sum = total(
                self.ws
                    .unfrozen
                    .iter()
                    .map(|&index| weight(&self.ws.items[index as usize])),
            );
            let mut total_violation = 0.0;
            // As Chromium's `LineFlexer::ResolveFlexibleLengths`: from the last item to the first, each takes its
            // fraction of the free space still left (its weight over the weights of the items up to it), rounded to
            // 1/64 px (`LayoutUnit::FromDoubleRound`), and the first takes what is left, so the free space goes out
            // exactly (Edge 158: six items growing in 200 are 2133, 2134, 2133, 2134, 2133 and 2133 64ths wide).
            let mut left = free;
            for position in (0..self.ws.unfrozen.len()).rev() {
                let index = self.ws.unfrozen[position] as usize;
                let item_weight = weight(&self.ws.items[index]);
                let fraction = item_weight / weight_sum;
                let extra = if fraction == 1.0 {
                    left
                } else {
                    let extra = left * fraction;
                    if extra.is_finite() {
                        crate::flex::of_units(crate::flex::in_units(extra).round())
                    } else {
                        0.0
                    }
                };
                left -= extra;
                weight_sum -= item_weight;
                let item = &mut self.ws.items[index];
                let proposed = item.basis + extra;
                item.target = item.clamp(proposed);
                item.violation = item.target - proposed;
                total_violation += item.violation;
            }
            for position in 0..self.ws.unfrozen.len() {
                let index = self.ws.unfrozen[position] as usize;
                let item = &mut self.ws.items[index];
                if total_violation.abs() < EPSILON
                    || if total_violation > 0.0 {
                        item.violation > 0.0
                    } else {
                        item.violation < 0.0
                    }
                {
                    item.frozen = true;
                }
            }
        }
        Err(PassError {
            error: FlexError::NotConverged,
            node: None,
        })
    }

    /// Where the baseline a flex item is lined up by is: whether its line's items share one from the line's cross start,
    /// else from its cross end, and how far the item's own is from its margin edge on that side (Chromium's
    /// `DetermineBaselineGroup`: a baseline of another writing mode than its container's is lined up from the other
    /// side, a last one too, and `wrap-reverse` swaps the sides).
    fn item_baseline(
        &self,
        container: u32,
        (node, record, turned): (u32, u32, [f64; 2]),
        margins: Edges,
        (row, cross_reverse): (bool, bool),
        last: bool,
    ) -> (bool, f64) {
        let record = &self.ws.records[record as usize];
        let (bits, low, _) = self.baseline_mode(container, node, row, last);
        let (value, _) = self.baseline_value(node, bits, row, record, turned);
        let (low, value) = if cross_reverse {
            (low == last, cross_of(record, row) - value)
        } else {
            (low != last, value)
        };
        let margin = match (row, low) {
            (true, true) => margins.top,
            (true, false) => margins.bottom,
            (false, true) => margins.left,
            (false, false) => margins.right,
        };
        (low != cross_reverse, margin + value)
    }

    /// Place the line `line` of the items of `parent_node`; returns its baselines when it has an item.
    fn place_line(
        &mut self,
        line: usize,
        (parent_node, parent): (u32, &Style),
        frame: &LineFrame,
        line_offset: f64,
        result_base: usize,
    ) -> Result<Option<LineBaselines>, PassError> {
        let LineFrame {
            row,
            reverse,
            cross_reverse,
            main_size,
            cross_size,
            gap,
            synthesized,
            ..
        } = *frame;
        let FlexLine {
            start,
            count,
            cross_size: line_cross,
            start_group: line_start,
            end_group: line_end,
        } = self.ws.lines[line];
        // The line's baseline, from the container's border-box top: the shared baseline of its baseline-aligned
        // items, or else its visually first item's (synthesized from its border box when it has none); with the
        // line's top, which picks the container's first line.
        let mut shared = [false; 2];
        let mut first_item: Option<(f64, f64)> = None;
        let mut last_item: Option<(f64, u32)> = None;
        let mut legend = false;
        let line_top = if cross_reverse {
            frame.origin_y + cross_size - line_offset - line_cross
        } else {
            frame.origin_y + line_offset
        };
        let positions = start as usize..(start + count) as usize;
        let mut free = main_size
            - total(self.ws.line_items[positions.clone()].iter().map(|&index| {
                let item = &self.ws.items[index as usize];
                item.target + sum(item.margins, row)
            }))
            - (count as usize).saturating_sub(1) as f64 * gap;
        let auto_total: usize = self.ws.line_items[positions.clone()]
            .iter()
            .map(|&index| auto_count(&self.style(self.ws.items[index as usize].node).margin, row))
            .sum();
        if auto_total > 0 && free > 0.0 {
            // Each automatic margin in the line's order, its main-start one first, gets its share in 64ths as
            // Chromium's `LayoutUnitDiffuser` deals it (Edge 158: 160 among three is 53.328125, 53.34375 and 53.328125,
            // WPT css-flexbox `flexbox-margin-auto-horiz-001`).
            let mut diffuser = Diffuser::new(free, auto_total);
            for position in positions.clone() {
                let index = self.ws.line_items[position] as usize;
                let specified = self.style(self.ws.items[index].node).margin;
                let item = &mut self.ws.items[index];
                item.margins = diffused_margins(item.margins, &specified, (row, reverse), &mut diffuser);
            }
            free = 0.0;
        }
        let (start_offset, mut between) = line_distribution(
            Distribute::from_justify(parent.justify_content).safe(
                parent.justify_content_safe,
                free,
                reverse,
            ),
            free,
            count as usize,
            reverse,
        );
        let mut cursor = start_offset;
        for position in positions {
            let index = self.ws.line_items[position] as usize;
            let item = self.ws.items[index];
            let style = self.style(item.node);
            let style = &*style;
            let align = alignment(parent, style);
            let mut record = item.record;
            let mut item_cross = cross_of(&self.ws.records[record as usize], row);
            let mut cross_free = line_cross - item_cross - sum(item.margins, !row);
            let auto_cross = has_auto_margins(&style.margin, !row);
            if let Some(room) = line_room(style, row, line_cross, item.margins) {
                // A `stretch` cross size, minimum or maximum: laid out again in the room of its line. An automatic
                // size its alignment stretches fills that room too.
                let filled = (align.stretches() && !auto_cross).then_some(room);
                let indefinite = frame.indefinite_main
                    && !item.definite_basis
                    && self.reads_percent_height(item.node);
                let (width, height, limit) = if row {
                    (Some(item.target), filled.filter(|_| style.height.is_auto()), None)
                } else {
                    (filled.filter(|_| style.width.is_auto()), Some(item.target), Some(room))
                };
                self.flexed = item.node;
                self.room = if row {
                    (item.node, None, Some(room))
                } else {
                    (item.node, Some(room), None)
                };
                let laid = self.compute(
                    item.node,
                    frame.depth,
                    frame.cb_width,
                    frame.cb_height,
                    width,
                    height,
                    limit,
                    None,
                    false,
                    !row && indefinite,
                );
                self.flexed = NONE;
                self.room = (NONE, None, None);
                record = laid?;
                item_cross = cross_of(&self.ws.records[record as usize], row);
                cross_free = line_cross - item_cross - sum(item.margins, !row);
            } else if align.stretches()
                && !auto_cross
                && let own = (if row { style.height } else { style.width })
                && (own.is_auto() || own.basis() == Some(Length::Auto))
            {
                let mut stretched = (line_cross - sum(item.margins, !row)).max(0.0);
                if !own.is_auto() {
                    stretched = calculated(own, stretched, frame.cb_height.filter(|_| row), extra_of(style, !row, frame.cb_width), style);
                }
                let indefinite = frame.indefinite_main
                    && !item.definite_basis
                    && self.reads_percent_height(item.node);
                self.flexed = item.node;
                record = if row {
                    self.compute(
                        item.node,
                        frame.depth,
                        frame.cb_width,
                        frame.cb_height,
                        Some(item.target),
                        Some(stretched),
                        None,
                        None,
                        false,
                        false,
                    )?
                } else {
                    self.compute(
                        item.node,
                        frame.depth,
                        frame.cb_width,
                        frame.cb_height,
                        Some(stretched),
                        Some(item.target),
                        None,
                        None,
                        false,
                        indefinite,
                    )?
                };
                self.flexed = NONE;
                item_cross = cross_of(&self.ws.records[record as usize], row);
                cross_free = line_cross - item_cross - sum(item.margins, !row);
            } else if !row
                && parent.wrap != FlexWrap::NoWrap
                && !auto_cross
                && style.width.is_auto()
                && line_cross > frame.cross_size + EPSILON
                && item_cross + sum(item.margins, !row) < line_cross - EPSILON
            {
                // A multi-line column's line wider than the container: an item not stretched fits in the line, not
                // in the container (as Chromium).
                let room = (line_cross - sum(item.margins, !row)).max(0.0);
                let indefinite = frame.indefinite_main
                    && !item.definite_basis
                    && self.reads_percent_height(item.node);
                self.flexed = item.node;
                record = self.compute(
                    item.node,
                    frame.depth,
                    frame.cb_width,
                    frame.cb_height,
                    None,
                    Some(item.target),
                    Some(room),
                    None,
                    false,
                    indefinite,
                )?;
                self.flexed = NONE;
                item_cross = cross_of(&self.ws.records[record as usize], row);
                cross_free = line_cross - item_cross - sum(item.margins, !row);
            }
            let mut margins = item.margins;
            let mut cross_offset = 0.0;
            if auto_cross {
                if cross_free >= 0.0 {
                    let share = unit_div(cross_free, auto_count(&style.margin, !row));
                    margins = auto_margins(margins, &style.margin, !row, share);
                } else {
                    // Oversized auto-margin items overflow at cross-end, not equally on both sides.
                    margins = set_end(
                        margins,
                        !row,
                        cross_reverse,
                        end_edge(margins, !row, cross_reverse) + cross_free,
                    );
                }
            } else {
                cross_offset = match align {
                    Align::FlexEnd => cross_free,
                    Align::Center => unit_div(cross_free, 2),
                    // Its baseline on the one its line's items share, from the line's start or its end.
                    Align::Baseline | Align::LastBaseline => {
                        let (start, own) = self.item_baseline(
                            parent_node,
                            (item.node, record, item.turned),
                            margins,
                            (row, cross_reverse),
                            align == Align::LastBaseline,
                        );
                        let outer = item_cross + sum(margins, !row);
                        shared[usize::from(!start)] = true;
                        if start {
                            line_start.own - own
                        } else {
                            line_cross - line_end.own - (outer - own)
                        }
                    }
                    _ => 0.0,
                };
                // `safe` (CSS Box Alignment 3 §4.4): an item larger than its line is aligned to the line's start, the
                // top or left one whatever `wrap-reverse` says (Chromium 158, `FlexLayoutAlgorithm::
                // GiveItemsFinalPositionAndSize`: the line's free space is taken as nothing).
                if cross_free < 0.0
                    && safely_aligned(parent, style)
                    && !matches!(align, Align::Baseline | Align::LastBaseline)
                {
                    cross_offset = if cross_reverse { cross_free } else { 0.0 };
                }
            }
            self.ws.items[index].margins = margins;
            self.ws.items[index].record = record;
            cursor += start_edge(margins, row, reverse);
            let logical_cross =
                line_offset + cross_offset + start_edge(margins, !row, cross_reverse);
            let physical_main = if reverse {
                main_size - cursor - item.target
            } else {
                cursor
            };
            let physical_cross = if cross_reverse {
                cross_size - logical_cross - item_cross
            } else {
                logical_cross
            };
            let x = frame.origin_x + if row { physical_main } else { physical_cross };
            let y = frame.origin_y + if row { physical_cross } else { physical_main };
            let placed = self.place(record, x, y, margins, frame.cb_width, frame.cb_height)?;
            self.ws.results[result_base + item.index as usize] = placed;
            let placed = &self.ws.records[placed as usize];
            let baseline = match placed.first_baseline() {
                Some(own) => placed.y + own,
                // A button whose content has no line is on its line by its content box's bottom, wherever its content
                // is in it (Blink's `HTMLButtonElement::AdjustStyle`, `InlineBlockBaselineEdge::kContentBox`).
                None if style.anonymous && !row => frame.origin_y + main_size,
                None => placed.y + placed.height * synthesized,
            };
            let main_position = if row { placed.x } else { placed.y };
            // A fieldset's legend (an anonymous box without a baseline) gives it none, and then its content without one
            // neither (Chromium 152, WPT css-flexbox `alignment/flex-align-baseline-fieldset-001`).
            let own = placed.first_baseline().is_some();
            legend |= style.anonymous && style.contain & contain::NO_BASELINE != 0;
            if (own || !legend) && first_item.is_none_or(|(position, _)| main_position < position) {
                first_item = Some((main_position, baseline));
            }
            if (own || !legend) && last_item.is_none_or(|(position, _)| main_position >= position) {
                last_item = Some((
                    main_position,
                    self.ws.results[result_base + item.index as usize],
                ));
            }
            cursor += item.target + end_edge(margins, row, reverse) + gap + between.next();
        }
        // The baselines its items share: from the line's top (its start, but with wrap-reverse) and from its bottom.
        let from_top = |shared: bool, group: BaselineGroup| {
            (row && shared).then_some(line_top + if cross_reverse { line_cross - group.own } else { group.own })
        };
        let from_bottom = |shared: bool, group: BaselineGroup| {
            (row && shared).then_some(line_top + if cross_reverse { group.own } else { line_cross - group.own })
        };
        let (start, end) = (from_top(shared[0], line_start), from_bottom(shared[1], line_end));
        let (top, bottom) = if cross_reverse { (end, start) } else { (start, end) };
        Ok(first_item.map(|(_, own)| LineBaselines {
            top: line_top,
            first: top.or(bottom).unwrap_or(own),
            last: bottom.or(top).unwrap_or_else(|| {
                last_item.map_or(own, |(_, record)| {
                    let placed = &self.ws.records[record as usize];
                    match self.ws.last_baseline(placed) {
                        Some(own) => placed.y + own,
                        None if !row && self.style(placed.node).anonymous => own,
                        None => placed.y + placed.height * synthesized,
                    }
                })
            }),
        }))
    }

    /// How far the text of `node`, whose lines have the font `strut`, reaches before and after their baseline in the block
    /// direction, by its `text-box-edge`: where `vertical-lr` lines are turned over, its over edge is the one after.
    fn text_edges(&self, node: u32, strut: &crate::flex::Strut) -> (f64, f64) {
        let (over, under) = strut.area;
        let mode = self.line_mode(node);
        // (How much higher the lines' baseline is than the alphabetic one.)
        let raised = over - mode.area((over, under)).0;
        let text_box = self.style(node).text_box;
        let over = match text_box & (text_box::CAP | text_box::EX) {
            0 => over,
            text_box::CAP => in_units(strut.cap_height),
            _ => in_units(strut.x_height),
        };
        let under = if text_box & text_box::ALPHABETIC != 0 { 0.0 } else { under };
        let (over, under) = (over - raised, under + raised);
        if mode.turned() { (under, over) } else { (over, under) }
    }

    /// How far below the top of its first line, which floats may have put lower, the text of `node` starts, by its
    /// `text-box-edge` (Chromium 152 `inline_layout_algorithm.cc`, `ApplyTextBoxTrim`).
    fn trimmed_start(&self, node: u32, lines: &crate::inline::Lines) -> f64 {
        let (Some(baseline), Some(strut)) = (lines.first_baseline, self.line_strut(node, true, lines.fits.map_or(1.0, |[first, _]| first))) else {
            return 0.0;
        };
        baseline - self.ws.run_lines.first().map_or(0.0, |line| line[0]) - self.text_edges(node, &strut).0
    }

    /// How far above the bottom of its lines, which start at `top`, it ends: not above the floats that a break there clears.
    pub(super) fn trimmed_end(&self, node: u32, lines: &crate::inline::Lines, top: f64) -> f64 {
        let (Some(baseline), Some(strut)) = (lines.last_baseline, self.line_strut(node, lines.count == 1, lines.fits.map_or(1.0, |[_, last]| last))) else {
            return 0.0;
        };
        let trimmed = lines.height - baseline - self.text_edges(node, &strut).1;
        match self.clearance_line(lines.clear) {
            Some(line) => trimmed.min((top + lines.height - (line - self.floats.y)).max(0.0)),
            None => trimmed,
        }
    }

    // ───────────────────────────── block and absolute (Positioning.cs) ─────────────────────────────

    /// `block`'s parts that lay no child out, apart from it: its frame is held by every level of a deep page, and an unoptimised
    /// build gives each value of a part a place of its own there (past 4 MiB at the deepest, on Windows).
    ///
    /// Its width when nothing gives it: its content's, shrunk to fit.
    #[inline(never)]
    fn shrunk_block_width(&mut self, node: u32, depth: usize, sizes: &Sizing, limit_width: Option<f64>) -> Result<f64, PassError> {
        let &Sizing { cb_width, cb_height, height, extra_width, extra_height, gutter_width, gutter_height, indefinite_height, .. } = sizes;
        let style = self.style(node);
        // The content's width with the children's percentage heights resolved as they will be laid out:
        // against this box's height when it is definite (a stretched flex item's, say), so that a child's
        // ratio can transfer it.
        let known_height = match height {
            _ if style.anonymous => None,
            Some(height) if !indefinite_height && self.reads_percent_height(node) => {
                Some((height - extra_height - gutter_height).max(0.0))
            }
            _ => None,
        };
        let natural = self.intrinsic_content(
            node,
            depth,
            true,
            false,
            cb_width,
            cb_height,
            known_height,
        )? + extra_width
            + gutter_width;
        // Shrink-to-fit (CSS 2.1 §10.3.5): the room, within the min-content and max-content widths.
        let mut natural = match limit_width {
            Some(limit) if limit < natural => f64::max(
                limit,
                self.intrinsic_content(
                    node,
                    depth,
                    true,
                    true,
                    cb_width,
                    cb_height,
                    known_height,
                )? + extra_width
                    + gutter_width,
            ),
            _ => natural,
        };
        if let (Some(ratio), None) = (style.aspect_ratio, height) {
            natural = transferred_limits(
                &style,
                true,
                ratio,
                cb_height,
                extra_height,
                extra_width,
            )
            .clamp(natural);
        }
        Ok(clamp_dimension(natural, &style, true, cb_width, extra_width))
    }

    /// The boxes of a block that collapse through after the last one that does not lose their margins, with a block-end
    /// `margin-trim`: they sit at the content's end (Edge 158).
    #[inline(never)]
    fn trim_block_end(&mut self, (child_base, child_count, result_base): (usize, usize, usize), (inner_width, own_height): (f64, Option<f64>), committed: f64) {
        for index in (0..child_count).rev() {
            let child = self.ws.children[child_base + index];
            if !self.in_flow(child) || self.floating(child) {
                continue;
            }
            let placed = self.ws.results[result_base + index];
            if self.inline_level(child) || placed == NONE {
                break;
            }
            if !self.collapse_of(&self.ws.records[placed as usize]).through {
                // The last box that does not collapse through: the margins that adjoin this box's end through
                // that one's end are trimmed too.
                self.trim_nested_end(placed);
                break;
            }
            let (_, shift) = self
                .source
                .style(child)
                .relative_offset(Some(inner_width), own_height);
            self.ws.records[placed as usize].y = committed + shift;
        }
    }

    /// Shares a block's content out between its columns: their height, how many hold content and its entry of rows
    /// (`Pass::share_columns`); what its record needs of them goes to `own_columns`, its baselines to its columns.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn share_block_columns(
        &mut self,
        (node, own_run, ends): (u32, bool, u8),
        sizes: &Sizing,
        columns: multicol::Columns,
        (child_base, child_count, result_base, runs_at_entry, statics): (usize, usize, usize, usize, usize),
        (content_left, available_width): (f64, f64),
        inner_height: Option<f64>,
        own_columns: &mut OwnColumns,
        [first_baseline, last_baseline]: [&mut Option<f64>; 2],
    ) -> Result<(f64, u16, Option<usize>), PassError> {
        let &Sizing { cb_height, padding, extra_height, gutter_height, .. } = sizes;
        let style = self.style(node);
        let multicol = self.multicol_of(node).unwrap_or_default();
        let content_top = style.border.top + padding.top;
        let maximum = dimension(style.max_height, cb_height, extra_height, &style)
            .map(|maximum| (maximum - extra_height - gutter_height).max(0.0));
        if own_run {
            let (lines, trims, breaks) = own_columns.lines.take().unwrap_or_default();
            let (height, filled, own) = self.share_own_lines(
                node,
                &style,
                multicol,
                columns,
                (&lines, &trims, [style.text_box, ends]),
                breaks,
                (inner_height, content_top),
                maximum,
            )?;
            self.move_run_boxes(result_base..result_base + child_count, &lines, &own, content_top);
            // Its baselines follow its lines to their columns (the lines' tops are from the content box's top).
            let from_content = |baseline: Option<f64>| baseline.map(|baseline| baseline - content_top);
            let (first, last) = own.baselines(&lines, from_content(*first_baseline), from_content(*last_baseline));
            (*first_baseline, *last_baseline) =
                (first.map(|first| first + content_top), last.map(|last| last + content_top));
            own_columns.moved = Some(own);
            Ok((height, filled, None))
        } else {
            let (height, filled, entry, own, [first, last]) = self.share_columns(
                node,
                &style,
                multicol,
                columns,
                (child_base, child_count, result_base, runs_at_entry, statics),
                (content_top, content_left, available_width),
                (inner_height, sizes.given_height),
                maximum,
                ends,
            )?;
            // Its baselines are its columns' (`Pass::column_baselines`).
            if first.is_some() || last.is_some() {
                (*first_baseline, *last_baseline) = (first, last);
            }
            own_columns.runs = own;
            Ok((height, filled, entry))
        }
    }

    /// Moves a block's content down by `shift` (`align-content`), its static positions with it.
    #[inline(never)]
    fn move_block_content(&mut self, (child_base, child_count, result_base, statics): (usize, usize, usize, usize), shift: f64) {
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let placed = self.ws.results[result_base + index];
            if self.in_flow(child) && placed != NONE {
                // The placed copy was made by this call: nothing else refers to it yet.
                self.ws.records[placed as usize].y += shift;
            }
            self.ws.statics[statics + index] += shift;
        }
    }

    /// Keeps the lines and runs of a block that its columns moved, for the painter; `content`: its content box's size.
    #[inline(never)]
    fn keep_own_columns(&mut self, record: u32, own_columns: OwnColumns, content: [f64; 2]) -> Result<(), PassError> {
        if let Some(own) = own_columns.moved {
            // Its own lines in its columns, for the painter: its children start past every identity given so far, so
            // the list stays in their order.
            let children = self.ws.records[record as usize].children;
            let ws = &mut *self.ws;
            let start = ws.column_shifts.len();
            if start + own.shifts.len() >= NONE as usize
                || ws.column_shifts.try_reserve(own.shifts.len()).is_err()
                || ws.column_lines.try_reserve(1).is_err()
            {
                return Err(allocation_failed());
            }
            let frame = self.frame;
            ws.column_shifts.extend(own.shifts.iter().map(|&shift| multicol::LineShift { dx: multicol::painted_dx(frame, shift.dx), ..shift }));
            // (On the page for the painter, which sets a vertical frame's lines in its terms: `paint::Turn`.)
            ws.column_lines.push(multicol::ColumnLines {
                children,
                frame: multicol::painted(self.frame, own.frame, content),
                start: start as u32,
                count: own.shifts.len() as u32,
            });
        }
        if let Some(own) = own_columns.runs {
            // Its runs between blocks in its columns (`multicol::place_runs`, their shifts already in the table): its
            // frame (no shift of its own, the runs carry theirs), then the runs by its layout identity, which is past
            // every one given so far, so both lists stay in their order.
            let children = self.ws.records[record as usize].children;
            let ws = &mut *self.ws;
            if ws.column_lines.try_reserve(1).is_err() || ws.column_runs.try_reserve(own.runs.len()).is_err() {
                return Err(allocation_failed());
            }
            ws.column_lines.push(multicol::ColumnLines {
                children,
                frame: multicol::painted(self.frame, own.frame, content),
                start: ws.column_shifts.len() as u32,
                count: 0,
            });
            ws.column_runs.extend(own.runs.iter().map(|&run| multicol::ColumnRun { children, ..run }));
        }
        Ok(())
    }

    /// `lay_out_run` again, at another place or among other floats: without what the time before left (`float_anchors` and
    /// `run_statics` as they were).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn lay_out_run_again(
        &mut self,
        (anchors, statics): (usize, usize),
        node: u32,
        depth: usize,
        run: (usize, usize, usize),
        result_base: usize,
        sizes: (Option<f64>, Option<f64>, Option<f64>),
        at: (f64, f64),
    ) -> Result<crate::inline::Lines, PassError> {
        self.ws.float_anchors.truncate(anchors);
        self.ws.run_statics.truncate(statics);
        self.lay_out_run(node, depth, run, result_base, sizes, at, true)
    }

    fn block(
        &mut self,
        node: u32,
        depth: usize,
        sizes: Sizing,
        limit_width: Option<f64>,
        collapse: bool,
    ) -> Result<u32, PassError> {
        let Sizing {
            cb_width,
            cb_height,
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
            ratio_height,
            gutter_width,
            gutter_height,
            indefinite_height,
            ..
        } = sizes;
        let style = self.style(node);
        // The html element of a quirks-mode document or its body (`margin_trim::FILLS`), with an auto height, fills its
        // room: its containing block's height, or the room an html element of auto height fills for its body.
        let fill_room = (style.margin_trim & margin_trim::FILLS != 0
            && height.is_none()
            && style.height.is_auto()
            && !self.frame.is_vertical())
            .then_some(cb_height.or(self.filled))
            .flatten();
        let width = match width {
            Some(width) => width,
            None => self.shrunk_block_width(node, depth, &sizes, limit_width)?,
        };
        let inner_width = (width - extra_width - gutter_width).max(0.0);
        // Children resolve their percentages against it, unless it is indefinite for them (§9.8).
        let passed = passes_height(&style) && (height.is_none() || indefinite_height);
        // (A cell's height goes to its own children alone: Edge 159, WPT css-tables
        // `percentages-grandchildren-quirks-mode-001`.)
        let from_cell = !style.anonymous
            && passed
            && self.source.parent(self.source_of(node)).is_some_and(|parent| self.own_style(parent).display == Display::TableCell);
        let inner_height = if style.anonymous || passed && style.margin_trim & margin_trim::FILLS == 0 {
            cb_height.filter(|_| !from_cell)
        } else if passed {
            fill_room.map(|room| {
                (room - style.margin.resolve(self.edge_basis(node, cb_width)).vertical() - extra_height - gutter_height)
                    .max(0.0)
            })
        } else {
            height.filter(|_| !indefinite_height).map(|height| (height - extra_height - gutter_height).max(0.0))
        };
        // An offset is of this box's own height, not of one that goes up through it.
        let own_height = inner_height.filter(|_| !passed);
        let (child_base, child_count) = self.push_children(node)?;
        // A multi-column container lays its children out at the width of a column, then shares them out between
        // its columns (`multicol.rs`, document ABI 44).
        let columns = self.columns_of(node, &style, inner_width, (child_base, child_count));
        // Its content is one run of lines, which its columns share out (`multicol::share_own_lines`): the lines the
        // run got, what may be trimmed of each, and whether the columns may break between them.
        let own_run = columns.is_some_and(|(_, run)| run);
        let columns = columns.map(|(columns, _)| columns);
        let mut own_columns = OwnColumns::default();
        self.columns_depth += u32::from(columns.is_some());
        let columns_mode = self.columns_mode;
        if columns.is_some() {
            self.columns_mode = self.frame.mode;
        }
        let available_width = inner_width;
        let inner_width = columns.map_or(inner_width, |columns| columns.width);
        // Its spanners, and those deeper in the blocks that let them through, take its content box's width.
        if columns.is_some() {
            self.span_width = Some(available_width);
        }
        let result_base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        // The block formatting context (`float.rs`): its parent's when this box is in its flow (handed over just
        // before), else its own.
        let outer_space = self.floats;
        let (shared, above) = match self.shared {
            Some((shared, space, above)) if shared == node => {
                self.shared = None;
                (Some(space), above)
            }
            _ => (None, None),
        };
        let own_context = shared.is_none();
        let space = shared.unwrap_or(FloatSpace {
            base: self.ws.exclusions.len(),
            x: 0.0,
            y: 0.0,
        });
        let floats_at_entry = self.ws.exclusions.len();
        let lines_at_entry = self.ws.float_lines.len();
        let sets_at_entry = self.ws.line_sets.len();
        let runs_at_entry = self.ws.pending_runs.len();
        self.floats = space;
        // The lines trimmed (CSS Inline 3 §5.1): by this box's own `text-box-trim`, or by a container's with no border nor
        // padding of this box between them. (In columns, each has its own besides: `trim_costs`.)
        let (trim_first, trim_last) = {
            let given = if self.trims.0 == node { std::mem::replace(&mut self.trims, (NONE, 0)).1 } else { 0 };
            let bare_start = padding.top == 0.0 && style.border.top == 0.0;
            let bare_end = padding.bottom == 0.0 && style.border.bottom == 0.0;
            let trims = |bit: u8, bare: bool| style.text_box & bit != 0 || (bare && given & bit != 0);
            (trims(text_box::START, bare_start), trims(text_box::END, bare_end))
        };
        // The children its first and last lines are in: the first and last ones in its flow, lines or none in them.
        let flows_in = |pass: &Self, index: usize| {
            let child = pass.ws.children[child_base + index];
            pass.in_flow(child) && !pass.floating(child)
        };
        let first_in_flow = if trim_first { (0..child_count).find(|&index| flows_in(self, index)) } else { None };
        let clamping = self.clamp.is_some();
        let last_of_all = if trim_last || clamping { (0..child_count).rev().find(|&index| flows_in(self, index)) } else { None };
        let last_in_flow = last_of_all.filter(|_| trim_last);
        // Whether something follows, under a clamp, what ends before the child `end`.
        let followed = |end: usize| clamping && last_of_all.is_some_and(|last| last >= end);
        let content_left = style.border.left + padding.left;
        // Margin collapsing (CSS 2.1 §8.3.1). A block box in its parent's formatting context shares its top margin
        // with its first child's when no border or padding separates them, and its bottom margin with its last
        // child's when its height is also auto; a scroll container, or a block whose content is aligned, starts a
        // formatting context of its own.
        let own = collapse
            && !independent_context(&style)
            && !style.position.out_of_flow()
            && columns.is_none()
            && self.multicol_of(node).is_none();
        let own_top = own && padding.top == 0.0 && style.border.top == 0.0;
        // What the last line before the next content leaves under it (`LineRoom::under`): the previous sibling's for this
        // box's first content, `None`.
        let given_under = if self.under_room.0 == node {
            std::mem::replace(&mut self.under_room, (NONE, 0.0)).1
        } else {
            0.0
        };
        let mut under_room: Option<f64> = None;
        let mut first_moved = 0.0;
        let own_bottom =
            own && padding.bottom == 0.0 && style.border.bottom == 0.0 && height.is_none();
        // `committed` is where the next box would start without the margins still pending in `active`.
        let mut committed = style.border.top + padding.top;
        // Where the line clamp's last line ends in this box, when it is in it.
        let mut clamp_end: Option<f64> = None;
        // Whether it began past a clamp's last line; the runs and boxes past one that ends in it give it no baseline.
        let past = self.clamp == Some(0);
        let mut active = MarginSet::ZERO;
        let mut first = MarginSet::ZERO;
        let mut collapsing_first = true;
        let mut all_through = true;
        // All that is in it is the line of an empty editing host.
        let mut empty_line = false;
        // The children since a cleared one all collapse through: their margins stay in this box (see the loop).
        let mut after_clearance = false;
        let statics = self.ws.statics.len();
        // (Where its own columns' entries start: those of a container it is in, past it, stay.)
        let static_columns = self.ws.static_columns.len();
        let run_statics = self.ws.run_statics.len();
        let mut static_y = committed;
        // A block container's first baseline is its first in-flow child's that has one, its last baseline its last
        // one's (an inline-block's, its last line box's: `inline_block_part`).
        let mut first_baseline: Option<f64> = None;
        let mut last_baseline: Option<f64> = None;
        let inline_block = style.inline && style.display == Display::FlowRoot && style.inline_baseline.source == BaselineSource::Auto;
        // Children before this index were laid out with a run of inline-level boxes.
        let mut run_end = 0usize;
        // How much lower the run after an `initial-letter` starts.
        let mut lowered = 0.0;
        // How much of it is for the lines the letter is raised by.
        let mut raised = 0.0;
        // The layout root's first block-level child in its flow is the root element.
        let mut root_element_seen = false;
        // The line of its outside marker when that is no part of its own lines (how far it reaches over its baseline), until
        // a child has a line for it; and where the static position of the marker's box is, if out of the flow.
        let mut marker: Option<(f64, Option<usize>)> = None;
        // The room its body fills (`Pass::filled`): its own less its margins, border, padding and scrollbar.
        let outer_filled = std::mem::replace(
            &mut self.filled,
            fill_room.map(|room| (room - margin.vertical() - extra_height - gutter_height).max(0.0)),
        );
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            self.push_static(node, child, index >= run_end, (static_y, content_left, inner_width))?;
            if index < run_end || !self.in_flow(child) {
                // (Before them, what `::first-line` gives the item.)
                if index < 2 && marker.is_none() && columns.is_none() && self.marks_item(child) {
                    marker = self.marker_line(node, child).map(|over| (over, None));
                } else if index < 3
                    && let Some((_, out)) = &mut marker
                    && self.own_style(child).contain & contain::SPACED != 0
                {
                    *out = Some(statics + index);
                }
                continue;
            }
            if self.floating(child) {
                // Out of the flow, where the next box would start (margins collapsing through this box's top are
                // outside it).
                let top = committed
                    + if collapsing_first && own_top {
                        0.0
                    } else {
                        active.resolve()
                    };
                let sizes = (inner_width, inner_height);
                self.ws.results[result_base + index] = if self.own_style(child).initial_letter.is_some() {
                    let (letter, [below, over]) = self.lay_out_letter((node, child), depth, sizes, content_left, top)?;
                    (lowered, raised) = (below + over, over);
                    letter
                } else {
                    self.lay_out_float(child, depth, sizes, content_left, top)?
                };
                continue;
            }
            if self.inline_level(child) {
                // This child, and the inline-level (or out-of-flow) ones after it, in line boxes: an anonymous block
                // box, without margins; one with lines ends the margins collapsing before it.
                let end = self.run_end(child_base, index, child_count);
                run_end = end;
                let offset = if collapsing_first && own_top {
                    0.0
                } else {
                    active.resolve()
                };
                let (lowered, raised) = (std::mem::take(&mut lowered), std::mem::take(&mut raised));
                let clamped_before = self.clamp == Some(0);
                let mut run_top = committed + offset + lowered;
                let blocks = self.ws.clamped_blocks.len();
                let outer_blocks = std::mem::replace(&mut self.clamp_run, blocks);
                // The run's floats go where they come: at the top of the line the content before them ends on when
                // they fit beside it, else below it (at the run's top before any content); then its lines are
                // broken around them (CSS 2.1 §9.5.1).
                let scratch = self.ws.float_children.len();
                let anchors = self.ws.float_anchors.len();
                let statics_mark = self.ws.run_statics.len();
                let ends_run = if last_in_flow.is_some_and(|last| last < end) { node } else { NONE };
                let outer_ends = std::mem::replace(&mut self.ends_trimmed, ends_run);
                let outer_end = self.clamp_end;
                self.clamp_end.followed |= followed(end);
                let line_blocks = self.ws.line_blocks.len();
                let outer_flow = std::mem::replace(&mut self.run_flow, float::RunFlow { base: line_blocks, around: None });
                let mut lines = self.lay_out_run(
                    node,
                    depth,
                    (child_base, index, end),
                    result_base,
                    (Some(inner_width), inner_height, own_height),
                    (content_left, run_top),
                    true,
                )?;
                // The blocks in its inline boxes with the lines a clamp has left where they are.
                if self.ws.clamped_blocks.len() > blocks && self.share_clamp(blocks, lines.count) {
                    lines = self.lay_out_run_again((anchors, statics_mark), node, depth, (child_base, index, end), result_base, (Some(inner_width), inner_height, own_height), (content_left, run_top))?;
                }
                // A block on its first line: its top margin collapses as a block child's would, before the run's floats
                // are placed from its top (Edge 158, WPT CSS2 `float-after-block-with-collapsed-margin-inside-inline`).
                if let Some(top) = self.run_collapsed_top(
                    committed,
                    active,
                    collapsing_first && own_top,
                    collapsing_first && style.margin_trim & margin_trim::BLOCK_START != 0,
                ) && (top + lowered - run_top).abs() > 1e-9
                {
                    run_top = top + lowered;
                    lines = self.lay_out_run_again((anchors, statics_mark), node, depth, (child_base, index, end), result_base, (Some(inner_width), inner_height, own_height), (content_left, run_top))?;
                }
                // Its first line trimmed: the run starts higher, its floats with it. A block's, on its first line or its last,
                // is trimmed in it (as a child block's: WPT css-inline `text-box-trim-block-in-inline-end-002`).
                let holds = |child: Option<usize>| child.is_some_and(|child| (index..end).contains(&child));
                let [on_first, on_last] = self.ws.run_end_blocks;
                let on_first = on_first.filter(|_| collapsing_first && holds(first_in_flow));
                let on_last = on_last.filter(|_| holds(last_in_flow));
                let outer_trims = self.line_trims;
                if on_first.is_some() || on_last.is_some() {
                    self.line_trims = [on_first.unwrap_or(NONE), on_last.unwrap_or(NONE)];
                    lines = self.lay_out_run_again((anchors, statics_mark), node, depth, (child_base, index, end), result_base, (Some(inner_width), inner_height, own_height), (content_left, run_top))?;
                }
                if on_first.is_none() && collapsing_first && lines.count > 0 && holds(first_in_flow) {
                    // (The room of a raised `initial-letter` too: WPT css-inline `text-box-trim-initial-letter-start-001`.)
                    let trim = self.trimmed_start(node, &lines) + raised;
                    if trim != 0.0 {
                        let on_top = lines.first_baseline;
                        run_top -= trim;
                        lines = self.lay_out_run_again((anchors, statics_mark), node, depth, (child_base, index, end), result_base, (Some(inner_width), inner_height, own_height), (content_left, run_top))?;
                        // The floats before it go up with it, unless it went below them; the lines go around where they were
                        // (Chromium 152, probed; WPT css-inline `out-of-flow-002`).
                        for at in 0..index {
                            let child = self.ws.children[child_base + at];
                            if lines.first_baseline == on_top && self.in_flow(child) && self.floating(child) {
                                let placed = self.ws.records[self.ws.results[result_base + at] as usize];
                                self.ws.results[result_base + at] = self.push_record(BoxRecord { y: placed.y - trim, ..placed })?;
                            }
                        }
                    }
                }
                // Ruby annotations over its first line: it goes down by what they need more than the padding or the
                // margins above it (Chromium 152 `block_layout_algorithm.cc`, `BlockStartAnnotationSpace`).
                if self.annotated && lines.count > 0 && lines.over != 0.0 {
                    let first_content = under_room.is_none();
                    let mut room = padding.top;
                    if first_content && style.border.top == 0.0 || collapsing_first && own_top {
                        let above = above.map_or(MarginSet::ZERO, |above| above.margins).join(active).resolve();
                        if lines.over > 0.0 || above < 0.0 {
                            self.rooms_above = self.rooms_above.wrapping_add(1);
                        }
                        room = above + under_room.unwrap_or(given_under + padding.top);
                    } else if let Some(under) = under_room {
                        room = active.resolve() + under;
                    }
                    // Margins that go up past that room put the line in the room over its own content.
                    let moved = if lines.over > 0.0 {
                        (lines.over - room.max(0.0)).max(0.0)
                    } else {
                        room.min(0.0).max(lines.over)
                    };
                    if first_content {
                        first_moved = moved;
                    }
                    if moved.abs() > 1e-9 {
                        run_top += moved;
                        lines = self.lay_out_run_again((anchors, statics_mark), node, depth, (child_base, index, end), result_base, (Some(inner_width), inner_height, own_height), (content_left, run_top))?;
                    }
                }
                let nested = self.ws.nested_floats.len();
                if self.ws.float_anchors.len() > anchors {
                    let count = self.ws.float_anchors.len() - anchors;
                    // Chromium places a float while it breaks the lines, around the floats before it (`inline/
                    // line_breaker.cc`, `HandleFloat`). A float that comes after other content than the float before
                    // it is anchored by lines broken around the floats placed so far (Edge 158, WPT CSS2
                    // `floats-137`: a word a first float pushes two lines down takes the floats after it there);
                    // a bounded number of times in one run, then by the last lines broken.
                    let mut refreshes = 0u32;
                    // The blocks in its inline boxes are laid out among the floats before them, and what follows one goes
                    // down or up with its end; lines of text are broken again after what changes them.
                    let blocks = self.ws.float_anchors[anchors..].iter().filter(|anchor| float::line_block(anchor.0).is_some()).count();
                    let texts = lines.count > blocks;
                    let (mut moved, mut changed) = (0.0, false);
                    for at in anchors..anchors + count {
                        let block = float::line_block(self.ws.float_anchors[at].0);
                        if at > anchors
                            && refreshes < float::ANCHOR_REFRESHES
                            && self.ws.float_anchors[at].1.is_some()
                            && if block.is_some() { changed && texts } else { self.ws.float_anchors[at].1 != self.ws.float_anchors[at - 1].1 }
                        {
                            refreshes += 1;
                            (moved, changed) = (0.0, false);
                            self.lay_out_run_again((anchors, statics_mark), node, depth, (child_base, index, end), result_base, (Some(inner_width), inner_height, own_height), (content_left, run_top))?;
                            // The same floats in the same order, however the lines break.
                            if self.ws.float_anchors.len() != anchors + count {
                                return Err(self.fail(node, FlexError::InvalidTree));
                            }
                        }
                        let (member, anchor, cleared) = self.ws.float_anchors[at];
                        if let Some(block) = block {
                            if self.measuring_blocks.0 {
                                self.measuring_blocks.1 = true;
                                continue;
                            }
                            let Some([line, height, margin]) = anchor else { continue };
                            let floats = self.ws.exclusions.len();
                            let (record, taller) = self.lay_out_line_block(
                                (node, block),
                                depth,
                                (inner_width, inner_height),
                                content_left,
                                (run_top + line + moved, height, margin),
                            )?;
                            push(&mut self.ws.line_blocks, (block, record))?;
                            moved += taller;
                            changed |= taller != 0.0 || self.ws.exclusions.len() > floats;
                            continue;
                        }
                        changed = true;
                        let anchor = anchor.map(|[top, bottom, used]| [top + moved, bottom + moved, used]);
                        // A float inside an inline box: placed the same way, its record kept for the run's boxes.
                        if member & float::NESTED_FLOAT != 0 {
                            let node = member & !float::NESTED_FLOAT;
                            let placed = self.lay_out_float_after(
                                node,
                                depth,
                                (inner_width, inner_height),
                                content_left,
                                run_top,
                                (anchor, cleared),
                            )?;
                            push(&mut self.ws.nested_floats, (node, placed))?;
                            continue;
                        }
                        let child = self.ws.children[child_base + member as usize];
                        let placed = self.lay_out_float_after(
                            child,
                            depth,
                            (inner_width, inner_height),
                            content_left,
                            run_top,
                            (anchor, cleared),
                        )?;
                        push(&mut self.ws.float_children, (member, placed))?;
                    }
                    lines = self.lay_out_run_again((anchors, statics_mark), node, depth, (child_base, index, end), result_base, (Some(inner_width), inner_height, own_height), (content_left, run_top))?;
                    self.ws.float_anchors.truncate(anchors);
                    // With floats, a block at the run's end keeps its bottom margin in the run.
                    if count > blocks {
                        self.ws.run_block_margins[1] = None;
                    }
                }
                self.ws.nested_floats.truncate(nested);
                self.ws.line_blocks.truncate(line_blocks);
                self.run_flow = outer_flow;
                for entry in &mut self.ws.run_statics[statics_mark..] {
                    entry.1 += run_top;
                }
                // The absolute boxes right before its first content are on its first line too.
                if let Some(&[line_top, height, start]) = self.ws.run_lines.first().filter(|_| lines.count > 0) {
                    for at in (0..index).rev() {
                        let child = self.ws.children[child_base + at];
                        if self.in_flow(child) && !self.floating(child) {
                            break;
                        }
                        let style = self.own_style(child);
                        if style.position.out_of_flow() && style.display != Display::None {
                            let x = if style.inline { start } else { 0.0 };
                            push(&mut self.ws.run_statics, (at as u32, run_top + line_top, Some(LinePlace { x, end: false, height })))?;
                        }
                    }
                }
                for at in scratch..self.ws.float_children.len() {
                    let (member, placed) = self.ws.float_children[at];
                    self.ws.results[result_base + member as usize] = placed;
                }
                self.ws.float_children.truncate(scratch);
                // A run that is all this box holds, inside columns: its line boxes, where the columns may break
                // (multicol step 2b; none kept when there is no room for them, and the box stays whole). One line
                // too: a block taller than it is broken through its own height (`Pass::lines_of`).
                // (What gives the block its first line's style comes before it.)
                let whole = |pass: &Self| index == 0 || index == 1 && pass.first_line_node(pass.ws.children[child_base]);
                if self.columns_depth > 0 && whole(self) && end == child_count && lines.count > 0 {
                    self.keep_lines(run_top);
                }
                if own_run {
                    let content_top = style.border.top + padding.top;
                    let mut kept: Vec<[f64; 2]> = Vec::new();
                    kept.try_reserve(self.ws.run_lines.len()).map_err(|_| allocation_failed())?;
                    kept.extend(self.ws.run_lines.iter().map(|&[top, height, _]| [run_top + top - content_top, height]));
                    let breaks =
                        self.run_breaks_between_lines(&self.ws.results[result_base + index..result_base + end]);
                    let trims = if trim_first || trim_last || style.text_box & text_box::BOTH != 0 { self.run_trims(node) } else { Vec::new() };
                    own_columns.lines = Some((kept, trims, breaks));
                }
                // The run's lines count against a line clamp: the last one it lets in ends this box there.
                if self.clamp.is_some_and(|left| left > 0) && lines.count > 0 {
                    let (left, last) = self.ws.run_clamp;
                    if let Some([top, height, _]) = self.ws.run_lines.get(last as usize).copied() {
                        // (A block in an inline box that has it trimmed it itself.)
                        let own = !self.ws.clamped_blocks[blocks..].iter().any(inline_run::ClampedBlock::ends_clamp);
                        let trimmed = left == 0 && own && self.clamp_end.trimmed(lines.count > last as usize + 1);
                        let trimmed = if trimmed { self.trimmed_end(node, &lines, run_top) } else { 0.0 };
                        clamp_end = clamp_end.or(Some(run_top + top + height - trimmed));
                    }
                    self.clamp = Some(left);
                }
                self.ws.clamped_blocks.truncate(blocks);
                self.clamp_run = outer_blocks;
                self.line_trims = outer_trims;
                (self.ends_trimmed, self.clamp_end) = (outer_ends, outer_end);
                // Only blocks that margins collapse through: they go through the run too, as through those blocks among
                // its container's (Chromium 152, probed: `<p>` then `<span><div></div></span>` then `<p>` are 16 apart).
                if let Some(brought) = self.ws.run_through {
                    active = active.join(brought);
                    if collapsing_first && style.margin_trim & margin_trim::BLOCK_START == 0 {
                        first = first.join(brought);
                    }
                    static_y = committed + active.resolve();
                    under_room = Some(0.0);
                } else if lines.count > 0 {
                    if first_baseline.is_none() {
                        first_baseline = lines.first_baseline.map(|baseline| run_top + baseline);
                    }
                    if let Some(baseline) = lines.last_baseline.filter(|_| past || !clamped_before) {
                        last_baseline = Some(run_top + baseline);
                    }
                    // A block at its ends: its top margin joins its container's when nothing comes before it, its
                    // bottom one stays pending.
                    let [top, bottom] = self.ws.run_block_margins;
                    if collapsing_first
                        && style.margin_trim & margin_trim::BLOCK_START == 0
                        && let Some((_, top)) = top
                    {
                        first = first.join(top);
                    }
                    collapsing_first = false;
                    // (Nothing after it: a box that follows says it again.)
                    empty_line = all_through
                        && end - index == 1
                        && self.own_style(self.ws.children[child_base + index]).margin_trim & margin_trim::LINE_IF_EMPTY != 0;
                    all_through = false;
                    after_clearance = false;
                    let trimmed = match last_in_flow {
                        Some(last) if last < end && bottom.is_none() => self.trimmed_end(node, &lines, run_top),
                        _ => 0.0,
                    };
                    let (margin, after) = bottom.unwrap_or((0.0, MarginSet::ZERO));
                    committed = run_top + lines.height - margin - trimmed;
                    // Annotations under its last line, past the padding at this box's end.
                    if lines.under > 0.0 {
                        committed += (lines.under - if end == child_count { padding.bottom } else { 0.0 }).max(0.0);
                    }
                    // (A block in an inline box, the last line, leaves nothing.)
                    under_room = Some(if bottom.is_some() { 0.0 } else { (-lines.under).max(0.0) });
                    active = after;
                    static_y = committed + active.resolve();
                    // A run between blocks, inside columns: its anonymous block's extent, from its first line box's
                    // top to its last's bottom (multicol `RunExtent`).
                    if self.columns_depth > 0 && (index > 0 || end < child_count) {
                        let lead = (index..end)
                            .map(|at| self.ws.children[child_base + at])
                            .find(|&child| self.inline_level(child))
                            .unwrap_or(NONE);
                        self.keep_run((runs_at_entry, node), (index, end, lead), run_top);
                    }
                } else {
                    under_room = Some(0.0);
                }
                continue;
            }
            // A spanner (`column-span: all`) is laid out across its multi-column container's content box, not in a
            // column, also deeper than the container's children (`span_width`).
            let inner_width = match self.span_width {
                Some(width) if self.spanner(child) => width,
                _ => inner_width,
            };
            let child_style = self.style(child);
            let child_style = &*child_style;
            let mut child_margin = child_style.margin.resolve(Some(inner_width));
            // An auto width fills the line, unless a ratio and a definite height give it.
            let ratio_width = child_style.aspect_ratio.is_some()
                && (dimension(
                    child_style.height,
                    inner_height,
                    extra_of(child_style, false, Some(inner_width)),
                    child_style,
                )
                .is_some()
                    // A `stretch` height in a definite one is definite too.
                    || child_style.height == Length::Stretch && inner_height.is_some());
            // justify-self (or the container's justify-items): start, end and center give an auto width its content's
            // width, within the line (CSS Box Alignment 3 §6.1).
            let justify = justification(&style, child_style);
            // Baseline justification has no baseline to share in block layout: as `start` (as Edge 158).
            let aligned = matches!(
                justify.value,
                Justify::Start
                    | Justify::End
                    | Justify::Center
                    | Justify::Baseline
                    | Justify::LastBaseline
            );
            // A table is as wide as its content, within the line (CSS 2.1 §17.5.2), as if aligned.
            let aligned = aligned || child_style.display == Display::Table;
            // An orthogonal box's width is its block size, from its content (`frame.rs`), unless it is justified
            // `stretch` (CSS Box Alignment 3 §6.1; Chromium 152, probed: written on it or as its parent's
            // `justify-items`, it fills the line, within its limits and less its margins; `normal` does not).
            // `stretch` fills the line as `auto` does, beside the floats a box that avoids them is beside.
            // A replaced box (measured content) takes its natural width, not the line (CSS 2.1 §10.3.4).
            let fill = if (child_style.width.is_auto() && !child_style.replaced
                || child_style.width == Length::Stretch)
                && !ratio_width
                && !aligned
                && (justify.value == Justify::Stretch || !self.orthogonal(child))
            {
                Some((inner_width - child_margin.horizontal()).max(0.0))
            } else {
                None
            };
            let line = if aligned {
                (inner_width - child_margin.horizontal()).max(0.0)
            } else {
                inner_width
            };
            // A layout root that scrolls is a viewport, and its first block in flow the root element. In another
            // writing mode than the viewport's, it is not orthogonal: the initial containing block is in the root
            // element's (the principal writing mode, CSS Writing Modes 3 §8; Chromium 158 `StyleResolver::
            // PropagateStyleToViewport` gives the viewport the root's `writing-mode` and `direction`), so the box is
            // a block in its own flow: an auto inline size fills the viewport's height (CSS 2.1 §10.3.3 on the inline
            // axis; `ComputeInlineSizeForFragment` in `length_utils.cc`) and it starts at the block-start edge.
            let principal = (node == self.root
                && !root_element_seen
                && scroll_container(&style)
                && self.orthogonal(child))
            .then(|| self.frame_of(child));
            root_element_seen = true;
            let fill_height = match (principal, inner_height) {
                (Some(_), Some(room))
                    if (child_style.height.is_auto() || child_style.height == Length::Stretch)
                        && child_style.display != Display::Table =>
                {
                    Some((room - child_margin.vertical()).max(0.0))
                }
                _ => None,
            };
            // Floats (`float.rs`): `clear` puts the box below the floats it names; a box that avoids floats goes
            // beside them (lower where it does not fit), an auto width narrowed to the room; a block in this box's
            // flow lays its floats out in this context, told where it is, and again if it lands elsewhere.
            // `clear` applies to block-level boxes (CSS 2.1 §9.5.2): a table part laid out here has none (Edge 158,
            // WPT CSS2 `clear-applies-to-015`: a caption with `clear: both` stays beside the float).
            let clear = if child_style.display.is_table_part()
                || matches!(child_style.display, Display::TableCell | Display::TableCaption)
            {
                Clear::None
            } else {
                child_style.clear
            };
            let clear_line = self.clearance_line(clear).map(|line| line - space.y);
            let avoids = self.has_floats() && self.avoids_floats(child);
            let shares = child_style.display == Display::Block && !self.avoids_floats(child);
            let floats_before = self.ws.exclusions.len();
            // The child's top margin adjoins this box's own: where it lands is known from what is above this box
            // (`float::Above`), not from here.
            let chained = collapsing_first && own_top;
            // A float of the side it clears placed among the margins that adjoin its own: it goes below it whatever
            // those margins are (Chromium 158 `block_layout_algorithm.cc`, `HasClearancePastAdjoiningFloats`).
            let adjoining = match above {
                Some(above) if chained && clear_line.is_some() => self
                    .ws
                    .exclusions
                    .get(above.floats..floats_before)
                    .is_some_and(|floats| {
                        floats.iter().filter(|float| !float.letter).any(|float| match clear {
                            Clear::None => false,
                            Clear::Left => !float.right_side,
                            Clear::Right => float.right_side,
                            Clear::Both => true,
                        })
                    }),
                _ => false,
            };
            let mut attempt = committed
                + if chained {
                    0.0
                } else {
                    active.join(MarginSet::of(child_margin.top)).resolve()
                };
            if let Some(line) = clear_line
                && (avoids || !chained || above.is_none() || adjoining)
            {
                attempt = attempt.max(line);
            }
            if avoids && let Some(line) = self.letters_bottom(None) {
                attempt = attempt.max(line - space.y);
            }
            let (left_edge, right_edge) =
                (space.x + content_left, space.x + content_left + inner_width);
            let mut tries = 0usize;
            let mut shift = 0.0;
            // The height of the band beside the floats it is placed in: none first, then its own when that band is
            // narrower.
            let mut band = 0.0;
            // Each try lays the box out with the lines the clamp had left before it.
            let clamp_before = self.clamp;
            // Each try resolves the automatic margins in its own room.
            let given_margin = child_margin;
            loop {
                tries += 1;
                self.clamp = clamp_before;
                child_margin = given_margin;
                let mut fill_width = fill;
                let mut room = inner_width;
                // The room the floats leave at this try (context coordinates), and whether one narrows it.
                let mut opportunity = (left_edge, right_edge, false);
                if avoids {
                    // Chromium 158 `block_layout_algorithm.cc`, `LayoutNewFormattingContext`: where no float narrows
                    // the room, the margins are the box's own, negative ones too; where one does, on either side,
                    // the border box stays in the room and after its own positive margins, and an automatic width
                    // is the room plus the margins (not below 0) less the margins (WPT CSS2
                    // `floats-wrap-bfc-with-margin-006`: 25 of room and a -50 margin make 50, which does not fit).
                    let (from, to, _) =
                        self.opening(space.y + attempt, band, left_edge, right_edge);
                    let beside = from > left_edge + 1e-9 || to < right_edge - 1e-9;
                    let (start, end) = if beside {
                        (
                            from.max(left_edge + child_margin.left.max(0.0)),
                            to.min(right_edge - child_margin.right.max(0.0)),
                        )
                    } else {
                        (left_edge + child_margin.left, right_edge - child_margin.right)
                    };
                    opportunity = (from, to, beside);
                    shift = start - (left_edge + child_margin.left);
                    room = ((end - start).max(0.0) + child_margin.horizontal()).max(0.0);
                    if fill.is_some() {
                        fill_width = Some((room - child_margin.horizontal()).max(0.0));
                    }
                    // Its `stretch` width, minimum and maximum fill that room too (`Pass::room`; Chromium
                    // `BlockLayoutAlgorithm::LayoutNewFormattingContext`; Edge 158, WPT css-sizing
                    // `stretch/bfc-next-to-float-2`: `width: 0; min-width: stretch` beside a 100 px float in 200 is 100).
                    if [child_style.width, child_style.min_width, child_style.max_width].contains(&Length::Stretch) {
                        self.room = (child, Some((end - start).max(0.0)), None);
                    }
                }
                if shares {
                    // What adjoins the child's top margin above it: this box's own when theirs adjoin, else what is
                    // pending here.
                    let child_above = match (chained, above) {
                        (true, Some(above)) => Some(float::Above {
                            margins: above.margins.join(MarginSet::of(child_margin.top)),
                            ..above
                        }),
                        (true, None) => None,
                        (false, _) => Some(float::Above {
                            edge: space.y + committed,
                            margins: active.join(MarginSet::of(child_margin.top)),
                            floats: floats_before,
                        }),
                    };
                    self.shared = Some((
                        child,
                        FloatSpace {
                            base: space.base,
                            x: left_edge + child_margin.left,
                            y: space.y + attempt,
                        },
                        child_above,
                    ));
                }
                // An aligned box (a table) beside floats is as wide as its content within the room they leave (as
                // Edge 158 lays out WPT CSS2 `floats-wrap-bfc-002-left-table`: a 300 wide table beside a 100 px float
                // in 300, 200 wide).
                let limit = if avoids && aligned {
                    line.min((room - child_margin.horizontal()).max(0.0))
                } else {
                    line
                };
                // Its first or last line is this box's too.
                let trims = if first_in_flow == Some(index) && collapsing_first { text_box::START } else { 0 }
                    | if last_in_flow == Some(index) { text_box::END } else { 0 };
                if trims != 0 && child_style.display.is_block() {
                    self.trims = (child, trims);
                }
                // Its first line's annotations may take the room under the line before (`LineRoom::under`). It is given it
                // at once: laid out without it first, nested blocks would be laid out twice a level.
                if self.annotated && shares && let Some(under) = under_room.filter(|&under| under > 0.0) {
                    self.under_room = (child, under);
                }
                let outer_end = self.clamp_end;
                self.clamp_end.followed |= followed(index + 1);
                let record = self.compute(
                    child,
                    depth + 1,
                    Some(inner_width),
                    inner_height,
                    fill_width,
                    fill_height,
                    Some(limit),
                    None,
                    child_style.display.is_block(),
                    false,
                );
                self.shared = None;
                self.trims = (NONE, 0);
                self.under_room = (NONE, 0.0);
                self.clamp_end = outer_end;
                let record = record?;
                let line_room = if self.annotated && shares { self.ws.line_room(record) } else { LineRoom::default() };
                let laid_out = self.ws.records[record as usize];
                let free = room - laid_out.width - child_margin.horizontal();
                let auto = auto_count(&child_style.margin, true);
                if auto > 0 && free > 0.0 {
                    child_margin =
                        auto_margins(child_margin, &child_style.margin, true, unit_div(free, auto));
                }
                // Auto margins take the free space first; otherwise the box goes where it is justified, past the
                // line's start too unless it is safe.
                let justified = if auto > 0 {
                    0.0
                } else {
                    let offset = match justify.value {
                        Justify::End => free,
                        Justify::Center => unit_div(free, 2),
                        _ => 0.0,
                    };
                    if justify.safe && offset < 0.0 {
                        0.0
                    } else {
                        offset
                    }
                };
                let child_collapse = self.collapse_of(&laid_out);
                let mut top = child_collapse.top.with(child_margin.top);
                let mut bottom = child_collapse.bottom.with(child_margin.bottom);
                let through = child_collapse.through;
                // margin-trim: block-start trims the first in-flow child's top margin with all that collapses with it
                // (the children before it that collapse through, theirs too).
                if collapsing_first && style.margin_trim & margin_trim::BLOCK_START != 0 {
                    top = MarginSet::ZERO;
                    if through {
                        bottom = MarginSet::ZERO;
                    }
                }
                // Margins that collapse with this box's own top margin are outside it. A spanner deeper than its
                // multi-column container's children keeps its own margins, apart from all others (Edge 158: one first
                // in a block 5 below the container's top, its own top margin 4, is 9 below it).
                let nested_spanner = columns.is_none() && self.span_width.is_some() && self.spanner(child);
                let mut offset = if nested_spanner {
                    (if collapsing_first && own_top { 0.0 } else { active.resolve() }) + child_margin.top
                } else if collapsing_first && own_top {
                    0.0
                } else {
                    active.join(top).resolve()
                };
                let mut child_top = committed + offset;
                // Clearance (CSS 2.1 §9.5.2) is needed when the border edge would be above the floats' end with
                // every margin that adjoins its top margin collapsed, those above this box too when its own top
                // margin is one of them (Chromium 158 `block_layout_algorithm.cc`, `FinishInflow`: the estimate
                // `BfcBlockOffset() + EndMarginStrut().Sum()` against the clearance offset; WPT CSS2
                // `no-clearance-due-to-large-margin`). Chromium's estimate for a box its margins collapse through
                // starts at this box's top, not after the boxes before it: such a box is cleared whenever the
                // floats end below that.
                let clear_floor = match clear_line {
                    Some(line) => {
                        let needed = match above {
                            _ if adjoining => true,
                            Some(above) if chained => {
                                line + space.y > above.edge + above.margins.join(top).resolve()
                            }
                            _ if through && !chained => line > active.join(top).resolve(),
                            _ => line > child_top,
                        };
                        if needed { line } else { f64::NEG_INFINITY }
                    }
                    None => f64::NEG_INFINITY,
                };
                // Clearance, or room beside the floats lower down: the box goes there, its margins no longer adjoin.
                let floor = clear_floor.max(if avoids {
                    attempt
                } else {
                    f64::NEG_INFINITY
                });
                let cleared = floor > child_top || (through && clear_floor > f64::NEG_INFINITY);
                if cleared {
                    child_top = child_top.max(floor);
                    offset = child_top - committed;
                }
                if avoids && tries <= 2 * self.exclusions().len() + 2 {
                    // Chromium 158 `block_layout_algorithm.cc`, `LayoutNewFormattingContext` goes through the
                    // layout opportunities (`exclusion_space.cc`, `AllLayoutOpportunities`) from the top: at one
                    // height the widest first, then the narrower ones that go further down, and only then the ones
                    // lower. A box taller than its opportunity takes the next (as Edge 158 lays out WPT CSS2
                    // `floats-bfc-003`, `floats-wrap-top-below-bfc-001l`): laid out again in the room the floats
                    // leave over its whole height.
                    let (from, to, next) =
                        self.opening(space.y + child_top, laid_out.height, left_edge, right_edge);
                    if band < laid_out.height
                        && (from > opportunity.0 + 1e-9 || to < opportunity.1 - 1e-9)
                    {
                        band = laid_out.height;
                        continue;
                    }
                    // It must not reach into a float on a side one is on, nor be wider than the opportunity when
                    // one narrows it (WPT CSS2 `new-fc-beside-float-with-margin`: a right margin past the
                    // containing block's edge leaves it beside the float): else it goes down to where the room
                    // changes.
                    let (from, to, beside) = opportunity;
                    let x = left_edge + child_margin.left + justified + shift;
                    let outside = (from > left_edge + 1e-9 && x < from - 1e-9)
                        || (to < right_edge - 1e-9 && x + laid_out.width > to + 1e-9)
                        || (beside && laid_out.width > to - from + 1e-9);
                    if let Some(next) = next
                        && outside
                        && next > space.y + child_top
                    {
                        attempt = next - space.y;
                        band = 0.0;
                        continue;
                    }
                }
                if shares
                    && tries < 3
                    && (floats_before > space.base || self.ws.exclusions.len() > floats_before)
                    && (child_top - attempt).abs() > 1e-9
                {
                    self.drop_floats(floats_before);
                    attempt = child_top;
                    continue;
                }
                // An outside marker is on the first line of the item's boxes, which goes down where the marker reaches higher
                // over it (Blink's `UnpositionedListMarker::AddToBox`; Chromium 152, probed: `<li><p>` in a smaller font).
                if first_baseline.is_none()
                    && let Some((over, out)) = marker
                    && let Some(line) = laid_out.first_baseline()
                {
                    // (Not one that is trimmed: WPT css-inline `text-box-trim-list-001`.)
                    let pushed = if trim_first { 0.0 } else { (over - line).max(0.0) };
                    child_top += pushed;
                    offset += pushed;
                    if let Some(out) = out {
                        self.ws.statics[out] = child_top + line - over;
                    }
                }
                let mut x = content_left + child_margin.left + justified + shift;
                // Blocks stack from the right in the root element's writing mode: it starts at the right edge of
                // the initial containing block, and overflows to the left.
                if principal.is_some_and(|frame| frame.block_reversed()) {
                    x = content_left + inner_width - child_margin.right - laid_out.width;
                }
                let placed = self.place(
                    record,
                    x,
                    child_top,
                    child_margin,
                    Some(inner_width),
                    own_height,
                )?;
                self.ws.results[result_base + index] = placed;
                under_room = Some(if through { 0.0 } else { line_room.under });
                // The clamp's last line in this child: this box ends where the child does.
                if clamp_end.is_none()
                    && clamp_before.is_some_and(|left| left > 0)
                    && self.clamp == Some(0)
                {
                    clamp_end = Some(child_top + laid_out.height);
                }
                let placed_record = &self.ws.records[placed as usize];
                // The container's baselines come from where its children are before their relative offsets (as Chromium).
                if first_baseline.is_none() {
                    first_baseline = placed_record
                        .first_baseline()
                        .map(|baseline| child_top + baseline);
                }
                let last = if inline_block {
                    self.inline_block_part(child, placed_record)
                } else {
                    self.ws.last_baseline(placed_record)
                };
                if let Some(last) = last.filter(|_| past || clamp_before != Some(0)) {
                    last_baseline = Some(child_top + last);
                }
                if collapsing_first {
                    if cleared || nested_spanner {
                        collapsing_first = false;
                    } else {
                        first = first.join(top);
                        if through {
                            first = first.join(bottom);
                        } else {
                            collapsing_first = false;
                        }
                    }
                }
                if through && !cleared && !nested_spanner {
                    // Its top and bottom margins adjoin: they join the pending ones and nothing is committed.
                    active = active.join(top).join(bottom);
                    static_y = committed + laid_out.height + offset;
                } else if through && clear_floor > f64::NEG_INFINITY {
                    // A cleared box its margins collapse through: what follows starts from its place less its own
                    // top margins, which stay pending with its bottom ones, apart from the margins before the
                    // clearance (Chromium 158 `block_layout_algorithm.cc`, `ComputeInflowPosition`; WPT CSS2
                    // `margin-collapse-clear-012`: below a 100 high float, an empty box with margins of 40 and 80
                    // puts the next box 40 below the float). Those margins do not join this box's bottom margin
                    // (CSS 2.1 §8.3.1), `after_clearance`.
                    all_through = false;
                    committed = child_top + laid_out.height - top.resolve();
                    active = top.join(bottom);
                    after_clearance = true;
                    static_y = committed + active.resolve();
                } else {
                    empty_line = all_through && child_collapse.passes && !cleared;
                    all_through = false;
                    after_clearance = false;
                    committed += laid_out.height + offset;
                    active = if child_collapse.passes && !cleared { active.join(top).join(bottom) } else { bottom };
                    static_y = committed + active.resolve();
                }
                break;
            }
        }
        self.filled = outer_filled;
        let trim_end = style.margin_trim & margin_trim::BLOCK_END != 0;
        // When every child collapses through, their margins all adjoin the content's end: a block-end margin-trim
        // trims them, the ones joining this box's top margin too (Edge 158, WPT css-box `margin-trim/block-container-
        // block-end-self-collapsing-block-start-margin`: a 222 top margin of an empty child, trimmed).
        if trim_end && collapsing_first {
            first = MarginSet::ZERO;
        }
        if trim_end {
            self.trim_block_end((child_base, child_count, result_base), (inner_width, own_height), committed);
        }
        // Margins that collapsed through every child into this box's top margin are not counted again below; a
        // block-end margin-trim drops the last child's bottom margin and all that collapses with it.
        let mut columns_filled = 0u16;
        let mut rows_entry: Option<usize> = None;
        if let Some(columns) = columns {
            // (What `text-box-trim` its first and its last line have.)
            let ends = if first_in_flow.is_some() { text_box::START } else { 0 } | if last_in_flow.is_some() { text_box::END } else { 0 };
            let shared = self.share_block_columns(
                (node, own_run, ends),
                &sizes,
                columns,
                (child_base, child_count, result_base, runs_at_entry, statics),
                (content_left, available_width),
                inner_height,
                &mut own_columns,
                [&mut first_baseline, &mut last_baseline],
            )?;
            committed = style.border.top + padding.top + shared.0;
            active = MarginSet::ZERO;
            (columns_filled, rows_entry) = (shared.1, shared.2);
        }
        let trailing = if (collapsing_first && own_top) || trim_end {
            MarginSet::ZERO
        } else {
            active
        };
        // A formatting context's root holds its floats (CSS 2.1 §10.6.7).
        let floats_bottom = if own_context {
            self.floats_bottom().unwrap_or(f64::NEG_INFINITY)
        } else {
            f64::NEG_INFINITY
        };
        let content_end = |offset: f64| {
            f64::max(
                0.0,
                f64::max(committed + offset, floats_bottom)
                    + padding.bottom
                    + style.border.bottom
                    + gutter_height,
            )
        };
        // The margins pending after a cleared box they collapse through count in this box's height (Chromium 158
        // `block_layout_algorithm.cc`, `FinishLayout`: `self_collapsing_child_had_clearance`; WPT CSS2
        // `margin-collapse-033`).
        let mut own_bottom = own_bottom && !after_clearance;
        // The last child's bottom margin was dropped: neither in the box nor after it.
        let mut dropped = false;
        let height = match height {
            // The automatic minimum height of a box whose height comes from its ratio is its content's height,
            // within its maximum.
            Some(height) if ratio_height => {
                // Its last child's bottom margin, which would have adjoined its own, neither counts in it nor goes after
                // it: the ratio gives it another height than its content (LayoutNG drops the end margin strut; Edge
                // 159, WPT css-sizing `aspect-ratio/block-aspect-ratio-with-margin-collapsing-003` and `-004`).
                dropped = own && !after_clearance && padding.bottom == 0.0 && style.border.bottom == 0.0;
                let offset = if dropped { 0.0 } else { trailing.resolve() };
                f64::max(height, clamp_dimension(content_end(offset), &style, false, cb_height, extra_height))
            }
            Some(height) => height,
            // Clamped: its content ends after the last line the clamp lets in, its margins kept inside.
            None if clamp_end.is_some() => {
                own_bottom = false;
                let end =
                    clamp_end.unwrap_or(0.0) + padding.bottom + style.border.bottom + gutter_height;
                clamp_dimension(end.max(0.0), &style, false, cb_height, extra_height)
            }
            None => {
                let offset = if own_bottom { 0.0 } else { trailing.resolve() };
                let content = content_end(offset);
                // Filling its room, its margins as they collapse beside it (Chromium 152, `block_layout_algorithm.cc`:
                // `CalculateQuirkyBodyMarginBlockSum`; WPT CSS2 `margin-collapse-quirks-mode-001`: a body whose top
                // margin collapses with its first child's 16 is 976 high under a 1000 high viewport). Its last
                // child's bottom margin still adjoins its own.
                let natural = match fill_room {
                    Some(room) => {
                        let top = if own_top { first.with(margin.top) } else { MarginSet::of(margin.top) };
                        let bottom =
                            if own_bottom { trailing.with(margin.bottom) } else { MarginSet::of(margin.bottom) };
                        f64::max(content, room - top.resolve() - bottom.resolve())
                    }
                    None => content,
                };
                let used = clamp_dimension(natural, &style, false, cb_height, extra_height);
                empty_line &= used == natural;
                if own_bottom && used != natural {
                    // A minimum or maximum height that changes the box's height drops its last child's bottom
                    // margin: the margins no longer adjoin, and it does not count inside either (LayoutNG drops the
                    // end margin strut; Edge 158: a 49 high child with a 10 margin in a `min-height: 50px` box,
                    // 50 high, the next box right after it; WPT CSS2 `min-height-separates-margin`).
                    own_bottom = false;
                    dropped = true;
                }
                used
            }
        };
        let collapse = Collapse {
            top: if own_top {
                first
            } else {
                MarginSet::of(margin.top)
            },
            bottom: if own_bottom {
                trailing
            } else {
                MarginSet::of(margin.bottom)
            },
            through: (all_through || empty_line && height == 0.0)
                && !independent_context(&style)
                && self.multicol_of(node).is_none()
                && !style.position.out_of_flow()
                && !blocks_collapse_through(&style, padding, sizes.height, cb_height)
                // A body that fills its room has a height.
                && !(fill_room.is_some() && height > 0.0),
            adjoins_end: own_bottom,
            passes: empty_line
                && sizes.height.is_none()
                && height > 0.0
                && !edged(&style, padding)
                && style.display == Display::Block
                && !independent_context(&style)
                && !style.position.out_of_flow(),
            content: 0.0,
        };
        // align-content on a block container (CSS Box Alignment §5.4) moves the content as a whole within the free
        // space, never above the content box but where `unsafe` says so; distributed values fall back to start or center.
        let slack = height
            - content_end(if own_bottom || dropped {
                0.0
            } else {
                trailing.resolve()
            });
        // A cell given its height is aligned by what it holds in that height, its percentages known (`laid_cell`).
        let collapse = match style.display {
            Display::TableCell if sizes.given_height => Collapse { content: height - slack, ..collapse },
            _ => collapse,
        };
        // The run's absolute children are where their lines put them, not after the run.
        for at in run_statics..self.ws.run_statics.len() {
            let (index, y, x) = self.ws.run_statics[at];
            self.ws.statics[statics + index as usize] = y;
            self.ws.static_xs[statics + index as usize] = x;
        }
        self.ws.run_statics.truncate(run_statics);
        let shift = match style.align_content {
            AlignContent::FlexEnd | AlignContent::LastBaseline => slack,
            AlignContent::Center | AlignContent::SpaceAround | AlignContent::SpaceEvenly => {
                unit_div(slack, 2)
            }
            _ => 0.0,
        };
        if shift > 0.0 || shift < 0.0 && style.align_content_unsafe {
            self.move_block_content((child_base, child_count, result_base, statics), shift);
            first_baseline = first_baseline.map(|baseline| baseline + shift);
            last_baseline = last_baseline.map(|baseline| baseline + shift);
        }
        self.position_absolute(
            node,
            depth,
            child_base,
            child_count,
            result_base,
            width,
            height,
            padding,
            Some(statics),
            (gutter_width, gutter_height),
            false,
        )?;
        // (Its own share of the columns left them; a multi-column box in one of its absolute children kept its own.)
        if columns.is_some() {
            self.ws.static_columns.truncate(static_columns);
        }
        self.ws.statics.truncate(statics);
        self.ws.static_xs.truncate(statics);
        self.finish(depth, child_base, child_count, result_base)?;
        if self.contains_absolutes(node, &style) {
            self.resolve_escaping(
                node,
                depth,
                result_base,
                child_count,
                (width, height),
                (gutter_width, gutter_height),
                padding,
                None,
            )?;
        }
        if own_columns.moved.is_some() {
            // Its lines are found by its record's children (its layout identity), which start where the list of
            // children ends; so does an empty record's made before, with nothing in it: one entry first, that no record
            // counts, so that none of them is the same (as `multicol::place_pieces`; audit of step 2c, C2). Its runs
            // (`own_runs`) need none: they come from `place_pieces`, which makes that entry itself, and every identity
            // it gives after it holds at least one entry (a split box has children, a cut empty block holds itself).
            if self.ws.record_children.len() >= NONE as usize {
                return Err(allocation_failed());
            }
            push(&mut self.ws.record_children, NONE)?;
        }
        let record = self.new_box(
            node,
            Size { width, height },
            padding,
            margin,
            result_base,
            child_count,
        )?;
        if own_columns.moved.is_some() || own_columns.runs.is_some() {
            self.keep_own_columns(record, own_columns, [available_width, (height - extra_height - gutter_height).max(0.0)])?;
        }
        if style.overflow_y().scrollable() {
            // A scroll container's baseline does not leave its box (Chromium clamps it); one that clips its overflow
            // without scrolling keeps it (`overflow: clip`, paint containment: Chromium 152, WPT css-contain
            // `contain-paint-baseline-001`, a line below a box 5 high).
            first_baseline = first_baseline.map(|baseline| f64::min(baseline, height));
            last_baseline = last_baseline.map(|baseline| f64::min(baseline, height));
        }
        let collapse = if collapse == Collapse::default() {
            NONE
        } else {
            let index = self.ws.collapses.len();
            if index >= NONE as usize {
                return Err(allocation_failed());
            }
            self.ws.collapses.push(collapse)?;
            index as u32
        };
        let (first_baseline, last_baseline) = if style.overflow_y().scrollable() {
            self.scroll_container_baselines(record, first_baseline, last_baseline)
        } else {
            (first_baseline, last_baseline)
        };
        let record_mut = &mut self.ws.records[record as usize];
        record_mut.baseline = first_baseline.unwrap_or(f64::NAN);
        record_mut.collapse = collapse;
        record_mut.columns = columns_filled;
        *record_mut = record_mut.marked(DEFINITE, own_height.is_some());
        if !own_context && self.ws.exclusions.len() > floats_at_entry {
            record_mut.flags |= FLOATS;
        }
        let children = record_mut.children;
        for lines in &mut self.ws.float_lines[lines_at_entry..] {
            if lines.children == NONE {
                lines.children = children;
            }
        }
        for set in &mut self.ws.line_sets[sets_at_entry..] {
            if set.children == NONE {
                set.children = children;
            }
        }
        self.complete_runs((runs_at_entry, node), children);
        // Its own entry of rows (`multicol::share_columns`), completed and moved to the end of the list: its children
        // start past every completed entry's (they were taken last), and the entries after it, of boxes laid out in it
        // since, were completed before it (verification of 939d3e4, C2).
        if let Some(index) = rows_entry {
            let child_count = self.ws.records[record as usize].child_count;
            let rows = &mut self.ws.column_rows[index];
            (rows.children, rows.child_count) = (children, child_count);
            self.ws.column_rows[index..].rotate_left(1);
        }
        self.columns_depth -= u32::from(columns.is_some());
        self.columns_mode = columns_mode;
        self.set_last_baseline(record, last_baseline)?;
        if self.annotated {
            let under = match under_room {
                _ if style.border.bottom > 0.0 => 0.0,
                Some(under) if under > 0.0 => (under + height - committed).max(0.0),
                None if padding.top > 0.0 => (height - committed).max(0.0),
                _ => 0.0,
            };
            if first_moved != 0.0 || under > 0.0 {
                push(&mut self.ws.line_rooms, LineRoom { record, moved: first_moved, under })?;
            }
        }
        self.ws.results.truncate(result_base);
        self.ws.children.truncate(child_base);
        if own_context {
            self.drop_floats(space.base);
        }
        self.floats = outer_space;
        Ok(record)
    }

    /// [`Self::scroll_container_baselines`] of a box laid out.
    #[inline(never)]
    fn clamp_baselines(&mut self, record: u32) -> Result<(), PassError> {
        let laid = &self.ws.records[record as usize];
        let own = (laid.first_baseline(), self.ws.last_baseline(laid));
        let (first, last) = self.scroll_container_baselines(record, own.0, own.1);
        if (first, last) != own {
            self.ws.records[record as usize].baseline = first.unwrap_or(f64::NAN);
            self.set_last_baseline(record, last)?;
        }
        Ok(())
    }

    /// A block scroll container's baselines do not leave its border box (Chromium clamps them; Edge 158, WPT css-flexbox
    /// `alignment/flex-align-baseline-overflow-001`: content pushed 200 px down gives the box its bottom border edge as
    /// its baseline, 200 px up its top one).
    #[inline(never)]
    fn scroll_container_baselines(
        &self,
        record: u32,
        first: Option<f64>,
        last: Option<f64>,
    ) -> (Option<f64>, Option<f64>) {
        let height = self.ws.records[record as usize].height;
        let clamp = |baseline: f64| baseline.clamp(0.0, height.max(0.0));
        (first.map(clamp), last.map(clamp))
    }

    /// The absolute and fixed children of `parent` (only the fixed ones when `fixed_only`). A positioned box (or the
    /// root) is the absolute ones' containing block, the root the fixed ones': insets and percentages refer to its
    /// padding box, and they are laid out here. Any other box only records them as [`PENDING`]; their containing
    /// block, an ancestor, lays them out (`resolve_escaping`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn position_absolute(
        &mut self,
        parent: u32,
        depth: usize,
        child_base: usize,
        child_count: usize,
        result_base: usize,
        width: f64,
        height: f64,
        padding: Edges,
        statics: Option<usize>,
        gutters: (f64, f64),
        fixed_only: bool,
    ) -> Result<(), PassError> {
        let parent_style = self.style(parent);
        let contains = self.contains_absolutes(parent, &parent_style);
        // The containing block is the padding box, less the scrollbars.
        let cb_width = (width - parent_style.border.horizontal() - gutters.0).max(0.0);
        let cb_height = (height - parent_style.border.vertical() - gutters.1).max(0.0);
        // (Anchor boxes found for an earlier layout of it are not this one's; a grid's, found by its absolute children
        // laid out in their areas, are: `grid_absolute`.)
        let anchor_mark = self.anchor_mark();
        if !fixed_only {
            self.end_anchor_scope(parent, result_base, anchor_mark);
        }
        // (A table's and its parts' go in another order: their rows are laid out apart.)
        let in_order = contains && !fixed_only && matches!(parent_style.display, Display::Flex | Display::Block | Display::FlowRoot | Display::TableCell);
        for index in 0..child_count {
            if in_order {
                self.resolve_in_order(parent, depth, (result_base, child_count, index), (width, height), gutters, padding, None)?;
            }
            let child = self.ws.children[child_base + index];
            let own = self.own_style(child);
            let fixed = own.position == Position::Fixed;
            if !own.position.out_of_flow() || own.display == Display::None || (fixed_only && !fixed) {
                continue;
            }
            // In a multi-column container: the column its static position is in, its left from the content box's,
            // its width (`multicol::OwnStatic`).
            let column = statics
                .filter(|_| !self.ws.static_columns.is_empty())
                .and_then(|base| {
                    let found = self.ws.static_columns.binary_search_by_key(&(base + index), |&(at, _)| at);
                    found.ok().map(|at| self.ws.static_columns[at].1)
                });
            let (shift, column_width) = column.map_or((0.0, None), |[x, _, width]| (x, Some(width)));
            let block_y = statics.map(|base| self.ws.statics[base + index]);
            let block_y = match column {
                Some([_, moved, _]) => block_y.map(|y| crate::flex::style::layout_unit(y + moved)),
                None => block_y,
            };
            let inline_x = statics
                .and_then(|base| self.ws.static_xs.get(base + index).copied())
                .flatten()
                .map(|place| place.moved(padding.left + shift));
            let contains = if fixed { self.contains_fixed(parent) } else { contains };
            if !contains {
                let children = self.ws.record_children.len() as u32;
                let pending = self.push_record(BoxRecord {
                    node: child,
                    children,
                    child_count: 0,
                    x: inline_x.map_or(shift, |place| parent_style.border.left + place.x),
                    y: block_y.unwrap_or(0.0),
                    // (Block-level in a column: its static frame is that column, `COLUMN_X`.)
                    width: column_width.map_or(0.0, |width| {
                        width + parent_style.border.horizontal() + gutters.0 + padding.horizontal()
                    }),
                    height: 0.0,
                    padding: Edges::default(),
                    margins: Edges::default(),
                    // (A box left pending has no baseline: its line's height, `LinePlace::of`.)
                    baseline: inline_x.map_or(f64::NAN, |place| place.height),
                    last: NONE,
                    collapse: NONE,
                    flags: match (inline_x, column_width) {
                        (Some(place), _) => PENDING | place.flags(),
                        (None, Some(_)) => PENDING | COLUMN_X,
                        (None, None) => PENDING,
                    },
                    columns: 0,
                    marks: 0,
                })?;
                self.ws.results[result_base + index] = pending;
                continue;
            }
            let frame = StaticFrame {
                x: padding.left + shift,
                y: padding.top,
                width: column_width.unwrap_or(cb_width - padding.horizontal()),
                height: cb_height - padding.vertical(),
                block_y: block_y.map(|y| y - parent_style.border.top),
                inline_x,
                rooms: None,
            };
            let site = anchor::AnchorSite {
                cb: parent,
                result_base: result_base as u32,
                count: child_count as u32,
                child: index as u32,
                origin: (parent_style.border.left, parent_style.border.top),
                padding,
                size: (cb_width, cb_height),
            };
            let (record, x, y, margins, unseen) = match self.placing_anchoring(child) {
                Some(anchoring) => {
                    let (record, x, y, margins, _, unseen) = self.anchored_box(child, depth, (cb_width, cb_height), &parent_style, frame, site, anchoring)?;
                    (record, x, y, margins, unseen)
                }
                None => {
                    let (record, x, y, margins) = self.absolute_box(child, depth, cb_width, cb_height, &parent_style, frame)?;
                    (record, x, y, margins, false)
                }
            };
            let laid_out = self.ws.records[record as usize];
            let placed = self.push_record(BoxRecord {
                x: x + parent_style.border.left,
                y: y + parent_style.border.top,
                margins,
                ..laid_out.marked(UNSEEN, unseen)
            })?;
            self.ws.results[result_base + index] = placed;
            self.note_anchor_box(site, placed, None, true)?;
        }
        // Without escaping boxes to resolve after these (`resolve_escaping`), its anchor boxes are done with.
        if !contains {
            self.end_anchor_scope(parent, result_base, anchor_mark);
        }
        Ok(())
    }

    /// Lay out the absolute box `child` (whose parent is at `depth`) in a containing block whose padding box is
    /// `cb_width` × `cb_height`. Returns its record, its border box's position in the padding box, and its used
    /// margins. Without insets, its static position comes from `frame` and its parent's style.
    fn absolute_box(
        &mut self,
        child: u32,
        depth: usize,
        cb_width: f64,
        cb_height: f64,
        parent_style: &Style,
        frame: StaticFrame,
    ) -> Result<(u32, f64, f64, Edges), PassError> {
        self.absolute_box_in(child, depth, (cb_width, cb_height), parent_style, frame, None)
    }

    /// `absolute_box`, its insets and sizes those its anchors give where they give them (`anchor::AnchorValues`), as if
    /// its style gave them.
    fn absolute_box_in(
        &mut self,
        child: u32,
        depth: usize,
        (cb_width, cb_height): (f64, f64),
        parent_style: &Style,
        frame: StaticFrame,
        anchored: Option<&anchor::AnchorValues>,
    ) -> Result<(u32, f64, f64, Edges), PassError> {
        let style = self.style(child);
        let restyled = anchored.map(|values| values.restyled(&style));
        let style = restyled.as_ref().unwrap_or(&*style);
        // (Minimums and maximums, and a size of its own that an option makes automatic, are read all through its layout: it is
        // laid out as a variant that has them.)
        let own = child;
        let unsized_by = |values: &anchor::AnchorValues| {
            let of = self.style(child);
            values.values[4] == Some(None) && !of.width.is_auto() || values.values[5] == Some(None) && !of.height.is_auto()
        };
        let child = match anchored {
            Some(values) if values.limits.iter().any(Option::is_some) || unsized_by(values) => self.restyled_node(child, style)?,
            _ => child,
        };
        let mut margins = style.margin.resolve(Some(cb_width));
        let left = style.inset.left.resolve(Some(cb_width));
        let right = style.inset.right.resolve(Some(cb_width));
        let top = style.inset.top.resolve(Some(cb_height));
        let bottom = style.inset.bottom.resolve(Some(cb_height));
        // Insets that leave the inset-modified containing block a negative size: the weaker one, the end's (its
        // default bias is the start, whatever the alignment), gives way until that size is zero (CSS Position 3
        // §4.1; Chromium 158 `ComputeInsetModifiedContainingBlock` with `ResizeIMCBInOneAxis`, layout/absolute_utils.cc;
        // Edge 158, WPT css-position `position-absolute-with-negative-sized-imcb`: `inset: 18px` in a 20 box leaves
        // a box with `margin: -10px` 20 wide at 8, and an 18 box with auto margins at 9 above its top inset).
        let clamp = |size: f64, start: Option<f64>, end: Option<f64>| match (start, end) {
            (Some(start), Some(end)) if size - start - end < 0.0 => Some(size - start),
            _ => end,
        };
        let right = clamp(cb_width, left, right);
        let bottom = clamp(cb_height, top, bottom);
        // (The layout below reads its own style: an anchored size is given it.)
        let mut forced_width = anchored.and_then(|values| values.size(style, true, (cb_width, cb_height)));
        let mut forced_height = anchored.and_then(|values| values.size(style, false, (cb_width, cb_height)));
        // A replaced box is sized as an inline one, not stretched between its insets (CSS 2.1 §10.3.8, §10.6.5, as
        // Edge 158): its automatic margins, else its right and bottom insets, give way.
        // So is a table (its width is its own, fit-content: auto margins center it between zero insets, as Edge 158).
        // `stretch`, written, fills all the same (CSS Box Alignment 3 §6.1).
        let stretches = !style.replaced && style.display != Display::Table;
        let inline_stretches = stretches || style.justify_self.value == Justify::Stretch;
        let block_stretches = stretches || style.align_self == Align::Stretch;
        // Between two insets, only a box aligned `normal` (its `auto`) or `stretch` in that axis fills them; another
        // alignment sizes it to fit its content in the room they leave, and places it there (Chromium 158,
        // out_of_flow_layout_part.cc, `auto_size_behavior`: kFitContent unless the position is normal or stretch;
        // WPT css-grid `alignment/grid-baseline-align-001`: `align-self: baseline` between `top: 24px; bottom: 0`
        // keeps its 30 of content).
        let (inline_alignment, block_alignment) = abspos_alignments(style);
        if let (true, true, AbsAlign::Fill | AbsAlign::Stretch, Some(left), Some(right)) =
            (inline_stretches, style.width.is_auto(), inline_alignment.0, left, right)
        {
            forced_width = Some((cb_width - left - right - margins.horizontal()).max(0.0));
        }
        if let (true, true, AbsAlign::Fill | AbsAlign::Stretch, Some(top), Some(bottom)) =
            (block_stretches, style.height.is_auto(), block_alignment.0, top, bottom)
        {
            forced_height = Some((cb_height - top - bottom - margins.vertical()).max(0.0));
        }
        // A `stretch` height with both block insets automatic fills from the static position to the containing block's
        // far edge (as Edge 158, WPT css-sizing `stretch/stretch-block-size-001`: in a block, 5 less than with zero
        // insets when the static position is 5 below the padding box's top).
        if let (true, Length::Stretch, None, None, Some(block_y)) =
            (stretches, style.height, top, bottom, frame.block_y)
        {
            forced_height = Some((cb_height - block_y - margins.vertical()).max(0.0));
        }
        // So does a `stretch` width with both inline insets automatic, from the static position's inline offset (Edge
        // 158, WPT css-sizing `stretch/stretch-inline-size-001`: 50 where zero insets make 55, 5 of padding before
        // it).
        if let (true, Length::Stretch, None, None) = (stretches, style.width, left, right) {
            forced_width = Some((static_axis_room(parent_style, style, frame, true, cb_width) - margins.horizontal()).max(0.0));
        }
        // With both pairs of insets and both sizes auto, the insets give the width and the ratio the height. With one
        // size given, the ratio gives the other, whatever the insets (Edge 158: a 100 wide box with a 1/1 ratio
        // between a top and a bottom inset 500 apart is 100 high, WPT css-sizing `aspect-ratio/abspos-005`). A written
        // `stretch` goes before all that (Chromium 152: both written, the ratio gives nothing).
        let orthogonal = !style.replaced && self.orthogonal(child);
        if style.aspect_ratio.is_some() {
            let anchored_height = anchored.is_some_and(|values| values.values[5].is_some());
            let written = |alignment: (AbsAlign, AbsOverflow)| alignment.0 == AbsAlign::Stretch;
            let (wide, high) = (written(inline_alignment), written(block_alignment));
            // (The size across the box's own lines is the ratio's: the width of a vertical box.)
            if forced_width.is_some() && forced_height.is_some() && !(wide && high) {
                if high || !wide && orthogonal && style.height.is_auto() {
                    forced_width = None;
                } else if (wide || style.width.is_auto()) && !anchored_height {
                    forced_height = None;
                }
            }
            if style.width.is_auto() && !style.height.is_auto() && !wide {
                forced_width = None;
            }
            if style.height.is_auto() && !style.width.is_auto() && !high {
                forced_height = None;
            }
        }
        // Shrink-to-fit in the room its insets leave (a table too: never wider than that room, as Edge 158 sizes WPT
        // css-tables `absolute-tables-010`).
        // An orthogonal box shrinks to fit along its own lines, the containing block's height here, and is as wide as
        // that makes its content.
        let limit_height = (orthogonal && forced_height.is_none()).then(|| {
            let room = match (top, bottom) {
                (None, None) => static_axis_room(parent_style, style, frame, false, cb_height),
                _ => (cb_height - top.unwrap_or(0.0) - bottom.unwrap_or(0.0)).max(0.0),
            };
            (room - margins.vertical()).max(0.0)
        });
        if !style.replaced
            && !orthogonal
            && style.width.is_auto()
            && forced_width.is_none()
            && !(style.aspect_ratio.is_some()
                && (forced_height.is_some() || !style.height.is_auto()))
        {
            let room = match (left, right) {
                (None, None) => static_axis_room(parent_style, style, frame, true, cb_width),
                // (Never less than none before its margins, which may be negative: Chromium 152, WPT css-position
                // `position-absolute-negative-sized-imcb-fit-content`.)
                _ => (cb_width - left.unwrap_or(0.0) - right.unwrap_or(0.0)).max(0.0),
            };
            // A table's room is never more than its containing block is wide, whatever its insets (Blink's
            // `ComputeInsetModifiedContainingBlock`, `absolute_utils.cc` @158.0.8127.100, BSD: "Tables should not be
            // larger than the container"; Edge 158, WPT css-tables `absolute-tables-008.tentative`: `left: -100px` in
            // a 100 wide block leaves a table 100).
            let room = if style.display == Display::Table { room.min(cb_width) } else { room };
            let available = (room - margins.horizontal()).max(0.0);
            // Insets that give its height: its content's widths read that height (a table's never do).
            let (minimum, maximum) = match forced_height {
                Some(height) if style.display != Display::Table => {
                    self.inset_height_widths(child, depth, (cb_width, cb_height), height)?
                }
                _ => {
                    let (width, height) = (Some(cb_width), Some(cb_height));
                    (
                        self.intrinsic(child, depth + 1, true, true, width, height)?,
                        self.intrinsic(child, depth + 1, true, false, width, height)?,
                    )
                }
            };
            forced_width = Some(f64::min(maximum, f64::max(minimum, available)));
        }
        self.room = static_room(child, style, parent_style, (cb_width, cb_height), margins, frame);
        let record = self.compute(
            child,
            depth + 1,
            Some(cb_width),
            Some(cb_height),
            forced_width,
            forced_height,
            None,
            limit_height,
            false,
            false,
        )?;
        let laid_out = self.ws.records[record as usize];
        if let (Some(left), Some(right)) = (left, right) {
            let free = cb_width - left - right - laid_out.width - margins.horizontal();
            margins = absolute_margins(margins, &style.margin, true, free);
        }
        if let (Some(top), Some(bottom)) = (top, bottom) {
            let free = cb_height - top - bottom - laid_out.height - margins.vertical();
            margins = absolute_margins(margins, &style.margin, false, free);
        }
        let x = match (left, right) {
            // Aligned between its insets, from the inline start (its frame's left, right to left too: `frame`).
            (Some(left), Some(right)) if inline_alignment.0 != AbsAlign::Fill => {
                let outer = laid_out.width + margins.horizontal();
                abspos_aligned_start(inline_alignment, (left, right), outer, cb_width) + margins.left
            }
            (Some(left), _) => left + margins.left,
            (None, Some(right)) => cb_width - right - laid_out.width - margins.right,
            (None, None) if frame.inline_x.is_some() => {
                frame.inline_x.map_or(0.0, |place| place.border_start(style, laid_out.width, margins))
            }
            (None, None) => safe_static_start(
                parent_style,
                style,
                true,
                (frame.x, frame.width),
                cb_width,
                laid_out.width + margins.horizontal(),
            )
            .map_or_else(
                || {
                    frame.x
                        + static_position(
                            parent_style,
                            style,
                            true,
                            frame.width,
                            laid_out.width,
                            margins,
                        )
                },
                |start| start + margins.left,
            ),
        };
        let y = match (top, bottom, frame.block_y) {
            (Some(top), Some(bottom), _) if block_alignment.0 != AbsAlign::Fill => {
                let outer = laid_out.height + margins.vertical();
                abspos_aligned_start(block_alignment, (top, bottom), outer, cb_height) + margins.top
            }
            (Some(top), _, _) => top + margins.top,
            (None, Some(bottom), _) => cb_height - bottom - laid_out.height - margins.bottom,
            // In a block container: where the box would have been in the flow, after the in-flow boxes before
            // it and the margins they leave pending.
            (None, None, Some(block_y)) => {
                let shift = block_static_shift(style, laid_out.height, margins, frame.inline_x);
                // (`safe`: no further back than its containing block, as across a flex container.)
                let least = match style.align_self {
                    _ if !style.align_self_safe || shift == 0.0 => f64::NEG_INFINITY,
                    Align::Center => {
                        let point = block_y + shift + (laid_out.height + margins.vertical()) / 2.0;
                        point - point.min(cb_height - point)
                    }
                    _ => 0.0,
                };
                f64::max(block_y + shift, least) + margins.top
            }
            (None, None, None) => safe_static_start(
                parent_style,
                style,
                false,
                (frame.y, frame.height),
                cb_height,
                laid_out.height + margins.vertical(),
            )
            .map_or_else(
                || {
                    frame.y
                        + static_position(
                            parent_style,
                            style,
                            false,
                            frame.height,
                            laid_out.height,
                            margins,
                        )
                },
                |start| start + margins.top,
            ),
        };
        let record = if child == own { record } else { self.push_record(BoxRecord { node: own, ..self.ws.records[record as usize] })? };
        Ok((record, x, y, margins))
    }

    /// The node with another style, in the terms of the pass's frame, for one layout.
    fn restyled_node(&mut self, node: u32, style: &Style) -> Result<u32, PassError> {
        let index = self.ws.variants.len();
        if index >= (VARIANT - 2) as usize {
            return Err(allocation_failed());
        }
        let variant = VariantRecord { source: self.source_of(node), heads: Heads::EMPTY, style: *style, frame: self.frame, run: NO_RUN };
        push(&mut self.ws.variants, variant)?;
        Ok(VARIANT | index as u32)
    }

    /// A containing block (`node`, laid out `width` × `height`) lays out the absolute boxes its static
    /// descendants left [`PENDING`] (the root, the fixed ones too): each child record that is [`ESCAPING`] is replaced
    /// by a copy without them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_escaping(
        &mut self,
        node: u32,
        depth: usize,
        result_base: usize,
        count: usize,
        (width, height): (f64, f64),
        gutters: (f64, f64),
        padding: Edges,
        grid: Option<grid::GridBlock<'s>>,
    ) -> Result<(), PassError> {
        let anchor_mark = self.anchor_mark();
        for index in 0..count {
            self.resolve_child(node, depth, (result_base, count, index), (width, height), gutters, padding, grid)?;
        }
        self.end_anchor_scope(node, result_base, anchor_mark);
        Ok(())
    }

    /// In a tree with anchors, [`Self::resolve_child`] when a containing block that lays out its own absolute children comes
    /// to that child: its absolute boxes are laid out in tree order, whichever box they are right in, each an anchor for those
    /// after it (Chromium 152, probed; WPT css-anchor-position `anchor-name-003`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_in_order(
        &mut self,
        node: u32,
        depth: usize,
        place: (usize, usize, usize),
        size: (f64, f64),
        gutters: (f64, f64),
        padding: Edges,
        grid: Option<grid::GridBlock<'s>>,
    ) -> Result<(), PassError> {
        if self.source.has_anchors() { self.resolve_child(node, depth, place, size, gutters, padding, grid) } else { Ok(()) }
    }

    /// `resolve_escaping` for the child `index` alone of the `count` whose records are from `result_base`.
    #[allow(clippy::too_many_arguments)]
    fn resolve_child(
        &mut self,
        node: u32,
        depth: usize,
        (result_base, count, index): (usize, usize, usize),
        (width, height): (f64, f64),
        gutters: (f64, f64),
        padding: Edges,
        grid: Option<grid::GridBlock<'s>>,
    ) -> Result<(), PassError> {
        let child = self.ws.results[result_base + index];
        if child == NONE || self.ws.records[child as usize].flags & ESCAPING == 0 {
            return Ok(());
        }
        let record = self.ws.records[child as usize];
        let style = self.style(node);
        let mut cb = ContainingBlock {
            width: (width - style.border.horizontal() - gutters.0).max(0.0),
            height: (height - style.border.vertical() - gutters.1).max(0.0),
            left: style.border.left,
            top: style.border.top,
            root: self.contains_fixed(node),
            scope: (node, result_base as u32, count as u32),
            child: index as u32,
            padding,
            size: (0.0, 0.0),
        };
        cb.size = (cb.width, cb.height);
        let anchor_mark = self.anchor_mark();
        let resolved = self.resolve_below(child, depth + 1, cb, record.x, record.y, None, grid)?;
        self.ws.results[result_base + index] = resolved;
        self.settle_anchor_boxes(anchor_mark);
        Ok(())
    }

    /// A copy of the static box `record` (at `depth`, its border box at `x`, `y` of its containing block's
    /// border box) whose pending absolute children are laid out in `cb`, and whose escaping children are resolved
    /// the same way. Only the boxes on the way down are copied; the others are shared. `turned`, for a box below one
    /// whose frame is not the containing block's: its border box's size in the containing block's frame and the frame
    /// its record is in (`turned_below`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn resolve_below(
        &mut self,
        record: u32,
        depth: usize,
        cb: ContainingBlock,
        x: f64,
        y: f64,
        turned: Option<(f64, f64, frame::Frame)>,
        grid: Option<grid::GridBlock<'s>>,
    ) -> Result<u32, PassError> {
        let mut parent = self.ws.records[record as usize];
        // The frame the box's children are placed in, when it is not the containing block's.
        let own = self.turned_below(&mut parent, turned);
        if depth > MAX_FLEX_DEPTH {
            return Err(self.fail(parent.node, FlexError::DepthLimit));
        }
        let parent_style = self.style(parent.node);
        let base = self.ws.results.len();
        let start = parent.children as usize;
        let count = parent.child_count as usize;
        for index in 0..count {
            let child = self.ws.record_children[start + index];
            push(&mut self.ws.results, child)?;
        }
        let border = parent_style.border;
        let padding = parent.padding;
        let bar = |flag: u8, kept: f64| if parent.flags & flag != 0 { parent_style.scrollbar_width.max(kept) } else { 0.0 };
        let (gutter_width, gutter_height) = (bar(VERTICAL_BAR, scroll_gutter(&parent_style)), bar(HORIZONTAL_BAR, 0.0));
        for index in 0..count {
            let child = self.ws.results[base + index];
            let child_record = self.ws.records[child as usize];
            // A fixed box stays pending up to the root.
            let fixed = self.style(child_record.node).position == Position::Fixed;
            if child_record.flags & PENDING != 0 && (cb.root || !fixed) {
                let outer = cb;
                // In a grid, an absolute box's containing block is the area its lines name (CSS Grid 1 §9.1).
                let cb = match grid {
                    Some(grid) if !fixed => {
                        let area = self.absolute_area(&grid, child_record.node);
                        self.keep_contained_area(child_record.node, area, (cb.left, cb.top));
                        ContainingBlock {
                            width: area[0].1,
                            height: area[1].1,
                            left: cb.left + area[0].0,
                            top: cb.top + area[1].0,
                            ..cb
                        }
                    }
                    _ => cb,
                };
                // A row's pending boxes are those of its anonymous cells (CSS 2.1 §17.2.1), left where they stand in
                // their cell.
                let in_row = parent_style.display == Display::TableRow;
                // (Or a flex container's that the columns broke, `Pass::place_pieces`.)
                let in_area = match parent_style.display {
                    Display::Grid => column_x(child_record.flags),
                    Display::Flex => column_x(child_record.flags) && child_record.padding.bottom > 0.0,
                    _ => false,
                };
                let frame = StaticFrame {
                    x: x + border.left + padding.left - cb.left
                        + if in_row || column_x(child_record.flags) { child_record.x } else { 0.0 },
                    y: y + border.top + padding.top - cb.top + if in_area { child_record.y } else { 0.0 },
                    width: (if column_x(child_record.flags) { child_record.width } else { parent.width }
                        - border.horizontal()
                        - gutter_width)
                        .max(0.0)
                        - padding.horizontal(),
                    height: (if in_area { child_record.height } else { parent.height } - border.vertical() - gutter_height)
                        .max(0.0)
                        - padding.vertical(),
                    block_y: (parent_style.display.is_block() || in_row)
                        .then_some(y + child_record.y - cb.top),
                    // Where its line put it, when its parent's lines did (Chromium keeps an inline-level
                    // out-of-flow box's static position on its line whatever its containing block is:
                    // `inline/inline_layout_algorithm.cc`, `InlineLayoutAlgorithm::PlaceOutOfFlowObjects`; Edge 158,
                    // WPT CSS2 `vertical-align-baseline-004a`: an image after a 100 wide inline-block, 100 in).
                    inline_x: LinePlace::of(&child_record).map(|place| place.moved(x - cb.left)),
                    rooms: own.filter(|_| parent_style.display.is_block() || parent_style.display == Display::Grid).map(|own| {
                        let (x, y) = (x - cb.left, y - cb.top);
                        self.turned_rooms(&parent, &child_record, own, (x, y), (cb.width, cb.height))
                    }),
                };
                let site = anchor::AnchorSite {
                    cb: cb.scope.0,
                    result_base: cb.scope.1,
                    count: cb.scope.2,
                    child: cb.child,
                    origin: (cb.left, cb.top),
                    padding: cb.padding,
                    size: cb.size,
                };
                let anchored = if site.cb == NONE { None } else { self.placing_anchoring(child_record.node) };
                let (mut statics, mut unseen) = (None, false);
                let (laid, box_x, box_y, margins) = match anchored {
                    Some(anchoring) => {
                        let size = (cb.width, cb.height);
                        let (record, x, y, margins, at_static, hidden) = self.anchored_box(child_record.node, depth, size, &parent_style, frame, site, anchoring)?;
                        (statics, unseen) = (Some(at_static), hidden);
                        (record, x, y, margins)
                    }
                    None => self.absolute_box(child_record.node, depth, cb.width, cb.height, &parent_style, frame)?,
                };
                // In a grid the columns broke: in the column its static position reaches down the grid.
                let (mut box_x, mut box_y) = (box_x, box_y);
                let columns = child_record.padding;
                if in_area && own.is_none() && columns.bottom > 0.0 && self.static_axes(child_record.node, self.frame).1 {
                    let down = columns.top + border.top + padding.top + box_y - frame.y;
                    let past = (down / columns.bottom + 1e-9).floor().max(0.0);
                    (box_x, box_y) = (box_x + past * columns.left, box_y - past * columns.bottom);
                }
                let laid_out = self.ws.records[laid as usize];
                let in_cb = BoxRecord {
                    x: box_x + cb.left - x,
                    y: box_y + cb.top - y,
                    margins,
                    ..laid_out.marked(UNSEEN, unseen)
                };
                let mut placed = self.push_record(match own {
                    Some(own) => self.turned_absolute(in_cb, &parent, &child_record, own, statics),
                    None => in_cb,
                })?;
                if site.cb != NONE {
                    self.note_anchor_box(site, placed, Some([x, y, parent.width, parent.height]), false)?;
                }
                // At the root, the fixed boxes this box (laid out just now) left pending are laid out too.
                if outer.root && laid_out.flags & ESCAPING != 0 {
                    let (box_left, box_top) = (box_x + cb.left, box_y + cb.top);
                    let turned = own.map(|own| (laid_out.width, laid_out.height, own));
                    placed = self
                        .resolve_below(placed, depth + 1, outer, box_left, box_top, turned, None)?;
                }
                self.ws.results[base + index] = placed;
            } else if child_record.flags & ESCAPING != 0 {
                // Its border box in the containing block's frame.
                let (child_x, child_y, turned) = match own {
                    Some(own) => {
                        let rect = self.turned_child(&parent, &child_record, own);
                        (rect.0, rect.1, Some((rect.2, rect.3, own)))
                    }
                    None => (child_record.x, child_record.y, None),
                };
                let resolved = self.resolve_below(
                    child,
                    depth + 1,
                    cb,
                    x + child_x,
                    y + child_y,
                    turned,
                    grid,
                )?;
                self.ws.results[base + index] = resolved;
            }
        }
        // The copy is the record as it was, in its parent's frame.
        let copy = self.with_children(self.ws.records[record as usize], base, count)?;
        let children = self.ws.records[copy as usize].children;
        self.ws.share_painter_tables(parent.children, children)?;
        self.ws.results.truncate(base);
        Ok(copy)
    }

    /// Absolute boxes below a box whose frame (writing mode, direction) is not their containing block's (CSS Writing
    /// Modes 3 §7.1): `resolve_below` works in the containing block's frame, the pass's, while a record is in its
    /// parent's frame and its children in its own. Turns `parent`'s size and padding into the pass's frame (`turned`:
    /// its size there and the frame its record is in, when its own parent is turned too) and returns its own frame
    /// when it is not the pass's, for its children: `turned_child`, `turned_absolute`. Nothing changes for a box in
    /// the pass's frame below boxes that are.
    fn turned_below(
        &self,
        parent: &mut BoxRecord,
        turned: Option<(f64, f64, frame::Frame)>,
    ) -> Option<frame::Frame> {
        if self.uniform {
            return None;
        }
        if let Some((width, height, up)) = turned {
            (parent.width, parent.height) = (width, height);
            parent.padding = frame::reframe(parent.padding, up, self.frame);
        }
        let own = self.frame_of(parent.node);
        (own != self.frame).then_some(own)
    }

    /// The physical size of a box whose size is in the pass's frame.
    fn physical_size(&self, record: &BoxRecord) -> (f64, f64) {
        if self.frame.is_vertical() {
            (record.height, record.width)
        } else {
            (record.width, record.height)
        }
    }

    /// The border box of `child`, a record in its parent's frame `own`, in the pass's frame, from the border box of
    /// `parent` (as `turned_below` left it).
    fn turned_child(
        &self,
        parent: &BoxRecord,
        child: &BoxRecord,
        own: frame::Frame,
    ) -> (f64, f64, f64, f64) {
        frame::reframe_rect(
            (child.x, child.y, child.width, child.height),
            own,
            self.frame,
            self.physical_size(parent),
        )
    }

    /// Along which axes of the frame `own`, inline and block, an absolute box stays at its static position: those
    /// where both its insets are automatic.
    fn static_axes(&self, node: u32, own: frame::Frame) -> (bool, bool) {
        let inset = &self.own_style(node).inset;
        let horizontal = inset.left.is_auto() && inset.right.is_auto();
        let vertical = inset.top.is_auto() && inset.bottom.is_auto();
        if own.is_vertical() {
            (vertical, horizontal)
        } else {
            (horizontal, vertical)
        }
    }

    /// The room at the static position of `pending`, a child of `parent` (its border box at `at` in its containing block,
    /// `room` there), along each axis of the pass's frame: its parent's frame `own` tells which way it grows (Chromium
    /// 152, WPT css-align `abspos/justify-self-static-position-auto-width`: at the right edge of a right-to-left parent
    /// 200 into a left-to-right block, a box is at most 200 wide).
    fn turned_rooms(
        &self,
        parent: &BoxRecord,
        pending: &BoxRecord,
        own: frame::Frame,
        at: (f64, f64),
        room: (f64, f64),
    ) -> (f64, f64) {
        let place = |size: f64| {
            let laid = BoxRecord { x: 0.0, y: 0.0, width: size, height: size, margins: Edges::default(), ..*pending };
            let (x, y, ..) = self.turned_child(parent, &self.turned_absolute(laid, parent, pending, own, None), own);
            (at.0 + x, at.1 + y)
        };
        let (point, other) = (place(0.0), place(1.0));
        (room_from(point.0, point.0 - other.0, room.0), room_from(point.1, point.1 - other.1, room.1))
    }

    /// An absolute box laid out in its containing block's frame, the pass's (`laid`, from the border box of its
    /// static parent `parent`, as `turned_below` left it), as its record in its parent's frame `own`. Along an axis
    /// where both its insets are automatic, a block container's child is at its static position in its parent's
    /// terms: its start edges, in its parent's writing mode and direction, at the content box's inline start and
    /// where the flow had it (`pending`), after its margins there (CSS 2.1 §10.3.7, §10.6.4; Chromium
    /// `out_of_flow_layout_part.cc`, `CalculateOffset`: a static position is kept with its edges in the parent's
    /// writing direction, then turned into the containing block's; Edge 158, WPT css-writing-modes
    /// `orthogonal-static-position-margin`: in a right-to-left parent, 20 of right margin away from its right edge).
    fn turned_absolute(
        &self,
        laid: BoxRecord,
        parent: &BoxRecord,
        pending: &BoxRecord,
        own: frame::Frame,
        statics: Option<(bool, bool)>,
    ) -> BoxRecord {
        let outer = self.frame;
        // (An anchored box's insets are those its anchors give it: `anchored_box` tells, in the pass's frame.)
        let static_axes = statics.map_or_else(
            || self.static_axes(laid.node, own),
            |statics| swapped_if(outer.is_vertical() != own.is_vertical(), statics),
        );
        let (mut x, mut y, width, height) = frame::reframe_rect(
            (laid.x, laid.y, laid.width, laid.height),
            outer,
            own,
            self.physical_size(parent),
        );
        let margins = frame::reframe(laid.margins, outer, own);
        let parent_style = self.own_style(parent.node);
        if parent_style.display.is_block() {
            let (inline, block) = static_axes;
            let child_style = self.style(laid.node);
            let place = LinePlace::of(pending);
            if inline && let Some(place) = place {
                x = place.border_start(&child_style, width, margins);
            } else if inline {
                let border = frame::logical_edges(parent_style.border, own);
                let padding = frame::reframe(parent.padding, outer, own);
                let room = swapped_if(own.is_vertical(), self.physical_size(parent)).0 - border.horizontal() - padding.horizontal();
                x = border.left + padding.left + static_position(&self.style(parent.node), &child_style, true, room, width, margins);
            }
            if block {
                y = pending.y + margins.top + block_static_shift(&child_style, height, margins, place);
            }
        } else if matches!(parent_style.display, Display::Grid | Display::Flex) {
            // A grid's static position (its containing block outside it) is the box's own alignment in the grid's
            // content box, as a flex container's (CSS Flexbox 1 §4.1; Edge 159, WPT css-flexbox
            // `abspos/flex-abspos-align-self-safe-outer-cb-003.tentative`), in the grid's writing mode and direction (CSS Grid 1 §9.2; Chromium
            // `grid_layout_algorithm.cc`, `PlaceOutOfFlowItems` @158.0.8127.100: the static position is set in the
            // grid's frame, then turned into the containing block's; Edge 158, WPT css-grid
            // `abspos/grid-abspos-staticpos-justify-self-rtl-003`: `justify-self: start` in a right-to-left grid at its
            // right edge). `laid`'s static offsets are already the grid's logical ones: turning them mirrors them.
            let (inline, block) = static_axes;
            let border = frame::logical_edges(parent_style.border, own);
            let padding = frame::reframe(parent.padding, outer, own);
            // (Or in the area its lines name: `keep_fixed_areas`.)
            let in_area = parent_style.display == Display::Grid && column_x(pending.flags);
            let ((from_x, from_y), (parent_inline, parent_block)) = if in_area {
                ((pending.x, pending.y), (pending.width, pending.height))
            } else {
                ((0.0, 0.0), swapped_if(own.is_vertical(), self.physical_size(parent)))
            };
            let grid_style = self.style(parent.node);
            let child_style = self.style(laid.node);
            if inline {
                let room = parent_inline - border.horizontal() - padding.horizontal();
                x = border.left
                    + padding.left
                    + from_x
                    + static_position(&grid_style, &child_style, true, room, width, margins);
            }
            if block {
                let room = parent_block - border.vertical() - padding.vertical();
                y = border.top
                    + padding.top
                    + from_y
                    + static_position(&grid_style, &child_style, false, room, height, margins);
            }
        }
        // Across a frame whose block axis crosses the containing block's, the box has no baseline of its own.
        let swap = outer.is_vertical() != own.is_vertical();
        let (flags, baseline, last) = if swap {
            (swapped_bars(laid.flags), f64::NAN, NONE)
        } else {
            (laid.flags, laid.baseline, laid.last)
        };
        BoxRecord {
            x,
            y,
            width,
            height,
            margins,
            padding: frame::reframe(laid.padding, outer, own),
            baseline,
            last,
            flags,
            ..laid
        }
    }
}

/// What a block's columns do with its own lines and runs: the lines its one run got (each one's place, what may be trimmed
/// of it, and whether the columns may break between them), where they moved them, and its runs between blocks.
#[derive(Default)]
struct OwnColumns {
    #[allow(clippy::type_complexity)]
    lines: Option<(Vec<[f64; 2]>, Vec<[f64; 2]>, bool)>,
    moved: Option<multicol::OwnLines>,
    runs: Option<multicol::OwnRuns>,
}

/// The sizes `compute_core` hands to `flex` and `block`.
#[derive(Clone, Copy)]
struct Sizing {
    cb_width: Option<f64>,
    cb_height: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
    padding: Edges,
    margin: Edges,
    extra_width: f64,
    extra_height: f64,
    /// The height came from the aspect ratio and the box's automatic minimum height is its content's: a block
    /// container grows to fit its content (CSS Sizing 4 §5.2.2).
    ratio_height: bool,
    /// The scrollbars' room: the vertical bar's, taken from the width, and the horizontal bar's, from the height.
    gutter_width: f64,
    gutter_height: f64,
    /// The given height sizes the box but is indefinite for its children's percentages (a flexed height in a
    /// column whose height is indefinite: CSS Flexbox §9.8).
    indefinite_height: bool,
    /// The height is one the parent gave (stretched, flexed), not the box's own: a table's is its wrapper's, its
    /// captions included.
    given_height: bool,
}

/// A placed flex line's top and baselines: its first (its baseline-aligned items' shared one, else its startmost
/// item's first) and its last (its endmost item's last), each synthesized from a border box's bottom without one.
struct LineBaselines {
    top: f64,
    first: f64,
    last: f64,
}

/// What every line of a flex container shares when it is placed.
struct LineFrame {
    /// `Pass::synthesized_part` of the container.
    synthesized: f64,
    row: bool,
    reverse: bool,
    cross_reverse: bool,
    main_size: f64,
    cross_size: f64,
    gap: f64,
    origin_x: f64,
    origin_y: f64,
    cb_width: Option<f64>,
    cb_height: Option<f64>,
    /// A column of indefinite height: an item's flexed height is indefinite for its children unless its basis is
    /// definite (§9.8).
    indefinite_main: bool,
    /// Depth of the items.
    depth: usize,
}

#[derive(Clone, Copy, Debug)]
struct FlexItem {
    node: u32,
    /// The item's position among its parent's children (its result slot).
    index: u32,
    basis: f64,
    minimum: f64,
    maximum: f64,
    target: f64,
    frozen: bool,
    violation: f64,
    record: u32,
    margins: Edges,
    /// Its own baselines (`Pass::turned`), when it is lined up by them.
    turned: [f64; 2],
    /// The flex basis is a definite size (§9.8: in a column of indefinite height, an item's flexed height is
    /// definite only then).
    definite_basis: bool,
}

impl FlexItem {
    fn clamp(&self, value: f64) -> f64 {
        f64::max(self.minimum, f64::min(value, self.maximum))
    }

    fn hypothetical(&self) -> f64 {
        self.clamp(self.basis)
    }
}

/// A line: `count` item indices from `Workspace::line_items[start..]`.
#[derive(Clone, Copy, Debug)]
struct FlexLine {
    start: u32,
    count: u32,
    cross_size: f64,
    /// The items whose baselines are lined up from the line's cross start (a row's `baseline`), and from its cross end
    /// (its `last baseline`).
    start_group: BaselineGroup,
    end_group: BaselineGroup,
}

/// The items of a flex line that share a baseline: the largest distance from a margin edge on the group's side to its
/// item's baseline, and from there to the other margin edge. Either may be negative (a baseline outside its item's
/// margin box), as Blink's ascent and descent: an item 100 high whose text is 214 down makes a line 100 high, not 214
/// (Chromium 152, probed; WPT css-flexbox `baseline-outside-flex-item`). None until an item joins it.
#[derive(Clone, Copy, Debug)]
struct BaselineGroup {
    own: f64,
    other: f64,
}

impl Default for BaselineGroup {
    fn default() -> Self {
        BaselineGroup { own: f64::NEG_INFINITY, other: f64::NEG_INFINITY }
    }
}

impl FlexLine {
    /// `count` items from `Workspace::line_items[start..]`, not yet sized.
    fn holding(start: usize, count: usize) -> FlexLine {
        FlexLine {
            start: start as u32,
            count: count as u32,
            cross_size: 0.0,
            start_group: BaselineGroup::default(),
            end_group: BaselineGroup::default(),
        }
    }
}

/// The lines `flex-line-count` asks of a `flex-wrap: balance` container at least (`ComputedStyle::
/// ResolvedFlexLineCount` in Chromium 158: the count means nothing under another `flex-wrap`).
fn least_line_count(style: &Style) -> usize {
    if style.wrap.balances() {
        usize::from(style.flex_line_count).max(1)
    } else {
        1
    }
}

/// The cross-axis room the items of a `flex-wrap: balance` container with `flex-line-count: n` (n > 1) are measured
/// in: what n lines and the gaps between them leave each of its definite cross size, their percentages still
/// referring to the whole (Chromium 158, `FlexLayoutAlgorithm::BuildSpaceForLayout`; Edge 158, WPT css-flexbox
/// `balance/balance-available-size-001`: 100 of a 220 wide column with a 20 gap and two lines). `None` without such
/// a count or cross size.
fn balanced_cross(style: &Style, cross: Option<f64>, gap: f64) -> Option<f64> {
    let lines = least_line_count(style);
    cross
        .filter(|_| lines > 1)
        .map(|cross| ((cross - (lines - 1) as f64 * gap) / lines as f64).max(0.0))
}

/// How many lines a wrap at `room` makes of items whose sizes, each with a `gap`, add up to `sums` (64ths): an item
/// goes to the next line when it does not fit with those before it, alone on its line however long (Chromium 158's
/// `GreedyLineCount`, flex_line_breaker.cc).
/// The narrowest room, in 64ths from 0 to `high`, in which the items whose running sums (each with a gap after it)
/// are `sums` make no more than `least` lines: found by halving, 64 steps at most.
fn narrowest_room(sums: &[i64], gap: i64, least: usize, mut high: i64) -> i64 {
    let mut low = 0i64;
    for _ in 0..64 {
        if low >= high {
            break;
        }
        let middle = low + (high - low) / 2;
        if greedy_lines(sums, gap, middle) > least {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    high
}

/// The lines the items from `first` on make in `room`, each holding what fits (one item alone always does), pushed
/// onto `lines`; `sums` are the items' running sums in 64ths, each with a `gap` after it.
fn push_lines_in_room(
    lines: &mut Vec<FlexLine>,
    sums: &[i64],
    first: usize,
    gap: i64,
    room: i64,
) -> Result<(), PassError> {
    let items = sums.len();
    let (mut previous, mut start) = (0i64, 0usize);
    for at in 0..=items {
        if at == items || (at > start && sums[at] - previous - gap > room) {
            push(lines, FlexLine::holding(first + start, at - start))?;
            if at < items {
                previous = sums[at - 1];
                start = at;
            }
        }
    }
    Ok(())
}

fn greedy_lines(sums: &[i64], gap: i64, room: i64) -> usize {
    let (mut lines, mut previous, mut start) = (1usize, 0i64, 0usize);
    for at in 1..sums.len() {
        if at > start && sums[at] - previous - gap > room {
            lines += 1;
            previous = sums[at - 1];
            start = at;
        }
    }
    lines
}

/// The last of the items of `sums` that ends a line of `room` exactly (Chromium 158's `ApplyMinLineCount`, its
/// "perfect fit" indices, read from the last).
fn perfect_fit(sums: &[i64], gap: i64, room: i64) -> Option<usize> {
    let (mut previous, mut held, mut found) = (0i64, false, None);
    for at in 0..sums.len() {
        let length = sums[at] - previous - gap;
        if length == room {
            found = Some(at);
        }
        if length > room {
            previous = if held && at > 0 { sums[at - 1] } else { sums[at] };
            held = false;
            continue;
        }
        held = true;
    }
    found
}

#[derive(Clone, Copy)]
enum Distribute {
    Start,
    End,
    Center,
    Between,
    Around,
    Evenly,
}

impl Distribute {
    fn from_justify(justify: JustifyContent) -> Distribute {
        match justify {
            JustifyContent::FlexStart | JustifyContent::Stretch | JustifyContent::Baseline => Distribute::Start,
            JustifyContent::FlexEnd | JustifyContent::LastBaseline => Distribute::End,
            JustifyContent::Center => Distribute::Center,
            JustifyContent::SpaceBetween => Distribute::Between,
            JustifyContent::SpaceAround => Distribute::Around,
            JustifyContent::SpaceEvenly => Distribute::Evenly,
        }
    }

    fn from_content(content: AlignContent) -> Distribute {
        match content {
            AlignContent::FlexStart | AlignContent::Stretch | AlignContent::Baseline => Distribute::Start,
            AlignContent::FlexEnd | AlignContent::LastBaseline => Distribute::End,
            AlignContent::Center => Distribute::Center,
            AlignContent::SpaceBetween => Distribute::Between,
            AlignContent::SpaceAround => Distribute::Around,
            AlignContent::SpaceEvenly => Distribute::Evenly,
        }
    }

    /// A flex container's `align-content` for its lines: `baseline` and `last baseline` both pack them at the flex
    /// start, no line sharing a baseline with another container's (Chromium 158, `InitialContentPositionOffset` in
    /// flex_layout_algorithm.cc: `kBaseline` and `kLastBaseline` beside `kFlowStart`; CSS Box Alignment 3 §5.3 would
    /// have `last baseline` fall back to the end).
    fn from_lines(content: AlignContent) -> Distribute {
        match content {
            AlignContent::LastBaseline => Distribute::Start,
            other => Distribute::from_content(other),
        }
    }

    /// `safe` on `justify-content` or `align-content` (CSS Box Alignment 3 §4.4): items or lines that do not fit
    /// (`free` is not positive) are packed at the start of the axis, its top or left end even when it runs backward
    /// (`reverse`: that is the flex end there), instead of overflowing it where the position says. The distributions
    /// keep their own fallbacks. Chromium 158, `InitialContentPositionOffset` (flex_layout_algorithm.cc); WPT
    /// css-flexbox `flexbox-safe-overflow-position-002` and `-003`.
    fn safe(self, safe: bool, free: f64, reverse: bool) -> Distribute {
        match self {
            Distribute::Start | Distribute::End | Distribute::Center if safe && free <= 0.0 => {
                if reverse {
                    Distribute::End
                } else {
                    Distribute::Start
                }
            }
            other => other,
        }
    }
}

/// Where the first item or line starts and the extra space between neighbours. Negative free space falls back as
/// CSS Box Alignment says: space-between to start, space-around and space-evenly to *safe* center, which overflows
/// to start, as Chromium does. In Chromium's layout unit, as its flex layout shares them
/// (`InitialContentPositionOffset`, `ContentDistributionSpace`): the start a `LayoutUnit` divided by a whole number
/// ([`unit_div`]), the spaces between a [`Diffuser`] (Edge 158: three 20 wide items with space-around in 200 start at
/// 1493 64ths, then 2987 and 2986 64ths apart).
fn distribution(alignment: Distribute, free: f64, count: usize) -> (f64, Diffuser) {
    let none = Diffuser::default();
    let between = |steps: usize| {
        if free > 0.0 && count > 1 {
            Diffuser::new(free, steps)
        } else {
            none
        }
    };
    match alignment {
        Distribute::End => (free, none),
        Distribute::Center => (unit_div(free, 2), none),
        Distribute::Between if free > 0.0 && count > 1 => (0.0, between(count - 1)),
        Distribute::Around if free > 0.0 && count > 0 => {
            (unit_div(free, 2 * count), between(count))
        }
        Distribute::Evenly if free > 0.0 && count > 0 => {
            (unit_div(free, count + 1), between(count + 1))
        }
        Distribute::Around | Distribute::Evenly if free > 0.0 => (unit_div(free, 2), none),
        _ => (0.0, none),
    }
}

/// [`distribution`] of a line's items or of the lines, from the main (cross) start; on a reversed axis, its spaces are
/// walked backward from where it starts. Chromium walks a reversed axis from its other end, the items (lines) last to
/// first, so its start and the spaces' rounding fall from there; a packing at one end is the same either way. Edge
/// 158: 10, 50 and 100 wide items with space-around in 200 in row-reverse are 427, 854, 853 and 426 64ths apart from
/// the right (with row, 426, 853, 854 and 427 from the left). Out of line, so that the recursion's frames do not
/// grow.
#[inline(never)]
fn line_distribution(alignment: Distribute, free: f64, count: usize, reverse: bool) -> (f64, Diffuser) {
    let (start, mut between) = distribution(alignment, free, count);
    if !reverse {
        return (start, between);
    }
    let from_end = match alignment {
        Distribute::Center => start,
        Distribute::Between if free > 0.0 && count > 1 => start,
        Distribute::Around | Distribute::Evenly if free > 0.0 => start,
        _ => free - start,
    };
    (free - from_end - between.backward(count.saturating_sub(1)), between)
}

/// Chromium's `LayoutUnitDiffuser`: `total` shared out over `count` steps in 1/64 px, step `i` being
/// round(total · i / count) − round(total · (i − 1) / count) in 64ths, so that the steps add up to `total` exactly.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Diffuser {
    total: i64,
    count: i32,
    step: i32,
    backward: bool,
}

impl Diffuser {
    fn new(total: f64, count: usize) -> Diffuser {
        Diffuser {
            total: if total.is_finite() { crate::flex::in_units(total).round() as i64 } else { 0 },
            count: count.clamp(1, i32::MAX as usize) as i32,
            step: 0,
            backward: false,
        }
    }

    /// round(total · step / count), half up, in 64ths, in `i128`: twice the total times a step passes `i64` when the
    /// total does (Z0, the verifier of 2026-11-25: a flex row 1e300 px wide spreading its items, its free space
    /// saturated to `i64::MAX` 64ths, overflowed there, a panic in a debug build).
    fn at(&self, step: i32) -> i64 {
        let count = i128::from(self.count);
        let at = (2 * i128::from(self.total) * i128::from(step) + count).div_euclid(2 * count);
        at.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
    }

    /// The next step, in px (backward: step `from`, then the ones before it, then 0).
    pub(super) fn next(&mut self) -> f64 {
        if self.total == 0 {
            return 0.0;
        }
        if self.backward {
            if self.step <= 0 {
                return 0.0;
            }
            let to = self.at(self.step);
            self.step -= 1;
            return crate::flex::of_units((to - self.at(self.step)) as f64);
        }
        let from = self.at(self.step);
        self.step += 1;
        crate::flex::of_units((self.at(self.step) - from) as f64)
    }

    /// Walks the steps backward from step `from`; returns the first `from` steps' sum, in px.
    fn backward(&mut self, from: usize) -> f64 {
        self.step = from.min(i32::MAX as usize) as i32;
        self.backward = true;
        if self.total == 0 {
            return 0.0;
        }
        crate::flex::of_units(self.at(self.step) as f64)
    }

    /// The steps' size as one share: the total divided and truncated (for the grid, which does not diffuse).
    pub(super) fn share(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            crate::flex::of_units((self.total / i64::from(self.count)) as f64)
        }
    }
}

/// `value` divided by `count` as Chromium divides its layout unit by a whole number: its 64ths (rounded to the
/// nearest first, forgiving sums' rounding) divided and truncated toward zero.
pub(super) fn unit_div(value: f64, count: usize) -> f64 {
    if !value.is_finite() || count == 0 {
        return value;
    }
    crate::flex::of_units((crate::flex::in_units(value).round() / count as f64).trunc())
}

/// The room a flex item's `stretch` cross size, minimum or maximum fills once its line is known (none without such a
/// keyword): the line's cross size less the item's margins, not the container's (CSS Sizing 4 §6.1 with CSS Flexbox
/// §9.4). Chromium lays the item out again with the line as its available cross size, whatever its alignment
/// (`FlexLayoutAlgorithm::BuildSpaceForLayout`: `available_size = *line_cross_size`; Edge 158, WPT css-sizing
/// `stretch/flex-line-002`: a `height: stretch` item beside a 156 high one, in a wrapping row of automatic height,
/// is 156 high).
fn line_room(style: &Style, row: bool, line_cross: f64, margins: Edges) -> Option<f64> {
    let lengths = if row {
        [style.height, style.min_height, style.max_height]
    } else {
        [style.width, style.min_width, style.max_width]
    };
    lengths
        .contains(&Length::Stretch)
        .then(|| (line_cross - sum(margins, !row)).max(0.0))
}

fn initial_cross(
    parent: &Style,
    child: &Style,
    cross_size: Option<f64>,
    margins: Edges,
    row: bool,
) -> Option<f64> {
    match cross_size {
        Some(cross_size)
            if parent.wrap == FlexWrap::NoWrap
                && alignment(parent, child).stretches()
                && (if row { child.height } else { child.width }).is_auto()
                && !has_auto_margins(&child.margin, !row) =>
        {
            Some((cross_size - sum(margins, !row)).max(0.0))
        }
        _ => None,
    }
}

/// The room an absolute box's `stretch` sizes, minimums and maximums fill in an axis whose two insets are automatic
/// (`Pass::room`; none in an axis without such a keyword, or with an inset): its containing block from its static
/// position, less its margins, a replaced box's too (CSS Position 3 §4; Chromium `absolute_utils.cc`,
/// `ComputeInsetModifiedContainingBlock`, which `ComputeOofInlineDimensions` and `ComputeOofBlockDimensions` resolve
/// `stretch` against; Edge 158, WPT css-sizing `stretch/stretch-max-block-size-001`: `block-size: 55px; max-block-size:
/// stretch`, 5 below the top of a 60 high padding box with 5 of margins, is 50 high). Where the static position has
/// no flow offset (`StaticFrame::block_y`), the room stays the containing block's in the block axis. In the inline
/// axis `fit-content` fits it too (`static_axis_room`).
fn static_room(
    child: u32,
    style: &Style,
    parent: &Style,
    (cb_width, cb_height): (f64, f64),
    margins: Edges,
    frame: StaticFrame,
) -> (u32, Option<f64>, Option<f64>) {
    let stretch = |lengths: [Length; 3]| lengths.contains(&Length::Stretch);
    let automatic = |start: Length, end: Length| start.is_auto() && end.is_auto();
    let widths = [style.width, style.min_width, style.max_width];
    let width = ((stretch(widths) || widths.contains(&Length::FitContent)) && automatic(style.inset.left, style.inset.right))
        .then(|| (static_axis_room(parent, style, frame, true, cb_width) - margins.horizontal()).max(0.0));
    let height = frame
        .block_y
        .filter(|_| {
            stretch([style.height, style.min_height, style.max_height])
                && automatic(style.inset.top, style.inset.bottom)
        })
        .map(|block_y| (cb_height - block_y - margins.vertical()).max(0.0));
    if width.is_none() && height.is_none() {
        return (NONE, None, None);
    }
    (child, width, height)
}

/// How an absolute box with both insets in one axis takes the room they leave: `Fill` (`normal`, its `auto`): an auto size
/// fills it, a definite one starts at the start inset; `Stretch` (`stretch` written): the same whatever its ratio, and moved
/// back when it overflows, as by the others, which say where an auto size fitting its content goes in it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum AbsAlign {
    Fill,
    Stretch,
    Start,
    Center,
    End,
}

/// Where an absolute box larger than the room between its insets goes: at that room's start (`safe`), where it is
/// aligned (`unsafe`), or there but moved back inside its containing block (neither is written).
#[derive(Clone, Copy, PartialEq, Debug)]
enum AbsOverflow {
    Safe,
    Stays,
    Within,
}

/// An absolute box's own alignments, inline (`justify-self`) then block (`align-self`), each with what it does when it
/// overflows. Its `auto` is `normal`, not its parent's `*-items` (CSS Box Alignment 3 §6.1, §6.2; Chromium 158,
/// absolute_utils.cc `ComputeAlignment`); baselines go to their group's edge (`GetAlignmentInsetBias`).
fn abspos_alignments(style: &Style) -> ((AbsAlign, AbsOverflow), (AbsAlign, AbsOverflow)) {
    let inline = match style.justify_self.value {
        Justify::Auto | Justify::Normal => AbsAlign::Fill,
        Justify::Stretch => AbsAlign::Stretch,
        Justify::Start | Justify::Baseline => AbsAlign::Start,
        Justify::Center => AbsAlign::Center,
        Justify::End | Justify::LastBaseline => AbsAlign::End,
    };
    let block = match style.align_self {
        Align::Auto | Align::Normal => AbsAlign::Fill,
        Align::Stretch => AbsAlign::Stretch,
        Align::FlexStart | Align::Baseline => AbsAlign::Start,
        Align::Center => AbsAlign::Center,
        Align::FlexEnd | Align::LastBaseline => AbsAlign::End,
    };
    let overflow = |safe: bool, stays: bool| match (safe, stays) {
        (true, _) => AbsOverflow::Safe,
        (_, true) => AbsOverflow::Stays,
        _ => AbsOverflow::Within,
    };
    (
        (inline, overflow(style.justify_self.safe, style.justify_self_unsafe)),
        (block, overflow(style.align_self_safe, style.align_self_unsafe)),
    )
}

/// Where the margin box (`outer`) of an absolute box aligned `alignment` between its insets `(start, end)` starts,
/// from the start of its containing block of `size` in that axis (logical: the inline start of a right-to-left one
/// is its right edge). Chromium 158, absolute_utils.cc `ComputeInsets` (BSD): the free space goes after it, around
/// it or before it; `safe` with too little room clamps the free space to zero (it starts at the start inset);
/// otherwise, overflowing, it is moved back inside the containing block, its start edge first (the default
/// overflow alignment, CSS Box Alignment 3 §4.4; the scroll limits are not taken: as an unscrollable block).
fn abspos_aligned_start(
    (alignment, overflow): (AbsAlign, AbsOverflow),
    (start, end): (f64, f64),
    outer: f64,
    size: f64,
) -> f64 {
    let free = size - start - end - outer;
    if free < 0.0 && overflow == AbsOverflow::Safe {
        return start;
    }
    let mut from = start
        + match alignment {
            AbsAlign::Fill | AbsAlign::Stretch | AbsAlign::Start => 0.0,
            AbsAlign::Center => free / 2.0,
            AbsAlign::End => free,
        };
    if free < 0.0 && overflow == AbsOverflow::Within {
        let (start_limit, end_limit) = (start.min(0.0), end.min(0.0));
        if size - from - outer < end_limit {
            from = size - outer - end_limit;
        }
        from = from.max(start_limit);
    }
    from
}

fn absolute_margins(used: Edges, specified: &EdgeLengths, row: bool, free: f64) -> Edges {
    let count = auto_count(specified, row);
    if count == 0 {
        return used;
    }
    if free >= 0.0 || !row {
        return auto_margins(used, specified, row, unit_div(free, count));
    }
    // In horizontal LTR, negative free space goes to the right auto margin.
    let zeroed = auto_margins(used, specified, row, 0.0);
    if specified.right.is_auto() {
        Edges {
            right: free,
            ..zeroed
        }
    } else {
        Edges {
            left: free,
            ..zeroed
        }
    }
}

/// `align-self: safe …` (its parent's `align-items` for `auto`) on an absolute child of a flex container, at its
/// static position across the container (CSS Box Alignment 3 §4.4, CSS Flexbox §4.1): where its margin box of
/// `outer` starts in the containing block's padding box of `cb_size`, when it does not fit the room its position
/// has there, or `None` (then [`static_position`] places it). That room, around a centered position, reaches as far
/// as the containing block's nearer edge on both sides, and before one at the end, back to the containing block's
/// start; the box starts where the room does. Chromium 158, `ComputeUnclampedIMCBInOneAxis` and `ComputeInsets`
/// (layout/absolute_utils.cc); WPT css-flexbox `abspos/flex-abspos-staticpos-align-self-safe-001`: a 69 box
/// `safe center` in a 50 container starts at its edge. Only where the container is the containing block.
fn safe_static_start(
    parent: &Style,
    child: &Style,
    horizontal: bool,
    (frame_start, frame_size): (f64, f64),
    cb_size: f64,
    outer: f64,
) -> Option<f64> {
    // In a grid, in both axes: its static position rectangle is its area (WPT css-grid
    // `abspos/grid-abspos-staticpos-align-self-safe-001`: a 21 box `safe end` in a 20 wide area starts at its start).
    let grid = parent.display == Display::Grid;
    // In a block container, along its lines, that rectangle is its content box, for a block-level box (Edge 159, probed).
    let block = parent.display.is_block() && horizontal && !child.inline;
    if !grid && !block && (parent.display != Display::Flex || is_row(parent) == horizontal) {
        return None;
    }
    let center = || {
        let point = frame_start + unit_div(frame_size, 2);
        let half = point.min(cb_size - point);
        (point - half, 2.0 * half)
    };
    if (grid || block) && horizontal {
        let justify = justification(parent, child);
        let (start, room) = match justify.value {
            _ if !justify.safe => return None,
            Justify::Center => center(),
            Justify::End | Justify::LastBaseline => (0.0, frame_start + frame_size),
            _ => return None,
        };
        return (outer > room).then_some(start);
    }
    if !safely_aligned(parent, child) {
        return None;
    }
    let reverse = !grid && parent.wrap.is_reverse();
    let (start, room) = match alignment(parent, child) {
        Align::Center => center(),
        Align::LastBaseline => (0.0, frame_start + frame_size),
        Align::FlexEnd if !reverse => (0.0, frame_start + frame_size),
        Align::FlexStart | Align::Stretch | Align::Normal | Align::Auto if reverse => {
            (0.0, frame_start + frame_size)
        }
        _ => return None,
    };
    (outer > room).then_some(start)
}

/// Where a block container puts an absolute box's margin box in its static position rectangle, `free` being what
/// the box leaves of it. That rectangle is a line with no thickness across its content box: the box's
/// `justify-self` (its parent's `justify-items`) puts its margin box at that line's start, center or end (CSS
/// Position 3 §4.1; Chromium `BlockLayoutAlgorithm::HandleOutOfFlowPositioned` moves the static offset by half or all
/// of the available inline size, and `ComputeUnclampedIMCBInOneAxis` grows the box from that point by
/// `InlineStaticPositionEdge`'s edge). An inline-level box stays where its line puts it.
fn block_static_offset(parent: &Style, child: &Style, horizontal: bool, free: f64) -> f64 {
    match justification(parent, child).value {
        Justify::End | Justify::LastBaseline if horizontal && !child.inline => free,
        Justify::Center if horizontal && !child.inline => unit_div(free, 2),
        _ => 0.0,
    }
}

/// Where a grid puts an absolute box's margin box in its area, `free` being what the box leaves of it: by the box's
/// own alignment in that area.
fn grid_static_offset(parent: &Style, child: &Style, horizontal: bool, free: f64) -> f64 {
    if horizontal {
        // `last baseline` falls back to the end (an absolute box shares no baseline).
        return match justification(parent, child).value {
            Justify::End | Justify::LastBaseline => free,
            Justify::Center => unit_div(free, 2),
            _ => 0.0,
        };
    }
    // The same in the block axis (Edge 158, WPT css-grid `grid-abspos-staticpos-align-self-last-baseline-001`: at the
    // area's end, past its start in an area smaller than the box).
    match alignment(parent, child) {
        Align::FlexEnd | Align::LastBaseline => free,
        Align::Center => unit_div(free, 2),
        _ => 0.0,
    }
}

fn static_position(
    parent: &Style,
    child: &Style,
    horizontal: bool,
    available: f64,
    size: f64,
    margins: Edges,
) -> f64 {
    let free = available - size - sum(margins, horizontal);
    let main_axis = is_row(parent) == horizontal;
    if parent.display.is_block() {
        return block_static_offset(parent, child, horizontal, free) + start_edge(margins, horizontal, false);
    }
    if parent.display == Display::Grid {
        return grid_static_offset(parent, child, horizontal, free) + start_edge(margins, horizontal, false);
    }
    let (mut start, reverse) = if main_axis {
        // Alone on its line: `space-around` and `space-evenly` center it, though it overflows (as Edge).
        let distribute = match Distribute::from_justify(parent.justify_content) {
            Distribute::Around | Distribute::Evenly => Distribute::Center,
            other => other,
        };
        (distribution(distribute, free, 1).0, is_reverse(parent))
    } else {
        // An absolute box shares no baseline: `baseline` falls back to its own start, `last baseline` to its own end,
        // which `wrap-reverse` does not flip (CSS Box Alignment 3 §9.3, as Edge 158 places WPT css-flexbox
        // `abspos/flex-abspos-staticpos-align-self-001` and `-002`).
        let alignment = alignment(parent, child);
        let start = match alignment {
            Align::FlexEnd | Align::LastBaseline => free,
            Align::Center => unit_div(free, 2),
            _ => 0.0,
        };
        let baseline = matches!(alignment, Align::Baseline | Align::LastBaseline);
        (start, parent.wrap.is_reverse() && !baseline)
    };
    start += start_edge(margins, horizontal, reverse);
    if reverse {
        available - start - size
    } else {
        start
    }
}

/// How far a block-level absolute box moves in the block axis from its static position in a block container, by its
/// own `align-self` (`align-items` does not apply in block layout): the static position rectangle has no thickness
/// there, so `end` (and `last baseline`) ends the margin box at the static position and `center` centers it on it
/// (CSS Position 3 §4.1, CSS Box Alignment 3 §6.2; Chromium `BlockStaticPositionEdge` in
/// `block_layout_algorithm_utils.cc` and `ComputeUnclampedIMCBInOneAxis` in `absolute_utils.cc`; Edge 158, WPT
/// css-grid `grid-lanes/alignment/column-grid-lanes-alignment-positioned-items-001`: a 40 high `align-self: end`
/// box whose static position is 10 down is at -30).
///
/// Among lines (`place`) that rectangle is as tall as the line the box is on, a block-level box's too, from where the
/// box would start (Chromium 152, probed; WPT css-align `abspos/align-self-static-position-003` to `-008`: in a 20 high
/// line, an `end` box 40 high after "xx" is 20 above it, a block-level one, on the line below, ends with that line).
fn block_static_shift(child: &Style, height: f64, margins: Edges, place: Option<LinePlace>) -> f64 {
    let line = match place {
        Some(place) if !place.height.is_nan() => place.height,
        _ if child.inline => return 0.0,
        _ => 0.0,
    };
    let free = line - height - margins.vertical();
    match child.align_self {
        Align::FlexEnd | Align::LastBaseline => free,
        Align::Center => unit_div(free, 2),
        _ => 0.0,
    }
}

/// The room an absolute box has in an axis (`row`: the inline one) of its containing block, `size` there, at its static
/// position (both insets automatic): from there to the edge it grows to, twice the way to the nearer edge where it is
/// centered there (CSS Position 3 §4.1; Chromium's `ComputeUnclampedIMCBInOneAxis`; Chromium 152, probed: in a 100 wide
/// block, a box whose static position is 50 in is at most 50 wide; a vertical one 30 down has lines at most 70 long).
/// Its place at two sizes tells which.
fn static_axis_room(parent: &Style, child: &Style, frame: StaticFrame, row: bool, size: f64) -> f64 {
    if let Some((width, height)) = frame.rooms {
        return if row { width } else { height };
    }
    let length = if row { frame.width } else { frame.height };
    let place = |size: f64| match (row, frame.inline_x, frame.block_y) {
        (true, Some(place), _) => place.border_start(child, size, Edges::default()),
        (true, None, _) => frame.x + static_position(parent, child, true, length, size, Edges::default()),
        (false, place, Some(y)) => y + block_static_shift(child, size, Edges::default(), place),
        (false, _, None) => frame.y + static_position(parent, child, false, length, size, Edges::default()),
    };
    // (Sizes the frame has room for: what overflows it may be placed otherwise.)
    let probe = f64::max(1.0, length / 2.0).min(f64::max(1.0, length));
    room_from(place(0.0), (place(0.0) - place(probe)) / probe, size)
}

/// `static_axis_room` from the static position `point` in a containing block of `size`, a box `moved` back there by this
/// much of its size.
fn room_from(point: f64, moved: f64, size: f64) -> f64 {
    let room = if moved < 0.25 {
        size - point
    } else if moved > 0.75 {
        point
    } else {
        2.0 * f64::min(point, size - point)
    };
    room.max(0.0)
}

/// Whether a box's layout reads its containing block's width: a percentage among the lengths resolved against it
/// (its width and limits, margins and padding).
fn percent_of_width(style: &Style) -> bool {
    let percent = |length: Length| length.has_percent();
    percent(style.width)
        || percent(style.min_width)
        || percent(style.max_width)
        || style.margin.lengths().into_iter().any(percent)
        || style.padding.lengths().into_iter().any(percent)
}

/// The intrinsic caches' key: the containing block's sizes a box's contribution (or, without `contribution`, its
/// content size) reads. Its percentages and its `stretch` sizes read them; in the block axis, a box without a fixed width also reads the
/// width (its content is laid out in the inline space it has), unless a fixed height is the contribution.
fn intrinsic_key(
    style: &Style,
    row: bool,
    contribution: bool,
    cb_width: Option<f64>,
    cb_height: Option<f64>,
) -> ([u64; 2], u8) {
    let fixed = |length: Length| {
        matches!(length, Length::Points(_) | Length::Calc { .. } | Length::Bounded { .. }) && !length.has_percent()
    };
    let width = percent_of_width(style)
        || (!row && !fixed(style.width) && !(contribution && fixed(style.height)));
    key([
        cb_width.filter(|_| width || reads_room(style, true)),
        cb_height.filter(|_| percent_of_height(style) || reads_room(style, false)),
    ])
}

/// Whether a box's layout reads its containing block's height: a percentage height or height limit, or those in an
/// anonymous block.
fn percent_of_height(style: &Style) -> bool {
    let percent = |length: Length| length.has_percent();
    style.anonymous
        || passes_height(style)
        || percent(style.height)
        || percent(style.min_height)
        || percent(style.max_height)
}

/// Whether the percentage heights of what a box holds are of its containing block's height (`margin_trim::PASSES`).
fn passes_height(style: &Style) -> bool {
    style.margin_trim & margin_trim::PASSES != 0 && style.height.is_auto()
}

/// What `clear` does to the floats a max-content width counts beside the next box.
fn clear_sides(clear: Clear, lefts: &mut f64, rights: &mut f64) {
    if matches!(clear, Clear::Left | Clear::Both) {
        *lefts = 0.0;
    }
    if matches!(clear, Clear::Right | Clear::Both) {
        *rights = 0.0;
    }
}

/// A block container that starts a formatting context of its own: a scroll container, or one whose content is
/// aligned (`align-content` other than normal, which the style spells `stretch`).
fn independent_context(style: &Style) -> bool {
    scroll_container(style)
        || style.align_content != AlignContent::Stretch
        || matches!(
            style.display,
            Display::FlowRoot
                | Display::Table
                | Display::TableCell
                | Display::TableCaption
                | Display::Grid
        )
}

/// A block-level box's inline alignment: its `justify-self`, or its block container's `justify-items` for `auto`.
fn justification(parent: &Style, child: &Style) -> JustifyAlign {
    if child.justify_self.value == Justify::Auto {
        parent.justify_items
    } else {
        child.justify_self
    }
}

/// The room a box always reserves in its width for its vertical scrollbar: `overflow-y: scroll`, and with
/// `scrollbar-gutter: stable` any scroll container, `both-edges` twice (CSS Overflow 3 §3.3; Edge 159, probed); without
/// it `auto` depends on its content.
fn scroll_gutter(style: &Style) -> f64 {
    let gutter = style.scrollbar_gutter;
    match style.overflow_y() {
        Overflow::Visible | Overflow::Clip => 0.0,
        _ if gutter.both_edges => 2.0 * style.scrollbar_width,
        overflow if gutter.stable || overflow == Overflow::Scroll => style.scrollbar_width,
        _ => 0.0,
    }
}

/// The room a box always reserves in its height for its horizontal scrollbar (`overflow-x: scroll`).
fn scroll_gutter_block(style: &Style) -> f64 {
    if style.overflow == Overflow::Scroll {
        style.scrollbar_width
    } else {
        0.0
    }
}

/// Overflow other than visible or clip on either axis makes a scroll container, a formatting context of its own
/// (Blink: `ComputedStyle::IsScrollContainer`).
fn scroll_container(style: &Style) -> bool {
    style.scroll_container()
}

/// Whether a box scrolls along its lines (`row`) or across them: its automatic minimum size there is 0 then, and only
/// there (CSS Overflow 4 lets `clip` stand beside `hidden`; Edge 159, WPT css-flexbox
/// `flex-minimum-size-single-axis-scroll-container`).
fn scrolls_along(style: &Style, row: bool) -> bool {
    if row { style.overflow.scrollable() } else { style.overflow_y().scrollable() }
}

/// Whether a box has vertical padding or a border: its top and bottom margins are apart.
fn edged(style: &Style, padding: Edges) -> bool {
    padding.top > 0.0 || padding.bottom > 0.0 || style.border.top > 0.0 || style.border.bottom > 0.0
}

/// Styles that keep a block box's top and bottom margins apart: vertical padding or border, or a height or
/// minimum height above zero (`height` is the used border-box height, when definite).
fn blocks_collapse_through(
    style: &Style,
    padding: Edges,
    height: Option<f64>,
    cb_height: Option<f64>,
) -> bool {
    edged(style, padding)
        || height.is_some_and(|height| height > 0.0)
        || style
            .min_height
            .resolve(style.min_height.minimum_reference(cb_height))
            .is_some_and(|minimum| minimum > 0.0)
        // A `stretch` minimum in a containing block of definite height is one too (Edge 158, WPT css-sizing
        // `stretch/block-height-009`: an empty `min-height: stretch; margin-bottom: 50px` block in a 100 high one
        // keeps its bottom margin below it).
        || style.min_height == Length::Stretch && cb_height.is_some_and(|cb| cb > 0.0)
}

fn axis(exact: Option<f64>, limit: Option<f64>, extra: f64) -> MeasureAxis {
    match (exact, limit) {
        (Some(exact), _) => MeasureAxis::new(MeasureMode::Exactly, (exact - extra).max(0.0)),
        (None, Some(limit)) => MeasureAxis::new(MeasureMode::AtMost, (limit - extra).max(0.0)),
        (None, None) => MeasureAxis::new(MeasureMode::Undefined, 0.0),
    }
}

fn constrain(value: f64, axis: MeasureAxis) -> f64 {
    match axis.mode {
        MeasureMode::Exactly => axis.size,
        MeasureMode::AtMost => f64::min(value, axis.size),
        MeasureMode::Undefined | MeasureMode::MinContent => value,
    }
}

/// A measure request as cache-key bits: both mode tags in one byte, and both sizes (0 and -0 alike).
fn measure_key(request: MeasureRequest) -> (u8, [u64; 2]) {
    let tag = |mode: MeasureMode| match mode {
        MeasureMode::Undefined => 0u8,
        MeasureMode::Exactly => 1,
        MeasureMode::AtMost => 2,
        MeasureMode::MinContent => 3,
    };
    let bits = |size: f64| if size == 0.0 { 0 } else { size.to_bits() };
    (
        tag(request.width.mode) | (tag(request.height.mode) << 2),
        [bits(request.width.size), bits(request.height.size)],
    )
}

fn dimension(length: Length, reference: Option<f64>, extra: f64, style: &Style) -> Option<f64> {
    let value = length.resolve(reference)?;
    let content_box = if style.box_sizing == BoxSizing::ContentBox {
        extra
    } else {
        0.0
    };
    Some(f64::max(extra, value + content_box))
}

/// `value` within keyword limits (a maximum, then a minimum that wins over it).
fn within(value: f64, (low, high): (Option<f64>, Option<f64>)) -> f64 {
    let value = high.map_or(value, |high| value.min(high));
    low.map_or(value, |low| value.max(low))
}

/// A size of the box reads the room its containing block leaves (`fit-content`, `stretch`): its layout depends on it.
fn reads_room(style: &Style, row: bool) -> bool {
    let reads = |length: Length| matches!(length, Length::FitContent | Length::Stretch | Length::CalcSize { .. });
    if row {
        reads(style.width) || reads(style.min_width) || reads(style.max_width)
    } else {
        stretches(style.height) || stretches(style.min_height) || stretches(style.max_height)
    }
}

/// `stretch`, or a `calc-size()` of it.
fn stretches(length: Length) -> bool {
    matches!(length, Length::Stretch | Length::CalcSize { basis: SizeBasis::Stretch, .. })
}

/// What a `calc-size()` makes of the border-box size its basis gives a box (`size` itself for any other length): its
/// `size` is the content box's, or the border box's under `box-sizing: border-box`.
fn calculated(length: Length, size: f64, reference: Option<f64>, extra: f64, style: &Style) -> f64 {
    if !matches!(length, Length::CalcSize { .. }) {
        return size;
    }
    let inner = if style.box_sizing == BoxSizing::ContentBox { extra } else { 0.0 };
    (length.calculated((size - inner).max(0.0), reference) + inner).max(extra)
}

fn clamp_dimension(
    value: f64,
    style: &Style,
    row: bool,
    reference: Option<f64>,
    extra: f64,
) -> f64 {
    // A table cell's, row's or row group's min-height and max-height do nothing (CSS 2.1 §17.5.3 leaves them
    // undefined; Chromium ignores them).
    if !row
        && matches!(
            style.display,
            Display::TableCell
                | Display::TableRow
                | Display::TableRowGroup
                | Display::TableHeaderGroup
                | Display::TableFooterGroup
        )
    {
        return value.max(extra);
    }
    // A `stretch` minimum or maximum height (CSS Sizing 3 §3.2): the containing block's definite height less the box's
    // margins (and an absolute box's insets), none with an indefinite one.
    let limit = |length: Length| {
        if !row && length == Length::Stretch {
            let insets = if style.position.out_of_flow() {
                style.inset.resolve_insets(reference).vertical()
            } else {
                0.0
            };
            let margins = style.margin.resolve(None).vertical();
            return reference.map(|cb| (cb - insets - margins).max(extra));
        }
        dimension(length, reference, extra, style)
    };
    let least = if row { style.min_width } else { style.min_height };
    let minimum = match least {
        Length::Calc { .. } | Length::Bounded { .. } => dimension(least, least.minimum_reference(reference), extra, style),
        _ => limit(least),
    }
    .unwrap_or(extra);
    let maximum = limit(if row {
        style.max_width
    } else {
        style.max_height
    })
    .unwrap_or(INFINITY);
    f64::max(minimum, f64::min(value, maximum))
}

/// `size` (a width when `from_width`, else a height) through the aspect `ratio` to the other axis, in the box's
/// `sizing` (`from_extra` and `to_extra` its borders and padding on each axis). The result is in Chromium's layout
/// unit, truncated as `LayoutUnit::MulDiv` truncates (Edge 158: a 100 wide box with a 3 / 2 ratio is 66.65625 high).
fn transfer(
    size: f64,
    from_extra: f64,
    to_extra: f64,
    ratio: f64,
    from_width: bool,
    sizing: BoxSizing,
) -> f64 {
    let content_box = sizing == BoxSizing::ContentBox;
    let input = if content_box {
        (size - from_extra).max(0.0)
    } else {
        size
    };
    let output = if from_width {
        input / ratio
    } else {
        input * ratio
    };
    let output = if output.is_finite() {
        crate::flex::of_units((crate::flex::in_units(output) + 1e-6).trunc())
    } else {
        output
    };
    f64::max(to_extra, output + if content_box { to_extra } else { 0.0 })
}

/// Bounds on a size, as border-box lengths.
#[derive(Clone, Copy, Debug)]
struct Limits {
    minimum: f64,
    maximum: f64,
}

impl Limits {
    fn clamp(self, value: f64) -> f64 {
        f64::max(self.minimum, f64::min(value, self.maximum))
    }
}

/// CSS Sizing 4 §5.2.1, transferred minimum and maximum sizes: with a preferred aspect ratio and an indefinite size
/// in the other axis, the other axis's minimum and maximum, converted through the ratio, bound a size in axis `row`.
/// Chromium applies them before the box's own limits, so those win.
fn transferred_limits(
    style: &Style,
    row: bool,
    ratio: f64,
    other_reference: Option<f64>,
    other_extra: f64,
    extra: f64,
) -> Limits {
    // (A `stretch` height limit is of the containing block's height, less its margins, as `definite_height` has it; an
    // absolute box's room is less its insets too, not known here.)
    let filled = |length: Length| {
        let height = row && length == Length::Stretch && !style.position.out_of_flow();
        other_reference.filter(|_| height).map(|cb| (cb - style.margin.resolve(None).vertical()).max(other_extra))
    };
    let convert = |length: Length| {
        filled(length)
            .or_else(|| dimension(length, other_reference, other_extra, style))
            .map(|other| transfer(other, other_extra, extra, ratio, !row, style.ratio_box()))
    };
    let (minimum, maximum) = if row {
        (style.min_height, style.max_height)
    } else {
        (style.min_width, style.max_width)
    };
    Limits {
        minimum: convert(minimum).unwrap_or(f64::NEG_INFINITY),
        maximum: convert(maximum).unwrap_or(INFINITY),
    }
}

fn is_row(style: &Style) -> bool {
    matches!(
        style.direction,
        FlexDirection::Row | FlexDirection::RowReverse
    )
}

fn is_reverse(style: &Style) -> bool {
    matches!(
        style.direction,
        FlexDirection::RowReverse | FlexDirection::ColumnReverse
    )
}

/// Of a horizontal and a vertical value, the one along a flex container's main axis (the horizontal one in a row).
fn main_axis<T>(row: bool, horizontal: T, vertical: T) -> T {
    if row { horizontal } else { vertical }
}

/// Of a horizontal and a vertical value, the one along a flex container's cross axis (the vertical one in a row).
fn cross_axis<T>(row: bool, horizontal: T, vertical: T) -> T {
    if row { vertical } else { horizontal }
}

fn main_of(record: &BoxRecord, row: bool) -> f64 {
    if row { record.width } else { record.height }
}

fn cross_of(record: &BoxRecord, row: bool) -> f64 {
    if row { record.height } else { record.width }
}

fn sum(edges: Edges, row: bool) -> f64 {
    if row {
        edges.horizontal()
    } else {
        edges.vertical()
    }
}

fn extra_of(style: &Style, row: bool, cb_width: Option<f64>) -> f64 {
    sum(style.padding.resolve(cb_width), row) + sum(style.border, row)
}

fn alignment(parent: &Style, child: &Style) -> Align {
    if child.align_self == Align::Auto {
        parent.align_items
    } else {
        child.align_self
    }
}

/// `safe` on the alignment [`alignment`] gives: the item's own `align-self`, or its parent's `align-items`.
fn safely_aligned(parent: &Style, child: &Style) -> bool {
    if child.align_self == Align::Auto {
        parent.align_items_safe
    } else {
        child.align_self_safe
    }
}

fn start_edge(edges: Edges, row: bool, reverse: bool) -> f64 {
    match (row, reverse) {
        (true, false) => edges.left,
        (true, true) => edges.right,
        (false, false) => edges.top,
        (false, true) => edges.bottom,
    }
}

fn end_edge(edges: Edges, row: bool, reverse: bool) -> f64 {
    start_edge(edges, row, !reverse)
}

fn set_end(edges: Edges, row: bool, reverse: bool, value: f64) -> Edges {
    match (row, reverse) {
        (true, false) => Edges {
            right: value,
            ..edges
        },
        (true, true) => Edges {
            left: value,
            ..edges
        },
        (false, false) => Edges {
            bottom: value,
            ..edges
        },
        (false, true) => Edges {
            top: value,
            ..edges
        },
    }
}

fn auto_count(edges: &EdgeLengths, row: bool) -> usize {
    let (start, end) = if row {
        (edges.left, edges.right)
    } else {
        (edges.top, edges.bottom)
    };
    usize::from(start.is_auto()) + usize::from(end.is_auto())
}

fn has_auto_margins(edges: &EdgeLengths, row: bool) -> bool {
    auto_count(edges, row) > 0
}

/// `used` with each automatic margin on the main axis (`row`) the next share of `diffuser`, its main-start side first
/// (the right or bottom one when `reverse`).
fn diffused_margins(used: Edges, specified: &EdgeLengths, (row, reverse): (bool, bool), diffuser: &mut Diffuser) -> Edges {
    let mut margins = used;
    for start_side in if reverse { [false, true] } else { [true, false] } {
        let (auto, margin) = match (row, start_side) {
            (true, true) => (specified.left.is_auto(), &mut margins.left),
            (true, false) => (specified.right.is_auto(), &mut margins.right),
            (false, true) => (specified.top.is_auto(), &mut margins.top),
            (false, false) => (specified.bottom.is_auto(), &mut margins.bottom),
        };
        if auto {
            *margin = diffuser.next();
        }
    }
    margins
}

fn auto_margins(used: Edges, specified: &EdgeLengths, row: bool, value: f64) -> Edges {
    if row {
        Edges {
            left: if specified.left.is_auto() {
                value
            } else {
                used.left
            },
            right: if specified.right.is_auto() {
                value
            } else {
                used.right
            },
            ..used
        }
    } else {
        Edges {
            top: if specified.top.is_auto() {
                value
            } else {
                used.top
            },
            bottom: if specified.bottom.is_auto() {
                value
            } else {
                used.bottom
            },
            ..used
        }
    }
}

#[cfg(test)]
const _: () = assert!(std::mem::size_of::<BoxRecord>() == 128);

impl<T> Pool<T> {
    /// Bytes its chunks hold (a memory audit).
    fn heap_bytes(&self) -> usize {
        self.chunks
            .iter()
            .map(|chunk| chunk.capacity())
            .sum::<usize>()
            * std::mem::size_of::<T>()
            + self.chunks.capacity() * std::mem::size_of::<Vec<T>>()
    }
}

#[cfg(test)]
mod pool_trim_tests {
    use super::{Pool, CHUNK};

    #[test]
    fn an_era_that_grew_gives_its_chunks_back_and_keeps_what_it_holds() {
        let mut pool: Pool<u64> = Pool::default();
        for i in 0..5 * CHUNK as u64 {
            pool.push(i).unwrap();
        }
        assert_eq!(pool.chunks.len(), 5);
        // A new era that holds a chunk and a half: room for two chunks' worth kept, the other three given back.
        pool.clear();
        for i in 0..(3 * CHUNK / 2) as u64 {
            pool.push(i).unwrap();
        }
        pool.trim(2 * CHUNK);
        assert_eq!(pool.chunks.len(), 2);
        assert_eq!(pool.room, 2 * CHUNK);
        assert_eq!(pool[CHUNK + 7], CHUNK as u64 + 7);
        // Never below what it holds, and it grows again as before.
        pool.trim(1);
        assert_eq!(pool.chunks.len(), 2);
        for i in 0..CHUNK as u64 {
            pool.push(i).unwrap();
        }
        assert_eq!(pool.chunks.len(), 3);
        assert_eq!(pool[2 * CHUNK + 1], (CHUNK / 2 + 1) as u64);
        // Down to one whole chunk: its room is a chunk.
        pool.clear();
        pool.trim(10);
        assert_eq!(pool.chunks.len(), 1);
        assert_eq!(pool.room, CHUNK);
    }
}

impl Workspace {
    /// The layout cache's entries (`compute`, `lookup_layout`): what a lot that must not change the cache counts.
    #[cfg(test)]
    pub(crate) fn layout_entry_count(&self) -> usize {
        self.layout_entries.len()
    }

    /// Bytes each of its stores holds (a memory audit).
    pub(crate) fn heap_report(&self) -> Vec<(&'static str, usize)> {
        fn vec<T>(vec: &Vec<T>) -> usize {
            vec.capacity() * std::mem::size_of::<T>()
        }
        vec![
            ("records", self.records.heap_bytes()),
            (
                "  records used",
                self.records.len() * std::mem::size_of::<BoxRecord>(),
            ),
            (
                "  layout entries used",
                self.layout_entries.len() * std::mem::size_of::<LayoutEntry>(),
            ),
            (
                "  variants used",
                self.variants.len() * std::mem::size_of::<VariantRecord>(),
            ),
            (
                "  measures used",
                self.measures.len() * std::mem::size_of::<MeasureEntry>(),
            ),
            ("record_children", vec(&self.record_children)),
            ("sources", vec(&self.sources)),
            ("variants", vec(&self.variants)),
            ("layout_entries", self.layout_entries.heap_bytes()),
            ("intrinsic_entries", self.intrinsic_entries.heap_bytes()),
            ("collapses", self.collapses.heap_bytes()),
            ("last_baselines", self.last_baselines.heap_bytes()),
            ("line_rooms", vec(&self.line_rooms)),
            ("held_layouts", vec(&self.held_layouts)),
            ("patches", self.patches.heap_bytes()),
            ("measures", vec(&self.measures) + vec(&self.spare_measures)),
            // The painter's tables of columns and floats, this era's and the one before's (the pre-audit of the nested
            // spanners, S3).
            (
                "painter tables",
                vec(&self.float_lines)
                    + vec(&self.float_rooms)
                    + vec(&self.column_lines)
                    + vec(&self.column_shifts)
                    + vec(&self.column_runs)
                    + vec(&self.column_rows)
                    + vec(&self.row_boxes)
                    + vec(&self.inline_blocks)
                    + vec(&self.box_fragments)
                    + vec(&self.fragment_runs),
            ),
            (
                "painter tables, committed era",
                vec(&self.committed.float_lines)
                    + vec(&self.committed.float_rooms)
                    + vec(&self.committed.column_lines)
                    + vec(&self.committed.column_shifts)
                    + vec(&self.committed.column_runs)
                    + vec(&self.committed.column_rows)
                    + vec(&self.committed.row_boxes)
                    + vec(&self.committed.inline_blocks)
                    + vec(&self.committed.box_fragments)
                    + vec(&self.committed.fragment_runs),
            ),
            (
                "scratch",
                vec(&self.items)
                    + vec(&self.lines)
                    + vec(&self.line_items)
                    + vec(&self.flow)
                    + vec(&self.children)
                    + vec(&self.results)
                    + vec(&self.statics)
                    + vec(&self.bands)
                    + vec(&self.band_nodes)
                    + vec(&self.band_outers)
                    + vec(&self.unfrozen)
                    + vec(&self.computed_stamp)
                    + vec(&self.computed),
            ),
            (
                "inline",
                vec(&self.inline_entries)
                    + vec(&self.inline_extents)
                    + vec(&self.inline_rects)
                    + vec(&self.inline_slot),
            ),
        ]
    }
}

/// The sizes of the workspace's per-node entries (a memory audit, see `retained::tests::print_per_node_sizes`).
#[cfg(test)]
pub(crate) fn print_sizes() {
    use std::mem::size_of;
    println!(
        "BoxRecord {} LayoutEntry {} IntrinsicEntry {} SourceSlots {} Heads {} MeasureEntry {} VariantRecord {} Collapse {}",
        size_of::<BoxRecord>(),
        size_of::<LayoutEntry>(),
        size_of::<IntrinsicEntry>(),
        size_of::<SourceSlots>(),
        size_of::<Heads>(),
        size_of::<MeasureEntry>(),
        size_of::<VariantRecord>(),
        size_of::<Collapse>()
    );
}

#[cfg(test)]
mod helper_tests {
    use super::{HORIZONTAL_BAR, THROUGH, VERTICAL_BAR, greedy_lines, narrowest_room, swapped_bars};

    #[test]
    fn swapped_bars_trades_the_scrollbars_axes_and_keeps_the_other_flags() {
        assert_eq!(swapped_bars(0), 0);
        assert_eq!(swapped_bars(VERTICAL_BAR | THROUGH), HORIZONTAL_BAR | THROUGH);
        assert_eq!(swapped_bars(HORIZONTAL_BAR), VERTICAL_BAR);
        assert_eq!(swapped_bars(VERTICAL_BAR | HORIZONTAL_BAR), VERTICAL_BAR | HORIZONTAL_BAR);
    }

    #[test]
    fn narrowest_room_is_the_least_room_a_scan_finds() {
        // Items of 64ths with a gap after each, as running sums.
        let cases: [(&[i64], i64); 4] = [
            (&[64, 128, 192, 256], 0),
            (&[70, 150, 300, 310, 400], 10),
            (&[5, 900, 905, 1000], 0),
            (&[33, 66, 99, 132, 165, 198, 231], 3),
        ];
        for (sums, gap) in cases {
            let high = sums[sums.len() - 1];
            for least in 1..=sums.len() {
                let scanned = (0..=high).find(|&room| greedy_lines(sums, gap, room) <= least).unwrap_or(high);
                assert_eq!(narrowest_room(sums, gap, least, high), scanned, "{sums:?}, gap {gap}, {least} lines");
            }
        }
    }
}
