//! Paint and masks drawn from other elements' content, in a layer (SVG 2 §14.4, CSS Masking 1 §7):
//!
//! - `pattern`: its tile (x, y, width, height in the painted element's box for patternUnits="objectBoundingBox", the
//!   default, else in user space), its content (in user space, the default, or in the box with
//!   patternContentUnits="objectBoundingBox"; a viewBox fitted into the tile by preserveAspectRatio), patternTransform,
//!   attributes and content inherited along href; the tile drawn at the canvas's scale, then repeated, sampled
//!   bilinearly at each pixel's centre as Skia samples an image shader.
//! - `mask`: its content drawn in a layer (maskContentUnits, userSpaceOnUse by default) within its region (x, y,
//!   width, height: -10 %, -10 %, 120 %, 120 % of the box by default, maskUnits), each pixel's luminance times its
//!   alpha (sRGB values, Skia's luma coefficients) or its alpha alone (`mask-type: alpha`) masking the element.

use std::sync::{Arc, OnceLock};

use super::*;
use crate::gradient::D6;

/// A pattern's tile drawn, and where it lies on the canvas.
pub(crate) struct PatternShader {
    tile: std::sync::Arc<[u8]>,
    width: usize,
    height: usize,
    /// From the canvas's pixels to the tile's pixels (repeating).
    inverse: D6,
    /// A picture's edges held (an `image`), not wrapped around (a pattern's tile).
    clamp: bool,
    /// Its colours on the canvas, once it was drawn at the same place before (`keep`).
    kept: Option<Arc<Shown>>,
}

/// A picture as it shows on a canvas: the colour (straight RGBA) at the centre of each pixel of a box, a row made when
/// first asked for.
struct Shown {
    left: usize,
    top: usize,
    columns: usize,
    rows: Box<[OnceLock<Box<[[u8; 4]]>>]>,
}

/// A row of a `Shown`.
#[derive(Clone, Copy)]
pub(crate) struct ShownRow<'a> {
    left: usize,
    colours: &'a [[u8; 4]],
}

impl<'a> ShownRow<'a> {
    /// The colours of `n` pixels from column `first`; None past the box.
    #[inline]
    pub fn columns(&self, first: usize, n: usize) -> Option<&'a [[u8; 4]]> {
        let at = first.checked_sub(self.left)?;
        self.colours.get(at..at + n)
    }
}

/// Where a picture was drawn: from the canvas to its pixels, and the box of the canvas's pixels it reaches.
type Place = ([u64; 6], [usize; 4]);

impl PatternShader {
    /// A picture of `width`×`height` pixels (straight RGBA) as a shader: `inverse` takes the canvas's pixels to its own.
    /// (Its edge pixels held past it: the shape it fills is the picture's own area, or less.)
    pub fn picture(tile: std::sync::Arc<[u8]>, width: usize, height: usize, inverse: D6) -> Option<PatternShader> {
        (width > 0 && height > 0 && tile.len() >= width * height * 4).then_some(PatternShader { tile, width, height, inverse, clamp: true, kept: None })
    }

