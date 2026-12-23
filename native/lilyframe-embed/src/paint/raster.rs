//! Quads into pixels. What a pixel gets depends on its place alone, never on the area being drawn: a picture drawn piece by
//! piece is the picture drawn whole.

use super::pixel::{Area, Ink, ONE, Scratch, Target, blended, channels, laid, mixed, packed, share};
use super::sdf::{
    CentreLine, Point, Round, between, corner_reach, corner_rect, coverage, dash, ellipse, round_reach, round_rect,
};
use super::tables;
use super::textures::{TexelKind, Texels};
use lilyframe_host::draw::{NEAREST, Tilt};

/// A quad ready to be drawn: lengths in device pixels, in its own space (before its matrix).
pub struct Quad<'a> {
    pub ink: Ink,
    /// The item's rectangle, `[left, top, right, bottom]`.
    pub rect: [f32; 4],
    /// What is drawn of it, or a little more under a matrix (for its edges).
    pub drawn: [f32; 4],
    pub what: Kind<'a>,
    pub place: Place,
    pub round: Option<Round>,
}

pub enum Kind<'a> {
    /// The radius of its top corners, and of its bottom ones.
    Rect {
        top: f32,
        bottom: f32,
    },
    Ring {
        radius: f32,
        thickness: f32,
    },
    Shape(Box<Form<'a>>),
    /// `uv`: `[u, v, width, height]`. `feather`: how far its edges fade on each side of them, under a matrix.
    Image {
        texels: Texels<'a>,
        uv: [f32; 4],
        feather: Option<Point>,
    },
    /// `table`: the text colour its coverage table is chosen by.
    Glyph {
        texels: Texels<'a>,
        uv: [f32; 4],
        table: u32,
    },
}

pub enum Place {
    /// Its own space is the screen's.
    Flat,
    /// What gives its own space from the screen: x' = i0 (x - at.0) + i2 (y - at.1), y' = i1 (x - at.0) + i3 (y - at.1);
    /// `across`: its pixels to one of the screen's.
    Turned { inverse: [f32; 4], at: Point, across: f32 },
    /// On a plane seen in depth: what gives its own space from the screen, divided by its last row (1 over the plane's w).
    Tilted(Box<Tilt>),
}

/// A shape with corners of its own: filled, a border's ring, or a fill less an ellipse. From its middle.
pub struct Form<'a> {
    pub rx: [f32; 4],
    pub ry: [f32; 4],
    pub ring: Option<RingForm>,
    /// The ellipse left out: its centre and radii.
    pub cut: Option<(Point, Point)>,
    /// A texture shown through it: its coordinates are `point * [0, 1] + [2, 3]`.
    pub image: Option<(Texels<'a>, [f32; 4])>,
}

pub struct RingForm {
    pub widths: [f32; 4],
    /// Its inside's half size (one not above 0: none), centre and corners.
    pub half: Point,
    pub middle: Point,
    pub rx: [f32; 4],
    pub ry: [f32; 4],
    /// The sides drawn (1 top, 2 right, 4 bottom, 8 left; 0: all), and their lines, two bits a side (1 dashed, 2 dotted).
    pub sides: u32,
    pub styles: u32,
    pub line: Option<CentreLine>,
}

impl RingForm {
    fn inside(&self, p: Point, across: f32) -> f32 {
        if self.half.0 > 0.0 && self.half.1 > 0.0 {
            coverage(corner_rect((p.0 - self.middle.0, p.1 - self.middle.1), self.half, &self.rx, &self.ry), across)
        } else {
            0.0
        }
    }

    /// `a` of a pixel of the ring as its side draws it.
    fn side(&self, a: f32, p: Point, h: Point, across: f32) -> f32 {
        // The side whose edge is nearest for its width: a corner is shared along the line from its outer to its inner point.
        let edges = [p.1 + h.1, h.0 - p.0, h.1 - p.1, p.0 + h.0];
        let (mut side, mut best) = (0, f32::MAX);
        for (i, (edge, width)) in edges.iter().zip(&self.widths).enumerate() {
            let far = if *width <= 0.0 { 1e9 } else { edge / width.max(1e-6) };
            if far < best {
                (side, best) = (i, far);
            }
        }
        if self.sides != 0 && self.sides & (1 << side) == 0 {
            return 0.0;
        }
        let style = (self.styles >> (2 * side)) & 3;
        match &self.line {
            Some(line) if a > 0.0 && (style == 1 || style == 2) => {
                a.min(dash(line, side, style, self.widths[side], (p.0 + h.0, p.1 + h.1), across))
            }
            _ => a,
        }
    }
}

