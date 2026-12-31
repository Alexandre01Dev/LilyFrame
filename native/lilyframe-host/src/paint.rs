//! What the host draws beside the core's display list, with rectangles only: borders the core's one colour cannot draw
//! (per-side colours, dashed, dotted, double, groove, ridge, inset, outset: the C# host's LilyBorderPainter, as Chromium
//! draws them), and where an image is drawn in its box (CSS Backgrounds 3's size, position and repeat: LilyImagePainter).

use crate::draw::{DrawList, Rect, round};
use crate::page::{BorderLine, BorderSide, BorderSides};
use crate::style::Style;
use lilyframe_compiler::values::words;

/// The most dashes or dots one side draws (security audit E1 of the hosts at ABI 41/43, 2026-11-25: a dotted outline
/// offset by 1e6 px drew 4 million rectangles a frame, a dotted border on a box 1e9 px tall would draw 500 million).
/// Clipped to the view, a side draws a window's length of them; only a transformed one (drawn whole) can reach this:
/// its pattern is then widened so that this many cover what is drawn.
pub const MAX_DASHES_PER_SIDE: i64 = 8192;

/// The dashes and dots a frame draws in all (security audit N2 of the hosts at ABI 41/43: each side within its cap, 1,000
/// far outlines under a rotation still drew 32.8 million, 4,800 outlines 1e-30 px wide 157 million): past them, a side
/// is drawn as one solid band where it shows. What is left is the frame's `DrawList::dash_budget`.
pub const DASHES_PER_FRAME: u32 = 1 << 18;

/// The most columns (or rows) a pixel wide one side is drawn in where it is cut on its corners' diagonals: more than any
/// window has, so one drawn whole (inside a transformation) is alone in reaching it; its columns are then wider. (A table
/// of `border=2147483647` asked for as many rectangles, twice: the memory of the machine.)
const MOST_COLUMNS: i64 = 8192;

/// The columns a pixel wide to draw of a side `thickness` wide whose outer edge is at `edge`, inwards forward or back: those
/// that reach `seen` (from, to), each `step` pixels wide.
fn seen_columns(edge: f32, thickness: f32, forward: bool, seen: Option<(f32, f32)>) -> (std::ops::Range<i64>, usize) {
    let count = thickness.ceil() as i64;
    let (mut first, mut last) = (0, count);
    if let Some((from, to)) = seen {
        let (near, far) = if forward { (from - edge, to - edge) } else { (edge - to, edge - from) };
        (first, last) = ((near.floor() as i64 - 1).clamp(0, count), (far.ceil() as i64 + 1).clamp(0, count));
    }
    let drawn = (last - first).max(0);
    (first..first + drawn, (drawn as u64).div_ceil(MOST_COLUMNS as u64).max(1) as usize)
}

/// A border's side cut aslant at its ends, in the screen's pixels: a triangle made of borders is one, or a corner where two
/// colours meet. Its coverage is a picture (`CutSide::pixels`): drawn in strips a pixel of the page thick, their ends on whole
/// pixels, its edge was a stair, of two pixels a step on a dense screen, and each strip had edges of its own once turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CutSide {
    /// 0 top, 1 right, 2 bottom, 3 left.
    pub side: usize,
    /// Along the box's edge, and inwards.
    pub long: u32,
    pub thick: u32,
    /// How much shorter its inner edge is, at its left or top end and at the other.
    pub cut: [u32; 2],
}

impl CutSide {
    /// The largest side of a picture, and the most pixels one has.
    const LARGEST: u32 = 2048;
    const MOST_PIXELS: u64 = 1 << 20;

    fn fits(&self) -> bool {
        self.long.max(self.thick) <= Self::LARGEST && u64::from(self.long) * u64::from(self.thick) <= Self::MOST_PIXELS
    }

    pub fn key(&self) -> String {
        format!("border-side:{}:{}x{}:{}:{}", self.side, self.long, self.thick, self.cut[0], self.cut[1])
    }

    /// Its picture's width and height.
    pub fn size(&self) -> (u32, u32) {
        if self.side.is_multiple_of(2) { (self.long, self.thick) } else { (self.thick, self.long) }
    }

    /// Its picture: white, as opaque as each pixel is covered.
    pub fn pixels(&self) -> Vec<u8> {
        /// The lines a pixel is measured along, each exactly.
        const LINES: usize = 16;
        let (long, thick, (wide, high)) = (self.long as usize, self.thick as usize, self.size());
        let mut rgba = [255, 255, 255, 0].repeat(wide as usize * high as usize);
        for inwards in 0..thick {
            let ends: [(f32, f32); LINES] = std::array::from_fn(|line| {
                let depth = (inwards as f32 + (line as f32 + 0.5) / LINES as f32) / thick as f32;
                (self.cut[0] as f32 * depth, long as f32 - self.cut[1] as f32 * depth)
            });
            for along in 0..long {
                let covered: f32 = ends.iter().map(|&(from, to)| (to.min(along as f32 + 1.0) - from.max(along as f32)).max(0.0)).sum();
                let (x, y) = match self.side {
                    0 => (along, inwards),
                    1 => (thick - 1 - inwards, along),
                    2 => (along, thick - 1 - inwards),
                    _ => (inwards, along),
                };
                rgba[(y * wide as usize + x) * 4 + 3] = (covered * 255.0 / LINES as f32).round() as u8;
            }
        }
        rgba
    }
}

