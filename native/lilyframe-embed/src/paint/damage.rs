// Copied from native/froglight/src/damage.rs, so that neither crate waits for the other: a fault mended here is mended there.
// (Here `changed` first sets aside what the two frames begin and end with.)

//! What the CPU renderer draws again between two frames: the pixels of the quads one frame has and the other has not
//! (Chromium's DamageTracker, cc/trees/damage_tracker.cc, does the same with layers: the union of the rectangles of what
//! moved, appeared, went or changed; here each quad is one).
//!
//! A frame's quads are drawn in order over white. Each is `Mark`ed by what it paints (its bytes, its clip's, its
//! matrix's, its shape's, its layer's alpha and colour matrix folded in, its texture's number: a texture's pixels never
//! change under one number) and the pixels it may touch. Outside the areas of the marks the two frames do not share,
//! the same quads touch each pixel; drawn in the same order, they leave the same colour. So only those areas are drawn
//! again, every quad that reaches them cut to them. When the quads the frames share are not in the same order, all of
//! it is.

use std::collections::{HashMap, VecDeque};

/// One quad as drawn: what it paints, and the pixels it may touch (`[x0, y0, x1, y1)`, device pixels, in the frame).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Mark {
    pub key: u64,
    pub area: [i32; 4],
}

/// A tile's side: the areas are drawn again as rectangles of whole tiles.
pub const TILE: i32 = 32;

/// The areas to draw again so that a frame showing `before` shows `now`: those of the marks one has and the other has
/// not. None: all of the frame (the marks both have are not in the same order).
pub fn changed(before: &[Mark], now: &[Mark]) -> Option<Vec<[i32; 4]>> {
    // (What the two begin and end with alike is in order: most of a page, most of the time.)
    let same = before.iter().zip(now).take_while(|(a, b)| a == b).count();
    let (before, now) = (&before[same..], &now[same..]);
    let same = before.iter().rev().zip(now.iter().rev()).take_while(|(a, b)| a == b).count();
    let (before, now) = (&before[..before.len() - same], &now[..now.len() - same]);
    let mut left: HashMap<Mark, VecDeque<usize>> = HashMap::with_capacity(before.len());
    for (i, m) in before.iter().enumerate() {
        left.entry(*m).or_default().push_back(i);
    }
    let mut areas = Vec::new();
    let mut last: Option<usize> = None;
    for m in now {
        match left.get_mut(m).and_then(|q| q.pop_front()) {
            Some(i) => {
                if last.is_some_and(|l| i < l) {
                    return None;
                }
                last = Some(i);
            }
            None => areas.push(m.area),
        }
    }
    for (m, q) in left {
        areas.extend(q.iter().map(|_| m.area));
    }
    Some(areas)
}

/// The tiles the areas touch, as rectangles: each row's runs of tiles, a run joined to the one above it when they span
/// the same columns. One rectangle of the whole frame once they touch 60 % of its tiles; none for no area.
pub fn tiles(areas: &[[i32; 4]], w: i32, h: i32) -> Vec<[i32; 4]> {
    if w <= 0 || h <= 0 {
        return Vec::new();
    }
    let (tw, th) = ((w + TILE - 1) / TILE, (h + TILE - 1) / TILE);
    let mut on = vec![false; (tw * th) as usize];
    for a in areas {
        let (x0, y0, x1, y1) = (a[0].max(0), a[1].max(0), a[2].min(w), a[3].min(h));
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        for ty in y0 / TILE..=(y1 - 1) / TILE {
            for tx in x0 / TILE..=(x1 - 1) / TILE {
                on[(ty * tw + tx) as usize] = true;
            }
        }
    }
    let count = on.iter().filter(|&&t| t).count();
    if count == 0 {
        return Vec::new();
    }
    if count * 10 >= on.len() * 6 {
        return vec![[0, 0, w, h]];
    }
    let mut rects: Vec<[i32; 4]> = Vec::new();
    let mut above: Vec<usize> = Vec::new();
    for ty in 0..th {
        let mut runs = Vec::new();
        let mut tx = 0;
        while tx < tw {
            if !on[(ty * tw + tx) as usize] {
                tx += 1;
                continue;
            }
            let start = tx;
            while tx < tw && on[(ty * tw + tx) as usize] {
                tx += 1;
            }
            let (x0, x1) = (start * TILE, (tx * TILE).min(w));
            let (y0, y1) = (ty * TILE, ((ty + 1) * TILE).min(h));
            match above.iter().find(|&&i| rects[i][0] == x0 && rects[i][2] == x1) {
                Some(&i) => {
                    rects[i][3] = y1;
                    runs.push(i);
                }
                None => {
                    rects.push([x0, y0, x1, y1]);
                    runs.push(rects.len() - 1);
                }
            }
        }
        above = runs;
    }
    rects
}

