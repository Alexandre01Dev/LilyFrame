//! Filters (Filter Effects 1), the primitives drop shadows and glows are made of: feGaussianBlur, feOffset, feFlood,
//! feColorMatrix (matrix, saturate, hueRotate, luminanceToAlpha), feBlend (normal, multiply, screen, darken, lighten),
//! feComposite (over, in, out, atop, xor, arithmetic), feMerge and feDropShadow; `in` and `in2` naming SourceGraphic,
//! SourceAlpha or an earlier `result`. The filter region (filterUnits, objectBoundingBox by default: -10 %, -10 %,
//! 120 %, 120 % of the box) bounds the output; lengths are in user space (primitiveUnits) and scaled to the canvas;
//! colours are processed in linearRGB unless `color-interpolation-filters: sRGB`. A primitive this does not know passes
//! its input on. Work is in premultiplied floats over the region's pixels; the blur is a true Gaussian (3 σ).

use super::*;

/// Premultiplied RGBA floats over the region (`w`×`h` pixels from the canvas's (`x0`, `y0`)).
#[derive(Clone)]
struct Image {
    px: Vec<[f32; 4]>,
}

/// The canvas region a filter works in, and its maps.
struct Region {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    /// The element's user space to the canvas (linear part, for offsets and blur radii).
    local: M,
    linear: bool,
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}

impl Region {
    fn blank(&self) -> Image {
        Image { px: vec![[0.0; 4]; self.w * self.h] }
    }

    /// A layer's pixels in the region, premultiplied, in the working colour space.
    fn read_layer(&self, layer: &Canvas) -> Image {
        let mut img = self.blank();
        for y in 0..self.h {
            for x in 0..self.w {
                let at = ((self.y0 + y) * layer.width + self.x0 + x) * 4;
                let p = &layer.rgba[at..at + 4];
                let a = p[3] as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                let mut c = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0];
                if self.linear {
                    c = c.map(srgb_to_linear);
                }
                img.px[y * self.w + x] = [c[0] * a, c[1] * a, c[2] * a, a];
            }
        }
        img
    }

    /// The result composited over the canvas at `opacity`, within `clip`.
    fn composite(&self, img: &Image, canvas: &mut Canvas, opacity: f64, clip: Option<&Mask>) {
        for y in 0..self.h {
            for x in 0..self.w {
                let p = img.px[y * self.w + x];
                let a = p[3].clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let (cx, cy) = (self.x0 + x, self.y0 + y);
                let mut c = [p[0] / p[3], p[1] / p[3], p[2] / p[3]].map(|v| v.clamp(0.0, 1.0));
                if self.linear {
                    c = c.map(linear_to_srgb);
                }
                // Eight bits, as the filter's output texture holds it.
                let a8 = (a * 255.0).round() / 255.0;
                let mut source = a8 as f64 * opacity;
                if let Some(m) = clip {
                    source *= m.at(cx, cy) as f64;
                }
                if source > 0.0 {
                    let at = (cy * canvas.width + cx) * 4;
                    blend(&mut canvas.rgba[at..at + 4], (c[0] * 255.0).round() as f64, (c[1] * 255.0).round() as f64, (c[2] * 255.0).round() as f64, source);
                }
            }
        }
    }

    /// A user-space vector on the canvas.
    fn vector(&self, dx: f64, dy: f64) -> (f32, f32) {
        let m = &self.local;
        (m.m11 * dx as f32 + m.m21 * dy as f32, m.m12 * dx as f32 + m.m22 * dy as f32)
    }

    /// User-space lengths along x and y on the canvas.
    fn scales(&self) -> (f32, f32) {
        let m = &self.local;
        ((m.m11 * m.m11 + m.m12 * m.m12).sqrt(), (m.m21 * m.m21 + m.m22 * m.m22).sqrt())
    }
}

