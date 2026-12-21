//! Paint servers: `linearGradient` and `radialGradient` (SVG 2 §14.2-14.3, as Chromium draws them): their geometry in the
//! bounding box of the element they paint (`objectBoundingBox`, the default: numbers and percentages alike fractions of
//! it) or in its user space (`userSpaceOnUse`: lengths, percentages of the viewport), `gradientTransform`, `spreadMethod`
//! (pad, reflect, repeat), attributes and stops inherited along `href` (a gradient with no stop of its own takes its
//! template's), `stop-color` and `stop-opacity` from attributes, style rules and `style`, `currentColor`. Colours are
//! interpolated straight, not premultiplied (Blink builds SVG gradients with ColorInterpolation::kUnpremultiplied, CSS
//! ones premultiplied), sampled at each pixel's centre; a linear gradient's t gets Skia's 1e-5. A radial gradient is
//! Skia's two-point conical one, its focal circle (fx, fy, fr) not clamped into the end circle (SVG 2).
//!
//! What paints as a solid colour or not at all, as Chromium: no stop paints nothing, one stop its colour; a linear
//! gradient whose ends meet, or a radial one of radius 0, its last stop's colour; objectBoundingBox on an element whose box
//! has no width or no height (a horizontal line) paints nothing.

use super::*;

/// How the gradient continues past its ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Spread {
    Pad,
    Reflect,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Linear { x1: f64, y1: f64, x2: f64, y2: f64 },
    Radial { cx: f64, cy: f64, r: f64, fx: f64, fy: f64, fr: f64 },
    /// Around a point, clockwise from `from` degrees (0 up): a CSS `conic-gradient` the compiler wrote as a gradient
    /// (`data-lily-conic`: a box in a foreignObject, which is how an angular gradient gets into an SVG).
    Conic { cx: f64, cy: f64, from: f64 },
}

/// A colour stop: its offset (0..1, never decreasing along the list) and its straight colour (r, g, b in 0..255, alpha
/// in 0..1, stop-opacity applied).
type Stop = (f64, [f64; 4]);

/// A gradient resolved along its `href` chain: its geometry in its own units (fractions of the box for
/// objectBoundingBox, user units otherwise).
#[derive(Debug, Clone)]
pub(crate) struct Gradient {
    pub kind: Kind,
    pub bbox_units: bool,
    pub transform: M,
    pub spread: Spread,
    pub stops: Vec<Stop>,
    /// A CSS gradient's (`data-lily-css`): its colours mixed premultiplied.
    pub css: bool,
}

/// What a `url(#id)` naming a gradient paints with.
pub(crate) enum Resolved {
    None,
    Solid(u32),
    Gradient(Gradient),
}

/// A 2D affine map in double precision, row vectors as `M`: x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct D6 {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl D6 {
    pub fn from(m: &M) -> D6 {
        D6 { a: m.m11 as f64, b: m.m12 as f64, c: m.m21 as f64, d: m.m22 as f64, e: m.m31 as f64, f: m.m32 as f64 }
    }
    /// `self` first, then `o`.
    pub fn then(&self, o: &D6) -> D6 {
        D6 {
            a: self.a * o.a + self.b * o.c,
            b: self.a * o.b + self.b * o.d,
            c: self.c * o.a + self.d * o.c,
            d: self.c * o.b + self.d * o.d,
            e: self.e * o.a + self.f * o.c + o.e,
            f: self.e * o.b + self.f * o.d + o.f,
        }
    }
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
    pub fn inverse(&self) -> Option<D6> {
        let det = self.a * self.d - self.b * self.c;
        if !det.is_finite() || det.abs() < 1e-14 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(D6 { a, b, c, d, e: -(self.e * a + self.f * c), f: -(self.e * b + self.f * d) })
    }
}

fn is_gradient(e: &Element) -> bool {
    matches!(e.name.as_str(), "linearGradient" | "radialGradient")
}

