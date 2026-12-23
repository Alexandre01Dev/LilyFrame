//! The font each character of a text is drawn in when its own face lacks it, on Linux and wherever no system is asked: the
//! families its page names, then a short list of those distributions install, each from the font folders the page engine
//! reads. (fontconfig, which knows them all, is a library of the system's we do not link to.)

use std::collections::HashMap;
use std::ffi::{CStr, c_char};
use std::panic::catch_unwind;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use lilyframe_truetype::{Fractional, TrueType, split_face};

use super::sfnt::{full_name, offset_at, u16_at, u32_at};
use super::text::{self, Cluster, clusters, draws_nothing, han_of, is_cjk};

/// The families looked in, in order, for what neither the text's face nor its page's have.
const USUAL: &[&str] = &[
    "noto sans",
    "dejavu sans",
    "liberation sans",
    "noto sans arabic",
    "noto naskh arabic",
    "noto sans hebrew",
    "noto sans thai",
    "noto sans devanagari",
    "noto sans bengali",
    "noto sans tamil",
    "noto sans armenian",
    "noto sans georgian",
    "noto sans ethiopic",
    "noto sans khmer",
    "noto sans myanmar",
    "noto sans symbols",
    "noto sans symbols 2",
    "noto sans symbols2",
    "noto sans math",
    "roboto",
    "ubuntu",
    "cantarell",
    "freesans",
    "symbola",
    "unifont",
];
/// Those of Han, kana and Hangul, a language's own first.
const CJK: &[(&str, &[&str])] = &[
    ("ja", &["noto sans cjk jp", "ipagothic", "takaogothic", "vl gothic"]),
    ("ko", &["noto sans cjk kr", "nanumgothic", "unbatang"]),
    ("hant", &["noto sans cjk tc", "noto sans cjk hk", "ar pl uming tw"]),
    ("hans", &["noto sans cjk sc", "wenquanyi micro hei", "wenquanyi zen hei", "droid sans fallback", "source han sans sc"]),
];
const EMOJI: &[&str] = &["noto color emoji", "twemoji", "twitter color emoji", "apple color emoji"];

/// How many faces' characters are kept at once: at least as many as one character may be looked for in (the families above and
/// `MOST_LISTED`, each in two styles). With fewer, each character of a text that no font has would read them all again.
const MOST_FACES: usize = 160;
/// The most families of a list looked in, among those there are.
const MOST_LISTED: usize = 32;
const _: () = {
    let (mut families, mut i) = (MOST_LISTED + USUAL.len() + EMOJI.len(), 0);
    while i < CJK.len() {
        families += CJK[i].1.len();
        i += 1;
    }
    // (And the text's own face.)
    assert!(2 * families < MOST_FACES);
};

type Characters = TrueType<Fractional>;

/// The faces of some folders, by their full names in lower case as the page engine keys them, each with its file
/// ("path#index" for a collection's).
pub fn faces_of(folders: &[String]) -> HashMap<String, String> {
    let mut faces = HashMap::new();
    for folder in folders {
        read_folder(Path::new(folder), 0, &mut faces);
    }
    faces
}

fn read_folder(folder: &Path, depth: u32, faces: &mut HashMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    // (In a fixed order, whatever order the folder lists them in: the same faces win on every run.)
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if depth < 4 {
                read_folder(&path, depth + 1, faces);
            }
            continue;
        }
        let kind = path.extension().and_then(|kind| kind.to_str()).unwrap_or("").to_ascii_lowercase();
        if matches!(kind.as_str(), "ttf" | "otf" | "ttc" | "otc")
            && let Some(path) = path.to_str()
        {
            for (index, name) in names_of(path).into_iter().enumerate() {
                let Some(name) = name else { continue };
                let file = if matches!(kind.as_str(), "ttc" | "otc") { format!("{path}#{index}") } else { path.to_string() };
                faces.entry(name.to_lowercase()).or_insert(file);
            }
        }
    }
}

/// The full names of a font file's faces, its directories and its name tables alone being read.
fn names_of(path: &str) -> Vec<Option<String>> {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else { return Vec::new() };
    let mut read = |at: usize, count: usize| -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(at as u64)).ok()?;
        // (Of a table that says it is longer than the file, what there is.)
        Read::by_ref(&mut file).take(count.min(1 << 20) as u64).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    };
    let mut starts = vec![0];
    if let Some(head) = read(0, 12 + 4 * 64).filter(|head| head.starts_with(b"ttcf")) {
        let count = offset_at(&head, 8).unwrap_or(0).min(64);
        starts = (0..count).filter_map(|i| offset_at(&head, 12 + 4 * i)).collect();
    }
    let mut name = |start: usize| -> Option<String> {
        let head = read(start, 12)?;
        let records = read(start + 12, 16 * usize::from(u16_at(&head, 4)?))?;
        let record = records.as_chunks::<16>().0.iter().find(|record| record.starts_with(b"name"))?;
        full_name(&read(offset_at(record, 8)?, usize::try_from(u32_at(record, 12)?).ok()?)?)
    };
    starts.into_iter().map(&mut name).collect()
}

/// The folders the page engine reads (the compiler's `site::read_faces`).
fn folders() -> Vec<String> {
    let home = std::env::var("HOME").ok().filter(|home| !home.is_empty());
    let own: &[&str] = if cfg!(target_os = "android") { &["fonts"] } else { &[".local/share/fonts", ".fonts"] };
    let shared: &[&str] = if cfg!(target_os = "android") {
        &["/system/fonts", "/product/fonts"]
    } else {
        &["/usr/local/share/fonts", "/usr/share/fonts"]
    };
    let own = home.iter().flat_map(|home| own.iter().map(move |folder| format!("{home}/{folder}")));
    own.chain(shared.iter().map(|folder| (*folder).to_string())).collect()
}