fn offset(img: &Image, r: &Region, dx: f32, dy: f32) -> Image {
    let mut out = r.blank();
    let (w, h) = (r.w as i64, r.h as i64);
    let (ix, iy) = (dx.floor(), dy.floor());
    let (fx, fy) = (dx - ix, dy - iy);
    let get = |x: i64, y: i64| -> [f32; 4] { if x < 0 || y < 0 || x >= w || y >= h { [0.0; 4] } else { img.px[(y * w + x) as usize] } };
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x - ix as i64, y - iy as i64);
            let (a, b, c, d) = (get(sx, sy), get(sx - 1, sy), get(sx, sy - 1), get(sx - 1, sy - 1));
            let mut p = [0.0; 4];
            for k in 0..4 {
                p[k] = a[k] * (1.0 - fx) * (1.0 - fy) + b[k] * fx * (1.0 - fy) + c[k] * (1.0 - fx) * fy + d[k] * fx * fy;
            }
            out.px[(y * w + x) as usize] = p;
        }
    }
    out
}

/// The largest σ a blur takes, in pixels: Skia's (SkBlurImageFilter.cpp `kMaxSigma`, m158), a kernel of at most 1,000
/// pixels as WebKit's and Firefox's; a σ that is not finite blurs nothing along its axis. stdDeviation="1e12" asked
/// for a kernel of 3e12 taps (and 24 TB), 2e5 blocked 13 s on 64 by 64 pixels.
const MAX_SIGMA: f32 = 532.0;

/// A separable Gaussian of σ pixels along x and y (σ at most `MAX_SIGMA`); only the taps inside the region are summed,
/// in the kernel's order (those outside add nothing).
fn blur(img: &Image, r: &Region, sx: f32, sy: f32) -> Image {
    let kernel = |sigma: f32| -> Vec<f32> {
        let sigma = if sigma.is_finite() { sigma.min(MAX_SIGMA) } else { 0.0 };
        if sigma < 0.05 {
            return vec![1.0];
        }
        let radius = (sigma * 3.0).ceil() as i64;
        let mut k: Vec<f32> = (-radius..=radius).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
        let sum: f32 = k.iter().sum();
        k.iter_mut().for_each(|v| *v /= sum);
        k
    };
    let (w, h) = (r.w, r.h);
    let pass = |src: &[[f32; 4]], k: &[f32], horizontal: bool| -> Vec<[f32; 4]> {
        let radius = (k.len() / 2) as i64;
        let mut out = vec![[0.0f32; 4]; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f32; 4];
                // The taps that land in the region: o from -radius to radius, at x + o (or y + o) in [0, w) (or [0, h)).
                let at = if horizontal { x as i64 } else { y as i64 };
                let size = if horizontal { w as i64 } else { h as i64 };
                let first = (radius - at).max(0) as usize;
                let last = ((radius + size - at).min(k.len() as i64)).max(0) as usize;
                for (j, &kv) in k.iter().enumerate().take(last).skip(first) {
                    let o = j as i64 - radius;
                    let (xx, yy) = if horizontal { (x as i64 + o, y as i64) } else { (x as i64, y as i64 + o) };
                    if xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 {
                        continue;
                    }
                    let p = src[yy as usize * w + xx as usize];
                    for c in 0..4 {
                        acc[c] += p[c] * kv;
                    }
                }
                out[y * w + x] = acc;
            }
        }
        out
    };
    let horizontal = pass(&img.px, &kernel(sx), true);
    Image { px: pass(&horizontal, &kernel(sy), false) }
}

fn color_matrix(img: &Image, kind: &str, values: &[f64]) -> Image {
    let m: [f32; 20] = match kind {
        "saturate" => {
            let s = values.first().copied().unwrap_or(1.0) as f32;
            [
                0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0.0, 0.0,
                0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0.0, 0.0,
                0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
            ]
        }
        "hueRotate" => {
            let a = (values.first().copied().unwrap_or(0.0) as f32).to_radians();
            let (c, s) = (a.cos(), a.sin());
            [
                0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928, 0.0, 0.0,
                0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.140, 0.072 - c * 0.072 - s * 0.283, 0.0, 0.0,
                0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
            ]
        }
        "luminanceToAlpha" => [
            0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.2125, 0.7154, 0.0721, 0.0, 0.0,
        ],
        _ => {
            if values.len() != 20 {
                return img.clone();
            }
            std::array::from_fn(|i| values[i] as f32)
        }
    };
    let px = img
        .px
        .iter()
        .map(|p| {
            // On unpremultiplied colours.
            let c = if p[3] > 0.0 { [p[0] / p[3], p[1] / p[3], p[2] / p[3], p[3]] } else { [0.0; 4] };
            let o: [f32; 4] = std::array::from_fn(|r| (m[r * 5] * c[0] + m[r * 5 + 1] * c[1] + m[r * 5 + 2] * c[2] + m[r * 5 + 3] * c[3] + m[r * 5 + 4]).clamp(0.0, 1.0));
            [o[0] * o[3], o[1] * o[3], o[2] * o[3], o[3]]
        })
        .collect();
    Image { px }
}