    /// An `image`'s picture filling `area` (its corners, in pixels) in the drawing numbered `drawing`: when an earlier one
    /// drew it at the same place, its colours there are kept, not mixed from its texels again. (A gauge's gradient: the
    /// path it is cut to changes at each frame, its place does not. One drawn once keeps nothing.)
    pub fn keep(&mut self, area: &[V2], width: usize, height: usize, drawing: u64) {
        const KEPT: usize = 4;
        const MOST_PIXELS: usize = 2048 * 2048;
        type Entry = (std::sync::Weak<[u8]>, Place, u64, Option<Arc<Shown>>);
        static SHOWN: std::sync::Mutex<Vec<Entry>> = std::sync::Mutex::new(Vec::new());
        let i = &self.inverse;
        // (Turned, or leaning: every pixel is as good as another's, and it seldom stands still.)
        if i.b != 0.0 || i.c != 0.0 || !area.iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
            return;
        }
        let of = |value: fn(&V2) -> f32, most: usize| {
            let (low, high) = area.iter().map(value).fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
            ((low.floor().max(0.0) as usize).min(most), (high.ceil().max(0.0) as usize + 1).min(most))
        };
        let ((left, right), (top, bottom)) = (of(|p| p.x, width), of(|p| p.y, height));
        let (columns, rows) = (right.saturating_sub(left), bottom.saturating_sub(top));
        if columns == 0 || rows == 0 || columns * rows > MOST_PIXELS {
            return;
        }
        let place: Place = ([i.a, i.b, i.c, i.d, i.e, i.f].map(f64::to_bits), [left, top, right, bottom]);
        let mut all = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|e| e.0.strong_count() > 0);
        match all.iter_mut().find(|e| std::ptr::addr_eq(e.0.as_ptr(), Arc::as_ptr(&self.tile)) && e.1 == place) {
            Some(entry) => {
                if entry.3.is_none() && entry.2 != drawing {
                    entry.3 = Some(Arc::new(Shown { left, top, columns, rows: (0..rows).map(|_| OnceLock::new()).collect() }));
                }
                self.kept = entry.3.clone();
            }
            None => {
                if all.len() >= KEPT {
                    all.remove(0);
                }
                all.push((Arc::downgrade(&self.tile), place, drawing, None));
            }
        }
    }

    /// Its colours in the canvas's row `y`, when they are kept.
    pub fn row(&self, y: usize) -> Option<ShownRow<'_>> {
        let kept = self.kept.as_ref()?;
        let row = kept.rows.get(y.checked_sub(kept.top)?)?;
        let colours = row.get_or_init(|| {
            (kept.left..kept.left + kept.columns)
                .map(|x| {
                    self.opaque_at(x, y).unwrap_or_else(|| {
                        let [r, g, b, a] = self.at(x, y);
                        [r, g, b, a * 255.0].map(|v| round_even(v) as u8)
                    })
                })
                .collect()
        });
        Some(ShownRow { left: kept.left, colours })
    }

    /// The colour at the centre of pixel (x, y) where the four texels it is mixed from are opaque (`at`, in bytes); None
    /// elsewhere.
    #[inline]
    pub fn opaque_at(&self, x: usize, y: usize) -> Option<[u8; 4]> {
        let (u, v) = self.inverse.apply(x as f64 + 0.5, y as f64 + 0.5);
        let (u, v) = (u - 0.5, v - 0.5);
        let (u0, v0) = (u.floor(), v.floor());
        let (fu, fv) = ((u - u0) as f32, (v - v0) as f32);
        let (w, h) = (self.width as i64, self.height as i64);
        let (i, j) = (u0 as i64, v0 as i64);
        // (Past an edge, where a texel is held or wrapped around: `at`.)
        if i < 0 || j < 0 || i + 1 >= w || j + 1 >= h {
            return None;
        }
        let texels = self.tile.as_chunks::<4>().0;
        let at = j as usize * self.width + i as usize;
        let (top, bottom) = (texels.get(at..at + 2)?, texels.get(at + self.width..at + self.width + 2)?);
        if top[0][3] & top[1][3] & bottom[0][3] & bottom[1][3] != 255 {
            return None;
        }
        let mut colour = [255; 4];
        for (k, c) in colour.iter_mut().enumerate().take(3) {
            let above = top[0][k] as f32 * (1.0 - fu) + top[1][k] as f32 * fu;
            let below = bottom[0][k] as f32 * (1.0 - fu) + bottom[1][k] as f32 * fu;
            *c = (above * (1.0 - fv) + below * fv).round_ties_even() as u8;
        }
        Some(colour)
    }

    /// The colour at the centre of pixel (x, y): straight r, g, b in 0..255, alpha in 0..1.
    pub fn at(&self, x: usize, y: usize) -> [f64; 4] {
        let (u, v) = self.inverse.apply(x as f64 + 0.5, y as f64 + 0.5);
        // Bilinear between the four texels around the point, premultiplied, wrapping around the tile.
        let (u, v) = (u - 0.5, v - 0.5);
        let (u0, v0) = (u.floor(), v.floor());
        let (fu, fv) = (u - u0, v - v0);
        let (w, h) = (self.width as i64, self.height as i64);
        let texel = |i: i64, j: i64| -> [f64; 4] {
            let (i, j) = if self.clamp { (i.clamp(0, w - 1) as usize, j.clamp(0, h - 1) as usize) } else { (i.rem_euclid(w) as usize, j.rem_euclid(h) as usize) };
            let p = &self.tile[(j * self.width + i) * 4..(j * self.width + i) * 4 + 4];
            let a = p[3] as f64 / 255.0;
            [p[0] as f64 * a, p[1] as f64 * a, p[2] as f64 * a, a]
        };
        let (i, j) = (u0 as i64, v0 as i64);
        let (c00, c10, c01, c11) = (texel(i, j), texel(i + 1, j), texel(i, j + 1), texel(i + 1, j + 1));
        let mut c = [0.0; 4];
        for k in 0..4 {
            c[k] = (c00[k] * (1.0 - fu) + c10[k] * fu) * (1.0 - fv) + (c01[k] * (1.0 - fu) + c11[k] * fu) * fv;
        }
        if c[3] <= 0.0 {
            return [0.0; 4];
        }
        [c[0] / c[3], c[1] / c[3], c[2] / c[3], c[3]]
    }
}

