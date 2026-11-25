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
//!
//! A frame makes new textures within a budget (`BLUR_WORK_PER_FRAME` kernel taps: a texture's pixels times its kernel's
//! width, both ways): past it, a shadow not made yet is drawn from a small stand-in of the same blur (a few a frame,
//! else not drawn) and its texture is made at a later frame, the view asking for one; a texture that alone would cost
//! more than a frame's budget (a large blur over a large shape) is made at a lower density, stretched to its size (its
//! blur is as smooth). A page of a thousand different shadows, or of twenty of the largest blur, no longer stops the
//! host for seconds (250 to 280 ms each before).

use crate::draw::{fit_corners, Corners, DrawList, Rect};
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

/// The kernel taps the shadows of a frame may spend on new textures (a texture's pixels times its Gaussian's width, both
/// ways; `BOX_TAPS` a pixel for three box blurs): about 40 ms at the most (2.6 ns a tap measured in release), a dozen
/// card shadows (0 10px 30px on a 300 px box: 7 million taps). `DrawList::blur_budget` holds what a frame has left.
pub const BLUR_WORK_PER_FRAME: u64 = 16_000_000;
/// A stand-in's most taps: the same blur at a lower density, drawn for a frame while the texture waits.
const STAND_IN_WORK: u64 = 32_768;
/// The stand-ins a frame may make (`DrawList::stand_ins`); past them, a shadow not made yet is not drawn that frame.
pub const STAND_INS_PER_FRAME: u32 = 64;
/// Taps a pixel of three box blurs, as they cost against the Gaussian's (26 ns a pixel measured).
const BOX_TAPS: u64 = 10;
/// What a pixel costs besides its kernel (its shape's coverage, its alpha written), in taps: a small blur's texture is
/// not free.
const PIXEL_TAPS: u64 = 10;
/// The lowest density a texture is made at (a 64th of a device pixel: the largest blur over the largest shape).
const MIN_DENSITY: f32 = 1.0 / 64.0;

/// What a texture of `pixels` blurred within `margin` costs to make, in kernel taps.
fn work(pixels: i64, margin: i32) -> u64 {
    let pixels = pixels.max(0) as u64;
    let taps = if exact(pixels as i64, margin) { (2 * margin.max(0) as u64 + 1) * 2 } else { BOX_TAPS };
    pixels.saturating_mul(taps + PIXEL_TAPS)
}

/// The density, at most `density`, at which a texture's cost (`at`) is within `budget`: lowered by the square root of
/// how far it is over (its cost grows as the density's square or cube), a few times at most.
fn within<P: Copy>(density: f32, budget: u64, at: impl Fn(f32) -> (P, u64)) -> P {
    let (mut plan, mut cost) = at(density);
    let mut d = density;
    for _ in 0..12 {
        if cost <= budget || d <= MIN_DENSITY {
            break;
        }
        d = (d * ((budget as f64 / cost as f64).sqrt() as f32) * 0.9).max(MIN_DENSITY);
        (plan, cost) = at(d);
    }
    plan
}

/// .NET's `Math.Round` of a single (promoted to a double): halves to even.
fn round(v: f32) -> i32 {
    f64::from(v).round_ties_even() as i32
}

/// An outer shadow's texture at a density (device pixels a CSS pixel, the screen's or lower): its key, its shape's whole
/// size in those pixels, and what it costs.
#[derive(Clone, Copy)]
struct OuterPlan {
    density: f32,
    key: OuterKey,
    /// The shape's size at the density (the texture's middle stretches to it).
    tw: i32,
    th: i32,
    work: u64,
}

impl OuterPlan {
    /// As `paint_outer` laid it out at the screen's scale, at `density` (the same arithmetic at the screen's).
    fn at(shape: Rect, r: Corners, sigma: f32, density: f32) -> (OuterPlan, u64) {
        let margin = (3.0 * sigma * density).ceil() as i32;
        let rd = device_radii(r, shape, density);
        let core = 2 * (i64::from(rd.into_iter().max().unwrap_or(0)) + i64::from(margin)) + 2;
        let (tw, th) = (round(shape.w * density).max(1), round(shape.h * density).max(1));
        let (w, h) = (i64::from(tw).min(core), i64::from(th).min(core));
        let pixels = (w + 2 * i64::from(margin)).saturating_mul(h + 2 * i64::from(margin));
        let s = sigma * density;
        let key = OuterKey { width: w as i32, height: h as i32, radius: rd, sigma: s.to_bits(), margin };
        let plan = OuterPlan { density, key, tw, th, work: work(pixels, margin) };
        (plan, plan.work)
    }
}

