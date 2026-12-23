//! The rasteriser of our own is tested on every system, on the fonts it has and on some made here; CoreText, the fonts of a
//! text's characters and the emoji sequences on macOS.

use std::sync::Arc;
use std::time::Instant;

use super::folders::{self, Fallback};
use super::outline::{self, Face};
use super::raster::{self, Budget, Part, Path, Place};
use super::sfnt::Sfnt;
use super::{Faces, KEPT_FACES, MOST_FACES, Mask, MaskKind, install, png, text};

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod reference;

/// The font files of this machine's folders; none on a machine that has none (the tests that want them then test nothing).
fn font_files() -> Vec<String> {
    let folders = [
        "/System/Library/Fonts",
        "/System/Library/Fonts/Supplemental",
        "/Library/Fonts",
        "/usr/share/fonts/truetype/dejavu",
        "/usr/share/fonts/truetype/liberation",
        "C:/Windows/Fonts",
    ];
    let mut files: Vec<String> = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|entry| entry.path().to_str().map(str::to_string))
        .filter(|path| [".ttf", ".otf", ".ttc"].iter().any(|kind| path.to_ascii_lowercase().ends_with(kind)))
        .collect();
    files.sort();
    files
}

/// How many faces a font file has.
fn face_count(data: &[u8]) -> usize {
    if data.starts_with(b"ttcf") { super::sfnt::offset_at(data, 8).unwrap_or(0) } else { 1 }
}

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

/// Numbers that are the same on every run (xorshift).
struct Dice(u64);

impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below.max(1) as u64) as usize
    }
}

// ---- The areas ----

fn polygon(points: &[[f32; 2]]) -> Vec<Part> {
    points.iter().enumerate().map(|(i, &p)| if i == 0 { Part::Move(p) } else { Part::Line(p) }).collect()
}

fn filled(parts: Vec<Part>, overlaps: bool) -> raster::Coverage {
    raster::fill(&Path { parts, overlaps }, Place { scale: 1.0, x: 0.0, y: 0.0 }, &mut Budget::new()).unwrap()
}

#[test]
fn a_pixel_has_the_area_of_it_that_is_covered() {
    // A box from (1/4, 1/2) to (2 + 1/2, 2): half a row at the bottom, a full one above.
    let square = [[0.25, 0.5], [2.5, 0.5], [2.5, 2.0], [0.25, 2.0]];
    let c = filled(polygon(&square), false);
    assert_eq!((c.left, c.top, c.w, c.h), (0, 2, 3, 2));
    assert_eq!(c.px, [191, 255, 128, 96, 128, 64]);
    // The other way round, the same.
    let back: Vec<[f32; 2]> = square.iter().rev().copied().collect();
    assert_eq!(filled(polygon(&back), false).px, c.px);
    // A triangle below a diagonal: half of the pixels on it.
    let c = filled(polygon(&[[0.0, 0.0], [3.0, 0.0], [0.0, 3.0]]), false);
    assert_eq!(c.px, [128, 0, 0, 255, 128, 0, 255, 255, 128]);
    // A hole, whose contour turns the other way.
    let mut ring = polygon(&[[0.0, 0.0], [3.0, 0.0], [3.0, 3.0], [0.0, 3.0]]);
    ring.extend(polygon(&[[1.0, 1.0], [1.0, 2.0], [2.0, 2.0], [2.0, 1.0]]));
    assert_eq!(filled(ring, false).px, [255, 255, 255, 255, 0, 255, 255, 255, 255]);
}

#[test]
fn contours_that_overlap_are_covered_once() {
    // Two boxes on one another whose sides are in the same column of pixels: half of it is covered, not twice a half.
    let square = |x: f32| polygon(&[[x, 0.0], [4.0, 0.0], [4.0, 2.0], [x, 2.0]]);
    let mut both = square(0.5);
    both.extend(square(0.5));
    assert_eq!(filled(both.clone(), false).px[0], 255);
    let c = filled(both, true);
    assert_eq!((c.left, c.top, c.w, c.h), (0, 2, 4, 2));
    assert_eq!(c.px, [128, 255, 255, 255, 128, 255, 255, 255]);
    // (Drawn finer, an outline that does not overlap itself is what it was.)
    let c = filled(square(-2.25), true);
    assert_eq!((c.left, c.w), (-3, 7));
    assert_eq!(c.px[..7], [64, 255, 255, 255, 255, 255, 255]);
}

