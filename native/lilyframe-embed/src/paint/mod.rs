//! The page's draw list drawn on the processor into a finished picture: premultiplied pixels, a real alpha, no graphics
//! device. The arithmetic is the engine's UI shader's (ui.frag.hlsl) as froglight's renderer feeds it, each blend rounded once
//! to eight bits as a GPU's target does.
//!
//! - `textures`: what the list names by number. `tables`: smoothed text's coverage tables.
//! - `scene`: the list made ready (what each item lays and where, its layers planned within a budget).
//! - `raster`: quads into pixels, `sdf`: the shapes' formulas, `pixel`: blends.
//! - `layers`: layers, backdrops, blend modes; `filters`: blurs, shadows, colour matrices.
//! - `damage`: what changed between two lists. `crew`: threads.
//!
//! A picture drawn again only where it changed is, pixel for pixel, the picture drawn whole, on any number of threads: what
//! a pixel gets never depends on the part being drawn.

// (`!(a < b)` turns away what is not a number, on purpose.)
#![allow(clippy::neg_cmp_op_on_partial_ord)]

mod crew;
mod damage;
mod filters;
mod layers;
mod pixel;
mod raster;
mod scene;
mod sdf;
mod tables;
mod textures;

#[cfg(test)]
mod tests;

pub use textures::{Texture, Textures};

use crate::picture::Pixels;
use damage::Mark;
use lilyframe_host::draw::DrawList;
use pixel::{Area, Picture, Scratch, Target, View, is_empty, meet, pixels_in};
use scene::{Scene, What};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

/// The largest side and the most pixels of a picture; a larger one is not drawn (its size is then 0 by 0).
const MOST_SIDE: u32 = 1 << 16;
const MOST_PIXELS: u64 = 1 << 28;
/// The pixels of filtered layers kept from a frame to the next (32 MB).
const MOST_KEPT: u64 = 1 << 23;
/// Fewer pixels than this are drawn by one thread.
const ALONE: u64 = 1 << 17;
/// The backdrops of a changed list followed one by one; past them all of it is drawn again.
const MOST_READERS: usize = 64;

/// Draws lists into a picture of its own, and only what changed since the last.
pub struct Painter {
    /// The threads a frame may be drawn on, the caller's among them (1: only it).
    pub threads: usize,
    /// Fewer pixels to draw than this are drawn by one thread.
    alone: u64,
    size: (u32, u32),
    scale: f32,
    clear: u32,
    /// Shared with who shows it: a picture still held elsewhere is copied before it is drawn in.
    px: Arc<Pixels>,
    /// What the picture shows; none when it is not known.
    marks: Option<Vec<Mark>>,
    scratch: Vec<Scratch>,
    /// The pictures of the filtered layers that stay the same, by their keys.
    kept: HashMap<u64, Picture>,
}

impl Default for Painter {
    fn default() -> Self {
        Painter::new()
    }
}

impl Painter {
    pub fn new() -> Painter {
        Painter {
            threads: 1,
            alone: ALONE,
            size: (0, 0),
            scale: 1.0,
            clear: 0,
            px: Arc::default(),
            marks: None,
            scratch: Vec::new(),
            kept: HashMap::new(),
        }
    }

    /// The picture: premultiplied 0xAARRGGBB, a row after another from the top.
    pub fn pixels(&self) -> &[u32] {
        &self.px
    }

    /// The same, to keep: let go before the next frame, or that one is drawn in a copy.
    pub fn picture(&self) -> Arc<Pixels> {
        self.px.clone()
    }

    /// Its width and height.
    // (Part of what was asked of this module, whether or not the crate reads it.)
    #[allow(dead_code)]
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// The next frame is drawn whole, and what was kept to draw it faster is given back. The picture stays as it is.
    pub fn forget(&mut self) {
        self.marks = None;
        self.scratch = Vec::new();
        self.kept = HashMap::new();
    }

