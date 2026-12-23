//! CoreText's glyphs, the fonts of a text's characters and the emoji sequences. (Drawn, chosen and shaped as FrogEngine does
//! them: this module was compared with the engine's own code, byte for byte, when it was written.)

use std::collections::BTreeSet;
use std::ffi::{CString, c_void};

use lilyframe_host::font_fallback::{self, FallbackRequest};
use lilyframe_host::{clusters, decode};

use super::super::mac::{self, Cf, Ref};
use super::super::{fallback, sequences};
use super::*;

const ARIAL: &str = "/System/Library/Fonts/Supplemental/Arial.ttf";
const SYSTEM: &str = "/System/Library/Fonts/SFNS.ttf";
const HELVETICA: &str = "/System/Library/Fonts/Helvetica.ttc";
const EMOJI: &str = "/System/Library/Fonts/Apple Color Emoji.ttc";

/// The coverage at a place from the pen, 0 out of the mask.
fn at(mask: &Mask, x: i32, y: i32) -> i32 {
    let (column, row) = (x - mask.left, mask.top - y);
    if column < 0 || row < 0 || column >= mask.w as i32 || row >= mask.h as i32 {
        return 0;
    }
    i32::from(mask.px[(row * mask.w as i32 + column) as usize])
}

/// How far two masks are: the mean absolute difference over the pixels either covers, the largest one, and those pixels.
fn apart(a: &Mask, b: &Mask) -> (f64, i32, u32) {
    let (left, right) = (a.left.min(b.left), (a.left + a.w as i32).max(b.left + b.w as i32));
    let (top, bottom) = (a.top.max(b.top), (a.top - a.h as i32).min(b.top - b.h as i32));
    let (mut sum, mut most, mut count) = (0u64, 0, 0u32);
    for y in bottom..=top {
        for x in left..right {
            let (a, b) = (at(a, x, y), at(b, x, y));
            if a != 0 || b != 0 {
                sum += u64::from(a.abs_diff(b));
                most = most.max((a - b).abs());
                count += 1;
            }
        }
    }
    (sum as f64 / f64::from(count.max(1)), most, count)
}

#[test]
fn letters_are_drawn_at_their_quarters() {
    let mut faces = Faces::new();
    for face in [ARIAL, SYSTEM, HELVETICA] {
        for c in ' '..='~' {
            let masks: Vec<Mask> = (0..4).map(|quarter| faces.mask(face, 16.0, c as u32, quarter, true).unwrap()).collect();
            let plain = faces.mask(face, 16.0, c as u32, 0, false).unwrap();
            if c == ' ' {
                assert!(masks.iter().all(|mask| mask.w == 0) && plain.w == 0);
                continue;
            }
            assert!(masks.iter().all(|mask| mask.kind == MaskKind::Smooth) && plain.kind == MaskKind::Plain, "{c} in {face}");
            assert!(masks.iter().all(|mask| mask.px.len() == (mask.w * mask.h) as usize && mask.px.iter().any(|&p| p > 0)));
            // Each quarter moves its ink right by a quarter of a pixel; smoothed, there is more of it.
            let middle = |mask: &Mask| -> f64 {
                let (mut sum, mut all) = (0.0, 0.0);
                for (i, &p) in mask.px.iter().enumerate() {
                    let x = f64::from(mask.left) + (i % mask.w as usize) as f64;
                    (sum, all) = (sum + x * f64::from(p), all + f64::from(p));
                }
                sum / all
            };
            for pair in masks.windows(2) {
                let moved = middle(&pair[1]) - middle(&pair[0]);
                assert!((moved - 0.25).abs() < 0.13, "{c} in {face}: {moved}");
            }
            let ink = |mask: &Mask| mask.px.iter().map(|&p| u64::from(p)).sum::<u64>();
            assert!(ink(&masks[0]) > ink(&plain), "{c} in {face}");
        }
    }
}