impl Form<'_> {
    fn covers(&self, p: Point, h: Point, across: f32) -> f32 {
        let mut a = coverage(corner_rect(p, h, &self.rx, &self.ry), across);
        if let Some((middle, radii)) = self.cut {
            a *= 1.0 - coverage(ellipse((p.0 - middle.0, p.1 - middle.1), radii), across);
        }
        if let Some(ring) = &self.ring {
            a = (a - ring.inside(p, across)).clamp(0.0, 1.0);
            if ring.sides != 0 || ring.styles != 0 {
                a = ring.side(a, p, h, across);
            }
        }
        a
    }
}

/// What a row holds besides the pixels worked out one by one.
enum Run {
    None,
    /// These are wholly covered (from the middle).
    Full(f32, f32),
    /// These are not covered at all.
    Bare(f32, f32),
}

impl Quad<'_> {
    fn middle(&self) -> Point {
        ((self.rect[0] + self.rect[2]) * 0.5, (self.rect[1] + self.rect[3]) * 0.5)
    }

    fn half(&self) -> Point {
        ((self.rect[2] - self.rect[0]) * 0.5, (self.rect[3] - self.rect[1]) * 0.5)
    }

    /// The coverage of a rectangle, a ring or a shape at `p` from its middle.
    #[inline(always)]
    fn covers(&self, p: Point, h: Point, across: f32) -> f32 {
        match &self.what {
            Kind::Rect { top, bottom } => coverage(round_rect(p, h, if p.1 > 0.0 { *bottom } else { *top }), across),
            Kind::Ring { radius, thickness } => {
                let d = round_rect(p, h, *radius);
                coverage(d, across) - coverage(d + thickness, across)
            }
            Kind::Shape(form) => form.covers(p, h, across),
            Kind::Image { .. } | Kind::Glyph { .. } => 0.0,
        }
    }

    /// The run of the row `y` (from the middle) that needs no distance, without a matrix.
    fn run(&self, y: f32, h: Point) -> Run {
        let bare = |span: Option<(f32, f32)>| span.map_or(Run::None, |(a, b)| Run::Bare(a, b));
        match &self.what {
            Kind::Rect { top, bottom } => {
                let r = if y > 0.0 { *bottom } else { *top };
                round_reach(y, h, r, -0.5).map_or(Run::None, |x| Run::Full(-x, x))
            }
            Kind::Ring { radius, thickness } => bare(round_reach(y, h, *radius, -0.5 - thickness).map(|x| (-x, x))),
            Kind::Shape(form) => {
                if form.image.is_some() || form.cut.is_some() {
                    return Run::None;
                }
                if let Some(ring) = &form.ring {
                    let y = y - ring.middle.1;
                    let hollow = ring.half.0 > 0.0 && ring.half.1 > 0.0;
                    let beside = !hollow || y.abs() >= ring.half.1 + 0.5;
                    if !(beside && ring.sides % 15 == 0 && ring.styles == 0) {
                        let hole = if hollow { corner_reach(y, ring.half, &ring.rx, &ring.ry) } else { None };
                        return bare(hole.map(|(a, b)| (a + ring.middle.0, b + ring.middle.0)));
                    }
                }
                corner_reach(y, h, &form.rx, &form.ry).map_or(Run::None, |(a, b)| Run::Full(a, b))
            }
            Kind::Image { .. } | Kind::Glyph { .. } => Run::None,
        }
    }

    /// A rectangle within the shape (its own space) whose every pixel is wholly covered.
    fn core(&self, across: f32) -> Option<[f32; 4]> {
        const CORNER: f32 = 1.0 - std::f32::consts::FRAC_1_SQRT_2;
        let inset = match &self.what {
            Kind::Rect { top, bottom } => [top.max(*bottom); 4],
            Kind::Shape(f) if f.ring.is_none() && f.cut.is_none() && f.image.is_none() => {
                [f.rx[0].max(f.rx[3]), f.ry[0].max(f.ry[1]), f.rx[1].max(f.rx[2]), f.ry[2].max(f.ry[3])]
            }
            _ => return None,
        };
        // (The point of a corner's curve at 45 degrees; an ellipse's distance is near, not exact: a pixel and a half clear.)
        let [l, t, r, b] = inset.map(|r| r * CORNER + 1.5 * across);
        Some([self.rect[0] + l, self.rect[1] + t, self.rect[2] - r, self.rect[3] - b])
    }
}

/// Draws the quad's pixels within `cut`, which `on` holds.
pub fn draw(on: &mut Target, q: &Quad, cut: Area, scratch: &mut Scratch) {
    match (&q.place, &q.what) {
        (Place::Flat, Kind::Image { texels, uv, .. }) => flat_image(on, q, texels, uv, cut, &mut scratch.image),
        (Place::Flat, Kind::Glyph { texels, uv, table }) => flat_glyph(on, q, (texels, uv, *table), cut, &mut scratch.glyph),
        (Place::Flat, _) => flat_shape(on, q, cut),
        _ => turned(on, q, cut, &mut scratch.glyph),
    }
}