/// The side `side` of a border, in the band `band`, its ends cut on the diagonals to bands `cut` wide: a rectangle and its two
/// corners' pictures, or inside a transformation one picture of it all, without a seam. `picture` gives a texture (0: none).
/// Whether it was drawn: not one of a hair, nor one larger than a picture.
fn cut_side(list: &mut DrawList, side: usize, band: Rect, cut: [f32; 2], color: u32, picture: &mut dyn FnMut(CutSide) -> u32) -> bool {
    if color & 0xFF == 0 {
        return true;
    }
    let scale = list.pixel_scale;
    let whole = list.has_matrix();
    let level = side.is_multiple_of(2);
    // On whole pixels, but inside a transformation, which has its own.
    let at = |v: f32| if whole { v * scale } else { round(v * scale) };
    let (x0, y0, x1, y1) = (at(band.x), at(band.y), at(band.right()), at(band.bottom()));
    let (long, thick) = if level { (x1 - x0, y1 - y0) } else { (y1 - y0, x1 - x0) };
    let (long_px, thick_px, before) = (round(long), round(thick), round(cut[0] * scale));
    // (The two ends of a triangle meet on one pixel, however each is rounded.)
    let after = round(cut[1] * scale).min(long_px - before);
    if !(thick_px >= 2.0 && before.max(after) >= 2.0 && after >= 0.0 && long_px <= u32::MAX as f32 && thick_px <= u32::MAX as f32) {
        return false;
    }
    // A part of it, from so far along to so far, in pixels.
    let part = |from: f32, to: f32| {
        let (from, to) = (from / long_px * long, to / long_px * long);
        let r = if level { [x0 + from, y0, x0 + to, y1] } else { [x0, y0 + from, x1, y0 + to] }.map(|v| v / scale);
        Rect::new(r[0], r[1], r[2] - r[0], r[3] - r[1])
    };
    let piece = |from: f32, to: f32, cut: [f32; 2]| CutSide { side, long: (to - from) as u32, thick: thick_px as u32, cut: cut.map(|c| c as u32) };
    let pieces: Vec<(f32, f32, CutSide)> = if whole {
        vec![(0.0, long_px, piece(0.0, long_px, [before, after]))]
    } else {
        let ends = [(0.0, before, [before, 0.0]), (long_px - after, long_px, [0.0, after])];
        ends.into_iter().filter(|(from, to, _)| to > from).map(|(from, to, cut)| (from, to, piece(from, to, cut))).collect()
    };
    if !pieces.iter().all(|(.., side)| side.fits()) {
        return false;
    }
    let textures: Vec<u32> = pieces.iter().map(|&(.., side)| picture(side)).collect();
    if textures.contains(&0) {
        return false;
    }
    for ((from, to, _), texture) in pieces.iter().zip(textures) {
        list.image(texture, part(*from, *to), Rect::new(0.0, 0.0, 1.0, 1.0), color);
    }
    if !whole && long_px - after > before {
        list.rect(part(before, long_px - after), color, 0.0, None);
    }
    true
}

/// A border of `sides` on the border box `rect`, widths top, right, bottom, left; sides meet on the corners' diagonals.
/// Dashes and dots, and the rows of a corner's diagonal, are drawn where they reach `view` (the window and its margin, in the list's coordinates), all of
/// them when it is None (inside a transformation), at most [`MAX_DASHES_PER_SIDE`] a side.
pub fn border_sides(list: &mut DrawList, rect: Rect, widths: [f32; 4], sides: &BorderSides, view: Option<Rect>) {
    border_sides_cut(list, rect, widths, sides, view, &mut |_| 0);
}

