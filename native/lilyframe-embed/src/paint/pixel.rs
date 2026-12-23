//! Pixels and areas. A pixel is premultiplied 0xAARRGGBB, each channel at most its alpha. A blend gives what a GPU writes
//! into a target of eight bits: the exact result, rounded once to the nearest level.

/// An area of pixels, `[x0, y0, x1, y1)`; empty when an end is not past its start.
pub type Area = [i32; 4];

pub const NOWHERE: Area = [0; 4];

/// No coordinate goes further from zero than this: sums of a few of them stay well within an `i32`.
const FAR: i32 = 1 << 24;

pub fn is_empty(a: &Area) -> bool {
    a[2] <= a[0] || a[3] <= a[1]
}

/// What two areas share, if they do.
pub fn meet(a: &Area, b: &Area) -> Option<Area> {
    let c = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    (!is_empty(&c)).then_some(c)
}

/// The area around two (an empty one does not count).
pub fn join(a: &Area, b: &Area) -> Area {
    match (is_empty(a), is_empty(b)) {
        (true, true) => NOWHERE,
        (true, false) => *b,
        (false, true) => *a,
        _ => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
    }
}

/// An area moved, then grown on each side.
pub fn moved(a: &Area, (dx, dy): (i32, i32), grown: i32) -> Area {
    if is_empty(a) {
        return NOWHERE;
    }
    let at = |v: i32, d: i32, g: i32| v.saturating_add(d).saturating_add(g).clamp(-FAR, FAR);
    [at(a[0], dx, -grown), at(a[1], dy, -grown), at(a[2], dx, grown), at(a[3], dy, grown)]
}

pub fn pixels_in(a: &Area) -> u64 {
    if is_empty(a) { 0 } else { (i64::from(a[2]) - i64::from(a[0])) as u64 * (i64::from(a[3]) - i64::from(a[1])) as u64 }
}

/// A coordinate as whole pixels (nothing for what is not a number).
pub fn whole(v: f64) -> i32 {
    v.clamp(-f64::from(FAR), f64::from(FAR)) as i32
}

const LANES: u32 = 0x00FF_00FF;
const HALVES: u32 = 0x0080_0080;

/// Each channel times `k` / 255.
#[inline(always)]
pub fn scaled(p: u32, k: u32) -> u32 {
    // (Two channels at a time, sixteen bits each: at most 255 * 255 + 128 + 254. Adding its own high byte divides by 255,
    // rounded exactly.)
    let rb = (p & LANES) * k + HALVES;
    let ag = ((p >> 8) & LANES) * k + HALVES;
    ((rb + ((rb >> 8) & LANES)) >> 8) & LANES | (ag + ((ag >> 8) & LANES)) & !LANES
}

/// From `under` towards `color` by `k` / 255: an opaque colour laid over it at that alpha.
#[inline(always)]
pub fn mixed(under: u32, color: u32, k: u32) -> u32 {
    let left = 255 - k;
    let rb = (color & LANES) * k + (under & LANES) * left + HALVES;
    let ag = ((color >> 8) & LANES) * k + ((under >> 8) & LANES) * left + HALVES;
    ((rb + ((rb >> 8) & LANES)) >> 8) & LANES | (ag + ((ag >> 8) & LANES)) & !LANES
}

/// A share of 1 as `blended` takes it.
pub const ONE: u32 = 1 << 16;

/// An alpha (0 to 1) as `blended` takes it.
#[inline(always)]
pub fn share(a: f32) -> u32 {
    ((a * 65536.0 + 0.5) as u32).min(ONE)
}

/// `mixed` by a finer share, `k` / 65536.
#[inline(always)]
pub fn blended(under: u32, color: u32, k: u32) -> u32 {
    let (k, left) = (u64::from(k), u64::from(ONE - k));
    // (Two channels, 32 bits each: at most 255 * 65536 + 32768.)
    let low = |p: u32| u64::from(p & 0xFF) | u64::from(p & 0x00FF_0000) << 16;
    let high = |p: u32| u64::from((p >> 8) & 0xFF) | u64::from(p & 0xFF00_0000) << 8;
    let half = 0x0000_8000_0000_8000u64;
    let rb = (low(color) * k + low(under) * left + half) >> 16;
    let ag = (high(color) * k + high(under) * left + half) >> 16;
    (rb & 0xFF) as u32 | ((rb >> 16) & 0x00FF_0000) as u32 | ((ag & 0xFF) as u32) << 8 | ((ag >> 8) & 0xFF00_0000) as u32
}

/// A premultiplied picture's pixel over another.
#[inline(always)]
pub fn over(under: u32, p: u32) -> u32 {
    // (No channel passes 255: each of `p`'s is at most its alpha.)
    p.wrapping_add(scaled(under, 255 - (p >> 24)))
}

/// A premultiplied pixel at `k` / 255 over another, rounded once.
#[inline(always)]
pub fn over_at(under: u32, p: u32, k: u32) -> u32 {
    let left = 65025 - (p >> 24) * k;
    let ch = |shift: u32| {
        let v = ((p >> shift) & 0xFF) * k * 255 + ((under >> shift) & 0xFF) * left;
        ((v + 32512) / 65025) << shift
    };
    ch(0) | ch(8) | ch(16) | ch(24)
}

