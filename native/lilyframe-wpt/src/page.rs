//! One page laid out as the Rust host lays it out: `LiveSite::open` (the page read from the checkout, its style sheets,
//! images and fonts found in it), `compile` (lilyframe-compiler, best effort as FrogLight compiles a site),
//! `open_bundle`, `Document::layout` in a 1000×1000 window. Then the walk Edge's reference was taken with: the body,
//! then every element child in document order, an svg's, a media element's and a template's content left out; each
//! element's border box, the body's in the page, the others' relative to the body's.

use lilyframe_compiler::html::{DOCUMENT, Dom, ElementId, declarative_shadow_templates};
use lilyframe_compiler::site::{decode_text, desktop_options, full_path, os_path, site_options};
use lilyframe_host::json::quote;
use lilyframe_host::live::LiveSite;
use std::collections::{HashMap, HashSet};

pub const VIEWPORT: f64 = 1000.0;

/// `UiDisplay`'s values by number (lilyframe-compiler's ui_gen.rs).
const DISPLAYS: &[&str] = &[
    "flex", "block", "none", "flow-root", "inline", "inline-block", "inline-flex", "table", "inline-table", "table-row-group",
    "table-header-group", "table-footer-group", "table-row", "table-cell", "table-caption", "table-column", "table-column-group",
    "grid", "inline-grid", "contents", "math", "inline-math",
];

/// What one page gave.
#[derive(Default)]
pub struct Laid {
    /// Per walked element: tag, a short description (`div#id.class`), its parent's index in the walk (-1: the body).
    pub tags: Vec<String>,
    pub names: Vec<String>,
    pub parents: Vec<i32>,
    /// The element's display as the compiler computed it (`flex`, `block`…; empty when it made no node).
    pub displays: Vec<String>,
    pub boxes: Vec<Option<[f64; 4]>>,
    /// What the compiler approximated (best effort) for this page.
    pub unsupported: Vec<String>,
    /// What is not painted where it is laid out (`painted.rs`), when it is asked for.
    pub misplaced: Option<Vec<String>>,
}

/// The elements Edge's walk does not enter (ChromeLayout's runner): an svg's picture, a media element's fallback, a
/// meter's, a progress bar's, an object-with-data's content; a template's content is no child of it in a browser.
fn is_leaf(dom: &Dom, e: ElementId) -> bool {
    let el = &dom[e];
    matches!(el.local_name(), "svg" | "canvas" | "video" | "audio" | "meter" | "progress" | "template")
        || (el.local_name() == "object" && el.has_attr("data"))
}

/// (`attached`: the templates of declarative shadow roots, no elements of the page in a browser, whose parser attaches
/// the shadow root in their place, HTML §13.2.6.4.7; the host keeps them in the DOM it gives the scripts, which attach
/// them as they start.)
fn walk(dom: &Dom, e: ElementId, parent: i32, out: &mut Vec<(ElementId, i32)>, attached: &HashSet<ElementId>) {
    let at = out.len() as i32;
    out.push((e, parent));
    if is_leaf(dom, e) {
        return;
    }
    for &c in &dom[e].children {
        if !dom[c].is_text() && !dom[c].tag.starts_with('#') && !attached.contains(&c) {
            walk(dom, c, at, out, attached);
        }
    }
}

fn describe(dom: &Dom, e: ElementId) -> String {
    let el = &dom[e];
    let mut s = el.local_name().to_string();
    if let Some(id) = el.id().filter(|i| !i.is_empty()) {
        s.push('#');
        s.push_str(id);
    }
    if let Some(class) = el.attr("class") {
        for word in class.split_whitespace().take(2) {
            s.push('.');
            s.push_str(word);
        }
    }
    s.chars().take(60).collect()
}

