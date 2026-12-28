//! A font file read as a browser lays text out with it (the C# host's TrueTypeMetrics and TrueTypeKerning): unhinted
//! fractional advances from `hmtx` (whole pixels at the sizes the font has embedded bitmaps for, as Edge measures them:
//! `gdi_classic`), line metrics rounded as Chromium rounds them (`OS/2` win metrics unless
//! USE_TYPO_METRICS, `hhea` otherwise), the Unicode `cmap` (formats 12 and 4), and kerning from GPOS PairPos (the
//! `kern` feature of the Latin or default script), or Apple's `kerx` table, or the old `kern` one.
//!
//! One reader for the three crates that set text: the HTML/CSS compiler, the host and the SVG engine (each names it in
//! its own `truetype` module, with the `Measure` it measures by), so that a font from a page is parsed by one code
//! whichever crate reads it. No dependency.

// As std's, but a line to a stream nobody reads any more is dropped: std's stop the program there, and the browser that
// started this one may have ended (its pipe is then closed).
#[cfg(not(test))]
#[allow(unused_macros)]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*) + "\n";
        let _ = ::std::io::Write::write_all(&mut ::std::io::stderr(), line.as_bytes());
    }};
}

use std::cell::Cell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

mod kept;
mod ligatures;

pub use kept::written_whole;
use kept::{Kept, Map};

/// How many of the screen's pixels a CSS pixel covers (a double's bits; 1 unless the host says otherwise): what
/// `line_metrics` rounds to. Chromium lays a page out in the screen's pixels, so on a Retina screen a line's ascent and
/// descent are whole halves of a CSS pixel: an 11.5 px line was 11, and each row of a table a half pixel short.
static SCREEN_SCALE: AtomicU64 = AtomicU64::new(1f64.to_bits());

thread_local! {
    /// The zoom of the page this thread measures for (`set_zoom`).
    static ZOOM: Cell<f64> = const { Cell::new(1.0) };
}

/// The page this thread measures for from now on is zoomed so much (1 for 100 %; what is no zoom is 1): `screen_scale` is
/// that many times the screen's, as Chromium lays a page out in the pixels its zoom gives it. The zoom before, to put back.
/// A thread's own: the pages of a process each have theirs, a window's and its views'.
pub fn set_zoom(zoom: f64) -> f64 {
    ZOOM.replace(if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 })
}

/// The window's screen has this many pixels a CSS pixel from now on (`screen_scale`); 1 for a value that is no scale. One
/// within a hundredth of the last is the same screen's (a window's pixels over its rounded size), whose lines stay.
pub fn set_screen_scale(scale: f64) {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    if (scale - f64::from_bits(SCREEN_SCALE.load(Ordering::Relaxed))).abs() >= 0.01 {
        SCREEN_SCALE.store(scale.to_bits(), Ordering::Relaxed);
    }
}

/// The screen's pixels a CSS pixel covers, as `set_screen_scale` last said, times the zoom of the page measured for
/// (`set_zoom`).
pub fn screen_scale() -> f64 {
    f64::from_bits(SCREEN_SCALE.load(Ordering::Relaxed)) * ZOOM.get()
}

/// What the crates that read fonts measure differently, a type of each: `Fractional` (the compiler, the SVG engine) and
/// `Edge` (the host).
pub trait Measure {
    /// Whether `TrueType::glyph`, and the kerning pairs through it, give a glyph code point's glyph
    /// (`glyph_code_point`) before the character map's. `has` and `advance` take glyph code points either way.
    const NAMED_GLYPHS: bool = false;
    /// Whether an advance is a whole number of pixels at the sizes Edge measures the font as GDI did
    /// (`TrueType::gdi_classic`); without, the bitmap strikes, `gasp` and `name` tables are not read at all and
    /// `gdi_classic` is false at every size.
    const GDI_CLASSIC: bool = false;
    /// The largest font file `TrueType::load` reads, its length asked first; None for no bound.
    const MAX_FILE: Option<u64> = None;
}

/// The HTML/CSS compiler's measure and the SVG engine's: unhinted fractional advances; a glyph code point is measured
/// but not kerned; no bound on a file's length.
pub enum Fractional {}

impl Measure for Fractional {}

/// The host's measure, as Edge sets text: whole pixels at the sizes of a font's bitmap strikes, glyph code points
/// kerned as characters, files of at most `MAX_FONT_FILE`.
pub enum Edge {}

impl Measure for Edge {
    const NAMED_GLYPHS: bool = true;
    const GDI_CLASSIC: bool = true;
    const MAX_FILE: Option<u64> = Some(MAX_FONT_FILE);
}

pub struct TrueType<M: Measure> {
    pub units_per_em: u16,
    /// The same to a fraction, which measures are made with: a font an @font-face rule's `size-adjust` makes larger or
    /// smaller has 1052.63 for 1000 at 95 %, which its head cannot say (`EM`).
    pub em: f64,
    /// The width of the box every glyph fits in (head's xMax - xMin), in font units: Chromium's maximum character width
    /// on Windows, which sizes a text field (`size`).
    pub box_width: u32,
    /// What CSS's `ex` is, in font units: the top of the glyph of `x` on macOS and where OS/2 says no sxHeight (as
    /// Chromium has it: `SimpleFontData`, Skia), else that. 0 where the font says neither.
    pub x_height: i16,
    /// The capitals' height OS/2 says (sCapHeight), in font units, 0 where it says none.
    pub cap_height: i16,
    /// How thick the font says an underline is (post's underlineThickness), in font units, 0 where it says none.
    pub underline: i16,
    advances: Vec<u16>,
    glyphs: CharacterMap,
    vertical: Vertical,
    kerning: Kerning,
    ligatures: ligatures::Ligatures,
    /// The sizes (1 to 255 pixels per em, a bit each) Edge measures it at in whole pixels (`gdi_sizes`), found once
    /// when the font is read: `gdi_classic` reads a bit.
    gdi: [u64; 4],
    measure: PhantomData<M>,
}

/// The sizes of a font's embedded bitmap strikes as Skia counts them (`has_bitmap_strike`): square ones of more than
/// three glyphs.
fn bitmap_strikes(eblc: &[u8]) -> Vec<u8> {
    let mut strikes = Vec::new();
    let (Some(0x0002_0000), Some(count)) = (u32_at(eblc, 0), u32_at(eblc, 4)) else { return strikes };
    if count > 1024 {
        return strikes;
    }
    for i in 0..count as usize {
        let at = 8 + 48 * i;
        let (Some(first), Some(last), Some(&[x, y])) = (u16_at(eblc, at + 40), u16_at(eblc, at + 42), eblc.get(at + 44..at + 46))
        else {
            break;
        };
        if x == y && last >= first + 3 {
            strikes.push(x);
        }
    }
    strikes
}

/// The families Blink asks no embedded bitmaps of (`bitmap_glyphs_block_list.cc`, Chromium 158, BSD).
const BLOCKED_FAMILIES: &[&str] = &["Calibri", "Courier New"];

/// The size macOS draws Apple Color Emoji at when it is asked for one, both in the screen's pixels: larger under 24, up to a
/// quarter (CoreText's own advances, ascent and descent at 16 sizes from 8 to 48).
pub fn emoji_size(size: f64) -> f64 {
    if size <= 16.0 {
        size * 1.25
    } else if size < 24.0 {
        12.0 + size / 2.0
    } else {
        size
    }
}

/// The advance of `ems` of Apple Color Emoji at `size` CSS pixels: whole pixels of the screen, as Chromium has those of a
/// font of pictures (at 16 px, 20 on a screen of one pixel a CSS pixel, 16 on one of two).
pub fn emoji_advance(ems: f64, size: f64) -> f64 {
    let scale = screen_scale();
    (ems * emoji_size(size * scale)).round() / scale
}

/// The families whose ascent Blink raises on macOS by 15 % of their height, to stand as their Microsoft counterparts do
/// (`FontMetrics::AscentDescentWithHacks`).
const RAISED_FAMILIES: &[&str] = &["Times", "Helvetica", "Courier"];

/// Whether a font's family (`name` table, name 1: the Windows Unicode record in English when there is one, else the
/// first Windows record, else the first Macintosh one) is one of `families`. The record is chosen by its rank
/// before any of its string is read, and the string compared where it lies: nothing is decoded nor allocated (the
/// audit of lily/edge-line-fit, M2: 4 096 records naming the same 64 KB took 0.9 s a font).
fn family_among(name: &[u8], families: &[&str]) -> bool {
    let (Some(count), Some(strings)) = (u16_at(name, 2), u16_at(name, 4)) else { return false };
    // (rank, platform, the string's bytes)
    let mut found: Option<(u32, u32, &[u8])> = None;
    for i in 0..(count as usize).min(MAX_NAMES) {
        let at = 6 + 12 * i;
        let (Some(platform), Some(language), Some(id)) = (u16_at(name, at), u16_at(name, at + 4), u16_at(name, at + 6))
        else {
            break;
        };
        if id != 1 || !matches!(platform, 1 | 3) {
            continue;
        }
        // Windows, English (United States) first; then any Windows record; then Macintosh.
        let rank = match (platform, language) {
            (3, 0x0409) => 0,
            (3, _) => 1,
            _ => 2,
        };
        if found.is_some_and(|(best, ..)| rank >= best) {
            continue;
        }
        let (Some(length), Some(offset)) = (u16_at(name, at + 8), u16_at(name, at + 10)) else { break };
        let start = strings as usize + offset as usize;
        if let Some(bytes) = name.get(start..start + length as usize) {
            found = Some((rank, platform, bytes));
        }
    }
    let Some((_, platform, bytes)) = found else { return false };
    families.iter().any(|family| {
        if platform == 3 {
            // UTF-16, big-endian.
            bytes.len() == 2 * family.len()
                && bytes.chunks_exact(2).zip(family.bytes()).all(|(pair, letter)| pair[0] == 0 && pair[1] == letter)
        } else {
            bytes == family.as_bytes()
        }
    })
}

/// The most `name` records looked at for the family.
const MAX_NAMES: usize = 4096;

/// The sizes (pixels per em, 1 to 255: bit `ppem` of the four words) at which Skia measures a font as GDI did, from
/// its bitmap strikes and its `gasp` table (versions 0 and 1): a strike at that size, or anywhere in the size's
/// `gasp` range when that range is grid-fitted only (`GASP_GRIDFIT` alone; a range is from the one before's last size
/// plus one to its own last size, the first range a size is not past). One pass over the ranges, whatever their
/// number (the audit of lily/edge-line-fit, M1: 65 535 ranges were walked again for each advance, 100 µs each).
fn gdi_sizes(strikes: &[u8], gasp: &[u8]) -> [u64; 4] {
    let mut has = [0u64; 4];
    for &strike in strikes {
        has[usize::from(strike) / 64] |= 1 << (strike % 64);
    }
    let strike_in = |from: u32, to: u32| (from.max(1)..=to.min(255)).any(|ppem| has[ppem as usize / 64] >> (ppem % 64) & 1 != 0);
    let count = match (u16_at(gasp, 0), u16_at(gasp, 2)) {
        (Some(0 | 1), Some(count)) => count as usize,
        _ => 0,
    };
    let range = |index: usize| (index < count).then(|| (u16_at(gasp, 4 + 4 * index), u16_at(gasp, 6 + 4 * index))).and_then(|(last, flags)| Some((last?, flags?)));
    let mut sizes = [0u64; 4];
    // The first range a size is not past is not before the one of a smaller size: the ranges are walked once.
    let (mut index, mut first) = (0usize, 0u32);
    // Whether a strike lies in the current range, found once for it.
    let mut in_range: Option<bool> = None;
    for ppem in 1u32..=255 {
        let mut current = range(index);
        while let Some((last, _)) = current
            && ppem > last
        {
            first = last.saturating_add(1);
            index += 1;
            in_range = None;
            current = range(index);
        }
        let classic = match current {
            // Grid-fitted only: the whole range counts.
            Some((last, 1)) => *in_range.get_or_insert_with(|| strike_in(first, last)),
            _ => strike_in(ppem, ppem),
        };
        if classic {
            sizes[ppem as usize / 64] |= 1 << (ppem % 64);
        }
    }
    sizes
}

#[derive(Debug, Clone, Copy, Default)]
struct Vertical {
    hhea_ascender: i32,
    hhea_descender: i32,
    hhea_line_gap: i32,
    win_ascent: i32,
    win_descent: i32,
    typo_ascender: i32,
    typo_descender: i32,
    typo_line_gap: i32,
    use_typo: bool,
    /// It has vertical advances (`vhea`, `vmtx`).
    advances: bool,
    /// One of `RAISED_FAMILIES`.
    raised: bool,
    /// Apple Color Emoji, on macOS (`emoji_size`).
    emoji: bool,
    /// Outlines other than CFF's: CoreText then has the metrics in 16.16 ems (`TrueType::mac_line_metrics`).
    fixed: bool,
}

impl Vertical {
    /// Ascent, descent (positive) and line gap in the font's units as Chromium has them on macOS: `hhea`'s, whatever
    /// OS/2 says (USE_TYPO_METRICS too), else the typo ones. Before, a font whose win metrics are taller (Roboto's, a
    /// good many web fonts') had taller lines than in Chrome.
    fn mac(self) -> (i32, i32, i32) {
        if self.hhea_ascender != 0 || self.hhea_descender != 0 {
            (self.hhea_ascender, -self.hhea_descender, self.hhea_line_gap)
        } else if self.typo_ascender != 0 || self.typo_descender != 0 {
            (self.typo_ascender, -self.typo_descender, self.typo_line_gap)
        } else {
            (self.win_ascent, self.win_descent, 0)
        }
    }
}

fn u16_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?) as u32)
}

fn i16_at(d: &[u8], at: usize) -> Option<i32> {
    Some(i16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?) as i32)
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// A code point of Supplementary Private Use Area-B from U+100000 that names a glyph: U+100000 + n is glyph n (MathML's
/// glyph variants, which no code point maps to; the engine draws them so, the C# TrueTypeMetrics measures them so).
pub fn glyph_code_point(c: u32) -> Option<u32> {
    (GLYPH_CODE_POINTS..=0x10_FFFD).contains(&c).then(|| c - GLYPH_CODE_POINTS)
}

/// The code point that names glyph 0 (`glyph_code_point`).
pub const GLYPH_CODE_POINTS: u32 = 0x10_0000;

/// The largest font file read (256 MB, as lilyframe-svg's `MAX_IN_MEMORY`): a larger one is not loaded. The check of
/// main after the merge of 26/11, F-1: `load` read a file whole without a bound, so a page whose font named a file of
/// several GB held all of it in memory, once a face it named (`#0`, `#1`...).
pub const MAX_FONT_FILE: u64 = 256 << 20;

/// A font path as this platform opens it: as it is on Windows; elsewhere its separators as `/` (the compiler's
/// `site::os_path`, which names the files fonts are loaded from).
fn os_path(path: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(windows) { std::borrow::Cow::Borrowed(path) } else { std::borrow::Cow::Owned(path.replace('\\', "/")) }
}

/// The box of `glyph` in face `face` (its left, bottom, right and top), from the TrueType outlines (`head`, `loca`,
/// `glyf`): None for a font of other outlines, or an empty glyph.
fn glyph_box(face: usize, glyph: u32, read: &mut dyn FnMut(u64, &mut [u8]) -> Option<()>) -> Option<[i16; 4]> {
    let mut word = |at: u64| -> Option<u32> {
        let mut bytes = [0; 4];
        read(at, &mut bytes)?;
        Some(u32::from_be_bytes(bytes))
    };
    let at = if word(0)? == 0x7474_6366 { u64::from(word(12 + 4 * face as u64)?) } else { 0 };
    let (mut head, mut loca, mut glyf) = (None, None, None);
    for i in 0..u64::from(word(at + 2)? & 0xFFFF) {
        let record = at + 12 + 16 * i;
        let place = match &word(record)?.to_be_bytes() {
            b"head" => &mut head,
            b"loca" => &mut loca,
            b"glyf" => &mut glyf,
            _ => continue,
        };
        *place = Some((u64::from(word(record + 8)?), u64::from(word(record + 12)?)));
    }
    let ((head, _), (loca, loca_length), (glyf, glyf_length)) = (head?, loca?, glyf?);
    let glyph = u64::from(glyph);
    // (`indexToLocFormat`, head's last field but one: the glyphs' offsets by halves in 16 bits, or whole in 32.)
    let short = word(head + 48)? & 0xFFFF == 0;
    if (glyph + 2) * if short { 2 } else { 4 } > loca_length {
        return None;
    }
    let (from, to) = if short {
        let both = word(loca + 2 * glyph)?;
        (u64::from(both >> 16) * 2, u64::from(both & 0xFFFF) * 2)
    } else {
        (u64::from(word(loca + 4 * glyph)?), u64::from(word(loca + 4 * glyph + 4)?))
    };
    // (Its header: the number of contours, then xMin, yMin, xMax and yMax.)
    if from + 10 > to || to > glyf_length {
        return None;
    }
    let (low, high) = (word(glyf + from + 2)?, word(glyf + from + 6)?);
    Some([(low >> 16) as u16 as i16, low as u16 as i16, (high >> 16) as u16 as i16, high as u16 as i16])
}