/// Whether two areas share a pixel.
pub fn overlap(a: &[i32; 4], b: &[i32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// A hash of plain bytes, eight at a time (`picture_key`'s), each part's length first.
pub struct Key(u64);

impl Key {
    pub fn new() -> Key {
        Key(0xcbf2_9ce4_8422_2325)
    }

    pub fn eat(&mut self, data: &[u8]) {
        let mut h = (self.0 ^ data.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        let (words, rest) = data.as_chunks::<8>();
        for w in words {
            h = (h ^ u64::from_le_bytes(*w)).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        }
        for &b in rest {
            h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
        self.0 = h;
    }

    /// Plain data as its bytes (the draw list's: repr(C), 4-byte fields, no padding).
    pub fn eat_plain<T: Copy>(&mut self, value: &T) {
        // SAFETY: T is plain numbers with no padding (Item, Shape, arrays of u32, f32, i32, u64 or f64): read as bytes.
        let bytes = unsafe { std::slice::from_raw_parts(value as *const T as *const u8, std::mem::size_of::<T>()) };
        self.eat(bytes);
    }

    pub fn done(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(key: u64, x: i32, y: i32) -> Mark {
        Mark { key, area: [x, y, x + 10, y + 10] }
    }

    #[test]
    fn the_same_quads_change_nothing() {
        let a = [m(1, 0, 0), m(2, 20, 0), m(3, 40, 0)];
        assert_eq!(changed(&a, &a), Some(vec![]));
    }

    #[test]
    fn a_quad_changed_gives_its_area_before_and_after() {
        let before = [m(1, 0, 0), m(2, 20, 0), m(3, 40, 0)];
        let now = [m(1, 0, 0), m(2, 25, 5), m(3, 40, 0)];
        let mut got = changed(&before, &now).unwrap();
        got.sort();
        assert_eq!(got, vec![[20, 0, 30, 10], [25, 5, 35, 15]]);
    }

    #[test]
    fn a_quad_added_or_gone_gives_its_area_alone() {
        let before = [m(1, 0, 0), m(3, 40, 0)];
        let now = [m(1, 0, 0), m(2, 20, 0), m(3, 40, 0)];
        assert_eq!(changed(&before, &now), Some(vec![[20, 0, 30, 10]]));
        assert_eq!(changed(&now, &before), Some(vec![[20, 0, 30, 10]]));
    }

    #[test]
    fn quads_kept_in_another_order_ask_for_all() {
        let before = [m(1, 0, 0), m(2, 5, 5)];
        let now = [m(2, 5, 5), m(1, 0, 0)];
        assert_eq!(changed(&before, &now), None);
    }

    #[test]
    fn twin_quads_are_matched_in_order() {
        let before = [m(1, 0, 0), m(1, 0, 0), m(2, 30, 0)];
        let now = [m(1, 0, 0), m(2, 30, 0)];
        assert_eq!(changed(&before, &now), Some(vec![[0, 0, 10, 10]]));
    }

    #[test]
    fn areas_become_whole_tiles_joined_down_and_across() {
        // Two areas in the first tile column, one below the other, and one far right.
        let got = tiles(&[[1, 1, 5, 5], [3, 40, 6, 50], [100, 2, 101, 3]], 320, 320);
        assert_eq!(got, vec![[0, 0, 32, 64], [96, 0, 128, 32]]);
        // A run across two tiles; the frame's edge cuts the last tile.
        assert_eq!(tiles(&[[30, 0, 40, 1]], 50, 320), vec![[0, 0, 50, 32]]);
    }

    #[test]
    fn most_of_the_frame_is_all_of_it_and_nothing_is_none() {
        assert_eq!(tiles(&[[0, 0, 64, 32], [0, 32, 32, 64]], 64, 64), vec![[0, 0, 64, 64]], "3 tiles of 4");
        assert_eq!(tiles(&[[0, 0, 64, 32]], 64, 64), vec![[0, 0, 64, 32]], "2 tiles of 4");
        assert_eq!(tiles(&[], 64, 64), Vec::<[i32; 4]>::new());
        assert_eq!(tiles(&[[-20, -20, -1, -1], [64, 64, 80, 80]], 64, 64), Vec::<[i32; 4]>::new());
    }

    #[test]
    fn areas_overlap_only_when_they_share_a_pixel() {
        assert!(overlap(&[0, 0, 10, 10], &[9, 9, 20, 20]));
        assert!(!overlap(&[0, 0, 10, 10], &[10, 0, 20, 10]));
        assert!(!overlap(&[0, 0, 10, 10], &[0, 10, 10, 20]));
    }
}
