//! A box's transformation (CSS Transforms 1 and 2), reduced to what draws it (the C# `CssTransform`): a 2D affine map of
//! its border box, from the box's own coordinates (origin at the border box's top left) to where they are drawn, still
//! relative to that corner. Its linear part a b c d is fixed; its translation is affine in the border box's size,
//! because percentages (of `translate` and of `transform-origin`) are of it: x' = a x + c y + e + ew w + eh h,
//! y' = b x + d y + f + fw w + fh h, for a border box w by h.
//!
//! The whole value folds into these ten numbers: `transform-origin`, then `translate`, `rotate`, `scale` and the
//! `transform` list (Transforms 2 §6). 3D functions are flattened as a box without `perspective` is drawn: z is dropped.

use crate::number::parse_double;
use crate::ui::UiTransform;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CssTransform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
    pub ew: f64,
    pub fw: f64,
    pub eh: f64,
    pub fh: f64,
}

/// A length as a transform reads it: points plus a fraction of the border box's matching side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Length {
    pub points: f64,
    pub fraction: f64,
}

impl Length {
    pub const ZERO: Length = Length { points: 0.0, fraction: 0.0 };
    fn negate(self) -> Length {
        Length { points: -self.points, fraction: -self.fraction }
    }
}

pub const IDENTITY: CssTransform = CssTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0, ew: 0.0, fw: 0.0, eh: 0.0, fh: 0.0 };

impl CssTransform {
    pub fn is_identity(&self) -> bool {
        *self == IDENTITY
    }

    /// Whether it only moves and scales along the axes (what a host draws without a matrix).
    pub fn is_axis_aligned(&self) -> bool {
        self.b == 0.0 && self.c == 0.0
    }

    /// The core's transformation (document ABI 36), the identity included: a set `transform`, `translate`, `rotate` or
    /// `scale` other than none is a transformation even when it moves nothing (document ABI 43; CSS Transforms 1 §2:
    /// `scale(1)` makes a stacking context and the containing block of absolute and fixed boxes). As Blink:
    /// third_party/blink/renderer/core/style/computed_style.h @158.0.8127.100, `HasTransform` (any transform function,
    /// translate, rotate or scale, or a running transform animation). Only none is the default, all zero (see `finish`).
    pub fn to_ui(&self) -> UiTransform {
        UiTransform::new(self.a, self.b, self.c, self.d, self.e, self.f, self.ew, self.fw, self.eh, self.fh)
    }

    /// self ∘ next: `next` applied first, then self (CSS's left-to-right list order).
    pub fn then(&self, n: &CssTransform) -> CssTransform {
        CssTransform {
            a: self.a * n.a + self.c * n.b,
            b: self.b * n.a + self.d * n.b,
            c: self.a * n.c + self.c * n.d,
            d: self.b * n.c + self.d * n.d,
            e: self.a * n.e + self.c * n.f + self.e,
            f: self.b * n.e + self.d * n.f + self.f,
            ew: self.a * n.ew + self.c * n.fw + self.ew,
            fw: self.b * n.ew + self.d * n.fw + self.fw,
            eh: self.a * n.eh + self.c * n.fh + self.eh,
            fh: self.b * n.eh + self.d * n.fh + self.fh,
        }
    }
}

fn linear(a: f64, b: f64, c: f64, d: f64) -> CssTransform {
    CssTransform { a, b, c, d, e: 0.0, f: 0.0, ew: 0.0, fw: 0.0, eh: 0.0, fh: 0.0 }
}

/// A translation of points and fractions of the border box (0.5 for 50%).
fn translate(x: Length, y: Length) -> CssTransform {
    CssTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: x.points, f: y.points, ew: x.fraction, fw: 0.0, eh: 0.0, fh: y.fraction }
}

/// A length as the compiler has it once units are resolved: px (or 0), or a percentage of the box.
pub fn compiled_length(value: &str) -> Option<Length> {
    if matches!(value, "0" | "-0" | "+0") {
        return Some(Length::ZERO);
    }
    if let Some(p) = value.strip_suffix('%').and_then(number) {
        return Some(Length { points: 0.0, fraction: p / 100.0 });
    }
    if let Some(px) = value.strip_suffix("px").and_then(number) {
        return Some(Length { points: px, fraction: 0.0 });
    }
    None
}

