//! Outlines to coverage: the exact area each pixel has of the shape (a signed area a pixel, summed along each row, the
//! method of font-rs), no hinting. Overlapping contours of one direction add up and are cut at 1, as a non-zero fill has them.

/// A glyph's outline in its font's units, y up. Contours are closed where the next begins.
#[derive(Default, Clone)]
pub struct Path {
    pub parts: Vec<Part>,
    /// Its contours may lie over each other (the glyphs of variable fonts do): their areas do not simply add up.
    pub overlaps: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Move([f32; 2]),
    Line([f32; 2]),
    Quad([f32; 2], [f32; 2]),
    Cubic([f32; 2], [f32; 2], [f32; 2]),
}

/// The most parts an outline may have, its components' included (the largest glyphs of the system's fonts have some 10,000).
pub const MOST_PARTS: usize = 1 << 17;

/// The longest side of a glyph's picture, as the engine has it.
pub const MOST_SIDE: i32 = 4096;

/// What drawing one glyph may cost, all its layers together: the points and operators its outlines are read from, the rows
/// their lines cross and the pixels they pass (some 5 ns each, as four pixels of its picture). A hostile outline of a hundred
/// thousand lines as tall as its picture would hold the page for seconds.
pub struct Budget(u64);

impl Budget {
    pub fn new() -> Budget {
        Budget(1 << 23)
    }

    pub fn spend(&mut self, steps: u64) -> Option<()> {
        self.0 = self.0.checked_sub(steps)?;
        Some(())
    }
}

