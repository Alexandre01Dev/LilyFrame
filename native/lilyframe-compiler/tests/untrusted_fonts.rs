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
