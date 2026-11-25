//! A border with rounded corners whose sides are not one solid colour (dashed, dotted, double, groove, ridge, inset,
//! outset, or colours that differ per side), rasterized here as Chromium's BoxBorderPainter draws it, since the draw list
//! has rectangles and uniform rings only: the C# host's `LilyRoundedBorder`, line for line (its comments say why).
//!
//! - The ring between the border box and the box inset by the widths, each inner corner's radius its outer radius less
//!   the two widths beside it (elliptical when they differ).
//! - Each side its part of the ring cut by the line from the outer corner to the inner one (ClipBorderSidePolygon).
//! - Dashes and dots along the border's centre line (the box inset by half the widths), clockwise from the start of the
//!   top side, their gap fitted to the closed path (StrokeData::SelectBestDashGap, on the path's length and the side's
//!   width as integers): dashes 3 widths long and 2 apart (2 and 1 from 3 px), butt ended; wider dots round, a dot and a
//!   gap as long as the width; dots up to 3 px squares as long as wide, one width apart, not fitted.
//! - Double and two-tone sides in bands of the ring: a third outside and a third inside, two halves.
//!
//! Each pixel's coverage is sampled 8 by 8; the pixels are drawn as runs of one-pixel rows, cached by geometry.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::rc::Rc;

use crate::draw::{DrawList, Rect};
use crate::page::{BorderLine, BorderSide, BorderSides};

const SAMPLES: i32 = 8;
const ARC_STEPS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    /// Width, height, the widths (top, right, bottom, left), the radii (top-left, top-right, bottom-right, bottom-left).
    bits: [u32; 10],
    sides: [(u8, u32, u32); 4],
}

#[derive(Clone, Copy)]
struct Run {
    x: i32,
    y: i32,
    len: i32,
    rgba: u32,
}

/// A border is rasterized only when what must be sampled of it is at most this many device pixels (its box less what is
/// surely inside its inner box: `raster_cost`; each pixel 64 samples, about a microsecond): a card of 1,900 by 1,000
/// rounded by 8, a circle of 256. A larger one is drawn with square corners by its caller (a renderer that draws shapes
/// never comes here: the step 2 verification's E4, where a double border of 4,000 px took 15 to 19 s and one of 1e6 px
/// never ended).
pub const RASTER_AREA_MAX: f32 = 65536.0;

/// The device pixels a frame may sample for borders not rasterized yet (`DrawList::raster_budget`): any one border
/// within `RASTER_AREA_MAX`, or several small ones; the others wait for the next frame, square cornered meanwhile.
pub const RASTER_WORK_PER_FRAME: u32 = 65536;

/// Rasterized borders kept: at most this many, and this many runs in all; past them the least recently drawn goes, one
/// at a time (emptied at once, a page of more borders than it held rasterized them all again at every frame).
const CACHE_BORDERS: usize = 1024;
const CACHE_RUNS: usize = 1 << 20;

/// Rasterized borders by geometry, each with when it was last drawn.
#[derive(Default)]
struct Rasters {
    borders: HashMap<Key, (Rc<Vec<Run>>, u64)>,
    runs: usize,
    tick: u64,
}

impl Rasters {
    fn get(&mut self, key: &Key) -> Option<Rc<Vec<Run>>> {
        self.tick += 1;
        let now = self.tick;
        self.borders.get_mut(key).map(|entry| {
            entry.1 = now;
            entry.0.clone()
        })
    }

    /// Whether the least recently drawn border was last drawn at `epoch` or before (or there is room): a new one may
    /// take its place without undoing this frame's own.
    fn has_room_since(&self, epoch: u64) -> bool {
        (self.borders.len() < CACHE_BORDERS && self.runs < CACHE_RUNS) || self.borders.values().any(|entry| entry.1 <= epoch)
    }

    fn keep(&mut self, key: Key, runs: Rc<Vec<Run>>) {
        while !self.borders.is_empty() && (self.borders.len() >= CACHE_BORDERS || self.runs + runs.len() > CACHE_RUNS) {
            let Some(oldest) = self.borders.iter().min_by_key(|entry| entry.1 .1).map(|entry| *entry.0) else { break };
            if let Some((gone, _)) = self.borders.remove(&oldest) {
                self.runs -= gone.len();
            }
        }
        self.tick += 1;
        self.runs += runs.len();
        self.borders.insert(key, (runs, self.tick));
    }
}

