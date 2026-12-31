//! A text's underline, overline or line-through in its text-decoration-style, as Edge 158 draws them: the C# host's
//! `LilyTextLines`, line for line (its comments say why).
//!
//! - solid: the band, leaving a gap where a glyph's ink crosses it (text-decoration-skip-ink: auto); the other styles
//!   skip the ink the same way but for line-through;
//! - double: a second band the thickness and a pixel further (rounded), below an underline or a line-through, above
//!   an overline;
//! - dotted: squares a unit long (the thickness, rounded), a unit apart, from the line's start, discs above 3 pixels; dashed:
//!   dashes 3 units long and 2 apart (2 and 1 from 3 units), their gap fitted to the line as an open line; too short for two:
//!   solid; both as high as the thickness is, parts of pixels too, about the middle of a row or the edge of two (Edge 159, 18
//!   sizes);
//! - wavy: Chromium's cubic waves from the line's start, cut at its end, their control points and their steps so many times
//!   the thickness to half a pixel (Edge 159, 24 sizes and thicknesses), rasterized (8 by 8 samples a pixel) and cached.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::draw::{DrawList, Rect};

/// text-decoration-style as the bundle carries it.
pub const SOLID: u8 = 0;
pub const DOUBLE: u8 = 1;
pub const DOTTED: u8 = 2;
pub const DASHED: u8 = 3;
pub const WAVY: u8 = 4;

/// A line of a text: where it starts, how long, its band's thickness (whole pixels), the same not rounded, its style, colour;
/// and where its text's line starts, which its waves are counted from (`text-decoration-inset` cuts them).
#[derive(Clone, Copy)]
pub struct Line {
    pub x: f32,
    pub origin: f32,
    pub width: f32,
    pub thickness: f32,
    pub exact: f32,
    pub style: u8,
    pub rgba: u32,
}

/// How thick a text's lines are, in whole pixels and as given, and where the band of each is, were it to have it.
pub struct Places {
    pub thickness: f32,
    pub exact: f32,
    pub under: f32,
    pub over: f32,
    pub through: f32,
}

/// The lines of a text of the style `t` on its `baseline`, `ascent` its font's in whole pixels.
///
/// As Edge 158 places them (the C# host's e44dbf9b, measured in Arial, Times New Roman, Segoe UI and Georgia from 14 to
/// 32 px): a tenth of the size thick (at least one pixel, whole pixels), the underline half of that below the baseline
/// (rounded up), the overline just over the font's ascent, the line-through a third of the ascent over the baseline less
/// half its thickness.
pub fn places(t: &crate::page::TextStyle, baseline: f32, ascent: f32) -> Places {
    // text-decoration-thickness when set (Kassina's 6px links), else a tenth of the size: drawn rounded to whole pixels, at
    // least one; Blink's gap under the baseline, max(1, ceil(thickness / 2)), and the line-through centred on its place, both
    // from the thickness as given (Edge: 1px at baseline + 1, 6px at + 3).
    let (exact, thickness) = match t.decoration_thickness {
        Some(v) => (v.max(0.0), v.round().max(1.0)),
        None => {
            let exact = (t.font_size as f32 / 10.0).max(1.0);
            (exact, exact.floor())
        }
    };
    // An underline offset (text-underline-offset) puts it that far under the baseline instead, rounded as Edge draws it
    // (Tadpole's code panel: 3px).
    let under = match t.underline_offset {
        Some(offset) => crate::draw::round(baseline + offset),
        None => baseline + (exact / 2.0).ceil().max(1.0),
    };
    // (Half a pixel is down: Edge 159, lines of 1 to 8 px.)
    Places { thickness, exact, under, over: baseline - ascent - thickness, through: (baseline - ascent / 3.0 - exact / 2.0 + 0.5).floor() }
}