#[test]
fn an_outline_of_no_end_is_not_drawn() {
    let place = Place { scale: 1.0, x: 0.0, y: 0.0 };
    let fill = |parts: Vec<Part>| raster::fill(&Path { parts, overlaps: false }, place, &mut Budget::new());
    assert!(fill(polygon(&[[0.0, 0.0], [f32::NAN, 1.0], [2.0, 2.0]])).is_none());
    assert!(fill(polygon(&[[0.0, 0.0], [f32::INFINITY, 1.0], [2.0, 2.0]])).is_none());
    assert!(fill(polygon(&[[0.0, 0.0], [1e30, 1.0], [2.0, 2.0]])).is_none());
    assert!(fill(polygon(&[[0.0, 0.0], [5000.0, 0.0], [0.0, 10.0]])).is_none(), "wider than a picture may be");
    assert_eq!(fill(Vec::new()).unwrap().w, 0);
    assert_eq!(fill(polygon(&[[1.0, 1.0], [9.0, 1.0]])).unwrap().px.iter().filter(|&&c| c != 0).count(), 0);
    // A hundred thousand lines, each as tall as the picture: refused, and soon.
    let start = Instant::now();
    let saw: Vec<[f32; 2]> = (0..100_000).map(|i| [(i % 4000) as f32, if i % 2 == 0 { 0.0 } else { 4000.0 }]).collect();
    assert!(fill(polygon(&saw)).is_none());
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

// ---- Fonts made here ----

fn be16(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|&v| (v as u16).to_be_bytes()).collect()
}

fn font_of(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut font = 0x0001_0000u32.to_be_bytes().to_vec();
    font.extend(be16(&[tables.len() as i32, 0, 0, 0]));
    let mut at = 12 + 16 * tables.len();
    for (tag, table) in tables {
        font.extend_from_slice(*tag);
        font.extend([0, at as u32, table.len() as u32].iter().flat_map(|v| v.to_be_bytes()));
        at += table.len();
    }
    for (_, table) in tables {
        font.extend_from_slice(table);
    }
    font
}

/// A `glyf` record: a box, its corners in font units.
fn box_glyph([x0, y0, x1, y1]: [i32; 4]) -> Vec<u8> {
    let mut record = be16(&[1, x0, y0, x1, y1, 3, 0]);
    record.extend([1u8; 4]);
    record.extend(be16(&[x0, x1 - x0, 0, x0 - x1, y0, 0, y1 - y0, 0]));
    record
}

/// A font of 100 units an em whose glyph `i` is `glyphs[i]`, with the tables given beside; "A" is glyph 1, "B" glyph 2…
fn made_font(glyphs: &[Vec<u8>], more: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let count = glyphs.len() as i32;
    let mut head = vec![0u8; 54];
    head[18..20].copy_from_slice(&100u16.to_be_bytes());
    head[51] = 1;
    let mut hhea = vec![0u8; 36];
    hhea[4..8].copy_from_slice(&be16(&[80, -20]));
    hhea[34..].copy_from_slice(&be16(&[count]));
    // (A bearing each: the left side of its box.)
    let side = |glyph: &[u8]| i32::from(super::sfnt::i16_at(glyph, 2).unwrap_or(0));
    let hmtx = glyphs.iter().flat_map(|glyph| be16(&[100, side(glyph)])).collect();
    let last = 0x40 + count - 1;
    let mut cmap = be16(&[0, 1, 3, 1, 0, 12, 4, 32, 0, 4, 0, 0, 0, last, 0xFFFF, 0, 0x41, 0xFFFF, -0x40, 1, 0, 0]);
    cmap.truncate(12 + 32);
    let mut loca = vec![0u8; 4];
    let mut glyf = Vec::new();
    for glyph in glyphs {
        glyf.extend_from_slice(glyph);
        loca.extend((glyf.len() as u32).to_be_bytes());
    }
    let maxp = [vec![0, 1, 0, 0], be16(&[count]), vec![0; 26]].concat();
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> =
        vec![(b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp)];
    tables.extend(more.iter().map(|(tag, table)| (*tag, table.clone())));
    font_of(&tables)
}

