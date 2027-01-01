//! A box of many children, looked at by runs of them. Each walk of the page (the display list's, a hit test's, what each box
//! holds) goes from a child to the next, and a table of ten thousand rows had all of them looked at, several times, for the one
//! under the pointer or the forty in the window. Such a box says of sixty-four children at once where they are and what none of
//! them is: a walk that finds nothing for it there goes on after them. They are found with the extents, and again only where a
//! child changed.

use super::*;

/// How many children a run has, the last of a box aside; and how many a box has to have runs.
const EACH: u32 = if cfg!(test) { 3 } else { 64 };
const FROM: u32 = if cfg!(test) { 5 } else { 256 };

#[cfg(test)]
thread_local! {
    /// The walks know of the runs: without them, they are what they are checked against.
    pub(crate) static RUNS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

const NOWHERE: (f64, f64) = (f64::INFINITY, f64::NEG_INFINITY);

fn join(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0.min(b.0), a.1.max(b.1))
}

/// What some children of a box are together, for its extent (`Extent` has the meanings).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sum {
    pub flow: (f64, f64),
    pub whole: (f64, f64),
    pub layered: bool,
    pub outlined: bool,
    pub fixed: bool,
    pub moved: bool,
    pub loose: bool,
    pub raised: bool,
    pub columns: bool,
    pub floats: bool,
    pub nodes: u32,
}

impl Sum {
    const NONE: Sum = Sum {
        flow: NOWHERE,
        whole: NOWHERE,
        layered: false,
        outlined: false,
        fixed: false,
        moved: false,
        loose: false,
        raised: false,
        columns: false,
        floats: false,
        nodes: 0,
    };

    fn with(self, other: &Sum) -> Sum {
        Sum {
            flow: join(self.flow, other.flow),
            whole: join(self.whole, other.whole),
            layered: self.layered | other.layered,
            outlined: self.outlined | other.outlined,
            fixed: self.fixed | other.fixed,
            moved: self.moved | other.moved,
            loose: self.loose | other.loose,
            raised: self.raised | other.raised,
            columns: self.columns | other.columns,
            floats: self.floats | other.floats,
            nodes: self.nodes.saturating_add(other.nodes),
        }
    }

    /// With the child `slot`, in the layer `layer`.
    fn and(&mut self, document: &UiDocument, slot: u32, layer: Layer, of: &[Extent]) {
        let (layout, inside) = (&document.styles[slot as usize].layout, &of[slot as usize]);
        self.raised |= match layer {
            Layer::Context(z) => z != 0,
            _ => inside.raised,
        };
        self.nodes = self.nodes.saturating_add(inside.nodes);
        self.columns |= inside.columns;
        if layout.display == Display::None {
            return;
        }
        let flows = layer == Layer::Flow;
        if flows {
            self.flow = join(self.flow, inside.flow);
        }
        self.whole = join(self.whole, inside.whole);
        self.layered |= inside.layered || !flows;
        self.floats |= flows && (layout.float != crate::flex::Float::None || inside.floats && !document.is_atomic(slot));
        self.outlined |= inside.outlined;
        self.fixed |= inside.fixed;
        self.moved |= inside.moved;
        self.loose |= inside.loose || layout.position == Position::Absolute;
    }
}

/// Some children of a box that follow each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Run {
    pub first: u32,
    pub last: u32,
    count: u32,
    sum: Sum,
    /// Each one painted in the flow says where it is (`Sum::flow`); each one that is painted out of it, or holds one that is,
    /// does (`Sum::whole`).
    flow_known: bool,
    whole_known: bool,
    /// None is painted out of the flow, nor holds one that is; hidden ones counted, as in the two that follow.
    plain: bool,
    raised: bool,
    outlined: bool,
    /// Where the boxes of their subtrees are (left, top, right, bottom), and whether one may be hit elsewhere.
    bounds: [f64; 4],
    escapes: bool,
}

impl Run {
    fn of(document: &UiDocument, first: u32, count: u32, of: &[Extent]) -> Run {
        let mut run = Run {
            first,
            last: first,
            count,
            sum: Sum::NONE,
            flow_known: true,
            whole_known: true,
            plain: true,
            raised: false,
            outlined: false,
            bounds: [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY],
            escapes: false,
        };
        let mut child = Some(first);
        for _ in 0..count {
            let Some(slot) = child else { break };
            let Some(node) = document.slots.get(slot as usize).and_then(|own| own.node.as_ref()) else { break };
            let (style, extent, layer) = (&document.styles[slot as usize], &of[slot as usize], document.layer(slot));
            run.sum.and(document, slot, layer, of);
            let shown = style.layout.display != Display::None;
            let known = |(from, to): (f64, f64)| from <= to;
            let plain = layer == Layer::Flow && !extent.layered;
            run.flow_known &= !shown || layer != Layer::Flow || known(extent.flow);
            run.whole_known &= plain || shown && known(extent.whole);
            run.plain &= plain;
            run.raised |= match layer {
                Layer::Context(z) => z != 0,
                _ => extent.raised,
            };
            run.outlined |= extent.outlined;
            if shown {
                let bounds = node.bounds;
                let [left, top, right, bottom] = run.bounds;
                run.bounds = [left.min(bounds.x), top.min(bounds.y), right.max(bounds.x + bounds.width), bottom.max(bounds.y + bounds.height)];
                run.escapes |= matches!(style.layout.position, Position::Fixed | Position::Absolute)
                    || style.transform.is_some()
                    || node.fixed_inside
                    || document.lets_absolute_out(slot);
            }
            run.last = slot;
            child = node.next_sibling;
        }
        run
    }

