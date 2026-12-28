//! A box's transformation (CSS Transforms 1 and 2), reduced to what draws it (the C# `CssTransform`): a 2D affine map of
//! its border box, from the box's own coordinates (origin at the border box's top left) to where they are drawn, still
//! relative to that corner. Its linear part a b c d is fixed; its translation is affine in the border box's size,
//! because percentages (of `translate` and of `transform-origin`) are of it: x' = a x + c y + e + ew w + eh h,
//! y' = b x + d y + f + fw w + fh h, for a border box w by h.
//!
//! The whole value folds into these ten numbers: `transform-origin`, then `translate`, `rotate`, `scale` and the
//! `transform` list (Transforms 2 §6). 3D functions are flattened as a box without `perspective` is drawn; what a
//! perspective or a 3D rendering context shows of them is in `TransformSource::factors`.

use super::motion_path::Offset;
pub use super::spatial::{Factors, Spatial, FLAT};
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

    /// The same within what the core is told: it refuses a whole batch, and so the page, for an infinity
    /// (`scale(1e200) scale(1e200)`), which times 0 is no number either.
    fn told(self) -> CssTransform {
        const FARTHEST: f64 = 1e30;
        let CssTransform { a, b, c, d, e, f, ew, fw, eh, fh } = self;
        if [a, b, c, d, e, f, ew, fw, eh, fh].iter().all(|n| n.abs() <= FARTHEST) {
            return self;
        }
        let to = |n: f64| if n.is_nan() { 0.0 } else { n.clamp(-FARTHEST, FARTHEST) };
        CssTransform { a: to(a), b: to(b), c: to(c), d: to(d), e: to(e), f: to(f), ew: to(ew), fw: to(fw), eh: to(eh), fh: to(fh) }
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
        .told()
    }
}

fn linear(a: f64, b: f64, c: f64, d: f64) -> CssTransform {
    CssTransform { a, b, c, d, e: 0.0, f: 0.0, ew: 0.0, fw: 0.0, eh: 0.0, fh: 0.0 }
}

/// A translation of points and fractions of the border box (0.5 for 50%).
pub(super) fn translate(x: Length, y: Length) -> CssTransform {
    CssTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: x.points, f: y.points, ew: x.fraction, fw: 0.0, eh: 0.0, fh: y.fraction }
}

/// A length as the compiler has it once units are resolved: px (or 0), a percentage of the box, or a sum of both
/// (`calc(-50% + 320px)`).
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
    let (points, percent) = crate::values::pixels_and_percent(value)?;
    Some(Length { points, fraction: percent / 100.0 })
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
    let source = TransformSource::of(transform, translate_value, rotate, scale, origin, length)?;
    Some(source.matrix().unwrap_or(IDENTITY))
}