/// Of the font file `file`, `length` bytes long, what `TrueType::parse_face` reads of its face `face`: a font of that
/// face's tables alone, and the face's index in it. The outlines and the bitmaps are most of a file (a system's
/// collection has tens of megabytes of them): read whole for each face a page names, they were a tenth of what a page's
/// main thread did as it loaded. The whole file where the face's tables would be more than it (they overlap).
/// `classic`: with the tables of the measure's `GDI_CLASSIC`.
fn face_tables(file: &mut (impl std::io::Read + std::io::Seek), length: u64, face: usize, classic: bool) -> Option<(Vec<u8>, usize)> {
    let mut part = |at: u64, count: u64| -> Option<Vec<u8>> {
        if at.checked_add(count)? > length {
            return None;
        }
        file.seek(std::io::SeekFrom::Start(at)).ok()?;
        let mut bytes = vec![0; usize::try_from(count).ok()?];
        file.read_exact(&mut bytes).ok()?;
        Some(bytes)
    };
    let mut at = 0;
    if u32_at(&part(0, 4)?, 0)? == 0x7474_6366 {
        if face >= u32_at(&part(8, 4)?, 0)? as usize {
            return None;
        }
        at = u64::from(u32_at(&part(12 + 4 * face as u64, 4)?, 0)?);
    }
    let header = part(at, 12)?;
    let records = part(at + 12, 16 * u64::from(u16_at(&header, 4)?))?;
    let read: &[&[u8; 4]] = &[b"head", b"hhea", b"hmtx", b"OS/2", b"name", b"GPOS", b"kerx", b"kern", b"cmap", b"GSUB", b"morx", b"vhea", b"vmtx", b"sbix", b"post", b"EBLC", b"gasp"];
    let read = if classic { read } else { &read[..15] };
    // (Of two records of a name the last, as `parse_face` takes them; one past the file's end is a table it has not.)
    let tables: Vec<(&[u8], u64, u64)> = read
        .iter()
        .filter_map(|tag| records.chunks_exact(16).rfind(|record| record[..4] == tag[..]))
        .filter_map(|record| Some((&record[..4], u64::from(u32_at(record, 8)?), u64::from(u32_at(record, 12)?))))
        .filter(|(_, from, count)| from + count <= length)
        // (Only whether it has one is asked of these; of the last, how thick a line under a text is.)
        .map(|(tag, from, count)| {
            let read = match tag {
                b"morx" | b"vmtx" | b"sbix" => 8,
                b"post" => 12,
                _ => count,
            };
            (tag, from, count.min(read))
        })
        .collect();
    let directory = 12 + 16 * tables.len() as u64;
    if directory + tables.iter().map(|(_, _, count)| count).sum::<u64>() > length {
        return Some((part(0, length)?, face));
    }
    let mut font = header[..4].to_vec();
    font.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    font.extend_from_slice(&[0; 6]);
    let mut offset = directory;
    for (tag, _, count) in &tables {
        font.extend_from_slice(tag);
        font.extend_from_slice(&[0; 4]);
        font.extend_from_slice(&(offset as u32).to_be_bytes());
        font.extend_from_slice(&(*count as u32).to_be_bytes());
        offset += count;
    }
    for (_, from, count) in &tables {
        font.extend(part(*from, *count)?);
    }
    Some((font, 0))
}

/// The table of our own in which a font we made says its em to a fraction (16.16 font units).
pub const EM: &[u8; 4] = b"LFem";

/// `EM`'s value, for a font whose head says `units`: that where there is none, or where it is not that one to a fraction
/// (any font of the web may hold a table of this name).
pub fn exact_em(table: Option<&[u8]>, units: u16) -> f64 {
    let units = f64::from(units);
    table.and_then(|table| u32_at(table, 0)).map(|em| f64::from(em) / 65536.0).filter(|em| (em - units).abs() <= 0.5).unwrap_or(units)
}

impl<M: Measure> TrueType<M> {
    /// A font file, or a collection's face named "path#index" (msyh.ttc#1: the C# host's TrueTypeMetrics.Load). None for
    /// a file larger than the measure's `MAX_FILE` (its length asked first: nothing of it is read).
    pub fn load(path: &str) -> Option<Self> {
        let (file, face) = split_face(path);
        let mut file = std::fs::File::open(&*os_path(&file)).ok()?;
        let length = file.metadata().ok()?.len();
        if M::MAX_FILE.is_some_and(|max| length > max) {
            return None;
        }
        if kept::lasting(path)
            && let Some(map) = Map::over(&file, length).map(Arc::new)
        {
            return Self::parse_from(map.bytes(), face, Some(&map));
        }
        let (tables, index) = face_tables(&mut file, length, face, M::GDI_CLASSIC)?;
        let mut font = Self::parse_face(&tables, index)?;
        // (The outlines are not among those tables.)
        use std::io::{Read, Seek};
        let mut read = |at: u64, bytes: &mut [u8]| -> Option<()> {
            file.seek(std::io::SeekFrom::Start(at)).ok()?;
            file.read_exact(bytes).ok()
        };
        font.measure_x(face, &mut read);
        Some(font)
    }

    /// `x_height` from the glyph of `x`, where it is what counts: `read` fills bytes from an offset of the whole font.
    fn measure_x(&mut self, face: usize, read: &mut dyn FnMut(u64, &mut [u8]) -> Option<()>) {
        if (cfg!(target_os = "macos") || self.x_height == 0)
            && let Some([.., top]) = self.glyphs.get('x' as u32).filter(|&glyph| glyph != 0).and_then(|glyph| glyph_box(face, glyph, read))
            && top > 0
        {
            self.x_height = top;
        }
    }

    /// The box of the outlines of `text`, on one line at `size` pixels in this font (loaded from `path`), from its start on
    /// its baseline: its left, its bottom (negative below the baseline), its right and its top. None for a font of other
    /// outlines, a character without a glyph, or a text that draws nothing.
    pub fn ink(&self, path: &str, text: &str, size: f64) -> Option<[f64; 4]> {
        use std::io::{Read, Seek};
        let (file, face) = split_face(path);
        let mut file = std::fs::File::open(&*os_path(&file)).ok()?;
        let mut read = |at: u64, bytes: &mut [u8]| -> Option<()> {
            file.seek(std::io::SeekFrom::Start(at)).ok()?;
            file.read_exact(bytes).ok()
        };
        let unit = size / self.em;
        let (mut at, mut before, mut ink) = (0.0, None, None::<[f64; 4]>);
        for c in text.chars() {
            let glyph = self.glyph(c as u32)?;
            at += before.map_or(0.0, |before| self.glyph_kerning(before, glyph, size));
            if let Some(outlines) = glyph_box(face, glyph, &mut read) {
                let [left, bottom, right, top] = outlines.map(|edge| f64::from(edge) * unit);
                let own = [at + left, bottom, at + right, top];
                ink = Some(ink.map_or(own, |ink| [ink[0].min(own[0]), ink[1].min(own[1]), ink[2].max(own[2]), ink[3].max(own[3])]));
            }
            at += self.advance(c as u32, size)?;
            before = Some(glyph);
        }
        ink
    }

    pub fn parse(font: &[u8]) -> Option<Self> {
        Self::parse_face(font, 0)
    }

    /// A single font, or face `face` of a collection ('ttcf': its tables at the face's offset).
    pub fn parse_face(font: &[u8], face: usize) -> Option<Self> {
        Self::parse_from(font, face, None)
    }

    /// `parse_face`, `font` being the whole of `map` when there is one.
    fn parse_from(font: &[u8], face: usize, map: Option<&Arc<Map>>) -> Option<Self> {
        let at = if u32_at(font, 0)? == 0x7474_6366 {
            if face >= u32_at(font, 8)? as usize {
                return None;
            }
            u32_at(font, 12 + 4 * face)? as usize
        } else {
            0
        };
        let version = u32_at(font, at)?;
        if !matches!(version, 0x0001_0000 | 0x7472_7565 | 0x4F54_544F) {
            return None;
        }
        let count = u16_at(font, at + 4)? as usize;
        let mut tables: HashMap<[u8; 4], (usize, usize)> = HashMap::new();
        for i in 0..count {
            let record = at + 12 + 16 * i;
            let tag: [u8; 4] = font.get(record..record + 4)?.try_into().ok()?;
            tables.insert(tag, (u32_at(font, record + 8)? as usize, u32_at(font, record + 12)? as usize));
        }
        let table = |tag: &[u8; 4]| -> Option<&[u8]> {
            let &(offset, len) = tables.get(tag)?;
            font.get(offset..offset.checked_add(len)?)
        };
        let head = table(b"head")?;
        let units_per_em = u16_at(head, 18)? as u16;
        if !(16..=16384).contains(&units_per_em) {
            return None;
        }
        let em = exact_em(table(EM), units_per_em);
        let box_width = (i16_at(head, 40).unwrap_or(0) as i32 - i16_at(head, 36).unwrap_or(0) as i32).max(0) as u32;
        let hhea = table(b"hhea")?;
        let metric_count = u16_at(hhea, 34)? as usize;
        let hmtx = table(b"hmtx")?;
        if metric_count == 0 || hmtx.len() < metric_count * 4 {
            return None;
        }
        let advances: Vec<u16> = (0..metric_count).map(|i| u16_at(hmtx, 4 * i).unwrap_or(0) as u16).collect();
        let mut vertical = Vertical {
            hhea_ascender: i16_at(hhea, 4)?,
            hhea_descender: i16_at(hhea, 6)?,
            hhea_line_gap: i16_at(hhea, 8)?,
            fixed: version != 0x4F54_544F,
            ..Vertical::default()
        };
        if let Some(os2) = table(b"OS/2").filter(|t| t.len() >= 78) {
            vertical.use_typo = u16_at(os2, 62)? & 0x80 != 0;
            vertical.typo_ascender = i16_at(os2, 68)?;
            vertical.typo_descender = i16_at(os2, 70)?;
            vertical.typo_line_gap = i16_at(os2, 72)?;
            vertical.win_ascent = u16_at(os2, 74)? as i32;
            vertical.win_descent = u16_at(os2, 76)? as i32;
        }
        vertical.advances = table(b"vhea").is_some_and(|t| t.len() >= 36 && u16_at(t, 34).is_some_and(|count| count > 0)) && table(b"vmtx").is_some_and(|t| !t.is_empty());
        vertical.raised = table(b"name").is_some_and(|name| family_among(name, RAISED_FAMILIES));
        vertical.emoji = cfg!(target_os = "macos") && table(b"sbix").is_some() && table(b"name").is_some_and(|name| family_among(name, &["Apple Color Emoji"]));
        // (sxHeight: in version 2 of the table and later. The glyph of x tells better: `measure_x`.)
        let x_height = table(b"OS/2").filter(|t| t.len() >= 88 && u16_at(t, 0).is_some_and(|v| v >= 2)).and_then(|t| i16_at(t, 86)).unwrap_or(0) as i16;
        let cap_height = table(b"OS/2").filter(|t| t.len() >= 90 && u16_at(t, 0).is_some_and(|v| v >= 2)).and_then(|t| i16_at(t, 88)).unwrap_or(0) as i16;
        let underline = table(b"post").and_then(|t| i16_at(t, 10)).unwrap_or(0) as i16;
        let kerning = Kerning::read_from(Kept::of(table(b"GPOS").unwrap_or(&[]), map), table(b"kerx").unwrap_or(&[]), table(b"kern").unwrap_or(&[]));
        let gdi = if M::GDI_CLASSIC {
            // Blink asks no embedded bitmaps of two families (`BLOCKED_FAMILIES`): they keep their fractional advances at
            // every size.
            let blocked = table(b"name").is_some_and(|name| family_among(name, BLOCKED_FAMILIES));
            let strikes = if blocked { Vec::new() } else { table(b"EBLC").map(bitmap_strikes).unwrap_or_default() };
            gdi_sizes(&strikes, table(b"gasp").unwrap_or(&[]))
        } else {
            [0; 4]
        };
        let glyphs = character_map(table(b"cmap")?)?;
        let mut ligatures = ligatures::Ligatures::read(table(b"GSUB").unwrap_or(&[]), table(b"morx").is_some_and(|t| !t.is_empty()));
        for c in 0..128u32 {
            if glyphs.get(c).is_some_and(|g| g != 0 && ligatures.begins(g as u16)) {
                ligatures.ascii |= 1 << c;
            }
        }
        let mut parsed = TrueType { units_per_em, em, box_width, x_height, cap_height, underline, advances, glyphs, vertical, kerning, ligatures, gdi, measure: PhantomData };
        parsed.measure_x(face, &mut |at, bytes| {
            let at = usize::try_from(at).ok()?;
            bytes.copy_from_slice(font.get(at..at.checked_add(bytes.len())?)?);
            Some(())
        });
        Some(parsed)
    }

    /// Whether the font maps `c` to a glyph (glyph 0, "missing", does not count); a glyph code point names one.
    pub fn has(&self, c: u32) -> bool {
        glyph_code_point(c).is_some() || self.glyphs.get(c).is_some_and(|g| g != 0)
    }

    /// The glyph the character map gives `c`; with the measure's `NAMED_GLYPHS`, a glyph code point's glyph first
    /// (kerning reads characters through it).
    pub fn glyph(&self, c: u32) -> Option<u32> {
        let named = if M::NAMED_GLYPHS { glyph_code_point(c) } else { None };
        named.or_else(|| self.glyphs.get(c).filter(|&g| g != 0))
    }

    /// Whether Edge measures the font at `size` pixels as GDI did (always false for a measure without `GDI_CLASSIC`), each advance a whole number of pixels: Skia's
    /// DirectWrite scaler takes `DWRITE_MEASURING_MODE_GDI_CLASSIC` when embedded bitmaps are wanted (Blink asks for
    /// them) and the font has a bitmap strike at that size, or anywhere in its `gasp` range when that range is
    /// grid-fitted only (`SkScalerContext_win_dw.cpp`, `SkScalerContext_DW`'s constructor and `has_bitmap_strike`, Skia
    /// m158, BSD; read and reimplemented). Cambria has strikes at 12, 13, 15, 16, 17 and 19: Edge 158 sets "season" 42
    /// px wide in Cambria at 15 px, its `hmtx` advances add up to 43.86 (and a line of a justified column 270 px wide
    /// took a word less than Edge's: corpus layout-multicol). Calibri has the same strikes, and Blink asks none of it
    /// (`TrueType::load`): its advances stay fractional.
    pub fn gdi_classic(&self, size: f64) -> bool {
        // The size Skia asks GDI-compatible metrics for, rounded to 1/64, then truncated to pixels per em (NaN, 0 and
        // what is past a strike's size are no size of the set).
        let ppem = ((size * 64.0).round() / 64.0).trunc();
        if !(1.0..=255.0).contains(&ppem) {
            return false;
        }
        let ppem = ppem as usize;
        self.gdi[ppem / 64] >> (ppem % 64) & 1 != 0
    }

    /// The advance of `c` at `size` pixels, `None` when the font has no glyph for it: a whole number of pixels where
    /// Edge measures the font as GDI did (`gdi_classic`), the advance at the size rounded to whole pixels per em, rounded
    /// (Edge's widths for Cambria at 15 px, nine strings probed; at 12.5 and 12.9 px its widths at 13, at 15.5 those at
    /// 16, at 13.5 and 19.5 whole pixels of 14 and 20, sizes it has no strike for), for a measure of `GDI_CLASSIC`;
    /// a glyph code point's glyph's.
    pub fn advance(&self, c: u32, size: f64) -> Option<f64> {
        let glyph = match glyph_code_point(c) {
            Some(named) => named,
            None => match self.glyph(c) {
                Some(glyph) => glyph,
                None => return self.missing_space(c, size),
            },
        } as usize;
        // A default ignorable takes no room whatever the font gives it, as HarfBuzz hides it (Segoe UI Emoji's VS16 is
        // 21.97 px wide at 16 px; a ❤️ is one heart wide in Edge): the C# TrueTypeMetrics.Advance.
        if default_ignorable(c) {
            return Some(0.0);
        }
        let advance = self.advances[glyph.min(self.advances.len() - 1)];
        if self.vertical.emoji {
            return Some(emoji_advance(advance as f64 / self.em, size));
        }
        if !M::GDI_CLASSIC {
            return Some(advance as f64 * size / self.em);
        }
        let advance = advance as f64 / self.em;
        Some(if self.gdi_classic(size) { (advance * size.round()).round() } else { advance * size })
    }

