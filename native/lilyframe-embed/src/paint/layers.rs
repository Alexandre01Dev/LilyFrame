//! The scene into pixels: its quads in order, its layers each into a picture of its own then laid on what is under it, its
//! backdrops.

use super::damage::overlap;
use super::filters::{matrixed, run};
use super::pixel::{Area, NOWHERE, Picture, Scratch, Target, View, channels, meet, over, over_at, packed, scaled};
use super::raster::{draw, keep_within};
use super::scene::{Behind, Group, Lay, Scene, What};
use std::ops::Range;

impl Scene<'_> {
    /// Draws the nodes of `range` into `on`, within `parts` (areas it holds, apart from one another). `under`: the target
    /// under the layer they are in. `crew`: the threads a large blur may use.
    pub fn draw(
        &self,
        on: &mut Target,
        under: Option<&View>,
        range: Range<usize>,
        parts: &[Area],
        scratch: &mut Scratch,
        crew: usize,
    ) {
        let mut i = range.start;
        while i < range.end {
            let Some(node) = self.nodes.get(i) else { return };
            let next = node.end.max(i + 1);
            if !parts.iter().any(|part| overlap(&node.area, part)) {
                i = next;
                continue;
            }
            let cuts = parts.iter().filter_map(|part| meet(&node.area, part));
            match &node.what {
                What::Quad(quad) => cuts.for_each(|cut| draw(on, quad, cut, scratch)),
                What::Group(group) if group.whole => {
                    let picture = self.group(&on.view(), i, group, node.end, node.area, scratch, crew);
                    cuts.for_each(|cut| lay(on, &picture.view(), &group.lay, cut));
                    scratch.give_back(picture);
                }
                What::Group(group) => cuts.for_each(|cut| {
                    let picture = self.group(&on.view(), i, group, node.end, cut, scratch, crew);
                    lay(on, &picture.view(), &group.lay, cut);
                    scratch.give_back(picture);
                }),
                What::Behind(behind) => {
                    let mut lay_back = |on: &mut Target, read: Area, cuts: &mut dyn Iterator<Item = Area>| {
                        let own = on.view();
                        let from = if behind.under { under.unwrap_or(&own) } else { &own };
                        let picture = filtered_behind(from, behind, read, scratch, crew);
                        cuts.for_each(|cut| lay(on, &picture.view(), &behind.lay, cut));
                        scratch.give_back(picture);
                    };
                    if behind.steps.is_empty() {
                        // (Each pixel read where it is laid back.)
                        cuts.for_each(|cut| lay_back(on, cut, &mut std::iter::once(cut)));
                    } else {
                        lay_back(on, behind.at, &mut { cuts });
                    }
                }
            }
            i = next;
        }
    }

    /// A layer's picture, through its filter's steps: all of it when it must be, or only `part`.
    #[allow(clippy::too_many_arguments)]
    pub fn group(
        &self,
        under: &View,
        at: usize,
        group: &Group,
        end: usize,
        part: Area,
        scratch: &mut Scratch,
        crew: usize,
    ) -> Picture {
        let rect = if group.whole { group.source } else { part };
        let mut picture = scratch.picture(rect);
        self.draw(&mut picture.target(), Some(under), at + 1..group.content.unwrap_or(end), &[rect], scratch, crew);
        if let Some(content) = group.content {
            let mask = std::mem::replace(&mut picture, scratch.picture(rect));
            self.draw(&mut picture.target(), Some(under), content..end, &[rect], scratch, crew);
            masked(&mut picture, mask, scratch);
        }
        if group.steps.is_empty() { picture } else { run(&group.steps, &group.needs, picture, false, crew, scratch) }
    }
}

/// A picture shown by its mask's alpha, the two as large.
pub fn masked(picture: &mut Picture, mask: Picture, scratch: &mut Scratch) {
    for (p, m) in picture.px.iter_mut().zip(&mask.px) {
        *p = scaled(*p, m >> 24);
    }
    scratch.give_back(mask);
}

