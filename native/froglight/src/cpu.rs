//! FROGLIGHT_RENDERER=cpu: a window drawn without a graphics device and without the engine (Windows). The page's draw list
//! is rasterised on the CPU into the window's pixels (32-bit, BGRX), shown with GDI (SetDIBitsToDevice at WM_PAINT): no
//! Engine.dll loaded, no Direct3D device, no driver. A small tool window's private bytes are then the process's own
//! (Rust's heap, the page, its logic, a frame's pixels) and not the driver's ~22 MB (the AMD D3D11 driver; WARP's 27 MB).
//!
//! The arithmetic is the engine's UI shader's (ui.frag.hlsl, FROG_UI_LCD), pixel for pixel: a quad covers the pixels whose
//! centres it holds; rectangles, rings and shapes (modes 2, 3, 11, 12) by their signed distances and a box filter one
//! pixel wide; images sampled bilinearly; text as the engine rasterises it under its "edge" preset (DirectWrite's ClearType
//! 3x1 texture, quarter-pixel pens at scale 1, Skia's coverage tables and RGB565, lilyframe_svg::lcd_glyph) blended per
//! channel; the scissor of each clip and its rounded corners; layers folded (their alpha and colour matrix into their
//! items, as renderer.rs folds most of them); backdrops (CSS backdrop-filter: what is under the box filtered, its blurs
//! mirrored at its edges, cut by its corners, `Raster::backdrop`). Not drawn yet: layers that need a target of their own
//! (blend modes, blurs: their content is drawn as a folded layer's; mask layers are composed, `draw_in`), dashed and dotted borders
//! (drawn solid), the halo of mode 3, colour glyphs (emoji), video and canvases on the GPU, web views. Input: the mouse's
//! buttons, its moves and wheel, and characters typed; scripted steps --click, --move, --wheel-at, --wait and --shot; --capture.
//!
//! A frame changed is drawn again only where its quads differ from those its pixels show: the tiles of 32 px they touch
//! (damage.rs), and only those are shown again. FROGLIGHT_CPU_FULL=1 draws each frame whole.
//!
//! A prototype behind a flag: what it measures is in the branch's report (perf/froglight-idle-memory).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use lilyframe_host::draw::{ColorMatrix, DrawList, Item, ItemKind, NodeFilter, Rect, Shape, Tilt};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::session::Input;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};
use lilyframe_host::{Pointer, PointerKind, keys};

use crate::{Args, Step, js, sys};

/// Whether FROGLIGHT_RENDERER asks for the CPU renderer ("cpu", any case).
pub fn wanted() -> bool {
    std::env::var("FROGLIGHT_RENDERER").is_ok_and(|v| v.trim().eq_ignore_ascii_case("cpu"))
}

// ---- The host: glyphs, images and textures in memory, by number. ----

enum Tex {
    /// Straight RGBA, a row after another.
    Rgba { w: u32, h: u32, px: Vec<u8> },
    /// A glyph's raw ClearType coverage, three bytes a pixel.
    Lcd { w: u32, h: u32, rgb: Vec<u8> },
}

struct CpuHost {
    scale: f32,
    textures: HashMap<u32, Tex>,
    keyed: HashMap<String, u32>,
    next: u32,
    /// (face, device size's bits, code point, quarter pen) -> the glyph made, None where the face has none.
    glyphs: HashMap<(String, u32, u32, u8), Option<Glyph>>,
    images: ImageStore,
    clipboard: Option<String>,
}

impl CpuHost {
    fn add(&mut self, t: Tex) -> u32 {
        self.next += 1;
        self.textures.insert(self.next, t);
        self.next
    }

    fn lcd(&mut self, font: &str, size: f32, codepoint: u32, quarter: u8) -> Option<Glyph> {
        let px = (size * self.scale).max(1.0);
        let key = (font.to_string(), px.to_bits(), codepoint, quarter);
        if let Some(g) = self.glyphs.get(&key) {
            return *g;
        }
        let s = self.scale;
        let made = lilyframe_svg::lcd_glyph(font, px, codepoint, quarter).map(|m| {
            let texture = if m.width > 0 && m.height > 0 {
                self.add(Tex::Lcd { w: m.width as u32, h: m.height as u32, rgb: m.rgb })
            } else {
                0
            };
            Glyph {
                texture,
                width: m.width as f32 / s,
                height: m.height as f32 / s,
                bearing_x: m.left as f32 / s,
                bearing_y: -(m.top as f32) / s,
                uv: Rect::new(0.0, 0.0, 1.0, 1.0),
            }
        });
        self.glyphs.insert(key, made);
        made
    }

    /// What a rest gives back: the glyphs (made again when drawn, a few µs each).
    fn trim(&mut self) {
        for g in self.glyphs.drain().filter_map(|(_, g)| g) {
            if g.texture != 0 {
                self.textures.remove(&g.texture);
            }
        }
        self.glyphs.shrink_to_fit();
        self.textures.shrink_to_fit();
    }
}

impl Textures for CpuHost {
    fn texture(&mut self, key: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&id) = self.keyed.get(key) {
            return id;
        }
        let id = self.add(Tex::Rgba { w: width, h: height, px: make() });
        self.keyed.insert(key.to_string(), id);
        id
    }

    fn replace_texture(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) -> u32 {
        self.forget_texture(key);
        let id = self.add(Tex::Rgba { w: width, h: height, px: rgba.to_vec() });
        self.keyed.insert(key.to_string(), id);
        id
    }

    fn forget_texture(&mut self, key: &str) {
        if let Some(id) = self.keyed.remove(key) {
            self.textures.remove(&id);
        }
    }
}

impl Host for CpuHost {
    fn glyph(&mut self, font_file: &str, size: f32, codepoint: u32) -> Option<Glyph> {
        self.lcd(font_file, size, codepoint, 0)
    }

    fn place_glyph(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32) -> Option<(Glyph, f32)> {
        // At scale 1, the engine's corrected faces' quarter-pixel pens (host.rs's place_glyph_of).
        if self.scale == 1.0 {
            let shifted = pen_x + 0.125;
            let whole = shifted.floor();
            let quarter = (((shifted - whole) * 4.0) as i32).clamp(0, 3) as u8;
            let g = self.lcd(font_file, size, codepoint, quarter)?;
            return Some((g, whole + g.bearing_x));
        }
        let g = self.lcd(font_file, size, codepoint, 0)?;
        Some((g, self.snap(pen_x + g.bearing_x)))
    }

    fn place_glyph_variant(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32, _grayscale: bool) -> Option<(Glyph, f32)> {
        self.place_glyph(font_file, size, codepoint, pen_x)
    }

    fn text_corrected(&mut self, _font_file: &str, _size: f32) -> bool {
        true
    }

    fn snap(&self, v: f32) -> f32 {
        lilyframe_host::draw::round(v * self.scale) / self.scale
    }

    fn round_shapes(&self) -> bool {
        true
    }

    fn cut_shapes(&self) -> bool {
        true
    }

    fn round_clips(&self) -> bool {
        true
    }

    fn blurs_layers(&self) -> bool {
        false
    }

    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let mut images = std::mem::replace(&mut self.images, ImageStore::new(HashMap::new()));
        let result = images.image(key, rounded, shown, &mut |_, w, h, rgba| self.add(Tex::Rgba { w, h, px: rgba.to_vec() }));
        for texture in images.take_dropped() {
            self.textures.remove(&texture);
        }
        self.images = images;
        result
    }

    fn swap_images(&mut self, images: &mut ImageStore) -> bool {
        std::mem::swap(&mut self.images, images);
        true
    }

    fn drop_images(&mut self, mut images: ImageStore) {
        for texture in images.take_textures().into_iter().chain(images.take_dropped()) {
            self.textures.remove(&texture);
        }
    }

    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }

    fn image_size_in(&self, address: &str, width: f32, height: f32) -> Option<(f32, f32)> {
        self.images.size_in(address, width, height)
    }

    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }

    fn image_refused(&mut self, key: &str) -> bool {
        self.images.take_refused(key)
    }

    fn gradients_at_once(&mut self, on: bool) -> Option<u64> {
        self.images.gradients_at_once(on)
    }

    fn pictures_ahead(&mut self, on: bool) -> bool {
        self.images.ahead = on;
        true
    }

    fn forget_image(&mut self, key: &str) {
        for texture in self.images.forget(key) {
            self.textures.remove(&texture);
        }
    }

    fn raster_unwanted(&mut self, key: &str) {
        self.images.unwanted(key);
    }

    fn svg_motion_time(&mut self, time: f64) {
        self.images.set_motion_time(time);
    }

    fn svg_moving(&self) -> bool {
        self.images.moving()
    }

    fn images_next_change(&self) -> Option<f64> {
        self.images.next_change()
    }

    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }

    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }

    fn svg_overflow(&self, address: &str, width: f32, height: f32) -> Option<[f64; 4]> {
        self.images.svg_overflow(address, width, height)
    }

    fn clipboard_set(&mut self, text: &str) {
        self.clipboard = Some(text.to_string());
    }

    fn clipboard_get(&mut self) -> Option<String> {
        self.clipboard.clone()
    }
}

// ---- The rasteriser: the UI shader's arithmetic, per pixel. ----

/// The window's pixels: 0x00RRGGBB (a DIB's BGRX in memory), a row after another from the top.
pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

fn cov(d: f32, upp: f32) -> f32 {
    (0.5 - d / upp).clamp(0.0, 1.0)
}

fn sd_round_rect(p: (f32, f32), h: (f32, f32), r: f32) -> f32 {
    let q = (p.0.abs() - h.0 + r, p.1.abs() - h.1 + r);
    let outside = (q.0.max(0.0).powi(2) + q.1.max(0.0).powi(2)).sqrt();
    outside + q.0.max(q.1).min(0.0) - r
}

fn sd_ellipse(k: (f32, f32), r: (f32, f32)) -> f32 {
    if r.0 == r.1 {
        return (k.0 * k.0 + k.1 * k.1).sqrt() - r.0;
    }
    let n = (k.0 / r.0, k.1 / r.1);
    let g = (2.0 * k.0 / (r.0 * r.0), 2.0 * k.1 / (r.1 * r.1));
    (n.0 * n.0 + n.1 * n.1 - 1.0) / (g.0 * g.0 + g.1 * g.1).sqrt().max(1e-6)
}

fn sd_corner_rect(p: (f32, f32), h: (f32, f32), rx: [f32; 4], ry: [f32; 4]) -> f32 {
    let d = (p.0.abs() - h.0, p.1.abs() - h.1);
    let mut dist = (d.0.max(0.0).powi(2) + d.1.max(0.0).powi(2)).sqrt() + d.0.max(d.1).min(0.0);
    for c in 0..4 {
        let r = (rx[c], ry[c]);
        let side = (if c == 1 || c == 2 { 1.0 } else { -1.0 }, if c >= 2 { 1.0 } else { -1.0 });
        if r.0 > 0.0 && r.1 > 0.0 {
            let k = (p.0 * side.0 - (h.0 - r.0), p.1 * side.1 - (h.1 - r.1));
            if k.0 > 0.0 && k.1 > 0.0 {
                dist = dist.max(sd_ellipse(k, r));
            }
        }
    }
    dist
}

fn unpack(rgba: u32) -> [f32; 4] {
    [(rgba >> 24) as f32 / 255.0, ((rgba >> 16) & 0xFF) as f32 / 255.0, ((rgba >> 8) & 0xFF) as f32 / 255.0, (rgba & 0xFF) as f32 / 255.0]
}

fn fade(rgba: u32, alpha: f32) -> u32 {
    (rgba & 0xFFFF_FF00) | (((rgba & 0xFF) as f32 * alpha).round_ties_even().clamp(0.0, 255.0) as u32)
}

/// A texel of straight RGBA sampled bilinearly at (u, v) (clamped at the edges), as the GPU's linear sampler.
fn sample(w: u32, h: u32, px: &[u8], u: f32, v: f32) -> [f32; 4] {
    let (fx, fy) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let at = |x: f32, y: f32| {
        let xi = (x as i64).clamp(0, w as i64 - 1) as usize;
        let yi = (y as i64).clamp(0, h as i64 - 1) as usize;
        let o = (yi * w as usize + xi) * 4;
        if o + 3 < px.len() { [px[o] as f32, px[o + 1] as f32, px[o + 2] as f32, px[o + 3] as f32] } else { [0.0; 4] }
    };
    let (a, b, c, d) = (at(x0, y0), at(x0 + 1.0, y0), at(x0, y0 + 1.0), at(x0 + 1.0, y0 + 1.0));
    let mut out = [0.0; 4];
    for i in 0..4 {
        let top = a[i] + (b[i] - a[i]) * tx;
        let bottom = c[i] + (d[i] - c[i]) * tx;
        out[i] = (top + (bottom - top) * ty) / 255.0;
    }
    out
}

/// Blends a straight colour at coverage `a` over the pixel (the shader's premultiplied output, ONE / INV_SRC_ALPHA).
fn blend(dst: &mut u32, c: [f32; 3], a: f32) {
    let d = *dst;
    let ch = |shift: u32, s: f32| {
        let dv = ((d >> shift) & 0xFF) as f32 / 255.0;
        (((s * a + dv * (1.0 - a)) * 255.0).round().clamp(0.0, 255.0) as u32) << shift
    };
    *dst = ch(16, c[0]) | ch(8, c[1]) | ch(0, c[2]);
}

/// What makes local device pixels (`s` to a unit) of the screen's on a plane seen in depth, to be divided by its last row (1
/// over the plane's own w there); none for one seen from its edge.
fn undone(map: &Tilt, s: f64) -> Option<Tilt> {
    let [x, y, w] = *map;
    lilyframe_host::draw::undone(&[[x[0], x[1], x[2] * s], [y[0], y[1], y[2] * s], [w[0] / s, w[1] / s, w[2]]])
}

/// The point of a plane drawn at the middle of a pixel, in local device pixels, and how many of them a pixel across goes by;
/// none behind the eye.
fn seen_at(back: &Tilt, sx: f32, sy: f32) -> Option<((f32, f32), f32)> {
    let at = |row: [f64; 3]| row[0] * f64::from(sx) + row[1] * f64::from(sy) + row[2];
    let [x, y, w] = *back;
    let near = at(w);
    if !(near > 0.0) {
        return None;
    }
    let (lx, ly) = (at(x) / near, at(y) / near);
    let across = ((x[0] - lx * w[0]) / near).hypot((y[0] - ly * w[0]) / near);
    Some(((lx as f32, ly as f32), (across as f32).max(1e-6)))
}

struct Raster<'a> {
    list: &'a DrawList,
    host: &'a CpuHost,
    scale: f32,
    rows: &'static [[u8; 256]; 8],
    /// Rectangles' cores filled a run of pixels at once (false: pixel by pixel, to check that they are the same).
    runs: bool,
}

/// Where a quad lands: what `Raster::item` needs to paint it, and the pixels it may touch.
struct Cover<'b> {
    shape: Option<&'b Shape>,
    tex: Option<&'b Tex>,
    /// The matrix's inverse (local device pixels from screen ones), its translation in device pixels, the matrix.
    inverse: Option<([f32; 4], (f32, f32), [f32; 6])>,
    /// Of a plane seen in depth: what makes local device pixels of screen ones, divided by its last row (`inverse` then says
    /// only that there is a matrix).
    back: Option<Tilt>,
    /// The quad drawn, local device pixels.
    quad: (f32, f32, f32, f32),
    /// The item's rectangle, device pixels.
    rect: (f32, f32, f32, f32),
    round_clip: Option<((f32, f32), (f32, f32), [f32; 4])>,
    /// The pixels it may touch: `[x0, y0, x1, y1)`, in the frame, not empty.
    area: [i32; 4],
}