/// Coverage of a box of pixels: `left` from the pen, `top` up from the baseline to the top of its first row.
#[derive(Default)]
pub struct Coverage {
    pub left: i32,
    pub top: i32,
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

/// Where an outline goes: device pixels a font unit, and its place from the pen (x right, y up).
#[derive(Clone, Copy)]
pub struct Place {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}

/// How far from the curve its lines may pass, in pixels.
const TOLERANCE: f32 = 0.01;
/// The most lines a curve is cut into, and the most an outline is (16 MB of them).
const MOST_LINES: f32 = 64.0;
const MOST_IN_ALL: usize = 1 << 20;

fn finite(p: [f32; 2]) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

/// The outline's lines in device pixels, y down, each contour closed.
fn lines(path: &Path, place: Place, budget: &mut Budget) -> Option<Vec<[[f32; 2]; 2]>> {
    let at = |p: [f32; 2]| [p[0] * place.scale + place.x, -(p[1] * place.scale + place.y)];
    let mut lines = Vec::with_capacity(path.parts.len());
    let (mut start, mut pen) = ([0.0f32; 2], [0.0f32; 2]);
    let count = |bend: f32| if bend.is_finite() { (bend / TOLERANCE).sqrt().ceil().clamp(1.0, MOST_LINES) as u32 } else { 1 };
    let far = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (a[0] - 2.0 * b[0] + c[0]).hypot(a[1] - 2.0 * b[1] + c[1]);
    for part in &path.parts {
        match *part {
            Part::Move(p) => {
                if pen != start {
                    lines.push([pen, start]);
                }
                (start, pen) = (at(p), at(p));
            }
            Part::Line(p) => {
                lines.push([pen, at(p)]);
                pen = at(p);
            }
            Part::Quad(b, c) => {
                let (a, b, c) = (pen, at(b), at(c));
                // (A quarter of the second difference is how far the whole curve is from its chord.)
                let n = count(far(a, b, c) / 4.0);
                for i in 1..=n {
                    let (t, s) = (i as f32 / n as f32, 1.0 - i as f32 / n as f32);
                    let on = |k: usize| s * s * a[k] + 2.0 * s * t * b[k] + t * t * c[k];
                    let next = if i == n { c } else { [on(0), on(1)] };
                    lines.push([pen, next]);
                    pen = next;
                }
            }
            Part::Cubic(b, c, d) => {
                let (a, b, c, d) = (pen, at(b), at(c), at(d));
                let n = count(far(a, b, c).max(far(b, c, d)) * 0.75);
                for i in 1..=n {
                    let (t, s) = (i as f32 / n as f32, 1.0 - i as f32 / n as f32);
                    let on = |k: usize| s * s * s * a[k] + 3.0 * s * s * t * b[k] + 3.0 * s * t * t * c[k] + t * t * t * d[k];
                    let next = if i == n { d } else { [on(0), on(1)] };
                    lines.push([pen, next]);
                    pen = next;
                }
            }
        }
        if lines.len() > MOST_IN_ALL {
            return None;
        }
        budget.spend(1)?;
    }
    if pen != start {
        lines.push([pen, start]);
    }
    budget.spend(lines.len() as u64)?;
    lines.iter().all(|l| finite(l[0]) && finite(l[1])).then_some(lines)
}

/// The outline's coverage; an empty one for an outline that encloses nothing; None for one too large or too costly.
///
/// A pixel crossed by the edges of two contours that overlap has more than its area counted. Such an outline is drawn
/// larger, where few pixels are, then reduced (FreeType does the same): 4 times each way up to some 500 pixels, twice up to
/// 2000, not at all past them, where a pixel of the edge shows less.
pub fn fill(path: &Path, place: Place, budget: &mut Budget) -> Option<Coverage> {
    if path.overlaps {
        for (finer, most) in [(4u8, MOST_SIDE / 2), (2, MOST_SIDE)] {
            let by = f32::from(finer);
            let large = Place { scale: place.scale * by, x: place.x * by, y: place.y * by };
            if let Some(large) = fill_once(path, large, most, budget) {
                return Some(reduced(&large, u32::from(finer)));
            }
        }
    }
    fill_once(path, place, MOST_SIDE, budget)
}

/// A coverage `by` times smaller each way.
fn reduced(large: &Coverage, by: u32) -> Coverage {
    if large.w == 0 || large.h == 0 {
        return Coverage::default();
    }
    let step = by.cast_signed();
    let (right, below) = (large.left + large.w.cast_signed(), large.h.cast_signed() - large.top);
    let (left, up) = (large.left.div_euclid(step), (-large.top).div_euclid(step));
    let (w, h) = ((right + step - 1).div_euclid(step) - left, (below + step - 1).div_euclid(step) - up);
    // Where the large picture starts in the first small pixel.
    let (dx, dy) = ((large.left - left * step) as usize, (-large.top - up * step) as usize);
    let (width, by) = (w as usize, by as usize);
    let mut sums = vec![0u32; width * h as usize];
    for (y, line) in large.px.chunks_exact(large.w as usize).enumerate() {
        let Some(row) = sums.get_mut((y + dy) / by * width..).and_then(|rest| rest.get_mut(..width)) else { break };
        for (x, &coverage) in line.iter().enumerate() {
            row[(x + dx) / by] += u32::from(coverage);
        }
    }
    let count = (by * by) as u32;
    let px = sums.iter().map(|sum| ((sum + count / 2) / count) as u8).collect();
    Coverage { left, top: -up, w: w as u32, h: h as u32, px }
}

/// None too for a picture of more than `most` pixels a side.
fn fill_once(path: &Path, place: Place, most: i32, budget: &mut Budget) -> Option<Coverage> {
    let lines = lines(path, place, budget)?;
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in lines.iter().flatten() {
        for k in 0..2 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    if lines.is_empty() || low[0] >= high[0] || low[1] >= high[1] {
        return Some(Coverage::default());
    }
    // (Within what an i32 holds without a doubt, before any difference.)
    let whole = |v: f32| v.clamp(-1e6, 1e6) as i32;
    let (left, top) = (whole(low[0].floor()), whole(low[1].floor()));
    let (w, h) = (whole(high[0].ceil()) - left, whole(high[1].ceil()) - top);
    if w <= 0 || h <= 0 {
        return Some(Coverage::default());
    }
    if w > most || h > most {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    budget.spend((w * h / 4) as u64)?;
    // Each row has two cells more than its pixels: what a line on the right edge leaves past it.
    let mut areas = Areas { width: w as f32, height: h as f32, stride: w + 2, cells: vec![0.0; (w + 2) * h] };
    for [a, b] in lines {
        areas.line([a[0] - left as f32, a[1] - top as f32], [b[0] - left as f32, b[1] - top as f32], budget)?;
    }
    let mut px = Vec::with_capacity(w * h);
    for row in areas.cells.chunks_exact(w + 2) {
        let mut sum = 0.0f32;
        px.extend(row[..w].iter().map(|cell| {
            sum += cell;
            (sum.abs().min(1.0) * 255.0 + 0.5) as u8
        }));
    }
    Some(Coverage { left, top: -top, w: w as u32, h: h as u32, px })
}

struct Areas {
    width: f32,
    height: f32,
    stride: usize,
    cells: Vec<f32>,
}

impl Areas {
    /// Adds what a line covers to its right, row by row.
    fn line(&mut self, from: [f32; 2], to: [f32; 2], budget: &mut Budget) -> Option<()> {
        if from[1] == to[1] {
            return Some(());
        }
        let (sign, a, b) = if from[1] < to[1] { (1.0, from, to) } else { (-1.0, to, from) };
        let slope = (b[0] - a[0]) / (b[1] - a[1]);
        let (first, last) = (a[1].clamp(0.0, self.height) as usize, b[1].clamp(0.0, self.height).ceil() as usize);
        budget.spend((last.saturating_sub(first) + 1) as u64)?;
        for y in first..last {
            let (above, below) = (a[1].max(y as f32), b[1].min(y as f32 + 1.0));
            if below <= above {
                continue;
            }
            // (Each row's ends from the line itself, not the row before: no error adds up down a tall line.)
            let at = |y: f32| (a[0] + (y - a[1]) * slope).clamp(a[0].min(b[0]), a[0].max(b[0])).clamp(0.0, self.width);
            let (x0, x1) = (at(above), at(below));
            let start = y * self.stride;
            self.row(start, x0.min(x1), x0.max(x1), sign * (below - above), budget)?;
        }
        Some(())
    }

    /// Adds an area of height `d` whose left side goes from `x0` to `x1` (in the row's pixels, 0 to its width).
    fn row(&mut self, start: usize, x0: f32, x1: f32, d: f32, budget: &mut Budget) -> Option<()> {
        let Some(cells) = self.cells.get_mut(start..start + self.stride) else { return Some(()) };
        let mut add = |at: usize, area: f32| {
            if let Some(cell) = cells.get_mut(at) {
                *cell += area;
            }
        };
        let (first, last) = (x0.floor(), x1.ceil());
        let at = first as usize;
        if last <= first + 1.0 {
            let right = 0.5 * (x0 + x1) - first;
            add(at, d * (1.0 - right));
            add(at + 1, d * right);
            return Some(());
        }
        // The line crosses several pixels: a triangle in the first and the last, a slope of even steps between.
        budget.spend((last - first) as u64)?;
        let step = 1.0 / (x1 - x0);
        let head = 1.0 - (x0 - first);
        let tail = x1 - (last - 1.0);
        let covered = |cell: usize| -> f32 {
            // The share of the area that is left of the end of the cell `at + cell`.
            let end = first + cell as f32 + 1.0;
            if end >= x1 { 1.0 - 0.5 * step * tail * tail } else { step * (end - x0 - 0.5) }
        };
        let count = (last - first) as usize;
        let mut before = 0.5 * step * head * head;
        add(at, d * before);
        for cell in 1..count {
            let now = covered(cell);
            add(at + cell, d * (now - before));
            before = now;
        }
        add(at + count, d * (1.0 - before));
        Some(())
    }
}