/// A `transform` list in an element's zoom (CSS Viewport 1 §5): its lengths are already; a matrix's translation is a
/// length in px too (Blink's TransformationMatrix::Zoom: matrix3d's perspective terms divided).
pub fn zoomed(value: &str, zoom: f64) -> String {
    let lower = value.to_ascii_lowercase();
    if zoom == 1.0 || !lower.contains("matrix") {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find("matrix") {
        let start = at + found;
        let Some(open) = lower[start..].find('(').map(|o| start + o) else { break };
        let Some(close) = crate::filter::matching_parenthesis(value.as_bytes(), open) else { break };
        let name = lower[start..open].trim();
        let args = arguments(&value[open + 1..close]);
        let scaled = |i: usize, v: &str| -> String {
            let k = match (name, args.len(), i) {
                ("matrix", 6, 4 | 5) | ("matrix3d", 16, 12 | 13 | 14) => zoom,
                ("matrix3d", 16, 3 | 7 | 11) => 1.0 / zoom,
                _ => return v.to_string(),
            };
            number(v.trim()).map_or_else(|| v.trim().to_string(), |n| crate::values::format(n * k))
        };
        out.push_str(&value[at..open + 1]);
        out.push_str(&args.iter().enumerate().map(|(i, v)| scaled(i, v)).collect::<Vec<_>>().join(", "));
        out.push(')');
        at = close + 1;
    }
    out.push_str(&value[at..]);
    out
}

/// A `transform` list's whole map (its computed `matrix()` or `matrix3d()`); None when a function is not valid or there is
/// none.
pub fn functions_in_depth(value: &str, length: &dyn Fn(&str) -> Option<Length>) -> Option<Factors> {
    let mut list = Factors::default();
    for f in primitives(value, length)? {
        list.push(f.spatial());
    }
    Some(list)
}

/// A `transform` list's functions, composed left to right; None when one is not valid or there is none.
pub fn functions(value: &str, length: &dyn Fn(&str) -> Option<Length>) -> Option<CssTransform> {
    let list = primitives(value, length)?;
    (!list.is_empty()).then(|| fold(&list))
}

/// A `transform` list's functions as they interpolate (CSS Transforms 2 §10); None when one is not valid. Empty for an
/// empty value.
pub fn primitives(value: &str, length: &dyn Fn(&str) -> Option<Length>) -> Option<Vec<Primitive>> {
    let mut list = Vec::new();
    let mut i = 0;
    while i < value.len() {
        let rest = &value[i..];
        let skipped = rest.len() - rest.trim_start().len();
        i += skipped;
        if i >= value.len() {
            break;
        }
        let open = i + value[i..].find('(')?;
        // (Its own parenthesis: the first one is a calc()'s in `translate(calc(-50% + 25vw))`, which dropped the list.)
        let close = crate::filter::matching_parenthesis(value.as_bytes(), open)?;
        let name = value[i..open].trim().to_lowercase();
        let args = arguments(&value[open + 1..close]);
        list.push(primitive(&name, &args, length)?);
        i = close + 1;
    }
    Some(list)
}

/// Functions composed left to right (the first applied last).
fn fold(list: &[Primitive]) -> CssTransform {
    list.iter().fold(IDENTITY, |m, f| m.then(&f.matrix()))
}

/// A transform function as Blink keeps it to interpolate it, by its primitive (`TransformOperation::PrimitiveType`,
/// third_party/blink/renderer/platform/transforms/transform_operation.h, Chromium main of 2026-11): the translations
/// share one, the scales one, every rotation one (kRotate3D), while skewX, skewY and skew are three, and matrix and
/// matrix3d two.
#[derive(Clone, Debug, PartialEq)]
pub enum Primitive {
    /// translate, translateX, translateY, translateZ, translate3d (its z in points).
    Translate(Length, Length, f64),
    /// scale, scaleX, scaleY, scaleZ, scale3d.
    Scale(f64, f64, f64),
    /// rotate, rotateX, rotateY, rotateZ, rotate3d: an axis as written (not normalised) and an angle in radians.
    Rotate([f64; 3], f64),
    SkewX(f64),
    SkewY(f64),
    /// skew(x, y), angles in radians.
    Skew(f64, f64),
    Matrix(CssTransform),
    Matrix3d(Box<Spatial>),
    /// perspective(), its distance (None: none).
    Perspective(Option<f64>),
}

fn primitive(name: &str, a: &[&str], length: &dyn Fn(&str) -> Option<Length>) -> Option<Primitive> {
    use Primitive::*;
    let l = |i: usize| a.get(i).and_then(|v| length(v));
    let g = |i: usize| a.get(i).and_then(|v| angle(v));
    let fac = |i: usize| a.get(i).and_then(|v| factor(v));
    let numbers = || a.iter().map(|x| number(x)).collect::<Option<Vec<f64>>>();
    match name {
        "matrix" if a.len() == 6 => {
            let v = numbers()?;
            Some(Matrix(CssTransform { a: v[0], b: v[1], c: v[2], d: v[3], e: v[4], f: v[5], ew: 0.0, fw: 0.0, eh: 0.0, fh: 0.0 }))
        }
        "matrix3d" if a.len() == 16 => {
            Some(Matrix3d(Box::new(Spatial::of_columns(&numbers()?)?)))
        }
        "translate" if a.len() == 1 || a.len() == 2 => {
            let x = l(0)?;
            let y = if a.len() == 2 { l(1)? } else { Length::ZERO };
            Some(Translate(x, y, 0.0))
        }
        "translatex" if a.len() == 1 => Some(Translate(l(0)?, Length::ZERO, 0.0)),
        "translatey" if a.len() == 1 => Some(Translate(Length::ZERO, l(0)?, 0.0)),
        "translatez" if a.len() == 1 => Some(Translate(Length::ZERO, Length::ZERO, deep(l(0)?)?)),
        "translate3d" if a.len() == 3 => Some(Translate(l(0)?, l(1)?, deep(l(2)?)?)),
        "scale" if a.len() == 1 || a.len() == 2 => {
            let sx = fac(0)?;
            let sy = if a.len() == 2 { fac(1)? } else { sx };
            Some(Scale(sx, sy, 1.0))
        }
        "scalex" if a.len() == 1 => Some(Scale(fac(0)?, 1.0, 1.0)),
        "scaley" if a.len() == 1 => Some(Scale(1.0, fac(0)?, 1.0)),
        "scalez" if a.len() == 1 => Some(Scale(1.0, 1.0, fac(0)?)),
        "scale3d" if a.len() == 3 => Some(Scale(fac(0)?, fac(1)?, fac(2)?)),
        "rotate" | "rotatez" if a.len() == 1 => Some(Rotate([0.0, 0.0, 1.0], g(0)?)),
        "rotatex" if a.len() == 1 => Some(Rotate([1.0, 0.0, 0.0], g(0)?)),
        "rotatey" if a.len() == 1 => Some(Rotate([0.0, 1.0, 0.0], g(0)?)),
        "rotate3d" if a.len() == 4 => Some(Rotate([number(a[0])?, number(a[1])?, number(a[2])?], g(3)?)),
        "skew" if a.len() == 1 || a.len() == 2 => {
            let ax = g(0)?;
            let ay = if a.len() == 2 { g(1)? } else { 0.0 };
            Some(Skew(ax, ay))
        }
        "skewx" if a.len() == 1 => Some(SkewX(g(0)?)),
        "skewy" if a.len() == 1 => Some(SkewY(g(0)?)),
        "perspective" if a.len() == 1 && a[0].trim().eq_ignore_ascii_case("none") => Some(Perspective(None)),
        "perspective" if a.len() == 1 => Some(Perspective(Some(deep(l(0)?).filter(|&d| d >= 0.0)?))),
        _ => None,
    }
}

/// A length towards the eye: no percentage, which has no side of the box to be of.
fn deep(l: Length) -> Option<f64> {
    (l.fraction == 0.0).then_some(l.points)
}

impl Primitive {
    /// What it draws of a box alone.
    pub fn matrix(&self) -> CssTransform {
        match *self {
            Primitive::Translate(x, y, _) => translate(x, y),
            Primitive::Scale(sx, sy, _) => linear(sx, 0.0, 0.0, sy),
            Primitive::Rotate(axis, t) => rotation(axis, t).flattened(),
            Primitive::SkewX(ax) => linear(1.0, 0.0, ax.tan(), 1.0),
            Primitive::SkewY(ay) => linear(1.0, ay.tan(), 0.0, 1.0),
            Primitive::Skew(ax, ay) => linear(1.0, ay.tan(), ax.tan(), 1.0),
            Primitive::Matrix(m) => m,
            Primitive::Matrix3d(ref m) => m.flattened(),
            Primitive::Perspective(_) => IDENTITY,
        }
    }

    /// Whether it keeps a box in planes parallel to the page's, each where it was: `matrix` says all of it.
    pub fn is_flat(&self) -> bool {
        match self {
            Primitive::Translate(_, _, z) => *z == 0.0,
            Primitive::Scale(_, _, z) => *z == 1.0,
            Primitive::Rotate(axis @ [x, y, _], t) => (*x, *y) == (0.0, 0.0) || rotation(*axis, *t).is_flat(),
            Primitive::Matrix3d(m) => m.is_flat(),
            Primitive::Perspective(d) => d.is_none(),
            Primitive::SkewX(_) | Primitive::SkewY(_) | Primitive::Skew(..) | Primitive::Matrix(_) => true,
        }
    }

    /// Its whole map.
    pub fn spatial(&self) -> Spatial {
        match self {
            Primitive::Translate(x, y, z) => {
                let mut s = Spatial::from(&translate(*x, *y));
                s.m[2][3] = *z;
                s
            }
            Primitive::Scale(x, y, z) => Spatial::scaled(*x, *y, *z),
            Primitive::Rotate(axis, t) => rotation(*axis, *t),
            Primitive::Matrix3d(m) => **m,
            Primitive::Perspective(Some(d)) => Spatial::seen_from(*d),
            _ => Spatial::from(&self.matrix()),
        }
    }

    /// Whether it blends with `other` function by function (`TransformOperation::CanBlendWith`: the same primitive).
    fn can_blend_with(&self, other: &Primitive) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    /// Whether what it draws depends on the box's size (a percentage; Blink's `BoxSizeDependencies`).
    pub(super) fn depends_on_size(&self) -> bool {
        matches!(*self, Primitive::Translate(x, y, _) if x.fraction != 0.0 || y.fraction != 0.0)
    }

    /// Itself at `p` from `from` (None: the identity of its kind), as Blink's `TransformOperation::Blend` without
    /// `blend_to_identity`; None where Blink's gives none (a matrix that does not decompose).
    fn blend(&self, from: Option<&Primitive>, p: f64) -> Option<Primitive> {
        use Primitive::*;
        let l = |a: f64, b: f64| a + (b - a) * p;
        let len = |a: Length, b: Length| Length { points: l(a.points, b.points), fraction: l(a.fraction, b.fraction) };
        Some(match (self, from) {
            (Translate(x, y, z), f) => {
                let (fx, fy, fz) = if let Some(Translate(fx, fy, fz)) = f { (*fx, *fy, *fz) } else { (Length::ZERO, Length::ZERO, 0.0) };
                Translate(len(fx, *x), len(fy, *y), l(fz, *z))
            }
            (Scale(x, y, z), f) => {
                let (fx, fy, fz) = if let Some(Scale(fx, fy, fz)) = f { (*fx, *fy, *fz) } else { (1.0, 1.0, 1.0) };
                Scale(l(fx, *x), l(fy, *y), l(fz, *z))
            }
            (Rotate(axis, t), Some(Rotate(fa, ft))) => {
                let (axis, t) = slerp_rotation((*fa, *ft), (*axis, *t), p);
                Rotate(axis, t)
            }
            // Without a from: Rotation(Axis(), Angle() * progress).
            (Rotate(axis, t), _) => Rotate(*axis, t * p),
            (SkewX(x), f) => SkewX(l(if let Some(SkewX(fx)) = f { *fx } else { 0.0 }, *x)),
            (SkewY(y), f) => SkewY(l(if let Some(SkewY(fy)) = f { *fy } else { 0.0 }, *y)),
            (Skew(x, y), f) => {
                let (fx, fy) = if let Some(Skew(fx, fy)) = f { (*fx, *fy) } else { (0.0, 0.0) };
                Skew(l(fx, *x), l(fy, *y))
            }
            (Matrix(m), f) => Matrix(blend_matrices(&if let Some(Matrix(fm)) = f { *fm } else { IDENTITY }, m, p)?),
            (Matrix3d(m), f) => {
                let from = if let Some(Matrix3d(fm)) = f { **fm } else { FLAT };
                Matrix3d(Box::new(blend_maps(&from, m, p)?))
            }
            // By their inverses, none being an eye infinitely far (Blink's `PerspectiveTransformOperation::Blend`).
            (Perspective(d), f) => {
                let inverse = |d: Option<f64>| d.map_or(0.0, |d| 1.0 / d.max(1.0));
                let at = l(inverse(if let Some(Perspective(fd)) = f { *fd } else { None }), inverse(*d));
                Perspective((at > 0.0).then(|| 1.0 / at))
            }
        })
    }

    /// Itself at `p` towards the identity of its kind (Blink's `Blend(nullptr, progress, true)`).
    fn blend_to_identity(&self, p: f64) -> Option<Primitive> {
        use Primitive::*;
        let identity = match *self {
            Translate(..) => Translate(Length::ZERO, Length::ZERO, 0.0),
            Scale(..) => Scale(1.0, 1.0, 1.0),
            // Rotation(Axis(), Angle() * (1 - progress)).
            Rotate(axis, t) => return Some(Rotate(axis, t * (1.0 - p))),
            SkewX(_) => SkewX(0.0),
            SkewY(_) => SkewY(0.0),
            Skew(..) => Skew(0.0, 0.0),
            Matrix(_) => Matrix(IDENTITY),
            Matrix3d(_) => Matrix3d(Box::new(FLAT)),
            Perspective(_) => Perspective(None),
        };
        identity.blend(Some(self), p)
    }
}

/// The rotation about `axis` by `t` radians (none about a zero axis, as Chromium's `Transform::RotateAbout`).
fn rotation(axis: [f64; 3], t: f64) -> Spatial {
    let [mut x, mut y, mut z] = axis;
    let n = (x * x + y * y + z * z).sqrt();
    if n == 0.0 || t == 0.0 {
        return FLAT;
    }
    (x, y, z) = (x / n, y / n, z / n);
    // Quarter turns exactly (as Chromium's `gfx::SinCosDegrees`): a box turned by 90° twice is in its plane again.
    let quarters = t / std::f64::consts::FRAC_PI_2;
    let (sc, sq) = if (quarters - quarters.round()).abs() < 1e-12 {
        match quarters.round().rem_euclid(4.0) as u8 {
            0 => (0.0, 0.0),
            1 => (0.5, 0.5),
            2 => (0.0, 1.0),
            _ => (-0.5, 0.5),
        }
    } else {
        let s = (t / 2.0).sin();
        (s * (t / 2.0).cos(), s * s)
    };
    // (Transforms 2 §13.)
    let mut s = FLAT;
    s.m[0][..3].copy_from_slice(&[1.0 - 2.0 * (y * y + z * z) * sq, 2.0 * (x * y * sq - z * sc), 2.0 * (x * z * sq + y * sc)]);
    s.m[1][..3].copy_from_slice(&[2.0 * (x * y * sq + z * sc), 1.0 - 2.0 * (x * x + z * z) * sq, 2.0 * (y * z * sq - x * sc)]);
    s.m[2][..3].copy_from_slice(&[2.0 * (x * z * sq - y * sc), 2.0 * (y * z * sq + x * sc), 1.0 - 2.0 * (x * x + y * y) * sq]);
    s
}

/// Blink's `Rotation::Slerp` (platform/transforms/rotation.cc): about a common axis (either angle zero, or the axes
/// parallel and the same way round) the angles mixed, so that 0 to 360° turns once; else the quaternions slerped.
fn slerp_rotation(from: ([f64; 3], f64), to: ([f64; 3], f64), p: f64) -> ([f64; 3], f64) {
    // kAngleEpsilon: 1e-4 degrees.
    let epsilon = 1e-4_f64.to_radians();
    let zero = |a: [f64; 3]| a == [0.0, 0.0, 0.0];
    let normal = |a: [f64; 3]| {
        let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if n > 0.0 && n.is_finite() { [a[0] / n, a[1] / n, a[2] / n] } else { [0.0, 0.0, 1.0] }
    };
    let l = |a: f64, b: f64| a + (b - a) * p;
    let ((a, ta), (b, tb)) = (from, to);
    let (zero_a, zero_b) = if zero(a) || zero(b) { (zero(a), zero(b)) } else { (ta.abs() < epsilon, tb.abs() < epsilon) };
    if zero_a && zero_b {
        return ([0.0, 0.0, 1.0], 0.0);
    }
    if zero_a {
        return (normal(b), l(0.0, tb));
    }
    if zero_b {
        return (normal(a), l(ta, 0.0));
    }
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (a2, b2) = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2], b[0] * b[0] + b[1] * b[1] + b[2] * b[2]);
    if dot >= 0.0 && (1.0 - (dot * dot) / (a2 * b2)).abs() <= epsilon {
        return (normal(a), l(ta, tb));
    }
    let q = Quaternion::from_axis_angle(a, ta).slerp(&Quaternion::from_axis_angle(b, tb), p);
    // ComputeRotation: the angle 2 acos(w), the axis (x, y, z) normalised.
    (normal([q.x, q.y, q.z]), 2.0 * q.w.clamp(-1.0, 1.0).acos())
}

