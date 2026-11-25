//! A site's font is untrusted data: a WOFF that claims more than a font is, a table that inflates past its size, a cmap
//! of groups a million code points wide are refused or read at once, and the font cache keeps a quota (the audit of
//! 2026-11-25, M11: a WOFF2 of 463 bytes wrote 256 MiB, a WOFF 1.0 of 194 KB inflated 200 MB, a TrueType of 1.4 KB
//! took 17 s). The C# host's UntrustedFontTests.
use std::time::{Duration, Instant};

fn be16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_be_bytes());
}
fn be32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}

/// A TrueType font of `tables`, in order.
fn sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut font = Vec::new();
    be32(&mut font, 0x0001_0000);
    be16(&mut font, tables.len() as u16);
    be16(&mut font, 64);
    be16(&mut font, 2);
    be16(&mut font, 0);
    let mut offset = 12 + 16 * tables.len();
    for (tag, data) in tables {
        font.extend_from_slice(*tag);
        be32(&mut font, 0);
        be32(&mut font, offset as u32);
        be32(&mut font, data.len() as u32);
        offset += (data.len() + 3) & !3;
    }
    for (_, data) in tables {
        font.extend_from_slice(data);
        font.resize((font.len() + 3) & !3, 0);
    }
    font
}

/// A font whose cmap format 12 has `groups` groups (each `(first, last, glyph)`).
fn font_with_groups(groups: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut head = vec![0u8; 54];
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
    let mut cmap = Vec::new();
    for v in [0u16, 1, 3, 10] {
        be16(&mut cmap, v);
    }
    be32(&mut cmap, 12);
    be16(&mut cmap, 12);
    be16(&mut cmap, 0);
    be32(&mut cmap, 16 + 12 * groups.len() as u32);
    be32(&mut cmap, 0);
    be32(&mut cmap, groups.len() as u32);
    for &(first, last, glyph) in groups {
        be32(&mut cmap, first);
        be32(&mut cmap, last);
        be32(&mut cmap, glyph);
    }
    sfnt(&[(b"cmap", cmap), (b"head", head), (b"hhea", hhea), (b"hmtx", vec![0u8; 4])])
}

#[test]
fn a_cmap_of_wide_groups_is_read_at_once_and_looked_up_as_expanded() {
    // A hundred groups each over every code point: 1.4 KB, 17 s when they were expanded one code point at a time.
    let wide: Vec<(u32, u32, u32)> = (0..100).map(|_| (0, 0x10FFFF, 1)).collect();
    let t = Instant::now();
    let font = lilyframe_compiler::truetype::TrueType::parse(&font_with_groups(&wide)).expect("a font");
    assert!(t.elapsed() < Duration::from_millis(100), "{:?}", t.elapsed());
    assert!(font.has('A' as u32));
    // Sorted groups by halving, overlapping ones as the last group holding the code point says (as expanded in order).
    let sorted = lilyframe_compiler::truetype::TrueType::parse(&font_with_groups(&[(0x41, 0x5A, 10), (0x61, 0x7A, 40)])).unwrap();
    assert_eq!((sorted.glyph('A' as u32), sorted.glyph('Z' as u32), sorted.glyph('a' as u32), sorted.glyph('`' as u32)), (Some(10), Some(35), Some(40), None));
    let overlapping = lilyframe_compiler::truetype::TrueType::parse(&font_with_groups(&[(0x41, 0x5A, 10), (0x45, 0x46, 90)])).unwrap();
    assert_eq!((overlapping.glyph('D' as u32), overlapping.glyph('E' as u32), overlapping.glyph('G' as u32)), (Some(13), Some(90), Some(16)));
    // Past U+10FFFF: nothing.
    let past = lilyframe_compiler::truetype::TrueType::parse(&font_with_groups(&[(0x10FFF0, 0xFFFF_FFFF, 5)])).unwrap();
    assert_eq!((past.glyph(0x10FFFF), past.glyph(0x110000)), (Some(20), None));
}

