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
    let mut dashes = 0;
    for (points, closed) in shape {
        // Repeated points taken out: they have no direction.
        let mut p: Vec<V2> = Vec::with_capacity(points.len());
        for &q in points {
            if p.last().is_none_or(|l: &V2| (l.x - q.x).abs() > 1e-6 || (l.y - q.y).abs() > 1e-6) {
                p.push(q);
            }
        }
        let mut closed = *closed;
        // (Its end back at its start, an arc's rounding apart.)
        if closed && p.len() > 2 && length(p[0] - p[p.len() - 1]) <= 0.002 * style.pixel.min(1.0) {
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
            let mut pieces = dash(&ring, style.dashes, style.dash_offset, MOST_DASHES - dashes);
            dashes += pieces.len().min(MOST_DASHES - dashes);
            if closed {
                // A dash on through the subpath's start is one there, as Skia's is: no seam between its two ends.
                let end = ring[ring.len() - 1];
                let through = pieces.first().is_some_and(|d| d[0] == ring[0]) && pieces.last().is_some_and(|d| d[d.len() - 1] == end);
                if through && pieces.len() > 1 {
                    let first = pieces.remove(0);
                    pieces.last_mut().expect("two at least").extend(first);
                } else if through && turns_as_a_curve(p[p.len() - 1], p[0], p[1]) {
                    stroke_polyline(&p, true, style, &mut out);
                    continue;
                }
            }
            for piece in pieces {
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

/// How long a shape's outline is, in user units, each closed part back to its start.
pub(crate) fn long(shape: &Shape) -> f32 {
    let part = |(points, closed): &(Vec<V2>, bool)| {
        let open: f32 = points.windows(2).map(|w| length(w[1] - w[0])).sum();
        open + if let (true, Some(&first), Some(&last)) = (*closed, points.first(), points.last()) { length(first - last) } else { 0.0 }
    };
    shape.iter().map(part).sum()
}

fn length(v: V2) -> f32 {
    (v.x * v.x + v.y * v.y).sqrt()
}

/// Twice a contour's area, below zero wound the other way.
fn area(contour: &[V2]) -> f32 {
    contour.iter().zip(contour.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum()
}

fn normal(a: V2, b: V2) -> V2 {
    let d = b - a;
    let l = length(d);
    if l < 1e-12 { v2(0.0, 0.0) } else { v2(-d.y / l, d.x / l) }
}

/// Whether a path goes through `at` as a curve's pieces do: no corner to be seen.
fn turns_as_a_curve(before: V2, at: V2, after: V2) -> bool {
    let (n0, n1) = (normal(before, at), normal(at, after));
    n0.x * n1.x + n0.y * n1.y > 0.9
}

/// The most dashes a shape is cut in, all its subpaths together: a text's outlines, each cut in as many, took 900 MB.
const MOST_DASHES: usize = 100_000;

/// A polyline cut into its dashes, `most` at most (lengths along it, the pattern repeated from `offset`); two dashes with no gap
/// between them are one, and a pattern with no gap at all is the whole line.
fn dash(points: &[V2], pattern: &[f32], offset: f32, most: usize) -> Vec<Vec<V2>> {
    let total: f32 = pattern.iter().sum();
    let mut out: Vec<Vec<V2>> = Vec::new();
    if most == 0 {
        return out;
    }
    if total <= 0.0 || total.is_nan() || pattern.iter().skip(1).step_by(2).all(|gap| *gap <= 0.0) {
        return vec![points.to_vec()];
    }
    // Where in the pattern the path starts.
    let mut at = offset.rem_euclid(total);
    let mut index = 0;
    // (A dash of no length there is its dot.)
    while at > pattern[index] || (at == pattern[index] && at > 0.0) {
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
            let next = (index + 1) % pattern.len();
            if on && pattern[next] == 0.0 && left > 0.0 {
                index = (next + 1) % pattern.len();
                left = pattern[index];
                continue;
            }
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
            if out.len() >= most {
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

/// Where the stroke's two sides meet at `at`, a corner so slight (a curve's pieces) that its two segments' sides and its
/// join are one line on each side: the way from `at` to the first of them. None at another corner.
fn slight(before: V2, at: V2, after: V2, style: &Style) -> Option<V2> {
    let half = style.width / 2.0;
    let (n0, n1) = (normal(before, at), normal(at, after));
    let middle = n0 + n1;
    let cos = length(middle) / 2.0; // of half the turn
    if cos.is_nan() || cos <= 0.97 {
        return None;
    }
    // What the inner side takes of each segment, and how far past a round or a flat join the outer one meets.
    let tan = (1.0 - cos * cos).max(0.0).sqrt() / cos;
    let past = half * (1.0 / cos - 1.0);
    let short = length(at - before).min(length(after - at));
    let drawn = (style.join == Join::Miter && style.miter_limit * cos >= 1.0) || past <= 0.02 * style.pixel;
    (drawn && half * tan <= 0.45 * short).then(|| middle * (half / (2.0 * cos * cos)))
}

/// One polyline's stroke: a quadrilateral per segment, a join at each corner, caps at the ends of an open one. Segments
/// that follow each other as a curve's do are one contour, their sides along it.
fn stroke_polyline(p: &[V2], closed: bool, style: &Style, out: &mut Vec<Vec<V2>>) {
    let n = p.len();
    if n < 2 {
        return;
    }
    let half = style.width / 2.0;
    let corner = |i: usize| (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
    let mut turns: Vec<Option<V2>> = Vec::with_capacity(n);
    for i in 0..n {
        let (before, at, after) = corner(i);
        turns.push(if closed || (i > 0 && i + 1 < n) { slight(before, at, after, style) } else { None });
    }
    if closed && n > 2 && turns.iter().all(Option::is_some) {
        // A ring: the hole wound the other way.
        let side = |sign: f32| (0..n).map(move |i| (i, sign));
        let of = |(i, sign): (usize, f32)| p[i] + turns[i].unwrap_or_default() * sign;
        let (one, other): (Vec<V2>, Vec<V2>) = (side(1.0).map(of).collect(), side(-1.0).map(of).collect());
        let (outer, mut inner) = if area(&one).abs() >= area(&other).abs() { (one, other) } else { (other, one) };
        inner = clockwise(inner);
        inner.reverse();
        out.push(clockwise(outer));
        out.push(inner);
        return;
    }
    let segments = if closed { n } else { n - 1 };
    // (A closed one's pieces start at a corner that is one.)
    let first = if closed { turns.iter().position(Option::is_none).unwrap_or(0) } else { 0 };
    let mut done = 0;
    while done < segments {
        let from = done;
        done += 1;
        while done < segments && turns[(first + done) % n].is_some() {
            done += 1;
        }
        let at = |k: usize| p[(first + k) % n];
        let (start, end) = (normal(at(from), at(from + 1)) * half, normal(at(done - 1), at(done)) * half);
        if start == V2::default() || end == V2::default() {
            continue;
        }
        let way = |k: usize| if k == from { start } else if k == done { end } else { turns[(first + k) % n].unwrap_or_default() };
        out.push((from..=done).map(|k| at(k) + way(k)).chain((from..=done).rev().map(|k| at(k) - way(k))).collect());
        let last = out.len() - 1;
        // (Its pieces are all wound as the first is: the whole may cross itself.)
        if area(&[at(from) + start, at(from + 1) + start, at(from + 1) - start, at(from) - start]) < 0.0 {
            out[last].reverse();
        }
    }
    let corners: Vec<usize> = if closed { (0..n).collect() } else { (1..n - 1).collect() };
    for i in corners {
        if turns[i].is_some() {
            continue;
        }
        let (before, at, after) = corner(i);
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
        let d = dash(&[v2(0.0, 0.0), v2(10.0, 0.0)], &[2.0, 3.0], 0.0, MOST_DASHES);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0], vec![v2(0.0, 0.0), v2(2.0, 0.0)]);
        assert_eq!(d[1], vec![v2(5.0, 0.0), v2(7.0, 0.0)]);
        // An offset starts inside the pattern.
        let d = dash(&[v2(0.0, 0.0), v2(10.0, 0.0)], &[2.0, 3.0], 1.0, MOST_DASHES);
        assert_eq!(d[0], vec![v2(0.0, 0.0), v2(1.0, 0.0)]);
    }

    /// A pattern with no gap is the line, however long (its place on a line of 16 million was where it had been, for ever), and a
    /// shape of many subpaths is cut in no more dashes than one of one.
    #[test]
    fn dashes_have_an_end() {
        let long = [v2(0.0, 0.0), v2(1e8, 0.0)];
        assert_eq!(dash(&long, &[1.0, 0.0], 0.0, MOST_DASHES), vec![long.to_vec()]);
        assert_eq!(dash(&long, &[0.001, 0.0, 2.0, 0.0], 0.5, MOST_DASHES), vec![long.to_vec()]);
        let style = Style { width: 1.0, cap: Cap::Butt, join: Join::Miter, miter_limit: 4.0, dashes: &[0.001, 0.001], dash_offset: 0.0, pixel: 1.0 };
        let shape = vec![(vec![v2(0.0, 0.0), v2(1000.0, 0.0)], false); 8];
        assert_eq!(outline(&shape, &style).len(), MOST_DASHES);
    }

    /// A stroke as it was first drawn: a piece for each segment and for each corner.
    fn pieces(p: &[V2], closed: bool, style: &Style) -> Vec<Vec<V2>> {
        let (n, half) = (p.len(), style.width / 2.0);
        let mut out = Vec::new();
        for i in 0..if closed { n } else { n - 1 } {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let m = normal(a, b) * half;
            out.push(clockwise(vec![a + m, b + m, b - m, a - m]));
        }
        for i in if closed { 0..n } else { 1..n - 1 } {
            join(p[(i + n - 1) % n], p[i], p[(i + 1) % n], style, &mut out);
        }
        if !closed {
            cap(p[1], p[0], style, &mut out);
            cap(p[n - 2], p[n - 1], style, &mut out);
        }
        out
    }

    /// A curve's stroke in one contour covers what its pieces do, a corner or a crossing in it or not.
    #[test]
    fn a_curves_stroke_in_one_contour_covers_what_its_pieces_do() {
        let paths = [
            "M10 60A40 40 0 1 1 90 60",
            "M50 50m-40 0a40 40 0 1 0 80 0a40 40 0 1 0 -80 0Z",
            "M10 10C90 10 10 90 90 90",
            "M10 90C120 -20 -20 -20 90 90",
            "M10 50Q30 10 50 50T90 50L90 80 20 70Z",
            "M20 20L80 20 80 80 20 80Z",
            "M50 50a3 3 0 1 0 6 0a3 3 0 1 0 -6 0",
            "M10 50L50 50 50.5 50.2 90 60",
        ];
        for d in paths {
            for (width, join, cap) in [(9.0, Join::Miter, Cap::Butt), (2.5, Join::Round, Cap::Round), (14.0, Join::Bevel, Cap::Square), (0.7, Join::Miter, Cap::Round)] {
                let style = Style { width, cap, join, miter_limit: 4.0, dashes: &[], dash_offset: 0.0, pixel: 1.0 };
                for (points, closed) in parse_path(d, 1.0).into_iter().filter(|(p, _)| p.len() > 1) {
                    let mut points = points;
                    points.dedup();
                    if closed && length(points[0] - points[points.len() - 1]) < 0.002 {
                        points.pop();
                    }
                    let covered = |contours: &[Vec<V2>]| {
                        let mut all = vec![0.0f32; 100 * 100];
                        Raster::new(100, 100).rows(contours, false, 0..usize::MAX, |row, left, coverage| {
                            all[row * 100 + left..][..coverage.len()].copy_from_slice(coverage);
                        });
                        all
                    };
                    let whole = outline(&vec![(points.clone(), closed)], &style);
                    let apart = covered(&pieces(&points, closed, &style));
                    for (at, (a, b)) in covered(&whole).iter().zip(&apart).enumerate() {
                        assert!((a - b).abs() < 0.06, "{d}, {width} wide, pixel {} {}: {a}, not {b}", at % 100, at / 100);
                    }
                }
            }
        }
    }

    /// speedtest.net's ball, at the end of a test: a circle whose one dash is longer than it, or starts and ends where
    /// it does, is a whole ring. It had a notch at its start, the wider the stroke the larger.
    #[test]
    fn a_dash_on_through_a_circles_start_has_no_seam() {
        let ring = parse_path("M188 143A45 45 0 1 1 98 143A45 45 0 1 1 188 143Z", 1.0);
        assert!(ring[0].1);
        let plain = Style { width: 90.0, cap: Cap::Butt, join: Join::Miter, miter_limit: 4.0, dashes: &[], dash_offset: 0.0, pixel: 1.0 };
        let covered = |dashes: &[f32], dash_offset: f32| {
            let mut all = vec![0.0f32; 286 * 286];
            Raster::new(286, 286).rows(&outline(&ring, &Style { dashes, dash_offset, ..plain }), false, 0..usize::MAX, |row, left, coverage| {
                all[row * 286 + left..][..coverage.len()].copy_from_slice(coverage);
            });
            all
        };
        let whole = covered(&[], 0.0);
        for (dashes, offset) in [(vec![816.814, 0.0], -204.2035), (vec![100.0, 0.0], 30.0), (vec![40.0, 0.0, 25.0, 0.0], 0.0)] {
            for (at, (a, b)) in covered(&dashes, offset).iter().zip(&whole).enumerate() {
                assert!((a - b).abs() < 0.03, "{dashes:?} from {offset}, pixel {} {}: {a}, not {b}", at % 286, at / 286);
            }
        }
        // A dash that ends past the start: one piece there, its gap where the pattern puts it.
        let (points, _) = &ring[0];
        let at_start = |dashes: &[f32], offset: f32| {
            let style = Style { width: 4.0, dashes, dash_offset: offset, ..plain };
            let whole = outline(&ring, &style);
            whole.iter().filter(|c| c.iter().any(|q| length(*q - points[0]) < 2.5)).count()
        };
        assert_eq!(at_start(&[50.0, 20.0], 25.0), 1);
        assert_eq!(at_start(&[50.0, 20.0], 60.0), 0);
    }

    /// Dots (`0 5` with round caps) start with one at the path's start.
    #[test]
    fn a_dash_of_no_length_is_at_the_start_too() {
        let d = dash(&[v2(0.0, 0.0), v2(12.0, 0.0)], &[0.0, 5.0], 0.0, MOST_DASHES);
        assert_eq!(d.iter().map(|d| d[0].x).collect::<Vec<_>>(), [0.0, 5.0, 10.0]);
    }

    #[test]
    fn a_circles_stroke_is_two_contours() {
        let style = Style { width: 23.0, cap: Cap::Butt, join: Join::Miter, miter_limit: 4.0, dashes: &[], dash_offset: 0.0, pixel: 0.5 };
        let ring = parse_path("M13 143a130 130 0 1 0 260 0a130 130 0 1 0 -260 0Z", 2.0);
        assert!(ring[0].1);
        assert_eq!(outline(&ring, &style).len(), 2);
        let arc = parse_path("M51 235A130 130 0 1 1 235 235", 2.0);
        assert_eq!(outline(&arc, &style).len(), 1);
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
