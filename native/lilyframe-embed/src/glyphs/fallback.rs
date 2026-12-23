//! The font each character of a text is drawn in when the text's own face lacks it, on macOS: FrogEngine's
//! `font_fallback_runs` (engine_font_mac.cpp), which chooses as Chromium does (font_fallback_iterator.cc, font_cache_mac.mm):
//!   1. the face the text is set in, then the other families of its font-family list;
//!   2. an emoji in its emoji presentation: Apple Color Emoji;
//!   3. the locale's font for Han, kana and Hangul;
//!   4. CoreText's choice from the face the text is set in, in the text's weight and slant.
//!
//! The page engine opens a fallback face by its name, from the font files of the four folders it reads. Some of CoreText's
//! answers are not there: the system font's own companions (hidden faces) and PingFang, in a private framework. The visible
//! face CoreText gives a Helvetica text stands for the former, Hiragino Sans GB and Heiti TC for PingFang (which the
//! compiler then names its stand-ins).

use std::collections::HashMap;
use std::ffi::{CStr, c_char};
use std::panic::catch_unwind;
use std::ptr::null;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use lilyframe_truetype::split_face;

use super::mac::{self, COLORED, Cf, Ref};
use super::sfnt;
use super::text::{self, Cluster, clusters, draws_nothing, han_of, is_cjk, script};

#[repr(C)]
struct Range {
    from: isize,
    length: isize,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithBytes(a: Ref, bytes: *const u8, length: isize, encoding: u32, external: u8) -> Ref;
    fn CFStringCreateWithCharacters(a: Ref, units: *const u16, count: isize) -> Ref;
    fn CFStringGetLength(s: Ref) -> isize;
    fn CFStringGetCharacters(s: Ref, range: Range, out: *mut u16);
    fn CFSetCreate(a: Ref, values: *const Ref, count: isize, callbacks: Ref) -> Ref;
    fn CFURLGetFileSystemRepresentation(url: Ref, resolve: u8, out: *mut u8, room: isize) -> u8;
    static kCFTypeSetCallBacks: u8;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontFamilyNameAttribute: Ref;
    static kCTFontURLAttribute: Ref;
    fn CTFontCopyAttribute(f: Ref, name: Ref) -> Ref;
    fn CTFontCopyPostScriptName(f: Ref) -> Ref;
    fn CTFontCopyFamilyName(f: Ref) -> Ref;
    fn CTFontCreateCopyWithSymbolicTraits(f: Ref, size: f64, matrix: Ref, traits: u32, mask: u32) -> Ref;
    fn CTFontCreateForString(f: Ref, string: Ref, range: Range) -> Ref;
    fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, language: Ref) -> Ref;
    fn CTFontCreateWithName(name: Ref, size: f64, matrix: Ref) -> Ref;
    fn CTFontDescriptorCreateMatchingFontDescriptor(d: Ref, mandatory: Ref) -> Ref;
}

/// The size CoreText is asked at: its choice of a face does not hang on it.
const ASKED: f64 = 16.0;
/// kCTFontTraitItalic and kCTFontTraitBold.
const ITALIC: u32 = 1;
const BOLD: u32 = 2;

/// The faces a locale's Han, kana and Hangul are drawn in, sans-serif then serif, regular then bold: Chromium's settings per
/// script on macOS, PingFang by the nearest face the page engine can open.
const CJK: [(&str, [&str; 2], [&str; 2]); 4] = [
    ("ja", ["HiraKakuProN-W3", "HiraKakuProN-W6"], ["HiraMinProN-W3", "HiraMinProN-W6"]),
    ("ko", ["AppleSDGothicNeo-Regular", "AppleSDGothicNeo-Bold"], ["AppleMyungjo", "AppleMyungjo"]),
    ("hans", ["HiraginoSansGB-W3", "HiraginoSansGB-W6"], ["STSongti-SC-Regular", "STSongti-SC-Bold"]),
    ("hant", ["STHeitiTC-Light", "STHeitiTC-Medium"], ["STSongti-TC-Regular", "STSongti-TC-Bold"]),
];

