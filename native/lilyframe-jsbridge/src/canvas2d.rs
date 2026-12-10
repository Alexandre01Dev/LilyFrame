//! The pixels of a 2D canvas's fills and image draws (the HTML Standard's CanvasRenderingContext2D), done here rather
//! than in the page's engine: `__dom.canvasFill` and `__dom.canvasImage` (dombind.c for QuickJS, v8world.rs for V8),
//! called by src/dom/js/0864-canvas.js. Its bitmap is the context's own, straight RGBA as getImageData gives it; a path
//! comes already flattened into polygons in device pixels (the context's transform applied as it was built), filled
//! with antialiasing (four sub-rows a pixel, exact coverage across) by the nonzero or the even-odd rule; a paint is a
//! colour, a linear or a radial gradient (Skia's interpolation: straight colours, stops padded at the ends); each pixel
//! is composed by the context's globalCompositeOperation (source-over, lighter, copy, destination-out, multiply,
//! screen; others as source-over) and its globalAlpha, as Chromium composes them, premultiplied. An image is drawn
//! through the transform, sampled bilinearly when imageSmoothingEnabled (its edges clamped to the source rectangle, as
//! Skia's kStrict constraint), else at the nearest pixel. Kassina's background (task « canvas 2D natif »): six swirls of
//! three radial gradients each, `lighter`, a fifth of the size and stretched smoothly, and a grid of dots that light up.

