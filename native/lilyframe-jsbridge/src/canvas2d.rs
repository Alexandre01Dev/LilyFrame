//! The pixels of a 2D canvas's fills and image draws (the HTML Standard's CanvasRenderingContext2D), done here rather
//! than in the page's engine: `__dom.canvasFill` and `__dom.canvasImage` (dombind.c for QuickJS, v8world.rs for V8),
//! called by src/dom/js/0864-canvas.js. Its bitmap is the context's own, straight RGBA as getImageData gives it; a path
//! comes already flattened into polygons in device pixels (the context's transform applied as it was built), filled
//! with antialiasing (four sub-rows a pixel, exact coverage across) by the nonzero or the even-odd rule; a paint is a
//! colour, a linear or a radial gradient (Skia's interpolation: straight colours, stops padded at the ends); each pixel
//! is composed by the context's globalCompositeOperation (source-over, lighter, copy, destination-out, multiply,
//! screen; others as source-over) and its globalAlpha, as Chromium composes them, premultiplied. An image is drawn
//! through the transform, sampled bilinearly when imageSmoothingEnabled (its edges clamped to the source rectangle, as
//! Skia's kStrict constraint), else at the nearest pixel. Both within the context's clip when it has one: how much of
//! each pixel it lets through, a byte a pixel, itself filled from its path here (`Op::Cover`). Kassina's background (task « canvas 2D natif »): six swirls of
//! three radial gradients each, `lighter`, a fifth of the size and stretched smoothly, and a grid of dots that light up.

// The text of fillText, strokeText and measureText: its glyphs' outlines and metrics (Core Text on macOS).
#[path = "canvas_text.rs"]
pub mod text;

/// globalCompositeOperation's operators this draws as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    SourceOver,
    Lighter,
    Copy,
    DestinationOut,
    Multiply,
    Screen,
    /// No operator: the bitmap is a clip, a byte a pixel, given how much of each the path covers.
    Cover,
}

impl Op {
    /// The number 0864-canvas.js gives (its OPS list).
    pub fn of(n: f64) -> Op {
        match n as i32 {
            1 => Op::Lighter,
            2 => Op::Copy,
            3 => Op::DestinationOut,
            4 => Op::Multiply,
            5 => Op::Screen,
            6 => Op::Cover,
            _ => Op::SourceOver,
        }
    }
}

/// One premultiplied pixel `s` (0..1) composed onto the bitmap's straight pixel at `i`, by `op`.
#[inline]
fn compose(px: &mut [u8], i: usize, s: [f32; 4], op: Op) {
    let da = px[i + 3] as f32 / 255.0;
    let d = [px[i] as f32 / 255.0 * da, px[i + 1] as f32 / 255.0 * da, px[i + 2] as f32 / 255.0 * da, da];
    let sa = s[3];
    let out = match op {
        Op::SourceOver | Op::Copy | Op::Cover => [s[0] + d[0] * (1.0 - sa), s[1] + d[1] * (1.0 - sa), s[2] + d[2] * (1.0 - sa), sa + da * (1.0 - sa)],
        Op::Lighter => [(s[0] + d[0]).min(1.0), (s[1] + d[1]).min(1.0), (s[2] + d[2]).min(1.0), (sa + da).min(1.0)],
        Op::DestinationOut => [d[0] * (1.0 - sa), d[1] * (1.0 - sa), d[2] * (1.0 - sa), da * (1.0 - sa)],
        Op::Multiply => {
            let c = |k: usize| s[k] * (1.0 - da) + d[k] * (1.0 - sa) + s[k] * d[k];
            [c(0), c(1), c(2), sa + da - sa * da]
        }
        Op::Screen => {
            let c = |k: usize| s[k] + d[k] - s[k] * d[k];
            [c(0), c(1), c(2), sa + da - sa * da]
        }
    };
    store(px, i, out);
}

/// A premultiplied pixel written back straight.
#[inline]
fn store(px: &mut [u8], i: usize, p: [f32; 4]) {
    let a = p[3].clamp(0.0, 1.0);
    if a <= 0.0 {
        px[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
        return;
    }
    let k = 255.0 / a;
    px[i] = byte(p[0] * k);
    px[i + 1] = byte(p[1] * k);
    px[i + 2] = byte(p[2] * k);
    px[i + 3] = byte(a * 255.0);
}

/// The nearest byte: `round` is a call of the C library where no instruction does it, four a pixel (a cast stops at 0 and
/// 255 by itself).
#[inline(always)]
fn byte(v: f32) -> u8 {
    (v + 0.5) as u8
}

/// A colour (0..1, straight) drawn source-over at `a` onto a straight pixel: nearly all a page draws, without the way through
/// premultiplied values where the pixel is opaque or clear, as nearly all are.
#[inline(always)]
fn over(px: &mut [u8; 4], colour: [f32; 3], a: f32) {
    if a >= 1.0 {
        *px = [byte(colour[0] * 255.0), byte(colour[1] * 255.0), byte(colour[2] * 255.0), 255];
        return;
    }
    match px[3] {
        255 => {
            for (p, c) in px.iter_mut().zip(colour) {
                *p = byte(c * 255.0 * a + f32::from(*p) * (1.0 - a));
            }
        }
        0 => *px = [byte(colour[0] * 255.0), byte(colour[1] * 255.0), byte(colour[2] * 255.0), byte(a * 255.0)],
        under => {
            let da = f32::from(under) / 255.0 * (1.0 - a);
            let all = a + da;
            for (p, c) in px.iter_mut().zip(colour) {
                *p = byte((c * 255.0 * a + f32::from(*p) * da) / all);
            }
            px[3] = byte(all * 255.0);
        }
    }
}

/// `s` put in place of the pixel at `i` (`copy`), as far as the clip lets it through (`within`, 0..1).
#[inline]
fn replace(px: &mut [u8], i: usize, s: [f32; 4], within: f32) {
    if within >= 1.0 {
        store(px, i, s);
    } else if within > 0.0 {
        let da = px[i + 3] as f32 / 255.0;
        let d = |k: usize| px[i + k] as f32 / 255.0 * da * (1.0 - within);
        let out = [s[0] * within + d(0), s[1] * within + d(1), s[2] * within + d(2), s[3] * within + da * (1.0 - within)];
        store(px, i, out);
    }
}

/// A transform's inverse (a, b, c, d, e, f as canvas's), or None when it has none.
fn inverse(m: &[f64]) -> Option<[f64; 6]> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

/// What fills: a colour (straight, 0..255 and an alpha 0..1) or a gradient, read in user space through the inverse of
/// the transform it was used with.
enum Paint {
    Solid([f32; 4]),
    Linear { inv: [f64; 6], p0: (f64, f64), p1: (f64, f64), stops: Vec<(f64, [f32; 4])> },
    Radial { inv: [f64; 6], c0: (f64, f64, f64), c1: (f64, f64, f64), stops: Vec<(f64, [f32; 4])> },
}

/// A gradient's colour at `t`, straight (0..1): the stops' colours interpolated straight (as Skia's gradients without
/// kInterpolateColorsInPremul), the first before 0 and the last after 1.
fn stop_color(stops: &[(f64, [f32; 4])], t: f64) -> [f32; 4] {
    if stops.is_empty() {
        return [0.0; 4];
    }
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let ((o0, c0), (o1, c1)) = (w[0], w[1]);
        if t <= o1 {
            if o1 <= o0 {
                return c1;
            }
            let k = ((t - o0) / (o1 - o0)) as f32;
            return [c0[0] + (c1[0] - c0[0]) * k, c0[1] + (c1[1] - c0[1]) * k, c0[2] + (c1[2] - c0[2]) * k, c0[3] + (c1[3] - c0[3]) * k];
        }
    }
    stops[stops.len() - 1].1
}

impl Paint {
    /// The colour at the device pixel's centre (x, y), straight (0..1), or None where a radial gradient paints nothing.
    fn at(&self, x: f64, y: f64) -> Option<[f32; 4]> {
        match self {
            Paint::Solid(c) => Some(*c),
            Paint::Linear { inv, p0, p1, stops } => {
                let (u, v) = (inv[0] * x + inv[2] * y + inv[4], inv[1] * x + inv[3] * y + inv[5]);
                let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
                let len = dx * dx + dy * dy;
                if len == 0.0 {
                    return None;
                }
                Some(stop_color(stops, ((u - p0.0) * dx + (v - p0.1) * dy) / len))
            }
            Paint::Radial { inv, c0, c1, stops } => {
                let (u, v) = (inv[0] * x + inv[2] * y + inv[4], inv[1] * x + inv[3] * y + inv[5]);
                radial_t(*c0, *c1, u, v).map(|t| stop_color(stops, t))
            }
        }
    }
}