fn chain<'a>(first: &'a Element, ids: &HashMap<&str, &'a Element>) -> Vec<&'a Element> {
    let mut chain: Vec<&Element> = vec![first];
    while chain.len() < 16 {
        let last = chain[chain.len() - 1];
        let Some(href) = last.attr("href").or_else(|| last.attr("xlink:href")).map(str::trim) else { break };
        let Some(&next) = href.strip_prefix('#').and_then(|h| ids.get(h)) else { break };
        if next.name != "pattern" || chain.iter().any(|g| std::ptr::eq(*g, next)) {
            break;
        }
        chain.push(next);
    }
    chain
}

fn inherited<'a>(chain: &[&'a Element], name: &str) -> Option<&'a str> {
    chain.iter().find_map(|g| g.attr(name))
}

/// A rectangle's attribute: a fraction of the box (numbers and percentages) for objectBoundingBox, else a length or a
/// percentage of the viewport's width (x, width) or height (y, height).
fn region_value(text: Option<&str>, default: f64, bbox_units: bool, of: f64) -> f64 {
    let text = text.map(str::trim);
    if bbox_units {
        return text.and_then(|t| number(Some(t))).unwrap_or(default);
    }
    match text {
        Some(t) if t.ends_with('%') => number(Some(t)).map_or(default * of, |f| f * of),
        Some(t) => length(Some(t)).unwrap_or(default * of),
        None => default * of,
    }
}

/// The view box mapped into a `w`×`h` viewport by `preserveAspectRatio` (none, else contained and centred, as the
/// root's).
pub(crate) fn fit(view: [f64; 4], w: f64, h: f64, aspect: Option<&str>) -> M {
    let (sx, sy, tx, ty) = aspect_fit(view, w, h, aspect);
    M::new(sx as f32, 0.0, 0.0, sy as f32, (tx - view[0] * sx) as f32, (ty - view[1] * sy) as f32)
}

/// The scale along each axis and the offset placing the view box `view` (x, y, width, height) in `w` by `h` as
/// `preserveAspectRatio` says (SVG 2 §8.6): `none` stretched; else one scale, the smaller (`meet`, the default) or the
/// larger (`slice`: covering, the rest cut), aligned by `xMin`/`xMid`/`xMax` and `YMin`/`YMid`/`YMax` (`xMidYMid` by
/// default). Before, every value but `none` was `xMidYMid meet`: Discord's login artwork (`xMinYMin slice`, an image
/// covering the window) was drawn narrower than the window, centred, bars at its sides.
pub(crate) fn aspect_fit(view: [f64; 4], w: f64, h: f64, aspect: Option<&str>) -> (f64, f64, f64, f64) {
    let (sx, sy) = (w / view[2], h / view[3]);
    let mut words = aspect.unwrap_or("").split_ascii_whitespace();
    let mut align = words.next().unwrap_or("xMidYMid");
    if align == "defer" {
        align = words.next().unwrap_or("xMidYMid");
    }
    if align == "none" {
        return (sx, sy, 0.0, 0.0);
    }
    let slice = words.next() == Some("slice");
    let s = if slice { sx.max(sy) } else { sx.min(sy) };
    let part = |at: Option<&str>| match at {
        Some(a) if a.ends_with("Min") => 0.0,
        Some(a) if a.ends_with("Max") => 1.0,
        _ => 0.5,
    };
    let (ax, ay) = if align.len() == 8 { (part(align.get(0..4)), part(align.get(4..8))) } else { (0.5, 0.5) };
    (s, s, (w - view[2] * s) * ax, (h - view[3] * s) * ay)
}

