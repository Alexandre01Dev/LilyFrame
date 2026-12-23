//! The rasteriser of our own is tested on every system, on the fonts it has and on some made here; CoreText, the fonts of a
//! text's characters and the emoji sequences on macOS.

use std::sync::Arc;
use std::time::Instant;

use super::folders::{self, Fallback};
use super::outline::{self, Face};
use super::raster::{self, Budget, Part, Path, Place};
use super::sfnt::{self, Sfnt};
use super::{Faces, KEPT_FACES, MOST_FACES, Mask, MaskKind, install, png, text};

#[cfg(target_os = "macos")]
mod mac;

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
    let side = |glyph: &[u8]| i32::from(sfnt::i16_at(glyph, 2).unwrap_or(0));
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
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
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
    let lines: Vec<u8> =
        rgba.chunks_exact(w as usize * 4).flat_map(|line| std::iter::once(0).chain(line.iter().copied())).collect();
    let (a, b) =
        lines.iter().fold((1u32, 0u32), |(a, b), &byte| ((a + u32::from(byte)) % 65521, (b + a + u32::from(byte)) % 65521));
    let length = lines.len() as u16;
    let packed =
        [&[0x78, 1, 1][..], &length.to_le_bytes(), &(!length).to_le_bytes(), &lines, &(b << 16 | a).to_be_bytes()].concat();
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
    let glyphs = [
        box_glyph([0, 0, 50, 50]),
        box_glyph([0, 0, 100, 100]),
        box_glyph([50, 0, 100, 50]),
        box_glyph([10, 0, 30, 60]),
        Vec::new(),
    ];
    // Glyph 1 is glyph 1 in red, then glyph 2 in a blue half as strong, then glyph 3 in the text's colour.
    let colr = [be16(&[0, 1, 0, 14, 0, 20, 3]), be16(&[1, 0, 3]), be16(&[1, 0, 2, 1, 3, 0xFFFF])].concat();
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
    // Half as large, half a pixel down: a column of two pixels, each half covered by a row's average (the clear pixel is no
    // darker for its black).
    let small = font.draw(4, 2.0, 0.5, MaskKind::Smooth).unwrap();
    assert_eq!((small.left, small.top, small.w, small.h), (1, 2, 1, 2));
    assert_eq!(small.px, [128, 128, 0, 128, 0, 0, 255, 64]);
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
            let _ = font.draw(glyph, 100.0, 0.0, MaskKind::Plain);
        }
    }
    start.elapsed()
}

/// What our own rasteriser reads of a font.
const BROKEN_TABLES: &[&[u8; 4]] = &[
    b"head", b"hhea", b"hmtx", b"maxp", b"cmap", b"loca", b"glyf", b"CFF ", b"CFF2", b"fvar", b"COLR", b"CPAL", b"sbix", b"CBLC",
    b"CBDT",
];