/// The HTML Standard's radial gradient at the point (x, y): the largest ω with r(ω) ≥ 0 whose circle passes through
/// it, the circles going from (x0, y0, r0) at 0 to (x1, y1, r1) at 1; None where no circle does.
fn radial_t((x0, y0, r0): (f64, f64, f64), (x1, y1, r1): (f64, f64, f64), x: f64, y: f64) -> Option<f64> {
    let (cdx, cdy, dr) = (x1 - x0, y1 - y0, r1 - r0);
    let (px, py) = (x - x0, y - y0);
    let a = cdx * cdx + cdy * cdy - dr * dr;
    let b = px * cdx + py * cdy + r0 * dr;
    let c = px * px + py * py - r0 * r0;
    let ok = |t: f64| r0 + t * dr >= 0.0;
    if a.abs() < 1e-12 {
        if b.abs() < 1e-12 {
            return None;
        }
        let t = c / (2.0 * b);
        return ok(t).then_some(t);
    }
    let disc = b * b - a * c;
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let (t1, t2) = ((b + s) / a, (b - s) / a);
    let (hi, lo) = if t1 > t2 { (t1, t2) } else { (t2, t1) };
    if ok(hi) {
        Some(hi)
    } else if ok(lo) {
        Some(lo)
    } else {
        None
    }
}

/// The paint 0864-canvas.js describes, from `p[at..]`: kind (0 colour: r, g, b, a; 1 linear: the transform's six
/// numbers, x0, y0, x1, y1; 2 radial: the six, x0, y0, r0, x1, y1, r1), then for a gradient its stops' count and each
/// stop's offset, r, g, b, a (r, g, b 0..255, a 0..1).
fn read_paint(p: &[f64]) -> Option<Paint> {
    let colour = |q: &[f64]| [(q[0] / 255.0) as f32, (q[1] / 255.0) as f32, (q[2] / 255.0) as f32, q[3].clamp(0.0, 1.0) as f32];
    let stops = |q: &[f64]| -> Option<Vec<(f64, [f32; 4])>> {
        let n = *q.first()? as usize;
        let q = q.get(1..1 + n * 5)?;
        Some(q.chunks(5).map(|s| (s[0], colour(&s[1..5]))).collect())
    };
    match *p.first()? as i32 {
        0 => Some(Paint::Solid(colour(p.get(1..5)?))),
        1 => {
            let q = p.get(1..11)?;
            Some(Paint::Linear { inv: inverse(&q[..6])?, p0: (q[6], q[7]), p1: (q[8], q[9]), stops: stops(p.get(11..)?)? })
        }
        2 => {
            let q = p.get(1..13)?;
            if q[8] < 0.0 || q[11] < 0.0 {
                return None;
            }
            Some(Paint::Radial { inv: inverse(&q[..6])?, c0: (q[6], q[7], q[8]), c1: (q[9], q[10], q[11]), stops: stops(p.get(13..)?)? })
        }
        _ => None,
    }
}

struct Edge {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    dir: i32,
}

/// Sub-rows a pixel row is sampled at.
const SUB: usize = 4;

