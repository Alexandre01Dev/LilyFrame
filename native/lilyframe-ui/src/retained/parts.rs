//! A box the columns broke, drawn through a transformation that does more than move it: each fragment is drawn, with what is
//! in it, through the transformation about that fragment's own box, as Blink does (Chromium 152, by pictures: a box 100 high
//! cut in two halves side by side, `scale(2)` from its top left corner, is two boxes 100 high). A *part* is one of those
//! drawings. The painter goes through the box once for each, drawing what lies in the part's strip of the columns; the
//! hit test takes a point back through each, for what lies in it; where a box is drawn is around its pieces, each through its
//! part.

use super::paint::{PaintRect, clamped, inner};
use super::{NodeId, Radii, Rect, UiDocument};
use crate::flex::pass::multicol::FragmentRun;
use crate::flex::{Display, Edges, WritingMode};
use crate::layout::MAX_COORDINATE;

/// The most parts a box is drawn in: past them it is drawn once, through the transformation about the whole of it.
pub(super) const MOST_PARTS: usize = 64;

/// One fragment of a transformed box, and the strip of the columns that is its own: with the other fragments' strips it makes
/// up the whole plane, half of each gap in it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Part {
    pub slot: u32,
    /// The fragment as laid out: what the transformation is about.
    pub rect: Rect,
    /// From (left, top) to (right, bottom).
    strip: [f64; 4],
    /// Whether it is the box's first fragment, and its last.
    ends: (bool, bool),
    /// In a vertical writing mode, whether the box's block start is on the right.
    across: Option<bool>,
}

impl Part {
    /// Whether something laid out at `rect` is in this part: by its middle, or by the start of it when it goes on past the
    /// fragment.
    pub(super) fn holds(&self, rect: Rect) -> bool {
        let middle = |from: f64, size: f64, most: f64| from + size.clamp(0.0, most.max(0.0)) / 2.0;
        self.has(middle(rect.x, rect.width, self.rect.width), middle(rect.y, rect.height, self.rect.height))
    }

    pub(super) fn has(&self, x: f64, y: f64) -> bool {
        let [left, top, right, bottom] = self.strip;
        x >= left && x < right && y >= top && y < bottom
    }
}

/// The parts of a box laid out at `rect` and broken in `runs`, in the order of its content.
pub(super) fn parts(slot: u32, rect: Rect, runs: &[FragmentRun]) -> Vec<Part> {
    let on_page = |[x, y, width, height]: [f64; 4]| Rect { x: rect.x + x, y: rect.y + y, width, height };
    let count = runs.iter().map(|run| run.count as usize).sum();
    let mut parts: Vec<Part> = Vec::with_capacity(count);
    let every = [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY];
    for run in runs {
        for index in 0..run.count {
            let ends = (parts.is_empty(), parts.len() + 1 == count);
            parts.push(Part { slot, rect: on_page(run.fragment(index)), strip: every, ends, across: start_right(runs) });
        }
    }
    // Half of what is between two of them side by side (a fragment and the next in its row), or between two rows.
    let part = |a: &Rect, b: &Rect, strips: (&mut [f64; 4], &mut [f64; 4]), across: bool| {
        let (a, b) = if across { ((a.x, a.x + a.width), (b.x, b.x + b.width)) } else { ((a.y, a.y + a.height), (b.y, b.y + b.height)) };
        let (low, high) = if across { (0, 2) } else { (1, 3) };
        // (A column can be on either side of the one before it.)
        if a.0 + a.1 <= b.0 + b.1 {
            let middle = (a.1 + b.0) / 2.0;
            (strips.0[high], strips.1[low]) = (middle, middle);
        } else {
            let middle = (b.1 + a.0) / 2.0;
            (strips.0[low], strips.1[high]) = (middle, middle);
        }
    };
    let mut from = 0;
    let mut before: Option<(Rect, std::ops::Range<usize>)> = None;
    for run in runs {
        let own = from..from + run.count as usize;
        let vertical = run.turned.is_some_and(|(frame, _)| frame.is_vertical());
        for index in own.clone().skip(1) {
            let (first, second) = parts.split_at_mut(index);
            let Some(last) = first.last_mut() else { continue };
            part(&last.rect, &second[0].rect, (&mut last.strip, &mut second[0].strip), !vertical);
        }
        // The row it is in: as high as its highest fragments.
        let row = run.count.checked_sub(1).map(|_| {
            let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
            for Part { rect, .. } in &parts[own.clone()] {
                let (start, size) = if vertical { (rect.x, rect.width) } else { (rect.y, rect.height) };
                (top, bottom) = (top.min(start), bottom.max(start + size));
            }
            if vertical { Rect { x: top, y: 0.0, width: bottom - top, height: 0.0 } } else { Rect { x: 0.0, y: top, width: 0.0, height: bottom - top } }
        });
        if let (Some((above, theirs)), Some(row)) = (before.take(), row) {
            let (mut over, mut under) = (every, every);
            part(&above, &row, (&mut over, &mut under), vertical);
            let cut = |parts: &mut [Part], [left, top, right, bottom]: [f64; 4]| {
                for Part { strip, .. } in parts {
                    *strip = [strip[0].max(left), strip[1].max(top), strip[2].min(right), strip[3].min(bottom)];
                }
            };
            cut(&mut parts[theirs], over);
            cut(&mut parts[own.clone()], under);
        }
        if let Some(row) = row {
            before = Some((row, own.clone()));
        }
        from = own.end;
    }
    parts
}

