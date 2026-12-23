//! What a face draws as one glyph though it is several characters, shaped by CoreText: emoji sequences (a family, a skin tone,
//! a keycap, a flag), letters and the marks their font places, the letters a ligature joins.
//!
//! The page engine sets text a character at a time. It is given such a cluster as a stand-in: its first character becomes
//! one of the private use of the same UTF-16 length, whose advance is the cluster's; its others become continuations, which
//! take no room and draw nothing (`lilyframe_host::clusters`). `Faces::mask` draws the stand-in as the cluster's glyphs.
//! As FrogEngine's font_shape_clusters, font_shape_sequence and font_cluster_advance (engine_font_mac.cpp).

use std::collections::HashMap;
use std::ffi::{CStr, c_char};
use std::panic::catch_unwind;
use std::ptr::null;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use lilyframe_truetype::{default_ignorable, split_face};

use super::mac::{self, Cf, Pair, Ref, Sequence};
use super::text::{self, Cluster, clusters, code_points, is_tone, put};

#[repr(C)]
struct Range {
    from: isize,
    length: isize,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCharacters(a: Ref, units: *const u16, count: isize) -> Ref;
    fn CFAttributedStringCreate(a: Ref, string: Ref, attributes: Ref) -> Ref;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontAttributeName: Ref;
    fn CTFontCopyPostScriptName(f: Ref) -> Ref;
    fn CTFontGetAdvancesForGlyphs(f: Ref, way: u32, glyphs: *const u16, advances: *mut Pair, count: isize) -> f64;
    fn CTLineCreateWithAttributedString(s: Ref) -> Ref;
    fn CTLineGetGlyphRuns(line: Ref) -> Ref;
    fn CTRunGetAttributes(run: Ref) -> Ref;
    fn CTRunGetGlyphCount(run: Ref) -> isize;
    fn CTRunGetGlyphs(run: Ref, range: Range, out: *mut u16);
    fn CTRunGetAdvances(run: Ref, range: Range, out: *mut Pair);
    fn CTRunGetPositions(run: Ref, range: Range, out: *mut Pair);
    fn CTRunGetStringIndices(run: Ref, range: Range, out: *mut isize);
}

/// A continuation of each UTF-16 length; the stand-ins go from the top of the BMP's private use down, and from the start of
/// plane 16's up, as FrogEngine gives them (the page engine knows them by these places).
const CONTINUATION: u32 = 0xF8FE;
const CONTINUATION_WIDE: u32 = 0x10_FFFD;
const FIRST: u32 = 0xF8FD;
const LAST: u32 = 0xE000;
const FIRST_WIDE: u32 = 0x10_0000;
const LAST_WIDE: u32 = 0x10_FFFC;
/// The size clusters are shaped at: Apple Color Emoji's largest pictures, whose advances are in proportion from there.
const SHAPED: f64 = 160.0;
/// The most code points of a cluster shaped: a letter under thousands of marks is drawn as its characters.
const MOST_CHARACTERS: usize = 256;
/// The most faces that clusters are kept for: past it, a face not met yet has its characters drawn one by one.
const MOST_FACES: usize = 1024;
/// The most characters and glyphs of clusters kept, all faces together (some 32 MB): a page that makes up sequences without
/// end has those past it drawn as their characters.
const MOST_KEPT: usize = 1 << 21;

/// A face's stand-ins, kept for the process: the texts laid out hold them.
struct Shapes {
    font: Cf,
    /// Of a cluster's code points, its stand-in; 0 for one drawn as its characters are.
    stand_ins: HashMap<Vec<u32>, u32>,
    sequences: HashMap<u32, Arc<Sequence>>,
    /// Of a ligature's stand-in, its last continuation, its own: the page engine tells by it which ligature a letter ends.
    tails: HashMap<u32, u32>,
    next: u32,
    next_wide: u32,
}

#[derive(Default)]
struct Known {
    /// Of a face as it is named, its place in `shapes`; None where it cannot be opened.
    names: HashMap<String, Option<usize>>,
    /// Of a file's full path and an index, the same: two names of one file have the same stand-ins.
    files: HashMap<(std::path::PathBuf, usize), usize>,
    shapes: Vec<Shapes>,
    /// Of what `MOST_KEPT` bounds.
    kept: usize,
}

fn known() -> MutexGuard<'static, Known> {
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    KNOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a code point is in a face.
pub enum Found {
    /// A character as any.
    Nothing,
    /// One the stand-in before it draws.
    Continuation,
    Sequence(Arc<Sequence>),
}

