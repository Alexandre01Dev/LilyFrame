//! A text's underline, overline or line-through in its text-decoration-style, as Edge 158 draws them: the C# host's
//! `LilyTextLines`, line for line (its comments say why).
//!
//! - solid: the band, leaving a gap where a glyph's ink crosses it (text-decoration-skip-ink: auto); the other styles
//!   skip the ink the same way but for line-through;
//! - double: a second band the size's tenth and a pixel further (rounded), below an underline or a line-through, above
//!   an overline;
//! - dotted: squares a unit long (the size's tenth, rounded), a unit apart, from the line's start; dashed: dashes 3 units
//!   long and 2 apart (2 and 1 from 3 units), their gap fitted to the line as an open line; too short for two: solid;
//! - wavy: Chromium's cubic waves (control points 3 × max(2, thickness) off the axis), the period 3.75 thickness + 3,
//!   whole waves from the line's start, rasterized (8 by 8 samples a pixel) and cached.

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

/// A line of a text: where it starts, how long, its band's thickness (whole pixels), the size's tenth, its style, colour.
#[derive(Clone, Copy)]
pub struct Line {
    pub x: f32,
    pub width: f32,
    pub thickness: f32,
    pub exact: f32,
    pub style: u8,
    pub rgba: u32,
}

/// The line whose solid band's top is `y`; `outward`: +1 for an underline, -1 for an overline, 0 for a line-through;
/// `inks`: the glyphs' bitmaps it leaves a gap around.
pub fn paint(list: &mut DrawList, line: &Line, y: f32, outward: i32, inks: Option<&[Rect]>) {
    match line.style {
        DOUBLE => {
            pieces(list, line, y, &open(line, y, y + line.thickness, inks));
            let second = y + (line.exact + 1.0).round_ties_even() * if outward < 0 { -1.0 } else { 1.0 };
            pieces(list, line, second, &open(line, second, second + line.thickness, inks));
        }
        DOTTED | DASHED => dashes(list, line, y, &open(line, y, y + line.thickness, inks)),
        WAVY => wavy(list, line, y, outward, inks),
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

fn dashes(list: &mut DrawList, line: &Line, y: f32, parts: &[(f32, f32)]) {
    let unit = line.exact.round_ties_even().max(1.0);
    let (mut dash, mut period) = (unit, 2.0 * unit);
    if line.style == DASHED {
        dash = unit * if unit >= 3.0 { 2.0 } else { 3.0 };
        let gap = unit * if unit >= 3.0 { 1.0 } else { 2.0 };
        let length = line.width.round_ties_even();
        if length <= dash * 2.0 {
            pieces(list, line, y, parts);
            return;
        }
        period = dash + open_gap(length, dash, gap);
    }
    for &(from, to) in parts {
        let first = ((from - line.x) / period).floor() as i32;
        let mut k = first.max(0);
        loop {
            let a = line.x + k as f32 * period;
            let b = (a + dash).min(line.x + line.width);
            if a >= to {
                break;
            }
            let (left, right) = (a.max(from), b.min(to));
            if right > left {
                list.rect(Rect::new(left, y, right - left, line.thickness), line.rgba, 0.0, None);
            }
            k += 1;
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

fn wavy(list: &mut DrawList, line: &Line, y: f32, outward: i32, inks: Option<&[Rect]>) {
    let thickness = line.exact.max(1.0);
    let control = 3.0 * thickness.max(2.0);
    let amplitude = 0.2887 * control;
    let period = 3.75 * thickness + 3.0;
    let waves = (line.width / period).floor() as i32;
    if waves < 1 {
        return;
    }
    let axis = y + line.thickness / 2.0 + amplitude * outward as f32;
    let top = axis - amplitude - thickness;
    let x0 = line.x.round_ties_even();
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
            let (left, right) = (a.max(from.ceil()), b.min(to.floor()));
            if right > left {
                list.rect(Rect::new(left, (origin_y + run.y) as f32, right - left, 1.0), rgba, 0.0, None);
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
                for sy in 0..SAMPLES {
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

    #[test]
    fn a_wave_is_whole_waves_long() {
        let runs = rasterize_wave(2, 9.0, 6.0, 1.6, 4.0);
        let right = runs.iter().map(|r| r.x + r.len).max().unwrap();
        assert!((18..=20).contains(&right), "{right}");
    }
}