/// A rotation as a unit quaternion (Chromium's `gfx::Quaternion`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Quaternion {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) z: f64,
    pub(super) w: f64,
}

impl Quaternion {
    fn from_axis_angle(axis: [f64; 3], t: f64) -> Quaternion {
        let n = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        // kEpsilon of ui/gfx/geometry/quaternion.cc.
        if n < 1e-5 {
            return Quaternion { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };
        }
        let s = (0.5 * t).sin() / n;
        Quaternion { x: s * axis[0], y: s * axis[1], z: s * axis[2], w: (0.5 * t).cos() }
    }

    /// `Quaternion::Slerp`: the shorter way round (a half angle under 90°); itself when both are one rotation.
    pub(super) fn slerp(&self, to: &Quaternion, t: f64) -> Quaternion {
        let mut from = *self;
        let mut cos_half = from.x * to.x + from.y * to.y + from.z * to.z + from.w * to.w;
        if cos_half < 0.0 {
            from = Quaternion { x: -from.x, y: -from.y, z: -from.z, w: -from.w };
            cos_half = -cos_half;
        }
        cos_half = cos_half.min(1.0);
        let sin_half = (1.0 - cos_half * cos_half).sqrt();
        if sin_half < 1e-5 {
            return *self;
        }
        let half = cos_half.acos();
        let (sa, sb) = (((1.0 - t) * half).sin() / sin_half, (t * half).sin() / sin_half);
        Quaternion { x: sa * from.x + sb * to.x, y: sa * from.y + sb * to.y, z: sa * from.z + sb * to.z, w: sa * from.w + sb * to.w }
    }
}

/// A flat matrix decomposed as Chromium's `Matrix44::Decompose2d` (ui/gfx/geometry/matrix44.cc; CSS Transforms 1
/// §Decomposing a 2D matrix): M = translate · rotate · skew · scale, its translation with the parts that follow the
/// box's size.
#[derive(Clone, Copy, Debug)]
struct Decomposed {
    translate: [f64; 6],
    scale: [f64; 2],
    skew: f64,
    rotation: Quaternion,
}

/// None for a singular matrix (it does not decompose).
fn decompose(m: &CssTransform) -> Option<Decomposed> {
    let (mut m11, mut m12, mut m21, mut m22) = (m.a, m.b, m.c, m.d);
    let determinant = m11 * m22 - m12 * m21;
    if determinant == 0.0 || !determinant.is_finite() {
        return None;
    }
    let mut scale = [1.0, 1.0];
    // A flip, of x or of y (flipping both is a half turn).
    if determinant < 0.0 {
        if m11 < m22 {
            scale[0] = -1.0;
        } else {
            scale[1] = -1.0;
        }
    }
    scale[0] *= (m11 * m11 + m12 * m12).sqrt();
    m11 /= scale[0];
    m12 /= scale[0];
    let shear = m11 * m21 + m12 * m22;
    m21 -= m11 * shear;
    m22 -= m12 * shear;
    scale[1] *= (m21 * m21 + m22 * m22).sqrt();
    let angle = m12.atan2(m11);
    Some(Decomposed {
        translate: [m.e, m.f, m.ew, m.fw, m.eh, m.fh],
        scale,
        skew: shear / scale[1],
        rotation: Quaternion { x: 0.0, y: 0.0, z: (0.5 * angle).sin(), w: (0.5 * angle).cos() },
    })
}