/// A PNG picture, its pixels stored as they are.
fn png_of(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let crc = |bytes: &[u8]| {
        !bytes.iter().fold(!0u32, |sum, &byte| {
            (0..8).fold(sum ^ u32::from(byte), |sum, _| if sum & 1 != 0 { sum >> 1 ^ 0xEDB8_8320 } else { sum >> 1 })
        })
    };
    let lines: Vec<u8> = rgba.chunks_exact(w as usize * 4).flat_map(|line| std::iter::once(0).chain(line.iter().copied())).collect();
    let (a, b) = lines.iter().fold((1u32, 0u32), |(a, b), &byte| ((a + u32::from(byte)) % 65521, (b + a + u32::from(byte)) % 65521));
    let length = lines.len() as u16;
    let packed = [&[0x78, 1, 1][..], &length.to_le_bytes(), &(!length).to_le_bytes(), &lines, &(b << 16 | a).to_be_bytes()].concat();
    let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat();
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, body) in [(b"IHDR", &head), (b"IDAT", &packed), (b"IEND", &Vec::new())] {
        let named = [&name[..], body].concat();
        file.extend((body.len() as u32).to_be_bytes());
        file.extend_from_slice(&named);
        file.extend(crc(&named).to_be_bytes());
    }
    file
}

/// A box, two layers of colour over each other and a picture.
fn colored_font() -> Vec<u8> {
    let glyphs = [box_glyph([0, 0, 50, 50]), box_glyph([0, 0, 100, 100]), box_glyph([50, 0, 100, 50]), box_glyph([10, 0, 30, 60]), Vec::new()];
    // Glyph 1 is glyph 1 in red, then glyph 2 in a blue half as strong, then glyph 3 in the text's colour.
    let colr = [
        be16(&[0, 1, 0, 14, 0, 20, 3]),
        be16(&[1, 0, 3]),
        be16(&[1, 0, 2, 1, 3, 0xFFFF]),
    ]
    .concat();
    let cpal = [be16(&[0, 2, 1, 2, 0, 14, 0]), vec![0, 0, 255, 255, 255, 0, 0, 128]].concat();
    // Glyph 4 is a picture of 2 by 2 pixels, an em of 4 pixels: red and green above, blue and clear below.
    let picture = png_of(2, 2, &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0]);
    let record = [vec![2, 2, 1, 3, 4], (picture.len() as u32).to_be_bytes().to_vec(), picture].concat();
    let cbdt = [be16(&[3, 0]), record.clone()].concat();
    let mut strike = [be16(&[0, 56, 0, 24, 0, 1, 0, 0]), vec![0; 24], be16(&[4, 4]), vec![4, 4, 32, 1]].concat();
    strike.extend(be16(&[4, 4, 0, 8, 1, 17, 0, 4, 0, 0, 0, record.len() as i32]));
    let cblc = [be16(&[3, 0, 0, 1]), strike].concat();
    made_font(&glyphs, &[(b"COLR", colr), (b"CPAL", cpal), (b"CBDT", cbdt), (b"CBLC", cblc)])
}

#[test]
fn layers_and_pictures_have_their_colours() {
    let font = Face::read(Arc::new(colored_font()), 0).unwrap();
    assert_eq!([font.glyph(0x41), font.glyph(0x44), font.glyph(0x45)], [1, 4, 0]);
    let plain = font.draw(3, 10.0, 0.5, MaskKind::Plain).unwrap();
    // (From 1.5 to 3.5 pixels: a half, a whole and a half.)
    assert_eq!((plain.left, plain.top, plain.w, plain.h, plain.kind), (1, 6, 3, 6, MaskKind::Plain));
    assert_eq!(plain.px[..3], [128, 255, 128]);
    let layers = font.draw(1, 10.0, 0.0, MaskKind::Smooth).unwrap();
    assert_eq!((layers.left, layers.top, layers.w, layers.h, layers.kind), (0, 10, 10, 10, MaskKind::Color));
    let pixel = |x: usize, y: usize| <[u8; 4]>::try_from(&layers.px[(y * 10 + x) * 4..][..4]).unwrap();
    assert_eq!(pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(7, 7), [127, 0, 128, 255]);
    assert_eq!(pixel(2, 7), [0, 0, 0, 255]);
    let picture = font.draw(4, 4.0, 0.0, MaskKind::Smooth).unwrap();
    assert_eq!((picture.left, picture.top, picture.w, picture.h, picture.kind), (1, 3, 2, 2, MaskKind::Color));
    assert_eq!(picture.px, [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0]);
    // Half as large: the four pixels' average, half of a clear one's nothing.
    let small = font.draw(4, 2.0, 0.5, MaskKind::Smooth).unwrap();
    assert_eq!((small.left, small.w * small.h), (1, 2));
    assert_eq!(small.px[3], 191);
    assert!(font.draw(5, 10.0, 0.0, MaskKind::Plain).is_none());
}