#[test]
fn a_broken_font_neither_panics_nor_takes_long() {
    let system =
        ["Arial.ttf", "Zapfino.ttf", "STIXGeneral.otf", "NotoSansTifinagh-Regular.otf", "SFIndia.ttc", "Monaco.ttf", "SFNS.ttf"];
    let mut fonts = vec![("colours".to_string(), colored_font())];
    for file in
        font_files().iter().filter(|file| system.iter().any(|name| file.ends_with(name)) || !cfg!(target_os = "macos")).take(12)
    {
        let Some(font) = outline::read_file(file).and_then(|data| Sfnt::read(data, 0)) else { continue };
        // (Its first glyphs: a table of four megabytes copied a thousand times is all the test would do.)
        let mut font = font.only(BROKEN_TABLES);
        font.truncate(700_000);
        fonts.push((file.clone(), font));
    }
    let start = Instant::now();
    // (A thread a font: a panic in one fails the test.)
    let slowest: Vec<_> = std::thread::scope(|scope| {
        let tried: Vec<_> = fonts.iter().map(|(name, font)| scope.spawn(move || (try_broken(font), name))).collect();
        tried.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    let slowest = slowest.iter().max().unwrap();
    println!(
        "{} broken fonts, of {} files, in {:?}; the slowest in {slowest:?}",
        fonts.len() * BROKEN,
        fonts.len(),
        start.elapsed()
    );
    assert!(slowest.0.0.as_secs() < 20);
}

/// How many ways each font is broken.
const BROKEN: usize = 700;

/// The longest a broken font took, and which it was.
fn try_broken(font: &[u8]) -> (std::time::Duration, usize) {
    (0..BROKEN).map(|way| (try_font(broken_at(font, BROKEN_TABLES.len(), way), 0), way)).max().unwrap_or_default()
}

/// A font of `count` tables broken in one of these ways.
fn broken_at(font: &[u8], count: usize, way: usize) -> Vec<u8> {
    // (Its own dice, so that a slow one is found again by its number.)
    let mut dice = Dice(0x5EED_0F61_F05A_11CE ^ (way as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let table = |i: usize| Some((sfnt::offset_at(font, 20 + 16 * i)?, sfnt::offset_at(font, 24 + 16 * i)?));
    let tables: Vec<(usize, usize)> =
        (0..count).filter_map(table).filter(|&(at, length)| length > 0 && at < font.len()).collect();
    let mut broken = font.to_vec();
    if way.is_multiple_of(7) {
        broken.truncate(dice.next(font.len()));
    }
    for _ in 0..1 + dice.next(12) {
        let at = match dice.next(8) {
            // Anywhere, the directory, or the start of a table, where its counts and offsets are.
            0 => dice.next(font.len()),
            1 => dice.next(12 + 16 * count),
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
    broken
}

#[test]
fn a_table_of_too_many_characters_is_refused() {
    // Four thousand segments, each the whole plane: read one by one, two gigabytes of characters.
    let count = 4000usize;
    let mut cmap = be16(&[0, 1, 3, 1, 0, 12, 4, 0, 0, 2 * count as i32, 0, 0, 0]);
    cmap.extend(be16(&vec![0xFFFE; count]));
    cmap.extend(be16(&vec![0; 1 + 3 * count]));
    let font = made_font(&[box_glyph([0, 0, 50, 50])], &[(b"cmap", cmap)]);
    let start = Instant::now();
    assert!(Face::read(Arc::new(font), 0).is_none());
    assert!(start.elapsed().as_secs() < 1);
}

/// A glyph 1 of `count` layers, each the glyph 2, which draws nothing.
fn layered_font(glyphs: &[Vec<u8>], count: i32, more: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let colr = [be16(&[0, 1, 0, 14, 0, 20, count]), be16(&[1, 0, count]), be16(&[2, 0xFFFF]).repeat(count as usize)].concat();
    let cpal = [be16(&[0, 1, 1, 1, 0, 14, 0]), vec![0; 4]].concat();
    made_font(glyphs, &[&[(b"COLR", colr), (b"CPAL", cpal)], more].concat())
}

/// A `CFF ` INDEX, its offsets of four bytes.
fn index_of(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut index = [be16(&[objects.len() as i32]), vec![4]].concat();
    let ends = objects.iter().scan(1u32, |at, object| {
        *at += object.len() as u32;
        Some(*at)
    });
    index.extend(std::iter::once(1).chain(ends).flat_map(u32::to_be_bytes));
    index.extend(objects.concat());
    index
}

/// A `CFF ` table of these charstrings, and of a list of dictionaries when there is one.
fn cff_of(charstrings: &[Vec<u8>], fonts: &[u8]) -> Vec<u8> {
    let table = |glyphs: usize, fonts: usize| {
        let place = |at: usize| [vec![29], (at as u32).to_be_bytes().to_vec()].concat();
        let mut top = [place(glyphs), vec![17]].concat();
        // (As long without: a number the font would be known by.)
        top.extend(if fonts > 0 { [place(fonts), vec![12, 36]].concat() } else { [place(1), vec![12, 14]].concat() });
        [vec![1, 0, 4, 1], index_of(&[vec![65]]), index_of(&[top]), be16(&[0, 0])].concat()
    };
    let start = table(0, 1).len();
    let glyphs = index_of(charstrings);
    let fonts_at = if fonts.is_empty() { 0 } else { start + glyphs.len() };
    [&table(start, fonts_at)[..], &glyphs, fonts].concat()
}

#[test]
fn layers_that_draw_nothing_are_paid_for() {
    let kind = MaskKind::Plain;
    let mut slowest = std::time::Duration::ZERO;
    let mut drawn = |font: Vec<u8>| {
        let font = Face::read(Arc::new(font), 0).unwrap();
        let start = Instant::now();
        let mask = font.draw(1, 16.0, 0.0, kind);
        slowest = slowest.max(start.elapsed());
        mask
    };
    // Contours of one point each, as many as a glyph has: no line of them is drawn, all are read for each layer.
    let points = 32767i32;
    let ends: Vec<i32> = (0..points).collect();
    let dots = [be16(&[points, 0, 0, 0, 0]), be16(&ends), be16(&[0]), [0x39, 0xFF].repeat(128)].concat();
    let glyphs = [box_glyph([0, 0, 50, 50]), box_glyph([0, 0, 100, 100]), dots];
    assert_eq!(drawn(layered_font(&glyphs, 3, &[])).map(|mask| (mask.w, mask.kind)), Some((0, MaskKind::Color)));
    // (Too costly: the glyph's own outline is drawn, as for layers that are broken.)
    assert_eq!(drawn(layered_font(&glyphs, 300, &[])).map(|mask| (mask.w, mask.kind)), Some((16, kind)));
    // A charstring of two hundred thousand hints.
    let hints = [[139, 1].repeat(200_000), vec![14]].concat();
    let cff = cff_of(&[vec![14], vec![14], hints], &[]);
    let nothing = [Vec::new(), Vec::new(), Vec::new()];
    assert_eq!(
        drawn(layered_font(&nothing, 3, &[(b"CFF ", cff.clone())])).map(|mask| (mask.w, mask.kind)),
        Some((0, MaskKind::Color))
    );
    assert_eq!(drawn(layered_font(&nothing, 40, &[(b"CFF ", cff)])).map(|mask| (mask.w, mask.kind)), Some((0, kind)));
    println!("the slowest in {slowest:?}");
    assert!(slowest.as_secs() < 5, "{slowest:?}");
}

#[test]
fn a_font_of_long_dictionaries_opens_soon() {
    // 256 dictionaries, every other one the same four megabytes.
    let length = 4u32 << 20;
    let mut fonts = [be16(&[256]), vec![4]].concat();
    fonts.extend((0..257u32).flat_map(|i| (if i % 2 == 0 { 1 } else { length + 1 }).to_be_bytes()));
    fonts.extend(vec![139u8; length as usize]);
    let font = made_font(&[Vec::new(), Vec::new()], &[(b"CFF ", cff_of(&[vec![14], vec![14]], &fonts))]);
    let start = Instant::now();
    let font = Face::read(Arc::new(font), 0).unwrap();
    println!("opened in {:?}", start.elapsed());
    assert!(start.elapsed().as_secs() < 2, "{:?}", start.elapsed());
    assert_eq!(font.draw(1, 16.0, 0.0, MaskKind::Plain).map(|mask| mask.w), Some(0));
}

#[test]
fn an_outline_of_too_many_lines_is_refused() {
    // Curves of 64 lines each, three million together in a picture of a few pixels.
    let mut parts = vec![Part::Move([0.0, 0.0])];
    parts.extend((0..50_000).flat_map(|_| [Part::Quad([500.0, 0.25], [0.0, 0.5]), Part::Quad([500.0, 0.25], [0.0, 0.0])]));
    let place = Place { scale: 1.0, x: 0.0, y: 0.0 };
    let budget = &mut Budget::new();
    assert!(raster::fill(&Path { parts, overlaps: false }, place, budget).is_none());
    // (Refused while they are counted, not once they are drawn.)
    assert!(budget.spend(1 << 22).is_some());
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
    // A small glyph of a size past the largest is not drawn smaller than it is asked for.
    let small = write_file("small.ttf", &made_font(&[box_glyph([0, 0, 5, 5]), box_glyph([0, 0, 5, 5])], &[]));
    assert!((819..=823).contains(&faces.mask(&small, 16384.0, 65, 0, true).unwrap().w));
    assert_eq!(faces.mask(&small, 20000.0, 65, 0, true), None);
    let _ = std::fs::remove_file(small);
    assert_eq!(faces.mask(&format!("{font}#1"), 16.0, 65, 0, true), None, "a face past the file's last");
    assert_eq!(sfnt::file_has(&font, 0, b"glyf"), Some(true));
    assert_eq!(sfnt::file_has(&font, 0, b"COLR"), Some(false));
    assert_eq!(sfnt::file_has(&nothing, 0, b"glyf"), None);
    let _ = std::fs::remove_file(nothing);
    let _ = std::fs::remove_file(font);
}

#[test]
fn a_space_its_face_lacks_is_not_a_box() {
    // A font of "A" alone: the page engine sets its spaces with room of their own, and nothing is to be seen there.
    let made = write_file("spaces.ttf", &made_font(&[box_glyph([0, 0, 50, 50]), box_glyph([0, 0, 100, 100])], &[]));
    let mut faces = Faces::new();
    let system =
        font_files().into_iter().filter(|file| ["Arial.ttf", "Menlo.ttc", "Monaco.ttf"].iter().any(|f| file.ends_with(f)));
    for file in system.chain([made.clone()]) {
        for smooth in [false, true] {
            assert!(faces.mask(&file, 16.0, 0x1_2345, 0, smooth).unwrap().w > 0, "the box of {file}");
            for c in [0xA0, 0x2002, 0x2009, 0x200A, 0x202F, 0x205F, 0x3000, 0x3164, 0x85] {
                let mask = faces.mask(&file, 16.0, c, 0, smooth).unwrap();
                assert!(mask.px.iter().all(|&p| p == 0), "{c:x} in {file}");
            }
        }
    }
    let own = Face::read(outline::read_file(&made).unwrap(), 0).unwrap();
    assert_eq!(own.glyph(0x202F), 0);
    let _ = std::fs::remove_file(made);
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
    let folder: Vec<String> =
        ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/usr/share/fonts"].map(str::to_string).to_vec();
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
fn a_text_in_no_font_of_a_long_list_takes_no_longer() {
    // A hundred families the page names, all there, none with the text's characters.
    let font = made_font(&[box_glyph([0, 0, 50, 50]), box_glyph([0, 0, 100, 100])], &[]);
    let files: Vec<String> = (0..100).map(|i| write_file(&format!("listed-{i}.ttf"), &font)).collect();
    let faces = files.iter().enumerate().map(|(i, file)| (format!("listed {i}"), file.clone())).collect();
    let names: Vec<String> = (0..100).map(|i| format!("Listed {i}")).collect();
    let mut fallback = Fallback::new(faces);
    let asked = folders::Asked {
        face: &files[0],
        families: names.iter().map(String::as_str).collect(),
        bold: true,
        italic: false,
        locale: "",
    };
    let units: Vec<u16> = (0..20_000).map(|i| 0x4E00 + i % 2000).collect();
    let start = Instant::now();
    assert_eq!(fallback.runs(&asked, &units), [(units.len(), String::new())]);
    println!("no font of a hundred for 20000 characters in {:?}", start.elapsed());
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    // (Its last families are not looked in, its first ones are.)
    let runs = fallback.runs(&asked, &[0x42, 0x41]);
    assert_eq!(runs, [(2, String::new())]);
    for file in files {
        let _ = std::fs::remove_file(file);
    }
}

#[test]
fn a_list_of_families_has_an_end() {
    let long = "x".repeat(300);
    assert_eq!(text::families(&format!("Arial\n\n{long}\nTimes New Roman")), ["Arial", "Times New Roman"]);
    assert_eq!(text::families(&"a\n".repeat(1000)).len(), 256);
    assert_eq!(text::families("").len(), 0);
}

#[test]
fn runs_are_written_within_their_room() {
    let runs: Vec<(usize, String)> =
        [(3, "arial"), (2, ""), (4, "a longer name"), (1, "arial")].map(|(n, s)| (n, s.to_string())).to_vec();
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

/// The faces may be drawn from on another thread than the page's.
#[test]
fn faces_go_from_a_thread_to_another() {
    fn goes<T: Send>() {}
    goes::<Faces>();
    goes::<Mask>();
}

#[test]
fn installing_twice_is_harmless() {
    install();
    install();
}