/// Lays `page` (a path from the checkout's root) out. Err: the page is not compiled, with the reason.
pub fn lay_out(wpt: &str, page: &str, ahem: Option<&str>) -> Result<Laid, String> {
    // Edge's references are taken in the light scheme and with all motion, whatever the system's settings.
    lilyframe_host::set_color_scheme(Some(false));
    lilyframe_host::set_reduced_motion(Some(false));
    // A headless shell has Blink's own generic families (sans-serif Arial, serif Times New Roman), not Chrome's.
    if std::env::var("LILYFRAME_WPT_SCROLLBAR").is_ok_and(|w| w == "0") {
        lilyframe_compiler::fallback::set_embedder_defaults(true);
    }
    let root = full_path(wpt);
    // WPT's Ahem (/fonts/Ahem.ttf through /fonts/ahem.css) when the checkout has no `fonts` folder: a stand-in file
    // (Taffy's copy of the same font, what Edge's references were taken with then).
    // A page starts without the fonts of the pages this process laid out before it.
    lilyframe_compiler::site::forget_site_faces();
    let mut laid = Laid::default();
    // LILYFRAME_WPT_TIMES=1: where a page's time goes, on stderr.
    let clock = std::time::Instant::now();
    let times = std::env::var_os("LILYFRAME_WPT_TIMES").is_some();
    let lap = |what: &str| {
        if times {
            eprintln!("{what}: {:.0} ms", clock.elapsed().as_secs_f64() * 1000.0);
        }
    };

    let (site, file) = site_options(&root, page, desktop_options(VIEWPORT, VIEWPORT));
    lap("options");
    let html = decode_text(&std::fs::read(&*os_path(&file)).map_err(|e| format!("{page}: {e}"))?);
    // Only for a page that links WPT's /fonts/ahem.css, as Edge's reference had it served.
    if let Some(file) = ahem
        && html.contains("/fonts/ahem.css")
        && !std::path::Path::new(&*os_path(&format!("{root}\\fonts\\Ahem.ttf"))).is_file()
        && let Some(sfnt) = lilyframe_compiler::woff::font_file(&root, file)
    {
        lilyframe_compiler::site::register_site_face("ahem", &sfnt);
    }

    // The host's own path. What the compiler says of the page (its approximations, each element's display) is read
    // from the same compilation (it was a second one of its own, two thirds of a page's time).
    let mut live = LiveSite::open(&root, page, VIEWPORT, VIEWPORT)?;
    // (The bar of the browser the expectations were measured with, not LilyFrame's own overlay one: Edge's on Windows,
    // none in a browser without bars, as INFO.json says of the references: main.rs, `run`.)
    let mut bar = lilyframe_host::scrollbar::ScrollbarStyle::windows11();
    if std::env::var("LILYFRAME_WPT_SCROLLBAR").is_ok_and(|w| w == "0") {
        bar.gutter = 0.0;
    }
    live.set_gutters(&bar);
    let mut display_of: HashMap<ElementId, String> = HashMap::new();
    let bundle = live.compile_inspected(|compiled| {
        let mut unsupported: Vec<String> = compiled.unsupported.clone();
        unsupported.extend(compiled.elements.iter().flat_map(|e| e.unsupported.iter().cloned()));
        unsupported.sort();
        unsupported.dedup();
        laid.unsupported = unsupported;
        display_of = compiled
            .built
            .iter()
            .map(|(e, n)| (e, DISPLAYS.get(compiled.tree[n].style.display.0 as usize).copied().unwrap_or("?").to_string()))
            .collect();
    })?;
    lap("compiled by the host");
    let node_of: HashMap<i32, i32> = bundle.dom.as_ref().map(|d| d.map.iter().copied().collect()).unwrap_or_default();
    let mut opened = lilyframe_host::open_bundle(bundle, None)?;
    let serial = opened.view.page_serial;
    // (Its animations at their first frame, as the references have them: read once the page is loaded, edge-refs.mjs. On
    // the clock of captures, which only frames advance.)
    opened.view.motion_virtual_clock = true;
    opened.view.lay_out_in_motion(VIEWPORT, VIEWPORT).map_err(|e| format!("the core refused the page: {}", e.0))?;
    // (What its query containers hold may have other boxes once they are laid out: the elements' nodes as they are then.)
    let moved: Option<HashMap<ElementId, usize>> =
        (opened.view.page_serial != serial).then(|| opened.view.page.live().map(|l| l.element_places().into_iter().collect())).flatten();
    opened.view.doc.refresh_scene().map_err(|e| format!("the core gave no scene: {}", e.0))?;

    lap("laid out");
    if std::env::var_os("LILYFRAME_WPT_PAINTED").is_some() {
        laid.misplaced = Some(crate::painted::misplaced(&mut opened.view.doc)?);
    }
    let dom = live.dom();
    let Some(body) = dom.find(DOCUMENT, "body") else {
        return Err("the page has no body".into());
    };
    let mut order = Vec::new();
    let attached: HashSet<ElementId> =
        if site.xhtml { HashSet::new() } else { declarative_shadow_templates(dom).into_iter().map(|(_, t)| t).collect() };
    walk(dom, body, -1, &mut order, &attached);
    // The box where it is drawn, through the transformations: what the references' getBoundingClientRect gives.
    let mut box_of = |e: ElementId| -> Option<[f64; 4]> {
        let node = match &moved {
            Some(places) => *places.get(&e)?,
            None => usize::try_from(*node_of.get(&live.js_id(e)?)?).ok()?,
        };
        opened.view.box_shown(node)
    };
    let origin = box_of(body);
    for (i, &(e, parent)) in order.iter().enumerate() {
        laid.tags.push(dom[e].local_name().to_string());
        laid.names.push(describe(dom, e));
        laid.parents.push(parent);
        laid.displays.push(display_of.get(&e).cloned().unwrap_or_default());
        laid.boxes.push(match (box_of(e), origin) {
            (Some(b), _) if i == 0 => Some(b),
            (Some(b), Some(o)) => Some([b[0] - o[0], b[1] - o[1], b[2], b[3]]),
            (b, _) => b,
        });
    }
    Ok(laid)
}

