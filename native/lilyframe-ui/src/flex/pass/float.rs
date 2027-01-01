//! Floats (CSS 2.1 §9.5) in block formatting contexts.
//!
//! A block container that is not a formatting context of its own lays its floats out in its parent's: the parent
//! hands it the context ([`FloatSpace`]: where the context's floats start in `Workspace::exclusions`, and where the
//! child's border box is in the context) just before laying it out, and the floats it places stay in the list for the
//! boxes after it. A formatting context's root (the layout root, a float, a flow root, a scroll container, a flex,
//! grid or table item, an absolute box…) starts a context of its own, drops its floats when it is done, and is as
//! tall as they are.
//!
//! - A float is laid out at its shrink-to-fit width, then placed as high as it may (not above the place it comes in
//!   the flow, nor above an earlier float) and as far to its side as the floats already there leave room for; where
//!   it does not fit beside them, it goes down to where one of them ends, until it fits or none is beside it.
//! - Line boxes beside floats are shortened ([`crate::inline::Shape`]); the boxes that avoid floats (formatting
//!   context roots, measured content, tables) are laid out beside them, an auto width narrowed to the room.
//! - `clear` puts a box's border box (a float's margin box) below the floats of the side(s) it names.
//!
//! The context's coordinates are its root's border box. A child's place in the context is known only once it is
//! laid out (its top margin may collapse with its children's), so a child laid out with floats around is laid out
//! again when it lands somewhere else than it was told.

use super::*;
use crate::flex::{Clear, Float};
use crate::inline::Steps;

/// Pieces of the context closer than this are the same place.
const EPSILON: f64 = 1e-9;

/// How many times the lines of one run are broken again to anchor a float after the floats before it (`block`).
pub(super) const ANCHOR_REFRESHES: u32 = 8;

/// In a run's float anchors, a float inside an inline box: this bit or-ed with its node (a container's child has its
/// index there instead).
pub(super) const NESTED_FLOAT: u32 = 1 << 31;

/// A float's margin box in its block formatting context.
#[derive(Clone, Copy, Debug)]
pub(super) struct Exclusion {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    /// A right float (else a left one).
    pub right_side: bool,
    /// An `initial-letter`: the next one, the floats of its side and the boxes that avoid floats go below it, and nothing
    /// clears it (Chromium 152).
    pub letter: bool,
    /// The top of the line a float of a run went on beside content before it there, NaN for other floats.
    /// Chromium places such a float while it breaks that line, whose place is already chosen: the line stays there
    /// even where its content does not fit beside the float (Edge 158, WPT CSS2 `float-nowrap-7`: a nowrap line
    /// overflows the float at its top instead of going below it).
    pub pinned: f64,
    /// Its `shape-outside` in `Workspace::shapes`, [`NO_SHAPE`] for none: what the lines beside it keep to.
    pub shape: u32,
}

/// How many floats a [`Block`] tells of.
const BLOCK: usize = 64;

/// What is known of [`BLOCK`] floats that follow each other, without looking at each.
#[derive(Clone, Copy, Debug)]
struct Block {
    /// Their highest `top` and `bottom` (a float may end above its top), and the least of each.
    top: f64,
    bottom: f64,
    least: [f64; 2],
    /// The highest `bottom` on the left and on the right side, letters left out.
    ends: [f64; 2],
    /// The least and the most of what is `pinned`.
    pinned: [f64; 2],
    letters: bool,
    /// Of those of some width: the least and the most `right` of the left ones and `left` of the right ones, and the least
    /// `bottom`.
    lefts: [f64; 2],
    rights: [f64; 2],
    ending: f64,
    /// One of them has a shape or ends above its top.
    odd: bool,
}

impl Block {
    fn of(floats: &[Exclusion]) -> Block {
        let (least, most) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut block = Block {
            top: most,
            bottom: most,
            least: [least; 2],
            ends: [most; 2],
            pinned: [least, most],
            letters: false,
            lefts: [least, most],
            rights: [least, most],
            ending: least,
            odd: false,
        };
        let wider = |[least, most]: [f64; 2], one: f64| [least.min(one), most.max(one)];
        for float in floats {
            block.least = [block.least[0].min(float.top), block.least[1].min(float.bottom)];
            block.odd |= float.shape != NO_SHAPE || float.bottom < float.top;
            if float.right > float.left {
                block.ending = block.ending.min(float.bottom);
                if float.right_side {
                    block.rights = wider(block.rights, float.left);
                } else {
                    block.lefts = wider(block.lefts, float.right);
                }
            }
            block.top = block.top.max(float.top);
            block.bottom = block.bottom.max(float.bottom);
            block.letters |= float.letter;
            if !float.letter {
                let end = &mut block.ends[usize::from(float.right_side)];
                *end = end.max(float.bottom);
            }
            // (NaN is neither the least nor the most.)
            block.pinned = wider(block.pinned, float.pinned);
        }
        block
    }
}

/// The floats of the block formatting contexts being laid out, nested ones above. Each line and each float asks which are
/// beside it: a page of 40,000 floats would look at each of them 40,000 times over, so the full blocks of them say at once
/// that none of theirs is.
#[derive(Default, Debug)]
pub(super) struct Exclusions {
    all: Vec<Exclusion>,
    /// Those of the full blocks but the one the last float is in, which may still change (`last_mut`).
    blocks: Vec<Block>,
}

