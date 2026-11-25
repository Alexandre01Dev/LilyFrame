//! box-shadow (CSS Backgrounds 3 §7.1), drawn as the C# host's `LilyShadowPainter` draws it, texel for texel: the same
//! arithmetic in single precision, in the same order, so that both hosts upload the same textures and lay them the same.
//!
//! An outer shadow is the border box moved by its offsets and grown by its spread (its radius grown with it), blurred by
//! a Gaussian of a standard deviation half the blur radius, under the box's background; the last shadow first, the first
//! on top. The blurred shape is rendered once per size, radius and blur at the screen's density, no larger than its
//! corners need: a larger box stretches its middle (nine slices). An inset shadow is drawn over the box's background and
//! images, inside its padding box: the shadow everywhere but a hole (the padding box moved by the offsets and shrunk by
//! the spread), blurred the same way, cut to the padding box's rounded shape. Unlike the C# host, an outer shadow is left
//! out of a box whose background does not cover it, as Chromium clips it out of the border box.
//!
//! At steady state nothing is allocated: the textures are found by plain keys (`Cache`), the slices and the parts around
//! a box are fixed arrays.

use crate::draw::{DrawList, Rect};
use crate::scrollbar::Textures;
use lilyframe_compiler::node::Shadow;
use std::collections::HashMap;

/// Skia's largest blur deviation (SkBlurMask's kMAX_BLUR_SIGMA, in device pixels): a larger one is drawn at it.
const MAX_SIGMA: f32 = 532.0;
/// The largest texture a shadow is made of, in pixels (its blurred corners and edges; its middle stretches): a shadow
/// whose texture would be larger (absurd lengths, a hostile page, a huge rounded box) is drawn without its blur.
const MAX_TEXTURE_PIXELS: i64 = 4096 * 4096;
/// Offsets, blurs and spreads beyond a million CSS pixels, or not finite, are no page's: such a shadow is not drawn.
const MAX_LENGTH: f64 = 1.0e6;
/// The largest a shadow's box may be in device pixels to be drawn from its texture's nine parts (a million CSS pixels at
/// the largest scale): a larger one's size, its margins added, would not be an i32 (the fuzz's 2e29 px box). Its outer
/// shadows are drawn as their plain shape, its inset ones not at all.
const MAX_BOX: f32 = MAX_LENGTH as f32 * 16.0;

/// Whether a box can carry a shadow drawn from a texture: finite, and within `MAX_BOX` device pixels.
fn drawable(r: Rect, scale: f32) -> bool {
    [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w * scale <= MAX_BOX && r.h * scale <= MAX_BOX
}

/// `LILYFRAME_NO_BOX_SHADOW=1`: no box-shadow drawn (a bench's proof of what the shadows alone change on a page).
pub fn disabled() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var("LILYFRAME_NO_BOX_SHADOW").is_ok_and(|v| v == "1"))
}

/// Whether a shadow's lengths can be drawn (finite, within a million pixels; its blur not negative: CSS refuses one,
/// and a bundle's would make the blur's margin and kernel negative).
fn sane(s: &Shadow) -> bool {
    [s.x, s.y, s.blur, s.spread].iter().all(|v| v.is_finite() && v.abs() <= MAX_LENGTH) && s.blur >= 0.0
}

/// .NET's `Math.Round` of a single (promoted to a double): halves to even.
fn round(v: f32) -> i32 {
    f64::from(v).round_ties_even() as i32
}

/// An outer shadow's texture: its shape's size and corner in device pixels, its deviation (bit for bit) and margin.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct OuterKey {
    width: i32,
    height: i32,
    radius: i32,
    sigma: u32,
    margin: i32,
}

/// An inset shadow's texture: the padding box's size and corner, the hole's place, size and corner, the deviation (bit
/// for bit) and margin.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct InsetKey {
    width: i32,
    height: i32,
    radius: i32,
    hole_x: i32,
    hole_y: i32,
    hole_width: i32,
    hole_height: i32,
    hole_radius: i32,
    sigma: u32,
    margin: i32,
}