/// What is remembered: characters' fonts (a long page in several scripts has some thousands), then faces and families. A page
/// names what it likes: past these all are forgotten, and asked again.
const MOST_ANSWERS: usize = 16384;
/// The most bytes of what they are kept under.
const MOST_ANSWERED: usize = 8 << 20;
const MOST_NAMES: usize = 1024;

fn string(s: &str) -> Option<Cf> {
    // SAFETY: the bytes are read during the call (kCFStringEncodingUTF8).
    unsafe { Cf::of(CFStringCreateWithBytes(null(), s.as_ptr(), isize::try_from(s.len()).ok()?, 0x0800_0100, 0)) }
}

fn text_of(s: Option<Cf>) -> String {
    let Some(s) = s else { return String::new() };
    // SAFETY: a live string, and room for its length.
    unsafe {
        let length = CFStringGetLength(s.get());
        let mut units = vec![0u16; usize::try_from(length).unwrap_or(0)];
        CFStringGetCharacters(s.get(), Range { from: 0, length }, units.as_mut_ptr());
        String::from_utf16_lossy(&units)
    }
}

fn post_script_name(font: &Cf) -> String {
    // SAFETY: a live font.
    text_of(unsafe { Cf::of(CTFontCopyPostScriptName(font.get())) })
}