/// The texture of an outer shadow's plan: the cache's, else made within the frame's budget (`stand_in`: within its
/// stand-ins); None when the frame has no room for it.
fn outer_texture(cache: &mut Cache, host: &mut dyn Textures, list: &mut DrawList, p: &OuterPlan, stand_in: bool) -> Option<u32> {
    if let Some(&t) = cache.outer.get(&p.key) {
        return Some(t);
    }
    if stand_in {
        if list.stand_ins == 0 {
            return None;
        }
        list.stand_ins -= 1;
    } else {
        if p.work > list.blur_budget {
            return None;
        }
        list.blur_budget -= p.work;
    }
    let k = p.key;
    let (w, h, s) = (k.width, k.height, f32::from_bits(k.sigma));
    let name = format!("box-shadow:{w}x{h}:{}:{:08x}:{}", radii_name(k.radius), k.sigma, k.margin);
    let t = host.texture(&name, (w + 2 * k.margin) as u32, (h + 2 * k.margin) as u32, &mut || make_outer(w, h, k.radius, s, k.margin));
    if t != 0 {
        cache.outer.insert(k, t);
    }
    Some(t)
}

/// An outer shadow's texture: its shape's size and corner in device pixels, its deviation (bit for bit) and margin.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct OuterKey {
    width: i32,
    height: i32,
    /// Top-left, top-right, bottom-right, bottom-left.
    radius: [i32; 4],
    sigma: u32,
    margin: i32,
}

/// An inset shadow's texture: the padding box's size and corner, the hole's place, size and corner, the deviation (bit
/// for bit) and margin.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct InsetKey {
    width: i32,
    height: i32,
    radius: [i32; 4],
    hole_x: i32,
    hole_y: i32,
    hole_width: i32,
    hole_height: i32,
    hole_radius: [i32; 4],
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
/// are rounded. Disjoint, so that nothing is drawn twice.
#[cfg(test)]
fn around(hole: Rect, radii: Corners, extent: Rect) -> Few<Rect, 8> {
    let parts = around_parts(hole, radii, extent);
    let mut out = Few { items: [Rect::default(); 8], count: parts.count };
    for (i, p) in parts.as_slice().iter().enumerate() {
        out.items[i] = p.0;
    }
    out
}

/// `around`, each part with its corner's radius when it is a corner's square (None for a band): in a corner's square the
/// shadow shows only outside the box's curve (`outside_curve`).
fn around_parts(hole: Rect, radii: Corners, extent: Rect) -> Few<(Rect, Option<(f32, usize)>), 8> {
    let (x0, y0, x1, y1) = (extent.x, extent.y, extent.x + extent.w, extent.y + extent.h);
    let (hx1, hy1) = (hole.x + hole.w, hole.y + hole.h);
    // Each corner's square: alike, as large as half the hole at most (as before); else fitted to its sides together.
    let r = if radii.iter().all(|&v| v == radii[0]) {
        [radii[0].min(hole.w / 2.0).min(hole.h / 2.0).max(0.0); 4]
    } else {
        fit_corners(radii, hole.w, hole.h)
    };
    let all = [
        (Rect::new(x0, y0, x1 - x0, hole.y - y0), None),
        (Rect::new(x0, hy1, x1 - x0, y1 - hy1), None),
        (Rect::new(x0, hole.y, hole.x - x0, hole.h), None),
        (Rect::new(hx1, hole.y, x1 - hx1, hole.h), None),
        (Rect::new(hole.x, hole.y, r[0], r[0]), Some((r[0], 0))),
        (Rect::new(hx1 - r[1], hole.y, r[1], r[1]), Some((r[1], 1))),
        (Rect::new(hole.x, hy1 - r[3], r[3], r[3]), Some((r[3], 3))),
        (Rect::new(hx1 - r[2], hy1 - r[2], r[2], r[2]), Some((r[2], 2))),
    ];
    let mut out = Few { items: [(Rect::default(), None); 8], count: 0 };
    for p in all {
        if p.0.w > 0.0 && p.0.h > 0.0 {
            out.items[out.count] = p;
            out.count += 1;
        }
    }
    out
}

