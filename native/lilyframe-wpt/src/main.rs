//! lilyframe-wpt: the Rust host's web-platform-tests bench (README.md).
//!
//!   lilyframe-wpt run  --wpt <checkout> --cache <folder> [--domain css/css-flexbox,…] [--filter <pattern>]
//!                      [--jobs N] [--timeout seconds] [--out <folder>] [--label <text>] [--causes 20]
//!   lilyframe-wpt list --wpt <checkout> [--domain …] [--filter …]         the pages a pass tries (for edge-refs.mjs)
//!   lilyframe-wpt report <results.json> [--causes 20]                      the pass in Markdown
//!   lilyframe-wpt pages <results.json> [--failures]                        a line a page
//!   lilyframe-wpt --before a.json --after b.json                           the pages won and lost
//!   lilyframe-wpt page --wpt <checkout> --page <path> [--ahem <file>]      one page's boxes (what a pass runs)
//!   lilyframe-wpt paint --wpt <checkout> --page <path> --out <file.ppm> [id=x,y …]   its boxes drawn (paint-compare.py)

mod page;
mod paint;
mod painted;
mod report;
mod run;
mod select;

use std::path::Path;
use std::time::Duration;

struct Args(Vec<String>);

impl Args {
    fn value(&self, name: &str) -> Option<&str> {
        self.0.iter().position(|a| a == name).and_then(|i| self.0.get(i + 1)).map(String::as_str)
    }
    fn flag(&self, name: &str) -> bool {
        self.0.iter().any(|a| a == name)
    }
    fn need(&self, name: &str) -> &str {
        self.value(name).unwrap_or_else(|| {
            eprintln!("lilyframe-wpt: {name} is missing (see the README).");
            std::process::exit(64)
        })
    }
}

fn git_head(folder: &Path) -> String {
    std::process::Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(["rev-parse", "--short=8", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// `--list <pages.tsv>`: the pages `list --all` wrote (path, domain, why not tried, reference), instead of the checkout
/// walked again: tens of thousands of files read, minutes on a Windows disk whose cache is cold.
fn listed(file: &str) -> Vec<select::TestPage> {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| {
        eprintln!("lilyframe-wpt: {file}: {e}");
        std::process::exit(66)
    });
    let mut reasons: std::collections::HashMap<String, &'static str> = std::collections::HashMap::new();
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let field = |i: usize| f.get(i).copied().unwrap_or("");
            let skipped = (!field(2).is_empty()).then(|| *reasons.entry(field(2).to_string()).or_insert_with(|| Box::leak(field(2).to_string().into_boxed_str())));
            select::TestPage {
                path: field(0).to_string(),
                domain: field(1).to_string(),
                skipped,
                reference: (!field(3).is_empty()).then(|| field(3).to_string()),
            }
        })
        .collect()
}

/// The pages of the checkout the arguments choose: the folders of `--domain` (every domain without it), `--filter`;
/// from `--list` when it is given.
fn chosen(args: &Args, wpt: &Path) -> Vec<select::TestPage> {
    let folders: Vec<String> = match args.value("--domain") {
        Some(list) => list.split(',').map(|d| d.trim().replace('\\', "/").trim_matches('/').to_string()).filter(|d| !d.is_empty()).collect(),
        None if args.value("--list").is_some() => Vec::new(),
        None => select::default_folders(wpt),
    };
    for folder in &folders {
        if !wpt.join(folder).is_dir() {
            eprintln!("lilyframe-wpt: {folder} is not in the checkout ({}).", wpt.display());
        }
    }
    let mut pages = match args.value("--list") {
        Some(file) => {
            let mut pages = listed(file);
            if !folders.is_empty() {
                pages.retain(|p| folders.iter().any(|f| p.domain == *f || p.path.starts_with(&format!("{f}/"))));
            }
            pages
        }
        None => select::pages(wpt, &folders),
    };
    if let Some(filter) = args.value("--filter") {
        pages.retain(|p| select::matches(filter, &p.path));
    }
    pages
}