#[test]
fn a_woff2_that_claims_too_much_is_refused_before_it_is_made() {
    // The audit's bomb: 463 bytes whose stream claims 256 MiB of tables.
    let bomb = include_bytes!("data/bomb-256mib.woff2");
    let t = Instant::now();
    assert!(lilyframe_compiler::woff2::to_sfnt(bomb).is_err());
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    assert_eq!(lilyframe_compiler::woff::decoded_limit(463), 46_300);
    assert_eq!(lilyframe_compiler::woff::decoded_limit(10 << 20), 30 << 20);
}

#[test]
fn a_woff_table_that_inflates_past_its_size_stops_there() {
    // A stream of 1 MiB inflated with a limit of 1,000 bytes: refused once past it, not after.
    let data = vec![7u8; 1 << 20];
    let stream = lilyframe_compiler::zlib::pack_stored(&data);
    assert!(lilyframe_compiler::zlib::zlib(&stream, 1_000).is_err());
    assert_eq!(lilyframe_compiler::zlib::zlib(&stream, 1 << 20).unwrap().len(), 1 << 20);
    // A WOFF 1.0 whose sfnt would pass the limit is refused from its directory: one table that claims 64 MiB.
    let mut woff = Vec::new();
    woff.extend_from_slice(b"wOFF");
    be32(&mut woff, 0x0001_0000);
    be32(&mut woff, 44 + 20 + 8);
    be16(&mut woff, 1);
    be16(&mut woff, 0);
    be32(&mut woff, 12 + 16 + (64 << 20));
    woff.extend_from_slice(&[0u8; 24]);
    woff.extend_from_slice(b"glyf");
    be32(&mut woff, 44 + 20);
    be32(&mut woff, 8);
    be32(&mut woff, 64 << 20);
    be32(&mut woff, 0);
    woff.extend_from_slice(&[0x78, 0x01, 0, 0, 0, 0, 0, 1]);
    assert!(lilyframe_compiler::woff::to_sfnt(&woff).is_err());
}

/// Bits in DEFLATE's order: fields from their low bit, Huffman codes from their high bit.
struct Bits {
    bytes: Vec<u8>,
    used: u32,
}

impl Bits {
    fn bit(&mut self, b: u32) {
        if self.used % 8 == 0 {
            self.bytes.push(0);
        }
        *self.bytes.last_mut().unwrap() |= (b as u8 & 1) << (self.used % 8);
        self.used += 1;
    }
    fn field(&mut self, value: u32, n: u32) {
        (0..n).for_each(|i| self.bit(value >> i));
    }
    fn code(&mut self, code: u32, n: u32) {
        (0..n).rev().for_each(|i| self.bit(code >> i));
    }
}

/// A zlib stream that inflates to 1 + 258 × `copies` bytes: one literal, then copies of 258 at distance 1 (fixed Huffman
/// codes: 13 bits each), as a decompression bomb is made. Its Adler-32 is left wrong: nothing should get that far.
fn deflate_bomb(copies: usize) -> Vec<u8> {
    let mut bits = Bits { bytes: Vec::new(), used: 0 };
    bits.field(1, 1); // the last block
    bits.field(1, 2); // fixed Huffman codes
    bits.code(0x30 + b'A' as u32, 8);
    for _ in 0..copies {
        bits.code(0xC0 + (285 - 280), 8); // length 258
        bits.code(0, 5); // distance 1
    }
    bits.code(0, 7); // end of block
    let mut out = vec![0x78, 0x01];
    out.extend_from_slice(&bits.bytes);
    out.extend_from_slice(&[0, 0, 0, 0]);
    out
}

