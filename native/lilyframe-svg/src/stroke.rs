//! Strokes as SVG 2 §13.5 draws them (Skia's stroker in Chromium): each subpath, in user space, cut by
//! `stroke-dasharray` and `stroke-dashoffset`, widened by `stroke-width`, its segments joined by `stroke-linejoin` (miter
//! within `stroke-miterlimit`, else bevel; round; bevel) and its open ends capped by `stroke-linecap` (butt, round,
//! square); a zero-length subpath with round or square caps is a dot. The pieces are contours wound one way, filled
//! non-zero, then mapped to the canvas: a stroke under a non-uniform transform is stretched as the shape is.
//!
//! The form controls the hosts draw through the engine keep the first stroker (`data-lily-stroke="legacy"` on their
//! root: butt caps, round joins, widened on the canvas), tuned to Edge's pixels.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Join {
    Miter,
    Round,
    Bevel,
}

/// How a stroke is drawn, in user units.
pub(crate) struct Style<'a> {
    pub width: f32,
    pub cap: Cap,
    pub join: Join,
    pub miter_limit: f32,
    pub dashes: &'a [f32],
    pub dash_offset: f32,
    /// User units per device pixel: how finely round pieces are flattened.
    pub pixel: f32,
}

/// The stroke's outline of `shape` (user space): contours, each wound clockwise.
pub(crate) fn outline(shape: &Shape, style: &Style) -> Vec<Vec<V2>> {
    let mut out: Vec<Vec<V2>> = Vec::new();
    let half = style.width / 2.0;
    if half <= 0.0 || half.is_nan() {
        return out;
    }
    for (points, closed) in shape {
        // Repeated points taken out: they have no direction.
        let mut p: Vec<V2> = Vec::with_capacity(points.len());
        for &q in points {
            if p.last().is_none_or(|l: &V2| (l.x - q.x).abs() > 1e-6 || (l.y - q.y).abs() > 1e-6) {
                p.push(q);
            }
        }
        let mut closed = *closed;
        if closed && p.len() > 2 && p[0] == p[p.len() - 1] {
            p.pop();
        }
        if p.len() == 1 {
            // A zero-length subpath: a dot for round and square caps.
            match style.cap {
                Cap::Round => out.push(clockwise(circle(p[0], half, style.pixel))),
                Cap::Square => out.push(clockwise(vec![
                    p[0] + v2(-half, -half),
                    p[0] + v2(half, -half),
                    p[0] + v2(half, half),
                    p[0] + v2(-half, half),
                ])),
                Cap::Butt => {}
            }
            continue;
        }
        if p.len() == 2 {
            closed = false;
        }
        if style.dashes.is_empty() {
            stroke_polyline(&p, closed, style, &mut out);
        } else {
            let mut ring = p.clone();
            if closed {
                ring.push(p[0]);
            }
            for piece in dash(&ring, style.dashes, style.dash_offset) {
                let mut d: Vec<V2> = Vec::with_capacity(piece.len());
                for q in piece {
                    if d.last().is_none_or(|l: &V2| (l.x - q.x).abs() > 1e-6 || (l.y - q.y).abs() > 1e-6) {
                        d.push(q);
                    }
                }
                if d.len() == 1 {
                    // A dash of no length: a dot for round caps (square ones need a direction: none drawn).
                    if style.cap == Cap::Round {
                        out.push(clockwise(circle(d[0], half, style.pixel)));
                    }
                    continue;
                }
                stroke_polyline(&d, false, style, &mut out);
            }
        }
    }
    out
}

/// `stroke-dasharray`: lengths (em of the font size) by commas or spaces, repeated to an even count; none, a negative
/// length or a pattern of no length is no dashing.
pub(crate) fn dash_array(text: &str, font_size: f64) -> Vec<f32> {
    let t = text.trim();
    if t.is_empty() || t == "none" {
        return Vec::new();
    }
    let mut v: Vec<f32> = Vec::new();
    for part in t.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()) {
        let value = if let Some(em) = part.strip_suffix("em") {
            parse_float(em).map(|e| e * font_size)
        } else {
            super::length(Some(part))
        };
        match value {
            Some(x) if x >= 0.0 => v.push(x as f32),
            _ => return Vec::new(),
        }
    }
    if v.iter().sum::<f32>() <= 0.0 {
        return Vec::new();
    }
    if v.len() % 2 == 1 {
        let copy = v.clone();
        v.extend(copy);
    }
    v
}

fn length(v: V2) -> f32 {
    (v.x * v.x + v.y * v.y).sqrt()
}

fn normal(a: V2, b: V2) -> V2 {
    let d = b - a;
    let l = length(d);
    if l < 1e-12 { v2(0.0, 0.0) } else { v2(-d.y / l, d.x / l) }
}

/// A polyline cut into its dashes (lengths along it, the pattern repeated from `offset`).
fn dash(points: &[V2], pattern: &[f32], offset: f32) -> Vec<Vec<V2>> {
    let total: f32 = pattern.iter().sum();
    let mut out: Vec<Vec<V2>> = Vec::new();
    if total <= 0.0 || total.is_nan() {
        return vec![points.to_vec()];
    }
    // Where in the pattern the path starts.
    let mut at = offset.rem_euclid(total);
    let mut index = 0;
    while at >= pattern[index] {
        at -= pattern[index];
        index = (index + 1) % pattern.len();
    }
    let mut left = pattern[index] - at;
    let mut on = index % 2 == 0;
    let mut current: Vec<V2> = if on { vec![points[0]] } else { Vec::new() };
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let segment = length(b - a);
        let mut done = 0.0f32;
        while segment - done > left {
            done += left;
            let p = a + (b - a) * (done / segment);
            if on {
                current.push(p);
                out.push(std::mem::take(&mut current));
            } else {
                current = vec![p];
            }
            on = !on;
            index = (index + 1) % pattern.len();
            left = pattern[index];
            if out.len() > 100_000 {
                return out;
            }
        }
        left -= segment - done;
        if on {
            current.push(b);
        }
    }
    if on && current.len() > 1 {
        out.push(current);
    }
    out
}

