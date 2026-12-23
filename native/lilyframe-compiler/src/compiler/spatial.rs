//! A transformation in depth (CSS Transforms 2): a 4 by 4 map whose translation follows the box's size, for what the ten
//! flat numbers of `CssTransform` lose: a perspective, and the boxes of one 3D rendering context.

use super::transform::{CssTransform, Quaternion};

/// A map of points (x, y, z, 1), row by row (`x' = m[0][0] x + m[0][1] y + m[0][2] z + m[0][3]`), and what each unit of
/// the border box's width (`w`) and height (`h`) adds to its translation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spatial {
    pub m: [[f64; 4]; 4],
    pub w: [f64; 3],
    pub h: [f64; 3],
}

pub const FLAT: Spatial = Spatial {
    m: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
    w: [0.0; 3],
    h: [0.0; 3],
};

impl From<&CssTransform> for Spatial {
    fn from(t: &CssTransform) -> Spatial {
        Spatial {
            m: [[t.a, t.c, 0.0, t.e], [t.b, t.d, 0.0, t.f], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
            w: [t.ew, t.fw, 0.0],
            h: [t.eh, t.fh, 0.0],
        }
    }
}

impl Spatial {
    /// The numbers it takes in a record.
    pub const NUMBERS: usize = 22;

    pub fn moved(x: f64, y: f64, z: f64) -> Spatial {
        let mut s = FLAT;
        (s.m[0][3], s.m[1][3], s.m[2][3]) = (x, y, z);
        s
    }

    pub fn scaled(x: f64, y: f64, z: f64) -> Spatial {
        let mut s = FLAT;
        (s.m[0][0], s.m[1][1], s.m[2][2]) = (x, y, z);
        s
    }

    /// An eye `distance` in front of the plane z = 0: under a pixel, a pixel (CSS Transforms 2 §12, as Chromium).
    pub fn seen_from(distance: f64) -> Spatial {
        let mut s = FLAT;
        s.m[3][2] = -1.0 / distance.max(1.0);
        s
    }

    /// matrix3d()'s sixteen numbers, column by column.
    pub fn of_columns(v: &[f64]) -> Option<Spatial> {
        let v: &[f64; 16] = v.try_into().ok()?;
        Some(Spatial { m: std::array::from_fn(|r| std::array::from_fn(|c| v[4 * c + r])), ..FLAT })
    }

    /// Whether it leaves a flat box in its plane, any plane beside it parallel at its distance: what `CssTransform` holds.
    pub fn is_flat(&self) -> bool {
        let m = &self.m;
        [m[0][2], m[1][2], m[2][0], m[2][1], m[2][3], self.w[2], self.h[2]] == [0.0; 7] && m[2][2] == 1.0 && !self.is_projective()
    }

    /// Whether the size of what it draws depends on where it is (its last row).
    pub fn is_projective(&self) -> bool {
        self.m[3] != [0.0, 0.0, 0.0, 1.0]
    }

    fn follows_size(&self) -> bool {
        (self.w, self.h) != ([0.0; 3], [0.0; 3])
    }

