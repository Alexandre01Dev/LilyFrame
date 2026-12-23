//! A text cut where its font may change: characters with their marks, emoji with what joins them. The rules are
//! FrogEngine's (engine_font_mac.cpp), which are Chromium's.

/// The UTF-16 text of a C caller; None for no text.
///
/// # Safety
/// `text` is null or has `length` units that live as long as the slice is used.
pub unsafe fn units<'a>(text: *const u16, length: i32) -> Option<&'a [u16]> {
    let length = usize::try_from(length).ok().filter(|&length| length > 0)?;
    // SAFETY: as the caller says.
    if text.is_null() { None } else { Some(unsafe { std::slice::from_raw_parts(text, length) }) }
}

/// The families of a list, one a line: no more than are worth looking in, and none longer than fonts' names are (a page writes
/// what it likes there).
pub fn families(list: &str) -> Vec<&str> {
    const MOST: usize = 256;
    const LONGEST: usize = 256;
    list.split('\n').filter(|name| (1..=LONGEST).contains(&name.len())).take(MOST).collect()
}

/// The code points of a UTF-16 text; half a pair is itself.
pub fn code_points(text: &[u16]) -> impl Iterator<Item = u32> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        let (c, units) = code_point(text, at)?;
        at += units;
        Some(c)
    })
}

/// The code point at a place of a text, and its units.
fn code_point(text: &[u16], at: usize) -> Option<(u32, usize)> {
    let first = u32::from(*text.get(at)?);
    if (0xD800..0xDC00).contains(&first)
        && let Some(second @ 0xDC00..=0xDFFF) = text.get(at + 1).map(|&unit| u32::from(unit))
    {
        return Some((0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00), 2));
    }
    Some((first, 1))
}

/// Puts a code point in UTF-16; None where it does not fit.
#[cfg(target_os = "macos")]
pub fn put(c: u32, out: &mut [u16]) -> Option<usize> {
    if let Ok(c) = u16::try_from(c) {
        *out.first_mut()? = c;
        return Some(1);
    }
    let [high, low] = out.get_mut(..2)? else { return None };
    let c = c.checked_sub(0x10000).filter(|c| *c < 0x10_0000)?;
    (*high, *low) = (0xD800 + (c >> 10) as u16, 0xDC00 + (c & 0x3FF) as u16);
    Some(2)
}

/// The system's ICU, which knows the characters of its own version of Unicode: its emoji are of the same.
#[cfg(target_os = "macos")]
mod icu {
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::sync::OnceLock;

    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    type Binary = unsafe extern "C" fn(i32, i32) -> i8;
    type Kind = unsafe extern "C" fn(i32) -> i8;

    /// UCHAR_EMOJI and UCHAR_EMOJI_PRESENTATION.
    pub const EMOJI: i32 = 57;
    pub const EMOJI_PRESENTATION: i32 = 58;

    pub struct Icu {
        binary: Option<Binary>,
        kind: Option<Kind>,
    }

    pub fn icu() -> &'static Icu {
        static ICU: OnceLock<Icu> = OnceLock::new();
        ICU.get_or_init(|| {
            // SAFETY: NUL-terminated names; the library stays loaded; the two functions' types are ICU's (uchar.h).
            let mut icu = unsafe {
                // RTLD_LAZY | RTLD_LOCAL.
                let library = dlopen(c"/usr/lib/libicucore.dylib".as_ptr(), 1 | 4);
                let find = |name: &CStr| if library.is_null() { library } else { dlsym(library, name.as_ptr()) };
                let (binary, kind) = (find(c"u_hasBinaryProperty"), find(c"u_charType"));
                Icu {
                    binary: (!binary.is_null()).then(|| std::mem::transmute::<*mut c_void, Binary>(binary)),
                    kind: (!kind.is_null()).then(|| std::mem::transmute::<*mut c_void, Kind>(kind)),
                }
            };
            // The two properties' numbers, checked on characters whose answers are known.
            let known = [
                (0x1F600, EMOJI, true),
                (0x41, EMOJI, false),
                (0x231A, EMOJI_PRESENTATION, true),
                (0x2764, EMOJI_PRESENTATION, false),
            ];
            if known.iter().any(|&(c, property, is)| icu.has(c, property) != Some(is)) {
                icu.binary = None;
            }
            icu
        })
    }

    impl Icu {
        pub fn has(&self, c: u32, property: i32) -> Option<bool> {
            // SAFETY: any number may be asked.
            self.binary.map(|f| unsafe { f(c.cast_signed(), property) } != 0)
        }

        /// The character's general category (UCharCategory).
        pub fn kind(&self, c: u32) -> Option<i8> {
            // SAFETY: any number may be asked.
            self.kind.map(|f| unsafe { f(c.cast_signed()) })
        }
    }
}