#[test]
fn characters_and_glyph_numbers_name_glyphs() {
    let mut faces = Faces::new();
    let own = Face::read(outline::read_file(ARIAL).unwrap(), 0).unwrap();
    let mut mask = |face: &str, c: u32| faces.mask(face, 20.0, c, 1, true);
    assert_eq!(mask(ARIAL, 0x10_0000 + own.glyph(0x51)), mask(ARIAL, 0x51));
    assert_ne!(mask(ARIAL, 0x51), mask(ARIAL, 0x4F));
    // A character the face lacks is its box, glyph 0; a number past its last glyph is none.
    let missing = mask(ARIAL, 0x65E5).unwrap();
    assert!(missing.w > 0 && Some(missing) == mask(ARIAL, 0x10_0000));
    assert_eq!(mask(ARIAL, 0x10_FFF0), None);
    // What is never drawn is not, even where the face has a glyph for it.
    for c in [0xAD, 0x200B, 0x200D, 0x2060, 0xFE0F, 0xFEFF, 0xE0041] {
        let ignorable = lilyframe_truetype::default_ignorable(c);
        assert!(!ignorable || mask(ARIAL, c).unwrap().w == 0, "{c:x}");
    }
    assert_eq!(mask(ARIAL, 0x200D).unwrap().w, 0);
    // A character CoreText does not find, that the page engine does.
    let chalk = "/System/Library/Fonts/Supplemental/Chalkduster.ttf";
    if let Some(chalkduster) = outline::read_file(chalk).and_then(|data| Face::read(data, 0)) {
        assert_eq!(mask(chalk, 0x100), mask(chalk, 0x10_0000 + chalkduster.glyph(0x100)));
        assert_ne!(mask(chalk, 0x100), mask(chalk, 0x10_0000));
    }
}

#[test]
fn faces_of_a_collection_and_of_a_variable_font() {
    let mut faces = Faces::new();
    let mut ink = |face: &str| {
        let mask = faces.mask(face, 40.0, 0x48, 0, true).unwrap();
        mask.px.iter().map(|&p| u64::from(p)).sum::<u64>()
    };
    // Helvetica's second face is its bold one; the file alone names its first.
    assert_eq!(ink(HELVETICA), ink(&format!("{HELVETICA}#0")));
    assert!(ink(&format!("{HELVETICA}#1")) * 10 > ink(HELVETICA) * 12);
    // San Francisco is drawn at its default weight (its outlines as they lie in the file), not as the first of the
    // instances the system lists, which is its thinnest.
    let own = Face::read(outline::read_file(SYSTEM).unwrap(), 0).unwrap();
    let mask = own.draw(own.glyph(0x48), 40.0, 0.0, MaskKind::Plain).unwrap();
    let plain = faces.mask(SYSTEM, 40.0, 0x48, 0, false).unwrap();
    assert!(apart(&mask, &plain).0 < 12.0, "{:?}", apart(&mask, &plain));
}

#[test]
fn emoji_have_their_colours() {
    let mut faces = Faces::new();
    let face = faces.mask(EMOJI, 32.0, 0x1F600, 0, true).unwrap();
    assert_eq!(face.kind, MaskKind::Color);
    assert_eq!(face.px.len(), (face.w * face.h * 4) as usize);
    // Yellow, and straight: its edge is as yellow, less opaque.
    let mean = |edge: bool| {
        let among: Vec<&[u8; 4]> =
            face.px.as_chunks::<4>().0.iter().filter(|p| if edge { (30..220).contains(&p[3]) } else { p[3] == 255 }).collect();
        [0, 1, 2].map(|i| among.iter().map(|p| u32::from(p[i])).sum::<u32>() / among.len() as u32)
    };
    for [r, g, b] in [mean(false), mean(true)] {
        assert!(r > 200 && g > 130 && b < 130, "{r} {g} {b}");
    }
    // Its digits are outlines, in the text's colour.
    let digit = faces.mask(EMOJI, 32.0, 0x31, 0, true).unwrap();
    assert!(digit.kind == MaskKind::Smooth && digit.px.iter().any(|&p| p > 200));
}

