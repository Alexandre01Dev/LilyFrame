//! Font fallback by character, as Edge 158 picks fonts on Windows (the C# host's `LilyFontFallback`).
//!
//! The choice is the engine's: FrogEngine's `font_fallback_runs` (Chromium's Windows fallback over DirectWrite and the
//! system's ICU, 2040/2040 the same family as Edge's own answers). This is what the compiler asks it with
//! (`CompileOptions::font_fallback`), the families Edge gives CSS's generic families and its standard font per script,
//! and the binding to the engine: installed by the host that loaded it (FrogLight), else loaded from `FROG_ENGINE`.

use std::rc::Rc;
use std::sync::OnceLock;

/// An application-selected face. The name belongs to the host, independent of a site's @font-face rules.
pub const EMOJI_FACE: &str = "lilyframe emoji override";

struct EmojiFont {
    file: String,
    font: lilyframe_truetype::TrueType<lilyframe_truetype::Edge>,
    sequence: fn(&str, char) -> (usize, bool),
}

static EMOJI: OnceLock<EmojiFont> = OnceLock::new();

/// Called once at startup by a host opting into a custom emoji face. The callback gives the byte length
/// and presentation of the next sequence. Ordinary runs still go through the engine's full font selection.
pub fn install_emoji(file: String, sequence: fn(&str, char) -> (usize, bool)) -> Result<(), String> {
    if let Some(previous) = EMOJI.get() {
        return if previous.file == file { Ok(()) } else { Err("emoji font already selected".into()) };
    }
    let font = lilyframe_truetype::TrueType::load(&file).ok_or("cannot read the selected font face")?;
    EMOJI.set(EmojiFont { file, font, sequence }).map_err(|_| "emoji font already selected".into())
}

pub fn emoji_file() -> Option<&'static str> {
    EMOJI.get().map(|selected| selected.file.as_str())
}

/// The byte ranges that the selected face can render. Never split a partly covered sequence between faces.
pub fn emoji_runs(text: &str) -> Option<Vec<std::ops::Range<usize>>> {
    let selected = EMOJI.get()?;
    if text.is_ascii() {
        return None;
    }
    let mut runs: Vec<std::ops::Range<usize>> = Vec::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let (length, emoji) = (selected.sequence)(&text[at..], c);
        let end = at + length;
        if emoji && text[at..end].chars().all(|ch| lilyframe_truetype::default_ignorable(ch as u32) || selected.font.has(ch as u32)) {
            if let Some(run) = runs.last_mut().filter(|run| run.end == at) {
                run.end = end;
            } else {
                runs.push(at..end);
            }
        }
        at = end;
    }
    (!runs.is_empty()).then_some(runs)
}

/// What a text's fallback is asked with: the text, the face it is set in, the rest of its font group in order (its
/// list's families after its face's, then its language's standard font), its list's first family, its weight and
/// style, whether its generic family is monospace, and its element's language (a BCP 47 tag, empty for none).
#[derive(Clone, Debug, PartialEq)]
pub struct FallbackRequest {
    pub text: String,
    pub face: String,
    pub families: Vec<String>,
    pub first_family: String,
    pub weight: i32,
    pub italic: bool,
    pub monospace: bool,
    pub locale: String,
}

/// A run of a text drawn from one family: its length in UTF-16 units, its family (None: the text's own face).
#[derive(Clone, Debug, PartialEq)]
pub struct FallbackRun {
    pub length: usize,
    pub family: Option<String>,
}

/// `CompileOptions::font_fallback`.
pub type FontFallbackFn = Rc<dyn Fn(&FallbackRequest) -> Vec<FallbackRun>>;

/// The script a language picks CSS's generic families by (Jpan, Hans, Hant, Kore), empty for the rest.
pub fn script_of(locale: Option<&str>) -> &'static str {
    let Some(locale) = locale.filter(|l| !l.is_empty()) else { return "" };
    let l = crate::compiler::lower_invariant(&locale.replace('_', "-"));
    let starts = |p: &str| l == p || l.starts_with(&format!("{p}-"));
    if starts("ja") {
        "Jpan"
    } else if starts("ko") {
        "Kore"
    } else if starts("zh") {
        if l.contains("-hant") || l.contains("-tw") || l.contains("-hk") || l.contains("-mo") { "Hant" } else { "Hans" }
    } else {
        ""
    }
}