/// The view's shadow textures by what they hold: the host asked once for each (`Textures::texture`, under a key made
/// then), found again without a string or an allocation.
#[derive(Default)]
pub struct Cache {
    outer: HashMap<OuterKey, u32>,
    inset: HashMap<InsetKey, u32>,
}

/// Up to `N` items in a fixed array.
struct Few<T: Copy, const N: usize> {
    items: [T; N],
    count: usize,
}

impl<T: Copy, const N: usize> Few<T, N> {
    fn as_slice(&self) -> &[T] {
        &self.items[..self.count]
    }
}

/// Spans of a texture over a target: (from, to, u0, u1) in target pixels and texture coordinates.
type Spans = Few<(i32, i32, f32, f32), 3>;

fn whole(target: i32) -> Spans {
    Few { items: [(0, target, 0.0, 1.0); 3], count: 1 }
}

/// Where an outer shadow may show around a box it is clipped out of (CSS Backgrounds 3 §7.1: "clipped inside the
/// border-box"): the bands above, below, left and right of `hole` over `extent`, and the hole's corner squares when they
/// are rounded (the part of a corner outside its curve shows the shadow; inside it, where a transparent box lets it
/// through, it shows too: a corner's few pixels). Disjoint, so that nothing is drawn twice.
fn around(hole: Rect, radius: f32, extent: Rect) -> Few<Rect, 8> {
    let (x0, y0, x1, y1) = (extent.x, extent.y, extent.x + extent.w, extent.y + extent.h);
    let (hx1, hy1) = (hole.x + hole.w, hole.y + hole.h);
    let r = radius.min(hole.w / 2.0).min(hole.h / 2.0).max(0.0);
    let all = [
        Rect::new(x0, y0, x1 - x0, hole.y - y0),
        Rect::new(x0, hy1, x1 - x0, y1 - hy1),
        Rect::new(x0, hole.y, hole.x - x0, hole.h),
        Rect::new(hx1, hole.y, x1 - hx1, hole.h),
        Rect::new(hole.x, hole.y, r, r),
        Rect::new(hx1 - r, hole.y, r, r),
        Rect::new(hole.x, hy1 - r, r, r),
        Rect::new(hx1 - r, hy1 - r, r, r),
    ];
    let mut out = Few { items: [Rect::default(); 8], count: 0 };
    for p in all {
        if p.w > 0.0 && p.h > 0.0 {
            out.items[out.count] = p;
            out.count += 1;
        }
    }
    out
}

/// A slice of a shadow's texture: whole, or only its parts in `keep` (its texture coordinates cut with it).
fn slice(list: &mut DrawList, texture: u32, rect: Rect, uv: Rect, rgba: u32, keep: Option<&[Rect]>) {
    let Some(keep) = keep else {
        list.image(texture, rect, uv, rgba);
        return;
    };
    for k in keep {
        let (x0, y0) = (rect.x.max(k.x), rect.y.max(k.y));
        let (x1, y1) = ((rect.x + rect.w).min(k.x + k.w), (rect.y + rect.h).min(k.y + k.h));
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let u = |x: f32| uv.x + (x - rect.x) / rect.w * uv.w;
        let v = |y: f32| uv.y + (y - rect.y) / rect.h * uv.h;
        list.image(texture, Rect::new(x0, y0, x1 - x0, y1 - y0), Rect::new(u(x0), v(y0), u(x1) - u(x0), v(y1) - v(y0)), rgba);
    }
}

