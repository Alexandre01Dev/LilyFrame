//! Emoji sequences as their face shapes them, for a core that sets text a code point at a time (the C# host's
//! `LilyClusters`).
//!
//! Edge shapes text with HarfBuzz. A ZWJ sequence (a family), an emoji with its skin tone, a keycap or a variation
//! sequence therefore becomes the glyphs its face's GSUB makes of it. In Segoe UI Emoji at 16 px, a family is four glyphs
//! 20.05 px wide, where each person alone is 21.97 px, and 👏🏾 is one glyph.
//!
//! The engine shapes each such cluster with DirectWrite (`font_shape_clusters`, FrogEngine-CPP lf-emoji-sequences). It
//! replaces the cluster's first code point with a private-use stand-in of the same UTF-16 length, whose advance is the
//! cluster's (`font_cluster_advance`), and its other code points with continuations that take no room. The glyph it
//! draws for the stand-in is the whole shaped cluster. The core is given that text.
//!
//! FrogLight installs the two exports from its Engine.dll. A host that rasterizes complete UTF-16 sequences can opt
//! into the thread-local emoji table instead. Without either feature, texts are set as they are.

use std::collections::HashMap;
use std::ffi::{CString, c_char};
use std::sync::{Mutex, OnceLock};

pub(crate) mod emoji;

/// Select a local emoji font for this FrogLight process at startup. The default keeps the operating
/// system's fallback. A collection can be addressed as path#index, just like the engine's face files.
pub fn set_emoji_font(choice: &str) -> Result<(), String> {
    if choice == "system" {
        return if crate::font_fallback::emoji_file().is_none() { Ok(()) } else { Err("emoji font already selected".into()) };
    }
    let (path, index) = crate::truetype::split_face(choice);
    let absolute = std::path::absolute(&path).map_err(|e| e.to_string())?;
    let name = absolute.to_str().ok_or("expected a UTF-8 font file name")?;
    if !crate::files::local_font_file(name) || !absolute.is_file() {
        return Err("expected system or a local font file".into());
    }
    let file = if path == choice { name.to_owned() } else { format!("{name}#{index}") };
    crate::font_fallback::install_emoji(file, emoji::desktop_sequence)
}

/// `font_shape_clusters(face file, text, length, out)`: the number of clusters replaced.
pub type ShapeFn = unsafe extern "C" fn(*const c_char, *const u16, i32, *mut u16) -> i32;
/// `font_cluster_advance(face file, code point, em)`: 1 for a stand-in or a continuation.
pub type AdvanceFn = unsafe extern "C" fn(*const c_char, u32, *mut f32) -> i32;

struct Engine {
    shape: ShapeFn,
    advance: AdvanceFn,
}

static ENGINE: OnceLock<Option<Engine>> = OnceLock::new();
/// `font_shape_sequence(face file, text, length, out)`: 1 when the whole text is one stand-in (an engine without it draws
/// each letter by itself).
static SEQUENCE: OnceLock<ShapeFn> = OnceLock::new();
/// Of a face's file and a sequence, what stands for it; None where the face draws its letters as they are.
type Sequences = HashMap<String, HashMap<String, Option<String>>>;
static SEQUENCES: OnceLock<Mutex<Sequences>> = OnceLock::new();
/// Of a face's file, the glyph of each of its ligatures by its first character, which the letter before it kerns with, and
/// by its last (true), which kerns with the letter after.
type Glyphs = HashMap<String, HashMap<u32, (u32, bool)>>;
static GLYPHS: OnceLock<Mutex<Glyphs>> = OnceLock::new();
static SHAPES: OnceLock<Mutex<HashMap<(String, String), String>>> = OnceLock::new();

/// The engine's exports (FrogLight, when it loads its Engine.dll); the first call counts (true: this one).
pub fn install(shape: Option<ShapeFn>, advance: Option<AdvanceFn>) -> bool {
    ENGINE
        .set(match (shape, advance) {
            (Some(shape), Some(advance)) => Some(Engine { shape, advance }),
            _ => None,
        })
        .is_ok()
}

/// The engine's shaping of one sequence (`joined`), when it has it.
pub fn install_sequence(shape: Option<ShapeFn>) {
    if let Some(shape) = shape {
        let _ = SEQUENCE.set(shape);
    }
}

/// Whether the engine draws several letters as one glyph (`joined`).
pub fn joins() -> bool {
    SEQUENCE.get().is_some() && engine().is_some()
}

/// `text` with the letters its face draws as one glyph replaced by a stand-in and continuations, as an emoji sequence is
/// (`shaped`): `groups` are where they are and their glyphs (`TrueType::joined`), in characters.
pub fn joined(file: &str, text: &str, groups: &[(usize, usize, u16)]) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for &(from, count, glyph) in groups {
        let Some(sequence) = characters.get(from..from + count).filter(|_| from >= at) else { continue };
        out.extend(&characters[at..from]);
        let sequence: String = sequence.iter().collect();
        match standing_for(file, &sequence) {
            Some(one) => {
                if glyph > 0
                    && let (Some(first), Some(last)) = (one.chars().next(), one.chars().last())
                    && let Ok(mut glyphs) = GLYPHS.get_or_init(Default::default).lock()
                {
                    let of = glyphs.entry(file.to_owned()).or_default();
                    of.insert(first as u32, (u32::from(glyph), false));
                    // (An engine that gives every sequence the same continuation says nothing by it.)
                    if last != '\u{F8FE}' && last != '\u{10FFFD}' {
                        of.insert(last as u32, (u32::from(glyph), true));
                    }
                }
                out.push_str(&one);
            }
            None => out.push_str(&sequence),
        }
        at = from + count;
    }
    out.extend(&characters[at..]);
    out
}