impl Exclusions {
    pub(super) fn push(&mut self, float: Exclusion) -> Result<(), PassError> {
        let len = self.all.len();
        if len > 0 && len.is_multiple_of(BLOCK) && self.blocks.len() < len / BLOCK {
            let block = Block::of(&self.all[len - BLOCK..]);
            push(&mut self.blocks, block)?;
        }
        push(&mut self.all, float)
    }

    pub(super) fn last_mut(&mut self) -> Option<&mut Exclusion> {
        self.all.last_mut()
    }

    pub(super) fn truncate(&mut self, count: usize) {
        self.all.truncate(count);
        self.blocks.truncate(self.all.len().saturating_sub(1) / BLOCK);
    }

    pub(super) fn clear(&mut self) {
        self.truncate(0);
    }

    /// Those of a context, whose floats start at `base`.
    pub(super) fn from(&self, base: usize) -> Floats<'_> {
        Floats { all: &self.all, blocks: &self.blocks, base: base.min(self.all.len()) }
    }
}

impl std::ops::Deref for Exclusions {
    type Target = [Exclusion];
    fn deref(&self) -> &[Exclusion] {
        &self.all
    }
}

/// A context's floats.
#[derive(Clone, Copy, Debug)]
pub(super) struct Floats<'a> {
    all: &'a [Exclusion],
    blocks: &'a [Block],
    base: usize,
}

impl<'a> Floats<'a> {
    fn of(all: &'a [Exclusion]) -> Floats<'a> {
        Floats { all, blocks: &[], base: 0 }
    }

    pub(super) fn len(self) -> usize {
        self.all.len() - self.base
    }

    /// The context's floats in order, but those of the blocks `holds` says no of.
    fn those(self, holds: impl Fn(&Block) -> bool) -> impl Iterator<Item = &'a Exclusion> {
        let first = self.base.next_multiple_of(BLOCK).min(self.all.len());
        let blocks = first / BLOCK..self.blocks.len().max(first / BLOCK);
        let rest = first.max(blocks.end * BLOCK).min(self.all.len());
        let (all, of) = (self.all, self.blocks);
        all[self.base..first]
            .iter()
            .chain(blocks.filter(move |&at| holds(&of[at])).flat_map(move |at| &all[at * BLOCK..][..BLOCK]))
            .chain(&all[rest..])
    }

    /// Whether each ends above `top`, no letter among them.
    pub(super) fn ended(self, top: f64) -> bool {
        let over = |bottom: f64| !(bottom <= top);
        !self.those(|block| over(block.bottom) || block.letters).any(|float| over(float.bottom) || float.letter)
    }

    /// The most of what `one` gives of each and `block` of a block; None when all are nothing (minus infinity).
    fn most(self, block: impl Fn(&Block) -> f64, one: impl Fn(&Exclusion) -> f64) -> Option<f64> {
        let known = std::cell::Cell::new(f64::NEG_INFINITY);
        let most = self
            .those(|of| {
                known.set(known.get().max(block(of)));
                false
            })
            .fold(f64::NEG_INFINITY, |most, float| most.max(one(float)));
        Some(most.max(known.get())).filter(|&most| most > f64::NEG_INFINITY)
    }
}

/// Among them, a block in an inline box that is laid out among the container's floats: this bit or-ed with its node.
pub(super) const LINE_BLOCK: u32 = 1 << 30;

/// The node of the block a run's float anchor is, if it is one.
pub(super) fn line_block(member: u32) -> Option<u32> {
    (member & (NESTED_FLOAT | LINE_BLOCK) == LINE_BLOCK).then_some(member & !LINE_BLOCK)
}

/// How the blocks in the inline boxes of a run are laid out: on their own, their heights known before the lines are, or, where
/// floats are beside or in them (`around`, `None` until the run's first layout says), in the flow of the run's container, each
/// at its line's place. Where the run's start in `Workspace::line_blocks`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RunFlow {
    pub base: usize,
    pub around: Option<bool>,
}

/// [`Exclusion::shape`] of a float without one.
pub(super) const NO_SHAPE: u32 = u32::MAX;

/// The block formatting context of the box being laid out: where its floats start in `Workspace::exclusions`, and
/// where the box's border box is in it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct FloatSpace {
    pub base: usize,
    pub x: f64,
    pub y: f64,
}

/// What adjoins a block's top margin above it, for the blocks in it whose top margins adjoin its own (CSS 2.1
/// §8.3.1): whether one of them needs clearance depends on where its border edge would be with all those margins
/// collapsed, which only the box that holds the first of them knows (Chromium 158 `block_layout_algorithm.cc`: the
/// margin strut and the BFC offset estimate a child's constraint space carries).
#[derive(Clone, Copy, Debug)]
pub(super) struct Above {
    /// Where the margins start, in the context.
    pub edge: f64,
    /// The margins that adjoin, the block's own top margin with them.
    pub margins: MarginSet,
    /// Where the floats placed among those margins start in `Workspace::exclusions`.
    pub floats: usize,
}