    /// The advance of a character no font has a glyph for, in the first font of its text: that of the box this font draws
    /// for it (glyph 0), as Chromium shapes it. None for a character that shows nothing: white space, controls, the default
    /// ignorables, the soft hyphen and the Hangul fillers.
    pub fn box_advance(&self, c: u32, size: f64) -> Option<f64> {
        let shows = !default_ignorable(c) && !matches!(c, 0x115F | 0x1160 | 0x3164 | 0xFFA0) && char::from_u32(c).is_some_and(|c| !c.is_whitespace() && !c.is_control() && c != '\u{AD}');
        shows.then(|| self.advances[0] as f64 * size / self.em)
    }

    /// The advance of a space character the font has no glyph for but its plain space, as HarfBuzz sets it with that glyph
    /// (`hb-ot-shape-fallback.cc`, `_hb_ot_shape_fallback_spaces`): a part of an em, a digit's or a full stop's advance,
    /// half a space for U+202F (a French page in a web font without it). None for any other character.
    fn missing_space(&self, c: u32, size: f64) -> Option<f64> {
        let em = |parts: f64| Some(size / parts);
        self.glyph(0x20)?;
        match c {
            0xA0 => self.advance(0x20, size),
            0x2000 | 0x2002 => em(2.0),
            0x2001 | 0x2003 => em(1.0),
            0x2004 => em(3.0),
            0x2005 => em(4.0),
            0x2006 => em(6.0),
            0x2007 => ('0'..='9').find_map(|digit| self.glyph(digit as u32).and_then(|_| self.advance(digit as u32, size))),
            0x2008 => ['.', ','].into_iter().find_map(|mark| self.glyph(mark as u32).and_then(|_| self.advance(mark as u32, size))),
            0x2009 => em(5.0),
            0x200A => em(16.0),
            0x202F => self.advance(0x20, size).map(|space| space / 2.0),
            0x205F => em(4.5),
            _ => None,
        }
    }

    /// The advance of glyph `glyph` at `size` pixels (the SVG engine's text, set by glyph).
    pub fn glyph_advance(&self, glyph: u32, size: f64) -> f64 {
        let advance = self.advances[(glyph as usize).min(self.advances.len() - 1)];
        advance as f64 * size / self.em
    }

    /// The capitals' height at `size` pixels (0 where the font says none).
    pub fn cap_height(&self, size: f64) -> f64 {
        f64::from(self.cap_height.max(0)) * size / self.em
    }

    /// The x-height at `size` pixels (0 where the font says none).
    pub fn x_height(&self, size: f64) -> f64 {
        f64::from(self.x_height.max(0)) * size / self.em
    }

    /// The kerning between two glyphs at `size` pixels (0 for none, or a malformed table).
    pub fn glyph_kerning(&self, first: u32, second: u32, size: f64) -> f64 {
        if !self.kerning.any() {
            return 0.0;
        }
        self.kerning.pair(first, second).unwrap_or(0) as f64 * size / self.em
    }

    /// Ascent and descent (positive) at `size`, unrounded, from the metrics `line_metrics` reads.
    pub fn ascent_descent(&self, size: f64) -> (f64, f64) {
        let v = self.vertical;
        let scale = size / self.em;
        if cfg!(target_os = "macos") {
            let (ascent, descent, _) = v.mac();
            return (ascent as f64 * scale, descent as f64 * scale);
        }
        let (ascent, descent) = if v.use_typo {
            (v.typo_ascender, -v.typo_descender)
        } else if v.win_ascent + v.win_descent == 0 {
            (v.hhea_ascender, -v.hhea_descender)
        } else {
            (v.win_ascent, v.win_descent)
        };
        (ascent as f64 * scale, descent as f64 * scale)
    }

    /// Ascent, descent (positive) and line gap at `size`, rounded half away from zero to the screen's pixels as Chromium
    /// rounds them, from the tables it reads on this platform.
    pub fn line_metrics(&self, size: f64) -> (f64, f64, f64) {
        self.line_metrics_at(size, screen_scale())
    }

    /// How much of an em is above the baseline at a size: an em parted as the typo metrics part theirs, or the line's
    /// where a font has none (Blink's `SimpleFontData::NormalizedTypoAscentAndDescent`).
    pub fn em_ascent(&self, size: f64) -> f64 {
        let v = self.vertical;
        let part = |ascent: f64, descent: f64| (ascent >= 0.0 && descent >= 0.0 && ascent + descent > 0.0).then(|| ascent / (ascent + descent) * size);
        part(f64::from(v.typo_ascender), -f64::from(v.typo_descender)).unwrap_or_else(|| {
            let (ascent, descent, _) = self.line_metrics(size);
            part(ascent, descent).unwrap_or(size)
        })
    }

    /// On a vertical line at a size, how far a character that stands upright takes it on, and how far down its baseline is
    /// there (Chromium 152): an em and its part over the baseline in a font with vertical advances, else the height of its
    /// lines and their ascent.
    pub fn upright(&self, size: f64) -> (f64, f64) {
        if self.vertical.advances {
            return (size, self.em_ascent(size));
        }
        let (ascent, descent, _) = self.line_metrics(size);
        (ascent + descent, ascent)
    }

    /// `line_metrics` on a screen of `scale` pixels a CSS pixel: the font's at the size it has there.
    fn line_metrics_at(&self, size: f64, scale: f64) -> (f64, f64, f64) {
        let size = if self.vertical.emoji { emoji_size(size * scale) } else { size * scale };
        let (ascent, descent, gap) = if cfg!(target_os = "macos") { self.mac_line_metrics(size) } else { self.windows_line_metrics(size) };
        (ascent / scale, descent / scale, gap / scale)
    }

    /// The font with the line metrics of another it stands in for: its ascent, descent (positive) and line gap, and how much
    /// of the em is above its baseline, in ems. Its vertical advances stay its own.
    pub fn with_lines(mut self, ascent: f64, descent: f64, gap: f64, em_ascent: f64) -> Self {
        let units = |ems: f64| (ems * self.em).round() as i32;
        self.vertical = Vertical { hhea_ascender: units(ascent), hhea_descender: -units(descent), hhea_line_gap: units(gap), typo_ascender: units(em_ascent), typo_descender: units(em_ascent - 1.0), fixed: true, advances: self.vertical.advances, ..Vertical::default() };
        self
    }

    /// `line_metrics` on macOS (`Vertical::mac`).
    fn mac_line_metrics(&self, size: f64) -> (f64, f64, f64) {
        let scale = size / self.em;
        let (ascent, descent, gap) = self.vertical.mac();
        // (In 16.16 ems: Songti's 1.06 at 25 px is 26.49994, which rounds to 26, not 26.5.)
        let rounded = |units: i32| {
            let exact = units as f64 / self.em;
            (if self.vertical.fixed { (exact * 65536.0).round() / 65536.0 } else { exact } * size).round()
        };
        let (mut ascent, descent) = (rounded(ascent), rounded(descent));
        if self.vertical.raised {
            ascent += ((ascent + descent) * 0.15 + 0.5).floor();
        }
        (ascent, descent, (gap as f64 * scale).round())
    }

    /// `line_metrics` on Windows, as DirectWrite reports them.
    fn windows_line_metrics(&self, size: f64) -> (f64, f64, f64) {
        let v = self.vertical;
        let scale = size / self.em;
        let (ascent, descent, gap) = if v.use_typo || v.win_ascent + v.win_descent == 0 {
            if v.use_typo {
                (v.typo_ascender, -v.typo_descender, v.typo_line_gap)
            } else {
                (v.hhea_ascender, -v.hhea_descender, v.hhea_line_gap)
            }
        } else {
            (
                v.win_ascent,
                v.win_descent,
                (v.hhea_ascender - v.hhea_descender + v.hhea_line_gap - (v.win_ascent + v.win_descent)).max(0),
            )
        };
        ((ascent as f64 * scale).round(), (descent as f64 * scale).round(), (gap as f64 * scale).round())
    }

    pub fn kerns(&self) -> bool {
        self.kerning.any()
    }

    /// Whether a text may have letters the font draws as one glyph (`joined`): most texts have none of the letters a
    /// ligature begins with, which costs a look at each.
    pub fn may_join(&self, text: &str) -> bool {
        self.ligatures.any() && text.chars().any(|c| self.begins(c))
    }

    fn begins(&self, c: char) -> bool {
        match c as u32 {
            c @ 0..128 => self.ligatures.ascii >> c & 1 != 0,
            c => self.glyphs.get(c).is_some_and(|g| g != 0 && self.ligatures.begins(g as u16)),
        }
    }

    /// The letters of a text the font draws as one glyph (`ligatures`), word by word: the character each group begins at,
    /// how many it is and its glyph, in their order. Of a font whose table is Apple's, groups to propose to whoever shapes
    /// them, their glyph 0.
    pub fn joined(&self, text: &[char]) -> Vec<(usize, usize, u16)> {
        let mut groups = Vec::new();
        let mut at = 0;
        for word in text.split(|c| c.is_whitespace()) {
            if word.len() > 1 && word.iter().any(|&c| self.begins(c)) {
                let glyph = |c: char| self.glyphs.get(c as u32).unwrap_or(0) as u16;
                groups.extend(self.ligatures.of_word(word, glyph).into_iter().map(|(from, count, glyph)| (at + from, count, glyph)));
            }
            at += word.len() + 1;
        }
        groups
    }

    /// What tells two GPOS kerning tables apart: a fingerprint of its bytes, 0 for a font that kerns by another table. (An
    /// optical size's instance of a variable font has its own: San Francisco brings its letters closer as it grows.)
    pub fn kerning_table(&self) -> u64 {
        self.kerning.fingerprint
    }

    /// The kerning pairs among `characters` at `size` (sorted by left then right, in pixels).
    pub fn kerning_pairs(&self, characters: &[u32], size: f64) -> Vec<(u32, u32, f64)> {
        if !self.kerning.any() {
            return Vec::new();
        }
        let mut mapped: Vec<(u32, u32)> = characters.iter().filter_map(|&c| self.glyph(c).map(|g| (c, g))).collect();
        mapped.sort_unstable();
        mapped.dedup();
        let scale = size / self.em;
        let mut pairs = Vec::new();
        let seconds: Vec<u32> = mapped.iter().map(|m| m.1).collect();
        let mut classes = Vec::new();
        let mut units = vec![0; seconds.len()];
        for &(left, first) in &mapped {
            if self.kerning.row(first, &seconds, &mut classes, &mut units).is_none() {
                return Vec::new();
            }
            pairs.extend(mapped.iter().zip(&units).filter(|(_, units)| **units != 0).map(|(&(right, _), &units)| (left, right, units as f64 * scale)));
        }
        pairs
    }
}

fn character_map(cmap: &[u8]) -> Option<CharacterMap> {
    let count = u16_at(cmap, 2)? as usize;
    let (mut format4, mut format12) = (None, None);
    for i in 0..count {
        let record = 4 + 8 * i;
        let platform = u16_at(cmap, record)?;
        let encoding = u16_at(cmap, record + 2)?;
        let offset = u32_at(cmap, record + 4)? as usize;
        if offset >= cmap.len() {
            continue;
        }
        let format = u16_at(cmap, offset)?;
        if format == 12 && (platform == 3 && encoding == 10 || platform == 0) {
            format12 = Some(offset);
        } else if format == 4 && (platform == 3 && (encoding == 1 || encoding == 0) || platform == 0) && format4.is_none() {
            format4 = Some(offset);
        }
    }
    if let Some(at) = format12 {
        return format12_groups(cmap, at);
    }
    format4_points(cmap, format4?)
}

/// A format 12 subtable's groups at `at`, and whether they rise without overlapping.
fn format12_groups(cmap: &[u8], at: usize) -> Option<CharacterMap> {
    let groups = u32_at(cmap, at + 12)? as usize;
    let mut list = Vec::with_capacity(groups.min(cmap.len() / 12));
    for g in 0..groups {
        let group = at + 16 + 12 * g;
        list.push((u32_at(cmap, group)?, u32_at(cmap, group + 4)?, u32_at(cmap, group + 8)?));
    }
    let sorted = list.iter().all(|g| g.0 <= g.1) && list.windows(2).all(|w| w[0].1 < w[1].0);
    Some(CharacterMap::Groups(list, sorted))
}

/// A format 4 subtable's code points at `at`, segment by segment (those whose glyph is 0 or out of the table left out),
/// kept as runs of code points whose glyphs follow each other (format 12's groups): a font's map took 0.5 MB as a hash
/// map of its code points, a few KB as runs.
fn format4_points(cmap: &[u8], at: usize) -> Option<CharacterMap> {
    let mut glyphs: Vec<(u32, u32)> = Vec::new();
    let segments = u16_at(cmap, at + 6)? as usize / 2;
    let ends = at + 14;
    let starts = ends + 2 * segments + 2;
    let deltas = starts + 2 * segments;
    let ranges = deltas + 2 * segments;
    for s in 0..segments {
        let end = u16_at(cmap, ends + 2 * s)?;
        let start = u16_at(cmap, starts + 2 * s)?;
        let delta = i16_at(cmap, deltas + 2 * s)?;
        let range_offset = u16_at(cmap, ranges + 2 * s)? as usize;
        let mut c = start;
        while c <= end && c != 0xFFFF {
            let glyph = if range_offset == 0 {
                ((c as i32 + delta) & 0xFFFF) as u32
            } else {
                let at = ranges + 2 * s + range_offset + 2 * (c - start) as usize;
                match u16_at(cmap, at) {
                    Some(0) => 0,
                    Some(g) => ((g as i32 + delta) & 0xFFFF) as u32,
                    None => {
                        c += 1;
                        continue;
                    }
                }
            };
            if glyph != 0 {
                glyphs.push((c as u32, glyph));
            }
            c += 1;
        }
    }
    Some(CharacterMap::Groups(runs(glyphs), true))
}

/// Code points and their glyphs as rising runs (first, last, glyph of the first); a code point given twice keeps its
/// last glyph (as a later segment's did when they were a map's).
fn runs(mut glyphs: Vec<(u32, u32)>) -> Vec<(u32, u32, u32)> {
    // Stable: of a code point given twice, the later one stays after the earlier.
    glyphs.sort_by_key(|&(c, _)| c);
    let mut out: Vec<(u32, u32, u32)> = Vec::new();
    for (i, &(c, glyph)) in glyphs.iter().enumerate() {
        if glyphs.get(i + 1).is_some_and(|&(next, _)| next == c) {
            continue;
        }
        match out.last_mut() {
            Some((first, last, start)) if *last + 1 == c && start.wrapping_add(c - *first) == glyph => *last = c,
            _ => out.push((c, c, glyph)),
        }
    }
    out.shrink_to_fit();
    out
}

/// A font's Unicode `cmap`: format 12's groups as they are, looked up by halving (a group can span a million code points:
/// expanding them one by one, a font of 1.4 KB took 17 s, audit of 2026-11-25 M11), or format 4's code points.
pub(crate) enum CharacterMap {
    /// (first, last, glyph of the first) in the table's order, and whether they rise without overlapping (else the last
    /// group holding a code point wins, as when they were expanded in order).
    Groups(Vec<(u32, u32, u32)>, bool),
}

impl CharacterMap {
    /// The glyph of `c` (0 for .notdef), None when the table has none.
    pub(crate) fn get(&self, c: u32) -> Option<u32> {
        match self {
            CharacterMap::Groups(groups, sorted) => {
                let hit = |&(first, last, glyph): &(u32, u32, u32)| (first <= c && c <= last && c <= 0x10FFFF).then(|| glyph.wrapping_add(c - first));
                if *sorted {
                    let at = groups.partition_point(|&(first, _, _)| first <= c);
                    at.checked_sub(1).and_then(|i| hit(&groups[i]))
                } else {
                    groups.iter().rev().find_map(hit)
                }
            }
        }
    }
}

// Optical sizes and different readers of the same font can share the entire GPOS table.
// The Vec owns its bytes separately so even a slot never visited again keeps only the
// small Arc header and Vec descriptor after the last reader drops the table.
const GPOS_SLOTS: usize = 61;
struct GposCache([Mutex<Weak<Vec<u8>>>; GPOS_SLOTS]);