/// Fills `path` into the bitmap (`px`, `w` wide): its polygons, each `[n, x0, y0, … x(n-1), y(n-1)]` in device pixels,
/// closed; `spec`: the operator (`Op::of`), globalAlpha, the rule (0 nonzero, 1 even-odd), then the paint
/// (`read_paint`); `clip`: how much of each pixel the clip lets through (0..255), a byte a pixel. False when the spec
/// says nothing it can draw, or the clip is not the bitmap's (the bitmap untouched).
pub fn fill(px: &mut [u8], w: usize, path: &[f64], spec: &[f64], clip: Option<&[u8]>) -> bool {
    let Some(&op) = spec.first() else { return false };
    let op = Op::of(op);
    let each = if op == Op::Cover { 1 } else { 4 };
    if w == 0 || px.len() % (w * each) != 0 || spec.len() < 4 || clip.is_some_and(|c| c.len() != px.len() / each) {
        return false;
    }
    let h = px.len() / (w * each);
    let within = |x: usize, y: usize| clip.map_or(1.0, |c| c[y * w + x] as f32 / 255.0);
    let (alpha, evenodd) = (spec[1].clamp(0.0, 1.0) as f32, spec[2] != 0.0);
    let Some(paint) = read_paint(&spec[3..]) else { return false };
    let mut edges = Vec::new();
    let mut at = 0;
    while at < path.len() {
        let n = path[at] as usize;
        let Some(points) = path.get(at + 1..at + 1 + n * 2) else { return false };
        at += 1 + n * 2;
        for k in 0..n {
            let (ax, ay) = (points[k * 2], points[k * 2 + 1]);
            let (bx, by) = (points[(k + 1) % n * 2], points[(k + 1) % n * 2 + 1]);
            if ay == by || !(ax.is_finite() && ay.is_finite() && bx.is_finite() && by.is_finite()) {
                continue;
            }
            edges.push(if ay < by { Edge { x0: ax, y0: ay, x1: bx, y1: by, dir: 1 } } else { Edge { x0: bx, y0: by, x1: ax, y1: ay, dir: -1 } });
        }
    }
    edges.sort_by(|a, b| a.y0.total_cmp(&b.y0));
    let row_of = |y: f64| y.floor().clamp(0.0, h as f64) as usize;
    let (top, bottom) = match (edges.first(), edges.iter().map(|e| e.y1).reduce(f64::max)) {
        (Some(e), Some(b)) => (row_of(e.y0), row_of(b.ceil())),
        _ => (h, h),
    };
    // (`copy` clears what the path does not cover: the rows above and below it.)
    if op == Op::Copy {
        for y in (0..top).chain(bottom..h) {
            if clip.is_none() {
                px[y * w * 4..(y + 1) * w * 4].fill(0);
            } else {
                (0..w).for_each(|x| replace(px, (y * w + x) * 4, [0.0; 4], within(x, y)));
            }
        }
    }
    let mut cover = vec![0f32; w + 1];
    let mut active: Vec<usize> = Vec::new();
    let mut next = 0;
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    // (The pixels a row's spans touched: only those are painted, not the whole width between the first and the last.)
    let mut touched: Vec<(usize, usize)> = Vec::new();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    let solid = match &paint {
        Paint::Solid(c) if op == Op::SourceOver => Some(([c[0], c[1], c[2]], c[3] * alpha)),
        _ => None,
    };
    for y in top..bottom {
        let (mut lo, mut hi) = (w, 0usize);
        touched.clear();
        for sub in 0..SUB {
            let sy = y as f64 + (sub as f64 + 0.5) / SUB as f64;
            while next < edges.len() && edges[next].y0 <= sy {
                active.push(next);
                next += 1;
            }
            active.retain(|&i| edges[i].y1 > sy);
            crossings.clear();
            for &i in &active {
                let e = &edges[i];
                if e.y0 <= sy {
                    crossings.push((e.x0 + (sy - e.y0) / (e.y1 - e.y0) * (e.x1 - e.x0), e.dir));
                }
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            for k in 0..crossings.len() {
                wind += crossings[k].1;
                let inside = if evenodd { wind & 1 != 0 } else { wind != 0 };
                if inside && k + 1 < crossings.len() {
                    let (a, b) = (crossings[k].0.max(0.0), crossings[k + 1].0.min(w as f64));
                    if b > a {
                        span(&mut cover, a, b, 1.0 / SUB as f32);
                        let (ta, tb) = (a as usize, (b.ceil() as usize).min(w));
                        lo = lo.min(ta);
                        hi = hi.max(tb);
                        touched.push((ta, tb));
                    }
                }
            }
        }
        let row = y * w * 4;
        if op == Op::Copy {
            for x in (0..lo.min(w)).chain(hi..w) {
                replace(px, row + x * 4, [0.0; 4], within(x, y));
            }
        }
        if op == Op::Copy {
            touched.clear();
            if lo < hi {
                touched.push((lo, hi));
            }
        }
        touched.sort_unstable();
        merged.clear();
        for &(a, b) in &touched {
            match merged.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        if op == Op::Cover {
            for &(a, b) in &merged {
                for x in a..b {
                    let c = cover[x].min(1.0) * 255.0;
                    cover[x] = 0.0;
                    px[y * w + x] = byte(clip.map_or(c, |within| c * f32::from(within[y * w + x]) / 255.0));
                }
            }
            cover[hi.min(w)] = 0.0;
            continue;
        }
        if let Some((colour, alpha)) = solid {
            for &(a, b) in &merged {
                let (line, covers) = (&mut px[row + a * 4..row + b * 4], &mut cover[a..b]);
                let clip = clip.map(|c| &c[y * w + a..y * w + b]);
                for (k, (p, c)) in line.as_chunks_mut::<4>().0.iter_mut().zip(covers).enumerate() {
                    let mut a = c.min(1.0) * alpha;
                    *c = 0.0;
                    if let Some(clip) = clip {
                        a *= f32::from(clip[k]) / 255.0;
                    }
                    if a > 0.0 {
                        over(p, colour, a);
                    }
                }
            }
            cover[hi.min(w)] = 0.0;
            continue;
        }
        for x in merged.iter().flat_map(|&(a, b)| a..b) {
            let let_through = within(x, y);
            let c = cover[x].min(1.0) * if op == Op::Copy { 1.0 } else { let_through };
            cover[x] = 0.0;
            if c <= 0.0 && op != Op::Copy {
                continue;
            }
            let i = row + x * 4;
            let Some(col) = paint.at(x as f64 + 0.5, y as f64 + 0.5) else {
                if op == Op::Copy {
                    replace(px, i, [0.0; 4], let_through);
                }
                continue;
            };
            let a = col[3] * alpha * c;
            let s = [col[0] * a, col[1] * a, col[2] * a, a];
            if op == Op::Copy {
                // (What the path covers replaces the bitmap, its edge blending with transparent.)
                replace(px, i, s, let_through);
            } else {
                compose(px, i, s, op);
            }
        }
        cover[hi.min(w)] = 0.0;
    }
    true
}

/// Adds `amount` of coverage for the span [a, b) of a row: whole pixels inside, the fractions at its ends.
#[inline]
fn span(cover: &mut [f32], a: f64, b: f64, amount: f32) {
    let (ia, ib) = (a.floor() as usize, b.floor() as usize);
    if ia == ib {
        cover[ia] += ((b - a) as f32) * amount;
        return;
    }
    cover[ia] += ((ia as f64 + 1.0 - a) as f32) * amount;
    for c in &mut cover[ia + 1..ib] {
        *c += amount;
    }
    if ib < cover.len() {
        cover[ib] += ((b - ib as f64) as f32) * amount;
    }
}

/// Draws an image into the bitmap (`px`, `w` wide): `src` (straight RGBA, `sw` wide); `spec`: the operator, globalAlpha,
/// smoothing (0 nearest pixel, else bilinear), the transform's six numbers, the source rectangle (sx, sy, sW, sH) and
/// where it goes in user space (dx, dy, dW, dH); `clip`: `fill`'s. False when there is nothing to draw.
pub fn image(px: &mut [u8], w: usize, src: &[u8], sw: usize, spec: &[f64], clip: Option<&[u8]>) -> bool {
    if w == 0 || sw == 0 || px.len() % (w * 4) != 0 || src.len() % (sw * 4) != 0 || spec.len() < 17 || clip.is_some_and(|c| c.len() != px.len() / 4) {
        return false;
    }
    let (h, shh) = (px.len() / (w * 4), src.len() / (sw * 4));
    let (op, alpha, smooth) = (Op::of(spec[0]), spec[1].clamp(0.0, 1.0) as f32, spec[2] != 0.0);
    let m = &spec[3..9];
    let Some(inv) = inverse(m) else { return false };
    let (sx, sy, swr, shr) = (spec[9], spec[10], spec[11], spec[12]);
    let (dx, dy, dw, dh) = (spec[13], spec[14], spec[15], spec[16]);
    if swr <= 0.0 || shr <= 0.0 || dw <= 0.0 || dh <= 0.0 {
        return false;
    }
    let corners = [(dx, dy), (dx + dw, dy), (dx, dy + dh), (dx + dw, dy + dh)].map(|(u, v)| (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]));
    let fold = |f: fn(f64, f64) -> f64, k: usize| corners.iter().map(|c| if k == 0 { c.0 } else { c.1 }).reduce(f).unwrap_or(0.0);
    let (x0, x1) = (fold(f64::min, 0).floor().max(0.0) as usize, (fold(f64::max, 0).ceil().max(0.0) as usize).min(w));
    let (y0, y1) = (fold(f64::min, 1).floor().max(0.0) as usize, (fold(f64::max, 1).ceil().max(0.0) as usize).min(h));
    // The source rectangle in the source's pixels, clamped to the image (Skia's strict constraint: no texel outside it).
    let (lx, ly) = (sx.max(0.0), sy.max(0.0));
    let (hx, hy) = ((sx + swr).min(sw as f64), (sy + shr).min(shh as f64));
    if hx <= lx || hy <= ly {
        return false;
    }
    let texel = |x: usize, y: usize| -> [f32; 4] {
        let k = (y * sw + x) * 4;
        let a = src[k + 3] as f32 / 255.0;
        [src[k] as f32 / 255.0 * a, src[k + 1] as f32 / 255.0 * a, src[k + 2] as f32 / 255.0 * a, a]
    };
    let (ix0, iy0, ix1, iy1) = (lx.floor() as usize, ly.floor() as usize, (hx.ceil() as usize - 1).min(sw - 1), (hy.ceil() as usize - 1).min(shh - 1));
    for y in y0..y1 {
        for x in x0..x1 {
            let let_through = clip.map_or(1.0, |c| c[y * w + x] as f32 / 255.0);
            if let_through <= 0.0 {
                continue;
            }
            let (cx, cy) = (x as f64 + 0.5, y as f64 + 0.5);
            let (u, v) = (inv[0] * cx + inv[2] * cy + inv[4], inv[1] * cx + inv[3] * cy + inv[5]);
            if u < dx || v < dy || u >= dx + dw || v >= dy + dh {
                continue;
            }
            let (fx, fy) = (sx + (u - dx) / dw * swr, sy + (v - dy) / dh * shr);
            let s = if smooth {
                let (gx, gy) = (fx - 0.5, fy - 0.5);
                let (bx, by) = (gx.floor(), gy.floor());
                let (tx, ty) = ((gx - bx) as f32, (gy - by) as f32);
                let cl = |v: f64, lo: usize, hi: usize| (v.max(lo as f64) as usize).min(hi);
                let (ax, ay) = (cl(bx, ix0, ix1), cl(by, iy0, iy1));
                let (bx, by) = (cl(bx + 1.0, ix0, ix1), cl(by + 1.0, iy0, iy1));
                let (p, q, r, t) = (texel(ax, ay), texel(bx, ay), texel(ax, by), texel(bx, by));
                let mut o = [0f32; 4];
                for k in 0..4 {
                    let top = p[k] + (q[k] - p[k]) * tx;
                    let bot = r[k] + (t[k] - r[k]) * tx;
                    o[k] = top + (bot - top) * ty;
                }
                o
            } else {
                let (nx, ny) = (fx.floor(), fy.floor());
                if nx < lx.floor() || ny < ly.floor() || nx >= hx || ny >= hy {
                    continue;
                }
                texel(nx as usize, ny as usize)
            };
            let i = (y * w + x) * 4;
            if op == Op::Copy {
                replace(px, i, s.map(|v| v * alpha), let_through);
            } else {
                compose(px, i, s.map(|v| v * alpha * let_through), op);
            }
        }
    }
    true
}

/// The polygons (`fill`'s path) a canvas path's commands make, curves flattened to a tenth of a device pixel or so. The
/// commands, as 0864-canvas.js records them in user space (numbers following each code):
/// - 0 moveTo x y; 1 lineTo x y; 2 closePath;
/// - 3 ellipse x y rx ry rotation a0 a1 ccw (arc: rx = ry, rotation 0; joined to the subpath by a line);
/// - 4 quadraticCurveTo cx cy x y; 5 bezierCurveTo c1x c1y c2x c2y x y; 6 arcTo x1 y1 x2 y2 r;
/// - 7 the transform the points after it go through (six numbers), after the base;
/// - 8 the base (six numbers: the context's transform a Path2D is filled through); 9 no current subpath (addPath).
///
/// A subpath of fewer than three points is left out. None when the commands are cut short. Commands that start with
/// STROKE give the outline of their stroke instead (`stroke_outline`).
pub fn flatten(cmds: &[f64]) -> Option<Vec<f64>> {
    if cmds.first() == Some(&STROKE) {
        return stroke_outline(cmds);
    }
    let (subs, _) = flatten_subpaths(cmds)?;
    let mut out = Vec::with_capacity(subs.iter().map(|s| s.len() + 1).sum());
    for s in subs.iter().filter(|s| s.len() >= 6) {
        out.push((s.len() / 2) as f64);
        out.extend_from_slice(s);
    }
    Some(out)
}

/// The path's subpaths in device pixels (`[x0, y0, x1, y1, …]` each, as many points as it has), and whether each was
/// closed (closePath), as `flatten` reads the commands.
fn flatten_subpaths(cmds: &[f64]) -> Option<(Vec<Vec<f64>>, Vec<bool>)> {
    struct P {
        base: [f64; 6],
        m: [f64; 6],
        subs: Vec<Vec<f64>>,
        closed: Vec<bool>,
        cur: bool,
        start: [f64; 4],
        last: [f64; 2],
    }
    impl P {
        fn through(&self, x: f64, y: f64) -> (f64, f64) {
            let m = &self.m;
            (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
        }
        fn scale(&self) -> f64 {
            let m = &self.m;
            let s = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
            if s > 0.0 { s } else { 1.0 }
        }
        fn move_to(&mut self, x: f64, y: f64) {
            let (px, py) = self.through(x, y);
            self.subs.push(vec![px, py]);
            self.closed.push(false);
            self.cur = true;
            self.start = [px, py, x, y];
            self.last = [x, y];
        }
        fn line_to(&mut self, x: f64, y: f64) {
            if !self.cur {
                return self.move_to(x, y);
            }
            let (px, py) = self.through(x, y);
            self.subs.last_mut().unwrap().extend([px, py]);
            self.last = [x, y];
        }
        fn close(&mut self) {
            if !self.cur {
                return;
            }
            if let Some(c) = self.closed.last_mut() {
                *c = true;
            }
            self.subs.push(vec![self.start[0], self.start[1]]);
            self.closed.push(false);
            self.last = [self.start[2], self.start[3]];
        }
        #[allow(clippy::too_many_arguments)]
        fn arc(&mut self, x: f64, y: f64, rx: f64, ry: f64, rot: f64, a0: f64, a1: f64, ccw: bool) {
            use std::f64::consts::{PI, TAU};
            let mut sweep = a1 - a0;
            sweep = if !ccw {
                if sweep >= TAU { TAU } else { sweep.rem_euclid(TAU) }
            } else if -sweep >= TAU {
                -TAU
            } else {
                -(-sweep).rem_euclid(TAU)
            };
            let r = rx.max(ry) * self.scale();
            let step = if r > 0.25 { 2.0 * (1.0 - 0.1 / r).max(-1.0).acos() } else { PI / 2.0 };
            let n = (sweep.abs() / step).ceil().clamp(1.0, 8192.0) as usize;
            let (cr, sr) = (rot.cos(), rot.sin());
            for k in 0..=n {
                let a = a0 + sweep * k as f64 / n as f64;
                let (ex, ey) = (rx * a.cos(), ry * a.sin());
                self.line_to(x + ex * cr - ey * sr, y + ex * sr + ey * cr);
            }
        }
        fn steps(&self, pts: &[f64]) -> usize {
            let mut len = 0.0;
            for i in (2..pts.len()).step_by(2) {
                len += (pts[i] - pts[i - 2]).hypot(pts[i + 1] - pts[i - 1]);
            }
            ((len * self.scale()).sqrt() * 1.5).ceil().clamp(2.0, 1024.0) as usize
        }
    }
    let mut p = P { base: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], subs: Vec::new(), closed: Vec::new(), cur: false, start: [0.0; 4], last: [0.0; 2] };
    let mut at = 0;
    while at < cmds.len() {
        let code = cmds[at] as i64;
        let n = match code {
            0 | 1 => 2,
            2 | 9 => 0,
            3 => 8,
            4 => 4,
            5 | 7 | 8 => 6,
            6 => 5,
            _ => return None,
        };
        let a = cmds.get(at + 1..at + 1 + n)?;
        at += 1 + n;
        match code {
            0 => p.move_to(a[0], a[1]),
            1 => p.line_to(a[0], a[1]),
            2 => p.close(),
            3 => p.arc(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7] != 0.0),
            4 => {
                if !p.cur {
                    p.move_to(a[0], a[1]);
                }
                let [x0, y0] = p.last;
                let steps = p.steps(&[x0, y0, a[0], a[1], a[2], a[3]]);
                for k in 1..=steps {
                    let t = k as f64 / steps as f64;
                    let u = 1.0 - t;
                    p.line_to(u * u * x0 + 2.0 * u * t * a[0] + t * t * a[2], u * u * y0 + 2.0 * u * t * a[1] + t * t * a[3]);
                }
            }
            5 => {
                if !p.cur {
                    p.move_to(a[0], a[1]);
                }
                let [x0, y0] = p.last;
                let steps = p.steps(&[x0, y0, a[0], a[1], a[2], a[3], a[4], a[5]]);
                for k in 1..=steps {
                    let t = k as f64 / steps as f64;
                    let u = 1.0 - t;
                    let (b0, b1, b2, b3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    p.line_to(b0 * x0 + b1 * a[0] + b2 * a[2] + b3 * a[4], b0 * y0 + b1 * a[1] + b2 * a[3] + b3 * a[5]);
                }
            }
            6 => {
                // A line to where the circle of radius r touching both lines starts, then its arc; a line to (x1, y1)
                // when the points are in line or r is 0.
                let (x1, y1, x2, y2, r) = (a[0], a[1], a[2], a[3], a[4]);
                if !p.cur {
                    p.move_to(x1, y1);
                }
                let [x0, y0] = p.last;
                let (d1x, d1y, d2x, d2y) = (x0 - x1, y0 - y1, x2 - x1, y2 - y1);
                let (l1, l2) = (d1x.hypot(d1y), d2x.hypot(d2y));
                let cross = d1x * d2y - d1y * d2x;
                if l1 == 0.0 || l2 == 0.0 || r == 0.0 || cross.abs() < 1e-12 * l1 * l2 {
                    p.line_to(x1, y1);
                    continue;
                }
                let half = ((d1x * d2x + d1y * d2y) / (l1 * l2)).clamp(-1.0, 1.0).acos() / 2.0;
                let (t, h) = (r / half.tan(), r / half.sin());
                let (ax, ay, bx, by) = (x1 + d1x / l1 * t, y1 + d1y / l1 * t, x1 + d2x / l2 * t, y1 + d2y / l2 * t);
                let (vx, vy) = (d1x / l1 + d2x / l2, d1y / l1 + d2y / l2);
                let vl = vx.hypot(vy);
                let (cx, cy) = (x1 + vx / vl * h, y1 + vy / vl * h);
                p.line_to(ax, ay);
                p.arc(cx, cy, r, r, 0.0, (ay - cy).atan2(ax - cx), (by - cy).atan2(bx - cx), cross > 0.0);
            }
            7 => {
                let b = p.base;
                p.m = [
                    b[0] * a[0] + b[2] * a[1],
                    b[1] * a[0] + b[3] * a[1],
                    b[0] * a[2] + b[2] * a[3],
                    b[1] * a[2] + b[3] * a[3],
                    b[0] * a[4] + b[2] * a[5] + b[4],
                    b[1] * a[4] + b[3] * a[5] + b[5],
                ];
            }
            8 => {
                p.base = [a[0], a[1], a[2], a[3], a[4], a[5]];
                p.m = p.base;
            }
            _ => p.cur = false,
        }
    }
    Some((p.subs, p.closed))
}

/// The command that makes `flatten` give a stroke's outline instead of the path's polygons: 10, then the line width,
/// the cap (0 butt, 1 round, 2 square), the join (0 miter, 1 round, 2 bevel), the miter limit, the transform the path
/// is stroked through (six numbers: the context's when stroke() was called), the dash offset, the number of dashes and
/// the dashes (an even number, as setLineDash keeps them), then the path's commands.
pub const STROKE: f64 = 10.0;

/// At most this many numbers in a stroke's outline: past it nothing is drawn (a page's path of a million round joins).
const OUTLINE_MAX: usize = 1 << 23;

struct Stroker {
    r: f64,
    cap: u8,
    join: u8,
    limit: f64,
    m: [f64; 6],
    /// The device pixels a unit of the path's space is (what round pieces are cut finely enough for).
    scale: f64,
    out: Vec<f64>,
    /// Past OUTLINE_MAX: nothing more made, nothing drawn.
    over: bool,
}

impl Stroker {
    /// A polygon of user-space points, through the transform, turned counter-clockwise (the nonzero rule then adds
    /// the pieces up: none cancels another).
    fn polygon(&mut self, pts: &[(f64, f64)]) {
        if pts.len() < 3 || self.over {
            return;
        }
        if self.out.len() + 1 + pts.len() * 2 > OUTLINE_MAX {
            self.over = true;
            self.out = Vec::new();
            return;
        }
        let m = &self.m;
        let dev: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])).collect();
        let mut area = 0.0;
        for k in 0..dev.len() {
            let (a, b) = (dev[k], dev[(k + 1) % dev.len()]);
            area += a.0 * b.1 - b.0 * a.1;
        }
        if area == 0.0 {
            return;
        }
        self.out.push(dev.len() as f64);
        if area > 0.0 {
            for &(x, y) in &dev {
                self.out.extend([x, y]);
            }
        } else {
            for &(x, y) in dev.iter().rev() {
                self.out.extend([x, y]);
            }
        }
    }

    /// The steps a turn of `angle` radians is cut into at this width.
    fn steps(&self, angle: f64) -> usize {
        let r = self.r * self.scale;
        let step = if r > 0.125 { 2.0 * (1.0 - 0.125 / r).max(-1.0).acos() } else { std::f64::consts::FRAC_PI_2 };
        (angle.abs() / step.max(1e-3)).ceil().clamp(1.0, 1024.0) as usize
    }

    /// A fan around `p` from the offset `a` to the offset `b` (unit normals times r), the shorter way round: a round
    /// join's or cap's piece.
    fn fan(&mut self, p: (f64, f64), a: (f64, f64), b: (f64, f64), half_turn_dir: Option<(f64, f64)>) {
        let a0 = a.1.atan2(a.0);
        let mut sweep = b.1.atan2(b.0) - a0;
        if let Some(d) = half_turn_dir {
            // A cap: half a turn, through the direction the line goes on in.
            let mid = d.1.atan2(d.0);
            let s = (mid - a0).sin();
            sweep = if s >= 0.0 { std::f64::consts::PI } else { -std::f64::consts::PI };
        } else {
            while sweep > std::f64::consts::PI {
                sweep -= std::f64::consts::TAU;
            }
            while sweep < -std::f64::consts::PI {
                sweep += std::f64::consts::TAU;
            }
        }
        let n = self.steps(sweep);
        let mut pts = Vec::with_capacity(n + 2);
        pts.push(p);
        for k in 0..=n {
            let t = a0 + sweep * k as f64 / n as f64;
            pts.push((p.0 + self.r * t.cos(), p.1 + self.r * t.sin()));
        }
        self.polygon(&pts);
    }

    /// The join at `p` from the direction `d0` to `d1` (unit vectors).
    fn join_at(&mut self, p: (f64, f64), d0: (f64, f64), d1: (f64, f64)) {
        let cross = d0.0 * d1.1 - d0.1 * d1.0;
        let dot = d0.0 * d1.0 + d0.1 * d1.1;
        if cross.abs() < 1e-12 && dot > 0.0 {
            return;
        }
        let r = self.r;
        let (n0, n1) = ((-d0.1, d0.0), (-d1.1, d1.0));
        // The outer side: away from the turn.
        let s = if n0.0 * d1.0 + n0.1 * d1.1 > 0.0 { -1.0 } else { 1.0 };
        let (o0, o1) = ((p.0 + s * n0.0 * r, p.1 + s * n0.1 * r), (p.0 + s * n1.0 * r, p.1 + s * n1.1 * r));
        // (The inner side's piece too: short segments leave it uncovered otherwise.)
        self.polygon(&[p, (p.0 - s * n0.0 * r, p.1 - s * n0.1 * r), (p.0 - s * n1.0 * r, p.1 - s * n1.1 * r)]);
        match self.join {
            1 => {
                let gap = r * self.scale * (1.0 - ((1.0 + dot) / 2.0).max(0.0).sqrt());
                if gap < 0.05 {
                    self.polygon(&[p, o0, o1]);
                } else {
                    self.fan(p, (s * n0.0 * r, s * n0.1 * r), (s * n1.0 * r, s * n1.1 * r), None);
                }
            }
            0 => {
                let c = ((1.0 + dot) / 2.0).max(0.0).sqrt();
                if c > 0.0 && 1.0 / c <= self.limit {
                    let (bx, by) = (n0.0 + n1.0, n0.1 + n1.1);
                    let bl = bx.hypot(by);
                    if bl > 0.0 {
                        let k = s * r / c / bl;
                        self.polygon(&[p, o0, (p.0 + bx * k, p.1 + by * k), o1]);
                        return;
                    }
                }
                self.polygon(&[p, o0, o1]);
            }
            _ => self.polygon(&[p, o0, o1]),
        }
    }

    /// The cap at `p`, the line going out in `d` (a unit vector).
    fn cap_at(&mut self, p: (f64, f64), d: (f64, f64)) {
        let r = self.r;
        let n = (-d.1 * r, d.0 * r);
        match self.cap {
            1 => self.fan(p, n, (-n.0, -n.1), Some(d)),
            2 => self.polygon(&[(p.0 + n.0, p.1 + n.1), (p.0 + n.0 + d.0 * r, p.1 + n.1 + d.1 * r), (p.0 - n.0 + d.0 * r, p.1 - n.1 + d.1 * r), (p.0 - n.0, p.1 - n.1)]),
            _ => {}
        }
    }

    /// One polyline (no two points the same in a row), closed or not.
    fn line(&mut self, pts: &[(f64, f64)], closed: bool) {
        if pts.len() < 2 {
            return;
        }
        let r = self.r;
        let n = pts.len();
        let segs = if closed { n } else { n - 1 };
        let dir = |a: (f64, f64), b: (f64, f64)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = dx.hypot(dy);
            (dx / l, dy / l)
        };
        for k in 0..segs {
            let (a, b) = (pts[k], pts[(k + 1) % n]);
            let d = dir(a, b);
            let nn = (-d.1 * r, d.0 * r);
            self.polygon(&[(a.0 + nn.0, a.1 + nn.1), (b.0 + nn.0, b.1 + nn.1), (b.0 - nn.0, b.1 - nn.1), (a.0 - nn.0, a.1 - nn.1)]);
        }
        for k in 1..n - if closed { 0 } else { 1 } {
            let d0 = dir(pts[k - 1], pts[k]);
            let d1 = dir(pts[k], pts[(k + 1) % n]);
            self.join_at(pts[k], d0, d1);
        }
        if closed {
            self.join_at(pts[0], dir(pts[n - 1], pts[0]), dir(pts[0], pts[1]));
        } else {
            let d0 = dir(pts[1], pts[0]);
            self.cap_at(pts[0], d0);
            let d1 = dir(pts[n - 2], pts[n - 1]);
            self.cap_at(pts[n - 1], d1);
        }
    }
}

