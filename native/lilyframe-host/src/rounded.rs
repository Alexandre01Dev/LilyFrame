//! A rounded border's corners along its centre line: the lengths a dashed or dotted border's pattern is placed with
//! (`centre_line_corners`), measured as Skia measures an ellipse's quarter (a conic's chords: `arc_table`) within a
//! frame's budget and kept. The pattern itself, the ring, its sides' cuts and its bands are the UI shader's (mode 11,
//! `DrawList::shape`): a renderer that draws no shapes gets a rounded border as straight bands, its corners square
//! (`paint::border_sides`).
//!
//! This file was a rasterizer too (Chromium's BoxBorderPainter sampled 8 by 8 into runs of pixels, as the C# host's
//! `LilyRoundedBorder`), the fallback without shapes. It is gone: bounded by pixels a frame, it still cost 0.1 to 0.9 s
//! a frame on a page with more borders than its cache held, and asked for frames without end (the counter-check of
//! 345a2f2, É1 and M1).

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::PI;


const ARC_STEPS: usize = 32;

/// How far inside a side's outer edge the centre line runs, for a width in device pixels: half of it in whole pixels,
/// rounded down, as Chromium has it (BoxBorderPainter::CenterOutsets gives integer outsets, so half a width of 3 is 1:
/// core/paint/box_border_painter.cc @158.0.8127.100): 1 px for a border of 3, the outer edge itself for one of 1. Half
/// the width itself put a dotted or dashed border of an odd width out of step with Edge towards the end of its path
/// (seen by superposing: the dots of a 3 px border 2 to 3 px off along its left side and top-left corner).
fn centre_inset(width: f32) -> f32 {
    (width * 0.5 + 0.001).floor().max(0.0)
}

/// The lengths of a border's four corners along its centre line (the box inset by `centre_inset` of each width in
/// device pixels, `scale` of them a pixel: top, right, bottom, left), top-left, top-right, bottom-right, bottom-left, as
/// Skia measures them (`arc_table`'s chords): what the UI
/// shader's mode 11 places a dashed or dotted border's pattern with, as this file's rasterizer does. Kept by radii;
/// `budget` is what the frame may still measure (`DrawList::corner_budget`, `CORNER_WORK_PER_FRAME` a frame): past it a
/// corner not measured yet takes its quarter ellipse's length in closed form (`quarter_ellipse`).
pub fn centre_line_corners(widths: [f32; 4], rx: [f32; 4], ry: [f32; 4], scale: f32, budget: &mut u32) -> [f32; 4] {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let [t, r, b, l] = widths.map(|w| centre_inset(w * scale) / scale);
    let beside = [l, r, r, l];
    let above = [t, t, b, b];
    std::array::from_fn(|c| corner_length((rx[c] - beside[c]).max(0.0), (ry[c] - above[c]).max(0.0), c == 0 || c == 2, budget))
}

/// The chords a frame may measure for corners not measured yet (a corner of radius r is about 2√r of them: 90 for 2,000
/// px, the whole budget past 2.7e8 px, which is therefore never measured): some 360 corners of 2,000 px a frame, half a
/// millisecond. The step 2 verification's E3: measured without a bound, 2,500 dashed circles of sizes of their own cost
/// 154 to 203 ms a frame, 3,000 of nearly 1e9 px 5 to 8.6 s, at every frame.
pub const CORNER_WORK_PER_FRAME: u32 = 32768;

/// Corners' lengths kept: past these, the quarter least recently asked for goes (emptied at once, a page of more radii
/// than it held measured them all again at every frame).
const CORNER_LENGTHS_KEPT: usize = 16384;

/// Corners' lengths by their radii's bits and direction, each with when it was last asked for.
#[derive(Default)]
struct CornerLengths {
    lengths: HashMap<(u32, u32, bool), (f32, u64)>,
    tick: u64,
}

impl CornerLengths {
    fn get(&mut self, key: (u32, u32, bool)) -> Option<f32> {
        self.tick += 1;
        let now = self.tick;
        self.lengths.get_mut(&key).map(|entry| {
            entry.1 = now;
            entry.0
        })
    }