/// `border_sides`, its sides cut aslant drawn with the textures of their pictures that `picture` gives (`CutSide`; 0: none).
pub fn border_sides_cut(list: &mut DrawList, rect: Rect, widths: [f32; 4], sides: &BorderSides, view: Option<Rect>, picture: &mut dyn FnMut(CutSide) -> u32) {
    let mut outer = [0f32; 4];
    let mut inner_from = [0f32; 4];
    let mut outer_color = [0u32; 4];
    let mut inner_color = [0u32; 4];
    let mut banded = [false; 4];
    for i in 0..4 {
        let side: BorderSide = sides[i];
        let w = widths[i];
        banded[i] = w > 0.0 && !matches!(side.line, BorderLine::Dashed | BorderLine::Dotted);
        (outer[i], inner_from[i], outer_color[i], inner_color[i]) = match side.line {
            BorderLine::TwoTone => (round(w / 2.0), round(w / 2.0), side.rgba, side.inner_rgba),
            BorderLine::Double if w >= 3.0 => (round(w / 3.0), w - round(w / 3.0), side.rgba, side.rgba),
            _ => (w, w, side.rgba, side.rgba),
        };
    }
    let outer_widths = [0, 1, 2, 3].map(|i| if banded[i] { outer[i] } else { 0.0 });
    ring_cut(list, rect, outer_widths, outer_color, view, picture);
    let inner = [0, 1, 2, 3].map(|i| if banded[i] { widths[i] - inner_from[i] } else { 0.0 });
    if inner.iter().any(|&w| w > 0.0) {
        let b = |i: usize| if banded[i] { inner_from[i] } else { 0.0 };
        let inside = Rect::new(rect.x + b(3), rect.y + b(0), rect.w - b(3) - b(1), rect.h - b(0) - b(2));
        ring_cut(list, inside, inner, inner_color, view, picture);
    }
    for i in 0..4 {
        if widths[i] <= 0.0 || !matches!(sides[i].line, BorderLine::Dashed | BorderLine::Dotted) {
            continue;
        }
        let w = widths[i];
        let band = match i {
            0 => Rect::new(rect.x, rect.y, rect.w, w),
            1 => Rect::new(rect.x + rect.w - w, rect.y, w, rect.h),
            2 => Rect::new(rect.x, rect.y + rect.h - w, rect.w, w),
            _ => Rect::new(rect.x, rect.y, w, rect.h),
        };
        dashes(list, band, i == 0 || i == 2, w, sides[i].line == BorderLine::Dotted, sides[i].rgba, view);
    }
}

/// Four bands (top, right, bottom, left widths and colours), square cornered: left and right whole, the top and
/// bottom rows cut on the corners' diagonals. A left or right band beside a top or bottom one it does not hide (of
/// another colour, not opaque: a transparent one, as in a triangle drawn with borders) is cut on the diagonal too, as
/// Chromium cuts every side.
/// Those of its rows that reach `view` are drawn (all with None, as `border_sides`).
pub fn ring(list: &mut DrawList, rect: Rect, w: [f32; 4], colors: [u32; 4], view: Option<Rect>) {
    ring_cut(list, rect, w, colors, view, &mut |_| 0);
}

fn ring_cut(list: &mut DrawList, rect: Rect, w: [f32; 4], colors: [u32; 4], view: Option<Rect>, picture: &mut dyn FnMut(CutSide) -> u32) {
    let (right, bottom) = (rect.x + rect.w, rect.y + rect.h);
    let seen_through = |side: usize, beside: usize| {
        if colors[beside] != colors[side] && colors[beside] & 0xFF != 0xFF { w[beside] } else { 0.0 }
    };
    let (across, down) = (view.map(|v| (v.x, v.right())), view.map(|v| (v.y, v.bottom())));
    let mut smooth = |list: &mut DrawList, side: usize, band: Rect, cut: [f32; 2]| {
        w[side] > 0.0 && cut != [0.0; 2] && cut_side(list, side, band, cut, colors[side], picture)
    };
    let cut = [seen_through(3, 0), seen_through(3, 2)];
    if !smooth(list, 3, Rect::new(rect.x, rect.y, w[3], rect.h), cut) {
        columns(list, rect.y, bottom, rect.x, w[3], cut[0], cut[1], true, colors[3], across);
    }
    let cut = [seen_through(1, 0), seen_through(1, 2)];
    if !smooth(list, 1, Rect::new(right - w[1], rect.y, w[1], rect.h), cut) {
        columns(list, rect.y, bottom, right, w[1], cut[0], cut[1], false, colors[1], across);
    }
    let join = |side: usize, beside: usize| if colors[beside] == colors[side] { 0.0 } else { w[beside] };
    let cut = [join(0, 3), join(0, 1)];
    if !smooth(list, 0, Rect::new(rect.x, rect.y, rect.w, w[0]), cut) {
        rows(list, rect.x, right, rect.y, w[0], cut[0], cut[1], true, colors[0], down);
    }
    let cut = [join(2, 3), join(2, 1)];
    if !smooth(list, 2, Rect::new(rect.x, bottom - w[2], rect.w, w[2]), cut) {
        rows(list, rect.x, right, bottom, w[2], cut[0], cut[1], false, colors[2], down);
    }
}

