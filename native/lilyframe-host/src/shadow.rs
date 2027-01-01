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
//! A box's corners may be ellipses (a radius across and a radius down: `border-radius: 50%` of a box that is not
//! square, `40px / 20px`): its shadows' shapes, their holes and the curve an outer shadow is left out of then take
//! both (`paint_outer_xy`, `paint_inset_xy`); circles keep the textures, the names and the arithmetic they had.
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

use crate::draw::{fit_corners, fit_corners_xy, Corners, DrawList, Rect, Shape};
use crate::scrollbar::Textures;
use lilyframe_compiler::node::Shadow;
use std::collections::HashMap;

/// Skia's largest blur deviation (SkBlurMask's kMAX_BLUR_SIGMA, in device pixels): a larger one is drawn at it.
const MAX_SIGMA: f32 = 532.0;
/// The largest texture a shadow is made of, in pixels (its blurred corners and edges; its middle stretches): a shadow
/// whose texture would be larger (a huge rounded box, a hostile page) is drawn as its shape over and over, each less far
/// (`steps`).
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
    #[cfg(test)]
    fn at(shape: Rect, r: Corners, sigma: f32, density: f32) -> (OuterPlan, u64) {
        Self::at_xy(shape, r, r, sigma, density)
    }

    /// `r` the shape's radii across, `ry` down (the same for circles).
    fn at_xy(shape: Rect, r: Corners, ry: Corners, sigma: f32, density: f32) -> (OuterPlan, u64) {
        let margin = (3.0 * sigma * density).ceil() as i32;
        let (rd, rdy) = device_radii_xy(r, ry, shape, density);
        let (core_x, core_y) = cores(rd, rdy, margin);
        let (tw, th) = (round(shape.w * density).max(1), round(shape.h * density).max(1));
        let (w, h) = (i64::from(tw).min(core_x), i64::from(th).min(core_y));
        let pixels = (w + 2 * i64::from(margin)).saturating_mul(h + 2 * i64::from(margin));
        let s = sigma * density;
        let key = OuterKey { width: w as i32, height: h as i32, radius: rd, radius_y: rdy, sigma: s.to_bits(), margin };
        let plan = OuterPlan { density, key, tw, th, work: work(pixels, margin) };
        (plan, plan.work)
    }
}

/// The texture of an outer shadow's plan: the cache's, else made within the frame's budget (`stand_in`: within its
/// stand-ins); None when the frame has no room for it.
fn outer_texture(cache: &mut Cache, host: &mut dyn Textures, list: &mut DrawList, p: &OuterPlan, stand_in: bool) -> Option<u32> {
    let frame = cache.frame;
    if let Some(e) = cache.outer.get_mut(&p.key) {
        e.used = frame;
        return Some(e.texture);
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
    let name = format!("box-shadow#{}:{w}x{h}:{}:{:08x}:{}", cache.id, radii_name_xy(k.radius, k.radius_y), k.sigma, k.margin);
    cache.wanted(&name);
    let t = host.texture(&name, (w + 2 * k.margin) as u32, (h + 2 * k.margin) as u32, &mut || make_outer(w, h, k.radius, k.radius_y, s, k.margin));
    if t != 0 {
        let pixels = ((w + 2 * k.margin) as u64) * ((h + 2 * k.margin) as u64);
        cache.pixels += pixels;
        cache.outer.insert(k, Entry { texture: t, name, pixels, used: frame });
    }
    Some(t)
}

/// An outer shadow's texture: its shape's size and corner in device pixels, its deviation (bit for bit) and margin.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct OuterKey {
    width: i32,
    height: i32,
    /// Top-left, top-right, bottom-right, bottom-left: each corner's radius across.
    radius: [i32; 4],
    /// And down (the same for a circle).
    radius_y: [i32; 4],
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
    radius_y: [i32; 4],
    hole_x: i32,
    hole_y: i32,
    hole_width: i32,
    hole_height: i32,
    hole_radius: [i32; 4],
    hole_radius_y: [i32; 4],
    sigma: u32,
    margin: i32,
}

/// The view's shadow textures by what they hold: the host asked once for each (`Textures::texture`, under a key made
/// then), found again without a string or an allocation.
///
/// A texture's name is the view's own (`id`, a number no other cache of the process has): the host keeps its textures by
/// name, a page and its iframes paint with the same host, and a name shared between two views let one's cache give
/// back a texture the other went on drawing (E1 of shadow-cache-evict's short check: a use after free, a page drawing
/// 12 items a frame with a texture its iframe had returned).
///
/// Nothing is given back while a frame is being made: the names to return wait in `returned`, which a page's cache
/// shares with its iframes' (`share_returns`), and only the page's own cache, at the start of its frame, tells the host
/// (`forget_texture`): an iframe's frame starts in the middle of its page's, whose list is not drawn yet. A cache that
/// goes (an iframe removed or navigated) leaves its names there too (M2: 200 views gone left 130 M pixels with the
/// host).
pub struct Cache {
    outer: HashMap<OuterKey, Entry>,
    inset: HashMap<InsetKey, Entry>,
    /// The frames counted (`begin_frame`), and the pixels the textures kept hold.
    frame: u64,
    pixels: u64,
    id: u64,
    /// The names to give back to the host, and whether another cache does it (an iframe's: its page's).
    returned: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
    nested: bool,
}

impl Default for Cache {
    fn default() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Cache {
            outer: HashMap::new(),
            inset: HashMap::new(),
            frame: 0,
            pixels: 0,
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            returned: Default::default(),
            nested: false,
        }
    }
}

impl Drop for Cache {
    fn drop(&mut self) {
        let mut returned = self.returned.borrow_mut();
        returned.extend(self.outer.drain().map(|(_, e)| e.name));
        returned.extend(self.inset.drain().map(|(_, e)| e.name));
    }
}

/// A texture kept: its host's id and name (to give it back), its pixels, the last frame that drew it.
struct Entry {
    texture: u32,
    name: String,
    pixels: u64,
    used: u64,
}

/// The most pixels the shadow textures kept may hold (64 MB of RGBA): past them, the least recently drawn are given
/// back, but none the frame before drew (what a page shows at once may hold more).
pub const MAX_CACHED_PIXELS: u64 = 16 << 20;
/// The frames a shadow texture is kept without being drawn (about 3 s at 60 frames a second).
pub const MAX_IDLE_FRAMES: u64 = 180;

impl Cache {
    /// A new frame: the textures no frame drew for `MAX_IDLE_FRAMES`, then the least recently drawn while they hold more
    /// than `MAX_CACHED_PIXELS`, given back (`returned`; the page's own cache then tells the host,
    /// `Textures::forget_texture`). The short check of shadow-blur-budget: sixty sizes of a window kept 1,037 textures
    /// (65 M pixels) for good. A texture the frame before drew is never given back: it would be made again at once, a
    /// texture a frame for ever when what is in view holds more than the bound (M1: 40 large blurs in view never
    /// settled).
    pub fn begin_frame(&mut self, host: &mut dyn Textures) {
        self.frame += 1;
        let frame = self.frame;
        let idle = |e: &Entry| e.used + MAX_IDLE_FRAMES < frame;
        if self.outer.values().any(idle) || self.inset.values().any(idle) || self.pixels > MAX_CACHED_PIXELS {
            let mut gone: Vec<Entry> = Vec::new();
            self.outer.retain(|_, e| !idle(e) || {
                gone.push(Entry { texture: e.texture, name: std::mem::take(&mut e.name), pixels: e.pixels, used: e.used });
                false
            });
            self.inset.retain(|_, e| !idle(e) || {
                gone.push(Entry { texture: e.texture, name: std::mem::take(&mut e.name), pixels: e.pixels, used: e.used });
                false
            });
            for e in gone {
                self.pixels -= e.pixels;
                self.returned.borrow_mut().push(e.name);
            }
            // (Not drawn by the frame before: `used` is then that frame's number, one less than this one's.)
            let unused = |e: &Entry| e.used + 1 < frame;
            while self.pixels > MAX_CACHED_PIXELS {
                let oldest_outer = self.outer.iter().filter(|(_, e)| unused(e)).min_by_key(|(_, e)| e.used).map(|(k, e)| (*k, e.used));
                let oldest_inset = self.inset.iter().filter(|(_, e)| unused(e)).min_by_key(|(_, e)| e.used).map(|(k, e)| (*k, e.used));
                let e = match (oldest_outer, oldest_inset) {
                    (Some((k, a)), Some((_, b))) if a <= b => self.outer.remove(&k),
                    (_, Some((k, _))) => self.inset.remove(&k),
                    (Some((k, _)), None) => self.outer.remove(&k),
                    (None, None) => break,
                };
                if let Some(e) = e {
                    self.pixels -= e.pixels;
                    self.returned.borrow_mut().push(e.name);
                }
            }
        }
        if !self.nested {
            self.give_back(host);
        }
    }

    /// The names waiting are given back to the host: by the page's cache at the start of its frame (no list being made
    /// draws them), and by whoever ends a view for good (`View::release`).
    pub fn give_back(&mut self, host: &mut dyn Textures) {
        let names = std::mem::take(&mut *self.returned.borrow_mut());
        for name in &names {
            host.forget_texture(name);
        }
    }

