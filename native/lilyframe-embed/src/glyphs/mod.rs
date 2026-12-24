//! Glyphs as pictures, without FrogEngine: a character of a face at a size, drawn as FrogLight has it drawn, so that a page
//! shown by this crate and one shown by FrogLight have the same text. CoreText draws on macOS (`mac`), DirectWrite on
//! Windows (`windows`); elsewhere, and for a font those two refuse, a rasteriser of our own (`outline`).
//!
//! `install` gives the page engine what else FrogEngine gives it: the font a character is drawn in when its own lacks it
//! (`fallback`, `folders`), and the characters a font draws as one glyph (`sequences`).

mod cff;
mod color;
mod outline;
mod png;
mod raster;
mod sfnt;
#[cfg(any(test, unix))]
mod text;

#[cfg(target_os = "macos")]
mod fallback;
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
mod folders;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod sequences;
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod windows;

use std::collections::HashMap;
use std::sync::Arc;

#[cfg(any(windows, target_os = "macos"))]
use lilyframe_truetype::{Fractional, TrueType};
use lilyframe_truetype::{default_ignorable, glyph_code_point, split_face};

/// A glyph's picture: its place from the pen's pixel on the baseline, its size and its pixels, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    /// From the pen to its left side.
    pub left: i32,
    /// Up from the baseline to its top.
    pub top: i32,
    pub w: u32,
    pub h: u32,
    pub kind: MaskKind,
    pub px: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskKind {
    /// One coverage a pixel, to go through the table of the text's colour.
    Smooth,
    /// One coverage a pixel, as it is.
    Plain,
    /// Straight RGBA: a glyph in colours of its own, whatever the text's.
    Color,
    /// Three coverages a pixel, red, green and blue (Windows).
    #[cfg_attr(not(windows), allow(dead_code))]
    Lcd,
}

impl Mask {
    /// A character that draws nothing.
    fn empty(kind: MaskKind) -> Mask {
        Mask { left: 0, top: 0, w: 0, h: 0, kind, px: Vec::new() }
    }
}

/// The largest size drawn, in pixels an em: past it hardly a glyph's picture is within the 4096 pixels a side it may have.
const MOST_SIZE: f32 = 16384.0;
/// The faces open at once, and those that stay open when the rest are given back.
const MOST_FACES: usize = 64;
const KEPT_FACES: usize = 8;
/// The most bytes the files held for the rasteriser of our own may have together (one is held whatever its size).
const MOST_HELD: usize = 64 << 20;

/// The faces glyphs are drawn from, opened as they are asked for. The pictures are not kept: that is the caller's.
#[derive(Default)]
pub struct Faces {
    faces: HashMap<String, Open>,
    /// Counts the glyphs asked for: what was used last.
    clock: u64,
}

struct Open {
    drawn: Drawn,
    used: u64,
}

/// What draws a face.
enum Drawn {
    #[cfg(target_os = "macos")]
    System(mac::Face),
    #[cfg(windows)]
    System(windows::Face),
    Own(Box<outline::Face>, usize),
    /// Its file is not there or is no font. Remembered: a page asks for each of its letters.
    Nothing,
}

impl Faces {
    pub fn new() -> Faces {
        Faces::default()
    }

    /// The picture of a character of `face` ("file" or "file#index") at `size` device pixels an em, `quarter` quarters of a
    /// pixel (0 to 3) right of the pen's pixel. A character from U+100000 names a glyph by its number; one the face lacks is
    /// its "missing" box, or nothing for a space. `smooth`: with the system's font smoothing, where it has one (macOS).
    ///
    /// None: the face cannot be read or has no glyph of that number, or the picture would be over 4096 pixels a side (at a
    /// size over 16384, whatever the glyph).
    /// A mask of no width: there is nothing to draw.
    pub fn mask(&mut self, face: &str, size: f32, codepoint: u32, quarter: u8, smooth: bool) -> Option<Mask> {
        // (Refused, not drawn smaller than it is asked for. Not a number: refused too.)
        if !(size > 0.0 && size <= MOST_SIZE) {
            return None;
        }
        let x = f32::from(quarter.min(3)) * 0.25;
        let kind = if smooth { MaskKind::Smooth } else { MaskKind::Plain };
        #[cfg(target_os = "macos")]
        let codepoint = match sequences::find(face, codepoint) {
            sequences::Found::Nothing => codepoint,
            sequences::Found::Continuation => return Some(Mask::empty(kind)),
            sequences::Found::Sequence(sequence) => {
                if let Drawn::System(font) = self.open(face)? {
                    return font.sequence(&sequence, size, x, smooth);
                }
                sequence.first
            }
        };
        // (A soft hyphen is in the text wherever a word may be cut, and has no width there: where it is cut, the page engine
        // draws a hyphen of its own. The list leaves it out, and Helvetica, Arial and others have a dash for it.)
        if default_ignorable(codepoint) || codepoint == 0xAD {
            return Some(Mask::empty(kind));
        }
        match self.open(face)? {
            #[cfg(target_os = "macos")]
            Drawn::System(font) => font.mask(codepoint, size, x, smooth),
            #[cfg(windows)]
            Drawn::System(font) => font.mask(face, codepoint, size, quarter.min(3)),
            Drawn::Own(font, _) => {
                let glyph = glyph_code_point(codepoint).unwrap_or_else(|| font.glyph(codepoint));
                if glyph == 0 && shows_nothing(codepoint) {
                    return Some(Mask::empty(kind));
                }
                font.draw(glyph, size, x, kind)
            }
            Drawn::Nothing => None,
        }
    }

