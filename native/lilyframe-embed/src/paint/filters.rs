//! A layer's filter, step by step, on its picture: colour matrices, blurs, shadows, depth. Each step gives a picture of
//! eight bits, as the renderer's passes from target to target do.
//!
//! A step's picture has bounds of its own: what the steps after it can still show, and what it can reach. So a shadow cast
//! ten thousand pixels away from what casts it costs their two sizes, not the distance between them.
//!
//! The blur is the shader's Gaussian (its weights out to three deviations, 384 pixels at most), taken as it is up to a
//! deviation of 8 pixels (49 weights a pixel each way). Beyond, a line is first averaged by cells of 2, 4, 8 or 16 pixels,
//! 4 to 8 of them to a deviation (more past 128); the Gaussian is taken on the cells, its spread less that of a cell, and a
//! smooth curve drawn through them (Catmull and Rom's: a straight line would be half a level off at the worst).
//! What the tests measure of the difference, before rounding: 0.3 of a level at most up to a deviation of 200 pixels, 0.6 at
//! 900 (a kernel cut at 384 pixels is nearly a box).

use super::crew::share_out;
use super::pixel::{
    Area, NOWHERE, Picture, Scratch, View, channels, is_empty, join, meet, moved, over, packed, pixels_in, scaled,
};
use lilyframe_host::draw::{FilterOp, FilterOpKind, NodeFilter};
use std::ops::Range;

/// The farthest a blur reaches each way (the shader's).
const MOST_REACH: i32 = 384;
/// The largest cells a line is averaged by.
const MOST_CELL: i32 = 16;