    /// self ∘ next: `next` applied first, then self. Exact but where a percentage comes before a perspective (`exactly`).
    pub fn then(&self, n: &Spatial) -> Spatial {
        let m = std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| self.m[r][k] * n.m[k][c]).sum()));
        let sized = |own: &[f64; 3], next: &[f64; 3]| -> [f64; 3] {
            std::array::from_fn(|r| (0..3).map(|k| self.m[r][k] * next[k]).sum::<f64>() + own[r] * n.m[3][3])
        };
        Spatial { m, w: sized(&self.w, &n.w), h: sized(&self.h, &n.h) }
    }

    /// Whether `then` loses nothing: what follows the box's size in either stays in the translation.
    fn exactly(&self, n: &Spatial) -> bool {
        !(self.follows_size() && n.is_projective()) && !(self.m[3][..3] != [0.0; 3] && n.follows_size())
    }

    /// The same map with nothing seen from anywhere: its last row dropped.
    pub fn without_perspective(mut self) -> Spatial {
        self.m[3] = [0.0, 0.0, 0.0, if self.m[3][3].is_normal() { self.m[3][3] } else { 1.0 }];
        self
    }

    /// What a box alone draws of it, on the plane of the page.
    pub fn flattened(&self) -> CssTransform {
        let k = if self.m[3][3].is_normal() { 1.0 / self.m[3][3] } else { 1.0 };
        let m = &self.m;
        CssTransform {
            a: m[0][0] * k,
            b: m[1][0] * k,
            c: m[0][1] * k,
            d: m[1][1] * k,
            e: m[0][3] * k,
            f: m[1][3] * k,
            ew: self.w[0] * k,
            fw: self.w[1] * k,
            eh: self.h[0] * k,
            fh: self.h[1] * k,
        }
    }

    /// The map a border box `width` by `height` makes of it.
    pub fn at(&self, width: f64, height: f64) -> [[f64; 4]; 4] {
        let mut m = self.m;
        for (r, row) in m.iter_mut().take(3).enumerate() {
            row[3] += self.w[r] * width + self.h[r] * height;
        }
        m
    }

    pub fn numbers(&self) -> [f64; Spatial::NUMBERS] {
        let mut out = [0.0; Spatial::NUMBERS];
        for (to, from) in out.iter_mut().zip(self.m.iter().flatten().chain(&self.w).chain(&self.h)) {
            *to = *from;
        }
        out
    }

    pub fn of_numbers(v: &[f64]) -> Option<Spatial> {
        if v.len() != Spatial::NUMBERS {
            return None;
        }
        Some(Spatial {
            m: std::array::from_fn(|r| std::array::from_fn(|c| v[4 * r + c])),
            w: std::array::from_fn(|i| v[16 + i]),
            h: std::array::from_fn(|i| v[19 + i]),
        })
    }
}

/// Maps applied left to right, as few as say the same for a box of any size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Factors(pub Vec<Spatial>);

impl Factors {
    /// The most the core takes of a box (`retained::space`), and the furthest a number of theirs may be.
    const MOST: usize = 256;
    const FAR: f64 = 1e30;

    /// Whether the core may be told them: it refuses a whole batch for one it cannot read (`scaleZ(1e200)` twice).
    pub fn are_told(&self) -> bool {
        self.0.len() <= Factors::MOST && self.0.iter().flat_map(|f| f.m.iter().flatten().chain(&f.w).chain(&f.h)).all(|n| n.abs() <= Factors::FAR)
    }

    pub fn push(&mut self, next: Spatial) {
        match self.0.last_mut() {
            Some(last) if last.exactly(&next) => *last = last.then(&next),
            _ => self.0.push(next),
        }
    }

    /// The map a border box `width` by `height` makes of them.
    pub fn at(&self, width: f64, height: f64) -> [[f64; 4]; 4] {
        self.0.iter().fold(FLAT, |m, f| m.then(&Spatial { m: f.at(width, height), ..FLAT })).m
    }
}