/// The floats a band of a context's height overlaps: the room they leave of `left..right`, and the highest of their
/// bottoms (where the room changes), `None` when no float overlaps the band. With `shapes`, the room of a line, which
/// comes up to a float's shape: it may change at every height beside one.
fn opening(
    exclusions: Floats<'_>,
    shapes: Option<&super::shape::Shapes>,
    top: f64,
    height: f64,
    left: f64,
    right: f64,
) -> (f64, f64, Option<f64>) {
    // Whether a float with this bottom has ended above the band, and one with this top starts below it (see below).
    let ended = |bottom: f64| bottom <= top + EPSILON;
    let after = |start: f64| start >= top + height - EPSILON && start > top + EPSILON;
    let whole = std::cell::Cell::new((f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY));
    let those = exclusions.those(|block| {
        if ended(block.bottom) || after(block.least[0]) {
            return false;
        }
        // All beside the band, and in its span.
        if block.odd || ended(block.least[1]) || after(block.top) || block.lefts[0] <= left || block.rights[1] >= right {
            return true;
        }
        let (from, to, next) = whole.get();
        whole.set((from.max(block.lefts[1]), to.min(block.rights[0]), next.min(block.ending)));
        false
    });
    let (mut from, mut to, mut next) = (left, right, None::<f64>);
    for exclusion in those {
        // (One of no width takes no room: Chromium 152, WPT CSS2 `float-avoider-next-to-float-with-empty-margin-box`.)
        if exclusion.right <= exclusion.left {
            continue;
        }
        // A float of no height narrows a band it is inside (Edge 158, WPT CSS2 `floats-zero-height-wrap-002`: a line
        // 20 to 40 high beside a zero-height float at 30), not one it ends or starts.
        if exclusion.bottom < exclusion.top || ended(exclusion.bottom) || after(exclusion.top) {
            continue;
        }
        // A float outside the band's span takes nothing of it, and lowers nothing (CSS 2.1 §9.5.1 rules 3 and 7: a
        // float wider than its containing block stays where no float narrows its room).
        if if exclusion.right_side { exclusion.left >= right } else { exclusion.right <= left } {
            continue;
        }
        let (mut starts, mut ends, mut below) = (exclusion.left, exclusion.right, exclusion.bottom);
        if let Some(shapes) = shapes
            && exclusion.shape != NO_SHAPE
        {
            // The line is tried a pixel lower beside a shape, as Blink does (152, `inline_layout_algorithm.cc`), and at
            // no more than two thousand places of one: a float may be a million pixels high.
            let step = ((exclusion.bottom - exclusion.top) / 2048.0).max(1.0);
            below = below.min(top + step);
            next = Some(next.map_or(below, |next: f64| next.min(below)));
            let Some((first, last)) =
                shapes.reach(exclusion.shape, top - exclusion.top, top + height - exclusion.top)
            else {
                // (Above or below the shape, the lines have as much room as beside it: see below.)
                if !exclusion.right_side {
                    to = to.max(exclusion.right);
                }
                continue;
            };
            // What of it is in the float's margin box (CSS Shapes 1 §3: it gives the lines more room, never less).
            let inside = |x: f64| (exclusion.left + x).max(exclusion.left).min(exclusion.right);
            (starts, ends) = (inside(first), inside(last));
        }
        if exclusion.right_side {
            to = to.min(starts);
        } else {
            from = from.max(ends);
            // (A float wider than its container leaves an opening of no width at its margin box's end: its shape gives
            // the lines the room up to there; Chromium 152, WPT css-shapes `shape-outside-content-box-with-margin`.)
            if ends < exclusion.right {
                to = to.max(exclusion.right);
            }
        }
        next = Some(next.map_or(below, |next: f64| next.min(below)));
    }
    let (starts, ends, below) = whole.get();
    if below < f64::INFINITY {
        next = Some(next.map_or(below, |next: f64| next.min(below)));
    }
    (from.max(starts), to.min(ends), next)
}

/// The rooms a run's lines got beside floats (`FloatLines`): its container's record's children (its layout
/// identity, [`NONE`] until the record is made), the run's first child, and its rooms in `Workspace::float_rooms`. And
/// which of its lines, from 1, ends with a line clamp's ellipsis (0: none), beside floats or not.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FloatLines {
    pub children: u32,
    pub first: u32,
    pub start: u32,
    pub count: u32,
    pub clamped: u32,
}

/// One answer of a [`crate::inline::Shape`]: the room's left and width, and where it changes (NaN for never).
pub(crate) type Room = [f64; 3];

/// A shape that keeps its answers, in the order the line breaker asks.
pub(super) struct RecordingShape<'a> {
    pub inner: FloatShape<'a>,
    pub rooms: std::cell::RefCell<&'a mut Vec<Room>>,
    pub failed: std::cell::Cell<bool>,
}

impl crate::inline::Shape for RecordingShape<'_> {
    fn room(&self, top: f64, height: f64) -> (f64, f64, Option<f64>) {
        let answer = crate::inline::Shape::room(&self.inner, top, height);
        let mut rooms = self.rooms.borrow_mut();
        if rooms.try_reserve(1).is_err() {
            self.failed.set(true);
        } else {
            rooms.push([answer.0, answer.1, answer.2.unwrap_or(f64::NAN)]);
        }
        answer
    }

    fn clearance(&self, top: f64, clear: Clear, from: bool) -> f64 {
        let answer = crate::inline::Shape::clearance(&self.inner, top, clear, from);
        let mut rooms = self.rooms.borrow_mut();
        if rooms.try_reserve(1).is_err() {
            self.failed.set(true);
        } else {
            // A clearance among the rooms: no left, no width.
            rooms.push([f64::NAN, f64::NAN, answer]);
        }
        answer
    }

    fn steps(&self, top: f64, height: f64) -> Option<Steps> {
        let answer = crate::inline::Shape::steps(&self.inner, top, height);
        let mut rooms = self.rooms.borrow_mut();
        if rooms.try_reserve(1).is_err() {
            self.failed.set(true);
        } else {
            rooms.push(answer.map_or([f64::NAN; 3], |steps| [steps.beside, steps.under, steps.end]));
        }
        answer
    }
}