/// A row's pixels a rounded clip leaves whole (all of them without one).
fn unclipped(round: &Option<Round>, y: i32, x0: i32, x1: i32) -> (i32, i32) {
    round.as_ref().map_or((x0, x1), |r| r.whole(y, x0, x1))
}

fn flat_shape(on: &mut Target, q: &Quad, [x0, y0, x1, y1]: Area) {
    let ((mx, my), h) = (q.middle(), q.half());
    let image = if let Kind::Shape(form) = &q.what { form.image.as_ref() } else { None };
    for y in y0..y1 {
        let Some(row) = on.row(y, x0, x1) else { return };
        let py = y as f32 + 0.5 - my;
        let (mut from, mut to) = (x0, x1);
        if let Kind::Rect { top, bottom } = &q.what {
            // (Past the curves there is nothing to look at.)
            let Some(reach) = round_reach(py, h, if py > 0.0 { *bottom } else { *top }, 0.5) else { continue };
            (from, to) = between(mx - reach, mx + reach, x0, x1);
        }
        let (run, full) = match q.run(py, h) {
            Run::None => ((from, from), false),
            Run::Full(a, b) => (between(mx + a, mx + b, from, to), true),
            Run::Bare(a, b) => (between(mx + a, mx + b, from, to), false),
        };
        let (mut a, mut b) = run;
        if full {
            let (c, d) = unclipped(&q.round, y, from, to);
            (a, b) = (a.max(c), b.min(d));
        }
        if b <= a {
            (a, b) = (from, from);
        }
        if full && let Some(run) = row.get_mut((a - x0) as usize..(b - x0) as usize) {
            q.ink.fill(run);
        }
        for x in (from..a).chain(b..to) {
            let Some(under) = row.get_mut((x - x0) as usize) else { continue };
            let p = (x as f32 + 0.5 - mx, py);
            let mut a = q.covers(p, h, 1.0);
            if a <= 0.0 {
                continue;
            }
            if let Some(round) = &q.round {
                a *= round.coverage(x as f32 + 0.5, y as f32 + 0.5);
            }
            *under = match image {
                None => blended(*under, q.ink.solid, share(q.ink.alpha * a)),
                Some((texels, map)) => textured(*under, &q.ink, sample(texels, p.0 * map[0] + map[2], p.1 * map[1] + map[3]), a),
            };
        }
    }
}

/// A texel (straight, 0 to 255) times the ink, at a coverage, over a pixel.
#[inline(always)]
fn textured(under: u32, ink: &Ink, texel: [f32; 4], a: f32) -> u32 {
    let a = texel[3] / 255.0 * ink.alpha * a;
    if a <= 0.001 {
        return under;
    }
    let c = |i: usize| texel[i] * ink.color[i] / 255.0;
    laid(under, [c(0), c(1), c(2), 255.0], [a; 4])
}

/// One of a texture's pixels: blue, green, red, alpha.
#[inline(always)]
fn texel(t: &Texels, x: usize, y: usize) -> [u8; 4] {
    match t.px.get((y * t.w + x) * 4..) {
        Some([r, g, b, a, ..]) => [*b, *g, *r, *a],
        _ => [0; 4],
    }
}

/// A coordinate as the two texels it lies between and how far from the first to the second, clamped at the edges.
fn between_texels(at: f32, count: usize) -> (usize, usize, f32) {
    let base = at.floor();
    let most = (count - 1) as f32;
    (base.clamp(0.0, most) as usize, (base + 1.0).clamp(0.0, most) as usize, at - base)
}

/// A picture's colour at `u`, `v`, bilinear, clamped at its edges: blue, green, red, alpha, 0 to 255.
fn sample(t: &Texels, u: f32, v: f32) -> [f32; 4] {
    if t.kind != TexelKind::Rgba {
        return [0.0; 4];
    }
    let (x0, x1, tx) = between_texels(u * t.w as f32 - 0.5, t.w);
    let (y0, y1, ty) = between_texels(v * t.h as f32 - 0.5, t.h);
    let (a, b, c, d) = (texel(t, x0, y0), texel(t, x1, y0), texel(t, x0, y1), texel(t, x1, y1));
    std::array::from_fn(|i| {
        let mix = |p: u8, q: u8, t: f32| f32::from(p) + (f32::from(q) - f32::from(p)) * t;
        let (top, bottom) = (mix(a[i], b[i], tx), mix(c[i], d[i], tx));
        top + (bottom - top) * ty
    })
}

// ---- Images on the pixel grid. ----

/// Where a pixel of the row reads: two texels and how far from the first to the second, of 256.
#[derive(Clone, Copy, Default)]
struct Column {
    a: u32,
    b: u32,
    t: u32,
}