/// A polyline cut by the dash pattern (`dashes`: on, off, on, off…; from `offset` into it): its pieces, open.
fn dashed(pts: &[(f64, f64)], closed: bool, dashes: &[f64], offset: f64, out: &mut Vec<Vec<(f64, f64)>>) {
    let total: f64 = dashes.iter().sum();
    if !(total > 0.0) || !total.is_finite() {
        return;
    }
    let mut phase = offset.rem_euclid(total);
    let mut k = 0;
    while phase >= dashes[k] {
        phase -= dashes[k];
        k = (k + 1) % dashes.len();
    }
    let mut left = dashes[k] - phase;
    let mut on = k % 2 == 0;
    let mut piece: Vec<(f64, f64)> = if on { vec![pts[0]] } else { Vec::new() };
    let n = pts.len();
    let segs = if closed { n } else { n - 1 };
    let mut cuts = 0usize;
    for s in 0..segs {
        let (mut a, b) = (pts[s], pts[(s + 1) % n]);
        let mut len = (b.0 - a.0).hypot(b.1 - a.1);
        while len > left {
            let t = left / len;
            let c = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            if on {
                piece.push(c);
                out.push(std::mem::take(&mut piece));
            } else {
                piece = vec![c];
            }
            on = !on;
            len -= left;
            a = c;
            k = (k + 1) % dashes.len();
            left = dashes[k];
            cuts += 1;
            if cuts > 1 << 20 {
                return;
            }
        }
        left -= len;
        if on {
            piece.push(b);
        }
    }
    if on && piece.len() >= 2 {
        out.push(piece);
    }
}