/// `a` over-ish `b` by a blend mode (`a` the top, `in`; `b` the bottom, `in2`).
fn blend_images(a: &Image, b: &Image, mode: &str) -> Image {
    let px = a
        .px
        .iter()
        .zip(&b.px)
        .map(|(s, d)| {
            let (sa, da) = (s[3], d[3]);
            let mut o = [0.0f32; 4];
            for c in 0..3 {
                let (cs, cd) = (s[c], d[c]);
                o[c] = match mode {
                    "multiply" => cs * (1.0 - da) + cd * (1.0 - sa) + cs * cd,
                    "screen" => cs + cd - cs * cd,
                    "darken" => (cs * da).min(cd * sa) + cs * (1.0 - da) + cd * (1.0 - sa),
                    "lighten" => (cs * da).max(cd * sa) + cs * (1.0 - da) + cd * (1.0 - sa),
                    _ => cs + cd * (1.0 - sa),
                };
            }
            o[3] = sa + da * (1.0 - sa);
            o
        })
        .collect();
    Image { px }
}

fn composite(a: &Image, b: &Image, operator: &str, k: [f32; 4]) -> Image {
    let px = a
        .px
        .iter()
        .zip(&b.px)
        .map(|(s, d)| {
            let (sa, da) = (s[3], d[3]);
            let (fa, fb) = match operator {
                "in" => (da, 0.0),
                "out" => (1.0 - da, 0.0),
                "atop" => (da, 1.0 - sa),
                "xor" => (1.0 - da, 1.0 - sa),
                "arithmetic" => {
                    return std::array::from_fn(|c| (k[0] * s[c] * d[c] + k[1] * s[c] + k[2] * d[c] + k[3]).clamp(0.0, 1.0));
                }
                _ => (1.0, 1.0 - sa),
            };
            std::array::from_fn(|c| s[c] * fa + d[c] * fb)
        })
        .collect::<Vec<[f32; 4]>>();
    // Arithmetic results are premultiplied colours whose channels may exceed alpha: kept within it.
    Image { px: px.into_iter().map(|p| [p[0].min(p[3]), p[1].min(p[3]), p[2].min(p[3]), p[3]]).collect() }
}

/// A filter's region (its x, y, width and height) in the user space of an element whose box is `bbox` (Filter Effects 1
/// §8.1: a tenth of the box around it by default); None when it is empty, or of an empty box: nothing is drawn.
pub(crate) fn filter_region(f: &Element, bbox: Option<[f32; 4]>, viewport: V2) -> Option<[f64; 4]> {
    let units_bbox = f.attr("filterUnits").map(str::trim) != Some("userSpaceOnUse");
    let (vw, vh) = (viewport.x as f64, viewport.y as f64);
    let value_of = |name: &str, default: f64, of: f64| -> f64 {
        let t = f.attr(name).map(str::trim);
        if units_bbox {
            return t.and_then(|t| number(Some(t))).unwrap_or(default);
        }
        match t {
            Some(t) if t.ends_with('%') => number(Some(t)).map_or(default * of, |v| v * of),
            Some(t) => length(Some(t)).unwrap_or(default * of),
            None => default * of,
        }
    };
    let (mut x, mut y, mut w, mut h) = (value_of("x", -0.1, vw), value_of("y", -0.1, vh), value_of("width", 1.2, vw), value_of("height", 1.2, vh));
    if units_bbox {
        let b = bbox.filter(|b| b[2] > b[0] && b[3] > b[1])?.map(f64::from);
        (x, y, w, h) = (b[0] + x * (b[2] - b[0]), b[1] + y * (b[3] - b[1]), w * (b[2] - b[0]), h * (b[3] - b[1]));
    }
    (w > 0.0 && h > 0.0).then_some([x, y, w, h])
}