/// What follows (to the two `pop_layer`s that close it) shown only outside the curve of the box `hole`'s corner `corner`
/// (top-left, top-right, bottom-right, bottom-left) rounded by `r`, in that corner's square (clipped to it already): a mask
/// layer whose mask is a ring about a square twice the radius from that corner (its other corners and its outer edge
/// beyond the corner's square), its inside the box's curve; as Chromium leaves a transparent box's own shape out of its
/// shadow.
fn outside_curve(list: &mut DrawList, hole: Rect, (r, corner): (f32, usize)) {
    let x = if corner == 0 || corner == 3 { hole.x } else { hole.x + hole.w - 2.0 * r };
    let y = if corner < 2 { hole.y } else { hole.y + hole.h - 2.0 * r };
    list.push_mask_layer();
    list.ring(Rect::new(x - r, y - r, 4.0 * r, 4.0 * r), 0xFFFF_FFFF, r, 2.0 * r);
    list.begin_masked_content();
    list.push_isolated_layer(1.0, None);
}

/// The box `hole`'s corner `corner` (top-left, top-right, bottom-right, bottom-left) rounded by `r` as the ellipse a cut
/// shape leaves out (`DrawList::cut_shape`): `[x, y, rx, ry]`, its centre that corner moved in by the radius.
fn curve(hole: Rect, (r, corner): (f32, usize)) -> [f32; 4] {
    let x = if corner == 0 || corner == 3 { hole.x + r } else { hole.x + hole.w - r };
    let y = if corner < 2 { hole.y + r } else { hole.y + hole.h - r };
    [x, y, r, r]
}

/// How a translucent box's corner's square shows its shadow outside the box's curve: one cut shape a piece where the
/// renderer draws them (no layer at all: a page of five thousand such boxes made ten thousand layers), else a mask of the
/// frame's (`DrawList::take_mask`, the rounded clips' budget), else, past it, the square whole (the shadow under the
/// box's corner too, as before the curve was left out).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Corner {
    Cut([f32; 4]),
    Masked,
    Whole,
}

fn corner_way(list: &mut DrawList, hole: Rect, c: (f32, usize)) -> Corner {
    if list.cut_shapes && !list.has_matrix() {
        Corner::Cut(curve(hole, c))
    } else if list.take_mask() {
        Corner::Masked
    } else {
        Corner::Whole
    }
}

/// A slice of a shadow's texture: whole, or only its parts in `keep` (its texture coordinates cut with it); each piece
/// a cut shape leaving `cut` out when given.
fn slice(list: &mut DrawList, texture: u32, rect: Rect, uv: Rect, rgba: u32, keep: Option<&[Rect]>, cut: Option<[f32; 4]>) {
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
        let (piece, piece_uv) = (Rect::new(x0, y0, x1 - x0, y1 - y0), Rect::new(u(x0), v(y0), u(x1) - u(x0), v(y1) - v(y0)));
        match cut {
            Some(cut) => list.cut_shape(piece, rgba, [0.0; 4], cut, Rect::default(), Some((texture, piece, piece_uv))),
            None => list.image(texture, piece, piece_uv, rgba),
        }
    }
}