/// The transformation of a box from its computed `transform`, `translate`, `rotate`, `scale` and `transform-origin`
/// (None where one is "none" or initial). `length` resolves a length or a percentage. None when a value is not valid.
pub fn of(
    transform: Option<&str>,
    translate_value: Option<&str>,
    rotate: Option<&str>,
    scale: Option<&str>,
    origin: Option<&str>,
    length: &dyn Fn(&str) -> Option<Length>,
) -> Option<CssTransform> {
    let mut m = IDENTITY;
    if let Some(t) = translate_value.filter(|&t| t != "none") {
        let parts = split(t);
        if parts.is_empty() || parts.len() > 3 {
            return None;
        }
        let tx = length(parts[0])?;
        let mut ty = Length::ZERO;
        if parts.len() > 1 {
            ty = length(parts[1])?;
        }
        // A z translation does not move a flat box.
        if parts.len() == 3 && !length(parts[2]).is_some_and(|z| z.fraction == 0.0) {
            return None;
        }
        m = m.then(&translate(tx, ty));
    }
    if let Some(r) = rotate.filter(|&r| r != "none") {
        let parts = split(r);
        // An angle, or an axis (x, y, z, or three numbers) then an angle.
        let angle = angle(parts.last()?)?;
        let turn = match parts.len() {
            1 => Some(rotate_z(angle)),
            2 => match parts[0] {
                "x" => Some(rotate_x(angle)),
                "y" => Some(rotate_y(angle)),
                "z" => Some(rotate_z(angle)),
                _ => None,
            },
            4 => rotate_3d(parts[0], parts[1], parts[2], angle),
            _ => None,
        }?;
        m = m.then(&turn);
    }
    if let Some(s) = scale.filter(|&s| s != "none") {
        let parts = split(s);
        if parts.is_empty() || parts.len() > 3 {
            return None;
        }
        let sx = factor(parts[0])?;
        let mut sy = sx;
        if parts.len() > 1 {
            sy = factor(parts[1])?;
        }
        if parts.len() == 3 {
            factor(parts[2])?;
        }
        m = m.then(&linear(sx, 0.0, 0.0, sy));
    }
    if let Some(list) = transform.filter(|&l| l != "none") {
        m = m.then(&functions(list, length)?);
    }
    if m.is_identity() {
        return Some(m);
    }
    // About the origin: translate(origin) · m · translate(−origin).
    let (ox, oy) = transform_origin(origin, length)?;
    Some(translate(ox, oy).then(&m).then(&translate(ox.negate(), oy.negate())))
}

/// A `transform` list's functions, composed left to right; None when one is not valid.
pub fn functions(value: &str, length: &dyn Fn(&str) -> Option<Length>) -> Option<CssTransform> {
    let mut m = IDENTITY;
    let mut i = 0;
    let mut any = false;
    while i < value.len() {
        let rest = &value[i..];
        let skipped = rest.len() - rest.trim_start().len();
        i += skipped;
        if i >= value.len() {
            break;
        }
        let open = i + value[i..].find('(')?;
        let close = open + value[open..].find(')')?;
        let name = value[i..open].trim().to_lowercase();
        let args = arguments(&value[open + 1..close]);
        m = m.then(&function(&name, &args, length)?);
        any = true;
        i = close + 1;
    }
    any.then_some(m)
}