#[test]
fn emoji_sequences_are_one_glyph() {
    install();
    let mut faces = Faces::new();
    let (family, flag, keycap) = ("👨\u{200d}👩\u{200d}👧\u{200d}👦", "🇫🇷", "1\u{fe0f}\u{20e3}");
    let one = clusters::advance(EMOJI, 0x1F600, 32.0);
    assert_eq!(one, None, "a character is measured as any");
    let mut masks = Vec::new();
    for text in [family, flag, keycap, "👍🏽"] {
        let shaped = clusters::shaped(EMOJI, text);
        assert_eq!(shaped.encode_utf16().count(), text.encode_utf16().count(), "{text}: the places of its characters are kept");
        let mut characters = shaped.chars();
        let first = characters.next().unwrap();
        assert_ne!(Some(first), text.chars().next());
        let advance = clusters::advance(EMOJI, first as u32, 32.0).unwrap();
        assert!((32.0..48.0).contains(&advance), "{text}: {advance}");
        let mask = faces.mask(EMOJI, 32.0, first as u32, 0, true).unwrap();
        assert!(mask.kind == MaskKind::Color && mask.w >= 24 && mask.w <= 48, "{text}: {} by {}", mask.w, mask.h);
        for c in characters {
            assert_eq!(clusters::advance(EMOJI, c as u32, 32.0), Some(0.0));
            assert_eq!(faces.mask(EMOJI, 32.0, c as u32, 0, true).unwrap().w, 0);
        }
        assert_eq!(clusters::shaped(EMOJI, text), shaped, "the same the second time");
        masks.push(mask);
    }
    assert!(masks.windows(2).all(|pair| pair[0].px != pair[1].px));
    // A text without any is left as it is, as is one whose face has no emoji.
    assert_eq!(clusters::shaped(EMOJI, "😀 😀"), "😀 😀");
    assert_eq!(clusters::shaped(ARIAL, family), family);
}

/// What a stand-in's functions do with what no page gives them.
#[test]
fn the_functions_given_to_the_page_engine_take_anything() {
    let face = CString::new(EMOJI).unwrap();
    let text: Vec<u16> = "👍🏽".encode_utf16().collect();
    let mut out = [0u16; 4];
    let mut em = 7.0f32;
    // SAFETY: null, or arrays of the lengths said.
    unsafe {
        let shape = sequences::shape_clusters;
        assert_eq!(shape(std::ptr::null(), text.as_ptr(), 4, out.as_mut_ptr()), 0);
        assert_eq!(shape(face.as_ptr(), std::ptr::null(), 4, out.as_mut_ptr()), 0);
        assert_eq!(shape(face.as_ptr(), text.as_ptr(), 4, std::ptr::null_mut()), 0);
        assert_eq!(shape(face.as_ptr(), text.as_ptr(), -1, out.as_mut_ptr()), 0);
        assert_eq!(shape(c"/no/such/file".as_ptr(), text.as_ptr(), 4, out.as_mut_ptr()), 0);
        assert_eq!(sequences::cluster_advance(std::ptr::null(), 65, &raw mut em), 0);
        assert_eq!(sequences::cluster_advance(face.as_ptr(), 0xE000, std::ptr::null_mut()), 0);
        let (mut lengths, mut names) = ([0i32; 1], [0u8; 4]);
        let (nothing, runs) = (std::ptr::null(), fallback::runs);
        let count =
            runs(text.as_ptr(), 4, nothing, nothing, nothing, 400, 0, 0, nothing, lengths.as_mut_ptr(), names.as_mut_ptr(), 4, 1);
        assert_eq!((count, lengths[0]), (1, 4));
    }
    assert_eq!(em, 0.0);
    // Half a pair, a thousand marks, a zero.
    let marks: Vec<u16> = std::iter::once(0x65).chain(std::iter::repeat_n(0x301, 5000)).collect();
    for text in [&[0xD83D][..], &[0xDE00, 0xD83D, 0xDC4D, 0xD83C], &marks, &[0, 0x200D, 0, 0xFE0F]] {
        let mut out = vec![0u16; text.len()];
        // SAFETY: arrays of the lengths said.
        let count = unsafe { sequences::shape_clusters(face.as_ptr(), text.as_ptr(), text.len() as i32, out.as_mut_ptr()) };
        assert!(count > 0 || out == text);
    }
}

