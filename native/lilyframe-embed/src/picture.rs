//! The pictures a view gives: the last whole one, what changed between any two of them, and those the application holds.
//!
//! The page draws on a canvas of its own (`paint`); `Gallery::publish` copies what changed into the front picture, under
//! the view's lock, for as long as that copy takes. A picture held by the application is an `Arc`: the front picture is
//! copied on the first write after, so a held one never changes.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// The longest side of a picture and the most pixels in one (256 MB).
pub const MAX_SIDE: u32 = 16_384;
pub const MAX_PIXELS: u64 = 1 << 26;
/// The most rectangles a frame says (LFE_MAX_DIRTY).
pub const MAX_DIRTY: usize = 8;
/// The changes remembered: an application further behind gets the whole picture.
const HISTORY: usize = 64;
/// The most pictures the application may hold at once, for one view.
pub const MAX_HELD: usize = 4;

/// A rectangle of a picture's pixels, not empty.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn whole(width: u32, height: u32) -> Rect {
        Rect { x: 0, y: 0, width, height }
    }

    fn area(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    fn with(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Rect { x, y, width: right - x, height: bottom - y }
    }

    fn holds(&self, other: &Rect) -> bool {
        self.with(other) == *self
    }
}

/// `rects` said with `most` at most: those inside another left out, then the two whose union wastes the least joined.
pub fn fewer(mut rects: Vec<Rect>, most: usize) -> Vec<Rect> {
    rects.sort_by_key(|r| std::cmp::Reverse(r.area()));
    let mut kept: Vec<Rect> = Vec::with_capacity(rects.len().min(256));
    for r in rects {
        if kept.iter().any(|k| k.holds(&r)) {
            continue;
        }
        // (A page that changes everywhere at once: pairs are tried among a bounded number of rectangles.)
        if kept.len() == 256 {
            let last = kept.last_mut().expect("256 rectangles");
            *last = last.with(&r);
        } else {
            kept.push(r);
        }
    }
    while kept.len() > most.max(1) {
        let mut best = (u64::MAX, 0, 1);
        for i in 0..kept.len() {
            for j in i + 1..kept.len() {
                let waste = kept[i].with(&kept[j]).area().saturating_sub(kept[i].area() + kept[j].area());
                if waste < best.0 {
                    best = (waste, i, j);
                }
            }
        }
        let joined = kept[best.1].with(&kept[best.2]);
        kept.swap_remove(best.2);
        kept.swap_remove(best.1);
        kept.retain(|r| !joined.holds(r));
        kept.push(joined);
    }
    kept
}

/// How a picture's bytes are laid out, as the header's LFE_FORMAT_*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Format {
    Bgra = 0,
    Rgba = 1,
}

/// What an application is told of a picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    pub number: u64,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub dirty: Vec<Rect>,
}

pub struct Gallery {
    pub format: Format,
    width: u32,
    height: u32,
    scale: f32,
    /// The front picture's number; 0 before the first.
    number: u64,
    front: Arc<Vec<u8>>,
    /// What each of the last pictures changed, the oldest first.
    history: VecDeque<(u64, Vec<Rect>)>,
    /// The first picture that can be told as changes from: an earlier `since` gets the whole.
    told_from: u64,
    #[cfg(target_os = "macos")]
    surfaces: crate::surface::Pool,
}

impl Gallery {
    pub fn new(format: Format) -> Gallery {
        Gallery {
            format,
            width: 0,
            height: 0,
            scale: 1.0,
            number: 0,
            front: Arc::new(Vec::new()),
            history: VecDeque::new(),
            told_from: u64::MAX,
            #[cfg(target_os = "macos")]
            surfaces: crate::surface::Pool::default(),
        }
    }

    pub fn number(&self) -> u64 {
        self.number
    }

    /// The canvas, `width` by `height` pixels as 0xAARRGGBB (premultiplied), is a whole picture now: `dirty` is where it
    /// is not the last one published.
    pub fn publish(&mut self, canvas: &[u32], (width, height): (u32, u32), scale: f32, dirty: &[Rect]) {
        let pixels = width as usize * height as usize;
        assert!(canvas.len() >= pixels && pixels > 0, "a canvas smaller than its picture");
        let resized = (width, height) != (self.width, self.height) || scale.to_bits() != self.scale.to_bits();
        let whole = [Rect::whole(width, height)];
        let dirty: &[Rect] = if resized || self.number == 0 { &whole } else { dirty };
        if dirty.is_empty() {
            return;
        }
        self.number += 1;
        if resized || self.told_from == u64::MAX {
            (self.width, self.height, self.scale) = (width, height, scale);
            self.front = Arc::new(vec![0; pixels * 4]);
            self.history.clear();
            self.told_from = self.number;
        } else {
            self.history.push_back((self.number, fewer(dirty.to_vec(), 32)));
            if self.history.len() > HISTORY {
                self.told_from = self.history.pop_front().map_or(self.number, |(n, _)| n);
            }
        }
        let front = Arc::make_mut(&mut self.front);
        for r in dirty {
            for y in r.y..(r.y + r.height).min(height) {
                let at = y as usize * width as usize + r.x as usize;
                let wide = (r.width as usize).min(width as usize - r.x as usize);
                write_row(&canvas[at..at + wide], &mut front[at * 4..(at + wide) * 4], self.format);
            }
        }
    }