/// For a box broken in `runs` in a vertical writing mode, where the breaks cut its left and right edges: whether its block
/// start is on the right.
pub(super) fn start_right(runs: &[FragmentRun]) -> Option<bool> {
    let mode = runs.first().and_then(|run| run.turned).map(|(frame, _)| frame.mode).filter(|mode| mode.is_vertical())?;
    Some(!matches!(mode, WritingMode::VerticalLr | WritingMode::SidewaysLr))
}

/// The corners and the borders a fragment has of its box's `radii` and `border`: those of its block start when it is the
/// `first`, of its block end when it is the `last` (`across`: `start_right`).
pub(super) fn fragment_edges(radii: Radii, border: Edges, (first, last): (bool, bool), across: Option<bool>) -> (Radii, Edges) {
    let kept = |keeps: bool, width: f64| if keeps { width } else { 0.0 };
    let Some(start_right) = across else {
        return (radii.keep(first, first, last, last), Edges { top: kept(first, border.top), bottom: kept(last, border.bottom), ..border });
    };
    let (left, right) = if start_right { (last, first) } else { (first, last) };
    (radii.keep(left, right, right, left), Edges { left: kept(left, border.left), right: kept(right, border.right), ..border })
}

impl UiDocument {
    /// Whether every fragment of `slot` has all its edges and corners (`box-decoration-break: clone`, CSS Fragmentation 3 §5.4).
    pub(super) fn clones_edges(&self, slot: u32) -> bool {
        self.styles[slot as usize].multicol.is_some_and(|multicol| multicol.flags & crate::flex::multicol_flags::DECORATION_CLONE != 0)
    }

    /// What `part` clips to, and that clip's corners: its fragment within the borders that one has. (On one axis alone it goes
    /// on for ever along the other.)
    pub(super) fn clip_in(&self, part: &Part) -> (PaintRect, Radii) {
        let style = &self.styles[part.slot as usize];
        let ends = if self.clones_edges(part.slot) { (true, true) } else { part.ends };
        let (radii, border) = fragment_edges(style.border_radii(), style.layout.border, ends, part.across);
        let Rect { x, y, width, height } = part.rect;
        let within = PaintRect {
            x: x + border.left,
            y: y + border.top,
            width: (width - border.horizontal()).max(0.0),
            height: (height - border.vertical()).max(0.0),
        };
        let far = MAX_COORDINATE;
        match style.layout.clip_axes() {
            (true, false) => (PaintRect { y: -far, height: 2.0 * far, ..within }, Radii::default()),
            (false, true) => (PaintRect { x: -far, width: 2.0 * far, ..within }, Radii::default()),
            _ => (within, inner(clamped(radii, PaintRect { x, y, width, height }), border)),
        }
    }

    /// The fragments of a box drawn one by one: broken by the columns, and with a transformation that does more than move it.
    /// (A plane of `space` is whole: a 3D rendering context has no fragments.)
    pub(super) fn apart(&self, slot: u32) -> Option<&[FragmentRun]> {
        if self.multicols == 0 || self.styles[slot as usize].transform.is_none_or(|transform| transform.translates()) {
            return None;
        }
        if self.space().is_some_and(|space| space.plane(slot).is_some()) {
            return None;
        }
        let runs = self.fragments_of(slot, MOST_PARTS)?;
        (runs.iter().map(|run| run.count).sum::<u32>() > 1).then_some(runs)
    }