pub fn find(face: &str, c: u32) -> Found {
    if !matches!(c, LAST..=0xF8FF | FIRST_WIDE..) {
        return Found::Nothing;
    }
    let known = known();
    let shapes = known.names.get(face).copied().flatten().and_then(|at| known.shapes.get(at));
    match shapes.filter(|shapes| !shapes.sequences.is_empty()) {
        None => Found::Nothing,
        Some(_) if matches!(c, CONTINUATION | CONTINUATION_WIDE) => Found::Continuation,
        Some(shapes) => shapes.sequences.get(&c).map_or(Found::Nothing, |s| Found::Sequence(Arc::clone(s))),
    }
}

impl Known {
    /// A face's stand-ins, and the count of what all of them keep.
    fn shapes(&mut self, face: &str) -> Option<(&mut Shapes, &mut usize)> {
        if !self.names.contains_key(face) {
            // (Those that are no font are remembered too, as far as the memory has a bound.)
            if self.names.len() >= 4 * MOST_FACES {
                return None;
            }
            let made = self.open(face);
            self.names.insert(face.to_string(), made);
        }
        Some((self.shapes.get_mut((*self.names.get(face)?)?)?, &mut self.kept))
    }

    fn open(&mut self, face: &str) -> Option<usize> {
        let (path, index) = split_face(face);
        let file = (std::fs::canonicalize(&path).ok()?, index);
        if let Some(&at) = self.files.get(&file) {
            return Some(at);
        }
        if self.shapes.len() >= MOST_FACES {
            return None;
        }
        let font = mac::font(&path, index, SHAPED)?;
        self.shapes.push(Shapes {
            font,
            stand_ins: HashMap::new(),
            sequences: HashMap::new(),
            tails: HashMap::new(),
            next: FIRST,
            next_wide: FIRST_WIDE,
        });
        self.files.insert(file, self.shapes.len() - 1);
        Some(self.shapes.len() - 1)
    }
}

impl Shapes {
    /// The stand-in of a cluster, None when it is drawn as its characters are.
    fn stand_in(&mut self, units: &[u16], kept: &mut usize) -> Option<u32> {
        let characters: Vec<u32> = code_points(units).take(MOST_CHARACTERS + 1).collect();
        if characters.len() > MOST_CHARACTERS {
            return None;
        }
        if let Some(&made) = self.stand_ins.get(&characters) {
            return Some(made).filter(|&made| made != 0);
        }
        if *kept >= MOST_KEPT {
            return None;
        }
        *kept += 16 + characters.len();
        let made = shape(&self.font, units, &characters).and_then(|sequence| {
            let made = if sequence.first < 0x10000 {
                self.next_narrow()?
            } else {
                let made = Some(self.next_wide).filter(|&made| made <= LAST_WIDE)?;
                self.next_wide += 1;
                made
            };
            *kept += 16 + sequence.glyphs.len();
            self.sequences.insert(made, Arc::new(sequence));
            Some(made)
        });
        self.stand_ins.insert(characters, made.unwrap_or(0));
        made
    }

    /// A free character of the BMP's private use. (An icon font draws characters of its own there: those stay its icons.)
    fn next_narrow(&mut self) -> Option<u32> {
        while self.next >= LAST {
            let made = self.next;
            self.next -= 1;
            if mac::glyph(&self.font, made) == 0 {
                return Some(made);
            }
        }
        None
    }

    /// The continuation that ends a ligature's stand-in.
    fn tail(&mut self, made: u32) -> u32 {
        if let Some(&tail) = self.tails.get(&made) {
            return tail;
        }
        let own = self.next_narrow();
        if let Some(own) = own {
            // (It draws nothing and takes no room.)
            let nothing = Sequence { first: own, glyphs: Vec::new(), places: Vec::new(), advance: 0.0 };
            self.sequences.insert(own, Arc::new(nothing));
        }
        let tail = own.unwrap_or(CONTINUATION);
        self.tails.insert(made, tail);
        tail
    }
}

/// Whether a cluster may become other glyphs than its characters' own: a flag, a joined sequence, a skin tone, a keycap, a
/// variation sequence, a flag of tags, a letter and the marks its font places (combining diacritics, Indic, Thai, Lao,
/// Tibetan, Myanmar and Khmer).
fn may_shape(cluster: &Cluster) -> bool {
    let joins = |c| {
        matches!(c, 0x200D | 0x20E3 | 0xFE00..=0xFE0F | 0xE0020..=0xE007F | 0xE0100..=0xE01EF)
            || matches!(c, 0x0300..=0x036F | 0x0900..=0x0DFF | 0x0E31..=0x0E4E | 0x0EB1..=0x0ECE | 0x0F00..=0x109F | 0x1780..=0x17FF)
            || is_tone(c)
    };
    cluster.count > 1 && (cluster.sequence || code_points(cluster.units).any(joins))
}

