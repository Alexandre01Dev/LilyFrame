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
    /// The top of the line a float of a run went on beside content before it there, NaN for other floats.
    /// Chromium places such a float while it breaks that line, whose place is already chosen: the line stays there
    /// even where its content does not fit beside the float (Edge 158, WPT CSS2 `float-nowrap-7`: a nowrap line
    /// overflows the float at its top instead of going below it).
    pub pinned: f64,
}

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
/// bottoms (where the room changes), `None` when no float overlaps the band.
fn opening(
    exclusions: &[Exclusion],
    top: f64,
    height: f64,
    left: f64,
    right: f64,
) -> (f64, f64, Option<f64>) {
    let (mut from, mut to, mut next) = (left, right, None::<f64>);
    for exclusion in exclusions {
        // A float of no height narrows a band it is inside (Edge 158, WPT CSS2 `floats-zero-height-wrap-002`: a line
        // 20 to 40 high beside a zero-height float at 30), not one it ends or starts.
        if exclusion.bottom < exclusion.top
            || exclusion.bottom <= top + EPSILON
            || (exclusion.top >= top + height - EPSILON && exclusion.top > top + EPSILON)
        {
            continue;
        }
        // A float outside the band's span takes nothing of it, and lowers nothing (CSS 2.1 §9.5.1 rules 3 and 7: a
        // float wider than its containing block stays where no float narrows its room).
        if exclusion.right_side {
            if exclusion.left >= right {
                continue;
            }
            to = to.min(exclusion.left);
        } else {
            if exclusion.right <= left {
                continue;
            }
            from = from.max(exclusion.right);
        }
        next = Some(next.map_or(exclusion.bottom, |next: f64| next.min(exclusion.bottom)));
    }
    (from, to, next)
}

/// The rooms a run's lines got beside floats (`FloatLines`): its container's record's children (its layout
/// identity, [`NONE`] until the record is made), the run's first child, and its rooms in `Workspace::float_rooms`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FloatLines {
    pub children: u32,
    pub first: u32,
    pub start: u32,
    pub count: u32,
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
}

/// The lines' room in a run beside a context's floats: the run's top and content box's left and width, in the
/// context.
pub(super) struct FloatShape<'a> {
    pub exclusions: &'a [Exclusion],
    pub left: f64,
    pub top: f64,
    pub width: f64,
}

impl crate::inline::Shape for FloatShape<'_> {
    fn room(&self, top: f64, height: f64) -> (f64, f64, Option<f64>) {
        let at = self.top + top;
        let (from, to, next) = opening(
            self.exclusions,
            at,
            height,
            self.left,
            self.left + self.width,
        );
        // The line a float went on beside its content does not go lower: no change below it to go to.
        let pinned = self
            .exclusions
            .iter()
            .any(|exclusion| (exclusion.pinned - at).abs() <= EPSILON);
        (
            from - self.left,
            (to - from).max(0.0),
            next.filter(|_| !pinned).map(|next| next - self.top),
        )
    }

    fn clearance(&self, top: f64, clear: Clear, from: bool) -> f64 {
        let mut lefts = f64::NEG_INFINITY;
        let mut rights = f64::NEG_INFINITY;
        // The floats before the break: those after it start at its line's bottom or lower.
        for exclusion in self
            .exclusions
            .iter()
            .filter(|exclusion| exclusion.top < self.top + top || from && exclusion.top <= self.top + top)
        {
            if exclusion.right_side {
                rights = rights.max(exclusion.bottom);
            } else {
                lefts = lefts.max(exclusion.bottom);
            }
        }
        let below = match clear {
            Clear::None => f64::NEG_INFINITY,
            Clear::Left => lefts,
            Clear::Right => rights,
            Clear::Both => lefts.max(rights),
        };
        top.max(below - self.top)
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
    pub(super) fn exclusions(&self) -> &[Exclusion] {
        &self.ws.exclusions[self.floats.base..]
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
        opening(self.exclusions(), top, height, left, right)
    }

    /// The bottom of the current context's floats `clear` names, `None` without any.
    pub(super) fn clearance_line(&self, clear: Clear) -> Option<f64> {
        let (left, right) = match clear {
            Clear::None => return None,
            Clear::Left => (true, false),
            Clear::Right => (false, true),
            Clear::Both => (true, true),
        };
        self.exclusions()
            .iter()
            .filter(|exclusion| if exclusion.right_side { right } else { left })
            .map(|exclusion| exclusion.bottom)
            .reduce(f64::max)
    }

    /// The lowest bottom of the current context's floats, `None` without any.
    pub(super) fn floats_bottom(&self) -> Option<f64> {
        self.exclusions()
            .iter()
            .map(|exclusion| exclusion.bottom)
            .reduce(f64::max)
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
    ) -> Result<(f64, f64), PassError> {
        // Not above an earlier float's top (rule 5), nor above the floats it clears.
        let mut top = self
            .exclusions()
            .iter()
            .map(|exclusion| exclusion.top)
            .fold(top, f64::max);
        if let Some(line) = self.clearance_line(clear) {
            top = top.max(line);
        }
        let x = loop {
            let (from, to, next) = self.opening(top, height, left, right);
            match next {
                Some(next) if to - from < width - EPSILON && next > top => top = next,
                _ => break if right_side { to - width } else { from },
            }
        };
        push(
            &mut self.ws.exclusions,
            Exclusion {
                left: x,
                right: x + width.max(0.0),
                top,
                bottom: top + height,
                right_side,
                pinned: f64::NAN,
            },
        )?;
        Ok((x, top))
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
        )?;
        if let Some(line) = beside
            && (y - line).abs() <= EPSILON
            && let Some(placed) = self.ws.exclusions.last_mut()
        {
            placed.pinned = line;
        }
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