/// Emoji, among them those that are signs until a variation selector asks for their colours.
fn is_emoji(c: u32) -> bool {
    #[cfg(target_os = "macos")]
    if let Some(is) = icu::icu().has(c, icu::EMOJI) {
        return is;
    }
    is_emoji_presentation(c)
        || matches!(c, 0x23 | 0x2A | 0x30..=0x39 | 0xA9 | 0xAE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x2194..=0x21AA | 0x2328..=0x23FA)
        || matches!(c, 0x24C2 | 0x25AA..=0x25FE | 0x2600..=0x27BF | 0x2934..=0x2935 | 0x2B05..=0x2B07 | 0x3030 | 0x303D | 0x3297 | 0x3299)
        || (0x1F000..0x1FB00).contains(&c)
}

/// Emoji drawn in colours where nothing says otherwise.
pub fn is_emoji_presentation(c: u32) -> bool {
    #[cfg(target_os = "macos")]
    if let Some(is) = icu::icu().has(c, icu::EMOJI_PRESENTATION) {
        return is;
    }
    is_emoji_presentation_listed(c)
}

/// `Emoji_Presentation` of Unicode 16, for a system without ICU.
pub fn is_emoji_presentation_listed(c: u32) -> bool {
    matches!(c, 0x231A..=0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE | 0x2614..=0x2615 | 0x2648..=0x2653)
        || matches!(c, 0x267F | 0x2693 | 0x26A1 | 0x26AA..=0x26AB | 0x26BD..=0x26BE | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA)
        || matches!(c, 0x26F2..=0x26F3 | 0x26F5 | 0x26FA | 0x26FD | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E)
        || matches!(c, 0x2753..=0x2755 | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55)
        || matches!(c, 0x1F004 | 0x1F0CF | 0x1F18E | 0x1F191..=0x1F19A | 0x1F1E6..=0x1F1FF | 0x1F201 | 0x1F21A | 0x1F22F)
        || matches!(c, 0x1F232..=0x1F236 | 0x1F238..=0x1F23A | 0x1F250..=0x1F251 | 0x1F300..=0x1F320 | 0x1F32D..=0x1F335)
        || matches!(c, 0x1F337..=0x1F37C | 0x1F37E..=0x1F393 | 0x1F3A0..=0x1F3CA | 0x1F3CF..=0x1F3D3 | 0x1F3E0..=0x1F3F0 | 0x1F3F4)
        || matches!(c, 0x1F3F8..=0x1F43E | 0x1F440 | 0x1F442..=0x1F4FC | 0x1F4FF..=0x1F53D | 0x1F54B..=0x1F54E | 0x1F550..=0x1F567)
        || matches!(c, 0x1F57A | 0x1F595..=0x1F596 | 0x1F5A4 | 0x1F5FB..=0x1F64F | 0x1F680..=0x1F6C5 | 0x1F6CC | 0x1F6D0..=0x1F6D2)
        || matches!(c, 0x1F6D5..=0x1F6D7 | 0x1F6DC..=0x1F6DF | 0x1F6EB..=0x1F6EC | 0x1F6F4..=0x1F6FC | 0x1F7E0..=0x1F7EB | 0x1F7F0)
        || matches!(c, 0x1F90C..=0x1F93A | 0x1F93C..=0x1F945 | 0x1F947..=0x1F9FF | 0x1FA70..=0x1FA7C | 0x1FA80..=0x1FA89)
        || matches!(c, 0x1FA8F..=0x1FAC6 | 0x1FACE..=0x1FADC | 0x1FADF..=0x1FAE9 | 0x1FAF0..=0x1FAF8)
}