/// Whether two fonts are one face. CFEqual tells apart the font a line was asked in and its runs' own once AppKit is loaded
/// (Apple Color Emoji), so their names and glyph counts are compared.
fn same_face(a: Ref, b: Ref) -> bool {
    // SAFETY: two live fonts.
    unsafe {
        if mac::CFEqual(a, b) != 0 {
            return true;
        }
        let (Some(first), Some(second)) = (Cf::of(CTFontCopyPostScriptName(a)), Cf::of(CTFontCopyPostScriptName(b))) else {
            return false;
        };
        mac::CFEqual(first.get(), second.get()) != 0 && mac::CTFontGetGlyphCount(a) == mac::CTFontGetGlyphCount(b)
    }
}

/// A cluster as CoreText sets it in a face. None when that is its characters' own glyphs at their own advances (there is
/// nothing to stand in for), or when the face alone does not set it.
fn shape(font: &Cf, units: &[u16], characters: &[u32]) -> Option<Sequence> {
    let mut hidden = Vec::with_capacity(units.len());
    let (mut own, mut own_advance) = (Vec::new(), 0.0f64);
    for &c in characters {
        let ignorable = default_ignorable(c);
        hidden.extend(std::iter::repeat_n(ignorable, if c >= 0x10000 { 2 } else { 1 }));
        if !ignorable {
            let glyph = mac::glyph(font, c);
            own.push(glyph);
            // SAFETY: a live font and one glyph.
            own_advance += unsafe { CTFontGetAdvancesForGlyphs(font.get(), 1, &raw const glyph, std::ptr::null_mut(), 1) };
        }
    }
    let mut sequence = Sequence { first: *characters.first()?, glyphs: Vec::new(), places: Vec::new(), advance: 0.0 };
    let em = SHAPED as f32;
    // SAFETY: objects held through the calls; each array has a run's count.
    unsafe {
        let string = Cf::of(CFStringCreateWithCharacters(null(), units.as_ptr(), units.len() as isize))?;
        let attributes = mac::dictionary(&[(kCTFontAttributeName, font.get())])?;
        let attributed = Cf::of(CFAttributedStringCreate(null(), string.get(), attributes.get()))?;
        let line = Cf::of(CTLineCreateWithAttributedString(attributed.get()))?;
        let runs = CTLineGetGlyphRuns(line.get());
        let (mut pen, mut moved) = (0.0f64, false);
        for run in (0..mac::CFArrayGetCount(runs)).map(|i| mac::CFArrayGetValueAtIndex(runs, i)) {
            let used = mac::CFDictionaryGetValue(CTRunGetAttributes(run), kCTFontAttributeName);
            if used.is_null() || !same_face(used, font.get()) {
                // A character of it from another font: drawn as its characters are.
                return None;
            }
            let count = usize::try_from(CTRunGetGlyphCount(run)).ok()?;
            let (mut glyphs, mut indices) = (vec![0u16; count], vec![0isize; count]);
            let (mut advances, mut positions) = (vec![Pair::default(); count], vec![Pair::default(); count]);
            let all = || Range { from: 0, length: 0 };
            CTRunGetGlyphs(run, all(), glyphs.as_mut_ptr());
            CTRunGetAdvances(run, all(), advances.as_mut_ptr());
            CTRunGetPositions(run, all(), positions.as_mut_ptr());
            CTRunGetStringIndices(run, all(), indices.as_mut_ptr());
            for (((&glyph, advance), at), &index) in glyphs.iter().zip(&advances).zip(&positions).zip(&indices) {
                let ems = advance.x as f32 / em;
                let ignored = usize::try_from(index).is_ok_and(|index| hidden.get(index) == Some(&true));
                if !matches!(glyph, 0 | 0xFFFF) && !(ems == 0.0 && ignored) {
                    moved |= (at.x - pen).abs() > 1e-4 * SHAPED || at.y.abs() > 1e-4 * SHAPED;
                    sequence.glyphs.push(glyph);
                    // (From the pen: what is before it and the glyph's own offset, as the engine adds them up.)
                    let x = (sequence.advance + (at.x - pen) as f32 / em).into();
                    sequence.places.push(Pair { x, y: f64::from(at.y as f32 / em) });
                }
                sequence.advance += ems;
                pen += advance.x;
            }
        }
        let same = sequence.glyphs == own && !moved && (f64::from(sequence.advance * em) - own_advance).abs() < 0.5;
        (!same).then_some(sequence)
    }
}