/// What a text is asked with, beside its characters.
pub struct Asked<'a> {
    pub face: &'a str,
    pub families: Vec<&'a str>,
    pub bold: bool,
    pub italic: bool,
    pub locale: &'a str,
}

pub struct Fallback {
    faces: HashMap<String, String>,
    /// The characters of the files looked in, None for one that cannot be read.
    characters: HashMap<String, Option<Arc<Characters>>>,
}

impl Fallback {
    pub fn new(faces: HashMap<String, String>) -> Fallback {
        Fallback { faces, characters: HashMap::new() }
    }

    fn characters(&mut self, file: &str) -> Option<Arc<Characters>> {
        if let Some(known) = self.characters.get(file) {
            return known.clone();
        }
        if self.characters.len() >= MOST_FACES {
            self.characters.clear();
        }
        // (`load` reads the file's tables of characters and measures, not its outlines.)
        let (path, _) = split_face(file);
        let readable = std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= lilyframe_truetype::MAX_FONT_FILE);
        let made = if readable { Characters::load(file).map(Arc::new) } else { None };
        self.characters.insert(file.to_string(), made.clone());
        made
    }

    /// The faces of a family, named in lower case, that a text may be drawn in: the one in its style, then the plain one.
    fn styles(name: &str, asked: &Asked) -> [String; 2] {
        let style = match (asked.bold, asked.italic) {
            (true, true) => " bold italic",
            (true, false) => " bold",
            (false, true) => " italic",
            (false, false) => "",
        };
        [format!("{name}{style}"), name.to_string()]
    }

    /// The face of a family that draws a cluster, in the text's style when it has it.
    fn family(&mut self, name: &str, asked: &Asked, cluster: &Cluster) -> Option<String> {
        Self::styles(name, asked).into_iter().find(|face| {
            let Some(file) = self.faces.get(face).cloned() else { return false };
            self.characters(&file).is_some_and(|font| covers(&font, cluster))
        })
    }

    /// `listed`: the text's own families that are there, in lower case.
    fn choose(&mut self, asked: &Asked, listed: &[String], cluster: &Cluster) -> Option<String> {
        for name in listed {
            if let Some(found) = self.family(name, asked, cluster) {
                return Some(found);
            }
        }
        // (An icon of the page's own fonts: no other font is asked for one.)
        if matches!(cluster.first, 0xE000..=0xF8FF | 0xF0000..) {
            return None;
        }
        let han = han_of(asked.locale);
        let cjk = is_cjk(cluster.first).then(|| {
            let own = CJK.iter().filter(move |(locale, _)| *locale == han);
            own.chain(CJK.iter().filter(move |(locale, _)| *locale != han)).flat_map(|(_, families)| families.iter())
        });
        let emoji = if cluster.in_colors() { EMOJI } else { &[] };
        let usual = emoji.iter().chain(cjk.into_iter().flatten()).chain(USUAL).chain(EMOJI);
        usual.copied().find_map(|name| self.family(name, asked, cluster))
    }

    /// The runs of a text, each with the face it is drawn in; empty, its own.
    pub fn runs(&mut self, asked: &Asked, text: &[u16]) -> Vec<(usize, String)> {
        let mut runs: Vec<(usize, String)> = Vec::new();
        let Some(own) = self.characters(asked.face) else { return vec![(text.len(), String::new())] };
        let there = |name: &String| Self::styles(name, asked).iter().any(|face| self.faces.contains_key(face));
        let listed: Vec<String> = asked.families.iter().map(|name| name.to_lowercase()).filter(there).take(MOST_LISTED).collect();
        // (Each looked for once: a long text may be in a script no font has.)
        let mut chosen: HashMap<&[u16], String> = HashMap::new();
        for cluster in clusters(text) {
            let lacks = !draws_nothing(cluster.first) && !covers(&own, &cluster);
            let family = if lacks {
                let made = || self.choose(asked, &listed, &cluster).unwrap_or_default();
                chosen.entry(cluster.units).or_insert_with(made).clone()
            } else {
                String::new()
            };
            match runs.last_mut() {
                Some((length, last)) if *last == family => *length += cluster.units.len(),
                _ => runs.push((cluster.units.len(), family)),
            }
        }
        runs
    }
}

fn covers(font: &Characters, cluster: &Cluster) -> bool {
    cluster.drawn().all(|c| font.glyph(c).is_some())
}

/// `font_fallback::RunsFn`: the runs of a text by the font that draws them, from the page engine's own request.
#[cfg_attr(test, allow(dead_code))]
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
    static FALLBACK: LazyLock<Mutex<Fallback>> = LazyLock::new(|| Mutex::new(Fallback::new(faces_of(&folders()))));
    catch_unwind(|| {
        // SAFETY: null or NUL-terminated strings, and the page engine's arrays, as `RunsFn` says.
        unsafe {
            let read = |s: *const c_char| if s.is_null() { "" } else { CStr::from_ptr(s).to_str().unwrap_or("") };
            let Some(text) = text::units(text, length).filter(|_| !lengths.is_null() && most > 0) else { return 0 };
            let asked = Asked {
                face: read(face),
                families: text::families(read(families)),
                bold: weight >= 600,
                italic: italic != 0,
                locale: read(locale),
            };
            let runs = FALLBACK.lock().unwrap_or_else(PoisonError::into_inner).runs(&asked, text);
            text::write_runs(&runs, lengths, most, names, room)
        }
    })
    .unwrap_or(0)
}