thread_local! {
    static CACHE: RefCell<Rasters> = RefCell::new(Rasters::default());
}

/// What a border costs to rasterize, in device pixels sampled: its box less the columns skipped in the rows of its inner
/// box (as `rasterize` skips them), and its rows and columns at least.
fn raster_cost(k: &[f32; 10]) -> f32 {
    let (w, h) = (k[0].ceil(), k[1].ceil());
    let in_left = k[5].max(k[6].max(k[9]));
    let in_right = k[0] - k[3].max(k[7].max(k[8]));
    let in_top = k[2].max(k[6].max(k[7]));
    let in_bottom = k[1] - k[4].max(k[9].max(k[8]));
    let skipped = (in_right.floor() - in_left.ceil()).max(0.0) * (in_bottom.floor() - in_top.ceil()).max(0.0);
    (w * h - skipped).max(w + h)
}

/// The border on the border box `rect` (logical pixels) with these widths (top, right, bottom, left) and corner radii
/// (top-left, top-right, bottom-right, bottom-left), in device pixels of `scale`. False when it is not drawn, the caller
/// then drawing it with square corners: too large to rasterize (`RASTER_AREA_MAX`), not rasterized yet and past this
/// frame's work (`DrawList::raster_budget`; another frame is asked for, `DrawList::rasters_wanted`, as long as the cache
/// can hold it beside this frame's others), or its runs past the frame's dashes (`DrawList::dash_budget`, a run a dash:
/// 3,000 identical double circles drew 105 million rectangles a frame).
pub fn rounded_border(list: &mut DrawList, rect: Rect, widths: [f32; 4], radii: [f32; 4], sides: &BorderSides, scale: f32) -> bool {
    // On whole device pixels, as Chromium snaps a border box (and so that a scroll between pixels reuses the raster).
    let px = (rect.x * scale).round_ties_even() as i32;
    let py = (rect.y * scale).round_ties_even() as i32;
    let dims = [
        (rect.w * scale).round_ties_even(),
        (rect.h * scale).round_ties_even(),
        widths[0] * scale,
        widths[1] * scale,
        widths[2] * scale,
        widths[3] * scale,
        radii[0] * scale,
        radii[1] * scale,
        radii[2] * scale,
        radii[3] * scale,
    ];
    let cost = raster_cost(&dims);
    // (Not finite: refused too.)
    if !(cost <= RASTER_AREA_MAX && scale > 0.0) {
        return false;
    }
    let key = Key { bits: dims.map(f32::to_bits), sides: sides.map(|s| (s.line as u8, s.rgba, s.inner_rgba)) };
    let known = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if list.raster_epoch == 0 {
            // What this frame draws is drawn after this.
            cache.tick += 1;
            list.raster_epoch = cache.tick;
        }
        cache.get(&key)
    });
    let runs = match known {
        Some(runs) => runs,
        None => {
            let cost = cost.ceil() as u32;
            if cost > list.raster_budget {
                // Not this frame. Another is asked for only while the cache can hold this border beside the frame's
                // others: a page of more borders than it holds settles with the rest square cornered.
                if !list.rasters_wanted && !list.rasters_given_up {
                    if CACHE.with(|cache| cache.borrow().has_room_since(list.raster_epoch)) {
                        list.rasters_wanted = true;
                    } else {
                        list.rasters_given_up = true;
                    }
                }
                return false;
            }
            list.raster_budget -= cost;
            let runs = Rc::new(rasterize(dims, sides));
            CACHE.with(|cache| cache.borrow_mut().keep(key, runs.clone()));
            runs
        }
    };
    if runs.len() > list.dash_budget as usize {
        return false;
    }
    list.dash_budget -= runs.len() as u32;
    let unit = 1.0 / scale;
    for run in runs.iter() {
        let r = Rect::new((px + run.x) as f32 * unit, (py + run.y) as f32 * unit, run.len as f32 * unit, unit);
        list.rect(r, run.rgba, 0.0, None);
    }
    true
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Dash {
    #[default]
    None,
    Butt,
    Round,
}

#[derive(Clone, Copy, Default)]
struct Pattern {
    kind: Dash,
    length: f32,
    period: f32,
    width: f32,
}