fn is_regional(c: u32) -> bool {
    (0x1F1E6..=0x1F1FF).contains(&c)
}

pub fn is_tone(c: u32) -> bool {
    (0x1F3FB..=0x1F3FF).contains(&c)
}

/// The Indic scripts, Khmer and Myanmar: the sign that ends a letter without its vowel, joined with the letter after it.
fn is_virama(c: u32) -> bool {
    matches!(c, 0x094D | 0x09CD | 0x0A4D | 0x0ACD | 0x0B4D | 0x0C4D | 0x0CCD | 0x0D4D | 0x1039 | 0x17D2)
}

/// A combining mark: one that does not advance, one that surrounds its letter, one with its own room.
fn is_mark(c: u32) -> bool {
    #[cfg(target_os = "macos")]
    if let Some(kind) = icu::icu().kind(c) {
        return matches!(kind, 6..=8);
    }
    // (Without ICU: the marks of the scripts most written.)
    matches!(c, 0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x05BF | 0x05C1..=0x05C2 | 0x05C4..=0x05C5 | 0x0610..=0x061A)
        || matches!(c, 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7..=0x06E8 | 0x06EA..=0x06ED)
        || matches!(c, 0x0E31 | 0x0E34..=0x0E3A | 0x0E47..=0x0E4E | 0x0EB1 | 0x0EB4..=0x0EBC | 0x0EC8..=0x0ECE | 0x0F71..=0x0F84)
        || (0x0900..=0x0DFF).contains(&c) && matches!(c & 0x7F, 0x00..=0x03 | 0x3C | 0x3E..=0x4D | 0x51..=0x57 | 0x62..=0x63)
        || matches!(c, 0x102B..=0x103E | 0x17B4..=0x17D3 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0x302A..=0x302F)
        || matches!(c, 0x3099..=0x309A | 0xFE20..=0xFE2F)
}

/// A letter that is not of two cases (Lo).
fn is_other_letter(c: u32) -> bool {
    #[cfg(target_os = "macos")]
    if let Some(kind) = icu::icu().kind(c) {
        return kind == 5;
    }
    char::from_u32(c).is_some_and(char::is_alphabetic) && !is_mark(c)
}

/// Marks, variation selectors, joiners and pieces of emoji, which belong to the character before them: drawn in its font.
fn joins_previous(c: u32) -> bool {
    matches!(c, 0xFE00..=0xFE0F | 0xE0100..=0xE01EF | 0x200D | 0x20E3 | 0xE0020..=0xE007F)
        || is_tone(c)
        // Thai's and Lao's AM: a mark over the letter before it, and a letter.
        || matches!(c, 0x0E33 | 0x0EB3)
        || is_mark(c)
}

/// Characters that stay in the text's own face whether it has them or not: spaces, ends of lines and marks of direction.
pub fn draws_nothing(c: u32) -> bool {
    matches!(c, 0 | 0x09 | 0x0A | 0x0D | 0x20 | 0xA0 | 0xAD | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2064 | 0xFEFF)
}