impl<'a> Raster<'a> {
    /// Where the item lands in a frame `w` by `h`, None where it draws nothing (off the frame, cut away, its texture or
    /// shape gone).
    fn cover(&self, item: &Item, w: i32, h: i32) -> Option<Cover<'a>> {
        let s = self.scale;
        let kind = item.kind;
        let shape = if kind == ItemKind::Shape { (item.texture as usize).checked_sub(1).and_then(|i| self.list.shapes.get(i)) } else { None };
        if kind == ItemKind::Shape && shape.is_none() {
            return None;
        }
        let tex = match kind {
            ItemKind::Image | ItemKind::Glyph => Some(self.host.textures.get(&item.texture)?),
            ItemKind::Shape => shape.filter(|sh| sh.is_cut() && sh.image != 0).and_then(|sh| self.host.textures.get(&sh.image)),
            // (A backdrop: its box, where it reads and draws; `backdrop` paints it.)
            ItemKind::Rect | ItemKind::Ring | ItemKind::Backdrop => None,
            _ => return None,
        };
        let sdf = matches!(kind, ItemKind::Rect | ItemKind::Ring | ItemKind::Shape);
        let r = item.rect;
        let (rx0, ry0, rx1, ry1) = (r.x * s, r.y * s, (r.x + r.w) * s, (r.y + r.h) * s);
        // The quad drawn (local device pixels): the item's, a shape's part of it, grown under a matrix for its edges.
        let (mut qx0, mut qy0, mut qx1, mut qy1) = (rx0, ry0, rx1, ry1);
        let matrix = if item.matrix > 0 { self.list.matrices.get(item.matrix as usize - 1).copied() } else { None };
        let back = match self.list.tilt(item.matrix) {
            Some(map) => Some(undone(map, f64::from(s))?),
            None => None,
        };
        if let Some(sh) = shape
            && !sh.part.is_empty()
            && matrix.is_none()
        {
            let p = &sh.part;
            (qx0, qy0) = (p.x.max(r.x) * s, p.y.max(r.y) * s);
            (qx1, qy1) = ((p.right().min(r.right()) * s).max(qx0), (p.bottom().min(r.bottom()) * s).max(qy0));
        }
        if matrix.is_some() && sdf {
            let m = 1.5 * s;
            (qx0, qy0, qx1, qy1) = (qx0 - m, qy0 - m, qx1 + m, qy1 + m);
        }
        // Local device pixels from screen ones: the matrix's inverse (in device pixels, its translation times the scale).
        let inverse = match matrix {
            Some(m) if back.is_some() => Some(([1.0, 0.0, 0.0, 1.0], (0.0, 0.0), m)),
            Some(m) => {
                let det = m[0] * m[3] - m[1] * m[2];
                if det.abs() < 1e-12 {
                    return None;
                }
                // (m maps (x, y) to (m0 x + m2 y + m4, m1 x + m3 y + m5): local x = (m3 dx - m2 dy) / det, local
                // y = (-m1 dx + m0 dy) / det.)
                let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
                Some(([a, b, c, d], (m[4] * s, m[5] * s), m))
            }
            None => None,
        };
        // The pixels the quad may cover: its box on screen, within the clip's scissor and the frame.
        let (mut bx0, mut by0, mut bx1, mut by1) = match inverse {
            None => ((qx0 - 0.5).ceil(), (qy0 - 0.5).ceil(), (qx1 - 0.5).ceil(), (qy1 - 0.5).ceil()),
            Some(_) if back.is_some() => {
                let b = self.list.drawn_bounds(item.matrix, Rect::new(qx0 / s, qy0 / s, (qx1 - qx0) / s, (qy1 - qy0) / s));
                ((b.x * s).floor(), (b.y * s).floor(), (b.right() * s).ceil(), (b.bottom() * s).ceil())
            }
            Some((_, t, m)) => {
                let corners = [(qx0, qy0), (qx1, qy0), (qx0, qy1), (qx1, qy1)].map(|(x, y)| (m[0] * x + m[2] * y + t.0, m[1] * x + m[3] * y + t.1));
                let (mut lx, mut ly, mut hx, mut hy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for (x, y) in corners {
                    (lx, ly, hx, hy) = (lx.min(x), ly.min(y), hx.max(x), hy.max(y));
                }
                (lx.floor(), ly.floor(), hx.ceil(), hy.ceil())
            }
        };
        let mut round_clip = None;
        if item.clip >= 0 {
            let c = self.list.clips.get(item.clip as usize)?;
            let left = f64::from((c.x * s).floor());
            let top = f64::from((c.y * s).floor());
            let right = left + f64::from((c.w * s).ceil());
            let bottom = top + f64::from((c.h * s).ceil());
            bx0 = bx0.max(left.max(-1e7) as f32);
            by0 = by0.max(top.max(-1e7) as f32);
            bx1 = bx1.min(right.min(1e7) as f32);
            by1 = by1.min(bottom.min(1e7) as f32);
            if let Some(round) = self.list.clip_rounds.get(item.clip as usize).filter(|r| r.is_round()) {
                let plain = matrix.is_none() || self.list.translation(item.matrix).is_some();
                if plain {
                    let cr = round.rect;
                    let (chw, chh) = (cr.w * 0.5 * s, cr.h * 0.5 * s);
                    round_clip = Some(((cr.x * s + chw, cr.y * s + chh), (chw, chh), round.radii.map(|v| v * s)));
                }
            }
        }
        let (bx0, by0) = (bx0.max(0.0) as i32, by0.max(0.0) as i32);
        let (bx1, by1) = (bx1.min(w as f32) as i32, by1.min(h as f32) as i32);
        if bx1 <= bx0 || by1 <= by0 {
            return None;
        }
        Some(Cover { shape, tex, inverse, back, quad: (qx0, qy0, qx1, qy1), rect: (rx0, ry0, rx1, ry1), round_clip, area: [bx0, by0, bx1, by1] })
    }

    /// What the item paints, as a number: its bytes, with its clip's rounded corners, its matrix and its shape in place
    /// of their indices (a clip pushed before it moves no pixel of it). The clip's rectangle is in the item's area (its
    /// scissor), not in the number. A texture's number is never given twice (`CpuHost::add`), so its pixels are its
    /// number; an image or glyph whose texture is gone has no area at all.
    fn key(&self, item: &Item) -> u64 {
        let mut plain = *item;
        plain.clip = -1;
        plain.matrix = 0;
        let mut k = crate::damage::Key::new();
        let shape = if item.kind == ItemKind::Shape { (item.texture as usize).checked_sub(1).and_then(|i| self.list.shapes.get(i)) } else { None };
        if item.kind == ItemKind::Shape {
            plain.texture = 0;
        }
        k.eat_plain(&plain);
        if item.clip >= 0
            && let Some(r) = self.list.clip_rounds.get(item.clip as usize)
        {
            k.eat_plain(r);
        }
        if item.matrix > 0
            && let Some(m) = self.list.matrices.get(item.matrix as usize - 1)
        {
            k.eat_plain(m);
        }
        if let Some(map) = self.list.tilt(item.matrix) {
            k.eat_plain(map);
        }
        if let Some(sh) = shape {
            k.eat_plain(sh);
        }
        k.done()
    }