/// One polyline's stroke: a quadrilateral per segment, a join at each corner, caps at the ends of an open one.
fn stroke_polyline(p: &[V2], closed: bool, style: &Style, out: &mut Vec<Vec<V2>>) {
    let n = p.len();
    if n < 2 {
        return;
    }
    let half = style.width / 2.0;
    let segments = if closed { n } else { n - 1 };
    for i in 0..segments {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let m = normal(a, b) * half;
        if m.x == 0.0 && m.y == 0.0 {
            continue;
        }
        out.push(clockwise(vec![a + m, b + m, b - m, a - m]));
    }
    let corners: Vec<usize> = if closed { (0..n).collect() } else { (1..n - 1).collect() };
    for i in corners {
        let (before, at, after) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
        join(before, at, after, style, out);
    }
    if !closed {
        cap(p[1], p[0], style, out);
        cap(p[n - 2], p[n - 1], style, out);
    }
}

/// The join at `at` between the segment from `before` and the one to `after`.
fn join(before: V2, at: V2, after: V2, style: &Style, out: &mut Vec<Vec<V2>>) {
    let half = style.width / 2.0;
    let (n0, n1) = (normal(before, at), normal(at, after));
    let cross = (at.x - before.x) * (after.y - at.y) - (at.y - before.y) * (after.x - at.x);
    if cross.abs() < 1e-9 && n0.x * n1.x + n0.y * n1.y > 0.0 {
        return; // Straight on: nothing to fill.
    }
    // The outer side of the turn.
    let s = if cross > 0.0 { -1.0 } else { 1.0 };
    let (o0, o1) = (at + n0 * (half * s), at + n1 * (half * s));
    match style.join {
        Join::Round => out.push(clockwise(circle(at, half, style.pixel))),
        Join::Bevel => out.push(clockwise(vec![at, o0, o1])),
        Join::Miter => {
            // The miter's tip: where the two outer edges meet; its length over the width is 1 / sin(θ / 2).
            let cos = (n0.x * n1.x + n0.y * n1.y).clamp(-1.0, 1.0);
            let half_angle_sin = ((1.0 + cos) / 2.0).sqrt(); // cos of half the turn = sin of half the inner angle
            if half_angle_sin > 1e-6 && 1.0 / half_angle_sin <= style.miter_limit {
                let bisector = n0 + n1;
                let l = length(bisector);
                if l > 1e-9 {
                    let tip = at + bisector * (half * s / (l * half_angle_sin));
                    out.push(clockwise(vec![at, o0, tip, o1]));
                    return;
                }
            }
            out.push(clockwise(vec![at, o0, o1]));
        }
    }
}

/// The cap at `end`, the segment coming from `from`.
fn cap(from: V2, end: V2, style: &Style, out: &mut Vec<Vec<V2>>) {
    let half = style.width / 2.0;
    let d = end - from;
    let l = length(d);
    if l < 1e-12 {
        return;
    }
    let t = d * (half / l);
    let m = v2(-t.y, t.x);
    match style.cap {
        Cap::Butt => {}
        Cap::Square => out.push(clockwise(vec![end + m, end + m + t, end - m + t, end - m])),
        Cap::Round => out.push(clockwise(circle(end, half, style.pixel))),
    }
}

/// A circle as a polygon fine enough at the canvas's scale (`pixel` user units a pixel): at most a tenth of a pixel off.
fn circle(c: V2, r: f32, pixel: f32) -> Vec<V2> {
    let tolerance = (0.1 * pixel).max(1e-4);
    let step = if r > tolerance { 2.0 * (1.0 - tolerance / r).clamp(-1.0, 1.0).acos() } else { std::f32::consts::FRAC_PI_2 };
    let n = ((std::f32::consts::TAU / step.max(1e-3)).ceil() as usize).clamp(8, 256);
    (0..n).map(|k| {
        let a = k as f32 * std::f32::consts::TAU / n as f32;
        c + v2(a.cos(), a.sin()) * r
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_cut_the_path() {
        let d = dash(&[v2(0.0, 0.0), v2(10.0, 0.0)], &[2.0, 3.0], 0.0);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0], vec![v2(0.0, 0.0), v2(2.0, 0.0)]);
        assert_eq!(d[1], vec![v2(5.0, 0.0), v2(7.0, 0.0)]);
        // An offset starts inside the pattern.
        let d = dash(&[v2(0.0, 0.0), v2(10.0, 0.0)], &[2.0, 3.0], 1.0);
        assert_eq!(d[0], vec![v2(0.0, 0.0), v2(1.0, 0.0)]);
    }

    #[test]
    fn a_square_caps_line_reaches_past_its_ends() {
        let style = Style { width: 2.0, cap: Cap::Square, join: Join::Miter, miter_limit: 4.0, dashes: &[], dash_offset: 0.0, pixel: 1.0 };
        let o = outline(&vec![(vec![v2(0.0, 0.0), v2(10.0, 0.0)], false)], &style);
        let min_x = o.iter().flatten().map(|p| p.x).fold(f32::MAX, f32::min);
        let max_x = o.iter().flatten().map(|p| p.x).fold(f32::MIN, f32::max);
        assert_eq!((min_x, max_x), (-1.0, 11.0));
    }
}