fn is_han(c: u32) -> bool {
    matches!(c, 0x2E80..=0x2FDF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

/// Written in one font with Han: kana, bopomofo, Hangul, their punctuation and the full-width forms.
pub fn is_cjk(c: u32) -> bool {
    is_han(c)
        || matches!(c, 0x1100..=0x11FF | 0x3000..=0x33FF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF)
}

/// The script a character is written in, by its block; 0 for what is written in any (signs, digits, marks). Only whether two
/// differ is asked: Chromium shapes a text a script at a time.
#[cfg(target_os = "macos")]
pub fn script(c: u32) -> u32 {
    const LATIN: u32 = 1;
    const BY_BLOCK: u32 = 12;
    match c {
        0x41..=0x5A | 0x61..=0x7A | 0xAA | 0xBA | 0xC0..=0xD6 | 0xD8..=0xF6 | 0xF8..=0x2B8 => LATIN,
        0..=0x36F | 0x964..=0x965 | 0x1AB0..=0x1AFF | 0x1CD0..=0x1CFF | 0x1DC0..=0x1DFF => 0,
        0x370..=0x3FF | 0x1F00..=0x1FFF => 2,
        0x400..=0x52F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => 3,
        0x60C | 0x61B | 0x61F | 0x640 | 0x64B..=0x655 => 0,
        0x600..=0x6FF | 0x750..=0x77F | 0x870..=0x8FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE => 4,
        0x10A0..=0x10FF | 0x1C90..=0x1CBF | 0x2D00..=0x2D2F => 8,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xFFA0..=0xFFDC => 5,
        0x1200..=0x139F | 0x2D80..=0x2DDF | 0xAB00..=0xAB2F => 9,
        0x13A0..=0x13FF | 0xAB70..=0xABBF => 10,
        0x1400..=0x167F | 0x18B0..=0x18FF => 11,
        0x1D00..=0x1DBF | 0x1E00..=0x1EFF | 0x2160..=0x2188 | 0x2C60..=0x2C7F | 0xA720..=0xA7FF | 0xAB30..=0xAB6F => LATIN,
        0xFB00..=0xFB06 | 0xFF21..=0xFF3A | 0xFF41..=0xFF5A => LATIN,
        0x2800..=0x28FF => BY_BLOCK + (c >> 8),
        0x2000..=0x2BFF | 0x2E00..=0x2E7F | 0x3000..=0x3004 | 0x3008..=0x3020 | 0x302A..=0x3037 | 0x303C..=0x303F => 0,
        _ if is_han(c) => 6,
        0x3005..=0x3007 | 0x3021..=0x3029 | 0x3038..=0x303B => 6,
        0x3099..=0x309C | 0x30A0 | 0x30FB..=0x30FC | 0xFF70 | 0xFF9E..=0xFF9F => 0,
        // (The two kana are one to Blink's ScriptRunIterator.)
        0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9D => 7,
        0x3190..=0x319F | 0x31C0..=0x31EF | 0x3200..=0x33FF | 0x4DC0..=0x4DFF | 0xE000..=0xF8FF | 0xFE00..=0xFE6F => 0,
        0xFEFF..=0xFFFF | 0x1D000..=0x1FBFF | 0xE0000.. => 0,
        _ => BY_BLOCK + (c >> 7),
    }
}

/// A character and what joins it: marks, variation selectors, a joiner and the emoji after it, skin tones, tags, a flag's
/// second letter.
#[derive(Clone, Copy)]
pub struct Cluster<'a> {
    /// Its UTF-16.
    pub units: &'a [u16],
    pub first: u32,
    /// How many code points it has.
    pub count: usize,
    /// An emoji of several characters.
    pub sequence: bool,
    /// A text or an emoji presentation asked for by a variation selector.
    pub as_text: bool,
    pub as_emoji: bool,
}

impl<'a> Cluster<'a> {
    /// The one that starts at `at`; None at the text's end.
    pub fn at(text: &'a [u16], at: usize) -> Option<Cluster<'a>> {
        let (first, mut end) = code_point(text, at)?;
        end += at;
        let mut cluster = Cluster { units: &[], first, count: 1, sequence: false, as_text: false, as_emoji: false };
        let mut last = first;
        while let Some((c, units)) = code_point(text, end) {
            if is_regional(first) && is_regional(c) && cluster.count == 1 {
                cluster.sequence = true;
            } else if joins_previous(c) || (is_virama(last) && c >> 7 == last >> 7 && is_other_letter(c)) {
                cluster.as_emoji |= c == 0xFE0F;
                cluster.as_text |= c == 0xFE0E;
                cluster.sequence |= is_tone(c) || (c == 0x20E3 && cluster.as_emoji);
            } else {
                break;
            }
            last = c;
            end += units;
            cluster.count += 1;
            if c == 0x200D
                && let Some((joined, units)) = code_point(text, end)
            {
                last = joined;
                end += units;
                cluster.count += 1;
                cluster.sequence = true;
            }
        }
        cluster.units = text.get(at..end)?;
        Some(cluster)
    }

    /// Whether it is drawn as an emoji in colours.
    pub fn in_colors(&self) -> bool {
        let shown = is_emoji_presentation(self.first) || (self.sequence && (is_emoji(self.first) || is_regional(self.first)));
        self.as_emoji || (!self.as_text && shown && !(is_tone(self.first) && !self.sequence))
    }

    /// Its code points that must have a glyph in the font it is drawn in: the first, and those that draw.
    pub fn drawn(&self) -> impl Iterator<Item = u32> + '_ {
        code_points(self.units).enumerate().filter(|&(i, c)| i == 0 || !lilyframe_truetype::default_ignorable(c)).map(|(_, c)| c)
    }
}

/// The clusters of a text.
pub fn clusters(text: &[u16]) -> impl Iterator<Item = Cluster<'_>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let cluster = Cluster::at(text, at)?;
        at += cluster.units.len();
        Some(cluster)
    })
}