    /// The item painted, its pixels cut to `scissor` (`[x0, y0, x1, y1)`).
    fn item(&self, frame: &mut Frame, item: &Item, scissor: [i32; 4]) {
        if item.kind == ItemKind::Backdrop {
            self.backdrop(frame, item, scissor);
            return;
        }
        let Some(cover) = self.cover(item, frame.w, frame.h) else { return };
        let [bx0, by0, bx1, by1] = cover.area;
        let (bx0, by0, bx1, by1) = (bx0.max(scissor[0]), by0.max(scissor[1]), bx1.min(scissor[2]), by1.min(scissor[3]));
        if bx1 <= bx0 || by1 <= by0 {
            return;
        }
        let Cover { shape, tex, inverse, back, quad: (qx0, qy0, qx1, qy1), rect: (rx0, ry0, rx1, ry1), round_clip, area: _ } = cover;
        let s = self.scale;
        let kind = item.kind;
        let (cx, cy) = ((rx0 + rx1) * 0.5, (ry0 + ry1) * 0.5);
        let (hw, hh) = ((rx1 - rx0) * 0.5, (ry1 - ry0) * 0.5);
        let color = unpack(item.rgba);
        let mut upp = match inverse {
            Some((inv, _, _)) => (inv[0] * inv[0] + inv[1] * inv[1]).sqrt().max(1e-6),
            None => 1.0,
        };
        let shape_data = shape.map(|sh| {
            let sc = |a: [f32; 4]| a.map(|v| v * s);
            let (srx, sry, w) = (sc(sh.rx), sc(sh.ry), if sh.is_cut() { [0.0; 4] } else { sc(sh.widths) });
            let c = [sh.cut[0] * s - cx, sh.cut[1] * s - cy, sh.cut[2] * s, sh.cut[3] * s];
            let mut map = [0.0f32; 4];
            if sh.image != 0 && sh.image_rect.w > 0.0 && sh.image_rect.h > 0.0 {
                let (ir, uv) = (&sh.image_rect, &sh.image_uv);
                let (su, sv) = (uv.w / (ir.w * s), uv.h / (ir.h * s));
                map = [su, sv, uv.x + (cx - ir.x * s) * su, uv.y + (cy - ir.y * s) * sv];
            }
            (sh.is_cut(), srx, sry, w, c, map)
        });
        let rows = self.rows;
        // A rectangle's core, where its coverage is whole (its distance at most -0.5 px): the colour as it is, opaque
        // or at its alpha, without its distance worked out (the same bytes as the shader's, its arithmetic exact there).
        let core = (kind == ItemKind::Rect && inverse.is_none() && round_clip.is_none()).then(|| {
            let r = item.radius.max(item.bottom_radius) * s;
            let opaque = (item.rgba & 0xFF) == 0xFF;
            (r, opaque, item.rgba >> 8)
        });
        for py in by0..by1 {
            let row = &mut frame.px[(py * frame.w) as usize..((py + 1) * frame.w) as usize];
            // A rectangle's core on this row is one run of pixels (its distance from the centre across at most a bound):
            // found from each end by the core's own test, filled at once; the pixels either side of it, one by one.
            let (mut run0, mut run1) = (bx1, bx1);
            if let Some((r, opaque, rgb)) = core.filter(|_| self.runs) {
                let ay = (py as f32 + 0.5 - cy).abs();
                let inside = |px: i32| {
                    let ax = (px as f32 + 0.5 - cx).abs();
                    (ay <= hh - r - 0.5 && ax <= hw - 0.5) || (ay <= hh - 0.5 && ax <= hw - r - 0.5)
                };
                let mut a = bx0;
                while a < bx1 && !inside(a) {
                    a += 1;
                }
                let mut b = bx1;
                while b > a && !inside(b - 1) {
                    b -= 1;
                }
                if a < b {
                    let run = &mut row[a as usize..b as usize];
                    if opaque {
                        run.fill(rgb);
                    } else if color[3] > 0.001 {
                        for dst in run {
                            blend(dst, [color[0], color[1], color[2]], color[3]);
                        }
                    }
                    (run0, run1) = (a, b);
                }
            }
            for px in (bx0..run0).chain(run1..bx1) {
                let (sx, sy) = (px as f32 + 0.5, py as f32 + 0.5);
                let (lx, ly) = match inverse {
                    None => (sx, sy),
                    Some(_) if back.is_some() => {
                        let Some((at, units)) = back.as_ref().and_then(|back| seen_at(back, sx, sy)) else { continue };
                        if at.0 < qx0 || at.0 >= qx1 || at.1 < qy0 || at.1 >= qy1 {
                            continue;
                        }
                        upp = units;
                        at
                    }
                    Some((inv, t, _)) => {
                        let (dx, dy) = (sx - t.0, sy - t.1);
                        let (lx, ly) = (inv[0] * dx + inv[2] * dy, inv[1] * dx + inv[3] * dy);
                        if lx < qx0 || lx >= qx1 || ly < qy0 || ly >= qy1 {
                            continue;
                        }
                        (lx, ly)
                    }
                };
                let clip_a = match round_clip {
                    Some((c, h, radii)) => cov(sd_corner_rect((sx - c.0, sy - c.1), h, radii, radii), 1.0),
                    None => 1.0,
                };
                let uv = (lx - cx, ly - cy);
                let dst = &mut row[px as usize];
                match kind {
                    ItemKind::Rect => {
                        if let Some((r, opaque, rgb)) = core {
                            let (ax, ay) = (uv.0.abs(), uv.1.abs());
                            let inside = (ay <= hh - r - 0.5 && ax <= hw - 0.5) || (ay <= hh - 0.5 && ax <= hw - r - 0.5);
                            if inside {
                                if opaque {
                                    *dst = rgb;
                                } else if color[3] > 0.001 {
                                    blend(dst, [color[0], color[1], color[2]], color[3]);
                                }
                                continue;
                            }
                        }
                        let radius = if uv.1 > 0.0 { item.bottom_radius * s } else { item.radius * s };
                        let a = color[3] * cov(sd_round_rect(uv, (hw, hh), radius), upp) * clip_a;
                        if a > 0.001 {
                            blend(dst, [color[0], color[1], color[2]], a);
                        }
                    }
                    ItemKind::Ring => {
                        let d = sd_round_rect(uv, (hw, hh), item.radius * s);
                        let t = (item.thickness * s).max(1.0);
                        let a = color[3] * (cov(d, upp) - cov(d + t, upp)) * clip_a;
                        if a > 0.001 {
                            blend(dst, [color[0], color[1], color[2]], a);
                        }
                    }
                    ItemKind::Shape => {
                        let Some((cut, srx, sry, w, c, map)) = shape_data else { continue };
                        let h = (hw, hh);
                        let mut a = cov(sd_corner_rect(uv, h, srx, sry), upp);
                        if cut && c[2] > 0.0 && c[3] > 0.0 {
                            a *= 1.0 - cov(sd_ellipse((uv.0 - c[0], uv.1 - c[1]), (c[2], c[3])), upp);
                        }
                        if w.iter().any(|&v| v > 0.0) {
                            let inner_half = (h.0 - (w[3] + w[1]) * 0.5, h.1 - (w[0] + w[2]) * 0.5);
                            let centre = ((w[3] - w[1]) * 0.5, (w[0] - w[2]) * 0.5);
                            let irx = [(srx[0] - w[3]).max(0.0), (srx[1] - w[1]).max(0.0), (srx[2] - w[1]).max(0.0), (srx[3] - w[3]).max(0.0)];
                            let iry = [(sry[0] - w[0]).max(0.0), (sry[1] - w[0]).max(0.0), (sry[2] - w[2]).max(0.0), (sry[3] - w[2]).max(0.0)];
                            let inner = if inner_half.0 > 0.0 && inner_half.1 > 0.0 {
                                cov(sd_corner_rect((uv.0 - centre.0, uv.1 - centre.1), inner_half, irx, iry), upp)
                            } else {
                                0.0
                            };
                            a = (a - inner).clamp(0.0, 1.0);
                            let packed = (item.thickness + 0.5) as i32;
                            let sides = packed & 15;
                            if sides != 0 {
                                let e = [uv.1 + h.1, h.0 - uv.0, h.1 - uv.1, uv.0 + h.0];
                                let t: [f32; 4] = std::array::from_fn(|i| if w[i] <= 0.0 { 1e9 } else { e[i] / w[i].max(1e-6) });
                                let mut side = 0;
                                let mut best = t[0];
                                for (i, &v) in t.iter().enumerate().skip(1) {
                                    if v < best {
                                        best = v;
                                        side = i;
                                    }
                                }
                                if sides & (1 << side) == 0 {
                                    a = 0.0;
                                }
                            }
                        }
                        let mut c4 = color;
                        if let Some(Tex::Rgba { w: tw, h: th, px: tp }) = tex
                            && cut
                        {
                            let t = sample(*tw, *th, tp, uv.0 * map[0] + map[2], uv.1 * map[1] + map[3]);
                            c4 = [c4[0] * t[0], c4[1] * t[1], c4[2] * t[2], c4[3] * t[3]];
                        }
                        let a = c4[3] * a * clip_a;
                        if a > 0.001 {
                            blend(dst, [c4[0], c4[1], c4[2]], a);
                        }
                    }
                    ItemKind::Image => {
                        let Some(Tex::Rgba { w: tw, h: th, px: tp }) = tex else { continue };
                        let u = item.uv.x + (lx - rx0) / (rx1 - rx0).max(1e-6) * item.uv.w;
                        let v = item.uv.y + (ly - ry0) / (ry1 - ry0).max(1e-6) * item.uv.h;
                        let t = sample(*tw, *th, tp, u, v);
                        let a = t[3] * color[3] * clip_a;
                        if a > 0.001 {
                            blend(dst, [t[0] * color[0], t[1] * color[1], t[2] * color[2]], a);
                        }
                    }
                    ItemKind::Glyph => {
                        let u = item.uv.x + (lx - rx0) / (rx1 - rx0).max(1e-6) * item.uv.w;
                        let v = item.uv.y + (ly - ry0) / (ry1 - ry0).max(1e-6) * item.uv.h;
                        match tex {
                            Some(Tex::Lcd { w: tw, h: th, rgb }) => {
                                let (tx, ty) = ((u * *tw as f32).floor() as i64, (v * *th as f32).floor() as i64);
                                if tx < 0 || ty < 0 || tx >= *tw as i64 || ty >= *th as i64 {
                                    continue;
                                }
                                let o = ((ty as usize) * (*tw as usize) + tx as usize) * 3;
                                let c8 = [(item.rgba >> 24) & 0xFF, (item.rgba >> 16) & 0xFF, (item.rgba >> 8) & 0xFF];
                                let mut k = [0f32; 3];
                                let mut f = [0f32; 3];
                                for i in 0..3 {
                                    let t = rows[(c8[i] >> 5) as usize][rgb[o + i] as usize] as u32;
                                    let q = if i == 1 { (t >> 2) as f32 / 63.0 } else { (t >> 3) as f32 / 31.0 };
                                    let k8 = (q * color[3] * 255.0).round();
                                    k[i] = k8 / 255.0;
                                    f[i] = ((k8 + 0.25) / 255.0).min(1.0);
                                }
                                if k[0].max(k[1]).max(k[2]) * clip_a <= 0.001 {
                                    continue;
                                }
                                let d = *dst;
                                let ch = |i: usize, shift: u32| {
                                    let dv = ((d >> shift) & 0xFF) as f32 / 255.0;
                                    let out = color[i] * k[i] * clip_a + dv * (1.0 - f[i] * clip_a);
                                    ((out * 255.0).round().clamp(0.0, 255.0) as u32) << shift
                                };
                                *dst = ch(0, 16) | ch(1, 8) | ch(2, 0);
                            }
                            Some(Tex::Rgba { w: tw, h: th, px: tp }) => {
                                let t = sample(*tw, *th, tp, u, v);
                                let a = color[3] * t[3] * clip_a;
                                if a > 0.001 {
                                    blend(dst, [color[0], color[1], color[2]], a);
                                }
                            }
                            None => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The list drawn into a frame whose pixels show the items marked `before` (None: not known, all of it drawn): the
    /// tiles where the two differ drawn again (damage.rs). Gives the rectangles drawn and the list's marks.
    fn redraw(&self, frame: &mut Frame, before: Option<&[crate::damage::Mark]>) -> (Vec<[i32; 4]>, Vec<crate::damage::Mark>) {
        let items = self.folded();
        let areas: Vec<Option<[i32; 4]>> = items.iter().map(|i| self.cover(i, frame.w, frame.h).map(|c| c.area)).collect();
        let marks: Vec<crate::damage::Mark> =
            items.iter().zip(&areas).filter_map(|(i, a)| a.map(|area| crate::damage::Mark { key: self.key(i), area })).collect();
        let rects = match before.and_then(|b| crate::damage::changed(b, &marks)) {
            // A backdrop reads what is drawn under it, past the tiles that changed: a changed frame drawn whole.
            Some(changed) if self.list.has_backdrops && !changed.is_empty() => vec![[0, 0, frame.w, frame.h]],
            Some(changed) => crate::damage::tiles(&changed, frame.w, frame.h),
            None => vec![[0, 0, frame.w, frame.h]],
        };
        for r in &rects {
            self.draw_in(frame, &items, &areas, *r);
        }
        (rects, marks)
    }

    /// A backdrop (CSS backdrop-filter, `DrawList::add_backdrop`), as renderer.rs's `write_backdrop` draws it: what is
    /// drawn under its box (the box through its matrix, the box around it when turned) copied, through its filter's
    /// steps, cut by its corners (round ones, or its own: `round_last_backdrop`) and laid back at its alpha (its layers'
    /// folded in) within its clip. `scissor` limits what is laid back, not what is read: `redraw` draws a frame with
    /// backdrops whole.
    fn backdrop(&self, frame: &mut Frame, item: &Item, scissor: [i32; 4]) {
        let s = self.scale;
        let filter = (item.texture as usize).checked_sub(1).and_then(|f| self.list.filters.get(f));
        let (Some(filter), true) = (filter, item.thickness > 1.0 / 510.0) else { return };
        let matrix = (item.matrix as usize).checked_sub(1).and_then(|m| self.list.matrices.get(m)).copied();
        let r = item.rect;
        let (mut lx, mut ly, mut hx, mut hy) = (r.x, r.y, r.right(), r.bottom());
        let mut stretch = 1.0;
        if let Some(m) = matrix {
            let drawn = self.list.drawn_bounds(item.matrix, r);
            (lx, ly, hx, hy) = (drawn.x, drawn.y, drawn.right(), drawn.bottom());
            stretch = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        }
        // Its box on whole pixels within the frame (renderer.rs's plan_backdrop).
        let (x0, y0) = (((lx * s).floor() as i32).max(0), ((ly * s).floor() as i32).max(0));
        let (x1, y1) = (((hx * s).ceil() as i32).min(frame.w), ((hy * s).ceil() as i32).min(frame.h));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let fw = frame.w as usize;
        let mut px: Vec<[f32; 3]> = Vec::with_capacity(w * h);
        for y in y0..y1 {
            for &p in &frame.px[y as usize * fw + x0 as usize..y as usize * fw + x1 as usize] {
                px.push([((p >> 16) & 0xFF) as f32 / 255.0, ((p >> 8) & 0xFF) as f32 / 255.0, (p & 0xFF) as f32 / 255.0]);
            }
        }
        filter_backdrop(&mut px, w, h, filter, s * stretch);
        // Its coverage: its box, corners cut, within its clip, drawn white over black (the item drawn as a quad is).
        let shape = self.list.backdrop_shape(item).map(|_| item.uv.x as u32);
        let cut = match shape {
            Some(index) => Item { kind: ItemKind::Shape, rgba: 0xFFFF_FFFF, uv: Rect::default(), texture: index, radius: 0.0, bottom_radius: 0.0, thickness: 0.0, ..*item },
            None => {
                let most = r.w.min(r.h) / 2.0;
                Item { kind: ItemKind::Rect, rgba: 0xFFFF_FFFF, uv: Rect::default(), texture: 0, radius: item.radius.min(most), bottom_radius: item.bottom_radius.min(most), thickness: 0.0, ..*item }
            }
        };
        let mut mask = Frame { w: frame.w, h: frame.h, px: vec![0; frame.px.len()] };
        let window = [x0.max(scissor[0]), y0.max(scissor[1]), x1.min(scissor[2]), y1.min(scissor[3])];
        if window[2] <= window[0] || window[3] <= window[1] {
            return;
        }
        self.item(&mut mask, &cut, window);
        let alpha = item.thickness.clamp(0.0, 1.0);
        for y in window[1]..window[3] {
            for x in window[0]..window[2] {
                let i = y as usize * fw + x as usize;
                let m = (((mask.px[i] >> 8) & 0xFF) as f32 * alpha).round() as u32;
                if m == 0 {
                    continue;
                }
                let [r, g, b] = px[(y - y0) as usize * w + (x - x0) as usize];
                let picture = ((r * 255.0).round() as u32) << 16 | ((g * 255.0).round() as u32) << 8 | (b * 255.0).round() as u32;
                frame.px[i] = lerp_px(frame.px[i], picture, m);
            }
        }
    }

    /// The list drawn over a white frame, all of it.
    fn draw(&self, frame: &mut Frame) {
        let items = self.folded();
        let areas: Vec<Option<[i32; 4]>> = items.iter().map(|i| self.cover(i, frame.w, frame.h).map(|c| c.area)).collect();
        self.draw_in(frame, &items, &areas, [0, 0, frame.w, frame.h]);
    }

    /// The items drawn again in `rect` (`[x0, y0, x1, y1)`), over white: those whose area (`areas`, by the same index)
    /// reaches it, cut to it.
    fn draw_in(&self, frame: &mut Frame, items: &[Item], areas: &[Option<[i32; 4]>], rect: [i32; 4]) {
        let [x0, y0, x1, y1] = [rect[0].max(0), rect[1].max(0), rect[2].min(frame.w), rect[3].min(frame.h)];
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        for y in y0..y1 {
            frame.px[(y * frame.w + x0) as usize..(y * frame.w + x1) as usize].fill(0x00FF_FFFF);
        }
        let rect = [x0, y0, x1, y1];
        if !items.iter().any(|i| i.kind == ItemKind::LayerMask) {
            for (item, area) in items.iter().zip(areas) {
                if area.is_some_and(|a| crate::damage::overlap(&a, &rect)) {
                    self.item(frame, item, rect);
                }
            }
            return;
        }
        // Mask layers (`folded`: a LayerBegin, its mask's items, a LayerMask, its content's, a LayerEnd): the mask drawn
        // white over black into a frame of its own (its coverage in each channel), the content over a copy of what is
        // under it, then that copy laid back through the mask: under + (content - under) × coverage, which is the
        // content's picture multiplied by the mask and laid over what is under it, as the engine's blend mode 2 draws it.
        let mut targets = vec![std::mem::replace(frame, Frame { w: frame.w, h: frame.h, px: Vec::new() })];
        let mut masks: Vec<Frame> = Vec::new();
        let blank = |f: &Frame| Frame { w: f.w, h: f.h, px: vec![0; f.px.len()] };
        for (item, area) in items.iter().zip(areas) {
            match item.kind {
                ItemKind::LayerBegin => {
                    let mask = blank(&targets[0]);
                    targets.push(mask);
                }
                ItemKind::LayerMask if targets.len() > 1 => {
                    let mask = targets.pop().expect("a mask target");
                    masks.push(mask);
                    let under = targets.last().expect("a target").px.clone();
                    targets.push(Frame { w: frame_w(&targets), h: frame_h(&targets), px: under });
                }
                ItemKind::LayerEnd if targets.len() > 1 => {
                    let content = targets.pop().expect("a content target");
                    let Some(mask) = masks.pop() else {
                        // A mask layer closed before its content began: nothing of it shows.
                        continue;
                    };
                    let under = targets.last_mut().expect("a target");
                    let w = under.w as usize;
                    for y in y0 as usize..y1 as usize {
                        for x in x0 as usize..x1 as usize {
                            let i = y * w + x;
                            let m = (mask.px[i] >> 8) & 0xFF;
                            if m == 0 {
                                continue;
                            }
                            under.px[i] = lerp_px(under.px[i], content.px[i], m);
                        }
                    }
                }
                ItemKind::LayerMask | ItemKind::LayerEnd => {}
                _ => {
                    if area.is_some_and(|a| crate::damage::overlap(&a, &rect)) {
                        let target = targets.last_mut().expect("a target");
                        self.item(target, item, rect);
                    }
                }
            }
        }
        // A layer left open (a list cut short): what was drawn under it stays.
        targets.truncate(1);
        *frame = targets.pop().expect("the frame");
    }

    /// The items as drawn, in order: layers folded into their items (alpha, colour matrix), but a mask layer's: its
    /// LayerBegin, the mask's items (unfaded, unfiltered: a coverage), its LayerMask, its content's items, its LayerEnd,
    /// which `draw_in` composes (CSS clip-path, border-shape, mask-image, background-clip: text).
    fn folded(&self) -> Vec<Item> {
        let mut out = Vec::with_capacity(self.list.items.len());
        let list = self.list;
        // Which layers are mask layers: those a LayerMask is met in before they end.
        let mut masked_layers = vec![false; list.items.len()];
        let mut open: Vec<usize> = Vec::new();
        for (k, item) in list.items.iter().enumerate() {
            match item.kind {
                ItemKind::LayerBegin => open.push(k),
                ItemKind::LayerMask => {
                    if let Some(&b) = open.last() {
                        masked_layers[b] = true;
                    }
                }
                ItemKind::LayerEnd => {
                    open.pop();
                }
                _ => {}
            }
        }
        let mut fold = 1.0f32;
        let mut filter: Option<ColorMatrix> = None;
        // Each open layer: the alpha and matrix outside it, whether it is a mask layer.
        let mut folds: Vec<(f32, Option<ColorMatrix>, bool)> = Vec::new();
        for (k, item) in list.items.iter().enumerate() {
            match item.kind {
                ItemKind::LayerBegin if masked_layers[k] => {
                    // Its mask drawn as a coverage: neither faded nor filtered.
                    folds.push((fold, filter, true));
                    out.push(*item);
                    (fold, filter) = (1.0, None);
                    continue;
                }
                ItemKind::LayerBegin => {
                    folds.push((fold, filter, false));
                    fold *= item.thickness.clamp(0.0, 1.0);
                    let own = (item.texture as usize).checked_sub(1).and_then(|f| list.filters.get(f)).and_then(|f| f.color_matrix());
                    if let Some(m) = own {
                        filter = Some(match filter {
                            Some(outer) => m.then(&outer),
                            None => m,
                        });
                    }
                    continue;
                }
                ItemKind::LayerMask => {
                    // Its content, faded and filtered as what is outside it.
                    if let Some(&(f, m, true)) = folds.last() {
                        (fold, filter) = (f, m);
                        out.push(*item);
                    }
                    continue;
                }
                ItemKind::LayerEnd => {
                    if let Some((f, m, masked)) = folds.pop() {
                        (fold, filter) = (f, m);
                        if masked {
                            out.push(*item);
                        }
                    }
                    continue;
                }
                _ => {}
            }
            if item.kind == ItemKind::Backdrop {
                // Its picture laid back at its alpha and its layers' (an element's opacity fades its backdrop too).
                out.push(Item { thickness: item.thickness * fold, ..*item });
                continue;
            }
            if fold < 1.0 || filter.is_some() {
                let rgba = match filter {
                    Some(m) if item.kind != ItemKind::Image => m.apply(item.rgba),
                    _ => item.rgba,
                };
                out.push(Item { rgba: if fold < 1.0 { fade(rgba, fold) } else { rgba }, ..*item });
            } else {
                out.push(*item);
            }
        }
        out
    }
}

// ---- The window: hidden or shown, its pixels drawn by GDI. ----

#[allow(non_snake_case, clippy::upper_case_acronyms)]
mod win {
    use std::ffi::c_void;
    pub type Hwnd = *mut c_void;
    pub type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;
    #[repr(C)]
    pub struct WndClassExW {
        pub cb_size: u32,
        pub style: u32,
        pub wnd_proc: Option<WndProc>,
        pub cls_extra: i32,
        pub wnd_extra: i32,
        pub instance: *mut c_void,
        pub icon: *mut c_void,
        pub cursor: *mut c_void,
        pub background: *mut c_void,
        pub menu_name: *const u16,
        pub class_name: *const u16,
        pub icon_sm: *mut c_void,
    }
    #[repr(C)]
    pub struct Msg {
        pub hwnd: Hwnd,
        pub message: u32,
        pub wparam: usize,
        pub lparam: isize,
        pub time: u32,
        pub pt: [i32; 2],
        pub private: u32,
    }
    #[repr(C)]
    pub struct BitmapInfoHeader {
        pub size: u32,
        pub width: i32,
        pub height: i32,
        pub planes: u16,
        pub bit_count: u16,
        pub compression: u32,
        pub size_image: u32,
        pub x_ppm: i32,
        pub y_ppm: i32,
        pub clr_used: u32,
        pub clr_important: u32,
    }
    #[repr(C)]
    pub struct PaintStruct {
        pub hdc: *mut c_void,
        pub erase: i32,
        pub rc: [i32; 4],
        pub restore: i32,
        pub inc_update: i32,
        pub reserved: [u8; 32],
    }
    // (GetWindowRect: sys.rs declares it with its own RECT, the same layout.)
    #[allow(clashing_extern_declarations)]
    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn RegisterClassExW(c: *const WndClassExW) -> u16;
        pub fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: Hwnd,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> Hwnd;
        pub fn DefWindowProcW(h: Hwnd, m: u32, w: usize, l: isize) -> isize;
        pub fn PeekMessageW(m: *mut Msg, h: Hwnd, lo: u32, hi: u32, remove: u32) -> i32;
        pub fn TranslateMessage(m: *const Msg) -> i32;
        pub fn DispatchMessageW(m: *const Msg) -> isize;
        pub fn BeginPaint(h: Hwnd, p: *mut PaintStruct) -> *mut c_void;
        pub fn EndPaint(h: Hwnd, p: *const PaintStruct) -> i32;
        pub fn GetDpiForWindow(h: Hwnd) -> u32;
        pub fn SetProcessDpiAwarenessContext(c: isize) -> i32;
        pub fn ShowWindow(h: Hwnd, cmd: i32) -> i32;
        pub fn InvalidateRect(h: Hwnd, r: *const c_void, erase: i32) -> i32;
        pub fn DestroyWindow(h: Hwnd) -> i32;
        pub fn GetForegroundWindow() -> Hwnd;
        pub fn AdjustWindowRectExForDpi(r: *mut [i32; 4], style: u32, menu: i32, ex: u32, dpi: u32) -> i32;
        pub fn SetWindowPos(h: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, cy: i32, flags: u32) -> i32;
        pub fn LoadCursorW(i: *mut c_void, name: *const u16) -> *mut c_void;
        pub fn GetKeyState(vk: i32) -> i16;
        pub fn ScreenToClient(h: Hwnd, p: *mut [i32; 2]) -> i32;
        pub fn GetWindowRect(h: Hwnd, r: *mut [i32; 4]) -> i32;
        pub fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
        pub fn IsZoomed(h: Hwnd) -> i32;
        pub fn SetCapture(h: Hwnd) -> Hwnd;
        pub fn ReleaseCapture() -> i32;
        pub fn GetCapture() -> Hwnd;
        pub fn PostMessageW(h: Hwnd, m: u32, w: usize, l: isize) -> i32;
        pub fn TrackMouseEvent(t: *mut TrackMouseEvent) -> i32;
    }
    #[repr(C)]
    pub struct TrackMouseEvent {
        pub size: u32,
        pub flags: u32,
        pub hwnd: Hwnd,
        pub hover_time: u32,
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        pub fn SetDIBitsToDevice(
            dc: *mut c_void,
            x: i32,
            y: i32,
            w: u32,
            h: u32,
            sx: i32,
            sy: i32,
            start: u32,
            lines: u32,
            bits: *const c_void,
            info: *const BitmapInfoHeader,
            usage: u32,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    }
}

/// A Windows virtual key as GLFW names it (glfw's win32_init.c `createKeyTables`, which goes by scan code; this goes by
/// the virtual key, the same on a US layout), or None for one GLFW has no name for.
fn glfw_key(vk: usize) -> Option<i32> {
    Some(match vk {
        0x30..=0x39 | 0x41..=0x5A => vk as i32,
        0x20 => keys::SPACE,
        0x0D => keys::ENTER,
        0x1B => keys::ESCAPE,
        0x09 => keys::TAB,
        0x08 => keys::BACKSPACE,
        0x2D => 260,
        0x2E => keys::DELETE,
        0x27 => keys::RIGHT,
        0x25 => keys::LEFT,
        0x28 => keys::DOWN,
        0x26 => keys::UP,
        0x21 => keys::PAGE_UP,
        0x22 => keys::PAGE_DOWN,
        0x24 => keys::HOME,
        0x23 => keys::END,
        0x70..=0x87 => 290 + (vk as i32 - 0x70),
        0x60..=0x69 => 320 + (vk as i32 - 0x60),
        0xBA => 59,
        0xBB => 61,
        0xBC => 44,
        0xBD => 45,
        0xBE => 46,
        0xBF => 47,
        0xC0 => 96,
        0xDB => 91,
        0xDC => 92,
        0xDD => 93,
        0xDE => 39,
        0x10 => 340,
        0x11 => 341,
        0x12 => 342,
        0x5B => 343,
        0x5C => 347,
        _ => return None,
    })
}

/// The modifiers held now, as GLFW's (Shift, Control, Alt, Super).
fn held_mods() -> i32 {
    // SAFETY: GetKeyState reads this thread's keyboard state.
    let down = |vk: i32| unsafe { win::GetKeyState(vk) } < 0;
    let mut mods = 0;
    if down(0x10) {
        mods |= keys::MOD_SHIFT;
    }
    if down(0x11) {
        mods |= keys::MOD_CONTROL;
    }
    if down(0x12) {
        mods |= keys::MOD_ALT;
    }
    if down(0x5B) || down(0x5C) {
        mods |= keys::MOD_SUPER;
    }
    mods
}

enum Event {
    Pointer(PointerKind, f32, f32, u32, f32),
    /// A key (GLFW's key, action and modifiers).
    Key(i32, i32, i32),
    Char(u32),
    Size(i32, i32),
    Dpi(f32),
    Close,
}

thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    /// The frame WM_PAINT shows (its pixels' address, width, height; 0 for none): run's own, not a copy. Set after each
    /// raster, cleared before the frame is replaced; read only while run pumps messages, the frame alive and untouched.
    static SHOWN: std::cell::Cell<(usize, i32, i32)> = const { std::cell::Cell::new((0, 0, 0)) };
    static SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
    static CURRENT_CURSOR: std::cell::Cell<lilyframe_host::view::CursorShape> = const { std::cell::Cell::new(lilyframe_host::view::CursorShape::Default) };
}

fn push(e: Event) {
    EVENTS.with(|q| q.borrow_mut().push(e));
}

/// The page's title bar as the window's (an app's or an Electron window's Window Controls Overlay), as the engine's
/// window has it (FrogEngine's engine_window_chrome.cpp, `FrogChromeProc`): the window keeps its styles (snap,
/// maximise, the system menu) and loses its frame in WM_NCCALCSIZE; WM_NCHITTEST answers the page's regions (its
/// buttons, its drag regions) and puts the resize edges back; the buttons' presses are taken here (the default handling
/// would paint Windows 95's over the page's) and run on their release, their hover and pressed states kept for the page
/// to draw them.
#[derive(Default)]
struct Chrome {
    framed: bool,
    /// The regions in client pixels and their kinds (`TitleRegion::kind`: 0 no drag, 1 drag, 2 minimise, 3 maximise,
    /// 4 close).
    regions: Vec<([f32; 4], u8)>,
    hovered: u8,
    pressed: u8,
    tracking: bool,
}

thread_local! {
    static CHROME: RefCell<Chrome> = RefCell::new(Chrome::default());
}

const HTCLIENT: isize = 1;
const HTCAPTION: isize = 2;
const HTMINBUTTON: isize = 8;
const HTMAXBUTTON: isize = 9;
const HTCLOSE: isize = 20;

/// What the page's title bar has at a client point: a button's hit, HTCAPTION or HTCLIENT.
fn title_hit(x: f32, y: f32) -> isize {
    CHROME.with(|c| {
        let c = c.borrow();
        let inside = |r: &[f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
        if let Some((_, k)) = c.regions.iter().find(|(r, k)| *k >= 2 && inside(r)) {
            return [HTMINBUTTON, HTMAXBUTTON, HTCLOSE][(*k as usize - 2).min(2)];
        }
        // The last region over the point says (a no-drag region inside a drag region takes it out).
        let drag = c.regions.iter().filter(|(r, k)| *k <= 1 && inside(r)).last().is_some_and(|(_, k)| *k == 1);
        if drag { HTCAPTION } else { HTCLIENT }
    })
}

fn button_of(hit: usize) -> u8 {
    match hit as isize {
        HTMINBUTTON => 2,
        HTMAXBUTTON => 3,
        HTCLOSE => 4,
        _ => 0,
    }
}

fn set_hovered(h: win::Hwnd, kind: u8) {
    let track = CHROME.with(|c| {
        let mut c = c.borrow_mut();
        c.hovered = kind;
        let track = kind != 0 && !c.tracking;
        c.tracking = kind != 0;
        track
    });
    if track {
        // TME_LEAVE | TME_NONCLIENT: WM_NCMOUSELEAVE when the pointer leaves the button.
        let mut t = win::TrackMouseEvent { size: std::mem::size_of::<win::TrackMouseEvent>() as u32, flags: 0x12, hwnd: h, hover_time: 0 };
        // SAFETY: a structure that lives through the call, for this thread's window.
        unsafe { win::TrackMouseEvent(&mut t) };
    }
}

/// A button released where it was pressed: what the system's own does (SC_MINIMIZE, SC_MAXIMIZE or SC_RESTORE,
/// SC_CLOSE through WM_SYSCOMMAND, so its animations come along).
fn run_button(h: win::Hwnd, kind: u8) {
    // SAFETY: this thread's window.
    let command = match kind {
        2 => 0xF020,
        4 => 0xF060,
        _ if unsafe { win::IsZoomed(h) } != 0 => 0xF120,
        _ => 0xF030,
    };
    // SAFETY: a message posted to this thread's window.
    unsafe { win::PostMessageW(h, 0x0112, command, 0) };
}

/// The window's messages when the page's title bar is its: Some(answer) for those handled here.
fn chrome_message(h: win::Hwnd, m: u32, w: usize, l: isize) -> Option<isize> {
    let (framed, titled, pressed) = CHROME.with(|c| {
        let c = c.borrow();
        (c.framed, !c.regions.is_empty(), c.pressed)
    });
    if !framed {
        return None;
    }
    let client = |l: isize| ((l & 0xFFFF) as i16 as f32 + 0.5, ((l >> 16) & 0xFFFF) as i16 as f32 + 0.5);
    match m {
        // WM_NCCALCSIZE: no frame, maximised or not (the engine measured a maximised window at the work area exactly).
        0x0083 if w == 1 => Some(0),
        // WM_NCHITTEST: the page's buttons first (over the top edge, as a system title bar's), then the edges, then its
        // drag regions.
        0x0084 => {
            // SAFETY: the default handling, then plain reads of this thread's window.
            unsafe {
                let hit = win::DefWindowProcW(h, m, w, l);
                if hit != HTCLIENT {
                    return Some(hit);
                }
                let (sx, sy) = ((l & 0xFFFF) as i16 as i32, ((l >> 16) & 0xFFFF) as i16 as i32);
                let mut p = [sx, sy];
                win::ScreenToClient(h, &mut p);
                let title = title_hit(p[0] as f32 + 0.5, p[1] as f32 + 0.5);
                if matches!(title, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) || win::IsZoomed(h) != 0 {
                    return Some(title);
                }
                let mut r = [0; 4];
                win::GetWindowRect(h, &mut r);
                let dpi = win::GetDpiForWindow(h).max(96);
                // SM_CXSIZEFRAME, SM_CYSIZEFRAME, each with SM_CXPADDEDBORDER (the invisible grab margin).
                let pad = win::GetSystemMetricsForDpi(92, dpi);
                let (bx, by) = (win::GetSystemMetricsForDpi(32, dpi) + pad, win::GetSystemMetricsForDpi(33, dpi) + pad);
                let (left, right, top, bottom) = (sx < r[0] + bx, sx >= r[2] - bx, sy < r[1] + by, sy >= r[3] - by);
                Some(match (top, bottom, left, right) {
                    (true, _, true, _) => 13,
                    (true, _, _, true) => 14,
                    (_, true, true, _) => 16,
                    (_, true, _, true) => 17,
                    (_, _, true, _) => 10,
                    (_, _, _, true) => 11,
                    (true, ..) => 12,
                    (_, true, ..) => 15,
                    _ => title,
                })
            }
        }
        // WM_NCMOUSEMOVE: a button hovered (no system button lit up).
        0x00A0 if titled => {
            let kind = button_of(w);
            set_hovered(h, kind);
            (kind != 0).then_some(0)
        }
        // WM_NCMOUSELEAVE
        0x02A2 if titled => {
            set_hovered(h, 0);
            None
        }
        // WM_NCLBUTTONDOWN, WM_NCLBUTTONDBLCLK on a button: captured, so the release comes here wherever it is.
        0x00A1 | 0x00A3 if titled && button_of(w) != 0 => {
            CHROME.with(|c| c.borrow_mut().pressed = button_of(w));
            // SAFETY: this thread's window.
            unsafe { win::SetCapture(h) };
            Some(0)
        }
        // WM_NCLBUTTONUP
        0x00A2 if pressed != 0 => {
            CHROME.with(|c| c.borrow_mut().pressed = 0);
            // SAFETY: this thread's window and capture.
            unsafe {
                if win::GetCapture() == h {
                    win::ReleaseCapture();
                }
            }
            if button_of(w) == pressed {
                run_button(h, pressed);
            }
            Some(0)
        }
        // WM_MOUSEMOVE, WM_LBUTTONUP with a button pressed and captured: the button's, not the page's.
        0x0200 | 0x0202 if pressed != 0 => {
            let (x, y) = client(l);
            let under = button_of(title_hit(x, y) as usize);
            if m == 0x0200 {
                set_hovered(h, if under == pressed { pressed } else { 0 });
            } else {
                CHROME.with(|c| c.borrow_mut().pressed = 0);
                // SAFETY: this thread's capture.
                unsafe { win::ReleaseCapture() };
                if under == pressed {
                    run_button(h, pressed);
                }
            }
            Some(0)
        }
        // Into the page from a button: no longer hovered (then the page's own move).
        0x0200 if titled => {
            if CHROME.with(|c| c.borrow().hovered) != 0 {
                set_hovered(h, 0);
            }
            None
        }
        // WM_CAPTURECHANGED
        0x0215 => {
            CHROME.with(|c| c.borrow_mut().pressed = 0);
            None
        }
        // WM_NCRBUTTONDOWN, WM_NCRBUTTONUP on a button: nothing (the system menu is the caption's).
        0x00A4 | 0x00A5 if titled && button_of(w) != 0 => Some(0),
        _ => None,
    }
}

/// The window's frame taken out (once): the page's title bar is the window's from now on, the client area the whole
/// window of `w` by `h` device pixels.
fn undecorate(h: win::Hwnd, w: i32, hh: i32) {
    if CHROME.with(|c| std::mem::replace(&mut c.borrow_mut().framed, true)) {
        return;
    }
    // SAFETY: this thread's window: SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED, at the client's size.
    unsafe { win::SetWindowPos(h, std::ptr::null_mut(), 0, 0, w, hh, 0x0002 | 0x0004 | 0x0010 | 0x0020) };
}

/// The frame last shown (SHOWN) into `dc` at its top left; nothing while there is none.
///
/// # Safety
/// `dc` is a device context valid for this call, on this thread.
unsafe fn blit_shown(dc: *mut std::ffi::c_void) {
    let (pixels, fw, fh) = SHOWN.with(|f| f.get());
    if pixels == 0 {
        return;
    }
    let info = win::BitmapInfoHeader {
        size: 40,
        width: fw,
        height: -fh,
        planes: 1,
        bit_count: 32,
        compression: 0,
        size_image: 0,
        x_ppm: 0,
        y_ppm: 0,
        clr_used: 0,
        clr_important: 0,
    };
    // SAFETY: SHOWN points at the frame's fw * fh pixels, alive until the next resize resets it.
    unsafe { win::SetDIBitsToDevice(dc, 0, 0, fw as u32, fh as u32, 0, 0, 0, fh as u32, pixels as *const std::ffi::c_void, &info, 0) };
}

/// Each frame of a window whose page has a title bar: its regions given to the window in client pixels (`scale`
/// device pixels a CSS pixel), and the buttons' hover and pressed states, the window's maximised and focused ones
/// given to the page. True when they changed (the frame is drawn again).
fn sync_chrome(h: win::Hwnd, view: &mut lilyframe_host::view::View, scale: f32) -> bool {
    let Some(app) = view.app_window.as_ref() else { return false };
    if app.controls.is_none() {
        return false;
    }
    let regions: Vec<([f32; 4], u8)> = app
        .title_regions(view)
        .iter()
        .map(|r| ([r.rect.x * scale, r.rect.y * scale, r.rect.w * scale, r.rect.h * scale], r.kind))
        .collect();
    let (hovered, pressed) = CHROME.with(|c| {
        let mut c = c.borrow_mut();
        if c.regions != regions {
            c.regions = regions;
        }
        (c.hovered, c.pressed)
    });
    // SAFETY: plain reads of this thread's window.
    let (maximized, active) = unsafe { (win::IsZoomed(h) != 0, win::GetForegroundWindow() == h) };
    let Some(app) = view.app_window.as_mut() else { return false };
    let changed = (app.hovered, app.pressed, app.maximized, app.active) != (hovered, pressed, maximized, active);
    (app.hovered, app.pressed, app.maximized, app.active) = (hovered, pressed, maximized, active);
    changed
}

unsafe extern "system" fn wnd_proc(h: win::Hwnd, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xFFFF) as i16 as f32, ((l >> 16) & 0xFFFF) as i16 as f32);
    let s = SCALE.with(|c| c.get());
    if let Some(answer) = chrome_message(h, m, w, l) {
        return answer;
    }
    match m {
        0x0010 => {
            push(Event::Close);
            0
        }
        0x0005 => {
            push(Event::Size((l & 0xFFFF) as i32, ((l >> 16) & 0xFFFF) as i32));
            0
        }
        0x0014 => 1,
        0x000F => {
            let mut ps = win::PaintStruct { hdc: std::ptr::null_mut(), erase: 0, rc: [0; 4], restore: 0, inc_update: 0, reserved: [0; 32] };
            // SAFETY: the window's own paint, its pixels the frame kept for it.
            unsafe {
                let dc = win::BeginPaint(h, &mut ps);
                blit_shown(dc);
                win::EndPaint(h, &ps);
            }
            0
        }
        // WM_PRINTCLIENT: the frame into the DC given (PrintWindow's, where the compositor has no surface to copy: a
        // frameless window off every monitor).
        0x0318 => {
            // SAFETY: the DC the caller gave for this message.
            unsafe { blit_shown(w as *mut std::ffi::c_void) };
            0
        }
        0x0200 => {
            push(Event::Pointer(PointerKind::Move, x / s, y / s, 0, 0.0));
            0
        }
        0x0201 | 0x0204 => {
            push(Event::Pointer(PointerKind::Down, x / s, y / s, if m == 0x0204 { 1 } else { 0 }, 0.0));
            0
        }
        0x0202 | 0x0205 => {
            push(Event::Pointer(PointerKind::Up, x / s, y / s, if m == 0x0205 { 1 } else { 0 }, 0.0));
            0
        }
        0x020A => {
            let delta = ((w >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            push(Event::Pointer(PointerKind::Scroll, f32::NAN, f32::NAN, 0, -delta));
            0
        }
        // WM_KEYDOWN, WM_SYSKEYDOWN (a repeat when the key was already down: bit 30), WM_KEYUP, WM_SYSKEYUP. The system's
        // keys (Alt held, F10) go on to the default handling as well, which keeps Alt+F4 and Alt+Space.
        0x0100 | 0x0104 | 0x0101 | 0x0105 => {
            if let Some(key) = glfw_key(w) {
                let action = if m == 0x0101 || m == 0x0105 {
                    keys::RELEASE
                } else if (l >> 30) & 1 == 1 {
                    keys::REPEAT
                } else {
                    keys::PRESS
                };
                push(Event::Key(key, action, held_mods()));
            }
            // SAFETY: the default handling of a system key.
            if m == 0x0104 || m == 0x0105 { unsafe { win::DefWindowProcW(h, m, w, l) } } else { 0 }
        }
        // WM_CHAR: what a key types. GLFW gives no character below a space nor DEL (Enter, Tab, Backspace, Escape and
        // Ctrl+letter are keys, above), and neither does this.
        0x0102 => {
            if w >= 0x20 && w != 0x7F {
                push(Event::Char(w as u32));
            }
            0
        }
        0x0020 if (l & 0xFFFF) == 1 => {
            crate::win_polish::apply_cursor_shape(CURRENT_CURSOR.with(|c| c.get()));
            1
        }
        0x02E0 => {
            push(Event::Dpi(((w & 0xFFFF) as f32 / 96.0).max(0.25)));
            // SAFETY: the suggested rectangle Windows passes with WM_DPICHANGED.
            unsafe {
                let r = &*(l as *const [i32; 4]);
                win::SetWindowPos(h, std::ptr::null_mut(), r[0], r[1], r[2] - r[0], r[3] - r[1], 0x0014);
            }
            0
        }
        // SAFETY: the default handling of every other message.
        _ => unsafe { win::DefWindowProcW(h, m, w, l) },
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A window of `w` by `h` CSS pixels, hidden unless `show`: its handle and scale (device pixels a CSS pixel).
fn make_window(title: &str, w: i32, h: i32, show: bool) -> Result<(win::Hwnd, f32), String> {
    const STYLE: u32 = 0x00CF_0000; // WS_OVERLAPPEDWINDOW
    // SAFETY: plain Win32 calls with structures that live through them.
    unsafe {
        win::SetProcessDpiAwarenessContext(-4);
        let instance = win::GetModuleHandleW(std::ptr::null());
        let class = wide("FrogLightCpu");
        let wc = win::WndClassExW {
            cb_size: std::mem::size_of::<win::WndClassExW>() as u32,
            style: 0x0003,
            wnd_proc: Some(wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: std::ptr::null_mut(),
            cursor: win::LoadCursorW(std::ptr::null_mut(), 32512 as *const u16),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: class.as_ptr(),
            icon_sm: std::ptr::null_mut(),
        };
        win::RegisterClassExW(&wc);
        let title = wide(title);
        let hwnd = win::CreateWindowExW(0, class.as_ptr(), title.as_ptr(), STYLE, 0, 0, w, h, std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null_mut());
        if hwnd.is_null() {
            return Err("the CPU renderer's window could not be made".into());
        }
        let dpi = win::GetDpiForWindow(hwnd).max(96);
        let scale = dpi as f32 / 96.0;
        let mut r = [0, 0, (w as f32 * scale).round() as i32, (h as f32 * scale).round() as i32];
        win::AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
        win::SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, r[2] - r[0], r[3] - r[1], 0x0016);
        if show {
            win::ShowWindow(hwnd, 1);
        }
        SCALE.with(|c| c.set(scale));
        Ok((hwnd, scale))
    }
}

fn pump() -> Vec<Event> {
    let mut m = win::Msg { hwnd: std::ptr::null_mut(), message: 0, wparam: 0, lparam: 0, time: 0, pt: [0; 2], private: 0 };
    // SAFETY: this thread's messages, dispatched to its window procedure.
    unsafe {
        while win::PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, 1) != 0 {
            win::TranslateMessage(&m);
            win::DispatchMessageW(&m);
        }
    }
    EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

fn write_capture(path: &str, f: &Frame) -> bool {
    let mut rgb = Vec::with_capacity((f.w * f.h * 3) as usize);
    for p in &f.px {
        rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    crate::diff::write_bmp(path, &crate::diff::Picture { width: f.w as usize, height: f.h as usize, rgb }).is_ok()
}

#[derive(Default)]
struct Times {
    frames: u64,
    rasters: u64,
    script_ms: f64,
    layout_ms: f64,
    raster_ms: f64,
    raster_max: f64,
    /// Pixels drawn again, and the frames' pixels where they were (what partial redraws saved).
    drawn_px: u64,
    frame_px: u64,
    clicks: Vec<f64>,
}

/// FrogLight's run with the CPU renderer: the page opened, its scripts or its Froglet logic, and the loop of main.rs's
/// `run` for what this renderer does (input, steps, frames when asked, the trim at rest, the capture, --exit-after).
pub fn run(args: Args, bundle: &str) -> Result<(), String> {
    let started = Instant::now();
    crate::trace("start");
    // An Electron app's BrowserWindow (`--electron`), as main.rs: its main process's link first, the window's options
    // from it. The window's commands that only move or decorate a window are not done here (see `electron_commands`).
    let electron_start = match &args.electron {
        Some(endpoint) => {
            let token = std::env::var("UNBOUND_ELECTRON_TOKEN").unwrap_or_default();
            let init = lilyframe_host::electron::connect(endpoint, &token, args.electron_window)?;
            Some(crate::electron::StartOptions::from_init(&init.text))
        }
        None => None,
    };
    let title_bar = electron_start.as_ref().and_then(|s| s.title_bar.clone());
    let mut options = ViewOptions {
        states: args.states,
        zoom_enabled: args.page_zoom,
        pinch_zoom: args.pinch_zoom,
        wheel_zoom: args.wheel_zoom,
        ..ViewOptions::default()
    };
    if let Some(w) = args.wheel.clone() {
        options.behavior = w;
    }
    if let Some(bar) = args.scrollbar.clone() {
        options.scrollbar = bar;
    }
    let inspector_options = options.clone();
    let mut opened = match &args.site {
        Some(site) => {
            let (w, h) = args.size.unwrap_or((1000, 1000));
            let clock = Instant::now();
            // An Electron window drawing its own title bar: the page's overlay, as the engine's window gives it on
            // Windows (the window's frame taken out once it is made: `undecorate`).
            let overlay = true;
            let opened = match &title_bar {
                Some(bar) => lilyframe_host::open_app_as(site, &args.page, w as f64, h as f64, Some(options), overlay, |_| Some(bar.app_window()))?,
                None if args.app => lilyframe_host::open_app(site, &args.page, w as f64, h as f64, Some(options), overlay)?,
                None => lilyframe_host::open_site(site, &args.page, w as f64, h as f64, Some(options))?,
            };
            println!("{site}: compiled in the process in {:.1} ms ({} nodes)", clock.elapsed().as_secs_f64() * 1000.0, opened.view.page.nodes.len());
            opened
        }
        None => lilyframe_host::open(std::path::Path::new(bundle), Some(options))?,
    };
    let mut live = opened.live.take();
    crate::trace("bundle opened");
    if let Some(bar) = args.scrollbar.clone() {
        opened.view.bar_style(bar);
    }
    if let Some(y) = args.scroll {
        opened.view.set_scroll_y(y);
    }
    if let Some(zoom) = args.zoom {
        opened.view.set_zoom(zoom);
    }
    if let Some(s) = electron_start.as_ref() {
        opened.view.options.pinch_zoom = s.visual_zoom && args.pinch_zoom;
    }
    if let Some(zoom) = electron_start.as_ref().and_then(|s| s.zoom_factor) {
        opened.view.set_zoom(zoom);
    }
    let (width, height) = match electron_start.as_ref().and_then(|s| s.width.zip(s.height)) {
        Some(size) => size,
        None => args.size.unwrap_or((opened.viewport.0 as i32, opened.viewport.1 as i32)),
    };
    let capture = args.capture.clone();
    let page_file = args.page.split(['?', '#']).next().unwrap_or(&args.page).to_owned();
    let mut dom = opened.dom.take();
    let mut bytecode = std::mem::take(&mut opened.scripts);
    // The command line's grants only (no project's manifest read here).
    js::choose(&lilyframe_host::project::ProjectModules::default());
    let grants = args.grant.clone();
    if !grants.is_empty() {
        eprintln!("froglight: the page is granted {}", grants.names().join(", "));
    }
    let mut granted = crate::with_net_local(crate::capabilities(&grants, args.net.as_deref()), &args.net_local);
    granted.push_str(&js::storage_line(None, capture.is_some()));
    js::set_capabilities(granted);
    let has_scripts =
        !bytecode.is_empty() || dom.as_ref().is_some_and(|d| d.has_scripts() || (electron_start.is_some() && args.scripts));
    // (On a page of the web, that script is one of a type unknown here, as in any browser: its JavaScript runs. The app
    // that opens the Froglet version of such a page gives it a site of its own.)
    let froglet_script = match dom.as_ref().filter(|_| args.scripts && !lilyframe_host::electron::network_page()).map(|d| lilyframe_host::froglet::script_of(&d.document)) {
        Some(Ok(script)) => script,
        Some(Err(why)) => {
            eprintln!("{why}");
            None
        }
        None => None,
    };
    let mut world = if let Some(script) = &froglet_script {
        // Where its sends go, as main.rs: its script's data-channel and data-route-*, the host's --channel (else
        // FROGLIGHT_CHANNEL), the token from FROGLIGHT_FETCH_TOKEN.
        let page = dom.as_ref().map(|d| lilyframe_host::froglet_fetch::page_channels(&d.document)).unwrap_or_default();
        let channel = args.channel.clone().or_else(|| std::env::var("FROGLIGHT_CHANNEL").ok().filter(|c| !c.trim().is_empty()));
        let token = std::env::var("FROGLIGHT_FETCH_TOKEN").ok().filter(|t| !t.is_empty());
        let (channels, notes) = lilyframe_host::froglet_fetch::Channels::resolve(&page, channel.as_deref(), token.as_deref());
        for note in notes {
            eprintln!("{note}");
        }
        crate::froglet_world(script, args.site.as_deref(), &grants, Some(channels), args.app, Some(&args.project_window))
    } else if has_scripts && args.scripts {
        js::JsBridge::new()
    } else {
        None
    };
    crate::trace("world made");
    let show = !args.hidden && capture.is_none();
    let title = electron_start.as_ref().and_then(|s| s.title.clone()).unwrap_or_else(|| "FrogLight (CPU)".to_owned());
    // (A window whose page draws its title bar is shown once its frame is out: `undecorate` below.)
    let titled = opened.view.app_window.as_ref().is_some_and(|a| a.controls.is_some());
    let (hwnd, mut scale) = make_window(&title, width, height, show && !titled)?;
    lilyframe_host::set_screen_scale(f64::from(scale));
    crate::trace("window made");
    let mut host = CpuHost {
        scale,
        textures: HashMap::new(),
        keyed: HashMap::new(),
        next: 0,
        glyphs: HashMap::new(),
        images: ImageStore::new(std::mem::take(&mut opened.images)),
        clipboard: None,
    };
    host.images.displayed = args.images_displayed;
    host.images.set_site(opened.site.clone());
    let mut view = opened.view;
    view.frame_site = crate::frame_site(args.site.as_deref(), &page_file, bundle, &opened.meta);
    host.images.set_root(view.frame_site.as_ref().map(|s| s.root.as_str()));
    view.motion_virtual_clock = capture.is_some();
    let rows = lilyframe_svg::coverage_rows();
    eprintln!("froglight: CPU renderer, no graphics device: {width}x{height} at scale {scale}");

    // The client area asked for (make_window sized the frame around it); WM_SIZE says when it changes.
    let (fb_w, fb_h) = (((width as f32 * scale).round() as i32).max(1), ((height as f32 * scale).round() as i32).max(1));
    let mut frame = Frame { w: fb_w, h: fb_h, px: vec![0x00FF_FFFF; (fb_w * fb_h) as usize] };
    // The page's title bar the window's: its frame taken out, the client area the whole window.
    if titled {
        undecorate(hwnd, fb_w, fb_h);
        if show {
            // SAFETY: this thread's window.
            unsafe { win::ShowWindow(hwnd, 1) };
        }
    }
    let mut list = DrawList::new();
    let mut scripts: Option<lilyframe_host::scripts::Scripts> = None;
    let mut script_viewport: Option<(f64, f64)> = None;
    let (mut settle, mut quiet_since, mut trimmed) = (3u32, Instant::now(), false);
    let mut last_frame = Instant::now() - Duration::from_secs(1);
    let (mut steps_done, mut wait_until, mut pending_shot) = (0usize, Instant::now(), None::<String>);
    let mut shown: Option<u64> = None;
    // What the frame's pixels show: the marks of the items drawn (damage.rs), at that scale and size; a spare list.
    let mut drawn_before = Vec::<crate::damage::Mark>::new();
    let (mut drawn_scale, mut drawn_size) = (None::<f32>, (0, 0));
    // FROGLIGHT_CPU_FULL=1: each frame drawn whole, as before partial redraws (to compare them).
    let full_redraw = std::env::var_os("FROGLIGHT_CPU_FULL").is_some();
    // FROGLIGHT_CPU_CHECK=1: each frame redrawn also drawn whole beside it, and the pixels that differ said.
    let check_redraw = std::env::var_os("FROGLIGHT_CPU_CHECK").is_some();
    let (mut checked, mut check_failures) = (0u64, 0u64);
    let mut first_error = None::<String>;
    let mut times = Times::default();
    let mut click_started: Option<Instant> = None;
    let heartbeat_every = Duration::from_millis(500);
    // FROGLIGHT_CPU_STATS=1: each frame rasterised, when (seconds since the start), its items and time.
    let stats = std::env::var_os("FROGLIGHT_CPU_STATS").is_some();
    // (With it, why each frame was laid out, counted: the reasons of `want` below, in its order.)
    let mut why = [0u64; 12];
    // The system's light or dark theme, followed as main.rs follows it.
    let mut theme = lilyframe_host::app_window::ThemeWatch::default();
    // An Electron window's `did-finish-load` and `ready-to-show`, each sent once.
    let (mut loaded_sent, mut ready_sent) = (false, false);
    let mut skipped_ops: Vec<String> = Vec::new();
    // The inspector (inspector.rs), as main.rs has it: its UI a page of its own beside the window's, in a world granted
    // nothing; F12 opens it.
    let inspector_worlds: lilyframe_host::view_pages::PageWorlds = std::rc::Rc::new(|| {
        js::JsBridge::with_capabilities("").map(|w| (Box::new(w) as Box<dyn lilyframe_host::scripts::JsWorld>, None))
    });
    let mut inspector = crate::inspector::Panel::new(Some(inspector_worlds), inspector_options, args.inspect, capture.is_some());
    // Where the pointer is, in the window's CSS pixels (the wheel's place).
    let mut pointer = (0.0f32, 0.0f32);
    loop {
        if args.exit_after.is_some_and(|s| started.elapsed().as_secs_f64() >= s) {
            let (ws, private) = sys::memory();
            println!("exit: working set {}, private {}; CPU renderer", sys::mb(ws), sys::mb(private));
            let (peak_ws, peak_private) = sys::peak_memory();
            println!("exit: peak private {}, peak working set {}", sys::mb(peak_private), sys::mb(peak_ws));
            let n = times.frames.max(1) as f64;
            let r = times.rasters.max(1) as f64;
            println!(
                "exit: cpu: {} frames laid out (scripts {:.2} ms, layout {:.2} ms a frame), {} rasterised ({:.2} ms each, worst {:.2} ms) at {}x{}",
                times.frames,
                times.script_ms / n,
                times.layout_ms / n,
                times.rasters,
                times.raster_ms / r,
                times.raster_max,
                frame.w,
                frame.h
            );
            println!(
                "exit: cpu: {:.1} % of the frames' pixels drawn again ({})",
                times.drawn_px as f64 * 100.0 / times.frame_px.max(1) as f64,
                if full_redraw { "FROGLIGHT_CPU_FULL: all of each frame" } else { "the tiles that changed" }
            );
            if stats {
                println!(
                    "exit: cpu: frames wanted for: capture {}, dirty {}, settle {}, animating {}, view wake {}, script wake {}, io {}, electron {}, step {}, heartbeat {}, no scripts {}, inspector {}",
                    why[0], why[1], why[2], why[3], why[4], why[5], why[6], why[7], why[8], why[9], why[10], why[11]
                );
            }
            if check_redraw {
                println!("exit: cpu: {checked} frames redrawn checked against the frame drawn whole, {check_failures} differ");
            }
            if !times.clicks.is_empty() {
                let mut c = times.clicks.clone();
                c.sort_by(f64::total_cmp);
                println!(
                    "exit: cpu: {} clicks to their frame drawn: median {:.2} ms, worst {:.2} ms",
                    c.len(),
                    c[c.len() / 2],
                    c[c.len() - 1]
                );
            }
            if let Some(f) = world.as_ref().and_then(|w| w.froglet_stats()) {
                println!(
                    "exit: froglet: {} calls into the page's logic in {:.3} ms ({:.0} ns a call), {} events without a handler not sent",
                    f.calls,
                    f.time.as_secs_f64() * 1000.0,
                    f.time.as_nanos() as f64 / f.calls.max(1) as f64,
                    f.skipped
                );
            }
            crate::heapprof::report();
            if crate::memmap::on() {
                crate::memmap::mark("at exit");
                crate::memmap::report("at exit");
            }
            // SAFETY: this thread's window.
            unsafe { win::DestroyWindow(hwnd) };
            return Ok(());
        }
        let events = pump();
        let mut dirty = !events.is_empty();
        // (After a key the page cancelled, the character it typed is not given: main.rs's `swallow_char`.)
        let mut swallow_char = false;
        let mut events = events.into_iter().peekable();
        while let Some(ev) = events.next() {
            match ev {
                Event::Key(key, action, mods) => {
                    // The character the key types, which Windows posts right after it.
                    let typed = match events.peek() {
                        Some(&Event::Char(cp)) if action != keys::RELEASE => char::from_u32(cp),
                        _ => None,
                    };
                    // The inspector's keys (F12, Ctrl+Shift+I, Ctrl+Shift+C), or its UI's when it is focused.
                    if let Some(taken) = inspector.key(&mut host, key, action, mods, typed) {
                        swallow_char = taken && action != keys::RELEASE;
                        continue;
                    }
                    let taken = crate::script_input(&mut world, &mut scripts, &mut view, Input::Key(key, action, mods, typed, true));
                    swallow_char = taken && action != keys::RELEASE;
                    if !taken {
                        view.key(&mut host, key, action, mods);
                    }
                }
                Event::Char(_) if std::mem::take(&mut swallow_char) => {}
                // (An Electron window's main process decides: its BrowserWindow's `close` event.)
                Event::Close if electron_start.is_some() => {
                    lilyframe_host::electron::send_event("{\"ev\":\"close\"}");
                }
                Event::Close => {
                    // SAFETY: this thread's window.
                    unsafe { win::DestroyWindow(hwnd) };
                    return Ok(());
                }
                Event::Size(w, h) if w > 0 && h > 0 && (w, h) != (frame.w, frame.h) => {
                    SHOWN.with(|f| f.set((0, 0, 0)));
                    // The old pixels given back before the new are made: a resize holds one frame, not two.
                    frame.px = Vec::new();
                    frame = Frame { w, h, px: vec![0x00FF_FFFF; (w * h) as usize] };
                    shown = None;
                }
                Event::Size(..) => {}
                Event::Dpi(s) => {
                    scale = s;
                    lilyframe_host::set_screen_scale(f64::from(s));
                    SCALE.with(|c| c.set(s));
                    shown = None;
                }
                Event::Char(c) if inspector.text(&mut host, c) => {}
                Event::Char(c) => {
                    if !crate::script_input(&mut world, &mut scripts, &mut view, Input::Text(c)) {
                        view.text(&mut host, c);
                    }
                }
                // Over the inspector's UI: its wheel.
                Event::Pointer(PointerKind::Scroll, _, _, _, notches) if inspector.wheel(&mut host, pointer, notches, held_mods()) => {}
                Event::Pointer(kind, x, y, button, notches) => {
                    let shift = held_mods() & keys::MOD_SHIFT != 0;
                    // The inspector: its edge, its UI, or the page in pick mode; the page's point where it is drawn.
                    let (x, y) = if kind == PointerKind::Scroll {
                        (x, y)
                    } else {
                        pointer = (x, y);
                        let route = inspector.pointer(&mut host, &view, Pointer { kind, x, y, button, notches, shift }, held_mods());
                        if route.main_left {
                            crate::script_input(&mut world, &mut scripts, &mut view, Input::Leave(inspector.page_point(pointer), held_mods()));
                            view.pointer_left();
                        }
                        if route.taken {
                            continue;
                        }
                        inspector.page_point((x, y))
                    };
                    if kind == PointerKind::Move {
                        crate::script_input(&mut world, &mut scripts, &mut view, Input::Move((x, y), 0));
                        view.pointer(&mut host, Pointer { kind, x, y, button, notches, shift: false });
                    } else if kind == PointerKind::Scroll {
                        view.pointer(&mut host, Pointer { kind, x, y, button, notches, shift: false });
                    } else {
                        let taken = crate::script_input(&mut world, &mut scripts, &mut view, Input::Button(kind, (x, y), button, 0));
                        if !taken || kind == PointerKind::Up {
                            view.pointer(&mut host, Pointer { kind, x, y, button, notches, shift: false });
                        }
                    }
                }
            }
        }
        // std.project's `close()`: frog's project window is done.
        if world.as_ref().is_some_and(|w| w.project_close_requested()) {
            // SAFETY: this thread's window.
            unsafe { win::DestroyWindow(hwnd) };
            return Ok(());
        }
        // An Electron window's commands (its main process's and its page's): it goes, its page's zoom; what only moves,
        // shows or decorates a window is not done by this renderer yet, said once by name.
        if electron_start.is_some() {
            if lilyframe_host::electron::closed() {
                // SAFETY: this thread's window.
                unsafe { win::DestroyWindow(hwnd) };
                return Ok(());
            }
            for text in lilyframe_host::electron::take_commands() {
                dirty = true;
                let Some(cmd) = lilyframe_host::json::parse(&text) else { continue };
                let op = cmd.get("op").and_then(lilyframe_host::json::Json::str).unwrap_or("");
                let num = |k: &str| cmd.get(k).and_then(lilyframe_host::json::Json::num);
                match op {
                    "beforeunload" => {
                        if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                            s.asked_to_go(w, &mut view, cmd.get("frames").and_then(lilyframe_host::json::Json::boolean) != Some(true));
                        }
                    }
                    "leave" => {
                        let closes = cmd.get("close").and_then(lilyframe_host::json::Json::boolean) == Some(true);
                        if closes {
                            // SAFETY: this thread's window; 0 is SW_HIDE.
                            unsafe { win::ShowWindow(hwnd, 0) };
                        }
                        if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                            if closes {
                                s.asked_to_go(w, &mut view, true);
                            }
                            s.page_left(w, &mut view, Instant::now() + lilyframe_host::electron::LAST_EVENTS);
                        }
                        lilyframe_host::electron::send_event("{\"ev\":\"left\"}");
                    }
                    "destroy" => {
                        // SAFETY: this thread's window.
                        unsafe { win::DestroyWindow(hwnd) };
                        return Ok(());
                    }
                    "setZoomFactor" => {
                        if let Some(z) = num("factor").filter(|z| *z > 0.0) {
                            view.set_zoom(z as f32);
                        }
                    }
                    "setZoomLevel" => {
                        if let Some(level) = num("level") {
                            view.set_zoom(1.2f64.powf(level) as f32);
                        }
                    }
                    "titleBar" => {
                        if let (Some(bar), Some(app)) = (cmd.get("titleBar").and_then(crate::electron::TitleBar::parse), view.app_window.as_mut()) {
                            let before = app.window_json(1000.0);
                            bar.apply_to(app);
                            if app.window_json(1000.0) != before
                                && let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut())
                            {
                                s.window_changed(w, &mut view);
                            }
                        }
                    }
                    // A hidden window is never shown; what has no meaning here yet is accepted and left, as main.rs
                    // leaves it.
                    "show" | "showInactive" | "hide" | "focus" | "setBackgroundColor" | "setRepresentedFilename" | "setDocumentEdited"
                    | "setVibrancy" | "setHasShadow" | "setOpacity" | "setAlwaysOnTop" | "setProgressBar" | "setSkipTaskbar"
                    | "setMenuBarVisibility" | "setAutoHideMenuBar" | "setIcon" | "setTouchBar" | "flashFrame" | "setResizable"
                    | "setMovable" | "setMinimizable" | "setMaximizable" | "setClosable" | "blur" | "openDevTools" | "closeDevTools"
                        if !show => {}
                    op if !skipped_ops.iter().any(|s| s == op) => {
                        eprintln!("froglight: the CPU renderer does not do the window command {op}");
                        skipped_ops.push(op.to_owned());
                    }
                    _ => {}
                }
            }
        }
        // The page's title bar: its regions to the window, the buttons' and the window's states to the page.
        if sync_chrome(hwnd, &mut view, scale) {
            dirty = true;
        }
        // The system's theme changed: the page restyled for its prefers-color-scheme queries, its scripts told.
        if let Some(dark) = theme.changed() {
            view.set_color_scheme(dark);
            if let (Some(w), Some(s)) = (world.as_mut(), scripts.as_mut()) {
                s.color_scheme(w, &mut view, dark);
            }
            dirty = true;
        }
        dirty |= theme.motion_changed();
        if CURRENT_CURSOR.with(|c| c.get()) != view.cursor {
            CURRENT_CURSOR.with(|c| c.set(view.cursor));
            crate::win_polish::apply_cursor_shape(view.cursor);
        }
        if dirty {
            settle = 3;
            quiet_since = Instant::now();
            trimmed = false;
        }
        let now = Instant::now();
        let script_wake = scripts.as_ref().and_then(|s| s.next_wake());
        let woken = view.wake_at().is_some_and(|t| now >= t)
            || script_wake.is_some_and(|t| now >= t)
            || scripts.as_ref().is_some_and(|s| s.io_pending())
            || (electron_start.is_some() && lilyframe_host::electron::pending());
        let step_wake = (!crate::steps_finished(steps_done, args.steps.len(), now, wait_until)).then(|| crate::step_wake_at(wait_until, started, args.steps_after));
        let step_due = step_wake.is_some_and(|t| now >= t);
        let heartbeat = now.duration_since(last_frame) >= if trimmed { Duration::from_secs(5) } else { heartbeat_every };
        let want = capture.is_some()
            || dirty
            || settle > 0
            || view.animating()
            || woken
            || step_due
            || heartbeat
            || (world.is_some() && scripts.is_none())
            || inspector.wants_frame(now);
        if stats && want {
            let reasons = [
                capture.is_some(),
                dirty,
                settle > 0,
                view.animating(),
                view.wake_at().is_some_and(|t| now >= t),
                script_wake.is_some_and(|t| now >= t),
                scripts.as_ref().is_some_and(|s| s.io_pending()),
                electron_start.is_some() && lilyframe_host::electron::pending(),
                step_due,
                heartbeat,
                world.is_some() && scripts.is_none(),
                inspector.wants_frame(now),
            ];
            for (n, r) in why.iter_mut().zip(reasons) {
                *n += u64::from(r);
            }
        }
        if !want {
            if args.trim && !trimmed && now.duration_since(quiet_since) >= Duration::from_secs(2) {
                trimmed = true;
                view.trim_idle(&mut host);
                if let Some(s) = scripts.as_mut() {
                    s.trim_idle();
                }
                if let Some(w) = world.as_mut() {
                    w.trim();
                }
                list = DrawList::new();
                host.trim();
                sys::trim();
            }
            let max_sleep = if trimmed { Duration::from_secs(5) } else { Duration::from_millis(500) };
            let wake = [view.wake_at(), script_wake, step_wake, inspector.wake_at()].into_iter().flatten().min();
            let until = wake.map(|t| t.saturating_duration_since(now)).unwrap_or(max_sleep);
            let until = until.min(max_sleep.saturating_sub(now.duration_since(last_frame)));
            sys::wait_for_input(until.as_millis().clamp(1, 5000) as u32);
            continue;
        }
        settle = settle.saturating_sub(1);
        if view.animating() {
            quiet_since = now;
            trimmed = false;
        }
        let frame_started = Instant::now();
        let bounds = Rect::new(0.0, 0.0, frame.w as f32 / scale, frame.h as f32 / scale);
        // The inspector open: the page has what it leaves of the window.
        // (The window's points: this renderer does not draw the list zoomed.)
        let bounds = inspector.split(bounds, 1.0);
        let frames = view.frames;
        // The scripted steps, as main.rs runs them: one every other frame from the second, each after its wait.
        if frames >= 2
            && (frames - 2) % 2 == 0
            && ((frames - 2) / 2) as usize >= steps_done
            && steps_done < args.steps.len()
            && started.elapsed().as_secs_f64() * 1000.0 >= args.steps_after
            && Instant::now() >= wait_until
        {
            let step = args.steps[steps_done].clone();
            steps_done += 1;
            match step {
                Step::Click(x, y) => {
                    click_started = Some(Instant::now());
                    crate::script_input(&mut world, &mut scripts, &mut view, Input::Move((x, y), 0));
                    view.pointer(&mut host, Pointer { kind: PointerKind::Move, x, y, button: 0, notches: 0.0, shift: false });
                    if !crate::script_input(&mut world, &mut scripts, &mut view, Input::Button(PointerKind::Down, (x, y), 0, 0)) {
                        view.pointer(&mut host, Pointer { kind: PointerKind::Down, x, y, button: 0, notches: 0.0, shift: false });
                    }
                    crate::script_input(&mut world, &mut scripts, &mut view, Input::Button(PointerKind::Up, (x, y), 0, 0));
                    view.pointer(&mut host, Pointer { kind: PointerKind::Up, x, y, button: 0, notches: 0.0, shift: false });
                }
                Step::Move(x, y) => {
                    view.pointer(&mut host, Pointer { kind: PointerKind::Move, x, y, button: 0, notches: 0.0, shift: false });
                    crate::script_input(&mut world, &mut scripts, &mut view, Input::Move((x, y), 0));
                }
                Step::Wheel(x, y, n) => {
                    view.pointer(&mut host, Pointer { kind: PointerKind::Move, x, y, button: 0, notches: 0.0, shift: false });
                    crate::script_input(&mut world, &mut scripts, &mut view, Input::Move((x, y), 0));
                    let delta = (0.0, f64::from(n) * lilyframe_host::session::WHEEL_PIXELS);
                    if !crate::script_input(&mut world, &mut scripts, &mut view, Input::Wheel((x, y), delta, 0)) {
                        view.pointer(&mut host, Pointer { kind: PointerKind::Scroll, x, y, button: 0, notches: n, shift: false });
                    }
                }
                Step::Wait(ms) => wait_until = Instant::now() + Duration::from_secs_f64(ms / 1000.0),
                Step::Shot(file) => pending_shot = Some(file),
                other => eprintln!("froglight: the CPU renderer does not run the step {other:?}"),
            }
            settle = 3;
            quiet_since = Instant::now();
            trimmed = false;
        }
        // The page's scripts: their events, their viewport, their frame; started at the first frame.
        if world.is_none() {
            view.take_css_events();
            view.take_form_inputs();
            view.take_field_inputs();
        }
        if let Some(w) = world.as_mut() {
            match scripts.as_mut() {
                Some(s) => {
                    let events = view.take_css_events();
                    s.css_events(w, &mut view, &events);
                    for (n, value) in view.take_field_inputs() {
                        if !lilyframe_host::scripts::JsWorld::runs_host_scripts(&*w) {
                            s.text_field_input(w, &mut view, n, &value);
                        }
                    }
                    for (n, value) in view.take_form_inputs() {
                        s.form_input(w, &mut view, n, &value);
                    }
                    let size = (bounds.w as f64, bounds.h as f64);
                    if script_viewport != Some(size) {
                        if script_viewport.is_some() {
                            s.viewport(w, &mut view, size.0, size.1);
                        }
                        script_viewport = Some(size);
                    }
                    s.frame(w, &mut view);
                    if electron_start.is_some() && !loaded_sent && !s.reads_page() && !view.frames_coming() {
                        loaded_sent = true;
                        lilyframe_host::electron::send_event("{\"ev\":\"did-finish-load\"}");
                    }
                }
                None if view.frames >= 1 => {
                    // An Electron window's preload (its main process's runtime and the app's own) runs before the
                    // page's scripts, the page's DOM there.
                    let preload = electron_start.as_ref().and_then(|_| lilyframe_host::electron::preload());
                    let s = lilyframe_host::scripts::Scripts::start_with_preload(
                        w,
                        &mut view,
                        dom.as_ref().unwrap(),
                        &bytecode,
                        (bounds.w as f64, bounds.h as f64),
                        live.take(),
                        "",
                        grants.clone(),
                        preload.as_deref().map(|p| ("unbound-electron-preload.js", p)),
                    );
                    if electron_start.is_some() && !loaded_sent && !s.reads_page() && !view.frames_coming() {
                        loaded_sent = true;
                        lilyframe_host::electron::send_event("{\"ev\":\"did-finish-load\"}");
                    }
                    w.set_budget(lilyframe_host::scripts::ENTRY_MS);
                    println!("scripts: started ({} of {} scripts' bytecode given)", s.bytecode_given, bytecode.len());
                    crate::trace("scripts started");
                    (dom, bytecode) = (None, Vec::new());
                    scripts = Some(s);
                }
                None => {}
            }
        }
        let laid_out = Instant::now();
        host.scale = scale;
        // An app window's buttons drawn as the window is: active (in front) or not, as app.rs reads the engine's.
        if let Some(app) = view.app_window.as_mut() {
            // SAFETY: a plain query of the window in front.
            app.active = unsafe { win::GetForegroundWindow() } == hwnd;
        }
        list.clear();
        host.images.begin_frame();
        // (The inspector open: each item drawn says which element drew it; device mode: the page at the device's place,
        // its text rasterized at its scale.)
        list.track_owners = inspector.is_open() || inspector.serves_agents();
        let device_scale = inspector.begin_page(&mut list);
        host.scale = scale * device_scale;
        let page_drawn = view.frame(&mut host, &mut list, bounds, scale * device_scale);
        inspector.end_page(&mut list);
        host.scale = scale;
        // The inspector: its UI's requests answered against the page just drawn, the overlay over it, its UI beside it.
        if inspector.attends() {
            let (_, footprint) = sys::memory();
            let info = crate::inspector::HostInfo {
                host: "FrogLight (CPU)".into(),
                title: view.document_title.clone().unwrap_or_default(),
                url: args.site.as_ref().map_or_else(|| bundle.to_string(), |s| format!("{s}/{}", args.page)),
                frame_ms: frame_started.elapsed().as_secs_f64() * 1000.0,
                fps: 0.0,
                memory_mb: footprint as f64 / 1048576.0,
                performance: None,
            };
            let page_scripts = match (scripts.as_mut(), world.as_mut()) {
                (Some(s), Some(w)) => Some((s, w as &mut dyn lilyframe_host::scripts::JsWorld)),
                _ => None,
            };
            let site = args.site.as_deref().map(|s| (s, args.page.as_str()));
            let page = crate::inspector::Inspected { view: &mut view, scripts: page_scripts, site, info };
            inspector.frame(&mut host, &mut list, page, scale);
        }
        if let Err(err) = page_drawn {
            if first_error.is_none() {
                eprintln!("froglight: {err}");
                first_error = Some(err.0.clone());
            }
            if capture.is_some() {
                std::process::exit(4);
            }
        }
        let layout_done = Instant::now();
        times.frames += 1;
        times.script_ms += (laid_out - frame_started).as_secs_f64() * 1000.0;
        times.layout_ms += (layout_done - laid_out).as_secs_f64() * 1000.0;
        if view.frames <= 2 || view.frames == 10 {
            crate::trace(&format!("frame {} laid out", view.frames));
        }
        let active_win = crate::win_polish::is_window_active(hwnd);
        let maximized_win = crate::win_polish::is_window_maximized(hwnd);
        crate::win_polish::apply_frame(
            hwnd,
            crate::win_polish::FrameChromeState {
                active: active_win,
                maximized: maximized_win,
                titled,
                fb_w: frame.w,
                fb_h: frame.h,
                scale,
                border: view.window_border,
            },
        );
        crate::win_polish::draw_fallback_border(
            &mut list,
            frame.w as f32 / scale.max(0.01),
            frame.h as f32 / scale.max(0.01),
            scale,
            view.window_border,
            active_win,
            maximized_win,
        );
        let picture = crate::picture_key(&list, frame.w, frame.h, scale);
        if shown != Some(picture) || capture.is_some() || pending_shot.is_some() {
            let raster = Raster { list: &list, host: &host, scale, rows, runs: true };
            // The items as drawn and where each lands; what changed since the frame's pixels were drawn (all of it for a
            // new frame, a new scale or FROGLIGHT_CPU_FULL), drawn again tile by tile.
            let known = shown.is_some() && !full_redraw && drawn_scale == Some(scale) && drawn_size == (frame.w, frame.h);
            let (rects, marks) = raster.redraw(&mut frame, known.then_some(drawn_before.as_slice()));
            if check_redraw {
                let mut whole = Frame { w: frame.w, h: frame.h, px: vec![0; frame.px.len()] };
                raster.draw(&mut whole);
                let wrong: Vec<usize> = frame.px.iter().zip(&whole.px).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
                if let Some(&first) = wrong.first() {
                    let w = frame.w as usize;
                    eprintln!("cpu: frame {}: {} pixels redrawn differ from the frame drawn whole, the first at {},{}", view.frames, wrong.len(), first % w, first / w);
                }
                checked += 1;
                check_failures += u64::from(!wrong.is_empty());
            }
            let drawn: u64 = rects.iter().map(|r| ((r[2] - r[0]).max(0) as u64) * ((r[3] - r[1]).max(0) as u64)).sum();
            times.drawn_px += drawn;
            times.frame_px += (frame.w as u64) * (frame.h as u64);
            drawn_before = marks;
            (drawn_scale, drawn_size) = (Some(scale), (frame.w, frame.h));
            let ms = layout_done.elapsed().as_secs_f64() * 1000.0;
            if stats {
                eprintln!(
                    "cpu: frame {} at {:.3}s: {} items, {} rectangles ({drawn} px) rasterised in {ms:.2} ms (laid out in {:.2} ms)",
                    view.frames,
                    started.elapsed().as_secs_f64(),
                    list.items.len(),
                    rects.len(),
                    (layout_done - laid_out).as_secs_f64() * 1000.0
                );
            }
            times.rasters += 1;
            times.raster_ms += ms;
            times.raster_max = times.raster_max.max(ms);
            shown = Some(picture);
            if show {
                SHOWN.with(|f| f.set((frame.px.as_ptr() as usize, frame.w, frame.h)));
                // Only what was drawn again: WM_PAINT's DC is cut to it ([left, top, right, bottom], a RECT).
                for r in &rects {
                    // SAFETY: this thread's window; r lives through the call.
                    unsafe { win::InvalidateRect(hwnd, r.as_ptr() as *const std::ffi::c_void, 0) };
                }
            }
            if let Some(t) = click_started.take() {
                times.clicks.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            if view.frames <= 2 || view.frames == 10 {
                crate::trace(&format!("frame {} rasterised", view.frames));
            }
        }
        // (Animating: no present paces this renderer, as a swap chain's paces the GPU ones, and it went round again at
        // once: about 240 frames a second laid out while Scalpel v3 sat still, 13 of 14 thousand for `animating`, 700 of
        // them drawn, 14 s of CPU in 56 against 3 on Direct3D 11. A frame that animates takes a display refresh at least,
        // main.rs's FRAME_STEP, waiting for input or what is due meanwhile.)
        if view.animating() && capture.is_none() {
            let now = Instant::now();
            let wake = [view.wake_at(), script_wake, step_wake, inspector.wake_at()].into_iter().flatten().min();
            let until = crate::FRAME_STEP.saturating_sub(now.duration_since(frame_started));
            let until = wake.map_or(until, |t| until.min(t.saturating_duration_since(now)));
            if until >= Duration::from_millis(1) {
                sys::wait_for_input(until.as_millis() as u32);
            }
        }
        last_frame = Instant::now();
        // (Once the page's scripts started, its first frame drawn is an Electron window's `ready-to-show`.)
        if electron_start.is_some() && scripts.is_some() && !ready_sent && shown.is_some() {
            ready_sent = true;
            lilyframe_host::electron::send_event("{\"ev\":\"ready-to-show\"}");
        }
        if let Some(file) = pending_shot.take() {
            println!("shot: {file}: {}", if write_capture(&file, &frame) { "written" } else { "not written" });
        }
        if let Some(shot) = &capture {
            let soon = Duration::from_secs(1);
            let scripts_idle = (world.is_none()
                || scripts.as_ref().is_some_and(|s| !s.wakes_within_page_time(&view, soon.as_millis() as f64)))
                && !view.frame_timers_due_within(soon)
                || started.elapsed().as_secs() >= 10;
            if view.frames >= args.frames
                && crate::steps_finished(steps_done, args.steps.len(), Instant::now(), wait_until)
                && (!view.settling() || view.frames >= args.frames + 600)
                && scripts_idle
            {
                println!("captured scrolled {:.1} px", view.scroll_y());
                let ok = write_capture(shot, &frame);
                crate::heapprof::report();
                std::process::exit(if ok { 0 } else { 3 });
            }
        }
    }
}

#[cfg(test)]
mod kassina_effects;

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> CpuHost {
        CpuHost {
            scale: 1.0,
            textures: HashMap::new(),
            keyed: HashMap::new(),
            next: 0,
            glyphs: HashMap::new(),
            images: ImageStore::new(HashMap::new()),
            clipboard: None,
        }
    }

    /// The list drawn on a white frame of 16 by 16 at scale 1.
    fn drawn(list: &DrawList) -> Frame {
        let host = host();
        let mut frame = Frame { w: 16, h: 16, px: vec![0; 256] };
        Raster { list, host: &host, scale: 1.0, rows: lilyframe_svg::coverage_rows(), runs: true }.draw(&mut frame);
        frame
    }

    fn at(f: &Frame, x: i32, y: i32) -> u32 {
        f.px[(y * f.w + x) as usize]
    }

    /// Each list in turn drawn into one frame of 96 by 96 by `redraw` (the tiles that changed), and each checked against
    /// the list drawn whole on a frame of its own; the rectangles each drew again.
    fn redrawn(lists: &[DrawList]) -> Vec<Vec<[i32; 4]>> {
        let host = host();
        let rows = lilyframe_svg::coverage_rows();
        let mut frame = Frame { w: 96, h: 96, px: vec![0; 96 * 96] };
        let mut before: Option<Vec<crate::damage::Mark>> = None;
        let mut drawn = Vec::new();
        for (n, list) in lists.iter().enumerate() {
            let raster = Raster { list, host: &host, scale: 1.0, rows, runs: true };
            let (rects, marks) = raster.redraw(&mut frame, before.as_deref());
            let mut whole = Frame { w: 96, h: 96, px: vec![0; 96 * 96] };
            raster.draw(&mut whole);
            let wrong = frame.px.iter().zip(&whole.px).position(|(a, b)| a != b);
            assert!(wrong.is_none(), "list {n}: pixel {:?} redrawn differs from the list drawn whole", wrong.map(|i| (i % 96, i / 96)));
            before = Some(marks);
            drawn.push(rects);
        }
        drawn
    }

    /// A page of sorts: a background, a clipped panel with a rounded card and a translucent bar over it, a faded layer,
    /// a turned square; `x` moves the card, `alpha` the layer's opacity, `extra` pushes a clip first (every clip after
    /// it gets another index).
    fn page(x: f32, alpha: f32, extra: bool) -> DrawList {
        let mut list = DrawList::new();
        if extra {
            list.push_clip(Rect::new(0.0, 0.0, 1.0, 1.0));
            list.pop_clip();
        }
        list.rect(Rect::new(0.0, 0.0, 96.0, 96.0), 0xEEEE_EEFF, 0.0, None);
        list.push_clip(Rect::new(4.0, 4.0, 60.0, 50.0));
        list.rect(Rect::new(x, 10.0, 20.0, 14.0), 0x2040_80FF, 4.0, None);
        list.rect(Rect::new(0.0, 20.0, 96.0, 6.0), 0xFF00_0080, 0.0, None);
        list.pop_clip();
        list.push_layer(alpha);
        list.rect(Rect::new(70.0, 70.0, 20.0, 20.0), 0x0080_00FF, 3.0, None);
        list.pop_layer();
        list.push_matrix([0.0, 1.0, -1.0, 0.0, 50.0, 60.0]);
        list.rect(Rect::new(2.0, 2.0, 12.0, 4.0), 0x0000_00FF, 0.0, None);
        list.pop_matrix();
        list
    }

    #[test]
    fn a_frame_redrawn_where_it_changed_is_the_frame_drawn_whole() {
        let lists = [page(8.0, 1.0, false), page(9.0, 1.0, false), page(9.0, 0.5, false), page(9.0, 0.5, true), page(40.0, 0.5, true)];
        let drawn = redrawn(&lists);
        assert_eq!(drawn[0], vec![[0, 0, 96, 96]], "the first frame is drawn whole");
        // The card moved a pixel: its tile (it stays in the first column of tiles, rows 0) alone.
        assert_eq!(drawn[1], vec![[0, 0, 32, 32]]);
        // The layer's opacity: the tiles under its square alone.
        assert_eq!(drawn[2], vec![[64, 64, 96, 96]]);
        // A clip pushed before everything: the clips' indices move, not one pixel.
        assert_eq!(drawn[3], Vec::<[i32; 4]>::new());
        // The card moved across two columns of tiles.
        assert_eq!(drawn[4], vec![[0, 0, 64, 32]]);
    }

    #[test]
    fn rectangles_filled_a_run_at_a_time_are_the_same_as_pixel_by_pixel() {
        // Rectangles at fractional places and sizes, square and rounded (a bottom radius of their own too), opaque
        // and translucent, overlapping, some past the frame's edges; at scale 1 and 1.5.
        let mut list = DrawList::new();
        let mut seed = 0x2545_F491u32;
        let mut next = |n: f32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % 10_000) as f32 / 10_000.0 * n
        };
        for i in 0..120 {
            let rect = Rect::new(next(110.0) - 10.0, next(110.0) - 10.0, 0.3 + next(40.0), 0.3 + next(40.0));
            let alpha = if i % 3 == 0 { 0x60 + (i as u32 % 0x90) } else { 0xFF };
            let rgba = ((i as u32 * 0x0003_1F57) << 8) | alpha;
            let radius = if i % 4 == 0 { 0.0 } else { next(12.0) };
            let bottom = (i % 5 == 0).then(|| next(8.0));
            list.rect(rect, rgba, radius, bottom);
        }
        let host = host();
        for scale in [1.0, 1.5] {
            let (w, h) = ((96.0 * scale) as i32, (96.0 * scale) as i32);
            let mut fast = Frame { w, h, px: vec![0; (w * h) as usize] };
            let mut slow = Frame { w, h, px: vec![0; (w * h) as usize] };
            let rows = lilyframe_svg::coverage_rows();
            Raster { list: &list, host: &host, scale, rows, runs: true }.draw(&mut fast);
            Raster { list: &list, host: &host, scale, rows, runs: false }.draw(&mut slow);
            let wrong = fast.px.iter().zip(&slow.px).position(|(a, b)| a != b);
            assert!(wrong.is_none(), "scale {scale}: pixel {:?} differs", wrong.map(|i| (i as i32 % w, i as i32 / w)));
        }
    }

    #[test]
    fn a_texture_given_back_is_drawn_again() {
        let mut host = host();
        let id = host.add(Tex::Rgba { w: 1, h: 1, px: vec![0, 0, 0, 255] });
        let mut list = DrawList::new();
        list.image(id, Rect::new(40.0, 40.0, 8.0, 8.0), Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFF_FFFF);
        let rows = lilyframe_svg::coverage_rows();
        let mut frame = Frame { w: 96, h: 96, px: vec![0; 96 * 96] };
        let (_, marks) = Raster { list: &list, host: &host, scale: 1.0, rows, runs: true }.redraw(&mut frame, None);
        assert_eq!(at(&frame, 44, 44), 0);
        host.textures.remove(&id);
        let (rects, _) = Raster { list: &list, host: &host, scale: 1.0, rows, runs: true }.redraw(&mut frame, Some(&marks));
        assert_eq!(rects, vec![[32, 32, 64, 64]]);
        assert_eq!(at(&frame, 44, 44), 0x00FF_FFFF, "the image gone, white again");
    }

    #[test]
    fn an_opaque_rectangle_covers_its_pixels_and_only_them() {
        let mut list = DrawList::new();
        list.rect(Rect::new(2.0, 2.0, 10.0, 10.0), 0xFF00_00FF, 0.0, None);
        let f = drawn(&list);
        assert_eq!(at(&f, 2, 2), 0x00FF_0000);
        assert_eq!(at(&f, 11, 11), 0x00FF_0000);
        assert_eq!(at(&f, 1, 5), 0x00FF_FFFF);
        assert_eq!(at(&f, 12, 5), 0x00FF_FFFF);
        assert_eq!(at(&f, 5, 12), 0x00FF_FFFF);
    }

    #[test]
    fn a_translucent_rectangle_blends_over_what_is_under_it() {
        let mut list = DrawList::new();
        list.rect(Rect::new(0.0, 0.0, 16.0, 16.0), 0x0000_FF80, 0.0, None);
        let f = drawn(&list);
        // Blue at 128/255 over white: red and green 255 * (1 - 128/255) = 127, blue 255.
        assert_eq!(at(&f, 8, 8), 0x007F_7FFF);
    }

    #[test]
    fn a_clip_cuts_what_it_holds() {
        let mut list = DrawList::new();
        list.push_clip(Rect::new(0.0, 0.0, 8.0, 16.0));
        list.rect(Rect::new(0.0, 0.0, 16.0, 16.0), 0x0000_00FF, 0.0, None);
        list.pop_clip();
        let f = drawn(&list);
        assert_eq!(at(&f, 7, 8), 0x0000_0000);
        assert_eq!(at(&f, 8, 8), 0x00FF_FFFF);
    }

    #[test]
    fn a_turned_clip_cuts_along_its_own_sides() {
        // The left half of a square turned by 45 degrees about its middle: what is drawn over all of it shows on one side of
        // the diagonal only, not in the whole box around that half.
        let mut list = DrawList::new();
        let k = std::f32::consts::FRAC_1_SQRT_2;
        list.push_matrix([k, k, -k, k, 8.0, 8.0 - 16.0 * k]);
        list.push_clip(Rect::new(0.0, 0.0, 8.0, 16.0));
        list.rect(Rect::new(0.0, 0.0, 16.0, 16.0), 0x0000_00FF, 0.0, None);
        list.pop_clip();
        list.pop_matrix();
        list.close_masks();
        let f = drawn(&list);
        assert_eq!(at(&f, 5, 5), 0x0000_0000, "within it");
        assert_eq!(at(&f, 10, 3), 0x0000_0000, "within it, by its top corner");
        assert_eq!(at(&f, 10, 10), 0x00FF_FFFF, "past its side, in the box around it");
        assert_eq!(at(&f, 12, 6), 0x00FF_FFFF, "past its side, in the box around it");
        let side = at(&f, 8, 7) & 0xFF;
        assert!(side > 0 && side < 0xFF, "its side is antialiased, {side:#x}");
    }

    #[test]
    fn a_rounded_rectangle_leaves_its_corners_partly_covered() {
        let mut list = DrawList::new();
        list.rect(Rect::new(0.0, 0.0, 16.0, 16.0), 0x0000_00FF, 6.0, None);
        let f = drawn(&list);
        assert_eq!(at(&f, 0, 0), 0x00FF_FFFF, "the corner's outside");
        let edge = at(&f, 1, 2) & 0xFF;
        assert!(edge > 0 && edge < 0xFF, "an antialiased pixel on the arc, {edge:#x}");
        assert_eq!(at(&f, 8, 0), 0x0000_0000, "the straight side");
        assert_eq!(at(&f, 8, 8), 0x0000_0000);
    }

    #[test]
    fn a_layers_opacity_fades_what_it_holds() {
        let mut list = DrawList::new();
        list.push_layer(0.5);
        list.rect(Rect::new(0.0, 0.0, 16.0, 16.0), 0x0000_00FF, 0.0, None);
        list.pop_layer();
        let f = drawn(&list);
        let grey = at(&f, 8, 8) & 0xFF;
        assert!((126..=129).contains(&grey), "black at half over white, {grey}");
    }

    #[test]
    fn a_mask_layer_shows_its_content_only_through_its_mask() {
        // A clip-path's layer: its mask the left half (white), its content a black square over the whole: black on the
        // left, white (what is under) on the right, and the mask itself never drawn.
        let mut list = DrawList::new();
        list.push_mask_layer();
        list.rect(Rect::new(0.0, 0.0, 8.0, 16.0), 0xFFFF_FFFF, 0.0, None);
        list.begin_masked_content();
        list.push_isolated_layer(1.0, None);
        list.rect(Rect::new(0.0, 0.0, 16.0, 16.0), 0x0000_00FF, 0.0, None);
        list.pop_layer();
        list.pop_layer();
        list.rect(Rect::new(12.0, 12.0, 4.0, 4.0), 0xFF00_00FF, 0.0, None);
        let f = drawn(&list);
        assert_eq!(at(&f, 3, 8), 0x0000_0000, "inside the mask");
        assert_eq!(at(&f, 11, 4), 0x00FF_FFFF, "outside the mask");
        assert_eq!(at(&f, 14, 14), 0x00FF_0000, "drawn after the layer");
    }

    #[test]
    fn a_turned_rectangle_is_drawn_where_its_matrix_puts_it() {
        // A vertical bar through the middle turned a right angle about the middle (as an app window's close cross
        // turns its strokes): a horizontal bar.
        let mut list = DrawList::new();
        list.push_matrix([0.0, 1.0, -1.0, 0.0, 16.0, 0.0]);
        list.rect(Rect::new(7.0, 0.0, 2.0, 16.0), 0x0000_00FF, 0.0, None);
        list.pop_matrix();
        let f = drawn(&list);
        assert_eq!(at(&f, 2, 7), 0x0000_0000, "on the turned bar");
        assert_eq!(at(&f, 13, 8), 0x0000_0000, "on the turned bar");
        assert_eq!(at(&f, 8, 2), 0x00FF_FFFF, "where the bar was");
    }

    #[test]
    fn a_plane_seen_in_depth_is_drawn_where_its_map_puts_it() {
        // Its right going away from the eye: a point (x, y) of it at x, y over 1 + x / 16.
        let mut list = DrawList::new();
        list.push_plane(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0 / 16.0, 0.0, 1.0]], 0, (8.0, 8.0));
        list.rect(Rect::new(8.0, 0.0, 8.0, 16.0), 0x0000_00FF, 0.0, None);
        list.pop_matrix();
        let f = drawn(&list);
        // From 8 / 1.5 to 16 / 2 across, down to 16 / 1.5 on its left and 16 / 2 on its right.
        assert_eq!([4, 6, 7, 9].map(|x| at(&f, x, 2)), [0x00FF_FFFF, 0, 0, 0x00FF_FFFF]);
        assert_eq!((at(&f, 6, 8), at(&f, 7, 11)), (0, 0x00FF_FFFF));
        // Coming to the eye: what is behind it is nowhere, what is before it goes past the frame.
        let mut list = DrawList::new();
        list.push_plane(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [-1.0 / 8.0, 0.0, 1.0]], 0, (4.0, 8.0));
        list.rect(Rect::new(4.0, 2.0, 60.0, 2.0), 0x0000_00FF, 0.0, None);
        list.pop_matrix();
        let f = drawn(&list);
        // (At 8 across and 16: 4 and 5.33 of it, twice and three times as large.)
        assert_eq!([(6, 5), (9, 3), (9, 6), (15, 7), (15, 10)].map(|(x, y)| at(&f, x, y)), [0x00FF_FFFF, 0x00FF_FFFF, 0, 0, 0]);
    }

    #[test]
    fn a_picture_on_a_plane_seen_in_depth_goes_with_its_slant() {
        // Two halves, black then white, on a plane whose right goes away: they meet at 8 / 1.5, not half way across it.
        let mut host = host();
        let texture = host.texture("halves", 2, 1, &mut || vec![0, 0, 0, 255, 255, 255, 255, 255]);
        let mut list = DrawList::new();
        list.rect(Rect::new(0.0, 0.0, 16.0, 16.0), 0xFF00_00FF, 0.0, None);
        list.push_plane(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0 / 16.0, 0.0, 1.0]], 0, (8.0, 8.0));
        list.image(texture, Rect::new(0.0, 0.0, 16.0, 16.0), Rect::new(0.0, 0.0, 1.0, 1.0), 0xFFFF_FFFF);
        list.pop_matrix();
        let mut frame = Frame { w: 16, h: 16, px: vec![0; 256] };
        Raster { list: &list, host: &host, scale: 1.0, rows: lilyframe_svg::coverage_rows(), runs: true }.draw(&mut frame);
        let red = |x: i32| at(&frame, x, 2) >> 16;
        assert_eq!((red(1), red(7), at(&frame, 9, 2)), (0, 0xFF, 0x00FF_0000));
        // Half of each where they meet.
        assert!((0x40..0xC0).contains(&red(5)), "{:x}", red(5));
    }

    #[test]
    fn a_windows_key_is_named_as_glfw_names_it() {
        // Letters and digits keep their code; the rest by GLFW's table (glfw3.h).
        assert_eq!(glfw_key(0x4E), Some(78), "N");
        assert_eq!(glfw_key(0x37), Some(55), "7");
        assert_eq!(glfw_key(0x7B), Some(301), "F12");
        assert_eq!(glfw_key(0x70), Some(290), "F1");
        assert_eq!(glfw_key(0x28), Some(keys::DOWN));
        assert_eq!(glfw_key(0x26), Some(keys::UP));
        assert_eq!(glfw_key(0x25), Some(keys::LEFT));
        assert_eq!(glfw_key(0x27), Some(keys::RIGHT));
        assert_eq!(glfw_key(0x0D), Some(keys::ENTER));
        assert_eq!(glfw_key(0x1B), Some(keys::ESCAPE));
        assert_eq!(glfw_key(0x08), Some(keys::BACKSPACE));
        assert_eq!(glfw_key(0x2E), Some(keys::DELETE));
        assert_eq!(glfw_key(0x21), Some(keys::PAGE_UP));
        assert_eq!(glfw_key(0x22), Some(keys::PAGE_DOWN));
        assert_eq!(glfw_key(0x24), Some(keys::HOME));
        assert_eq!(glfw_key(0x23), Some(keys::END));
        assert_eq!(glfw_key(0xBF), Some(47), "slash");
        assert_eq!(glfw_key(0x60), Some(320), "keypad 0");
        assert_eq!(glfw_key(0x10), Some(340), "shift");
        assert_eq!(glfw_key(0xFF), None);
        assert_eq!(glfw_key(0x01), None, "a mouse button is not a key");
    }

    #[test]
    fn the_renderer_is_asked_for_by_name_only() {
        // SAFETY: the tests of this module alone read FROGLIGHT_RENDERER.
        unsafe { std::env::set_var("FROGLIGHT_RENDERER", "CPU") };
        assert!(wanted());
        unsafe { std::env::set_var("FROGLIGHT_RENDERER", "gpu") };
        assert!(!wanted());
        unsafe { std::env::remove_var("FROGLIGHT_RENDERER") };
        assert!(!wanted());
    }
}