/// The name the page engine opens a face by; None for a hidden face, or a file it does not read.
fn openable_name(font: &Cf) -> Option<String> {
    let mut path = [0u8; 1024];
    // SAFETY: a live font, whose attribute is a URL; the path is written with its NUL within the room given.
    let found = unsafe {
        let url = Cf::of(CTFontCopyAttribute(font.get(), kCTFontURLAttribute))?;
        CFURLGetFileSystemRepresentation(url.get(), 1, path.as_mut_ptr(), 1024)
    };
    let path = CStr::from_bytes_until_nul(&path).ok().filter(|_| found != 0)?.to_str().ok()?;
    let (folder, file) = path.rsplit_once('/')?;
    let kind = file.rsplit_once('.')?.1.to_ascii_lowercase();
    let own = || std::env::var("HOME").is_ok_and(|home| !home.is_empty() && folder == format!("{home}/Library/Fonts"));
    let system = ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/Library/Fonts"].contains(&folder);
    if !matches!(kind.as_str(), "ttf" | "otf" | "ttc" | "otc") || !(system || own()) {
        return None;
    }
    sfnt::full_name(&mac::table(font, b"name", usize::MAX))
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Style {
    bold: bool,
    italic: bool,
}

/// `font` in the style asked for, when its family has it: both, else the weight alone.
fn styled(font: Cf, style: Style) -> Cf {
    let bold = if style.bold { BOLD } else { 0 };
    // SAFETY: a live font.
    let have = unsafe { mac::CTFontGetSymbolicTraits(font.get()) } & (BOLD | ITALIC);
    for want in [bold | if style.italic { ITALIC } else { 0 }, bold] {
        if have == want {
            return font;
        }
        // SAFETY: a live font.
        if let Some(made) = unsafe { Cf::of(CTFontCreateCopyWithSymbolicTraits(font.get(), 0.0, null(), want, BOLD | ITALIC)) } {
            return made;
        }
    }
    font
}

/// An installed family's face; None when CoreText would give another family's.
fn family_face(family: &str, style: Style) -> Option<Cf> {
    let name = string(family)?;
    // SAFETY: objects held through the calls.
    let font = unsafe {
        let asked = mac::dictionary(&[(kCTFontFamilyNameAttribute, name.get())])?;
        let asked = Cf::of(mac::CTFontDescriptorCreateWithAttributes(asked.get()))?;
        let mandatory =
            Cf::of(CFSetCreate(null(), &raw const kCTFontFamilyNameAttribute, 1, (&raw const kCFTypeSetCallBacks).cast()))?;
        let found = Cf::of(CTFontDescriptorCreateMatchingFontDescriptor(asked.get(), mandatory.get()))?;
        Cf::of(mac::CTFontCreateWithFontDescriptor(found.get(), ASKED, null()))?
    };
    Some(styled(font, style))
}

/// A face by its PostScript name; None when CoreText would give another.
fn named_face(name: &str) -> Option<Cf> {
    let asked = string(name)?;
    // SAFETY: a live string.
    let font = unsafe { Cf::of(CTFontCreateWithName(asked.get(), ASKED, null())) }?;
    post_script_name(&font).eq_ignore_ascii_case(name).then_some(font)
}

/// CoreText's own fallback for a cluster from a face; None for its last resort (no font has it).
fn system_fallback(base: &Cf, cluster: &Cluster, style: Style) -> Option<Cf> {
    let length = isize::try_from(cluster.units.len()).ok()?;
    // SAFETY: a live font, and a string made of the cluster's units.
    let found = unsafe {
        let string = Cf::of(CFStringCreateWithCharacters(null(), cluster.units.as_ptr(), length))?;
        Cf::of(CTFontCreateForString(base.get(), string.get(), Range { from: 0, length }))?
    };
    if mac::glyph(&found, cluster.first) == 0 || post_script_name(&found).contains("LastResort") {
        return None;
    }
    let wanted = styled(found.clone(), style);
    Some(if mac::glyph(&wanted, cluster.first) != 0 { wanted } else { found })
}

/// Whether a face draws a cluster: every character of it that draws; in colours or not as its variation selector asks.
fn covers(font: &Cf, cluster: &Cluster) -> bool {
    // SAFETY: a live font.
    let colored = unsafe { mac::CTFontGetSymbolicTraits(font.get()) } & COLORED != 0;
    if (cluster.as_emoji && !colored) || (cluster.as_text && colored) {
        return false;
    }
    cluster.drawn().all(|c| mac::glyph(font, c) != 0)
}

/// The face a text is set in, from its file; and the one CoreText is asked from: Helvetica in the text's weight for the
/// system font (whose own fallbacks are hidden faces) and for a file CoreText does not open.
struct Base {
    face: Option<Cf>,
    asked: Option<Cf>,
}

/// A face the page engine can open, by its name.
struct Named {
    face: Cf,
    name: String,
}

/// The face a cluster its own face lacks is drawn in (no name when none the page engine can open has it), and when it was the
/// system that chose, its choice and what draws it: the choice itself, or the visible face that stands for a hidden one.
struct Answer {
    name: String,
    chosen: Option<(Cf, Cf)>,
}

impl Answer {
    fn listed(name: &str) -> Answer {
        Answer { name: name.to_string(), chosen: None }
    }

    fn system(name: &str, chosen: &Cf, drawn: &Cf) -> Answer {
        Answer { name: name.to_string(), chosen: Some((chosen.clone(), drawn.clone())) }
    }

    fn has(&self, cluster: &Cluster) -> bool {
        self.chosen.as_ref().is_some_and(|(chosen, drawn)| covers(chosen, cluster) && covers(drawn, cluster))
    }
}

/// What a text is asked with, beside its characters.
struct Asked<'a> {
    face: &'a str,
    style: Style,
    families: Vec<&'a str>,
    han: &'static str,
}

impl Asked<'_> {
    fn key(&self) -> String {
        let Style { bold, italic } = self.style;
        format!("{}\n{bold}{italic}{}\n{}", self.face, self.han, self.families.join("\n"))
    }
}