    /// Draws the list at `scale` pixels to one of its units over `clear` (premultiplied 0xAARRGGBB), where it differs from
    /// the last one, and gives the rectangles drawn, `[x, y, width, height]`, apart from one another: none when nothing
    /// changed; the whole picture the first time, after another size, scale or clear, and after `forget`.
    pub fn draw(&mut self, list: &DrawList, textures: &Textures, size: (u32, u32), scale: f32, clear: u32) -> Vec<[u32; 4]> {
        let fits = size.0 <= MOST_SIDE && size.1 <= MOST_SIDE && u64::from(size.0) * u64::from(size.1) <= MOST_PIXELS;
        let size = if fits { size } else { (0, 0) };
        let scale = if scale.is_finite() && scale > 0.0 { scale.clamp(1.0 / 64.0, 64.0) } else { 1.0 };
        // (No channel above its alpha: every blend counts on it.)
        let a = clear >> 24;
        let clear = [0, 8, 16].iter().fold(a << 24, |all, shift| all | ((clear >> shift) & 0xFF).min(a) << shift);
        if (size, scale, clear) != (self.size, self.scale, self.clear) || self.marks.is_none() {
            (self.marks, self.size, self.scale, self.clear) = (None, size, scale, clear);
            self.kept.clear();
            let count = size.0 as usize * size.1 as usize;
            // (All of it is drawn: what it was is of no use, and goes before the new one comes.)
            if Arc::get_mut(&mut self.px).is_none_or(|px| px.len() != count) {
                self.px = Arc::default();
                self.px = Arc::new(Pixels::new(count, clear));
            }
        }
        let surface = [0, 0, size.0 as i32, size.1 as i32];
        if is_empty(&surface) {
            self.marks = Some(Vec::new());
            return Vec::new();
        }
        let scene = Scene::new(list, textures, surface, scale);
        let marks = scene.marks();
        let parts = match self.marks.as_deref().and_then(|before| damage::changed(before, &marks)) {
            Some(changed) => spread(&scene, changed, surface),
            None => vec![surface],
        };
        self.marks = Some(marks);
        if !self.kept.is_empty() {
            let there: HashSet<u64> = scene.nodes.iter().map(|n| n.key).collect();
            self.kept.retain(|key, _| there.contains(key));
        }
        if !parts.is_empty() {
            self.paint(&scene, &parts);
        }
        parts.iter().map(|p| [p[0], p[1], p[2] - p[0], p[3] - p[1]].map(|v| v as u32)).collect()
    }

    fn paint(&mut self, scene: &Scene, parts: &[Area]) {
        let crew = self.threads.clamp(1, 64);
        self.scratch.resize_with(crew, Scratch::default);
        let surface = [0, 0, self.size.0 as i32, self.size.1 as i32];
        let px: &mut Pixels = Arc::make_mut(&mut self.px);
        let mut target = Target { rect: surface, px };
        for part in parts {
            for y in part[1]..part[3] {
                if let Some(row) = target.row(y, part[0], part[2]) {
                    row.fill(self.clear);
                }
            }
        }
        let mut hands = Hands { scratch: &mut self.scratch, kept: &mut self.kept, alone: self.alone };
        hands.paint(scene, &mut target, None, 0..scene.nodes.len(), parts);
    }
}

/// What a frame is drawn with.
struct Hands<'p> {
    /// One for each thread, at least one.
    scratch: &'p mut [Scratch],
    kept: &'p mut HashMap<u64, Picture>,
    alone: u64,
}

impl Hands<'_> {
    /// Draws the nodes of `range` into `on`, within `parts`: by bands on all threads, but for the layers worth a turn of
    /// their own and what reads past its own pixels. `under`: the target under the layer they are in.
    fn paint(&mut self, scene: &Scene, on: &mut Target, under: Option<&View>, range: Range<usize>, parts: &[Area]) {
        let node_at = |i: usize| scene.nodes.get(i).filter(|_| i < range.end);
        let mut i = range.start;
        while i < range.end {
            // As many things as can be drawn by bands side by side.
            let (from, mut work) = (i, 0u64);
            while let Some(node) = node_at(i).filter(|n| !apart(n)) {
                work += parts.iter().filter_map(|p| meet(&node.area, p)).map(|a| pixels_in(&a)).sum::<u64>();
                i = node.end.max(i + 1);
            }
            if i > from {
                let crew = if work < self.alone { 1 } else { self.scratch.len() };
                draw_bands(scene, on, under, from..i, parts, &mut self.scratch[..crew]);
            }
            // Then one that is drawn apart.
            let Some(node) = node_at(i) else { return };
            let next = node.end.max(i + 1);
            let cuts: Vec<Area> = parts.iter().filter_map(|p| meet(&node.area, p)).collect();
            match &node.what {
                _ if cuts.is_empty() => {}
                What::Group(group) if !group.whole => {
                    // It holds such a layer: drawn once around all that is wanted of it, what it holds as all this is.
                    let rect = cuts.iter().fold(pixel::NOWHERE, |all, cut| pixel::join(&all, cut));
                    let picture = self.group(scene, &on.view(), i, group, node.end, rect, &cuts);
                    cuts.iter().for_each(|cut| layers::lay(on, &picture.view(), &group.lay, *cut));
                    self.scratch[0].give_back(picture);
                }
                What::Group(group) if node.reads.is_none() => {
                    if !self.kept.contains_key(&node.key) {
                        let crew = self.scratch.len();
                        let mut picture = scene.group(&on.view(), i, group, node.end, node.area, &mut self.scratch[0], crew);
                        picture.px.shrink_to_fit();
                        self.kept.insert(node.key, picture);
                    }
                    if let Some(picture) = self.kept.get(&node.key) {
                        cuts.iter().for_each(|cut| layers::lay(on, &picture.view(), &group.lay, *cut));
                    }
                    self.keep_within();
                }
                _ => {
                    let crew = self.scratch.len();
                    scene.draw(on, under, i..next, parts, &mut self.scratch[0], crew);
                }
            }
            i = next;
        }
    }

    /// The picture, in `rect`, of a layer that has no filter: what it holds drawn within `cuts`.
    #[allow(clippy::too_many_arguments)]
    fn group(
        &mut self,
        scene: &Scene,
        under: &View,
        at: usize,
        group: &scene::Group,
        end: usize,
        rect: Area,
        cuts: &[Area],
    ) -> Picture {
        let mut picture = self.scratch[0].picture(rect);
        self.paint(scene, &mut picture.target(), Some(under), at + 1..group.content.unwrap_or(end), cuts);
        if let Some(content) = group.content {
            let mask = std::mem::replace(&mut picture, self.scratch[0].picture(rect));
            self.paint(scene, &mut picture.target(), Some(under), content..end, cuts);
            layers::masked(&mut picture, mask, &mut self.scratch[0]);
        }
        picture
    }

    /// Gives back the largest pictures kept (each is then drawn again when something moves over it) until the rest fits.
    fn keep_within(&mut self) {
        let mut held: u64 = self.kept.values().map(|p| p.px.len() as u64).sum();
        while held > MOST_KEPT {
            let Some((&key, _)) = self.kept.iter().max_by_key(|(_, p)| p.px.len()) else { return };
            held -= self.kept.remove(&key).map_or(0, |p| p.px.len() as u64);
        }
    }
}