    /// Every texture kept is given back (the view is going, nothing draws them any more): at once by a page's cache,
    /// at its page's next frame by an iframe's.
    pub fn release(&mut self, host: &mut dyn Textures) {
        let mut names: Vec<String> = self.outer.drain().map(|(_, e)| e.name).collect();
        names.extend(self.inset.drain().map(|(_, e)| e.name));
        self.pixels = 0;
        self.returned.borrow_mut().extend(names);
        if !self.nested {
            self.give_back(host);
        }
    }

    /// The memory budget's releaser: the textures the last frame did not draw given back (as `release`, but those on
    /// screen kept: given back, they were made again at the next frame, and the driver kept both). Returns their pixels.
    pub fn release_undrawn(&mut self, host: &mut dyn Textures) -> u64 {
        let frame = self.frame;
        let mut gone: Vec<(String, u64)> = Vec::new();
        let mut drawn = |e: &mut Entry| {
            e.used >= frame || {
                gone.push((std::mem::take(&mut e.name), e.pixels));
                false
            }
        };
        self.outer.retain(|_, e| drawn(e));
        self.inset.retain(|_, e| drawn(e));
        let pixels: u64 = gone.iter().map(|(_, p)| p).sum();
        self.pixels -= pixels;
        self.returned.borrow_mut().extend(gone.into_iter().map(|(n, _)| n));
        if !self.nested {
            self.give_back(host);
        }
        pixels
    }

    /// An iframe's cache gives its names back through its page's (`page`): what it had waiting moves there.
    pub fn share_returns(&mut self, page: &Cache) {
        if std::rc::Rc::ptr_eq(&self.returned, &page.returned) {
            return;
        }
        let waiting = std::mem::take(&mut *self.returned.borrow_mut());
        page.returned.borrow_mut().extend(waiting);
        self.returned = page.returned.clone();
        self.nested = true;
    }

    /// A name about to be asked of the host again is no longer to be given back (a texture returned, then wanted before
    /// the host was told: the host still has it under that name).
    fn wanted(&mut self, name: &str) {
        self.returned.borrow_mut().retain(|n| n != name);
    }

    /// The textures kept and their pixels.
    pub fn held(&self) -> (usize, u64) {
        (self.outer.len() + self.inset.len(), self.pixels)
    }

    /// The names waiting to be given back.
    pub fn waiting(&self) -> usize {
        self.returned.borrow().len()
    }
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
    let parts = around_parts(hole, radii, radii, extent);
    let mut out = Few { items: [Rect::default(); 8], count: parts.count };
    for (i, p) in parts.as_slice().iter().enumerate() {
        out.items[i] = p.0;
    }
    out
}

/// A box's corner as its shadow is left out of it: its radius across, its radius down, and which (top-left, top-right,
/// bottom-right, bottom-left).
type Curve = (f32, f32, usize);