/// An image's columns, and the two texture rows read last, each drawn out across them (0 to 255 times 256).
#[derive(Default)]
pub struct ImageLines {
    columns: Vec<Column>,
    lines: [Vec<[u16; 4]>; 2],
    held: [Option<u32>; 2],
}

/// A coordinate in texels as a GPU's sampler takes it: a weight of eight bits.
fn split(at: f64, count: usize) -> Column {
    let base = at.floor();
    let t = ((at - base) * 256.0).round();
    let (base, t) = if t >= 256.0 { (base + 1.0, 0.0) } else { (base, t) };
    let most = (count - 1) as f64;
    let a = base.clamp(0.0, most) as u32;
    Column { a, b: if t > 0.0 { (base + 1.0).clamp(0.0, most) as u32 } else { a }, t: t as u32 }
}

impl ImageLines {
    fn draw_out(&mut self, slot: usize, texels: &Texels, row: u32) {
        if self.held[slot] == Some(row) {
            return;
        }
        self.held[slot] = Some(row);
        let line = &mut self.lines[slot];
        line.clear();
        line.extend(self.columns.iter().map(|c| {
            let (a, b) = (texel(texels, c.a as usize, row as usize), texel(texels, c.b as usize, row as usize));
            std::array::from_fn(|i| u16::from(a[i]) * (256 - c.t) as u16 + u16::from(b[i]) * c.t as u16)
        }));
    }
}

/// A run of an image's row laid, `texels` its colours (straight, opaque pixels) and alphas, all of eight bits.
fn lay_texels(row: &mut [u32], ink: &Ink, opaque: bool, texels: impl Iterator<Item = (u32, u8)>) {
    let pairs = row.iter_mut().zip(texels);
    if ink.rgba == u32::MAX && opaque {
        pairs.for_each(|(under, (color, _))| *under = color);
    } else if ink.rgba == u32::MAX {
        pairs.for_each(|(under, (color, a))| *under = mixed(*under, color, u32::from(a)));
    } else if ink.rgba >> 8 == 0x00FF_FFFF {
        pairs.for_each(|(under, (color, a))| *under = blended(*under, color, share(f32::from(a) / 255.0 * ink.alpha)));
    } else {
        pairs.for_each(|(under, (color, a))| {
            let [b, g, r, _] = channels(color);
            *under = textured(*under, ink, [b, g, r, f32::from(a)], 1.0);
        });
    }
}

fn flat_image(on: &mut Target, q: &Quad, texels: &Texels, uv: &[f32; 4], [x0, y0, x1, y1]: Area, lines: &mut ImageLines) {
    if texels.kind != TexelKind::Rgba {
        return;
    }
    let [left, top, right, bottom] = q.rect.map(f64::from);
    let [u, v, uw, vh] = uv.map(f64::from);
    let (w, h) = (texels.w as f64, texels.h as f64);
    let (across, down) = (uw * w / (right - left), vh * h / (bottom - top));
    let column = |x: f64| u * w + (x + 0.5 - left) * across - 0.5;
    // Texel for pixel across: known from the whole image, not from the part being drawn.
    let (first, last) = ((left - 0.5).ceil(), (right - 0.5).ceil());
    let start = column(first);
    let own_size = (across - 1.0).abs() * (right - left) < 1.0 / 512.0
        && (start - start.round()).abs() < 1.0 / 512.0
        && start.round() >= 0.0
        && start.round() + (last - first) <= w;
    lines.held = [None; 2];
    lines.columns.clear();
    lines.columns.extend((x0..x1).map(|x| {
        let x = f64::from(x);
        split(if own_size { start.round() + x - first } else { column(x) }, texels.w)
    }));
    let offset = lines.columns.first().map_or(0, |c| c.a as usize);
    let ink = &q.ink;
    for y in y0..y1 {
        let Some(row) = on.row(y, x0, x1) else { return };
        let at = split(v * h + (f64::from(y) + 0.5 - top) * down - 0.5, texels.h);
        let straight = own_size && at.t == 0;
        if !straight {
            if lines.held[0] != Some(at.a) && lines.held[1] == Some(at.a) {
                lines.lines.swap(0, 1);
                lines.held.swap(0, 1);
            }
            lines.draw_out(0, texels, at.a);
            lines.draw_out(1, texels, at.b);
        }
        let [above, below] = &lines.lines;
        // The pixels a rounded clip leaves whole, and those either side of them.
        let (a, b) = unclipped(&q.round, y, x0, x1);
        for (from, to, whole) in [(x0, a, false), (a, b, true), (b, x1, false)] {
            let run = (from - x0) as usize..(to - x0) as usize;
            let Some(row) = row.get_mut(run.clone()).filter(|r| !r.is_empty()) else { continue };
            let clip = |k: usize| match &q.round {
                Some(r) if !whole => r.coverage((from + k as i32) as f32 + 0.5, y as f32 + 0.5),
                _ => 1.0,
            };
            if straight {
                let from = (at.a as usize * texels.w + offset + run.start) * 4;
                let Some(source) = texels.px.get(from..from + row.len() * 4) else { return };
                let source = source.as_chunks::<4>().0.iter();
                let source = source.map(|p| (0xFF00_0000 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]), p[3]));
                if whole {
                    lay_texels(row, ink, texels.opaque, source);
                } else {
                    for (k, (under, (color, a))) in row.iter_mut().zip(source).enumerate() {
                        let [b, g, r, _] = channels(color);
                        *under = textured(*under, ink, [b, g, r, f32::from(a)], clip(k));
                    }
                }
                continue;
            }
            let (Some(above), Some(below)) = (above.get(run.clone()), below.get(run)) else { return };
            let texel = |a: &[u16; 4], b: &[u16; 4]| -> [u32; 4] {
                std::array::from_fn(|i| u32::from(a[i]) * (256 - at.t) + u32::from(b[i]) * at.t)
            };
            let pairs = row.iter_mut().zip(above.iter().zip(below));
            if whole && texels.opaque && ink.rgba == u32::MAX {
                for (under, (a, b)) in pairs {
                    let [b, g, r, _] = texel(a, b).map(|c| (c + 32768) >> 16);
                    *under = 0xFF00_0000 | r << 16 | g << 8 | b;
                }
            } else {
                for (k, (under, (a, b))) in pairs.enumerate() {
                    let t = texel(a, b);
                    if t[3] != 0 {
                        *under = textured(*under, ink, t.map(|c| c as f32 / 65536.0), clip(k));
                    }
                }
            }
        }
    }
}