/// The faces the page engine opens on macOS by name, as it reads them.
fn face_files() -> std::collections::HashMap<String, String> {
    folders::faces_of(&["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/Library/Fonts"].map(str::to_string))
}

#[test]
fn a_mixed_text_has_a_font_for_each_of_its_scripts() {
    install();
    let platform = font_fallback::platform().expect("installed");
    let files = face_files();
    let text = "Latin déjà, 日本語かな, العربية, हिन्दी, 😀👨\u{200d}👩\u{200d}👧 → ⌘";
    let units: Vec<u16> = text.encode_utf16().collect();
    for (face, weight) in [("arial", 400), ("times new roman", 400), ("helvetica", 700), ("georgia", 400)] {
        let request = FallbackRequest {
            text: text.to_string(),
            face: face.to_string(),
            families: vec!["No Such Family".to_string()],
            first_family: face.to_string(),
            weight,
            italic: false,
            monospace: false,
            locale: "fr".to_string(),
        };
        let runs = platform(&request);
        let named: Vec<(usize, String)> = runs.iter().map(|run| (run.length, run.family.clone().unwrap_or_default())).collect();
        println!("{face}: {named:?}");
        assert_eq!(named.iter().map(|(length, _)| length).sum::<usize>(), units.len());
        let (mut start, mut used) = (0, BTreeSet::new());
        for (length, family) in named {
            let own = if family.is_empty() { face.to_string() } else { family.to_lowercase() };
            // (What the page engine draws in PingFang's place is Hiragino Sans GB, under a name of its own.)
            let file = if own.contains("stand-in") { "hiragino sans gb w3" } else { own.as_str() };
            let file = files.get(file).unwrap_or_else(|| panic!("no file for {own}"));
            let (path, index) = lilyframe_truetype::split_face(file);
            let font = mac::font(&path, index, 16.0).unwrap();
            for c in text::code_points(&units[start..start + length]).filter(|&c| !lilyframe_truetype::default_ignorable(c)) {
                assert_ne!(mac::glyph(&font, c), 0, "{c:x} in {own}");
            }
            start += length;
            used.insert(own);
        }
        assert!(used.len() >= 3 && used.contains("apple color emoji"), "{used:?}");
    }
}

#[test]
fn a_long_list_of_families_is_not_read_for_each_character() {
    install();
    let platform = font_fallback::platform().expect("installed");
    let text: String = (0..2000).filter_map(|i| char::from_u32(0x4E00 + i)).collect();
    for length in [200, 4000] {
        let request = FallbackRequest {
            text: text.clone(),
            face: "arial".to_string(),
            families: (0..256).map(|i| format!("{i}{}", "x".repeat(length))).collect(),
            first_family: String::new(),
            weight: 400,
            italic: false,
            monospace: false,
            locale: String::new(),
        };
        let start = std::time::Instant::now();
        let runs = platform(&request);
        println!("256 families of {length} letters, 2000 characters: {:?}", start.elapsed());
        assert_eq!(runs.iter().map(|run| run.length).sum::<usize>(), 2000);
        assert!(runs.iter().all(|run| run.family.is_some()), "{runs:?}");
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
    }
}

#[test]
fn the_listed_emoji_are_the_system_s() {
    // (The system's may be of a later Unicode: what is listed must be its, and few of its be missing.)
    let mut missing = Vec::new();
    for c in 0..0x20000 {
        let (listed, system) = (text::is_emoji_presentation_listed(c), text::is_emoji_presentation(c));
        assert!(system || !listed, "{c:x}");
        if system && !listed {
            missing.push(c);
        }
    }
    println!("not listed: {missing:x?}");
    assert!(missing.len() < 32);
}