#[derive(Default)]
struct Geometry {
    w: f32,
    h: f32,
    widths: [f32; 4],
    radii: [f32; 4],
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    crx: [f32; 4],
    cry: [f32; 4],
    cx: [f32; 4],
    cy: [f32; 4],
    arcs: [Vec<f32>; 4],
    s_left: f32,
    s_tl: f32,
    s_top: f32,
    s_tr: f32,
    s_right: f32,
    s_br: f32,
    s_bottom: f32,
    s_bl: f32,
    length: f32,
    patterns: [Pattern; 4],
    sides: [BorderSide; 4],
}

fn rasterize(k: [f32; 10], sides: &BorderSides) -> Vec<Run> {
    rasterize_rows(k, sides, true)
}

/// `rasterize`; `skip`: the columns surely inside the inner box are not walked (they show nothing: without it, the same
/// runs, every pixel sampled).
fn rasterize_rows(k: [f32; 10], sides: &BorderSides, skip: bool) -> Vec<Run> {
    let mut g = Geometry {
        w: k[0],
        h: k[1],
        widths: [k[2], k[3], k[4], k[5]],
        radii: [k[6], k[7], k[8], k[9]],
        sides: *sides,
        ..Default::default()
    };
    centre_line(&mut g);
    let mut runs = Vec::new();
    let [t, r, b, l] = g.widths;
    // What is surely inside the inner box (no corner of it reaches there): skipped.
    let in_left = l.max(g.radii[0].max(g.radii[3]));
    let in_right = g.w - r.max(g.radii[1].max(g.radii[2]));
    let in_top = t.max(g.radii[0].max(g.radii[1]));
    let in_bottom = g.h - b.max(g.radii[3].max(g.radii[2]));
    let columns = g.w.ceil() as i32;
    let rows = g.h.ceil() as i32;
    let samples = (SAMPLES * SAMPLES) as f32;
    // The columns surely inside the inner box, in the rows that are: [inner_from, inner_to), walked by no row of them (a
    // box of 1e6 px with a hairline border walked a million million pixels to sample a few).
    let inner_from = (in_left.ceil() as i32).clamp(0, columns);
    let inner_to = (in_right.floor() as i32).clamp(0, columns);
    for y in 0..rows {
        let (y0, y1) = (y as f32, y as f32 + 1.0);
        let spans = if skip && y0 >= in_top && y1 <= in_bottom && inner_to > inner_from {
            [(0, inner_from), (inner_to, columns)]
        } else {
            [(0, columns), (columns, columns)]
        };
        for (from, to) in spans {
            let mut run_start = -1;
            let mut run_rgba = 0u32;
            for x in from..to {
                let x0 = x as f32;
                let mut rgba = 0u32;
                let mut p = [0f32; 4];
                for sy in 0..SAMPLES {
                    let sample_y = y0 + (sy as f32 + 0.5) / SAMPLES as f32;
                    for sx in 0..SAMPLES {
                        let c = sample(&g, x0 + (sx as f32 + 0.5) / SAMPLES as f32, sample_y);
                        let a = (c & 0xFF) as f32 / 255.0;
                        p[0] += (c >> 24) as f32 * a;
                        p[1] += ((c >> 16) & 0xFF) as f32 * a;
                        p[2] += ((c >> 8) & 0xFF) as f32 * a;
                        p[3] += a;
                    }
                }
                if p[3] > 0.0 {
                    let alpha = p[3] / samples;
                    let a = (alpha * 255.0).round_ties_even() as u32;
                    if a > 0 {
                        let red = (p[0] / p[3]).round_ties_even() as u32;
                        let green = (p[1] / p[3]).round_ties_even() as u32;
                        let blue = (p[2] / p[3]).round_ties_even() as u32;
                        rgba = red << 24 | green << 16 | blue << 8 | a;
                    }
                }
                if run_start >= 0 && rgba != run_rgba {
                    if run_rgba != 0 {
                        runs.push(Run { x: run_start, y, len: x - run_start, rgba: run_rgba });
                    }
                    run_start = -1;
                }
                if run_start < 0 {
                    (run_start, run_rgba) = (x, rgba);
                }
            }
            if run_start >= 0 && run_rgba != 0 {
                runs.push(Run { x: run_start, y, len: to - run_start, rgba: run_rgba });
            }
        }
    }
    runs
}

