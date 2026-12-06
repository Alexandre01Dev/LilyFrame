//! WOFF 2.0 fonts decoded against the TrueType files they were made from: KaTeX's twenty fonts (TrueType, WOFF and
//! WOFF 2.0 of each, as KaTeX ships them), when they are on this machine. Every glyph's outline (contours, points,
//! instructions, components, bounding box) is the original's, every other table the original's bytes, and the font's
//! checksums hold. The C# WoffTests decode the same files to the same bytes (the FNV-1a below).
use lilyframe_compiler::woff2::to_sfnt;
use std::collections::BTreeMap;

const KATEX: &str = r"C:\Users\Alexandre\RiderProjects\VsCompiled\node_modules\katex\dist\fonts";

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

/// An sfnt's tables by tag.
fn tables(sfnt: &[u8]) -> BTreeMap<String, &[u8]> {
    (0..be16(sfnt, 4) as usize)
        .map(|i| {
            let r = 12 + 16 * i;
            let (offset, length) = (be32(sfnt, r + 8) as usize, be32(sfnt, r + 12) as usize);
            (String::from_utf8_lossy(&sfnt[r..r + 4]).into_owned(), &sfnt[offset..offset + length])
        })
        .collect()
}

#[derive(Debug, PartialEq)]
enum Glyph {
    Empty,
    Simple { bbox: Vec<u8>, ends: Vec<u16>, instructions: Vec<u8>, points: Vec<(i32, i32, bool)> },
    Composite { bbox: Vec<u8>, rest: Vec<u8> },
}

/// A glyph's outline as TrueType stores it, whatever the flags' and coordinates' encoding.
fn glyph(t: &BTreeMap<String, &[u8]>, id: usize) -> Glyph {
    let (head, loca, glyf) = (t["head"], t["loca"], t["glyf"]);
    let long = be16(head, 50) == 1;
    let at = |i: usize| if long { be32(loca, 4 * i) as usize } else { 2 * be16(loca, 2 * i) as usize };
    let (start, end) = (at(id), at(id + 1));
    if start == end {
        return Glyph::Empty;
    }
    let g = &glyf[start..end];
    let contours = be16(g, 0) as i16;
    let bbox = g[2..10].to_vec();
    if contours < 0 {
        // Components, then instructions: compared as bytes up to the components' end and the instructions.
        return Glyph::Composite { bbox, rest: g[10..composite_end(g)].to_vec() };
    }
    let n = contours as usize;
    let ends: Vec<u16> = (0..n).map(|i| be16(g, 10 + 2 * i)).collect();
    let mut p = 10 + 2 * n;
    let instruction_count = be16(g, p) as usize;
    let instructions = g[p + 2..p + 2 + instruction_count].to_vec();
    p += 2 + instruction_count;
    let total = ends.last().map_or(0, |&e| e as usize + 1);
    let flags = read_flags(g, &mut p, total);
    let mut coordinate = |short: u8, same: u8, f: u8| -> i32 {
        if f & short != 0 {
            let v = g[p] as i32;
            p += 1;
            if f & same != 0 { v } else { -v }
        } else if f & same != 0 {
            0
        } else {
            let v = be16(g, p) as i16 as i32;
            p += 2;
            v
        }
    };
    let xs: Vec<i32> = flags.iter().map(|&f| coordinate(0x02, 0x10, f)).collect();
    let ys: Vec<i32> = flags.iter().map(|&f| coordinate(0x04, 0x20, f)).collect();
    let (mut x, mut y) = (0, 0);
    let points = (0..total)
        .map(|i| {
            x += xs[i];
            y += ys[i];
            (x, y, flags[i] & 1 != 0)
        })
        .collect();
    Glyph::Simple { bbox, ends, instructions, points }
}

/// Where a composite glyph's components and their instructions end.
fn composite_end(g: &[u8]) -> usize {
    let mut p = 10;
    let mut instructed = false;
    loop {
        let flags = be16(g, p);
        p += 4 + if flags & 1 != 0 { 4 } else { 2 } + if flags & 8 != 0 { 2 } else if flags & 0x40 != 0 { 4 } else if flags & 0x80 != 0 { 8 } else { 0 };
        instructed |= flags & 0x100 != 0;
        if flags & 0x20 == 0 {
            break;
        }
    }
    if instructed {
        p += 2 + be16(g, p) as usize;
    }
    p
}