#[test]
fn a_glyph_made_of_itself_ends() {
    // Glyph 1 is itself twice; glyph 2, glyph 0 moved and halved.
    let itself = [be16(&[-1, 0, 0, 50, 50]), be16(&[0x22, 1, 0]), be16(&[2, 1, 0])].concat();
    let halved = [be16(&[-1, 30, 40, 80, 90]), be16(&[0x000B, 0, 30, 40, 0x2000])].concat();
    let font = Face::read(Arc::new(made_font(&[box_glyph([0, 0, 40, 40]), itself, halved], &[])), 0).unwrap();
    assert!(font.draw(1, 16.0, 0.0, MaskKind::Plain).is_none());
    let mask = font.draw(2, 100.0, 0.0, MaskKind::Plain).unwrap();
    assert_eq!((mask.left, mask.top, mask.w, mask.h), (30, 60, 20, 20));
}

// ---- Fonts that lie ----

/// Draws some glyphs of a font broken in one way; how long it took.
fn try_font(data: Vec<u8>, index: usize) -> std::time::Duration {
    let start = Instant::now();
    if let Some(font) = Face::read(Arc::new(data), index) {
        for c in ['A', 'g', '8', '@', 'é'] {
            let glyph = font.glyph(u32::from(c));
            let _ = font.draw(glyph, 16.0, 0.25, MaskKind::Plain);
        }
        for glyph in [0, 1, 40, 300, 65535] {
            let _ = font.draw(glyph, 300.0, 0.0, MaskKind::Plain);
        }
    }
    start.elapsed()
}

#[test]
fn a_broken_font_neither_panics_nor_takes_long() {
    const KEPT: &[&[u8; 4]] = &[
        b"head", b"hhea", b"hmtx", b"maxp", b"cmap", b"loca", b"glyf", b"CFF ", b"CFF2", b"fvar", b"COLR", b"CPAL", b"sbix", b"CBLC", b"CBDT",
    ];
    let system = ["Arial.ttf", "Zapfino.ttf", "STIXGeneral.otf", "NotoSansTifinagh-Regular.otf", "SFIndia.ttc", "Monaco.ttf", "SFNS.ttf"];
    let mut fonts = vec![("colours".to_string(), colored_font())];
    for file in font_files().iter().filter(|file| system.iter().any(|name| file.ends_with(name)) || !cfg!(target_os = "macos")).take(12) {
        let Some(font) = outline::read_file(file).and_then(|data| Sfnt::read(data, 0)) else { continue };
        // (Its first glyphs: a table of four megabytes copied a thousand times is all the test would do.)
        let mut font = font.only(KEPT);
        font.truncate(700_000);
        fonts.push((file.clone(), font));
    }
    let mut dice = Dice(0x5EED_0F61_F05A_11CE);
    let (mut count, mut slowest) = (0, (std::time::Duration::ZERO, String::new()));
    let start = Instant::now();
    for (name, font) in &fonts {
        let tables: Vec<(usize, usize)> = (0..KEPT.len())
            .filter_map(|i| Some((super::sfnt::offset_at(font, 20 + 16 * i)?, super::sfnt::offset_at(font, 24 + 16 * i)?)))
            .filter(|&(at, length)| length > 0 && at < font.len())
            .collect();
        for i in 0..700 {
            let mut broken = font.clone();
            if i % 7 == 0 {
                broken.truncate(dice.next(font.len()));
            }
            for _ in 0..1 + dice.next(12) {
                let at = match dice.next(8) {
                    // Anywhere, the directory, or the start of a table, where its counts and offsets are.
                    0 => dice.next(font.len()),
                    1 => dice.next(12 + 16 * KEPT.len()),
                    kind => {
                        let (at, length) = tables.get(dice.next(tables.len())).copied().unwrap_or((0, 1));
                        at + dice.next(if kind < 5 { length.min(64) } else { length })
                    }
                };
                let value = [0, 1, 0x7F, 0x80, 0xFF, dice.next(256) as u8][dice.next(6)];
                for byte in broken.iter_mut().skip(at).take(1 + dice.next(4)) {
                    *byte = value;
                }
            }
            let took = try_font(broken, 0);
            count += 1;
            if took > slowest.0 {
                slowest = (took, format!("{name}, {i}"));
            }
        }
    }
    println!("{count} broken fonts of {} in {:?}, the slowest in {slowest:?}", fonts.len(), start.elapsed());
    assert!(slowest.0.as_secs() < 5);
}