/// A box's outer shadows under its background: `rect` its border box, `radii` its corners' (top-left, top-right,
/// bottom-right, bottom-left), `current` the colour of a shadow without one (resolved by the compilers already), `scale` device
/// pixels per CSS pixel. `clip_out`: the shadows left out of the box itself, as Chromium does, which shows where its
/// background does not cover it (transparent or translucent; the C# host draws them there too, an opaque background
/// hides them).
#[allow(clippy::too_many_arguments)]
pub fn paint_outer(
    cache: &mut Cache,
    host: &mut dyn Textures,
    list: &mut DrawList,
    rect: Rect,
    radii: Corners,
    shadows: &[Shadow],
    current: u32,
    scale: f32,
    clip_out: bool,
) -> bool {
    if disabled() {
        return false;
    }
    let scale = if scale.is_finite() { scale.clamp(1.0, 16.0) } else { 1.0 };
    let radii = radii.map(|r| if r.is_finite() { r.max(0.0) } else { 0.0 });
    if ![rect.x, rect.y, rect.w, rect.h].iter().all(|v| v.is_finite()) {
        return false;
    }
    let mut pending = false;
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
        // Each radius grows with the spread (a square corner stays square).
        let r = radii.map(|radius| if radius > 0.0 { (radius + spread).max(0.0) } else { 0.0 });
        let sigma = (shadow.blur as f32 / 2.0).min(MAX_SIGMA / scale);
        let margin = (3.0 * sigma * scale).ceil() as i32;
        let rd = device_radii(r, shape, scale);
        let core = 2 * (i64::from(rd.into_iter().max().unwrap_or(0)) + i64::from(margin)) + 2;
        let (tw, th) = (round(shape.w * scale).max(1), round(shape.h * scale).max(1));
        let (w, h) = (i64::from(tw).min(core), i64::from(th).min(core));
        let too_large = (w + 2 * i64::from(margin)) * (h + 2 * i64::from(margin)) > MAX_TEXTURE_PIXELS;
        if sigma * scale < 0.1 || too_large || !drawable(shape, scale) {
            if clip_out {
                // The rounded shape kept whole, drawn through each part around the box (in a corner's square, outside its
                // curve only).
                for &(k, corner) in around_parts(rect, radii, shape).as_slice() {
                    let way = corner.map_or(Corner::Whole, |c| corner_way(list, rect, c));
                    if let Corner::Cut(cut) = way {
                        list.cut_shape(shape, rgba, fit_corners(r, shape.w, shape.h), cut, k, None);
                        continue;
                    }
                    list.push_clip(k);
                    if let (Corner::Masked, Some(c)) = (way, corner) {
                        outside_curve(list, rect, c);
                    }
                    list.rect_corners(shape, rgba, r, scale);
                    if way == Corner::Masked {
                        list.pop_layer();
                        list.pop_layer();
                    }
                    list.pop_clip();
                }
            } else {
                list.rect_corners(shape, rgba, r, scale);
            }
            continue;
        }
        // At the screen's density, or lower for a texture that alone costs more than a frame's budget; not made yet
        // and past this frame's budget: a stand-in for this frame, the view asked for another.
        let plan = within(scale, BLUR_WORK_PER_FRAME, |d| OuterPlan::at(shape, r, sigma, d));
        let (p, texture) = match outer_texture(cache, host, list, &plan, false) {
            Some(t) => (plan, t),
            None => {
                pending = true;
                let small = within(scale, STAND_IN_WORK, |d| OuterPlan::at(shape, r, sigma, d));
                match outer_texture(cache, host, list, &small, true) {
                    Some(t) => (small, t),
                    None => continue,
                }
            }
        };
        if texture == 0 {
            continue;
        }
        let (k, d) = (p.key, p.density);
        let t = Outer { id: texture, width: k.width + 2 * k.margin, height: k.height + 2 * k.margin, margin: k.margin, shape_width: k.width, shape_height: k.height };
        let (x, y) = (shape.x - k.margin as f32 / d, shape.y - k.margin as f32 / d);
        let (target_width, target_height) = (p.tw + 2 * k.margin, p.th + 2 * k.margin);
        if !clip_out {
            nine(list, &t, x, y, target_width, target_height, d, rgba, None, None);
            continue;
        }
        // Around the box: the bands, then each rounded corner's square outside its curve.
        let parts = around_parts(rect, radii, Rect::new(x, y, target_width as f32 / d, target_height as f32 / d));
        let mut bands = Few { items: [Rect::default(); 8], count: 0 };
        for &(part, corner) in parts.as_slice() {
            if corner.is_none() {
                bands.items[bands.count] = part;
                bands.count += 1;
            }
        }
        nine(list, &t, x, y, target_width, target_height, d, rgba, Some(bands.as_slice()), None);
        for &(part, corner) in parts.as_slice() {
            let Some(c) = corner else { continue };
            match corner_way(list, rect, c) {
                Corner::Cut(cut) => nine(list, &t, x, y, target_width, target_height, d, rgba, Some(&[part]), Some(cut)),
                Corner::Masked => {
                    list.push_clip(part);
                    outside_curve(list, rect, c);
                    nine(list, &t, x, y, target_width, target_height, d, rgba, Some(&[part]), None);
                    list.pop_layer();
                    list.pop_layer();
                    list.pop_clip();
                }
                Corner::Whole => nine(list, &t, x, y, target_width, target_height, d, rgba, Some(&[part]), None),
            }
        }
    }
    pending
}