impl Context<'_> {
    /// The pattern `first` painting an element whose box is `bbox`, drawn in `local`; None when it paints nothing.
    pub(crate) fn pattern(&self, first: &Element, bbox: Option<[f32; 4]>, local: &M, viewport: V2) -> Option<PatternShader> {
        if self.nesting.get() > 6 {
            return None;
        }
        let chain = chain(first, self.ids);
        let units_bbox = inherited(&chain, "patternUnits").map(str::trim) != Some("userSpaceOnUse");
        let content_bbox = inherited(&chain, "patternContentUnits").map(str::trim) == Some("objectBoundingBox");
        let b = bbox.map(|b| [b[0] as f64, b[1] as f64, (b[2] - b[0]) as f64, (b[3] - b[1]) as f64]);
        if (units_bbox || content_bbox) && !b.is_some_and(|b| b[2] > 0.0 && b[3] > 0.0) {
            return None;
        }
        let bb = b.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let (vw, vh) = (viewport.x as f64, viewport.y as f64);
        let value = |name: &str, of: f64| region_value(inherited(&chain, name), 0.0, units_bbox, of);
        let (mut x, mut y, mut w, mut h) = (value("x", vw), value("y", vh), value("width", vw), value("height", vh));
        if units_bbox {
            (x, y, w, h) = (bb[0] + x * bb[2], bb[1] + y * bb[3], w * bb[2], h * bb[3]);
        }
        if !(w > 0.0 && h > 0.0) {
            return None;
        }
        let pattern_transform = inherited(&chain, "patternTransform").map(parse_transform).unwrap_or(IDENTITY);
        // Pattern space to the canvas; the tile's pixels at the canvas's scale along each of its axes.
        let total = D6::from(&pattern_transform).then(&D6::from(local));
        let (scale_x, scale_y) = ((total.a * total.a + total.b * total.b).sqrt(), (total.c * total.c + total.d * total.d).sqrt());
        let tile_w = ((w * scale_x).ceil() as usize).clamp(1, 2048);
        let tile_h = ((h * scale_y).ceil() as usize).clamp(1, 2048);
        let (kx, ky) = (tile_w as f64 / w, tile_h as f64 / h);
        // The content's space to the tile's pixels.
        let content = if let Some(view) = inherited(&chain, "viewBox").map(numbers).filter(|v| v.len() == 4 && v[2] > 0.0 && v[3] > 0.0) {
            fit([view[0], view[1], view[2], view[3]], w, h, inherited(&chain, "preserveAspectRatio"))
        } else if content_bbox {
            M::new(bb[2] as f32, 0.0, 0.0, bb[3] as f32, 0.0, 0.0)
        } else {
            IDENTITY
        };
        let to_tile = content.then(&M::scale(kx as f32, ky as f32));
        let owner = chain.iter().find(|g| !g.children.is_empty())?;
        // The tile, and what it draws, taken from MAX_INSTANCED in an instance (the audit's counter-check, E-1).
        if !self.allocate(tile_w * tile_h) {
            return None;
        }
        let mut tile = self.canvas(tile_w, tile_h);
        let paint = self.inherited_by(owner).with(&properties(owner, self.rules));
        self.nesting.set(self.nesting.get() + 1);
        self.within_instance(|| {
            for child in &owner.children {
                self.draw(child, &paint, &to_tile, &mut tile, v2(w as f32, h as f32), 1, None);
            }
        });
        self.nesting.set(self.nesting.get() - 1);
        // The canvas's pixels to the tile's: back through the canvas map, then from the tile's corner.
        let to_tile_pixels = D6 { a: kx, b: 0.0, c: 0.0, d: ky, e: -x * kx, f: -y * ky };
        let inverse = total.inverse()?.then(&to_tile_pixels);
        Some(PatternShader { tile: tile.rgba.into(), width: tile_w, height: tile_h, inverse, clamp: false, kept: None })
    }

    /// The mask `mask: url(#id)` makes on `e` drawn in `local`, the canvas being `width`×`height`; None when it names
    /// no mask element (the element is then drawn unmasked).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mask(&self, value: &str, e: &Element, local: &M, viewport: V2, width: usize, height: usize, depth: u32) -> Option<Mask> {
        let (id, _) = url_reference(value.trim())?;
        let &m = self.ids.get(id)?;
        if m.name != "mask" || self.nesting.get() > 6 {
            return None;
        }
        let units_bbox = m.attr("maskUnits").map(str::trim) != Some("userSpaceOnUse");
        let content_bbox = m.attr("maskContentUnits").map(str::trim) == Some("objectBoundingBox");
        let b = self.object_bbox(e, viewport, depth).map(|b| [b[0] as f64, b[1] as f64, (b[2] - b[0]) as f64, (b[3] - b[1]) as f64]);
        if (units_bbox || content_bbox) && !b.is_some_and(|b| b[2] > 0.0 && b[3] > 0.0) {
            return Some(Mask::empty());
        }
        let bb = b.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let (vw, vh) = (viewport.x as f64, viewport.y as f64);
        let region = |name: &str, default: f64, of: f64| region_value(m.attr(name), default, units_bbox, of);
        let (mut x, mut y, mut w, mut h) = (region("x", -0.1, vw), region("y", -0.1, vh), region("width", 1.2, vw), region("height", 1.2, vh));
        if units_bbox {
            (x, y, w, h) = (bb[0] + x * bb[2], bb[1] + y * bb[3], w * bb[2], h * bb[3]);
        }
        if !(w > 0.0 && h > 0.0) {
            return Some(Mask::empty());
        }
        let content = if content_bbox { M::new(bb[2] as f32, 0.0, 0.0, bb[3] as f32, bb[0] as f32, bb[1] as f32).then(local) } else { *local };
        // The layer, and what it draws, taken from MAX_INSTANCED in an instance (the audit's counter-check, E-1): past
        // it the element is masked out.
        if !self.allocate(width * height) {
            return Some(Mask::empty());
        }
        let mut layer = self.canvas(width, height);
        let paint = self.inherited_by(m).with(&properties(m, self.rules));
        self.nesting.set(self.nesting.get() + 1);
        self.within_instance(|| {
            for child in &m.children {
                self.draw(child, &paint, &content, &mut layer, viewport, depth + 1, None);
            }
        });
        self.nesting.set(self.nesting.get() - 1);
        let alpha_only = get(&properties(m, self.rules), "mask-type").map(str::trim) == Some("alpha");
        let mut mask = Mask::new(0, 0, width, height);
        // The region: a rectangle in the element's user space, its coverage multiplying the mask.
        let corners = [v2(x as f32, y as f32), v2((x + w) as f32, y as f32), v2((x + w) as f32, (y + h) as f32), v2(x as f32, (y + h) as f32)];
        let region: Vec<Vec<V2>> = vec![corners.iter().map(|&c| local.apply(c)).collect()];
        let mut raster = Raster::new(width, height);
        raster.msaa = self.msaa;
        let pixels = &layer.rgba;
        raster.rows(&region, false, 0..usize::MAX, |row, left, coverage| {
            for (x, &covered) in (left..).zip(coverage.iter()) {
                let c = covered.min(1.0);
                if c <= 0.0 {
                    continue;
                }
                let p = &pixels[(row * width + x) * 4..(row * width + x) * 4 + 4];
                let a = p[3] as f32 / 255.0;
                let value = if alpha_only {
                    a
                } else {
                    (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0 * a
                };
                if let Some(v) = mask.get_mut(x, row) {
                    *v = value * c;
                }
            }
        });
        Some(mask)
    }

    /// The mask `e` is drawn within when it has a `mask` of its own: that mask intersected with the clip around it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mask_within(
        &self,
        p: &[(String, String)],
        e: &Element,
        local: &M,
        viewport: V2,
        canvas: &Canvas,
        outer: Option<&Mask>,
        depth: u32,
    ) -> Option<Mask> {
        let value = get(p, "mask")?.trim();
        if value == "none" {
            return None;
        }
        let own = self.mask(value, e, local, viewport, canvas.width, canvas.height(), depth)?;
        Some(match outer {
            Some(o) => own.intersect(o),
            None => own,
        })
    }
}