// ---- Glyphs. ----

/// For each coverage, the share of the text's colour it lays (`blended`'s), for the text drawn last.
pub struct GlyphShares {
    of: Option<(u32, u32, TexelKind)>,
    /// One for grey coverages; red's, green's and blue's otherwise.
    shares: [[u32; 256]; 3],
}

impl Default for GlyphShares {
    fn default() -> Self {
        GlyphShares { of: None, shares: [[0; 256]; 3] }
    }
}

impl GlyphShares {
    fn of(&mut self, ink: &Ink, table: u32, kind: TexelKind) -> &[[u32; 256]; 3] {
        if self.of == Some((ink.rgba, table, kind)) {
            return &self.shares;
        }
        self.of = Some((ink.rgba, table, kind));
        // Smoothed text's coverage is taken to the picture's eight bits, as Edge's blender takes it.
        let level = |coverage: f32| {
            let k = (coverage * ink.alpha * 255.0).round_ties_even() / 255.0;
            if k <= 0.001 { 0 } else { share(k) }
        };
        match kind {
            TexelKind::Gray => {
                let table = tables::of_text(table);
                self.shares[0] = std::array::from_fn(|c| level(f32::from(table[c]) / 255.0));
            }
            TexelKind::Lcd => {
                for (channel, shares) in self.shares.iter_mut().enumerate() {
                    let table = tables::of_channel((ink.rgba >> (24 - 8 * channel)) & 0xFF);
                    // (Skia keeps such coverages in five, six and five bits.)
                    let (bits, most) = if channel == 1 { (2, 63.0) } else { (3, 31.0) };
                    *shares = std::array::from_fn(|c| level(f32::from(table[c] >> bits) / most));
                }
            }
            TexelKind::Plain | TexelKind::Rgba => {
                self.shares[0] = std::array::from_fn(|c| {
                    let a = c as f32 / 255.0 * ink.alpha;
                    if a <= 0.001 { 0 } else { share(a) }
                });
            }
        }
        &self.shares
    }
}

/// The colour laid over a pixel by a share of its own for red, green and blue; its alpha grows by the largest.
#[inline(always)]
fn blended_apart(under: u32, color: u32, [r, g, b]: [u32; 3]) -> u32 {
    let ch = |shift: u32, k: u32| (((color >> shift) & 0xFF) * k + ((under >> shift) & 0xFF) * (ONE - k) + 32768) >> 16 << shift;
    ch(0, b) | ch(8, g) | ch(16, r) | ch(24, r.max(g).max(b))
}

/// How many bytes a texture's coverage takes and where it is in them.
fn coverage_bytes(kind: TexelKind) -> (usize, usize) {
    match kind {
        TexelKind::Gray | TexelKind::Plain => (1, 0),
        TexelKind::Lcd => (3, 0),
        // (A picture drawn as a glyph: its alpha.)
        TexelKind::Rgba => (4, 3),
    }
}

/// A share under a clip.
#[inline(always)]
fn less(k: u32, clip: f32) -> u32 {
    if clip >= 1.0 { k } else { (k as f32 * clip + 0.5) as u32 }
}

