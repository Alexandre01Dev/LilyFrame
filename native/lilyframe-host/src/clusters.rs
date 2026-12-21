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
//! FrogLight installs the two exports from its Engine.dll. Without them (another host, an older engine), texts are set
//! as they are.

use std::collections::HashMap;
use std::ffi::{CString, c_char};
use std::sync::{Mutex, OnceLock};

/// `font_shape_clusters(face file, text, length, out)`: the number of clusters replaced.
pub type ShapeFn = unsafe extern "C" fn(*const c_char, *const u16, i32, *mut u16) -> i32;
/// `font_cluster_advance(face file, code point, em)`: 1 for a stand-in or a continuation.
pub type AdvanceFn = unsafe extern "C" fn(*const c_char, u32, *mut f32) -> i32;

struct Engine {
    shape: ShapeFn,
    advance: AdvanceFn,
}

static ENGINE: OnceLock<Option<Engine>> = OnceLock::new();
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

fn engine() -> Option<&'static Engine> {
    ENGINE.get().and_then(|e| e.as_ref())
}

/// Whether a text may hold a sequence its face shapes: a joiner, a keycap, a variation selector, a skin tone, a tag or
/// an ideographic variation selector (most texts have none, and the engine is not asked). As the C# `MayShape`.
///
/// On macOS also a flag's letters, and the scripts whose marks and conjuncts CoreText places (combining marks, Indic,
/// Thai, Lao, Tibetan, Myanmar and Khmer): set a code point at a time, Thonburi draws a dotted circle under each mark.
pub fn may_shape(text: &str) -> bool {
    text.chars().any(|c| {
        let c = c as u32;
        matches!(c, 0x200D | 0x20E3 | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF | 0xE0000..=0xE03FF)
            || cfg!(target_os = "macos")
                && matches!(c, 0x0300..=0x036F | 0x0900..=0x0DFF | 0x0E31..=0x0E4E | 0x0EB1..=0x0ECE | 0x0F00..=0x109F | 0x1780..=0x17FF | 0x1F1E6..=0x1F1FF)
    })
}

/// `text` as the core is given it in the face of `file` (a font file, "path#index" for a face of a collection): its emoji
/// sequences replaced by their stand-ins; the text itself when it has none or no engine shapes.
pub fn shaped(file: &str, text: &str) -> String {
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
    let engine = engine()?;
    if file.is_empty() || !matches!(codepoint, 0xE000..=0xF8FF | 0x100000..) {
        return None;
    }
    let face = CString::new(file).ok()?;
    let mut em = 0f32;
    // SAFETY: the out pointer is valid.
    let is = unsafe { (engine.advance)(face.as_ptr(), codepoint, &mut em) };
    (is != 0).then(|| f64::from(em) * size)
}