/// A cluster's stand-in, then a continuation for each of its other characters; how many units were written.
fn write(units: &[u16], made: u32, out: &mut [u16]) -> Option<usize> {
    let mut at = put(made, out)?;
    for c in code_points(units).skip(1) {
        at += put(if c >= 0x10000 { CONTINUATION_WIDE } else { CONTINUATION }, out.get_mut(at..)?)?;
    }
    Some(at)
}

/// The face and the two texts of a C caller, the second written with the first.
///
/// # Safety
/// `text` and `out` are null or have `length` units, `face` is null or ends with a NUL.
unsafe fn read<'a>(
    face: *const c_char,
    text: *const u16,
    length: i32,
    out: *mut u16,
) -> Option<(&'a str, &'a [u16], &'a mut [u16])> {
    // SAFETY: as the caller says.
    unsafe {
        let units = text::units(text, length)?;
        if out.is_null() {
            return None;
        }
        out.copy_from(text, units.len());
        let face = if face.is_null() { "" } else { CStr::from_ptr(face).to_str().ok()? };
        (!face.is_empty()).then(|| (face, units, std::slice::from_raw_parts_mut(out, units.len())))
    }
}

/// `clusters::ShapeFn`: each cluster of a text that its face shapes, replaced by its stand-in; how many were.
pub unsafe extern "C" fn shape_clusters(face: *const c_char, text: *const u16, length: i32, out: *mut u16) -> i32 {
    catch_unwind(|| {
        // SAFETY: the page engine's arrays, as `ShapeFn` says.
        let Some((face, units, out)) = (unsafe { read(face, text, length, out) }) else { return 0 };
        let mut known = None;
        let (mut at, mut replaced) = (0, 0);
        for cluster in clusters(units) {
            if may_shape(&cluster) {
                let known = known.get_or_insert_with(self::known);
                let Some((shapes, kept)) = known.shapes(face) else { return 0 };
                if let Some(made) = shapes.stand_in(cluster.units, kept)
                    && out.get_mut(at..).and_then(|out| write(cluster.units, made, out)).is_some()
                {
                    replaced += 1;
                }
            }
            at += cluster.units.len();
        }
        replaced
    })
    .unwrap_or(0)
}

/// `clusters::ShapeFn` of `install_sequence`: a whole text as one stand-in, 1 when its face draws it as other glyphs than its
/// letters'.
pub unsafe extern "C" fn shape_sequence(face: *const c_char, text: *const u16, length: i32, out: *mut u16) -> i32 {
    catch_unwind(|| {
        // SAFETY: the page engine's arrays, as `ShapeFn` says.
        let Some((face, units, out)) = (unsafe { read(face, text, length, out) }) else { return 0 };
        if units.len() > MOST_CHARACTERS || code_points(units).nth(1).is_none() {
            return 0;
        }
        let mut known = known();
        let Some((shapes, kept)) = known.shapes(face) else { return 0 };
        let Some(made) = shapes.stand_in(units, kept) else { return 0 };
        if write(units, made, out).is_none() {
            return 0;
        }
        if code_points(units).last().is_some_and(|last| last < 0x10000)
            && let (Some(last), Ok(tail)) = (out.last_mut(), u16::try_from(shapes.tail(made)))
        {
            *last = tail;
        }
        1
    })
    .unwrap_or(0)
}

/// `clusters::AdvanceFn`: the advance in ems of a stand-in, 0 for a continuation; 1 when the character is either.
pub unsafe extern "C" fn cluster_advance(face: *const c_char, codepoint: u32, em: *mut f32) -> i32 {
    // SAFETY: null or a NUL-terminated name.
    let face = if face.is_null() { "" } else { unsafe { CStr::from_ptr(face) }.to_str().unwrap_or("") };
    let (is, advance) = catch_unwind(|| match find(face, codepoint) {
        Found::Nothing => (0, 0.0),
        Found::Continuation => (1, 0.0),
        Found::Sequence(sequence) => (1, sequence.advance),
    })
    .unwrap_or((0, 0.0));
    if !em.is_null() {
        // SAFETY: the caller's number.
        unsafe { em.write(advance) };
    }
    is
}