/// A box's inset shadows over its background and images, inside its padding box `padding` whose corners are rounded by
/// `radii` (top-left, top-right, bottom-right, bottom-left); a shadow without a colour is not drawn (as in the C# host).
#[allow(clippy::too_many_arguments)]
/// Returns whether a shadow waits for its texture (drawn from a stand-in, or not at all, this frame).
pub fn paint_inset(cache: &mut Cache, host: &mut dyn Textures, list: &mut DrawList, padding: Rect, radii: Corners, shadows: &[Shadow], scale: f32) -> bool {
    if disabled() {
        return false;
    }
    let scale = if scale.is_finite() { scale.clamp(1.0, 16.0) } else { 1.0 };
    let radii = radii.map(|r| if r.is_finite() { r.max(0.0) } else { 0.0 });
    let mut pending = false;
    for shadow in shadows.iter().rev() {
        let Some(rgba) = shadow.rgba else { continue };
        if !shadow.inset || rgba & 0xFF == 0 || !(padding.w > 0.0 && padding.h > 0.0) || !drawable(padding, scale) || !sane(shadow) {
            continue;
        }
        let (full, pixels) = InsetPlan::at(padding, radii, shadow, scale, scale);
        if pixels > MAX_TEXTURE_PIXELS {
            // Too large a texture: a shadow without a hole (spread past the box) is the padding box filled; another is
            // not drawn.
            if 2 * i64::from(full.spread) >= full.min_side {
                let r = radii.map(|r| r.min(padding.w.min(padding.h) / 2.0));
                list.rect_corners(padding, rgba, if r.iter().all(|&v| v == r[0]) { r } else { fit_corners(radii, padding.w, padding.h) }, scale);
            }
            continue;
        }
        let at = |d: f32| {
            let (p, _) = InsetPlan::at(padding, radii, shadow, scale, d);
            (p, p.work)
        };
        let plan = within(scale, BLUR_WORK_PER_FRAME, at);
        let (p, texture) = match inset_texture(cache, host, list, &plan, false) {
            Some(t) => (plan, t),
            None => {
                pending = true;
                let small = within(scale, STAND_IN_WORK, at);
                match inset_texture(cache, host, list, &small, true) {
                    Some(t) => (small, t),
                    None => continue,
                }
            }
        };
        if texture == 0 {
            continue;
        }
        let (k, d) = (p.key, p.density);
        let (split_x, split_y) = (middle(k.hole_x + k.hole_width / 2, k.width), middle(k.hole_y + k.hole_height / 2, k.height));
        let (rows, columns) = (inset_spans(k.height, p.ph, split_y), inset_spans(k.width, p.pw, split_x));
        for row in rows.as_slice() {
            for column in columns.as_slice() {
                if column.1 <= column.0 || row.1 <= row.0 {
                    continue;
                }
                let r = Rect::new(
                    padding.x + column.0 as f32 / d,
                    padding.y + row.0 as f32 / d,
                    (column.1 - column.0) as f32 / d,
                    (row.1 - row.0) as f32 / d,
                );
                list.image(texture, r, Rect::new(column.2, row.2, column.3 - column.2, row.3 - row.2), rgba);
            }
        }
    }
    pending
}

/// An inset shadow's texture at a density: its key, the padding box's size at it, its spread, and what it costs.
#[derive(Clone, Copy)]
struct InsetPlan {
    density: f32,
    key: InsetKey,
    pw: i32,
    ph: i32,
    spread: i32,
    /// The texture's smaller side before it is bounded (a shadow past it has no hole).
    min_side: i64,
    work: u64,
}