#[test]
fn pictures_of_glyphs_are_read_as_the_system_reads_them() {
    let font = Sfnt::read(outline::read_file(EMOJI).unwrap(), 0).unwrap();
    let sbix = font.table(b"sbix");
    let (mut read, mut interlaced) = (0, 0);
    let tables = |at: &usize| sbix[*at..].starts_with(b"\x89PNG\r\n\x1a\n");
    for at in (0..sbix.len()).filter(tables).step_by(97).take(60) {
        let length = sbix[at..].windows(4).position(|w| w == b"IEND").unwrap() + 8;
        let file = &sbix[at..at + length];
        if file[28] == 1 {
            interlaced += 1;
            continue;
        }
        let (Some((w, h, own)), Some((sw, sh, system))) = (png::decode(file), decode::decode_here(file)) else { continue };
        assert_eq!((w, h), (sw, sh));
        // (The system's go through its colours, and lose some of those of clear pixels.)
        let far = own.as_chunks::<4>().0.iter().zip(system.as_chunks::<4>().0.iter()).filter(|(a, _)| a[3] == 255);
        let far = far.map(|(a, b)| (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap()).max().unwrap_or(0);
        assert!(far <= 2, "{far}");
        read += 1;
    }
    println!("{read} pictures read, {interlaced} interlaced");
    assert!(read > 0);
}

/// A glyph's outline as CoreText reads it, filled by CoreGraphics on the pixels of `like`: no fitting to the pixels, which
/// its drawing of glyphs has (below some 30 pixels an em it stretches letters so that their tops lie on a row's edge).
fn filled_by_the_system(font: &Cf, glyph: u16, x: f32, like: &Mask) -> Mask {
    unsafe extern "C" {
        fn CGColorSpaceCreateDeviceGray() -> Ref;
        fn CGBitmapContextCreate(d: *mut c_void, w: usize, h: usize, b: usize, r: usize, s: Ref, i: u32) -> Ref;
        fn CGContextSetGrayFillColor(c: Ref, gray: f64, alpha: f64);
        fn CGContextTranslateCTM(c: Ref, x: f64, y: f64);
        fn CGContextAddPath(c: Ref, path: Ref);
        fn CGContextFillPath(c: Ref);
        fn CTFontCreatePathForGlyph(f: Ref, glyph: u16, matrix: Ref) -> Ref;
    }
    let mut mask = like.clone();
    mask.px.fill(0);
    let (w, h) = (mask.w as usize, mask.h as usize);
    // SAFETY: a live font, and a context on the mask's own pixels released before they are read.
    unsafe {
        let Some(path) = Cf::of(CTFontCreatePathForGlyph(font.get(), glyph, std::ptr::null())) else { return mask };
        let space = Cf::of(CGColorSpaceCreateDeviceGray()).unwrap();
        let c = Cf::of(CGBitmapContextCreate(mask.px.as_mut_ptr().cast(), w, h, 8, w, space.get(), 0)).unwrap();
        CGContextSetGrayFillColor(c.get(), 1.0, 1.0);
        CGContextTranslateCTM(c.get(), f64::from(x) - f64::from(mask.left), f64::from(mask.h) - f64::from(mask.top));
        CGContextAddPath(c.get(), path.get());
        CGContextFillPath(c.get());
    }
    mask
}

#[test]
fn our_outlines_against_the_system_s() {
    for (file, name) in [
        (ARIAL, "Arial"),
        ("/System/Library/Fonts/Supplemental/Times New Roman.ttf", "Times New Roman"),
        (SYSTEM, "San Francisco (variable)"),
        ("/System/Library/Fonts/Menlo.ttc", "Menlo"),
        ("/System/Library/Fonts/Supplemental/Zapfino.ttf", "Zapfino"),
        ("/System/Library/Fonts/Hiragino Sans GB.ttc", "Hiragino Sans GB (CFF, CID)"),
        ("/System/Library/Fonts/Supplemental/STIXGeneral.otf", "STIX (CFF)"),
        ("/System/Library/Fonts/SFIndia.ttc", "SF India (CFF2)"),
    ] {
        let Some(own) = outline::read_file(file).and_then(|data| Face::read(data, 0)) else { continue };
        let mut font = mac::Face::open(file, 0).unwrap();
        for size in [13.0f32, 16.0, 32.0] {
            let sized = mac::font(file, 0, f64::from(size)).unwrap();
            let (mut fill, mut draw) = ((0.0, 0u32, 0), (0.0, 0u32, 0));
            for c in '!'..='~' {
                for quarter in 0..4u8 {
                    let x = f32::from(quarter) * 0.25;
                    // (A face without Latin letters: its first glyphs.)
                    let glyph = Some(own.glyph(c as u32)).filter(|&g| g != 0).unwrap_or(c as u32);
                    let a = own.draw(glyph, size, x, MaskKind::Plain).unwrap();
                    let b = font.mask(0x10_0000 + glyph, size, x, false).unwrap();
                    for (sum, other) in [(&mut fill, &filled_by_the_system(&sized, glyph as u16, x, &b)), (&mut draw, &b)] {
                        let (mean, most, count) = apart(&a, other);
                        *sum = (sum.0 + mean * f64::from(count), sum.1 + count, sum.2.max(most));
                    }
                }
            }
            let mean = |sum: (f64, u32, i32)| sum.0 / f64::from(sum.1.max(1));
            println!(
                "{name}, {size} px: {:.2} levels of 255 (at most {}) from its outlines filled, {:.2} (at most {}) from its glyphs drawn",
                mean(fill),
                fill.2,
                mean(draw),
                draw.2
            );
            assert!(mean(fill) < 3.0 && fill.2 < 48, "{name} at {size}");
        }
    }
}

#[test]
fn our_pictures_of_emoji_against_the_system_s() {
    let own = Face::read(outline::read_file(EMOJI).unwrap(), 0).unwrap();
    let mut font = mac::Face::open(EMOJI, 0).unwrap();
    for size in [13.0f32, 16.0, 32.0, 100.0] {
        let (mut sum, mut count, mut most) = (0u64, 0u64, 0);
        for c in ['😀', '👍', '🚀', '🍎', '⌚'] {
            let a = own.draw(own.glyph(c as u32), size, 0.25, MaskKind::Plain).unwrap();
            let b = font.mask(c as u32, size, 0.25, true).unwrap();
            assert!(a.kind == MaskKind::Color && b.kind == MaskKind::Color);
            // Each on the pixels of both, premultiplied: a clear pixel has no colour to compare.
            let at = |m: &Mask, x: i32, y: i32| -> [i32; 4] {
                let (column, row) = (x - m.left, m.top - y);
                if column < 0 || row < 0 || column >= m.w as i32 || row >= m.h as i32 {
                    return [0; 4];
                }
                let p = &m.px[((row * m.w as i32 + column) * 4) as usize..][..4];
                let a = i32::from(p[3]);
                [i32::from(p[0]) * a / 255, i32::from(p[1]) * a / 255, i32::from(p[2]) * a / 255, a]
            };
            for y in b.top - b.h as i32 - 1..=b.top + 1 {
                for x in b.left - 1..=b.left + b.w as i32 {
                    for (a, b) in at(&a, x, y).into_iter().zip(at(&b, x, y)) {
                        (sum, count, most) = (sum + u64::from(a.abs_diff(b)), count + 1, most.max(a.abs_diff(b)));
                    }
                }
            }
        }
        let mean = sum as f64 / count as f64;
        println!("emoji, {size} px: {mean:.2} levels of 255 apart, at most {most}");
        assert!(mean < 8.0);
    }
}