fn flat_glyph(
    on: &mut Target,
    q: &Quad,
    (texels, uv, table): (&Texels, &[f32; 4], u32),
    [x0, y0, x1, y1]: Area,
    shares: &mut GlyphShares,
) {
    let shares = shares.of(&q.ink, table, texels.kind);
    let (each, at) = coverage_bytes(texels.kind);
    let [left, top, right, bottom] = q.rect;
    let (w, h) = (texels.w as f32, texels.h as f32);
    // The texel a pixel shows is the one its middle falls in. A glyph drawn at its own size: one after another, counted from
    // the quad's first pixel.
    let step = uv[2] * w / (right - left);
    let first = (left - 0.5).ceil();
    let own_size = (step - 1.0).abs() * (right - left) < 0.25;
    let start = (uv[0] * w + (first + 0.5 - left) * step).floor();
    let column = |x: i32| {
        if own_size { start + (x as f32 - first) } else { (uv[0] * w + (x as f32 + 0.5 - left) * step).floor() }
    };
    // The pixels that have one.
    let (mut from, mut to) = (x0, x1);
    while from < to && !(column(from) >= 0.0 && column(from) < w) {
        from += 1;
    }
    while to > from && !(column(to - 1) >= 0.0 && column(to - 1) < w) {
        to -= 1;
    }
    if from >= to {
        return;
    }
    let offset = column(from) as usize;
    for y in y0..y1 {
        let down = ((uv[1] + (y as f32 + 0.5 - top) / (bottom - top) * uv[3]) * h).floor();
        if !(down >= 0.0 && down < h) {
            continue;
        }
        let line = down as usize * texels.w;
        let Some(source) = texels.px.get(line * each..(line + texels.w) * each) else { continue };
        let Some(row) = on.row(y, from, to) else { return };
        let whole = unclipped(&q.round, y, from, to);
        let clipped = whole != (from, to);
        if own_size && !clipped && each == 1 {
            for (under, &c) in row.iter_mut().zip(source.get(offset..).unwrap_or_default()) {
                let k = shares[0][usize::from(c)];
                if k != 0 {
                    *under = if k == ONE { q.ink.solid } else { blended(*under, q.ink.solid, k) };
                }
            }
            continue;
        }
        for (x, under) in (from..to).zip(row) {
            let i = column(x) as usize * each + at;
            let clip = match &q.round {
                Some(r) if x < whole.0 || x >= whole.1 => r.coverage(x as f32 + 0.5, y as f32 + 0.5),
                _ => 1.0,
            };
            if texels.kind == TexelKind::Lcd {
                let Some([r, g, b]) = source.get(i..i + 3) else { continue };
                let k = [shares[0][usize::from(*r)], shares[1][usize::from(*g)], shares[2][usize::from(*b)]];
                *under = blended_apart(*under, q.ink.solid, k.map(|k| less(k, clip)));
            } else if let Some(&c) = source.get(i) {
                *under = blended(*under, q.ink.solid, less(shares[0][usize::from(c)], clip));
            }
        }
    }
}

/// A coverage at `u`, `v`, bilinear, nothing past the edges; `at` the byte of a texel.
fn sample_coverage(t: &Texels, u: f32, v: f32, at: usize) -> usize {
    let (each, _) = coverage_bytes(t.kind);
    let (fx, fy) = (u * t.w as f32 - 0.5, v * t.h as f32 - 0.5);
    let (x, y) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x, fy - y);
    let of = |x: f32, y: f32| {
        if !(x >= 0.0 && y >= 0.0 && x < t.w as f32 && y < t.h as f32) {
            return 0.0;
        }
        t.px.get((y as usize * t.w + x as usize) * each + at).map_or(0.0, |&c| f32::from(c))
    };
    let above = of(x, y) * (1.0 - tx) + of(x + 1.0, y) * tx;
    let below = of(x, y + 1.0) * (1.0 - tx) + of(x + 1.0, y + 1.0) * tx;
    ((above * (1.0 - ty) + below * ty).round_ties_even() as usize).min(255)
}

// ---- Under a matrix. ----

/// The pixels of a row whose own coordinate `start + slope * x` (x a pixel's middle) may be from `from` to `to`.
fn solve(start: f64, slope: f64, from: f64, to: f64, (x0, x1): (f64, f64)) -> (f64, f64) {
    if slope.abs() < 1e-12 {
        return if start >= from && start <= to { (x0, x1) } else { (x0, x0) };
    }
    let (a, b) = ((from - start) / slope, (to - start) / slope);
    (a.min(b).max(x0), a.max(b).min(x1))
}