/// A box's outer shadows under its background: `rect` its border box, `radius` its corners' (the top-left one, as the C#
/// host passes it), `current` the colour of a shadow without one (resolved by the compilers already), `scale` device
/// pixels per CSS pixel. `clip_out`: the shadows left out of the box itself, as Chromium does, which shows where its
/// background does not cover it (transparent or translucent; the C# host draws them there too, an opaque background
/// hides them).
#[allow(clippy::too_many_arguments)]
pub fn paint_outer(
    cache: &mut Cache,
    host: &mut dyn Textures,
    list: &mut DrawList,
    rect: Rect,
    radius: f32,
    shadows: &[Shadow],
    current: u32,
    scale: f32,
    clip_out: bool,
) {
    if disabled() {
        return;
    }
    let scale = if scale.is_finite() { scale.clamp(1.0, 16.0) } else { 1.0 };
    let radius = if radius.is_finite() { radius.max(0.0) } else { 0.0 };
    if ![rect.x, rect.y, rect.w, rect.h].iter().all(|v| v.is_finite()) {
        return;
    }
    for shadow in shadows.iter().rev() {
        let rgba = shadow.rgba.unwrap_or(current);
        if shadow.inset || rgba & 0xFF == 0 || !sane(shadow) {
            continue;
        }
        let spread = shadow.spread as f32;
        let shape = Rect::new(rect.x + shadow.x as f32 - spread, rect.y + shadow.y as f32 - spread, rect.w + 2.0 * spread, rect.h + 2.0 * spread);
        if shape.w <= 0.0 || shape.h <= 0.0 {
            continue;
        }
        // The radius grows with the spread (a square corner stays square).
        let r = if radius > 0.0 { (radius + spread).max(0.0) } else { 0.0 };
        let sigma = (shadow.blur as f32 / 2.0).min(MAX_SIGMA / scale);
        let margin = (3.0 * sigma * scale).ceil() as i32;
        let rd = (r.min(shape.w.min(shape.h) / 2.0) * scale).ceil() as i32;
        let core = 2 * (i64::from(rd) + i64::from(margin)) + 2;
        let (tw, th) = (round(shape.w * scale).max(1), round(shape.h * scale).max(1));
        let (w, h) = (i64::from(tw).min(core), i64::from(th).min(core));
        let too_large = (w + 2 * i64::from(margin)) * (h + 2 * i64::from(margin)) > MAX_TEXTURE_PIXELS;
        if sigma * scale < 0.1 || too_large || !drawable(shape, scale) {
            if clip_out {
                // The rounded shape kept whole, drawn through each part around the box.
                for k in around(rect, radius, shape).as_slice() {
                    list.push_clip(*k);
                    list.rect(shape, rgba, r, None);
                    list.pop_clip();
                }
            } else {
                list.rect(shape, rgba, r, None);
            }
            continue;
        }
        let (w, h) = (w as i32, h as i32);
        let s = sigma * scale;
        let (bw, bh) = (w + 2 * margin, h + 2 * margin);
        let key = OuterKey { width: w, height: h, radius: rd, sigma: s.to_bits(), margin };
        let texture = match cache.outer.get(&key) {
            Some(&t) => t,
            None => {
                let name = format!("box-shadow:{w}x{h}:{rd}:{:08x}:{margin}", s.to_bits());
                let t = host.texture(&name, bw as u32, bh as u32, &mut || make_outer(w, h, rd, s, margin));
                if t != 0 {
                    cache.outer.insert(key, t);
                }
                t
            }
        };
        if texture == 0 {
            continue;
        }
        let t = Outer { id: texture, width: bw, height: bh, margin, shape_width: w, shape_height: h };
        let (x, y) = (shape.x - margin as f32 / scale, shape.y - margin as f32 / scale);
        let (target_width, target_height) = (tw + 2 * margin, th + 2 * margin);
        let keep = clip_out.then(|| around(rect, radius, Rect::new(x, y, target_width as f32 / scale, target_height as f32 / scale)));
        nine(list, &t, x, y, target_width, target_height, scale, rgba, keep.as_ref().map(Few::as_slice));
    }
}