#[test]
fn a_broken_picture_does_not_panic() {
    let file = png_of(9, 5, &(0..180).map(|i| (i * 7) as u8).collect::<Vec<_>>());
    let (w, h, rgba) = png::decode(&file).unwrap();
    assert_eq!((w, h, rgba[4]), (9, 5, 28));
    let mut dice = Dice(0xBAD_F11E);
    for _ in 0..5000 {
        let mut broken = file.clone();
        broken.truncate(if dice.next(4) == 0 { dice.next(file.len()) } else { file.len() });
        for _ in 0..1 + dice.next(4) {
            let at = dice.next(60);
            if let Some(byte) = broken.get_mut(at) {
                *byte = dice.next(256) as u8;
            }
        }
        if let Some((w, h, rgba)) = png::decode(&broken) {
            assert_eq!(rgba.len(), w as usize * h as usize * 4);
        }
    }
}

// ---- The faces ----

/// A file of the tests' own, in the system's folder of temporary files.
fn write_file(name: &str, data: &[u8]) -> String {
    let path = std::env::temp_dir().join(format!("lilyframe-glyphs-{}-{name}", std::process::id()));
    std::fs::write(&path, data).unwrap();
    path.to_str().unwrap().to_string()
}

#[test]
fn a_face_that_is_not_there_has_no_glyph() {
    let mut faces = Faces::new();
    let nothing = write_file("nothing.ttf", b"no font at all");
    for face in ["", "/no/such/font.ttf", "/no/such/font.ttc#3", nothing.as_str(), "/"] {
        assert_eq!(faces.mask(face, 16.0, 65, 0, true), None, "{face}");
    }
    let font = write_file("sizes.ttf", &made_font(&[box_glyph([0, 0, 50, 50]), box_glyph([0, 0, 100, 100])], &[]));
    for size in [0.0, -3.0, f32::NAN, f32::INFINITY] {
        assert_eq!(faces.mask(&font, size, 65, 0, true), None, "{size}");
    }
    assert!(faces.mask(&font, 16.0, 65, 200, true).is_some(), "a quarter past the last is the last");
    assert_eq!(faces.mask(&font, 1e30, 65, 0, true), None, "too large a picture");
    assert_eq!(faces.mask(&format!("{font}#1"), 16.0, 65, 0, true), None, "a face past the file's last");
    let _ = std::fs::remove_file(nothing);
    let _ = std::fs::remove_file(font);
}

#[test]
fn few_faces_stay_open() {
    let font = made_font(&[box_glyph([0, 0, 50, 50]), box_glyph([0, 0, 100, 100])], &[]);
    let files: Vec<String> = (0..MOST_FACES + 9).map(|i| write_file(&format!("many-{i}.ttf"), &font)).collect();
    let mut faces = Faces::new();
    for file in &files {
        let mask = faces.mask(file, 10.0, 0x41, 0, false).unwrap();
        assert!(mask.w >= 10 && mask.h >= 10, "{mask:?}");
        // The first one, used all along, stays.
        faces.mask(&files[0], 10.0, 0x41, 0, false).unwrap();
        assert!(faces.faces.len() <= MOST_FACES);
    }
    assert!(faces.faces.contains_key(&files[0]) && !faces.faces.contains_key(&files[1]));
    faces.trim();
    assert_eq!(faces.faces.len(), KEPT_FACES);
    assert!(faces.mask(&files[1], 10.0, 0x41, 0, false).is_some());
    for file in files {
        let _ = std::fs::remove_file(file);
    }
}