/// A backdrop's picture (`w`×`h` straight RGB floats, 0..1) through its filter's steps, as renderer.rs's passes draw
/// them: colour matrices, each clamped as a target of eight bits holds it, and Gaussian blurs (σ in device pixels, three
/// σ a side) with the picture mirrored past its edges (UI shader mode 9: only what is under the box is blurred, as
/// Chromium does). Shadows are not a backdrop's.
fn filter_backdrop(px: &mut [[f32; 3]], w: usize, h: usize, filter: &NodeFilter, stretch: f32) {
    use lilyframe_host::draw::FilterOpKind;
    for op in &filter.ops {
        match op.kind {
            FilterOpKind::Matrix => {
                let m = &op.matrix.0;
                for p in px.iter_mut() {
                    let [r, g, b] = *p;
                    let q = |i: usize| ((m[i] * r + m[i + 1] * g + m[i + 2] * b + m[i + 3]).clamp(0.0, 1.0) * 255.0).round() / 255.0;
                    *p = [q(0), q(4), q(8)];
                }
            }
            FilterOpKind::Blur => {
                let sigma = op.sigma * stretch;
                if sigma > 0.0 {
                    blur_mirrored(px, w, h, sigma);
                }
            }
            FilterOpKind::DropShadow | FilterOpKind::TextShadow | FilterOpKind::Depth | FilterOpKind::Apart => {}
        }
    }
}