impl InsetPlan {
    /// As `paint_inset` laid it out at the screen's scale, at `density` (the same arithmetic at the screen's); the
    /// texture's pixels with its margins.
    fn at(padding: Rect, radii: Corners, shadow: &Shadow, scale: f32, density: f32) -> (InsetPlan, i64) {
        let deviation = shadow.blur as f32 / 2.0 * density;
        let sigma = if density == scale { deviation.min(MAX_SIGMA) } else { deviation.min(MAX_SIGMA * density / scale) };
        let margin = (3.0 * sigma).ceil() as i32;
        // (Doubles times the scale, as the C# multiplies them.)
        let spread = (shadow.spread * f64::from(density)).round_ties_even() as i32;
        let dx = (shadow.x * f64::from(density)).round_ties_even() as i32;
        let dy = (shadow.y * f64::from(density)).round_ties_even() as i32;
        let rd = device_radii(radii, padding, density);
        let hole_radius = rd.map(|r| (r - spread).max(0));
        let widest = rd.into_iter().chain(hole_radius).max().unwrap_or(0);
        let (pw, ph) = (round(padding.w * density).max(1), round(padding.h * density).max(1));
        // Wide enough that the hole's middle is three deviations and a corner from everything that varies.
        let wide = |a: i32| i64::from(a);
        let core_x = 2 * (wide(widest) + wide(margin)) + 2 + 2 * wide(spread).abs() + 2 * wide(dx).abs();
        let core_y = 2 * (wide(widest) + wide(margin)) + 2 + 2 * wide(spread).abs() + 2 * wide(dy).abs();
        let (w, h) = (wide(pw).min(core_x), wide(ph).min(core_y));
        let pixels = (w + 2 * wide(margin)).saturating_mul(h + 2 * wide(margin));
        let min_side = w.min(h);
        let (w, h) = (w.min(i64::from(i32::MAX / 4)) as i32, h.min(i64::from(i32::MAX / 4)) as i32);
        let key = InsetKey {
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
        (InsetPlan { density, key, pw, ph, spread, min_side, work: work(pixels, margin) }, pixels)
    }
}

/// The texture of an inset shadow's plan, as `outer_texture` finds or makes one.
fn inset_texture(cache: &mut Cache, host: &mut dyn Textures, list: &mut DrawList, p: &InsetPlan, stand_in: bool) -> Option<u32> {
    if let Some(&t) = cache.inset.get(&p.key) {
        return Some(t);
    }
    if stand_in {
        if list.stand_ins == 0 {
            return None;
        }
        list.stand_ins -= 1;
    } else {
        if p.work > list.blur_budget {
            return None;
        }
        list.blur_budget -= p.work;
    }
    let k = p.key;
    let name = format!(
        "box-shadow-inset:{}x{}:{}:{:08x}:{}:{}:{}:{}:{}:{}",
        k.width,
        k.height,
        radii_name(k.radius),
        k.sigma,
        k.margin,
        k.hole_x,
        k.hole_y,
        k.hole_width,
        k.hole_height,
        radii_name(k.hole_radius)
    );
    let sigma = f32::from_bits(k.sigma);
    let t = host.texture(&name, k.width as u32, k.height as u32, &mut || make_inset(&k, sigma, k.margin));
    if t != 0 {
        cache.inset.insert(k, t);
    }
    Some(t)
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

/// `rounded_coverage` with each corner rounded by its own radius (top-left, top-right, bottom-right, bottom-left): the
/// rounded rectangle is where every corner's square that holds the pixel lets it be (all alike: `rounded_coverage`).
fn corner_coverage(x: i32, y: i32, width: i32, height: i32, radii: [i32; 4]) -> f32 {
    if radii.iter().all(|&r| r == radii[0]) {
        return rounded_coverage(x, y, width, height, radii[0]);
    }
    if width <= 0 || height <= 0 || x < 0 || y < 0 || x >= width || y >= height {
        return 0.0;
    }
    let (px, py, w, h) = (x as f32 + 0.5, y as f32 + 0.5, width as f32, height as f32);
    let mut coverage = 1.0f32;
    for (corner, &radius) in radii.iter().enumerate() {
        if radius <= 0 {
            continue;
        }
        let r = radius as f32;
        let left = corner == 0 || corner == 3;
        let (cx, cy) = (if left { r } else { w - r }, if corner < 2 { r } else { h - r });
        let inside = (if left { px < cx } else { px > cx }) && (if corner < 2 { py < cy } else { py > cy });
        if inside {
            let d = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt() - r;
            coverage = coverage.min((0.5 - d).clamp(0.0, 1.0));
        }
    }
    coverage
}

/// A shape's radii in whole device pixels: alike, as large as half its smaller side at most (as they always were); else
/// fitted to its sides together (CSS Backgrounds 3 §5.5), each rounded up.
fn device_radii(radii: Corners, shape: Rect, scale: f32) -> [i32; 4] {
    if radii.iter().all(|&r| r == radii[0]) {
        return [(radii[0].min(shape.w.min(shape.h) / 2.0) * scale).ceil() as i32; 4];
    }
    fit_corners(radii, shape.w, shape.h).map(|r| (r * scale).ceil() as i32)
}

/// A texture's name for its radii: one number when they are alike (the name it always had), else the four.
fn radii_name(r: [i32; 4]) -> String {
    if r.iter().all(|&v| v == r[0]) { r[0].to_string() } else { format!("{},{},{},{}", r[0], r[1], r[2], r[3]) }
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
fn make_outer(width: i32, height: i32, radii: [i32; 4], sigma: f32, margin: i32) -> Vec<u8> {
    let (w, h) = ((width + 2 * margin) as usize, (height + 2 * margin) as usize);
    let m = margin as usize;
    let mut coverage = vec![0f32; w * h];
    for y in 0..height {
        for x in 0..width {
            // Distance into a corner's circle (only near the corners), else fully inside.
            coverage[(y as usize + m) * w + x as usize + m] = corner_coverage(x, y, width, height, radii);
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
                1.0 - corner_coverage(x - margin - k.hole_x, y - margin - k.hole_y, k.hole_width, k.hole_height, k.hole_radius);
        }
    }
    if !exact(i64::from(bw) * i64::from(bh), margin) {
        blur_boxes(&mut value, bw as usize, bh as usize, sigma, true);
        let mut rgba = vec![0u8; (k.width * k.height * 4) as usize];
        for y in 0..k.height {
            for x in 0..k.width {
                let a = value[((y + margin) * bw + x + margin) as usize] * corner_coverage(x, y, k.width, k.height, k.radius);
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
            let a = sum * corner_coverage(x, y, k.width, k.height, k.radius);
            let i = ((y * k.width + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&[255, 255, 255, alpha(a)]);
        }
    }
    rgba
}

/// The texture over a target of target_width by target_height device pixels at (x, y): its two halves at the ends, its
/// middle row and column stretched between them where the target is larger than the texture (the C# `Nine`).
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn nine(list: &mut DrawList, t: &Outer, x: f32, y: f32, target_width: i32, target_height: i32, scale: f32, rgba: u32, keep: Option<&[Rect]>, cut: Option<[f32; 4]>) {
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
            slice(list, t.id, r, Rect::new(column.2, row.2, column.3 - column.2, row.3 - row.2), rgba, keep, cut);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host that numbers the textures it is asked to make.
    #[derive(Default)]
    struct Count(u32);

    impl Textures for Count {
        fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
            make();
            self.0 += 1;
            self.0
        }
    }

    fn shadow(blur: f64) -> Shadow {
        Shadow { x: 0.0, y: 0.0, blur, spread: 0.0, rgba: Some(0x0000_00FF), inset: false }
    }

    #[test]
    fn a_textures_work_is_its_pixels_times_its_kernel_or_its_boxes() {
        assert_eq!(work(100, 5), 100 * (11 * 2 + PIXEL_TAPS));
        assert_eq!(work(10_252_804, 1596), 10_252_804 * (BOX_TAPS + PIXEL_TAPS));
        assert_eq!(work(-4, 3), 0);
    }

    #[test]
    fn a_plan_over_a_budget_is_lowered_within_it_and_one_within_kept() {
        let shape = Rect::new(0.0, 0.0, 10.0, 10.0);
        let (full, cost) = OuterPlan::at(shape, [0.0; 4], 532.0, 1.0);
        assert!(cost > BLUR_WORK_PER_FRAME);
        let lowered = within(1.0, BLUR_WORK_PER_FRAME, |d| OuterPlan::at(shape, [0.0; 4], 532.0, d));
        assert!(lowered.work <= BLUR_WORK_PER_FRAME && lowered.density < 1.0, "{} taps at {}", lowered.work, lowered.density);
        assert!(lowered.work > BLUR_WORK_PER_FRAME / 4, "not lowered further than it needs: {}", lowered.work);
        let small = within(1.0, BLUR_WORK_PER_FRAME, |d| OuterPlan::at(shape, [0.0; 4], 4.0, d));
        assert!(small.density == 1.0 && small.key == OuterPlan::at(shape, [0.0; 4], 4.0, 1.0).0.key);
        assert!(full.key != lowered.key);
    }

    #[test]
    fn a_frame_spends_its_budget_once_a_texture_and_then_draws_stand_ins() {
        let (mut cache, mut host, mut list) = (Cache::default(), Count::default(), DrawList::new());
        let box_ = |k: f32| Rect::new(0.0, 0.0, 40.0 + k, 30.0);
        // A card shadow: made, its taps spent; the same again: from the cache, nothing spent.
        assert!(!paint_outer(&mut cache, &mut host, &mut list, box_(0.0), [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false));
        let spent = BLUR_WORK_PER_FRAME - list.blur_budget;
        let (plan, _) = OuterPlan::at(box_(0.0), [0.0; 4], 10.0, 1.0);
        assert_eq!(spent, plan.work);
        assert!(!paint_outer(&mut cache, &mut host, &mut list, box_(0.0), [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false));
        assert_eq!(BLUR_WORK_PER_FRAME - list.blur_budget, spent);
        assert_eq!(host.0, 1);
        // Nothing left: a new shadow is a stand-in (pending), a stand-in fewer; none left: not drawn at all.
        list.blur_budget = 0;
        let items = list.items.len();
        assert!(paint_outer(&mut cache, &mut host, &mut list, box_(1.0), [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false));
        assert_eq!(list.stand_ins, STAND_INS_PER_FRAME - 1);
        assert!(list.items.len() > items, "drawn from its stand-in");
        list.stand_ins = 0;
        let items = list.items.len();
        assert!(paint_outer(&mut cache, &mut host, &mut list, box_(2.0), [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false));
        assert_eq!(list.items.len(), items, "no stand-in left: not drawn this frame");
        // A new frame: the budget and the stand-ins back; the waiting shadow made.
        list.clear();
        assert_eq!((list.blur_budget, list.stand_ins), (BLUR_WORK_PER_FRAME, STAND_INS_PER_FRAME));
        assert!(!paint_outer(&mut cache, &mut host, &mut list, box_(2.0), [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false));
    }

    #[test]
    fn an_inset_shadow_spends_the_same_budget() {
        let (mut cache, mut host, mut list) = (Cache::default(), Count::default(), DrawList::new());
        let inset = Shadow { inset: true, ..shadow(16.0) };
        let padding = Rect::new(0.0, 0.0, 60.0, 40.0);
        assert!(!paint_inset(&mut cache, &mut host, &mut list, padding, [0.0; 4], std::slice::from_ref(&inset), 1.0));
        assert!(list.blur_budget < BLUR_WORK_PER_FRAME);
        list.blur_budget = 0;
        let other = Shadow { blur: 18.0, ..inset };
        assert!(paint_inset(&mut cache, &mut host, &mut list, padding, [0.0; 4], &[other], 1.0));
        assert_eq!(list.stand_ins, STAND_INS_PER_FRAME - 1);
    }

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
        let rgba = make_outer(20, 20, [0; 4], 2.0, 6);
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
        let exact_rgba = make_outer(width, width, [0; 4], sigma, margin);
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
        assert_eq!(around(hole, [0.0; 4], Rect::new(0.0, 0.0, 40.0, 40.0)).count, 4);
        let parts = around(hole, [4.0; 4], Rect::new(0.0, 0.0, 40.0, 40.0));
        assert_eq!(parts.count, 8);
        let area: f32 = parts.as_slice().iter().map(|r| r.w * r.h).sum();
        assert_eq!(area, 40.0 * 40.0 - 20.0 * 20.0 + 4.0 * 16.0, "all around the box and its corners, nothing twice");
        // A slice over the box: only its parts outside, its texture coordinates cut with them.
        let mut list = DrawList::new();
        slice(&mut list, 5, Rect::new(0.0, 0.0, 40.0, 20.0), Rect::new(0.0, 0.0, 1.0, 0.5), 0xFF, Some(around(hole, [0.0; 4], Rect::new(0.0, 0.0, 40.0, 40.0)).as_slice()), None);
        let rects: Vec<(Rect, Rect)> = list.items.iter().map(|i| (i.rect, i.uv)).collect();
        assert_eq!(rects.len(), 3, "above, left and right of the box: {rects:?}");
        assert_eq!(rects[0], (Rect::new(0.0, 0.0, 40.0, 10.0), Rect::new(0.0, 0.0, 1.0, 0.25)));
        assert_eq!(rects[1], (Rect::new(0.0, 10.0, 10.0, 10.0), Rect::new(0.0, 0.25, 0.25, 0.25)));
    }

    #[test]
    fn an_inset_texture_is_clear_in_its_hole() {
        let k = InsetKey { width: 30, height: 30, radius: [0; 4], hole_x: 4, hole_y: 4, hole_width: 30, hole_height: 30, hole_radius: [0; 4], sigma: 1.5f32.to_bits(), margin: 5 };
        let rgba = make_inset(&k, 1.5, 5);
        let at = |x: usize, y: usize| rgba[(y * 30 + x) * 4 + 3];
        assert_eq!(at(0, 0), 255, "the shadow at the top left, outside the moved hole");
        assert_eq!(at(25, 25), 0, "none in the hole's middle");
    }
}