#[derive(Default)]
struct Fallback {
    bases: HashMap<(String, Style), Arc<Base>>,
    families: HashMap<(String, Style), Option<Arc<Named>>>,
    /// The number of what a text is asked with (`Asked::key`): a list of families may be long, and is not to be copied for
    /// each character of a text.
    lists: HashMap<String, u64>,
    /// Never one given before, so that an answer kept is of the list it says.
    next: u64,
    /// By a list's number and a cluster's code points.
    answers: HashMap<(u64, Vec<u32>), Arc<Answer>>,
    /// The bytes of the keys of both.
    answered: usize,
}

impl Fallback {
    /// Forgets the faces there are too many of, between two texts.
    fn trim(&mut self) {
        if self.bases.len() + self.families.len() >= MOST_NAMES {
            self.bases.clear();
            self.families.clear();
        }
    }

    fn base(&mut self, face: &str, style: Style) -> Arc<Base> {
        let key = (face.to_string(), style);
        if let Some(known) = self.bases.get(&key) {
            return Arc::clone(known);
        }
        let (path, index) = split_face(face);
        let own = if path.is_empty() { None } else { mac::font(&path, index, ASKED) };
        let asked = match &own {
            Some(own) if !post_script_name(own).starts_with('.') => Some(styled(own.clone(), style)),
            _ => family_face("Helvetica", style),
        };
        let made = Arc::new(Base { face: own, asked });
        self.bases.insert(key, Arc::clone(&made));
        made
    }

    /// One of the list's families, when it draws a cluster. The names the page engine gives the system font and Menlo itself
    /// (`site::add_stand_ins`) are its own.
    fn family(&mut self, name: &str, style: Style, cluster: &Cluster) -> Option<Arc<Named>> {
        let key = (name.to_ascii_lowercase(), style);
        let known = match self.families.get(&key) {
            Some(known) => known.clone(),
            None => {
                let made = match key.0.as_str() {
                    // SAFETY: kCTFontUIFontSystem, in no language.
                    "system-ui" | "-apple-system" | "blinkmacsystemfont" | "segoe ui" => unsafe {
                        Cf::of(CTFontCreateUIFontForLanguage(2, ASKED, null())).map(|face| Named { face, name: key.0.clone() })
                    },
                    "consolas" => family_face("Menlo", style).map(|face| Named { face, name: key.0.clone() }),
                    _ => family_face(name, style).and_then(|face| Some(Named { name: openable_name(&face)?, face })),
                };
                self.families.entry(key).or_insert(made.map(Arc::new)).clone()
            }
        };
        known.filter(|named| covers(&named.face, cluster))
    }

    /// The face of a writing of Han, when it draws a cluster.
    fn cjk(&mut self, han: &str, serif: bool, style: Style, cluster: &Cluster) -> Option<Arc<Named>> {
        let (_, sans, serifs) = CJK.iter().find(|(own, ..)| *own == han)?;
        let name = if serif { serifs } else { sans }[usize::from(style.bold)];
        // (Kept with the families: a face's PostScript name is none of them in lower case.)
        let key = (name.to_string(), Style::default());
        let known = self.families.entry(key).or_insert_with(|| {
            let face = named_face(name)?;
            Some(Arc::new(Named { name: openable_name(&face)?, face }))
        });
        known.clone().filter(|named| covers(&named.face, cluster))
    }

    /// Forgets the answers there are too many of. (The text being read keeps its list's number, which no other will have.)
    fn forget(&mut self) {
        if self.answers.len() >= MOST_ANSWERS || self.answered >= MOST_ANSWERED {
            self.answers.clear();
            self.lists.clear();
            self.answered = 0;
        }
    }

    /// The number of what a text is asked with.
    fn list(&mut self, asked: &Asked) -> u64 {
        let key = asked.key();
        if let Some(&known) = self.lists.get(&key) {
            return known;
        }
        self.forget();
        self.next += 1;
        self.answered += key.len() + size_of::<(String, u64)>();
        self.lists.insert(key, self.next);
        self.next
    }