/// `around`, each part with its corner's radii when it is a corner's square (None for a band): in a corner's square the
/// shadow shows only outside the box's curve (`outside_curve`). An elliptical corner's is a rectangle, its radius across
/// by its radius down (`radii_y`: the same as `radii` for circles).
fn around_parts(hole: Rect, radii: Corners, radii_y: Corners, extent: Rect) -> Few<(Rect, Option<Curve>), 8> {
    let (x0, y0, x1, y1) = (extent.x, extent.y, extent.x + extent.w, extent.y + extent.h);
    let (hx1, hy1) = (hole.x + hole.w, hole.y + hole.h);
    // Each corner's square: alike, as large as half the hole at most (as before); else fitted to its sides together.
    let (r, ry) = if radii != radii_y {
        fit_corners_xy(radii, radii_y, hole.w, hole.h)
    } else if radii.iter().all(|&v| v == radii[0]) {
        let r = [radii[0].min(hole.w / 2.0).min(hole.h / 2.0).max(0.0); 4];
        (r, r)
    } else {
        let r = fit_corners(radii, hole.w, hole.h);
        (r, r)
    };
    let all = [
        (Rect::new(x0, y0, x1 - x0, hole.y - y0), None),
        (Rect::new(x0, hy1, x1 - x0, y1 - hy1), None),
        (Rect::new(x0, hole.y, hole.x - x0, hole.h), None),
        (Rect::new(hx1, hole.y, x1 - hx1, hole.h), None),
        (Rect::new(hole.x, hole.y, r[0], ry[0]), Some((r[0], ry[0], 0))),
        (Rect::new(hx1 - r[1], hole.y, r[1], ry[1]), Some((r[1], ry[1], 1))),
        (Rect::new(hole.x, hy1 - ry[3], r[3], ry[3]), Some((r[3], ry[3], 3))),
        (Rect::new(hx1 - r[2], hy1 - ry[2], r[2], ry[2]), Some((r[2], ry[2], 2))),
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
fn outside_curve(list: &mut DrawList, hole: Rect, (r, ry, corner): Curve) {
    let x = if corner == 0 || corner == 3 { hole.x } else { hole.x + hole.w - 2.0 * r };
    let y = if corner < 2 { hole.y } else { hole.y + hole.h - 2.0 * ry };
    list.push_mask_layer();
    if r == ry {
        list.ring(Rect::new(x - r, y - r, 4.0 * r, 4.0 * r), 0xFFFF_FFFF, r, 2.0 * r);
    } else {
        // An ellipse: the ring as a shape (a list that has elliptical corners draws them), as wide as the radius each way,
        // so that its inside is the box's curve.
        let ring = Shape { rx: [2.0 * r; 4], ry: [2.0 * ry; 4], widths: [ry, r, ry, r], ..Shape::default() };
        list.shape(Rect::new(x - r, y - ry, 4.0 * r, 4.0 * ry), 0xFFFF_FFFF, ring, 0);
    }
    list.begin_masked_content();
    list.push_isolated_layer(1.0, None);
}

/// The box `hole`'s corner `corner` (top-left, top-right, bottom-right, bottom-left) rounded by `r` as the ellipse a cut
/// shape leaves out (`DrawList::cut_shape`): `[x, y, rx, ry]`, its centre that corner moved in by the radius.
fn curve(hole: Rect, (r, ry, corner): Curve) -> [f32; 4] {
    let x = if corner == 0 || corner == 3 { hole.x + r } else { hole.x + hole.w - r };
    let y = if corner < 2 { hole.y + ry } else { hole.y + hole.h - ry };
    [x, y, r, ry]
}

/// How a translucent box's corner's square shows its shadow outside the box's curve: one cut shape a piece where the
/// renderer draws them (no layer at all: a page of five thousand such boxes made ten thousand layers), turned by a matrix too for the
/// slices of a texture, `sliced` (nine cards turned by half a degree took the card 3.7 ms of each frame, and the ninth had no mask left), else a mask of the
/// frame's (`DrawList::take_mask`, the rounded clips' budget), else, past it, the square whole (the shadow under the
/// box's corner too, as before the curve was left out).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Corner {
    Cut([f32; 4]),
    Masked,
    Whole,
}

fn corner_way(list: &mut DrawList, hole: Rect, part: Rect, c: Curve, sliced: bool) -> Corner {
    let turned = list.has_matrix();
    if list.cut_shapes && (!turned || sliced && list.turned_cuts && list.tilt(list.matrix_now()).is_none()) {
        Corner::Cut(curve(hole, c))
    } else if list.raw_clips.is_none() && !list.reaches(part, 1.0, (1.0, 1.0)) {
        // (Out of sight: no mask of the frame's spent on it. A list to be scrolled as it is may bring it in.)
        Corner::Whole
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
    paint_outer_xy(cache, host, list, rect, radii, radii, shadows, current, scale, clip_out)
}

/// `paint_outer` for a box whose corners may be ellipses: `radii` across and `radii_y` down (a corner with no radius
/// one way is square). The shadow's shape takes both, grown by the spread each way; so do its texture (its corners'
/// rectangles and a middle to stretch each way) and the curve it is left out of.
#[allow(clippy::too_many_arguments)]
pub fn paint_outer_xy(
    cache: &mut Cache,
    host: &mut dyn Textures,
    list: &mut DrawList,
    rect: Rect,
    radii: Corners,
    radii_y: Corners,
    shadows: &[Shadow],
    current: u32,
    scale: f32,
    clip_out: bool,
) -> bool {
    if disabled() {
        return false;
    }
    let scale = if scale.is_finite() { scale.clamp(1.0, 16.0) } else { 1.0 };
    let (radii, radii_y) = squared(radii, radii_y);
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
        let grown = |radius: f32| if radius > 0.0 { (radius + spread).max(0.0) } else { 0.0 };
        let (r, ry) = squared(radii.map(grown), radii_y.map(grown));
        let sigma = (shadow.blur as f32 / 2.0).min(MAX_SIGMA / scale);
        let margin = (3.0 * sigma * scale).ceil() as i32;
        let (rd, rdy) = device_radii_xy(r, ry, shape, scale);
        let (core_x, core_y) = cores(rd, rdy, margin);
        let (tw, th) = (round(shape.w * scale).max(1), round(shape.h * scale).max(1));
        let (w, h) = (i64::from(tw).min(core_x), i64::from(th).min(core_y));
        let too_large = (w + 2 * i64::from(margin)) * (h + 2 * i64::from(margin)) > MAX_TEXTURE_PIXELS;
        if sigma * scale < 0.1 || too_large || !drawable(shape, scale) {
            let blurred = sigma * scale >= 0.1 && drawable(shape, scale);
            let steps = if blurred { steps(rgba, sigma) } else { vec![(0.0, rgba)] };
            let far = steps[0].0;
            if clip_out {
                // The rounded shape kept whole, drawn through each part around the box (in a corner's square, outside its
                // curve only).
                for &(k, corner) in around_parts(rect, radii, radii_y, grown_by(shape, far)).as_slice() {
                    let way = corner.map_or(Corner::Whole, |c| corner_way(list, rect, k, c, false));
                    if let Corner::Cut(cut) = way {
                        for &(by, rgba) in &steps {
                            let (at, r, ry) = (grown_by(shape, by), r.map(|v| round_by(v, by)), ry.map(|v| round_by(v, by)));
                            let (fx, fy) = if r == ry { (fit_corners(r, at.w, at.h), fit_corners(r, at.w, at.h)) } else { fit_corners_xy(r, ry, at.w, at.h) };
                            list.cut_shape_xy(at, rgba, fx, fy, cut, k, None);
                        }
                        continue;
                    }
                    list.push_clip(k);
                    if let (Corner::Masked, Some(c)) = (way, corner) {
                        outside_curve(list, rect, c);
                    }
                    for &(by, rgba) in &steps {
                        list.rect_corners_xy(grown_by(shape, by), rgba, r.map(|v| round_by(v, by)), ry.map(|v| round_by(v, by)), scale);
                    }
                    if way == Corner::Masked {
                        list.pop_layer();
                        list.pop_layer();
                    }
                    list.pop_clip();
                }
            } else {
                for &(by, rgba) in &steps {
                    list.rect_corners_xy(grown_by(shape, by), rgba, r.map(|v| round_by(v, by)), ry.map(|v| round_by(v, by)), scale);
                }
            }
            continue;
        }
        // At the screen's density, or lower for a texture that alone costs more than a frame's budget; not made yet
        // and past this frame's budget: a stand-in for this frame, the view asked for another.
        let plan = within(scale, BLUR_WORK_PER_FRAME, |d| OuterPlan::at_xy(shape, r, ry, sigma, d));
        let (p, texture) = match outer_texture(cache, host, list, &plan, false) {
            Some(t) => (plan, t),
            None => {
                pending = true;
                let small = within(scale, STAND_IN_WORK, |d| OuterPlan::at_xy(shape, r, ry, sigma, d));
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
        let parts = around_parts(rect, radii, radii_y, Rect::new(x, y, target_width as f32 / d, target_height as f32 / d));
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
            match corner_way(list, rect, part, c, true) {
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
    paint_inset_xy(cache, host, list, padding, radii, radii, shadows, scale)
}

/// `paint_inset` for a padding box whose corners may be ellipses: `radii` across and `radii_y` down; the hole's
/// shrink with the spread each way. Returns as `paint_inset`.
#[allow(clippy::too_many_arguments)]
pub fn paint_inset_xy(
    cache: &mut Cache,
    host: &mut dyn Textures,
    list: &mut DrawList,
    padding: Rect,
    radii: Corners,
    radii_y: Corners,
    shadows: &[Shadow],
    scale: f32,
) -> bool {
    if disabled() {
        return false;
    }
    let scale = if scale.is_finite() { scale.clamp(1.0, 16.0) } else { 1.0 };
    let (radii, radii_y) = squared(radii, radii_y);
    let mut pending = false;
    for shadow in shadows.iter().rev() {
        let Some(rgba) = shadow.rgba else { continue };
        if !shadow.inset || rgba & 0xFF == 0 || !(padding.w > 0.0 && padding.h > 0.0) || !drawable(padding, scale) || !sane(shadow) {
            continue;
        }
        // No blur: the padding box less its hole, without a texture (no budget, no stand-in; the short check: a shadow that
        // hides what is under it, `inset 0 0 0 200px`, must never miss a frame). A ring when the hole is not moved, bands
        // when the box is square cornered; else the texture, as before. Only for corners all alike and circular (the ring
        // takes one radius): elliptical or differing corners take the texture.
        let alike = radii == radii_y && radii.iter().all(|&r| r == radii[0]);
        if alike && shadow.blur as f32 / 2.0 * scale < 0.1 && sharp_inset(list, padding, radii[0], shadow, rgba) {
            continue;
        }
        let (full, pixels) = InsetPlan::at(padding, radii, radii_y, shadow, scale, scale);
        if pixels > MAX_TEXTURE_PIXELS {
            // Too large a texture: a shadow without a hole (spread past the box) is the padding box filled; another is
            // not drawn.
            if 2 * i64::from(full.spread) >= full.min_side {
                if radii != radii_y {
                    let (fx, fy) = fit_corners_xy(radii, radii_y, padding.w, padding.h);
                    list.rect_corners_xy(padding, rgba, fx, fy, scale);
                    continue;
                }
                let r = radii.map(|r| r.min(padding.w.min(padding.h) / 2.0));
                list.rect_corners(padding, rgba, if r.iter().all(|&v| v == r[0]) { r } else { fit_corners(radii, padding.w, padding.h) }, scale);
            }
            continue;
        }
        let at = |d: f32| {
            let (p, _) = InsetPlan::at(padding, radii, radii_y, shadow, scale, d);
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

/// An inset shadow of no blur drawn without a texture, when it can be: the padding box filled when its hole is gone, a
/// ring (its inner corners the outer less the spread, as CSS has them) when the hole is not moved, four bands around a
/// moved hole in a square cornered box. False: none of these (a moved hole in a rounded box), drawn from its texture.
fn sharp_inset(list: &mut DrawList, padding: Rect, radius: f32, shadow: &Shadow, rgba: u32) -> bool {
    let (spread, dx, dy) = (shadow.spread as f32, shadow.x as f32, shadow.y as f32);
    let radius = radius.min(padding.w.min(padding.h) / 2.0);
    let hole = Rect::new(padding.x + dx + spread, padding.y + dy + spread, padding.w - 2.0 * spread, padding.h - 2.0 * spread);
    let (left, top) = (hole.x.max(padding.x), hole.y.max(padding.y));
    let (right, bottom) = ((hole.x + hole.w).min(padding.x + padding.w), (hole.y + hole.h).min(padding.y + padding.h));
    if hole.w <= 0.0 || hole.h <= 0.0 || right <= left || bottom <= top {
        // No hole left in the box: all of it shadowed.
        list.rect(padding, rgba, radius, None);
        return true;
    }
    if dx == 0.0 && dy == 0.0 {
        if spread > 0.0 {
            list.ring(padding, rgba, spread, radius);
        }
        return true;
    }
    if radius > 0.0 {
        return false;
    }
    let (px, py, pr, pb) = (padding.x, padding.y, padding.x + padding.w, padding.y + padding.h);
    for band in [
        Rect::new(px, py, padding.w, top - py),
        Rect::new(px, bottom, padding.w, pb - bottom),
        Rect::new(px, top, left - px, bottom - top),
        Rect::new(right, top, pr - right, bottom - top),
    ] {
        if band.w > 0.0 && band.h > 0.0 {
            list.rect(band, rgba, 0.0, None);
        }
    }
    true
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
    fn at(padding: Rect, radii: Corners, radii_y: Corners, shadow: &Shadow, scale: f32, density: f32) -> (InsetPlan, i64) {
        let deviation = shadow.blur as f32 / 2.0 * density;
        let sigma = if density == scale { deviation.min(MAX_SIGMA) } else { deviation.min(MAX_SIGMA * density / scale) };
        let margin = (3.0 * sigma).ceil() as i32;
        // (Doubles times the scale, as the C# multiplies them.)
        let spread = (shadow.spread * f64::from(density)).round_ties_even() as i32;
        let dx = (shadow.x * f64::from(density)).round_ties_even() as i32;
        let dy = (shadow.y * f64::from(density)).round_ties_even() as i32;
        let (rd, rdy) = device_radii_xy(radii, radii_y, padding, density);
        let hole_radius = rd.map(|r| (r - spread).max(0));
        let hole_radius_y = rdy.map(|r| (r - spread).max(0));
        let widest = rd.into_iter().chain(hole_radius).max().unwrap_or(0);
        let widest_y = rdy.into_iter().chain(hole_radius_y).max().unwrap_or(0);
        let (pw, ph) = (round(padding.w * density).max(1), round(padding.h * density).max(1));
        // Wide enough that the hole's middle is three deviations and a corner from everything that varies.
        let wide = |a: i32| i64::from(a);
        let core_x = 2 * (wide(widest) + wide(margin)) + 2 + 2 * wide(spread).abs() + 2 * wide(dx).abs();
        let core_y = 2 * (wide(widest_y) + wide(margin)) + 2 + 2 * wide(spread).abs() + 2 * wide(dy).abs();
        let (w, h) = (wide(pw).min(core_x), wide(ph).min(core_y));
        let pixels = (w + 2 * wide(margin)).saturating_mul(h + 2 * wide(margin));
        let min_side = w.min(h);
        let (w, h) = (w.min(i64::from(i32::MAX / 4)) as i32, h.min(i64::from(i32::MAX / 4)) as i32);
        let key = InsetKey {
            width: w,
            height: h,
            radius: rd,
            radius_y: rdy,
            hole_x: dx + spread,
            hole_y: dy + spread,
            hole_width: w - 2 * spread,
            hole_height: h - 2 * spread,
            hole_radius,
            hole_radius_y,
            sigma: sigma.to_bits(),
            margin,
        };
        (InsetPlan { density, key, pw, ph, spread, min_side, work: work(pixels, margin) }, pixels)
    }
}

/// The texture of an inset shadow's plan, as `outer_texture` finds or makes one.
fn inset_texture(cache: &mut Cache, host: &mut dyn Textures, list: &mut DrawList, p: &InsetPlan, stand_in: bool) -> Option<u32> {
    let frame = cache.frame;
    if let Some(e) = cache.inset.get_mut(&p.key) {
        e.used = frame;
        return Some(e.texture);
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
        "box-shadow-inset#{}:{}x{}:{}:{:08x}:{}:{}:{}:{}:{}:{}",
        cache.id,
        k.width,
        k.height,
        radii_name_xy(k.radius, k.radius_y),
        k.sigma,
        k.margin,
        k.hole_x,
        k.hole_y,
        k.hole_width,
        k.hole_height,
        radii_name_xy(k.hole_radius, k.hole_radius_y)
    );
    cache.wanted(&name);
    let sigma = f32::from_bits(k.sigma);
    let t = host.texture(&name, k.width as u32, k.height as u32, &mut || make_inset(&k, sigma, k.margin));
    if t != 0 {
        let pixels = (k.width as u64) * (k.height as u64);
        cache.pixels += pixels;
        cache.inset.insert(k, Entry { texture: t, name, pixels, used: frame });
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

/// `corner_coverage` for corners that may be ellipses (`radii` across, `radii_y` down; all circles: `corner_coverage`).
/// In a corner's rectangle the pixel is as far inside as its distance to the ellipse says, taken along the ellipse's
/// gradient (first order; exact on a circle).
fn corner_coverage_xy(x: i32, y: i32, width: i32, height: i32, radii: [i32; 4], radii_y: [i32; 4]) -> f32 {
    if radii == radii_y {
        return corner_coverage(x, y, width, height, radii);
    }
    if width <= 0 || height <= 0 || x < 0 || y < 0 || x >= width || y >= height {
        return 0.0;
    }
    let (px, py, w, h) = (x as f32 + 0.5, y as f32 + 0.5, width as f32, height as f32);
    let mut coverage = 1.0f32;
    for corner in 0..4 {
        // (No radius one way: a square corner.)
        if radii[corner] <= 0 || radii_y[corner] <= 0 {
            continue;
        }
        let (a, b) = (radii[corner] as f32, radii_y[corner] as f32);
        let (left, top) = (corner == 0 || corner == 3, corner < 2);
        let (cx, cy) = (if left { a } else { w - a }, if top { b } else { h - b });
        let inside = (if left { px < cx } else { px > cx }) && (if top { py < cy } else { py > cy });
        if inside {
            let (dx, dy) = ((px - cx) / a, (py - cy) / b);
            let (s, g) = ((dx * dx + dy * dy).sqrt(), ((dx / a) * (dx / a) + (dy / b) * (dy / b)).sqrt());
            if g > 0.0 {
                coverage = coverage.min((0.5 - (s - 1.0) * s / g).clamp(0.0, 1.0));
            }
        }
    }
    coverage
}

/// Radii across and down as a shadow takes them: none negative nor out of any float, and a corner with no radius one
/// way square (none the other way either).
fn squared(rx: Corners, ry: Corners) -> (Corners, Corners) {
    let clean = |r: f32| if r.is_finite() { r.max(0.0) } else { 0.0 };
    let (mut x, mut y) = (rx.map(clean), ry.map(clean));
    for i in 0..4 {
        if x[i] == 0.0 || y[i] == 0.0 {
            (x[i], y[i]) = (0.0, 0.0);
        }
    }
    (x, y)
}

/// The most shapes a blur is drawn by (`steps`): 48 of them step by five 255ths at most, a 255th for a shadow of 0.19.
const MOST_STEPS: u32 = 48;

/// A blur of deviation `sigma` around a shape whose curves are far wider: how far its edge is moved, and the colour it is
/// filled with there, the farthest first. Laid one over the other they are the Gaussian's fall across a straight edge,
/// half of the colour at the shape's own. (What a texture of a shape's corners cannot hold: dreamnetwork.cloud's hill, a
/// circle of 12 800 px with shadows of 4 to 24.)
fn steps(rgba: u32, sigma: f32) -> Vec<(f32, u32)> {
    let whole = rgba & 0xFF;
    let count = whole.clamp(1, MOST_STEPS);
    let mut out = Vec::with_capacity(count as usize);
    let mut under = 0.0f64;
    for i in 0..count {
        // The edge where the fall is half way through the step, and what the shapes under it already cover.
        let part = (f64::from(i) + 0.5) / f64::from(count);
        let wanted = f64::from(whole) / 255.0 * f64::from(i + 1) / f64::from(count);
        let alpha = ((wanted - under) / (1.0 - under).max(1e-6) * 255.0).round().clamp(0.0, 255.0);
        if alpha > 0.0 {
            under += (1.0 - under) * alpha / 255.0;
            out.push((-sigma * quantile(part) as f32, rgba & !0xFF | alpha as u32));
        }
    }
    if out.is_empty() {
        out.push((0.0, rgba));
    }
    out
}

/// The standard normal's quantile of `p`, strictly between 0 and 1 (Abramowitz and Stegun 26.2.23: within 4.5e-4).
fn quantile(p: f64) -> f64 {
    let t = (-2.0 * p.min(1.0 - p).ln()).sqrt();
    let z = t - (2.515_517 + 0.802_853 * t + 0.010_328 * t * t) / (1.0 + 1.432_788 * t + 0.189_269 * t * t + 0.001_308 * t * t * t);
    if p < 0.5 { -z } else { z }
}

/// `shape` with its edges moved out by `by` (in when negative, to nothing at the least).
fn grown_by(shape: Rect, by: f32) -> Rect {
    let (w, h) = ((shape.w + 2.0 * by).max(0.0), (shape.h + 2.0 * by).max(0.0));
    Rect::new(shape.x + (shape.w - w) / 2.0, shape.y + (shape.h - h) / 2.0, w, h)
}

/// A corner's radius with its edges moved so (a square corner stays square).
fn round_by(radius: f32, by: f32) -> f32 {
    if radius > 0.0 { (radius + by).max(0.0) } else { 0.0 }
}

/// The least an outer shadow's texture holds each way: its two widest corners and their margins, and a middle to
/// stretch (across: by the radii across; down: by the radii down).
fn cores(rd: [i32; 4], rdy: [i32; 4], margin: i32) -> (i64, i64) {
    let core = |r: [i32; 4]| 2 * (i64::from(r.into_iter().max().unwrap_or(0)) + i64::from(margin)) + 2;
    (core(rd), core(rdy))
}

/// `device_radii` for corners that may be ellipses: across and down, fitted to the shape's sides together; circles as
/// `device_radii` has them.
fn device_radii_xy(rx: Corners, ry: Corners, shape: Rect, scale: f32) -> ([i32; 4], [i32; 4]) {
    if rx == ry {
        let d = device_radii(rx, shape, scale);
        return (d, d);
    }
    let (x, y) = fit_corners_xy(rx, ry, shape.w, shape.h);
    (x.map(|r| (r * scale).ceil() as i32), y.map(|r| (r * scale).ceil() as i32))
}

/// `radii_name` for corners that may be ellipses: the radii across, a slash, the radii down; circles keep the name they
/// always had.
fn radii_name_xy(r: [i32; 4], ry: [i32; 4]) -> String {
    if r == ry { radii_name(r) } else { format!("{}/{}", radii_name(r), radii_name(ry)) }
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

/// The coverage of a rounded shape `width` by `height` at the pixels `from`, `from + 1`... of its row `y`
/// (`corner_coverage_xy` at each): only what its corners reach is worked out, the rest is covered whole or not at all.
fn coverage_row(out: &mut [f32], from: i32, y: i32, width: i32, height: i32, radii: [i32; 4], radii_y: [i32; 4]) {
    if width <= 0 || !(0..height).contains(&y) {
        return out.fill(0.0);
    }
    let widest = |r: [i32; 4]| r.into_iter().max().unwrap_or(0).max(0);
    let (across, down) = (widest(radii), widest(radii_y));
    let between = y >= down && y < height - down;
    for (v, x) in out.iter_mut().zip(from..) {
        *v = if x < 0 || x >= width {
            0.0
        } else if between || x >= across && x < width - across {
            1.0
        } else {
            corner_coverage_xy(x, y, width, height, radii, radii_y)
        };
    }
}

/// A picture of `w` values a row blurred along x into `out`, each row between `margin` values before it and as many after
/// it (`values`: rows of `w + 2 * margin`). A row like the one before it is that one's again: most of a box's are.
fn blur_across(values: &[f32], w: usize, kernel: &[f32]) -> Vec<f32> {
    let wide = w + kernel.len() - 1;
    let starts: Vec<usize> = (0..kernel.len()).collect();
    let mut out = vec![0f32; values.len() / wide * w];
    for (y, row) in values.chunks_exact(wide).enumerate() {
        if y > 0 && row == &values[(y - 1) * wide..y * wide] {
            out.copy_within((y - 1) * w..y * w, y * w);
        } else {
            crate::taps::weighted(&mut out[y * w..(y + 1) * w], row, &starts, kernel);
        }
    }
    out
}

/// The blurred shape: a rounded rectangle of width by height device pixels in a margin of three deviations, its coverage
/// blurred along x then y (the C# `Make`; three boxes when the Gaussian would cost too much).
fn make_outer(width: i32, height: i32, radii: [i32; 4], radii_y: [i32; 4], sigma: f32, margin: i32) -> Vec<u8> {
    let (w, h) = ((width + 2 * margin) as usize, (height + 2 * margin) as usize);
    let m = margin as usize;
    if w == 0 || h == 0 {
        return Vec::new();
    }
    if !exact((w * h) as i64, margin) {
        let mut coverage = vec![0f32; w * h];
        for (y, row) in coverage[m * w..(h - m) * w].chunks_exact_mut(w).enumerate() {
            coverage_row(&mut row[m..w - m], 0, y as i32, width, height, radii, radii_y);
        }
        blur_boxes(&mut coverage, w, h, sigma, false);
        return coverage.iter().flat_map(|&c| [255, 255, 255, alpha(c)]).collect();
    }
    let k = kernel(sigma, margin);
    // The shape's own rows (what is over and under it is empty: its sums are not worked out), a margin more on each side.
    let (wide, rows) = (w + 2 * m, height.max(0) as usize);
    let mut coverage = vec![0f32; wide * rows];
    for (y, row) in coverage.chunks_exact_mut(wide).enumerate() {
        coverage_row(&mut row[2 * m..wide - 2 * m], 0, y as i32, width, height, radii, radii_y);
    }
    let across = blur_across(&coverage, w, &k);
    let mut rgba = vec![255u8; w * h * 4];
    let (mut line, mut starts) = (vec![0f32; w], Vec::with_capacity(k.len()));
    for (y, out) in rgba.chunks_exact_mut(w * 4).enumerate() {
        // The rows of the shape within the kernel's reach of this one: from its row `first` on, at the kernel's `from`.
        let first = y.saturating_sub(2 * m);
        let last = (y + 1).min(rows);
        let from = 2 * m + first - y;
        starts.clear();
        starts.extend((first..last).map(|r| r * w));
        crate::taps::weighted(&mut line, &across, &starts, &k[from..from + starts.len()]);
        for (pixel, &sum) in out.chunks_exact_mut(4).zip(&line) {
            pixel[3] = alpha(sum);
        }
    }
    rgba
}

/// An inset shadow over a padding box of the key's size: 1 outside the hole (also beyond the box), blurred, inside the
/// box's rounded shape only (the C# `MakeInset`).
fn make_inset(k: &InsetKey, sigma: f32, margin: i32) -> Vec<u8> {
    let (w, h, m) = (k.width.max(0) as usize, k.height.max(0) as usize, margin as usize);
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let (bw, bh) = (w + 2 * m, h + 2 * m);
    let boxes = !exact(bw as i64 * bh as i64, margin);
    // The values around the box, `side` more on each side of a row: its ends again, as far as the kernel reaches.
    let side = if boxes { 0 } else { m };
    let wide = bw + 2 * side;
    let mut value = vec![0f32; wide * bh];
    for (y, row) in value.chunks_exact_mut(wide).enumerate() {
        let own = &mut row[side..side + bw];
        coverage_row(own, -margin - k.hole_x, y as i32 - margin - k.hole_y, k.hole_width, k.hole_height, k.hole_radius, k.hole_radius_y);
        own.iter_mut().for_each(|v| *v = 1.0 - *v);
        let (first, last) = (own[0], own[bw - 1]);
        row[..side].fill(first);
        row[side + bw..].fill(last);
    }
    let across;
    let kn;
    if boxes {
        blur_boxes(&mut value, bw, bh, sigma, true);
        (across, kn) = (value, Vec::new());
    } else {
        kn = kernel(sigma.max(0.01), margin);
        across = blur_across(&value, bw, &kn);
    }
    let mut rgba = vec![255u8; w * h * 4];
    let (mut line, mut shape, mut starts) = (vec![0f32; w], vec![0f32; w], Vec::with_capacity(kn.len()));
    for (y, out) in rgba.chunks_exact_mut(w * 4).enumerate() {
        if boxes {
            line.copy_from_slice(&across[(y + m) * bw + m..][..w]);
        } else {
            starts.clear();
            starts.extend((0..kn.len()).map(|j| (y + j).min(bh - 1) * bw + m));
            crate::taps::weighted(&mut line, &across, &starts, &kn);
        }
        coverage_row(&mut shape, 0, y as i32, k.width, k.height, k.radius, k.radius_y);
        for ((pixel, &sum), &shape) in out.chunks_exact_mut(4).zip(&line).zip(&shape) {
            pixel[3] = alpha(sum * shape);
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

    /// The shapes a blur too large for a texture is drawn by fall as its Gaussian does, to a 255th or two and half a step.
    #[test]
    fn the_steps_of_a_large_blur_fall_as_its_gaussian() {
        for alpha in [1u32, 26, 128, 230, 255] {
            let steps = steps(0x1020_3000 | alpha, 10.0);
            assert!(steps.len() <= MOST_STEPS as usize && steps.windows(2).all(|w| w[0].0 > w[1].0), "{alpha}: {steps:?}");
            for at in -30i32..=30 {
                let covered = steps.iter().filter(|s| s.0 >= at as f32).fold(0.0, |under, s| under + (1.0 - under) * f64::from(s.1 & 0xFF) / 255.0);
                // (The normal's tail past `at`, by its slices.)
                let tail: f64 = (0..6000).map(|k| f64::from(at) / 10.0 + (f64::from(k) + 0.5) / 1000.0).map(|x| (-x * x / 2.0).exp() / 1000.0 / std::f64::consts::TAU.sqrt()).sum();
                let wanted = tail * f64::from(alpha) / 255.0;
                let step = f64::from(alpha) / 255.0 / f64::from(alpha.min(MOST_STEPS));
                assert!((covered - wanted).abs() < step * 0.6 + 4.0 / 255.0, "{alpha} at {at}: {covered}, not {wanted}");
            }
        }
        assert!((quantile(0.975) - 1.96).abs() < 1e-3 && (quantile(0.5)).abs() < 1e-3);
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

    /// A host counting the textures it was told to forget.
    #[derive(Default)]
    struct Forgetful {
        made: u32,
        forgotten: Vec<String>,
    }

    impl Textures for Forgetful {
        fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
            make();
            self.made += 1;
            self.made
        }
        fn forget_texture(&mut self, key: &str) {
            self.forgotten.push(key.to_owned());
        }
    }

    /// The cache within its pixels however many sizes a window takes (the short check: sixty sizes kept 1,037 textures,
    /// 65 M pixels), the least recently drawn given back to the host; a texture no frame drew for MAX_IDLE_FRAMES given
    /// back; one drawn every frame kept.
    #[test]
    fn the_textures_kept_stay_within_their_pixels_and_go_when_unused() {
        let (mut cache, mut host) = (Cache::default(), Forgetful::default());
        // Shadows of a large blur over boxes of many sizes: each a texture of its own (about 800 by 800).
        for k in 0..120 {
            cache.begin_frame(&mut host);
            let mut list = DrawList::new();
            paint_outer(&mut cache, &mut host, &mut list, Rect::new(0.0, 0.0, 300.0 + k as f32, 200.0), [0.0; 4], &[shadow(160.0)], 0xFF, 1.0, false);
            assert!(cache.held().1 <= MAX_CACHED_PIXELS + 1_000_000, "{:?} after {k}", cache.held());
        }
        let made = host.made as usize;
        assert!(made >= 100, "{made} textures made");
        assert!(!host.forgotten.is_empty(), "the oldest given back");
        assert_eq!(cache.held().0 + host.forgotten.len(), made, "every texture kept or given back, once");
        // One drawn at every frame stays; the others go once idle.
        let kept = Rect::new(0.0, 0.0, 50.0, 40.0);
        for _ in 0..=MAX_IDLE_FRAMES + 1 {
            cache.begin_frame(&mut host);
            paint_outer(&mut cache, &mut host, &mut DrawList::new(), kept, [0.0; 4], &[shadow(8.0)], 0xFF, 1.0, false);
        }
        assert_eq!(cache.held().0, 1, "the one drawn every frame");
        assert_eq!(host.forgotten.len(), made, "every other one given back");
        let mut forgotten = host.forgotten.clone();
        forgotten.sort();
        forgotten.dedup();
        assert_eq!(forgotten.len(), made, "each given back once");
    }

    /// The memory budget's releaser gives back the textures the last frame did not draw, and keeps those it drew (given
    /// back, they were made again at once).
    #[test]
    fn the_budget_gives_back_the_shadows_not_drawn_by_the_last_frame_only() {
        let (mut cache, mut host) = (Cache::default(), Forgetful::default());
        let (a, b) = (Rect::new(0.0, 0.0, 120.0, 80.0), Rect::new(0.0, 0.0, 60.0, 300.0));
        cache.begin_frame(&mut host);
        paint_outer(&mut cache, &mut host, &mut DrawList::new(), a, [0.0; 4], &[shadow(12.0)], 0xFF, 1.0, false);
        paint_outer(&mut cache, &mut host, &mut DrawList::new(), b, [0.0; 4], &[shadow(30.0)], 0xFF, 1.0, false);
        assert_eq!(cache.held().0, 2);
        // The next frame draws `a` only.
        cache.begin_frame(&mut host);
        paint_outer(&mut cache, &mut host, &mut DrawList::new(), a, [0.0; 4], &[shadow(12.0)], 0xFF, 1.0, false);
        let (_, before) = cache.held();
        let gave = cache.release_undrawn(&mut host);
        assert!(gave > 0 && gave < before, "{gave} of {before}");
        assert_eq!((cache.held().0, cache.held().1), (1, before - gave), "the one drawn stays");
        assert_eq!(host.forgotten.len(), 1, "the other told to the host");
        assert_eq!(cache.release_undrawn(&mut host), 0, "nothing more to give");
        let made = host.made;
        paint_outer(&mut cache, &mut host, &mut DrawList::new(), a, [0.0; 4], &[shadow(12.0)], 0xFF, 1.0, false);
        assert_eq!(host.made, made, "the one kept is not made again");
    }

    /// A host that keeps its textures by name, as FrogLight's does, never gives an id twice, and knows which live.
    #[derive(Default)]
    struct Named {
        by_name: HashMap<String, u32>,
        made: u32,
        forgotten: Vec<String>,
    }

    impl Named {
        fn alive(&self, texture: u32) -> bool {
            self.by_name.values().any(|&t| t == texture)
        }
        /// The textures a list draws that the host no longer has.
        fn dead_in(&self, list: &DrawList) -> usize {
            list.items.iter().filter(|i| i.kind == crate::draw::ItemKind::Image && !self.alive(i.texture)).count()
        }
    }

    impl Textures for Named {
        fn texture(&mut self, name: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
            if let Some(&t) = self.by_name.get(name) {
                return t;
            }
            make();
            self.made += 1;
            self.by_name.insert(name.to_owned(), self.made);
            self.made
        }
        fn forget_texture(&mut self, name: &str) {
            self.by_name.remove(name);
            self.forgotten.push(name.to_owned());
        }
    }

    /// E1 of shadow-cache-evict's short check: a page and its iframe draw the same shadow with the same host. Each
    /// has a texture of its own (the names are each cache's), so the iframe's cache giving its texture back (idle for
    /// MAX_IDLE_FRAMES) takes nothing from the page, which draws no texture the host has not, at any frame; and the
    /// iframe's cache tells the host nothing itself (its frame starts in the middle of its page's): its page's does, at
    /// the start of a frame.
    #[test]
    fn a_page_and_its_iframe_share_no_texture_and_only_the_page_gives_back() {
        let (mut page, mut frame, mut host) = (Cache::default(), Cache::default(), Named::default());
        frame.share_returns(&page);
        let rect = Rect::new(0.0, 0.0, 120.0, 80.0);
        let mut list = DrawList::new();
        let draw = |page: &mut Cache, frame: &mut Cache, host: &mut Named, list: &mut DrawList, frame_draws: bool| {
            list.clear();
            page.begin_frame(host);
            paint_outer(page, host, list, rect, [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false);
            let forgotten = host.forgotten.len();
            frame.begin_frame(host);
            assert_eq!(host.forgotten.len(), forgotten, "an iframe's frame gives nothing back itself");
            if frame_draws {
                paint_outer(frame, host, list, rect, [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false);
            }
            assert_eq!(host.dead_in(list), 0, "a texture drawn that the host no longer has");
        };
        draw(&mut page, &mut frame, &mut host, &mut list, true);
        assert_eq!(host.made, 2, "one texture each, of the same shadow");
        let textures: Vec<u32> = list.items.iter().filter(|i| i.kind == crate::draw::ItemKind::Image).map(|i| i.texture).collect();
        assert!(textures.contains(&1) && textures.contains(&2), "{textures:?}");
        // The iframe stops drawing its shadow (a media query changed it): its texture goes once idle, the page's stays.
        for _ in 0..MAX_IDLE_FRAMES + 3 {
            draw(&mut page, &mut frame, &mut host, &mut list, false);
        }
        assert_eq!(host.forgotten.len(), 1, "the iframe's texture given back: {:?}", host.forgotten);
        assert!(host.alive(1) && !host.alive(2));
        assert_eq!((page.held().0, frame.held().0), (1, 0));
        // It draws it again: made again, under the same name, and the page's untouched.
        draw(&mut page, &mut frame, &mut host, &mut list, true);
        assert_eq!(host.made, 3);
        assert!(host.alive(1));
    }

    /// A texture given back and wanted again before the host was told is not taken from the host (which still has it
    /// under its name): it is no longer among the names to return.
    #[test]
    fn a_texture_wanted_again_before_the_host_was_told_is_kept() {
        let (mut page, mut frame, mut host) = (Cache::default(), Cache::default(), Named::default());
        frame.share_returns(&page);
        let rect = Rect::new(0.0, 0.0, 120.0, 80.0);
        frame.begin_frame(&mut host);
        paint_outer(&mut frame, &mut host, &mut DrawList::new(), rect, [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false);
        // Idle for long, then the iframe's frame: returned, waiting for the page's frame.
        frame.frame += MAX_IDLE_FRAMES + 1;
        frame.begin_frame(&mut host);
        assert_eq!((frame.held().0, frame.waiting(), host.forgotten.len()), (0, 1, 0));
        // Drawn again in that same frame of the page: the host's texture, found by its name.
        let mut list = DrawList::new();
        paint_outer(&mut frame, &mut host, &mut list, rect, [0.0; 4], &[shadow(20.0)], 0xFF, 1.0, false);
        assert_eq!((host.made, frame.waiting()), (1, 0));
        page.begin_frame(&mut host);
        assert!(host.forgotten.is_empty(), "{:?}", host.forgotten);
        assert_eq!(host.dead_in(&list), 0);
    }

    /// M1: what a page shows at once may hold more than MAX_CACHED_PIXELS. Nothing the frame before drew is given back
    /// (it was, and made again, a texture a frame for ever): the page completes, then makes and returns nothing.
    #[test]
    fn shadows_in_view_past_the_bound_are_kept_and_the_page_completes() {
        let (mut cache, mut host) = (Cache::default(), Named::default());
        let mut list = DrawList::new();
        let frame = |cache: &mut Cache, host: &mut Named, list: &mut DrawList| {
            list.clear();
            cache.begin_frame(host);
            let mut pending = false;
            for k in 0..40 {
                pending |= paint_outer(cache, host, list, Rect::new(0.0, 0.0, 300.0 + k as f32, 200.0), [0.0; 4], &[shadow(160.0)], 0xFF, 1.0, false);
            }
            // (An inset one too: its pixels count as an outer one's.)
            pending |= paint_inset(cache, host, list, Rect::new(0.0, 0.0, 900.0, 700.0), [0.0; 4], &[Shadow { inset: true, ..shadow(40.0) }], 1.0);
            assert_eq!(host.dead_in(list), 0);
            pending
        };
        let mut frames = 0;
        while frame(&mut cache, &mut host, &mut list) {
            frames += 1;
            assert!(frames < 400, "never complete: {} made, {} given back", host.made, host.forgotten.len());
        }
        assert!(cache.held().1 > MAX_CACHED_PIXELS, "the page's shadows hold {:?}: past the bound", cache.held());
        // (The stand-ins drawn while the textures waited are no longer drawn: those go, over the next frames.)
        let made = host.made;
        for _ in 0..50 {
            assert!(!frame(&mut cache, &mut host, &mut list), "complete for good");
        }
        let forgotten = host.forgotten.len();
        for _ in 0..50 {
            assert!(!frame(&mut cache, &mut host, &mut list), "complete for good");
        }
        assert_eq!((host.made, host.forgotten.len()), (made, forgotten), "nothing made again, nothing more given back");
        // The inset texture's pixels are counted (the short check's mutant M8).
        let inset_pixels: u64 = cache.inset.values().map(|e| e.pixels).sum();
        let outer_pixels: u64 = cache.outer.values().map(|e| e.pixels).sum();
        assert!(inset_pixels > 0, "an inset texture kept");
        assert_eq!(cache.held().1, inset_pixels + outer_pixels, "the pixels counted are those kept");
        // Out of view for a frame, they may go: back within the bound, the least recently drawn first.
        cache.begin_frame(&mut host);
        cache.begin_frame(&mut host);
        assert!(cache.held().1 <= MAX_CACHED_PIXELS, "{:?}", cache.held());
        assert!(host.forgotten.len() > forgotten);
    }

    /// M2: a view that goes gives its textures back: an iframe's through its page's next frame (200 views gone left
    /// 130 M pixels with the host), a page's own at once when it is released; each once.
    #[test]
    fn a_cache_that_goes_gives_its_textures_back() {
        let (mut page, mut host) = (Cache::default(), Named::default());
        for k in 0..20 {
            let mut frame = Cache::default();
            frame.share_returns(&page);
            frame.begin_frame(&mut host);
            let shadows = [shadow(8.0 + k as f64), Shadow { inset: true, ..shadow(6.0) }];
            paint_outer(&mut frame, &mut host, &mut DrawList::new(), Rect::new(0.0, 0.0, 60.0, 40.0), [0.0; 4], &shadows[..1], 0xFF, 1.0, false);
            paint_inset(&mut frame, &mut host, &mut DrawList::new(), Rect::new(0.0, 0.0, 60.0, 40.0), [0.0; 4], &shadows[1..], 1.0);
            assert_eq!(frame.held().0, 2);
        }
        assert_eq!((host.made, host.by_name.len(), host.forgotten.len()), (40, 40, 0), "kept until the page's frame");
        page.begin_frame(&mut host);
        assert_eq!((host.by_name.len(), host.forgotten.len()), (0, 40), "every texture of the views gone given back");
        // The page's own, when it goes while its host stays.
        paint_outer(&mut page, &mut host, &mut DrawList::new(), Rect::new(0.0, 0.0, 60.0, 40.0), [0.0; 4], &[shadow(8.0)], 0xFF, 1.0, false);
        assert_eq!(host.by_name.len(), 1);
        page.release(&mut host);
        assert_eq!((host.by_name.len(), page.held(), page.waiting()), (0, (0, 0), 0));
        let mut names = host.forgotten.clone();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), host.forgotten.len(), "each given back once");
    }

    /// An inset shadow of no blur is drawn whatever the frame's budget and stand-ins (it may hide what is under it): a
    /// ring, bands around a moved hole, the box filled when no hole is left; no texture made.
    #[test]
    fn an_inset_shadow_of_no_blur_needs_no_texture() {
        let (mut cache, mut host) = (Cache::default(), Count::default());
        let mut list = DrawList::new();
        (list.blur_budget, list.stand_ins) = (0, 0);
        let padding = Rect::new(0.0, 0.0, 100.0, 60.0);
        let inset = |x: f64, y: f64, spread: f64| Shadow { x, y, blur: 0.0, spread, rgba: Some(0x0000_FFFF), inset: true };
        // The page's cover: a spread past the box fills it.
        assert!(!paint_inset(&mut cache, &mut host, &mut list, padding, [0.0; 4], &[inset(0.0, 0.0, 200.0)], 1.0));
        assert_eq!((list.items.len(), list.items[0].kind), (1, crate::draw::ItemKind::Rect));
        // A ring, rounded.
        list.clear();
        (list.blur_budget, list.stand_ins) = (0, 0);
        assert!(!paint_inset(&mut cache, &mut host, &mut list, padding, [12.0; 4], &[inset(0.0, 0.0, 6.0)], 1.0));
        assert_eq!((list.items.len(), list.items[0].kind, list.items[0].thickness), (1, crate::draw::ItemKind::Ring, 6.0));
        // A moved hole in a square box: bands.
        list.clear();
        (list.blur_budget, list.stand_ins) = (0, 0);
        assert!(!paint_inset(&mut cache, &mut host, &mut list, padding, [0.0; 4], &[inset(4.0, 2.0, 3.0)], 1.0));
        assert!((2..=4).contains(&list.items.len()) && list.items.iter().all(|i| i.kind == crate::draw::ItemKind::Rect), "{}", list.items.len());
        assert_eq!(host.0, 0, "no texture");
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
        let rgba = make_outer(20, 20, [0; 4], [0; 4], 2.0, 6);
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
        let exact_rgba = make_outer(width, width, [0; 4], [0; 4], sigma, margin);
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
    fn turned_boxes_have_their_shadows_cut_without_a_mask() {
        use crate::draw::ItemKind;
        let shadow = Shadow { y: 18.0, rgba: Some(0x0000_0066), ..shadow(40.0) };
        let boxes = |turned_cuts: bool| {
            let (mut cache, mut host, mut list) = (Cache::default(), Count(0), DrawList::new());
            (list.round_shapes, list.cut_shapes, list.turned_cuts) = (true, true, turned_cuts);
            list.clear();
            let (sin, cos) = 0.01f32.sin_cos();
            list.push_matrix([cos, sin, -sin, cos, 0.0, 0.0]);
            for n in 0..9 {
                let at = Rect::new(100.0 + 310.0 * (n % 3) as f32, 100.0 + 250.0 * (n / 3) as f32, 290.0, 220.0);
                paint_outer(&mut cache, &mut host, &mut list, at, [28.0; 4], std::slice::from_ref(&shadow), 0xFF, 1.0, true);
            }
            list.pop_matrix();
            let of = |kind: ItemKind| list.items.iter().filter(|i| i.kind == kind).count();
            assert!(list.items.iter().all(|i| i.matrix != 0), "each turned with its box");
            (of(ItemKind::LayerBegin), of(ItemKind::Shape))
        };
        let (layers, shapes) = boxes(true);
        assert!(layers == 0 && shapes >= 36, "{layers} layers, {shapes} cut shapes");
        // A renderer that has them upright alone: masks, as long as there are some.
        let (layers, shapes) = boxes(false);
        assert!(layers > 0 && shapes == 0, "{layers} layers, {shapes} cut shapes");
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
        let k = InsetKey { width: 30, height: 30, radius: [0; 4], radius_y: [0; 4], hole_x: 4, hole_y: 4, hole_width: 30, hole_height: 30, hole_radius: [0; 4], hole_radius_y: [0; 4], sigma: 1.5f32.to_bits(), margin: 5 };
        let rgba = make_inset(&k, 1.5, 5);
        let at = |x: usize, y: usize| rgba[(y * 30 + x) * 4 + 3];
        assert_eq!(at(0, 0), 255, "the shadow at the top left, outside the moved hole");
        assert_eq!(at(25, 25), 0, "none in the hole's middle");
    }

    /// The share of pixel (x, y) inside the ellipse of radii (a, b) about (cx, cy), by 64 samples.
    fn sampled(x: i32, y: i32, cx: f32, cy: f32, a: f32, b: f32) -> f32 {
        let mut inside = 0;
        for j in 0..8 {
            for i in 0..8 {
                let (dx, dy) = ((x as f32 + (i as f32 + 0.5) / 8.0 - cx) / a, (y as f32 + (j as f32 + 0.5) / 8.0 - cy) / b);
                if dx * dx + dy * dy <= 1.0 {
                    inside += 1;
                }
            }
        }
        inside as f32 / 64.0
    }

    #[test]
    fn an_elliptical_corners_coverage_is_its_ellipses() {
        // A shape of 130 by 80 whose four corners are 65 across and 40 down: an ellipse. Each pixel is covered as its
        // share of the ellipse says, within a fifth of a pixel.
        let (w, h, rx, ry) = (130, 80, [65; 4], [40; 4]);
        let mut worst = 0f32;
        for y in 0..h {
            for x in 0..w {
                worst = worst.max((corner_coverage_xy(x, y, w, h, rx, ry) - sampled(x, y, 65.0, 40.0, 65.0, 40.0)).abs());
            }
        }
        assert!(worst < 0.2, "{worst}");
        // A thin one (60 across, 6 down, at the ends of a box of 200 by 40), where the curve turns fastest.
        let mut worst = 0f32;
        for y in 0..6 {
            for x in 0..60 {
                worst = worst.max((corner_coverage_xy(x, y, 200, 40, [60; 4], [6; 4]) - sampled(x, y, 60.0, 6.0, 60.0, 6.0)).abs());
            }
        }
        assert!(worst < 0.3, "{worst}");
        // Not the stadium that circles of 40 make: a pixel inside those circles and outside the ellipse.
        assert_eq!(corner_coverage(25, 5, w, h, [40; 4]), 1.0);
        assert_eq!(corner_coverage_xy(25, 5, w, h, rx, ry), 0.0);
        // Circles are the function they always were; a corner with no radius one way is square.
        for (x, y) in [(0, 0), (3, 3), (11, 2), (60, 40), (129, 79), (120, 3)] {
            assert_eq!(corner_coverage_xy(x, y, w, h, [12; 4], [12; 4]), corner_coverage(x, y, w, h, [12; 4]));
        }
        assert_eq!(corner_coverage_xy(0, 0, w, h, [12, 20, 20, 20], [0, 8, 8, 8]), 1.0);
        assert_eq!(corner_coverage_xy(129, 0, w, h, [12, 20, 20, 20], [0, 8, 8, 8]), 0.0);
        assert_eq!(corner_coverage_xy(-1, 0, w, h, rx, ry), 0.0);
        assert_eq!(corner_coverage_xy(0, 80, w, h, rx, ry), 0.0);
    }

    #[test]
    fn an_elliptical_shadows_texture_holds_its_corners_each_way() {
        // Corners of 60 across and 20 down under a blur of 8 (a deviation of 4: a margin of 12): the texture holds two
        // corners and a middle each way, 146 across but only 66 down (circles of 60 took 146 both ways).
        let shape = Rect::new(0.0, 0.0, 400.0, 300.0);
        let (oval, _) = OuterPlan::at_xy(shape, [60.0; 4], [20.0; 4], 4.0, 1.0);
        assert_eq!((oval.key.width, oval.key.height, oval.key.radius, oval.key.radius_y, oval.key.margin), (146, 66, [60; 4], [20; 4], 12));
        let (round, _) = OuterPlan::at(shape, [60.0; 4], 4.0, 1.0);
        assert_eq!((round.key.width, round.key.height, round.key.radius, round.key.radius_y), (146, 146, [60; 4], [60; 4]));
        assert!(oval.key != round.key && oval.work < round.work);
        // Named apart, a circle as it always was.
        assert_eq!(radii_name_xy([60; 4], [20; 4]), "60/20");
        assert_eq!(radii_name_xy([60, 0, 60, 0], [20, 0, 20, 0]), "60,0,60,0/20,0,20,0");
        assert_eq!(radii_name_xy([60; 4], [60; 4]), "60");
        // Radii across that fill the width and radii down that fill the height (50% of a box of 130 by 80) are kept,
        // not cut to half the smaller side as circles are.
        let boxed = Rect::new(0.0, 0.0, 130.0, 80.0);
        assert_eq!(device_radii_xy([65.0; 4], [40.0; 4], boxed, 1.0), ([65; 4], [40; 4]));
        assert_eq!(device_radii_xy([65.0; 4], [65.0; 4], boxed, 1.0), ([40; 4], [40; 4]));
        assert_eq!(device_radii_xy([65.0; 4], [40.0; 4], boxed, 2.0), ([130; 4], [80; 4]));
        // Too large for their sides together: scaled down together (§5.5).
        assert_eq!(device_radii_xy([100.0; 4], [40.0; 4], Rect::new(0.0, 0.0, 100.0, 80.0), 1.0), ([50; 4], [20; 4]));
        assert_eq!(fit_corners_xy([100.0, 0.0, 0.0, 0.0], [400.0, 0.0, 0.0, 0.0], 200.0, 100.0), ([25.0, 0.0, 0.0, 0.0], [100.0, 0.0, 0.0, 0.0]));
        // No radius one way: square both ways.
        assert_eq!(squared([10.0, 0.0, 5.0, f32::NAN], [0.0, 10.0, 5.0, 3.0]), ([0.0, 0.0, 5.0, 0.0], [0.0, 0.0, 5.0, 0.0]));
        // An inset shadow's: its padding box's corners and its hole's, each way, the hole's less the spread.
        let inset = Shadow { x: 0.0, y: 0.0, blur: 8.0, spread: 5.0, rgba: Some(0x0000_00FF), inset: true };
        let (plan, _) = InsetPlan::at(shape, [60.0; 4], [20.0; 4], &inset, 1.0, 1.0);
        assert_eq!((plan.key.radius, plan.key.radius_y, plan.key.hole_radius, plan.key.hole_radius_y), ([60; 4], [20; 4], [55; 4], [15; 4]));
        assert_eq!((plan.key.width, plan.key.height), (2 * (60 + 12) + 2 + 10, 2 * (20 + 12) + 2 + 10));
    }

    #[test]
    fn an_elliptical_corners_shadow_is_left_out_of_its_rectangle() {
        // A box of 100 by 60 at (10, 10), its corners 30 across and 10 down: each corner's part is a rectangle of 30 by
        // 10, and the curve its shadow is left out of is the ellipse of those radii about the corner moved in by them.
        let hole = Rect::new(10.0, 10.0, 100.0, 60.0);
        let parts = around_parts(hole, [30.0; 4], [10.0; 4], Rect::new(0.0, 0.0, 120.0, 80.0));
        let corners: Vec<(Rect, Curve)> = parts.as_slice().iter().filter_map(|&(r, c)| c.map(|c| (r, c))).collect();
        assert_eq!(
            corners,
            [
                (Rect::new(10.0, 10.0, 30.0, 10.0), (30.0, 10.0, 0)),
                (Rect::new(80.0, 10.0, 30.0, 10.0), (30.0, 10.0, 1)),
                (Rect::new(10.0, 60.0, 30.0, 10.0), (30.0, 10.0, 3)),
                (Rect::new(80.0, 60.0, 30.0, 10.0), (30.0, 10.0, 2)),
            ]
        );
        assert_eq!(curve(hole, corners[0].1), [40.0, 20.0, 30.0, 10.0]);
        assert_eq!(curve(hole, corners[3].1), [80.0, 60.0, 30.0, 10.0]);
        // Circles: the squares they always were.
        let round = around_parts(hole, [8.0; 4], [8.0; 4], Rect::new(0.0, 0.0, 120.0, 80.0));
        assert_eq!(round.as_slice().iter().filter_map(|p| p.1).filter(|&(rx, ry, _)| (rx, ry) == (8.0, 8.0)).count(), 4);
        // Without cut shapes, an elliptical corner's mask is a shape: a ring whose inside is the box's curve.
        let mut list = DrawList::new();
        list.round_shapes = true;
        outside_curve(&mut list, hole, corners[0].1);
        let ring = list.items.iter().find(|i| i.kind == crate::draw::ItemKind::Shape).expect("a shape");
        assert_eq!(ring.rect, Rect::new(-20.0, 0.0, 120.0, 40.0));
        let s = list.shapes[ring.texture as usize - 1];
        assert_eq!((s.rx, s.ry, s.widths), ([60.0; 4], [20.0; 4], [10.0, 30.0, 10.0, 30.0]));
        // A circle's stays the ring item it was.
        let mut list = DrawList::new();
        list.round_shapes = true;
        outside_curve(&mut list, hole, (8.0, 8.0, 0));
        assert!(list.shapes.is_empty() && list.items.iter().any(|i| i.kind == crate::draw::ItemKind::Ring));
    }

    // ---- The makers as the C# wrote them, a pixel at a time: what `make_outer` and `make_inset` are held to. ----

    fn plain_outer(width: i32, height: i32, radii: [i32; 4], radii_y: [i32; 4], sigma: f32, margin: i32) -> Vec<u8> {
        let (w, h) = ((width + 2 * margin) as usize, (height + 2 * margin) as usize);
        let m = margin as usize;
        let mut coverage = vec![0f32; w * h];
        for y in 0..height {
            for x in 0..width {
                // Distance into a corner's circle (only near the corners), else fully inside.
                coverage[(y as usize + m) * w + x as usize + m] = corner_coverage_xy(x, y, width, height, radii, radii_y);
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

    fn plain_inset(k: &InsetKey, sigma: f32, margin: i32) -> Vec<u8> {
        let (bw, bh) = (k.width + 2 * margin, k.height + 2 * margin);
        let mut value = vec![0f32; (bw * bh) as usize];
        for y in 0..bh {
            for x in 0..bw {
                value[(y * bw + x) as usize] =
                    1.0 - corner_coverage_xy(x - margin - k.hole_x, y - margin - k.hole_y, k.hole_width, k.hole_height, k.hole_radius, k.hole_radius_y);
            }
        }
        if !exact(i64::from(bw) * i64::from(bh), margin) {
            blur_boxes(&mut value, bw as usize, bh as usize, sigma, true);
            let mut rgba = vec![0u8; (k.width * k.height * 4) as usize];
            for y in 0..k.height {
                for x in 0..k.width {
                    let a = value[((y + margin) * bw + x + margin) as usize] * corner_coverage_xy(x, y, k.width, k.height, k.radius, k.radius_y);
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
                let a = sum * corner_coverage_xy(x, y, k.width, k.height, k.radius, k.radius_y);
                let i = ((y * k.width + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[255, 255, 255, alpha(a)]);
            }
        }
        rgba
    }

    /// Shapes of every kind: square, round, elliptic and unlike corners, narrow ones, sharp and wide blurs, holes moved, gone
    /// or past their box.
    #[test]
    fn the_shadows_are_the_plain_loops_byte_for_byte() {
        let corners = [([0; 4], [0; 4]), ([9; 4], [9; 4]), ([30, 0, 12, 5], [30, 0, 12, 5]), ([20; 4], [8; 4]), ([14, 3, 0, 9], [5, 11, 0, 2])];
        for (radii, radii_y) in corners {
            for (w, h) in [(1, 1), (3, 40), (60, 61), (97, 33)] {
                for (sigma, margin) in [(0.1, 1), (1.5, 5), (7.3, 22), (16.0, 48)] {
                    assert!(make_outer(w, h, radii, radii_y, sigma, margin) == plain_outer(w, h, radii, radii_y, sigma, margin), "outer {w}x{h} {radii:?} {sigma}");
                    for (dx, dy, spread) in [(0, 0, 0), (5, -7, 3), (-200, 0, 0), (0, 4, 80), (2, 2, -6)] {
                        let k = InsetKey {
                            width: w,
                            height: h,
                            radius: radii,
                            radius_y: radii_y,
                            hole_x: dx + spread,
                            hole_y: dy + spread,
                            hole_width: w - 2 * spread,
                            hole_height: h - 2 * spread,
                            hole_radius: radii.map(|r| (r - spread).max(0)),
                            hole_radius_y: radii_y.map(|r| (r - spread).max(0)),
                            sigma: f32::to_bits(sigma),
                            margin,
                        };
                        assert!(make_inset(&k, sigma, margin) == plain_inset(&k, sigma, margin), "inset {w}x{h} {radii:?} {sigma} {dx} {dy} {spread}");
                    }
                }
            }
        }
        // Past the exact blur's cost: three boxes.
        assert!(make_outer(200, 150, [40; 4], [40; 4], 260.0, 780) == plain_outer(200, 150, [40; 4], [40; 4], 260.0, 780));
    }
}