/// A generic family's font for a language's script, in lower case, as Edge 158 has them on Windows; None for a name
/// that is not a generic family.
pub fn generic(name: &str, script: &str) -> Option<&'static str> {
    Some(match (name, script) {
        ("serif", "Jpan") => "yu gothic",
        ("serif", "Hans") => "simsun",
        ("serif", "Hant") => "microsoft jhenghei",
        ("serif", "Kore") => "malgun gothic",
        ("serif", _) => "times new roman",
        ("sans-serif", "Jpan") => "yu gothic",
        ("sans-serif", "Hans") => "microsoft yahei",
        ("sans-serif", "Hant") => "microsoft jhenghei",
        ("sans-serif", "Kore") => "malgun gothic",
        ("sans-serif", _) => "arial",
        ("monospace", "Jpan") => "ms gothic",
        ("monospace", "Hans") => "nsimsun",
        ("monospace", "Hant") => "microsoft jhenghei",
        ("monospace", "Kore") => "malgun gothic",
        ("monospace", _) => "consolas",
        ("cursive", _) => "comic sans ms",
        ("fantasy", _) => "impact",
        ("system-ui", _) => "segoe ui",
        ("courier", _) => "courier new",
        // MathML (font-family: math): Cambria Math, as Edge 158 on Windows.
        ("math", _) => "cambria math",
        _ => return None,
    })
}

/// A generic family's font on macOS, as Chromium has its default font settings there (serif
/// Times, sans-serif Helvetica, monospace Courier) and the system font (San Francisco, which the platform's faces name
/// `system-ui`, see `site::add_font_file`); None for another name, [`generic`]'s families then standing.
/// The compiler asks it for a page compiled for macOS (`Platform::platforms` holding `macos`).
pub fn mac_generic(name: &str, script: &str) -> Option<&'static str> {
    // Japanese, Korean and Chinese pages' own, of Chrome's settings there (`locale_settings_mac.grd`).
    match (name, script) {
        ("serif", "Jpan") => return Some("hiragino mincho pron"),
        ("sans-serif", "Jpan") => return Some("hiragino kaku gothic pron"),
        ("serif", "Kore") => return Some("applemyungjo"),
        ("sans-serif", "Kore") => return Some("apple sd gothic neo"),
        ("serif", "Hans") => return Some("songti sc"),
        ("serif", "Hant") => return Some("songti tc"),
        ("sans-serif", "Hans") => return Some("pingfang sc stand-in"),
        ("sans-serif", "Hant") => return Some("pingfang tc stand-in"),
        _ => {}
    }
    Some(match name {
        "serif" => "times",
        "sans-serif" => "helvetica",
        "monospace" => "menlo",
        "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-sans-serif" => "system-ui",
        "ui-monospace" => "menlo",
        _ => return None,
    })
}

/// The other name of a font a page may ask for by the one a machine does not have, in lower case: Blink asks for it when
/// the first is not installed (`AlternateFamilyName`; Edge 159 on Windows, probed: `Helvetica, Verdana` is drawn in Arial).
pub fn other_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "helvetica" => "arial",
        "arial" => "helvetica",
        "times" => "times new roman",
        "times new roman" => "times",
        "courier" => "courier new",
        "ms sans serif" if cfg!(windows) => "microsoft sans serif",
        "ms serif" if cfg!(windows) => "times new roman",
        _ => return None,
    })
}

/// Whether pages take the font settings a Chromium without its browser has (`set_embedder_defaults`).
static EMBEDDER_DEFAULTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The generic families as Blink itself has them (`blink::web_pref::WebPreferences`), not as Chrome sets them from its
/// resources: what headless Chromium lays a page out with. For a bench whose references come from it.
pub fn set_embedder_defaults(on: bool) {
    EMBEDDER_DEFAULTS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// `name`'s family under `set_embedder_defaults` (the same for every script), None when they are not on; the inner None
/// is a name that is no generic family there, or one whose family this machine lacks.
pub fn embedder_generic(name: &str) -> Option<Option<&'static str>> {
    EMBEDDER_DEFAULTS.load(std::sync::atomic::Ordering::Relaxed).then(|| match name {
        "serif" => Some("times new roman"),
        "sans-serif" => Some("arial"),
        "monospace" => Some(if cfg!(target_os = "macos") { "menlo" } else { "courier new" }),
        "fantasy" => Some("impact"),
        "system-ui" | "-apple-system" | "blinkmacsystemfont" => Some("system-ui"),
        _ => None,
    })
}