/// A box's inset shadows over its background and images, inside its padding box `padding` whose corners are rounded by
/// `radius`; a shadow without a colour is not drawn (as in the C# host).
#[allow(clippy::too_many_arguments)]
pub fn paint_inset(cache: &mut Cache, host: &mut dyn Textures, list: &mut DrawList, padding: Rect, radius: f32, shadows: &[Shadow], scale: f32) {
    if disabled() {
        return;
    }
    let scale = if scale.is_finite() { scale.clamp(1.0, 16.0) } else { 1.0 };
    let radius = if radius.is_finite() { radius.max(0.0) } else { 0.0 };
    for shadow in shadows.iter().rev() {
        let Some(rgba) = shadow.rgba else { continue };
        if !shadow.inset || rgba & 0xFF == 0 || !(padding.w > 0.0 && padding.h > 0.0) || !drawable(padding, scale) || !sane(shadow) {
            continue;
        }
        let sigma = (shadow.blur as f32 / 2.0 * scale).min(MAX_SIGMA);
        let margin = (3.0 * sigma).ceil() as i32;
        // (Doubles times the scale, as the C# multiplies them.)
        let spread = (shadow.spread * f64::from(scale)).round_ties_even() as i32;
        let dx = (shadow.x * f64::from(scale)).round_ties_even() as i32;
        let dy = (shadow.y * f64::from(scale)).round_ties_even() as i32;
        let rd = (radius.min(padding.w.min(padding.h) / 2.0) * scale).ceil() as i32;
        let hole_radius = (rd - spread).max(0);
        let (pw, ph) = (round(padding.w * scale).max(1), round(padding.h * scale).max(1));
        // Wide enough that the hole's middle is three deviations and a corner from everything that varies.
        let wide = |a: i32| i64::from(a);
        let core_x = 2 * (wide(rd.max(hole_radius)) + wide(margin)) + 2 + 2 * wide(spread).abs() + 2 * wide(dx).abs();
        let core_y = 2 * (wide(rd.max(hole_radius)) + wide(margin)) + 2 + 2 * wide(spread).abs() + 2 * wide(dy).abs();
        let (w, h) = (wide(pw).min(core_x), wide(ph).min(core_y));
        if (w + 2 * wide(margin)) * (h + 2 * wide(margin)) > MAX_TEXTURE_PIXELS {
            // Too large a texture: a shadow without a hole (spread past the box) is the padding box filled; another is
            // not drawn.
            if 2 * wide(spread) >= w.min(h) {
                list.rect(padding, rgba, radius.min(padding.w.min(padding.h) / 2.0), None);
            }
            continue;
        }
        let (w, h) = (w as i32, h as i32);
        let k = InsetKey {
            width: w,
            height: h,
            radius: rd,
            hole_x: dx + spread,
            hole_y: dy + spread,
            hole_width: w - 2 * spread,
            hole_height: h - 2 * spread,
            hole_radius,
            sigma: sigma.to_bits(),
            margin,
        };
        let texture = match cache.inset.get(&k) {
            Some(&t) => t,
            None => {
                let name = format!(
                    "box-shadow-inset:{w}x{h}:{rd}:{:08x}:{margin}:{}:{}:{}:{}:{}",
                    k.sigma, k.hole_x, k.hole_y, k.hole_width, k.hole_height, k.hole_radius
                );
                let t = host.texture(&name, w as u32, h as u32, &mut || make_inset(&k, sigma, margin));
                if t != 0 {
                    cache.inset.insert(k, t);
                }
                t
            }
        };
        if texture == 0 {
            continue;
        }
        let (split_x, split_y) = (middle(k.hole_x + k.hole_width / 2, k.width), middle(k.hole_y + k.hole_height / 2, k.height));
        let (rows, columns) = (inset_spans(h, ph, split_y), inset_spans(w, pw, split_x));
        for row in rows.as_slice() {
            for column in columns.as_slice() {
                if column.1 <= column.0 || row.1 <= row.0 {
                    continue;
                }
                let r = Rect::new(
                    padding.x + column.0 as f32 / scale,
                    padding.y + row.0 as f32 / scale,
                    (column.1 - column.0) as f32 / scale,
                    (row.1 - row.0) as f32 / scale,
                );
                list.image(texture, r, Rect::new(column.2, row.2, column.3 - column.2, row.3 - row.2), rgba);
            }
        }
    }
}