/// What is under a backdrop's box (`read` of it), through its filter and cut to its shape.
fn filtered_behind(from: &View, behind: &Behind, read: Area, scratch: &mut Scratch, crew: usize) -> Picture {
    let mut picture = scratch.picture(read);
    if let Some([x0, y0, x1, y1]) = meet(&read, &from.rect) {
        let mut target = picture.target();
        for y in y0..y1 {
            if let (Some(to), Some(row)) = (target.row(y, x0, x1), from.row(y, x0, x1)) {
                to.copy_from_slice(row);
            }
        }
    }
    let mut picture = run(&behind.steps, &vec![read; behind.steps.len() + 1], picture, true, crew, scratch);
    keep_within(&mut picture.target(), &behind.cut);
    picture
}

/// Lays a picture on what is under it, within `cut`: at its alpha, through its matrix, blended as it is asked.
pub fn lay(on: &mut Target, picture: &View, how: &Lay, cut: Area) {
    let [x0, y0, x1, y1] = meet(&cut, &picture.rect).unwrap_or(NOWHERE);
    // (As the renderer lays them: an alpha of eight bits, but for a picture through a matrix or blended.)
    let level = (how.alpha.clamp(0.0, 1.0) * 255.0).round_ties_even();
    let mut blended = Memo::default();
    for y in y0..y1 {
        let (Some(row), Some(source)) = (on.row(y, x0, x1), picture.row(y, x0, x1)) else { return };
        let whole = how.round.as_ref().map_or((x0, x1), |r| r.whole(y, x0, x1));
        if how.blend == 0 && how.matrix.is_none() && whole == (x0, x1) {
            // (Whole pixels: the same as below, in integers.)
            if level == 255.0 {
                row.iter_mut().zip(source).filter(|(_, p)| **p != 0).for_each(|(under, &p)| *under = over(*under, p));
            } else {
                row.iter_mut()
                    .zip(source)
                    .filter(|(_, p)| **p != 0)
                    .for_each(|(under, &p)| *under = over_at(*under, p, level as u32));
            }
            continue;
        }
        for (x, (under, &p)) in (x0..x1).zip(row.iter_mut().zip(source)) {
            if p == 0 {
                continue;
            }
            let clip = match &how.round {
                Some(r) if x < whole.0 || x >= whole.1 => r.coverage(x as f32 + 0.5, y as f32 + 0.5),
                _ => 1.0,
            };
            if how.blend != 0 {
                let p = if let Some(m) = &how.matrix { packed(matrixed(p, m)) } else { p };
                *under = blended.of(*under, p, how.alpha * clip, how.blend);
            } else if let Some(m) = &how.matrix {
                *under = over_by(*under, matrixed(p, m), how.alpha * clip);
            } else if clip == 1.0 {
                *under = over_at(*under, p, level as u32);
            } else {
                *under = over_by(*under, channels(p), level / 255.0 * clip);
            }
        }
    }
}

/// A premultiplied colour (0 to 255) at an alpha over a pixel.
#[inline(always)]
fn over_by(under: u32, p: [f32; 4], alpha: f32) -> u32 {
    let left = 1.0 - p[3] / 255.0 * alpha;
    let d = channels(under);
    packed(std::array::from_fn(|i| p[i] * alpha + d[i] * left))
}

/// The blend worked out last: a page's flat colours ask for the same again and again.
#[derive(Default)]
struct Memo {
    asked: Option<(u32, u32, u32)>,
    gave: u32,
}

impl Memo {
    fn of(&mut self, under: u32, p: u32, alpha: f32, mode: u8) -> u32 {
        let asked = (under, p, alpha.to_bits());
        if self.asked != Some(asked) {
            (self.asked, self.gave) = (Some(asked), blend(under, p, alpha, mode));
        }
        self.gave
    }
}