    /// The front picture against the one the caller has; None when it has it.
    pub fn told(&self, since: u64) -> Option<Told> {
        if self.number == 0 || since == self.number {
            return None;
        }
        // (A number from another view, or made up: the whole picture.)
        let dirty = if since < self.told_from || since > self.number {
            vec![Rect::whole(self.width, self.height)]
        } else {
            let after = self.history.iter().filter(|(n, _)| *n > since).flat_map(|(_, r)| r.iter().copied()).collect();
            fewer(after, MAX_DIRTY)
        };
        Some(Told { number: self.number, width: self.width, height: self.height, scale: self.scale, dirty })
    }

    pub fn front(&self) -> &Arc<Vec<u8>> {
        &self.front
    }

    /// The front picture in a surface the graphics card reads; None when the system makes none.
    #[cfg(target_os = "macos")]
    pub fn surface(&mut self) -> Option<Arc<crate::surface::Slot>> {
        let mut pool = std::mem::take(&mut self.surfaces);
        let changed = |n| self.told(n).map(|t| t.dirty).unwrap_or_default();
        let slot = pool.take(&self.front, (self.width, self.height), self.number, self.format == Format::Rgba, changed);
        self.surfaces = pool;
        slot
    }

    /// The opacity of the picture at a point in CSS pixels, 0 outside.
    pub fn alpha_at(&self, x: f32, y: f32) -> u8 {
        let (px, py) = ((x * self.scale).floor(), (y * self.scale).floor());
        if self.number == 0 || !(px >= 0.0 && py >= 0.0 && px < self.width as f32 && py < self.height as f32) {
            return 0;
        }
        self.front[(py as usize * self.width as usize + px as usize) * 4 + 3]
    }
}

/// A row of 0xAARRGGBB pixels as bytes of a format.
fn write_row(from: &[u32], to: &mut [u8], format: Format) {
    for (p, out) in from.iter().zip(to.as_chunks_mut::<4>().0) {
        let argb = *p;
        *out = match format {
            Format::Bgra => argb.to_le_bytes(),
            Format::Rgba => ((argb & 0xFF00_FF00) | ((argb >> 16) & 0xFF) | ((argb & 0xFF) << 16)).to_le_bytes(),
        };
    }
}

/// Copies `rects` of a picture whose rows are `width * 4` bytes to memory whose rows are `stride` bytes.
///
/// # Safety
/// `to` is writable for `height` rows of `stride` bytes (the last one `width * 4`), `from` a whole picture apart from it,
/// and every rectangle is within the picture.
pub unsafe fn copy_rects(from: &[u8], (width, height): (u32, u32), to: *mut u8, stride: usize, rects: &[Rect], swap: bool) {
    let row = width as usize * 4;
    debug_assert!(from.len() >= row * height as usize && stride >= row);
    for r in rects {
        let (x, wide) = (r.x as usize * 4, r.width as usize * 4);
        for y in r.y as usize..(r.y + r.height) as usize {
            let source = &from[y * row + x..y * row + x + wide];
            // SAFETY: within the rows the caller vouches for.
            let target = unsafe { to.add(y * stride + x) };
            if swap {
                // SAFETY: as above; four bytes a pixel, wherever they are aligned.
                let target = unsafe { std::slice::from_raw_parts_mut(target, wide) };
                for (s, t) in source.as_chunks::<4>().0.iter().zip(target.as_chunks_mut::<4>().0) {
                    *t = [s[2], s[1], s[0], s[3]];
                }
            } else {
                // SAFETY: as above.
                unsafe { std::ptr::copy_nonoverlapping(source.as_ptr(), target, wide) };
            }
        }
    }
}

// ---- The pictures held by the application, by token. ----

/// Kept only to keep it: a picture's bytes, or its surface, alive and unchanged.
#[allow(dead_code)]
pub enum Held {
    Pixels(Arc<Vec<u8>>),
    #[cfg(target_os = "macos")]
    Surface(Arc<crate::surface::Slot>),
}

/// Kept apart from the views: a picture outlives its view until it is given back.
static HELD: Mutex<Option<HashMap<u64, (u64, Held)>>> = Mutex::new(None);
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

fn held<R>(f: impl FnOnce(&mut HashMap<u64, (u64, Held)>) -> R) -> R {
    f(HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_default())
}

/// How many pictures of a view the application holds.
pub fn held_of(view: u64) -> usize {
    held(|h| h.values().filter(|(v, _)| *v == view).count())
}