/// `Transform::Compose`: the translation, then the rotation, the skew (row 0, column 1) and the scale.
fn compose(d: &Decomposed) -> CssTransform {
    let q = d.rotation;
    // Transform(const Quaternion&), flattened.
    let r = linear(1.0 - 2.0 * (q.y * q.y + q.z * q.z), 2.0 * (q.x * q.y + q.z * q.w), 2.0 * (q.x * q.y - q.z * q.w), 1.0 - 2.0 * (q.x * q.x + q.z * q.z));
    let m = r.then(&linear(1.0, 0.0, d.skew, 1.0)).then(&linear(d.scale[0], 0.0, 0.0, d.scale[1]));
    let [e, f, ew, fw, eh, fh] = d.translate;
    CssTransform { e, f, ew, fw, eh, fh, ..m }
}

/// Two flat matrices at `p` as Chromium's `Transform::Blend` mixes them (BlendDecomposedTransforms): decomposed, their
/// translations, scales and skews mixed, their rotations slerped. None when one is singular.
pub fn blend_matrices(from: &CssTransform, to: &CssTransform, p: f64) -> Option<CssTransform> {
    let (a, b) = (decompose(from)?, decompose(to)?);
    let l = |x: f64, y: f64| x * (1.0 - p) + y * p;
    let mut translate = [0.0; 6];
    for (i, t) in translate.iter_mut().enumerate() {
        *t = l(a.translate[i], b.translate[i]);
    }
    Some(compose(&Decomposed {
        translate,
        scale: [l(a.scale[0], b.scale[0]), l(a.scale[1], b.scale[1])],
        skew: l(a.skew, b.skew),
        rotation: a.rotation.slerp(&b.rotation, p),
    }))
}

/// Two maps at `p` as Chromium's `Transform::Blend` mixes them: as flat ones when both are.
fn blend_maps(from: &Spatial, to: &Spatial, p: f64) -> Option<Spatial> {
    if from.is_flat() && to.is_flat() {
        return blend_matrices(&from.flattened(), &to.flattened(), p).map(|m| Spatial::from(&m));
    }
    super::spatial::blend(from, to, p)
}

/// Functions composed left to right, in depth.
fn fold_in_depth(list: &[Primitive]) -> Spatial {
    list.iter().fold(FLAT, |m, f| m.then(&f.spatial()))
}

/// Two `transform` lists at `p` as Blink's `TransformOperations::Blend` (platform/transforms/transform_operations.cc):
/// equal lists as they are; function by function while their primitives match (the shorter padded with identities
/// when they match to its end); the rest of both as two matrices blended by decomposition. Where a function or the rest
/// does not blend (a singular matrix), the whole list is the nearer end's; only the rest is when it depends on the
/// box's size (`InterpolatedTransformOperation::Apply`).
pub fn blend_lists(from: &[Primitive], to: &[Primitive], p: f64) -> CssTransform {
    fold(&blend_list(from, to, p))
}

/// `blend_lists` as functions (what Blink's blended `TransformOperations` hold, a transition's value of this moment to
/// start the next one from): the matched functions blended, the rest of both as one matrix (Blink's
/// `InterpolatedTransformOperation`, here applied at once: its box-relative translation stays relative).
pub fn blend_list(from: &[Primitive], to: &[Primitive], p: f64) -> Vec<Primitive> {
    if from == to {
        return to.to_vec();
    }
    let shorter = from.len().min(to.len());
    let longer = from.len().max(to.len());
    let matching = (0..shorter).find(|&i| !to[i].can_blend_with(&from[i])).unwrap_or(longer);
    let nearer = || if p < 0.5 { from.to_vec() } else { to.to_vec() };
    let mut out = Vec::with_capacity(matching + 1);
    for i in 0..matching {
        let blended = match (from.get(i), to.get(i)) {
            (f, Some(t)) => t.blend(f, p),
            (Some(f), None) => f.blend_to_identity(p),
            (None, None) => None,
        };
        match blended {
            Some(b) => out.push(b),
            None => return nearer(),
        }
    }
    if matching < longer {
        let (rest_from, rest_to) = (&from[matching.min(from.len())..], &to[matching.min(to.len())..]);
        let sized = rest_from.iter().chain(rest_to).any(Primitive::depends_on_size);
        let flat = rest_from.iter().chain(rest_to).all(Primitive::is_flat);
        let blended = if flat {
            blend_matrices(&fold(rest_from), &fold(rest_to), p).map(Primitive::Matrix)
        } else {
            blend_maps(&fold_in_depth(rest_from), &fold_in_depth(rest_to), p).map(|m| Primitive::Matrix3d(Box::new(m)))
        };
        match blended {
            Some(r) => out.push(r),
            None if sized => out.extend_from_slice(if p < 0.5 { rest_from } else { rest_to }),
            None => return nearer(),
        }
    }
    out
}

/// A box's transformation as its parts, to interpolate them as Blink does: the `translate`, `rotate` and `scale`
/// properties (each interpolated alone, none as its identity), the `transform` list, and `transform-origin`.
#[derive(Clone, Debug, PartialEq)]
pub struct TransformSource {
    pub translate: Option<Primitive>,
    pub rotate: Option<Primitive>,
    pub scale: Option<Primitive>,
    /// Its place along its offset path, between the three and the list.
    pub offset: Option<Box<Offset>>,
    pub list: Option<Vec<Primitive>>,
    pub origin: (Length, Length),
    /// Its origin's z, in points.
    pub origin_z: f64,
}

impl TransformSource {
    /// An element's, from its computed values; None when one is not valid. `inset`: from its border box in to the box
    /// its origin and its percentages are of (`transform-box`), left, top, right, bottom.
    pub fn of_motion(m: &crate::computed::ComputedMotion, inset: [f64; 4]) -> Option<TransformSource> {
        let mut source = TransformSource::of(
            m.transform.as_deref(),
            m.translate.as_deref(),
            m.rotate.as_deref(),
            m.scale.as_deref(),
            m.transform_origin.as_deref(),
            &compiled_length,
        )?;
        source.offset = m.offset.as_deref().and_then(|o| o.offset()).map(Box::new);
        if inset != [0.0; 4] {
            source.set_in(inset);
        }
        Some(source)
    }

    /// Its percentages and its origin taken from the box `inset` in the border box.
    fn set_in(&mut self, [left, top, right, bottom]: [f64; 4]) {
        let less = |l: &mut Length, by: f64| l.points -= l.fraction * by;
        let functions = self.list.iter_mut().flatten().chain(self.translate.as_mut());
        for f in functions {
            if let Primitive::Translate(x, y, _) = f {
                less(x, left + right);
                less(y, top + bottom);
            }
        }
        for (x, y) in std::iter::once(&mut self.origin).chain(self.offset.as_mut().and_then(|o| o.anchor.as_mut())) {
            less(x, left + right);
            less(y, top + bottom);
            x.points += left;
            y.points += top;
        }
    }