/// A left (`rightward`: from its outer edge at `edge` inwards) or right band `thickness` wide from `top` to `bottom`:
/// one rectangle, or columns a pixel wide cut on the diagonals to the top and bottom bands `top_width` and
/// `bottom_width` tall (`rows` turned a quarter).
#[allow(clippy::too_many_arguments)]
fn columns(
    list: &mut DrawList,
    top: f32,
    bottom: f32,
    edge: f32,
    thickness: f32,
    top_width: f32,
    bottom_width: f32,
    rightward: bool,
    color: u32,
    seen: Option<(f32, f32)>,
) {
    if thickness <= 0.0 {
        return;
    }
    if top_width <= 0.0 && bottom_width <= 0.0 {
        list.rect(Rect::new(if rightward { edge } else { edge - thickness }, top, thickness, bottom - top), color, 0.0, None);
        return;
    }
    let (columns, step) = seen_columns(edge, thickness, rightward, seen);
    for i in columns.step_by(step) {
        let width = (thickness - i as f32).min(step as f32);
        let t = (i as f32 + 0.5 * step as f32) / thickness;
        let from = top + (top_width * t).floor();
        let to = bottom - (bottom_width * t).floor();
        if to > from {
            let x = if rightward { edge + i as f32 } else { edge - i as f32 - width };
            list.rect(Rect::new(x, from, width, to - from), color, 0.0, None);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn rows(
    list: &mut DrawList,
    left: f32,
    right: f32,
    edge: f32,
    thickness: f32,
    left_width: f32,
    right_width: f32,
    down: bool,
    color: u32,
    seen: Option<(f32, f32)>,
) {
    if thickness <= 0.0 {
        return;
    }
    if left_width <= 0.0 && right_width <= 0.0 {
        list.rect(Rect::new(left, if down { edge } else { edge - thickness }, right - left, thickness), color, 0.0, None);
        return;
    }
    let (rows, step) = seen_columns(edge, thickness, down, seen);
    for i in rows.step_by(step) {
        let height = (thickness - i as f32).min(step as f32);
        let t = (i as f32 + 0.5 * step as f32) / thickness;
        let from = left + (left_width * t).floor();
        let to = right - (right_width * t).floor();
        if to > from {
            let y = if down { edge + i as f32 } else { edge - i as f32 - height };
            list.rect(Rect::new(from, y, to - from, height), color, 0.0, None);
        }
    }
}

/// Chromium's dashes (3 widths long, a gap of 2; 2 and 1 from 3 px) or dots, spread to start and end on a whole one.
/// Those that reach `view` drawn (all with None), each where it is in the whole pattern; at most
/// [`MAX_DASHES_PER_SIDE`], past which the pattern is stretched over the part drawn; past the frame's budget, one solid
/// band. Spaced as if a pixel wide at least, whatever width a bundle gives (as Blink rounds a line width up to a pixel).
fn dashes(list: &mut DrawList, band: Rect, horizontal: bool, width: f32, dotted: bool, color: u32, view: Option<Rect>) {
    if !(width > 0.0 && width.is_finite()) {
        return;
    }
    let length = if horizontal { band.w } else { band.h };
    let unit = width.max(1.0);
    let dash = if dotted { unit } else { unit * if unit >= 3.0 { 2.0 } else { 3.0 } };
    let gap = if dotted { unit } else { unit * if unit >= 3.0 { 1.0 } else { 2.0 } };
    let fewer = ((length + gap) / (dash + gap)).floor() as i32;
    let gap_of = |n: i32| if n > 1 { (length - n as f32 * dash) / (n - 1) as f32 } else { length };
    // (One more, without passing the largest count: a side of no end, a hostile bundle's, has as many as an integer
    // holds, and one more overflowed in a debug build.)
    let more = fewer.saturating_add(1);
    let best = if fewer < 1 {
        length
    } else if (gap_of(fewer) - gap).abs() < (gap_of(more) - gap).abs() || gap_of(more) <= 0.0 {
        gap_of(fewer)
    } else {
        gap_of(more)
    };
    let count = (round((length + best) / (dash + best)) as i32).max(1);
    let step = dash + best;
    // A width out of any float (a hostile bundle's): nothing to space them by.
    if !(dash > 0.0 && step.is_finite()) {
        return;
    }
    // The dashes to draw: from the one that ends in the view to the one that starts in it.
    let (mut first, mut last) = (0i64, count as i64 - 1);
    if let Some(v) = view {
        let (start, across, thick, v_start, v_end, v_across, v_thick) =
            if horizontal { (band.x, band.y, band.h, v.x, v.x + v.w, v.y, v.h) } else { (band.y, band.x, band.w, v.y, v.y + v.h, v.x, v.w) };
        if across + thick < v_across || across > v_across + v_thick {
            return;
        }
        let (start, step) = (start as f64, step as f64);
        first = first.max(((v_start as f64 - start - dash as f64) / step).floor() as i64);
        last = last.min(((v_end as f64 - start) / step).ceil() as i64);
    }
    let n = last - first + 1;
    if n <= 0 {
        return;
    }
    // Past the frame's budget: the part of the side to draw as one band.
    let drawn = n.min(MAX_DASHES_PER_SIDE);
    if drawn > list.dash_budget as i64 {
        let from = (first as f64 * step as f64).max(0.0) as f32;
        let to = ((last as f64 * step as f64 + dash as f64) as f32).min(length);
        if to > from {
            let piece = if horizontal { Rect::new(band.x + from, band.y, to - from, band.h) } else { Rect::new(band.x, band.y + from, band.w, to - from) };
            list.rect(piece, color, 0.0, None);
        }
        return;
    }
    list.dash_budget -= drawn as u32;
    // Too many still (a transformed side, drawn whole): MAX_DASHES_PER_SIDE of them, longer and further apart.
    let widen = (n > MAX_DASHES_PER_SIDE).then(|| n as f64 / MAX_DASHES_PER_SIDE as f64);
    for j in 0..n.min(MAX_DASHES_PER_SIDE) {
        let (at, size) = match widen {
            None => {
                let at = (first + j) as f32 * step;
                (at, dash.min(length - at))
            }
            Some(f) => {
                let at = first as f64 * step as f64 + j as f64 * step as f64 * f;
                (at as f32, (dash as f64 * f).min(length as f64 - at) as f32)
            }
        };
        if size <= 0.0 {
            break;
        }
        let piece =
            if horizontal { Rect::new(band.x + at, band.y, size, band.h) } else { Rect::new(band.x, band.y + at, band.w, size) };
        list.rect(piece, color, if dotted && width >= 3.0 { width / 2.0 } else { 0.0 }, None);
        if !dotted && list.matrix_now() == 0 {
            faint_ends(list, piece, horizontal, color);
        }
    }
}

/// The pixels a dash covers less than half of at its ends, as much as it does (Chromium smooths them): the renderer fills those
/// whose middle is in a rectangle, and leaves these.
fn faint_ends(list: &mut DrawList, dash: Rect, horizontal: bool, color: u32) {
    let scale = lilyframe_truetype::screen_scale() as f32;
    let (from, to) = if horizontal { (dash.x * scale, dash.right() * scale) } else { (dash.y * scale, dash.bottom() * scale) };
    for (pixel, covered) in [(from.floor(), from.ceil() - from), (to.floor(), to - to.floor())] {
        // (Of a hair, or by as many as a colour has steps: nothing.)
        if !(0.02..0.5).contains(&covered) {
            continue;
        }
        let faint = color & !0xFF | round((color & 0xFF) as f32 * covered) as u32;
        let (at, one) = (pixel / scale, 1.0 / scale);
        list.rect(if horizontal { Rect::new(at, dash.y, one, dash.h) } else { Rect::new(dash.x, at, dash.w, one) }, faint, 0.0, None);
    }
}

/// Chromium's shade of an inset, outset, groove or ridge side (the C# host's LilyBorderSides.Shade).
pub fn shade(rgba: u32, light: bool) -> u32 {
    let alpha = rgba & 0xFF;
    let (r, g, b) = ((rgba >> 24) as i32, ((rgba >> 16) & 0xFF) as i32, ((rgba >> 8) & 0xFF) as i32);
    if r == 0 && g == 0 && b == 0 {
        return (if light { 0xA8A8A800 } else { 0x54545400 }) | alpha;
    }
    let far = if light { (255 - r).pow(2) + (255 - g).pow(2) + (255 - b).pow(2) } else { r * r + g * g + b * b };
    if far <= if light { 3 * 20 * 20 } else { 3 * 32 * 32 } {
        return rgba;
    }
    let v = r.max(g).max(b) as f32 / 255.0;
    let multiplier = if light { (v + 0.33).min(1.0) / v } else { ((v - 0.33) / v).max(0.0) };
    let channel = |c: i32| ((multiplier * (c as f32 / 255.0) * 255.99998) as i32).clamp(0, 255) as u32;
    channel(r) << 24 | channel(g) << 16 | channel(b) << 8 | alpha
}

/// A box's area inside its border (and padding, percentages of the containing block's width).
pub fn inset(border: Rect, style: &Style, containing_width: f64, padding: bool) -> Rect {
    let b = style.border();
    let (mut left, mut top, mut right, mut bottom) = (b[0], b[1], b[2], b[3]);
    if padding {
        let p = style.padding();
        left += p[0].resolve(containing_width);
        top += p[1].resolve(containing_width);
        right += p[2].resolve(containing_width);
        bottom += p[3].resolve(containing_width);
    }
    Rect::new(
        border.x + left as f32,
        border.y + top as f32,
        (border.w - (left + right) as f32).max(0.0),
        (border.h - (top + bottom) as f32).max(0.0),
    )
}

fn length(value: &str, of: f32) -> Option<f32> {
    if value == "auto" {
        return None;
    }
    if value.contains('(') {
        return lilyframe_compiler::values::math_pixels(value, f64::from(of)).map(|v| v as f32);
    }
    if let Some(p) = value.strip_suffix('%') {
        return p.parse::<f32>().ok().map(|p| of * p / 100.0);
    }
    value.strip_suffix("px").unwrap_or(value).parse::<f32>().ok()
}

/// `background-size` in `area` for an image of natural size `iw`×`ih`.
pub fn image_size(size: &str, area: Rect, iw: f32, ih: f32) -> (f32, f32) {
    let parts = words(size);
    if parts.len() == 1 && (parts[0] == "cover" || parts[0] == "contain") {
        let scale = if parts[0] == "cover" { (area.w / iw).max(area.h / ih) } else { (area.w / iw).min(area.h / ih) };
        return (iw * scale, ih * scale);
    }
    // An img's `object-fit: scale-down` (the compiler writes it as its size): the smaller of its natural size and contain.
    if parts.len() == 1 && parts[0] == "scale-down" {
        let scale = (area.w / iw).min(area.h / ih).min(1.0);
        return (iw * scale, ih * scale);
    }
    let w = parts.first().and_then(|p| length(p, area.w));
    let h = parts.get(1).and_then(|p| length(p, area.h));
    match (w, h) {
        (Some(a), Some(b)) => (a, b),
        (Some(a), None) => (a, a * ih / iw),
        (None, Some(b)) => (b * iw / ih, b),
        _ => (iw, ih),
    }
}

/// `background-position` of a `w`×`h` image in `area`.
pub fn image_position(position: &str, area: Rect, w: f32, h: f32) -> (f32, f32) {
    let parts = words(position);
    if parts.len() > 2 {
        return edge_position(&parts, area, w, h);
    }
    let (mut horizontal, mut vertical) = ("0%", "0%");
    if parts.len() == 1 {
        (horizontal, vertical) =
            if parts[0] == "top" || parts[0] == "bottom" { ("center", parts[0]) } else { (parts[0], "center") };
    } else if parts.len() >= 2 {
        (horizontal, vertical) = if parts[0] == "top" || parts[0] == "bottom" || parts[1] == "left" || parts[1] == "right" {
            (parts[1], parts[0])
        } else {
            (parts[0], parts[1])
        };
    }
    let offset = |value: &str, room: f32| match value {
        "left" | "top" => 0.0,
        "center" => room / 2.0,
        "right" | "bottom" => room,
        _ => {
            if let Some(p) = value.strip_suffix('%').and_then(|p| p.parse::<f32>().ok()) {
                room * p / 100.0
            } else {
                length(value, room).unwrap_or(0.0)
            }
        }
    };
    (area.x + offset(horizontal, area.w - w), area.y + offset(vertical, area.h - h))
}

/// `background-position` of three or four parts (`right 10px bottom 5px`, `right 10px center`): each edge and how far in
/// from it, in any order.
fn edge_position(parts: &[&str], area: Rect, w: f32, h: f32) -> (f32, f32) {
    let (mut x, mut y) = (None, None);
    let mut at = 0;
    while at < parts.len() {
        let edge = parts[at];
        let across = matches!(edge, "left" | "right");
        let room = if across { area.w - w } else { area.h - h };
        let far = matches!(edge, "right" | "bottom");
        let inwards = parts.get(at + 1).and_then(|p| length(p, room));
        at += 1 + usize::from(inwards.is_some());
        let offset = inwards.unwrap_or(0.0);
        if across || matches!(edge, "top" | "bottom") {
            *(if across { &mut x } else { &mut y }) = Some(if far { room - offset } else { offset });
        }
    }
    // (The one no edge was named for: `center`.)
    (area.x + x.unwrap_or((area.w - w) / 2.0), area.y + y.unwrap_or((area.h - h) / 2.0))
}

/// An image's rectangle on device pixels, at least one pixel each way.
pub fn snap_image(x: f32, y: f32, w: f32, h: f32, density: f32) -> (f32, f32, f32, f32) {
    let (left, top) = (round(x * density), round(y * density));
    let right = (left + 1.0).max(round((x + w) * density));
    let bottom = (top + 1.0).max(round((y + h) * density));
    (left / density, top / density, (right - left) / density, (bottom - top) / density)
}

/// RGBA pixels with their corners cut round, as shown in a `width`×`height` box with corners of `radius`.
pub fn round_corners(rgba: &mut [u8], pw: usize, ph: usize, width: f32, height: f32, radius: f32) {
    let r = radius.min(width.min(height) / 2.0);
    for y in 0..ph {
        let v = (y as f32 + 0.5) / ph as f32 * height;
        for x in 0..pw {
            let u = (x as f32 + 0.5) / pw as f32 * width;
            let qx = (u - width / 2.0).abs() - (width / 2.0 - r);
            let qy = (v - height / 2.0).abs() - (height / 2.0 - r);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let distance = outside + qx.max(qy).min(0.0) - r;
            let coverage = (0.5 - distance).clamp(0.0, 1.0);
            if coverage < 1.0 {
                let alpha = (y * pw + x) * 4 + 3;
                rgba[alpha] = round(rgba[alpha] as f32 * coverage) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_positions() {
        let area = Rect::new(0.0, 0.0, 200.0, 100.0);
        assert_eq!(image_size("cover", area, 100.0, 100.0), (200.0, 200.0));
        assert_eq!(image_size("contain", area, 100.0, 100.0), (100.0, 100.0));
        assert_eq!(image_size("50% auto", area, 100.0, 50.0), (100.0, 50.0));
        assert_eq!(image_size("auto", area, 30.0, 20.0), (30.0, 20.0));
        assert_eq!(image_size("scale-down", area, 30.0, 20.0), (30.0, 20.0));
        assert_eq!(image_size("scale-down", area, 400.0, 100.0), (200.0, 50.0));
        assert_eq!(image_position("center", area, 100.0, 100.0), (50.0, 0.0));
        assert_eq!(image_position("right bottom", area, 100.0, 50.0), (100.0, 50.0));
        assert_eq!(image_position("top", area, 100.0, 50.0), (50.0, 0.0));
    }

    #[test]
    fn sizes_and_positions_in_math_and_from_an_edge() {
        let area = Rect::new(0.0, 0.0, 200.0, 100.0);
        // Svelte's logo: `background: url(...) no-repeat 0 50% / calc(100% - var(--padding-right)) auto`.
        assert_eq!(image_size("calc(100% - 32px) auto", area, 84.0, 42.0), (168.0, 84.0));
        assert_eq!(image_size("auto calc(100% - 20px)", area, 20.0, 40.0), (40.0, 80.0));
        assert_eq!(image_size("min(100px, 25%) calc((50% + 10px) / 2)", area, 10.0, 10.0), (50.0, 30.0));
        assert_eq!(image_size("clamp(20px, 60%, 90px)", area, 10.0, 10.0), (90.0, 90.0));
        assert_eq!(image_position("calc(100% - 10px) calc(50% + 5px)", area, 100.0, 50.0), (90.0, 30.0));
        assert_eq!(image_position("right 10px bottom 5px", area, 100.0, 50.0), (90.0, 45.0));
        assert_eq!(image_position("bottom 5px right 10px", area, 100.0, 50.0), (90.0, 45.0));
        assert_eq!(image_position("right 10px center", area, 100.0, 50.0), (90.0, 25.0));
        assert_eq!(image_position("center bottom 5px", area, 100.0, 50.0), (50.0, 45.0));
        assert_eq!(image_position("left 20% top", area, 100.0, 50.0), (20.0, 0.0));
        assert_eq!(image_position("right calc(10% + 4px) top 10px", area, 100.0, 50.0), (86.0, 10.0));
    }

    #[test]
    fn a_left_border_between_transparent_ones_is_a_triangle() {
        // Tadpole's pin: `border-left: 10px solid; border-top / bottom: 6px solid transparent` on a box 0 wide.
        let mut list = DrawList::new();
        let dark = 0x4B55_63FF;
        ring(&mut list, Rect::new(0.0, 0.0, 10.0, 12.0), [6.0, 0.0, 6.0, 10.0], [0, 0, 0, dark], None);
        let drawn: Vec<Rect> = list.items.iter().filter(|i| i.rgba == dark).map(|i| i.rect).collect();
        // A column a pixel wide each, shorter inwards: 12 tall at its outer edge, about a pixel at its point.
        assert_eq!(drawn.len(), 10, "{drawn:?}");
        assert_eq!((drawn[0].x, drawn[0].y, drawn[0].h), (0.0, 0.0, 12.0));
        assert!(drawn.windows(2).all(|p| p[1].h <= p[0].h && p[1].x == p[0].x + 1.0), "{drawn:?}");
        assert!(drawn[9].h <= 2.0 && (drawn[9].y + drawn[9].h / 2.0 - 6.0).abs() < 0.01, "{drawn:?}");

        // Beside opaque sides it is whole, as before: they are drawn over its corners.
        let mut list = DrawList::new();
        ring(&mut list, Rect::new(0.0, 0.0, 10.0, 12.0), [6.0, 0.0, 6.0, 10.0], [0xFF00_00FF, 0, 0xFF00_00FF, dark], None);
        let drawn: Vec<Rect> = list.items.iter().filter(|i| i.rgba == dark).map(|i| i.rect).collect();
        assert_eq!(drawn, vec![Rect::new(0.0, 0.0, 10.0, 12.0)]);
    }

    fn dots(view: Option<Rect>, band: Rect, horizontal: bool, width: f32, dotted: bool) -> Vec<Rect> {
        let mut list = DrawList::new();
        dashes(&mut list, band, horizontal, width, dotted, 0x0000FFFF, view);
        list.items.iter().map(|i| i.rect).collect()
    }

    #[test]
    fn dashes_in_view_are_where_the_whole_pattern_puts_them() {
        for (dotted, width) in [(true, 1.0), (true, 4.0), (false, 1.0), (false, 3.0)] {
            let band = Rect::new(10.0, 20.0, 1000.0, width);
            let all = dots(None, band, true, width, dotted);
            assert_eq!(dots(Some(Rect::new(-500.0, -500.0, 3000.0, 3000.0)), band, true, width, dotted), all);
            // A view over part of the band: its dashes, as the whole pattern has them.
            let some = dots(Some(Rect::new(300.0, 0.0, 200.0, 100.0)), band, true, width, dotted);
            assert!(!some.is_empty() && some.len() < all.len(), "{dotted} {width}: {} of {}", some.len(), all.len());
            // (A dash on either side of it may be drawn too: the range is rounded outwards.)
            assert!(some.iter().all(|r| all.contains(r) && r.x + r.w >= 300.0 - 20.0 && r.x <= 500.0 + 20.0));
            // Beside the band, or past its end: none.
            assert!(dots(Some(Rect::new(0.0, 200.0, 2000.0, 100.0)), band, true, width, dotted).is_empty());
            assert!(dots(Some(Rect::new(2000.0, 0.0, 100.0, 100.0)), band, true, width, dotted).is_empty());
            // Upright, the same.
            let upright = Rect::new(20.0, 10.0, width, 1000.0);
            assert_eq!(dots(None, upright, false, width, dotted).len(), all.len());
        }
    }

    /// Dashes that end between two pixels: the pixel one covers a part of is drawn by as much (Edge 159's own values).
    #[test]
    fn a_dash_covers_a_part_of_the_pixels_it_ends_in() {
        let mut list = DrawList::new();
        dashes(&mut list, Rect::new(10.0, 20.0, 140.0, 3.0), true, 3.0, false, 0xEE33_33FF, None);
        let faint: Vec<(f32, u32)> = list.items.iter().filter(|i| i.rgba & 0xFF != 0xFF).map(|i| (i.rect.x, i.rgba & 0xFF)).collect();
        // (A dash of 6 each 8.93 px: the second starts 0.07 before a pixel, the last but one ends 0.07 after one.)
        assert_eq!((faint[0], faint.len()), ((18.0, 17), 14), "{faint:?}");
        assert!(list.items.iter().all(|i| i.rgba >> 8 == 0xEE3333));
        let mut whole = DrawList::new();
        dashes(&mut whole, Rect::new(0.0, 0.0, 3.0, 60.0), false, 3.0, false, 0xEE33_33FF, None);
        assert!(whole.items.iter().all(|i| i.rgba & 0xFF == 0xFF), "on whole pixels, nothing more");
    }

    #[test]
    fn a_side_draws_a_bounded_number_of_dashes_however_long() {
        // Security audit E1: a side 2e6, 2e8 or 2e9 px long.
        for length in [2e6f32, 2e8, 2e9] {
            let band = Rect::new(-length / 2.0, 0.0, length, 1.0);
            let shown = dots(Some(Rect::new(-128.0, -128.0, 1056.0, 856.0)), band, true, 1.0, true);
            assert!(shown.len() <= 600, "{length}: {}", shown.len());
            let whole = dots(None, band, true, 1.0, true);
            assert!(whole.len() as i64 <= MAX_DASHES_PER_SIDE, "{length}: {}", whole.len());
            assert!(whole.iter().all(|r| r.x.is_finite() && r.w > 0.0));
        }
        // A width no float can space them by: nothing, no panic.
        assert!(dots(None, Rect::new(0.0, 0.0, 100.0, 1.0), true, f32::NAN, true).is_empty());
        // Narrower than a pixel (a bundle's 1e-30 px): spaced as a pixel wide, 51 on a 100 px side, not 5e31.
        assert_eq!(dots(None, Rect::new(0.0, 0.0, 100.0, 1e-30), true, 1e-30, true).len(), 51);
    }

    #[test]
    fn past_the_frames_budget_a_side_is_one_band() {
        // Security audit N2: the cap of a side does not bound a frame; its budget does.
        let band = Rect::new(0.0, 0.0, 1000.0, 1.0);
        let per_side = dots(None, band, true, 1.0, true).len();
        let mut list = DrawList::new();
        for _ in 0..600 {
            dashes(&mut list, band, true, 1.0, true, 0x0000FFFF, None);
        }
        // As many sides as the budget holds, dotted; each after them one band.
        let bands = list.items.iter().filter(|i| i.rect == band).count();
        assert_eq!(bands, 600 - DASHES_PER_FRAME as usize / per_side);
        assert!(list.items.len() <= DASHES_PER_FRAME as usize + 600, "{}", list.items.len());
        // The next frame has its budget again.
        list.clear();
        assert_eq!(list.dash_budget, DASHES_PER_FRAME);
        assert!(dots(None, Rect::new(0.0, 0.0, f32::INFINITY, 1.0), true, 1.0, false).len() as i64 <= MAX_DASHES_PER_SIDE);
    }

    #[test]
    fn shades_as_chromium() {
        assert_eq!(shade(0x000000FF, true), 0xA8A8A8FF);
        assert_eq!(shade(0x000000FF, false), 0x545454FF);
        assert_eq!(shade(0xFFFFFFFF, true), 0xFFFFFFFF);
    }
}
