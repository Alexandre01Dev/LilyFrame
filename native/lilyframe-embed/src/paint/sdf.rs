//! How much of a pixel a shape covers: the UI shader's formulas (ui.frag.hlsl), line for line. Lengths are the shape's own
//! device pixels, points measured from its centre, y down; corners go top-left, top-right, bottom-right, bottom-left, sides
//! top, right, bottom, left.

use std::f32::consts::FRAC_PI_2;
use std::sync::OnceLock;

pub type Point = (f32, f32);

/// The coverage of a pixel whose middle is `d` from an edge (negative inside), `across` of the shape's pixels to one of the
/// screen's: a box filter a pixel wide.
#[inline(always)]
pub fn coverage(d: f32, across: f32) -> f32 {
    (0.5 - d / across).clamp(0.0, 1.0)
}

/// The distance to a rectangle of half size `h`, its corners rounded by `r`.
#[inline(always)]
pub fn round_rect(p: Point, h: Point, r: f32) -> f32 {
    let q = (p.0.abs() - h.0 + r, p.1.abs() - h.1 + r);
    let out = (q.0.max(0.0), q.1.max(0.0));
    (out.0 * out.0 + out.1 * out.1).sqrt() + q.0.max(q.1).min(0.0) - r
}

/// The distance to an ellipse about the origin: exact for a circle, near the curve otherwise.
pub fn ellipse(k: Point, r: Point) -> f32 {
    if r.0 == r.1 {
        return (k.0 * k.0 + k.1 * k.1).sqrt() - r.0;
    }
    let n = (k.0 / r.0, k.1 / r.1);
    let g = (2.0 * k.0 / (r.0 * r.0), 2.0 * k.1 / (r.1 * r.1));
    (n.0 * n.0 + n.1 * n.1 - 1.0) / (g.0 * g.0 + g.1 * g.1).sqrt().max(1e-6)
}

const RIGHT: [f32; 4] = [-1.0, 1.0, 1.0, -1.0];
const BELOW: [f32; 4] = [-1.0, -1.0, 1.0, 1.0];

/// The distance to a rectangle whose corners are ellipses of their own.
pub fn corner_rect(p: Point, h: Point, rx: &[f32; 4], ry: &[f32; 4]) -> f32 {
    let d = (p.0.abs() - h.0, p.1.abs() - h.1);
    let out = (d.0.max(0.0), d.1.max(0.0));
    let mut dist = (out.0 * out.0 + out.1 * out.1).sqrt() + d.0.max(d.1).min(0.0);
    for c in 0..4 {
        if rx[c] > 0.0 && ry[c] > 0.0 {
            let k = (p.0 * RIGHT[c] - (h.0 - rx[c]), p.1 * BELOW[c] - (h.1 - ry[c]));
            if k.0 > 0.0 && k.1 > 0.0 {
                dist = dist.max(ellipse(k, (rx[c], ry[c])));
            }
        }
    }
    dist
}

/// On the row `y` of a rounded rectangle, how far from the middle its points are at most `grown` from its edge (negative:
/// that far inside). None: none of them is.
pub fn round_reach(y: f32, h: Point, r: f32, grown: f32) -> Option<f32> {
    let y = y.abs();
    if !(y <= h.1 + grown + NEAR) {
        return None;
    }
    let past = y - h.1 + r;
    let reach = if past <= 0.0 {
        h.0 + grown
    } else {
        let r_grown = r + grown;
        let left = r_grown * r_grown - past * past;
        if r_grown <= 0.0 || left < 0.0 {
            // (Within a rounding of the straight edge: the middle of the side.)
            if past > r_grown + NEAR {
                return None;
            }
            h.0 - r
        } else {
            h.0 - r + left.sqrt()
        }
    };
    (reach >= 0.0).then_some(reach)
}

/// Distances this near are the same: a coverage a thousandth short of whole is whole (a quarter of a level at most).
const NEAR: f32 = 1e-3;

/// On the row `y`, points of a rectangle with corners of its own half a pixel inside its edges at least: from one x to
/// another (all of them for round corners, those past the corners' boxes for elliptical ones).
pub fn corner_reach(y: f32, h: Point, rx: &[f32; 4], ry: &[f32; 4]) -> Option<(f32, f32)> {
    if !(y.abs() <= h.1 - 0.5 + NEAR) {
        return None;
    }
    let (mut from, mut to) = (0.5 - h.0, h.0 - 0.5);
    for c in 0..4 {
        if !(rx[c] > 0.0 && ry[c] > 0.0) {
            continue;
        }
        let past = y * BELOW[c] - (h.1 - ry[c]);
        if past <= 0.0 {
            continue;
        }
        let r = rx[c] - 0.5;
        let round = if rx[c] == ry[c] && r > 0.0 { r * r - past * past } else { -1.0 };
        let inset = if round >= 0.0 { rx[c] - round.sqrt() } else { rx[c] };
        if RIGHT[c] < 0.0 { from = from.max(inset - h.0) } else { to = to.min(h.0 - inset) }
    }
    (from <= to).then_some((from, to))
}

