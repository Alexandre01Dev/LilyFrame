//! What the host asks some containers to tell of their layout: a grid's tracks and the ones each of its items is in, a flex
//! box's lines and where its items are along them (`getComputedStyle` reads the ones, CSS Gaps 1 draws between both). Told
//! by the last layouts of the container, by the size each gave it: one answered from the cache told it when it was made.

use super::*;

/// The most tracks of an axis that are told.
const MOST: usize = 20_000;

/// How many sizes of a container are kept.
const SIZES: usize = 6;

/// Where an item is: a grid's between which lines of each axis (track indexes, end exclusive); a flex box's in which line
/// (its second pair), and from where to where along it, its margins (`margins`) with it, from the content box's start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ToldItem {
    pub lines: [[u32; 2]; 2],
    pub along: [f64; 2],
    pub margins: [f64; 2],
}

/// A container's tracks, columns then rows, each where it starts and ends in the content box (in the container's own writing
/// mode); a flex box's lines are its second axis's. `leading`: how many are before the explicit grid's first line, and
/// `explicit` how many are in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    size: [u64; 2],
    pub axes: [Vec<[f64; 2]>; 2],
    pub items: Vec<ToldItem>,
    pub leading: [u32; 2],
    pub explicit: [u32; 2],
    /// A flex box: whether its lines are rows, its items go against them and its lines against their own order.
    pub flex: Option<[bool; 3]>,
}

/// A container that tells them, with what it told last.
#[derive(Default)]
pub(super) struct Telling {
    node: u32,
    /// The slot's generation: another node may have taken it since.
    generation: u32,
    given: Vec<Told>,
}

impl Workspace {
    /// Whether `node` is asked its tracks.
    pub(super) fn tells(&self, node: u32) -> bool {
        !self.telling.is_empty() && self.telling.iter().any(|one| one.node == node)
    }

    /// From the next layout on, the node in the slot `node` tells its tracks, or no more. Whether that is new.
    pub(crate) fn tell(&mut self, node: u32, generation: u32, asked: bool) -> bool {
        let at = self.telling.iter().position(|one| one.node == node);
        if asked && at.is_some_and(|at| self.telling[at].generation == generation) || !asked && at.is_none() {
            return false;
        }
        if let Some(at) = at {
            self.telling.swap_remove(at);
        }
        if asked {
            self.telling.push(Telling { node, generation, given: Vec::new() });
        }
        true
    }

    /// What `node` told of the layout that gave it this size.
    pub(crate) fn told(&self, node: u32, generation: u32, width: f64, height: f64) -> Option<&Told> {
        let one = self.telling.iter().find(|one| one.node == node && one.generation == generation)?;
        let size = [width.to_bits(), height.to_bits()];
        // (Its box may be put on another part of a pixel than it was laid out for: then the nearest size's.)
        let far = |told: &&Told| (f64::from_bits(told.size[0]) - width).abs() + (f64::from_bits(told.size[1]) - height).abs();
        one.given.iter().rev().find(|told| told.size == size).or_else(|| one.given.iter().rev().min_by(|a, b| far(a).total_cmp(&far(b))))
    }

    fn keep_told(&mut self, node: u32, told: Told) {
        let Some(one) = self.telling.iter_mut().find(|one| one.node == node) else { return };
        one.given.retain(|had| had.size != told.size);
        if one.given.len() >= SIZES {
            one.given.remove(0);
        }
        one.given.push(told);
    }
}

impl<'s, S: LayoutSource> Pass<'s, '_, '_, S> {
    /// Keeps a grid's tracks and its items' lines, its tracks placed, when its host asks them.
    pub(super) fn tell_grid(&mut self, frame: &grid::GridFrame<'s>, (width, height): (f64, f64)) {
        let node = self.source_of(frame.node());
        if !self.ws.tells(node) {
            return;
        }
        let axes = [0, 1].map(|axis| {
            let mut all = Vec::new();
            self.each_track(frame, axis, |start, end| {
                all.push([start, end]);
                all.len() < MOST
            });
            all
        });
        let items = self.item_lines(frame).map(|lines| ToldItem { lines, ..ToldItem::default() }).collect();
        let (leading, explicit) = frame.edges();
        self.ws.keep_told(node, Told { size: [width.to_bits(), height.to_bits()], axes, items, leading, explicit, flex: None });
    }

    /// Keeps a flex box's lines and where its items are along them.
    pub(super) fn tell_flex(&mut self, node: u32, (width, height): (f64, f64), lines: Vec<[f64; 2]>, items: Vec<ToldItem>, flex: [bool; 3]) {
        let node = self.source_of(node);
        self.ws.keep_told(node, Told { size: [width.to_bits(), height.to_bits()], axes: [Vec::new(), lines], items, flex: Some(flex), ..Told::default() });
    }
}