/// A map taken apart as CSS Transforms 2 §"Decomposing a 3D matrix" has it (Chromium's `Matrix44::Decompose3d`): a
/// perspective, a translation (and what follows the box's size), a rotation, skews (xy, xz, yz) and scales.
struct Parts {
    perspective: [f64; 4],
    translate: [f64; 9],
    rotation: Quaternion,
    skew: [f64; 3],
    scale: [f64; 3],
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// None for a map that is not invertible (it does not decompose).
fn parts(s: &Spatial) -> Option<Parts> {
    let whole = s.m[3][3];
    if !whole.is_normal() {
        return None;
    }
    let m = s.m.map(|row| row.map(|v| v / whole));
    let column = |c: usize| [m[0][c], m[1][c], m[2][c]];
    let (mut x, mut y, mut z) = (column(0), column(1), column(2));
    let determinant = dot(x, cross(y, z));
    if determinant == 0.0 || !determinant.is_finite() {
        return None;
    }
    // The last row in terms of the rest: p · A = last, A the map without it.
    let last = m[3];
    let perspective = if last[..3] == [0.0; 3] {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        let t = column(3);
        let given = [last[0], last[1], last[2]];
        // (A's inverse, its rows the cross products of its columns.)
        let rows = [cross(y, z), cross(z, x), cross(x, y)].map(|r| r.map(|v| v / determinant));
        let p: [f64; 3] = std::array::from_fn(|c| (0..3).map(|k| given[k] * rows[k][c]).sum());
        [p[0], p[1], p[2], 1.0 - dot(p, t)]
    };
    let mut translate = [0.0; 9];
    for (to, from) in translate.iter_mut().zip(column(3).into_iter().chain(s.w.map(|v| v / whole)).chain(s.h.map(|v| v / whole))) {
        *to = from;
    }
    let less = |a: [f64; 3], b: [f64; 3], k: f64| -> [f64; 3] { std::array::from_fn(|i| a[i] - k * b[i]) };
    let unit = |v: &mut [f64; 3]| {
        let n = dot(*v, *v).sqrt();
        *v = v.map(|c| c / n);
        n
    };
    let mut scale = [0.0; 3];
    scale[0] = unit(&mut x);
    let mut xy = dot(x, y);
    y = less(y, x, xy);
    scale[1] = unit(&mut y);
    xy /= scale[1];
    let mut xz = dot(x, z);
    z = less(z, x, xz);
    let mut yz = dot(y, z);
    z = less(z, y, yz);
    scale[2] = unit(&mut z);
    (xz, yz) = (xz / scale[2], yz / scale[2]);
    // A mirrored space: every axis turned round.
    if dot(x, cross(y, z)) < 0.0 {
        scale = scale.map(|v| -v);
        (x, y, z) = (x.map(|v| -v), y.map(|v| -v), z.map(|v| -v));
    }
    // Its largest part, then the others by it: at a half turn, where the real part is 0, only so are their signs known.
    let part = |v: f64| {
        let root = (1.0 + v).sqrt();
        (0.5 * root, 0.5 / root)
    };
    let rotation = if x[0] + y[1] + z[2] > 0.0 {
        let (w, s) = part(x[0] + y[1] + z[2]);
        Quaternion { x: (y[2] - z[1]) * s, y: (z[0] - x[2]) * s, z: (x[1] - y[0]) * s, w }
    } else if x[0] > y[1] && x[0] > z[2] {
        let (own, s) = part(x[0] - y[1] - z[2]);
        Quaternion { x: own, y: (x[1] + y[0]) * s, z: (z[0] + x[2]) * s, w: (y[2] - z[1]) * s }
    } else if y[1] > z[2] {
        let (own, s) = part(y[1] - x[0] - z[2]);
        Quaternion { x: (x[1] + y[0]) * s, y: own, z: (y[2] + z[1]) * s, w: (z[0] - x[2]) * s }
    } else {
        let (own, s) = part(z[2] - x[0] - y[1]);
        Quaternion { x: (z[0] + x[2]) * s, y: (y[2] + z[1]) * s, z: own, w: (x[1] - y[0]) * s }
    };
    Some(Parts { perspective, translate, rotation, skew: [xy, xz, yz], scale })
}

/// The rotation of a unit quaternion.
fn turned(q: &Quaternion) -> Spatial {
    let Quaternion { x, y, z, w } = *q;
    let mut s = FLAT;
    s.m[0][..3].copy_from_slice(&[1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)]);
    s.m[1][..3].copy_from_slice(&[2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)]);
    s.m[2][..3].copy_from_slice(&[2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)]);
    s
}