/// The line whose solid band's top is `y`; `outward`: +1 for an underline, -1 for an overline, 0 for a line-through;
/// `inks`: the glyphs' bitmaps it leaves a gap around.
pub fn paint(list: &mut DrawList, line: &Line, y: f32, outward: i32, inks: Option<&[Rect]>) {
    match line.style {
        DOUBLE => {
            pieces(list, line, y, &open(line, y, y + line.thickness, inks));
            let second = y + half_up(line.exact + 1.0) * if outward < 0 { -1.0 } else { 1.0 };
            pieces(list, line, second, &open(line, second, second + line.thickness, inks));
        }
        DOTTED | DASHED => dashes(list, line, y, &open(line, y, y + line.thickness, inks)),
        WAVY if line.exact <= THICKEST => wavy(list, line, y, outward, inks),
        _ => pieces(list, line, y, &open(line, y, y + line.thickness, inks)),
    }
}

// The parts of the line its ink leaves open.
fn open(line: &Line, top: f32, bottom: f32, inks: Option<&[Rect]>) -> Vec<(f32, f32)> {
    let mut parts = Vec::new();
    let (mut x, end) = (line.x, line.x + line.width);
    if let Some(inks) = inks {
        let mut crossing: Vec<&Rect> = inks.iter().filter(|i| i.y < bottom && i.y + i.h > top).collect();
        crossing.sort_by(|a, b| a.x.total_cmp(&b.x));
        for ink in crossing {
            let (from, to) = (ink.x - line.thickness, ink.x + ink.w + line.thickness);
            if from > x {
                parts.push((x, from.min(end)));
            }
            x = x.max(to);
            if x >= end {
                return parts;
            }
        }
    }
    if end > x {
        parts.push((x, end));
    }
    parts
}

fn pieces(list: &mut DrawList, line: &Line, y: f32, parts: &[(f32, f32)]) {
    for &(from, to) in parts {
        list.rect(Rect::new(from, y, to - from, line.thickness), line.rgba, 0.0, None);
    }
}

/// Rounded as C's `roundf` rounds what is above 0.
fn half_up(v: f32) -> f32 {
    (v + 0.5).floor()
}

/// The parts of whole pixels from `from` to `to`: the one it starts in, those it fills, the one it ends in, each from where, how
/// many, and how full.
fn filled(from: f32, to: f32) -> [(f32, f32, f32); 3] {
    let (first, last) = (from.floor(), to.floor());
    if first == last {
        return [(first, 1.0, to - from), (first, 0.0, 0.0), (first, 0.0, 0.0)];
    }
    let whole = from.ceil();
    [(first, whole - first, whole - from), (whole, last - whole, 1.0), (last, 1.0, to - last)]
}

/// A rectangle, the pixels at its edges as full as it fills them; down, by quarters where `quarters`.
fn block(list: &mut DrawList, (left, right): (f32, f32), (top, bottom): (f32, f32), quarters: bool, rgba: u32) {
    for (y, h, down) in filled(top, bottom) {
        let down = if quarters { half_up(down * 4.0) / 4.0 } else { down };
        for (x, w, across) in filled(left, right) {
            let alpha = half_up((rgba & 0xFF) as f32 * down * across) as u32;
            if w > 0.0 && h > 0.0 && alpha > 0 {
                list.rect(Rect::new(x, y, w, h), rgba & 0xFFFF_FF00 | alpha, 0.0, None);
            }
        }
    }
}