/// The pixels of `x0..x1` whose middles are from `from` to `to`.
pub fn between(from: f32, to: f32, x0: i32, x1: i32) -> (i32, i32) {
    if !(from <= to) {
        return (x0, x0);
    }
    let (low, high) = (x0 as f32, x1 as f32);
    let a = (from - 0.5 - NEAR).ceil().clamp(low, high) as i32;
    let b = ((to - 0.5 + NEAR).floor() + 1.0).clamp(low, high) as i32;
    (a.clamp(x0, x1), b.clamp(a.clamp(x0, x1), x1))
}

/// A clip's rounded corners, on screen.
#[derive(Clone, Copy, Debug)]
pub struct Round {
    pub middle: Point,
    pub half: Point,
    pub radii: [f32; 4],
}

impl Round {
    /// How much of the pixel at `x`, `y` (its middle) it leaves.
    #[inline(always)]
    pub fn coverage(&self, x: f32, y: f32) -> f32 {
        coverage(corner_rect((x - self.middle.0, y - self.middle.1), self.half, &self.radii, &self.radii), 1.0)
    }

    /// The pixels of row `y`, among `x0..x1`, it leaves whole.
    pub fn whole(&self, y: i32, x0: i32, x1: i32) -> (i32, i32) {
        match corner_reach(y as f32 + 0.5 - self.middle.1, self.half, &self.radii, &self.radii) {
            Some((from, to)) => between(self.middle.0 + from, self.middle.0 + to, x0, x1),
            None => (x0, x0),
        }
    }
}

// ---- Dashed and dotted sides: a pattern along the border's centre line, from the start of its top side, clockwise. ----

/// The length of a quarter ellipse up to the angle `phi` (Simpson's rule on eight intervals).
fn quarter(across: f32, along: f32, phi: f32) -> f32 {
    let speed = |t: f32| {
        let (s, c) = t.sin_cos();
        (across * across * s * s + along * along * c * c).sqrt()
    };
    let step = phi / 8.0;
    let mut sum = speed(0.0) + speed(phi);
    for i in 1..8 {
        sum += (if i % 2 == 1 { 4.0 } else { 2.0 }) * speed(step * i as f32);
    }
    sum * step / 3.0
}

fn quarter_share(across: f32, along: f32, phi: f32) -> f32 {
    (quarter(across, along, phi) / quarter(across, along, FRAC_PI_2).max(1e-6)).clamp(0.0, 1.0)
}

/// The shares of an ellipse's quarter at angles evenly apart, worked out once, when one is asked: a pixel under a wide dotted
/// side would sum lengths hundreds of times (the shader's bisection). Between two, a straight line: a fiftieth of a pixel off
/// at most for radii of a thousand.
#[derive(Debug, Default)]
struct Curve(OnceLock<Box<[f32; STEPS + 1]>>);

const STEPS: usize = 128;

impl Curve {
    fn shares(&self, across: f32, along: f32) -> &[f32; STEPS + 1] {
        let step = FRAC_PI_2 / STEPS as f32;
        self.0.get_or_init(|| Box::new(std::array::from_fn(|i| quarter_share(across, along, step * i as f32))))
    }

    /// The share of the quarter's length up to an angle.
    fn share(&self, (across, along): Point, phi: f32) -> f32 {
        if across <= 0.0 || along <= 0.0 {
            return 0.0;
        }
        let at = (phi / FRAC_PI_2).clamp(0.0, 1.0);
        if across == along {
            return at;
        }
        let shares = self.shares(across, along);
        let k = ((at * STEPS as f32) as usize).min(STEPS - 1);
        shares[k] + (shares[k + 1] - shares[k]) * (at * STEPS as f32 - k as f32)
    }