/// CSS mix-blend-mode (Compositing and Blending 1, 9 and 10): `p`, premultiplied, at `alpha`, on `under`.
pub fn blend(under: u32, p: u32, alpha: f32, mode: u8) -> u32 {
    let s = channels(p).map(|c| c / 255.0 * alpha);
    let b = channels(under).map(|c| c / 255.0);
    // Straight, red first.
    let straight = |c: [f32; 4]| if c[3] > 0.0 { [c[2] / c[3], c[1] / c[3], c[0] / c[3]] } else { [0.0; 3] };
    let mixed = mix(mode, straight(b), straight(s));
    let a = s[3] + b[3] * (1.0 - s[3]);
    let ch = |i: usize| s[i] * (1.0 - b[3]) + b[i] * (1.0 - s[3]) + s[3] * b[3] * mixed[2 - i].clamp(0.0, 1.0);
    // (Never above its alpha, whatever the roundings.)
    let out = packed([ch(0).min(a), ch(1).min(a), ch(2).min(a), a].map(|c| c * 255.0));
    if a > 0.0 { out } else { 0 }
}

fn screen(b: f32, s: f32) -> f32 {
    b + s - b * s
}

fn hard_light(b: f32, s: f32) -> f32 {
    if s <= 0.5 { b * 2.0 * s } else { screen(b, 2.0 * s - 1.0) }
}

fn soft_light(b: f32, s: f32) -> f32 {
    let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
    if s <= 0.5 { b - (1.0 - 2.0 * s) * b * (1.0 - b) } else { b + (2.0 * s - 1.0) * (d - b) }
}

fn dodge(b: f32, s: f32) -> f32 {
    if b == 0.0 {
        0.0
    } else if s >= 1.0 {
        1.0
    } else {
        (b / (1.0 - s)).min(1.0)
    }
}

fn burn(b: f32, s: f32) -> f32 {
    if b >= 1.0 {
        1.0
    } else if s <= 0.0 {
        0.0
    } else {
        1.0 - ((1.0 - b) / s).min(1.0)
    }
}

fn luminosity(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn ends(c: [f32; 3]) -> (f32, f32) {
    (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]))
}

/// A colour given a luminosity, brought back within 0 to 1.
fn with_luminosity(c: [f32; 3], l: f32) -> [f32; 3] {
    let more = l - luminosity(c);
    let mut c = c.map(|v| v + more);
    let l = luminosity(c);
    let (least, most) = ends(c);
    if least < 0.0 {
        c = c.map(|v| l + (v - l) * l / (l - least));
    }
    if most > 1.0 {
        c = c.map(|v| l + (v - l) * (1.0 - l) / (most - l));
    }
    c
}

fn saturation(c: [f32; 3]) -> f32 {
    let (least, most) = ends(c);
    most - least
}

fn with_saturation(c: [f32; 3], s: f32) -> [f32; 3] {
    let (least, most) = ends(c);
    if most > least { c.map(|v| (v - least) * s / (most - least)) } else { [0.0; 3] }
}

/// The blend functions, on straight colours: `b` what is under, `s` what is laid.
fn mix(mode: u8, b: [f32; 3], s: [f32; 3]) -> [f32; 3] {
    let each = |f: fn(f32, f32) -> f32| [f(b[0], s[0]), f(b[1], s[1]), f(b[2], s[2])];
    match mode {
        1 => each(|b, s| b * s),
        2 => each(screen),
        3 => each(|b, s| hard_light(s, b)),
        4 => each(f32::min),
        5 => each(f32::max),
        6 => each(dodge),
        7 => each(burn),
        8 => each(hard_light),
        9 => each(soft_light),
        10 => each(|b, s| (b - s).abs()),
        11 => each(|b, s| b + s - 2.0 * b * s),
        12 => with_luminosity(with_saturation(s, saturation(b)), luminosity(b)),
        13 => with_luminosity(with_saturation(b, saturation(s)), luminosity(b)),
        14 => with_luminosity(s, luminosity(b)),
        15 => with_luminosity(b, luminosity(s)),
        _ => s,
    }
}