fn dashes(list: &mut DrawList, line: &Line, y: f32, parts: &[(f32, f32)]) {
    let unit = half_up(line.exact).max(1.0);
    let high = line.exact.max(1.0);
    let middle = (y + high / 2.0).floor() + if unit % 2.0 == 1.0 { 0.5 } else { 0.0 };
    let rows = (middle - high / 2.0, middle + high / 2.0);
    let round = line.style == DOTTED && unit > 3.0;
    // (In whole pixels, the rest left out.)
    let length = line.width.floor();
    let (mut dash, mut period) = (unit, 2.0 * unit);
    if line.style == DASHED {
        dash = unit * if unit >= 3.0 { 2.0 } else { 3.0 };
        let gap = unit * if unit >= 3.0 { 1.0 } else { 2.0 };
        if length <= dash * 2.0 {
            pieces(list, line, y, parts);
            return;
        }
        period = dash + open_gap(length, dash, gap);
    } else if round && length > 2.0 * unit {
        period = unit + open_gap(length, unit, unit);
    }
    let (seen_from, seen_to) = list.seen.map_or((f32::NEG_INFINITY, f32::INFINITY), |s| (s.x - period, s.right()));
    for &(from, to) in parts {
        // (Those that can show; too many still, or past the frame's budget: one band.)
        let first = ((from.max(seen_from) - line.x) / period).floor().max(0.0);
        let last = ((to.min(seen_to) - line.x) / period).ceil() + 1.0;
        let drawn = (last - first).max(0.0) as i64;
        if drawn > crate::paint::MAX_DASHES_PER_SIDE.min(list.dash_budget.into()) {
            pieces(list, line, y, &[(from, to)]);
            continue;
        }
        list.dash_budget -= drawn as u32;
        for k in 0..drawn {
            let a = line.x + (first + k as f32) * period;
            let b = (a + dash).min(line.x + line.width);
            if a >= to {
                break;
            }
            let (left, right) = (a.max(from), b.min(to));
            if round && left == a && right == a + dash {
                list.rect(Rect::new(a + (unit - high) / 2.0, rows.0, high, high), line.rgba, high / 2.0, None);
            } else if right > left {
                block(list, (left, right), rows, line.style == DASHED, line.rgba);
            }
        }
    }
}

// StrokeData::SelectBestDashGap on an open line: one gap fewer than dashes.
fn open_gap(length: f32, dash: f32, gap: f32) -> f32 {
    let fewer = ((length + gap) / (dash + gap)).floor();
    let more = fewer + 1.0;
    let fewer_gap = if fewer > 1.0 { (length - fewer * dash) / (fewer - 1.0) } else { f32::INFINITY };
    let more_gap = (length - more * dash) / (more - 1.0);
    if more_gap <= 0.0 || (fewer_gap - gap).abs() < (more_gap - gap).abs() { fewer_gap } else { more_gap }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct WaveKey {
    waves: i32,
    bits: [u32; 4],
}

#[derive(Clone, Copy)]
struct Run {
    x: i32,
    y: i32,
    len: i32,
    alpha: u8,
}

thread_local! {
    static WAVES: RefCell<HashMap<WaveKey, Rc<Vec<Run>>>> = RefCell::new(HashMap::new());
}

const SAMPLES: i32 = 8;
const PER_WAVE: usize = 32;
/// How long a wavy line is drawn at most, and how thick: past it, a band.
const MOST_LONG: f32 = 16384.0;
const THICKEST: f32 = 512.0;

fn wavy(list: &mut DrawList, line: &Line, y: f32, outward: i32, inks: Option<&[Rect]>) {
    let thickness = line.exact.max(1.0);
    let control = 0.5 + half_up(3.0 * thickness + 0.5);
    let amplitude = 0.2887 * control;
    let period = 2.0 * (0.5 + half_up(2.0 * thickness + 0.5));
    let x0 = line.origin.round_ties_even();
    // (Those before where it starts are drawn from a whole wave earlier.)
    let x0 = x0 + ((line.x - x0) / period).floor() * period;
    let waves = ((line.x + line.width - x0) / period).ceil();
    // A line longer than a wide window: its waves that can show, from the start of a lot of them (the same picture whatever
    // the scroll), or its first ones where that is not known.
    let most = (MOST_LONG / period).ceil();
    let (x0, waves) = if waves > most {
        let lot = (most / 16.0).ceil();
        let (first, last) = list.seen.map_or((0.0, waves), |s| (((s.x - x0) / (period * lot)).floor().max(0.0) * lot, ((s.right() - x0) / (period * lot)).ceil() * lot));
        (x0 + first * period, (waves.min(last) - first).min(most))
    } else {
        (x0, waves)
    };
    let waves = waves as i32;
    if waves < 1 {
        return;
    }
    // (In the middle of a row of pixels, its thickness and a pixel past the band's top, or over it.)
    let axis = y + half_up((thickness + 1.0) * outward as f32) + 0.5;
    let top = axis - amplitude - thickness;
    let origin_y = top.floor() as i32;
    let frac_y = ((axis - origin_y as f32) * 8.0).round_ties_even() / 8.0;
    let key = WaveKey { waves, bits: [period.to_bits(), control.to_bits(), thickness.to_bits(), frac_y.to_bits()] };
    let runs = WAVES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(runs) = cache.get(&key) {
            return runs.clone();
        }
        if cache.len() >= 256 {
            cache.clear();
        }
        let runs = Rc::new(rasterize_wave(waves, period, control, thickness, frac_y));
        cache.insert(key, runs.clone());
        runs
    });
    // The ink is looked for across the solid band, as for the other styles.
    let parts = open(line, y, y + line.thickness, inks);
    for run in runs.iter() {
        let (a, b) = (x0 + run.x as f32, x0 + run.x as f32 + run.len as f32);
        let alpha = (line.rgba & 0xFF) * run.alpha as u32 / 255;
        let rgba = (line.rgba & 0xFFFF_FF00) | alpha;
        for &(from, to) in &parts {
            // (Its own ends are in the middle of a pixel; those the ink leaves are of whole ones.)
            let from = if from == line.x { from } else { from.ceil() };
            let to = if to == line.x + line.width { to } else { to.floor() };
            let (left, right) = (a.max(from), b.min(to));
            if right > left {
                let top = (origin_y + run.y) as f32;
                block(list, (left, right), (top, top + 1.0), false, rgba);
            }
        }
    }
}