    /// From the computed `transform`, `translate`, `rotate`, `scale` and `transform-origin` (None where one is none or
    /// initial). None when a value is not valid.
    pub fn of(
        transform: Option<&str>,
        translate_value: Option<&str>,
        rotate: Option<&str>,
        scale: Option<&str>,
        origin: Option<&str>,
        length: &dyn Fn(&str) -> Option<Length>,
    ) -> Option<TransformSource> {
        let mut source = TransformSource { translate: None, rotate: None, scale: None, offset: None, list: None, origin: transform_origin(origin, length)?, origin_z: origin_z(origin, length) };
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
            let tz = if parts.len() == 3 { deep(length(parts[2])?)? } else { 0.0 };
            source.translate = Some(Primitive::Translate(tx, ty, tz));
        }
        if let Some(r) = rotate.filter(|&r| r != "none") {
            let parts = split(r);
            // An angle, or an axis (x, y, z, or three numbers) then an angle.
            let angle = angle(parts.last()?)?;
            let axis = match parts.len() {
                1 => [0.0, 0.0, 1.0],
                2 => match parts[0] {
                    "x" => [1.0, 0.0, 0.0],
                    "y" => [0.0, 1.0, 0.0],
                    "z" => [0.0, 0.0, 1.0],
                    _ => return None,
                },
                4 => [number(parts[0])?, number(parts[1])?, number(parts[2])?],
                _ => return None,
            };
            source.rotate = Some(Primitive::Rotate(axis, angle));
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
            let sz = if parts.len() == 3 { factor(parts[2])? } else { 1.0 };
            source.scale = Some(Primitive::Scale(sx, sy, sz));
        }
        if let Some(list) = transform.filter(|&l| l != "none") {
            let list = primitives(list, length)?;
            if list.is_empty() {
                return None;
            }
            source.list = Some(list);
        }
        Some(source)
    }

    /// Whether every part is none.
    pub fn is_none(&self) -> bool {
        self.translate.is_none() && self.rotate.is_none() && self.scale.is_none() && self.offset.is_none() && self.list.is_none()
    }

    /// What it draws (CSS Transforms 2 §6: translate, rotate, scale, offset, then the list, about the origin); None when
    /// every part is none.
    pub fn matrix(&self) -> Option<CssTransform> {
        if self.is_none() {
            return None;
        }
        if !self.is_flat() {
            // (What a box alone draws: no perspective, but the depth its functions give one another.)
            let step = |m: Spatial, s: &Spatial| m.then(&s.without_perspective());
            let whole = self.steps().iter().fold(FLAT, step);
            return Some(whole.flattened().told());
        }
        let mut m = IDENTITY;
        for part in [&self.translate, &self.rotate, &self.scale].into_iter().flatten() {
            m = m.then(&part.matrix());
        }
        if let Some(offset) = &self.offset {
            m = m.then(&offset.matrix(self.origin));
        }
        if let Some(list) = &self.list {
            m = m.then(&fold(list));
        }
        Some(about(m, self.origin))
    }

    /// Whether it leaves its box in the plane of the page: `matrix` says all of it.
    pub fn is_flat(&self) -> bool {
        [&self.translate, &self.rotate, &self.scale].into_iter().flatten().chain(self.list.iter().flatten()).all(Primitive::is_flat)
    }

    /// Its maps about its origin, left to right.
    fn steps(&self) -> Vec<Spatial> {
        let (x, y) = self.origin;
        let about = |x: Length, y: Length, z: f64| Primitive::Translate(x, y, z).spatial();
        let mut out = vec![about(x, y, self.origin_z)];
        out.extend([&self.translate, &self.rotate, &self.scale].into_iter().flatten().map(Primitive::spatial));
        out.extend(self.offset.as_ref().map(|o| Spatial::from(&o.matrix(self.origin))));
        out.extend(self.list.iter().flatten().map(Primitive::spatial));
        out.push(about(x.negate(), y.negate(), -self.origin_z));
        out
    }

    /// Its whole map, for what sees its depth (a perspective, a 3D rendering context); None when it is flat, or past what
    /// the core is told (`Factors::are_told`): then drawn as in its plane.
    pub fn factors(&self) -> Option<Factors> {
        if self.is_flat() {
            return None;
        }
        let mut list = Factors::default();
        for step in self.steps() {
            list.push(step);
        }
        list.are_told().then_some(list)
    }

    /// Between itself and `to` at `p`, each part as Blink interpolates it (CSSTranslateInterpolationType;
    /// CSSRotateInterpolationType, Rotation::Slerp; CSSScaleInterpolationType; the list's TransformOperations::Blend;
    /// the origin's lengths), composed as a box draws them. None between two nones.
    pub fn interpolate(&self, to: &TransformSource, p: f64) -> Option<CssTransform> {
        self.blend(to, p).matrix()
    }

    /// The value between itself and `to` at `p`, as its parts (what an interrupted transition starts the next from,
    /// Blink's animated `ComputedStyle`): none between two nones.
    pub fn blend(&self, to: &TransformSource, p: f64) -> TransformSource {
        let one = |a: &Option<Primitive>, b: &Option<Primitive>| -> Option<Primitive> {
            match (a, b) {
                (None, None) => None,
                // Two of one property's functions always blend (a translate, a rotate, a scale).
                (a, Some(b)) => b.blend(a.as_ref(), p).or_else(|| Some(b.clone())),
                (Some(a), None) => a.blend_to_identity(p).or_else(|| Some(a.clone())),
            }
        };
        let list = (self.list.is_some() || to.list.is_some())
            .then(|| blend_list(self.list.as_deref().unwrap_or(&[]), to.list.as_deref().unwrap_or(&[]), p));
        let l = |a: Length, b: Length| Length { points: a.points + (b.points - a.points) * p, fraction: a.fraction + (b.fraction - a.fraction) * p };
        TransformSource {
            translate: one(&self.translate, &to.translate),
            rotate: one(&self.rotate, &to.rotate),
            scale: one(&self.scale, &to.scale),
            offset: match (&self.offset, &to.offset) {
                (Some(a), Some(b)) => Some(Box::new(a.blend(b, p))),
                (a, b) => if p < 0.5 { a.clone() } else { b.clone() },
            },
            list,
            origin: (l(self.origin.0, to.origin.0), l(self.origin.1, to.origin.1)),
            origin_z: self.origin_z + (to.origin_z - self.origin_z) * p,
        }
    }

    /// As numbers, for a record: translate, rotate and scale (each a function, or 0 for none), the list's length (-1 for
    /// none) then its functions, the origin's four numbers (x's points and fraction, then y's). A function is its kind
    /// (1 translate, 2 scale, 3 rotate, 4 skewX, 5 skewY, 6 skew, 7 matrix, 8 a flat matrix3d, 9 perspective(none), and
    /// in depth: 10 translate, 11 scale, 12 matrix3d, 13 perspective) then its numbers. Then its offset's
    /// (`Offset::encode`), when it has one. Before them all, 14 and the origin's z, when it is not 0.
    pub fn encode(&self) -> Vec<f64> {
        let mut out = Vec::with_capacity(16);
        if self.origin_z != 0.0 {
            out.extend([14.0, self.origin_z]);
        }
        let function = |out: &mut Vec<f64>, f: &Primitive| match *f {
            Primitive::Translate(x, y, 0.0) => out.extend([1.0, x.points, x.fraction, y.points, y.fraction]),
            Primitive::Translate(x, y, z) => out.extend([10.0, x.points, x.fraction, y.points, y.fraction, z]),
            Primitive::Scale(x, y, 1.0) => out.extend([2.0, x, y]),
            Primitive::Scale(x, y, z) => out.extend([11.0, x, y, z]),
            Primitive::Rotate(a, t) => out.extend([3.0, a[0], a[1], a[2], t]),
            Primitive::SkewX(x) => out.extend([4.0, x]),
            Primitive::SkewY(y) => out.extend([5.0, y]),
            Primitive::Skew(x, y) => out.extend([6.0, x, y]),
            Primitive::Matrix(m) => out.extend([7.0, m.a, m.b, m.c, m.d, m.e, m.f, m.ew, m.fw, m.eh, m.fh]),
            Primitive::Matrix3d(ref s) if s.is_flat() => {
                let m = s.flattened();
                out.extend([8.0, m.a, m.b, m.c, m.d, m.e, m.f, m.ew, m.fw, m.eh, m.fh]);
            }
            Primitive::Matrix3d(ref s) => {
                out.push(12.0);
                out.extend(s.numbers());
            }
            Primitive::Perspective(None) => out.push(9.0),
            Primitive::Perspective(Some(d)) => out.extend([13.0, d]),
        };
        for part in [&self.translate, &self.rotate, &self.scale] {
            match part {
                Some(f) => function(&mut out, f),
                None => out.push(0.0),
            }
        }
        match &self.list {
            Some(list) => {
                out.push(list.len() as f64);
                for f in list {
                    function(&mut out, f);
                }
            }
            None => out.push(-1.0),
        }
        out.extend([self.origin.0.points, self.origin.0.fraction, self.origin.1.points, self.origin.1.fraction]);
        if let Some(offset) = &self.offset {
            offset.encode(&mut out);
        }
        out
    }

    /// From `encode`'s numbers; None unless they read whole so.
    pub fn decode(values: &[f64]) -> Option<TransformSource> {
        let mut r = Numbers { values, at: 0 };
        let origin_z = if values.first() == Some(&14.0) { r.take(2)?[1] } else { 0.0 };
        let (translate, rotate, scale) = (r.function()?, r.function()?, r.function()?);
        let count = r.take(1)?[0];
        let list = if count < 0.0 {
            None
        } else {
            let count = count as usize;
            if count > values.len() {
                return None;
            }
            let mut list = Vec::with_capacity(count);
            for _ in 0..count {
                list.push(r.function()??);
            }
            Some(list)
        };
        let o = r.take(4)?;
        let origin = (Length { points: o[0], fraction: o[1] }, Length { points: o[2], fraction: o[3] });
        let offset = if r.at == values.len() { None } else { Some(Box::new(Offset::decode(&mut |n| r.take(n))?)) };
        (r.at == values.len()).then_some(TransformSource { translate, rotate, scale, offset, list, origin, origin_z })
    }
}