impl Context<'_> {
    /// Draws `e` through the filter `value` names (its content drawn by `content` into a layer), composited at
    /// `opacity` within `clip`. False when `value` names no filter (the element is then drawn as it is).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn filtered(
        &self,
        value: &str,
        e: &Element,
        local: &M,
        viewport: V2,
        canvas: &mut Canvas,
        opacity: f64,
        clip: Option<&Mask>,
        depth: u32,
        content: &mut dyn FnMut(&mut Canvas),
    ) -> bool {
        let Some((id, _)) = url_reference(value.trim()) else { return false };
        let Some(&f) = self.ids.get(id) else { return false };
        if f.name != "filter" {
            return false;
        }
        let primitive_bbox = f.attr("primitiveUnits").map(str::trim) == Some("objectBoundingBox");
        let b = self.object_bbox(e, viewport, depth);
        if primitive_bbox && !b.is_some_and(|b| b[2] > b[0] && b[3] > b[1]) {
            return true; // an empty box: the element is not drawn
        }
        let bb = b.map_or([0.0, 0.0, 1.0, 1.0], |b| [b[0] as f64, b[1] as f64, (b[2] - b[0]) as f64, (b[3] - b[1]) as f64]);
        let Some([x, y, w, h]) = filter_region(f, b, viewport) else { return true };
        // Its pixels on the canvas.
        let corners = [local.apply(v2(x as f32, y as f32)), local.apply(v2((x + w) as f32, y as f32)), local.apply(v2((x + w) as f32, (y + h) as f32)), local.apply(v2(x as f32, (y + h) as f32))];
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for c in corners {
            (x0, y0, x1, y1) = (x0.min(c.x), y0.min(c.y), x1.max(c.x), y1.max(c.y));
        }
        let (cw, ch) = (canvas.width as f32, canvas.height() as f32);
        let (x0, y0) = (x0.floor().clamp(0.0, cw) as usize, y0.floor().clamp(0.0, ch) as usize);
        let (x1, y1) = (x1.ceil().clamp(0.0, cw) as usize, y1.ceil().clamp(0.0, ch) as usize);
        if x1 <= x0 || y1 <= y0 {
            return true;
        }
        let fp = properties(f, self.rules);
        let linear = get(&fp, "color-interpolation-filters").or_else(|| f.attr("color-interpolation-filters")).map(str::trim) != Some("sRGB");
        let region = Region { x0, y0, w: x1 - x0, h: y1 - y0, local: *local, linear };
        // Taken from MAX_INSTANCED in an instance (the audit's counter-check, E-1): past it nothing is drawn.
        if !self.allocate(canvas.width * canvas.height()) {
            return true;
        }
        let mut layer = self.canvas(canvas.width, canvas.height());
        content(&mut layer);
        let source = region.read_layer(&layer);
        let source_alpha = Image { px: source.px.iter().map(|p| [0.0, 0.0, 0.0, p[3]]).collect() };
        let mut results: HashMap<String, Image> = HashMap::new();
        let mut last = source.clone();
        let length_of = |v: f64, along_x: bool| if primitive_bbox { v * if along_x { bb[2] } else { bb[3] } } else { v };
        for primitive in &f.children {
            let p = properties(primitive, self.rules);
            let input = |name: &str| -> Image {
                match primitive.attr(name).map(str::trim) {
                    Some("SourceGraphic") => source.clone(),
                    Some("SourceAlpha") => source_alpha.clone(),
                    Some(r) if results.contains_key(r) => results[r].clone(),
                    _ => last.clone(),
                }
            };
            let flood = |p: &[(String, String)]| -> [f32; 4] {
                let c = get(p, "flood-color").or_else(|| primitive.attr("flood-color")).unwrap_or("black");
                let rgba = solid(c, &Paint::initial().color).unwrap_or(0x0000_00FF);
                let opacity = number(get(p, "flood-opacity").or_else(|| primitive.attr("flood-opacity"))).unwrap_or(1.0).clamp(0.0, 1.0) as f32;
                let mut c = [((rgba >> 24) & 0xFF) as f32 / 255.0, ((rgba >> 16) & 0xFF) as f32 / 255.0, ((rgba >> 8) & 0xFF) as f32 / 255.0];
                if linear {
                    c = c.map(srgb_to_linear);
                }
                let a = (rgba & 0xFF) as f32 / 255.0 * opacity;
                [c[0] * a, c[1] * a, c[2] * a, a]
            };
            let numbers_of = |name: &str| numbers(primitive.attr(name).unwrap_or(""));
            let out = match primitive.name.as_str() {
                "feFlood" => Image { px: vec![flood(&p); region.w * region.h] },
                "feOffset" => {
                    let (dx, dy) = (length_of(number(primitive.attr("dx")).unwrap_or(0.0), true), length_of(number(primitive.attr("dy")).unwrap_or(0.0), false));
                    let (ox, oy) = region.vector(dx, dy);
                    offset(&input("in"), &region, ox, oy)
                }
                "feGaussianBlur" => {
                    let s = numbers_of("stdDeviation");
                    let (sx, sy) = (s.first().copied().unwrap_or(0.0), s.get(1).copied().unwrap_or(s.first().copied().unwrap_or(0.0)));
                    let (kx, ky) = region.scales();
                    blur(&input("in"), &region, (length_of(sx, true) as f32 * kx).max(0.0), (length_of(sy, false) as f32 * ky).max(0.0))
                }
                "feColorMatrix" => {
                    let kind = primitive.attr("type").map(str::trim).unwrap_or("matrix");
                    color_matrix(&input("in"), kind, &numbers_of("values"))
                }
                "feBlend" => blend_images(&input("in"), &input("in2"), primitive.attr("mode").map(str::trim).unwrap_or("normal")),
                "feComposite" => {
                    let k = |n: &str| number(primitive.attr(n)).unwrap_or(0.0) as f32;
                    composite(&input("in"), &input("in2"), primitive.attr("operator").map(str::trim).unwrap_or("over"), [k("k1"), k("k2"), k("k3"), k("k4")])
                }
                "feMerge" => {
                    let mut acc = region.blank();
                    for node in primitive.children.iter().filter(|n| n.name == "feMergeNode") {
                        let layer = match node.attr("in").map(str::trim) {
                            Some("SourceGraphic") => source.clone(),
                            Some("SourceAlpha") => source_alpha.clone(),
                            Some(r) if results.contains_key(r) => results[r].clone(),
                            _ => last.clone(),
                        };
                        acc = blend_images(&layer, &acc, "normal");
                    }
                    acc
                }
                "feDropShadow" => {
                    let s = numbers_of("stdDeviation");
                    let sd = s.first().copied().unwrap_or(2.0);
                    let sdy = s.get(1).copied().unwrap_or(sd);
                    let (dx, dy) = (length_of(number(primitive.attr("dx")).unwrap_or(2.0), true), length_of(number(primitive.attr("dy")).unwrap_or(2.0), false));
                    let src = input("in");
                    let (kx, ky) = region.scales();
                    let (ox, oy) = region.vector(dx, dy);
                    let alpha = Image { px: src.px.iter().map(|p| [0.0, 0.0, 0.0, p[3]]).collect() };
                    let shadow = offset(&blur(&alpha, &region, (length_of(sd, true) as f32 * kx).max(0.0), (length_of(sdy, false) as f32 * ky).max(0.0)), &region, ox, oy);
                    let fc = flood(&p);
                    let tinted = Image { px: shadow.px.iter().map(|q| [fc[0] * q[3], fc[1] * q[3], fc[2] * q[3], fc[3] * q[3]]).collect() };
                    blend_images(&src, &tinted, "normal")
                }
                _ => input("in"),
            };
            if let Some(name) = primitive.attr("result").map(str::trim).filter(|n| !n.is_empty()) {
                results.insert(name.to_string(), out.clone());
            }
            last = out;
        }
        region.composite(&last, canvas, opacity, clip);
        true
    }
}