fn function(name: &str, a: &[&str], length: &dyn Fn(&str) -> Option<Length>) -> Option<CssTransform> {
    let l = |i: usize| a.get(i).and_then(|v| length(v));
    let g = |i: usize| a.get(i).and_then(|v| angle(v));
    let fac = |i: usize| a.get(i).and_then(|v| factor(v));
    let numbers = || a.iter().map(|x| number(x)).collect::<Option<Vec<f64>>>();
    match name {
        "matrix" if a.len() == 6 => {
            let v = numbers()?;
            Some(CssTransform { a: v[0], b: v[1], c: v[2], d: v[3], e: v[4], f: v[5], ew: 0.0, fw: 0.0, eh: 0.0, fh: 0.0 })
        }
        "matrix3d" if a.len() == 16 => {
            // Column-major; flattened: x' = m11 x + m21 y + m41, y' = m12 x + m22 y + m42, without perspective.
            let v = numbers()?;
            if v[3] != 0.0 || v[7] != 0.0 || v[11] != 0.0 || v[15] != 1.0 {
                return None;
            }
            Some(CssTransform { a: v[0], b: v[1], c: v[4], d: v[5], e: v[12], f: v[13], ew: 0.0, fw: 0.0, eh: 0.0, fh: 0.0 })
        }
        "translate" if a.len() == 1 || a.len() == 2 => {
            let x = l(0)?;
            let y = if a.len() == 2 { l(1)? } else { Length::ZERO };
            Some(translate(x, y))
        }
        "translatex" if a.len() == 1 => Some(translate(l(0)?, Length::ZERO)),
        "translatey" if a.len() == 1 => Some(translate(Length::ZERO, l(0)?)),
        "translatez" if a.len() == 1 && l(0).is_some_and(|z| z.fraction == 0.0) => Some(IDENTITY),
        "translate3d" if a.len() == 3 => {
            let (x, y) = (l(0)?, l(1)?);
            l(2).filter(|z| z.fraction == 0.0)?;
            Some(translate(x, y))
        }
        "scale" if a.len() == 1 || a.len() == 2 => {
            let sx = fac(0)?;
            let sy = if a.len() == 2 { fac(1)? } else { sx };
            Some(linear(sx, 0.0, 0.0, sy))
        }
        "scalex" if a.len() == 1 => Some(linear(fac(0)?, 0.0, 0.0, 1.0)),
        "scaley" if a.len() == 1 => Some(linear(1.0, 0.0, 0.0, fac(0)?)),
        "scalez" if a.len() == 1 => fac(0).map(|_| IDENTITY),
        "scale3d" if a.len() == 3 => {
            let (sx, sy) = (fac(0)?, fac(1)?);
            fac(2)?;
            Some(linear(sx, 0.0, 0.0, sy))
        }
        "rotate" | "rotatez" if a.len() == 1 => Some(rotate_z(g(0)?)),
        "rotatex" if a.len() == 1 => Some(rotate_x(g(0)?)),
        "rotatey" if a.len() == 1 => Some(rotate_y(g(0)?)),
        "rotate3d" if a.len() == 4 => rotate_3d(a[0], a[1], a[2], g(3)?),
        "skew" if a.len() == 1 || a.len() == 2 => {
            let ax = g(0)?;
            let ay = if a.len() == 2 { g(1)? } else { 0.0 };
            Some(linear(1.0, ay.tan(), ax.tan(), 1.0))
        }
        "skewx" if a.len() == 1 => Some(linear(1.0, 0.0, g(0)?.tan(), 1.0)),
        "skewy" if a.len() == 1 => Some(linear(1.0, g(0)?.tan(), 0.0, 1.0)),
        // Alone it changes nothing a flat box shows (with a rotation about x or y it would foreshorten it, not drawn).
        "perspective" if a.len() == 1 && (a[0] == "none" || l(0).is_some_and(|p| p.fraction == 0.0)) => Some(IDENTITY),
        _ => None,
    }
}

// The rotation matrices of Transforms 2 §13, flattened (z dropped).
fn rotate_z(t: f64) -> CssTransform {
    linear(t.cos(), t.sin(), -t.sin(), t.cos())
}
fn rotate_x(t: f64) -> CssTransform {
    linear(1.0, 0.0, 0.0, t.cos())
}
fn rotate_y(t: f64) -> CssTransform {
    linear(t.cos(), 0.0, 0.0, 1.0)
}