/// The channels, 0 to 255: blue, green, red, alpha.
#[inline(always)]
pub fn channels(p: u32) -> [f32; 4] {
    [(p & 0xFF) as f32, ((p >> 8) & 0xFF) as f32, ((p >> 16) & 0xFF) as f32, (p >> 24) as f32]
}

/// Channels back into a pixel, rounded.
#[inline(always)]
pub fn packed(c: [f32; 4]) -> u32 {
    let ch = |v: f32| ((v + 0.5) as u32).min(255);
    ch(c[0]) | ch(c[1]) << 8 | ch(c[2]) << 16 | ch(c[3]) << 24
}

/// A colour (blue, green, red, 255; not rounded) laid over a pixel, each channel at its own alpha.
#[inline(always)]
pub fn laid(under: u32, color: [f32; 4], alpha: [f32; 4]) -> u32 {
    let d = channels(under);
    packed(std::array::from_fn(|i| color[i] * alpha[i] + d[i] * (1.0 - alpha[i])))
}

/// A colour an item is drawn in.
#[derive(Clone, Copy, Debug)]
pub struct Ink {
    /// Straight 0xRRGGBBAA.
    pub rgba: u32,
    /// The colour as an opaque pixel.
    pub solid: u32,
    /// Blue, green, red, 255.
    pub color: [f32; 4],
    /// 0 to 1.
    pub alpha: f32,
}

impl Ink {
    pub fn new(rgba: u32) -> Ink {
        let solid = rgba >> 8 | 0xFF00_0000;
        Ink { rgba, solid, color: channels(solid), alpha: (rgba & 0xFF) as f32 / 255.0 }
    }

    /// Fills a run of pixels with it.
    pub fn fill(&self, run: &mut [u32]) {
        match self.rgba & 0xFF {
            0 => {}
            255 => run.fill(self.solid),
            k => run.iter_mut().for_each(|p| *p = mixed(*p, self.solid, k)),
        }
    }
}

/// Pixels drawn into: those of `rect`, a row after another.
pub struct Target<'t> {
    pub rect: Area,
    pub px: &'t mut [u32],
}

/// Pixels read.
#[derive(Clone, Copy)]
pub struct View<'t> {
    pub rect: Area,
    pub px: &'t [u32],
}

/// Where the pixels `x0..x1` of row `y` are in an area's; none unless it holds them all.
fn run_of(rect: &Area, y: i32, x0: i32, x1: i32) -> Option<std::ops::Range<usize>> {
    if y < rect[1] || y >= rect[3] || x0 < rect[0] || x1 > rect[2] || x1 < x0 {
        return None;
    }
    let from = (y - rect[1]) as usize * (rect[2] - rect[0]) as usize + (x0 - rect[0]) as usize;
    Some(from..from + (x1 - x0) as usize)
}

impl Target<'_> {
    pub fn row(&mut self, y: i32, x0: i32, x1: i32) -> Option<&mut [u32]> {
        self.px.get_mut(run_of(&self.rect, y, x0, x1)?)
    }

    pub fn view(&self) -> View<'_> {
        View { rect: self.rect, px: self.px }
    }
}

impl<'t> View<'t> {
    pub fn row(&self, y: i32, x0: i32, x1: i32) -> Option<&'t [u32]> {
        self.px.get(run_of(&self.rect, y, x0, x1)?)
    }
}

/// A picture of its own.
pub struct Picture {
    pub rect: Area,
    pub px: Vec<u32>,
}

impl Picture {
    pub fn target(&mut self) -> Target<'_> {
        Target { rect: self.rect, px: &mut self.px }
    }

    pub fn view(&self) -> View<'_> {
        View { rect: self.rect, px: &self.px }
    }
}

/// The most pixels of spare targets kept between two uses.
const SPARE: usize = 1 << 23;

/// What a thread draws with, kept from a frame to the next: targets to use again and its tables.
#[derive(Default)]
pub struct Scratch {
    spare: Vec<Vec<u32>>,
    pub glyph: super::raster::GlyphShares,
    pub image: super::raster::ImageLines,
    /// The pixels of all the pictures asked for, and of the largest one.
    #[cfg(test)]
    pub asked: (u64, u64),
}

impl Scratch {
    /// A transparent picture.
    pub fn picture(&mut self, rect: Area) -> Picture {
        let n = pixels_in(&rect) as usize;
        #[cfg(test)]
        (self.asked = (self.asked.0 + n as u64, self.asked.1.max(n as u64)));
        // The smallest spare one that holds it, not far larger; or a new one (its pages come zeroed from the system).
        let fits = |v: &Vec<u32>| v.capacity() >= n && v.capacity() / 4 <= n.max(1024);
        let at = (0..self.spare.len()).filter(|&i| fits(&self.spare[i])).min_by_key(|&i| self.spare[i].capacity());
        let px = match at {
            Some(at) => {
                let mut px = self.spare.swap_remove(at);
                px.clear();
                px.resize(n, 0);
                px
            }
            None => vec![0; n],
        };
        Picture { rect, px }
    }

    pub fn give_back(&mut self, picture: Picture) {
        self.spare.push(picture.px);
        while self.spare.len() > 16 || self.spare.iter().map(Vec::capacity).sum::<usize>() > SPARE {
            self.spare.remove(0);
        }
    }
}