    /// Gives back the open faces not used lately: the few last used stay open.
    pub fn trim(&mut self) {
        self.keep(KEPT_FACES);
        #[cfg(target_os = "macos")]
        for open in self.faces.values_mut() {
            if let Drawn::System(font) = &mut open.drawn {
                font.trim();
            }
        }
        self.faces.shrink_to_fit();
    }

    fn open(&mut self, face: &str) -> Option<&mut Drawn> {
        self.clock += 1;
        if !self.faces.contains_key(face) {
            self.keep(MOST_FACES - 1);
            let drawn = open(face);
            self.faces.insert(face.to_string(), Open { drawn, used: self.clock });
            self.release();
        }
        let open = self.faces.get_mut(face)?;
        open.used = self.clock;
        Some(&mut open.drawn)
    }

    /// Closes the faces used the longest ago, until `count` are left.
    fn keep(&mut self, count: usize) {
        while self.faces.len() > count {
            self.close_oldest(|_| true);
        }
    }

    /// Closes files held in memory until they are few enough, the one opened last excepted.
    fn release(&mut self) {
        let held = |faces: &HashMap<String, Open>| faces.values().map(|o| o.bytes()).sum::<usize>();
        while held(&self.faces) > MOST_HELD && self.faces.values().filter(|o| o.bytes() > 0).count() > 1 {
            self.close_oldest(|o| o.bytes() > 0);
        }
    }

    fn close_oldest(&mut self, among: impl Fn(&Open) -> bool) {
        let oldest = self.faces.iter().filter(|(_, o)| among(o)).min_by_key(|(_, o)| o.used).map(|(name, _)| name.clone());
        if let Some(oldest) = oldest {
            self.faces.remove(&oldest);
        }
    }
}

impl Open {
    /// The bytes of its file it holds.
    fn bytes(&self) -> usize {
        if let Drawn::Own(_, bytes) = self.drawn { bytes } else { 0 }
    }
}

/// Whether a character draws nothing where its face lacks it, not the face's "missing" box: spaces, which the page engine
/// sets with the face's plain one (`TrueType::missing_space`: a French page in a web font without U+202F), controls, the soft
/// hyphen and the Hangul fillers (those `TrueType::box_advance` gives no room for a box).
fn shows_nothing(c: u32) -> bool {
    matches!(c, 0xAD | 0x115F | 0x1160 | 0x3164 | 0xFFA0)
        || char::from_u32(c).is_some_and(|c| c.is_whitespace() || c.is_control())
}

/// The characters of a font file as the page engine reads them, None for one it does not.
#[cfg(any(windows, target_os = "macos"))]
fn characters(path: &str, index: usize) -> Option<Box<TrueType<Fractional>>> {
    let small = std::fs::metadata(path).is_ok_and(|file| file.is_file() && file.len() <= lilyframe_truetype::MAX_FONT_FILE);
    if small { TrueType::load(&format!("{path}#{index}")).map(Box::new) } else { None }
}

fn open(face: &str) -> Drawn {
    let (path, index) = split_face(face);
    #[cfg(target_os = "macos")]
    if let Some(font) = mac::Face::open(&path, index) {
        return Drawn::System(font);
    }
    #[cfg(windows)]
    if let Some(font) = windows::Face::open(face, &path, index) {
        return Drawn::System(font);
    }
    own(&path, index).map_or(Drawn::Nothing, |(font, bytes)| Drawn::Own(Box::new(font), bytes))
}

/// The face opened for our own rasteriser, and its file's bytes.
fn own(path: &str, index: usize) -> Option<(outline::Face, usize)> {
    let data = outline::read_file(path)?;
    let bytes = data.len();
    Some((outline::Face::read(Arc::clone(&data), index)?, bytes))
}

/// Gives the page engine the fonts of the characters a page's own lack, and the sequences a font draws as one glyph (emoji,
/// flags, letters and their marks). Once for the process, before the first page; again, it does nothing. A host that has
/// installed its own (FrogEngine's) keeps it.
pub fn install() {
    #[cfg(target_os = "macos")]
    {
        lilyframe_host::font_fallback::install(Some(fallback::runs));
        lilyframe_host::clusters::install(Some(sequences::shape_clusters), Some(sequences::cluster_advance));
        lilyframe_host::clusters::install_sequence(Some(sequences::shape_sequence));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    lilyframe_host::font_fallback::install(Some(folders::runs));
}