    /// The parts `slot` is drawn in; none for a box drawn at once.
    pub(super) fn parts_of(&self, slot: u32) -> Vec<Part> {
        let Some(runs) = self.apart(slot) else { return Vec::new() };
        self.slots[slot as usize].node.as_ref().and_then(|node| node.rect).map_or_else(Vec::new, |rect| parts(slot, rect, runs))
    }

    /// Whether what is in `slot`, in a box drawn in parts, is in them by its own boxes: it is broken itself, or a box of the lines
    /// of one that is. Any other is in one part, with all it holds.
    pub(super) fn goes_on(&self, slot: u32) -> bool {
        self.styles[slot as usize].layout.display == Display::Contents || self.on_a_line(slot) || self.fragments_of(slot, usize::MAX).is_some()
    }

    /// What the transformation of `slot`, laid out at `rect`, is about for something in it laid out at `inner`: its fragment
    /// there, or the whole of it.
    pub(super) fn drawn_about(&self, slot: u32, rect: Rect, inner: Rect) -> Rect {
        match self.apart(slot) {
            Some(runs) => parts(slot, rect, runs).iter().find(|part| part.holds(inner)).map_or(rect, |part| part.rect),
            None => rect,
        }
    }

    /// The fragments a box is drawn in parts from, for a host that looks for a point itself: x, y, width and height each; none for
    /// a box drawn at once.
    pub fn parts(&self, node: NodeId) -> Vec<[f64; 4]> {
        if !self.is_live(node) {
            return Vec::new();
        }
        self.parts_of(node.slot).into_iter().map(|Part { rect, .. }| [rect.x, rect.y, rect.width, rect.height]).collect()
    }

    /// Whether `slot` or a box around it is drawn in parts.
    pub(super) fn in_parts(&self, slot: u32) -> bool {
        let boxes = self.boxes();
        let mut at = Some(slot);
        for _ in 0..crate::layout::MAX_DEPTH {
            let Some(current) = at else { break };
            if self.apart(current).is_some() {
                return true;
            }
            at = boxes.parent(current);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(count: u32, top: f64, bottom: f64, row_top: f64, row_bottom: f64) -> FragmentRun {
        FragmentRun { count, x: 0.0, step: 110.0, width: 100.0, top, bottom, row_top, row_bottom, turned: None }
    }

    /// The strips of a box's parts meet in the middle of the gaps and between the rows, and go on for ever around them: a
    /// point is in one part.
    #[test]
    fn a_point_is_in_one_part() {
        let rect = Rect { x: 20.0, y: 10.0, width: 320.0, height: 250.0 };
        let parts = parts(7, rect, &[run(3, 60.0, 100.0, 0.0, 100.0), run(2, 120.0, 150.0, 120.0, 220.0)]);
        assert_eq!(parts.iter().map(|part| (part.rect.x, part.rect.y, part.rect.height)).collect::<Vec<_>>(), [
            (20.0, 70.0, 40.0),
            (130.0, 10.0, 100.0),
            (240.0, 10.0, 100.0),
            (20.0, 130.0, 100.0),
            (130.0, 130.0, 30.0),
        ]);
        for (x, y, at) in [
            (-500.0, -500.0, 0),
            (124.9, 80.0, 0),
            (125.0, 80.0, 1),
            (234.9, 119.9, 1),
            (900.0, 0.0, 2),
            (30.0, 120.0, 3),
            (900.0, 900.0, 4),
        ] {
            let found: Vec<usize> = (0..parts.len()).filter(|&index| parts[index].has(x, y)).collect();
            assert_eq!(found, [at], "({x}, {y})");
        }
        // By its middle, and by its start when it is larger than the fragment.
        let holds = |x: f64, y: f64, width: f64| (0..parts.len()).find(|&index| parts[index].holds(Rect { x, y, width, height: 10.0 }));
        assert_eq!((holds(120.0, 20.0, 60.0), holds(130.0, 20.0, 900.0)), (Some(1), Some(1)));
    }
}