/// One step, its lengths in device pixels.
#[derive(Debug, PartialEq)]
pub enum Step {
    Matrix([f32; 12]),
    Blur(f32),
    /// The picture's shadows, the first on top; the picture itself over them (`keep`), or only them.
    Shadows {
        of: Vec<Shadow>,
        keep: bool,
    },
    /// The picture beside itself, in the shade, doubled at each of `by`; then at an alpha; then the picture over them.
    Depth {
        by: Vec<(i32, i32)>,
        light: [f32; 3],
        alpha: u32,
    },
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Shadow {
    pub sigma: f32,
    pub by: (i32, i32),
    /// Straight 0xRRGGBBAA.
    pub rgba: u32,
}

fn reach(sigma: f32) -> i32 {
    if sigma > 0.0 { ((3.0 * sigma).ceil() as i32).min(MOST_REACH) } else { 0 }
}

/// Finite, or nothing.
pub fn sane(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// A filter's steps for a layer whose matrix is `m`, at `scale` pixels a CSS pixel, but its last colour matrix, which its
/// picture goes through as it is laid down.
pub fn steps_of(filter: &NodeFilter, m: &[f32; 6], scale: f32) -> (Vec<Step>, Option<[f32; 12]>) {
    if filter.is_color_only() {
        return (Vec::new(), filter.color_matrix().map(|m| m.0));
    }
    let stretch = sane(scale * (m[0] * m[3] - m[1] * m[2]).abs().sqrt());
    let sigma = |op: &FilterOp| sane(op.sigma * stretch).clamp(0.0, 1e4);
    // An offset goes through the layer's matrix, then to whole pixels.
    let pixels = |v: f32| (sane(v).clamp(-1e6, 1e6).round_ties_even()) as i32;
    let far = |op: &FilterOp| ((op.dx * m[0] + op.dy * m[2]) * scale, (op.dx * m[1] + op.dy * m[3]) * scale);
    let shadow = |op: &FilterOp| {
        let (x, y) = far(op);
        Shadow { sigma: sigma(op), by: (pixels(x), pixels(y)), rgba: op.rgba }
    };
    let mut steps = Vec::new();
    for op in &filter.ops {
        match op.kind {
            FilterOpKind::Matrix => steps.push(Step::Matrix(op.matrix.0)),
            FilterOpKind::Blur if sigma(op) > 0.0 => steps.push(Step::Blur(sigma(op))),
            FilterOpKind::Blur | FilterOpKind::Apart => {}
            FilterOpKind::DropShadow => steps.push(Step::Shadows { of: vec![shadow(op)], keep: true }),
            // Text shadows next to one another are of the same picture.
            FilterOpKind::TextShadow => match steps.last_mut() {
                Some(Step::Shadows { of, keep: false }) => of.push(shadow(op)),
                _ => steps.push(Step::Shadows { of: vec![shadow(op)], keep: false }),
            },
            FilterOpKind::Depth => {
                let ((x, y), times) = (far(op), op.doublings().clamp(1, 16));
                let part = |n: usize| (1u32 << n) as f32 / ((1u32 << times) - 1) as f32;
                let by = (0..times).map(|n| (pixels(x * part(n)), pixels(y * part(n)))).collect();
                let light = [8, 16, 24].map(|shift| ((op.rgba >> shift) & 0xFF) as f32 / 255.0);
                steps.push(Step::Depth { by, light, alpha: op.rgba & 0xFF });
            }
        }
    }
    let last = match steps.last() {
        Some(Step::Matrix(m)) => Some(*m),
        _ => None,
    };
    if last.is_some() {
        steps.pop();
    }
    (steps, last)
}

impl Step {
    /// What it needs of the picture before it to show `need` of its own.
    fn before(&self, need: &Area) -> Area {
        match self {
            Step::Matrix(_) => *need,
            Step::Blur(sigma) => moved(need, (0, 0), reach(*sigma)),
            Step::Shadows { of, keep } => {
                let own = if *keep { *need } else { NOWHERE };
                of.iter().fold(own, |all, s| join(&all, &moved(need, (-s.by.0, -s.by.1), reach(s.sigma))))
            }
            Step::Depth { by, .. } => {
                let (x, y) = whole_depth(by);
                join(need, &moved(need, (-x, -y), 0))
            }
        }
    }

    /// Where its picture can be, that before it being in `from`.
    fn after(&self, from: &Area) -> Area {
        match self {
            Step::Matrix(_) => *from,
            Step::Blur(sigma) => moved(from, (0, 0), reach(*sigma)),
            Step::Shadows { of, keep } => {
                let own = if *keep { *from } else { NOWHERE };
                of.iter().fold(own, |all, s| join(&all, &moved(from, s.by, reach(s.sigma))))
            }
            Step::Depth { by, .. } => join(from, &moved(from, whole_depth(by), 0)),
        }
    }

    /// The pixels of the largest picture made on its way from one in `from` to its own in `rect`.
    fn largest(&self, from: &Area, rect: &Area) -> u64 {
        let ends = pixels_in(from).max(pixels_in(rect));
        // (A blur's first pass holds all the rows its second one reads.)
        let blur = |sigma: f32, rect: &Area| {
            let rows = rows_across(from, rect, reach(sigma) + MOST_CELL);
            if sigma > 0.0 { pixels_in(&[rect[0], rows.0, rect[2], rows.1]) } else { 0 }
        };
        match self {
            Step::Matrix(_) => ends,
            Step::Blur(sigma) => ends.max(blur(*sigma, rect)),
            Step::Shadows { of, .. } => of.iter().map(|s| blur(s.sigma, &s.unmoved(from, rect))).fold(ends, u64::max),
            // (From where it is to where its last doubling takes it.)
            Step::Depth { by, .. } => {
                let all = join(from, &shifted(from, whole_depth(by)));
                ends.max(meet(&all, &self.before(rect)).map_or(0, |a| pixels_in(&a)))
            }
        }
    }

    /// How many times it goes over its picture, about (what its cost is counted in).
    pub fn passes(&self) -> u64 {
        match self {
            Step::Matrix(_) => 1,
            Step::Blur(_) => 8,
            Step::Shadows { of, .. } => of.len() as u64 * 4,
            Step::Depth { by, .. } => by.len() as u64 * 2,
        }
    }
}

impl Shadow {
    /// Where it is, before it is moved by its offset, that of a picture in `from` of which `rect` is wanted.
    fn unmoved(&self, from: &Area, rect: &Area) -> Area {
        let back = moved(rect, (-self.by.0, -self.by.1), 0);
        meet(&moved(from, (0, 0), reach(self.sigma)), &back).unwrap_or(NOWHERE)
    }
}

/// The rows of a picture in `from` that weigh on those of `rect`, `reach` each way.
fn rows_across(from: &Area, rect: &Area, reach: i32) -> (i32, i32) {
    let first = from[1].max(rect[1] - reach);
    (first, from[3].min(rect[3] + reach).max(first))
}

fn whole_depth(by: &[(i32, i32)]) -> (i32, i32) {
    by.iter().fold((0, 0), |all, b| (all.0 + b.0, all.1 + b.1))
}

/// What of the picture before each step can still show in `need`, the picture after the last; `need` itself last.
pub fn needs(steps: &[Step], need: Area) -> Vec<Area> {
    let mut all = vec![need; steps.len() + 1];
    for (k, step) in steps.iter().enumerate().rev() {
        all[k] = step.before(&all[k + 1]);
    }
    all
}

/// Where the last step's picture is, the first one's being in `source`; the most pixels a picture on the way holds; and
/// the pixels gone over in all.
pub fn extent(steps: &[Step], needs: &[Area], source: Area) -> (Area, u64, u64) {
    let (mut at, mut most, mut work) = (source, pixels_in(&source), 0u64);
    for (step, need) in steps.iter().zip(needs.iter().skip(1)) {
        let rect = meet(&step.after(&at), need).unwrap_or(NOWHERE);
        let largest = step.largest(&at, &rect);
        most = most.max(largest);
        work = work.saturating_add(largest.saturating_mul(step.passes()));
        at = rect;
    }
    (at, most, work)
}

/// Takes a picture through the steps. `mirrored`: each step's picture stays where the first one is, what is past its edges
/// is its reflection (a backdrop's, blurred with nothing of what is around its box); otherwise nothing is there.
pub fn run(steps: &[Step], needs: &[Area], mut picture: Picture, mirrored: bool, crew: usize, scratch: &mut Scratch) -> Picture {
    for (step, need) in steps.iter().zip(needs.iter().skip(1)) {
        let rect = if mirrored { picture.rect } else { meet(&step.after(&picture.rect), need).unwrap_or(NOWHERE) };
        let next = match step {
            Step::Matrix(m) => {
                through_matrix(&mut picture.px, m);
                continue;
            }
            Step::Blur(sigma) => blurred(&picture.view(), *sigma, rect, mirrored, None, crew, scratch),
            Step::Shadows { of, keep } => {
                let mut on = scratch.picture(rect);
                for shadow in of.iter().rev() {
                    let at = if mirrored { picture.rect } else { shadow.unmoved(&picture.rect, &rect) };
                    let mut cast = blurred(&picture.view(), shadow.sigma, at, mirrored, Some(shadow.rgba), crew, scratch);
                    cast.rect = shifted(&cast.rect, shadow.by);
                    lay(&mut on, &cast);
                    scratch.give_back(cast);
                }
                if *keep {
                    lay(&mut on, &picture);
                }
                on
            }
            Step::Depth { by, light, alpha } => {
                let mut side = scratch.picture(picture.rect);
                lay(&mut side, &picture);
                let [b, g, r] = *light;
                side.px.iter_mut().filter(|p| **p != 0).for_each(|p| {
                    let c = channels(*p);
                    *p = packed([c[0] * b, c[1] * g, c[2] * r, c[3]]);
                });
                let all = if mirrored { picture.rect } else { step.before(&rect) };
                for by in by {
                    let there = shifted(&side.rect, *by);
                    let on = if mirrored { all } else { meet(&join(&side.rect, &there), &all).unwrap_or(NOWHERE) };
                    let mut on = scratch.picture(on);
                    let here = std::mem::replace(&mut side.rect, there);
                    lay(&mut on, &side);
                    side.rect = here;
                    lay(&mut on, &side);
                    scratch.give_back(std::mem::replace(&mut side, on));
                }
                if *alpha != 255 {
                    side.px.iter_mut().for_each(|p| *p = scaled(*p, *alpha));
                }
                let mut on = scratch.picture(rect);
                lay(&mut on, &side);
                scratch.give_back(side);
                lay(&mut on, &picture);
                on
            }
        };
        scratch.give_back(std::mem::replace(&mut picture, next));
    }
    picture
}

/// An area moved, its size kept.
fn shifted(a: &Area, (dx, dy): (i32, i32)) -> Area {
    let at = |v: i32, d: i32| v.saturating_add(d).clamp(-(1 << 28), 1 << 28);
    let (x, y) = (at(a[0], dx), at(a[1], dy));
    [x, y, x + (a[2] - a[0]), y + (a[3] - a[1])]
}

/// A picture over another, where they meet.
fn lay(on: &mut Picture, picture: &Picture) {
    let Some([x0, y0, x1, y1]) = meet(&on.rect, &picture.rect) else { return };
    let from = picture.view();
    let mut on = on.target();
    for y in y0..y1 {
        let (Some(under), Some(row)) = (on.row(y, x0, x1), from.row(y, x0, x1)) else { return };
        for (under, &p) in under.iter_mut().zip(row) {
            if p != 0 {
                *under = over(*under, p);
            }
        }
    }
}

/// A premultiplied pixel through a colour matrix, as Skia's: its straight colour, clamped, premultiplied again.
#[inline(always)]
pub fn matrixed(p: u32, m: &[f32; 12]) -> [f32; 4] {
    let [b, g, r, a] = channels(p);
    if a <= 0.0 {
        return [0.0; 4];
    }
    let (r, g, b) = (r / a, g / a, b / a);
    let ch = |k: usize| {
        let v = m[k] * r + m[k + 1] * g + m[k + 2] * b + m[k + 3];
        // (Not a number: nothing.)
        if v > 0.0 { v.min(1.0) * a } else { 0.0 }
    };
    [ch(8), ch(4), ch(0), a]
}

pub fn through_matrix(px: &mut [u32], m: &[f32; 12]) {
    let mut last = (0, 0);
    for p in px {
        if *p != last.0 {
            last = (*p, packed(matrixed(*p, m)));
        }
        *p = last.1;
    }
}

/// The weights of a blur along a line of cells of `by` pixels: the middle one, then those each side.
struct Kernel {
    by: i32,
    weights: Vec<f32>,
    /// For each place a pixel has between two cells, the weights of the four around it (Catmull and Rom's curve).
    between: Vec<[f32; 4]>,
}

/// Weights exp(-i² / 2 sigma²), the last ones by how much of their cell is within `edge`; their sum and their spread.
fn gaussian(sigma: f64, edge: f64) -> (Vec<f64>, f64, f64) {
    let count = (edge - 0.5).ceil().max(0.0) as usize;
    let weights: Vec<f64> = (0..=count)
        .map(|i| {
            let i = i as f64;
            (-i * i / (2.0 * sigma * sigma)).exp() * (edge - i + 0.5).clamp(0.0, 1.0)
        })
        .collect();
    let total = weights[0] + 2.0 * weights[1..].iter().sum::<f64>();
    let spread = 2.0 * weights.iter().enumerate().map(|(i, w)| (i * i) as f64 * w).sum::<f64>() / total;
    (weights, total, spread)
}

fn kernel(sigma: f32) -> Kernel {
    let edge = f64::from(reach(sigma)) + 0.5;
    let (weights, total, spread) = gaussian(f64::from(sigma), edge);
    let mut by = 1;
    // (Cut short at 384 pixels, its ends are steps: smaller cells keep them.)
    let most = if sigma > 128.0 { MOST_CELL / 2 } else { MOST_CELL };
    while spread.sqrt() >= 8.0 * f64::from(by) && by < most {
        by *= 2;
    }
    if by == 1 {
        return Kernel { by, weights: weights.iter().map(|w| (w / total) as f32).collect(), between: Vec::new() };
    }
    // Less the cells' own spread (the curve between them has none).
    let d = f64::from(by);
    let wanted = (spread - (d * d - 1.0) / 12.0) / (d * d);
    // (Its spread grows as the square of its deviation, a little less for its ends cut: a few steps settle it.)
    let mut narrower = f64::from(sigma) / d;
    for _ in 0..5 {
        narrower *= (wanted / gaussian(narrower, edge / d).2).sqrt();
    }
    let (weights, total, _) = gaussian(narrower, edge / d);
    let curve = |t: f64| {
        let (t2, t3) = (t * t, t * t * t);
        [2.0 * t2 - t3 - t, 3.0 * t3 - 5.0 * t2 + 2.0, 4.0 * t2 - 3.0 * t3 + t, t3 - t2].map(|w| (w / 2.0) as f32)
    };
    let between = (0..by).map(|k| curve((f64::from(k) + 0.5) / d)).collect();
    // (A cell is the sum of its pixels: divided here.)
    Kernel { by, weights: weights.iter().map(|w| (w / total / d) as f32).collect(), between }
}

/// What a line gives and takes: the pixels it has, those wanted of its blur, and the cells between.
struct Line {
    count: i32,
    wanted: (i32, i32),
    /// The first cell blurred, and how many.
    first: i32,
    cells: usize,
}

impl Kernel {
    fn line(&self, count: i32, wanted: (i32, i32)) -> Line {
        if self.by == 1 {
            return Line { count, wanted, first: wanted.0, cells: (wanted.1 - wanted.0) as usize };
        }
        let cell = |p: i32| (2 * p - (self.by - 1)).div_euclid(2 * self.by);
        let first = cell(wanted.0) - 1;
        Line { count, wanted, first, cells: (cell(wanted.1 - 1) + 3 - first) as usize }
    }

    fn reach(&self) -> usize {
        self.weights.len() - 1
    }

    /// The blur of `out.len()` numbers from `cells`, those of a cell `stride` after those of the one before; `at` the
    /// first of the cells that weigh on the first.
    fn blur(&self, cells: &[f32], at: usize, stride: usize, out: &mut [f32]) {
        let n = out.len();
        let r = self.reach();
        let line = |k: usize| &cells[at + k * stride..at + k * stride + n];
        let w = self.weights[0];
        out.iter_mut().zip(line(r)).for_each(|(o, c)| *o = c * w);
        let mut i = 1;
        while i < r {
            let (a, b, c, d) = (line(r - i), line(r + i), line(r - i - 1), line(r + i + 1));
            let (w, v) = (self.weights[i], self.weights[i + 1]);
            for ((((o, a), b), c), d) in out.iter_mut().zip(a).zip(b).zip(c).zip(d) {
                *o += (a + b) * w + (c + d) * v;
            }
            i += 2;
        }
        if i == r {
            let (a, b, w) = (line(r - i), line(r + i), self.weights[i]);
            out.iter_mut().zip(a).zip(b).for_each(|((o, a), b)| *o += (a + b) * w);
        }
    }
}

impl Line {
    /// The pixels that fall in some of the cells, those that weigh on the wanted ones among them (`reach` more each side,
    /// counted from the first of these): for each, the cell, and the pixel read, none past the edges unless mirrored.
    fn reads(&self, by: i32, reach: usize, mirrored: bool, cells: Range<usize>) -> impl Iterator<Item = (usize, i32)> {
        let (count, start) = (self.count, (self.first - reach as i32) * by);
        let (from, to) = (start + cells.start as i32 * by, start + cells.end as i32 * by);
        let (from, to) = if mirrored { (from, to) } else { (from.max(0), to.min(count)) };
        (from..to.max(from)).map(move |p| {
            let twice = p.rem_euclid(2 * count);
            (((p - start) / by) as usize, if twice < count { twice } else { 2 * count - 1 - twice })
        })
    }

    /// Adds a row's pixels to the cells they fall in.
    fn gather<const N: usize>(&self, by: i32, reach: usize, mirrored: bool, source: &[u32], cells: &mut [[f32; N]]) {
        // The cells that lie wholly within the row, one after another; then the others.
        let start = (self.first - reach as i32) * by;
        let from = (((-start).max(0) + by - 1) / by).min(cells.len() as i32);
        let to = ((self.count - start) / by).clamp(from, cells.len() as i32);
        let inside = source.get((start + from * by).max(0) as usize..).unwrap_or_default().chunks_exact(by as usize);
        for (cell, pixels) in cells[from as usize..to as usize].iter_mut().zip(inside) {
            pixels.iter().for_each(|&p| add(cell, p));
        }
        for ends in [0..from as usize, to as usize..cells.len()] {
            for (cell, p) in self.reads(by, reach, mirrored, ends) {
                if let (Some(cell), Some(&p)) = (cells.get_mut(cell), source.get(p as usize)) {
                    add(cell, p);
                }
            }
        }
    }

    /// The first of the four cells a wanted pixel lies among, and its place there (`Kernel::between`). (Without cells: its
    /// own.)
    fn place(&self, by: i32, p: i32) -> (usize, usize) {
        if by == 1 {
            return ((p - self.first) as usize, 0);
        }
        let twice = 2 * p - (by - 1);
        ((twice.div_euclid(2 * by) - 1 - self.first) as usize, (twice.rem_euclid(2 * by) / 2) as usize)
    }
}

/// Fewer pixels than this are blurred by one thread.
const ALONE: u64 = 1 << 16;

/// A picture blurred, as it is in `rect`: across, then down, each written in eight bits as the shader's two passes are.
/// `tint`: a colour (straight) at the blurred alpha instead (a shadow). `rect` is the picture's own when it is mirrored.
pub fn blurred(
    from: &View,
    sigma: f32,
    rect: Area,
    mirrored: bool,
    tint: Option<u32>,
    crew: usize,
    scratch: &mut Scratch,
) -> Picture {
    if is_empty(&rect) || is_empty(&from.rect) {
        return scratch.picture(if is_empty(&rect) { NOWHERE } else { rect });
    }
    match (tint.is_some(), sigma > 0.0) {
        (true, true) => blur_of::<1>(from, sigma, rect, mirrored, tint, crew, scratch),
        (false, true) => blur_of::<4>(from, sigma, rect, mirrored, tint, crew, scratch),
        _ => {
            let mut on = scratch.picture(rect);
            let ink = tint.map(premultiplied);
            if let Some([x0, y0, x1, y1]) = meet(&rect, &from.rect) {
                let mut target = on.target();
                for y in y0..y1 {
                    let (Some(row), Some(source)) = (target.row(y, x0, x1), from.row(y, x0, x1)) else { break };
                    row.iter_mut().zip(source).for_each(|(o, &p)| *o = ink.map_or(p, |ink| tinted(ink, (p >> 24) as f32)));
                }
            }
            on
        }
    }
}

/// A straight colour premultiplied, each channel as a share of 1: blue, green, red, alpha.
fn premultiplied(rgba: u32) -> [f32; 4] {
    let ch = |shift: u32| ((rgba >> shift) & 0xFF) as f32 / 255.0;
    [ch(8) * ch(0), ch(16) * ch(0), ch(24) * ch(0), ch(0)]
}

fn tinted(ink: [f32; 4], alpha: f32) -> u32 {
    packed(ink.map(|c| c * alpha))
}

/// A premultiplied pixel, no channel above its alpha (the curve between cells may pass it by a hair).
#[inline(always)]
fn sound([b, g, r, a]: [f32; 4]) -> u32 {
    packed([b.min(a), g.min(a), r.min(a), a])
}

/// A place between two cells, from the four around it.
#[inline(always)]
fn along<const N: usize>(w: &[f32; 4], a: &[f32; N], b: &[f32; N], c: &[f32; N], d: &[f32; N]) -> [f32; N] {
    std::array::from_fn(|k| a[k] * w[0] + b[k] * w[1] + c[k] * w[2] + d[k] * w[3])
}

/// What was blurred as a pixel: its four channels, or its alpha alone, in a colour if there is one.
#[inline(always)]
fn given<const N: usize>(v: &[f32; N], ink: Option<[f32; 4]>) -> u32 {
    match (ink, v.as_slice()) {
        (Some(ink), [a, ..]) => tinted(ink, *a),
        (None, [b, g, r, a]) => sound([*b, *g, *r, *a]),
        (None, [a]) => packed([0.0, 0.0, 0.0, *a]),
        _ => 0,
    }
}

/// Pixels added to cells: their four channels (`N` 4) or their alpha alone (`N` 1).
#[inline(always)]
fn add<const N: usize>(to: &mut [f32; N], p: u32) {
    if N == 1 {
        to[0] += (p >> 24) as f32;
    } else {
        to.iter_mut().zip(channels(p)).for_each(|(o, c)| *o += c);
    }
}

fn blur_of<const N: usize>(
    from: &View,
    sigma: f32,
    rect: Area,
    mirrored: bool,
    tint: Option<u32>,
    crew: usize,
    scratch: &mut Scratch,
) -> Picture {
    let kernel = kernel(sigma);
    let (by, r) = (kernel.by, kernel.reach());
    let crew = if pixels_in(&rect).max(pixels_in(&from.rect)) < ALONE { 1 } else { crew.max(1) };
    let mut hands = vec![(); crew];
    // Across: the rows that weigh on those wanted.
    let rows = if mirrored { (from.rect[1], from.rect[3]) } else { rows_across(&from.rect, &rect, reach(sigma) + by) };
    let mut across = scratch.picture([rect[0], rows.0, rect[2], rows.1]);
    let width = (rect[2] - rect[0]) as usize;
    let line = kernel.line(from.rect[2] - from.rect[0], (rect[0] - from.rect[0], rect[2] - from.rect[0]));
    let chunk = |rows: usize| rows.div_ceil(crew * 4).max(1);
    let each = chunk(across.px.len() / width);
    let jobs: Vec<_> = across.px.chunks_mut(each * width).enumerate().collect();
    share_out(&mut hands, jobs, |_, (k, out)| {
        let mut cells = vec![0.0f32; (line.cells + 2 * r) * N];
        let mut soft = vec![0.0f32; line.cells * N];
        for (i, out) in out.chunks_exact_mut(width).enumerate() {
            let Some(source) = from.row(rows.0 + (k * each + i) as i32, from.rect[0], from.rect[2]) else { return };
            if source.iter().all(|&p| p == 0) {
                continue;
            }
            cells.fill(0.0);
            line.gather(by, r, mirrored, source, cells.as_chunks_mut::<N>().0);
            kernel.blur(&cells, 0, N, &mut soft);
            let soft = soft.as_chunks::<N>().0;
            if by == 1 {
                out.iter_mut().zip(soft).for_each(|(o, v)| *o = given(v, None));
                continue;
            }
            for (o, p) in out.iter_mut().zip(line.wanted.0..) {
                let (cell, place) = line.place(by, p);
                if let (Some([a, b, c, d]), Some(w)) = (soft.get(cell..cell + 4), kernel.between.get(place)) {
                    *o = given(&along(w, a, b, c, d), None);
                }
            }
        }
    });
    // Down, by strips narrow enough for the rows that weigh on one to stay at hand.
    let source = across.view();
    let ink = tint.map(premultiplied);
    let mut on = scratch.picture(rect);
    let each = chunk(on.px.len() / width);
    let strip = if N == 1 { 256 } else { 64 };
    let jobs: Vec<_> = on.px.chunks_mut(each * width).enumerate().collect();
    share_out(&mut hands, jobs, |_, (k, out)| {
        let first = rect[1] - rows.0 + (k * each) as i32;
        let line = kernel.line(rows.1 - rows.0, (first, first + (out.len() / width) as i32));
        let mut cells = Vec::new();
        let mut soft = Vec::new();
        for x in (0..width).step_by(strip) {
            let wide = strip.min(width - x);
            let n = wide * N;
            cells.clear();
            cells.resize((line.cells + 2 * r) * n, 0.0f32);
            soft.resize(line.cells * n, 0.0f32);
            let left = rect[0] + x as i32;
            for (cell, p) in line.reads(by, r, mirrored, 0..line.cells + 2 * r) {
                let Some(row) = source.row(rows.0 + p, left, left + wide as i32) else { return };
                cells[cell * n..(cell + 1) * n].as_chunks_mut::<N>().0.iter_mut().zip(row).for_each(|(o, &p)| add::<N>(o, p));
            }
            for (cell, soft) in soft.chunks_exact_mut(n).take(line.cells).enumerate() {
                kernel.blur(&cells, cell * n, n, soft);
            }
            for (i, p) in (line.wanted.0..line.wanted.1).enumerate() {
                let (cell, place) = line.place(by, p);
                let out = &mut out[i * width + x..i * width + x + wide];
                let line = |k: usize| soft[(cell + k) * n..(cell + k + 1) * n].as_chunks::<N>().0;
                match kernel.between.get(place) {
                    None => out.iter_mut().zip(line(0)).for_each(|(o, v)| *o = given(v, ink)),
                    Some(w) => {
                        for ((((o, a), b), c), d) in out.iter_mut().zip(line(0)).zip(line(1)).zip(line(2)).zip(line(3)) {
                            *o = given(&along(w, a, b, c, d), ink);
                        }
                    }
                }
            }
        }
    });
    scratch.give_back(across);
    on
}

/// What a filter's step and a key are made of, as numbers.
pub fn numbers(steps: &[Step], mut eat: impl FnMut(&[u8])) {
    for step in steps {
        match step {
            Step::Matrix(m) => {
                eat(&[1]);
                m.iter().for_each(|v| eat(&v.to_le_bytes()));
            }
            Step::Blur(sigma) => {
                eat(&[2]);
                eat(&sigma.to_le_bytes());
            }
            Step::Shadows { of, keep } => {
                eat(&[3, u8::from(*keep)]);
                for s in of {
                    eat(&s.sigma.to_le_bytes());
                    eat(&s.by.0.to_le_bytes());
                    eat(&s.by.1.to_le_bytes());
                    eat(&s.rgba.to_le_bytes());
                }
            }
            Step::Depth { by, light, alpha } => {
                eat(&[4]);
                for b in by {
                    eat(&b.0.to_le_bytes());
                    eat(&b.1.to_le_bytes());
                }
                light.iter().for_each(|v| eat(&v.to_le_bytes()));
                eat(&alpha.to_le_bytes());
            }
        }
    }
}