/// Marks, conjuncts, emoji sequences and ligatures shaped by the engine `FROG_ENGINE` names, as FrogLight has them shaped
/// (its `engine.rs`): the bench measured them a letter at a time, which no window does.
#[cfg(unix)]
fn shape_as_the_engine() {
    use lilyframe_host::clusters::{AdvanceFn, ShapeFn};
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    const RTLD_NOW: c_int = 2;
    let Some(name) = std::env::var_os("FROG_ENGINE").filter(|p| !p.is_empty()).and_then(|p| CString::new(p.as_bytes()).ok()) else { return };
    // SAFETY: NUL-terminated names; the library stays loaded for the process; the signatures are the engine's (engine_font.h).
    unsafe {
        let library = dlopen(name.as_ptr(), RTLD_NOW);
        if library.is_null() {
            return;
        }
        let find = |name: &std::ffi::CStr| Some(dlsym(library, name.as_ptr())).filter(|p| !p.is_null());
        lilyframe_host::clusters::install(
            find(c"font_shape_clusters").map(|p| std::mem::transmute::<*mut c_void, ShapeFn>(p)),
            find(c"font_cluster_advance").map(|p| std::mem::transmute::<*mut c_void, AdvanceFn>(p)),
        );
        lilyframe_host::clusters::install_sequence(find(c"font_shape_sequence").map(|p| std::mem::transmute::<*mut c_void, ShapeFn>(p)));
    }
}

/// The same on Windows, from the DLL that `FROG_ENGINE` names.
#[cfg(windows)]
fn shape_as_the_engine() {
    use lilyframe_host::clusters::{AdvanceFn, ShapeFn};
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: isize, flags: u32) -> isize;
        fn GetProcAddress(module: isize, name: *const u8) -> *const std::ffi::c_void;
    }
    let Some(name) = std::env::var_os("FROG_ENGINE").filter(|p| !p.is_empty()) else { return };
    // (Its own dependencies beside it: `LOAD_WITH_ALTERED_SEARCH_PATH`, for a full path, as `fallback.rs` loads it.)
    let name = std::path::absolute(&name).unwrap_or_else(|_| name.into());
    let name: Vec<u16> = name.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: NUL-terminated names; the library stays loaded for the process; the signatures are the engine's (engine_font.h).
    unsafe {
        let library = LoadLibraryExW(name.as_ptr(), 0, 0x0000_0008);
        if library == 0 {
            return;
        }
        let find = |name: &std::ffi::CStr| Some(GetProcAddress(library, name.as_ptr().cast())).filter(|p| !p.is_null());
        lilyframe_host::clusters::install(
            find(c"font_shape_clusters").map(|p| std::mem::transmute::<*const std::ffi::c_void, ShapeFn>(p)),
            find(c"font_cluster_advance").map(|p| std::mem::transmute::<*const std::ffi::c_void, AdvanceFn>(p)),
        );
        lilyframe_host::clusters::install_sequence(find(c"font_shape_sequence").map(|p| std::mem::transmute::<*const std::ffi::c_void, ShapeFn>(p)));
    }
}

