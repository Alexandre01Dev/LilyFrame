//! The hash tables a page's compilation asks at each rule and each element: a hash in a few multiplications instead of
//! the standard one's SipHash, a tenth of compiling GitHub's page. Its seed is the process's own, as the standard one's:
//! a page cannot choose names that fall together.
use std::hash::{BuildHasher, Hasher};
use std::sync::OnceLock;

pub type HashMap<K, V> = std::collections::HashMap<K, V, Seeded>;
pub type HashSet<K> = std::collections::HashSet<K, Seeded>;

#[derive(Clone, Copy)]
pub struct Seeded(u64);

impl Default for Seeded {
    fn default() -> Seeded {
        static SEED: OnceLock<u64> = OnceLock::new();
        Seeded(*SEED.get_or_init(|| std::collections::hash_map::RandomState::new().hash_one(0u8)))
    }
}

impl BuildHasher for Seeded {
    type Hasher = Fast;
    fn build_hasher(&self) -> Fast {
        Fast(self.0)
    }
}

pub struct Fast(u64);

impl Fast {
    /// The product's two halves folded: each bit of the word reaches all of the hash.
    #[inline]
    fn mix(&mut self, word: u64) {
        let product = u128::from(self.0 ^ word) * 0x9E37_79B9_7F4A_7C15_u128;
        self.0 = product as u64 ^ (product >> 64) as u64;
    }
}

impl Hasher for Fast {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let n = bytes.len();
        let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
        let half = |at: usize| u64::from(u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()));
        match n {
            0 => {}
            1..=3 => self.mix(u64::from(bytes[0]) | u64::from(bytes[n / 2]) << 8 | u64::from(bytes[n - 1]) << 16),
            4..=7 => self.mix(half(0) | half(n - 4) << 32),
            _ => {
                let mut at = 0;
                while at + 8 < n {
                    self.mix(word(at));
                    at += 8;
                }
                // (The last eight, some of them again.)
                self.mix(word(n - 8));
            }
        }
        self.mix(n as u64);
    }
    #[inline]
    fn write_u8(&mut self, v: u8) {
        self.mix(v.into());
    }
    #[inline]
    fn write_u32(&mut self, v: u32) {
        self.mix(v.into());
    }
    #[inline]
    fn write_i32(&mut self, v: i32) {
        self.mix(v as u32 as u64);
    }
    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.mix(v);
    }
    #[inline]
    fn write_usize(&mut self, v: usize) {
        self.mix(v as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_alike_fall_apart() {
        let of = |s: &str| Seeded::default().hash_one(s);
        let mut names: Vec<String> = (0..20_000).map(|i| format!("Box-sc-{i:x}")).collect();
        names.extend((0..64).map(|n| "\0".repeat(n)));
        names.extend((0..64).map(|n| "a".repeat(n)));
        assert_eq!(of("Box-sc-1f"), of(&names[0x1f]));
        let all: HashSet<u64> = names.iter().map(|n| of(n)).collect();
        // (The empty name is in twice.)
        assert_eq!(all.len(), names.len() - 1);
        // What a table reads of a hash: its low bits for the place, its high ones for the tag.
        for shift in [0, 57] {
            let mut places = [0u32; 128];
            names.iter().for_each(|n| places[(of(n) >> shift) as usize & 127] += 1);
            assert!(places.iter().all(|&n| (80..=260).contains(&n)), "{places:?}");
        }
    }
}