/// The standard font of a language's script (what a list none of whose families is installed falls to).
pub fn standard(script: &str) -> &'static str {
    if EMBEDDER_DEFAULTS.load(std::sync::atomic::Ordering::Relaxed) {
        return "times new roman";
    }
    match script {
        "Jpan" => "yu gothic",
        "Hans" => "microsoft yahei",
        "Hant" => "microsoft jhenghei",
        "Kore" => "malgun gothic",
        _ => "times new roman",
    }
}

/// What the faces standing for PingFang are named with (`stand_in_of`): no page names one.
const STAND_IN: &str = " stand-in";

/// PingFang, macOS's font of Chinese, lies in a private framework and has outlines only CoreText draws: the engine
/// draws Hiragino Sans GB in its place (Heiti TC for the traditional forms), whose lines are taller (24 px for 22 at
/// 16 px) and which has no tracking. The faces of those files that keep PingFang's own measures: the family the engine
/// answers, the face, and the file's face.
#[cfg(target_os = "macos")]
const PINGFANG: &[(&str, &str)] = &[
    ("hiragino sans gb w3", "pingfang sc stand-in"),
    ("hiragino sans gb w6", "pingfang sc stand-in semibold"),
    ("heiti tc light", "pingfang tc stand-in"),
    ("heiti tc medium", "pingfang tc stand-in semibold"),
];

/// Adds the faces that stand for PingFang to the platform's (`PINGFANG`).
#[cfg(target_os = "macos")]
pub(crate) fn add_pingfang(faces: &mut std::collections::HashMap<String, String>) {
    for (drawn, face) in PINGFANG {
        if let Some(file) = faces.get(*drawn).cloned() {
            faces.insert(face.to_string(), file);
        }
    }
}

/// Hiragino's families have faces named by their stroke alone ("Hiragino Kaku Gothic ProN W3", "W6"), none regular:
/// each is its family's face of the weight Chromium takes it for (`weighted_face`'s names): W0 to W8 are 100 to 900 (asked
/// of Chromium 152 for each weight and family, `CSS.getPlatformFontsForNode`), a family's only stroke its regular too.
#[cfg(target_os = "macos")]
pub(crate) fn add_hiragino(faces: &mut std::collections::HashMap<String, String>) {
    const STROKES: [&str; 9] = ["thin", "extralight", "light", "", "medium", "semibold", "bold", "extrabold", "black"];
    let named: Vec<(String, String)> = faces
        .iter()
        .filter_map(|(face, file)| {
            let (family, stroke) = face.rsplit_once(" w")?;
            let stroke: usize = stroke.parse().ok()?;
            let weight = STROKES.get(stroke)?;
            Some((if weight.is_empty() { family.to_string() } else { format!("{family} {weight}") }, file.clone()))
        })
        .collect();
    for (face, file) in named {
        if let Some(family) = face.strip_suffix(" medium")
            && !faces.contains_key(&format!("{family} w3"))
        {
            faces.entry(family.to_string()).or_insert_with(|| file.clone());
        }
        faces.entry(face).or_insert(file);
    }
}

/// The line metrics of the font `face` stands in for (PingFang's ascent, descent, gap and part of the em above the
/// baseline, in ems); None for a face that is itself.
pub fn stand_in_lines(face: &str) -> Option<(f64, f64, f64, f64)> {
    face.contains(STAND_IN).then_some((1.06, 0.34, 0.0, 0.86))
}

/// The tracking of the font `face` stands in for, in ems at each size (PingFang's `trak`, which CoreText adds to every
/// advance); None for a face that is itself.
pub(crate) fn stand_in_track(face: &str) -> Option<&'static [(f64, f64)]> {
    const TRACK: &[(f64, f64)] = &[
        (10.0, 0.022), (11.0, 0.022), (12.0, 0.021), (13.0, 0.020), (16.0, 0.020), (17.0, 0.019), (20.0, 0.019), (22.0, 0.013),
        (28.0, 0.013), (32.0, 0.009), (36.0, 0.008), (50.0, 0.004),
    ];
    face.contains(STAND_IN).then_some(TRACK)
}

