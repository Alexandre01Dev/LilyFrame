//! Hash tables by number: `std`'s, with a hasher that costs one multiplication for each number of the key.

use std::collections::HashMap;

/// Tables by a number this program gives out itself (a node id, a handle, a face, a texture) or a few of them, never by
/// text a page chooses. Hashed by a multiply (rustc's FxHash) rather than SipHash: each DOM call and each walk looks nodes up,
/// and SipHash was a tenth of worst's hover.
pub type IdMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<IdHasher>>;
pub type IdSet<K> = std::collections::HashSet<K, std::hash::BuildHasherDefault<IdHasher>>;

#[derive(Clone, Copy, Default)]
pub struct IdHasher(u64);

impl std::hash::Hasher for IdHasher {
    fn finish(&self) -> u64 {
        // (The product's high bits hold all of the number's: turned down to the low ones the table's slot is taken from.)
        self.0.rotate_left(26)
    }
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(b));
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = self.0.wrapping_add(n).wrapping_mul(0xf135_7aea_2e62_a9c5);
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }
    fn write_i32(&mut self, n: i32) {
        self.write_u64(u64::from(n as u32));
    }
    fn write_i64(&mut self, n: i64) {
        self.write_u64(n as u64);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{BuildHasher, BuildHasherDefault};

    /// Faces, letters and quarters of a pixel, as a text's glyphs are looked up: close numbers fall in slots apart.
    #[test]
    fn close_keys_do_not_fall_in_the_same_slots() {
        let hasher = BuildHasherDefault::<IdHasher>::default();
        let mut slots = IdSet::default();
        let mut keys = 0;
        for face in 0..16i32 {
            for letter in 32..160u32 {
                for quarter in 0..4i32 {
                    slots.insert((hasher.hash_one((face, letter, quarter)) & 0xffff) as i32);
                    keys += 1;
                }
            }
        }
        // (8,192 keys thrown at random in 65,536 slots fill about 7,700 of them.)
        assert!(slots.len() > 6_500, "{} slots for {keys} keys", slots.len());
    }
}