pub fn hold(view: u64, picture: Held) -> u64 {
    let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
    held(|h| h.insert(token, (view, picture)));
    token
}

/// False for a token given back already, or never given.
pub fn give_back(token: u64) -> bool {
    // (Dropped out of the lock: freeing a picture takes time.)
    let picture = held(|h| h.remove(&token));
    picture.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn a_picture_is_told_once_then_by_its_changes() {
        let mut g = Gallery::new(Format::Bgra);
        assert_eq!(g.told(0), None);
        let mut canvas = vec![0xFF10_2030u32; 100 * 50];
        g.publish(&canvas, (100, 50), 1.0, &[]);
        let first = g.told(0).expect("a first picture");
        assert_eq!((first.number, first.dirty), (1, vec![Rect::whole(100, 50)]));
        assert_eq!(g.told(1), None);
        assert_eq!(&g.front()[..4], &[0x30, 0x20, 0x10, 0xFF]);

        canvas[5 * 100 + 7] = 0xFFFF_FFFF;
        g.publish(&canvas, (100, 50), 1.0, &[rect(7, 5, 1, 1)]);
        assert_eq!(g.told(1).expect("newer").dirty, vec![rect(7, 5, 1, 1)]);
        assert_eq!(g.told(0).expect("newer").dirty, vec![Rect::whole(100, 50)]);
        assert_eq!(g.told(99).expect("a made up number").dirty, vec![Rect::whole(100, 50)]);
        // Nothing changed: no new picture.
        g.publish(&canvas, (100, 50), 1.0, &[]);
        assert_eq!(g.number(), 2);
        // Another size: the whole.
        g.publish(&canvas, (50, 100), 1.0, &[]);
        assert_eq!(g.told(2).expect("resized").dirty, vec![Rect::whole(50, 100)]);
    }

    #[test]
    fn a_held_picture_does_not_change() {
        let mut g = Gallery::new(Format::Rgba);
        g.publish(&[0xFF00_00FF; 4], (2, 2), 1.0, &[]);
        let held = g.front().clone();
        g.publish(&[0xFFFF_0000; 4], (2, 2), 1.0, &[Rect::whole(2, 2)]);
        assert_eq!(&held[..4], &[0x00, 0x00, 0xFF, 0xFF]);
        assert_eq!(&g.front()[..4], &[0xFF, 0x00, 0x00, 0xFF]);
    }

    #[test]
    fn too_far_behind_is_the_whole_picture() {
        let mut g = Gallery::new(Format::Bgra);
        let canvas = [0u32; 16];
        g.publish(&canvas, (4, 4), 1.0, &[]);
        for _ in 0..HISTORY + 5 {
            g.publish(&canvas, (4, 4), 1.0, &[rect(1, 1, 1, 1)]);
        }
        assert_eq!(g.told(1).expect("newer").dirty, vec![Rect::whole(4, 4)]);
        assert_eq!(g.told(g.number() - 1).expect("newer").dirty, vec![rect(1, 1, 1, 1)]);
        assert_eq!(g.told(g.number() - HISTORY as u64).expect("newer").dirty, vec![rect(1, 1, 1, 1)]);
    }

    #[test]
    fn rectangles_are_joined_and_cover_what_they_were() {
        let many: Vec<Rect> = (0..400).map(|i| rect((i * 37) % 500, (i * 91) % 700, 1 + i % 9, 1 + i % 5)).collect();
        let few = fewer(many.clone(), MAX_DIRTY);
        assert!(!few.is_empty() && few.len() <= MAX_DIRTY);
        for r in &many {
            for (x, y) in [(r.x, r.y), (r.x + r.width - 1, r.y + r.height - 1)] {
                assert!(few.iter().any(|f| x >= f.x && x < f.x + f.width && y >= f.y && y < f.y + f.height), "{r:?} lost");
            }
        }
        assert_eq!(fewer(vec![rect(0, 0, 10, 10), rect(2, 2, 3, 3)], 8), vec![rect(0, 0, 10, 10)]);
        assert_eq!(fewer(vec![rect(3, 3, 2, 2), rect(3, 3, 2, 2)], 1), vec![rect(3, 3, 2, 2)]);
    }

    #[test]
    fn the_opacity_at_a_point() {
        let mut g = Gallery::new(Format::Bgra);
        assert_eq!(g.alpha_at(0.0, 0.0), 0);
        g.publish(&[0x8000_0000, 0, 0, 0xFF00_0000], (2, 2), 2.0, &[]);
        assert_eq!((g.alpha_at(0.0, 0.0), g.alpha_at(0.5, 0.0), g.alpha_at(0.9, 0.9)), (0x80, 0, 0xFF));
        assert_eq!((g.alpha_at(-0.1, 0.0), g.alpha_at(1.0, 0.0), g.alpha_at(f32::NAN, 0.0)), (0, 0, 0));
    }
}