    fn keep(&mut self, key: (u32, u32, bool), length: f32) {
        if self.lengths.len() >= CORNER_LENGTHS_KEPT {
            // The quarter least recently asked for, in one pass (one at a time would look through them all for each).
            let mut asked: Vec<u64> = self.lengths.values().map(|entry| entry.1).collect();
            let quarter = asked.len() / 4;
            let (_, &mut newest_gone, _) = asked.select_nth_unstable(quarter);
            self.lengths.retain(|_, entry| entry.1 > newest_gone);
        }
        self.tick += 1;
        self.lengths.insert(key, (length, self.tick));
    }
}

thread_local! {
    static CORNER_LENGTHS: RefCell<CornerLengths> = RefCell::new(CornerLengths::default());
}

/// A quarter ellipse's whole length as `arc_table` measures it (its last entry), kept; not measured yet and past the
/// frame's `budget`, its closed form, not kept (measured at a later frame).
fn corner_length(rx: f32, ry: f32, from_vertical: bool, budget: &mut u32) -> f32 {
    if !(rx > 0.0 && ry > 0.0 && rx.is_finite() && ry.is_finite()) {
        return 0.0;
    }
    // (A circle's quarter is the same from either end.)
    let key = (rx.to_bits(), ry.to_bits(), from_vertical && rx != ry);
    if let Some(known) = CORNER_LENGTHS.with(|m| m.borrow_mut().get(key)) {
        return known;
    }
    // Its chords, about: the conic is halved until each piece is within half a pixel of its chord, 0.8√r pieces
    // rounded up to a power of two, 65,536 at most (`quarter_length`).
    let cost = (2.0 * rx.max(ry).sqrt()).ceil().min(65536.0) as u32;
    let clean = |length: f32| if length.is_finite() { length.max(0.0) } else { 0.0 };
    if cost > *budget {
        return clean(quarter_ellipse(rx, ry));
    }
    *budget -= cost;
    let length = clean(quarter_length(rx, ry, from_vertical));
    CORNER_LENGTHS.with(|m| m.borrow_mut().keep(key, length));
    length
}

/// A quarter ellipse's length in closed form (Ramanujan's first approximation of the perimeter, a quarter of it): within
/// a third of a pixel of what Skia's chords measure (they fall short of the curve by half a pixel's flatness), exact for
/// a circle.
fn quarter_ellipse(rx: f32, ry: f32) -> f32 {
    PI / 4.0 * (3.0 * (rx + ry) - (3.0 * rx + ry).sqrt() * (rx + 3.0 * ry).sqrt())
}

/// `arc_table`'s last entry (a quarter ellipse's whole length as Skia's chords measure it), to the bit, without its
/// table: the same halving, only the last two cuts kept (the entry lies between them).
fn quarter_length(rx: f32, ry: f32, from_vertical: bool) -> f32 {
    if rx <= 0.0 || ry <= 0.0 {
        return 0.0;
    }
    struct Walk {
        su: f32,
        sv: f32,
        before: (f32, f32),
        last: (f32, f32),
    }
    fn segments(w: &mut Walk, t0: f32, p0: (f32, f32), t1: f32, p1: (f32, f32), depth: i32) {
        let th = (t0 + t1) / 2.0;
        let ph = unit_conic(th);
        let dx = w.su * (ph.0 - (p0.0 + p1.0) / 2.0);
        let dy = w.sv * (ph.1 - (p0.1 + p1.1) / 2.0);
        if depth < 16 && dx.abs().max(dy.abs()) > 0.5 {
            segments(w, t0, p0, th, ph, depth + 1);
            segments(w, th, ph, t1, p1, depth + 1);
            return;
        }
        let ex = w.su * (p1.0 - p0.0);
        let ey = w.sv * (p1.1 - p0.1);
        w.before = w.last;
        w.last = (t1, w.last.1 + (ex * ex + ey * ey).sqrt());
    }
    let (su, sv) = if from_vertical { (rx, ry) } else { (ry, rx) };
    let mut w = Walk { su, sv, before: (0.0, 0.0), last: (0.0, 0.0) };
    segments(&mut w, 0.0, unit_conic(0.0), 1.0, unit_conic(1.0), 0);
    // The table's last angle, as it computes it.
    thread_local! {
        static END: f32 = conic_parameter(ARC_STEPS as f32 * (PI / 2.0) / ARC_STEPS as f32);
    }
    let t = END.with(|t| *t);
    let ((t0, l0), (t1, l1)) = (w.before, w.last);
    if t1 > t0 { l0 + (l1 - l0) * (t - t0) / (t1 - t0) } else { l1 }
}