    /// Whether a walk of the boxes in the flow has nothing to paint of it, where `outside` says that what reaches from there to
    /// there does not show.
    pub fn flows_out(&self, outside: impl FnOnce((f64, f64)) -> bool) -> bool {
        self.flow_known && (self.sum.flow == NOWHERE || outside(self.sum.flow))
    }

    /// Whether one of the positioned boxes has nothing to paint of it, by the same.
    pub fn places_out(&self, outside: impl FnOnce((f64, f64)) -> bool) -> bool {
        let Sum { fixed, moved, loose, whole, .. } = self.sum;
        self.plain || self.whole_known && !(fixed || moved || loose) && outside(whole)
    }

    /// Whether none is, or holds, a context in another layer than 0.
    pub fn is_level(&self) -> bool {
        !self.raised
    }

    /// Whether none has, or holds, an outline.
    pub fn is_bare(&self) -> bool {
        !self.outlined
    }

    /// Whether a point can be on none of them: `past` is how far out of them they may be painted, and a point that is clipped
    /// away is on those alone that are out of the clip.
    pub fn misses(&self, (x, y): (f64, f64), past: f64, clipped: bool) -> bool {
        let [left, top, right, bottom] = self.bounds;
        !self.escapes && (clipped || !(x >= left - past && y >= top - past && x < right + past && y < bottom + past))
    }
}

/// The runs of the boxes that have some.
pub(crate) type Runs = std::collections::HashMap<u32, Vec<Run>>;

/// What the children of `slot` are together, `runs` found again where one changed after `since`, or all of them (None; or
/// `itself`, the box changed).
pub(super) fn sum_of(document: &UiDocument, slot: u32, first: Option<u32>, of: &[Extent], runs: &mut Runs, since: Option<u32>, itself: bool) -> Sum {
    let next = |slot: u32| document.slots.get(slot as usize).and_then(|own| own.node.as_ref()).and_then(|node| node.next_sibling);
    let many = {
        let (mut count, mut child) = (0, first);
        while let (true, Some(slot)) = (count < FROM, child) {
            (count, child) = (count + 1, next(slot));
        }
        count == FROM
    };
    let mut room = document.live_count;
    if !many {
        runs.remove(&slot);
        let (mut sum, mut child) = (Sum::NONE, first);
        while let (Some(slot), Some(left)) = (child, room.checked_sub(1)) {
            sum.and(document, slot, document.layer(slot), of);
            (room, child) = (left, next(slot));
        }
        return sum;
    }
    let mut all = runs.remove(&slot).unwrap_or_default();
    let (mut sum, mut child, mut at) = (Sum::NONE, first, 0);
    while let Some(first) = child {
        let (mut last, mut count, mut stands) = (first, 0, !itself);
        while let (true, Some(slot), Some(left)) = (count < EACH, child, room.checked_sub(1)) {
            stands &= since.is_some_and(|since| document.changes.within(slot) <= since);
            (last, count, room, child) = (slot, count + 1, left, next(slot));
        }
        if count == 0 {
            break;
        }
        if !(stands && all.get(at).is_some_and(|run| (run.first, run.last, run.count) == (first, last, count))) {
            let run = Run::of(document, first, count, of);
            match all.get_mut(at) {
                Some(own) => *own = run,
                None => all.push(run),
            }
        }
        sum = sum.with(&all[at].sum);
        at += 1;
    }
    all.truncate(at);
    if all.capacity() > 2 * at + 8 {
        all.shrink_to_fit();
    }
    runs.insert(slot, all);
    sum
}

/// Where a walk of the children of a box is among their runs, from the first child on or from the last one back: at the one that
/// starts with a child it `meets`.
pub(crate) struct Passing {
    slot: u32,
    /// How many runs are behind, and the child the next one starts with on this way.
    behind: usize,
    next: u32,
    back: bool,
}

impl Passing {
    const NONE: u32 = u32::MAX;

    pub fn among(extents: &Extents, slot: u32, back: bool) -> Passing {
        let mut own = Passing { slot, behind: 0, next: Passing::NONE, back };
        own.look(extents);
        own
    }

    fn run(&self, extents: &Extents) -> Option<Run> {
        let runs = extents.runs_of(self.slot);
        if self.back { runs.len().checked_sub(self.behind + 1).map(|at| runs[at]) } else { runs.get(self.behind).copied() }
    }

    fn look(&mut self, extents: &Extents) {
        self.next = self.run(extents).map_or(Passing::NONE, |run| if self.back { run.last } else { run.first });
    }

    /// Whether `child` starts the next one.
    #[inline]
    pub fn meets(&self, child: u32) -> bool {
        child == self.next
    }

    /// That one.
    pub fn take(&mut self, extents: &Extents) -> Option<Run> {
        let run = self.run(extents);
        self.behind += 1;
        self.look(extents);
        run
    }
}

impl Extents {
    /// The runs of `slot`'s children, none when they are few.
    fn runs_of(&self, slot: u32) -> &[Run] {
        #[cfg(test)]
        if !RUNS.get() {
            return &[];
        }
        // (Most boxes hold less than as many nodes.)
        if self.of.get(slot as usize).is_none_or(|extent| extent.nodes <= FROM) {
            return &[];
        }
        self.runs.get(&slot).map_or(&[], Vec::as_slice)
    }
}