/// A separable Gaussian blur of `px` (`w`×`h`), its kernel three σ a side, the picture mirrored at its edges.
fn blur_mirrored(px: &mut [[f32; 3]], w: usize, h: usize, sigma: f32) {
    let reach = (sigma * 3.0).ceil() as i64;
    let weights: Vec<f32> = (-reach..=reach).map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp()).collect();
    let total: f32 = weights.iter().sum();
    let weights: Vec<f32> = weights.iter().map(|k| k / total).collect();
    // The index a step past the edge reads: mirrored (−1 is 0, n is n − 1), repeated for a kernel wider than the box.
    let mirror = |i: i64, n: i64| -> usize {
        let period = 2 * n;
        let k = i.rem_euclid(period);
        (if k < n { k } else { period - 1 - k }) as usize
    };
    let mut line: Vec<[f32; 3]> = Vec::new();
    for y in 0..h {
        line.clear();
        line.extend_from_slice(&px[y * w..(y + 1) * w]);
        for x in 0..w {
            let mut acc = [0f32; 3];
            for (k, wt) in weights.iter().enumerate() {
                let p = line[mirror(x as i64 + k as i64 - reach, w as i64)];
                (acc[0], acc[1], acc[2]) = (acc[0] + p[0] * wt, acc[1] + p[1] * wt, acc[2] + p[2] * wt);
            }
            px[y * w + x] = acc;
        }
    }
    for x in 0..w {
        line.clear();
        line.extend((0..h).map(|y| px[y * w + x]));
        for y in 0..h {
            let mut acc = [0f32; 3];
            for (k, wt) in weights.iter().enumerate() {
                let p = line[mirror(y as i64 + k as i64 - reach, h as i64)];
                (acc[0], acc[1], acc[2]) = (acc[0] + p[0] * wt, acc[1] + p[1] * wt, acc[2] + p[2] * wt);
            }
            px[y * w + x] = acc;
        }
    }
    // (Each pass written to a target of eight bits.)
    for p in px.iter_mut() {
        *p = p.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() / 255.0);
    }
}

/// `a` towards `b` (0x00RRGGBB each) by `m` / 255, channel by channel.
fn lerp_px(a: u32, b: u32, m: u32) -> u32 {
    let ch = |shift: u32| {
        let (x, y) = ((a >> shift) & 0xFF, (b >> shift) & 0xFF);
        let v = (x * (255 - m) + y * m + 127) / 255;
        v << shift
    };
    ch(16) | ch(8) | ch(0)
}

fn frame_w(targets: &[Frame]) -> i32 {
    targets.first().map_or(0, |f| f.w)
}

fn frame_h(targets: &[Frame]) -> i32 {
    targets.first().map_or(0, |f| f.h)
}