    /// The answer for a cluster of a text whose `asked` has the number `list`.
    fn answer(&mut self, asked: &Asked, list: u64, cluster: &Cluster) -> Arc<Answer> {
        let key = (list, text::code_points(cluster.units).collect::<Vec<u32>>());
        if let Some(known) = self.answers.get(&key) {
            return Arc::clone(known);
        }
        let made = Arc::new(self.choose(asked, cluster));
        self.forget();
        self.answered += size_of_val(key.1.as_slice()) + size_of_val(&key);
        self.answers.insert(key, Arc::clone(&made));
        made
    }

    fn choose(&mut self, asked: &Asked, cluster: &Cluster) -> Answer {
        let (c, style) = (cluster.first, asked.style);
        // 1. The rest of the font-family list.
        for name in &asked.families {
            if let Some(found) = self.family(name, style, cluster) {
                return Answer::listed(&found.name);
            }
        }
        // 2. An emoji presentation.
        if cluster.in_colors()
            && let Some(found) = self.family("Apple Color Emoji", Style::default(), cluster)
        {
            return Answer::listed(&found.name);
        }
        // A character of the private use is an icon of the page's own fonts: no other font is asked for one, nor for one that
        // is no character (Blink's FontCache::FallbackFontForCharacter; Helvetica would draw U+F002 as "fl").
        if matches!(c, 0xE000..=0xF8FF | 0xF0000.. | 0xFDD0..=0xFDEF) || c & 0xFFFE == 0xFFFE {
            return Answer::listed("");
        }
        let base = self.base(asked.face, style);
        let answer = base.asked.as_ref().and_then(|font| system_fallback(font, cluster, style));
        // SAFETY: a live font.
        let family = text_of(answer.as_ref().and_then(|font| unsafe { Cf::of(CTFontCopyFamilyName(font.get())) }));
        let of = |names: &[&str]| names.iter().any(|name| family.contains(name));
        // 3. The locale's Han, kana and Hangul: a serif face where CoreText answers a serif text with one.
        let serif = of(&["Songti", "Mincho", "Myungjo"]);
        if is_cjk(c)
            && !asked.han.is_empty()
            && let Some(found) = self.cjk(asked.han, serif, style, cluster)
        {
            return Answer::system(&found.name, &found.face, &found.face);
        }
        // 4. CoreText's choice, or the visible face that stands for it.
        if let Some(answer) = &answer {
            if let Some(name) = openable_name(answer) {
                return Answer::system(&name, answer, answer);
            }
            if of(&["PingFang"])
                && let Some(found) = self.cjk(if of(&["TC", "HK", "MO"]) { "hant" } else { "hans" }, serif, style, cluster)
            {
                return Answer::system(&found.name, answer, &found.face);
            }
            if of(&["Hebrew"])
                && let Some(found) = self.family("Arial Hebrew", style, cluster)
            {
                return Answer::system(&found.name, answer, &found.face);
            }
        }
        for stand in ["Helvetica", "Times"] {
            let other = family_face(stand, style).and_then(|base| system_fallback(&base, cluster, style));
            if let Some(other) = other
                && let Some(name) = openable_name(&other)
            {
                return Answer::system(&name, &other, &other);
            }
        }
        for stand in ["system-ui", "Hiragino Sans GB", "Arial Unicode MS", "Apple Symbols", "STIX Two Math"] {
            if let Some(found) = self.family(stand, style, cluster) {
                return Answer::system(&found.name, &found.face, &found.face);
            }
        }
        Answer::listed("")
    }