/// globalCompositeOperation's operators this draws as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    SourceOver,
    Lighter,
    Copy,
    DestinationOut,
    Multiply,
    Screen,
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
        Op::SourceOver | Op::Copy => [s[0] + d[0] * (1.0 - sa), s[1] + d[1] * (1.0 - sa), s[2] + d[2] * (1.0 - sa), sa + da * (1.0 - sa)],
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
    px[i] = (p[0] * k).round().clamp(0.0, 255.0) as u8;
    px[i + 1] = (p[1] * k).round().clamp(0.0, 255.0) as u8;
    px[i + 2] = (p[2] * k).round().clamp(0.0, 255.0) as u8;
    px[i + 3] = (a * 255.0).round() as u8;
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
/// (`read_paint`). False when the spec says nothing it can draw (the bitmap untouched).
pub fn fill(px: &mut [u8], w: usize, path: &[f64], spec: &[f64]) -> bool {
    if w == 0 || px.len() % (w * 4) != 0 || spec.len() < 4 {
        return false;
    }
    let h = px.len() / (w * 4);
    let (op, alpha, evenodd) = (Op::of(spec[0]), spec[1].clamp(0.0, 1.0) as f32, spec[2] != 0.0);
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
            px[y * w * 4..(y + 1) * w * 4].fill(0);
        }
    }
    let mut cover = vec![0f32; w + 1];
    let mut active: Vec<usize> = Vec::new();
    let mut next = 0;
    let mut crossings: Vec<(f64, i32)> = Vec::new();
    // (The pixels a row's spans touched: only those are painted, not the whole width between the first and the last.)
    let mut touched: Vec<(usize, usize)> = Vec::new();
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
                px[row + x * 4..row + x * 4 + 4].fill(0);
            }
        }
        if op == Op::Copy {
            touched.clear();
            if lo < hi {
                touched.push((lo, hi));
            }
        }
        touched.sort_unstable();
        let mut merged: Vec<(usize, usize)> = Vec::with_capacity(touched.len());
        for &(a, b) in &touched {
            match merged.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        for x in merged.iter().flat_map(|&(a, b)| a..b) {
            let c = cover[x].min(1.0);
            cover[x] = 0.0;
            if c <= 0.0 && op != Op::Copy {
                continue;
            }
            let i = row + x * 4;
            let Some(col) = paint.at(x as f64 + 0.5, y as f64 + 0.5) else {
                if op == Op::Copy {
                    px[i..i + 4].fill(0);
                }
                continue;
            };
            let a = col[3] * alpha * c;
            let s = [col[0] * a, col[1] * a, col[2] * a, a];
            if op == Op::Copy {
                // (What the path covers replaces the bitmap, its edge blending with transparent.)
                store(px, i, s);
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
/// where it goes in user space (dx, dy, dW, dH). False when there is nothing to draw.
pub fn image(px: &mut [u8], w: usize, src: &[u8], sw: usize, spec: &[f64]) -> bool {
    if w == 0 || sw == 0 || px.len() % (w * 4) != 0 || src.len() % (sw * 4) != 0 || spec.len() < 17 {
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
            let s = [s[0] * alpha, s[1] * alpha, s[2] * alpha, s[3] * alpha];
            let i = (y * w + x) * 4;
            if op == Op::Copy { store(px, i, s) } else { compose(px, i, s, op) }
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
/// A subpath of fewer than three points is left out. None when the commands are cut short.
pub fn flatten(cmds: &[f64]) -> Option<Vec<f64>> {
    struct P {
        base: [f64; 6],
        m: [f64; 6],
        subs: Vec<Vec<f64>>,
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
            self.subs.push(vec![self.start[0], self.start[1]]);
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
    let mut p = P { base: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], subs: Vec::new(), cur: false, start: [0.0; 4], last: [0.0; 2] };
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
    let mut out = Vec::with_capacity(p.subs.iter().map(|s| s.len() + 1).sum());
    for s in p.subs.iter().filter(|s| s.len() >= 6) {
        out.push((s.len() / 2) as f64);
        out.extend_from_slice(s);
    }
    Some(out)
}

/// dombind.c's `canvasFill`: the path's commands (`flatten`) filled (`fill`): 1 when drawn, else 0.
///
/// # Safety
/// Each pointer has its length (or is null with 0); `px` is changed by nothing else during the call and overlaps
/// neither of the others.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcanvas_fill(px: *mut u8, px_len: usize, w: u32, path: *const f64, path_len: usize, spec: *const f64, spec_len: usize) -> u32 {
    if px.is_null() || spec.is_null() {
        return 0;
    }
    let px = unsafe { std::slice::from_raw_parts_mut(px, px_len) };
    let path = if path.is_null() || path_len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(path, path_len) } };
    let spec = unsafe { std::slice::from_raw_parts(spec, spec_len) };
    let Some(polygons) = flatten(path) else { return 0 };
    fill(px, w as usize, &polygons, spec) as u32
}

/// dombind.c's `canvasImage` (`image`): 1 when drawn, else 0.
///
/// # Safety
/// Each pointer has its length (or is null with 0); `px` is changed by nothing else during the call and overlaps
/// neither of the others.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcanvas_image(px: *mut u8, px_len: usize, w: u32, src: *const u8, src_len: usize, sw: u32, spec: *const f64, spec_len: usize) -> u32 {
    if px.is_null() || src.is_null() || spec.is_null() {
        return 0;
    }
    let px = unsafe { std::slice::from_raw_parts_mut(px, px_len) };
    let src = unsafe { std::slice::from_raw_parts(src, src_len) };
    let spec = unsafe { std::slice::from_raw_parts(spec, spec_len) };
    image(px, w as usize, src, sw as usize, spec) as u32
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
        assert!(fill(&mut px, w, &polygons, &[0.0, 1.0, 0.0, 0.0, 255.0, 255.0, 255.0, 0.18]));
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
        assert!(fill(&mut px, 20, &circle(10.0, 10.0, 6.5), &[0.0, 1.0, 0.0, 0.0, 255.0, 0.0, 0.0, 1.0]));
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
        fill(&mut a, 10, &path, &[[0.0, 1.0, 0.0].as_slice(), &paint].concat());
        let mut b = vec![0u8; 10 * 10 * 4];
        fill(&mut b, 10, &path, &[[0.0, 1.0, 1.0].as_slice(), &paint].concat());
        assert_eq!((at(&a, 10, 5, 5)[3], at(&b, 10, 5, 5)[3], at(&b, 10, 1, 1)[3]), (255, 0, 255));
    }

    #[test]
    fn lighter_adds_and_screen_and_multiply_mix() {
        let rect = [4.0, 0.0, 0.0, 4.0, 0.0, 4.0, 4.0, 0.0, 4.0];
        let paint = |op: f64, r: f64, g: f64, b: f64, a: f64| vec![op, 1.0, 0.0, 0.0, r, g, b, a];
        let mut px = vec![0u8; 4 * 4 * 4];
        fill(&mut px, 4, &rect, &paint(0.0, 100.0, 0.0, 0.0, 1.0));
        fill(&mut px, 4, &rect, &paint(1.0, 100.0, 50.0, 0.0, 1.0));
        assert_eq!(at(&px, 4, 1, 1), [200, 50, 0, 255]);
        // Screen of 0.5 grey on 0.5 grey: 0.75. Multiply: 0.25.
        let mut s = vec![0u8; 64];
        fill(&mut s, 4, &rect, &paint(0.0, 128.0, 128.0, 128.0, 1.0));
        fill(&mut s, 4, &rect, &paint(5.0, 128.0, 128.0, 128.0, 1.0));
        assert_eq!(at(&s, 4, 1, 1)[0], 192);
        let mut m = vec![0u8; 64];
        fill(&mut m, 4, &rect, &paint(0.0, 128.0, 128.0, 128.0, 1.0));
        fill(&mut m, 4, &rect, &paint(4.0, 128.0, 128.0, 128.0, 1.0));
        assert_eq!(at(&m, 4, 1, 1)[0], 64);
        // destination-out at half alpha halves what is there.
        let mut d = vec![0u8; 64];
        fill(&mut d, 4, &rect, &paint(0.0, 0.0, 0.0, 255.0, 1.0));
        fill(&mut d, 4, &rect, &paint(3.0, 0.0, 0.0, 0.0, 0.5));
        assert_eq!(at(&d, 4, 1, 1), [0, 0, 255, 128]);
    }

    #[test]
    fn a_radial_gradient_fades_from_its_centre() {
        let rect = [4.0, 0.0, 0.0, 21.0, 0.0, 21.0, 21.0, 0.0, 21.0];
        // Centre (10.5, 10.5), radius 10: blue at 0.5 alpha to blue transparent.
        let spec = [0.0, 1.0, 0.0, 2.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 10.5, 10.5, 0.0, 10.5, 10.5, 10.0, 2.0, 0.0, 0.0, 0.0, 255.0, 0.5, 1.0, 0.0, 0.0, 255.0, 0.0];
        let mut px = vec![0u8; 21 * 21 * 4];
        assert!(fill(&mut px, 21, &rect, &spec));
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
        image(&mut near, 8, &src, 2, &spec(0.0));
        assert_eq!((at(&near, 8, 3, 0)[0], at(&near, 8, 4, 0)[0]), (0, 255));
        let mut soft = vec![0u8; 8 * 4];
        image(&mut soft, 8, &src, 2, &spec(1.0));
        let row: Vec<u8> = (0..8).map(|x| at(&soft, 8, x, 0)[0]).collect();
        assert_eq!((row[0], row[7]), (0, 255), "{row:?}");
        assert!(row.windows(2).all(|p| p[0] <= p[1]) && row[3] > 0 && row[4] < 255, "{row:?}");
    }
}