/// The row or column stretched: inside the edges when there is room (a texture under three pixels has none).
fn middle(at: i32, size: i32) -> i32 {
    if size < 3 { at.clamp(0, (size - 1).max(0)) } else { at.clamp(1, size - 2) }
}

/// An inset texture's spans over a target.
fn inset_spans(source: i32, target: i32, split: i32) -> Spans {
    // A texture under three pixels has no middle to stretch (a padding box one or two pixels across): whole.
    if target <= source || source < 3 {
        return whole(target);
    }
    let split = split.clamp(1, source - 2);
    let m = (split as f32 + 0.5) / source as f32;
    let after = source - split - 1;
    Few {
        items: [
            (0, split, 0.0, split as f32 / source as f32),
            (split, target - after, m, m),
            (target - after, target, (split + 1) as f32 / source as f32, 1.0),
        ],
        count: 3,
    }
}

struct Outer {
    id: u32,
    width: i32,
    height: i32,
    margin: i32,
    shape_width: i32,
    shape_height: i32,
}

/// A Gaussian of deviation `sigma` over -radius..=radius, normalized (the C# `Kernel`).
fn kernel(sigma: f32, radius: i32) -> Vec<f32> {
    // (No negative radius, whatever calls it: its length would be no usize.)
    let radius = radius.max(0);
    let mut k = vec![0f32; (2 * radius + 1) as usize];
    let mut sum = 0f32;
    for i in -radius..=radius {
        let v = (-(i * i) as f32 / (2.0 * sigma * sigma)).exp();
        k[(i + radius) as usize] = v;
        sum += v;
    }
    for v in &mut k {
        *v /= sum;
    }
    k
}

/// How much of pixel (x, y) a rounded rectangle at the origin of width by height covers (antialiased at its corners).
fn rounded_coverage(x: i32, y: i32, width: i32, height: i32, radius: i32) -> f32 {
    if width <= 0 || height <= 0 || x < 0 || y < 0 || x >= width || y >= height {
        return 0.0;
    }
    if radius <= 0 {
        return 1.0;
    }
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let (r, w, h) = (radius as f32, width as f32, height as f32);
    let cx = if px < r { r } else if px > w - r { w - r } else { px };
    let cy = if py < r { r } else if py > h - r { h - r } else { py };
    let d = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt() - r;
    (0.5 - d).clamp(0.0, 1.0)
}

/// An alpha (white, the coverage as alpha; the colour is the draw's tint), rounded as .NET rounds it.
fn alpha(sum: f32) -> u8 {
    round(sum * 255.0).clamp(0, 255) as u8
}

/// The most a texture's Gaussian may cost (its pixels times its kernel's width, both ways): within it, the C#'s exact
/// arithmetic; beyond (a large blur over a large shape, a hostile page), three box blurs of the same deviation, whose
/// cost does not grow with it (Kutskir's boxes for a Gaussian), so that no shadow takes more than a fraction of a second.
const EXACT_WORK: i64 = 500_000_000;

fn exact(pixels: i64, margin: i32) -> bool {
    pixels.saturating_mul(2 * i64::from(margin) + 1).saturating_mul(2) <= EXACT_WORK
}

/// The widths of three box blurs whose succession is a Gaussian of deviation `sigma`.
fn boxes(sigma: f32) -> [usize; 3] {
    let s = f64::from(sigma.max(0.01));
    let ideal = (12.0 * s * s / 3.0 + 1.0).sqrt();
    let mut lower = ideal.floor() as i64;
    if lower % 2 == 0 {
        lower -= 1;
    }
    let lower = lower.max(1);
    let upper = lower + 2;
    let m = ((12.0 * s * s - 3.0 * (lower * lower) as f64 - 12.0 * lower as f64 - 9.0) / (-4.0 * lower as f64 - 4.0)).round() as i64;
    [0, 1, 2].map(|i| (if i < m { lower } else { upper }) as usize)
}