/// A WOFF 1.0 of one table: `stream` (zlib) said to inflate to `original` bytes.
fn woff1(stream: &[u8], original: u32) -> Vec<u8> {
    let mut woff = Vec::new();
    woff.extend_from_slice(b"wOFF");
    be32(&mut woff, 0x0001_0000);
    be32(&mut woff, (44 + 20 + stream.len()) as u32);
    be16(&mut woff, 1);
    be16(&mut woff, 0);
    be32(&mut woff, 12 + 16 + ((original + 3) & !3));
    woff.extend_from_slice(&[0u8; 24]);
    woff.extend_from_slice(b"glyf");
    be32(&mut woff, 44 + 20);
    be32(&mut woff, stream.len() as u32);
    be32(&mut woff, original);
    be32(&mut woff, 0);
    woff.extend_from_slice(stream);
    woff
}

#[test]
fn a_woff_decompression_bomb_stops_at_its_table_size() {
    // 40,000 copies: 10 MiB inflated from 65 KB, the table said to be 100 KB (under the caps): inflating stops at 100 KB.
    let bomb = deflate_bomb(40_000);
    assert!(lilyframe_compiler::zlib::zlib(&bomb, 20 << 20).is_err(), "its Adler-32 is wrong");
    assert_eq!(lilyframe_compiler::zlib::zlib(&bomb, 100_000).unwrap_err().0, "more than its size");
    let woff = woff1(&bomb, 100_000);
    let t = Instant::now();
    assert!(lilyframe_compiler::woff::to_sfnt(&woff).is_err());
    assert!(t.elapsed() < Duration::from_millis(500), "{:?}", t.elapsed());
    // Just under the ratio: a table of 99 times its file passes the caps (and fails on its Adler-32), one of 101 does not.
    let small = deflate_bomb(400);
    let file = 44 + 20 + small.len();
    let under = woff1(&small, (99 * file - 12 - 16 - 3) as u32);
    let over = woff1(&small, (101 * file) as u32);
    assert!(lilyframe_compiler::woff::sfnt_length(&under).is_some_and(|l| l <= lilyframe_compiler::woff::decoded_limit(under.len()) as u64));
    assert!(lilyframe_compiler::woff::sfnt_length(&over).is_some_and(|l| l > lilyframe_compiler::woff::decoded_limit(over.len()) as u64));
    assert!(lilyframe_compiler::woff::to_sfnt(&over).is_err());
}

#[test]
fn mutated_woffs_and_random_cmaps_are_refused_or_read_quickly() {
    // Seeded: bytes of the bombs and of a font changed at random, a thousand times each; a cmap of random groups.
    struct Seeded(u64);
    impl Seeded {
        fn next(&mut self, below: u64) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 33) % below.max(1)
        }
    }
    let mut random = Seeded(25_11_2026);
    let woff2: &[u8] = include_bytes!("data/bomb-256mib.woff2");
    let woff = woff1(&deflate_bomb(4_000), 1_200_000);
    let font = font_with_groups(&[(0x20, 0x7E, 1), (0xA0, 0xFF, 96)]);
    let t = Instant::now();
    for base in [woff2.to_vec(), woff, font.clone()] {
        for _ in 0..1_000 {
            let mut bytes = base.clone();
            for _ in 0..1 + random.next(8) {
                let at = random.next(bytes.len() as u64) as usize;
                bytes[at] = random.next(256) as u8;
            }
            let _ = lilyframe_compiler::woff2::to_sfnt(&bytes);
            let _ = lilyframe_compiler::woff::to_sfnt(&bytes);
            if let Some(face) = lilyframe_compiler::truetype::TrueType::parse(&bytes) {
                let _ = face.glyph(random.next(0x110000) as u32);
            }
        }
    }
    for _ in 0..200 {
        let groups: Vec<(u32, u32, u32)> = (0..random.next(2_000))
            .map(|_| {
                let first = random.next(0x120000) as u32;
                (first, first.saturating_add(random.next(0x120000) as u32), random.next(u32::MAX as u64) as u32)
            })
            .collect();
        if let Some(face) = lilyframe_compiler::truetype::TrueType::parse(&font_with_groups(&groups)) {
            for _ in 0..100 {
                let _ = face.glyph(random.next(0x110000) as u32);
            }
        }
    }
    assert!(t.elapsed() < Duration::from_secs(30), "{:?}", t.elapsed());
}