/// The family of a run the engine answered: PingFang's stand-in for the fonts it draws in its place, unless the page
/// names them itself.
fn answered(family: &str, request: &FallbackRequest) -> String {
    #[cfg(target_os = "macos")]
    {
        let name = crate::compiler::lower_invariant(family);
        let own = |f: &str| name.starts_with(&crate::compiler::lower_invariant(f));
        if let Some((_, face)) = PINGFANG.iter().find(|(drawn, _)| *drawn == name)
            && !request.families.iter().any(|f| own(f))
            && !own(&request.first_family)
        {
            return face.to_string();
        }
    }
    let _ = request;
    family.to_string()
}

/// The engine's `font_fallback_runs` (FrogEngine-CPP `lf-font-fallback` on).
pub type RunsFn = unsafe extern "C" fn(
    text: *const u16,
    length: i32,
    primary_file: *const std::ffi::c_char,
    families: *const std::ffi::c_char,
    first_family: *const std::ffi::c_char,
    weight: i32,
    italic: i32,
    monospace: i32,
    locale: *const std::ffi::c_char,
    run_lengths: *mut i32,
    run_families: *mut u8,
    run_families_capacity: i32,
    max_runs: i32,
) -> i32;

static ENGINE: OnceLock<Option<RunsFn>> = OnceLock::new();

/// The engine's function, from the host that loaded the engine (FrogLight): what `platform` then answers with.
/// Only the first call counts (true: this one), and none once the platform's was looked for.
pub fn install(runs: Option<RunsFn>) -> bool {
    ENGINE.set(runs).is_ok()
}

/// The engine's function: the one installed, else `font_fallback_runs` of the engine `FROG_ENGINE` names; None without
/// either.
fn engine() -> Option<RunsFn> {
    *ENGINE.get_or_init(|| {
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn LoadLibraryExW(name: *const u16, file: isize, flags: u32) -> isize;
                fn GetProcAddress(module: isize, name: *const u8) -> *const std::ffi::c_void;
            }
            // The engine's own dependencies (libwinpthread-1.dll) sit beside it, as FrogLight's loader expects
            // (froglight engine.rs, SetDllDirectoryW): looked for there first, then where Windows looks by default.
            // A plain LoadLibraryW looks for them beside the executable and on the PATH only, so a process that has
            // not loaded the engine itself (FrogLight's CPU renderer) lost the fallback, and the characters its
            // page's faces lack (▾ ▸ ⏎ in Segoe UI) came out as boxes, unless Git's MinGW was on the PATH.
            const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
            let path = std::env::var_os("FROG_ENGINE").filter(|p| !p.is_empty())?;
            // That flag needs a full path.
            let path = std::path::absolute(&path).unwrap_or_else(|_| path.into());
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            // SAFETY: a NUL-terminated path; the module stays loaded for the process (never freed).
            let module = unsafe { LoadLibraryExW(wide.as_ptr(), 0, LOAD_WITH_ALTERED_SEARCH_PATH) };
            if module == 0 {
                eprintln!(
                    "font fallback: {} does not load ({}): no fallback by character, the characters a face lacks are drawn as boxes",
                    path.display(),
                    std::io::Error::last_os_error()
                );
                return None;
            }
            // SAFETY: a NUL-terminated export name; the signature is the engine's (engine_font.h).
            let f = unsafe { GetProcAddress(module, b"font_fallback_runs\0".as_ptr()) };
            if f.is_null() { None } else { Some(unsafe { std::mem::transmute::<*const std::ffi::c_void, RunsFn>(f) }) }
        }
        // Elsewhere the same library by its path, for a program that does not load the engine itself (the CPU renderer,
        // the web-platform-tests bench).
        #[cfg(not(windows))]
        {
            use std::os::unix::ffi::OsStrExt;
            unsafe extern "C" {
                fn dlopen(path: *const std::ffi::c_char, mode: std::ffi::c_int) -> *mut std::ffi::c_void;
                fn dlsym(library: *mut std::ffi::c_void, name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
            }
            const RTLD_NOW: std::ffi::c_int = 2;
            let path = std::env::var_os("FROG_ENGINE").filter(|p| !p.is_empty())?;
            let name = std::ffi::CString::new(path.as_bytes()).ok()?;
            // SAFETY: a NUL-terminated path; the library stays loaded for the process (never closed).
            let library = unsafe { dlopen(name.as_ptr(), RTLD_NOW) };
            if library.is_null() {
                eprintln!("font fallback: {} does not load: no fallback by character", path.to_string_lossy());
                return None;
            }
            // SAFETY: a NUL-terminated export name; the signature is the engine's (engine_font.h).
            let f = unsafe { dlsym(library, c"font_fallback_runs".as_ptr()) };
            if f.is_null() { None } else { Some(unsafe { std::mem::transmute::<*mut std::ffi::c_void, RunsFn>(f) }) }
        }
    })
}