// The colour a point of the border box shows (0: none): in the ring, its side's, within its dashes or bands.
fn sample(g: &Geometry, x: f32, y: f32) -> u32 {
    let [t, r, b, l] = g.widths;
    if !inside(g, x, y, 0.0, 0.0, 0.0, 0.0) || inside(g, x, y, t, r, b, l) {
        return 0;
    }
    let side = side_of(g, x, y);
    let s = g.sides[side];
    let w = g.widths[side];
    if w <= 0.0 {
        return 0;
    }
    match s.line {
        BorderLine::TwoTone => {
            let half = |v: f32| (v / 2.0).round_ties_even();
            if inside(g, x, y, half(t), half(r), half(b), half(l)) { s.inner_rgba } else { s.rgba }
        }
        BorderLine::Double if w >= 3.0 => {
            let third = |v: f32| (v / 3.0).round_ties_even();
            let outer = !inside(g, x, y, third(t), third(r), third(b), third(l));
            let inner = inside(g, x, y, t - third(t), r - third(r), b - third(b), l - third(l));
            if outer || inner { s.rgba } else { 0 }
        }
        BorderLine::Dashed | BorderLine::Dotted => {
            if in_dash(g, side, x, y) {
                s.rgba
            } else {
                0
            }
        }
        _ => s.rgba,
    }
}

// Whether a point is inside the border box inset by these amounts (top, right, bottom, left), each corner's radius less
// the two insets beside it.
#[allow(clippy::too_many_arguments)]
fn inside(g: &Geometry, x: f32, y: f32, t: f32, r: f32, b: f32, l: f32) -> bool {
    let (x0, y0, x1, y1) = (l, t, g.w - r, g.h - b);
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let corner = |radius: f32, beside: f32, above: f32| ((radius - beside).max(0.0), (radius - above).max(0.0));
    let (rx, ry, cx, cy);
    let (a, c) = corner(g.radii[0], l, t);
    if x < x0 + a && y < y0 + c {
        (rx, ry, cx, cy) = (a, c, x0 + a, y0 + c);
    } else {
        let (a, c) = corner(g.radii[1], r, t);
        if x > x1 - a && y < y0 + c {
            (rx, ry, cx, cy) = (a, c, x1 - a, y0 + c);
        } else {
            let (a, c) = corner(g.radii[2], r, b);
            if x > x1 - a && y > y1 - c {
                (rx, ry, cx, cy) = (a, c, x1 - a, y1 - c);
            } else {
                let (a, c) = corner(g.radii[3], l, b);
                if x < x0 + a && y > y1 - c {
                    (rx, ry, cx, cy) = (a, c, x0 + a, y1 - c);
                } else {
                    return true;
                }
            }
        }
    }
    let dx = (x - cx) / rx;
    let dy = (y - cy) / ry;
    dx * dx + dy * dy <= 1.0
}

// The side a point of the ring belongs to (0 top, 1 right, 2 bottom, 3 left): its quarter of the box, then the line from
// the box's corner to the inner box's corner.
fn side_of(g: &Geometry, x: f32, y: f32) -> usize {
    let [t, r, b, l] = g.widths;
    if y < g.h / 2.0 {
        if x < g.w / 2.0 {
            if l * y < t * x { 0 } else { 3 }
        } else if r * y < t * (g.w - x) {
            0
        } else {
            1
        }
    } else if x < g.w / 2.0 {
        if l * (g.h - y) < b * x { 2 } else { 3 }
    } else if r * (g.h - y) < b * (g.w - x) {
        2
    } else {
        1
    }
}

/// How far inside a side's outer edge the centre line runs, for a width in device pixels: half of it in whole pixels,
/// rounded down, as Chromium has it (BoxBorderPainter::CenterOutsets gives integer outsets, so half a width of 3 is 1:
/// core/paint/box_border_painter.cc @158.0.8127.100): 1 px for a border of 3, the outer edge itself for one of 1. Half
/// the width itself put a dotted or dashed border of an odd width out of step with Edge towards the end of its path
/// (seen by superposing: the dots of a 3 px border 2 to 3 px off along its left side and top-left corner).
fn centre_inset(width: f32) -> f32 {
    (width * 0.5 + 0.001).floor().max(0.0)
}