// A quarter ellipse's length from its start, every 1/32 of its parametric angle, as Skia measures it: a conic of weight
// √2/2 cut in halves while its middle is more than half a pixel from the chord's (SkContourMeasure), each piece a chord.
// (Kept for the tests: what `quarter_length` gives, to the bit, without the table.)
#[cfg(test)]
fn arc_table(rx: f32, ry: f32, from_vertical: bool) -> Vec<f32> {
    let mut table = vec![0f32; ARC_STEPS + 1];
    if rx <= 0.0 || ry <= 0.0 {
        return table;
    }
    let (su, sv) = if from_vertical { (rx, ry) } else { (ry, rx) };
    let mut cuts: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    #[allow(clippy::too_many_arguments)]
    fn segments(su: f32, sv: f32, cuts: &mut Vec<(f32, f32)>, t0: f32, p0: (f32, f32), t1: f32, p1: (f32, f32), depth: i32) {
        let th = (t0 + t1) / 2.0;
        let ph = unit_conic(th);
        let dx = su * (ph.0 - (p0.0 + p1.0) / 2.0);
        let dy = sv * (ph.1 - (p0.1 + p1.1) / 2.0);
        if depth < 16 && dx.abs().max(dy.abs()) > 0.5 {
            segments(su, sv, cuts, t0, p0, th, ph, depth + 1);
            segments(su, sv, cuts, th, ph, t1, p1, depth + 1);
            return;
        }
        let ex = su * (p1.0 - p0.0);
        let ey = sv * (p1.1 - p0.1);
        let last = cuts.last().map_or(0.0, |c| c.1);
        cuts.push((t1, last + (ex * ex + ey * ey).sqrt()));
    }
    segments(su, sv, &mut cuts, 0.0, unit_conic(0.0), 1.0, unit_conic(1.0), 0);
    for (i, slot) in table.iter_mut().enumerate() {
        let angle = i as f32 * (PI / 2.0) / ARC_STEPS as f32;
        let t = conic_parameter(angle);
        let mut k = 1;
        while k < cuts.len() - 1 && cuts[k].0 < t {
            k += 1;
        }
        let (t0, l0) = cuts[k - 1];
        let (t1, l1) = cuts[k];
        *slot = if t1 > t0 { l0 + (l1 - l0) * (t - t0) / (t1 - t0) } else { l1 };
    }
    table
}

// Skia's conic of weight √2/2 from (1, 0) to (0, 1) round (1, 1): the unit circle's quarter.
fn unit_conic(t: f32) -> (f32, f32) {
    const W: f32 = 0.70710677;
    let a = (1.0 - t) * (1.0 - t);
    let m = 2.0 * W * t * (1.0 - t);
    let c = t * t;
    let d = a + m + c;
    ((a + m) / d, (m + c) / d)
}

// The conic's parameter at an angle of its circle (bisected: the angle grows with the parameter).
fn conic_parameter(angle: f32) -> f32 {
    let (mut lo, mut hi) = (0f32, 1f32);
    for _ in 0..30 {
        let t = (lo + hi) / 2.0;
        let (u, v) = unit_conic(t);
        if v.atan2(u) < angle {
            lo = t;
        } else {
            hi = t;
        }
    }
    (lo + hi) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skia_conic_corner_is_measured_by_its_chords() {
        // A 5.5 px quarter circle: cut once (its middle 1.14 px from the chord's), each half then within half a pixel.
        let table = arc_table(5.5, 5.5, true);
        let chord = 2.0 * 5.5 * (PI / 8.0).sin();
        assert!((table[ARC_STEPS] - 2.0 * chord).abs() < 1e-3, "{}", table[ARC_STEPS]);
    }

}

