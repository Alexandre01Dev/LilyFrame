//! What a picture holds, square by square, in a few words: a hash of each of its tiles. Of a picture written over another of
//! its size (an animated drawing as large as the window, where a line moves), only the tiles that differ go to the GPU.
//! animejs.com's was sent whole at each frame, 4 MB each.

use std::hash::{BuildHasher, Hasher};

/// A tile's side, in pixels.
const SIDE: usize = 64;

static WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(cfg!(windows));

/// The host writes a part of a texture alone: the pictures that change have their tiles looked at.
pub fn want() {
    WANTED.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn wanted() -> bool {
    WANTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The hashes of an RGBA picture's tiles, row by row; none for one whose pixels are not of that size.
pub fn hashes(width: u32, height: u32, rgba: &[u8]) -> Vec<u64> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || w.checked_mul(h).and_then(|n| n.checked_mul(4)) != Some(rgba.len()) {
        return Vec::new();
    }
    let seeded = lilyframe_compiler::fast::Seeded::default();
    let mut all = Vec::with_capacity(w.div_ceil(SIDE) * h.div_ceil(SIDE));
    for rows in rgba.chunks(w * 4 * SIDE) {
        let mut row_of_tiles: Vec<_> = (0..w.div_ceil(SIDE)).map(|_| seeded.build_hasher()).collect();
        // (Most of a large drawing is clear, and that is quicker seen than hashed: all these rows, a row, a part of one.)
        let clear = blank(rows);
        for row in rows.chunks_exact(w * 4) {
            let clear = clear || blank(row);
            for (tile, part) in row_of_tiles.iter_mut().zip(row.chunks(SIDE * 4)) {
                if clear || blank(part) {
                    tile.write_u64(part.len() as u64);
                } else {
                    tile.write(part);
                }
            }
        }
        all.extend(row_of_tiles.iter().map(Hasher::finish));
    }
    all
}

/// Whether all of them are zero: the first is, and each is the one before it. (A comparison of memory is the system's own,
/// quick in a build made small too, where a look at each byte is not.)
fn blank(bytes: &[u8]) -> bool {
    match bytes {
        [] => true,
        [first, rest @ ..] => *first == 0 && *rest == bytes[..rest.len()],
    }
}

/// A part of a picture: its left, its top, its width and its height, in pixels.
pub type Part = (u32, u32, u32, u32);

/// The parts of a picture `width` × `height` whose tiles are not those of the one `before` it, of the same size: runs of
/// tiles, one under the other joined. None when the one before is not known, or when it is as well sent whole.
pub fn changed(width: u32, height: u32, before: &[u64], now: &[u64]) -> Option<Vec<Part>> {
    let side = SIDE as u32;
    let across = width.div_ceil(side) as usize;
    if now.is_empty() || before.len() != now.len() || now.len() != across * height.div_ceil(side) as usize {
        return None;
    }
    if before.iter().zip(now).filter(|(b, n)| b != n).count() * 3 > now.len() * 2 {
        return None;
    }
    let mut parts: Vec<Part> = Vec::new();
    for (row, (before, now)) in before.chunks(across).zip(now.chunks(across)).enumerate() {
        let (top, mut at) = (row as u32 * side, 0);
        let rows = side.min(height - top);
        while at < across {
            let run = before[at..].iter().zip(&now[at..]).take_while(|(b, n)| b != n).count();
            if run > 0 {
                let left = at as u32 * side;
                let wide = (run as u32 * side).min(width - left);
                match parts.iter_mut().find(|p| p.0 == left && p.2 == wide && p.1 + p.3 == top) {
                    Some(above) => above.3 += rows,
                    None => parts.push((left, top, wide, rows)),
                }
            }
            at += run.max(1);
        }
    }
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever changes, writing the parts that did over the picture before gives the one after.
    #[test]
    fn the_changed_parts_written_over_the_picture_before_give_the_one_after() {
        let mut seed = 11_u32;
        let mut next = |most: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % most
        };
        for _ in 0..60 {
            let (w, h) = (1 + next(300), 1 + next(300));
            let mut shown: Vec<u8> = (0..w * h * 4).map(|_| next(256) as u8).collect();
            let mut after = shown.clone();
            for _ in 0..next(5) {
                let at = next(w * h * 4) as usize;
                after[at] = after[at].wrapping_add(1);
            }
            let (before, now) = (hashes(w, h, &shown), hashes(w, h, &after));
            let Some(parts) = changed(w, h, &before, &now) else { continue };
            assert_eq!(parts.is_empty(), shown == after);
            for (x, y, wide, high) in parts {
                assert!(x + wide <= w && y + high <= h);
                for row in y..y + high {
                    let from = ((row * w + x) * 4) as usize;
                    let to = from + (wide * 4) as usize;
                    shown[from..to].copy_from_slice(&after[from..to]);
                }
            }
            assert!(shown == after, "{w}x{h}");
        }
    }

    #[test]
    fn one_byte_anywhere_is_not_blank() {
        assert!(blank(&[]) && blank(&[0]) && !blank(&[1]) && !blank(&[1; 300]));
        for len in [2, 7, 256, 300] {
            assert!(blank(&vec![0; len]));
            for at in 0..len {
                let mut bytes = vec![0; len];
                bytes[at] = 1;
                assert!(!blank(&bytes), "{at} of {len}");
            }
        }
    }

    #[test]
    fn runs_of_tiles_are_joined_and_a_picture_all_new_is_sent_whole() {
        let blank = vec![0u8; 256 * 256 * 4];
        let mut drawn = blank.clone();
        for (x, y) in [(70, 70), (130, 70), (70, 130), (130, 130), (0, 250)] {
            drawn[(y * 256 + x) * 4] = 9;
        }
        let (before, now) = (hashes(256, 256, &blank), hashes(256, 256, &drawn));
        assert_eq!(changed(256, 256, &before, &now), Some(vec![(64, 64, 128, 128), (0, 192, 64, 64)]));
        assert_eq!(changed(256, 256, &before, &before), Some(Vec::new()));
        assert_eq!(changed(256, 256, &before, &hashes(256, 256, &vec![1u8; 256 * 256 * 4])), None, "all of it changed");
        assert_eq!(changed(256, 256, &[], &now), None, "what was there is not known");
        assert!(hashes(256, 255, &blank).is_empty(), "pixels of another size");
    }
}