/// The floats either clears.
fn union(first: Clear, second: Clear) -> Clear {
    match (first, second) {
        (Clear::None, other) | (other, Clear::None) => other,
        (Clear::Left, Clear::Left) => Clear::Left,
        (Clear::Right, Clear::Right) => Clear::Right,
        _ => Clear::Both,
    }
}

/// A run's rooms given back in the order they were asked (the painter breaks the same lines as the layout did);
/// past them, the whole width.
pub(crate) struct ReplayShape<'a> {
    pub rooms: &'a [Room],
    pub width: f64,
    pub next: std::cell::Cell<usize>,
}

impl crate::inline::Shape for ReplayShape<'_> {
    fn room(&self, _top: f64, _height: f64) -> (f64, f64, Option<f64>) {
        let index = self.next.get();
        self.next.set(index + 1);
        match self.rooms.get(index) {
            Some(&[left, width, below]) if !left.is_nan() => {
                (left, width, (!below.is_nan()).then_some(below))
            }
            _ => (0.0, self.width, None),
        }
    }

    fn clearance(&self, top: f64, _clear: Clear, _from: bool) -> f64 {
        let index = self.next.get();
        match self.rooms.get(index) {
            Some(&[left, _, at]) if left.is_nan() => {
                self.next.set(index + 1);
                at
            }
            _ => top,
        }
    }

    fn steps(&self, _top: f64, _height: f64) -> Option<Steps> {
        let index = self.next.get();
        self.next.set(index + 1);
        let &[beside, under, end] = self.rooms.get(index).filter(|[beside, ..]| !beside.is_nan())?;
        Some(Steps { beside, end, under })
    }
}

/// The lines' room in a run beside a context's floats: the run's top and content box's left and width, in the
/// context.
pub(super) struct FloatShape<'a> {
    pub exclusions: Floats<'a>,
    pub shapes: &'a super::shape::Shapes,
    pub left: f64,
    pub top: f64,
    pub width: f64,
}

impl crate::inline::Shape for FloatShape<'_> {
    fn room(&self, top: f64, height: f64) -> (f64, f64, Option<f64>) {
        let at = self.top + top;
        let (from, to, next) = opening(
            self.exclusions,
            Some(self.shapes),
            at,
            height,
            self.left,
            self.left + self.width,
        );
        // The line a float went on beside its content does not go lower: no change below it to go to.
        let pinned = self
            .exclusions
            .those(|block| block.pinned[0] <= at + 2.0 * EPSILON && block.pinned[1] >= at - 2.0 * EPSILON)
            .any(|exclusion| (exclusion.pinned - at).abs() <= EPSILON);
        (
            from - self.left,
            (to - from).max(0.0),
            next.filter(|_| !pinned).map(|next| next - self.top),
        )
    }

    fn steps(&self, top: f64, height: f64) -> Option<Steps> {
        let (at, left, right) = (self.top + top, self.left, self.left + self.width);
        // (Those that end above are looked at once: a page may have thousands.)
        let near = |float: &&Exclusion| {
            float.bottom >= float.top && float.bottom > at + EPSILON && if float.right_side { float.left < right } else { float.right > left }
        };
        let floats: Vec<Exclusion> = self.exclusions.those(|block| block.bottom > at + EPSILON).filter(near).copied().collect();
        let near = || floats.iter();
        if near().any(|float| float.shape != NO_SHAPE) {
            return None;
        }
        let (from, to, next) = opening(Floats::of(&floats), None, at, height, left, right);
        let beside = (to - from).max(0.0);
        // Whether a float under a first line at `line` takes room of `from..to` above `end`: the room changes there.
        let lower = |line: f64, end: f64| {
            near().any(|float| {
                float.top > line + EPSILON
                    && float.top >= line + height - EPSILON
                    && float.top < end - EPSILON
                    && if float.right_side { float.left < to - EPSILON } else { float.right > from + EPSILON }
            })
        };
        if next.is_none() {
            return (!lower(at, f64::INFINITY)).then_some(Steps { beside, end: 0.0, under: beside });
        }
        let mut line = at;
        // (Floats as wide one under the other are one; more than a few are not looked at.)
        for _ in 0..16 {
            // The room changes where the floats that reach the furthest on a side have ended: those between them and that
            // side leave the lines nothing more.
            let ends = |right_side: bool| {
                near()
                    .filter(|float| {
                        float.right_side == right_side
                            && float.bottom > line + EPSILON
                            && float.top < line + height.max(EPSILON)
                            && if right_side { float.left <= to + EPSILON } else { float.right >= from - EPSILON }
                    })
                    .fold(f64::NEG_INFINITY, |end, float| end.max(float.bottom))
            };
            let (lefts, rights) = (ends(false), ends(true));
            let end = if lefts > line && rights > line { lefts.min(rights) } else { lefts.max(rights) };
            if !end.is_finite() || lower(line, end) {
                return None;
            }
            let (start, stop, next) = opening(Floats::of(&floats), None, end, height, left, right);
            if (start - from).abs() > EPSILON || (stop - to).abs() > EPSILON {
                let after = near().any(|float| float.top >= end + height - EPSILON && float.top > end + EPSILON);
                return (next.is_none() && !after).then(|| Steps { beside, end: end - at, under: (stop - start).max(0.0) });
            }
            line = end;
        }
        None
    }

    fn clearance(&self, top: f64, clear: Clear, from: bool) -> f64 {
        if clear == Clear::None {
            return top;
        }
        // The floats before the break: those after it start at its line's bottom or lower.
        let before = |highest: f64| highest < self.top + top || from && highest <= self.top + top;
        let known = std::cell::Cell::new(f64::NEG_INFINITY);
        let below = self
            .exclusions
            .those(|block| {
                let whole = before(block.top);
                if whole {
                    known.set(known.get().max(cleared(clear, block.ends)));
                }
                !whole
            })
            .filter(|exclusion| before(exclusion.top))
            .fold(f64::NEG_INFINITY, |below, exclusion| below.max(exclusion.clears(clear)));
        let below = below.max(known.get());
        top.max(below - self.top)
    }
}