/// The outline of the stroke `cmds` asks for (`STROKE`): polygons as `fill` takes them, nonzero. None when cut short or
/// past OUTLINE_MAX; empty when there is nothing to stroke (a width of 0, a transform that flattens everything).
fn stroke_outline(cmds: &[f64]) -> Option<Vec<f64>> {
    let head = cmds.get(1..13)?;
    let (w, cap, join, limit) = (head[0], head[1], head[2], head[3]);
    let m = [head[4], head[5], head[6], head[7], head[8], head[9]];
    let offset = head[10];
    let nd = head[11];
    if !(nd >= 0.0 && nd <= 4096.0) || nd.fract() != 0.0 {
        return None;
    }
    let dashes = cmds.get(13..13 + nd as usize)?;
    let path = &cmds[13 + nd as usize..];
    if !(w.is_finite() && w > 0.0) || !m.iter().all(|v| v.is_finite()) || !(limit.is_finite() && limit > 0.0) || !offset.is_finite() {
        return Some(Vec::new());
    }
    let det = m[0] * m[3] - m[1] * m[2];
    if det == 0.0 || !det.is_finite() {
        return Some(Vec::new());
    }
    let inv = [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det, (m[2] * m[5] - m[3] * m[4]) / det, (m[1] * m[4] - m[0] * m[5]) / det];
    let (subs, closed) = flatten_subpaths(path)?;
    let mut st = Stroker { r: w / 2.0, cap: cap as u8, join: join as u8, limit, m, scale: det.abs().sqrt(), out: Vec::new(), over: false };
    let use_dashes = !dashes.is_empty() && dashes.iter().all(|d| d.is_finite() && *d >= 0.0) && dashes.iter().sum::<f64>() > 0.0;
    for (sub, &shut) in subs.iter().zip(closed.iter()) {
        let mut pts: Vec<(f64, f64)> = Vec::with_capacity(sub.len() / 2);
        for p in sub.chunks_exact(2) {
            let q = (inv[0] * p[0] + inv[2] * p[1] + inv[4], inv[1] * p[0] + inv[3] * p[1] + inv[5]);
            if !(q.0.is_finite() && q.1.is_finite()) {
                continue;
            }
            if pts.last().is_none_or(|l: &(f64, f64)| (l.0 - q.0).hypot(l.1 - q.1) > 1e-9) {
                pts.push(q);
            }
        }
        let mut shut = shut;
        if shut && pts.len() > 2 && { let (a, b) = (pts[0], pts[pts.len() - 1]); (a.0 - b.0).hypot(a.1 - b.1) <= 1e-9 } {
            pts.pop();
        }
        if pts.len() < 2 {
            continue;
        }
        if shut && pts.len() == 2 {
            // (There and back: its ends joined, not capped.)
            shut = true;
        }
        if use_dashes {
            let mut pieces = Vec::new();
            dashed(&pts, shut, dashes, offset, &mut pieces);
            for p in pieces {
                st.line(&p, false);
            }
        } else {
            st.line(&pts, shut);
        }
        if st.over {
            return None;
        }
    }
    Some(st.out)
}