/// `encode`'s numbers as they are read.
struct Numbers<'a> {
    values: &'a [f64],
    at: usize,
}

impl<'a> Numbers<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [f64]> {
        let s = self.values.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(s)
    }

    /// A function, or None for kind 0; None outside (an unknown kind, too few numbers).
    fn function(&mut self) -> Option<Option<Primitive>> {
        let length = |v: &[f64], i: usize| Length { points: v[i], fraction: v[i + 1] };
        let matrix = |v: &[f64]| CssTransform { a: v[0], b: v[1], c: v[2], d: v[3], e: v[4], f: v[5], ew: v[6], fw: v[7], eh: v[8], fh: v[9] };
        let kind = self.take(1)?[0];
        if kind.fract() != 0.0 {
            return None;
        }
        Some(Some(match kind as i64 {
            0 => return Some(None),
            1 => {
                let v = self.take(4)?;
                Primitive::Translate(length(v, 0), length(v, 2), 0.0)
            }
            2 => {
                let v = self.take(2)?;
                Primitive::Scale(v[0], v[1], 1.0)
            }
            3 => {
                let v = self.take(4)?;
                Primitive::Rotate([v[0], v[1], v[2]], v[3])
            }
            4 => Primitive::SkewX(self.take(1)?[0]),
            5 => Primitive::SkewY(self.take(1)?[0]),
            6 => {
                let v = self.take(2)?;
                Primitive::Skew(v[0], v[1])
            }
            7 => Primitive::Matrix(matrix(self.take(10)?)),
            8 => Primitive::Matrix3d(Box::new(Spatial::from(&matrix(self.take(10)?)))),
            9 => Primitive::Perspective(None),
            10 => {
                let v = self.take(5)?;
                Primitive::Translate(length(v, 0), length(v, 2), v[4])
            }
            11 => {
                let v = self.take(3)?;
                Primitive::Scale(v[0], v[1], v[2])
            }
            12 => Primitive::Matrix3d(Box::new(Spatial::of_numbers(self.take(Spatial::NUMBERS)?)?)),
            13 => Primitive::Perspective(Some(self.take(1)?[0]).filter(|d| *d >= 0.0)),
            _ => return None,
        }))
    }
}

/// `m` about an origin, translate(origin) · m · translate(−origin); the identity as it is.
fn about(m: CssTransform, (ox, oy): (Length, Length)) -> CssTransform {
    if m.is_identity() {
        return m;
    }
    translate(ox, oy).then(&m).then(&translate(ox.negate(), oy.negate()))
}

/// `transform-origin`'s z, a length, 0 by default.
pub fn origin_z(value: Option<&str>, length: &dyn Fn(&str) -> Option<Length>) -> f64 {
    value.and_then(|v| split(v).get(2).and_then(|z| length(z)).and_then(deep)).unwrap_or(0.0)
}