    /// The runs of a text, each with the family it is drawn in; empty, its own face.
    fn runs(&mut self, asked: &Asked, text: &[u16]) -> Vec<(usize, String)> {
        self.trim();
        let (base, list) = (self.base(asked.face, asked.style), self.list(asked));
        let mut pieces: Vec<(Cluster, String)> = Vec::new();
        // The clusters of the part being read that only a font of the system's can draw.
        let mut left: Vec<usize> = Vec::new();
        let (mut part, mut colors) = (0, false);
        for cluster in clusters(text) {
            let own = script(cluster.first);
            if cluster.in_colors() != colors || (own != 0 && part != 0 && own != part) {
                self.share(asked, list, &mut pieces, &mut left);
                (part, colors) = (0, cluster.in_colors());
            }
            if own != 0 {
                part = own;
            }
            let mut family = String::new();
            if let Some(face) = &base.face
                && !draws_nothing(cluster.first)
                && !covers(face, &cluster)
            {
                let alone = self.answer(asked, list, &cluster);
                if alone.chosen.is_some() {
                    left.push(pieces.len());
                } else {
                    family.clone_from(&alone.name);
                }
            }
            pieces.push((cluster, family));
        }
        self.share(asked, list, &mut pieces, &mut left);
        let mut runs: Vec<(usize, String)> = Vec::new();
        for (cluster, family) in pieces {
            match runs.last_mut() {
                Some((length, last)) if *last == family => *length += cluster.units.len(),
                _ => runs.push((cluster.units.len(), family)),
            }
        }
        runs
    }

    /// Gives the clusters left of a part of the text in one script their fonts. The system is asked for one character's,
    /// which is tried on all the others before the system is asked again (Blink's HarfBuzzShaper,
    /// `UniqueSystemFontForHintList`): the arrow of "☯ ⇦" is drawn in the yin-yang's face, alone it has another. It is the
    /// first character left, or when that one is of no script the first of a script (`ChooseHintIndex`): the kana of "〚あ"
    /// is drawn in the face it has alone, not in the bracket's.
    fn share(&mut self, asked: &Asked, list: u64, pieces: &mut [(Cluster, String)], left: &mut Vec<usize>) {
        left.sort_by_key(|&at| pieces.get(at).is_none_or(|(cluster, _)| script(cluster.first) == 0));
        let mut drawn = vec![false; left.len()];
        let mut tried: Vec<Arc<Answer>> = Vec::new();
        for first in 0..left.len() {
            if drawn[first] {
                continue;
            }
            let Some((cluster, family)) = pieces.get_mut(left[first]) else { continue };
            let answer = self.answer(asked, list, cluster);
            family.clone_from(&answer.name);
            // (Each font once: a long text of characters no font has costs one look at each.)
            if tried.iter().any(|known| known.name == answer.name) {
                continue;
            }
            for next in first + 1..left.len() {
                if !drawn[next]
                    && let Some((cluster, family)) = pieces.get_mut(left[next])
                    && answer.has(cluster)
                {
                    family.clone_from(&answer.name);
                    drawn[next] = true;
                }
            }
            tried.push(answer);
        }
        left.clear();
    }
}

/// `font_fallback::RunsFn`: the runs of a text by the font that draws them, from the page engine's own request.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn runs(
    text: *const u16,
    length: i32,
    face: *const c_char,
    families: *const c_char,
    _first: *const c_char,
    weight: i32,
    italic: i32,
    _monospace: i32,
    locale: *const c_char,
    lengths: *mut i32,
    names: *mut u8,
    room: i32,
    most: i32,
) -> i32 {
    static FALLBACK: LazyLock<Mutex<Fallback>> = LazyLock::new(Mutex::default);
    catch_unwind(|| {
        // SAFETY: null or NUL-terminated strings, and the page engine's arrays, as `RunsFn` says.
        unsafe {
            let read = |s: *const c_char| if s.is_null() { "" } else { CStr::from_ptr(s).to_str().unwrap_or("") };
            let Some(text) = text::units(text, length).filter(|_| !lengths.is_null() && most > 0) else { return 0 };
            let asked = Asked {
                face: read(face),
                style: Style { bold: weight >= 600, italic: italic != 0 },
                families: text::families(read(families)),
                han: han_of(read(locale)),
            };
            let runs = FALLBACK.lock().unwrap_or_else(PoisonError::into_inner).runs(&asked, text);
            text::write_runs(&runs, lengths, most, names, room)
        }
    })
    .unwrap_or(0)
}