/// A colour of the page's as the canvas takes it: straight 0xRRGGBBAA; -1 for what is no colour, -2 for currentcolor.
/// The bounds are the compiler's (native/lilyframe-compiler/src/css_color.rs).
pub fn color(text: &str) -> i64 {
    const LIMITS: lilyframe_css_color::Limits = lilyframe_css_color::Limits { colors: 32, math: 32 };
    if text.len() > 4096 {
        return -1;
    }
    match lilyframe_css_color::try_color(&text.to_ascii_lowercase(), LIMITS) {
        Some(Some(rgba)) => rgba as i64,
        Some(None) => -2,
        None => -1,
    }
}

/// dombind.c's `cssColor`: `color`.
///
/// # Safety
/// `text` has `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcanvas_color(text: *const u8, len: usize) -> i64 {
    if text.is_null() || len == 0 {
        return -1;
    }
    // SAFETY: as the caller says.
    let text = unsafe { std::slice::from_raw_parts(text, len) };
    crate::panics::kept("lfcanvas_color", || color(&String::from_utf8_lossy(text)), || {})
}

/// dombind.c's `canvasFill`: the path's commands (`flatten`) filled (`fill`): 1 when drawn, else 0.
///
/// # Safety
/// Each pointer has its length (or is null with 0; a null clip is none); `px` is changed by nothing else during the call
/// and overlaps none of the others.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcanvas_fill(
    px: *mut u8,
    px_len: usize,
    w: u32,
    path: *const f64,
    path_len: usize,
    spec: *const f64,
    spec_len: usize,
    clip: *const u8,
    clip_len: usize,
) -> u32 {
    if px.is_null() || spec.is_null() {
        return 0;
    }
    let px = unsafe { std::slice::from_raw_parts_mut(px, px_len) };
    let path = if path.is_null() || path_len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(path, path_len) } };
    let spec = unsafe { std::slice::from_raw_parts(spec, spec_len) };
    let clip = if clip.is_null() { None } else { Some(unsafe { std::slice::from_raw_parts(clip, clip_len) }) };
    crate::panics::kept("lfcanvas_fill", || flatten(path).is_some_and(|polygons| fill(px, w as usize, &polygons, spec, clip)) as u32, || {})
}