#[cfg(test)]
mod bound_tests {
    use super::*;

    /// Numbers in [0, 1), the same at every run.
    fn numbers(mut seed: u32) -> impl FnMut() -> f32 {
        move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.0
        }
    }

    #[test]
    fn a_corners_length_is_the_tables_last_entry_to_the_bit() {
        // quarter_length walks the same chords without the table.
        let mut next = numbers(12345);
        let mut radii = vec![(0.5, 0.5), (1.0, 1.0), (5.5, 5.5), (12.0, 7.0), (2000.0, 2000.0), (1500.5, 3.25), (1e5, 2e4), (3e6, 3e6)];
        for _ in 0..300 {
            radii.push((0.25 + next() * 3000.0, 0.25 + next() * 3000.0));
        }
        for (rx, ry) in radii {
            for from_vertical in [true, false] {
                assert_eq!(quarter_length(rx, ry, from_vertical).to_bits(), arc_table(rx, ry, from_vertical)[ARC_STEPS].to_bits(), "{rx} {ry} {from_vertical}");
            }
        }
        // A circle's is the same from either end (kept once for both).
        assert_eq!(quarter_length(37.5, 37.5, true).to_bits(), quarter_length(37.5, 37.5, false).to_bits());
        assert_eq!(quarter_length(0.0, 5.0, true), 0.0);
    }

    #[test]
    fn the_centre_line_is_the_box_inset_by_half_each_width() {
        // Widths top 8, right 4, bottom 2, left 6 around corners of 20: each corner of the centre line is a quarter
        // ellipse of 20 less half the width beside it by 20 less half the width above or below it (the step 2
        // verification's mutant T6: other widths went unseen). Half in whole device pixels, rounded down: below.
        let mut budget = u32::MAX;
        let lengths = centre_line_corners([8.0, 4.0, 2.0, 6.0], [20.0; 4], [20.0; 4], 1.0, &mut budget);
        let expected = [(17.0, 16.0, true), (18.0, 16.0, false), (18.0, 19.0, true), (17.0, 19.0, false)];
        for (corner, (rx, ry, from_vertical)) in expected.into_iter().enumerate() {
            assert_eq!(lengths[corner].to_bits(), arc_table(rx, ry, from_vertical)[ARC_STEPS].to_bits(), "corner {corner}: {lengths:?}");
            assert!((lengths[corner] - quarter_ellipse(rx, ry)).abs() < 0.35, "corner {corner}: {lengths:?}");
        }
        for a in 0..4 {
            for b in a + 1..4 {
                assert!((lengths[a] - lengths[b]).abs() > 0.3, "each corner its own: {lengths:?}");
            }
        }
        // An odd width's half is rounded down, in device pixels, as Chromium's centre line (Edge's dots of a 3 px border
        // were 2 to 3 px further along its last corner): 3 px, 1 in; 1 px, on the outer edge; 1.5 px at a scale of 2,
        // 3 device pixels, half a pixel in; a width that is no whole number, as its whole part.
        let same = |widths: f32, scale: f32, radius: f32| {
            let lengths = centre_line_corners([widths; 4], [16.0; 4], [16.0; 4], scale, &mut u32::MAX.clone());
            assert_eq!(lengths[0].to_bits(), arc_table(radius, radius, true)[ARC_STEPS].to_bits(), "{widths} at {scale}: {lengths:?}");
        };
        same(3.0, 1.0, 15.0);
        same(1.0, 1.0, 16.0);
        same(5.0, 1.0, 14.0);
        same(1.5, 2.0, 15.5);
        same(3.75, 1.0, 15.0);
        same(4.0, 1.0, 14.0);
        // Widths that leave no corner; radii that are no numbers.
        assert_eq!(centre_line_corners([50.0; 4], [20.0; 4], [20.0; 4], 1.0, &mut budget), [0.0; 4]);
        assert_eq!(centre_line_corners([1.0; 4], [f32::NAN, f32::INFINITY, -4.0, 0.0], [9.0; 4], 1.0, &mut budget), [0.0; 4]);
        assert_eq!(centre_line_corners([f32::NAN; 4], [9.0; 4], [9.0; 4], f32::NAN, &mut budget)[0].to_bits(), arc_table(9.0, 9.0, true)[ARC_STEPS].to_bits());
        // Numbers so large that their length is none: zero, never NaN or infinite.
        for huge in [3e38f32, f32::MAX, 1e30] {
            let lengths = centre_line_corners([1.0; 4], [huge; 4], [huge; 4], 1.0, &mut budget);
            assert!(lengths.iter().all(|l| l.is_finite() && *l >= 0.0), "{huge}: {lengths:?}");
        }
    }

    #[test]
    fn corners_are_measured_within_a_frames_budget_and_kept_least_recently_asked_first_out() {
        // (The cache is this thread's own: empty here.)
        let at = |k: u32| 700.25 + k as f32;
        let kept = || CORNER_LENGTHS.with(|m| m.borrow().lengths.len());
        // Past the budget: the closed form, nothing measured, nothing kept.
        let mut budget = 10;
        let approached = corner_length(at(0), at(0), true, &mut budget);
        assert_eq!((budget, kept()), (10, 0));
        assert_eq!(approached, quarter_ellipse(at(0), at(0)));
        // Within it: Skia's chords (a little short of the curve), charged about 2√r, kept: asked again, nothing spent.
        let mut budget = CORNER_WORK_PER_FRAME;
        let measured = corner_length(at(0), at(0), true, &mut budget);
        assert_eq!(measured.to_bits(), arc_table(at(0), at(0), true)[ARC_STEPS].to_bits());
        assert!(measured < approached && approached - measured < 0.35, "{measured} {approached}");
        let spent = CORNER_WORK_PER_FRAME - budget;
        assert!((40..=64).contains(&spent), "{spent}");
        assert_eq!(corner_length(at(0), at(0), false, &mut budget), measured);
        assert_eq!((CORNER_WORK_PER_FRAME - budget, kept()), (spent, 1));
        // A frame of 5,000 radii of their own measures what its budget holds, no more (the verification's E3: all of
        // them, at every frame).
        let mut budget = CORNER_WORK_PER_FRAME;
        for k in 1..=5000 {
            let length = corner_length(at(k), at(k), true, &mut budget);
            assert!((length - quarter_ellipse(at(k), at(k))).abs() < 0.35);
        }
        assert!((200..1000).contains(&kept()), "{}", kept());
        assert!(budget < 200, "{budget}");
        // A radius whose measure is more than a frame's whole budget is never measured.
        let mut budget = CORNER_WORK_PER_FRAME;
        assert_eq!(corner_length(9.9e8, 9.9e8, true, &mut budget), quarter_ellipse(9.9e8, 9.9e8));
        assert_eq!(budget, CORNER_WORK_PER_FRAME);
        // Never more kept than CORNER_LENGTHS_KEPT, and what is asked for all along stays (the mutant T7, a cache never
        // emptied; and the one emptied at once, which measured the page again at every frame).
        let (mut free, mut none) = (u32::MAX, 0);
        for k in 0..(CORNER_LENGTHS_KEPT as u32 + 3000) {
            corner_length(0.5 + k as f32 / 64.0, 3.0, true, &mut free);
            assert_eq!(corner_length(at(0), at(0), true, &mut none).to_bits(), measured.to_bits(), "after {k}");
            assert!(kept() <= CORNER_LENGTHS_KEPT, "{}", kept());
        }
        assert!(kept() > CORNER_LENGTHS_KEPT / 2, "{}", kept());
        let first = (0.5f32.to_bits(), 3.0f32.to_bits(), true);
        assert!(!CORNER_LENGTHS.with(|m| m.borrow().lengths.contains_key(&first)), "the least recently asked gone");
    }

}