fn main() {
    let all: Vec<String> = std::env::args().skip(1).collect();
    let command = all.first().cloned().unwrap_or_default();
    let args = Args(all);
    if args.value("--before").is_some() || args.value("--after").is_some() {
        let (before, after) = (report::read_results(args.need("--before")), report::read_results(args.need("--after")));
        match (before, after) {
            (Ok((_, b)), Ok((_, a))) => print!("{}", report::compare(&b, &a)),
            (Err(e), _) | (_, Err(e)) => {
                eprintln!("lilyframe-wpt: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    #[cfg(any(unix, windows))]
    shape_as_the_engine();
    match command.as_str() {
        "worker" => page::workers(args.need("--wpt"), args.value("--ahem")),
        "page" => page::worker(args.need("--wpt"), args.need("--page"), args.value("--ahem")),
        "paint" => {
            let scrolls: Vec<String> = args.0.iter().skip(1).filter(|a| a.contains('=')).cloned().collect();
            paint::paint(args.need("--wpt"), args.need("--page"), args.need("--out"), &scrolls);
        }
        "list" => {
            let wpt = Path::new(args.need("--wpt"));
            for p in chosen(&args, wpt).iter().filter(|p| p.skipped.is_none() || args.flag("--all")) {
                println!("{}\t{}\t{}\t{}", p.path, p.domain, p.skipped.unwrap_or(""), p.reference.as_deref().unwrap_or(""));
            }
        }
        "report" | "pages" => {
            let Some(file) = args.0.get(1) else {
                eprintln!("lilyframe-wpt {command} <results.json>");
                std::process::exit(64);
            };
            match report::read_results(file) {
                Ok((meta, outcomes)) if command == "report" => {
                    let causes = args.value("--causes").and_then(|c| c.parse().ok()).unwrap_or(20);
                    print!("{}", report::markdown(&meta, &outcomes, causes));
                }
                Ok((_, outcomes)) => print!("{}", report::page_lines(&outcomes, args.flag("--failures"))),
                Err(e) => {
                    eprintln!("lilyframe-wpt: {e}");
                    std::process::exit(1);
                }
            }
        }
        "run" => {
            let wpt = Path::new(args.need("--wpt"));
            let cache_folder = Path::new(args.need("--cache"));
            let out = Path::new(args.value("--out").unwrap_or("wpt-report"));
            let jobs = args.value("--jobs").and_then(|j| j.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()));
            let timeout = Duration::from_secs(args.value("--timeout").and_then(|t| t.parse().ok()).unwrap_or(20));
            let causes = args.value("--causes").and_then(|c| c.parse().ok()).unwrap_or(20);
            let clock = std::time::Instant::now();
            let pages = chosen(&args, wpt);
            let tried = pages.iter().filter(|p| p.skipped.is_none()).count();
            eprintln!("{} pages exist, {tried} are tried, {jobs} at a time (each at most {} s).", pages.len(), timeout.as_secs());
            let cache = run::read_cache(cache_folder);
            // Ahem's stand-in while the checkout has no /fonts (edge-refs.mjs wrote it beside the references).
            let ahem = cache_folder.join("ahem.woff");
            let info = std::fs::read_to_string(cache_folder.join("INFO.json")).ok().and_then(|t| lilyframe_host::json::parse(&t));
            // How wide the references' scrollbars are: 0 (chrome-headless-shell, which has none), else Edge's.
            let bar = info.as_ref().and_then(|i| i.get("scrollbar")).and_then(|v| v.num()).map(|w| w.to_string());
            let engine = engine_used(std::env::var_os("FROG_ENGINE"), lilyframe_compiler::fallback::platform().is_some());
            if engine == NO_ENGINE {
                eprintln!("Warning: FROG_ENGINE names no engine that answers: no fallback fonts, the characters a page's own fonts lack are boxes (some 560 pages fail for that alone).");
            }
            let settings = run::Settings {
                bar,
                wpt: wpt.to_string_lossy().into_owned(),
                ahem: ahem.is_file().then(|| ahem.to_string_lossy().into_owned()),
                jobs,
                timeout,
            };
            let outcomes = run::pass(&pages, &cache, settings);
            let edge = info.as_ref().and_then(|i| i.get("version")).and_then(|v| v.str()).unwrap_or("?").to_string();
            let exe = std::env::current_exe().unwrap_or_default();
            let meta = [
                ("label", args.value("--label").unwrap_or("").to_string()),
                ("lilyframe", git_head(Path::new(env!("CARGO_MANIFEST_DIR")))),
                ("engine", engine),
                ("wpt", git_head(wpt)),
                ("edge", edge),
                ("domains", args.value("--domain").unwrap_or("all").to_string()),
                ("filter", args.value("--filter").unwrap_or("").to_string()),
                ("seconds", format!("{:.0}", clock.elapsed().as_secs_f64())),
                ("bench", exe.to_string_lossy().into_owned()),
            ];
            if let Err(e) = std::fs::create_dir_all(out) {
                eprintln!("lilyframe-wpt: {}: {e}", out.display());
                std::process::exit(1);
            }
            let results = out.join("results.json");
            std::fs::write(&results, report::results_json(&meta, &outcomes)).expect("results.json");
            let meta_map = meta.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.clone())).collect();
            std::fs::write(out.join("report.md"), report::markdown(&meta_map, &outcomes, causes)).expect("report.md");
            std::fs::write(out.join("pages.tsv"), report::page_lines(&outcomes, false)).expect("pages.tsv");
            print!("{}", report::table(&outcomes));
            println!("{} s. {} (results.json, report.md, pages.tsv)", clock.elapsed().as_secs(), out.display());
        }
        _ => {
            eprintln!("lilyframe-wpt run|list|report|pages|page, or --before a.json --after b.json (see native/lilyframe-wpt/README.md).");
            std::process::exit(64);
        }
    }
}

/// What a pass's result says where no engine gave the fallback fonts.
const NO_ENGINE: &str = "none (no fallback fonts)";

/// The engine the pass's fallback fonts came from (`FROG_ENGINE`), `answers` whether it has their function: named in the
/// result, a pass without one being no measure of the pages in other scripts.
fn engine_used(path: Option<std::ffi::OsString>, answers: bool) -> String {
    match path.filter(|p| answers && !p.is_empty()) {
        Some(path) => path.to_string_lossy().into_owned(),
        None => NO_ENGINE.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_names_the_engine_its_fallback_fonts_came_from() {
        assert_eq!(engine_used(Some("C:/e/engine.dll".into()), true), "C:/e/engine.dll");
        // Named and not loaded, or without the function, not named, or empty: none.
        assert_eq!(engine_used(Some("C:/e/engine.dll".into()), false), NO_ENGINE);
        assert_eq!(engine_used(None, false), NO_ENGINE);
        assert_eq!(engine_used(Some("".into()), true), NO_ENGINE);
    }
}