/// dombind.c's `canvasImage` (`image`): 1 when drawn, else 0.
///
/// # Safety
/// Each pointer has its length (or is null with 0; a null clip is none); `px` is changed by nothing else during the call
/// and overlaps none of the others.
#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcanvas_image(
    px: *mut u8,
    px_len: usize,
    w: u32,
    src: *const u8,
    src_len: usize,
    sw: u32,
    spec: *const f64,
    spec_len: usize,
    clip: *const u8,
    clip_len: usize,
) -> u32 {
    if px.is_null() || src.is_null() || spec.is_null() {
        return 0;
    }
    let px = unsafe { std::slice::from_raw_parts_mut(px, px_len) };
    let src = unsafe { std::slice::from_raw_parts(src, src_len) };
    let spec = unsafe { std::slice::from_raw_parts(spec, spec_len) };
    let clip = if clip.is_null() { None } else { Some(unsafe { std::slice::from_raw_parts(clip, clip_len) }) };
    crate::panics::kept("lfcanvas_image", || image(px, w as usize, src, sw as usize, spec, clip) as u32, || {})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(px: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * w + x) * 4;
        [px[i], px[i + 1], px[i + 2], px[i + 3]]
    }

    /// A circle's polygon (centre, radius), as 0864-canvas.js flattens an arc.
    fn circle(cx: f64, cy: f64, r: f64) -> Vec<f64> {
        let n = 64;
        let mut p = vec![n as f64];
        for k in 0..n {
            let a = k as f64 / n as f64 * std::f64::consts::TAU;
            p.extend([cx + r * a.cos(), cy + r * a.sin()]);
        }
        p
    }

    /// The dot grid at 1080p, in Rust alone: flattening, then filling (run in release, ignored).
    #[test]
    #[ignore]
    fn dot_grid_native_time() {
        let (w, h) = (1920usize, 1080usize);
        let mut cmds = vec![7.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        for y in (12..h).step_by(24) {
            for x in (12..w).step_by(24) {
                cmds.extend([0.0, x as f64 + 1.5, y as f64, 3.0, x as f64, y as f64, 1.5, 1.5, 0.0, 0.0, std::f64::consts::TAU, 0.0]);
            }
        }
        let mut px = vec![0u8; w * h * 4];
        let t = std::time::Instant::now();
        let polygons = flatten(&cmds).unwrap();
        let flat = t.elapsed();
        assert!(fill(&mut px, w, &polygons, &[0.0, 1.0, 0.0, 0.0, 255.0, 255.0, 255.0, 0.18], None));
        println!("flatten {:.2} ms, fill {:.2} ms, {} numbers", flat.as_secs_f64() * 1e3, (t.elapsed() - flat).as_secs_f64() * 1e3, polygons.len());
    }

    #[test]
    fn commands_are_flattened_through_their_transform() {
        // A square of 10 scaled by 2 and moved by (5, 0); a lone line left out; an arc closing on itself.
        let p = flatten(&[7.0, 2.0, 0.0, 0.0, 2.0, 5.0, 0.0, 0.0, 0.0, 0.0, 1.0, 10.0, 0.0, 1.0, 10.0, 10.0, 1.0, 0.0, 10.0, 2.0, 0.0, 50.0, 50.0, 1.0, 60.0, 60.0]).unwrap();
        assert_eq!(p, vec![4.0, 5.0, 0.0, 25.0, 0.0, 25.0, 20.0, 5.0, 20.0]);
        let arc = flatten(&[3.0, 10.0, 10.0, 5.0, 5.0, 0.0, 0.0, std::f64::consts::TAU, 0.0]).unwrap();
        let n = arc[0] as usize;
        assert!(n > 8 && arc.len() == 1 + 2 * n);
        assert!(arc[1..].chunks(2).all(|q| ((q[0] - 10.0).hypot(q[1] - 10.0) - 5.0).abs() < 1e-9));
        // A Path2D's base: its points through the context's transform.
        assert_eq!(flatten(&[8.0, 1.0, 0.0, 0.0, 1.0, 100.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0]).unwrap(), vec![3.0, 100.0, 0.0, 101.0, 0.0, 101.0, 1.0]);
        assert!(flatten(&[1.0, 2.0]).is_none());
    }

    #[test]
    fn a_circle_is_filled_with_soft_edges() {
        let mut px = vec![0u8; 20 * 20 * 4];
        assert!(fill(&mut px, 20, &circle(10.0, 10.0, 6.5), &[0.0, 1.0, 0.0, 0.0, 255.0, 0.0, 0.0, 1.0], None));
        assert_eq!(at(&px, 20, 10, 10), [255, 0, 0, 255]);
        assert_eq!(at(&px, 20, 1, 1)[3], 0);
        // On the edge: partly covered.
        let edge = at(&px, 20, 16, 10)[3];
        assert!(edge > 40 && edge < 215, "{edge}");
    }

    #[test]
    fn the_rules_differ_on_a_hole() {
        // A square with a square inside going the same way: nonzero fills the hole, even-odd leaves it.
        let outer = [4.0, 0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0, 10.0];
        let inner = [4.0, 3.0, 3.0, 7.0, 3.0, 7.0, 7.0, 3.0, 7.0];
        let path: Vec<f64> = outer.iter().chain(inner.iter()).copied().collect();
        let paint = [0.0, 0.0, 0.0, 255.0, 1.0];
        let mut a = vec![0u8; 10 * 10 * 4];
        fill(&mut a, 10, &path, &[[0.0, 1.0, 0.0].as_slice(), &paint].concat(), None);
        let mut b = vec![0u8; 10 * 10 * 4];
        fill(&mut b, 10, &path, &[[0.0, 1.0, 1.0].as_slice(), &paint].concat(), None);
        assert_eq!((at(&a, 10, 5, 5)[3], at(&b, 10, 5, 5)[3], at(&b, 10, 1, 1)[3]), (255, 0, 255));
    }

    #[test]
    fn lighter_adds_and_screen_and_multiply_mix() {
        let rect = [4.0, 0.0, 0.0, 4.0, 0.0, 4.0, 4.0, 0.0, 4.0];
        let paint = |op: f64, r: f64, g: f64, b: f64, a: f64| vec![op, 1.0, 0.0, 0.0, r, g, b, a];
        let mut px = vec![0u8; 4 * 4 * 4];
        fill(&mut px, 4, &rect, &paint(0.0, 100.0, 0.0, 0.0, 1.0), None);
        fill(&mut px, 4, &rect, &paint(1.0, 100.0, 50.0, 0.0, 1.0), None);
        assert_eq!(at(&px, 4, 1, 1), [200, 50, 0, 255]);
        // Screen of 0.5 grey on 0.5 grey: 0.75. Multiply: 0.25.
        let mut s = vec![0u8; 64];
        fill(&mut s, 4, &rect, &paint(0.0, 128.0, 128.0, 128.0, 1.0), None);
        fill(&mut s, 4, &rect, &paint(5.0, 128.0, 128.0, 128.0, 1.0), None);
        assert_eq!(at(&s, 4, 1, 1)[0], 192);
        let mut m = vec![0u8; 64];
        fill(&mut m, 4, &rect, &paint(0.0, 128.0, 128.0, 128.0, 1.0), None);
        fill(&mut m, 4, &rect, &paint(4.0, 128.0, 128.0, 128.0, 1.0), None);
        assert_eq!(at(&m, 4, 1, 1)[0], 64);
        // destination-out at half alpha halves what is there.
        let mut d = vec![0u8; 64];
        fill(&mut d, 4, &rect, &paint(0.0, 0.0, 0.0, 255.0, 1.0), None);
        fill(&mut d, 4, &rect, &paint(3.0, 0.0, 0.0, 0.0, 0.5), None);
        assert_eq!(at(&d, 4, 1, 1), [0, 0, 255, 128]);
    }

    #[test]
    fn a_radial_gradient_fades_from_its_centre() {
        let rect = [4.0, 0.0, 0.0, 21.0, 0.0, 21.0, 21.0, 0.0, 21.0];
        // Centre (10.5, 10.5), radius 10: blue at 0.5 alpha to blue transparent.
        let spec = [0.0, 1.0, 0.0, 2.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 10.5, 10.5, 0.0, 10.5, 10.5, 10.0, 2.0, 0.0, 0.0, 0.0, 255.0, 0.5, 1.0, 0.0, 0.0, 255.0, 0.0];
        let mut px = vec![0u8; 21 * 21 * 4];
        assert!(fill(&mut px, 21, &rect, &spec, None));
        assert_eq!(at(&px, 21, 10, 10), [0, 0, 255, 128]);
        let mid = at(&px, 21, 15, 10)[3];
        assert!((60..=68).contains(&mid), "{mid}");
        assert_eq!(at(&px, 21, 0, 0)[3], 0);
    }

    #[test]
    fn a_small_image_is_stretched_smoothly_or_not() {
        // 2x1: black then white, stretched to 8x1.
        let src = [0, 0, 0, 255, 255, 255, 255, 255];
        let spec = |smooth: f64| vec![0.0, 1.0, smooth, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 2.0, 1.0, 0.0, 0.0, 8.0, 1.0];
        let mut near = vec![0u8; 8 * 4];
        image(&mut near, 8, &src, 2, &spec(0.0), None);
        assert_eq!((at(&near, 8, 3, 0)[0], at(&near, 8, 4, 0)[0]), (0, 255));
        let mut soft = vec![0u8; 8 * 4];
        image(&mut soft, 8, &src, 2, &spec(1.0), None);
        let row: Vec<u8> = (0..8).map(|x| at(&soft, 8, x, 0)[0]).collect();
        assert_eq!((row[0], row[7]), (0, 255), "{row:?}");
        assert!(row.windows(2).all(|p| p[0] <= p[1]) && row[3] > 0 && row[4] < 255, "{row:?}");
    }


    /// A stroke's commands: STROKE's head (width, cap, join, miter limit, the transform, the dash offset and dashes),
    /// then the path's.
    fn stroke_cmds(width: f64, cap: f64, join: f64, m: [f64; 6], dashes: &[f64], path: &[f64]) -> Vec<f64> {
        let mut c = vec![STROKE, width, cap, join, 10.0];
        c.extend(m);
        c.extend([0.0, dashes.len() as f64]);
        c.extend_from_slice(dashes);
        c.extend([7.0, m[0], m[1], m[2], m[3], m[4], m[5]]);
        c.extend_from_slice(path);
        c
    }

    const ID: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    const BLACK: [f64; 8] = [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];

    fn stroked(w: usize, cmds: &[f64]) -> Vec<u8> {
        let mut px = vec![0u8; w * w * 4];
        let outline = flatten(cmds).expect("an outline");
        fill(&mut px, w, &outline, &BLACK, None);
        px
    }

    /// A line of width 4: two pixels each side of it, its ends as its cap says (butt at the ends, square half its width
    /// past them, round a half disc).
    #[test]
    fn a_line_is_stroked_with_its_width_and_caps() {
        let line = [0.0, 10.0, 10.0, 1.0, 30.0, 10.0];
        let butt = stroked(40, &stroke_cmds(4.0, 0.0, 0.0, ID, &[], &line));
        for y in 8..12 {
            assert_eq!(at(&butt, 40, 20, y)[3], 255, "row {y}");
        }
        assert_eq!(at(&butt, 40, 20, 7)[3], 0);
        assert_eq!(at(&butt, 40, 20, 12)[3], 0);
        assert_eq!(at(&butt, 40, 9, 10)[3], 0, "butt: nothing past the end");
        assert_eq!(at(&butt, 40, 10, 10)[3], 255);
        let square = stroked(40, &stroke_cmds(4.0, 2.0, 0.0, ID, &[], &line));
        assert_eq!(at(&square, 40, 8, 10)[3], 255, "square: half the width past the end");
        assert_eq!(at(&square, 40, 7, 10)[3], 0);
        assert_eq!(at(&square, 40, 31, 9)[3], 255);
        let round = stroked(40, &stroke_cmds(4.0, 1.0, 0.0, ID, &[], &line));
        assert_eq!(at(&round, 40, 9, 10)[3], 255, "round: a half disc");
        assert!(at(&round, 40, 8, 8)[3] < 128, "{:?}", at(&round, 40, 8, 8));
        assert_eq!(at(&round, 40, 7, 10)[3], 0);
    }

    /// A right angle joined: the miter's corner filled, the bevel's cut, the round's rounded.
    #[test]
    fn a_corner_is_joined_as_its_join_says() {
        let corner = [0.0, 10.0, 10.0, 1.0, 30.0, 10.0, 1.0, 30.0, 30.0];
        let miter = stroked(40, &stroke_cmds(4.0, 0.0, 0.0, ID, &[], &corner));
        assert_eq!(at(&miter, 40, 31, 8)[3], 255);
        let bevel = stroked(40, &stroke_cmds(4.0, 0.0, 2.0, ID, &[], &corner));
        assert!(at(&bevel, 40, 31, 8)[3] < 128, "{:?}", at(&bevel, 40, 31, 8));
        assert_eq!(at(&bevel, 40, 30, 9)[3], 255);
        let round = stroked(40, &stroke_cmds(4.0, 0.0, 1.0, ID, &[], &corner));
        let a = at(&round, 40, 31, 8)[3];
        assert!(a > at(&bevel, 40, 31, 8)[3] && a < 255, "{a}");
        // (A miter longer than the limit: beveled. 10 limits a corner of 11.5 degrees or more.)
        let sharp = [0.0, 0.0, 10.0, 1.0, 30.0, 10.0, 1.0, 0.0, 12.0];
        let mut c = stroke_cmds(4.0, 0.0, 0.0, ID, &[], &sharp);
        let px = stroked(60, &c);
        assert_eq!(at(&px, 60, 40, 9)[3], 0, "beveled past the limit");
        c[4] = 100.0;
        let px = stroked(60, &c);
        assert_eq!(at(&px, 60, 40, 9)[3], 255, "mitered within it");
    }

    /// A closed path is joined at its start, not capped; the inside left alone.
    #[test]
    fn a_closed_rectangle_is_joined_all_round() {
        let rect = [0.0, 10.0, 10.0, 1.0, 30.0, 10.0, 1.0, 30.0, 30.0, 1.0, 10.0, 30.0, 2.0];
        let px = stroked(40, &stroke_cmds(2.0, 0.0, 0.0, ID, &[], &rect));
        for (x, y) in [(9, 9), (9, 20), (10, 20), (20, 9), (30, 30), (30, 9)] {
            assert_eq!(at(&px, 40, x, y)[3], 255, "({x}, {y})");
        }
        for (x, y) in [(20, 20), (11, 20), (8, 20), (20, 31 + 1)] {
            assert_eq!(at(&px, 40, x, y)[3], 0, "({x}, {y})");
        }
    }

    /// Dashes along the line, from the offset; the transform scales the width (a line of 1 through scale(2): 2 pixels).
    #[test]
    fn dashes_and_the_transform() {
        let line = [0.0, 0.0, 10.0, 1.0, 40.0, 10.0];
        let px = stroked(40, &stroke_cmds(2.0, 0.0, 0.0, ID, &[4.0, 4.0], &line));
        for x in [1, 2, 9, 10, 17] {
            assert_eq!(at(&px, 40, x, 10)[3], 255, "on at {x}");
        }
        for x in [5, 6, 13, 14, 21] {
            assert_eq!(at(&px, 40, x, 10)[3], 0, "off at {x}");
        }
        let scaled = [2.0, 0.0, 0.0, 2.0, 0.0, 0.0];
        let px = stroked(40, &stroke_cmds(1.0, 0.0, 0.0, scaled, &[], &[0.0, 2.0, 5.0, 1.0, 15.0, 5.0]));
        assert_eq!(at(&px, 40, 10, 9)[3], 255);
        assert_eq!(at(&px, 40, 10, 10)[3], 255);
        assert_eq!(at(&px, 40, 10, 8)[3], 0);
        assert_eq!(at(&px, 40, 10, 11)[3], 0);
    }

    /// What a page may give: nothing drawn for a width of 0, NaN, a flat transform; a path of a million round joins
    /// past the outline's bound gives none, at once; a head cut short is None.
    #[test]
    fn a_hostile_stroke_draws_nothing() {
        let line = [0.0, 0.0, 10.0, 1.0, 40.0, 10.0];
        for c in [
            stroke_cmds(0.0, 0.0, 0.0, ID, &[], &line),
            stroke_cmds(f64::NAN, 0.0, 0.0, ID, &[], &line),
            stroke_cmds(2.0, 0.0, 0.0, [0.0; 6], &[], &line),
        ] {
            assert_eq!(flatten(&c).map(|o| o.len()), Some(0));
        }
        assert!(flatten(&[STROKE, 1.0, 0.0]).is_none());
        assert!(flatten(&[STROKE, 1.0, 0.0, 0.0, 10.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1e9]).is_none());
        let mut zigzag = vec![0.0, 0.0, 0.0];
        for k in 0..200_000 {
            zigzag.extend([1.0, k as f64, if k % 2 == 0 { 0.0 } else { 50.0 }]);
        }
        let t = std::time::Instant::now();
        assert!(flatten(&stroke_cmds(40.0, 1.0, 1.0, ID, &[], &zigzag)).is_none());
        assert!(t.elapsed().as_secs_f64() < 5.0, "{:?}", t.elapsed());
    }
}