/// Whether a thing is drawn by itself, not by bands.
fn apart(node: &scene::Node) -> bool {
    node.reads.is_some() || matches!(&node.what, What::Group(g) if g.heavy)
}

/// The tiles that changed, grown until each backdrop that reads some of them, or lays its picture on some, has all it reads
/// and lays among them: it is then drawn again from what is under it, itself drawn again.
fn spread(scene: &Scene, mut changed: Vec<Area>, surface: Area) -> Vec<Area> {
    let mut parts = damage::tiles(&changed, surface[2], surface[3]);
    if parts.is_empty() {
        return parts;
    }
    let mut readers = Vec::new();
    let mut i = 0;
    while let Some(node) = scene.nodes.get(i) {
        readers.extend(node.reads.map(|reads| pixel::join(&reads, &node.area)));
        i = node.end.max(i + 1);
    }
    if readers.len() > MOST_READERS {
        return vec![surface];
    }
    loop {
        let before = readers.len();
        readers.retain(|r| {
            let touched = parts.iter().any(|p| damage::overlap(p, r));
            changed.extend(touched.then_some(*r));
            !touched
        });
        if readers.len() == before {
            return parts;
        }
        parts = damage::tiles(&changed, surface[2], surface[3]);
    }
}

/// Draws a range of the scene, each thread taking the next band of rows until there are none left.
fn draw_bands(
    scene: &Scene,
    on: &mut Target,
    under: Option<&View>,
    range: Range<usize>,
    parts: &[Area],
    scratch: &mut [Scratch],
) {
    if scratch.len() <= 1 {
        if let Some(scratch) = scratch.first_mut() {
            scene.draw(on, under, range, parts, scratch, 1);
        }
        return;
    }
    // The pixels to draw on each row, then the rows shared so that each band has as many.
    let rect = on.rect;
    let mut rows = vec![0i64; (rect[3] - rect[1]) as usize + 1];
    for p in parts {
        rows[(p[1] - rect[1]) as usize] += i64::from(p[2] - p[0]);
        rows[(p[3] - rect[1]) as usize] -= i64::from(p[2] - p[0]);
    }
    let total: i64 = parts.iter().map(|p| pixels_in(p) as i64).sum();
    let share = (total / (scratch.len() as i64 * 4)).max(1);
    let width = (rect[2] - rect[0]) as usize;
    let mut bands = Vec::new();
    let mut rest = &mut *on.px;
    let (mut start, mut across, mut held) = (0, 0i64, 0i64);
    for y in 0..rows.len() - 1 {
        across += rows[y];
        held += across;
        // (Bands of 16 rows at least: a layer or a glyph cut in two is begun twice.)
        if y + 2 == rows.len() || (held >= share && y + 1 - start >= 16) {
            let (band, after) = std::mem::take(&mut rest).split_at_mut((y + 1 - start) * width);
            rest = after;
            let area = [rect[0], rect[1] + start as i32, rect[2], rect[1] + y as i32 + 1];
            if held > 0 {
                bands.push((area, band));
            }
            (start, held) = (y + 1, 0);
        }
    }
    crew::share_out(scratch, bands, |scratch, (area, px)| {
        let parts: Vec<Area> = parts.iter().filter_map(|p| meet(p, &area)).collect();
        scene.draw(&mut Target { rect: area, px }, under, range.clone(), &parts, scratch, 1);
    });
}