/// The locale's writing of Han: "ja", "ko", "hant", "hans", or empty when it says nothing of it.
pub fn han_of(locale: &str) -> &'static str {
    let l = locale.to_ascii_lowercase().replace('_', "-");
    let is = |p: &str| l.strip_prefix(p).is_some_and(|rest| rest.is_empty() || rest.starts_with('-'));
    if is("ja") {
        "ja"
    } else if is("ko") {
        "ko"
    } else if !is("zh") {
        ""
    } else if ["-hant", "-tw", "-hk", "-mo"].iter().any(|region| l.contains(region)) {
        "hant"
    } else {
        "hans"
    }
}

/// Runs of a text by family, written as the page engine reads them (its `fallback::RunsFn`): the runs' lengths, then the
/// families one a line, empty for the text's own face. Returns how many.
///
/// # Safety
/// `lengths` has room for `most` numbers and `names` for `room` bytes, or is null.
pub unsafe fn write_runs(runs: &[(usize, String)], lengths: *mut i32, most: i32, names: *mut u8, room: i32) -> i32 {
    let most = usize::try_from(most).unwrap_or(0);
    let count = runs.len().min(most);
    let mut families = String::new();
    let room = if names.is_null() { 0 } else { usize::try_from(room).unwrap_or(0) };
    let mut full = false;
    for (i, (length, family)) in runs.iter().take(count).enumerate() {
        // More runs than room: the rest in the last one's face.
        let length = if i + 1 == count { runs[i..].iter().map(|(length, _)| length).sum() } else { *length };
        // SAFETY: `i` is under `most`.
        unsafe { lengths.add(i).write(i32::try_from(length).unwrap_or(i32::MAX)) };
        // (Once one does not fit, none after it is written: each is read by its line.)
        full |= families.len() + family.len() + 2 > room;
        if !full {
            families.push_str(family);
            families.push('\n');
        }
    }
    if room > 0 {
        // SAFETY: with the NUL that ends them, the names are within `room`.
        unsafe {
            names.copy_from_nonoverlapping(families.as_ptr(), families.len());
            names.add(families.len()).write(0);
        }
    }
    i32::try_from(count).unwrap_or(0)
}
