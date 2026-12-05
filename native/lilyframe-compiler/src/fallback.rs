//! Font fallback by character, as Edge 158 picks fonts on Windows (the C# host's `LilyFontFallback`).
//!
//! The choice is the engine's: FrogEngine's `font_fallback_runs` (Chromium's Windows fallback over DirectWrite and the
//! system's ICU, 2040/2040 the same family as Edge's own answers). This is what the compiler asks it with
//! (`CompileOptions::font_fallback`), the families Edge gives CSS's generic families and its standard font per script,
//! and the binding to the engine: installed by the host that loaded it (FrogLight), else loaded from `FROG_ENGINE`.

use std::rc::Rc;
use std::sync::OnceLock;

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

/// A generic family's font on macOS for the Latin scripts, as Chromium has its default font settings there (serif
/// Times, sans-serif Helvetica, monospace Courier) and the system font (San Francisco, which the platform's faces name
/// `system-ui`, see `site::add_font_file`); None for another name or script, [`generic`]'s families then standing.
/// The compiler asks it for a page compiled for macOS (`Platform::platforms` holding `macos`).
pub fn mac_generic(name: &str, script: &str) -> Option<&'static str> {
    if !script.is_empty() {
        return None;
    }
    Some(match name {
        "serif" => "times",
        "sans-serif" => "helvetica",
        "monospace" => "courier",
        "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-sans-serif" => "system-ui",
        "ui-monospace" => "menlo",
        _ => return None,
    })
}

/// The standard font of a language's script (what a list none of whose families is installed falls to).
pub fn standard(script: &str) -> &'static str {
    match script {
        "Jpan" => "yu gothic",
        "Hans" => "microsoft yahei",
        "Hant" => "microsoft jhenghei",
        "Kore" => "malgun gothic",
        _ => "times new roman",
    }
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

/// The engine's function: the one installed, else `font_fallback_runs` of the Engine.dll `FROG_ENGINE` names (on
/// Windows); None without either.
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
        #[cfg(not(windows))]
        None
    })
}

/// The platform's fallback (`LilyFontFallback.Platform`): the engine's answer, a face's file from
/// `site::face_file`; the text in one run when the engine has no fallback or the face has no file. None without an
/// engine.
pub fn platform() -> Option<FontFallbackFn> {
    let runs = engine()?;
    Some(Rc::new(move |request: &FallbackRequest| ask(runs, request)))
}

fn ask(runs: RunsFn, request: &FallbackRequest) -> Vec<FallbackRun> {
    let units: Vec<u16> = request.text.encode_utf16().collect();
    let whole = || vec![FallbackRun { length: units.len(), family: None }];
    let Some(file) = crate::site::face_file(&request.face) else { return whole() };
    if units.is_empty() {
        return whole();
    }
    let c = |s: &str| std::ffi::CString::new(s.replace('\0', "")).unwrap_or_default();
    let (file, families, first, locale) = (c(&file), c(&request.families.join("\n")), c(&request.first_family), c(&request.locale));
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
            family: families.get(i).filter(|f| !f.is_empty()).map(|f| f.to_string()),
        })
        .collect()
}
