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

thread_local! {
    // Rasterized borders by geometry.
    static CACHE: RefCell<HashMap<Key, Rc<Vec<Run>>>> = RefCell::new(HashMap::new());
}

/// The border on the border box `rect` (logical pixels) with these widths (top, right, bottom, left) and corner radii
/// (top-left, top-right, bottom-right, bottom-left), in device pixels of `scale`.
pub fn rounded_border(list: &mut DrawList, rect: Rect, widths: [f32; 4], radii: [f32; 4], sides: &BorderSides, scale: f32) {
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
    let key = Key { bits: dims.map(f32::to_bits), sides: sides.map(|s| (s.line as u8, s.rgba, s.inner_rgba)) };
    let runs = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(runs) = cache.get(&key) {
            return runs.clone();
        }
        if cache.len() >= 512 {
            cache.clear();
        }
        let runs = Rc::new(rasterize(dims, sides));
        cache.insert(key, runs.clone());
        runs
    });
    let unit = 1.0 / scale;
    for run in runs.iter() {
        let r = Rect::new((px + run.x) as f32 * unit, (py + run.y) as f32 * unit, run.len as f32 * unit, unit);
        list.rect(r, run.rgba, 0.0, None);
    }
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
    for y in 0..rows {
        let (y0, y1) = (y as f32, y as f32 + 1.0);
        let mut run_start = -1;
        let mut run_rgba = 0u32;
        for x in 0..columns {
            let (x0, x1) = (x as f32, x as f32 + 1.0);
            let mut rgba = 0u32;
            if !(x0 >= in_left && x1 <= in_right && y0 >= in_top && y1 <= in_bottom) {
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
            runs.push(Run { x: run_start, y, len: columns - run_start, rgba: run_rgba });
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

// The centre line (the box inset by half the widths), measured from the bottom of its left side round to it again (the
// dashes start at the top side: in_dash), its pieces' lengths, and each dashed or dotted side's pattern on it.
fn centre_line(g: &mut Geometry) {
    let [t, r, b, l] = g.widths;
    (g.x0, g.y0, g.x1, g.y1) = (l / 2.0, t / 2.0, g.w - r / 2.0, g.h - b / 2.0);
    let beside = [l / 2.0, r / 2.0, r / 2.0, l / 2.0];
    let above = [t / 2.0, t / 2.0, b / 2.0, b / 2.0];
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

/// The lengths of a border's four corners along its centre line (the box inset by half the widths: top, right, bottom,
/// left), top-left, top-right, bottom-right, bottom-left, as Skia measures them (`arc_table`'s chords): what the UI
/// shader's mode 11 places a dashed or dotted border's pattern with, as this file's rasterizer does. Kept by radii.
pub fn centre_line_corners(widths: [f32; 4], rx: [f32; 4], ry: [f32; 4]) -> [f32; 4] {
    let [t, r, b, l] = widths;
    let beside = [l / 2.0, r / 2.0, r / 2.0, l / 2.0];
    let above = [t / 2.0, t / 2.0, b / 2.0, b / 2.0];
    std::array::from_fn(|c| corner_length((rx[c] - beside[c]).max(0.0), (ry[c] - above[c]).max(0.0), c == 0 || c == 2))
}

thread_local! {
    /// Corners' lengths by their radii's bits and direction (a page's few radii; let go past 4,096).
    static CORNER_LENGTHS: RefCell<HashMap<(u32, u32, bool), f32>> = RefCell::new(HashMap::new());
}

/// A quarter ellipse's whole length as `arc_table` measures it (its last entry), kept.
fn corner_length(rx: f32, ry: f32, from_vertical: bool) -> f32 {
    if !(rx > 0.0 && ry > 0.0 && rx.is_finite() && ry.is_finite()) {
        return 0.0;
    }
    let key = (rx.to_bits(), ry.to_bits(), from_vertical);
    if let Some(known) = CORNER_LENGTHS.with(|m| m.borrow().get(&key).copied()) {
        return known;
    }
    let length = arc_table(rx, ry, from_vertical)[ARC_STEPS];
    CORNER_LENGTHS.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() >= 4096 {
            m.clear();
        }
        m.insert(key, length);
    });
    length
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