fn rasterize_wave(waves: i32, period: f32, control: f32, thickness: f32, frac_y: f32) -> Vec<Run> {
    let count = waves as usize * PER_WAVE + 1;
    let mut px = vec![0f32; count];
    let mut py = vec![0f32; count];
    for w in 0..waves as usize {
        for i in 0..=PER_WAVE {
            let t = i as f32 / PER_WAVE as f32;
            let u = 1.0 - t;
            px[w * PER_WAVE + i] = w as f32 * period + period * (1.5 * u * u * t + 1.5 * u * t * t + t * t * t);
            py[w * PER_WAVE + i] = frac_y + 3.0 * control * u * u * t - 3.0 * control * u * t * t;
        }
    }
    let half = thickness / 2.0;
    let columns = (waves as f32 * period).ceil() as i32 + 1;
    let rows = (frac_y + 0.2887 * control + thickness).ceil() as i32 + 1;
    let mut runs = Vec::new();
    for y in 0..rows {
        let mut start = -1;
        let mut run_alpha = 0u8;
        for x in 0..=columns {
            let mut inside = 0;
            if x < columns {
                let lo = (((x as f32 - half - 1.0) / period * PER_WAVE as f32) as i32 - 2).max(0) as usize;
                let hi = (((x as f32 + 1.0 + half + 1.0) / period * PER_WAVE as f32) as i32 + 2).min(count as i32 - 1) as usize;
                // (Its samples are all within a pixel's half diagonal of its middle: far from the line's edges they are all in,
                // or all out.)
                let (middle_x, middle_y) = (x as f32 + 0.5, y as f32 + 0.5);
                let sampled = if !near(&px, &py, lo, hi, middle_x, middle_y, half + 0.72) {
                    0
                } else if half > 0.72 && near(&px, &py, lo, hi, middle_x, middle_y, half - 0.72) {
                    inside = SAMPLES * SAMPLES;
                    0
                } else {
                    SAMPLES
                };
                for sy in 0..sampled {
                    let sample_y = y as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    for sx in 0..SAMPLES {
                        let sample_x = x as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                        if near(&px, &py, lo, hi, sample_x, sample_y, half) {
                            inside += 1;
                        }
                    }
                }
            }
            let alpha = (inside as f32 * 255.0 / (SAMPLES * SAMPLES) as f32).round_ties_even() as u8;
            if start >= 0 && alpha != run_alpha {
                if run_alpha != 0 {
                    runs.push(Run { x: start, y, len: x - start, alpha: run_alpha });
                }
                start = -1;
            }
            if start < 0 {
                (start, run_alpha) = (x, alpha);
            }
        }
    }
    runs
}