    /// The angle at a share of it.
    fn angle(&self, (across, along): Point, share: f32) -> f32 {
        if across == along || across <= 0.0 || along <= 0.0 {
            return share * FRAC_PI_2;
        }
        let shares = self.shares(across, along);
        let k = shares.partition_point(|&s| s < share).clamp(1, STEPS) - 1;
        let gone = (share - shares[k]) / (shares[k + 1] - shares[k]).max(1e-9);
        (k as f32 + gone.clamp(0.0, 1.0)) * (FRAC_PI_2 / STEPS as f32)
    }
}

/// A border's centre line: the box inset by half each width in whole pixels, in the box's own coordinates (from its top
/// left). Its pieces go left side, top-left corner, top, top-right, right, bottom-right, bottom, bottom-left.
#[derive(Debug)]
pub struct CentreLine {
    corners: [Point; 4],
    rx: [f32; 4],
    ry: [f32; 4],
    /// Left, top, right, bottom.
    sides: [f32; 4],
    arcs: [f32; 4],
    /// Where each piece starts along the line.
    starts: [f32; 8],
    length: f32,
    curves: [Curve; 4],
}

impl CentreLine {
    pub fn new(size: Point, widths: &[f32; 4], rx: &[f32; 4], ry: &[f32; 4], arcs: &[f32; 4]) -> CentreLine {
        let half = widths.map(|w| (w * 0.5 + 0.001).floor());
        let sides = [half[3], half[0], size.0 - half[1], size.1 - half[2]];
        let rx = [rx[0] - half[3], rx[1] - half[1], rx[2] - half[1], rx[3] - half[3]].map(|v| v.max(0.0));
        let ry = [ry[0] - half[0], ry[1] - half[0], ry[2] - half[2], ry[3] - half[2]].map(|v| v.max(0.0));
        let c = [
            (sides[0] + rx[0], sides[1] + ry[0]),
            (sides[2] - rx[1], sides[1] + ry[1]),
            (sides[2] - rx[2], sides[3] - ry[2]),
            (sides[0] + rx[3], sides[3] - ry[3]),
        ];
        let lengths = [
            (c[3].1 - c[0].1).max(0.0),
            arcs[0],
            (c[1].0 - c[0].0).max(0.0),
            arcs[1],
            (c[2].1 - c[1].1).max(0.0),
            arcs[2],
            (c[2].0 - c[3].0).max(0.0),
            arcs[3],
        ];
        let (mut starts, mut length) = ([0.0; 8], 0.0);
        for (start, piece) in starts.iter_mut().zip(lengths) {
            *start = length;
            length += piece;
        }
        CentreLine { corners: c, rx, ry, sides, arcs: *arcs, starts, length, curves: Default::default() }
    }

    /// A corner's radii across and along the line as it comes to it.
    fn radii(&self, corner: usize) -> Point {
        if corner.is_multiple_of(2) { (self.rx[corner], self.ry[corner]) } else { (self.ry[corner], self.rx[corner]) }
    }

    /// How far along the line the point `q` of the ring is.
    fn position(&self, side: usize, q: Point) -> f32 {
        let c = &self.corners;
        let corner = if q.0 < c[0].0 && q.1 < c[0].1 {
            0
        } else if q.0 > c[1].0 && q.1 < c[1].1 {
            1
        } else if q.0 > c[2].0 && q.1 > c[2].1 {
            2
        } else if q.0 < c[3].0 && q.1 > c[3].1 {
            3
        } else {
            4
        };
        let at = if corner < 4 {
            let gone =
                ((q.0 - c[corner].0).abs() / self.rx[corner].max(1e-6), (q.1 - c[corner].1).abs() / self.ry[corner].max(1e-6));
            let (up, over) = if corner.is_multiple_of(2) { (gone.1, gone.0) } else { gone };
            self.starts[1 + 2 * corner] + self.arcs[corner] * self.curves[corner].share(self.radii(corner), up.atan2(over))
        } else {
            match side {
                0 => self.starts[2] + q.0 - c[0].0,
                1 => self.starts[4] + q.1 - c[1].1,
                2 => self.starts[6] + c[2].0 - q.0,
                _ => c[3].1 - q.1,
            }
        };
        at.rem_euclid(self.length)
    }

    /// The point of the line this far along it.
    fn at(&self, s: f32) -> Point {
        let c = &self.corners;
        let piece = (1..8).take_while(|&k| s >= self.starts[k]).count();
        let gone = s - self.starts[piece];
        match piece {
            0 => (self.sides[0], c[3].1 - s),
            2 => (c[0].0 + gone, self.sides[1]),
            4 => (self.sides[2], c[1].1 + gone),
            6 => (c[2].0 - gone, self.sides[3]),
            _ => {
                let n = piece / 2;
                let (sin, cos) = self.curves[n].angle(self.radii(n), gone / self.arcs[n].max(1e-6)).sin_cos();
                let (x, y) = if n % 2 == 0 { (cos, sin) } else { (sin, cos) };
                (c[n].0 + RIGHT[n] * self.rx[n] * x, c[n].1 + BELOW[n] * self.ry[n] * y)
            }
        }
    }
}