/// `transform-origin`: keywords, lengths or percentages, x then y, then a z that is a length (`origin_z`); 50% 50% by
/// default.
pub fn transform_origin(value: Option<&str>, length: &dyn Fn(&str) -> Option<Length>) -> Option<(Length, Length)> {
    let half = Length { points: 0.0, fraction: 0.5 };
    let Some(value) = value.filter(|v| !matches!(*v, "" | "initial" | "unset")) else {
        return Some((half, half));
    };
    let parts = split(value);
    if parts.is_empty() || parts.len() > 3 || parts.get(2).is_some_and(|z| length(z).and_then(deep).is_none()) {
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

/// A length as CSS writes it (`12px`, `50%`, `calc(12px + 50%)`): `compiled_length` reads it back.
pub fn length_text(l: Length) -> String {
    let format = crate::values::format;
    match (l.points, l.fraction) {
        (p, 0.0) => format!("{}px", format(p)),
        (0.0, f) => format!("{}%", format(f * 100.0)),
        (p, f) => format!("calc({}px + {}%)", format(p), format(f * 100.0)),
    }
}

/// A map as `getComputedStyle` writes it: `matrix()`, or `matrix3d()` where it leaves its plane.
pub(crate) fn matrix_text(m: [[f64; 4]; 4]) -> String {
    use crate::motion::css_number;
    if (Spatial { m, ..FLAT }).is_flat() {
        format!("matrix({})", [m[0][0], m[1][0], m[0][1], m[1][1], m[0][3], m[1][3]].map(css_number).join(", "))
    } else {
        format!("matrix3d({})", (0..16).map(|i| css_number(m[i % 4][i / 4])).collect::<Vec<_>>().join(", "))
    }
}

/// The computed value of a property a transformation's parts say, its percentages those of a box of this size; None for
/// another property, for a matrix whose percentages have no box, and for a path.
pub(crate) fn css_value(property: &str, source: &TransformSource, size: Option<[f64; 2]>) -> Option<String> {
    use crate::motion::css_number;
    let length = |l: Length| super::resolved::points_and_percent(l.points, l.fraction * 100.0);
    let used = |l: Length, of: f64| length(Length { points: l.points + l.fraction * of, fraction: 0.0 });
    Some(match property {
        "transform" | "-webkit-transform" => {
            let Some(list) = &source.list else { return Some("none".into()) };
            if size.is_none() && list.iter().any(|f| matches!(f, Primitive::Translate(x, y, _) if x.fraction != 0.0 || y.fraction != 0.0)) {
                return None;
            }
            let mut factors = Factors::default();
            list.iter().for_each(|f| factors.push(f.spatial()));
            let [width, height] = size.unwrap_or_default();
            matrix_text(factors.at(width, height))
        }
        "transform-origin" => {
            let (x, y) = source.origin;
            let deep = if source.origin_z == 0.0 { String::new() } else { format!(" {}px", css_number(source.origin_z)) };
            match size {
                Some([width, height]) => format!("{} {}{deep}", used(x, width), used(y, height)),
                None => format!("{} {}{deep}", length(x), length(y)),
            }
        }
        "translate" => match &source.translate {
            Some(Primitive::Translate(x, y, z)) => {
                let mut text = length(*x);
                if *y != Length::ZERO || *z != 0.0 {
                    text = format!("{text} {}", length(*y));
                }
                if *z == 0.0 { text } else { format!("{text} {}px", css_number(*z)) }
            }
            _ => "none".into(),
        },
        "rotate" => match &source.rotate {
            Some(Primitive::Rotate(axis, angle)) => {
                let angle = format!("{}deg", css_number(angle.to_degrees()));
                match axis {
                    [0.0, 0.0, 1.0] => angle,
                    [1.0, 0.0, 0.0] => format!("x {angle}"),
                    [0.0, 1.0, 0.0] => format!("y {angle}"),
                    axis => format!("{} {angle}", axis.map(css_number).join(" ")),
                }
            }
            _ => "none".into(),
        },
        "scale" => match &source.scale {
            Some(Primitive::Scale(x, y, z)) => {
                let mut text = css_number(*x);
                if x != y || *z != 1.0 {
                    text = format!("{text} {}", css_number(*y));
                }
                if *z == 1.0 { text } else { format!("{text} {}", css_number(*z)) }
            }
            _ => "none".into(),
        },
        "offset-distance" => length(source.offset.as_ref()?.distance),
        "offset-rotate" => match source.offset.as_ref()?.rotate {
            (true, 0.0) => "auto".into(),
            (true, angle) => format!("auto {}deg", css_number(angle.to_degrees())),
            (false, angle) => format!("{}deg", css_number(angle.to_degrees())),
        },
        "offset-anchor" => match source.offset.as_ref()?.anchor {
            Some((x, y)) => format!("{} {}", length(x), length(y)),
            None => "auto".into(),
        },
        _ => return None,
    })
}

/// Functions as CSS writes them, their lengths in px and percentages and their angles in degrees; `none` without any.
pub fn text(list: &[Primitive]) -> String {
    if list.is_empty() {
        return "none".into();
    }
    let n = |v: f64| crate::values::format(v);
    let degrees = |v: f64| format!("{}deg", crate::values::format(v.to_degrees()));
    let one = |f: &Primitive| match f {
        Primitive::Translate(x, y, 0.0) => format!("translate({}, {})", length_text(*x), length_text(*y)),
        Primitive::Translate(x, y, z) => format!("translate3d({}, {}, {}px)", length_text(*x), length_text(*y), n(*z)),
        Primitive::Scale(x, y, 1.0) => format!("scale({}, {})", n(*x), n(*y)),
        Primitive::Scale(x, y, z) => format!("scale3d({}, {}, {})", n(*x), n(*y), n(*z)),
        Primitive::Rotate([0.0, 0.0, 1.0], t) => format!("rotate({})", degrees(*t)),
        Primitive::Rotate([x, y, z], t) => format!("rotate3d({}, {}, {}, {})", n(*x), n(*y), n(*z), degrees(*t)),
        Primitive::SkewX(x) => format!("skewX({})", degrees(*x)),
        Primitive::SkewY(y) => format!("skewY({})", degrees(*y)),
        Primitive::Skew(x, y) => format!("skew({}, {})", degrees(*x), degrees(*y)),
        // (A matrix that is of two lists blended may move by a part of the box.)
        Primitive::Matrix(m) => {
            let turned = format!("matrix({}, {}, {}, {}, 0, 0)", n(m.a), n(m.b), n(m.c), n(m.d));
            let (x, y) = (Length { points: m.e, fraction: m.ew }, Length { points: m.f, fraction: m.fh });
            if (x, y) == (Length::ZERO, Length::ZERO) { turned } else { format!("translate({}, {}) {turned}", length_text(x), length_text(y)) }
        }
        Primitive::Matrix3d(m) => {
            let columns: Vec<String> = (0..16).map(|i| n(m.m[i % 4][i / 4])).collect();
            format!("matrix3d({})", columns.join(", "))
        }
        Primitive::Perspective(d) => format!("perspective({})", d.map_or("none".into(), |d| format!("{}px", n(d)))),
    };
    list.iter().map(one).collect::<Vec<_>>().join(" ")
}

fn arguments(inside: &str) -> Vec<&str> {
    // (A comma inside a min(), a max() or a clamp() is not one between two arguments.)
    crate::motion::top_level(inside, ',')
}

fn split(value: &str) -> Vec<&str> {
    // (A function's own spaces are not between two values: `calc(100% - 20px) 5px`.)
    crate::values::length_parts(value)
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
    fn a_matrix_s_translation_is_zoomed_with_the_lengths() {
        assert_eq!(zoomed("translate(2px) MATRIX(1, 0, 0, 1, 10, -5) rotate(1deg)", 2.0), "translate(2px) MATRIX(1, 0, 0, 1, 20, -10) rotate(1deg)");
        assert_eq!(
            zoomed("matrix3d(1,0,0,0, 0,1,0,0, 0,0,1,0, 3,4,5,1)", 2.0),
            "matrix3d(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 6, 8, 10, 1)"
        );
        assert_eq!(zoomed("matrix(1, 0, 0, 1, 10, 5)", 1.0), "matrix(1, 0, 0, 1, 10, 5)");
    }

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

    #[test]
    fn a_sum_of_pixels_and_a_percentage_keeps_both() {
        let t = of(Some("translate(calc(-50% + 320px), calc(10px - 25%))"), None, None, None, None, &compiled_length).unwrap();
        assert_eq!((t.e, t.ew, t.f, t.fh), (320.0, -0.5, 10.0, -0.25));
        let t = of(None, Some("calc(100% - 20px) 5px"), None, None, None, &compiled_length).unwrap();
        assert_eq!((t.e, t.ew, t.f, t.fh), (-20.0, 1.0, 5.0, 0.0));
        let t = of(Some("scale(2)"), None, None, None, Some("calc(50% + 10px) calc(100% - 4px)"), &compiled_length).unwrap();
        assert_eq!((t.e, t.ew, t.f, t.fh), (-10.0, -0.5, 4.0, -1.0));
        // What the matrix cannot hold, and what is no length.
        assert_eq!(compiled_length("min(50%, 320px)"), None);
        assert_eq!(compiled_length("calc(2 * 3)"), None);
    }

    #[test]
    fn a_function_inside_an_argument_keeps_its_parentheses_and_commas() {
        // The lengths handed over whole: a calc()'s parenthesis is not the function's end, a min()'s comma no argument's.
        let seen = std::cell::RefCell::new(Vec::new());
        let length = |v: &str| {
            seen.borrow_mut().push(v.to_string());
            compiled_length("3px")
        };
        let read = primitives("translate(calc(-50% + 25vw)) translate(min(1px, 2px), calc((1px + 2px) * 2)) scale(2)", &length).unwrap();
        assert_eq!(read.len(), 3, "{read:?}");
        assert_eq!(read[2], Primitive::Scale(2.0, 2.0, 1.0));
        for whole in ["calc(-50% + 25vw)", "min(1px, 2px)", "calc((1px + 2px) * 2)"] {
            assert!(seen.borrow().iter().any(|v| v == whole), "{whole}: {:?}", seen.borrow());
        }
        assert!(primitives("translate(calc(1px)", &length).is_none(), "a parenthesis left open");
    }

    fn list(value: &str) -> Vec<Primitive> {
        primitives(value, &compiled_length).unwrap()
    }

    fn near(a: &CssTransform, b: &CssTransform) -> bool {
        let (x, y) = ([a.a, a.b, a.c, a.d, a.e, a.f, a.ew, a.fw, a.eh, a.fh], [b.a, b.b, b.c, b.d, b.e, b.f, b.ew, b.fw, b.eh, b.fh]);
        x.iter().zip(y).all(|(p, q)| (p - q).abs() < 1e-9)
    }

    /// Numbers past what a double holds are told as large ones, never as an infinity.
    #[test]
    fn a_transformation_without_end_is_told_with_one() {
        for far in ["scale(1e200) scale(1e200)", "scale(1e200) scale(-1e200) translate(1px)", "translate(1e300px) scale(0) scale(1e200) scale(1e200)"] {
            let m = TransformSource::of(Some(far), None, None, None, None, &compiled_length).unwrap().matrix().unwrap();
            assert!([m.a, m.b, m.c, m.d, m.e, m.f, m.ew, m.fw, m.eh, m.fh].iter().all(|n| n.abs() <= 1e30), "{far}: {m:?}");
        }
        // What follows such a one leaves it large.
        let m = TransformSource::of(Some("scale(1e200) scale(1e200) translate(1px)"), None, None, None, None, &compiled_length).unwrap().matrix().unwrap();
        assert_eq!((m.a, m.b, m.d), (1e30, 0.0, 1e30));
    }

    #[test]
    fn lists_blend_as_blink_blends_them() {
        let at = |from: &str, to: &str, p: f64| blend_lists(&list(from), &list(to), p);
        let f = |value: &str| functions(value, &compiled_length).unwrap();
        // None's identity functions: a full turn turns.
        assert!(near(&blend_lists(&[], &list("rotate(360deg)"), 0.25), &f("rotate(90deg)")));
        // Matched to the shorter's end, padded with identities.
        assert!(near(&at("translate(10px)", "translate(30px) scale(3)", 0.5), &f("translate(20px) scale(2)")));
        // skewX and skew are two primitives: from there on, the matrices by decomposition (a skew of 0.5 halfway).
        let rest = at("skewX(0deg)", "skew(45deg)", 0.5);
        assert!(near(&rest, &linear(1.0, 0.0, 0.5, 1.0)), "{rest:?}");
        // A rest that does not decompose (singular): the whole list switches halfway.
        assert!(near(&at("translate(10px) scale(0)", "translate(30px) rotate(90deg)", 0.4), &f("translate(10px) scale(0)")));
        assert!(near(&at("translate(10px) scale(0)", "translate(30px) rotate(90deg)", 0.6), &f("translate(30px) rotate(90deg)")));
        // Unless it depends on the box's size: then only the rest switches, the matched translate still moving.
        let sized = at("translate(10px) scale(0) translate(10%)", "translate(30px) rotate(90deg)", 0.4);
        assert!(near(&sized, &f("translate(18px) scale(0) translate(10%)")), "{sized:?}");
        // Two rotations about different axes slerp: rotateX(90deg) to rotateY(90deg) halfway is the normalised sum of
        // their quaternions, (s, s, 0, 2c)/√3 with s = c = √½, a turn of 2 acos(√(2/3)) about (1, 1, 0).
        let x_to_y = at("rotateX(90deg)", "rotateY(90deg)", 0.5);
        let slerped = rotation([1.0, 1.0, 0.0], 2.0 * (2.0f64 / 3.0).sqrt().acos()).flattened();
        assert!(near(&x_to_y, &slerped), "{x_to_y:?} {slerped:?}");
        // About one axis the angles mix, a turn and more on the way: rotateZ(30deg) to rotate(390deg) halfway.
        assert!(near(&at("rotateZ(30deg)", "rotate(390deg)", 0.25), &f("rotate(120deg)")));
    }

    #[test]
    fn a_source_reads_back_as_written() {
        let s = TransformSource::of(Some("translate(10px, 50%) skewX(10deg) matrix(1, 2, 3, 4, 5, 6) perspective(100px)"), Some("5px 6px"), Some("x 30deg"), Some("2 3"), Some("left 20px"), &compiled_length).unwrap();
        assert_eq!(TransformSource::decode(&s.encode()), Some(s.clone()));
        assert!(near(&s.matrix().unwrap(), &of(Some("translate(10px, 50%) skewX(10deg) matrix(1, 2, 3, 4, 5, 6) perspective(100px)"), Some("5px 6px"), Some("x 30deg"), Some("2 3"), Some("left 20px"), &compiled_length).unwrap()));
        let none = TransformSource::of(None, None, None, None, None, &compiled_length).unwrap();
        assert_eq!(TransformSource::decode(&none.encode()), Some(none));
        assert_eq!(TransformSource::decode(&[0.0, 0.0, 0.0, -1.0, 0.0, 0.5, 0.0]), None);
        assert_eq!(TransformSource::decode(&[42.0]), None);
        let deep = "translate3d(10px, 50%, 4px) scale3d(1, 2, 3) matrix3d(1, 0, 0, 0.01, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 5, 1) perspective(80px)";
        let s = TransformSource::of(Some(deep), Some("1px 2px 3px"), None, Some("1 1 2"), Some("left top 7px"), &compiled_length).unwrap();
        assert_eq!((s.origin_z, s.is_flat()), (7.0, false));
        assert_eq!(TransformSource::decode(&s.encode()), Some(s));
    }

    fn source(transform: &str, origin: Option<&str>) -> TransformSource {
        TransformSource::of(Some(transform), None, None, None, origin, &compiled_length).unwrap()
    }

    /// The point (x, y) of a box `w` by `h`, as its whole map draws it.
    fn drawn(s: &TransformSource, (w, h): (f64, f64), (x, y): (f64, f64)) -> (f64, f64) {
        let m = s.factors().unwrap().at(w, h);
        let row = |r: usize| m[r][0] * x + m[r][1] * y + m[r][3];
        (row(0) / row(3), row(1) / row(3))
    }

    #[test]
    fn functions_give_one_another_depth() {
        // Two quarter turns about x: a half turn, the box whole, upside down (WPT transform3d-preserve3d-014's sum).
        let half = source("rotateX(90deg) rotateX(90deg)", None).matrix().unwrap();
        assert!(near(&half, &of(Some("scaleY(-1)"), None, None, None, None, &compiled_length).unwrap()), "{half:?}");
        // A move towards the eye before a turn is a move along the page (WPT transform3d-translatez-001: 10 px at 45°).
        let up = source("rotateX(45deg) translateZ(10px)", None).matrix().unwrap();
        assert!((up.f + 10.0 * std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9 && up.a == 1.0, "{up:?}");
        // What keeps a box in its plane needs nothing more.
        for flat in ["translateZ(0)", "translate3d(10px, 50%, 0)", "scale3d(2, 2, 1)", "rotate3d(0, 0, 1, 30deg)", "rotateX(0deg)", "rotateY(-1turn)", "perspective(none)", "matrix3d(1, 2, 0, 0, 3, 4, 0, 0, 0, 0, 1, 0, 5, 6, 0, 1)"] {
            assert_eq!(source(flat, None).factors(), None, "{flat}");
        }
        // Past what the core is told: as flat, and with no infinity.
        for far in ["scaleZ(1e200) scaleZ(1e200)", "translateZ(1e200px)", &"translateX(1%) perspective(9px) ".repeat(129), "scale3d(1e200, 1e200, 1e200) scale3d(1e200, 1e200, 1e200) translate(0)"] {
            let source = source(far.trim(), None);
            assert!(!source.is_flat() && source.factors().is_none(), "{far}");
            let m = source.matrix().unwrap();
            assert!([m.a, m.b, m.c, m.d, m.e, m.f, m.ew, m.fw, m.eh, m.fh].iter().all(|n| n.is_finite()), "{far}: {m:?}");
        }
        assert!(source("translateX(1%) perspective(9px) ".repeat(100).trim(), None).factors().is_some());
    }

    #[test]
    fn a_perspective_draws_what_is_nearer_larger() {
        // WPT transform3d-perspective-001: 100 by 100, perspective(100px) rotateX(...) about its centre.
        let s = source("perspective(100px) translateZ(50px)", None);
        assert_eq!((drawn(&s, (100.0, 100.0), (0.0, 0.0)), drawn(&s, (100.0, 100.0), (100.0, 50.0))), ((-50.0, -50.0), (150.0, 50.0)));
        // Under a pixel, a pixel (WPT perspective-zero): half a pixel nearer than the eye draws it twice as large.
        let s = source("perspective(0) translateZ(0.5px)", Some("left top"));
        assert_eq!(drawn(&s, (50.0, 50.0), (50.0, 50.0)), (100.0, 100.0));
        // A percentage on either side of it.
        let s = source("translateX(50%) perspective(100px) translate3d(50%, 0, 50px)", Some("left top"));
        assert_eq!(drawn(&s, (100.0, 100.0), (0.0, 0.0)), (150.0, 0.0));
        // Its eye goes back to none as its inverse goes to 0.
        let at = blend_list(&list("perspective(100px)"), &[], 0.5);
        assert_eq!(at, [Primitive::Perspective(Some(200.0))]);
    }

    #[test]
    fn a_turn_out_of_the_page_goes_through_its_middle() {
        // matrix3d to matrix3d by decomposition: from none to a quarter turn about y, 45° halfway.
        let halfway = blend_list(&list("matrix3d(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1)"), &list("matrix3d(0, 0, -1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1)"), 0.5);
        let [Primitive::Matrix3d(m)] = &halfway[..] else { panic!("{halfway:?}") };
        let turn = rotation([0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_4);
        assert!(m.m.iter().flatten().zip(turn.m.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-9), "{m:?}");
    }
}