/// One line blurred by a box `width` wide (odd), by its running sum: beyond the line, zero, or its end values (`clamp`).
fn box_line(src: &[f32], dst: &mut [f32], width: usize, clamp: bool) {
    let n = src.len() as i64;
    let r = (width / 2) as i64;
    let at = |i: i64| -> f32 {
        if (0..n).contains(&i) {
            src[i as usize]
        } else if clamp {
            src[i.clamp(0, n - 1) as usize]
        } else {
            0.0
        }
    };
    let mut sum: f32 = (-r..=r).map(at).sum();
    let scale = 1.0 / width as f32;
    for i in 0..n {
        dst[i as usize] = sum * scale;
        sum += at(i + r + 1) - at(i - r);
    }
}

/// A picture of w by h values blurred by three boxes along x, then along y.
fn blur_boxes(values: &mut [f32], w: usize, h: usize, sigma: f32, clamp: bool) {
    let widths = boxes(sigma);
    let mut line = vec![0f32; w.max(h)];
    let mut out = vec![0f32; w.max(h)];
    for y in 0..h {
        let row = &mut values[y * w..(y + 1) * w];
        for &b in &widths {
            line[..w].copy_from_slice(row);
            box_line(&line[..w], &mut out[..w], b, clamp);
            row.copy_from_slice(&out[..w]);
        }
    }
    for x in 0..w {
        for y in 0..h {
            line[y] = values[y * w + x];
        }
        for &b in &widths {
            box_line(&line[..h], &mut out[..h], b, clamp);
            line[..h].copy_from_slice(&out[..h]);
        }
        for y in 0..h {
            values[y * w + x] = line[y];
        }
    }
}

/// The blurred shape: a rounded rectangle of width by height device pixels in a margin of three deviations, its coverage
/// blurred along x then y (the C# `Make`; three boxes when the Gaussian would cost too much).
fn make_outer(width: i32, height: i32, radius: i32, sigma: f32, margin: i32) -> Vec<u8> {
    let (w, h) = ((width + 2 * margin) as usize, (height + 2 * margin) as usize);
    let m = margin as usize;
    let mut coverage = vec![0f32; w * h];
    let r = radius as f32;
    for y in 0..height {
        for x in 0..width {
            // Distance into a corner's circle (only near the corners), else fully inside.
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cx = if fx < r { r } else if fx > width as f32 - r { width as f32 - r } else { fx };
            let cy = if fy < r { r } else if fy > height as f32 - r { height as f32 - r } else { fy };
            let (dx, dy) = (fx - cx, fy - cy);
            let d = (dx * dx + dy * dy).sqrt() - r;
            coverage[(y as usize + m) * w + x as usize + m] = if radius == 0 { 1.0 } else { (0.5 - d).clamp(0.0, 1.0) };
        }
    }
    if !exact((w * h) as i64, margin) {
        blur_boxes(&mut coverage, w, h, sigma, false);
        return coverage.iter().flat_map(|&c| [255, 255, 255, alpha(c)]).collect();
    }
    let k = kernel(sigma, margin);
    let mut across = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0f32;
            for j in -margin..=margin {
                let sx = x as i32 + j;
                if sx >= 0 && (sx as usize) < w {
                    sum += coverage[y * w + sx as usize] * k[(j + margin) as usize];
                }
            }
            across[y * w + x] = sum;
        }
    }
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0f32;
            for j in -margin..=margin {
                let sy = y as i32 + j;
                if sy >= 0 && (sy as usize) < h {
                    sum += across[sy as usize * w + x] * k[(j + margin) as usize];
                }
            }
            let i = (y * w + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[255, 255, 255, alpha(sum)]);
        }
    }
    rgba
}