// ---- The texts ----

#[test]
fn the_folders_give_each_character_a_face_that_has_it() {
    let folder: Vec<String> = ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/usr/share/fonts"].map(str::to_string).to_vec();
    let faces = folders::faces_of(&folder);
    let Some(own) = ["dejavu sans", "arial"].iter().find_map(|name| faces.get(*name)).cloned() else { return };
    let mut fallback = Fallback::new(faces.clone());
    let asked = folders::Asked {
        face: &own,
        families: vec!["No Such Family", "Hiragino Sans GB W3", "Geeza Pro"],
        bold: false,
        italic: false,
        locale: "ja",
    };
    let text = "Latin 日本 abc مرحبا 😀 \u{e123}";
    let units: Vec<u16> = text.encode_utf16().collect();
    let runs = fallback.runs(&asked, &units);
    println!("{} faces, {runs:?}", faces.len());
    assert_eq!(runs.iter().map(|(length, _)| length).sum::<usize>(), units.len());
    let mut start = 0;
    for (length, family) in &runs {
        if !family.is_empty() {
            let (path, index) = lilyframe_truetype::split_face(&faces[family]);
            let font = Face::read(outline::read_file(&path).unwrap(), index).unwrap();
            for c in text::code_points(&units[start..start + length]) {
                assert_ne!(font.glyph(c), 0, "{c:x} in {family}");
            }
        }
        start += length;
    }
    // (An icon of the page's own fonts is asked of no other; a file that is no font leaves the text as it is.)
    assert_eq!(runs.last().unwrap().1, "");
    let runs = fallback.runs(&folders::Asked { face: "/no/such/file", ..asked }, &units);
    assert_eq!(runs, [(units.len(), String::new())]);
}

#[test]
fn runs_are_written_within_their_room() {
    let runs: Vec<(usize, String)> = [(3, "arial"), (2, ""), (4, "a longer name"), (1, "arial")].map(|(n, s)| (n, s.to_string())).to_vec();
    let write = |most: usize, room: usize| {
        let (mut lengths, mut names) = (vec![-1i32; most + 1], vec![0xAAu8; room + 1]);
        // SAFETY: two arrays longer than said.
        let count = unsafe { text::write_runs(&runs, lengths.as_mut_ptr(), most as i32, names.as_mut_ptr(), room as i32) };
        assert!(lengths[most] == -1 && names[room] == 0xAA, "written past the end");
        lengths.truncate(count as usize);
        let end = names.iter().position(|&b| b == 0).unwrap_or(0);
        (lengths, String::from_utf8(names[..end].to_vec()).unwrap())
    };
    assert_eq!(write(8, 100), (vec![3, 2, 4, 1], "arial\n\na longer name\narial\n".to_string()));
    assert_eq!(write(2, 100), (vec![3, 7], "arial\n\n".to_string()));
    // A name that does not fit is left out with those after it: their runs keep the text's own face.
    assert_eq!(write(8, 12), (vec![3, 2, 4, 1], "arial\n\n".to_string()));
    assert_eq!(write(8, 0).0, [3, 2, 4, 1]);
    assert_eq!(write(0, 0).0.len(), 0);
}

#[test]
fn a_text_is_cut_where_its_font_may_change() {
    let cut = |text: &str| -> Vec<usize> {
        let units: Vec<u16> = text.encode_utf16().collect();
        text::clusters(&units).map(|cluster| cluster.count).collect()
    };
    assert_eq!(cut("abc"), [1, 1, 1]);
    assert_eq!(cut("e\u{301}x"), [2, 1]);
    assert_eq!(cut("👨\u{200d}👩\u{200d}👧!"), [5, 1]);
    assert_eq!(cut("🇫🇷🇯🇵"), [2, 2]);
    assert_eq!(cut("👍🏽1\u{fe0f}\u{20e3}"), [2, 3]);
    // Half a pair is a character of its own.
    assert_eq!(text::clusters(&[0xD83D, 0x41, 0xDE00]).count(), 3);
}

#[test]
fn installing_twice_is_harmless() {
    install();
    install();
}