impl GposCache {
    const fn new() -> Self {
        Self([const { Mutex::new(Weak::new()) }; GPOS_SLOTS])
    }

    fn share(&self, bytes: &[u8]) -> Arc<Vec<u8>> {
        // A single candidate by length, with a bound on the work done holding a lock
        // even for untrusted fonts. A collision can only evict a cache entry.
        if !(16 * 1024..=2 * 1024 * 1024).contains(&bytes.len()) {
            return Arc::new(bytes.to_vec());
        }
        let Ok(mut slot) = self.0[bytes.len() % self.0.len()].lock() else {
            return Arc::new(bytes.to_vec());
        };
        if let Some(table) = slot.upgrade()
            && table.as_slice() == bytes
        {
            return table;
        }
        let table = Arc::new(bytes.to_vec());
        *slot = Arc::downgrade(&table);
        table
    }
}

/// FNV-1a over words of 8 bytes, never 0: San Francisco's 400 KB in some 50 µs.
fn fingerprint(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64 ^ bytes.len() as u64;
    for word in bytes.chunks(8) {
        let mut of = [0u8; 8];
        of[..word.len()].copy_from_slice(word);
        hash = (hash ^ u64::from_le_bytes(of)).wrapping_mul(0x0000_0100_0000_01b3);
        hash ^= hash >> 32;
    }
    hash.max(1)
}

/// The feature indices of the default language system of the first script of latn and DFLT that has one, in a GPOS or a
/// GSUB; Some(None) when neither has.
fn default_features(table: &[u8], scripts: usize) -> Option<Option<Vec<usize>>> {
    let word = |at: usize| u16_at(table, at).map(|v| v as usize);
    for script in [b"latn", b"DFLT"] {
        for i in 0..word(scripts)? {
            let record = scripts + 2 + 6 * i;
            if table.get(record..record + 4)? != script {
                continue;
            }
            let entry = scripts + word(record + 4)?;
            let default_language = word(entry)?;
            if default_language == 0 {
                continue;
            }
            let lang_sys = entry + default_language;
            let n = word(lang_sys + 4)?;
            return Some(Some((0..n).map(|k| word(lang_sys + 6 + 2 * k)).collect::<Option<Vec<_>>>()?));
        }
    }
    Some(None)
}

/// The lookups of the features among `indices` whose tag is `wanted`, in index order.
fn feature_lookups(
    table: &[u8],
    features: usize,
    feature_count: usize,
    indices: Vec<usize>,
    wanted: impl Fn(&[u8]) -> bool,
) -> Option<std::collections::BTreeSet<usize>> {
    let word = |at: usize| u16_at(table, at).map(|v| v as usize);
    let mut lookups = std::collections::BTreeSet::new();
    for index in indices {
        if index >= feature_count {
            continue;
        }
        let record = features + 2 + 6 * index;
        if !wanted(table.get(record..record + 4)?) {
            continue;
        }
        let feature = features + word(record + 4)?;
        for k in 0..word(feature + 2)? {
            lookups.insert(word(feature + 4 + 2 * k)?);
        }
    }
    Some(lookups)
}

struct Kerning {
    gpos: Kept,
    /// Of `gpos` (`TrueType::kerning_table`).
    fingerprint: u64,
    lookups: Vec<Vec<usize>>,
    legacy: Option<HashMap<(u32, u32), i32>>,
    /// The class tables of a `kerx` (its pairs are in `legacy`).
    classes: Vec<Classes>,
}

/// A `kerx` subtable of format 2: what each glyph adds to the index of the pair's value, on the left and on the right.
struct Classes {
    left: HashMap<u32, u32>,
    right: HashMap<u32, u32>,
    values: Vec<i16>,
}

impl Kerning {
    fn any(&self) -> bool {
        !self.lookups.is_empty() || !self.classes.is_empty() || self.legacy.as_ref().is_some_and(|l| !l.is_empty())
    }

    #[cfg(test)]
    fn read(gpos: &[u8], kerx: &[u8], kern: &[u8]) -> Kerning {
        Self::read_from(Kept::of(gpos, None), kerx, kern)
    }

    fn read_from(gpos: Kept, kerx: &[u8], kern: &[u8]) -> Kerning {
        let mut k = Kerning { gpos, fingerprint: 0, lookups: Vec::new(), legacy: None, classes: Vec::new() };
        if k.read_gpos().is_none() {
            k.lookups.clear();
        }
        if !k.lookups.is_empty() {
            k.fingerprint = fingerprint(&k.gpos);
            return k;
        }
        // No kerning lookup in it: the table is not read again, and not kept (a GPOS of mark positioning alone can be a
        // font's largest table, and every face read held a copy).
        if !k.gpos.is_empty() {
            k.gpos = Kept::default();
        }
        // (HarfBuzz's order, and so Blink's: `kerx` before `kern`; Helvetica Light, a page's weight 300, has no other.)
        if !kerx.is_empty()
            && let Some((pairs, classes)) = extended(kerx)
        {
            (k.legacy, k.classes) = (Some(pairs), classes);
            return k;
        }
        if kern.is_empty() {
            return k;
        }
        if let Some(legacy) = legacy(kern) {
            k.legacy = Some(legacy);
        }
        k
    }

    fn u16(&self, at: usize) -> Option<usize> {
        u16_at(&self.gpos, at).map(|v| v as usize)
    }

    fn read_gpos(&mut self) -> Option<()> {
        if self.gpos.len() < 10 {
            return Some(());
        }
        let (scripts, features, lookups) = (self.u16(4)?, self.u16(6)?, self.u16(8)?);
        let feature_indices = default_features(&self.gpos, scripts)?;
        let feature_count = self.u16(features)?;
        let feature_indices = feature_indices.unwrap_or_else(|| (0..feature_count).collect());
        let lookup_indices = feature_lookups(&self.gpos, features, feature_count, feature_indices, |tag| tag == b"kern")?;
        let lookup_count = self.u16(lookups)?;
        for index in lookup_indices {
            if index >= lookup_count {
                continue;
            }
            let lookup = lookups + self.u16(lookups + 2 + 2 * index)?;
            let subtables = self.pair_subtables(lookup)?;
            if !subtables.is_empty() {
                self.lookups.push(subtables);
            }
        }
        Some(())
    }

    /// A lookup's pair adjustment subtables (formats 1 and 2), through extension subtables (type 9).
    fn pair_subtables(&self, lookup: usize) -> Option<Vec<usize>> {
        let kind = self.u16(lookup)?;
        let mut subtables = Vec::new();
        for s in 0..self.u16(lookup + 4)? {
            let mut subtable = lookup + self.u16(lookup + 6 + 2 * s)?;
            let mut actual = kind;
            if kind == 9 {
                actual = self.u16(subtable + 2)?;
                subtable += u32_at(&self.gpos, subtable + 4)? as usize;
            }
            if actual == 2 && matches!(self.u16(subtable)?, 1 | 2) {
                subtables.push(subtable);
            }
        }
        Some(subtables)
    }

    /// The pair's adjustment in font units; `None` for a malformed table (the caller then kerns nothing).
    fn pair(&self, first: u32, second: u32) -> Option<i32> {
        if let Some(legacy) = &self.legacy {
            let by_class = |c: &Classes| {
                let at = c.left.get(&first).copied().unwrap_or(0) + c.right.get(&second).copied().unwrap_or(0);
                c.values.get(at as usize).copied().map_or(0, i32::from)
            };
            return Some(legacy.get(&(first, second)).copied().unwrap_or(0) + self.classes.iter().map(by_class).sum::<i32>());
        }
        let mut total = 0;
        for subtables in &self.lookups {
            for &subtable in subtables {
                if let Some(value) = self.pair_pos(subtable, first as usize, second as usize)? {
                    total += value;
                    break;
                }
            }
        }
        Some(total)
    }

    /// `pair` of `first` with each of `seconds`, into `units`: what depends on `first` alone is looked up once a subtable,
    /// and the classes of `seconds` once a class table (`classes`, kept from a row to the next): a face's hundred
    /// characters made ten thousand whole lookups, 25 ms of GitHub's first frame.
    fn row(&self, first: u32, seconds: &[u32], classes: &mut Vec<(usize, Vec<Option<usize>>)>, units: &mut [i32]) -> Option<()> {
        if self.legacy.is_some() {
            for (&second, out) in seconds.iter().zip(units) {
                *out = self.pair(first, second)?;
            }
            return Some(());
        }
        units.fill(0);
        let mut found = vec![false; seconds.len()];
        for subtables in &self.lookups {
            found.fill(false);
            for &subtable in subtables {
                if found.iter().any(|f| !f) {
                    self.row_of(subtable, first as usize, seconds, classes, units, &mut found)?;
                }
            }
        }
        Some(())
    }

    /// `pair_pos` of `first` with each of `seconds` not `found` yet in this lookup, added to `units`.
    fn row_of(
        &self,
        subtable: usize,
        first: usize,
        seconds: &[u32],
        classes: &mut Vec<(usize, Vec<Option<usize>>)>,
        units: &mut [i32],
        found: &mut [bool],
    ) -> Option<()> {
        let format = self.u16(subtable)?;
        let Some(coverage) = self.coverage_index(subtable + self.u16(subtable + 2)?, first)? else { return Some(()) };
        if format == 1 {
            for (i, &second) in seconds.iter().enumerate() {
                if !found[i] && let Some(value) = self.pair_pos_covered(subtable, coverage, second as usize)? {
                    units[i] += value;
                    found[i] = true;
                }
            }
            return Some(());
        }
        let (format1, format2) = (self.u16(subtable + 4)?, self.u16(subtable + 6)?);
        let size = 2 * ((format1 & 0xFF).count_ones() + (format2 & 0xFF).count_ones()) as usize;
        let class1 = self.class_of(subtable + self.u16(subtable + 8)?, first)?;
        let table = subtable + self.u16(subtable + 10)?;
        let of = match classes.iter().position(|c| c.0 == table) {
            Some(at) => at,
            None => {
                classes.push((table, seconds.iter().map(|&s| self.class_of(table, s as usize)).collect()));
                classes.len() - 1
            }
        };
        let (count1, count2) = (self.u16(subtable + 12)?, self.u16(subtable + 14)?);
        for (i, class2) in classes[of].1.iter().enumerate() {
            if found[i] {
                continue;
            }
            let class2 = (*class2)?;
            // (As in `pair_pos`: a right glyph of no class goes on to the next subtable.)
            if class1 >= count1 || class2 >= count2 || class2 == 0 {
                continue;
            }
            units[i] += self.x_advance(subtable + 16 + (class1 * count2 + class2) * size, format1)?;
            found[i] = true;
        }
        Some(())
    }

    fn pair_pos(&self, subtable: usize, first: usize, second: usize) -> Option<Option<i32>> {
        let format = self.u16(subtable)?;
        let coverage = self.coverage_index(subtable + self.u16(subtable + 2)?, first)?;
        let Some(coverage) = coverage else { return Some(None) };
        if format == 1 {
            return self.pair_pos_covered(subtable, coverage, second);
        }
        let (format1, format2) = (self.u16(subtable + 4)?, self.u16(subtable + 6)?);
        let size1 = 2 * (format1 & 0xFF).count_ones() as usize;
        let size2 = 2 * (format2 & 0xFF).count_ones() as usize;
        let class1 = self.class_of(subtable + self.u16(subtable + 8)?, first)?;
        let class2 = self.class_of(subtable + self.u16(subtable + 10)?, second)?;
        let (count1, count2) = (self.u16(subtable + 12)?, self.u16(subtable + 14)?);
        // (A right glyph of no class goes on to the next subtable, as HarfBuzz has it: San Francisco's « -T » is in its third,
        // the first two covering the hyphen.)
        if class1 >= count1 || class2 >= count2 || class2 == 0 {
            return Some(None);
        }
        let at = subtable + 16 + (class1 * count2 + class2) * (size1 + size2);
        Some(Some(self.x_advance(at, format1)?))
    }

    /// `pair_pos` in a subtable of format 1 (pairs of glyphs), `first` at `coverage` of it.
    fn pair_pos_covered(&self, subtable: usize, coverage: usize, second: usize) -> Option<Option<i32>> {
        let (format1, format2) = (self.u16(subtable + 4)?, self.u16(subtable + 6)?);
        let size1 = 2 * (format1 & 0xFF).count_ones() as usize;
        let size2 = 2 * (format2 & 0xFF).count_ones() as usize;
        if coverage >= self.u16(subtable + 8)? {
            return Some(None);
        }
        let set = subtable + self.u16(subtable + 10 + 2 * coverage)?;
        let record = 2 + size1 + size2;
        let (mut low, mut high) = (0i64, self.u16(set)? as i64 - 1);
        while low <= high {
            let middle = ((low + high) / 2) as usize;
            let at = set + 2 + middle * record;
            let glyph = self.u16(at)?;
            if glyph == second {
                return Some(Some(self.x_advance(at + 2, format1)?));
            }
            if glyph < second {
                low = middle as i64 + 1;
            } else {
                high = middle as i64 - 1;
            }
        }
        Some(None)
    }

    fn x_advance(&self, record: usize, value_format: usize) -> Option<i32> {
        if value_format & 0x4 == 0 {
            return Some(0);
        }
        let skip = if value_format & 1 != 0 { 2 } else { 0 } + if value_format & 2 != 0 { 2 } else { 0 };
        i16_at(&self.gpos, record + skip)
    }

    fn coverage_index(&self, coverage: usize, glyph: usize) -> Option<Option<usize>> {
        let (format, count) = (self.u16(coverage)?, self.u16(coverage + 2)?);
        let (mut low, mut high) = (0i64, count as i64 - 1);
        while low <= high {
            let middle = ((low + high) / 2) as usize;
            if format == 1 {
                let at = self.u16(coverage + 4 + 2 * middle)?;
                if at == glyph {
                    return Some(Some(middle));
                }
                if at < glyph {
                    low = middle as i64 + 1;
                } else {
                    high = middle as i64 - 1;
                }
            } else {
                let range = coverage + 4 + 6 * middle;
                let (start, end) = (self.u16(range)?, self.u16(range + 2)?);
                if glyph < start {
                    high = middle as i64 - 1;
                } else if glyph > end {
                    low = middle as i64 + 1;
                } else {
                    return Some(Some(self.u16(range + 4)? + glyph - start));
                }
            }
        }
        Some(None)
    }

    fn class_of(&self, class_def: usize, glyph: usize) -> Option<usize> {
        let format = self.u16(class_def)?;
        if format == 1 {
            let (start, count) = (self.u16(class_def + 2)?, self.u16(class_def + 4)?);
            return if glyph >= start && glyph < start + count { self.u16(class_def + 6 + 2 * (glyph - start)) } else { Some(0) };
        }
        let (mut low, mut high) = (0i64, self.u16(class_def + 2)? as i64 - 1);
        while low <= high {
            let middle = ((low + high) / 2) as usize;
            let range = class_def + 4 + 6 * middle;
            if glyph < self.u16(range)? {
                high = middle as i64 - 1;
            } else if glyph > self.u16(range + 2)? {
                low = middle as i64 + 1;
            } else {
                return self.u16(range + 4);
            }
        }
        Some(0)
    }
}

fn legacy(kern: &[u8]) -> Option<HashMap<(u32, u32), i32>> {
    let mut pairs = HashMap::new();
    // Apple's table (version 1.0: Helvetica, Times) has longer heads: a 32-bit count, then per subtable a 32-bit
    // length, the flags (0x80 vertical, 0x40 cross-stream, 0x20 variation) above the format, and a tuple index.
    let apple = u32_at(kern, 0)? == 0x0001_0000;
    if !apple && u16_at(kern, 0)? != 0 {
        return Some(pairs);
    }
    let (mut at, count) = if apple { (8usize, u32_at(kern, 4)?) } else { (4usize, u16_at(kern, 2)?) };
    let head = if apple { 8 } else { 6 };
    for _ in 0..count {
        if at + head > kern.len() {
            break;
        }
        let (length, plain) = if apple {
            (u32_at(kern, at)? as usize, u16_at(kern, at + 4)? == 0)
        } else {
            let coverage = u16_at(kern, at + 4)?;
            (u16_at(kern, at + 2)? as usize, coverage >> 8 == 0 && coverage & 0x7 == 0x1)
        };
        if plain {
            let n = u16_at(kern, at + head)? as usize;
            for p in 0..n {
                let pair = at + head + 8 + 6 * p;
                let key = (u16_at(kern, pair)?, u16_at(kern, pair + 2)?);
                *pairs.entry(key).or_insert(0) += i16_at(kern, pair + 4)?;
            }
        }
        at += length.max(head);
    }
    Some(pairs)
}