fn rotate_3d(sx: &str, sy: &str, sz: &str, t: f64) -> Option<CssTransform> {
    let (mut x, mut y, mut z) = (number(sx)?, number(sy)?, number(sz)?);
    let n = (x * x + y * y + z * z).sqrt();
    if n == 0.0 {
        return Some(IDENTITY);
    }
    (x, y, z) = (x / n, y / n, z / n);
    let s = (t / 2.0).sin();
    let sc = s * (t / 2.0).cos();
    let sq = s * s;
    // m11, m12, m21, m22 of the 3D rotation.
    Some(linear(1.0 - 2.0 * (y * y + z * z) * sq, 2.0 * (x * y * sq + z * sc), 2.0 * (x * y * sq - z * sc), 1.0 - 2.0 * (x * x + z * z) * sq))
}

/// `transform-origin`: keywords, lengths or percentages, x then y (a z is ignored); 50% 50% by default.
pub fn transform_origin(value: Option<&str>, length: &dyn Fn(&str) -> Option<Length>) -> Option<(Length, Length)> {
    let half = Length { points: 0.0, fraction: 0.5 };
    let Some(value) = value.filter(|v| !matches!(*v, "" | "initial" | "unset")) else {
        return Some((half, half));
    };
    let parts = split(value);
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let (mut x, mut y): (Option<Length>, Option<Length>) = (None, None);
    let mut rest = 0;
    for &p in parts.iter().take(2) {
        match p {
            "left" => x = Some(Length { points: 0.0, fraction: 0.0 }),
            "right" => x = Some(Length { points: 0.0, fraction: 1.0 }),
            "top" => y = Some(Length { points: 0.0, fraction: 0.0 }),
            "bottom" => y = Some(Length { points: 0.0, fraction: 1.0 }),
            "center" => rest += 1,
            _ => {
                let l = length(p)?;
                // A length first is x, second is y (keywords may swap only as keywords).
                if x.is_none() && rest == 0 && parts.iter().position(|&q| q == p) == Some(0) {
                    x = Some(l);
                } else if y.is_none() {
                    y = Some(l);
                } else {
                    return None;
                }
            }
        }
    }
    for _ in 0..rest {
        if x.is_none() {
            x = Some(half);
        } else if y.is_none() {
            y = Some(half);
        }
    }
    Some((x.unwrap_or(half), y.unwrap_or(half)))
}

fn arguments(inside: &str) -> Vec<&str> {
    inside.split(',').map(str::trim).filter(|s| !s.is_empty()).collect()
}

fn split(value: &str) -> Vec<&str> {
    value.split_whitespace().collect()
}

fn number(s: &str) -> Option<f64> {
    parse_double(s).filter(|v| v.is_finite())
}

/// A scale factor: a number or a percentage.
fn factor(s: &str) -> Option<f64> {
    match s.strip_suffix('%').and_then(number) {
        Some(p) => Some(p / 100.0),
        None => number(s),
    }
}

/// An angle in radians: deg, grad, rad, turn, or a unitless zero.
pub fn angle(s: &str) -> Option<f64> {
    let s = s.trim().to_lowercase();
    let pi = std::f64::consts::PI;
    for (unit, scale) in [("deg", pi / 180.0), ("grad", pi / 200.0), ("rad", 1.0), ("turn", 2.0 * pi)] {
        if let Some(v) = s.strip_suffix(unit).and_then(number) {
            return Some(v * scale);
        }
    }
    (number(&s) == Some(0.0)).then_some(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_as_the_csharp() {
        let t = of(Some("translate(-50%, -50%)"), None, None, None, None, &compiled_length).unwrap();
        assert_eq!((t.ew, t.fh, t.e, t.f), (-0.5, -0.5, 0.0, 0.0));
        let s = of(Some("scale(2)"), None, None, None, None, &compiled_length).unwrap();
        // About the centre: x' = 2x - 0.5 w.
        assert_eq!((s.a, s.d, s.ew, s.fh), (2.0, 2.0, -0.5, -0.5));
        let c = of(Some("scale(2)"), None, None, None, Some("left top"), &compiled_length).unwrap();
        assert_eq!((c.ew, c.fh), (0.0, 0.0));
        assert!(of(Some("rotate(10deg) bogus(1)"), None, None, None, None, &compiled_length).is_none());
        assert_eq!(angle("0"), Some(0.0));
        assert_eq!(angle("0.5turn"), Some(std::f64::consts::PI));
    }
}