/// An image's place at `l` with its edges fading: its coordinates (0 to 1) and how much of it shows. As the renderer's nine
/// quads give it, their corners two triangles each.
fn feathered(l: Point, rect: &[f32; 4], half: Point) -> (f32, f32, f32) {
    // Along an axis: the coordinate, how much shows, and whether it is past the far edge.
    let along = |l: f32, near: f32, far: f32, half: f32| {
        let size = far - near;
        if l < near + half {
            let f = (l - near + half) / (2.0 * half);
            (f * half / size, f, false)
        } else if l >= far - half {
            let f = (l - far + half) / (2.0 * half);
            (1.0 - (1.0 - f) * half / size, 1.0 - f, true)
        } else {
            ((l - near) / size, 1.0, false)
        }
    };
    let (u, a, right) = along(l.0, rect[0], rect[2], half.0);
    let (v, b, below) = along(l.1, rect[1], rect[3], half.1);
    let shown = if a < 1.0 && b < 1.0 && right != below { a + b - 1.0 } else { a.min(b) };
    (u, v, shown.clamp(0.0, 1.0))
}

/// What a quad under a matrix lays on a pixel, `l` the point of its own space there.
fn turned_pixel(under: u32, q: &Quad, l: Point, across: f32, clip: f32, shares: &[[u32; 256]; 3]) -> u32 {
    let p = |m: Point| (l.0 - m.0, l.1 - m.1);
    let [left, top, right, bottom] = q.rect;
    let place = |uv: &[f32; 4]| (uv[0] + (l.0 - left) / (right - left) * uv[2], uv[1] + (l.1 - top) / (bottom - top) * uv[3]);
    match &q.what {
        Kind::Glyph { texels, uv, .. } => {
            let (u, v) = place(uv);
            let share = |channel: usize, at: usize| less(shares[channel][sample_coverage(texels, u, v, at)], clip);
            if texels.kind == TexelKind::Lcd {
                blended_apart(under, q.ink.solid, [share(0, 0), share(1, 1), share(2, 2)])
            } else {
                blended(under, q.ink.solid, share(0, coverage_bytes(texels.kind).1))
            }
        }
        Kind::Image { texels, uv, feather } => {
            let ((u, v), shown) = match feather {
                Some(half) => {
                    let (u, v, shown) = feathered(l, &q.rect, *half);
                    ((uv[0] + u * uv[2], uv[1] + v * uv[3]), shown)
                }
                None => (place(uv), 1.0),
            };
            textured(under, &q.ink, sample(texels, u, v), shown * clip)
        }
        what => {
            let p = p(q.middle());
            let a = q.covers(p, q.half(), across) * clip;
            if a <= 0.0 {
                return under;
            }
            match what {
                Kind::Shape(form) if let Some((texels, map)) = &form.image => {
                    textured(under, &q.ink, sample(texels, p.0 * map[0] + map[2], p.1 * map[1] + map[3]), a)
                }
                _ => blended(under, q.ink.solid, share(q.ink.alpha * a)),
            }
        }
    }
}

fn turned(on: &mut Target, q: &Quad, [x0, y0, x1, y1]: Area, shares: &mut GlyphShares) {
    let shares = match &q.what {
        Kind::Glyph { texels, table, .. } => shares.of(&q.ink, *table, texels.kind),
        _ => &shares.shares,
    };
    let [left, top, right, bottom] = q.drawn;
    let within = |l: Point| l.0 >= left && l.0 < right && l.1 >= top && l.1 < bottom;
    let core = match &q.place {
        Place::Turned { across, .. } if q.round.is_none() => q.core(*across),
        _ => None,
    };
    for y in y0..y1 {
        let Some(row) = on.row(y, x0, x1) else { return };
        let sy = y as f32 + 0.5;
        let clip = |x: f32| q.round.as_ref().map_or(1.0, |r| r.coverage(x, sy));
        match &q.place {
            Place::Flat => return,
            Place::Turned { inverse: i, at, across } => {
                // Its row crosses the quad, and the part wholly covered, along a run each.
                let start = |a: f32, b: f32| -f64::from(a) * f64::from(at.0) + f64::from(b) * (f64::from(sy) - f64::from(at.1));
                let (ax, ay) = (start(i[0], i[2]), start(i[1], i[3]));
                // (Along the whole row: what is worked out for a pixel must not depend on the part being drawn.)
                let all = (-1e7, 1e7);
                let crossing = |[l, t, r, b]: [f32; 4]| {
                    let (a, b) =
                        (solve(ax, i[0].into(), l.into(), r.into(), all), solve(ay, i[1].into(), t.into(), b.into(), all));
                    (a.0.max(b.0), a.1.min(b.1))
                };
                let (from, to) = crossing(q.drawn);
                if !(from <= to) {
                    continue;
                }
                let (from, to) = (((from - 1.0).floor() as i32).clamp(x0, x1), ((to + 1.0).ceil() as i32).clamp(x0, x1));
                let (mut full0, mut full1) = (from, from);
                if let Some((a, b)) = core.filter(|c| c[0] < c[2] && c[1] < c[3]).map(crossing).filter(|(a, b)| a < b) {
                    (full0, full1) = (((a - 0.5).ceil() as i32).clamp(from, to), ((b - 0.5).floor() as i32).clamp(from, to));
                    if full1 <= full0 {
                        (full0, full1) = (from, from);
                    }
                }
                if let Some(run) = row.get_mut((full0 - x0) as usize..(full1 - x0) as usize) {
                    q.ink.fill(run);
                }
                for x in (from..full0).chain(full1..to) {
                    let sx = x as f32 + 0.5;
                    let (dx, dy) = (sx - at.0, sy - at.1);
                    let l = (i[0] * dx + i[2] * dy, i[1] * dx + i[3] * dy);
                    if within(l)
                        && let Some(under) = row.get_mut((x - x0) as usize)
                    {
                        *under = turned_pixel(*under, q, l, *across, clip(sx), shares);
                    }
                }
            }
            Place::Tilted(back) => {
                for (x, under) in (x0..x1).zip(row) {
                    let sx = x as f32 + 0.5;
                    if let Some((l, across)) = seen_at(back, sx, sy).filter(|(l, _)| within(*l)) {
                        *under = turned_pixel(*under, q, l, across, clip(sx), shares);
                    }
                }
            }
        }
    }
}