/// The horizontal pairs of Apple's extended table: those it lists (format 0), and its class tables (format 2). Its state
/// machines (formats 1 and 4: marks, Indic scripts), its vertical, cross-stream and variation subtables are left out.
fn extended(kerx: &[u8]) -> Option<(HashMap<(u32, u32), i32>, Vec<Classes>)> {
    let (mut pairs, mut classes) = (HashMap::new(), Vec::new());
    if u16_at(kerx, 0)? < 2 {
        return None;
    }
    let mut at = 8usize;
    for _ in 0..u32_at(kerx, 4)? {
        // The length (with this head), the flags (0x80 vertical, 0x40 cross-stream, 0x20 variation) above the format, and
        // how many tuples a variation has.
        let Some(length) = u32_at(kerx, at).map(|n| n as usize) else { break };
        let table = kerx.get(at..at.checked_add(length)?)?;
        let coverage = u32_at(table, 4)?;
        let plain = coverage & 0xE000_0000 == 0 && u32_at(table, 8)? == 0;
        match coverage & 0xFF {
            0 if plain => {
                let count = u32_at(table, 12)? as usize;
                for pair in table.get(28..28usize.checked_add(count.checked_mul(6)?)?)?.chunks_exact(6) {
                    *pairs.entry((u16_at(pair, 0)?, u16_at(pair, 2)?)).or_insert(0) += i16_at(pair, 4)?;
                }
            }
            2 if plain => {
                let part = |field: usize| table.get(u32_at(table, field)? as usize..);
                let values = part(24)?.chunks_exact(2).map(|v| i16::from_be_bytes([v[0], v[1]])).collect();
                classes.push(Classes { left: glyph_values(part(16)?)?, right: glyph_values(part(20)?)?, values });
            }
            _ => {}
        }
        at += length.max(12);
    }
    Some((pairs, classes))
}

/// The values an AAT lookup table gives glyphs: by segments of one value (format 2), glyph by glyph (6), or for a run of
/// glyphs (8); none for its other forms.
fn glyph_values(lookup: &[u8]) -> Option<HashMap<u32, u32>> {
    let mut values = HashMap::new();
    let format = u16_at(lookup, 0)?;
    if format == 8 {
        let first = u16_at(lookup, 2)?;
        for n in 0..u16_at(lookup, 4)? {
            values.insert(first + n, u16_at(lookup, 6 + 2 * n as usize)?);
        }
        return Some(values);
    }
    let size = u16_at(lookup, 2)? as usize;
    if !(format == 2 && size >= 6 || format == 6 && size >= 4) {
        return Some(values);
    }
    for unit in lookup.get(12..)?.chunks_exact(size).take(u16_at(lookup, 4)? as usize) {
        let last = u16_at(unit, 0)?;
        if last == 0xFFFF {
            break;
        }
        let first = if format == 2 { u16_at(unit, 2)? } else { last };
        let value = u16_at(unit, if format == 2 { 4 } else { 2 })?;
        // (Segments are in order and apart: a table that repeats a glyph is malformed, and not walked for ever.)
        for glyph in first..=last {
            if values.insert(glyph, value).is_some() {
                return None;
            }
        }
    }
    Some(values)
}