/// The gradient and its templates along `href` (or `xlink:href`), without loops.
fn chain<'a>(first: &'a Element, ids: &HashMap<&str, &'a Element>) -> Vec<&'a Element> {
    let mut chain: Vec<&Element> = vec![first];
    while chain.len() < 16 {
        let last = chain[chain.len() - 1];
        let Some(href) = last.attr("href").or_else(|| last.attr("xlink:href")).map(str::trim) else { break };
        let Some(&next) = href.strip_prefix('#').and_then(|h| ids.get(h)) else { break };
        if !is_gradient(next) || chain.iter().any(|g| std::ptr::eq(*g, next)) {
            break;
        }
        chain.push(next);
    }
    chain
}

/// An attribute of the gradient, or of the first template along its chain that has it.
fn inherited<'a>(chain: &[&'a Element], name: &str) -> Option<&'a str> {
    chain.iter().find_map(|g| g.attr(name))
}

/// Which viewport dimension a user-space percentage is of.
#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
    Diagonal,
}

/// A gradient coordinate: with objectBoundingBox a number or a percentage, both a fraction of the box; in user space a
/// length, or a percentage of the viewport. `default` is a fraction (of the viewport in user space).
fn coordinate(text: Option<&str>, default: f64, bbox_units: bool, axis: Axis, viewport: V2) -> f64 {
    let (vw, vh) = (viewport.x as f64, viewport.y as f64);
    let of = match axis {
        Axis::X => vw,
        Axis::Y => vh,
        Axis::Diagonal => ((vw * vw + vh * vh) / 2.0).sqrt(),
    };
    let text = text.map(str::trim);
    if bbox_units {
        return text.and_then(|t| number(Some(t.strip_suffix("px").unwrap_or(t)))).unwrap_or(default);
    }
    match text {
        Some(t) if t.ends_with('%') => number(Some(t)).map_or(default * of, |f| f * of),
        Some(t) => length(Some(t)).unwrap_or(default * of),
        None => default * of,
    }
}

/// The gradient `first` (a linearGradient or radialGradient element), read for an element whose colour is
/// `current_color` drawn in a viewport of `viewport` user units.
pub(crate) fn resolve(first: &Element, ids: &HashMap<&str, &Element>, rules: &[Rule], current_color: &str, viewport: V2) -> Resolved {
    let chain = chain(first, ids);
    let Some(owner) = chain.iter().find(|g| g.children.iter().any(|c| c.name == "stop")) else { return Resolved::None };
    // (A CSS gradient's stops may lie past its ends: Figma writes its angular ones from -12deg to 372deg.)
    let css = first.attr("data-lily-css").is_some();
    let mut stops: Vec<Stop> = Vec::new();
    let mut packed = 0u32;
    for stop in owner.children.iter().filter(|c| c.name == "stop") {
        let p = properties(stop, rules);
        let offset = number(stop.attr("offset")).unwrap_or(0.0);
        let offset = if css { offset } else { offset.clamp(0.0, 1.0) };
        let offset = stops.last().map_or(offset, |l| offset.max(l.0));
        let own = get(&p, "color").filter(|c| !c.eq_ignore_ascii_case("inherit") && !c.eq_ignore_ascii_case("currentcolor"));
        let text = get(&p, "stop-color").unwrap_or("black").trim();
        let text = if text.eq_ignore_ascii_case("currentcolor") { own.unwrap_or(current_color) } else { text };
        let rgba = color::parse_color(&text.trim().to_lowercase()).unwrap_or(0x0000_00FF);
        let opacity = number(get(&p, "stop-opacity")).unwrap_or(1.0).clamp(0.0, 1.0);
        packed = (rgba & 0xFFFF_FF00) | round_even((rgba & 0xFF) as f64 * opacity) as u32;
        let channel = |shift: u32| ((rgba >> shift) & 0xFF) as f64;
        stops.push((offset, [channel(24), channel(16), channel(8), channel(0) / 255.0 * opacity]));
    }
    if stops.len() == 1 {
        return Resolved::Solid(packed);
    }
    let bbox_units = inherited(&chain, "gradientUnits").map(str::trim) != Some("userSpaceOnUse");
    let transform = inherited(&chain, "gradientTransform").map(parse_transform).unwrap_or(IDENTITY);
    let spread = match inherited(&chain, "spreadMethod").map(str::trim) {
        Some("reflect") => Spread::Reflect,
        Some("repeat") => Spread::Repeat,
        _ => Spread::Pad,
    };
    let at = |name: &str, default: f64, axis: Axis| coordinate(inherited(&chain, name), default, bbox_units, axis, viewport);
    let kind = if let Some(from) = first.attr("data-lily-conic").and_then(|from| number(Some(from))) {
        Kind::Conic { cx: at("x1", 0.5, Axis::X), cy: at("y1", 0.5, Axis::Y), from }
    } else if first.name == "linearGradient" {
        Kind::Linear { x1: at("x1", 0.0, Axis::X), y1: at("y1", 0.0, Axis::Y), x2: at("x2", 1.0, Axis::X), y2: at("y2", 0.0, Axis::Y) }
    } else {
        let (cx, cy) = (at("cx", 0.5, Axis::X), at("cy", 0.5, Axis::Y));
        let fx = if inherited(&chain, "fx").is_some() { at("fx", 0.5, Axis::X) } else { cx };
        let fy = if inherited(&chain, "fy").is_some() { at("fy", 0.5, Axis::Y) } else { cy };
        Kind::Radial { cx, cy, r: at("r", 0.5, Axis::Diagonal), fx, fy, fr: at("fr", 0.0, Axis::Diagonal) }
    };
    Resolved::Gradient(Gradient { kind, bbox_units, transform, spread, stops, css })
}