#[allow(clippy::too_many_arguments)]
fn near(px: &[f32], py: &[f32], lo: usize, hi: usize, x: f32, y: f32, distance: f32) -> bool {
    let limit = distance * distance;
    for i in lo..hi {
        let (ax, ay) = (px[i], py[i]);
        let (dx, dy) = (px[i + 1] - ax, py[i + 1] - ay);
        let length = dx * dx + dy * dy;
        let t = if length > 0.0 { (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
        let (ex, ey) = (ax + t * dx - x, ay + t * dy - y);
        if ex * ex + ey * ey <= limit {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_fit_an_open_line_and_dots_do_not() {
        // A 100 px line of 2 px dashes (6 long, 4 apart wanted): 10 dashes, 9 gaps of 40/9.
        assert!((open_gap(100.0, 6.0, 4.0) - 40.0 / 9.0).abs() < 1e-5);
    }

    /// What a line of dashes, dots or waves 40 px long fills, in black: each rectangle.
    fn drawn(style: u8, exact: f32, x: f32, origin: f32) -> Vec<(Rect, u32)> {
        let mut list = DrawList::new();
        paint(&mut list, &Line { x, origin, width: 40.0, thickness: exact.floor().max(1.0), exact, style, rgba: 0xFF }, 10.0, 1, None);
        list.items.iter().map(|item| (item.rect, item.rgba & 0xFF)).collect()
    }

    #[test]
    fn dashes_and_dots_are_as_high_as_the_text_s_tenth() {
        // 1.6 px: on the edge of two rows, three quarters of each for dashes and as much as it is for dots.
        assert_eq!(drawn(DASHED, 1.6, 0.0, 0.0)[..2], [(Rect::new(0.0, 9.0, 6.0, 1.0), 191), (Rect::new(0.0, 10.0, 6.0, 1.0), 191)]);
        assert_eq!(drawn(DOTTED, 1.6, 0.0, 0.0)[..2], [(Rect::new(0.0, 9.0, 2.0, 1.0), 204), (Rect::new(0.0, 10.0, 2.0, 1.0), 204)]);
        assert_eq!(drawn(DOTTED, 3.0, 0.0, 0.0)[0], (Rect::new(0.0, 10.0, 3.0, 3.0), 255));
        // Above 3 px, discs.
        assert_eq!(drawn(DOTTED, 3.5, 0.0, 0.0)[0], (Rect::new(0.25, 9.25, 3.5, 3.5), 255));
    }

    #[test]
    fn a_shortened_wave_is_cut_where_it_was() {
        let whole = drawn(WAVY, 2.0, 0.0, 0.0);
        let cut = drawn(WAVY, 2.0, 5.0, 0.0);
        let at = |all: &[(Rect, u32)], x: f32| all.iter().filter(|(r, _)| r.x <= x && r.x + r.w > x).map(|(r, a)| (r.y as i32, *a)).collect::<std::collections::BTreeSet<_>>();
        assert!(cut.iter().all(|(r, _)| r.x >= 5.0 && r.x + r.w <= 45.0));
        assert_eq!(at(&whole, 12.5), at(&cut, 12.5));
        assert_ne!(at(&whole, 5.5), at(&drawn(WAVY, 2.0, 5.0, 5.0), 5.5));
    }

    #[test]
    fn a_wave_is_whole_waves_long() {
        let runs = rasterize_wave(2, 9.0, 6.0, 1.6, 4.0);
        let right = runs.iter().map(|r| r.x + r.len).max().unwrap();
        assert!((18..=20).contains(&right), "{right}");
    }
}