/// The glyph of the ligature a character begins, or ends (true), in the face of `file`.
pub fn glyph_of(file: &str, codepoint: u32) -> Option<(u32, bool)> {
    if !matches!(codepoint, 0xE000..=0xF8FD | 0x10_0000..) {
        return None;
    }
    GLYPHS.get()?.lock().ok()?.get(file)?.get(&codepoint).copied()
}

fn standing_for(file: &str, sequence: &str) -> Option<String> {
    let shape = SEQUENCE.get()?;
    let mut known = SEQUENCES.get_or_init(Default::default).lock().ok()?;
    if let Some(found) = known.get(file).and_then(|of| of.get(sequence)) {
        return found.clone();
    }
    let face = CString::new(file).ok()?;
    let units: Vec<u16> = sequence.encode_utf16().collect();
    let mut out = vec![0u16; units.len()];
    // SAFETY: both arrays are `units.len()` long and live through the call.
    let one = unsafe { shape(face.as_ptr(), units.as_ptr(), units.len() as i32, out.as_mut_ptr()) } == 1;
    let found = if one { String::from_utf16(&out).ok() } else { None };
    known.entry(file.to_owned()).or_default().insert(sequence.to_owned(), found.clone());
    found
}

/// Whether a character of the core's text only goes on with the sequence the one before it stands for, in the face of
/// `file`.
pub fn continues(file: &str, c: char) -> bool {
    advance(file, c as u32, 1.0) == Some(0.0)
}

fn engine() -> Option<&'static Engine> {
    ENGINE.get().and_then(|e| e.as_ref())
}

/// Whether a text may hold a sequence its face shapes: a joiner, a keycap, a variation selector, a skin tone, a tag or
/// an ideographic variation selector (most texts have none, and the engine is not asked). As the C# `MayShape`.
///
/// On macOS also a flag's letters, and the scripts whose marks and conjuncts CoreText places (combining marks, Indic,
/// Thai, Lao, Tibetan, Myanmar and Khmer): set a code point at a time, Thonburi draws a dotted circle under each mark.
pub fn may_shape(text: &str) -> bool {
    let mut before = 0;
    text.chars().any(|c| {
        let c = c as u32;
        // (A joiner between two letters joins nothing: the engine would make one cluster of them, which no line breaks in.)
        let joined = std::mem::replace(&mut before, c) == 0x200D && matches!(c, 0x203C..=0x3299 | 0x1F000..);
        joined || matches!(c, 0x20E3 | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0xE0000..=0xE03FF)
            || (0x1F1E6..=0x1F1FF).contains(&c) && emoji::enabled()
            || cfg!(target_os = "macos")
                && matches!(c, 0x0300..=0x036F | 0x0900..=0x0DFF | 0x0E31..=0x0E4E | 0x0EB1..=0x0ECE | 0x0F00..=0x109F | 0x1780..=0x17FF | 0x1F1E6..=0x1F1FF)
    })
}

/// `text` as the core is given it in the face of `file` (a font file, "path#index" for a face of a collection): its emoji
/// sequences replaced by their stand-ins; the text itself when it has none or no engine shapes.
pub fn shaped(file: &str, text: &str) -> String {
    if emoji::enabled() {
        return emoji::shaped(file, text);
    }
    let Some(engine) = engine() else { return text.to_owned() };
    if file.is_empty() || !may_shape(text) {
        return text.to_owned();
    }
    let shapes = SHAPES.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (file.to_owned(), text.to_owned());
    if let Some(s) = shapes.lock().ok().and_then(|m| m.get(&key).cloned()) {
        return s;
    }
    let Ok(face) = CString::new(file) else { return text.to_owned() };
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = vec![0u16; units.len()];
    // SAFETY: both arrays are `units.len()` long and live through the call.
    let replaced = unsafe { (engine.shape)(face.as_ptr(), units.as_ptr(), units.len() as i32, out.as_mut_ptr()) };
    let result = if replaced > 0 { String::from_utf16(&out).unwrap_or_else(|_| text.to_owned()) } else { text.to_owned() };
    if let Ok(mut m) = shapes.lock() {
        m.insert(key, result.clone());
    }
    result
}

/// The advance of a stand-in (its cluster's) or a continuation (0) of the face of `file` at `size` pixels; `None` for any
/// other code point.
pub fn advance(file: &str, codepoint: u32, size: f64) -> Option<f64> {
    if emoji::enabled() {
        return emoji::lookup(file, codepoint, |units| if units.is_empty() { 0.0 } else { size });
    }
    let engine = engine()?;
    if file.is_empty() || !matches!(codepoint, 0xE000..=0xF8FF | 0x100000..) {
        return None;
    }
    let face = CString::new(file).ok()?;
    let mut em = 0f32;
    // SAFETY: the out pointer is valid.
    let is = unsafe { (engine.advance)(face.as_ptr(), codepoint, &mut em) };
    (is != 0).then(|| {
        if cfg!(target_os = "macos") && file.contains("Apple Color Emoji") {
            lilyframe_truetype::emoji_advance(f64::from(em), size)
        } else {
            f64::from(em) * size
        }
    })
}