/// A gradient placed on the canvas: the colour of each pixel.
pub(crate) struct Shader {
    kind: Kind,
    spread: Spread,
    stops: Vec<Stop>,
    css: bool,
    /// From the canvas's pixels to the gradient's space.
    inverse: D6,
}

impl Gradient {
    /// The gradient painting an element whose box (in its user space) is `bbox`, drawn in `local`; None when it paints
    /// nothing there (objectBoundingBox on an empty box, a transform with no inverse).
    pub fn shader(self, bbox: Option<[f32; 4]>, local: &M) -> Option<Shader> {
        let mut total = D6::from(&self.transform);
        if self.bbox_units {
            let b = bbox?;
            let (w, h) = ((b[2] - b[0]) as f64, (b[3] - b[1]) as f64);
            if !(w > 0.0 && h > 0.0) {
                return None;
            }
            total = total.then(&D6 { a: w, b: 0.0, c: 0.0, d: h, e: b[0] as f64, f: b[1] as f64 });
        }
        let inverse = total.then(&D6::from(local)).inverse()?;
        Some(Shader { kind: self.kind, spread: self.spread, stops: self.stops, css: self.css, inverse })
    }
}

impl Shader {
    /// The colour at the centre of pixel (x, y): straight r, g, b in 0..255, alpha in 0..1.
    pub fn at(&self, x: usize, y: usize) -> [f64; 4] {
        let (px, py) = self.inverse.apply(x as f64 + 0.5, y as f64 + 0.5);
        let last = self.stops[self.stops.len() - 1].1;
        let t = match self.kind {
            Kind::Linear { x1, y1, x2, y2 } => {
                let (dx, dy) = (x2 - x1, y2 - y1);
                let length2 = dx * dx + dy * dy;
                if length2 <= 0.0 || length2.is_nan() {
                    return last;
                }
                ((px - x1) * dx + (py - y1) * dy) / length2 + 1e-5
            }
            Kind::Radial { cx, cy, r, fx, fy, fr } => {
                if r <= 0.0 || r.is_nan() {
                    return last;
                }
                match conical(px, py, fx, fy, fr, cx, cy, r) {
                    Some(t) => t,
                    None => return [0.0; 4],
                }
            }
            Kind::Conic { cx, cy, from } => ((px - cx).atan2(cy - py).to_degrees() - from).rem_euclid(360.0) / 360.0,
        };
        color_at(&self.stops, self.spread, t, self.css)
    }
}