/// A simple glyph's `total` point flags from `p`, their repeats expanded.
fn read_flags(g: &[u8], p: &mut usize, total: usize) -> Vec<u8> {
    let mut flags = Vec::with_capacity(total);
    while flags.len() < total {
        let f = g[*p];
        *p += 1;
        flags.push(f);
        if f & 8 != 0 {
            let repeat = g[*p];
            *p += 1;
            for _ in 0..repeat {
                flags.push(f);
            }
        }
    }
    flags
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |s, w| {
        let mut b = [0u8; 4];
        b[..w.len()].copy_from_slice(w);
        s.wrapping_add(u32::from_be_bytes(b))
    })
}

#[test]
fn katex_fonts_decode_to_their_truetype_outlines() {
    let Ok(dir) = std::fs::read_dir(KATEX) else { return };
    let mut names: Vec<String> = dir.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".woff2")).collect();
    names.sort();
    assert_eq!(names.len(), 20);
    let mut all = Vec::new();
    for name in &names {
        let woff2 = std::fs::read(format!(r"{KATEX}\{name}")).unwrap();
        let ttf = std::fs::read(format!(r"{KATEX}\{}", name.replace(".woff2", ".ttf"))).unwrap();
        let sfnt = to_sfnt(&woff2).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(lilyframe_compiler::truetype::TrueType::parse(&sfnt).is_some(), "{name}: read by the TrueType reader");
        let (ours, theirs) = (tables(&sfnt), tables(&ttf));
        let glyphs = be16(theirs["maxp"], 4) as usize;
        for id in 0..glyphs {
            assert_eq!(glyph(&ours, id), glyph(&theirs, id), "{name}: glyph {id}");
        }
        for (tag, data) in &theirs {
            match tag.as_str() {
                "glyf" | "loca" | "DSIG" => {}
                "head" => {
                    // checkSumAdjustment is the new font's; flags bit 11 says it was transformed; KaTeX's TrueType
                    // files have no creation or modification dates where their WOFF 2.0 files have.
                    let h = ours["head"];
                    assert_eq!((&h[..8], &h[12..16], &h[18..20], &h[36..]), (&data[..8], &data[12..16], &data[18..20], &data[36..]), "{name}: head");
                    assert_eq!(be16(h, 16) & !0x0800, be16(data, 16) & !0x0800, "{name}: head flags");
                }
                _ => assert_eq!(ours.get(tag.as_str()), Some(data), "{name}: {tag}"),
            }
        }
        // Each record's checksum, and the font's (0xB1B0AFBA with the adjustment).
        for i in 0..be16(&sfnt, 4) as usize {
            let r = 12 + 16 * i;
            let (offset, length) = (be32(&sfnt, r + 8) as usize, be32(&sfnt, r + 12) as usize);
            let mut data = sfnt[offset..offset + ((length + 3) & !3)].to_vec();
            if &sfnt[r..r + 4] == b"head" {
                data[8..12].fill(0);
            }
            assert_eq!(checksum(&data), be32(&sfnt, r + 4), "{name}: checksum of {}", String::from_utf8_lossy(&sfnt[r..r + 4]));
        }
        assert_eq!(checksum(&sfnt), 0xB1B0_AFBA, "{name}: font checksum");
        all.extend_from_slice(&sfnt);
    }
    // The twenty sfnts end to end: the C# WoffTests decode them to the same bytes.
    assert_eq!(format!("{:016x}", lilyframe_compiler::woff::fnv1a(&all)), KATEX_SFNTS_FNV, "{} bytes", all.len());
}

const KATEX_SFNTS_FNV: &str = "b4e31363a9316896";

/// The corpus page typo-webfonts' five Fontsource fonts (another encoder than KaTeX's), when they are on this machine:
/// read by the TrueType reader, and decoded to the bytes the C# WoffTests decode them to.
#[test]
fn the_corpus_webfonts_decode_as_in_csharp() {
    let folder = r"C:\Users\Alexandre\RiderProjects\lf-wt\conformance-data\sites\typo-webfonts\fonts";
    let Ok(dir) = std::fs::read_dir(folder) else { return };
    let mut names: Vec<String> = dir.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".woff2")).collect();
    names.sort();
    assert_eq!(names.len(), 5);
    let mut all = Vec::new();
    for name in &names {
        let sfnt = to_sfnt(&std::fs::read(format!(r"{folder}\{name}")).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(lilyframe_compiler::truetype::TrueType::parse(&sfnt).is_some(), "{name}");
        all.extend_from_slice(&sfnt);
    }
    assert_eq!(format!("{:016x}", lilyframe_compiler::woff::fnv1a(&all)), WEBFONTS_FNV, "{} bytes", all.len());
}

const WEBFONTS_FNV: &str = "b69e10f82a56b046";