/// The lowest of what `clear` names of the two sides' `ends`.
fn cleared(clear: Clear, [left, right]: [f64; 2]) -> f64 {
    match clear {
        Clear::None => f64::NEG_INFINITY,
        Clear::Left => left,
        Clear::Right => right,
        Clear::Both => left.max(right),
    }
}

impl Exclusion {
    /// Its bottom, when `clear` names its side; a letter's is no float's.
    fn clears(&self, clear: Clear) -> f64 {
        let named = !self.letter && matches!((clear, self.right_side), (Clear::Both, _) | (Clear::Left, false) | (Clear::Right, true));
        if named { self.bottom } else { f64::NEG_INFINITY }
    }
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// A float child of a block container (a flex or grid item's `float` does nothing).
    pub(super) fn floating(&self, node: u32) -> bool {
        let style = self.own_style(node);
        style.float != Float::None
            && !style.position.out_of_flow()
            && style.display != Display::None
    }

    /// A block-level box whose border box never overlaps floats: it is laid out beside them (CSS 2.1 §9.5).
    pub(super) fn avoids_floats(&self, node: u32) -> bool {
        let style = self.style(node);
        independent_context(&style)
            || matches!(style.display, Display::Flex | Display::Table)
            || self.is_measured(node)
            || self.multicol_of(node).is_some()
    }