/// Skia's two-point conical gradient: the largest t for which the point is on the circle centred at f + t·(c − f) of radius
/// fr + t·(r − fr), that radius not negative; None where no circle passes (outside the cone).
#[allow(clippy::too_many_arguments)]
fn conical(px: f64, py: f64, fx: f64, fy: f64, fr: f64, cx: f64, cy: f64, r: f64) -> Option<f64> {
    let (cdx, cdy, dr) = (cx - fx, cy - fy, r - fr);
    let (pdx, pdy) = (px - fx, py - fy);
    let a = cdx * cdx + cdy * cdy - dr * dr;
    let b = pdx * cdx + pdy * cdy + fr * dr;
    let c = pdx * pdx + pdy * pdy - fr * fr;
    if a.abs() < 1e-12 {
        if b.abs() < 1e-12 {
            return None;
        }
        let t = c / (2.0 * b);
        return (fr + t * dr >= 0.0).then_some(t);
    }
    let discriminant = b * b - a * c;
    if discriminant < 0.0 {
        return None;
    }
    let s = discriminant.sqrt();
    let (t1, t2) = ((b + s) / a, (b - s) / a);
    let (high, low) = if t1 > t2 { (t1, t2) } else { (t2, t1) };
    if fr + high * dr >= 0.0 {
        Some(high)
    } else if fr + low * dr >= 0.0 {
        Some(low)
    } else {
        None
    }
}

/// The colour at `t` along the stops, spread past 0 and 1; two stops' colours mixed premultiplied for a CSS gradient.
fn color_at(stops: &[Stop], spread: Spread, t: f64, css: bool) -> [f64; 4] {
    let t = match spread {
        Spread::Pad => t.clamp(0.0, 1.0),
        Spread::Repeat => t - t.floor(),
        Spread::Reflect => {
            let m = t.rem_euclid(2.0);
            if m > 1.0 { 2.0 - m } else { m }
        }
    };
    if t <= stops[0].0 {
        return stops[0].1;
    }
    let last = stops[stops.len() - 1];
    if t >= last.0 {
        return last.1;
    }
    for w in stops.windows(2) {
        let ((o0, c0), (o1, c1)) = (w[0], w[1]);
        if t < o1 {
            if o1 - o0 <= 1e-12 {
                return c1;
            }
            let k = (t - o0) / (o1 - o0);
            if css && c0[3] != c1[3] {
                let alpha = c0[3] + (c1[3] - c0[3]) * k;
                let mix = |i: usize| if alpha > 0.0 { (c0[i] * c0[3] * (1.0 - k) + c1[i] * c1[3] * k) / alpha } else { 0.0 };
                return [mix(0), mix(1), mix(2), alpha];
            }
            return [c0[0] + (c1[0] - c0[0]) * k, c0[1] + (c1[1] - c0[1]) * k, c0[2] + (c1[2] - c0[2]) * k, c0[3] + (c1[3] - c0[3]) * k];
        }
    }
    last.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreads() {
        let stops = vec![(0.0, [0.0, 0.0, 0.0, 1.0]), (1.0, [200.0, 0.0, 0.0, 1.0])];
        assert_eq!(color_at(&stops, Spread::Pad, 1.5, false)[0], 200.0);
        assert_eq!(color_at(&stops, Spread::Repeat, 1.25, false)[0], 50.0);
        assert_eq!(color_at(&stops, Spread::Reflect, 1.25, false)[0], 150.0);
        assert_eq!(color_at(&stops, Spread::Reflect, -0.25, false)[0], 50.0);
        // Red into nothing: a CSS gradient stays red, an SVG one goes through dark red (stop-color's black).
        let fading = vec![(0.0, [200.0, 0.0, 0.0, 1.0]), (1.0, [0.0, 0.0, 0.0, 0.0])];
        assert_eq!(color_at(&fading, Spread::Pad, 0.5, true), [200.0, 0.0, 0.0, 0.5]);
        assert_eq!(color_at(&fading, Spread::Pad, 0.5, false), [100.0, 0.0, 0.0, 0.5]);
    }

    #[test]
    fn a_centred_radial_gradient_is_distance_over_radius() {
        assert_eq!(conical(13.0, 4.0, 10.0, 0.0, 0.0, 10.0, 0.0, 10.0), Some(0.5));
        // A focal point inside the circle: 0 there, 1 on the circle.
        let t = conical(2.0, 0.0, 5.0, 0.0, 0.0, 0.0, 0.0, 10.0).unwrap();
        assert!((t - 0.2).abs() < 1e-12, "{t}");
        assert!((conical(-10.0, 0.0, 5.0, 0.0, 0.0, 0.0, 0.0, 10.0).unwrap() - 1.0).abs() < 1e-12);
    }
}