/// An inset shadow over a padding box of the key's size: 1 outside the hole (also beyond the box), blurred, inside the
/// box's rounded shape only (the C# `MakeInset`).
fn make_inset(k: &InsetKey, sigma: f32, margin: i32) -> Vec<u8> {
    let (bw, bh) = (k.width + 2 * margin, k.height + 2 * margin);
    let mut value = vec![0f32; (bw * bh) as usize];
    for y in 0..bh {
        for x in 0..bw {
            value[(y * bw + x) as usize] =
                1.0 - rounded_coverage(x - margin - k.hole_x, y - margin - k.hole_y, k.hole_width, k.hole_height, k.hole_radius);
        }
    }
    if !exact(i64::from(bw) * i64::from(bh), margin) {
        blur_boxes(&mut value, bw as usize, bh as usize, sigma, true);
        let mut rgba = vec![0u8; (k.width * k.height * 4) as usize];
        for y in 0..k.height {
            for x in 0..k.width {
                let a = value[((y + margin) * bw + x + margin) as usize] * rounded_coverage(x, y, k.width, k.height, k.radius);
                let i = ((y * k.width + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[255, 255, 255, alpha(a)]);
            }
        }
        return rgba;
    }
    let kn = kernel(sigma.max(0.01), margin);
    let mut across = vec![0f32; (bw * bh) as usize];
    for y in 0..bh {
        for x in 0..bw {
            let mut sum = 0f32;
            for j in -margin..=margin {
                sum += value[(y * bw + (x + j).clamp(0, bw - 1)) as usize] * kn[(j + margin) as usize];
            }
            across[(y * bw + x) as usize] = sum;
        }
    }
    let mut rgba = vec![0u8; (k.width * k.height * 4) as usize];
    for y in 0..k.height {
        for x in 0..k.width {
            let mut sum = 0f32;
            for j in -margin..=margin {
                sum += across[((y + margin + j).clamp(0, bh - 1) * bw + x + margin) as usize] * kn[(j + margin) as usize];
            }
            let a = sum * rounded_coverage(x, y, k.width, k.height, k.radius);
            let i = ((y * k.width + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&[255, 255, 255, alpha(a)]);
        }
    }
    rgba
}

/// The texture over a target of target_width by target_height device pixels at (x, y): its two halves at the ends, its
/// middle row and column stretched between them where the target is larger than the texture (the C# `Nine`).
#[allow(clippy::too_many_arguments)]
fn nine(list: &mut DrawList, t: &Outer, x: f32, y: f32, target_width: i32, target_height: i32, scale: f32, rgba: u32, keep: Option<&[Rect]>) {
    let spans = |source: i32, target: i32, margin: i32, shape: i32| -> Spans {
        if target <= source {
            return whole(target);
        }
        let left = margin + shape / 2;
        let right = source - left - 1;
        let m = (left as f32 + 0.5) / source as f32;
        Few {
            items: [
                (0, left, 0.0, left as f32 / source as f32),
                (left, target - right, m, m),
                (target - right, target, (left + 1) as f32 / source as f32, 1.0),
            ],
            count: 3,
        }
    };
    let columns = spans(t.width, target_width, t.margin, t.shape_width);
    let rows = spans(t.height, target_height, t.margin, t.shape_height);
    for row in rows.as_slice() {
        for column in columns.as_slice() {
            if column.1 <= column.0 || row.1 <= row.0 {
                continue;
            }
            let r = Rect::new(
                x + column.0 as f32 / scale,
                y + row.0 as f32 / scale,
                (column.1 - column.0) as f32 / scale,
                (row.1 - row.0) as f32 / scale,
            );
            slice(list, t.id, r, Rect::new(column.2, row.2, column.3 - column.2, row.3 - row.2), rgba, keep);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kernel_sums_to_one_and_peaks_in_its_middle() {
        let k = kernel(2.0, 6);
        let sum: f32 = k.iter().sum();
        assert!((sum - 1.0).abs() < 1e-5);
        assert!(k[6] > k[5] && k[5] > k[4]);
    }

    #[test]
    fn an_outer_shadow_texture_is_opaque_inside_and_fades_out() {
        // 20 by 20 square, deviation 2, margin 6.
        let rgba = make_outer(20, 20, 0, 2.0, 6);
        let w = 32;
        let at = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3];
        assert_eq!(at(16, 16), 255, "the middle covered");
        assert_eq!(at(0, 0), 0, "the corner of the margin empty");
        assert!(at(6, 16) > 100 && at(6, 16) < 160, "half at the shape's edge: {}", at(6, 16));
    }

    #[test]
    fn three_boxes_come_close_to_the_gaussian() {
        // A 40 × 40 square blurred with deviation 10 both ways: within 3 / 255 everywhere.
        let (width, margin, sigma) = (40, 30, 10.0);
        let exact_rgba = make_outer(width, width, 0, sigma, margin);
        let w = (width + 2 * margin) as usize;
        let mut coverage = vec![0f32; w * w];
        for y in margin as usize..(margin + width) as usize {
            for x in margin as usize..(margin + width) as usize {
                coverage[y * w + x] = 1.0;
            }
        }
        blur_boxes(&mut coverage, w, w, sigma, false);
        let worst = coverage.iter().zip(exact_rgba.chunks_exact(4)).map(|(&c, p)| alpha(c).abs_diff(p[3])).max().unwrap();
        assert!(worst <= 3, "{worst}");
    }

    #[test]
    fn a_shadow_clipped_out_of_its_box_is_cut_around_it() {
        let hole = Rect::new(10.0, 10.0, 20.0, 20.0);
        // Square corners: four bands; rounded ones add their corner squares.
        assert_eq!(around(hole, 0.0, Rect::new(0.0, 0.0, 40.0, 40.0)).count, 4);
        let parts = around(hole, 4.0, Rect::new(0.0, 0.0, 40.0, 40.0));
        assert_eq!(parts.count, 8);
        let area: f32 = parts.as_slice().iter().map(|r| r.w * r.h).sum();
        assert_eq!(area, 40.0 * 40.0 - 20.0 * 20.0 + 4.0 * 16.0, "all around the box and its corners, nothing twice");
        // A slice over the box: only its parts outside, its texture coordinates cut with them.
        let mut list = DrawList::new();
        slice(&mut list, 5, Rect::new(0.0, 0.0, 40.0, 20.0), Rect::new(0.0, 0.0, 1.0, 0.5), 0xFF, Some(around(hole, 0.0, Rect::new(0.0, 0.0, 40.0, 40.0)).as_slice()));
        let rects: Vec<(Rect, Rect)> = list.items.iter().map(|i| (i.rect, i.uv)).collect();
        assert_eq!(rects.len(), 3, "above, left and right of the box: {rects:?}");
        assert_eq!(rects[0], (Rect::new(0.0, 0.0, 40.0, 10.0), Rect::new(0.0, 0.0, 1.0, 0.25)));
        assert_eq!(rects[1], (Rect::new(0.0, 10.0, 10.0, 10.0), Rect::new(0.0, 0.25, 0.25, 0.25)));
    }

    #[test]
    fn an_inset_texture_is_clear_in_its_hole() {
        let k = InsetKey { width: 30, height: 30, radius: 0, hole_x: 4, hole_y: 4, hole_width: 30, hole_height: 30, hole_radius: 0, sigma: 1.5f32.to_bits(), margin: 5 };
        let rgba = make_inset(&k, 1.5, 5);
        let at = |x: usize, y: usize| rgba[(y * 30 + x) * 4 + 3];
        assert_eq!(at(0, 0), 255, "the shadow at the top left, outside the moved hole");
        assert_eq!(at(25, 25), 0, "none in the hole's middle");
    }
}