/// The platform's fallback (`LilyFontFallback.Platform`): the engine's answer, a face's file from
/// `site::face_file`; the text in one run when the engine has no fallback or the face has no file. None without an
/// engine.
pub fn platform() -> Option<FontFallbackFn> {
    let runs = engine()?;
    Some(Rc::new(move |request: &FallbackRequest| ask(runs, request)))
}

/// A character of a text set in `face` that this font lacks, where nothing chooses another for it (no engine: `platform`).
/// Where the engine chose, none is left but those no font of the machine has.
pub fn without_font(face: &str, text: &str) -> Option<char> {
    if text.is_ascii() || engine().is_some() {
        return None;
    }
    let font = match crate::site::face_font(face) {
        Some(font) => font,
        None => crate::site::loaded_font(&crate::site::default_font_file()?)?,
    };
    text.chars().find(|&c| !c.is_whitespace() && !c.is_control() && !lilyframe_truetype::default_ignorable(c as u32) && !font.has(c as u32))
}

/// The language the platform's fallback is asked in: the element's; none on macOS, where Blink asks for a font in no
/// language (`FontCache::PlatformFallbackFontForCharacter`, `inLanguage:nil`): Japanese that no font of the page has is
/// drawn there as it is in an English page (Chromium 152, WPT css-text `line-break-*`).
fn asked_language(locale: &str) -> &str {
    if cfg!(target_os = "macos") { "" } else { locale }
}

fn ask(runs: RunsFn, request: &FallbackRequest) -> Vec<FallbackRun> {
    let units: Vec<u16> = request.text.encode_utf16().collect();
    let whole = || vec![FallbackRun { length: units.len(), family: None }];
    let Some(file) = crate::site::face_file(&request.face) else { return whole() };
    if units.is_empty() {
        return whole();
    }
    let c = |s: &str| std::ffi::CString::new(s.replace('\0', "")).unwrap_or_default();
    let (file, families, first, locale) = (c(&file), c(&request.families.join("\n")), c(&request.first_family), c(asked_language(&request.locale)));
    let max = units.len().min(4096);
    let mut lengths = vec![0i32; max];
    let mut names = vec![0u8; (max * 24).max(256)];
    // SAFETY: the engine reads `units` and the NUL-terminated strings and writes at most `max` lengths and
    // `names.len()` bytes, as engine_font.h says.
    let count = unsafe {
        runs(units.as_ptr(), units.len() as i32, file.as_ptr(), families.as_ptr(), first.as_ptr(), request.weight, request.italic as i32,
            request.monospace as i32, locale.as_ptr(), lengths.as_mut_ptr(), names.as_mut_ptr(), names.len() as i32, max as i32)
    };
    if count <= 0 {
        return whole();
    }
    let end = names.iter().position(|&b| b == 0).unwrap_or(names.len());
    let text = String::from_utf8_lossy(&names[..end]);
    let families: Vec<&str> = text.split('\n').collect();
    (0..count as usize)
        .map(|i| FallbackRun {
            length: lengths[i].max(0) as usize,
            family: families.get(i).filter(|f| !f.is_empty()).map(|f| answered(f, request)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn macos_is_asked_for_a_font_in_no_language() {
        assert_eq!(super::asked_language("ja"), if cfg!(target_os = "macos") { "" } else { "ja" });
    }
}