/// The gap for as many gaps as dashes on a closed path, nearest the one wanted (Chromium's SelectBestDashGap).
fn best_gap(length: f32, dash: f32, gap: f32) -> f32 {
    let fewer = (length / (dash + gap)).floor();
    let more = fewer + 1.0;
    let fewer_gap = if fewer > 0.0 { (length - fewer * dash) / fewer } else { length };
    let more_gap = (length - more * dash) / more;
    if more_gap <= 0.0 || (fewer_gap - gap).abs() < (more_gap - gap).abs() { fewer_gap } else { more_gap }
}

/// How much of a pixel at `q` (from the box's top left) the pattern of a dashed (`style` 1) or dotted (2) side covers.
pub fn dash(line: &CentreLine, side: usize, style: u32, width: f32, q: Point, across: f32) -> f32 {
    if !(line.length > 0.0) {
        return 1.0;
    }
    let length = line.length.floor();
    let thick = width.floor().max(1.0);
    let s = (line.position(side, q) - line.starts[2]).rem_euclid(line.length);
    if style == 2 && width > 3.0 {
        // Round dots: the nearest of three.
        let period = best_gap(length, width, width) + width;
        let k = (s / period).round_ties_even();
        let mut best = 1e9f32;
        for d in -1..=1 {
            let c = line.at(((k + d as f32) * period + line.starts[2]).rem_euclid(line.length));
            best = best.min((q.0 - c.0).hypot(q.1 - c.1) - width * 0.5);
        }
        return coverage(best, across);
    }
    let (dash, period) = if style == 2 {
        // Square dots, a width apart, not fitted.
        (thick, 2.0 * thick)
    } else {
        let dash = thick * if thick >= 3.0 { 2.0 } else { 3.0 };
        (dash, dash + best_gap(length, dash, thick * if thick >= 3.0 { 1.0 } else { 2.0 }))
    };
    // (A path too short for two is solid.)
    if length <= dash * 2.0 {
        return 1.0;
    }
    let m = s.rem_euclid(period);
    coverage(if m < dash { -m.min(dash - m) } else { (m - dash).min(period - m) }, across)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader's: the angle at a share by halving twelve times.
    fn halved(across: f32, along: f32, share: f32) -> f32 {
        let (mut lo, mut hi) = (0.0, FRAC_PI_2);
        for _ in 0..12 {
            let mid = (lo + hi) * 0.5;
            if quarter_share(across, along, mid) < share {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (lo + hi) * 0.5
    }

    #[test]
    fn an_ellipses_curve_is_the_shaders_sums() {
        for (across, along) in [(10.0, 20.0), (3.0, 90.0), (100.0, 60.0), (1.0, 40.0)] {
            let curve = Curve::default();
            for i in 0..=1000 {
                let v = i as f32 / 1000.0;
                let share = curve.share((across, along), v * FRAC_PI_2);
                assert!((share - quarter_share(across, along, v * FRAC_PI_2)).abs() < 1e-4, "{across} {along} {v}");
                // Its own point on the ellipse, and the shader's, whose steps are a four thousandth of the quarter.
                let at = |phi: f32| (across * phi.cos(), along * phi.sin());
                let (a, b) = (at(curve.angle((across, along), v)), at(halved(across, along, v)));
                assert!((a.0 - b.0).hypot(a.1 - b.1) < 0.05, "{across} {along} {v}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_row_reaches_as_far_as_its_distance_says() {
        for (r, grown) in [(0.0, -0.5), (4.0, -0.5), (4.0, 0.5), (9.0, -2.5)] {
            for y in -21..=21 {
                let y = y as f32 * 0.5;
                let h = (17.25, 10.0);
                match round_reach(y, h, r, grown) {
                    Some(x) => {
                        assert!(round_rect((x - 0.01, y), h, r) <= grown + 0.02, "{r} {grown} {y}: {x}");
                        assert!(round_rect((x + 0.05, y), h, r) >= grown, "{r} {grown} {y}: {x}");
                    }
                    None => assert!(round_rect((0.0, y), h, r) >= grown - 0.01, "{r} {grown} {y}"),
                }
            }
        }
    }
}