/// The point of a plane drawn at the middle of a pixel, and how many of its own pixels go by there to one of the screen's;
/// none behind the eye, nor nearer to it than what is drawn.
fn seen_at(back: &Tilt, sx: f32, sy: f32) -> Option<(Point, f32)> {
    let at = |row: &[f64; 3]| row[0] * f64::from(sx) + row[1] * f64::from(sy) + row[2];
    let [x, y, w] = back;
    let near = at(w);
    if !(near > 0.0 && near < 1.0 / NEAREST) {
        return None;
    }
    let (lx, ly) = (at(x) / near, at(y) / near);
    // (The shader's: how its x changes from a pixel to the next, across and down.)
    let across = ((x[0] - lx * w[0]) / near).hypot((x[1] - lx * w[1]) / near);
    Some(((lx as f32, ly as f32), (across as f32).max(1e-6)))
}

/// Takes from a picture what a shape does not cover (all four channels times its coverage).
pub fn keep_within(on: &mut Target, q: &Quad) {
    let [x0, y0, x1, y1] = on.rect;
    let ((mx, my), h) = (q.middle(), q.half());
    for y in y0..y1 {
        let Some(row) = on.row(y, x0, x1) else { return };
        let sy = y as f32 + 0.5;
        let full = match (&q.place, q.run(sy - my, h)) {
            (Place::Flat, Run::Full(a, b)) => between(mx + a, mx + b, x0, x1),
            _ => (x0, x0),
        };
        for (x, pixel) in (x0..x1).zip(row) {
            if *pixel == 0 || (x >= full.0 && x < full.1) {
                continue;
            }
            let sx = x as f32 + 0.5;
            let at = match &q.place {
                Place::Flat => Some(((sx, sy), 1.0)),
                Place::Turned { inverse: i, at, across } => {
                    let (dx, dy) = (sx - at.0, sy - at.1);
                    Some(((i[0] * dx + i[2] * dy, i[1] * dx + i[3] * dy), *across))
                }
                Place::Tilted(back) => seen_at(back, sx, sy),
            };
            let a = at.map_or(0.0, |(l, across)| q.covers((l.0 - mx, l.1 - my), h, across));
            *pixel = if a >= 1.0 { *pixel } else { packed(channels(*pixel).map(|c| c * a)) };
        }
    }
}

/// How much of a pixel a rectangle, a ring or a shape covers under its clip, by its distance alone: what the runs are
/// checked against.
#[cfg(test)]
pub fn plainly(q: &Quad, x: i32, y: i32) -> f32 {
    let (sx, sy) = (x as f32 + 0.5, y as f32 + 0.5);
    let at = match &q.place {
        Place::Flat => Some(((sx, sy), 1.0)),
        Place::Turned { inverse: i, at, across } => {
            let (dx, dy) = (sx - at.0, sy - at.1);
            Some(((i[0] * dx + i[2] * dy, i[1] * dx + i[3] * dy), *across))
        }
        Place::Tilted(back) => seen_at(back, sx, sy),
    };
    let [left, top, right, bottom] = q.drawn;
    let Some((l, across)) = at.filter(|(l, _)| l.0 >= left && l.0 < right && l.1 >= top && l.1 < bottom) else { return 0.0 };
    let m = q.middle();
    q.covers((l.0 - m.0, l.1 - m.1), q.half(), across) * q.round.as_ref().map_or(1.0, |r| r.coverage(sx, sy))
}