fn number(v: f64) -> String {
    if v.is_finite() { format!("{}", (v * 1000.0).round() / 1000.0) } else { "null".into() }
}

pub fn box_json(b: &Option<[f64; 4]>) -> String {
    match b {
        Some(b) => format!("[{},{},{},{}]", number(b[0]), number(b[1]), number(b[2]), number(b[3])),
        None => "null".into(),
    }
}

fn strings(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|s| quote(s)).collect::<Vec<_>>().join(","))
}

/// The worker's one line of JSON for a page.
pub fn to_json(page: &str, result: &Result<Laid, String>, status_on_error: &str) -> String {
    match result {
        Err(reason) => format!("{{\"page\":{},\"status\":{},\"reason\":{}}}", quote(page), quote(status_on_error), quote(reason)),
        Ok(l) => format!(
            "{{\"page\":{},\"status\":\"laid\",\"tags\":{},\"names\":{},\"parents\":[{}],\"displays\":{},\"boxes\":[{}],\"unsupported\":{}{}}}",
            quote(page),
            strings(&l.tags),
            strings(&l.names),
            l.parents.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(","),
            strings(&l.displays),
            l.boxes.iter().map(box_json).collect::<Vec<_>>().join(","),
            strings(&l.unsupported),
            l.misplaced.as_ref().map(|m| format!(",\"misplaced\":{}", strings(m))).unwrap_or_default()
        ),
    }
}

/// `lilyframe-wpt worker`: lays out the pages named on stdin, one a line, and prints each one's line. After a panic
/// the process ends (its state is not trusted any more): the pass starts another for the pages that follow.
pub fn workers(wpt: &str, ahem: Option<&str>) {
    use std::io::{BufRead, Write};
    let message = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let seen = message.clone();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map(|l| format!(" at {}:{}", l.file().replace('\\', "/"), l.line())).unwrap_or_default();
        let payload = info.payload();
        let text = payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_default();
        *seen.lock().unwrap_or_else(|e| e.into_inner()) = format!("{text}{location}");
    }));
    let (w, a) = (wpt.to_string(), ahem.map(str::to_string));
    // The compiler recurses over the page's tree: a deep page gets room.
    let thread = std::thread::Builder::new().stack_size(256 << 20).spawn(move || {
        let stdin = std::io::stdin();
        for page in stdin.lock().lines().map_while(Result::ok) {
            let page = page.trim().to_string();
            if page.is_empty() {
                continue;
            }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lay_out(&w, &page, a.as_deref())));
            let (line, stop) = match result {
                Ok(result) => (to_json(&page, &result, "not-compiled"), false),
                Err(_) => (to_json(&page, &Err(format!("panic: {}", message.lock().unwrap_or_else(|e| e.into_inner()))), "panic"), true),
            };
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
            if stop {
                break;
            }
        }
    });
    if let Ok(t) = thread {
        let _ = t.join();
    }
}

/// `lilyframe-wpt page`: lays one page out and prints its line; a panic is the page's result, not the process's end.
pub fn worker(wpt: &str, page: &str, ahem: Option<&str>) {
    let message = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let seen = message.clone();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map(|l| format!(" at {}:{}", l.file().replace('\\', "/"), l.line())).unwrap_or_default();
        let payload = info.payload();
        let text = payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_default();
        *seen.lock().unwrap() = format!("{text}{location}");
    }));
    let (w, p, a) = (wpt.to_string(), page.to_string(), ahem.map(str::to_string));
    // The compiler recurses over the page's tree: a deep page gets the room a host's main thread has.
    let thread = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lay_out(&w, &p, a.as_deref())))
    });
    let line = match thread.map(|t| t.join()) {
        Ok(Ok(Ok(result))) => to_json(page, &result, "not-compiled"),
        _ => to_json(page, &Err(format!("panic: {}", message.lock().unwrap())), "panic"),
    };
    println!("{line}");
}