    /// The current context's floats.
    pub(super) fn exclusions(&self) -> Floats<'_> {
        self.ws.exclusions.from(self.floats.base)
    }

    /// Whether the current context holds floats.
    pub(super) fn has_floats(&self) -> bool {
        self.ws.exclusions.len() > self.floats.base
    }

    /// The room the current context's floats leave of `left..right` over a band (context coordinates).
    pub(super) fn opening(
        &self,
        top: f64,
        height: f64,
        left: f64,
        right: f64,
    ) -> (f64, f64, Option<f64>) {
        opening(self.exclusions(), None, top, height, left, right)
    }

    /// Forget the floats from the `count`th of `Workspace::exclusions` on, and their shapes.
    pub(super) fn drop_floats(&mut self, count: usize) {
        if let Some(first) = self
            .ws
            .exclusions
            .get(count..)
            .and_then(|gone| gone.iter().map(|exclusion| exclusion.shape).find(|&shape| shape != NO_SHAPE))
        {
            self.ws.shapes.truncate(first as usize);
        }
        self.ws.exclusions.truncate(count);
    }

    /// The bottom of the current context's floats `clear` names, `None` without any.
    pub(super) fn clearance_line(&self, clear: Clear) -> Option<f64> {
        if clear == Clear::None {
            return None;
        }
        self.exclusions().most(|block| cleared(clear, block.ends), |exclusion| exclusion.clears(clear))
    }

    /// The bottom of the current context's initial letters, `None` without any; for a float (its side and top), of those of
    /// its side that start above it. (Chromium puts one that comes on the letter's own line before the letter; here it is
    /// after it, the line's text where it has it.)
    pub(super) fn letters_bottom(&self, float: Option<(bool, f64)>) -> Option<f64> {
        self.exclusions()
            .those(|block| block.letters)
            .filter(|exclusion| exclusion.letter && float.is_none_or(|(right_side, top)| right_side == exclusion.right_side && exclusion.top < top - EPSILON))
            .map(|exclusion| exclusion.bottom)
            .reduce(f64::max)
    }

    /// The lowest bottom of the current context's floats, `None` without any.
    pub(super) fn floats_bottom(&self) -> Option<f64> {
        self.exclusions().most(|block| block.bottom, |exclusion| exclusion.bottom)
    }

    /// Place a float's margin box (`width` × `height`) at `top` or lower, within `left..right` (context
    /// coordinates), and add it to the context: where its margin box goes. A negative margin can make the margin box
    /// narrower than nothing: it then fits wherever it comes, a right float ends that margin box (not a box of no
    /// width) at the room's end, and only the exclusion is never narrower than nothing (Chromium 158
    /// `floats_utils.cc`: `FindLayoutOpportunityForFloat` asks for the fragment's width plus its margins,
    /// `PositionFloat` takes that same sum from the opportunity's end, `CreateExclusionArea` clamps the area; WPT
    /// CSS2 `floats-150` to `-153`, `negative-margin-float-positioning`).
    fn place_float(
        &mut self,
        right_side: bool,
        (width, height): (f64, f64),
        top: f64,
        (left, right): (f64, f64),
        clear: Clear,
        letter: bool,
    ) -> Result<(f64, f64), PassError> {
        // Not above an earlier float's top (rule 5), nor above the floats it clears, nor beside a letter of its side. A
        // letter is no float: it is on its line, below the letters before it (CSS Inline 3 §7.8).
        let mut top = if letter {
            top
        } else {
            self.exclusions().most(|block| block.top, |exclusion| exclusion.top).map_or(top, |highest| top.max(highest))
        };
        for line in [self.clearance_line(clear), self.letters_bottom((!letter).then_some((right_side, top)))].into_iter().flatten() {
            top = top.max(line);
        }
        let x = loop {
            let (from, to, next) = self.opening(top, height, left, right);
            match next {
                Some(next) if to - from < width - EPSILON && next > top => top = next,
                _ => break if right_side { to - width } else { from },
            }
        };
        self.ws.exclusions.push(Exclusion {
            left: x,
            right: x + width.max(0.0),
            top,
            bottom: top + height,
            right_side,
            letter,
            pinned: f64::NAN,
            shape: NO_SHAPE,
        })?;
        Ok((x, top))
    }

    /// Give the float just placed its `shape-outside`.
    fn shape_float(
        &mut self,
        node: u32,
        style: &Style,
        (width, height): (f64, f64),
        margins: Edges,
        basis: f64,
    ) -> Result<(), PassError> {
        let source: &S = self.source;
        let Some(text) = source
            .grid_text(self.source_of(node))
            .and_then(|parts| parts.split('\0').nth(crate::retained::grid_part::SHAPE))
            .filter(|text| !text.is_empty())
        else {
            return Ok(());
        };
        let frame = self.frame;
        let (width, height) = if frame.is_vertical() { (height, width) } else { (width, height) };
        let boxes = super::shape::Boxes {
            width,
            height,
            margin: frame::physical_edges(margins, frame),
            border: frame::physical_edges(style.border, frame),
            padding: frame::physical_edges(style.padding.resolve(Some(basis)), frame),
        };
        let shape = self
            .ws
            .shapes
            .place(text, &boxes, basis, frame)
            .map_err(|()| allocation_failed())?;
        if let (Some(shape), Some(placed)) = (shape, self.ws.exclusions.last_mut()) {
            placed.shape = shape;
        }
        Ok(())
    }

    /// Lay out a float child of a block container whose content box starts at `content_left` (in the container) and
    /// is `inner_width` wide, the float coming at `top` in the flow (in the container): its placed record.
    pub(super) fn lay_out_float(
        &mut self,
        child: u32,
        depth: usize,
        sizes: (f64, Option<f64>),
        content_left: f64,
        top: f64,
    ) -> Result<u32, PassError> {
        self.lay_out_float_after(child, depth, sizes, content_left, top, (None, Clear::None))
    }

    /// Lay out an `initial-letter`, a float before `container`'s first line, as [`Self::lay_out_float`]: below the letters
    /// of the blocks before it and where the floats leave it room, indented as its line, the lines beside it as much more
    /// (CSS Inline 3 §7.4; Chromium 152, WPT css-inline `initial-letter-indentation`). Its record, and how much lower than
    /// `top` the line starts (`initial-letter-short-para-initial-letter-clears`).
    pub(super) fn lay_out_letter(
        &mut self,
        (container, child): (u32, u32),
        depth: usize,
        (inner_width, inner_height): (f64, Option<f64>),
        content_left: f64,
        top: f64,
    ) -> Result<(u32, [f64; 2]), PassError> {
        let style = self.style(child);
        let strut = self.measurer.as_deref().and_then(|measurer| measurer.strut(NodeId(self.source_of(container))));
        let line = strut.and_then(|strut| strut.metrics).map_or(0.0, |metrics| metrics.height);
        let raised = style.initial_letter.map_or(0.0, |letter| (f64::from(letter.size_64ths) / 64.0).ceil() - f64::from(letter.sink));
        let from = self.floats.y + top;
        let indent = strut.map_or(0.0, |strut| strut.indent.lines(inner_width)[0]);
        let left = if style.float == Float::Right { content_left } else { content_left + indent };
        let placed = self.lay_out_float(child, depth, ((inner_width - indent).max(0.0), inner_height), left, top)?;
        let mut below = 0.0;
        if let Some(exclusion) = self.ws.exclusions.last_mut() {
            below = exclusion.top - from;
            if exclusion.right_side {
                exclusion.left = (exclusion.left - indent).min(exclusion.right);
            } else {
                exclusion.right = (exclusion.right + indent).max(exclusion.left);
            }
        }
        // (No longer than Blink's lengths, which saturate: a page with a vast letter is laid out all the same.)
        Ok((placed, [below, (raised.max(0.0) * line).min(crate::flex::style::LAYOUT_UNIT_MAX)]))
    }

    /// Whether the blocks in the inline boxes of a run (its entries from `start`) are laid out among floats: some of the
    /// context's reach below `top` (in the container), or the run or one of those blocks holds some.
    #[inline(never)]
    pub(super) fn flows_around(&mut self, start: usize, (base, first, end): (usize, usize, usize), top: f64) -> bool {
        // (A clamp counts the lines of these blocks before they are where they go.)
        if self.clamp.is_some() || self.source.capacity() >= LINE_BLOCK as usize {
            return false;
        }
        let from = self.floats.y + top;
        self.exclusions().those(|block| block.bottom > from + EPSILON).any(|exclusion| exclusion.bottom > from + EPSILON)
            || (first..end).any(|index| self.floating(self.ws.children[base + index]))
            || (start..self.ws.inline_entries.len()).any(|at| self.flows_floats(at))
    }

    /// The block `node` in an inline box of `container`, its line at `line` (in the container) and its top margin `margin`: laid
    /// out in the context of the container's floats, in an anonymous block as wide as the line (Chromium's block-in-inline). The
    /// record of that block, and how much taller than `height` its line is.
    pub(super) fn lay_out_line_block(
        &mut self,
        (container, node): (u32, u32),
        depth: usize,
        (inner_width, inner_height): (f64, Option<f64>),
        content_left: f64,
        (line, height, mut margin): (f64, f64, f64),
    ) -> Result<(u32, f64), PassError> {
        let (space, floats, outer) = (self.floats, self.ws.exclusions.len(), self.wrapping);
        let wrapper = self.line_wrapper(container, node, outer.0)?;
        self.wrapping.0 += 1;
        let trims = self.line_trims.map(|trimmed| trimmed == node);
        // What is on a line spans no columns (as `prepare_run`).
        let span = self.span_width.take();
        let record = loop {
            let y = space.y + line + margin;
            self.shared = Some((wrapper, FloatSpace { base: space.base, x: space.x + content_left, y }, None));
            if trims != [false; 2] {
                let bit = |on: bool, bit: u8| if on { bit } else { 0 };
                self.trims = (wrapper, bit(trims[0], crate::flex::text_box::START) | bit(trims[1], crate::flex::text_box::END));
            }
            let width = Some(inner_width);
            let record = self.compute(wrapper, depth + 1, width, inner_height, width, None, width, None, true, false);
            self.shared = None;
            self.trims = (super::NONE, 0);
            let record = record?;
            let laid = self.ws.records[record as usize];
            let top = self.collapsed_margins(&laid, Edges::default()).top;
            // Clearance keeps its margin from the container's: once more from where it is then, but not at each level of blocks
            // laid out again.
            if (top - margin).abs() <= EPSILON || self.wrapping.1 {
                break record;
            }
            self.drop_floats(floats);
            self.wrapping.1 = true;
            margin = top;
        };
        self.span_width = span;
        self.wrapping = outer;
        let laid = self.ws.records[record as usize];
        let taller = laid.height + self.collapsed_margins(&laid, Edges::default()).vertical() - height;
        Ok((record, if taller.abs() <= EPSILON { 0.0 } else { taller }))
    }

    /// The anonymous block that holds the block `node` on its line, `level` others around it: a variant of its inline box, which
    /// the next such block uses again (its layout holds for one place among one set of floats).
    fn line_wrapper(&mut self, container: u32, node: u32, level: usize) -> Result<u32, PassError> {
        let around = self.style(container);
        let style = Style {
            display: Display::Block,
            anonymous: true,
            writing_mode: around.writing_mode,
            text_direction: around.text_direction,
            ..Style::DEFAULT
        };
        let source = self.source.parent(node).unwrap_or(node);
        let wrapper = VariantRecord { source, heads: Heads::EMPTY, style, frame: self.frame, run: (node, 1) };
        if let Some(&at) = self.ws.line_wrappers.get(level) {
            self.ws.variants[at as usize] = wrapper;
            return Ok(VARIANT | at);
        }
        let index = self.ws.variants.len();
        if index >= (VARIANT - 2) as usize {
            return Err(allocation_failed());
        }
        push(&mut self.ws.variants, wrapper)?;
        push(&mut self.ws.line_wrappers, index as u32)?;
        Ok(VARIANT | index as u32)
    }

    /// A float of a run at `run_top` (in the container), after content that ends at `anchor` (its line's top and
    /// bottom from the run's top, and how wide the line's content before the float is): on that line when it fits
    /// beside that content, else below it; at the run's top without content before it.
    pub(super) fn lay_out_float_after(
        &mut self,
        child: u32,
        depth: usize,
        (inner_width, inner_height): (f64, Option<f64>),
        content_left: f64,
        top: f64,
        (anchor, cleared): (Option<[f64; 3]>, Clear),
    ) -> Result<u32, PassError> {
        let style = self.style(child);
        let margins = style.margin.resolve(Some(inner_width));
        let record = self.compute(
            child,
            depth + 1,
            Some(inner_width),
            inner_height,
            None,
            None,
            Some((inner_width - margins.horizontal()).max(0.0)),
            None,
            false,
            false,
        )?;
        let laid = self.ws.records[record as usize];
        let space = self.floats;
        let width = laid.width + margins.horizontal();
        let (left, right) = (space.x + content_left, space.x + content_left + inner_width);
        // The line it goes on beside content before it, which keeps its place (`Exclusion::pinned`).
        let mut beside = None;
        let top = match anchor {
            None => top,
            Some([line_top, line_bottom, used]) => {
                let (from, to, _) = self.opening(
                    space.y + top + line_top,
                    line_bottom - line_top,
                    left,
                    right,
                );
                if used + width.max(0.0) <= to - from + EPSILON {
                    if used > EPSILON {
                        beside = Some(space.y + top + line_top);
                    }
                    top + line_top
                } else {
                    top + line_bottom
                }
            }
        };
        let (x, y) = self.place_float(
            style.float == Float::Right,
            (width, (laid.height + margins.vertical()).max(0.0)),
            space.y + top,
            (left, right),
            union(style.clear, cleared),
            style.initial_letter.is_some(),
        )?;
        if let Some(line) = beside
            && (y - line).abs() <= EPSILON
            && let Some(placed) = self.ws.exclusions.last_mut()
        {
            placed.pinned = line;
        }
        self.shape_float(child, &style, (laid.width, laid.height), margins, inner_width)?;
        self.place(
            record,
            x - space.x + margins.left,
            y - space.y + margins.top,
            margins,
            Some(inner_width),
            inner_height,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the blocks tell is what each float says: every question a line or a float asks, of contexts that start anywhere,
    /// answered as by looking at them all, after floats added, changed last and dropped.
    #[test]
    fn blocks_of_floats_answer_as_each_float_does() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = |most: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % most
        };
        let mut floats = Exclusions::default();
        let mut asked = 0;
        for step in 0..6_000 {
            if random(400) == 0 {
                let count = random(floats.len() as u64 + 1) as usize;
                floats.truncate(count);
            }
            let top = (step / 4) as f64 + random(30) as f64 - 10.0;
            let left = random(80) as f64;
            floats
                .push(Exclusion {
                    left,
                    right: left + random(30) as f64,
                    top,
                    bottom: top + random(if step % 97 == 0 { 900 } else { 12 }) as f64 - 1.0,
                    right_side: random(2) == 0,
                    letter: random(70) == 0,
                    pinned: f64::NAN,
                    shape: NO_SHAPE,
                })
                .unwrap();
            if random(3) == 0 {
                let last = floats.last_mut().unwrap();
                last.pinned = last.top;
                last.bottom += random(3) as f64;
            }
            assert_eq!(floats.blocks.len(), (floats.len() - 1) / BLOCK);
            if step % 7 != 0 {
                continue;
            }
            let base = random(floats.len() as u64 + 1) as usize;
            let (context, each) = (floats.from(base), &floats[base..]);
            assert_eq!(context.len(), each.len());
            assert!(context.those(|_| true).map(|float| std::ptr::from_ref(float)).eq(each.iter().map(|float| std::ptr::from_ref(float))));
            let at = (step / 4) as f64 + random(60) as f64 - 40.0;
            let high = [0.0, 5.0, 60.0, 400.0][random(4) as usize];
            let shapes = super::super::shape::Shapes::default();
            let shape = FloatShape { exclusions: context, shapes: &shapes, left: 10.0, top: 3.0, width: 70.0 };
            let (from, to, next) = opening(Floats::of(each), None, at + 3.0, high, 10.0, 80.0);
            let pinned = each.iter().any(|float| (float.pinned - at - 3.0).abs() <= EPSILON);
            use crate::inline::Shape;
            assert_eq!(shape.room(at, high), (from - 10.0, (to - from).max(0.0), next.filter(|_| !pinned).map(|next| next - 3.0)));
            for clear in [Clear::None, Clear::Left, Clear::Right, Clear::Both] {
                let most = |floats: &mut dyn Iterator<Item = &Exclusion>| floats.map(|float| float.clears(clear)).fold(f64::NEG_INFINITY, f64::max);
                for from in [false, true] {
                    let mut before = each.iter().filter(|float| float.top < at + 3.0 || from && float.top <= at + 3.0);
                    assert_eq!(shape.clearance(at, clear, from), at.max(most(&mut before) - 3.0), "{clear:?}");
                }
                let all = context.most(|block| cleared(clear, block.ends), |float| float.clears(clear));
                assert_eq!(all.unwrap_or(f64::NEG_INFINITY), most(&mut each.iter()), "{clear:?}");
            }
            assert_eq!(context.most(|block| block.bottom, |float| float.bottom), each.iter().map(|float| float.bottom).reduce(f64::max));
            assert!(context.those(|block| block.letters).filter(|float| float.letter).count() == each.iter().filter(|float| float.letter).count());
            asked += 1;
        }
        assert!(asked > 800);
    }

    /// Lines at the bottom of 40,000 floats look at those near them, not at all.
    #[test]
    fn a_line_looks_at_the_floats_near_it() {
        let mut floats = Exclusions::default();
        for row in 0..40_000 {
            let top = f64::from(row / 100);
            let float = Exclusion { left: 0.0, right: 5.0, top, bottom: top + 1.0, right_side: false, letter: false, pinned: top, shape: NO_SHAPE };
            floats.push(float).unwrap();
        }
        // (A band across them all: the blocks say its room.)
        let looked = std::cell::Cell::new(0);
        assert_eq!(opening(floats.from(0), None, 0.0, 400.0, 0.0, 600.0), (5.0, 600.0, Some(1.0)));
        floats.from(0).those(|_| false).for_each(|_| looked.set(looked.get() + 1));
        assert!(looked.get() <= BLOCK, "{}", looked.get());
        let near = |at: f64| floats.from(0).those(|block| block.bottom > at + EPSILON).count();
        assert!(near(399.0) <= 3 * BLOCK, "{}", near(399.0));
        assert_eq!(near(-1.0), 40_000);
    }
}