/// What the C# host's FrogFontMetrics.CommonCharacters lists: ASCII, Latin-1, a few punctuation marks and the euro.
pub fn common_characters() -> Vec<u32> {
    let mut v: Vec<u32> = (0x20..=0x7E).collect();
    v.extend(0x20..=0xFF);
    v.extend([0x152, 0x153, 0x178]);
    v.extend(0x2010..=0x2027);
    v.push(0x20AC);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The host's reader, which the tests below read with unless they name another measure.
    type TrueType = super::TrueType<Edge>;

    /// Runs `test` on a thread of its own and fails it when it has not ended within a minute, instead of hanging the
    /// suite: a walk of the `gasp` ranges that stops moving on loops for ever (the audit of lily/edge-line-fit, mutant
    /// N12, `index` not advanced), and a suite that never ends shows no failure. Each test that reads a font of
    /// several ranges runs so (the fonts of the machine have `gasp` tables too). A minute is far past the
    /// milliseconds they take, even on a busy machine.
    fn within_seconds(test: impl FnOnce() + Send + 'static) {
        const LIMIT: std::time::Duration = std::time::Duration::from_secs(60);
        let (sender, ended) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            test();
            let _ = sender.send(());
        });
        match ended.recv_timeout(LIMIT) {
            Ok(()) => worker.join().expect("the test's thread"),
            // The test panicked (its sender dropped): its panic, as it was.
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                if let Err(panic) = worker.join() {
                    std::panic::resume_unwind(panic);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("not ended after {LIMIT:?}: a loop that does not end"),
        }
    }

    /// A GPOS of one pair adjustment (glyph 5 then glyph 7: -80 units) under `feature`, no script (every feature counts).
    fn gpos_of_one_pair(feature: &[u8; 4]) -> Vec<u8> {
        let mut t = Vec::new();
        let put = |t: &mut Vec<u8>, values: &[u16]| values.iter().for_each(|v| t.extend(v.to_be_bytes()));
        put(&mut t, &[1, 0, 10, 12, 26]); // version 1.0, the script, feature and lookup lists
        put(&mut t, &[0]); // 10: no script
        put(&mut t, &[1]); // 12: one feature, its table at 20
        t.extend(feature);
        put(&mut t, &[8]);
        put(&mut t, &[0, 1, 0]); // 20: lookup 0
        put(&mut t, &[1, 4]); // 26: one lookup, at 30
        put(&mut t, &[2, 0, 1, 8]); // 30: pair adjustment, one subtable at 38
        put(&mut t, &[1, 12, 4, 0, 1, 18]); // 38: format 1, coverage at 50, the first glyph's x advance, a pair set at 56
        put(&mut t, &[1, 1, 5]); // 50: glyph 5
        put(&mut t, &[1, 7, (-80i16) as u16]); // 56: then glyph 7, -80
        t
    }

    /// A `kern` table (version 0, format 0) of one pair: glyph 5 then glyph 7, -30 units.
    fn kern_of_one_pair() -> Vec<u8> {
        [0u16, 1, 0, 20, 1, 1, 6, 0, 0, 5, 7, (-30i16) as u16].iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    #[test]
    fn a_format_4_map_is_kept_as_runs_its_lookups_unchanged() {
        // 'A'..'C' to glyphs 10..12 (one run), 'E' alone, 'a' given twice (the later glyph wins), as segments gave them.
        let points = vec![(0x41, 10), (0x42, 11), (0x43, 12), (0x45, 20), (0x61, 30), (0x61, 31)];
        let groups = runs(points);
        assert_eq!(groups, vec![(0x41, 0x43, 10), (0x45, 0x45, 20), (0x61, 0x61, 31)]);
        let map = CharacterMap::Groups(groups, true);
        assert_eq!((map.get(0x41), map.get(0x43), map.get(0x44), map.get(0x45), map.get(0x61)), (Some(10), Some(12), None, Some(20), Some(31)));
    }

    #[test]
    fn concurrent_gpos_readers_share_only_live_tables() {
        let cache = GposCache::new();
        let mut bytes = gpos_of_one_pair(b"kern");
        bytes.resize(400 * 1024, 0);
        let last = std::thread::scope(|scope| {
            let first = scope.spawn(|| cache.share(&bytes));
            let second = scope.spawn(|| cache.share(&bytes));
            let first = first.join().unwrap();
            let second = second.join().unwrap();
            assert!(Arc::ptr_eq(&first, &second));
            Arc::downgrade(&first)
        });
        assert!(last.upgrade().is_none());
        assert_eq!(cache.share(&bytes).as_slice(), bytes.as_slice());
    }

    #[test]
    fn a_gpos_of_the_same_length_can_have_different_pairs() {
        let mut bytes = gpos_of_one_pair(b"kern");
        let last = bytes.len() - 1;
        bytes.resize(16 * 1024, 0);
        let original = Kerning::read(&bytes, &[], &[]);
        bytes[last] += 1;
        let changed = Kerning::read(&bytes, &[], &[]);
        assert_eq!(changed.pair(5, 7), Some(-79));
        assert_eq!(original.pair(5, 7), Some(-80));
        assert!(!std::ptr::eq(&*original.gpos, &*changed.gpos));
    }

    #[test]
    fn tiny_and_oversized_tables_bypass_the_gpos_cache() {
        let cache = GposCache::new();
        for size in [256, 2 * 1024 * 1024 + 1] {
            let bytes = vec![7; size];
            let first = cache.share(&bytes);
            let second = cache.share(&bytes);
            assert!(!Arc::ptr_eq(&first, &second));
            assert_eq!(first.as_slice(), second.as_slice());
        }
    }

    #[test]
    fn the_x_height_is_the_top_of_x_where_the_font_says_none() {
        // 'A' and 'x' are glyphs 1 and 2 of three: an empty one, then boxes of 700 and 480 units above the baseline.
        let mut glyf = Vec::new();
        for top in [700i16, 480] {
            glyf.extend([1i16, -30, -20, 500, top].iter().flat_map(|v| v.to_be_bytes()));
        }
        let long: Vec<u8> = [0u32, 0, 10, 20].iter().flat_map(|v| v.to_be_bytes()).collect();
        let short: Vec<u8> = [0u16, 0, 5, 10].iter().flat_map(|v| v.to_be_bytes()).collect();
        for (format, loca) in [(1u16, long), (0, short)] {
            let mut head = vec![0; 54];
            head[50..52].copy_from_slice(&format.to_be_bytes());
            let tables = [(b"head", head), (b"loca", loca), (b"glyf", glyf.clone())];
            let mut font = vec![0u8, 1, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0];
            let mut at = 12 + 16 * tables.len();
            for (tag, bytes) in &tables {
                font.extend_from_slice(&tag[..]);
                font.extend([0, at as u32, bytes.len() as u32].iter().flat_map(|v| v.to_be_bytes()));
                at += bytes.len();
            }
            tables.iter().for_each(|(_, bytes)| font.extend_from_slice(bytes));
            let sides = |glyph| {
                glyph_box(0, glyph, &mut |at, bytes: &mut [u8]| {
                    bytes.copy_from_slice(font.get(at as usize..at as usize + bytes.len())?);
                    Some(())
                })
            };
            let boxes = [None, Some([-30, -20, 500, 700]), Some([-30, -20, 500, 480]), None, None];
            assert_eq!([0, 1, 2, 3, u32::MAX].map(sides), boxes, "{format}");
        }
    }

    #[test]
    fn apple_s_kern_table_gives_its_horizontal_pairs() {
        // Version 1.0, two subtables of format 0: a vertical one, left out, then glyph 5 before glyph 7, -30 units.
        let mut t: Vec<u8> = [1u16, 0, 0, 2].iter().flat_map(|v| v.to_be_bytes()).collect();
        for (flags, value) in [(0x8000u16, -90i16), (0, -30)] {
            t.extend([0u16, 22, flags, 0, 1, 6, 0, 0, 5, 7, value as u16].iter().flat_map(|v| v.to_be_bytes()));
        }
        let k = Kerning::read(&[], &[], &t);
        assert_eq!((k.pair(5, 7), k.pair(7, 5)), (Some(-30), Some(0)));
        // Cut short, it kerns nothing and does not fail.
        assert!(!Kerning::read(&[], &[], &t[..t.len() - 1]).any());
    }

    #[test]
    fn apple_s_extended_table_kerns_by_pairs_and_by_classes() {
        let words = |v: &[u32]| v.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
        let halves = |v: &[i32]| v.iter().flat_map(|v| (*v as u16).to_be_bytes()).collect::<Vec<u8>>();
        // Version 2, three subtables: a vertical pair, left out; glyph 5 before glyph 7, -30 units; then by classes, a
        // left of glyphs 5 and 6 (2) and a right of glyph 7 (1), of the values 0, 0, 0, -8.
        let mut t = [halves(&[2, 0]), words(&[3])].concat();
        for (flags, value) in [(0x8000_0000u32, -90), (0, -30)] {
            t.extend([words(&[34, flags, 0, 1, 6, 0, 0]), halves(&[5, 7, value])].concat());
        }
        let lookup = |first: i32, last: i32, value: i32| halves(&[2, 6, 1, 6, 0, 0, last, first, value]);
        t.extend([words(&[72, 2, 0, 2, 28, 46, 64]), lookup(5, 6, 2), lookup(7, 7, 1), halves(&[0, 0, 0, -8])].concat());
        let k = Kerning::read(&[], &t, &kern_of_one_pair());
        assert!(k.any());
        assert_eq!([k.pair(5, 7), k.pair(6, 7), k.pair(5, 6), k.pair(7, 7)], [Some(-38), Some(-8), Some(0), Some(0)]);
        // Cut short, it is no table: the old one kerns.
        assert_eq!(Kerning::read(&[], &t[..t.len() - 1], &kern_of_one_pair()).pair(6, 7), Some(0));
        // GPOS comes first.
        assert_eq!(Kerning::read(&gpos_of_one_pair(b"kern"), &t, &[]).pair(5, 7), Some(-80));
    }

    /// The values HarfBuzz gives (hb-shape 12, San Francisco at its default optical size).
    #[test]
    fn san_francisco_kerns_after_a_hyphen() {
        let Some(font) = TrueType::load("/System/Library/Fonts/SFNS.ttf") else { return };
        let pair = |l: char, r: char| font.kerning_pairs(&[l.min(r) as u32, l.max(r) as u32], f64::from(font.units_per_em)).into_iter().find(|p| (p.0, p.1) == (l as u32, r as u32)).map_or(0.0, |p| p.2);
        assert_eq!([pair('-', 'T'), pair('a', 'T'), pair('f', 'c'), pair('s', 's')], [-150.0, -260.0, -100.0, 0.0]);
    }

    /// A GSUB of one feature over one lookup of ligatures that all begin with glyph 6: 6 6 9 is glyph 30, 6 6 31, 6 9 32.
    fn gsub_of_ligatures(feature: &[u8; 4], extension: bool) -> Vec<u8> {
        let mut t = Vec::new();
        let put = |t: &mut Vec<u8>, values: &[u16]| values.iter().for_each(|v| t.extend(v.to_be_bytes()));
        put(&mut t, &[1, 0, 10, 12, 26, 0, 1]); // no script; 12: one feature, its table at 20
        t.extend(feature);
        put(&mut t, &[8, 0, 1, 0]); // 20: lookup 0
        put(&mut t, &[1, 4]); // 26: one lookup, at 30
        if extension {
            put(&mut t, &[7, 0, 1, 8, 1, 4, 0, 8]); // 30: an extension at 38, of a ligature substitution 8 further
        } else {
            put(&mut t, &[4, 0, 1, 8]); // 30: its subtable at 38
        }
        put(&mut t, &[1, 8, 1, 14]); // format 1, its coverage at 8, one set at 14
        put(&mut t, &[1, 1, 6]);
        put(&mut t, &[3, 8, 16, 22, 30, 3, 6, 9, 31, 2, 6, 32, 2, 9]);
        t
    }

    #[test]
    fn letters_joined_by_gsub_are_the_longest_the_font_lists_first() {
        use super::ligatures::Ligatures;
        let glyph = |c: char| if c == 'f' { 6 } else if c == 'i' { 9 } else { 1 };
        let of = |l: &Ligatures, word: &str| l.of_word(&word.chars().collect::<Vec<_>>(), glyph).into_iter().map(|g| (g.0, g.1)).collect::<Vec<_>>();
        for extension in [false, true] {
            let l = Ligatures::read(&gsub_of_ligatures(b"liga", extension), false);
            assert!(l.begins(6) && !l.begins(9));
            assert_eq!(of(&l, "efficace"), [(1, 3)]);
            assert_eq!(of(&l, "diffuse fin"), [(2, 2), (8, 2)]);
            assert_eq!(of(&l, "fffi"), [(0, 2), (2, 2)]);
            assert!(of(&l, "rien").is_empty() && of(&l, "f").is_empty());
            assert_eq!(l.of_word(&['f', 'f', 'i', 'f', 'f'], glyph).iter().map(|g| g.2).collect::<Vec<_>>(), [30, 31]);
            // Every cut of the table is read without a fault, and joins nothing or what it still says.
            let whole = gsub_of_ligatures(b"liga", extension);
            for end in 0..whole.len() {
                let _ = of(&Ligatures::read(&whole[..end], false), "efficace fin diff");
            }
        }
        // A feature no text has by itself joins nothing.
        assert!(!Ligatures::read(&gsub_of_ligatures(b"dlig", false), false).any());
    }

    #[test]
    fn a_word_is_joined_where_it_is_in_the_text() {
        let Some(font) = TrueType::load("/System/Library/Fonts/Times.ttc") else { return };
        assert!(font.may_join("un fin") && !font.may_join("Un texte"));
        let text: Vec<char> = "Un effort, efficace et fin".chars().collect();
        assert_eq!(font.joined(&text), [(4, 2, 0), (12, 3, 0), (23, 2, 0)]);
    }

    #[test]
    fn a_gpos_without_kerning_lookups_is_not_kept() {
        // Kerning in GPOS: its lookups read, the table kept for them, the `kern` table not asked.
        let k = Kerning::read(&gpos_of_one_pair(b"kern"), &[], &kern_of_one_pair());
        assert!(k.any() && !k.gpos.is_empty() && k.legacy.is_none());
        assert_eq!(k.pair(5, 7), Some(-80));
        assert_eq!(k.pair(7, 5), Some(0));
        // A GPOS of other features alone (mark positioning): not kept; the `kern` table kerns.
        let k = Kerning::read(&gpos_of_one_pair(b"mark"), &[], &kern_of_one_pair());
        assert!(k.any() && k.gpos.is_empty());
        assert_eq!(k.pair(5, 7), Some(-30));
        // Neither: nothing kerns, nothing kept.
        let k = Kerning::read(&gpos_of_one_pair(b"mark"), &[], &[]);
        assert!(!k.any() && k.gpos.is_empty());
        assert_eq!(k.pair(5, 7), Some(0));
    }

    #[test]
    fn arial_reads_as_a_browser_reads_it() {
        within_seconds(|| {
            let Some(arial) = TrueType::load("C:/Windows/Fonts/arial.ttf") else { return };
            assert_eq!(arial.units_per_em, 2048);
            // Arial's 'A' is 1366 units: 10.671875 px at 16 px.
            assert!((arial.advance('A' as u32, 16.0).unwrap() - 1366.0 * 16.0 / 2048.0).abs() < 1e-9);
            assert_eq!(arial.line_metrics(16.0), (14.0, 3.0, 1.0));
            assert!(arial.kerns());
            let pairs = arial.kerning_pairs(&['A' as u32, 'V' as u32], 16.0);
            assert!(pairs.iter().any(|&(l, r, a)| l == 'A' as u32 && r == 'V' as u32 && a < 0.0));
            // No embedded bitmaps: never measured as GDI did.
            assert!((9..40).all(|size| !arial.gdi_classic(f64::from(size))));
        });
    }

    /// Cambria has embedded bitmaps at 12, 13, 15, 16, 17 and 19 px: Edge 158 measures it there with whole-pixel
    /// advances (probed 2026-11-25, `font: 15px Cambria`, `font-kerning: none`: these widths), and with its fractional
    /// ones elsewhere.
    #[test]
    fn a_font_with_bitmap_strikes_is_measured_in_whole_pixels_at_their_sizes() {
        within_seconds(|| {
            let Some(cambria) = TrueType::load("C:/Windows/Fonts/cambria.ttc") else { return };
            let sizes: Vec<u32> = (9..=24).filter(|&size| cambria.gdi_classic(f64::from(size))).collect();
            assert_eq!(sizes, [12, 13, 15, 16, 17, 19]);
            // The size is truncated to pixels per em: 15.9 is 15, 14.99 (rounded to 1/64: 14.984375) is 14.
            assert!(cambria.gdi_classic(15.9) && !cambria.gdi_classic(14.99) && !cambria.gdi_classic(0.0));
            assert!(!cambria.gdi_classic(f64::NAN) && !cambria.gdi_classic(1e9));
            let width = |text: &str, size: f64| -> f64 { text.chars().map(|c| cambria.advance(c as u32, size).unwrap()).sum() };
            for (text, edge) in [
                ("season", 42.0),
                ("opens,", 40.0),
                ("ferries", 41.0),
                ("and when", 61.0),
                ("icefishing", 60.0),
                ("a a", 17.0),
                ("when ferries", 79.0),
                ("icefishing season opens, and when ferries", 256.0),
                ("ice-fishing season opens, and when ferries", 261.0),
            ] {
                assert_eq!(width(text, 15.0), edge, "{text}");
            }
            // At 14 px, its own advances.
            assert!((width("season", 14.0) - 43.86 * 14.0 / 15.0).abs() < 0.01);
            // A fractional size: the whole pixels of the size rounded (Edge: 12.5 and 12.9 as 13, 15.5 as 16, 13.5 as 14).
            let text = "School of Environmental Data";
            assert_eq!(width(text, 12.5), width(text, 13.0));
            assert_eq!(width(text, 12.9), width(text, 13.0));
            assert_eq!(width(text, 15.5), width(text, 16.0));
            assert_eq!(width(text, 13.5).fract(), 0.0);
            assert!(width(text, 13.5) != width(text, 14.0) && width(text, 14.0).fract() != 0.0);
            // Calibri has the same strikes, and Blink asks no bitmaps of it: fractional at every size (Edge 158: 143.97
            // px at 12 px, 155.97 at 13, 12 px a pixel of size, kerned).
            let Some(calibri) = TrueType::load("C:/Windows/Fonts/calibri.ttf") else { return };
            assert!((9..40).all(|size| !calibri.gdi_classic(f64::from(size))));
            let calibri_width: f64 = text.chars().map(|c| calibri.advance(c as u32, 12.0).unwrap()).sum();
            assert!((calibri_width - 144.87).abs() < 0.01, "{calibri_width}");
        });
    }

    /// A font of the tables given, in the order given, as `TrueType::parse` reads it.
    fn font_of(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut font = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
        let mut offset = 12 + 16 * tables.len();
        for (tag, data) in tables {
            font.extend_from_slice(*tag);
            font.extend_from_slice(&[0; 4]);
            font.extend_from_slice(&(offset as u32).to_be_bytes());
            font.extend_from_slice(&(data.len() as u32).to_be_bytes());
            offset += data.len();
        }
        for (_, data) in tables {
            font.extend_from_slice(data);
        }
        font
    }

    /// A font of one glyph with these vertical metrics: units per em, `hhea` (ascender, descender, line gap) and
    /// `OS/2` (USE_TYPO_METRICS, typo ascender, descender and line gap, win ascent and descent).
    fn vertical_font(units: u16, hhea: (i16, i16, i16), os2: (bool, i16, i16, i16, u16, u16)) -> TrueType {
        let mut head = vec![0u8; 54];
        head[18..20].copy_from_slice(&units.to_be_bytes());
        let mut table = vec![0u8; 36];
        for (at, value) in [(4, hhea.0), (6, hhea.1), (8, hhea.2)] {
            table[at..at + 2].copy_from_slice(&value.to_be_bytes());
        }
        table[34..36].copy_from_slice(&1u16.to_be_bytes());
        let mut os = vec![0u8; 78];
        os[62..64].copy_from_slice(&(if os2.0 { 0x80u16 } else { 0x40 }).to_be_bytes());
        for (at, value) in [(68, os2.1), (70, os2.2), (72, os2.3)] {
            os[at..at + 2].copy_from_slice(&value.to_be_bytes());
        }
        os[74..76].copy_from_slice(&os2.4.to_be_bytes());
        os[76..78].copy_from_slice(&os2.5.to_be_bytes());
        let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
        for value in [28u32, 0, 1, 'a' as u32, 'a' as u32, 1] {
            cmap.extend_from_slice(&value.to_be_bytes());
        }
        let tables: Vec<(&[u8; 4], Vec<u8>)> =
            vec![(b"head", head), (b"hhea", table), (b"hmtx", vec![0, 0, 0, 0]), (b"cmap", cmap), (b"OS/2", os)];
        TrueType::parse(&font_of(&tables)).expect("the font")
    }

    /// CSS `line-height: normal` as Edge 158 on Windows lays it out: the ascent, descent and line gap DirectWrite
    /// reports (OS/2 typo metrics when USE_TYPO_METRICS is set; else OS/2 win ascent and descent, the line gap being
    /// what hhea's line spacing has beyond them), each rounded half away from zero at the size (Blink's
    /// `SimpleFontData::PlatformInit`: SkScalarRoundToScalar of ascent and descent, `lroundf` of the three in the line
    /// spacing), then summed. Rounding the sum instead would give IBM Plex Mono 26 px at 20 px, not Edge's 27.
    ///
    /// The heights were measured in msedge.exe 158.0.4370.61 headless (Playwright, `executablePath`) on 2026-12-10:
    /// one line of `<div style="font: <size>px <face>; line-height: normal">` per face and size, its
    /// `getBoundingClientRect().height` (whole pixels; the same at weights 400 and 600). Inter is Kassina's and the
    /// studio's (Google Fonts' variable Inter, latin subset: studio/src/polices/UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa1ZL7.woff2),
    /// IBM Plex Mono @fontsource's latin 400 and 600 woff2, the others the installed C:\Windows\Fonts files. Their
    /// tables (read with fontTools) are written out here; the Windows ones are also read from their files when present.
    #[test]
    fn a_normal_line_height_is_edges_on_windows() {
        type Os2 = (bool, i16, i16, i16, u16, u16);
        let cases: [(&str, u16, (i16, i16, i16), Os2, Option<&str>, &[(f64, f64)]); 7] = [
            (
                "Inter",
                2048,
                (1984, -494, 0),
                (true, 1984, -494, 0, 2269, 660),
                None,
                &[(10.0, 12.0), (11.0, 14.0), (12.0, 15.0), (12.5, 15.0), (13.0, 16.0), (14.0, 17.0), (15.0, 19.0), (16.0, 20.0), (18.0, 21.0), (20.0, 24.0), (24.0, 29.0), (32.0, 39.0)],
            ),
            (
                "IBM Plex Mono",
                1000,
                (1025, -275, 0),
                (true, 1025, -275, 0, 1025, 275),
                None,
                &[(10.0, 13.0), (11.0, 14.0), (12.0, 15.0), (12.5, 16.0), (13.0, 17.0), (14.0, 18.0), (15.0, 19.0), (16.0, 20.0), (18.0, 23.0), (20.0, 27.0), (24.0, 32.0), (32.0, 42.0)],
            ),
            // No USE_TYPO_METRICS: win metrics, and hhea's spacing beyond them as the gap (67 units).
            ("Arial", 2048, (1854, -434, 67), (false, 1491, -431, 307, 1854, 434), Some("arial.ttf"), &[(11.0, 12.0), (13.0, 15.0), (16.0, 18.0), (20.0, 23.0), (24.0, 28.0)]),
            ("Times New Roman", 2048, (1825, -443, 87), (false, 1420, -442, 307, 1825, 443), Some("times.ttf"), &[(11.0, 12.0), (13.0, 16.0), (16.0, 18.0), (20.0, 23.0), (24.0, 27.0)]),
            // hhea's ascender and gap differ from win's, the same spacing: win's, no gap (hhea would give 16 at 13 px).
            ("Calibri", 2048, (1536, -512, 452), (false, 1536, -512, 452, 1950, 550), Some("calibri.ttf"), &[(11.0, 13.0), (13.0, 15.0), (16.0, 19.0), (20.0, 24.0), (24.0, 29.0)]),
            ("Consolas", 2048, (1521, -527, 350), (false, 1521, -527, 350, 1884, 514), Some("consola.ttf"), &[(11.0, 13.0), (13.0, 15.0), (16.0, 19.0), (20.0, 23.0), (24.0, 28.0)]),
            ("Segoe UI", 2048, (2210, -514, 0), (false, 1491, -431, 269, 2210, 514), Some("segoeui.ttf"), &[(11.0, 15.0), (13.0, 17.0), (16.0, 21.0), (20.0, 27.0), (24.0, 32.0)]),
        ];
        for (name, units, hhea, os2, file, heights) in cases {
            let mut fonts = vec![vertical_font(units, hhea, os2)];
            if let Some(file) = file {
                fonts.extend(TrueType::load(&format!("C:/Windows/Fonts/{file}")));
            }
            for font in &fonts {
                for &(size, edge) in heights {
                    let (ascent, descent, gap) = font.windows_line_metrics(size);
                    assert!((ascent + descent + gap - edge).abs() < 0.01, "{name} at {size}px: {ascent} + {descent} + {gap}, Edge {edge}");
                }
            }
        }
    }

    /// CSS `line-height: normal` as Chrome 158 lays it out on macOS, measured at a device pixel ratio of 2 on 2026-12-21
    /// (one line's height in device pixels, so at twice the size named): `hhea`'s metrics, even beside taller win ones or
    /// USE_TYPO_METRICS, the typo ones when it has none; Times, Helvetica and Courier raised.
    #[test]
    fn a_normal_line_height_is_chromes_on_macos() {
        let height = |font: &TrueType, size: f64| {
            let (ascent, descent, gap) = font.mac_line_metrics(size);
            ascent + descent + gap
        };
        let of = |hhea, typo| height(&vertical_font(2048, hhea, (typo, 1500, -400, 300, 2600, 900)), 40.0);
        assert_eq!([of((2000, -500, 0), false), of((2000, -500, 0), true), of((2000, -500, 200), false), of((0, 0, 0), false)], [49.0, 49.0, 53.0, 43.0]);
        let fonts = [
            ("/System/Library/Fonts/Times.ttc", 32.0, 37.0),
            ("/System/Library/Fonts/Helvetica.ttc", 32.0, 37.0),
            ("/System/Library/Fonts/Courier.ttc", 32.0, 37.0),
            ("/System/Library/Fonts/Menlo.ttc", 26.0, 30.0),
            ("/System/Library/Fonts/Supplemental/Arial.ttf", 30.0, 34.0),
            ("/System/Library/Fonts/Supplemental/Georgia.ttf", 34.0, 38.0),
            ("/System/Library/Fonts/Supplemental/Verdana.ttf", 26.6667, 33.0),
        ];
        for (file, size, chrome) in fonts {
            let Some(font) = TrueType::load(file) else { continue };
            assert_eq!(height(&font, size), chrome, "{file} at {size}");
        }
    }

    /// A file read in parts says of its lines what the whole file says: that it has vertical advances, that it is the
    /// system's emoji font (its size and its lines come from that).
    #[test]
    fn a_file_read_in_parts_has_the_whole_one_s_lines() {
        for file in ["/System/Library/Fonts/Hiragino Sans GB.ttc", "/System/Library/Fonts/Supplemental/Arial.ttf"] {
            let (Some(font), Ok(whole)) = (TrueType::load(file), std::fs::read(file)) else { continue };
            assert_eq!(format!("{:?}", font.vertical), format!("{:?}", TrueType::parse(&whole).unwrap().vertical), "{file}");
        }
        if let Some(emoji) = TrueType::load("/System/Library/Fonts/Apple Color Emoji.ttc") {
            assert!(emoji.vertical.emoji && emoji.vertical.advances);
        }
    }

    /// A font with another's lines (`with_lines`) keeps its own vertical advances: an upright character is an em high.
    #[test]
    fn another_s_lines_leave_a_font_its_vertical_advances() {
        for file in ["/System/Library/Fonts/Hiragino Sans GB.ttc", "/System/Library/Fonts/Supplemental/Arial.ttf"] {
            let Some(font) = TrueType::load(file) else { continue };
            let own = font.vertical.advances;
            assert_eq!(font.with_lines(0.9, 0.3, 0.0, 0.88).upright(40.0).0, if own { 40.0 } else { 48.0 }, "{file}");
        }
    }

    /// The spaces a face lacks are made from its own, as HarfBuzz makes them (parts of an em), but the ideographic one,
    /// which another font draws.
    #[test]
    fn spaces_a_face_lacks_are_parts_of_an_em() {
        let Some(font) = TrueType::load("/System/Library/Fonts/Supplemental/Georgia.ttf") else { return };
        for (space, parts) in [(0x2002, 2.0), (0x2003, 1.0), (0x2004, 3.0), (0x2006, 6.0)] {
            if font.glyph(space).is_none() {
                assert_eq!(font.advance(space, 24.0), Some(24.0 / parts), "U+{space:04X}");
            }
        }
        if font.glyph(0x3000).is_none() {
            assert_eq!(font.advance(0x3000, 24.0), None);
        }
    }

    /// The metrics rounded to the screen's pixels: at 2, halves of a CSS pixel (Chrome 158 on macOS has 24.5 px lines at
    /// 20 px for these metrics); at 1, what they are without a scale.
    #[test]
    fn line_metrics_are_rounded_to_the_screens_pixels() {
        let font = vertical_font(2048, (2000, -500, 0), (true, 2000, -500, 0, 2000, 500));
        assert_eq!(font.line_metrics_at(20.0, 2.0), (19.5, 5.0, 0.0));
        assert_eq!(font.line_metrics_at(20.0, 1.0), (20.0, 5.0, 0.0));
        assert_eq!(font.line_metrics(20.0), font.line_metrics_at(20.0, 1.0));
        let (ascent, descent, _) = font.line_metrics_at(20.0, 1.5);
        assert_eq!((ascent * 1.5, descent * 1.5), (29.0, 7.0));
    }

    /// A page zoomed is measured in the pixels its zoom gives it, on its thread alone; put back, the lines are what they were.
    #[test]
    fn a_zoomed_pages_line_metrics_are_rounded_to_its_pixels() {
        let font = vertical_font(2048, (2000, -500, 0), (true, 2000, -500, 0, 2000, 500));
        let still = font.line_metrics(20.0);
        let before = set_zoom(1.1);
        assert_eq!((before, screen_scale()), (1.0, 1.1));
        assert_eq!(font.line_metrics(20.0), font.line_metrics_at(20.0, 1.1));
        assert_ne!(font.line_metrics(20.0), still);
        assert_eq!(std::thread::spawn(screen_scale).join().unwrap(), 1.0);
        assert_eq!((set_zoom(f64::NAN), screen_scale()), (1.1, 1.0), "no zoom");
        assert_eq!(font.line_metrics(20.0), still);
    }

    /// An `EBLC` of strikes (ppem x, ppem y, first glyph, last glyph).
    fn eblc_of(version: u32, strikes: &[(u8, u8, u16, u16)]) -> Vec<u8> {
        let mut table = version.to_be_bytes().to_vec();
        table.extend_from_slice(&(strikes.len() as u32).to_be_bytes());
        for &(x, y, first, last) in strikes {
            let mut strike = [0u8; 48];
            strike[40..42].copy_from_slice(&first.to_be_bytes());
            strike[42..44].copy_from_slice(&last.to_be_bytes());
            (strike[44], strike[45]) = (x, y);
            table.extend_from_slice(&strike);
        }
        table
    }

    /// A `gasp` of ranges (last size, flags).
    fn gasp_of(version: u16, ranges: &[(u16, u16)]) -> Vec<u8> {
        let mut table = version.to_be_bytes().to_vec();
        table.extend_from_slice(&(ranges.len() as u16).to_be_bytes());
        for &(last, flags) in ranges {
            table.extend_from_slice(&last.to_be_bytes());
            table.extend_from_slice(&flags.to_be_bytes());
        }
        table
    }

    /// A `name` of records (platform, language, name id, string): Windows strings in UTF-16.
    fn name_of(records: &[(u16, u16, u16, &str)]) -> Vec<u8> {
        let mut table = vec![0, 0];
        table.extend_from_slice(&(records.len() as u16).to_be_bytes());
        table.extend_from_slice(&((6 + 12 * records.len()) as u16).to_be_bytes());
        let mut strings = Vec::new();
        for &(platform, language, id, text) in records {
            let bytes: Vec<u8> =
                if platform == 3 { text.encode_utf16().flat_map(u16::to_be_bytes).collect() } else { text.bytes().collect() };
            for value in [platform, 1, language, id, bytes.len() as u16, strings.len() as u16] {
                table.extend_from_slice(&value.to_be_bytes());
            }
            strings.extend(bytes);
        }
        table.extend(strings);
        table
    }

    /// A whole font of one glyph for the letters a to z, 1 100 units of 2 048 wide, with these tables besides.
    fn letters_font(more: Vec<(&'static [u8; 4], Vec<u8>)>) -> TrueType {
        letters_font_by(more)
    }

    /// `letters_font`, read with measure `M`.
    fn letters_font_by<M: Measure>(more: Vec<(&'static [u8; 4], Vec<u8>)>) -> super::TrueType<M> {
        super::TrueType::<M>::parse(&letters_bytes(more)).expect("the font")
    }

    /// The bytes of `letters_font`.
    fn letters_bytes(more: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
        let mut head = vec![0u8; 54];
        head[18..20].copy_from_slice(&2048u16.to_be_bytes());
        let mut hhea = vec![0u8; 36];
        hhea[34..36].copy_from_slice(&2u16.to_be_bytes());
        let hmtx = [0u16, 0, 1100, 0].iter().flat_map(|value| value.to_be_bytes()).collect();
        // A format 12 map: a to z are glyph 1.
        let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
        for value in [28u32, 0, 1, 'a' as u32, 'a' as u32, 1] {
            cmap.extend_from_slice(&value.to_be_bytes());
        }
        // (One group a letter would be the same: every letter is asked for by itself below.)
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"cmap", cmap)];
        tables.extend(more);
        font_of(&tables)
    }

    /// The compiler's and the SVG engine's measure on the font the host measures in whole pixels at 15 px: fractional
    /// at every size, its unhinted advance, and the tables of the rule not read.
    #[test]
    fn the_fractional_measure_keeps_fractional_advances_at_every_size() {
        let strike = eblc_of(0x0002_0000, &[(15, 15, 4, 100)]);
        let edge = letters_font(vec![(b"EBLC", strike.clone())]);
        let fractional = letters_font_by::<Fractional>(vec![(b"EBLC", strike)]);
        assert_eq!(edge.advance('a' as u32, 15.0), Some(8.0));
        assert_eq!(fractional.advance('a' as u32, 15.0), Some(1100.0 * 15.0 / 2048.0));
        assert!((1..=40).all(|size| !fractional.gdi_classic(f64::from(size))));
        // The glyph's own advance and the font's metrics read the same with either measure.
        assert_eq!(fractional.glyph_advance(1, 15.0), edge.glyph_advance(1, 15.0));
        assert_eq!(fractional.glyph_advance(1, 16.0), 1100.0 * 16.0 / 2048.0);
        assert_eq!(fractional.glyph_advance(9, 16.0), 1100.0 * 16.0 / 2048.0, "past the metrics: the last one's");
        assert_eq!(fractional.line_metrics(16.0), edge.line_metrics(16.0));
    }

    /// A glyph code point (U+100000 + n names glyph n) is a glyph and is measured with either measure; only the host's
    /// gives it as the character's glyph, and so kerns it.
    #[test]
    fn glyph_code_points_are_kerned_by_the_host_measure_only() {
        let kern = [0u16, 1, 0, 20, 1, 1, 6, 0, 0, 1, 1, (-30i16) as u16].iter().flat_map(|v| v.to_be_bytes()).collect();
        let edge = letters_font(vec![(b"kern", kern)]);
        let kern = [0u16, 1, 0, 20, 1, 1, 6, 0, 0, 1, 1, (-30i16) as u16].iter().flat_map(|v| v.to_be_bytes()).collect();
        let fractional = letters_font_by::<Fractional>(vec![(b"kern", kern)]);
        let named = 0x10_0001;
        assert!(edge.has(named) && fractional.has(named) && !fractional.has(0x10_FFFE));
        assert_eq!(edge.glyph(named), Some(1));
        assert_eq!(fractional.glyph(named), None);
        assert_eq!(edge.advance(named, 16.0), fractional.advance(named, 16.0));
        assert_eq!(fractional.advance(named, 16.0), Some(1100.0 * 16.0 / 2048.0));
        assert_eq!(fractional.advance(0x200D, 16.0), None, "no glyph for it");
        // Glyph 1 kerns with itself: 'a' then the glyph code point of glyph 1 for the host, 'a' then 'a' for both.
        let pairs = |list: &[(u32, u32, f64)]| list.iter().map(|&(l, r, _)| (l, r)).collect::<Vec<_>>();
        let a = 'a' as u32;
        assert_eq!(pairs(&edge.kerning_pairs(&[a, named], 16.0)), [(a, a), (a, named), (named, a), (named, named)]);
        assert_eq!(pairs(&fractional.kerning_pairs(&[a, named], 16.0)), [(a, a)]);
        assert_eq!(fractional.glyph_kerning(1, 1, 16.0), -30.0 * 16.0 / 2048.0);
        assert_eq!(fractional.glyph_kerning(1, 2, 16.0), 0.0);
    }

    /// A collection's faces ('ttcf'), each at its offset: face 0 and 1 read, face 2 is none.
    #[test]
    fn a_collection_face_is_read_at_its_offset() {
        let mut os2 = vec![0u8; 78];
        os2[74..76].copy_from_slice(&1800u16.to_be_bytes());
        os2[76..78].copy_from_slice(&400u16.to_be_bytes());
        let single = letters_bytes(vec![(b"OS/2", os2)]);
        let tables = single[5] as usize;
        // Two faces, the same tables (their offsets are from the file's start: moved by the header's 20 bytes).
        let mut collection = b"ttcf".to_vec();
        for value in [0x0001_0000u32, 2, 20, 20] {
            collection.extend_from_slice(&value.to_be_bytes());
        }
        let mut moved = single.clone();
        for record in 0..tables {
            let at = 12 + 16 * record + 8;
            let offset = u32::from_be_bytes(moved[at..at + 4].try_into().unwrap()) + 20;
            moved[at..at + 4].copy_from_slice(&offset.to_be_bytes());
        }
        collection.extend(moved);
        for face in [0, 1] {
            let font = super::TrueType::<Fractional>::parse_face(&collection, face).expect("a face");
            assert_eq!(font.ascent_descent(16.0), (1800.0 * 16.0 / 2048.0, 400.0 * 16.0 / 2048.0));
        }
        assert!(TrueType::parse_face(&collection, 2).is_none());
        assert!(TrueType::parse(&collection).is_some());
        assert!(TrueType::parse(&single).is_some_and(|font| font.units_per_em == 2048));
    }

    /// The pairs of many characters, read a row at a time, are those of each pair asked alone: every face of the system's
    /// folders with a table of pairs (GPOS of both formats, kern, kerx).
    #[test]
    fn a_row_of_pairs_is_each_pair_alone() {
        let folders = ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "C:/Windows/Fonts", "/usr/share/fonts/truetype/dejavu"];
        let files = folders.iter().filter_map(|f| std::fs::read_dir(f).ok()).flatten().flatten().map(|e| e.path());
        let letters: Vec<u32> = " .,-'\"/AVTWYLPFOaceotvwyrfi1740éàÇ—’“".chars().map(u32::from).collect();
        let mut compared = 0;
        for file in files.filter(|f| f.extension().is_some_and(|e| e == "ttf" || e == "ttc" || e == "otf")) {
            if std::fs::metadata(&file).is_ok_and(|m| m.len() > 4 << 20) {
                continue;
            }
            let Some(font) = std::fs::read(&file).ok().and_then(|bytes| TrueType::parse(&bytes)).filter(|f| f.kerning.any()) else { continue };
            let mapped: Vec<(u32, u32)> = letters.iter().filter_map(|&c| font.glyph(c).map(|g| (c, g))).collect();
            let mut each = Vec::new();
            let mut whole = true;
            for &(left, first) in &mapped {
                for &(right, second) in &mapped {
                    match font.kerning.pair(first, second) {
                        Some(0) => {}
                        Some(units) => each.push((left, right, f64::from(units))),
                        None => whole = false,
                    }
                }
            }
            each.sort_by_key(|p| (p.0, p.1));
            let rows = font.kerning_pairs(&letters, f64::from(font.units_per_em));
            assert_eq!(rows, if whole { each } else { Vec::new() }, "{}", file.display());
            compared += usize::from(!rows.is_empty());
        }
        eprintln!("{compared} faces compared");
    }

    /// `load` reads of a file the tables it measures by, not its outlines, and what it reads is the same font as the
    /// file parsed whole: a font alone, each face of a collection, one whose tables overlap, one with a table past its
    /// end; a file cut in its directory is none.
    #[test]
    fn a_files_face_is_read_without_its_outlines() {
        let kern: Vec<u8> = [0u16, 1, 0, 20, 1, 1, 6, 0, 0, 1, 1, (-30i16) as u16].iter().flat_map(|v| v.to_be_bytes()).collect();
        let mut os2 = vec![0u8; 78];
        os2[74..76].copy_from_slice(&1800u16.to_be_bytes());
        let more = || vec![(b"OS/2", os2.clone()), (b"kern", kern.clone()), (b"EBLC", eblc_of(0x0002_0000, &[(15, 15, 4, 100)])), (b"glyf", vec![7; 300_000])];
        let single = letters_bytes(more());
        let (edge, _) = face_tables(&mut std::io::Cursor::new(&single), single.len() as u64, 0, true).unwrap();
        let (fractional, _) = face_tables(&mut std::io::Cursor::new(&single), single.len() as u64, 0, false).unwrap();
        assert!(fractional.len() < edge.len() && edge.len() < 2_000, "{} {}", fractional.len(), edge.len());
        // Two faces of one set of tables, as a collection's.
        let mut collection = b"ttcf".to_vec();
        for value in [0x0001_0000u32, 2, 20, 20] {
            collection.extend_from_slice(&value.to_be_bytes());
        }
        let mut moved = single.clone();
        for record in 0..single[5] as usize {
            let at = 12 + 16 * record + 8;
            let offset = u32::from_be_bytes(moved[at..at + 4].try_into().unwrap()) + 20;
            moved[at..at + 4].copy_from_slice(&offset.to_be_bytes());
        }
        collection.extend(moved);
        // A `name` and a `GPOS` over the whole file; a `kern` past its end.
        let named = |font: &[u8], tag: &[u8; 4]| (0..font[5] as usize).map(|r| 12 + 16 * r).find(|&r| font[r..r + 4] == tag[..]).unwrap();
        let mut overlapping = letters_bytes(vec![(b"name", Vec::new()), (b"GPOS", Vec::new()), (b"kern", kern.clone())]);
        for tag in [b"name", b"GPOS"] {
            let (at, length) = (named(&overlapping, tag), overlapping.len() as u32);
            overlapping[at + 8..at + 12].fill(0);
            overlapping[at + 12..at + 16].copy_from_slice(&length.to_be_bytes());
        }
        let mut past = single.clone();
        let at = named(&past, b"kern");
        past[at + 12..at + 16].copy_from_slice(&u32::MAX.to_be_bytes());
        let dir = std::env::temp_dir().join(format!("lilyframe-truetype-tables-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("font.ttf");
        let name = file.to_string_lossy().into_owned();
        for (what, bytes, faces) in [("single", &single, 1), ("collection", &collection, 2), ("overlapping", &overlapping, 1), ("past", &past, 1)] {
            std::fs::write(&file, bytes).unwrap();
            for face in 0..faces {
                same_font(what, &TrueType::load(&format!("{name}#{face}")).expect(what), &TrueType::parse_face(bytes, face).expect(what));
            }
        }
        assert_eq!(TrueType::parse(&past).unwrap().glyph_kerning(1, 1, 2048.0), 0.0);
        assert_eq!(TrueType::parse(&single).unwrap().glyph_kerning(1, 1, 2048.0), -30.0);
        std::fs::write(&file, &collection).unwrap();
        assert!(TrueType::load(&format!("{name}#2")).is_none(), "a face it has not");
        for cut in [0, 3, 11, 40] {
            std::fs::write(&file, &single[..cut]).unwrap();
            assert!(TrueType::load(&name).is_none(), "cut at {cut}");
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(TrueType::load(&dir.to_string_lossy()).is_none(), "no file");
        // The system's own, where there are.
        for file in ["/System/Library/Fonts/Helvetica.ttc", "/System/Library/Fonts/Supplemental/Arial.ttf", "/System/Library/Fonts/Menlo.ttc"] {
            let Ok(bytes) = std::fs::read(file) else { continue };
            for face in [0, 1] {
                match (TrueType::load(&format!("{file}#{face}")), TrueType::parse_face(&bytes, face)) {
                    (Some(loaded), Some(parsed)) => same_font(file, &loaded, &parsed),
                    (loaded, parsed) => assert_eq!(loaded.is_some(), parsed.is_some(), "{file}#{face}"),
                }
            }
        }
    }

    /// Two fonts measure the same.
    fn same_font(what: &str, a: &TrueType, b: &TrueType) {
        assert_eq!((a.units_per_em, a.box_width, a.x_height, &a.advances, a.gdi), (b.units_per_em, b.box_width, b.x_height, &b.advances, b.gdi), "{what}");
        for size in [11.5, 15.0, 16.0] {
            assert_eq!((a.line_metrics(size), a.ascent_descent(size)), (b.line_metrics(size), b.ascent_descent(size)), "{what}");
        }
        let letters: Vec<u32> = (0x20..0x17F).chain([0x2019, 0x4E00, 0x1F600]).collect();
        for &c in &letters {
            assert_eq!((a.glyph(c), a.advance(c, 15.0)), (b.glyph(c), b.advance(c, 15.0)), "{what} {c:x}");
        }
        assert_eq!(a.kerning_pairs(&letters, 16.0), b.kerning_pairs(&letters, 16.0), "{what}");
    }

    /// A measure whose files are at most 100 bytes.
    enum Small {}

    impl Measure for Small {
        const MAX_FILE: Option<u64> = Some(100);
    }

    /// `load` asks a file's length before reading it: a file past the measure's `MAX_FILE` is not loaded (the host's
    /// 256 MB, its own test on Windows), the same file is with no cap, and a collection's face is named by its index.
    #[test]
    fn a_file_past_the_measures_cap_is_not_loaded() {
        let bytes = letters_bytes(Vec::new());
        assert!(bytes.len() > 100);
        let dir = std::env::temp_dir().join(format!("lilyframe-truetype-cap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("letters.ttf");
        std::fs::write(&file, &bytes).unwrap();
        let name = file.to_string_lossy().into_owned();
        let capped = (super::TrueType::<Small>::load(&name).is_none(), super::TrueType::<Small>::load(&format!("{name}#0")).is_none());
        let loaded = super::TrueType::<Fractional>::load(&name).is_some();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(capped, (true, true), "a file past the cap loaded");
        assert!(loaded, "the same file without a cap");
    }

    /// The sizes of 1 to 40 px a font of these tables is measured at in whole pixels.
    fn classic_sizes(more: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u32> {
        let font = letters_font(more);
        (1..=40).filter(|&size| font.gdi_classic(f64::from(size))).collect()
    }

    /// The rule on fonts made here, whatever fonts the machine has (the audit of lily/edge-line-fit, F1 and F2): the
    /// strikes that count are square and of more than three glyphs, in an `EBLC` of version 2.0; a size is measured
    /// in whole pixels with a strike at it, or anywhere in its `gasp` range when that range is grid-fitted only; and
    /// there an advance is the advance at the size rounded, rounded.
    #[test]
    fn whole_pixel_sizes_follow_the_strikes_and_the_gasp_ranges() {
        within_seconds(|| {
            let strike = |ppem: u8| (ppem, ppem, 4u16, 100u16);
            assert_eq!(classic_sizes(vec![]), [] as [u32; 0]);
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc_of(0x0002_0000, &[strike(12), strike(15)]))]), [12, 15]);
            // Another version of the table, a strike that is not square, one of three glyphs (four count).
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc_of(0x0003_0000, &[strike(12)]))]), [] as [u32; 0]);
            assert_eq!(
                classic_sizes(vec![(b"EBLC", eblc_of(0x0002_0000, &[(12, 13, 4, 100), (15, 15, 4, 6), (17, 17, 4, 7)]))]),
                [17]
            );
            // 1 024 strikes are read, 1 025 are none.
            let many = |count: usize| eblc_of(0x0002_0000, &vec![strike(9); count]);
            assert_eq!(classic_sizes(vec![(b"EBLC", many(1024))]), [9]);
            assert_eq!(classic_sizes(vec![(b"EBLC", many(1025))]), [] as [u32; 0]);
            // gasp: sizes to 8 grid-fitted only, 9 to 20 grid-fitted only, past them smoothed. A strike at 15: its whole
            // range, 9 to 20, and no size of the range before nor after.
            let eblc = || eblc_of(0x0002_0000, &[strike(15)]);
            let ranges = [(8u16, 1u16), (20, 1), (0xFFFF, 15)];
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(1, &ranges))]), (9..=20).collect::<Vec<u32>>());
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(0, &ranges))]), (9..=20).collect::<Vec<u32>>());
            // A gasp of another version is none: the strike's size alone.
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(2, &ranges))]), [15]);
            // A range that is not grid-fitted only (smoothed too) gives its strike's size alone, and ends the search: the
            // sizes to 10 are not of the grid-fitted range after it.
            let mixed = [(10u16, 3u16), (20, 1)];
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(1, &mixed))]), (11..=20).collect::<Vec<u32>>());
            let smoothed = [(20u16, 3u16)];
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(1, &smoothed))]), [15]);
            // A range starts after the one before it: a strike at 5, in a smoothed range to 10, is not of the grid-fitted
            // range from 11 to 20 after it.
            let early = eblc_of(0x0002_0000, &[strike(5)]);
            assert_eq!(classic_sizes(vec![(b"EBLC", early), (b"gasp", gasp_of(1, &mixed))]), [5]);
            // Grid-fitted only up to 0xFFFF: every size to 255 px, none past it (1e9 px, NaN, 0 and negative sizes neither).
            let all = letters_font(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(1, &[(0xFFFF, 1)]))]);
            assert!(all.gdi_classic(1.0) && all.gdi_classic(255.9));
            for size in [256.0, 1e9, f64::INFINITY, f64::NAN, 0.0, 0.99, -15.0] {
                assert!(!all.gdi_classic(size), "{size}");
            }
            // The advance: 1 100 units of 2 048 are 8.056640625 px at 15 px; in whole pixels 8, at 15.5 px (as 16) 9.
            let font = letters_font(vec![(b"EBLC", eblc())]);
            assert_eq!(font.advance('a' as u32, 15.0), Some(8.0));
            assert_eq!(font.advance('a' as u32, 15.5), Some(9.0));
            assert_eq!(font.advance('a' as u32, 15.9), Some(9.0));
            assert_eq!(font.advance('a' as u32, 14.0), Some(1100.0 * 14.0 / 2048.0));
            assert_eq!(font.advance('a' as u32, 16.0), Some(1100.0 * 16.0 / 2048.0));
        });
    }

    /// The sizes are four words of 64 bits: a strike, a size of a range and the size asked for each in its own word,
    /// from 64 px on too (the audit of lily/edge-line-fit, mutants N07, a strike's bit set in the first word, and N16,
    /// `gdi_classic` reading the first word whatever the size).
    #[test]
    fn strikes_and_sizes_from_64_px_are_in_their_own_words() {
        within_seconds(|| {
            let strikes = [1u8, 63, 64, 100, 127, 128, 200, 255];
            // 1 and 63 in the first word; 64, 100 and 127 in the second (bits 0, 36, 63); 128 in the third (bit 0);
            // 200 and 255 in the fourth (bits 8, 63).
            let words: [u64; 4] = [1 << 1 | 1 << 63, 1 | 1 << 36 | 1 << 63, 1, 1 << 8 | 1 << 63];
            assert_eq!(gdi_sizes(&strikes, &[]), words);
            let eblc = || eblc_of(0x0002_0000, &strikes.map(|ppem| (ppem, ppem, 4u16, 100u16)));
            let font = letters_font(vec![(b"EBLC", eblc())]);
            let sizes: Vec<u32> = (1..=300).filter(|&size| font.gdi_classic(f64::from(size))).collect();
            assert_eq!(sizes, strikes.map(u32::from));
            // A size of another word with the same bit as a strike's: 36 and 164 (bit 36 of the first and third words),
            // 8 (bit 8 of the first) are none; 100.5 and 200.9 are 100 and 200.
            assert!(!font.gdi_classic(36.0) && !font.gdi_classic(164.0) && !font.gdi_classic(8.0));
            assert!(font.gdi_classic(100.5) && font.gdi_classic(200.9));
            // A strike at 100 alone, in a grid-fitted range from 65 to 130: the whole range, across the second and
            // third words, and nothing before nor after it.
            let ranges = [(64u16, 2u16), (130, 1), (0xFFFF, 2)];
            let strike = eblc_of(0x0002_0000, &[(100, 100, 4, 100)]);
            let ranged = letters_font(vec![(b"EBLC", strike), (b"gasp", gasp_of(1, &ranges))]);
            let sizes: Vec<u32> = (1..=300).filter(|&size| ranged.gdi_classic(f64::from(size))).collect();
            assert_eq!(sizes, (65..=130).collect::<Vec<u32>>());
        });
    }

    /// Blink asks no embedded bitmaps of Calibri and Courier New: a font of those families keeps its fractional
    /// advances. The family is the Windows English name 1 when there is one, whatever comes before it; else the
    /// first Windows one; else the first Macintosh one.
    #[test]
    fn the_blocked_families_keep_fractional_advances() {
        let eblc = || eblc_of(0x0002_0000, &[(15, 15, 4, 100)]);
        let sizes = |records: &[(u16, u16, u16, &str)]| classic_sizes(vec![(b"EBLC", eblc()), (b"name", name_of(records))]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Cambria")]), [15]);
        for family in ["Calibri", "Courier New"] {
            assert_eq!(sizes(&[(3, 0x0409, 1, family)]), [] as [u32; 0], "{family}");
            assert_eq!(sizes(&[(1, 0, 1, family)]), [] as [u32; 0], "{family}, Macintosh");
        }
        // Another name's identifier, a longer or a shorter family: not blocked.
        assert_eq!(sizes(&[(3, 0x0409, 4, "Calibri")]), [15]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Calibri Light")]), [15]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Calibr")]), [15]);
        // A Macintosh family is the whole string too, not its start (the audit, mutant N05).
        assert_eq!(sizes(&[(1, 0, 1, "Calibri Light")]), [15]);
        assert_eq!(sizes(&[(1, 0, 1, "Courier New Baltic")]), [15]);
        // A Windows family is compared by its UTF-16 code units, both bytes of each (the audit, mutant N04): letters
        // past U+00FF whose low byte is a letter of the family are not it ("Calibr" then U+0169, "Courier" U+0120 "New",
        // each letter of "Calibri" moved up by 0x100).
        let moved: String = "Calibri".chars().map(|c| char::from_u32(c as u32 + 0x100).unwrap()).collect();
        for family in ["Calibr\u{169}", "Courier\u{120}New", moved.as_str()] {
            assert_eq!(sizes(&[(3, 0x0409, 1, family)]), [15], "{family}");
        }
        // The English Windows record wins wherever it is; among records of a rank, the first.
        assert_eq!(sizes(&[(3, 0x040C, 1, "Calibri"), (3, 0x0409, 1, "Cambria")]), [15]);
        assert_eq!(sizes(&[(1, 0, 1, "Cambria"), (3, 0x040C, 1, "Calibri")]), [] as [u32; 0]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Calibri"), (3, 0x0409, 1, "Cambria")]), [] as [u32; 0]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Cambria"), (3, 0x0409, 1, "Calibri")]), [15]);
        assert_eq!(sizes(&[(3, 0x040C, 1, "Cambria"), (3, 0x0407, 1, "Calibri")]), [15]);
        // 4 096 records are looked at: the family in the 4 096th is found, in the 4 097th not.
        let mut records = vec![(3u16, 0x0409u16, 2u16, "Regular"); MAX_NAMES - 1];
        records.push((3, 0x0409, 1, "Calibri"));
        assert_eq!(sizes(&records), [] as [u32; 0]);
        records.insert(0, (3, 0x0409, 2, "Regular"));
        assert_eq!(sizes(&records), [15]);
    }

    /// Security (rule 6b): the tables read for the rule come from a page's own fonts too. Truncated, empty and hostile
    /// `EBLC`, `gasp` and `name` tables (counts past the table, offsets past its end, every byte 0xFF, seeded noise)
    /// are read without a panic and within their bytes; the audit's two shapes among them: a `gasp` of 65 535 ranges
    /// (walked once when the font is read; an advance then reads a bit) and 4 096 names of 64 KB each (compared where
    /// they lie, not decoded).
    #[test]
    fn hostile_bitmap_gasp_and_name_tables_are_read_within_their_bytes() {
        within_seconds(|| {
            let mut eblc = eblc_of(0x0002_0000, &[(15, 15, 4, 100)]);
            assert_eq!(bitmap_strikes(&eblc), [15]);
            // Its count says 1 000 strikes, then 2^32 - 1: only what the bytes hold, or nothing past the cap.
            eblc[4..8].copy_from_slice(&1000u32.to_be_bytes());
            assert_eq!(bitmap_strikes(&eblc), [15]);
            eblc[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
            assert!(bitmap_strikes(&eblc).is_empty());
            for cut in 0..eblc.len() {
                assert!(bitmap_strikes(&eblc[..cut]).len() <= 1);
            }
            // gasp: 65 535 ranges below the size, then the same with the last at 0xFFFF grid-fitted only: the sizes are
            // found (none, then every size from 1: the strike is in the last range, which starts at 1), and the table
            // truncated anywhere is read within its bytes.
            let below = gasp_of(1, &vec![(0u16, 1u16); 65_535]);
            assert_eq!(gdi_sizes(&[15], &below), {
                let mut only = [0u64; 4];
                only[0] = 1 << 15;
                only
            });
            let mut last = vec![(0u16, 1u16); 65_534];
            last.push((0xFFFF, 1));
            let sizes = gdi_sizes(&[15], &gasp_of(1, &last));
            assert_eq!(sizes, [u64::MAX - 1, u64::MAX, u64::MAX, u64::MAX]);
            // A grid-fitted range to 0xFFFF with no strike in it: its strikes are looked for at 1 to 255 px only (the
            // four words hold no more), not up to its last size (the audit, mutant N09: an index past the words). With
            // no strike at all, a strike before the range, and one at 255, the last size there is.
            assert_eq!(gdi_sizes(&[], &gasp_of(1, &[(0xFFFF, 1)])), [0; 4]);
            assert_eq!(gdi_sizes(&[5], &gasp_of(1, &[(10, 2), (0xFFFF, 1)])), [1 << 5, 0, 0, 0]);
            assert_eq!(gdi_sizes(&[255], &gasp_of(1, &[(10, 2), (0xFFFF, 1)])), [u64::MAX << 11, u64::MAX, u64::MAX, u64::MAX]);
            let bare = letters_font(vec![(b"gasp", gasp_of(1, &[(0xFFFF, 1)]))]);
            assert!((1..=300).all(|size| !bare.gdi_classic(f64::from(size))));
            for cut in [0, 1, 3, 4, 7, 8, 100, 262_143] {
                let _ = gdi_sizes(&[15], &below[..cut.min(below.len())]);
            }
            // name: a record whose string lies past the table is skipped; 4 096 records naming 64 KB each are compared,
            // not decoded (no family is that long).
            let mut name = vec![0u8; 6 + 12];
            name[2..4].copy_from_slice(&1u16.to_be_bytes());
            name[4..6].copy_from_slice(&18u16.to_be_bytes());
            name[6..8].copy_from_slice(&3u16.to_be_bytes());
            name[12..14].copy_from_slice(&1u16.to_be_bytes());
            name[14..16].copy_from_slice(&0xFFFFu16.to_be_bytes());
            name[16..18].copy_from_slice(&0xFFFFu16.to_be_bytes());
            assert!(!family_among(&name, BLOCKED_FAMILIES));
            let mut heavy = vec![0, 0];
            heavy.extend_from_slice(&4096u16.to_be_bytes());
            heavy.extend_from_slice(&((6 + 12 * 4096) as u16).to_be_bytes());
            for _ in 0..4096 {
                for value in [3u16, 1, 0x0409, 1, 0xFFFE, 0] {
                    heavy.extend_from_slice(&value.to_be_bytes());
                }
            }
            heavy.extend(vec![0x41u8; 0xFFFE]);
            assert!(!family_among(&heavy, BLOCKED_FAMILIES));
            // Noise, and every byte set, at every length up to 300.
            let mut state = 0x2545_f491_4f6c_dd1du64;
            for length in 0..300usize {
                let noise: Vec<u8> = (0..length)
                    .map(|_| {
                        state ^= state << 13;
                        state ^= state >> 7;
                        state ^= state << 17;
                        state as u8
                    })
                    .collect();
                for bytes in [noise, vec![0xFF; length]] {
                    assert!(bitmap_strikes(&bytes).len() <= 1024);
                    let _ = gdi_sizes(&bitmap_strikes(&bytes), &bytes);
                    let _ = family_among(&bytes, BLOCKED_FAMILIES);
                }
            }
        });
    }
}

/// A font file and the face in it: "path#index" (1 to 4 digits) is a collection's face, a plain path face 0.
pub fn split_face(path: &str) -> (String, usize) {
    if let Some(hash) = path.rfind('#') {
        let digits = &path[hash + 1..];
        if (1..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
            return (path[..hash].to_string(), digits.parse().unwrap_or(0));
        }
    }
    (path.to_string(), 0)
}

/// Whether `c` is drawn as nothing and takes no room (Unicode's Default_Ignorable_Code_Point, as HarfBuzz hides them:
/// joiners, variation selectors, marks of direction, tags; the soft hyphen and the Hangul fillers left out): the C#
/// `TrueTypeMetrics.DefaultIgnorable` and the engine's `frog_font_default_ignorable`, the same list.
pub fn default_ignorable(c: u32) -> bool {
    matches!(
        c,
        0x034F
            | 0x061C
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFF0..=0xFFF8
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}