#[cfg(test)]
mod text_tests {
    use super::text::*;

    fn spec(families: &str, weight: f64, italic: bool, size: f64, text: &str) -> String {
        format!("{families}\0{weight}\0{}\0{size}\0{text}", if italic { 1 } else { 0 })
    }

    fn call(s: &str, outline: bool) -> Vec<f64> {
        let mut out = vec![0.0; 1 << 16];
        let n = unsafe { lfcanvas_text(s.as_ptr(), s.len(), outline as u32, out.as_mut_ptr(), out.len()) };
        assert!(n >= 0, "{n}");
        out.truncate(n as usize);
        out
    }

    #[test]
    fn the_spec_is_read_and_hostile_ones_refused() {
        let s = spec("Arial, sans-serif", 700.0, true, 12.0, "hi");
        let (f, t) = parse_spec(&s).unwrap();
        assert_eq!(f.families, vec!["Arial", "sans-serif"]);
        assert_eq!((f.weight, f.italic, f.size, t), (700.0, true, 12.0, "hi"));
        for bad in ["", "a\0b\00\012\0t", "a\0400\00\0NaN\0t", "a\0400\00\0-1\0t", "a\0400\00\01e9\0t", "a\0400\00\0inf\0t"] {
            assert!(parse_spec(bad).is_none(), "{bad:?}");
        }
        // (a NUL in the text is the text's)
        assert_eq!(parse_spec("a\0400\00\010\0x\0y").unwrap().1, "x\0y");
        let mut out = [0.0; 4];
        assert_eq!(unsafe { lfcanvas_text(std::ptr::null(), 0, 1, out.as_mut_ptr(), 4) }, 0);
        assert_eq!(unsafe { lfcanvas_text(b"x".as_ptr(), 1, 1, out.as_mut_ptr(), 4) }, 0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn helvetica_is_measured_and_outlined() {
        let m = call(&spec("sans-serif", 400.0, false, 100.0, "Hello"), false);
        assert_eq!(m.len(), METRICS);
        let (width, left, right, ascent, descent, fa, fd, ta, td) = (m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8]);
        eprintln!("Hello 100px Helvetica: {m:?}");
        // (Helvetica's advances: H 722, e 556, l 222, o 556 of 1000)
        assert!((width - 227.8).abs() < 0.5, "{width}");
        assert!(left.abs() < 15.0 && (right - width).abs() < 15.0);
        assert!(ascent > 60.0 && ascent < 80.0 && descent.abs() < 5.0, "{ascent} {descent}");
        assert!(fa > 70.0 && fa < 100.0 && fd > 15.0 && fd < 30.0, "{fa} {fd}");
        assert!((ta + td - 100.0).abs() < 1e-6);
        let o = call(&spec("sans-serif", 400.0, false, 100.0, "Hello"), true);
        assert_eq!(&o[..METRICS], &m[..]);
        assert!(o.len() > METRICS + 40);
        assert_eq!(o[METRICS], 0.0, "an outline begins with a moveTo");
        // every command whole, and its points within the ink's box (y down: up is negative)
        let mut i = METRICS;
        while i < o.len() {
            let n = match o[i] as i32 { 0 | 1 => 2, 2 => 0, 4 => 4, 5 => 6, k => panic!("command {k}") };
            for k in 0..n / 2 {
                let (x, y) = (o[i + 1 + 2 * k], o[i + 2 + 2 * k]);
                assert!(x > -left - 1.0 && x < right + 1.0 && y > -ascent - 1.0 && y < descent + 1.0, "{x},{y}");
            }
            i += 1 + n;
        }
        assert_eq!(i, o.len());
        // a font the system lacks: the next family; bold wider
        let n = call(&spec("NoSuchFontAnywhere, sans-serif", 400.0, false, 100.0, "Hello"), false);
        assert_eq!(n, m);
        let b = call(&spec("sans-serif", 700.0, false, 100.0, "Hello"), false);
        assert!(b[0] > width + 5.0, "{}", b[0]);
        // serif and monospace are other fonts; a monospaced one: each letter the same advance
        let t = call(&spec("serif", 400.0, false, 100.0, "Hello"), false);
        assert!((t[0] - width).abs() > 5.0);
        let c1 = call(&spec("monospace", 400.0, false, 100.0, "iiii"), false)[0];
        let c2 = call(&spec("monospace", 400.0, false, 100.0, "WWWW"), false)[0];
        assert!((c1 - c2).abs() < 1e-6 && c1 > 200.0);
        // text the font lacks: a fallback's glyphs, still outlined
        let k = call(&spec("sans-serif", 400.0, false, 50.0, "漢字"), true);
        assert!(k[0] > 90.0 && k.len() > METRICS + 20, "{}", k[0]);
        // empty text: nothing, measured 0
        let e = call(&spec("sans-serif", 400.0, false, 50.0, ""), true);
        assert_eq!(e[0], 0.0);
        assert_eq!(e.len(), METRICS);
        // too short a buffer: how many are needed
        let mut out = [0.0; 3];
        let s = spec("sans-serif", 400.0, false, 100.0, "Hello");
        assert_eq!(unsafe { lfcanvas_text(s.as_ptr(), s.len(), 1, out.as_mut_ptr(), 3) }, -(o.len() as i64));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn hostile_text_is_bounded() {
        let long = "W".repeat(1 << 18);
        let s = spec("sans-serif", 400.0, false, 100.0, &long);
        let mut out = vec![0.0; OUTLINE_MAX + 100];
        let n = unsafe { lfcanvas_text(s.as_ptr(), s.len(), 1, out.as_mut_ptr(), out.len()) };
        assert!(n as usize <= OUTLINE_MAX.max(METRICS), "{n}");
        // (cut at 65536 characters)
        assert!(out[0] > 0.0 && out[0] < 65537.0 * 100.0);
        let s = spec(&"x,".repeat(10000), 400.0, false, 10.0, "\u{0}\u{FFFF}\u{10FFFF}\u{202E}abc");
        let n = unsafe { lfcanvas_text(s.as_ptr(), s.len(), 1, out.as_mut_ptr(), out.len()) };
        assert!(n >= METRICS as i64);
        let bad = [0xffu8, 0xfe, 0, b'4', 0, b'0', 0, b'9', 0, 0xc3];
        let n = unsafe { lfcanvas_text(bad.as_ptr(), bad.len(), 1, out.as_mut_ptr(), out.len()) };
        assert!(n >= 0);
    }
}