// The centre line (the box inset by `centre_inset` of each width), measured from the bottom of its left side round to it
// again (the dashes start at the top side: in_dash), its pieces' lengths, and each dashed or dotted side's pattern on it.
fn centre_line(g: &mut Geometry) {
    let [t, r, b, l] = g.widths.map(centre_inset);
    (g.x0, g.y0, g.x1, g.y1) = (l, t, g.w - r, g.h - b);
    let beside = [l, r, r, l];
    let above = [t, t, b, b];
    for c in 0..4 {
        g.crx[c] = (g.radii[c] - beside[c]).max(0.0);
        g.cry[c] = (g.radii[c] - above[c]).max(0.0);
    }
    (g.cx[0], g.cy[0]) = (g.x0 + g.crx[0], g.y0 + g.cry[0]);
    (g.cx[1], g.cy[1]) = (g.x1 - g.crx[1], g.y0 + g.cry[1]);
    (g.cx[2], g.cy[2]) = (g.x1 - g.crx[2], g.y1 - g.cry[2]);
    (g.cx[3], g.cy[3]) = (g.x0 + g.crx[3], g.y1 - g.cry[3]);
    for c in 0..4 {
        g.arcs[c] = arc_table(g.crx[c], g.cry[c], c == 0 || c == 2);
    }
    let left = (g.cy[3] - g.cy[0]).max(0.0);
    let top = (g.cx[1] - g.cx[0]).max(0.0);
    let right = (g.cy[2] - g.cy[1]).max(0.0);
    let bottom = (g.cx[2] - g.cx[3]).max(0.0);
    g.s_left = 0.0;
    g.s_tl = left;
    g.s_top = g.s_tl + g.arcs[0][ARC_STEPS];
    g.s_tr = g.s_top + top;
    g.s_right = g.s_tr + g.arcs[1][ARC_STEPS];
    g.s_br = g.s_right + right;
    g.s_bottom = g.s_br + g.arcs[2][ARC_STEPS];
    g.s_bl = g.s_bottom + bottom;
    g.length = g.s_bl + g.arcs[3][ARC_STEPS];
    for side in 0..4 {
        g.patterns[side] = pattern_of(g.sides[side].line, g.widths[side], g.length);
    }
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

fn arc_at(table: &[f32], angle: f32) -> f32 {
    let at = angle.clamp(0.0, PI / 2.0) / (PI / 2.0) * ARC_STEPS as f32;
    let i = (ARC_STEPS - 1).min(at as usize);
    table[i] + (table[i + 1] - table[i]) * (at - i as f32)
}

fn angle_at(table: &[f32], length: f32) -> f32 {
    let mut i = 0;
    while i < ARC_STEPS - 1 && table[i + 1] < length {
        i += 1;
    }
    let span = table[i + 1] - table[i];
    let f = if span > 0.0 { ((length - table[i]) / span).clamp(0.0, 1.0) } else { 0.0 };
    (i as f32 + f) / ARC_STEPS as f32 * (PI / 2.0)
}

// A dashed or dotted side's pattern on a closed path this long (Chromium's StrokeData on integers: the path's length and
// the side's width truncated); a path too short for two dashes is drawn solid.
fn pattern_of(line: BorderLine, width: f32, path_length: f32) -> Pattern {
    if !matches!(line, BorderLine::Dashed | BorderLine::Dotted) || width <= 0.0 {
        return Pattern::default();
    }
    let length = path_length as i32 as f32;
    let thickness = (width as i32).max(1) as f32;
    if line == BorderLine::Dotted && width > 3.0 {
        let spacing = best_gap(length, width, width) + width;
        return Pattern { kind: Dash::Round, length: 0.0, period: spacing, width };
    }
    if line == BorderLine::Dotted {
        return if length <= thickness * 2.0 {
            Pattern::default()
        } else {
            Pattern { kind: Dash::Butt, length: thickness, period: 2.0 * thickness, width }
        };
    }
    let dash = thickness * if thickness >= 3.0 { 2.0 } else { 3.0 };
    let gap = thickness * if thickness >= 3.0 { 1.0 } else { 2.0 };
    if length <= dash * 2.0 {
        return Pattern::default();
    }
    Pattern { kind: Dash::Butt, length: dash, period: dash + best_gap(length, dash, gap), width }
}

// StrokeData::SelectBestDashGap on a closed path: as many gaps as dashes, the count whose gap is nearest the wanted one.
fn best_gap(length: f32, dash: f32, gap: f32) -> f32 {
    let fewer = (length / (dash + gap)).floor();
    let more = fewer + 1.0;
    let fewer_gap = if fewer > 0.0 { (length - fewer * dash) / fewer } else { length };
    let more_gap = (length - more * dash) / more;
    if more_gap <= 0.0 || (fewer_gap - gap).abs() < (more_gap - gap).abs() { fewer_gap } else { more_gap }
}

// Whether a point of a dashed or dotted side is in one of its dashes or dots.
fn in_dash(g: &Geometry, side: usize, x: f32, y: f32) -> bool {
    let p = g.patterns[side];
    if p.kind == Dash::None {
        return true;
    }
    // The pattern starts where Chromium's path does: at the start of the top side, going clockwise.
    let s = (path_position(g, side, x, y) - g.s_top + g.length) % g.length;
    if p.kind == Dash::Butt {
        return s % p.period < p.length;
    }
    let half = p.width / 2.0;
    let k = (s / p.period).round_ties_even() as i32;
    for d in -1..=1 {
        let (cx, cy) = point_at(g, ((k + d) as f32 * p.period + g.s_top) % g.length);
        let (dx, dy) = (x - cx, y - cy);
        if dx * dx + dy * dy <= half * half {
            return true;
        }
    }
    false
}

// How far along the centre line, from its start, the point of the ring is (the foot of its normal on that line).
fn path_position(g: &Geometry, side: usize, x: f32, y: f32) -> f32 {
    if x < g.cx[0] && y < g.cy[0] {
        return g.s_tl + arc_at(&g.arcs[0], angle((g.cy[0] - y) / safe(g.cry[0]), (g.cx[0] - x) / safe(g.crx[0])));
    }
    if x > g.cx[1] && y < g.cy[1] {
        return g.s_tr + arc_at(&g.arcs[1], angle((x - g.cx[1]) / safe(g.crx[1]), (g.cy[1] - y) / safe(g.cry[1])));
    }
    if x > g.cx[2] && y > g.cy[2] {
        return g.s_br + arc_at(&g.arcs[2], angle((y - g.cy[2]) / safe(g.cry[2]), (x - g.cx[2]) / safe(g.crx[2])));
    }
    if x < g.cx[3] && y > g.cy[3] {
        return g.s_bl + arc_at(&g.arcs[3], angle((g.cx[3] - x) / safe(g.crx[3]), (y - g.cy[3]) / safe(g.cry[3])));
    }
    let s = match side {
        0 => g.s_top + (x - g.cx[0]),
        1 => g.s_right + (y - g.cy[1]),
        2 => g.s_bottom + (g.cx[2] - x),
        _ => g.s_left + (g.cy[3] - y),
    };
    (s % g.length + g.length) % g.length
}

fn safe(radius: f32) -> f32 {
    if radius > 0.0 { radius } else { 1e-6 }
}

fn angle(along: f32, across: f32) -> f32 {
    along.max(0.0).atan2(across.max(0.0))
}

// The point of the centre line this far along it.
fn point_at(g: &Geometry, s: f32) -> (f32, f32) {
    if s < g.s_tl {
        return (g.x0, g.cy[3] - s);
    }
    if s < g.s_top {
        let a = angle_at(&g.arcs[0], s - g.s_tl);
        return (g.cx[0] - g.crx[0] * a.cos(), g.cy[0] - g.cry[0] * a.sin());
    }
    if s < g.s_tr {
        return (g.cx[0] + (s - g.s_top), g.y0);
    }
    if s < g.s_right {
        let a = angle_at(&g.arcs[1], s - g.s_tr);
        return (g.cx[1] + g.crx[1] * a.sin(), g.cy[1] - g.cry[1] * a.cos());
    }
    if s < g.s_br {
        return (g.x1, g.cy[1] + (s - g.s_right));
    }
    if s < g.s_bottom {
        let a = angle_at(&g.arcs[2], s - g.s_br);
        return (g.cx[2] + g.crx[2] * a.cos(), g.cy[2] + g.cry[2] * a.sin());
    }
    if s < g.s_bl {
        return (g.cx[2] - (s - g.s_bottom), g.y1);
    }
    let a = angle_at(&g.arcs[3], s - g.s_bl);
    (g.cx[3] - g.crx[3] * a.sin(), g.cy[3] + g.cry[3] * a.cos())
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

    #[test]
    fn thin_dots_are_not_fitted_and_dashes_are() {
        let dots = pattern_of(BorderLine::Dotted, 2.0, 573.07);
        assert!(dots.kind == Dash::Butt && dots.length == 2.0 && dots.period == 4.0);
        // 2 px dashes on a 579 px path: 58 dashes of 6, the gap 3.983.
        let dashes = pattern_of(BorderLine::Dashed, 2.0, 579.7);
        assert!((dashes.period - (6.0 + 231.0 / 58.0)).abs() < 1e-4, "{}", dashes.period);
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

    fn sides(line: BorderLine) -> BorderSides {
        [BorderSide { line, rgba: 0x1234_56FF, inner_rgba: 0x6543_21FF }; 4]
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
        // The rasterizer's line the same: a box of 150 by 90 with a border of 3 round corners of 16.
        let mut g = Geometry { w: 150.0, h: 90.0, widths: [3.0; 4], radii: [16.0; 4], sides: sides(BorderLine::Dotted), ..Default::default() };
        centre_line(&mut g);
        assert_eq!((g.x0, g.y0, g.x1, g.y1, g.crx, g.cry), (1.0, 1.0, 149.0, 89.0, [15.0; 4], [15.0; 4]));
        assert!((g.length - (2.0 * 118.0 + 2.0 * 58.0 + 4.0 * quarter_ellipse(15.0, 15.0))).abs() < 1.5, "{}", g.length);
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

    #[test]
    fn the_inner_boxs_columns_are_skipped_for_the_same_runs() {
        let mut next = numbers(7);
        for case in 0..80 {
            let (w, h) = ((6.0 + next() * 90.0).round(), (6.0 + next() * 60.0).round());
            let mut widths = [0f32; 4];
            let mut radii = [0f32; 4];
            for i in 0..4 {
                widths[i] = if next() < 0.2 { 0.0 } else { (next() * 9.0).round().min(w / 2.0).min(h / 2.0) };
                radii[i] = if next() < 0.2 { 0.0 } else { (next() * 40.0).min(w / 2.0).min(h / 2.0) };
            }
            let line = [BorderLine::Solid, BorderLine::Dashed, BorderLine::Dotted, BorderLine::Double, BorderLine::TwoTone][case % 5];
            let k = [w, h, widths[0], widths[1], widths[2], widths[3], radii[0], radii[1], radii[2], radii[3]];
            let runs = |skip: bool| rasterize_rows(k, &sides(line), skip).iter().map(|r| (r.x, r.y, r.len, r.rgba)).collect::<Vec<_>>();
            assert_eq!(runs(true), runs(false), "case {case}: {k:?} {line:?}");
        }
    }

    #[test]
    fn a_border_is_rasterized_within_its_bounds_or_not_drawn() {
        let double = sides(BorderLine::Double);
        // A card: drawn, its work charged once, its runs each time it is drawn.
        let mut list = DrawList::new();
        let card = Rect::new(10.0, 10.0, 300.0, 200.0);
        assert!(rounded_border(&mut list, card, [6.0; 4], [8.0; 4], &double, 1.0));
        let runs = list.items.len();
        let spent = RASTER_WORK_PER_FRAME - list.raster_budget;
        assert!(runs > 100 && spent > 0 && spent as f32 <= 300.0 * 200.0 - 284.0 * 184.0, "{runs} runs, {spent} px");
        assert_eq!(list.dash_budget, crate::paint::DASHES_PER_FRAME - runs as u32);
        assert!(rounded_border(&mut list, card, [6.0; 4], [8.0; 4], &double, 1.0));
        assert_eq!((RASTER_WORK_PER_FRAME - list.raster_budget, list.items.len()), (spent, 2 * runs), "kept: not rasterized again");
        // Too large to rasterize at all (the verification's E4: 15 s for the circle, no end for the boxes), or no numbers:
        // nothing drawn, nothing spent, nothing asked.
        let refused = [
            (Rect::new(0.0, 0.0, 4000.0, 4000.0), 2000.0, 1.0),
            (Rect::new(0.0, 0.0, 1e6, 1e6), 8.0, 1.0),
            (Rect::new(0.0, 0.0, 1e6, 3.0), 1.0, 1.0),
            (Rect::new(0.0, 0.0, 1e9, 1e9), 5e8, 1.0),
            (Rect::new(0.0, 0.0, f32::NAN, 10.0), 4.0, 1.0),
            (Rect::new(0.0, 0.0, 50.0, 50.0), 4.0, f32::NAN),
            (Rect::new(0.0, 0.0, 50.0, 50.0), 4.0, 0.0),
            (Rect::new(0.0, 0.0, 50.0, 50.0), 4.0, 1e30),
        ];
        for (rect, radius, scale) in refused {
            let before = (list.items.len(), list.raster_budget, list.rasters_wanted);
            assert!(!rounded_border(&mut list, rect, [6.0, 0.001, 6.0, 0.001], [radius; 4], &double, scale), "{rect:?}");
            assert_eq!((list.items.len(), list.raster_budget, list.rasters_wanted), before, "{rect:?}");
        }
        // Past the frame's work: not drawn this frame, another asked for; the next one goes on from what is kept.
        let circles = |list: &mut DrawList| {
            (0..40).filter(|&k| rounded_border(list, Rect::new(0.0, 0.0, 100.0 + k as f32, 100.0 + k as f32), [3.0; 4], [(100.0 + k as f32) / 2.0; 4], &double, 1.0)).count()
        };
        let mut list = DrawList::new();
        let first = circles(&mut list);
        assert!((3..=6).contains(&first), "{first}");
        assert!(list.rasters_wanted && !list.rasters_given_up);
        list.clear();
        assert!(!list.rasters_wanted && list.raster_budget == RASTER_WORK_PER_FRAME && list.raster_epoch == 0);
        let second = circles(&mut list);
        assert!(second > first && second <= 2 * first + 1, "{first} then {second}");
        // Its runs past the frame's dashes: not drawn (3,000 identical double circles drew 105 million rectangles).
        let mut list = DrawList::new();
        let drawn = (0..3000).filter(|_| rounded_border(&mut list, Rect::new(0.0, 0.0, 200.0, 200.0), [3.0; 4], [100.0; 4], &double, 1.0)).count();
        assert!(drawn > 10 && drawn < 3000, "{drawn}");
        assert!(list.items.len() <= crate::paint::DASHES_PER_FRAME as usize, "{}", list.items.len());
        assert!(!list.rasters_wanted, "nothing a later frame would draw");
    }

    #[test]
    fn rasters_kept_let_the_least_recently_drawn_go_one_at_a_time() {
        let key = |k: u32| Key { bits: [k; 10], sides: [(0, 0, 0); 4] };
        let runs = |n: usize| Rc::new(vec![Run { x: 0, y: 0, len: 1, rgba: 0xFF }; n]);
        let mut cache = Rasters::default();
        assert!(cache.has_room_since(0));
        for k in 0..CACHE_BORDERS as u32 {
            cache.keep(key(k), runs(2));
        }
        // Full of borders drawn since 0: no room for another beside them; since now, all of them may go.
        assert!(!cache.has_room_since(0));
        assert!(cache.has_room_since(cache.tick));
        // The first drawn again: the second is the least recently drawn, and goes alone.
        assert!(cache.get(&key(0)).is_some());
        cache.keep(key(5000), runs(2));
        assert_eq!((cache.borders.len(), cache.runs), (CACHE_BORDERS, 2 * CACHE_BORDERS));
        assert!(cache.get(&key(1)).is_none() && cache.get(&key(0)).is_some() && cache.get(&key(2)).is_some() && cache.get(&key(5000)).is_some());
        // Its runs bounded too: a large one takes the place of as many as it needs, the most recent kept.
        cache.keep(key(6000), runs(CACHE_RUNS - 100));
        assert!(cache.runs <= CACHE_RUNS && cache.borders.len() == 51, "{} runs, {} borders", cache.runs, cache.borders.len());
        assert!(cache.get(&key(5000)).is_some() && cache.get(&key(6000)).is_some());
    }
}