/// Two maps at `p` as Chromium's `Transform::Blend` mixes them where one is not flat: taken apart, their perspectives,
/// translations, skews and scales mixed, their rotations slerped. None when one is singular.
pub fn blend(from: &Spatial, to: &Spatial, p: f64) -> Option<Spatial> {
    let (a, b) = (parts(from)?, parts(to)?);
    let l = |x: f64, y: f64| x * (1.0 - p) + y * p;
    let t: [f64; 9] = std::array::from_fn(|i| l(a.translate[i], b.translate[i]));
    let mut seen = FLAT;
    seen.m[3] = std::array::from_fn(|i| l(a.perspective[i], b.perspective[i]));
    let placed = Spatial { w: [t[3], t[4], t[5]], h: [t[6], t[7], t[8]], ..Spatial::moved(t[0], t[1], t[2]) };
    let [xy, xz, yz]: [f64; 3] = std::array::from_fn(|i| l(a.skew[i], b.skew[i]));
    let [sx, sy, sz]: [f64; 3] = std::array::from_fn(|i| l(a.scale[i], b.scale[i]));
    let mut skewed = FLAT;
    (skewed.m[0][1], skewed.m[0][2], skewed.m[1][2]) = (xy, xz, yz);
    let turn = turned(&a.rotation.slerp(&b.rotation, p));
    Some(seen.then(&placed).then(&turn).then(&skewed).then(&Spatial::scaled(sx, sy, sz)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &[[f64; 4]; 4], b: &[[f64; 4]; 4]) -> bool {
        a.iter().flatten().zip(b.iter().flatten()).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    fn about_y(t: f64) -> Spatial {
        turned(&Quaternion { x: 0.0, y: (t / 2.0).sin(), z: 0.0, w: (t / 2.0).cos() })
    }

    #[test]
    fn what_follows_the_box_s_size_is_kept_before_a_perspective() {
        let half = Spatial { w: [0.5, 0.0, 0.0], h: [0.0, 0.5, 0.0], ..FLAT };
        let back = Spatial { w: [-0.5, 0.0, 0.0], h: [0.0, -0.5, 0.0], ..FLAT };
        let mut list = Factors::default();
        for f in [half, Spatial::seen_from(500.0), about_y(1.0), back] {
            list.push(f);
        }
        assert_eq!(list.0.len(), 3, "a move, the perspective with its turn, the move back");
        let moved = |x: f64, y: f64| Spatial::moved(x, y, 0.0);
        let whole = moved(100.0, 40.0).then(&Spatial::seen_from(500.0)).then(&about_y(1.0)).then(&moved(-100.0, -40.0));
        assert!(near(&list.at(200.0, 80.0), &whole.m));
        // Without a perspective, one map says it all.
        let mut flat = Factors::default();
        for f in [half, about_y(1.0), back] {
            flat.push(f);
        }
        assert_eq!(flat.0.len(), 1);
        assert!(near(&flat.at(200.0, 80.0), &moved(100.0, 40.0).then(&about_y(1.0)).then(&moved(-100.0, -40.0)).m));
    }

    #[test]
    fn a_map_taken_apart_is_put_together_again() {
        let mut skewed = FLAT;
        (skewed.m[0][1], skewed.m[0][2], skewed.m[1][2]) = (0.3, -0.2, 0.7);
        let one = Spatial::seen_from(300.0).then(&Spatial::moved(4.0, -5.0, 60.0)).then(&about_y(2.5)).then(&skewed).then(&Spatial::scaled(2.0, 0.5, -3.0));
        // (The same map whatever its last number, which it is divided by.)
        let whole = one.m.map(|row| row.map(|v| v / one.m[3][3]));
        for p in [0.0, 0.4, 1.0] {
            assert!(near(&blend(&one, &one, p).unwrap().m, &whole), "{p}");
        }
        // A half turn about each axis, and each pair of them.
        for (x, y, z) in [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0), (0.6, -0.8, 0.0), (0.6, 0.0, -0.8), (0.0, -0.6, 0.8), (-0.6, 0.48, 0.64)] {
            let half = turned(&Quaternion { x, y, z, w: 0.0 });
            assert!(near(&blend(&half, &half, 0.5).unwrap().m, &half.m), "{x} {y} {z}");
        }
        // Halfway from none to a quarter turn: an eighth.
        assert!(near(&blend(&FLAT, &about_y(1.0), 0.5).unwrap().m, &about_y(0.5).m));
        assert_eq!(blend(&FLAT, &Spatial::scaled(1.0, 0.0, 1.0), 0.5), None);
    }

    #[test]
    fn its_numbers_read_back() {
        let s = Spatial { w: [1.0, 2.0, 3.0], h: [4.0, 5.0, 6.0], ..Spatial::seen_from(100.0).then(&about_y(0.3)) };
        assert_eq!(Spatial::of_numbers(&s.numbers()), Some(s));
        assert_eq!(Spatial::of_numbers(&[1.0; 21]), None);
        assert_eq!(Spatial::of_columns(&[1.0; 15]), None);
    }
}
